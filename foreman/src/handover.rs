//! Jobs that are handed over, so that no agent waits for them.
//!
//! What an agent knows is kept ready for it for five minutes. One that waits
//! longer for a job has all of it loaded again when it goes on, which costs as
//! much as a good part of its work. So it writes down what comes next, has
//! foreman do the job, and ends; who coordinates is told once the job is over.

use std::{
	env,
	fs::{self, File},
	io::{BufRead, BufReader},
	path::Path,
};

use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::Value;

use crate::{
	agent,
	agent_notes::{self, Writer},
	code::{self, Code},
	flow, git,
	job::{self, EndedBy, JobKind, RanOn},
	link::reviews,
	piece::{self, PieceId, Subject},
	runner,
	store::Store,
	text::{Moment, counted, lasting, line},
	trouble::{Result, refused},
	watcher,
	worker::{self, Transcripts, Worker, own},
};

/// For how many seconds an agent may wait before all it knows has to be loaded
/// again.
pub const COLD_AFTER: u64 = 5 * 60;

/// The end of the words on the code of a job, where no file was changed in it.
const ALL_COMMITTED: &str = "everything was committed";

/// How a command tells which code another computer has, after "the code that".
pub(crate) const SAYS_CODE: &str = "its command names in a line of its output, \
	foreman-code: and the whole ID of the commit there";

/// Reads an agent's notes.
fn notes(here: &Path, file: &Path) -> Result<String> {
	let path = here.join(file);
	let Ok(text) = fs::read_to_string(&path) else {
		return refused(format!("{} cannot be read", path.display()));
	};
	agent_notes::checked(
		&text,
		&path.display().to_string(),
		"write what the job is for, what counts as passed, and what comes \
		 next. What is not in it is lost",
	)
}

/// The code that a job is handed over with, in words.
fn code_words(folder: &Path) -> String {
	let text = |words: &[&str]| git::text(folder, words).unwrap_or_default();
	let branch = text(&["rev-parse", "--abbrev-ref", "HEAD"]);
	let commit = text(&["rev-parse", "--short", "HEAD"]);
	let files: Vec<String> = git::loose(folder)
		.unwrap_or_default()
		.iter()
		.map(|file| line(&file.name))
		.collect();
	let mut named = files
		.iter()
		.take(20)
		.cloned()
		.collect::<Vec<_>>()
		.join(", ");
	if files.len() > 20 {
		named += &format!(" and {} more", files.len() - 20);
	}
	let left = if files.is_empty() {
		ALL_COMMITTED.to_owned()
	} else {
		format!("{} not committed: {named}", counted(files.len(), "file"))
	};
	format!(
		"Folder {}, branch {} at {}; {left}",
		folder.display(),
		line(&branch),
		line(&commit)
	)
}

/// The notes with which a job is handed over, and whether they are for a failure
/// alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Given {
	/// What they say.
	notes: String,
	/// Whether another agent is wanted only where the job failed.
	is_for_failure: bool,
}

impl Given {
	/// Reads those that are named, if any are.
	///
	/// # Errors
	/// That two are named, or that one cannot be read or says nothing.
	pub fn read(
		here: &Path,
		then: Option<&Path>,
		if_failed: Option<&Path>,
	) -> Result<Option<Self>> {
		let (file, is_for_failure) = match (then, if_failed) {
			(None, None) => return Ok(None),
			(Some(file), None) => (file, false),
			(None, Some(file)) => (file, true),
			_ => return refused("give --then or --if-failed, not both"),
		};
		Ok(Some(Self {
			notes: notes(here, file)?,
			is_for_failure,
		}))
	}

	/// What whoever hands a job over reads.
	#[must_use]
	pub fn words(&self, job: &job::Job) -> String {
		let next = if self.is_for_failure && job.kind == JobKind::Measure {
			"with your notes only if it is ended before it is over or its code \
			 is not known: a measurement has no wrong end, so an exit code \
			 other than 0 brings none"
		} else if self.is_for_failure {
			"with your notes only if it fails"
		} else {
			"with your notes"
		};
		let code = if job.host.is_empty() {
			"Change nothing in this folder: the result would count for no code"
				.into()
		} else if !job.is_here() {
			// It is sent once it is the job's turn.
			format!(
				"Its files go to {} once it is its turn there: change nothing \
				 in this folder before it runs",
				job.host
			)
		} else {
			format!("The result counts for the code that {SAYS_CODE}")
		};
		let of = job
			.subject
			.as_ref()
			.map_or_else(String::new, |it| format!(" of {it}"));
		format!(
			"foreman has this job now, as job {}{of}. Who coordinates is told \
			 once it is over, {next}. The exit code 0 says only that it was \
			 handed over, and not that it passed.\nHand over whatever else is to run, and \
			 do not wait for it: an agent ends with its report now, and who \
			 coordinates goes on with other work or ends the turn. {code}.",
			job.id
		)
	}
}

/// Keeps for a job that who coordinates is to be told of its end: with notes, or
/// without, where whoever ran it only stopped watching. Such a one gets its
/// notes later, if any come.
///
/// # Errors
/// That it could not be written.
pub fn keep(
	write: &Connection,
	job: &job::Job,
	given: Option<&Given>,
	now: Moment,
) -> Result<()> {
	let Some(subject) = &job.subject else {
		return Ok(());
	};
	// A reviewer's job is for the piece as well, and is not the writer's.
	let by = if reviews::is_in_copy(Path::new(&job.folder)) {
		Writer {
			agent: None,
			name: Some("the review".into()),
		}
	} else {
		Writer::at_work(write, &job.project, subject)?
	};
	let (piece, wave) = subject.parts();
	let (notes, is_for_failure) =
		given.map_or(("", false), |it| (it.notes.as_str(), it.is_for_failure));
	let filled = write.execute(
		"UPDATE handoffs SET notes = ?2, only_failed = ?3, created_at = ?4,
			agent = ?5, name = ?6
		 WHERE job = ?1 AND notes = '' AND told_at IS NULL",
		params![job.id, notes, is_for_failure, now.0, by.agent, by.name],
	)?;
	if filled > 0 {
		return Ok(());
	}
	write.execute(
		"INSERT INTO handoffs (project, piece, wave, job, notes, only_failed,
			code, created_at, agent, name)
		 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
		params![
			job.project,
			piece.map(|it| it.0),
			wave,
			job.id,
			notes,
			is_for_failure,
			code_words(Path::new(&job.folder)),
			now.0,
			by.agent,
			by.name
		],
	)?;
	Ok(())
}

/// Hands over a job that runs already, or waits in line: whoever watches it is
/// let go. Gives the exit code.
///
/// # Errors
/// That there are no notes, or no such job of this project, that it is over, or
/// that it is for no piece and no wave.
pub fn hand(
	store: &mut Store,
	(home, here): (&Path, &Path),
	id: i64,
	(then, if_failed): (Option<&Path>, Option<&Path>),
) -> Result<i32> {
	let Some(given) = Given::read(here, then, if_failed)? else {
		return refused(format!(
			"say what comes next: foreman hand {id} --then <file>, or \
			 --if-failed <file> where nothing follows if it passes"
		));
	};
	let write = store.write()?;
	let job = job::find(&write, id)?;
	runner::assert_of_here(home, here, &job)?;
	if job.ended_at.is_some() {
		drop(write);
		let how = job.how();
		return refused(format!(
			"job {id} is over already, and nothing was handed over: {how}. \
			 foreman wait {id} gives its result"
		));
	}
	// See `keep`: the notes would be lost without a word.
	if job.subject.is_none() {
		drop(write);
		return refused(format!(
			"job {id} is for no piece and no wave, so nobody coordinates it or \
			 would be given the notes. It goes on as it is: foreman wait {id} \
			 gives its result"
		));
	}
	keep(&write, &job, Some(&given), Moment::now())?;
	write.execute("UPDATE jobs SET watcher = NULL WHERE id = ?1", [id])?;
	write.commit()?;
	println!("{}", given.words(&job));
	Ok(0)
}

/// Notes that the session whose work a job is for has its result, or an agent or
/// a worker of that work, where nobody left notes: the session need not be told
/// of that any more.
///
/// # Errors
/// That it could not be written.
pub fn is_heard(store: &mut Store, job: &job::Job, now: Moment) -> Result<()> {
	// The person, or an agent of other work, keeps it from nobody.
	let session = env::var("CLAUDE_CODE_SESSION_ID").ok();
	let is_theirs = match session.filter(|it| !it.is_empty()) {
		Some(session) => crate::stop::is_of_work(store.read(), job, &session)?,
		None => watcher::is_agent(),
	};
	if !is_theirs {
		return Ok(());
	}
	let job = job.id;
	let is_open: bool = store.read().query_row(
		"SELECT EXISTS (SELECT 1 FROM handoffs
			WHERE job = ?1 AND notes = '' AND told_at IS NULL)",
		[job],
		|row| row.get(0),
	)?;
	if is_open {
		let write = store.write()?;
		write.execute(
			"UPDATE handoffs SET told_at = ?2
			 WHERE job = ?1 AND notes = '' AND told_at IS NULL",
			[job, now.0],
		)?;
		write.commit()?;
	}
	Ok(())
}

/// The jobs under way that were handed over, by their numbers.
///
/// # Errors
/// That they could not be read.
pub fn under_way(read: &Connection) -> Result<Vec<i64>> {
	let mut asked = read.prepare_cached(
		"SELECT job FROM handoffs JOIN jobs ON jobs.id = job
		 WHERE ended_at IS NULL AND notes <> ''",
	)?;
	let rows = asked.query_map([], |row| row.get(0))?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Who ordered a job that nobody left notes for, seen from the session that is
/// told of it. An agent of a chat has the ID of its session, so that alone does
/// not tell them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum By {
	/// That session itself, for certain: it was promised word of its end.
	Session,
	/// That session or an agent of it.
	Chat,
	/// Another one, or nobody knows who.
	Other,
}

/// One that is to be told of.
struct Handed {
	/// Its number.
	id: i64,
	/// What it is for.
	subject: Subject,
	/// Its job.
	job: i64,
	/// What the agent wrote; empty where it only stopped watching.
	notes: String,
	/// The agent that ran it, where it can only be the one.
	agent: Option<String>,
	/// The same in words.
	name: Option<String>,
	/// Whether it wants another agent only where the job failed.
	only_failed: bool,
	/// The code it was handed over with.
	code: String,
	/// When.
	created_at: Moment,
	/// Whether the session was told of an agent in the same folder.
	is_warned: bool,
	/// The session that ordered the job, where it said so.
	session: Option<String>,
	/// The session that had it stopped, where one did and that is known.
	stopped_by: Option<String>,
	/// Who ordered it; known only once it is to be told of.
	by: By,
}

impl Handed {
	/// The worker that ran its job, where that is certain.
	fn worker(
		&self,
		read: &Connection,
		project: &str,
	) -> Result<Option<Worker>> {
		worker::that_ran(read, project, self.session.as_deref())
	}

	/// Who ordered its job. `at` is the person's folder with what was read there.
	fn ordered_by(
		&self,
		read: &Connection,
		at: (&Path, &mut Transcripts),
		(project, session): (&str, &str),
		job: &job::Job,
	) -> Result<By> {
		if self.session.as_deref() != Some(session)
			|| self.worker(read, project)?.is_some()
		{
			return Ok(By::Other);
		}
		if let Some(agent) = &self.agent
			&& agent::has_run(read, at, agent, job.id)?
		{
			return Ok(By::Other);
		}
		// A program that it left running may have its ID too.
		let there = worker::there_at(read, project, self.created_at)?;
		let times = (job.asked_at, self.created_at);
		let is_open = self.agent.is_some()
			|| agent::was_any_of(read, session, times)?
			|| there.iter().any(|it| it.claude.is_none());
		Ok(if is_open { By::Chat } else { By::Session })
	}
}

/// Those of a session's work that it was not told of yet.
fn untold(
	read: &Connection,
	project: &str,
	session: &str,
) -> Result<Vec<Handed>> {
	let mut asked = read.prepare_cached(
		"SELECT id, piece, wave, job, notes, only_failed, code, created_at,
			warned_at IS NOT NULL, agent, name,
			(SELECT session FROM jobs WHERE jobs.id = job),
			(SELECT stopped_by FROM jobs WHERE jobs.id = job)
		 FROM handoffs WHERE project = ?1 AND told_at IS NULL
			AND job IS NOT NULL ORDER BY id",
	)?;
	let rows = asked.query_map([project], |row| {
		let piece: Option<u32> = row.get(1)?;
		let wave: Option<String> = row.get(2)?;
		Ok(Handed {
			id: row.get(0)?,
			subject: piece.map_or_else(
				|| Subject::Wave(wave.unwrap_or_default()),
				|id| Subject::Piece(PieceId(id)),
			),
			job: row.get(3)?,
			notes: row.get(4)?,
			only_failed: row.get(5)?,
			code: row.get(6)?,
			created_at: Moment(row.get(7)?),
			is_warned: row.get(8)?,
			agent: row.get(9)?,
			name: row.get(10)?,
			session: row.get(11)?,
			stopped_by: row.get(12)?,
			by: By::Other,
		})
	})?;
	let mut all = rows.collect::<rusqlite::Result<Vec<_>>>()?;
	// The work may have gone to another session since.
	all.retain(|it| {
		let whose = match &it.subject {
			Subject::Piece(id) => {
				piece::find(read, project, *id).map(|it| it.session)
			}
			Subject::Wave(name) => {
				piece::find_wave(read, project, name).map(|it| it.session)
			}
		};
		whose.is_ok_and(|whose| whose == session)
	});
	// That an agent of this session was on the piece says nothing of a job that
	// another ordered, or nobody knows who.
	for it in &mut all {
		if it.session.as_deref() != Some(session) {
			it.agent = None;
		}
	}
	Ok(all)
}

/// A message on what was handed over, which is told again until the session is
/// known to have it: the notes stand nowhere else.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Over {
	/// What it is of, for [`has_told`].
	pub ids: Vec<i64>,
	/// The message.
	pub text: String,
}

/// Notes that a session has the messages on these, which say it too where the
/// person stopped one.
///
/// # Errors
/// That it could not be written.
pub fn has_told(write: &Connection, ids: &[i64], now: Moment) -> Result<()> {
	let mut asked = write.prepare_cached(
		"UPDATE jobs SET stop_told_at = ?2
		 WHERE ended_by = 'person' AND stop_told_at IS NULL
			AND id = (SELECT job FROM handoffs WHERE id = ?1)",
	)?;
	for id in ids {
		asked.execute([*id, now.0])?;
	}
	settle(write, ids, now)
}

/// Notes that nothing is to be told of these any more.
fn settle(write: &Connection, ids: &[i64], now: Moment) -> Result<()> {
	for id in ids {
		write.execute(
			"UPDATE handoffs SET told_at = ?2
			 WHERE id = ?1 AND told_at IS NULL",
			[*id, now.0],
		)?;
	}
	Ok(())
}

/// What a session is told of the jobs handed over in its work: that somebody
/// works in a folder that such a job still reads; and one message for each
/// piece or wave, once none of its handed jobs is under way, with one more on
/// those that the session ordered itself. What it had stopped is in neither, but
/// for a job with notes that an agent of it may have stopped.
///
/// # Errors
/// That the record could not be read or written.
pub fn news(
	write: &Connection,
	home: &Path,
	whose @ (project, session): (&str, &str),
	now: Moment,
) -> Result<(Vec<String>, Vec<Over>)> {
	let mut all = untold(write, project, session)?;
	// Of a job that is gone nothing can be told, and it is not to cost the
	// session all its other news.
	let mut gone = Vec::new();
	for it in &all {
		let is_there: bool = write.query_row(
			"SELECT EXISTS (SELECT 1 FROM jobs WHERE id = ?1)",
			[it.job],
			|row| row.get(0),
		)?;
		if !is_there {
			gone.push(it.id);
		}
	}
	settle(write, &gone, now)?;
	all.retain(|it| !gone.contains(&it.id));
	let open = agent::open(write, project)?;
	let workers = worker::open(write, project)?;
	// All on a piece is told at once, so what waits for one that still runs is
	// not looked into at each look: that may take long.
	let mut held: Vec<Subject> = Vec::new();
	let mut idle = Vec::new();
	for it in all.iter().filter(|it| !it.notes.is_empty()) {
		let job = job::find(write, it.job)?;
		if job.ended_at.is_none() {
			held.push(it.subject.clone());
			continue;
		}
		let ran = it.worker(write, project)?;
		let own = ran.as_ref().filter(|it| it.session == session);
		if is_known_there(session, (it, &job), own)
			&& !may_be_an_agents(write, (project, session), (it, &job))?
		{
			idle.push(it.id);
		}
	}
	let mut transcripts = Transcripts::default();
	let mut nobodys = Vec::new();
	for it in all.iter_mut().filter(|it| it.notes.is_empty()) {
		let job = job::find(write, it.job)?;
		let ran = it.worker(write, project)?;
		// Another chat's worker reports there.
		let own = ran.as_ref().filter(|it| it.session == session);
		if is_settled(write, whose, (it, &job), own)? {
			idle.push(it.id);
		} else if !held.contains(&it.subject)
			&& !is_in_hand(write, project, &it.subject)?
			&& is_left(it, &job, (&open, &workers, ran.as_ref()), now)
		{
			// Only now: whoever ran it may have been cut off before it could
			// report.
			let at = (home, &mut transcripts);
			if is_reported(write, at, (it, &job), own)? {
				idle.push(it.id);
			} else {
				let at = (home, &mut transcripts);
				it.by = it.ordered_by(write, at, whose, &job)?;
				nobodys.push(it.id);
			}
		}
	}
	settle(write, &idle, now)?;
	all.retain(|it| {
		!idle.contains(&it.id)
			&& (!it.notes.is_empty() || nobodys.contains(&it.id))
	});
	let mut news = Vec::new();
	let mut over = Vec::new();
	let mut done: Vec<&Subject> = Vec::new();
	for first in &all {
		if done.contains(&&first.subject) {
			continue;
		}
		done.push(&first.subject);
		let its: Vec<(&Handed, job::Job)> = all
			.iter()
			.filter(|it| it.subject == first.subject)
			.map(|it| Ok((it, job::find(write, it.job)?)))
			.collect::<Result<_>>()?;
		let runs = its.iter().any(|(_, job)| job.ended_at.is_none());
		if runs {
			news.extend(intruders(write, session, &its, now)?);
			continue;
		}
		let ids = |its: &[(&Handed, job::Job)]| {
			its.iter().map(|(it, _)| it.id).collect()
		};
		let (own, its): (Vec<_>, Vec<_>) =
			its.into_iter().partition(|(it, _)| it.by == By::Session);
		if !own.is_empty() {
			over.push(Over {
				ids: ids(&own),
				text: own_words(&own),
			});
		}
		if !its.is_empty() {
			over.push(Over {
				ids: ids(&its),
				text: words(
					write,
					(home, whose),
					&its,
					&who(write, whose, &its, now)?,
				)?,
			});
		}
	}
	Ok((news, over))
}

/// Whether this session or `own`, its worker that ran the job, had it stopped:
/// then that is known there, and word of it would only wake the session for
/// what it did itself. An agent of the session has its ID, and [may have been
/// it](may_be_an_agents). One that ended by itself before the stop reached it was
/// not stopped, and what came of it is news: so this is to be asked once it is
/// over, for who asked is written before that.
fn is_known_there(
	session: &str,
	(it, job): (&Handed, &job::Job),
	own: Option<&Worker>,
) -> bool {
	job.ended_by == Some(EndedBy::Session)
		&& it.stopped_by.as_deref().is_some_and(|by| {
			by == session || own.is_some() && it.session.as_deref() == Some(by)
		})
}

/// Whether an agent may have been the one that stopped a job by the ID of its
/// session, which both have: then the session may know nothing of it, and the
/// notes would be lost to it where that agent ends without a report. So it is
/// where an agent of this session, for one of another has another ID, was at
/// work at some moment from when the stop was asked for, which may be seconds
/// before the end, until the job ended: on its piece, or on none that is known,
/// for it may be this one. For a wave it is so where any agent of the session
/// was, since nobody knows which work for it. A worker has an ID of its own.
fn may_be_an_agents(
	read: &Connection,
	(project, session): (&str, &str),
	(it, job): (&Handed, &job::Job),
) -> Result<bool> {
	let Some(ended_at) = job.ended_at else {
		return Ok(false);
	};
	if it.stopped_by.as_deref() != Some(session) {
		return Ok(false);
	}
	let on = match &it.subject {
		Subject::Piece(id) => Some((project, *id)),
		Subject::Wave(_) => None,
	};
	let asked_at = job.stop_asked_at.unwrap_or(ended_at);
	agent::may_have_been_on(read, session, on, (asked_at, ended_at))
}

/// Whether nothing can follow from a job that nobody left notes for, so that
/// word of it would only have an agent started for nothing. What a reviewer ran
/// went into its findings. What the session or its worker stopped [is
/// known there](is_known_there). And once the piece landed, only what did not go
/// as it should still matters: also from before that, for it may have been held
/// back until then.
fn is_settled(
	read: &Connection,
	(project, session): (&str, &str),
	(it, job): (&Handed, &job::Job),
	own: Option<&Worker>,
) -> Result<bool> {
	if job.ended_at.is_none() {
		return Ok(false);
	}
	if reviews::is_in_copy(Path::new(&job.folder))
		|| is_known_there(session, (it, job), own)
	{
		return Ok(true);
	}
	let landed = match &it.subject {
		Subject::Piece(id) => piece::find(read, project, *id)?.landed,
		Subject::Wave(name) => piece::find_wave(read, project, name)?.landed,
	};
	Ok(landed.is_some() && !wants_a_look(job))
}

/// Whether the worker of this session or the agent of it that ran a job was at
/// work as it ended, and has reported since: then the session needs no word of
/// the job itself. To be asked once that one is over, for before that nobody
/// knows whether it will report. Where anything of this is not known, this says
/// no, and the job is told of.
fn is_reported(
	read: &Connection,
	at: (&Path, &mut Transcripts),
	(it, job): (&Handed, &job::Job),
	own: Option<&Worker>,
) -> Result<bool> {
	let Some(ended_at) = job.ended_at else {
		return Ok(false);
	};
	match (own, &it.agent) {
		(Some(worker), _) => Ok(worker.has_reported_since(at, ended_at)),
		(None, Some(agent)) => {
			agent::has_reported_since(read, at, agent, (job.id, ended_at))
		}
		(None, None) => Ok(false),
	}
}

/// Where the output of a job is, in words.
fn log_words(job: &job::Job) -> String {
	let Some(log) = &job.log else {
		return "it has no log".into();
	};
	if fs::metadata(log).is_ok_and(|it| it.len() == 0) {
		"it printed nothing".into()
	} else {
		format!("log {log}")
	}
}

/// Whether a workflow has a piece in hand and is at a step of it. Word of a job
/// waits until none is: the session would put a second hand into the worktree.
fn is_in_hand(
	read: &Connection,
	project: &str,
	subject: &Subject,
) -> Result<bool> {
	let Some(id) = subject.parts().0 else {
		return Ok(false);
	};
	let flow = flow::in_hand(read, project, id)?;
	Ok(flow.is_some_and(|it| it.is_at_work()))
}

/// Whether nobody will ask for the result of a job whose runner in the terminal
/// stopped watching, and which nobody left notes for: the agent or the worker
/// that ran it is gone. Where it is not known which that was, or a worker is at
/// work on the piece, which may wait for a job that another ordered, whoever
/// wants the result has had the time to ask for it.
fn is_left(
	it: &Handed,
	job: &job::Job,
	(open, workers, ran): (&[agent::Agent], &[Worker], Option<&Worker>),
	now: Moment,
) -> bool {
	let Some(ended_at) = job.ended_at else {
		return false;
	};
	let has_had_time = now.seconds_since(ended_at) > COLD_AFTER;
	let piece = it.subject.parts().0;
	let is_on_it = |worker: &Worker| piece.is_some() && worker.piece == piece;
	let may_ask = workers.iter().any(is_on_it);
	if let Some(worker) = ran {
		return worker.ended_at.is_some() && (!may_ask || has_had_time);
	}
	if let Some(own) = &it.agent {
		return !open.iter().any(|agent| agent.id == *own)
			&& (!may_ask || has_had_time);
	}
	let may_ask =
		may_ask || open.iter().any(|agent| agent.began_at <= it.created_at);
	!may_ask || has_had_time
}

/// The agents that began on a piece since a job for it was handed over, once.
fn intruders(
	write: &Connection,
	session: &str,
	its: &[(&Handed, job::Job)],
	now: Moment,
) -> Result<Vec<String>> {
	let mut news = Vec::new();
	for (it, _) in its
		.iter()
		.filter(|(it, job)| !it.is_warned && job.ended_at.is_none())
		// Another computer has code of its own.
		.filter(|(_, job)| job.host.is_empty())
	{
		let Subject::Piece(id) = it.subject else {
			continue;
		};
		let agents = agent::left_by(write, session)?;
		let Some(agent) = agents.iter().find(|agent| {
			agent.ended_at.is_none()
				&& agent.piece == Some(id)
				&& agent.began_at > it.created_at
		}) else {
			continue;
		};
		write.execute(
			"UPDATE handoffs SET warned_at = ?2 WHERE id = ?1",
			[it.id, now.0],
		)?;
		news.push(format!(
			"The agent \"{}\" ({}) began on {id} while a job that was handed \
			 over still runs for it. If it changes files there, the job's \
			 result counts for no code: have it wait with that, or stop the \
			 job.",
			line(&agent.title),
			agent.id
		));
	}
	Ok(news)
}

/// Whether a job did not come to what it was run for. One that breaks something
/// is to have a check fail, and a measurement has no wrong end.
fn wants_a_look(job: &job::Job) -> bool {
	let is_wrong_end = match job.kind {
		JobKind::Break => job.exit == Some(0),
		JobKind::Measure => false,
		_ => job.exit != Some(0),
	};
	job.ended_by.is_some()
		|| is_wrong_end
		|| matches!(job.code, RanOn::Changed | RanOn::Unconfirmed)
}

/// Whether a job ran on a commit as it is, with no change beside it. `None` where
/// that commit is not to be found here.
fn is_as_committed(job: &job::Job, code: &Code) -> Option<bool> {
	let commit = code.commit.as_deref()?;
	let all = code::of_commit(Path::new(&job.project), commit)?;
	Some(all.tree == code.tree && code.untracked.is_empty())
}

/// What code the result of a job is for, where that is not simply the code it
/// was handed over with. While it waited for its turn, files may have changed
/// with a commit or without one. Of what was not committed then only the names
/// were kept, so all that can be told is whether there was anything.
fn of_code(it: &Handed, job: &job::Job) -> String {
	match &job.code {
		RanOn::Changed => {
			", but files changed while it ran: it counts for no code".into()
		}
		RanOn::Unconfirmed => {
			format!(
				", but on which code is not known: it counts for that which \
				 {SAYS_CODE}"
			)
		}
		RanOn::Known(code) => {
			const NOT: &str = "that is not the code it was handed over with";
			let short = code.commit.as_deref().and_then(|it| it.get(..7));
			let other = short.filter(|short| !it.code.contains(short));
			if let Some(short) = other {
				return format!(", on {short}: {NOT}");
			}
			let was_all = it.code.ends_with(ALL_COMMITTED);
			match is_as_committed(job, code) {
				Some(false) if was_all => {
					format!(", with changes that were not committed: {NOT}")
				}
				Some(true) if !was_all => {
					format!(", with everything committed: {NOT}")
				}
				_ => String::new(),
			}
		}
		RanOn::None => String::new(),
	}
}

/// Who is to go on with what comes next, in words. A session may have handed a
/// job over itself, and another agent may be on the piece by now.
fn who(
	read: &Connection,
	(project, session): (&str, &str),
	its: &[(&Handed, job::Job)],
	now: Moment,
) -> Result<String> {
	const FRESH: &str = "start a fresh agent for it, of a small size where it \
		only has to judge a result, and give it what stands below";
	let mut had_agent = false;
	let mut had_any = false;
	for (it, _) in its {
		let workers = worker::there_at(read, project, it.created_at)?;
		had_any |= !workers.is_empty()
			|| agent::was_any(read, project, it.created_at)?;
		had_agent |= it.worker(read, project)?.is_some();
		let Subject::Piece(id) = it.subject else {
			// Which agent works for a wave as a whole is not known.
			continue;
		};
		if flow::in_hand(read, project, id)?.is_some() {
			return Ok(format!(
				"mind that {id} goes through its steps by itself: put nobody \
				 beside that, and change nothing in its worktree. To go on by \
				 hand, stop it first, with foreman's tool piece, action stop"
			));
		}
		let open = worker::open(read, project)?;
		let mut at_work: Vec<String> = open
			.iter()
			.filter(|it| it.piece == Some(id))
			.map(|it| {
				let ago = lasting(now.seconds_since(it.seen_at));
				format!("{}, last heard of {ago} ago", worker_words(it))
			})
			.collect();
		// Where it is known who ordered it, no other worker is to blame.
		had_agent |= it.session.is_none()
			&& workers.iter().any(|it| it.piece == Some(id));
		let agents = agent::left_by(read, session)?;
		at_work.extend(
			agents
				.iter()
				.filter(|it| it.ended_at.is_none() && it.piece == Some(id))
				.map(|it| {
					let ago = lasting(now.seconds_since(it.seen_at));
					format!(
						"\"{}\" ({}), last heard of {ago} ago",
						line(&it.title),
						it.id
					)
				}),
		);
		if !at_work.is_empty() {
			return Ok(format!(
				"at work on {id}, by what foreman knows: {}. While it is, start \
				 no other agent beside it: see whether it has this in hand, \
				 and else send it what stands below. If it has ended since, {FRESH}",
				at_work.join(", ")
			));
		}
		had_agent |= agent::was_on(read, project, id, it.created_at)?;
	}
	Ok(if had_agent {
		FRESH.into()
	} else if !had_any {
		"go on yourself: no agent was at work when it was handed over".into()
	} else {
		format!(
			"go on yourself where you handed it over yourself, for no agent is \
			 known to have; or {FRESH}"
		)
	})
}

/// A worker, as a message names it.
fn worker_words(it: &Worker) -> String {
	format!("worker {} \"{}\"", it.id, line(&it.name))
}

/// Who left a job running without notes, and where to read what they did.
fn left_by(
	read: &Connection,
	(home, (project, session)): (&Path, (&str, &str)),
	(it, job): (&Handed, &job::Job),
) -> Result<String> {
	const LEFT: &str = "left it running and did not say what comes next";
	let Some(worker) = it.worker(read, project)? else {
		// The name is that of who was on the piece, which may be another than
		// who ordered it, or a worker.
		let by = match it.session.as_deref() {
			_ if it.by == By::Chat => Some("this session, or an agent of it,"),
			Some(by) if by == session => None,
			Some(_) => Some("another session"),
			None => Some("whoever ran it"),
		};
		if let Some(by) = by {
			let name = it.name.as_deref().unwrap_or_default();
			let there = match it.agent {
				_ if it.by != By::Chat => None,
				Some(_) => Some(name),
				None => name.strip_prefix("one of "),
			};
			let there = there.map_or_else(String::new, |it| {
				format!(" On the piece then: {}.", line(it))
			});
			return Ok(format!(
				"{by} {LEFT}. See what it was for before anything \
				 follows.{there}"
			));
		}
		let by = line(it.name.as_deref().unwrap_or("whoever ran it"));
		return Ok(format!(
			"{by} {LEFT}. See its report before anything follows."
		));
	};
	// One from before the job says nothing of it.
	let report = own::reported_on(read, project, &worker, job.asked_at)?;
	let then = match report {
		Some(piece) => format!(
			"Its report is to be read before anything follows: foreman notes \
			 {piece} --agents"
		),
		None if worker.own.is_none() => format!(
			"foreman only watches it and keeps no report of it: see what it \
			 did before anything follows.{}",
			worker.known_now(read, project, home)?
		),
		None if worker.ended_at.is_none() => "It has not reported yet.".into(),
		None => {
			"It left no report: see what it did before anything follows.".into()
		}
	};
	Ok(format!("{} {LEFT}. {then}", worker_words(&worker)))
}

/// How a job ended, with how long it took and where its output is.
fn result(it: &Handed, job: &job::Job) -> String {
	format!(
		"{}, {}{} · {}",
		job.how(),
		lasting(job.ran_ms / 1000),
		of_code(it, job),
		log_words(job)
	)
}

/// The message on jobs that the session ordered itself: it knows what they were
/// for, and nobody else is to go on.
fn own_words(its: &[(&Handed, job::Job)]) -> String {
	let subject = &its[0].0.subject;
	if let [(it, job)] = its {
		return format!(
			"Your job {} of {subject} is over: {}, {}",
			job.id,
			job.what(),
			result(it, job)
		);
	}
	let numbers: Vec<String> =
		its.iter().map(|(_, job)| job.id.to_string()).collect();
	let (last, before) = numbers.split_last().expect("there are several");
	let rows: String = its
		.iter()
		.map(|(it, job)| {
			format!("\n- {}: {}, {}", job.id, job.what(), result(it, job))
		})
		.collect();
	format!(
		"Your jobs {} and {last} of {subject} are over:{rows}",
		before.join(", ")
	)
}

/// Whether the notes of another repeat those of one, as they are or with lines
/// added at their end, so that these would only be read twice: a file of notes
/// is often handed over again so. Of equal ones the first is read. Nothing is
/// guessed: words that only stand somewhere in others may mean something else
/// there.
fn is_repeated_in(it: &Handed, other: &Handed) -> bool {
	let Some(rest) = other.notes.strip_prefix(&it.notes) else {
		return false;
	};
	if rest.is_empty() {
		return other.id < it.id;
	}
	// The white space at the end of these went as they were read, and in the
	// others it stands before the new line.
	rest.split_once('\n')
		.is_some_and(|(end, _)| end.trim().is_empty())
}

/// What is said in place of notes that these others repeat: which job has them.
/// Nothing where the job itself is one of those, as it was handed over twice:
/// it has its notes beside it then.
fn in_place_of_notes(
	(it, job): (&Handed, &job::Job),
	others: &[&Handed],
) -> Option<String> {
	if others.iter().any(|other| other.job == it.job) {
		return None;
	}
	let first = others.first()?;
	let less = if first.notes == it.notes {
		""
	} else {
		", but for the last lines there"
	};
	Some(format!(
		"\nJob {} has the same notes as job {}{less}.\n",
		job.id, first.job
	))
}

/// The message on jobs that are over, with who is to go on.
///
/// # Errors
/// That the record could not be read.
fn words(
	read: &Connection,
	whose: (&Path, (&str, &str)),
	its: &[(&Handed, job::Job)],
	who: &str,
) -> Result<String> {
	let subject = &its[0].0.subject;
	let has_notes = its.iter().any(|(it, _)| !it.notes.is_empty());
	let mut jobs: Vec<i64> = its.iter().map(|(_, job)| job.id).collect();
	jobs.sort_unstable();
	jobs.dedup();
	let chats = its.iter().filter(|(it, _)| it.by == By::Chat).count();
	let count = jobs.len();
	let mut text = if has_notes {
		format!("What was handed over for {subject} is over.\n")
	} else if chats == its.len() {
		let of = "that this session or an agent of it started";
		if count > 1 {
			format!("{count} jobs of {subject} {of} are over.\n")
		} else {
			format!("A job of {subject} {of} is over.\n")
		}
	} else if chats > 0 {
		// Whose each was stands below.
		format!("{count} jobs of {subject} are over.\n")
	} else if count > 1 {
		format!("{count} jobs of {subject} are over that nobody waited for.\n")
	} else {
		format!("A job of {subject} is over that nobody waited for.\n")
	};
	let mut listed = Vec::new();
	// With several jobs nobody could tell else which result is for which code,
	// so each row says all of its job, and what follows names it by number.
	for (it, job) in its {
		// The same command handed over twice may have come to one job.
		if listed.contains(&job.id) {
			continue;
		}
		listed.push(job.id);
		// Its code is never empty: the words always name the folder.
		text += &format!(
			"- Job {}: {}, {}. {}.\n",
			job.id,
			job.what(),
			result(it, job),
			it.code
		);
	}
	let is_wanted = its
		.iter()
		.any(|(it, job)| !it.only_failed || wants_a_look(job));
	if !is_wanted {
		text += "An agent was wanted only if something failed, and nothing \
		         did: none is needed.";
		return Ok(text);
	}
	text += &format!(
		"Read the end of a log only as far as you need. If something is left \
		 to do, {who}."
	);
	text += if has_notes {
		" The notes are the words of whoever handed it over, and approve \
		 nothing.\n"
	} else {
		"\n"
	};
	let wanted: Vec<&Handed> = its
		.iter()
		.filter(|(it, _)| !it.notes.is_empty())
		.filter(|(it, job)| !it.only_failed || wants_a_look(job))
		.map(|(it, _)| *it)
		.collect();
	// Not in one that is left out itself.
	let (left_out, shown): (Vec<&Handed>, Vec<&Handed>) = wanted
		.iter()
		.partition(|it| wanted.iter().any(|other| is_repeated_in(it, other)));
	for (it, job) in its {
		if it.notes.is_empty() {
			text += &format!(
				"\nThere are no notes on job {}: {}\n",
				job.id,
				left_by(read, whose, (it, job))?
			);
			continue;
		}
		if shown.iter().any(|one| one.id == it.id) {
			text += &format!("\nNotes on job {}:\n{}\n", job.id, it.notes);
		} else if left_out.iter().any(|one| one.id == it.id) {
			let others: Vec<&Handed> = shown
				.iter()
				.filter(|other| is_repeated_in(it, other))
				.copied()
				.collect();
			// Once, also where it was handed over twice with the same.
			if let Some(said) = in_place_of_notes((it, job), &others)
				&& !text.contains(&said)
			{
				text += &said;
			}
		}
	}
	Ok(text)
}

/// How often the agents of a piece had all they knew loaded again after a wait,
/// and how many tokens that was, by what their transcripts say.
///
/// # Errors
/// That the record could not be read.
pub fn cold_loads(
	read: &Connection,
	project: &str,
	id: PieceId,
) -> Result<(usize, u64)> {
	let mut asked = read.prepare_cached(
		"SELECT transcript FROM agents WHERE project = ?1 AND piece = ?2
			AND transcript IS NOT NULL",
	)?;
	let files = asked
		.query_map(params![project, id.0], |row| row.get::<_, String>(0))?
		.collect::<rusqlite::Result<Vec<_>>>()?;
	Ok(files
		.iter()
		.filter_map(|file| File::open(file).ok())
		.map(|file| cold_in(BufReader::new(file)))
		.fold((0, 0), |(count, all), (its, tokens)| {
			(count + its, all + tokens)
		}))
}

/// The same of one transcript.
fn cold_in(transcript: impl BufRead) -> (usize, u64) {
	let (mut count, mut tokens) = (0, 0);
	// The answer that was read last, and when it was.
	let mut last: Option<(String, i64)> = None;
	for text in transcript.lines().map_while(std::result::Result::ok) {
		if !text.contains("\"usage\"") {
			continue;
		}
		let Ok(said) = serde_json::from_str::<Value>(&text) else {
			continue;
		};
		let (answer, at) = (&said["message"], &said["timestamp"]);
		let at = at
			.as_str()
			.and_then(|at| at.parse::<jiff::Timestamp>().ok());
		let (Some(id), Some(at)) = (answer["id"].as_str(), at) else {
			continue;
		};
		let at = at.as_second();
		// One answer is written in several lines.
		let is_new = last.as_ref().is_none_or(|(before, _)| before != id);
		if is_new && let Some((_, before)) = &last {
			let count_of =
				|name: &str| answer["usage"][name].as_u64().unwrap_or(0);
			let written = count_of("cache_creation_input_tokens");
			let waited = u64::try_from(at - before).unwrap_or(0);
			if waited > COLD_AFTER
				&& written > count_of("cache_read_input_tokens")
			{
				count += 1;
				tokens += written;
			}
		}
		last = Some((id.to_owned(), at));
	}
	(count, tokens)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn only_a_context_loaded_again_after_a_wait_is_cold() {
		let answer = |id: &str, time: &str, written: u64, read: u64| {
			serde_json::json!({"timestamp": format!("2026-12-27T{time}Z"),
				"message": {"id": id, "usage": {
					"cache_creation_input_tokens": written,
					"cache_read_input_tokens": read}}})
			.to_string()
		};
		let text = [
			answer("a", "10:00:00", 90, 0),
			answer("a", "10:09:00", 90, 0),
			answer("b", "10:09:10", 80, 10),
			answer("c", "10:20:00", 200, 5),
			answer("d", "10:40:00", 5, 200),
			"{\"usage\" torn".into(),
		]
		.join("\n");
		assert_eq!(cold_in(text.as_bytes()), (1, 200));
	}
}
