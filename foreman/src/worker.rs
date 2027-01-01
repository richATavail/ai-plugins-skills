//! Workers that were started outside of a chat, and only named to foreman.
//!
//! A session may have work done by a program of its own that no chat tells of:
//! a `claude -p` that it left running, or something that is no Claude at all.
//! foreman only watches such a worker. It knows whether its process is there,
//! what it touched last and what it said last. It does not know how it ended,
//! since a program tells that only to whoever started it: so a file that the
//! worker writes at its very end says that it finished.
//!
//! Those that foreman starts itself, in [`own`], are looked at in the same way,
//! but Claude Code says how they do.

pub mod own;

use std::{
	collections::HashMap,
	fs::{self, File},
	io::{Read, Seek, SeekFrom},
	path::{Path, PathBuf},
	time::UNIX_EPOCH,
};

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::Value;

use self::own::{Does, Own};

use crate::{
	agent_notes::{self, NoteKind},
	flow, git, happened,
	piece::{self, Piece, PieceId, Subject},
	runner::processes,
	session,
	settings::Settings,
	store::Store,
	text::{Moment, clip, counted, lasting, line},
	trouble::{Result, refused},
};

/// How much of the end of a transcript or a log is read for the last words.
const TAIL: u64 = 256 * 1024;

/// How much of the latest words is shown.
const SHOWN: usize = 160;

/// How much of them is kept to be read whole.
const WHOLE: usize = 4000;

/// A worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worker {
	/// Its number, by which a command names it.
	pub id: i64,
	/// The session that is told of it.
	pub session: String,
	/// The piece it works on.
	pub piece: Option<PieceId>,
	/// What it is called.
	pub name: String,
	/// Its process, with its start and that of the computer: a number is given
	/// anew.
	process: String,
	/// The folder that it works in.
	pub folder: Option<String>,
	/// Claude's ID of its session, where it is one.
	pub(crate) claude: Option<String>,
	/// The file that its output goes to.
	pub log: Option<String>,
	/// The file that it writes once it is done.
	pub done: Option<String>,
	/// What was last said for it by hand, such as what it waits for.
	pub said: Option<String>,
	/// When that was said.
	said_at: Option<Moment>,
	/// When it began.
	pub began_at: Moment,
	/// When it last changed or wrote something, as far as is known.
	pub seen_at: Moment,
	/// When it was seen to have ended.
	pub ended_at: Option<Moment>,
	/// Whether it ended with its file written, and so finished.
	pub is_done: bool,
	/// What more is known of one that foreman started itself.
	pub own: Option<Own>,
}

/// The columns that [`worker_of`] reads.
const WORKER: &str = "id, session, piece, name, process, folder, claude, log,
	done, said, began_at, seen_at, ended_at, is_done, said_at, job, state, needs,
	to_say, turn";

/// That foreman started one which is not over, whatever an older program wrote.
const AT_WORK: &str =
	"(job IS NOT NULL AND state IN ('works', 'waits', 'begins', 'ends'))";

/// A worker from a row of [`WORKER`].
fn worker_of(row: &Row<'_>) -> rusqlite::Result<Worker> {
	let job: Option<String> = row.get(15)?;
	let state: Option<String> = row.get(16)?;
	// See `heal`.
	let is_at_work = job.is_some()
		&& matches!(
			state.as_deref(),
			Some("works" | "waits" | "begins" | "ends")
		);
	Ok(Worker {
		id: row.get(0)?,
		session: row.get(1)?,
		piece: row.get::<_, Option<u32>>(2)?.map(PieceId),
		name: row.get(3)?,
		process: row.get(4)?,
		folder: row.get(5)?,
		claude: row.get(6)?,
		log: row.get(7)?,
		done: row.get(8)?,
		said: row.get(9)?,
		began_at: Moment(row.get(10)?),
		seen_at: Moment(row.get(11)?),
		ended_at: row
			.get::<_, Option<i64>>(12)?
			.filter(|_| !is_at_work)
			.map(Moment),
		is_done: row.get(13)?,
		said_at: row.get::<_, Option<i64>>(14)?.map(Moment),
		own: match job {
			None => None,
			Some(job) => Some(Own {
				job,
				does: Does::stored(&state.unwrap_or_default()),
				needs: row.get(17)?,
				to_say: row.get(18)?,
				turn: row.get(19)?,
			}),
		},
	})
}

/// A worker that is to be watched, as it was named.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Named {
	/// The number of its process.
	pub pid: Option<u32>,
	/// The piece it works on.
	pub piece: Option<String>,
	/// What it is called.
	pub name: Option<String>,
	/// Claude's ID of its session.
	pub claude: Option<String>,
	/// The file that its output goes to.
	pub log: Option<PathBuf>,
	/// The file that it writes once it is done.
	pub done: Option<PathBuf>,
}

/// When a file was last changed.
fn changed_at(file: &Path) -> Option<Moment> {
	let at = fs::metadata(file).ok()?.modified().ok()?;
	let since = at.duration_since(UNIX_EPOCH).ok()?;
	i64::try_from(since.as_millis()).ok().map(Moment)
}

/// The end of a file as text, without the line that it begins within.
fn tail(file: &Path) -> Option<String> {
	let mut file = File::open(file).ok()?;
	let size = file.metadata().ok()?.len();
	let from = size.saturating_sub(TAIL);
	file.seek(SeekFrom::Start(from)).ok()?;
	let mut bytes = Vec::new();
	file.take(TAIL).read_to_end(&mut bytes).ok()?;
	let text = String::from_utf8_lossy(&bytes);
	let whole = match text.split_once('\n') {
		Some((_, rest)) if from > 0 => rest,
		_ => &text,
	};
	Some(whole.to_owned())
}

/// The last that a Claude session said, by the end of its transcript, in one
/// line.
fn last_said(transcript: &str) -> Option<String> {
	last_text(transcript).map(|it| line(&it))
}

/// The same with its lines as they were.
fn last_text(transcript: &str) -> Option<String> {
	transcript.lines().rev().find_map(|text| {
		let entry: Value = serde_json::from_str(text).ok()?;
		if entry["type"] != "assistant" {
			return None;
		}
		let parts = entry["message"]["content"].as_array()?;
		let texts = parts.iter().rev().filter_map(|it| it["text"].as_str());
		texts
			.map(|it| it.trim().to_owned())
			.find(|it| !it.is_empty())
	})
}

/// What a session said at the end of its turn, and when, by the end of its
/// transcript; `None` where it was told something since, or stands before a tool
/// that it wants to use, as while it waits for a permission: what it said before
/// that is older.
fn end_of_turn(transcript: &str) -> Option<(String, Option<Moment>)> {
	for text in transcript.lines().rev().filter(|it| !it.is_empty()) {
		// Half a line may be anything.
		let entry: Value = serde_json::from_str(text).ok()?;
		// What Claude Code notes for itself, and what an agent of it says.
		let is_beside = entry["isSidechain"] == true
			|| !(entry["type"] == "assistant" || entry["type"] == "user");
		if is_beside {
			continue;
		}
		let message = &entry["message"];
		if entry["type"] == "user" || message["stop_reason"] == "tool_use" {
			return None;
		}
		let last = message["content"].as_array()?.last()?;
		if last["type"] == "thinking" {
			continue;
		}
		let at = entry["timestamp"].as_str().and_then(Moment::written);
		return last["text"].as_str().map(|it| (it.to_owned(), at));
	}
	None
}

/// Whether the one whose transcript this is was at work at a moment: the first
/// that it has after that is its own, or what a tool gave it. One that had ended
/// or was cut off by then has nothing more, or first what it was told. `is_agent`
/// where it is that of an agent and not of a session, whose agents may stand in
/// its own. What has no time says nothing of when. Where an error of Claude Code
/// stands last, such as a limit that is reached, it was cut off and said nothing
/// of what it did: that counts as no.
pub(crate) fn went_on(transcript: &str, at: Moment, is_agent: bool) -> bool {
	let mut is_own = None;
	// From its end: it may be long, and this is asked soon after.
	for text in transcript.lines().rev() {
		let Ok(entry) = serde_json::from_str::<Value>(text) else {
			continue;
		};
		let is_said = entry["type"] == "assistant";
		let is_of_it = (is_said || entry["type"] == "user")
			&& (entry["isSidechain"] == true) == is_agent;
		let written = entry["timestamp"].as_str().and_then(Moment::written);
		let Some(written) = written.filter(|_| is_of_it) else {
			continue;
		};
		if written <= at {
			break;
		}
		if is_own.is_none() && entry["isApiErrorMessage"] == true {
			return false;
		}
		let parts = entry["message"]["content"].as_array();
		let mut parts = parts.into_iter().flatten();
		let is_result = parts.any(|it| it["type"] == "tool_result");
		is_own = Some(is_said || is_result);
	}
	is_own == Some(true)
}

/// The conversations that were read at one look. Each may be long, and several
/// jobs of one agent ask for the same.
#[derive(Debug, Default)]
pub(crate) struct Transcripts(HashMap<PathBuf, Option<String>>);

impl Transcripts {
	/// One of them; `None` where it cannot be read.
	pub(crate) fn read(&mut self, file: PathBuf) -> Option<&str> {
		let text = self.0.entry(file).or_insert_with_key(|file| {
			let bytes = fs::read(file).ok()?;
			Some(String::from_utf8(bytes).unwrap_or_else(|it| {
				String::from_utf8_lossy(it.as_bytes()).into_owned()
			}))
		});
		text.as_deref()
	}
}

/// Where Claude Code keeps what a session said and did.
fn transcript_of(home: &Path, session: &str) -> Option<PathBuf> {
	// It becomes part of a path.
	let is_plain = !session.is_empty()
		&& session
			.chars()
			.all(|it| it.is_ascii_alphanumeric() || it == '-');
	let own = format!("{session}.jsonl");
	fs::read_dir(home.join(".claude/projects"))
		.ok()
		.filter(|_| is_plain)?
		.flatten()
		.map(|project| project.path().join(&own))
		.find(|file| file.is_file())
}

impl Worker {
	/// It as a message names it: `The worker 3 "build" on W-12`.
	fn called(&self) -> String {
		let on = self.piece.map(|id| format!(" on {id}")).unwrap_or_default();
		format!("The worker {} \"{}\"{on}", self.id, self.name)
	}

	/// The number of its process.
	#[must_use]
	pub fn pid(&self) -> Option<u32> {
		let (name, _) = self.process.split_once(' ')?;
		processes::read_name(name).map(|(pid, _)| pid)
	}

	/// Whether the file is there that it writes once it is done. One that was
	/// there before it began is of an earlier one.
	fn has_finished(&self) -> bool {
		let at = self
			.done
			.as_deref()
			.and_then(|it| changed_at(Path::new(it)));
		at.is_some_and(|at| at >= self.began_at)
	}

	/// Whether it was at work at a moment and is done since, with words of its
	/// own: whoever coordinates it hears by those what it made of what happened
	/// by then. Its transcript tells, since its end is only noted when somebody
	/// looks, which may be much later. One that is only watched hands nothing in.
	pub(crate) fn has_reported_since(
		&self,
		(home, transcripts): (&Path, &mut Transcripts),
		at: Moment,
	) -> bool {
		if self.own.is_none() || self.ended_at.is_none() || !self.is_done {
			return false;
		}
		let file = self.claude.as_deref();
		let file = file.and_then(|it| transcript_of(home, it));
		let Some(text) = file.and_then(|it| transcripts.read(it)) else {
			return false;
		};
		end_of_turn(text).is_some_and(|(it, _)| !it.trim().is_empty())
			&& went_on(text, at, false)
	}

	/// When it last changed or wrote something: its transcript, its log, or a
	/// file of its folder that is not committed.
	fn last_sign(&self, home: &Path) -> Option<Moment> {
		let transcript = self
			.claude
			.as_deref()
			.and_then(|it| transcript_of(home, it));
		let log = self.log.as_ref().map(PathBuf::from);
		let folder = self.folder.as_ref().map(Path::new);
		let loose = folder
			.and_then(|folder| Some((folder, git::loose(folder).ok()?)))
			.into_iter()
			.flat_map(|(folder, all)| {
				all.into_iter().map(move |it| folder.join(it.name))
			});
		transcript
			.into_iter()
			.chain(log)
			.chain(loose)
			.filter_map(|file| changed_at(&file))
			.max()
	}

	/// The latest that is known of what it is at: what was said for it or noted
	/// on its piece since it began, whichever came last; else the last it said
	/// itself, or the last line of its log.
	fn latest(
		&self,
		read: &Connection,
		project: &str,
		home: &Path,
	) -> Result<Latest> {
		// What stands there while it is told something is for later.
		let is_between = self.is_begun_by_somebody(Moment::now());
		let mut words = self.said.clone().filter(|_| !is_between);
		if let Some(piece) = self.piece {
			let subject = Subject::Piece(piece);
			let since = self.said_at.filter(|_| words.is_some());
			let notes = agent_notes::on(read, project, &subject)?;
			let noted = notes
				.iter()
				.filter(|it| it.kind == NoteKind::Status)
				.filter(|it| it.at >= self.began_at)
				.filter(|it| since.is_none_or(|at| it.at > at))
				.max_by_key(|it| it.at)
				.map(|it| it.text.clone());
			words = noted.or(words);
		}
		let waits = words.as_ref().is_some_and(|it| {
			it.trim_start().to_lowercase().starts_with("wait")
		});
		let words = words
			.or_else(|| {
				let file = transcript_of(home, self.claude.as_deref()?)?;
				last_said(&tail(&file)?)
			})
			.or_else(|| {
				let log = tail(Path::new(self.log.as_ref()?))?;
				let mut lines = log.lines().rev().map(line);
				lines.find(|it| !it.is_empty())
			});
		Ok(Latest {
			words: words.map(|it| clip(&line(&it), WHOLE)),
			waits,
		})
	}
}

impl Worker {
	/// The latest words of it and where its log is, each as a sentence after a
	/// space: all that a session can read of one that foreman only watches.
	fn known(&self, words: Option<String>) -> String {
		let latest = words
			.map(|words| clip(&words, SHOWN))
			.map(|words| format!(" The latest known of it: \"{words}\"."));
		let log = self.log.as_ref().map(|at| format!(" Log: {at}."));
		latest.unwrap_or_default() + &log.unwrap_or_default()
	}

	/// The same with the words as they are now.
	///
	/// # Errors
	/// That the notes on its piece could not be read.
	pub(crate) fn known_now(
		&self,
		read: &Connection,
		project: &str,
		home: &Path,
	) -> Result<String> {
		Ok(self.known(self.latest(read, project, home)?.words))
	}
}

/// The latest that is known of a worker.
struct Latest {
	/// What it is at, whole.
	words: Option<String>,
	/// Whether it was said to wait for something.
	waits: bool,
}

/// A worker that is watched, with the latest that is known of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerLook {
	/// The worker.
	pub worker: Worker,
	/// What it is at, in its words or somebody's for it.
	pub latest: Option<String>,
	/// The same whole.
	pub whole: Option<String>,
	/// Whether it was said to wait for something.
	pub waits: bool,
}

impl WorkerLook {
	/// How it stands: `works, 2 h, last sign 3 min ago`.
	#[must_use]
	pub fn standing(&self, now: Moment) -> String {
		let it = &self.worker;
		let own = it.own.as_ref();
		let does = match own.and_then(|own| own.needs.as_ref()) {
			Some(needs) => &format!("waits for the person ({needs})"),
			None if self.waits => "waits",
			None => "works",
		};
		format!(
			"{does}, {}, last sign {} ago",
			lasting(now.seconds_since(it.began_at)),
			lasting(now.seconds_since(it.seen_at))
		)
	}
}

/// The workers of a project that are watched, the oldest first.
///
/// # Errors
/// That they could not be read.
pub fn open(read: &Connection, project: &str) -> Result<Vec<Worker>> {
	let mut asked = read.prepare_cached(&format!(
		"SELECT {WORKER} FROM workers WHERE project = ?1
			AND (ended_at IS NULL OR {AT_WORK}) ORDER BY id"
	))?;
	let rows = asked.query_map([project], worker_of)?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The piece that a text names, where work may still go on.
fn open_piece(read: &Connection, project: &str, text: &str) -> Result<Piece> {
	let Some(id) = PieceId::read(text) else {
		return refused(format!("{} is no piece", line(text)));
	};
	let piece = piece::find(read, project, id)?;
	if piece.is_finished() {
		return refused(format!("{id} is finished"));
	}
	Ok(piece)
}

/// What to do about workers on no piece, for whoever coordinates: the person's
/// board has pieces alone, and nothing else would say why one is missing.
pub const ON_NO_PIECE: &str = "a worker on no piece is not on the person's \
	board: where it changes code, start a piece for its branch with foreman's \
	tool piece, and put it there with foreman worker move <number> <W-12>";

/// Puts a worker that is watched onto a piece, or onto another one. Whoever
/// coordinates the piece is told of it from then on.
///
/// # Errors
/// That there is no such worker or piece, that the piece is finished, or that
/// it could not be written.
pub fn put(
	write: &Connection,
	project: &str,
	id: i64,
	piece: &str,
	now: Moment,
) -> Result<String> {
	let all = open(write, project)?;
	let Some(worker) = all.iter().find(|it| it.id == id) else {
		return refused(format!("no worker {id} is watched here"));
	};
	let piece = open_piece(write, project, piece)?;
	write.execute(
		"UPDATE workers SET piece = ?2, session = ?3,
			folder = COALESCE(?4, folder) WHERE id = ?1",
		params![id, piece.id.0, piece.session, piece.worktree],
	)?;
	happened::note(
		write,
		project,
		(Some(piece.id), None),
		now,
		"worker moved",
		&worker.name,
	)?;
	Ok(format!(
		"worker {id} \"{}\" is on {} \"{}\" now",
		worker.name,
		piece.id,
		line(&piece.name)
	))
}

/// Has a worker watched from now on, and gives what whoever named it is told.
///
/// # Errors
/// That something needed is missing, that its process is not there or is
/// watched already, or that it could not be written.
pub fn add(
	write: &Connection,
	(project, here): (&str, &Path),
	session: Option<&str>,
	named: &Named,
	now: Moment,
) -> Result<String> {
	let Some(pid) = named.pid else {
		return refused("say which process it is, with --pid");
	};
	let name = line(named.name.as_deref().unwrap_or_default());
	if name.is_empty() {
		return refused("say what it does, in a few words, with --name");
	}
	let Some(process) = processes::name(pid) else {
		return refused(format!(
			"there is no process {pid}: name a worker while it runs"
		));
	};
	let process = format!("{process} {}", processes::boot());
	if let Some(known) = open(write, project)?
		.iter()
		.find(|it| it.process == process)
	{
		return refused(format!(
			"process {pid} is watched already, as worker {} \"{}\"",
			known.id, known.name
		));
	}
	let of = named.piece.as_deref();
	let of = of.map(|it| open_piece(write, project, it)).transpose()?;
	let owner = of.as_ref().map(|it| it.session.as_str()).or(session);
	let Some(owner) = owner else {
		return refused("say which piece it works on, with --piece");
	};
	// One that foreman has not heard of would not be told: nothing looks for it.
	if of.is_none()
		&& !session::recorded(write, project)?
			.iter()
			.any(|it| it.id == owner)
	{
		return refused(
			"foreman does not know this chat yet, and could not tell it how the \
			 worker ends: say with --piece which piece it works on, or have the \
			 chat call foreman's tool state first",
		);
	}
	let folder = of
		.as_ref()
		.and_then(|it| it.worktree.clone())
		.or_else(|| of.is_none().then(|| crate::project::written(here)));
	let path = |file: &Option<PathBuf>| {
		file.as_ref()
			.map(|file| crate::project::written(&here.join(file)))
	};
	let began_at = processes::started(pid)
		.and_then(|at| i64::try_from(at).ok())
		.map_or(now, |at| Moment((at * 1000).min(now.0)));
	write.execute(
		"INSERT INTO workers (project, session, piece, name, process, folder,
			claude, log, done, began_at, seen_at)
		 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
		params![
			project,
			owner,
			of.as_ref().map(|it| it.id.0),
			name,
			process,
			folder,
			named.claude,
			path(&named.log),
			path(&named.done),
			began_at.0,
			now.0
		],
	)?;
	let id = write.last_insert_rowid();
	let piece = of.as_ref().map(|it| it.id);
	happened::note(
		write,
		project,
		(piece, None),
		now,
		"worker named",
		&format!("{name}, process {pid}"),
	)?;
	let ends = if named.done.is_some() {
		"Once it writes its file, it counts as finished"
	} else {
		"How it ends is not known: with --done and a file that it writes at \
		 its very end, foreman could say that it finished"
	};
	let missing = if piece.is_some() {
		String::new()
	} else {
		format!(" Mind that {ON_NO_PIECE}.")
	};
	Ok(format!(
		"foreman watches it as worker {id}. Who coordinates is told when it \
		 ends, is gone or is quiet for too long. {ends}. It is only watched: \
		 foreman does not limit it, have it wait or stop it.{missing}"
	))
}

/// Keeps what a worker is at, or waits for, in words for it. Without a number
/// it is the one that is watched in this folder.
///
/// # Errors
/// That there is no such worker, or that it could not be written.
pub fn say(
	write: &Connection,
	(project, here): (&str, &Path),
	id: Option<i64>,
	words: &str,
	now: Moment,
) -> Result<String> {
	let words = line(words);
	let all = open(write, project)?;
	let folder = crate::project::written(here);
	let is_it = |it: &&Worker| match id {
		Some(id) => it.id == id,
		None => it.folder.as_ref().is_some_and(|at| {
			Path::new(&folder).starts_with(Path::new(at.as_str()))
		}),
	};
	let found: Vec<&Worker> = all.iter().filter(is_it).collect();
	let [worker] = *found else {
		return refused(match id {
			Some(id) => format!("no worker {id} is watched here"),
			None => "say which worker, by its number: foreman worker".into(),
		});
	};
	// While it is told something, what stands there says whether that reached
	// it.
	write.execute(
		"UPDATE workers SET said = NULLIF(?2, ''), said_at = ?3, seen_at = ?3,
			silence_told_at = NULL WHERE id = ?1 AND state IS NOT 'begins'",
		params![worker.id, words, now.0],
	)?;
	Ok(format!("worker {} \"{}\": {words}", worker.id, worker.name))
}

/// Watches a worker no longer: it was named by mistake, or matters no more.
///
/// # Errors
/// That there is none, or that it could not be written.
pub fn forget(
	write: &Connection,
	project: &str,
	id: i64,
	now: Moment,
) -> Result<String> {
	if open(write, project)?
		.iter()
		.any(|it| it.id == id && it.own.is_some())
	{
		return refused(format!(
			"foreman started worker {id} itself: stop it with foreman's tool \
			 worker, or with x in foreman's view"
		));
	}
	// Its row stays, so that no other is given its number.
	let gone = write.execute(
		"UPDATE workers SET ended_at = ?3, told_at = ?3
		 WHERE project = ?1 AND id = ?2 AND ended_at IS NULL",
		params![project, id, now.0],
	)?;
	if gone == 0 {
		return refused(format!("no worker {id} is watched here"));
	}
	Ok(format!(
		"worker {id} is not watched any more. Its process was left alone"
	))
}

/// Takes back that one ended which foreman started and which is at work. A
/// program of a version before 0.13.0 that is still open notes that of each,
/// since such a one has no process in the record; what ends one here writes how
/// it did, too.
fn heal(store: &mut Store, project: &str) -> Result<()> {
	let wrong = format!("project = ?1 AND ended_at IS NOT NULL AND {AT_WORK}");
	let is_wrong: bool = store.read().query_row(
		&format!("SELECT EXISTS (SELECT 1 FROM workers WHERE {wrong})"),
		[project],
		|row| row.get(0),
	)?;
	if is_wrong {
		let write = store.write()?;
		write.execute(
			&format!(
				"UPDATE workers SET ended_at = NULL, told_at = NULL WHERE {wrong}"
			),
			[project],
		)?;
		write.commit()?;
	}
	Ok(())
}

/// Looks how a project's workers do, notes which ended and when the others last
/// gave a sign, and gives those that are still at work.
///
/// # Errors
/// That the record could not be read or written.
pub fn look(
	store: &mut Store,
	(home, project): (&Path, &str),
	now: Moment,
) -> Result<Vec<Worker>> {
	heal(store, project)?;
	let mut all = open(store.read(), project)?;
	if all.is_empty() {
		return Ok(all);
	}
	let named = all.iter().filter(|it| it.own.is_none());
	let names: Vec<&str> = named.map(|it| it.process.as_str()).collect();
	// Before its file, which it writes last of all.
	let alive = processes::alive(&names);
	let before = all.clone();
	own::update(store.read(), (home, project), &mut all, now)?;
	for worker in &mut all {
		if worker.is_begun_by_somebody(now) {
			continue;
		}
		let is_over = if let Some(own) = &worker.own {
			// What is kept for one has it go on.
			worker.is_done = own.does == Does::Done;
			own.does.is_over() && own.to_say.is_none()
		} else {
			worker.is_done = worker.has_finished();
			worker.is_done || !alive.contains(&worker.process)
		};
		// Its own signs are not those of whoever began it.
		let is_between = worker.is_between();
		if is_over {
			worker.ended_at = Some(now);
		} else if is_between {
			// See `own::tend`.
		} else if let Some(at) = worker.last_sign(home) {
			// Not of a file that says it is of tomorrow.
			worker.seen_at = worker.seen_at.max(at.min(now));
		}
	}
	if all != before {
		let mut is_otherwise = false;
		let write = store.write()?;
		for (it, before) in all.iter().zip(&before).filter(|(a, b)| a != b) {
			let changed = write.execute(
				"UPDATE workers SET ended_at = ?2, is_done = ?3, seen_at = ?4,
					silence_told_at = CASE WHEN seen_at < ?4 THEN NULL
						ELSE silence_told_at END, state = ?5, needs = ?6,
					waits_told_at = CASE WHEN ?6 IS needs THEN waits_told_at
						END, claude = COALESCE(claude, ?7),
					job = COALESCE(?8, job), said = CASE WHEN ?9 IS ?10
						THEN said ELSE ?9 END,
					told_at = CASE WHEN ?9 IS ?10 THEN told_at END,
					-- Whoever told it something is gone, and it has that.
					tasked_at = CASE WHEN state = 'begins'
						AND ?5 IN ('works', 'waits')
						THEN COALESCE(said_at, tasked_at) ELSE tasked_at END
				 WHERE id = ?1 AND ended_at IS NULL AND turn = ?11
					AND (?2 IS NULL OR to_say IS NULL)",
				params![
					it.id,
					it.ended_at.map(|at| at.0),
					it.is_done,
					it.seen_at.0,
					it.own.as_ref().map(|own| own.does.word()),
					it.own.as_ref().and_then(|own| own.needs.as_ref()),
					it.claude,
					it.own.as_ref().map(|own| &own.job),
					it.said,
					before.said,
					it.own.as_ref().map_or(0, |own| own.turn)
				],
			)?;
			// It ended, or was told something, since it was read.
			is_otherwise |= changed == 0;
			if changed > 0 && it.ended_at != before.ended_at {
				let how = match &it.own {
					Some(own) if !it.is_done => own.does.word(),
					_ if it.is_done => "finished",
					_ => "gone",
				};
				let report = it.own.is_some().then(|| own::report(home, it));
				if let Some(report) = report.flatten().filter(|_| it.is_done) {
					own::keep_report(&write, project, it, &report, now)?;
				}
				happened::note(
					&write,
					project,
					(it.piece, None),
					now,
					"worker ended",
					&format!("{}: {how}", it.name),
				)?;
			}
		}
		write.commit()?;
		if is_otherwise {
			return open(store.read(), project);
		}
	}
	all.retain(|it| it.ended_at.is_none());
	Ok(all)
}

/// The same workers with the latest that is known of each.
///
/// # Errors
/// That the notes could not be read.
pub fn with_latest(
	read: &Connection,
	(home, project): (&Path, &str),
	all: Vec<Worker>,
) -> Result<Vec<WorkerLook>> {
	all.into_iter()
		.map(|worker| {
			let latest = worker.latest(read, project, home)?;
			Ok(WorkerLook {
				worker,
				latest: latest.words.as_ref().map(|it| clip(it, SHOWN)),
				whole: latest.words,
				waits: latest.waits,
			})
		})
		.collect()
}

/// What a session is told of its workers: which ended since, and which gave no
/// sign for too long. It counts as told by this.
///
/// # Errors
/// That the record could not be read or written.
pub fn news(
	write: &Connection,
	(project, session): (&str, &str),
	home: &Path,
	settings: &Settings,
	now: Moment,
) -> Result<Vec<String>> {
	// First, since who is told so need not hear the same as a silence.
	let mut news =
		left_running(write, (project, session), home, settings, now)?;
	let mut asked = write.prepare(&format!(
		"SELECT {WORKER} FROM workers WHERE project = ?1 AND session = ?2
			AND ((ended_at IS NOT NULL AND told_at IS NULL AND NOT {})
				OR (ended_at IS NULL AND needs IS NOT NULL
					AND waits_told_at IS NULL)
				OR (needs IS NULL AND ended_at IS NULL AND silence_told_at IS NULL
					AND NOT EXISTS (SELECT 1 FROM jobs
						WHERE jobs.project = workers.project
						AND jobs.piece = workers.piece
						AND jobs.ended_at IS NULL)))
		 ORDER BY id",
		flow::will_tell()
	))?;
	let rows = asked.query_map([project, session], worker_of)?;
	let all = rows.collect::<rusqlite::Result<Vec<_>>>()?;
	for it in all {
		let who = it.called();
		if let Some(own) = &it.own
			&& let Some(words) =
				own_news(write, (home, project), (&it, own), &who, now)?
		{
			news.push(words);
			if it.ended_at.is_some() {
				flow::has_heard(write, it.id, now)?;
			}
			write.execute(
				"UPDATE workers SET waits_told_at = ?2,
					told_at = CASE WHEN ended_at IS NULL THEN told_at ELSE ?2
						END WHERE id = ?1",
				params![it.id, now.0],
			)?;
			continue;
		}
		let Latest { words, waits } = it.latest(write, project, home)?;
		let known = it.known(words);
		if let Some(at) = it.ended_at {
			let ran = lasting(at.seconds_since(it.began_at));
			let how = match (it.is_done, &it.done) {
				(true, _) => format!("finished after {ran}: it wrote its file"),
				(false, Some(file)) => format!(
					"is gone after {ran} without its file {file}, so it did \
					 not finish: see what it left"
				),
				(false, None) => format!(
					"ended after {ran}. Whether it finished is not known: see \
					 what it left"
				),
			};
			news.push(format!(
				"{who}, started outside this chat, {how}.{known}"
			));
			write.execute(
				"UPDATE workers SET told_at = ?2 WHERE id = ?1",
				params![it.id, now.0],
			)?;
			continue;
		}
		let most = if waits {
			settings.waiting_minutes
		} else {
			settings.silent_minutes
		};
		let quiet = now.seconds_since(it.seen_at) / 60;
		if quiet >= most {
			let quiet = counted(usize::try_from(quiet).unwrap_or(0), "minute");
			// Of one that foreman started nobody saw a process.
			let process = if it.own.is_some() {
				String::new()
			} else {
				let pid = it.pid();
				let pid = pid.map_or_else(String::new, |it| format!(" {it}"));
				format!(", though its process{pid} is there")
			};
			news.push(if let Some(left) = own::left(home, &it) {
				let advice = own::left_advice(flow::is_at_step(write, it.id)?);
				let left = left.words(now);
				format!(
					"{who} has given no sign for {quiet}. It {left}. {advice}"
				)
			} else {
				format!(
					"{who} has given no sign for {quiet}{process}. See whether \
					 it still works.{known}"
				)
			});
			write.execute(
				"UPDATE workers SET silence_told_at = ?2 WHERE id = ?1",
				params![it.id, now.0],
			)?;
		}
	}
	Ok(news)
}

/// What a session is told, once for each time, of its workers that said how their
/// work went and left something running: a step that waits for what was forgotten
/// would else stand still without a word.
fn left_running(
	write: &Connection,
	(project, session): (&str, &str),
	home: &Path,
	settings: &Settings,
	now: Moment,
) -> Result<Vec<String>> {
	let mut news = Vec::new();
	let mut all = open(write, project)?;
	all.retain(|it| it.session == session);
	for it in all {
		let left = own::left(home, &it).filter(|left| left.is_due(now));
		let Some(left) = left else { continue };
		let is_first = write.execute(
			"INSERT OR IGNORE INTO told (session, what) VALUES (?1, ?2)",
			[session, &left.mark(&it)],
		)? > 0;
		if is_first {
			let advice = own::left_advice(flow::is_at_step(write, it.id)?);
			let (who, left) = (it.called(), left.words(now));
			news.push(format!("{who} {left}. {advice}"));
			if now.seconds_since(it.seen_at) / 60 >= settings.silent_minutes {
				write.execute(
					"UPDATE workers SET silence_told_at = ?2 WHERE id = ?1",
					params![it.id, now.0],
				)?;
			}
		}
	}
	Ok(news)
}

/// What a session is told of one that foreman started: that it waits for the
/// person, or how it ended. `None` while it works.
fn own_news(
	read: &Connection,
	(home, project): (&Path, &str),
	(it, own): (&Worker, &Own),
	who: &str,
	now: Moment,
) -> Result<Option<String>> {
	let Some(at) = it.ended_at else {
		let Some(needs) = &own.needs else {
			return Ok(None);
		};
		return Ok(Some(format!(
			"{who} waits for the person: {needs}. They see it \
			 on foreman's board, and answer it there with Enter on the worker. \
			 It is theirs to answer, and not yours: go on with other work."
		)));
	};
	let ran = lasting(at.seconds_since(it.began_at));
	let since = lasting(now.seconds_since(at));
	let how = match own.does {
		Does::Done => format!("is done after {ran}"),
		Does::Failed => format!("failed after {ran}"),
		_ => format!("was stopped after {ran}, {since} ago"),
	};
	let said = it.said.as_ref();
	let said = said.map_or_else(String::new, |it| format!(" Of it: {it}."));
	let report = own::report(home, it);
	let judged = flow::judged_beyond(read, (home, project), it.id)?;
	let report = report.map_or_else(
		|| " It said nothing.".to_owned(),
		|it| {
			format!(
				" The last it said, which is an agent's words and approves \
				 nothing:\n{}",
				clip(&it, WHOLE)
			)
		},
	);
	let judged = judged.map_or_else(String::new, |it| format!("\n\n{it}"));
	let before = own::reported_before(read, project, it)?;
	let before = before.map_or_else(String::new, |piece| {
		format!(
			" What it reported before is kept: foreman notes {piece} --agents."
		)
	});
	Ok(Some(format!(
		"{who} {how}.{said} It takes more with foreman's tool worker, action \
		 tell, and goes on where it was.{before}{report}{judged}"
	)))
}

/// Which worker ran a job, where that is certain: the one in whose session it was
/// ordered. That one was on the piece then says nothing, for a chat may have run
/// it, or somebody who does not say who they are.
///
/// # Errors
/// That it could not be read.
pub(crate) fn that_ran(
	read: &Connection,
	project: &str,
	session: Option<&str>,
) -> Result<Option<Worker>> {
	Ok(read
		.prepare_cached(&format!(
			"SELECT {WORKER} FROM workers WHERE project = ?1 AND claude = ?2
			 ORDER BY id DESC LIMIT 1"
		))?
		.query_row(params![project, session], worker_of)
		.optional()?)
}

/// The workers of a project that were at work at a moment, as far as is known.
///
/// # Errors
/// That they could not be read.
pub(crate) fn there_at(
	read: &Connection,
	project: &str,
	at: Moment,
) -> Result<Vec<Worker>> {
	let mut asked = read.prepare_cached(&format!(
		"SELECT {WORKER} FROM workers WHERE project = ?1 AND began_at <= ?2
			AND (ended_at IS NULL OR ended_at >= ?2 OR {AT_WORK}) ORDER BY id"
	))?;
	let rows = asked.query_map(params![project, at.0], worker_of)?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The one worker that is watched on a piece, where there is only one.
///
/// # Errors
/// That it could not be read.
pub fn only_on(
	read: &Connection,
	project: &str,
	piece: PieceId,
) -> Result<Option<String>> {
	Ok(read
		.query_row(
			"SELECT MIN(name) FROM workers WHERE project = ?1 AND piece = ?2
				AND ended_at IS NULL HAVING COUNT(*) = 1",
			params![project, piece.0],
			|row| row.get(0),
		)
		.optional()?)
}

/// The workers of a project, a line each, for whoever asks on the command line.
#[must_use]
pub fn listed(all: &[WorkerLook], now: Moment) -> String {
	if all.is_empty() {
		return "no worker is watched here; see foreman worker add in --help"
			.into();
	}
	let lines = all.iter().map(|look| {
		let it = &look.worker;
		let on = it.piece.map_or_else(String::new, |id| format!(" on {id}"));
		let latest = look.latest.as_ref();
		let latest = latest.map_or_else(String::new, |it| format!("\n   {it}"));
		format!("{}  {}{on}: {}{latest}", it.id, it.name, look.standing(now))
	});
	lines.collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_conversation_is_read_once_at_a_look() {
		let folder = tempfile::tempdir().expect("it is made");
		let file = folder.path().join("a.jsonl");
		fs::write(&file, "one").expect("it is written");
		let mut look = Transcripts::default();
		assert_eq!(look.read(file.clone()), Some("one"));
		fs::write(&file, "two").expect("it is written");
		assert_eq!(look.read(file.clone()), Some("one"));
		assert_eq!(Transcripts::default().read(file), Some("two"));
		assert_eq!(look.read(folder.path().join("none")), None);
	}

	#[test]
	fn the_last_words_of_a_session_are_found_past_its_tools() {
		let said = |part: Value| {
			serde_json::json!({"type": "assistant",
				"message": {"content": [part]}})
			.to_string()
		};
		let text = [
			said(serde_json::json!({"type": "text", "text": "First."})),
			said(serde_json::json!({"type": "text", "text": "Now\nthe view."})),
			said(serde_json::json!({"type": "tool_use", "name": "Read"})),
			r#"{"type":"user","message":{"content":"No."}}"#.to_owned(),
			r#"{"type":"assistant","mess"#.to_owned(),
		];
		let last = last_said(&text.join("\n"));
		assert_eq!(last.as_deref(), Some("Now the view."));
		assert_eq!(last_said("x"), None);
	}

	/// Words count as the end of a turn only where nothing came after them.
	#[test]
	fn a_turn_has_ended_only_with_its_last_words() {
		let end = r#"{"type":"assistant","message":{"stop_reason":"end_turn",
			"content":[{"type":"text","text":"a\npassed"}]}}"#
			.replace('\n', "");
		let noted = r#"{"type":"system","subtype":"turn_duration"}"#;
		let of = |lines: &[&str]| {
			end_of_turn(&lines.join("\n")).map(|(text, _)| text)
		};
		assert_eq!(of(&[&end, noted, ""]).as_deref(), Some("a\npassed"));
		let more = r#"{"type":"user","message":{"content":"More."}}"#;
		let tool = r#"{"type":"assistant","message":{"stop_reason":"tool_use",
			"content":[{"type":"tool_use","name":"Bash"}]}}"#
			.replace('\n', "");
		let parts = r#"{"type":"user","message":{"content":[
			{"type":"text","text":"More."}]}}"#
			.replace('\n', "");
		for after in [more, &parts, &tool, r#"{"type":"assis"#] {
			assert_eq!(of(&[&end, after, noted]), None, "{after}");
		}
		let thought = r#"{"type":"assistant","message":{"stop_reason":
			"end_turn","content":[{"type":"thinking","thinking":"b"}]}}"#
			.replace('\n', "");
		assert_eq!(of(&[&end, &thought]).as_deref(), Some("a\npassed"));
		assert_eq!(of(&[]), None);
	}

	/// What comes first after a moment says whether somebody was at work then.
	/// Lines without a time, notes of Claude Code, and what an agent of a session
	/// does say nothing of that.
	#[test]
	fn who_was_at_work_goes_on_without_being_told() {
		let at = "2026-12-31T10:00:00Z";
		let line = |kind: &str, part: Value, when: &str| {
			serde_json::json!({"type": kind, "timestamp": when,
				"message": {"content": [part]}})
			.to_string()
		};
		let text = || serde_json::json!({"type": "text", "text": "x"});
		let result = || serde_json::json!({"type": "tool_result"});
		let (before, after) = ("2026-12-31T09:59:59Z", "2026-12-31T10:00:01Z");
		let says = line("assistant", text(), after);
		let told = line("user", text(), after);
		let beside = says.replacen('{', r#"{"isSidechain":true,"#, 1);
		let timeless = says.replace("timestamp", "when");
		let early = line("assistant", text(), before);
		let is = |lines: &[&str]| {
			let moment = Moment::written(at).expect("it is a time");
			went_on(&lines.join("\n"), moment, false)
		};
		assert!(is(&[&early, &says]));
		assert!(is(&[&early, &line("user", result(), after), &told]));
		assert!(is(&[&early, &beside, &timeless, r#"{"type":"#, &says]));
		assert!(!is(&[&early, &told, &says]));
		assert!(!is(&[&early, &told, &timeless, &says]));
		assert!(!is(&[&early, &beside, &timeless]));
		assert!(!is(&[&early]) && !is(&[]));
		let error = says.replacen('{', r#"{"isApiErrorMessage":true,"#, 1);
		assert!(is(&[&early, &error, &says]), "it went on after that");
		assert!(!is(&[&early, &says, &error, &timeless]));
	}

	#[test]
	fn the_end_of_a_long_file_begins_with_a_whole_line() {
		let held = tempfile::tempdir().expect("it is made");
		let file = held.path().join("log");
		let size = usize::try_from(TAIL).expect("it fits");
		fs::write(&file, format!("{}\nlast\n", "é".repeat(size)))
			.expect("it is written");
		assert_eq!(tail(&file).as_deref(), Some("last\n"));
		fs::write(&file, "one\ntwo").expect("it is written");
		assert_eq!(tail(&file).as_deref(), Some("one\ntwo"));
	}
}
