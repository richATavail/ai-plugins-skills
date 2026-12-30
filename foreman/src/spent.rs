//! What every chat with Claude on this computer used, from the files that
//! Claude Code keeps of them.
//!
//! foreman's own record knows the cost of a chat only from the day it was there
//! on, and only of chats that it watches. Claude Code writes a file of each, and
//! one of each agent, in which every answer has its time, its model and its
//! tokens. Those are read here, with which kind of agent it was, and the price
//! is worked out by the public list. Nothing of what was said is kept. Of an agent's
//! name and task it is only looked whether they are those of a reviewer.
//!
//! The files are gone after some weeks, and there may be gigabytes of them. So
//! the sums are kept in a file of their own beside the record, with how far each
//! file was read. That takes no turn from what is at work, which writes to the
//! record.
//!
//! Compactions and the small requests that Claude Code makes on the side are no
//! answers in these files. But as a chat ends, its own total is written there:
//! what that has more is kept as the rest. It also has what each model used and
//! cost, which tells the prices of a company that pays others than the public
//! ones.

mod prices;
pub mod sums;

use std::{
	collections::{BTreeMap, HashMap},
	fs::{self, File},
	io::{BufRead, BufReader, Seek, SeekFrom},
	path::{Path, PathBuf},
	time::{Duration, Instant, SystemTime},
};

use memchr::memmem::Finder;
use rusqlite::{
	Connection, ErrorCode, OpenFlags, OptionalExtension, Transaction,
	TransactionBehavior, params,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::{
	agent, project,
	text::Moment,
	trouble::{Result, Trouble},
};

use prices::Usage;

/// The file with the sums, in the person's folder.
const FILE: &str = ".claude/foreman/spent.db";

/// Where Claude Code keeps its files of chats.
const CHATS: &str = ".claude/projects";

/// How much of a file is read before what it came to is written down.
const AT_ONCE: u64 = 32 * 1024 * 1024;

/// For how long another program that reads the same is waited for.
const PATIENCE: Duration = Duration::from_millis(100);

/// How long a session's own look goes on at most, which somebody may wait for.
const GLANCE: Duration = Duration::from_millis(150);

/// How long the sums are taken as they are by such a look, in milliseconds.
const FRESH: i64 = 60_000;

/// Until when a total holds after which nothing came yet.
const OPEN: i64 = i64::MAX;

/// The form of the file.
const VERSION: i64 = 1;

/// The tables. Amounts are in billionths of a dollar, by the public prices but
/// for `rest` and `elsewhere`, which are what was paid.
///
/// A chat that goes on another begins with a copy of that. Its answers count for
/// one of the two, and `copies` says until when the other has them too, and with
/// `is_back` the same of the one that they count for; `elsewhere` is what those
/// cost. A total is from after the answer of `since`,
/// and holds until `at`: the next answer, or [`OPEN`] while there is none.
const SCHEMA: &str = "
CREATE TABLE looked (at INTEGER NOT NULL);
CREATE TABLE files (
  path TEXT PRIMARY KEY,
  read INTEGER NOT NULL,
  size INTEGER NOT NULL
);
CREATE TABLE chats (
  id TEXT PRIMARY KEY,
  project TEXT NOT NULL,
  is_own INTEGER NOT NULL,
  began_at INTEGER NOT NULL,
  rest INTEGER NOT NULL DEFAULT 0,
  is_dearer INTEGER NOT NULL DEFAULT 0,
  elsewhere INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE copies (
  chat TEXT NOT NULL,
  of TEXT NOT NULL,
  until INTEGER NOT NULL,
  is_back INTEGER NOT NULL,
  PRIMARY KEY (chat, of)
);
CREATE TABLE agents (
  id TEXT PRIMARY KEY,
  kind TEXT,
  parent TEXT,
  is_review INTEGER NOT NULL
);
CREATE TABLE spent (
  id INTEGER PRIMARY KEY,
  chat TEXT NOT NULL,
  agent TEXT NOT NULL,
  day TEXT NOT NULL,
  model TEXT NOT NULL,
  amount INTEGER NOT NULL,
  tokens INTEGER NOT NULL,
  is_guess INTEGER NOT NULL,
  UNIQUE (chat, agent, day, model)
);
CREATE TABLE answers (
  id INTEGER PRIMARY KEY,
  spent INTEGER NOT NULL,
  at INTEGER NOT NULL,
  amount INTEGER NOT NULL,
  tokens INTEGER NOT NULL
);
CREATE INDEX answers_of ON answers (spent);
CREATE TABLE totals (
  chat TEXT NOT NULL,
  since INTEGER NOT NULL,
  at INTEGER NOT NULL,
  amount INTEGER NOT NULL,
  is_new INTEGER NOT NULL DEFAULT 1,
  UNIQUE (chat, at)
);
CREATE TABLE ratios (
  model TEXT PRIMARY KEY,
  ratio REAL NOT NULL,
  at INTEGER NOT NULL
);
PRAGMA user_version = 1;
";

/// How far the files were read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
	/// How many bytes were read of them.
	pub read: u64,
	/// How many there are.
	pub all: u64,
	/// Whether nothing is left for now.
	pub is_done: bool,
}

/// A file of a chat, or of one of its agents.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Source {
	/// Where it is.
	path: PathBuf,
	/// How large it is.
	size: u64,
	/// When it was made, or last written to where that is not known.
	made: SystemTime,
	/// Claude Code's ID of the chat.
	chat: String,
	/// That of the agent; empty where it is the chat's own.
	agent: String,
}

/// What an assistant's line, or that of a chat's total, says that is read here.
/// All else is passed over unread.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Line {
	/// What kind of line it is.
	#[serde(rename = "type")]
	kind: Option<String>,
	/// When it was written, as ISO 8601.
	timestamp: Option<String>,
	/// The folder that the chat was in.
	cwd: Option<String>,
	/// The answer.
	message: Option<Answer>,
	/// What the chat cost all in all, in dollars.
	#[serde(rename = "totalCostUSD")]
	total: Option<f64>,
	/// Whether Claude Code itself did not know what a model costs.
	#[serde(default)]
	has_unknown_model_cost: bool,
	/// The same by model.
	model_usage: Option<BTreeMap<String, OfModel>>,
}

/// An answer, without its words.
#[derive(Debug, Deserialize)]
struct Answer {
	/// The API's ID of it. A line is written for each part of an answer, all with
	/// the same one.
	id: Option<String>,
	/// The model.
	model: Option<String>,
	/// What it used.
	usage: Option<Usage>,
}

/// What a chat used of one model by its end.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[derive(Default)]
struct OfModel {
	/// Tokens that went in past the cache.
	input_tokens: u64,
	/// Those that came out.
	output_tokens: u64,
	/// Those read from the cache.
	cache_read_input_tokens: u64,
	/// Those written to it.
	cache_creation_input_tokens: u64,
	/// Those of them that are kept for an hour; older versions do not say.
	cache_creation_ephemeral1h_input_tokens: Option<u64>,
	/// How often the web was searched.
	web_search_requests: u64,
	/// What it cost, in dollars.
	#[serde(rename = "costUSD")]
	cost: f64,
}

/// What Claude Code says of an agent beside its file.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct About {
	/// Its type, `general-purpose`.
	agent_type: Option<String>,
	/// What it was called as it was started, `Review of the storage`.
	description: Option<String>,
	/// The agent that started it, where that was not the chat.
	parent_agent_id: Option<String>,
}

/// Whether an agent's name is that of a reviewer: it speaks of a review, and
/// not of what comes after one, such as mending what that found.
fn is_named_reviewer(name: &str) -> bool {
	let name = name.to_lowercase();
	let words = name.split(|it: char| !it.is_alphanumeric());
	for word in words {
		match word {
			"review" | "reviewer" | "reviewers" | "reviewing" => return true,
			"after" | "from" | "mend" | "fix" | "fixes" | "address"
			| "findings" => return false,
			_ => {}
		}
	}
	false
}

/// The first line of an agent's file, which has its task.
#[derive(Debug, Deserialize)]
struct First {
	/// The message.
	message: Option<Task>,
}

/// The task.
#[derive(Debug, Deserialize)]
struct Task {
	/// A text, or parts of one.
	content: Option<serde_json::Value>,
}

/// So many dollars in billionths; none where that is no amount.
fn billionths(dollars: f64) -> i64 {
	let is_amount = dollars.is_finite() && (0.0..1e9).contains(&dollars);
	let whole = if is_amount { dollars * 1e9 } else { 0.0 };
	// Through its digits, for a cast would hide what does not fit.
	format!("{whole:.0}").parse().unwrap_or(0)
}

/// The moment that a line says.
fn moment(text: Option<&str>) -> Option<Moment> {
	let at: jiff::Timestamp = text?.parse().ok()?;
	Some(Moment(at.as_millisecond()))
}

/// The number that an answer is known by.
fn number(id: &str) -> i64 {
	let hash = Sha256::digest(id.as_bytes());
	let mut first = [0; 8];
	first.copy_from_slice(&hash[..8]);
	i64::from_le_bytes(first)
}

/// The project that a chat's folder is in. Of one that is gone, as a worktree
/// that was removed, the nearest folder above it that is there says it, if that
/// is in a repository.
fn project_of(folder: &str) -> String {
	let path = Path::new(folder);
	let there = path.ancestors().find(|it| it.is_dir());
	let is_whole = there == Some(path);
	let is_in_one = |at: &&Path| {
		is_whole || at.ancestors().any(|it| it.join(".git").exists())
	};
	there
		.filter(is_in_one)
		.and_then(|at| project::of(at).ok())
		.unwrap_or_else(|| project::written(path))
}

/// Adds the files of agents in a folder, and in those below it.
fn agents_in(folder: &Path, chat: &str, depth: usize, all: &mut Vec<Source>) {
	for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
		let path = entry.path();
		let Ok(kind) = entry.file_type() else {
			continue;
		};
		if kind.is_dir() && depth > 0 {
			agents_in(&path, chat, depth - 1, all);
		} else if let Some(name) = stem(&path) {
			let agent = name.strip_prefix("agent-").unwrap_or(&name);
			add(&entry, path.clone(), (chat, agent), all);
		}
	}
}

/// The name of a chat's or an agent's file without its ending; `None` for
/// another file.
fn stem(path: &Path) -> Option<String> {
	path.extension().filter(|it| it.to_str() == Some("jsonl"))?;
	Some(path.file_stem()?.to_str()?.to_owned())
}

/// Adds one file.
fn add(
	entry: &fs::DirEntry,
	path: PathBuf,
	(chat, agent): (&str, &str),
	all: &mut Vec<Source>,
) {
	if let Ok(about) = entry.metadata()
		&& about.is_file()
	{
		all.push(Source {
			size: about.len(),
			made: made(&path, &about),
			chat: chat.to_owned(),
			agent: agent.to_owned(),
			path,
		});
	}
}

/// When a file was made, or else when it was last changed. Linux is asked by
/// itself: Rust does not know of the call in a program that is built with musl,
/// as the released one is.
fn made(path: &Path, about: &fs::Metadata) -> SystemTime {
	#[cfg(target_os = "linux")]
	if let Some(at) = made_on_linux(path) {
		return at;
	}
	#[cfg(not(target_os = "linux"))]
	let _ = path;
	let made = about.created().or_else(|_| about.modified());
	made.unwrap_or(SystemTime::UNIX_EPOCH)
}

/// When Linux says that a file was made; `None` where its disk does not keep
/// that.
#[cfg(target_os = "linux")]
fn made_on_linux(path: &Path) -> Option<SystemTime> {
	use rustix::fs::{AtFlags, CWD, StatxFlags, statx};
	let about = statx(CWD, path, AtFlags::empty(), StatxFlags::BTIME).ok()?;
	if about.stx_mask & StatxFlags::BTIME.bits() == 0 {
		return None;
	}
	let since = Duration::new(
		u64::try_from(about.stx_btime.tv_sec).ok()?,
		about.stx_btime.tv_nsec,
	);
	SystemTime::UNIX_EPOCH.checked_add(since)
}

/// All files of chats and their agents, those first that were made longest
/// ago: a chat that goes on another begins with a copy of that, which
/// is to count for the first.
fn sources(home: &Path) -> Vec<Source> {
	let mut all = Vec::new();
	let folders = fs::read_dir(home.join(CHATS));
	for folder in folders.into_iter().flatten().flatten() {
		let inside = fs::read_dir(folder.path());
		for entry in inside.into_iter().flatten().flatten() {
			let path = entry.path();
			if let Some(chat) = stem(&path) {
				add(&entry, path, (&chat, ""), &mut all);
			} else if let Some(chat) =
				path.file_name().and_then(|it| it.to_str())
			{
				agents_in(&path.join("subagents"), chat, 3, &mut all);
			}
		}
	}
	all.sort_by(|a, b| (a.made, &a.path).cmp(&(b.made, &b.path)));
	all
}

/// Opens the sums; `None` where there are none, unless they are to be made, or
/// where a newer foreman has them in another form.
fn open(home: &Path, is_made: bool) -> Result<Option<Connection>> {
	let path = home.join(FILE);
	if !path.exists() && !is_made {
		return Ok(None);
	}
	if let Some(folder) = path.parent() {
		fs::create_dir_all(folder).map_err(|error| {
			let folder = folder.display();
			Trouble::File(format!("{folder} could not be made"), error)
		})?;
	}
	let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE;
	if is_made {
		flags |= OpenFlags::SQLITE_OPEN_CREATE;
	}
	let mut file = Connection::open_with_flags(&path, flags)?;
	file.busy_timeout(PATIENCE)?;
	let version = |file: &Connection| {
		file.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
	};
	if version(&file)? == 0 {
		if !is_made {
			return Ok(None);
		}
		file.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?;
		let write = begin(&mut file)?;
		// Another program may have made them meanwhile.
		if version(&write)? == 0 {
			write.execute_batch(SCHEMA)?;
		}
		write.commit()?;
	}
	// They can be made again from the files.
	file.pragma_update(None, "synchronous", "NORMAL")?;
	Ok((version(&file)? == VERSION).then_some(file))
}

/// Begins to write, with the lock from the start.
fn begin(file: &mut Connection) -> Result<Transaction<'_>> {
	Ok(file.transaction_with_behavior(TransactionBehavior::Immediate)?)
}

/// Whether it could not be done since another program was at it.
fn is_busy(why: &Trouble) -> bool {
	matches!(why, Trouble::Record(error) if matches!(
		error.sqlite_error_code(),
		Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked)
	))
}

/// Whether the file with the sums is damaged, or is something else.
fn is_damaged(why: &Trouble) -> bool {
	matches!(why, Trouble::Record(error) if matches!(
		error.sqlite_error_code(),
		Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt)
	))
}

/// Puts a damaged file with the sums out of the way, under another name: they
/// are made again from the files that are still there.
fn set_aside(home: &Path) -> Result<()> {
	// What was written last lies beside it, and would go into the new one.
	for ending in ["", "-wal", "-shm"] {
		let path = home.join(format!("{FILE}{ending}"));
		let aside = home.join(format!("{FILE}.damaged{ending}"));
		match fs::rename(&path, aside) {
			Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
				return Err(Trouble::File(path.display().to_string(), error));
			}
			_ => {}
		}
	}
	Ok(())
}

/// The same trouble, by the name of this file: it is not the record's.
fn of_sums(why: Trouble) -> Trouble {
	match why {
		Trouble::Record(error) => {
			Trouble::Refused(format!("~/{FILE} could not be used: {error}"))
		}
		other => other,
	}
}

/// Reads what is new in the files, for so long at most, or to the end. What is
/// left is read by the next look. Where another program is at it, it is left to
/// that one.
///
/// # Errors
/// That the sums could not be written. A file that cannot be read is passed
/// over.
pub fn read_on(home: &Path, most: Option<Duration>) -> Result<Progress> {
	let until = most.map(|it| Instant::now() + it);
	let all = sources(home);
	if all.is_empty() {
		return Ok(Progress {
			is_done: true,
			..Progress::default()
		});
	}
	let done = match read_until(home, &all, until) {
		Err(why) if is_busy(&why) => false,
		Err(why) if is_damaged(&why) => {
			set_aside(home)?;
			read_until(home, &all, until).map_err(of_sums)?
		}
		done => done.map_err(of_sums)?,
	};
	let sizes = match open(home, false)? {
		Some(file) => known(&file)?,
		None => HashMap::new(),
	};
	let read = all.iter().map(|it| {
		let read = sizes.get(&*it.path.to_string_lossy()).copied();
		read.map_or(0, |(read, size)| if size == it.size { size } else { read })
			.min(it.size)
	});
	Ok(Progress {
		read: read.sum(),
		all: all.iter().map(|it| it.size).sum(),
		is_done: done,
	})
}

/// The same for a session that asks every few seconds: once a minute, and only
/// for a moment.
///
/// # Errors
/// As [`read_on`].
pub fn glance(home: &Path, now: Moment) -> Result<()> {
	let last = match open(home, false)? {
		Some(file) => file
			.query_row("SELECT at FROM looked", [], |row| row.get(0))
			.optional()?,
		None => None,
	};
	// A clock may have been set back.
	if last.is_some_and(|at: i64| (now.0 - at).abs() < FRESH) {
		return Ok(());
	}
	read_on(home, Some(GLANCE)).map(|_| ())
}

/// How far each file was read, and how large it was then: of one that is that
/// large still, what was not read is a line without an end.
fn known(file: &Connection) -> Result<HashMap<String, (u64, u64)>> {
	let mut asked = file.prepare("SELECT path, read, size FROM files")?;
	let rows = asked.query_map([], |row| {
		let count = |at| {
			Ok::<_, rusqlite::Error>(row.get::<_, i64>(at)?.unsigned_abs())
		};
		Ok((row.get(0)?, (count(1)?, count(2)?)))
	})?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Reads what is new, and says whether nothing is left.
fn read_until(
	home: &Path,
	all: &[Source],
	until: Option<Instant>,
) -> Result<bool> {
	let Some(mut file) = open(home, true)? else {
		return Ok(true);
	};
	let is_over = || until.is_some_and(|it| Instant::now() >= it);
	let known = known(&file)?;
	let mut has_new = false;
	let mut reader = Reader::new();
	for source in all {
		let last = known.get(&*source.path.to_string_lossy());
		if last.is_some_and(|(_, size)| *size == source.size) {
			continue;
		}
		has_new = true;
		loop {
			let write = begin(&mut file)?;
			let has_more = reader.read(&write, source)?;
			write.commit()?;
			if is_over() {
				return Ok(false);
			}
			if !has_more {
				break;
			}
		}
	}
	let is_fresh = file
		.query_row("SELECT at FROM looked", [], |row| row.get(0))
		.optional()?
		.is_some_and(|at: i64| (Moment::now().0 - at).abs() < FRESH / 2);
	if is_fresh && !has_new {
		return Ok(true);
	}
	let write = begin(&mut file)?;
	weigh(&write)?;
	write.execute("DELETE FROM looked", [])?;
	write.execute("INSERT INTO looked (at) VALUES (?1)", [Moment::now().0])?;
	write.commit()?;
	Ok(true)
}

/// What the answers of a chat and of its agents cost until a moment, at the
/// prices that are paid.
fn until(write: &Connection, chat: &str, at: i64) -> Result<i64> {
	let mut asked = write.prepare_cached(
		"SELECT CAST(ROUND(COALESCE(SUM(answers.amount
			* COALESCE(ratio, 1.0)), 0)) AS INTEGER)
		 FROM spent JOIN answers ON answers.spent = spent.id
		 LEFT JOIN ratios ON ratios.model = spent.model
		 WHERE chat = ?1 AND answers.at <= ?2",
	)?;
	Ok(asked.query_row(params![chat, at], |row| row.get(0))?)
}

/// What a chat shares with others until where they went apart.
#[derive(Debug, Clone, Copy, Default)]
struct Shared {
	/// What of its beginning counts for another chat, and what agents did there
	/// for that.
	answers: i64,
	/// What the others had then that is in no answer.
	rest: i64,
}

/// Works out what chats have in no answer. Each may have gone on several others,
/// which did so themselves: what was worked out once is kept.
struct Weigher<'a> {
	/// The sums.
	write: &'a Connection,
	/// What chats share with those that they went on.
	shared: HashMap<String, Shared>,
	/// What they had in no answer by a moment.
	rests: HashMap<(String, i64), Option<i64>>,
}

impl Weigher<'_> {
	/// What a chat shares with others. For the one that is asked for this counts
	/// also what others have that went on it, of whom some may be older in
	/// truth; for one on the way to it, only those that it went on itself.
	fn shared(&mut self, chat: &str, is_asked_for: bool) -> Result<Shared> {
		if !is_asked_for {
			if let Some(known) = self.shared.get(chat) {
				return Ok(*known);
			}
			// Two may each have a part of the other: that ends here.
			self.shared.insert(chat.to_owned(), Shared::default());
		}
		let mut asked = self.write.prepare_cached(
			"SELECT of, is_back, COALESCE((SELECT MIN(at) - 1 FROM answers
					JOIN spent ON spent = spent.id
					WHERE chat = of AND agent = '' AND at > until), ?2)
			 FROM copies WHERE chat = ?1",
		)?;
		// Until its next answer: its agents may have answered later than it did.
		let others = asked
			.query_map(params![chat, OPEN], |row| {
				Ok((row.get(0)?, row.get(1)?, row.get(2)?))
			})?
			.collect::<rusqlite::Result<Vec<(String, bool, i64)>>>()?;
		let mut all = Shared::default();
		for (of, is_back, at) in others {
			let answers = until(self.write, &of, at)?;
			all.answers = all.answers.saturating_add(answers);
			if is_back && !is_asked_for {
				continue;
			}
			let mut rest = self.rest_by(&of, at)?;
			// Where it said no total by then, it is not known how much of its
			// rest is from before: better too little than twice.
			if rest.is_none() && !is_back {
				rest = self.rest_by(&of, OPEN)?;
			}
			all.rest = all.rest.saturating_add(rest.unwrap_or(0));
		}
		if !is_asked_for {
			self.shared.insert(chat.to_owned(), all);
		}
		Ok(all)
	}

	/// What a chat on the way had in no answer by a moment; `None` where it said
	/// no total by then.
	fn rest_by(&mut self, chat: &str, by: i64) -> Result<Option<i64>> {
		let key = (chat.to_owned(), by);
		if let Some(known) = self.rests.get(&key) {
			return Ok(*known);
		}
		let shared = self.shared(chat, false)?;
		let rest = self.rest(chat, by, shared)?;
		self.rests.insert(key, rest);
		Ok(rest)
	}

	/// What a chat cost until a moment that is in no answer, by what it shares
	/// with others; `None` where it said no total by then.
	///
	/// The total of a chat that went on another has what that cost, with its
	/// rest. One that began to count anew has less, which says nothing. So the
	/// most that there ever was counts.
	fn rest(&self, chat: &str, by: i64, shared: Shared) -> Result<Option<i64>> {
		let mut asked = self.write.prepare_cached(
			"SELECT at, amount FROM totals WHERE chat = ?1 AND since <= ?2",
		)?;
		let totals = asked
			.query_map(params![chat, by], |row| Ok((row.get(0)?, row.get(1)?)))?
			.collect::<rusqlite::Result<Vec<(i64, i64)>>>()?;
		let mut most = None;
		for (at, amount) in totals {
			let known = until(self.write, chat, at)?
				.saturating_add(shared.answers)
				.saturating_add(shared.rest);
			most = most.max(Some(amount.saturating_sub(known).max(0)));
		}
		Ok(most)
	}
}

/// Works out what the totals of chats have more than their answers, once all
/// files were read: an agent's part is in a file of its own.
fn weigh(write: &Connection) -> Result<()> {
	let mut asked = write.prepare(
		"SELECT chat FROM totals WHERE is_new
		 UNION SELECT copies.chat FROM copies JOIN totals ON totals.chat = of
			WHERE is_new
		 UNION SELECT chat FROM copies WHERE NOT is_back",
	)?;
	let chats = asked
		.query_map([], |row| row.get(0))?
		.collect::<rusqlite::Result<Vec<String>>>()?;
	let mut weigher = Weigher {
		write,
		shared: HashMap::new(),
		rests: HashMap::new(),
	};
	for chat in chats {
		let shared = weigher.shared(&chat, true)?;
		let rest = weigher.rest(&chat, OPEN, shared)?.unwrap_or(0);
		write.execute(
			"UPDATE chats SET rest = ?2, elsewhere = ?3 WHERE id = ?1",
			params![chat, rest, shared.answers],
		)?;
	}
	write.execute("UPDATE totals SET is_new = 0 WHERE is_new", [])?;
	Ok(())
}

/// Reads files, and knows what it looks for.
struct Reader {
	/// What a line has that is of use.
	usage: Finder<'static>,
	/// What the line with a chat's total has.
	total: Finder<'static>,
	/// The line at hand.
	line: Vec<u8>,
	/// The projects of folders that were asked for.
	projects: HashMap<String, String>,
}

impl Reader {
	/// One that read nothing yet.
	fn new() -> Self {
		Self {
			usage: Finder::new("\"usage\""),
			total: Finder::new("\"cost-state\""),
			line: Vec::new(),
			projects: HashMap::new(),
		}
	}

	/// Reads the next part of a file, and says whether there is more of it. A
	/// last line without an end is still being written.
	fn read(&mut self, write: &Connection, source: &Source) -> Result<bool> {
		let path = source.path.to_string_lossy();
		let read: Option<i64> = write
			.query_row(
				"SELECT read FROM files WHERE path = ?1",
				[&path],
				|row| row.get(0),
			)
			.optional()?;
		let read = read.map_or(0, i64::unsigned_abs);
		let Ok(mut file) = File::open(&source.path) else {
			return Ok(false);
		};
		let size = file.metadata().map_or(source.size, |it| it.len());
		// One that is shorter now was written anew. Its answers are known.
		let begin = if read > size { 0 } else { read };
		if file.seek(SeekFrom::Start(begin)).is_err() {
			return Ok(false);
		}
		let mut file = BufReader::with_capacity(1 << 18, file);
		let mut at = begin;
		let mut is_at_end = false;
		while at - begin < AT_ONCE {
			self.line.clear();
			let Ok(count) = file.read_until(b'\n', &mut self.line) else {
				is_at_end = true;
				break;
			};
			if self.line.last() != Some(&b'\n') {
				is_at_end = true;
				break;
			}
			if at == 0 && !source.agent.is_empty() {
				self.meet(write, source)?;
			}
			self.take(write, source)?;
			at = at.saturating_add(u64::try_from(count).unwrap_or(0));
		}
		// What is written meanwhile makes it larger than this, and has it read
		// again.
		let seen = if is_at_end { size } else { at };
		let count = |it: u64| i64::try_from(it).unwrap_or(i64::MAX);
		write.execute(
			"INSERT OR REPLACE INTO files (path, read, size)
			 VALUES (?1, ?2, ?3)",
			params![path, count(at), count(seen)],
		)?;
		Ok(!is_at_end)
	}

	/// Takes note of an agent, by what lies beside its file and the first line of
	/// that.
	fn meet(&self, write: &Connection, source: &Source) -> Result<()> {
		let beside = source.path.with_extension("meta.json");
		let about: About = fs::read_to_string(beside)
			.ok()
			.and_then(|text| serde_json::from_str(&text).ok())
			.unwrap_or_default();
		let task = serde_json::from_slice::<First>(&self.line)
			.ok()
			.and_then(|it| it.message?.content);
		let is_review = match &task {
			Some(serde_json::Value::String(text)) => agent::is_of_review(text),
			Some(serde_json::Value::Array(parts)) => parts
				.iter()
				.filter_map(|it| it["text"].as_str())
				.any(agent::is_of_review),
			_ => false,
		};
		let of = [&about.agent_type, &about.description];
		let is_review = is_review
			|| of.into_iter().flatten().any(|it| is_named_reviewer(it));
		write.execute(
			"INSERT OR REPLACE INTO agents (id, kind, parent, is_review)
			 VALUES (?1, ?2, ?3, ?4)",
			params![
				source.agent,
				about.agent_type.map(|it| crate::text::line(&it)),
				about.parent_agent_id,
				is_review
			],
		)?;
		Ok(())
	}

	/// Takes the line at hand, if it is one that counts. One of a form that is
	/// not known is passed over.
	fn take(&mut self, write: &Connection, source: &Source) -> Result<()> {
		let is_total = self.total.find(&self.line).is_some();
		if !is_total && self.usage.find(&self.line).is_none() {
			return Ok(());
		}
		let Ok(line) = serde_json::from_slice::<Line>(&self.line) else {
			return Ok(());
		};
		let at = moment(line.timestamp.as_deref());
		match line.kind.as_deref() {
			Some("cost-state") => take_total(write, source, &line),
			Some("assistant") => {
				let Some(at) = at else {
					return Ok(());
				};
				self.take_answer(write, source, &line, at)
			}
			_ => Ok(()),
		}
	}

	/// Counts an answer. Of several lines with one, the dearest counts; and one that
	/// is in several files, as where a chat went on in another, counts once.
	fn take_answer(
		&mut self,
		write: &Connection,
		source: &Source,
		line: &Line,
		at: Moment,
	) -> Result<()> {
		let Some(Answer {
			id: Some(id),
			model: Some(model),
			usage: Some(used),
		}) = &line.message
		else {
			return Ok(());
		};
		// Words of Claude Code's own that stand for an answer.
		if model.starts_with('<') {
			return Ok(());
		}
		self.meet_chat(write, source, line.cwd.as_deref(), at)?;
		if source.agent.is_empty() {
			let mut closed = write.prepare_cached(
				"UPDATE OR REPLACE totals SET at = ?2
				 WHERE chat = ?1 AND at = ?3 AND since < ?2",
			)?;
			closed.execute(params![source.chat, at.0 - 1, OPEN])?;
		}
		if used.is_dearer() {
			// Its model's price cannot be told from the sum of this chat.
			write.execute(
				"UPDATE chats SET is_dearer = 1 WHERE id = ?1",
				[&source.chat],
			)?;
		}
		let name = prices::name_of(model);
		let (amount, is_guess) = prices::of(name, used);
		let tokens = i64::try_from(used.tokens()).unwrap_or(i64::MAX);
		let number = number(id);
		let mut asked = write.prepare_cached(
			"SELECT spent, answers.amount, answers.tokens, chat
			 FROM answers JOIN spent ON spent.id = spent WHERE answers.id = ?1",
		)?;
		let before: Option<(i64, i64, i64, String)> = asked
			.query_row([number], |row| {
				Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
			})
			.optional()?;
		if let Some((spent, old, old_tokens, of)) = before {
			if of != source.chat {
				let mut added = write.prepare_cached(
					"INSERT INTO copies (chat, of, until, is_back)
					 VALUES (?1, ?2, ?3, 0), (?2, ?1, ?3, 1)
					 ON CONFLICT DO UPDATE SET until = MAX(until, ?3),
						is_back = MIN(is_back, excluded.is_back)",
				)?;
				added.execute(params![source.chat, of, at.0])?;
			}
			// One that was cut off may end with a line that has none.
			if amount > old {
				write.execute(
					"UPDATE spent SET amount = amount + ?2, tokens = tokens + ?3
					 WHERE id = ?1",
					params![spent, amount - old, tokens - old_tokens],
				)?;
				write.execute(
					"UPDATE answers SET amount = ?2, tokens = ?3 WHERE id = ?1",
					params![number, amount, tokens],
				)?;
			}
			return Ok(());
		}
		let mut added = write.prepare_cached(
			"INSERT INTO spent (chat, agent, day, model, amount, tokens, is_guess)
			 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
			 ON CONFLICT (chat, agent, day, model) DO UPDATE SET
				amount = amount + ?5, tokens = tokens + ?6
			 RETURNING id",
		)?;
		let spent: i64 = added.query_row(
			params![
				source.chat,
				source.agent,
				at.day(),
				name,
				amount,
				tokens,
				is_guess
			],
			|row| row.get(0),
		)?;
		let mut added = write.prepare_cached(
			"INSERT INTO answers (id, spent, at, amount, tokens)
			 VALUES (?1, ?2, ?3, ?4, ?5)",
		)?;
		added.execute(params![number, spent, at.0, amount, tokens])?;
		Ok(())
	}

	/// Takes note of the chat that an answer is of, where that is not done yet.
	/// Its own file says better than that of an agent which project it is, for
	/// an agent may work in a folder of its own.
	fn meet_chat(
		&mut self,
		write: &Connection,
		source: &Source,
		folder: Option<&str>,
		at: Moment,
	) -> Result<()> {
		let is_own = source.agent.is_empty();
		let mut asked =
			write.prepare_cached("SELECT is_own FROM chats WHERE id = ?1")?;
		let known: Option<bool> = asked
			.query_row([&source.chat], |row| row.get(0))
			.optional()?;
		if known.is_some_and(|it| it || !is_own) {
			return Ok(());
		}
		let folder = folder.unwrap_or_default();
		let project = match self.projects.get(folder) {
			Some(project) => project.clone(),
			None => {
				let project = project_of(folder);
				self.projects.insert(folder.to_owned(), project.clone());
				project
			}
		};
		write.execute(
			"INSERT INTO chats (id, project, is_own, began_at)
			 VALUES (?1, ?2, ?3, ?4)
			 ON CONFLICT (id) DO UPDATE SET project = ?2, is_own = ?3,
				began_at = MIN(began_at, ?4)",
			params![source.chat, project, is_own, at.0],
		)?;
		Ok(())
	}
}

/// Takes the total of a chat as it ended, and what it tells of the prices.
fn take_total(write: &Connection, source: &Source, line: &Line) -> Result<()> {
	let Some(total) = line.total else {
		return Ok(());
	};
	let (is_dearer, at): (bool, i64) = write.query_row(
		"SELECT EXISTS (SELECT 1 FROM chats WHERE is_dearer AND (id = ?1
				OR id IN (SELECT of FROM copies WHERE chat = ?1
					AND NOT is_back))),
			COALESCE((SELECT MAX(at) FROM answers JOIN spent ON spent = spent.id
				WHERE chat = ?1), 0)",
		[&source.chat],
		|row| Ok((row.get(0)?, row.get(1)?)),
	)?;
	// It has no time of its own: it holds until the chat goes on.
	write.execute(
		"INSERT INTO totals (chat, since, at, amount)
		 VALUES (?1, ?4, ?2, ?3)
		 ON CONFLICT DO UPDATE SET amount = MAX(amount, ?3),
			is_new = 1,
			since = ?4",
		params![source.chat, OPEN, billionths(total), at],
	)?;
	if is_dearer || line.has_unknown_model_cost {
		return Ok(());
	}
	for (model, used) in line.model_usage.iter().flatten() {
		let name = prices::name_of(model);
		let Some(hour) = used.cache_creation_ephemeral1h_input_tokens else {
			continue;
		};
		if prices::is_by_length(name) {
			continue;
		}
		let of_all = Usage::of_all([
			used.input_tokens,
			used.cache_creation_input_tokens,
			hour,
			used.cache_read_input_tokens,
			used.output_tokens,
			used.web_search_requests,
		]);
		let (listed, _) = prices::of(name, &of_all);
		let paid = billionths(used.cost);
		// Of less than a cent the last digits would say too much.
		if listed < 10_000_000 || paid < 10_000_000 {
			continue;
		}
		#[expect(clippy::cast_precision_loss, reason = "it is a ratio")]
		let ratio = paid as f64 / listed as f64;
		write.execute(
			"INSERT INTO ratios (model, ratio, at) VALUES (?1, ?2, ?3)
			 ON CONFLICT (model) DO UPDATE SET ratio = ?2, at = ?3
				WHERE at <= ?3",
			params![name, ratio, at],
		)?;
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_reviewer_is_known_by_its_name_and_a_mender_is_not_one() {
		for name in [
			"Adversarial review",
			"Fable review: G2",
			"Re-review task 3",
			"code-reviewer",
			"W-12 blind review",
		] {
			assert!(is_named_reviewer(name), "{name}");
		}
		for name in [
			"W-02 mend after review",
			"Fix findings of the review",
			"Preview the page",
			"general-purpose",
		] {
			assert!(!is_named_reviewer(name), "{name}");
		}
	}
}
