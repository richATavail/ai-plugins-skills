//! Workers that foreman starts itself, as sessions that Claude Code runs in the
//! background.
//!
//! Such a one belongs to the project and to no chat: it goes on while whoever
//! coordinates is compacted, restarted or replaced. foreman knows its piece from
//! the start, and asks Claude Code how it does, so nobody has to report it.
//! It runs with the permissions that the person's own chats have. Where it has
//! to ask, it waits for them: nothing here answers for them.

use std::{
	env, fs,
	path::{Path, PathBuf},
	process::Command,
	thread,
	time::{Duration, Instant},
};

use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{WORKER, Worker, open_piece, transcript_of, worker_of};
use crate::{
	agent_notes::{self, NoteKind, Writer},
	editor::{self, Places},
	flow, happened, limits,
	link::{self, ledger},
	piece::{Piece, PieceId, Subject},
	settings::Settings,
	store::Store,
	text::{Moment, clip, lasting, line},
	trouble::{Result, refused},
};

/// How long Claude Code may take for one answer.
const PATIENCE: Duration = Duration::from_secs(20);

/// For how long one that was started is looked at before it counts as started:
/// Claude Code says that it did also where it ends at once.
const FIRST_LOOKS: u32 = 10;

/// How long that takes at most, in all.
const FIRST_PATIENCE: Duration = Duration::from_secs(12);

/// For how long after its beginning one may be missing in Claude Code's list.
const APPEARS_MS: i64 = 15 * 1000;

/// The same, for whoever waits for it.
const APPEARS: u128 = 15 * 1000;

/// For how long whoever starts one, or has it go on, is waited for: longer than
/// all that they ask Claude Code may take. After that they are taken for gone,
/// and Claude Code's list says what came of it.
const BEGINS_MS: i64 = 2 * 60 * 1000;

/// For how long one may be beginning while Claude Code cannot be asked for it:
/// that may be so for a moment only, as while it is brought up to date.
const UNASKED_MS: i64 = 5 * 60 * 1000;

/// How long after one is done its process is stopped: until then the person may
/// have it open. What was said stays, and it can go on from there.
const IDLE_MS: i64 = 10 * 60 * 1000;

/// How long after the end of its turn one that does a step is over where it
/// never said how that went: Claude Code calls it working, and it might still be
/// about to begin with something.
const SILENT_END_MS: i64 = 5 * 60 * 1000;

/// How long after its last words one is told of that left something running: most
/// of that ends by itself before.
const LEFT_MS: i64 = 60 * 1000;

/// For how long after its beginning one is put into the topic of the ledger that
/// whoever started it is in: it is there only from its first prompt on.
const JOINS_MS: i64 = 5 * 60 * 1000;

/// The most that a task may have, in bytes: Windows takes no longer command.
const LONGEST: usize = 24_000;

/// The most that the task of a step may have before the words that [`prepare`]
/// puts around it, which are some 550 bytes.
pub(crate) const FOR_TASK: usize = LONGEST - 1000;

/// How many tokens before its limit Claude Code compacts.
const RESERVE: u64 = 33_000;

/// What foreman's own type is called for Claude Code.
const TYPE: &str = "foreman-worker";

/// What marks a session as one that another started, or has it write to that
/// one: a worker is a session of its own.
const NOT_ITS_OWN: [&str; 19] = [
	"CLAUDECODE",
	"CLAUDE_AGENT_SDK_VERSION",
	"CLAUDE_CODE_AGENT",
	"CLAUDE_CODE_BRIDGE_SESSION_ID",
	"CLAUDE_CODE_CHILD_NOTES_DIR",
	"CLAUDE_CODE_CHILD_SESSION",
	"CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS",
	"CLAUDE_CODE_ENTRYPOINT",
	"CLAUDE_CODE_MESSAGING_SOCKET",
	"CLAUDE_CODE_MESSAGING_TOKEN",
	"CLAUDE_CODE_PLUGIN_DIRS",
	"CLAUDE_CODE_SDK_READS_SESSION_STATE",
	"CLAUDE_CODE_SESSION_ATTENDED",
	"CLAUDE_CODE_SESSION_ID",
	"CLAUDE_CODE_STARTER_READS_FOLDER_SETTINGS",
	"CLAUDE_CODE_STARTUP_FAILURE_RESULTS",
	"CLAUDE_EFFORT",
	"CLAUDE_JOB_DIR",
	"CLAUDE_PID",
];

/// How one does, as Claude Code has it, or as foreman does something with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Does {
	/// Somebody is starting it, or having it go on. What came of that is not
	/// known until they say so, or are gone for too long.
	Begins,
	/// It was stopped while it began: whoever began it ends it.
	Ends,
	/// It works.
	Works,
	/// It waits for the person: for a permission, or an answer. One that does a
	/// step, said how that went and has nothing running is done, whatever else
	/// it asked.
	Waits,
	/// It is done with what it was told.
	Done,
	/// It was stopped, by somebody or with the computer.
	Stopped,
	/// It ended by a fault.
	Failed,
}

impl Does {
	/// The word for it in the record.
	pub(super) const fn word(self) -> &'static str {
		match self {
			Self::Begins => "begins",
			Self::Ends => "ends",
			Self::Works => "works",
			Self::Waits => "waits",
			Self::Done => "done",
			Self::Stopped => "stopped",
			Self::Failed => "failed",
		}
	}

	/// Reads that.
	pub(super) fn stored(word: &str) -> Self {
		match word {
			"begins" => Self::Begins,
			"ends" => Self::Ends,
			"waits" => Self::Waits,
			"done" => Self::Done,
			"stopped" => Self::Stopped,
			"failed" => Self::Failed,
			_ => Self::Works,
		}
	}

	/// Whether somebody is at it, who alone knows how it does.
	const fn is_between(self) -> bool {
		matches!(self, Self::Begins | Self::Ends)
	}

	/// Whether nothing more comes of it by itself.
	pub(super) const fn is_over(self) -> bool {
		matches!(self, Self::Done | Self::Stopped | Self::Failed)
	}
}

/// What is known of one that foreman started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Own {
	/// Claude Code's short ID of it, by which it is opened and stopped. Empty
	/// until Claude Code said it.
	pub job: String,
	/// How it does.
	pub does: Does,
	/// What it waits for, in Claude Code's words.
	pub needs: Option<String>,
	/// What it is to be told once it is done with what it is at.
	pub to_say: Option<String>,
	/// How often it was started, told something or stopped. Who read it before
	/// one of these knows nothing of it any more.
	pub turn: i64,
}

/// One of the sessions in the background, as `claude agents --json` has them.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listed {
	/// Its short ID. Those that are no background sessions have none.
	#[serde(default)]
	id: String,
	/// The whole one.
	#[serde(default)]
	session_id: String,
	/// What it is called.
	name: Option<String>,
	/// The folder it is in.
	cwd: Option<PathBuf>,
	/// When it began, in milliseconds since 1970.
	started_at: Option<i64>,
	/// Its process, while it has one.
	pid: Option<u32>,
	/// How it does.
	#[serde(default)]
	state: String,
	/// What it waits for.
	waiting_for: Option<String>,
}

impl Listed {
	/// How it does.
	fn does(&self) -> Does {
		match &*self.state {
			"done" => Does::Done,
			"stopped" => Does::Stopped,
			"failed" => Does::Failed,
			// It had no time to say how it ended, as when the computer is
			// started anew.
			_ if self.pid.is_none() => Does::Stopped,
			"blocked" => Does::Waits,
			_ => Does::Works,
		}
	}
}

/// Where Claude Code is installed, by its own installer, by an older one, and by
/// others. An app that is opened from the Dock or a menu does not have the
/// person's `PATH`, and neither has a chat in it.
fn installed(home: &Path) -> Option<PathBuf> {
	let name = if cfg!(windows) {
		"claude.exe"
	} else {
		"claude"
	};
	let own = [".local/bin", ".claude/local"].map(|it| home.join(it));
	let all = ["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from);
	let all = all.into_iter().filter(|_| cfg!(unix));
	let mut files = own.into_iter().chain(all).map(|it| it.join(name));
	files.find(|it| it.is_file())
}

/// Claude Code's program, as the person set it, or as it is found.
fn program(home: &Path, settings: &Settings) -> Result<PathBuf> {
	let places = Places::here(Some(home.to_path_buf()));
	let name = settings.background_program.as_deref().unwrap_or("claude");
	match editor::program(&settings.root, name, &places) {
		Ok(path) => Ok(path),
		// A chat says which program it runs itself.
		Err(_) if settings.background_program.is_none() => {
			let own = env::var_os("CLAUDE_CODE_EXECPATH").map(PathBuf::from);
			let own = own.filter(|it| it.is_file());
			own.or_else(|| installed(home)).map_or_else(
				|| {
					refused(
						"Claude Code's program is not found: the person can \
						 name it with program under [background] in their \
						 ~/.claude/foreman.toml",
					)
				},
				Ok,
			)
		}
		Err(why) => refused(format!("{name}: {why}")),
	}
}

/// Runs Claude Code's program in a folder, and gives what it printed.
fn claude(
	home: &Path,
	settings: &Settings,
	folder: &Path,
	words: &[&str],
) -> Result<String> {
	let mut command = Command::new(program(home, settings)?);
	command.args(words).current_dir(folder);
	for name in NOT_ITS_OWN {
		command.env_remove(name);
	}
	match link::said(command, PATIENCE) {
		Ok(said) => Ok(String::from_utf8_lossy(&said).into_owned()),
		Err(why) => refused(format!("Claude Code said: {}", line(&why))),
	}
}

/// The sessions in the background that Claude Code knows of.
fn listed(home: &Path, settings: &Settings) -> Result<Vec<Listed>> {
	let said = claude(home, settings, home, &["agents", "--json", "--all"])?;
	match serde_json::from_str(&said) {
		Ok(all) => Ok(all),
		Err(_) => refused("Claude Code's list of sessions cannot be read"),
	}
}

/// The file of that which [`kept`] reads.
fn kept_in(home: &Path, job: &str) -> Option<PathBuf> {
	let is_plain = job.chars().all(|it| it.is_ascii_alphanumeric());
	let folder = home.join(".claude/jobs").join(job);
	is_plain.then(|| folder.join("state.json"))
}

/// What Claude Code keeps of one beside that, where it can be read: it is
/// documented nowhere, so nothing rests on it.
fn kept(home: &Path, job: &str) -> Value {
	let text = kept_in(home, job).and_then(|it| fs::read_to_string(it).ok());
	text.and_then(|it| serde_json::from_str(&it).ok())
		.unwrap_or(Value::Null)
}

/// The short ID in what `claude --bg` prints: `backgrounded · 3cefc2e6 · name`.
fn id_in(said: &str) -> Option<String> {
	let (_, rest) = said.split_once("backgrounded")?;
	let id: String = rest
		.chars()
		.skip_while(|it| !it.is_ascii_alphanumeric())
		.take_while(char::is_ascii_alphanumeric)
		.collect();
	(!id.is_empty()).then_some(id)
}

/// Refuses where the person did not switch such workers on.
///
/// # Errors
/// That they did not.
pub fn assert_on(settings: &Settings) -> Result<()> {
	if settings.background {
		return Ok(());
	}
	refused(
		"the person has not switched on workers in the background: they do \
		 so with on = true under [background] in their own \
		 ~/.claude/foreman.toml, or in foreman's settings. Until then start \
		 an agent of this chat",
	)
}

/// The limit of which so much is used that no such worker is started any more,
/// in words.
#[must_use]
pub fn near_limit(
	home: &Path,
	settings: &Settings,
	now: Moment,
) -> Option<String> {
	let known = limits::known(home, now);
	let most = settings.background_percent;
	let limit = known.iter().find(|it| it.percent() >= most)?;
	Some(format!(
		"no worker is started in the background while a limit is used by \
		 {most}% or more: {}",
		limit.words(now)
	))
}

/// Refuses where the person did not switch such workers on, or little is left of
/// a limit.
///
/// # Errors
/// That it is so.
pub fn assert_may(home: &Path, settings: &Settings, now: Moment) -> Result<()> {
	assert_on(settings)?;
	near_limit(home, settings, now).map_or(Ok(()), refused)
}

/// How one ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
	/// It was done, and said this last.
	Done(String),
	/// It ended by a fault, and said this last.
	Failed(String),
	/// It was stopped; by whom, where that is known.
	Stopped(&'static str),
	/// Whoever was starting it was gone before it was there.
	NeverBegan,
}

/// What the person's stopping one leaves on it.
const BY_PERSON: &str = "the person stopped it";

/// The same of a session that does not coordinate its piece.
const BY_OTHER: &str = "another session stopped it";

/// What is left on one of which nothing came.
const NEVER: &str = "it never began";

/// How one that foreman started ended; `None` while it works.
///
/// # Errors
/// That there is none.
pub fn ended(
	read: &Connection,
	(home, project): (&Path, &str),
	id: i64,
) -> Result<Option<Ended>> {
	let (worker, own) = find(read, project, id)?;
	if worker.ended_at.is_none() {
		return Ok(None);
	}
	let report = || report(home, &worker).unwrap_or_default();
	Ok(Some(match own.does {
		Does::Done => Ended::Done(report()),
		Does::Failed if worker.said.as_deref() == Some(NEVER) => {
			Ended::NeverBegan
		}
		// One that has no conversation left something else, if anything.
		Does::Failed => {
			Ended::Failed(worker.report_or_said(home).unwrap_or_default())
		}
		_ if worker.said.as_deref() == Some(BY_PERSON) => {
			Ended::Stopped(" by the person")
		}
		_ if worker.said.as_deref() == Some(BY_OTHER) => {
			Ended::Stopped(" by another session")
		}
		_ => Ended::Stopped(""),
	}))
}

/// A worker that is to be started.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wanted {
	/// The piece that it works on.
	pub piece: String,
	/// What it does, in a few words.
	pub name: String,
	/// What it is told to do.
	pub task: String,
	/// Its type: one of foreman's workers by size, or one of Claude Code's or
	/// the project's.
	pub kind: Option<String>,
	/// Its model, where it is not to have the person's usual one.
	pub model: Option<String>,
	/// How foreman's own type is told to work.
	pub prompt: String,
}

/// The size in a type such as `worker-120k`, where it is one of foreman's.
fn size_in(kind: &str) -> Option<u64> {
	kind.trim_start_matches("foreman:")
		.strip_prefix("worker-")?
		.strip_suffix('k')?
		.parse()
		.ok()
}

/// Starts a worker on a piece, in its worktree, and gives what whoever asked for
/// it is told.
///
/// # Errors
/// That the person did not switch it on, that a limit is nearly used up, that
/// the piece has no worktree or a worker already, or what Claude Code said.
pub fn start(
	store: &mut Store,
	(home, project): (&Path, &str),
	session: &str,
	wanted: &Wanted,
	now: Moment,
) -> Result<String> {
	let ready = prepare(store.read(), (home, project), wanted, now)?;
	let write = store.write()?;
	let piece = ready.piece.id;
	flow::assert_by_hand(&write, project, piece)?;
	let id = reserve(&write, project, session, &ready, now)?;
	write.commit()?;
	let is_known = launch(store, home, &ready, id, now)?;
	Ok(format!(
		"worker {id} \"{}\" {} {piece} in the background, also when this \
		 chat ends. You are told when it is done, fails, or waits for the \
		 person: do not look after it until then",
		ready.name,
		if is_known {
			"works on"
		} else {
			"was started on, and Claude Code did not say yet whether it began, "
		}
	))
}

/// One that is ready to be started.
#[derive(Debug, Clone)]
pub struct Ready {
	/// The piece that it is for.
	piece: Piece,
	/// What it does, in a few words.
	name: String,
	/// Its folder.
	folder: PathBuf,
	/// What Claude Code is called with.
	words: Vec<String>,
	/// What is in force.
	settings: Settings,
}

/// Has all that a worker needs ready, and refuses where it may not be started.
///
/// # Errors
/// Those of [`start`], but for another worker on the piece.
pub fn prepare(
	read: &Connection,
	(home, project): (&Path, &str),
	wanted: &Wanted,
	now: Moment,
) -> Result<Ready> {
	let settings = Settings::of(home, Path::new(project));
	assert_may(home, &settings, now)?;
	let (name, task) = (line(&wanted.name), wanted.task.trim());
	if name.is_empty() || task.is_empty() {
		return refused("give its name, a few words, and its task");
	}
	let piece = open_piece(read, project, &wanted.piece)?;
	let Some(folder) = piece.worktree.as_ref().map(PathBuf::from) else {
		return refused(format!(
			"{} has no worktree, and a worker needs a folder of its own",
			piece.id
		));
	};
	let left = agent_notes::for_next(
		read,
		project,
		piece.id,
		home.join(".claude/foreman/bin").is_dir(),
		now,
	)?;
	let with = |notes: &str| {
		format!(
			"{task}\n\n{notes}You work in the background on {}, and nobody watches: a \
		 question, or a command that needs a permission, holds you up until the \
		 person looks. Ask none that you can do without, also not about a \
		 topic of the ledger. Your last message is your report to whoever \
		 coordinates.",
			piece.id
		)
	};
	let mut task = with(&left.map(|it| it + "\n\n").unwrap_or_default());
	if task.len() > LONGEST {
		task = with(&format!(
			"What earlier agents left on {} is too long to stand here: read it \
			 with foreman's tool state, piece {}.\n\n",
			piece.id, piece.id
		));
	}
	if task.len() > LONGEST {
		return refused(format!(
			"the task is too long to be handed over so: put it into a file and \
			 name that. It may have {LONGEST} bytes with what foreman adds"
		));
	}
	let mut words: Vec<String> =
		vec!["--bg".into(), "--name".into(), called(piece.id, &name)];
	let size = match wanted.kind.as_deref().map(str::trim) {
		None | Some("") => Some(settings.workers.first().copied()),
		Some(kind) => size_in(kind).map(Some),
	};
	if let Some(size) = size {
		// The types of a plugin are not known yet when such a session starts.
		let types = json!({TYPE: {"description": "Does one piece of work.",
			"prompt": wanted.prompt}});
		words.extend(["--agents".into(), types.to_string()]);
		words.extend(["--agent".into(), TYPE.into()]);
		if let Some(size) = size {
			let window = (size * 1000 + RESERVE).max(100_000).to_string();
			let own =
				json!({"env": {"CLAUDE_CODE_AUTO_COMPACT_WINDOW": window}});
			words.extend(["--settings".into(), own.to_string()]);
		}
	} else if let Some(kind) = &wanted.kind {
		words.extend(["--agent".into(), line(kind)]);
	}
	if let Some(model) = &wanted.model {
		words.extend(["--model".into(), line(model)]);
	}
	words.extend(["--".into(), task]);
	Ok(Ready {
		piece,
		name,
		folder,
		words,
		settings,
	})
}

/// What one is called in Claude Code.
fn called(piece: PieceId, name: &str) -> String {
	format!("{piece} {name}")
}

/// Refuses where a worker is at work on a piece, or is being started on it.
fn assert_free(
	write: &Connection,
	project: &str,
	piece: PieceId,
) -> Result<()> {
	let all = super::open(write, project)?;
	let Some(other) = all.iter().find(|it| it.piece == Some(piece)) else {
		return Ok(());
	};
	refused(format!(
		"worker {} \"{}\" is at work on {piece}, and two in one folder would be \
		 in each other's way: tell it, or stop it first",
		other.id, other.name
	))
}

/// Puts one into the record before anything is started, so that nobody starts
/// another beside it, and what comes of it is found also where whoever starts it
/// is cut off. Gives its number.
///
/// # Errors
/// That another is at work on the piece.
pub fn reserve(
	write: &Connection,
	project: &str,
	session: &str,
	ready: &Ready,
	now: Moment,
) -> Result<i64> {
	let piece = ready.piece.id;
	assert_free(write, project, piece)?;
	write.execute(
		"INSERT INTO workers (project, session, piece, name, process, folder,
			began_at, seen_at, job, state, is_there, turn, tasked_at)
		 VALUES (?1, ?2, ?3, ?4, '', ?5, ?6, ?6, '', 'begins', 1, 1, ?6)",
		params![
			project,
			session,
			piece.0,
			ready.name,
			ready.piece.worktree,
			now.0
		],
	)?;
	let id = write.last_insert_rowid();
	let on = (Some(piece), None);
	happened::note(write, project, on, now, "worker started", &ready.name)?;
	Ok(id)
}

/// Starts one that is in the record. Gives whether it is known to have begun:
/// where Claude Code does not answer, a later look finds out.
///
/// # Errors
/// That it did not begin, or was stopped meanwhile. It is over then.
pub fn launch(
	store: &mut Store,
	home: &Path,
	ready: &Ready,
	id: i64,
	now: Moment,
) -> Result<bool> {
	let settings = &ready.settings;
	let words: Vec<&str> = ready.words.iter().map(String::as_str).collect();
	let said = claude(home, settings, &ready.folder, &words);
	// It did as it was told, and may have begun one though it does not say so.
	let is_heard = said.is_ok();
	let said = said.and_then(|said| {
		id_in(&said).map_or_else(
			|| {
				refused(format!(
					"Claude Code did not say which session it started: {}",
					clip(&line(&said), 300)
				))
			},
			Ok,
		)
	});
	let job = match said {
		Ok(job) => job,
		// It may have begun all the same, as where it took too long.
		Err(why) => {
			let is_late = why.to_string().contains(link::TOO_LONG);
			let name = called(ready.piece.id, &ready.name);
			let whose = (&*ready.folder, &*name, now);
			let begun = Instant::now();
			loop {
				let Ok(listed) = listed(home, settings) else {
					if is_late || is_heard {
						return Ok(false);
					}
					// It was refused, or there is no such program.
					give_up(store, id, now)?;
					return Err(why);
				};
				if let Some(it) = unnoted(store.read(), &listed, whose)? {
					break it.id.clone();
				}
				if is_late {
					// It may still come.
					return Ok(false);
				}
				// One that began is in the list a moment later at times.
				if !is_heard || begun.elapsed().as_millis() > APPEARS {
					give_up(store, id, now)?;
					return Err(why);
				}
				thread::sleep(Duration::from_millis(500));
			}
		}
	};
	let write = store.write()?;
	write.execute(
		"UPDATE workers SET job = ?2 WHERE id = ?1",
		params![id, job],
	)?;
	write.commit()?;
	let begun = match first_looks(home, settings, &job) {
		Ok(begun) => begun.map(|it| it.session_id),
		Err(why) => {
			let _ = claude(home, settings, home, &["stop", &job]);
			give_up(store, id, now)?;
			return Err(why);
		}
	};
	let begun = begun.filter(|it| !it.is_empty());
	let whose = (id, &*job, begun.as_deref());
	settle(store, home, settings, whose, (None, None))?;
	Ok(true)
}

/// Notes that one did not begin. Whoever started it is told so by that.
fn give_up(store: &mut Store, id: i64, now: Moment) -> Result<()> {
	let write = store.write()?;
	write.execute(
		"UPDATE workers SET ended_at = ?2, told_at = ?2, state = 'failed',
			said = ?3, is_there = 0, turn = turn + 1 WHERE id = ?1",
		params![id, now.0, NEVER],
	)?;
	write.commit()?;
	Ok(())
}

/// Notes that one that was started, or told something, is at work now; or ends
/// it, where somebody stopped it meanwhile. `notice` is what whoever coordinates
/// has still to hear of it, and `tasked` is when it was told something that it
/// has by now.
///
/// # Errors
/// That it was stopped.
fn settle(
	store: &mut Store,
	home: &Path,
	settings: &Settings,
	(id, job, claude_session): (i64, &str, Option<&str>),
	(notice, tasked): (Option<&str>, Option<Moment>),
) -> Result<()> {
	let now = Moment::now();
	let write = store.write()?;
	let is_at_work = write.execute(
		"UPDATE workers SET state = 'works', claude = COALESCE(?2, claude),
			seen_at = ?3, said = ?4, turn = turn + 1
		 WHERE id = ?1 AND state = 'begins'",
		params![id, claude_session, now.0, notice],
	)? > 0;
	// A look may have found it at work first, as after the computer slept.
	let is_found = write.query_row(
		"SELECT ended_at IS NULL AND state IN ('works', 'waits')
			OR state = 'done' FROM workers WHERE id = ?1",
		[id],
		|row| row.get::<_, bool>(0),
	)?;
	let is_there = is_at_work || is_found;
	if let Some(at) = tasked.filter(|_| is_there) {
		write.execute(
			"UPDATE workers SET tasked_at = ?2 WHERE id = ?1",
			params![id, at.0],
		)?;
	}
	write.commit()?;
	if is_there {
		return Ok(());
	}
	claude(home, settings, home, &["stop", job])?;
	let write = store.write()?;
	write.execute(
		"UPDATE workers SET state = 'stopped', ended_at = ?2, is_there = 0,
			claude = COALESCE(?3, claude), turn = turn + 1
		 WHERE id = ?1 AND state = 'ends'",
		params![id, now.0, claude_session],
	)?;
	write.commit()?;
	refused(format!("worker {id} was stopped while it began"))
}

/// The session of one that was being started since then, by its folder and what
/// it is called, where the record has it on none.
fn unnoted<'a>(
	read: &Connection,
	listed: &'a [Listed],
	(folder, called, since): (&Path, &str, Moment),
) -> Result<Option<&'a Listed>> {
	let whole = |path: &Path| fs::canonicalize(path).unwrap_or(path.into());
	let folder = whole(folder);
	for it in listed {
		let is_it = it.name.as_deref() == Some(called)
			&& it.started_at.is_some_and(|at| at >= since.0)
			&& it.cwd.as_deref().is_some_and(|at| whole(at) == folder);
		if it.id.is_empty() || !is_it {
			continue;
		}
		let is_known: bool = read.query_row(
			"SELECT EXISTS (SELECT 1 FROM workers WHERE job = ?1)",
			[&it.id],
			|row| row.get(0),
		)?;
		if !is_known {
			return Ok(Some(it));
		}
	}
	Ok(None)
}

/// Looks at one that was just started for a moment, and gives what Claude Code
/// says of it; nothing where its list cannot be read.
///
/// # Errors
/// Why it ended at once, or that Claude Code does not know it.
fn first_looks(
	home: &Path,
	settings: &Settings,
	job: &str,
) -> Result<Option<Listed>> {
	let begun = Instant::now();
	let mut last = None;
	for _ in 0..FIRST_LOOKS {
		if begun.elapsed() > FIRST_PATIENCE {
			break;
		}
		let Ok(all) = listed(home, settings) else {
			return Ok(last);
		};
		last = all.into_iter().find(|it| it.id == job).or(last);
		if last.as_ref().is_some_and(|it| it.does() == Does::Failed) {
			let why = kept(home, job);
			let why = why["detail"].as_str().unwrap_or("it does not say why");
			return refused(format!(
				"Claude Code started it, and it ended at once: {}",
				clip(&line(why), 400)
			));
		}
		// It has said or done something, so it is past its beginning.
		let has_begun = last
			.as_ref()
			.is_some_and(|it| transcript_of(home, &it.session_id).is_some());
		if has_begun {
			break;
		}
		thread::sleep(Duration::from_millis(250));
	}
	last.map_or_else(
		|| refused(format!("Claude Code does not know the session {job}")),
		|it| Ok(Some(it)),
	)
}

/// One that foreman started, by its number, also where it is over.
fn find(read: &Connection, project: &str, id: i64) -> Result<(Worker, Own)> {
	let found = read
		.query_row(
			&format!(
				"SELECT {WORKER} FROM workers WHERE project = ?1 AND id = ?2"
			),
			params![project, id],
			worker_of,
		)
		.optional()?;
	let Some(worker) = found else {
		return refused(format!("there is no worker {id} here"));
	};
	match worker.own.clone() {
		Some(own) => Ok((worker, own)),
		None => refused(format!(
			"worker {id} was started by somebody else: foreman only watches it"
		)),
	}
}

/// The piece that one works on which foreman started, by its number.
///
/// # Errors
/// That there is none.
pub fn piece_of(
	read: &Connection,
	project: &str,
	id: i64,
) -> Result<Option<PieceId>> {
	Ok(find(read, project, id)?.0.piece)
}

/// Tells one something more: at once where it is done, and else as soon as it
/// is. It goes on in the same conversation.
///
/// # Errors
/// That there is none, that its piece is finished, or what Claude Code said.
pub fn tell(
	store: &mut Store,
	(home, project): (&Path, &str),
	id: i64,
	text: &str,
	now: Moment,
) -> Result<String> {
	let settings = Settings::of(home, Path::new(project));
	let text = text.trim();
	if text.is_empty() || text.len() > LONGEST {
		return refused("give a text to tell it, of 24000 bytes at most");
	}
	super::look(store, (home, project), now)?;
	let write = store.write()?;
	let (worker, own) = find(&write, project, id)?;
	if let Some(piece) = worker.piece {
		flow::assert_by_hand(&write, project, piece)?;
	}
	let name = &worker.name;
	if own.does == Does::Ends {
		return refused(format!("worker {id} \"{name}\" is being stopped"));
	}
	if worker.ended_at.is_none() {
		write.execute(
			"UPDATE workers SET to_say = CASE WHEN to_say IS NULL THEN ?2
				ELSE to_say || char(10) || char(10) || ?2 END WHERE id = ?1",
			params![id, text],
		)?;
		write.commit()?;
		return Ok(format!(
			"worker {id} \"{name}\" {}: it gets this once it is done with that, \
			 and no sooner. If it cannot wait, stop the worker, and tell it then",
			if own.does == Does::Waits {
				"waits for the person"
			} else {
				"is at work"
			}
		));
	}
	assert_may(home, &settings, now)?;
	if let Some(piece) = worker.piece {
		open_piece(&write, project, &piece.to_string())?;
		assert_free(&write, project, piece)?;
	}
	let notice = notice(&write, id)?;
	let notice = notice.as_deref();
	let told_at: Option<i64> = write.query_row(
		"SELECT told_at FROM workers WHERE id = ?1",
		[id],
		|row| row.get(0),
	)?;
	// From here on it is at work for all that look, and nobody else starts one
	// or tells it something beside this.
	write.execute(
		"UPDATE workers SET ended_at = NULL, told_at = NULL, is_done = 0,
			state = 'begins', needs = NULL, waits_told_at = NULL, seen_at = ?2,
			silence_told_at = NULL, said = ?3, said_at = ?2,
			is_there = 1, to_say = NULL, turn = turn + 1 WHERE id = ?1",
		params![id, now.0, cut_off(text, notice)],
	)?;
	write.commit()?;
	let whose = (home, project);
	let what = (text, notice);
	let told = go_on(store, whose, &settings, (&worker, what), now);
	if let Err(why) = told {
		// Whoever wanted it told hears it now, and it stands as it did: an end
		// that nobody heard of is still to be told, with what stood on it, as who
		// stopped it. What came meanwhile is handed over next: it is not over
		// before that.
		let write = store.write()?;
		write.execute(
			"UPDATE workers SET state = ?3, is_done = ?4,
				said = CASE WHEN to_say IS NULL THEN ?7 ELSE ?5 END,
				said_at = CASE WHEN to_say IS NULL THEN ?8 ELSE said_at END,
				ended_at = CASE WHEN to_say IS NULL THEN ?2 END,
				told_at = CASE WHEN to_say IS NULL THEN ?6 END,
				turn = turn + 1
			 WHERE id = ?1 AND state = 'begins'",
			params![
				id,
				worker.ended_at.map(|it| it.0),
				own.does.word(),
				worker.is_done,
				notice,
				told_at,
				worker.said,
				worker.said_at.map(|it| it.0)
			],
		)?;
		write.commit()?;
		return Err(why);
	}
	Ok(format!("worker {id} \"{name}\" goes on with that"))
}

/// How it begins that a text may not have reached one.
const CUT_OFF: &str = "foreman was cut off while it told it something";

/// How it begins that a text did not.
const NOT_TOLD: &str = "it was not told what was kept for it";

/// What stands on one while it is told something, and stays there where whoever
/// tells it is cut off. `notice` is what stood there and nobody heard yet.
fn cut_off(text: &str, notice: Option<&str>) -> String {
	let before = notice.map_or_else(String::new, |it| format!("{it} Then "));
	format!("{before}{CUT_OFF}, so see whether that reached it: \"{text}\"")
}

/// What stands on one of a text that did not reach it, or may not have, as long
/// as whoever coordinates did not hear of it.
fn notice(write: &Connection, id: i64) -> Result<Option<String>> {
	let said: Option<String> = write.query_row(
		"SELECT said FROM workers WHERE id = ?1 AND told_at IS NULL
			UNION ALL SELECT NULL LIMIT 1",
		[id],
		|row| row.get(0),
	)?;
	Ok(said.filter(|it| it.contains(CUT_OFF) || it.contains(NOT_TOLD)))
}

/// Has one that is done go on with a text. It is noted as beginning already.
///
/// # Errors
/// That it does not go on, or was stopped meanwhile. How it stands is for the
/// caller to write then.
fn go_on(
	store: &mut Store,
	(home, project): (&Path, &str),
	settings: &Settings,
	(worker, (text, notice)): (&Worker, (&str, Option<&str>)),
	now: Moment,
) -> Result<()> {
	let folder = worker.folder.as_ref().map_or(home, Path::new);
	let (Some(session), Some(own)) = (&worker.claude, &worker.own) else {
		return refused("Claude Code never said which conversation it is");
	};
	// While its process is there, Claude Code would start a copy.
	let _ = claude(home, settings, folder, &["stop", &own.job]);
	// Options would do so too: it has those that it began with.
	let words = ["--resume", session, "--bg", "--", text];
	let said = claude(home, settings, folder, &words);
	let named = said.as_ref().ok().and_then(|said| id_in(said));
	if let Some(job) = named.filter(|it| *it != own.job) {
		let _ = claude(home, settings, folder, &["stop", &job]);
		return refused(format!(
			"Claude Code did not go on with the same conversation: {}",
			clip(&line(&said.unwrap_or_default()), 300)
		));
	}
	let is_named = said.as_ref().is_ok_and(|said| id_in(said).is_some());
	if !is_named {
		// It may go on all the same, as where it took too long, or where it did
		// as it was told and named no session.
		let is_open = said
			.as_ref()
			.err()
			.is_none_or(|why| why.to_string().contains(link::TOO_LONG));
		let goes_on = listed(home, settings).is_ok_and(|all| {
			let it = all.iter().find(|it| it.id == own.job);
			it.is_some_and(|it| !it.does().is_over())
		});
		if !goes_on {
			// Where it may still go on, a later look finds out.
			return if is_open { Ok(()) } else { said.map(|_| ()) };
		}
	}
	let whose = (worker.id, &*own.job, None);
	settle(store, home, settings, whose, (notice, Some(now)))?;
	let write = store.write()?;
	let on = (worker.piece, None);
	happened::note(&write, project, on, now, "worker told", text)?;
	write.commit()?;
	Ok(())
}

/// Stops one. What it said stays, and it can be told to go on. `by` is the
/// session that wants it stopped; `None` for the person.
///
/// # Errors
/// That there is none at work, or what Claude Code said.
pub fn stop(
	store: &mut Store,
	(home, project): (&Path, &str),
	id: i64,
	by: Option<&str>,
	now: Moment,
) -> Result<String> {
	let write = store.write()?;
	let (worker, own) = find(&write, project, id)?;
	let name = &worker.name;
	if worker.ended_at.is_some() {
		return refused(format!("worker {id} is not at work any more"));
	}
	if own.does == Does::Ends {
		return refused(format!("worker {id} is being stopped already"));
	}
	// Whoever stopped it knows; others are told.
	let is_known = by.is_some_and(|it| it == worker.session);
	let said = if by.is_none() { BY_PERSON } else { BY_OTHER };
	let by = match by {
		None => "by you",
		Some(_) if is_known => "by the session",
		Some(_) => "by another session",
	};
	let words = format!("{name}: stopped {by}");
	let on = (worker.piece, None);
	if own.does == Does::Begins {
		// Whoever is at that sees this, and ends it.
		write.execute(
			"UPDATE workers SET state = 'ends', to_say = NULL, said_at = ?2,
				told_at = CASE WHEN ?3 THEN ?2 END,
				said = CASE WHEN ?3 THEN NULL ELSE ?4 END, turn = turn + 1
			 WHERE id = ?1",
			params![id, now.0, is_known, said],
		)?;
		happened::note(&write, project, on, now, "worker ended", &words)?;
		write.commit()?;
		return Ok(format!(
			"worker {id} \"{name}\" was just beginning: it is ended as soon as \
			 it is there"
		));
	}
	drop(write);
	let settings = Settings::of(home, Path::new(project));
	claude(home, &settings, home, &["stop", &own.job])?;
	let write = store.write()?;
	let is_stopped = write.execute(
		"UPDATE workers SET ended_at = ?2, state = 'stopped', is_there = 0,
			told_at = CASE WHEN ?3 THEN ?2 END,
			said = CASE WHEN ?3 THEN said ELSE ?4 END,
			said_at = ?2, to_say = NULL, is_done = 0, turn = turn + 1
		 WHERE id = ?1 AND turn = ?5",
		params![id, now.0, is_known, said, own.turn],
	)? > 0;
	if !is_stopped {
		return refused(format!(
			"worker {id} was told something at this moment: see how it stands, \
			 and stop it again"
		));
	}
	happened::note(&write, project, on, now, "worker ended", &words)?;
	write.commit()?;
	Ok(format!(
		"worker {id} \"{name}\" is stopped. Its conversation stays"
	))
}

/// Whether nothing speaks against it that one is over which Claude Code has as
/// `blocked` or `working`: nothing of it runs or is still to reach it. One that
/// is called working has to be idle too, and all of that has to be written:
/// another version may keep something else. Whether its turn is over is for its
/// conversation to say, for this is written before or after it.
fn may_be_over(state: &str, known: &Value) -> bool {
	let count = |what: &str| known["inFlight"][what].as_u64();
	let all = [count("tasks"), count("queued")];
	match state {
		"blocked" => all.iter().all(|it| it.unwrap_or(0) == 0),
		"working" => {
			known["tempo"] == "idle" && all.iter().all(|it| *it == Some(0))
		}
		_ => false,
	}
}

/// What one left running that said how its work went and has ended its turn. It
/// may work, as a build does, or wait for input that never comes: nothing tells
/// the two apart for certain, so nothing here ends by it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Left {
	/// The word that it ended with.
	how: &'static str,
	/// When it said that, where its conversation has it.
	said_at: Option<Moment>,
	/// How many things of it run.
	count: usize,
	/// What they are and since when, where that is known of each.
	what: Vec<(String, Option<Moment>)>,
}

impl Left {
	/// Under which name it is noted that a session was told of it: another for
	/// each time that the worker ended its turn.
	pub(super) fn mark(&self, worker: &Worker) -> String {
		let turn = || worker.own.as_ref().map_or(0, |own| own.turn);
		let end = self.said_at.map_or_else(turn, |it| it.0);
		format!("left {} {end}", worker.id)
	}

	/// Whether it is long enough ago to speak of it.
	pub(super) fn is_due(&self, now: Moment) -> bool {
		self.said_at.is_none_or(|at| now.0 - at.0 >= LEFT_MS)
	}

	/// The facts, to go on after who it is: `ended with passed, and something that
	/// it started still runs: "cat > notes.txt", for 16 min`.
	pub(super) fn words(&self, now: Moment) -> String {
		let runs = if self.count == 1 {
			"something that it started still runs".to_owned()
		} else {
			format!("{} things that it started still run", self.count)
		};
		let what: Vec<String> = self
			.what
			.iter()
			.map(|(label, since)| {
				let since = since.map(|at| lasting(now.seconds_since(at)));
				let since =
					since.map_or_else(String::new, |it| format!(", for {it}"));
				format!("\"{label}\"{since}")
			})
			.collect();
		let colon = if what.is_empty() { "" } else { ": " };
		let what = what.join("; ");
		format!("ended with {}, and {runs}{colon}{what}", self.how)
	}
}

/// What can be done about that, for whoever coordinates.
pub(super) fn left_advice(is_at_step: bool) -> String {
	let (goes_on, stops) = if is_at_step {
		(
			"Its step goes on",
			"Stopping the worker counts its step as stopped; go_on with the \
			 next step then goes past it",
		)
	} else {
		(
			"It counts as at work",
			"Or stop the worker, whose conversation stays",
		)
	};
	format!(
		"{goes_on} until that has ended: foreman cannot tell work from waiting, \
		 and ends neither. If it works, leave it. If it was forgotten, such as \
		 one that waits for input, end that command alone; the worker is then \
		 woken and says once more how it ended. {stops}."
	)
}

/// What one left running, where it said how its work went and has nothing more to
/// do but that. `None` for one that waits for the person, who is told of as such.
pub(super) fn left(home: &Path, worker: &Worker) -> Option<Left> {
	/// How much of what runs is shown, in columns.
	const SHOWN: usize = 120;
	let own = worker.own.as_ref().filter(|it| it.does == Does::Works)?;
	let known = kept(home, &own.job);
	let count = known["inFlight"]["tasks"].as_u64().filter(|it| *it > 0)?;
	let is_to_hear = known["inFlight"]["queued"].as_u64() > Some(0);
	if is_to_hear || known["tempo"] == "active" {
		return None;
	}
	let (report, said_at) = worker.end_of_turn(home)?;
	let how = flow::said_how(&report)?;
	let count = usize::try_from(count).unwrap_or(usize::MAX);
	// What is over may stand there too, and not always with its end: so they are
	// named only where they are as many as run.
	let what: Vec<_> = known["fan"]
		.as_array()
		.into_iter()
		.flatten()
		.filter(|it| it["doneAt"].is_null())
		.filter_map(|it| {
			let label = clip(&line(it["label"].as_str()?), SHOWN);
			Some((label, it["startedAt"].as_i64().map(Moment)))
		})
		.collect();
	Some(Left {
		how,
		said_at,
		count,
		what: if what.len() == count {
			what
		} else {
			Vec::new()
		},
	})
}

/// Brings what is known of these up to date by what Claude Code says; without an
/// answer all stays as it was.
pub(super) fn update(
	read: &Connection,
	(home, project): (&Path, &str),
	all: &mut [Worker],
	now: Moment,
) -> Result<()> {
	let is_due =
		|it: &Worker| it.own.is_some() && !it.is_begun_by_somebody(now);
	if !all.iter().any(is_due) {
		return Ok(());
	}
	let settings = Settings::of(home, Path::new(project));
	let listed = match listed(home, &settings) {
		Ok(listed) => listed,
		Err(why) => {
			let is_lost = |it: &&mut Worker| {
				it.is_between() && now.0 - it.seen_at.0 >= UNASKED_MS
			};
			for worker in all.iter_mut().filter(is_lost) {
				let Some(own) = &mut worker.own else { continue };
				own.does = if own.does == Does::Ends {
					Does::Stopped
				} else {
					Does::Failed
				};
				// What it was being told may not have reached it.
				let before = worker.said.take();
				let before =
					before.map_or_else(String::new, |it| format!("{it} Then "));
				worker.said = Some(format!(
					"{before}Claude Code cannot be asked about it: {why}. See \
					 with \"claude agents\" whether it is there"
				));
			}
			return Ok(());
		}
	};
	for worker in all.iter_mut().filter(|it| is_due(it)) {
		let Some(mut own) = worker.own.clone() else {
			continue;
		};
		if own.job.is_empty() {
			let folder = worker.folder.as_ref().map_or(home, Path::new);
			let name = worker
				.piece
				.map_or_else(String::new, |it| called(it, &worker.name));
			let whose = (folder, &*name, worker.began_at);
			if let Some(it) = unnoted(read, &listed, whose)? {
				own.job.clone_from(&it.id);
			} else {
				// Whoever stopped it is not to see it begun anew.
				if own.does == Does::Ends {
					own.does = Does::Stopped;
				} else {
					own.does = Does::Failed;
					worker.said = Some(NEVER.into());
				}
				worker.own = Some(own);
				continue;
			}
		}
		let found = listed.iter().find(|it| it.id == own.job);
		if found.is_none() && now.0 - worker.began_at.0 < APPEARS_MS {
			continue;
		}
		if worker.claude.is_none() {
			let session = found.map(|it| it.session_id.clone());
			worker.claude = session.filter(|it| !it.is_empty());
		}
		let does = found.map_or(Does::Stopped, Listed::does);
		let known = kept(home, &own.job);
		// What it left running is of its work too.
		let is_busy = known["inFlight"]["tasks"].as_u64() > Some(0);
		// Claude Code goes by how its last words sound, also where it said how
		// its step went; and by the process, which may be gone since.
		let state = found.map_or("", |it| &*it.state);
		let end = if may_be_over(state, &known)
			&& flow::is_at_step(read, worker.id)?
		{
			// Words that are newer than a text whose teller was cut off are of
			// that text, and no end of the step before it.
			let is_cut_off = own.does == Does::Begins
				&& worker.said.as_ref().is_some_and(|it| it.contains(CUT_OFF));
			let told_at = worker.said_at.filter(|_| is_cut_off);
			worker
				.end_of_turn(home)
				.filter(|(_, at)| told_at.is_none_or(|told| *at <= Some(told)))
		} else {
			None
		};
		let has_said_how =
			end.as_ref().is_some_and(|(it, _)| flow::has_said_how(it));
		let is_long_over = state == "working"
			&& end.and_then(|(_, at)| at).is_some_and(|at| {
				// Something of it may have run on after its words. That it
				// ended changed the file.
				let file = kept_in(home, &own.job);
				let still = file.and_then(|it| super::changed_at(&it));
				let since = still.map_or(at, |it| it.max(at));
				now.0 - since.0 >= SILENT_END_MS
			});
		let does = match does {
			Does::Waits | Does::Works | Does::Stopped if has_said_how => {
				Does::Done
			}
			Does::Works if is_long_over => Does::Done,
			does => does,
		};
		own.does = match does {
			// See `tend`.
			_ if own.does == Does::Ends && !does.is_over() => Does::Ends,
			_ if own.does == Does::Ends => Does::Stopped,
			Does::Done if is_busy => Does::Works,
			does => does,
		};
		own.needs = (own.does == Does::Waits).then(|| {
			let words = known["needs"].as_str().map(line);
			let listed = found.and_then(|it| it.waiting_for.clone());
			let words = words.filter(|it| !it.is_empty()).or(listed);
			clip(&words.unwrap_or_else(|| "an answer".into()), 300)
		});
		worker.own = Some(own);
	}
	Ok(())
}

impl Worker {
	/// Whether somebody began something with it of which it is not known what
	/// came of it, whether they are still at it or gone.
	pub(super) fn is_between(&self) -> bool {
		self.own.as_ref().is_some_and(|own| own.does.is_between())
	}

	/// Whether somebody is starting it, stopping it as it starts, or telling it
	/// something, who alone knows how it does.
	pub(super) fn is_begun_by_somebody(&self, now: Moment) -> bool {
		self.is_between() && now.0 - self.seen_at.0 < BEGINS_MS
	}
}

impl Worker {
	/// What it ended its turn with, and when; `None` while it is in one.
	fn end_of_turn(&self, home: &Path) -> Option<(String, Option<Moment>)> {
		let file = transcript_of(home, self.claude.as_deref()?)?;
		super::end_of_turn(&super::tail(&file)?)
	}

	/// What one said last, or else what is left on it.
	fn report_or_said(&self, home: &Path) -> Option<String> {
		report(home, self).or_else(|| self.said.clone())
	}
}

/// What one said last, whole, once it is over.
pub(super) fn report(home: &Path, worker: &Worker) -> Option<String> {
	let file = transcript_of(home, worker.claude.as_deref()?)?;
	super::last_text(&super::tail(&file)?)
}

/// Keeps the report of one that is done on its piece, as an agent's is. Where it
/// says the same as the one before, it is a new one only if the worker was given
/// something in between.
pub(super) fn keep_report(
	write: &Connection,
	project: &str,
	worker: &Worker,
	report: &str,
	now: Moment,
) -> Result<()> {
	let Some(piece) = worker.piece else {
		return Ok(());
	};
	let by = Writer {
		agent: worker.claude.clone(),
		name: Some(worker.name.clone()),
	};
	let whose = (&Subject::Piece(piece), &by);
	let what = (NoteKind::Report, report);
	let tasked_at: i64 = write.query_row(
		"SELECT COALESCE(tasked_at, began_at) FROM workers WHERE id = ?1",
		[worker.id],
		|row| row.get(0),
	)?;
	// What it was given may have been handed over as its last report was kept.
	let since = Moment(tasked_at + 1);
	if reported_on(write, project, worker, since)?.is_some() {
		return agent_notes::keep(write, project, whose, what, now);
	}
	agent_notes::keep_anew(write, project, whose, what, now)
}

/// The piece on which an earlier report of one that is over is kept than its
/// last, where one is.
///
/// # Errors
/// That it could not be read.
pub(super) fn reported_before(
	read: &Connection,
	project: &str,
	worker: &Worker,
) -> Result<Option<PieceId>> {
	let Some(piece) = worker.piece else {
		return Ok(None);
	};
	let count: i64 = read.query_row(
		"SELECT COUNT(*) FROM agent_notes WHERE project = ?1 AND agent = ?2
			AND kind = ?3 AND piece = ?4",
		params![project, worker.claude, NoteKind::Report.name(), piece.0],
		|row| row.get(0),
	)?;
	// Of one that is done the last is its own.
	Ok((count > i64::from(worker.is_done)).then_some(piece))
}

/// The piece on which a report of a worker is kept that is not older than a
/// moment, where one is: that of one which was stopped or only watched is not.
///
/// # Errors
/// That it could not be read.
pub(crate) fn reported_on(
	read: &Connection,
	project: &str,
	worker: &Worker,
	since: Moment,
) -> Result<Option<PieceId>> {
	Ok(read
		.query_row(
			"SELECT piece FROM agent_notes WHERE project = ?1 AND agent = ?2
				AND kind = ?3 AND at >= ?4 AND piece IS NOT NULL
			 ORDER BY id DESC LIMIT 1",
			params![project, worker.claude, NoteKind::Report.name(), since.0],
			|row| row.get(0).map(PieceId),
		)
		.optional()?)
}

/// Does what is due for those that foreman started: gives what was kept for one
/// that is done by now, stops the processes of those that are over for a while,
/// and has new ones join the topic of whoever started them in the ledger. Only a
/// chat that coordinates does this, now and then, since it may take seconds.
///
/// # Errors
/// That the record could not be read or written.
pub fn tend(
	store: &mut Store,
	(home, project): (&Path, &str),
	now: Moment,
) -> Result<()> {
	let mut asked = store.read().prepare(&format!(
		"SELECT {WORKER} FROM workers WHERE project = ?1 AND job IS NOT NULL
			AND (ended_at IS NULL OR (is_there AND ended_at < ?2))"
	))?;
	let rows = asked.query_map(params![project, now.0 - IDLE_MS], worker_of)?;
	let all = rows.collect::<rusqlite::Result<Vec<_>>>()?;
	drop(asked);
	if all.is_empty() {
		return Ok(());
	}
	let settings = Settings::of(home, Path::new(project));
	for worker in &all {
		let Some(own) = &worker.own else { continue };
		if worker.ended_at.is_some() {
			// Only one of several that look does it.
			let write = store.write()?;
			let is_mine = write.execute(
				"UPDATE workers SET is_there = 0 WHERE id = ?1 AND is_there
					AND ended_at IS NOT NULL AND turn = ?2",
				params![worker.id, own.turn],
			)? > 0;
			write.commit()?;
			if is_mine {
				let _ = claude(home, &settings, home, &["stop", &own.job]);
			}
			continue;
		}
		if worker.is_begun_by_somebody(now) {
			continue;
		}
		// Whoever began it is gone, and was to end it. With the next look it is
		// over.
		if own.does == Does::Ends {
			if !own.job.is_empty() {
				let _ = claude(home, &settings, home, &["stop", &own.job]);
			}
			continue;
		}
		if settings.reads_ledger
			&& now.0 - worker.began_at.0 < JOINS_MS
			&& let Some(chat) = &worker.claude
		{
			ledger::join_topic(home, project, (chat, &worker.session));
		}
		let Some(text) = own.to_say.as_deref().filter(|_| own.does.is_over())
		else {
			continue;
		};
		// One before it may have taken a while.
		let now = Moment::now();
		// What it says now is gone from sight with its next words.
		let said = report(home, worker).filter(|_| own.does == Does::Done);
		let write = store.write()?;
		let notice = notice(&write, worker.id)?;
		let notice = notice.as_deref();
		let is_mine = write.execute(
			"UPDATE workers SET to_say = NULL, state = 'begins', seen_at = ?3,
				said = ?4, said_at = ?3, turn = turn + 1
			 WHERE id = ?1 AND turn = ?5 AND to_say = ?2 AND ended_at IS NULL",
			params![worker.id, text, now.0, cut_off(text, notice), own.turn],
		)? > 0;
		if let Some(said) = said.filter(|_| is_mine) {
			keep_report(&write, project, worker, &said, now)?;
		}
		write.commit()?;
		if !is_mine {
			continue;
		}
		let told = assert_may(home, &settings, now).and_then(|()| {
			let whose = (home, project);
			go_on(store, whose, &settings, (worker, (text, notice)), now)
		});
		if let Err(why) = told {
			// It is over with the next look, and whoever coordinates hears
			// that this did not reach it.
			let write = store.write()?;
			let before =
				notice.map_or_else(String::new, |it| format!("{it} Then "));
			let words =
				format!("{before}{NOT_TOLD}: {why}. That was: \"{text}\"");
			write.execute(
				"UPDATE workers SET said = ?2, said_at = ?3, state = ?4,
					turn = turn + 1 WHERE id = ?1 AND state = 'begins'",
				params![worker.id, words, now.0, own.does.word()],
			)?;
			write.commit()?;
		}
	}
	Ok(())
}

/// Whether a session is a worker that foreman started: it works for another and
/// keeps no record of its own.
///
/// # Errors
/// That it could not be read.
pub fn is_one(read: &Connection, session: &str) -> Result<bool> {
	Ok(read.query_row(
		"SELECT EXISTS (SELECT 1 FROM workers
			WHERE claude = ?1 AND job IS NOT NULL)",
		[session],
		|row| row.get(0),
	)?)
}

/// The command that opens one in a terminal, for the person to see what it does
/// and to answer it.
///
/// # Errors
/// That there is none, or that Claude Code's program is not found.
pub fn attach(
	read: &Connection,
	(home, project): (&Path, &str),
	id: i64,
) -> Result<Command> {
	let (worker, own) = find(read, project, id)?;
	if own.job.is_empty() {
		return refused("it is just beginning: try again in a moment");
	}
	let settings = Settings::of(home, Path::new(project));
	let mut command = Command::new(program(home, &settings)?);
	command.args(["attach", &own.job]);
	command.current_dir(worker.folder.as_ref().map_or(home, Path::new));
	Ok(command)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_id_is_read_from_what_claude_prints() {
		let said = "backgrounded · 3cefc2e6 · probe-one\n  claude agents";
		assert_eq!(id_in(said).as_deref(), Some("3cefc2e6"));
		assert_eq!(id_in("backgrounded · 9e31\n").as_deref(), Some("9e31"));
		assert_eq!(id_in("Workspace not trusted."), None);
	}

	#[test]
	fn a_size_is_read_from_foremans_own_types() {
		assert_eq!(size_in("foreman:worker-120k"), Some(120));
		assert_eq!(size_in("worker-67k"), Some(67));
		assert_eq!(size_in("general-purpose"), None);
	}

	#[test]
	fn one_without_a_process_does_not_work_any_more() {
		let of = |text: &str| {
			serde_json::from_str::<Listed>(text)
				.expect("it reads")
				.does()
		};
		assert_eq!(of(r#"{"id":"a","pid":1,"state":"working"}"#), Does::Works);
		assert_eq!(of(r#"{"id":"a","pid":1,"state":"blocked"}"#), Does::Waits);
		assert_eq!(of(r#"{"id":"a","state":"working"}"#), Does::Stopped);
		assert_eq!(of(r#"{"id":"a","state":"done"}"#), Does::Done);
	}
}
