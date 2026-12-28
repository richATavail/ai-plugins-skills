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
	process::{Command, Stdio},
	thread,
	time::{Duration, Instant},
};

use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::Value;

use crate::{
	agent, git,
	job::{self, JobKind, RanOn},
	piece::{self, PieceId, Subject},
	runner::Order,
	store::Store,
	text::{Moment, counted, lasting, line},
	trouble::{Result, refused},
};

/// For how many seconds an agent may wait before all it knows has to be loaded
/// again.
pub const COLD_AFTER: u64 = 5 * 60;

/// The longest notes, in bytes: they come to a session as they are.
const NOTES_MOST: usize = 24 * 1024;

/// How long the runner that takes a job may need until it is in line. A busy
/// computer may be slow to start it.
const TAKEN_WITHIN: Duration = Duration::from_secs(60);

/// How a command tells which code another computer has, after "the code that".
pub(crate) const SAYS_CODE: &str = "its command names in a line of its output, \
	foreman-code: and the whole ID of the commit there";

/// Reads an agent's notes.
fn notes(here: &Path, file: &Path) -> Result<String> {
	let path = here.join(file);
	let Ok(text) = fs::read_to_string(&path) else {
		return refused(format!("{} cannot be read", path.display()));
	};
	let text = text.trim();
	if text.is_empty() {
		return refused(format!(
			"{} is empty: write what the job is for, what counts as passed, \
			 and what comes next. What is not in it is lost",
			path.display()
		));
	}
	if text.len() > NOTES_MOST {
		return refused(format!(
			"{} is longer than 24 KB: keep to what the next agent needs, and \
			 name files for the rest",
			path.display()
		));
	}
	Ok(text.to_owned())
}

/// The code that a job is handed over with, in words.
fn code_words(folder: &Path) -> String {
	let text = |words: &[&str]| git::text(folder, words).unwrap_or_default();
	let branch = text(&["rev-parse", "--abbrev-ref", "HEAD"]);
	let commit = text(&["rev-parse", "--short", "HEAD"]);
	let status = text(&["status", "--porcelain", "--untracked-files=all"]);
	let files: Vec<String> = status
		.lines()
		// A worktree within this one is work of its own.
		.filter(|it| !(it.starts_with("??") && it.ends_with('/')))
		.filter_map(|it| it.trim_start().split_once(' '))
		.map(|(_, name)| line(name.trim()))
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
		"everything was committed".to_owned()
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

/// The words of a run without those that hand it over, for the runner that
/// takes it.
fn words_for(words: &[String], id: i64) -> Vec<String> {
	let mut all = vec!["run".to_owned(), "--handed".into(), id.to_string()];
	let mut words = words.iter();
	while let Some(word) = words.next() {
		match word.as_str() {
			"--" => {
				all.push(word.clone());
				all.extend(words.by_ref().cloned());
			}
			"--then" | "--if-failed" => {
				words.next();
			}
			_ => all.push(word.clone()),
		}
	}
	all
}

/// A runner that was started, as far as it can be followed.
struct Started {
	/// Its process; `None` on Windows, which starts it for foreman.
	#[cfg(unix)]
	child: Box<dyn process_wrap::std::ChildWrapper>,
}

impl Started {
	/// Whether it is known to be over.
	fn is_over(&mut self) -> bool {
		#[cfg(unix)]
		return self.child.try_wait().is_ok_and(|it| it.is_some());
		#[cfg(windows)]
		false
	}
}

/// Starts a runner that belongs to nobody: it goes on when the agent, the
/// terminal or Claude Code that it was started from ends.
#[cfg(unix)]
fn detached(here: &Path, words: &[String]) -> std::io::Result<Started> {
	let mut command = Command::new(env::current_exe()?);
	command
		.args(words)
		.current_dir(here)
		.stdin(Stdio::null())
		.stdout(Stdio::null())
		.stderr(Stdio::null());
	let child = process_wrap::std::CommandWrap::from(command)
		.wrap(process_wrap::std::ProcessSession)
		.spawn()?;
	Ok(Started { child })
}

/// The same on Windows, where a process gets every handle that its starter
/// could pass on. The output that an agent reads is one, so that its command
/// would only seem to end with the job. One that the shell starts gets none.
#[cfg(windows)]
fn detached(here: &Path, words: &[String]) -> std::io::Result<Started> {
	use std::os::windows::process::CommandExt;
	/// `CREATE_NO_WINDOW`: a console of its own, which is not shown.
	const OWN_CONSOLE: u32 = 0x0800_0000;
	// By variables, so that nothing in them is read as a script.
	let script = "$ErrorActionPreference = 'Stop'; Start-Process \
		-WindowStyle Hidden -FilePath $env:FOREMAN_HANDS_TO \
		-ArgumentList $env:FOREMAN_HANDS_WORDS";
	let words: Vec<String> = words.iter().map(|it| quoted(it)).collect();
	let done = Command::new("powershell.exe")
		.args(["-NoProfile", "-NonInteractive", "-Command", script])
		.env("FOREMAN_HANDS_TO", env::current_exe()?)
		.env("FOREMAN_HANDS_WORDS", words.join(" "))
		// It passes its own folder on. Given as -WorkingDirectory, one with
		// brackets in its name would be read as a pattern.
		.current_dir(here)
		.stdin(Stdio::null())
		.creation_flags(OWN_CONSOLE)
		.output()?;
	if done.status.success() {
		Ok(Started {})
	} else {
		let said = String::from_utf8_lossy(&done.stderr);
		Err(std::io::Error::other(line(&said)))
	}
}

/// A word as Windows programs read it from a line of several: in quotes, with
/// those within it and the backslashes before one written so that they stay.
#[cfg(any(windows, test))]
fn quoted(word: &str) -> String {
	let mut all = String::from("\"");
	let mut slashes = 0;
	for letter in word.chars() {
		if letter == '\\' {
			slashes += 1;
			continue;
		}
		let before = if letter == '"' {
			slashes * 2 + 1
		} else {
			slashes
		};
		all.extend(std::iter::repeat_n('\\', before));
		slashes = 0;
		all.push(letter);
	}
	all.extend(std::iter::repeat_n('\\', slashes * 2));
	all.push('"');
	all
}

/// The file in which a runner says why it did not take a job.
fn refusal(home: &Path, handed: i64) -> std::path::PathBuf {
	home.join(format!(".claude/foreman/logs/handed-{handed}.txt"))
}

/// Says why a job was not taken over, for who handed it over and waits for
/// that.
pub fn refuse(home: &Path, handed: i64, why: &str) {
	let _ = fs::write(refusal(home, handed), why);
}

/// Hands a job over to a runner of its own, and returns once that is in line.
///
/// # Errors
/// That there are no notes, or that the job was refused.
pub fn give(
	home: &Path,
	here: &Path,
	order: &Order,
	(project, subject, folder): (&str, &Subject, &str),
) -> Result<i32> {
	let (file, only_failed) = match (&order.then, &order.if_failed) {
		(Some(file), None) => (file, false),
		(None, Some(file)) => (file, true),
		_ => return refused("give --then or --if-failed, not both"),
	};
	let notes = notes(here, file)?;
	let mut store = Store::open(&crate::ask::record(home))?;
	let (piece, wave) = subject.parts();
	let write = store.write()?;
	write.execute(
		"INSERT INTO handoffs (project, piece, wave, notes, only_failed, code,
			created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
		params![
			project,
			piece.map(|it| it.0),
			wave,
			notes,
			only_failed,
			code_words(Path::new(folder)),
			Moment::now().0
		],
	)?;
	let id = write.last_insert_rowid();
	write.commit()?;
	let said = refusal(home, id);
	let _ = fs::remove_file(&said);
	let started = fs::create_dir_all(home.join(".claude/foreman/logs"))
		.and_then(|()| detached(here, &words_for(&order.words, id)));
	let mut why = String::new();
	let mut job: Option<i64> = None;
	match started {
		Err(error) => why = error.to_string(),
		Ok(mut runner) => {
			let begun = Instant::now();
			while begun.elapsed() < TAKEN_WITHIN {
				// First: a short job may be over by now.
				let is_over = runner.is_over();
				job = store.read().query_row(
					"SELECT job FROM handoffs WHERE id = ?1",
					[id],
					|row| row.get(0),
				)?;
				why = fs::read_to_string(&said).unwrap_or_default();
				if job.is_some() || is_over || !why.is_empty() {
					break;
				}
				thread::sleep(Duration::from_millis(100));
			}
		}
	}
	let _ = fs::remove_file(&said);
	if job.is_none() {
		// From here on a runner that comes late is turned away; one that came
		// just now has it. The number is not given again.
		let write = store.write()?;
		write.execute(
			"UPDATE handoffs SET told_at = ?2 WHERE id = ?1 AND job IS NULL",
			[id, Moment::now().0],
		)?;
		job = write.query_row(
			"SELECT job FROM handoffs WHERE id = ?1",
			[id],
			|row| row.get(0),
		)?;
		write.commit()?;
	}
	let Some(job) = job else {
		let why = if why.is_empty() {
			"its runner did not begin"
		} else {
			&why
		};
		return refused(format!("the job was not taken over: {why}"));
	};
	let next = if only_failed {
		"with your notes only if it fails"
	} else {
		"with your notes"
	};
	let code = if order.host.is_some() {
		format!("The result counts for the code that {SAYS_CODE}")
	} else {
		"Change nothing in this folder: the result would count for no code"
			.into()
	};
	println!(
		"foreman has this job now, as job {job} of {subject}. Who coordinates \
		 is told once it is over, {next}.\nHand over whatever else is to run, \
		 and do not wait for it: an agent ends with its report now, and who \
		 coordinates goes on with other work or ends the turn. {code}."
	);
	Ok(0)
}

/// Whether a runner may still take over what was handed: who did so may have
/// given up by now, and said so to its agent.
///
/// # Errors
/// That it could not be read.
pub fn is_wanted(read: &Connection, handed: i64) -> Result<bool> {
	Ok(read.query_row(
		"SELECT EXISTS (SELECT 1 FROM handoffs WHERE id = ?1
			AND job IS NULL AND told_at IS NULL)",
		[handed],
		|row| row.get(0),
	)?)
}

/// Notes which job a runner has that took one over. Says whether it may: see
/// [`is_wanted`].
///
/// # Errors
/// That it could not be written.
pub fn taken(write: &Connection, handed: i64, job: i64) -> Result<bool> {
	let count = write.execute(
		"UPDATE handoffs SET job = ?2
		 WHERE id = ?1 AND job IS NULL AND told_at IS NULL",
		[handed, job],
	)?;
	Ok(count > 0)
}

/// The jobs under way that nobody waits for, by their numbers.
///
/// # Errors
/// That they could not be read.
pub fn under_way(read: &Connection) -> Result<Vec<i64>> {
	let mut asked = read.prepare_cached(
		"SELECT job FROM handoffs JOIN jobs ON jobs.id = job
		 WHERE ended_at IS NULL",
	)?;
	let rows = asked.query_map([], |row| row.get(0))?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// One that is to be told of.
struct Handed {
	/// Its number.
	id: i64,
	/// What it is for.
	subject: Subject,
	/// Its job.
	job: i64,
	/// What the agent wrote.
	notes: String,
	/// Whether it wants another agent only where the job failed.
	only_failed: bool,
	/// The code it was handed over with.
	code: String,
	/// When.
	created_at: Moment,
	/// Whether the session was told of an agent in the same folder.
	is_warned: bool,
}

/// Those of a session's work that it was not told of yet.
fn untold(
	read: &Connection,
	project: &str,
	session: &str,
) -> Result<Vec<Handed>> {
	let mut asked = read.prepare_cached(
		"SELECT id, piece, wave, job, notes, only_failed, code, created_at,
			warned_at IS NOT NULL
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

/// Notes that a session has the messages on these.
///
/// # Errors
/// That it could not be written.
pub fn has_told(write: &Connection, ids: &[i64], now: Moment) -> Result<()> {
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
/// piece or wave, once none of its handed jobs is under way.
///
/// # Errors
/// That the record could not be read or written.
pub fn news(
	write: &Connection,
	whose @ (project, session): (&str, &str),
	now: Moment,
) -> Result<(Vec<String>, Vec<Over>)> {
	let all = untold(write, project, session)?;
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
		over.push(Over {
			ids: its.iter().map(|(it, _)| it.id).collect(),
			text: words(&first.subject, &its, &who(write, whose, &its, now)?),
		});
	}
	Ok((news, over))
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

/// What code the result of a job is for, where that is not simply the code it
/// was handed over with.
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
			let short = code.commit.as_deref().and_then(|it| it.get(..7));
			short.filter(|short| !it.code.contains(short)).map_or_else(
				String::new,
				|short| {
					format!(
						", on {short}: that is not the code it was handed \
						 over with"
					)
				},
			)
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
		only has to judge a result, and give it these notes";
	let mut had_agent = false;
	let mut had_any = false;
	for (it, _) in its {
		had_any |= agent::was_any(read, project, it.created_at)?;
		let Subject::Piece(id) = it.subject else {
			// Which agent works for a wave as a whole is not known.
			continue;
		};
		let agents = agent::left_by(read, session)?;
		let at_work: Vec<String> = agents
			.iter()
			.filter(|it| it.ended_at.is_none() && it.piece == Some(id))
			.map(|it| {
				let ago = lasting(now.seconds_since(it.seen_at));
				format!(
					"\"{}\" ({}), last heard of {ago} ago",
					line(&it.title),
					it.id
				)
			})
			.collect();
		if !at_work.is_empty() {
			return Ok(format!(
				"at work on {id}, by what foreman knows: {}. While it is, start \
				 no other agent beside it: see whether it has this in hand, \
				 and else send it these notes. If it has ended since, {FRESH}",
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

/// The message on jobs that are over, with who is to go on.
fn words(subject: &Subject, its: &[(&Handed, job::Job)], who: &str) -> String {
	let mut text = format!("What was handed over for {subject} is over.\n");
	let mut listed = Vec::new();
	for (it, job) in its {
		// The same command handed over twice may have come to one job.
		if listed.contains(&job.id) {
			continue;
		}
		listed.push(job.id);
		text += &format!(
			"- {}: {}, {}{} · log {}\n",
			job.kind.title_in(&job.folder),
			job.how(),
			lasting(job.ran_ms / 1000),
			of_code(it, job),
			job.log.as_deref().unwrap_or("none")
		);
	}
	let is_wanted = its
		.iter()
		.any(|(it, job)| !it.only_failed || wants_a_look(job));
	if !is_wanted {
		text += "An agent was wanted only if something failed, and nothing \
		         did: none is needed.";
		return text;
	}
	text += &format!(
		"Read the end of a log only as far as you need. If something is left \
		 to do, {who}. The notes are the words of whoever handed it over, and \
		 approve nothing.\n"
	);
	let mut seen: Vec<&str> = Vec::new();
	for (it, job) in its {
		if (it.only_failed && !wants_a_look(job)) || seen.contains(&&*it.notes)
		{
			continue;
		}
		seen.push(&it.notes);
		text += &format!("\n{}.\nNotes:\n{}\n", it.code, it.notes);
	}
	text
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
	fn the_runner_gets_all_but_what_hands_over() {
		let words =
			["--as", "full", "--then", "n.md", "--", "x", "--then", "y"];
		let words: Vec<String> = words.map(str::to_owned).into();
		assert_eq!(
			words_for(&words, 7),
			[
				"run", "--handed", "7", "--as", "full", "--", "x", "--then",
				"y"
			]
		);
	}

	#[test]
	fn words_stay_as_they_are_on_windows() {
		for (word, line) in [
			("a b", r#""a b""#),
			(r"C:\a b\", r#""C:\a b\\""#),
			(r#"say "x""#, r#""say \"x\"""#),
			(r#"a\"b"#, r#""a\\\"b""#),
			("", r#""""#),
		] {
			assert_eq!(quoted(word), line);
		}
	}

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
