//! The record's file.
//!
//! One `SQLite` database holds the work of every project. Many programs open it
//! at once: one for each thing the plugin asks, each job that runs, each view.
//! So nothing is kept in memory between two calls, and every write is one
//! transaction that takes the write lock at its start: what it goes by is
//! still so when it writes. Every value is bound to its statement, never put
//! into the SQL.

use std::{
	fs,
	path::Path,
	thread,
	time::{Duration, Instant},
};

use rusqlite::{Connection, ErrorCode, Transaction, TransactionBehavior};

use crate::trouble::{Result, Trouble};

/// The schema this program reads and writes, kept as the file's
/// `user_version`: the first one and an upgrade for each after it, so that none
/// can be added and never made.
#[expect(clippy::cast_possible_wrap, reason = "there are a few")]
pub(crate) const SCHEMA_VERSION: i64 = 1 + UPGRADES.len() as i64;

/// How long to wait for another program's transaction.
const PATIENCE: Duration = Duration::from_secs(5);

/// Every table. Times are in milliseconds since 1970, and a time that is null
/// says that the thing has not happened.
///
/// - `sessions` are Claude's, by its own IDs. `is_on` is set where the person
///   turned orchestrating on by hand, `told_percent` is the last mark of the
///   context's size that it was told of, and `kept` what it last asked its
///   compaction to keep.
/// - `pieces` and `waves` are the work, and `piece_refs` what belongs to a
///   piece in any number: tickets, sections, files to read, decisions that
///   hold it up, and steps left out.
/// - `agents` are those a session started; the size of an agent's context is
///   the last that was told, also once it ended. `full_told_at` is when it was
///   reminded of its notes as it filled up, and null again once it was
///   compacted; `compacts_at` the size at which it compacts where that is less
///   than its model's window, and `keep` what its session wants kept then.
/// - `workers` are those with a `job` that foreman had Claude Code start in the
///   background, and programs that were started outside of a chat and named to
///   foreman, which only watches them.
/// - `jobs` are the runner's commands, each its own result once it ended;
///   `holds` says why an older result still counts.
/// - `step_reports` are of the steps that the settings add: what the session
///   named as the report of one, or, where `agent` is set, what the agent was
///   called that did it; and the code that was there then, or that the agent
///   began with, which `agents` has as `began_tree`.
/// - `plan_releases` has what is settled of a plan's releases, whose rows name
///   them as what they are for: when the list was closed, and by which decision,
///   or by none where the person did it in the view; and as `news` what they
///   changed since of one under way. `plan_mended` are the small faults that
///   were mended for one and are in no row.
/// - `landings` has what each landing lacked: null until somebody looked, and
///   empty where all was there.
/// - `told` has what a session was told once: of what it took over, of full
///   checks of a commit that is behind, and of agents compacted often. What
///   begins with `to tell` there it has yet to hear of its plan: that is taken
///   out once it has.
/// - `happened` has what the person can look back on.
const SCHEMA: &str = "
CREATE TABLE sessions (
  id TEXT PRIMARY KEY,
  project TEXT NOT NULL,
  began_at INTEGER NOT NULL,
  seen_at INTEGER NOT NULL,
  ended_at INTEGER,
  is_on INTEGER NOT NULL DEFAULT 0,
  tokens INTEGER,
  window INTEGER,
  told_percent INTEGER NOT NULL DEFAULT 0,
  compacted_at INTEGER,
  kept TEXT,
  kept_at INTEGER,
  given_to TEXT,
  given_at INTEGER,
  given_told_at INTEGER,
  taken_from TEXT,
  taken_shown_at INTEGER,
  asked_ledger_at INTEGER
);
CREATE TABLE told (
  session TEXT NOT NULL,
  what TEXT NOT NULL,
  PRIMARY KEY (session, what)
);
CREATE INDEX sessions_of ON sessions (project);
CREATE TABLE waves (
  project TEXT NOT NULL,
  name TEXT NOT NULL,
  session TEXT NOT NULL,
  branch TEXT NOT NULL,
  worktree TEXT,
  base TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  dropped_at INTEGER,
  dropped_why TEXT,
  last_commit TEXT,
  landed_at INTEGER,
  landed_commit TEXT,
  is_told INTEGER NOT NULL DEFAULT 0,
  retired_at INTEGER,
  PRIMARY KEY (project, name)
);
CREATE TABLE pieces (
  project TEXT NOT NULL,
  number INTEGER NOT NULL,
  session TEXT NOT NULL,
  name TEXT NOT NULL,
  kind TEXT NOT NULL,
  branch TEXT NOT NULL,
  worktree TEXT,
  base TEXT NOT NULL,
  wave TEXT,
  rank INTEGER NOT NULL,
  created_at INTEGER NOT NULL,
  dropped_at INTEGER,
  dropped_why TEXT,
  last_commit TEXT,
  landed_at INTEGER,
  landed_commit TEXT,
  is_told INTEGER NOT NULL DEFAULT 0,
  retired_at INTEGER,
  PRIMARY KEY (project, number)
);
CREATE TABLE piece_refs (
  project TEXT NOT NULL,
  piece INTEGER NOT NULL,
  what TEXT NOT NULL,
  value TEXT NOT NULL,
  note TEXT,
  PRIMARY KEY (project, piece, what, value)
);
CREATE TABLE follow_ups (
  id INTEGER PRIMARY KEY,
  project TEXT NOT NULL,
  session TEXT NOT NULL,
  piece INTEGER,
  what TEXT NOT NULL,
  due TEXT NOT NULL,
  due_on TEXT,
  created_at INTEGER NOT NULL,
  done_at INTEGER,
  dropped_at INTEGER
);
CREATE TABLE approvals (
  project TEXT NOT NULL,
  decision TEXT NOT NULL,
  session TEXT NOT NULL,
  question TEXT NOT NULL,
  answer TEXT NOT NULL,
  given_at INTEGER NOT NULL,
  marked_at INTEGER NOT NULL,
  ended_at INTEGER,
  PRIMARY KEY (project, decision)
);
CREATE TABLE notes (
  id INTEGER PRIMARY KEY,
  project TEXT NOT NULL,
  session TEXT NOT NULL,
  piece INTEGER,
  text TEXT NOT NULL,
  at INTEGER NOT NULL,
  retired_at INTEGER
);
CREATE TABLE flags (
  id INTEGER PRIMARY KEY,
  project TEXT NOT NULL,
  piece INTEGER NOT NULL,
  opened_at INTEGER NOT NULL,
  closed_at INTEGER
);
CREATE TABLE flag_lines (
  id INTEGER PRIMARY KEY,
  flag INTEGER NOT NULL REFERENCES flags(id),
  is_persons INTEGER NOT NULL,
  text TEXT NOT NULL,
  at INTEGER NOT NULL,
  told_at INTEGER
);
CREATE TABLE agents (
  id TEXT PRIMARY KEY,
  project TEXT NOT NULL,
  session TEXT NOT NULL,
  piece INTEGER,
  title TEXT NOT NULL,
  task TEXT NOT NULL,
  model TEXT,
  began_at INTEGER NOT NULL,
  seen_at INTEGER NOT NULL,
  waits_since INTEGER,
  silence_told_at INTEGER,
  ended_at INTEGER,
  ended_how TEXT,
  reported_at INTEGER,
  is_unfinished INTEGER NOT NULL DEFAULT 0,
  transcript TEXT
);
CREATE INDEX agents_of ON agents (project, session, ended_at);
CREATE TABLE jobs (
  id INTEGER PRIMARY KEY,
  project TEXT NOT NULL,
  piece INTEGER,
  wave TEXT,
  kind TEXT NOT NULL,
  part TEXT,
  why TEXT,
  command TEXT NOT NULL,
  folder TEXT NOT NULL,
  host TEXT NOT NULL DEFAULT '',
  expects INTEGER NOT NULL,
  is_alone INTEGER NOT NULL,
  most_bytes INTEGER,
  most_seconds INTEGER NOT NULL,
  asked_at INTEGER NOT NULL,
  waits_seen_at INTEGER,
  began_at INTEGER,
  ended_at INTEGER,
  runner TEXT,
  process TEXT,
  held INTEGER NOT NULL DEFAULT 0,
  peak INTEGER NOT NULL DEFAULT 0,
  ran_ms INTEGER NOT NULL DEFAULT 0,
  stop_asked_at INTEGER,
  stop_told_at INTEGER,
  exit INTEGER,
  ended_by TEXT,
  tree TEXT,
  commit_id TEXT,
  untracked TEXT,
  code TEXT,
  failed TEXT,
  log TEXT
);
CREATE INDEX jobs_open ON jobs (ended_at, host);
CREATE INDEX jobs_of ON jobs (project, piece, wave, kind);
CREATE TABLE holds (
  project TEXT NOT NULL,
  subject TEXT NOT NULL,
  step TEXT NOT NULL,
  part TEXT NOT NULL DEFAULT '',
  tree TEXT NOT NULL,
  why TEXT NOT NULL,
  at INTEGER NOT NULL,
  PRIMARY KEY (project, subject, step, part)
);
CREATE TABLE reviews_kept (
  project TEXT NOT NULL,
  piece INTEGER NOT NULL,
  review TEXT NOT NULL,
  facts TEXT NOT NULL,
  PRIMARY KEY (project, piece, review)
);
CREATE TABLE happened (
  id INTEGER PRIMARY KEY,
  project TEXT NOT NULL,
  piece INTEGER,
  wave TEXT,
  at INTEGER NOT NULL,
  what TEXT NOT NULL,
  detail TEXT NOT NULL
);
CREATE INDEX happened_of ON happened (project, at);
CREATE TABLE looks (
  project TEXT PRIMARY KEY,
  left_at INTEGER NOT NULL
);
PRAGMA user_version = 1;
";

/// What each version after the first adds to the tables, in turn. A record that
/// is just made goes through them too, so that all are the same.
///
/// Each also sets `application_id` to the oldest schema whose programs may go on
/// using the record: that of the last upgrade that did more than add. One that
/// does more has to name its own, or older programs would write what no longer
/// fits.
const UPGRADES: [&str; 21] = [
	"
ALTER TABLE agents ADD COLUMN tokens INTEGER;
ALTER TABLE agents ADD COLUMN window INTEGER;
ALTER TABLE agents ADD COLUMN compactions INTEGER NOT NULL DEFAULT 0;
ALTER TABLE agents ADD COLUMN full_told_at INTEGER;
PRAGMA user_version = 2;
",
	"
ALTER TABLE agents ADD COLUMN compacts_at INTEGER;
ALTER TABLE agents ADD COLUMN keep TEXT;
PRAGMA user_version = 3;
",
	"
ALTER TABLE jobs ADD COLUMN cores INTEGER NOT NULL DEFAULT 0;
ALTER TABLE jobs ADD COLUMN cpu_ms INTEGER NOT NULL DEFAULT 0;
PRAGMA user_version = 4;
",
	"
CREATE TABLE handoffs (
  id INTEGER PRIMARY KEY,
  project TEXT NOT NULL,
  piece INTEGER,
  wave TEXT,
  job INTEGER,
  notes TEXT NOT NULL,
  only_failed INTEGER NOT NULL,
  code TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  told_at INTEGER,
  warned_at INTEGER
);
ALTER TABLE jobs ADD COLUMN steps INTEGER NOT NULL DEFAULT 1;
ALTER TABLE jobs ADD COLUMN steps_done INTEGER NOT NULL DEFAULT 0;
PRAGMA user_version = 5;
",
	"
CREATE TABLE plans (
  project TEXT NOT NULL,
  number INTEGER NOT NULL,
  session TEXT NOT NULL,
  name TEXT NOT NULL,
  about TEXT NOT NULL,
  decision TEXT,
  approved_at INTEGER,
  created_at INTEGER NOT NULL,
  began INTEGER NOT NULL,
  seen_main TEXT,
  is_held_back INTEGER NOT NULL DEFAULT 0,
  tried_main TEXT,
  tried_at INTEGER NOT NULL DEFAULT 0,
  seen INTEGER,
  is_due INTEGER NOT NULL DEFAULT 0,
  looked_at INTEGER NOT NULL DEFAULT 0,
  closed_at INTEGER,
  PRIMARY KEY (project, number)
);
CREATE TABLE plan_rows (
  project TEXT NOT NULL,
  plan INTEGER NOT NULL,
  number INTEGER NOT NULL,
  label TEXT,
  title TEXT NOT NULL,
  part_of INTEGER,
  rank INTEGER NOT NULL,
  note TEXT,
  target TEXT,
  held_why TEXT,
  held_until TEXT,
  is_complete INTEGER NOT NULL DEFAULT 0,
  done_at INTEGER,
  left_open TEXT,
  dropped_why TEXT,
  dropped_at INTEGER,
  added_at INTEGER NOT NULL,
  PRIMARY KEY (project, plan, number)
);
CREATE TABLE plan_ties (
  project TEXT NOT NULL,
  plan INTEGER NOT NULL,
  row INTEGER NOT NULL,
  kind TEXT NOT NULL,
  value TEXT NOT NULL,
  UNIQUE (project, plan, row, kind, value)
);
CREATE TABLE plan_told (
  project TEXT NOT NULL,
  plan INTEGER NOT NULL,
  piece INTEGER NOT NULL,
  gone_at INTEGER,
  PRIMARY KEY (project, plan, piece)
);
CREATE TABLE plan_changes (
  id INTEGER PRIMARY KEY,
  project TEXT NOT NULL,
  plan INTEGER NOT NULL,
  row INTEGER,
  at INTEGER NOT NULL,
  what TEXT NOT NULL,
  why TEXT NOT NULL
);
PRAGMA user_version = 6;
PRAGMA application_id = 5;
",
	"
CREATE TABLE landings (
  id INTEGER PRIMARY KEY,
  project TEXT NOT NULL,
  piece INTEGER,
  wave TEXT,
  at INTEGER NOT NULL,
  lacks TEXT,
  asked_at INTEGER,
  why TEXT
);
CREATE INDEX landings_of ON landings (project, piece, wave);
ALTER TABLE jobs ADD COLUMN is_in_copy INTEGER NOT NULL DEFAULT 0;
ALTER TABLE follow_ups ADD COLUMN wave TEXT;
ALTER TABLE follow_ups ADD COLUMN corrects INTEGER;
ALTER TABLE follow_ups ADD COLUMN ended_why TEXT;
ALTER TABLE notes ADD COLUMN kind TEXT NOT NULL DEFAULT 'person';
ALTER TABLE notes ADD COLUMN wave TEXT;
ALTER TABLE notes ADD COLUMN corrects INTEGER;
PRAGMA user_version = 7;
",
	"
CREATE TABLE costs (
  session TEXT NOT NULL,
  project TEXT NOT NULL,
  day TEXT NOT NULL,
  amount INTEGER NOT NULL,
  is_unsure INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (session, project, day)
);
CREATE INDEX costs_on ON costs (day);
CREATE TABLE cost_seen (
  session TEXT NOT NULL,
  run INTEGER NOT NULL,
  total INTEGER NOT NULL,
  PRIMARY KEY (session, run)
);
ALTER TABLE agents ADD COLUMN cost INTEGER;
ALTER TABLE agents ADD COLUMN cost_total INTEGER;
ALTER TABLE agents ADD COLUMN cost_run INTEGER;
PRAGMA user_version = 8;
",
	"
ALTER TABLE sessions ADD COLUMN is_working INTEGER;
ALTER TABLE sessions ADD COLUMN turned_at INTEGER;
CREATE TABLE session_runs (
  session TEXT NOT NULL,
  id TEXT NOT NULL,
  what TEXT NOT NULL,
  since INTEGER NOT NULL,
  PRIMARY KEY (session, id)
);
ALTER TABLE agents ADD COLUMN left_since INTEGER;
ALTER TABLE plan_rows ADD COLUMN begun_at INTEGER;
ALTER TABLE plan_rows ADD COLUMN built_at INTEGER;
CREATE TABLE agent_notes (
  id INTEGER PRIMARY KEY,
  project TEXT NOT NULL,
  piece INTEGER,
  wave TEXT,
  agent TEXT,
  name TEXT,
  kind TEXT NOT NULL,
  text TEXT NOT NULL,
  at INTEGER NOT NULL
);
CREATE INDEX agent_notes_on ON agent_notes (project, piece, wave);
ALTER TABLE handoffs ADD COLUMN agent TEXT;
ALTER TABLE handoffs ADD COLUMN name TEXT;
ALTER TABLE jobs ADD COLUMN watcher TEXT;
ALTER TABLE jobs ADD COLUMN said TEXT;
ALTER TABLE pieces ADD COLUMN cleaned_at INTEGER;
ALTER TABLE waves ADD COLUMN cleaned_at INTEGER;
PRAGMA user_version = 9;
",
	"
ALTER TABLE jobs ADD COLUMN busy TEXT;
PRAGMA user_version = 10;
",
	"
ALTER TABLE jobs ADD COLUMN token TEXT;
ALTER TABLE jobs ADD COLUMN bring TEXT;
CREATE TABLE computers (
  name TEXT PRIMARY KEY,
  seen_at INTEGER,
  silent_since INTEGER,
  why TEXT,
  memory INTEGER NOT NULL DEFAULT 0,
  free INTEGER NOT NULL DEFAULT 0,
  cores INTEGER NOT NULL DEFAULT 0
);
PRAGMA user_version = 11;
",
	"
CREATE TABLE workers (
  id INTEGER PRIMARY KEY,
  project TEXT NOT NULL,
  session TEXT NOT NULL,
  piece INTEGER,
  name TEXT NOT NULL,
  process TEXT NOT NULL,
  folder TEXT,
  claude TEXT,
  log TEXT,
  done TEXT,
  said TEXT,
  said_at INTEGER,
  began_at INTEGER NOT NULL,
  seen_at INTEGER NOT NULL,
  silence_told_at INTEGER,
  ended_at INTEGER,
  is_done INTEGER NOT NULL DEFAULT 0,
  told_at INTEGER
);
CREATE INDEX workers_of ON workers (project, ended_at);
ALTER TABLE sessions ADD COLUMN name TEXT;
PRAGMA user_version = 12;
",
	"
ALTER TABLE jobs ADD COLUMN session TEXT;
PRAGMA user_version = 13;
",
	"
ALTER TABLE agents ADD COLUMN kind TEXT;
ALTER TABLE agents ADD COLUMN parent TEXT;
ALTER TABLE cost_seen ADD COLUMN since INTEGER;
PRAGMA user_version = 14;
",
	"
CREATE TABLE step_reports (
  id INTEGER PRIMARY KEY,
  project TEXT NOT NULL,
  piece INTEGER NOT NULL,
  step TEXT NOT NULL,
  agent TEXT,
  report TEXT NOT NULL,
  tree TEXT,
  at INTEGER NOT NULL
);
CREATE INDEX step_reports_of ON step_reports (project, piece);
ALTER TABLE agents ADD COLUMN began_tree TEXT;
CREATE INDEX agents_on ON agents (project, piece);
PRAGMA user_version = 15;
",
	"
ALTER TABLE sessions ADD COLUMN waits_since INTEGER;
ALTER TABLE workers ADD COLUMN job TEXT;
ALTER TABLE workers ADD COLUMN state TEXT;
ALTER TABLE workers ADD COLUMN needs TEXT;
ALTER TABLE workers ADD COLUMN to_say TEXT;
ALTER TABLE workers ADD COLUMN waits_told_at INTEGER;
ALTER TABLE workers ADD COLUMN is_there INTEGER NOT NULL DEFAULT 0;
ALTER TABLE workers ADD COLUMN turn INTEGER NOT NULL DEFAULT 0;
CREATE TABLE plan_releases (
  project TEXT NOT NULL,
  plan INTEGER NOT NULL,
  name TEXT NOT NULL COLLATE NOCASE,
  made_at INTEGER NOT NULL,
  closed_at INTEGER,
  closed_by TEXT,
  begun_at INTEGER,
  released_at INTEGER,
  news TEXT,
  PRIMARY KEY (project, plan, name)
);
CREATE TABLE plan_mended (
  id INTEGER PRIMARY KEY,
  project TEXT NOT NULL,
  plan INTEGER NOT NULL,
  release TEXT NOT NULL,
  what TEXT NOT NULL,
  at INTEGER NOT NULL
);
CREATE TABLE flows (
  project TEXT NOT NULL,
  piece INTEGER NOT NULL,
  steps TEXT NOT NULL,
  task TEXT NOT NULL,
  prompt TEXT NOT NULL,
  state TEXT NOT NULL,
  why TEXT,
  began_at INTEGER NOT NULL,
  busy_at INTEGER,
  told_at INTEGER,
  PRIMARY KEY (project, piece)
);
CREATE TABLE flow_runs (
  id INTEGER PRIMARY KEY,
  project TEXT NOT NULL,
  piece INTEGER NOT NULL,
  step TEXT NOT NULL,
  mends TEXT,
  worker INTEGER,
  job INTEGER,
  began_at INTEGER NOT NULL,
  ended_at INTEGER,
  result TEXT,
  found TEXT,
  counts INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX flow_runs_of ON flow_runs (project, piece);
CREATE INDEX flow_runs_by ON flow_runs (worker);
PRAGMA user_version = 16;
",
	// Whoever does not know this leaves it empty, which counts as not known.
	"
ALTER TABLE flow_runs ADD COLUMN began_tree TEXT;
PRAGMA user_version = 17;
",
	// When a worker was last given something to do. Whoever does not know this
	// leaves it empty, and then `said_at` is the nearest to it.
	//
	// And that the session heard how the worker of a step ended, which was not
	// noted before, since the step told it. It was not where the run still stands
	// open, and may not have been where the steps will still say something.
	"
ALTER TABLE workers ADD COLUMN tasked_at INTEGER;
UPDATE workers SET told_at = ended_at
WHERE ended_at IS NOT NULL AND told_at IS NULL
  AND EXISTS (SELECT 1 FROM flow_runs WHERE worker = workers.id
    AND flow_runs.ended_at >= workers.ended_at)
  AND NOT EXISTS (SELECT 1 FROM flow_runs
    JOIN flows USING (project, piece)
    JOIN pieces ON pieces.project = flows.project AND number = flows.piece
    WHERE worker = workers.id AND counts AND result IS NOT 'passed'
      AND landed_at IS NULL AND dropped_at IS NULL
      AND (flows.state = 'goes' OR flows.told_at IS NULL));
PRAGMA user_version = 18;
",
	// The step that only mends with which a piece is to go on, and the one that it
	// mends for, a line each. Whoever does not know this goes on with the steps
	// alone, and does not note that the one that mends was done, so that it may be
	// done twice: open chats are to be loaded anew before such a piece goes on.
	//
	// And when whoever coordinates heard what a run found. They did of those of a
	// flow that they were told of. An older program notes that on the flow alone,
	// so what it told may be said once more.
	"
ALTER TABLE flows ADD COLUMN begins TEXT;
ALTER TABLE flow_runs ADD COLUMN told_at INTEGER;
UPDATE flow_runs SET told_at = ended_at
WHERE ended_at IS NOT NULL AND EXISTS (SELECT 1 FROM flows
  WHERE flows.project = flow_runs.project AND flows.piece = flow_runs.piece
    AND flows.told_at >= flow_runs.ended_at);
PRAGMA user_version = 19;
",
	// What a review that was made left to be judged: how many findings, and what
	// its reviewer concluded, and what is said of both, which `found` has behind the
	// words of its worker. Its result stays `failed`, as older programs take
	// it, which know no other word for that.
	//
	// And the session that had a job stopped. Whoever does not know this leaves it
	// empty, which counts as not known.
	"
ALTER TABLE flow_runs ADD COLUMN findings INTEGER;
ALTER TABLE flow_runs ADD COLUMN concluded TEXT;
ALTER TABLE flow_runs ADD COLUMN judged TEXT;
ALTER TABLE jobs ADD COLUMN stopped_by TEXT;
PRAGMA user_version = 20;
",
	// How much of the task of a piece foreman itself put there, from what a step
	// found: the limit is for the words of whoever coordinates. Whoever does not
	// know this counts all of it.
	"
ALTER TABLE flows ADD COLUMN found_bytes INTEGER NOT NULL DEFAULT 0;
PRAGMA user_version = 21;
",
	// That a check failed is told by itself from now on where no step says it. So
	// those that were over before count as told, but for what the steps are still
	// to say: then the check did not pass since, nor did the piece go on past it.
	"
UPDATE flow_runs SET told_at = COALESCE(ended_at, began_at)
WHERE told_at IS NULL
  AND EXISTS (SELECT 1 FROM jobs WHERE jobs.id = flow_runs.job
    AND jobs.ended_at IS NOT NULL)
  AND (NOT EXISTS (SELECT 1 FROM flows
      JOIN pieces ON pieces.project = flows.project AND number = flows.piece
      WHERE flows.project = flow_runs.project
        AND flows.piece = flow_runs.piece
        AND (flow_runs.counts OR flow_runs.ended_at IS NULL)
        AND landed_at IS NULL AND dropped_at IS NULL
        AND (flows.state = 'goes' OR flows.told_at IS NULL))
    OR EXISTS (SELECT 1 FROM flow_runs AS later
      WHERE later.project = flow_runs.project
        AND later.piece = flow_runs.piece AND later.id > flow_runs.id
        AND later.step = COALESCE(flow_runs.mends, flow_runs.step)
        AND later.mends IS NULL AND later.result IN ('passed', 'left out')));
PRAGMA user_version = 22;
",
];

/// The record, open.
#[derive(Debug)]
pub struct Store {
	/// The connection, set to wait for other programs.
	connection: Connection,
}

/// Whether an error is another program's having the file.
fn is_busy(error: &rusqlite::Error) -> bool {
	matches!(
		error.sqlite_error_code(),
		Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked)
	)
}

/// The file's schema version; 0 for one just made.
fn version_of(connection: &Connection) -> rusqlite::Result<i64> {
	connection.query_row("PRAGMA user_version", [], |row| row.get(0))
}

/// Tries something again for as long as another program has the file. `SQLite`
/// does not wait its turn for everything that making a file takes.
fn in_turn<T>(
	mut act: impl FnMut() -> rusqlite::Result<T>,
) -> rusqlite::Result<T> {
	let until = Instant::now() + PATIENCE;
	loop {
		match act() {
			Err(error) if is_busy(&error) && Instant::now() < until => {
				thread::sleep(Duration::from_millis(20));
			}
			done => return done,
		}
	}
}

impl Store {
	/// Opens the record, and makes it where there is none.
	///
	/// # Errors
	/// That it cannot be opened or made, is a newer program's, or is something
	/// else.
	pub fn open(path: &Path) -> Result<Self> {
		if let Some(folder) = path.parent() {
			fs::create_dir_all(folder).map_err(|error| {
				let folder = folder.display();
				Trouble::File(format!("{folder} could not be made"), error)
			})?;
		}
		let mut connection = Connection::open(path)?;
		connection.busy_timeout(PATIENCE)?;
		if in_turn(|| version_of(&connection))? == 0 {
			// Reading never waits for a writer in this mode.
			in_turn(|| {
				connection.query_row("PRAGMA journal_mode = WAL", [], |row| {
					row.get::<_, String>(0)
				})
			})?;
			let made = connection
				.transaction_with_behavior(TransactionBehavior::Immediate)?;
			// Another program may have made it while this one waited.
			if version_of(&made)? == 0 {
				let is_empty: bool = made.query_row(
					"SELECT NOT EXISTS (SELECT 1 FROM sqlite_master)",
					[],
					|row| row.get(0),
				)?;
				if !is_empty {
					return Err(Trouble::Foreign);
				}
				made.execute_batch(SCHEMA)?;
			}
			made.commit()?;
		}
		if in_turn(|| version_of(&connection))? < SCHEMA_VERSION {
			let write = connection
				.transaction_with_behavior(TransactionBehavior::Immediate)?;
			// Again, now that no other program can be at it.
			let done = usize::try_from(version_of(&write)?).unwrap_or(1);
			for upgrade in UPGRADES.iter().skip(done.saturating_sub(1)) {
				write.execute_batch(upgrade)?;
			}
			write.commit()?;
		}
		let version = version_of(&connection)?;
		// A newer program that only added to the record says from which schema on
		// others may still use it: a chat that is not loaded again yet then
		// keeps its tools.
		let oldest: i64 =
			connection
				.query_row("PRAGMA application_id", [], |row| row.get(0))?;
		if version > SCHEMA_VERSION && !(1..=SCHEMA_VERSION).contains(&oldest) {
			return Err(Trouble::Newer(version));
		}
		connection.pragma_update(None, "foreign_keys", true)?;
		// What is lost with the power is the last moment at most.
		connection.pragma_update(None, "synchronous", "NORMAL")?;
		Ok(Self { connection })
	}

	/// Sets whether a write waits its turn, or gives up at once.
	///
	/// # Errors
	/// That it could not be set.
	pub fn wait(&self, is_patient: bool) -> Result<()> {
		let patience = if is_patient {
			PATIENCE
		} else {
			Duration::from_millis(100)
		};
		Ok(self.connection.busy_timeout(patience)?)
	}

	/// Begins a write, holding the write lock from the start.
	///
	/// # Errors
	/// That another program held the lock for too long.
	pub fn write(&mut self) -> Result<Transaction<'_>> {
		Ok(self
			.connection
			.transaction_with_behavior(TransactionBehavior::Immediate)?)
	}

	/// Gives the disk back what was deleted. Says whether that could be done:
	/// not while another program reads or writes.
	pub fn shrink(&self) -> bool {
		let checkpoint = || {
			self.connection
				.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
					row.get::<_, i64>(0)
				})
				.is_ok_and(|is_busy| is_busy == 0)
		};
		self.connection.execute_batch("VACUUM").is_ok() && checkpoint()
	}

	/// The record, to read from.
	#[must_use]
	pub const fn read(&self) -> &Connection {
		&self.connection
	}
}
