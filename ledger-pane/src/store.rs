//! The ledger's file, and the only module that speaks SQL.
//!
//! The file is shared with every other program that keeps the ledger, each
//! opening it for itself, so nothing here is kept in memory between calls.
//! Every write is one transaction that takes the write lock at its start:
//! what it goes by is still so when it writes. Every value is bound to its
//! statement, never put into the SQL.
//!
//! An event is written with every change, saying who made it. Those by the
//! person wait there until the chat they are for is told; see
//! [`Ledger::waiting`].

mod questions;

use std::{
	fmt, fs, io,
	path::Path,
	time::{Duration, Instant},
};

use rusqlite::{
	Connection, ErrorCode, OpenFlags, OptionalExtension, Row, Transaction,
	TransactionBehavior, named_params, types::Type,
};
use serde_json::Value;

use crate::{
	item::{
		Answer, BEADS, Batch, By, Change, Contents, HeldAnswer, Item, ItemKind,
		Outcome, ProjectSummary, Raiser, Said, Session, Settlement, Topic,
		Waiting, WaitingAnswer,
	},
	plugin::copy,
	project::Project,
	read::{
		DECISIONS, NAMED_TICKETS, OPEN, TICKETS, Wanted, decision,
		named_ticket, open, ticket,
	},
	text::{day_label, now, short_id, storable, today},
};

pub use questions::Reply;

/// The schema this program reads and writes, which the file keeps as its
/// `user_version`.
const SCHEMA_VERSION: i64 = 8;

/// How long to wait for another program's transaction.
const PATIENCE: Duration = Duration::from_secs(5);

/// Every table, as the plugin makes them; a test holds the two alike.
/// `projects` names each project once, `topics` and `sessions` are the
/// person's grouping, and `session_links` ties a chat to the ledger session it
/// writes to. `items` holds both kinds. `events` holds every change, and
/// `compatibility` the oldest schema whose programs can use this one.
/// [`STEPS`] follow it.
const SCHEMA: &str = "
CREATE TABLE projects (
  root TEXT PRIMARY KEY,
  remote TEXT,
  first_seen TEXT NOT NULL
);
CREATE TABLE topics (
  project TEXT NOT NULL REFERENCES projects(root),
  id TEXT NOT NULL,
  name TEXT NOT NULL,
  archived_at TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (project, id)
);
CREATE UNIQUE INDEX topics_name ON topics (project, name COLLATE NOCASE);
CREATE TABLE sessions (
  project TEXT NOT NULL REFERENCES projects(root),
  id TEXT NOT NULL,
  topic TEXT,
  name TEXT NOT NULL,
  name_source TEXT NOT NULL CHECK (name_source IN ('date', 'prompt', 'person')),
  topic_asked_at TEXT,
  first_prompt TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (project, id),
  FOREIGN KEY (project, topic) REFERENCES topics(project, id)
);
CREATE TABLE session_links (
  claude_session TEXT NOT NULL,
  project TEXT NOT NULL,
  ledger_session TEXT NOT NULL,
  linked_at TEXT NOT NULL,
  PRIMARY KEY (claude_session, project),
  FOREIGN KEY (project, ledger_session) REFERENCES sessions(project, id)
);
CREATE TABLE items (
  project TEXT NOT NULL REFERENCES projects(root),
  tracker TEXT NOT NULL DEFAULT '',
  id TEXT NOT NULL,
  ledger_session TEXT NOT NULL,
  kind TEXT NOT NULL,
  title TEXT NOT NULL,
  status TEXT NOT NULL,
  url TEXT,
  options TEXT NOT NULL DEFAULT '[]',
  resolution TEXT,
  source TEXT NOT NULL,
  promoted_to TEXT,
  session_id TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  settled_at TEXT,
  reported_at TEXT,
  checked_at TEXT,
  PRIMARY KEY (project, tracker, id),
  FOREIGN KEY (project, ledger_session) REFERENCES sessions(project, id)
);
CREATE TABLE events (
  seq INTEGER PRIMARY KEY,
  project TEXT NOT NULL,
  tracker TEXT NOT NULL DEFAULT '',
  item_id TEXT NOT NULL,
  title TEXT NOT NULL,
  session_id TEXT NOT NULL,
  at TEXT NOT NULL,
  actor TEXT NOT NULL,
  action TEXT NOT NULL,
  detail TEXT,
  delivered INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX events_waiting ON events (session_id, delivered);
CREATE TABLE compatibility (oldest_reader INTEGER NOT NULL);
INSERT INTO compatibility (oldest_reader) VALUES (4);
PRAGMA user_version = 4;
";

/// The schema that [`SCHEMA`] makes, and the first that this program takes on;
/// only the plugin upgrades one from before it.
const FIRST_STEP: i64 = 4;

/// What each later schema added to the one before it, from [`FIRST_STEP`] on.
const STEPS: [&str; 4] = [
	BATCH_TABLES,
	questions::QUESTION_TABLES,
	questions::HOLDING,
	questions::RECEIVER,
];

/// What the fifth schema added to the fourth. `held_answers` has the answers
/// of a batch, apart from the events so that nothing an agent reads, and no
/// older program, comes upon them; `batch` has the one switch. By the index
/// what was done to one item is found without reading the whole log. An answer
/// given in the plugin's pane is marked so, since it goes with the pane's chat.
const BATCH_TABLES: &str = "
CREATE TABLE held_answers (
  project TEXT NOT NULL,
  tracker TEXT NOT NULL DEFAULT '',
  item_id TEXT NOT NULL,
  receiver TEXT NOT NULL,
  action TEXT NOT NULL,
  detail TEXT NOT NULL,
  is_from_pane INTEGER NOT NULL,
  title TEXT NOT NULL,
  options TEXT NOT NULL,
  after_seq INTEGER NOT NULL,
  at TEXT NOT NULL,
  PRIMARY KEY (project, tracker, item_id)
);
CREATE TABLE batch (is_on INTEGER NOT NULL);
INSERT INTO batch (is_on) VALUES (0);
ALTER TABLE events ADD COLUMN is_from_pane INTEGER NOT NULL DEFAULT 0;
CREATE INDEX events_of ON events (project, tracker, item_id);
PRAGMA user_version = 5;
";

/// The `seq` of the answer that stands for the row of `items` in the query
/// around it: the last the person gave while the decision is open, unless it
/// was reworded or reopened since. Rewording changed the question, and
/// reopening put aside what the decision was settled with.
const STANDING_ANSWER: &str = "SELECT MAX(e.seq) FROM events AS e
WHERE items.kind = 'decision' AND items.status = 'open'
  AND e.project = items.project AND e.tracker = items.tracker
  AND e.item_id = items.id AND e.action IN ('answered', 'replied')
  AND e.seq > COALESCE((SELECT MAX(x.seq) FROM events AS x
    WHERE x.project = items.project AND x.tracker = items.tracker
      AND x.item_id = items.id AND x.action IN ('edited', 'reopened')), 0)";

/// Whether the row of `held_answers` is of the row of `items` around it.
const HELD_FOR: &str = "held_answers.project = items.project
  AND held_answers.tracker = items.tracker
  AND held_answers.item_id = items.id";

/// Whether such an answer would still be sent: its decision is open, and
/// nothing was done to that since it was given. Both the place in the log and
/// the time are looked at, as the number of a deleted last event is given
/// anew. The wording is compared too, since events are pruned in time. A
/// later answer comes of a program too old to know the batch.
const STANDS: &str = "items.kind = 'decision' AND items.status = 'open'
  AND items.title = held_answers.title AND items.options = held_answers.options
  AND NOT EXISTS (SELECT 1 FROM events AS x
    WHERE x.project = items.project AND x.tracker = items.tracker
      AND x.item_id = items.id AND x.action IN ('edited', 'reopened',
        'resolved', 'dropped', 'answered', 'replied')
      AND (x.seq > held_answers.after_seq OR x.at > held_answers.at))";

/// The set a row of `items` is in: all that one chat raised. A Claude chat's
/// ID is its own in every project, any other's only in one.
const SET: &str = "CASE WHEN items.session_id LIKE 'mcp:%'
  THEN items.project || char(10) || items.session_id
  ELSE items.session_id END";

/// The person's changes a chat has not been told of, as a condition on
/// `events`. A ledger session's ID is unique only in its project, and so is a
/// chat's name, which is made of one.
const UNTOLD: &str = "project = :project AND session_id = :raiser
  AND actor = 'person' AND delivered = 0
  AND action NOT IN ('answered', 'replied')";

/// The one item of a project's that `:tracker` and `:id` name, as a condition
/// on `items`: two trackers may share an ID.
const NAMED: &str = "project = :project AND tracker = :tracker AND id = :id";

/// Why the ledger could not be used.
#[derive(Debug)]
pub enum LedgerError {
	/// The ledger is one version older, and could not be copied before being
	/// taken on.
	Uncopied(String),
	/// It has this older schema, which only the plugin upgrades.
	Older(i64),
	/// It has this newer schema, which this program cannot use.
	Newer(i64),
	/// The folder it is to be in cannot be made.
	Folder(io::Error),
	/// It cannot be looked at, as where its folder may not be entered.
	Unreachable(io::Error),
	/// It holds something else's tables, which must not be mixed with.
	Foreign,
	/// It cannot be opened, read or written.
	Unusable(rusqlite::Error),
}

impl From<rusqlite::Error> for LedgerError {
	fn from(error: rusqlite::Error) -> Self {
		Self::Unusable(error)
	}
}

impl LedgerError {
	/// Whether the ledger has another form than this program uses, so that
	/// another version of it may well do better.
	#[must_use]
	pub const fn is_of_other_form(&self) -> bool {
		matches!(self, Self::Older(_) | Self::Newer(_))
	}
}

impl fmt::Display for LedgerError {
	/// Says what the person can do about it.
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::Older(version) => write!(
				f,
				"The ledger has schema {version}; this program needs \
				 {SCHEMA_VERSION}. Open Claude Code with the ledger-pane \
				 plugin once, which upgrades it."
			),
			Self::Newer(version) => write!(
				f,
				"The ledger has schema {version}, which this program is too \
				 old to use. Install a newer ledger-pane."
			),
			Self::Uncopied(why) => write!(
				f,
				"The ledger was not upgraded, since it could not be copied \
				 first: {why}."
			),
			Self::Folder(error) => {
				write!(f, "The ledger's folder could not be made: {error}.")
			}
			Self::Unreachable(error) => {
				write!(f, "The ledger could not be looked at: {error}.")
			}
			Self::Foreign => f.write_str(
				"The file given as the ledger holds tables and is no ledger this \
				 program knows. Nothing was changed in it.",
			),
			Self::Unusable(error) => {
				write!(f, "The ledger could not be used: {error}.")
			}
		}
	}
}

impl std::error::Error for LedgerError {}

/// What using the ledger comes to.
type Result<T> = std::result::Result<T, LedgerError>;

/// What recording a new item came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorded {
	/// The new item's ID.
	pub id: String,
	/// The ledger session begun for the chat, when it had none. The chat is
	/// known by it from then on.
	pub begun: Option<String>,
}

/// How an edit ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditOutcome {
	/// It was made.
	Edited,
	/// It would change nothing.
	Unchanged,
	/// The decision is settled, and its wording is what was decided on.
	Settled,
	/// The decision is open in some way that this version does not know.
	Unfamiliar,
	/// The project has no such decision.
	Missing,
}

/// How settling a decision ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettleOutcome {
	/// It was settled by this call.
	Settled,
	/// It was settled before, thus.
	Already(Settlement),
	/// It was reworded since the person read it, and is no longer the
	/// question they settled. Never so for an agent, which reworded it.
	Reworded,
	/// It is open in some way that this version does not know.
	Unfamiliar,
	/// The project has no such decision.
	Missing,
}

/// What keeping the person's answer came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnswerOutcome {
	/// It is held with the others of the batch.
	Held,
	/// It is kept for the chat that asked.
	Saved,
	/// The project has no such decision that is open.
	NotOpen,
	/// The decision was reworded since the person read it, and is no longer
	/// the question they answered.
	Reworded,
}

/// A ticket not yet in the ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewTicket {
	/// Its tracker's name, in lowercase.
	pub tracker: String,
	/// Its ID there.
	pub id: String,
	/// Its title.
	pub title: String,
	/// Its tracker's own word for where it stands; empty when none was given.
	pub status: String,
	/// Whether it is still to be done.
	pub is_open: bool,
	/// Where the tracker shows it.
	pub url: Option<String>,
}

/// What recording a ticket came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TicketOutcome {
	/// It is new to the ledger, which began this ledger session for it when
	/// the chat had none.
	Tracked {
		/// See [`Recorded::begun`].
		begun: Option<String>,
	},
	/// It was there, in whichever ledger session, and is left as it is.
	Already,
}

/// What to change of a ticket: `None` leaves a part as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TicketChange {
	/// Its title.
	pub title: Option<String>,
	/// Where the tracker shows it.
	pub url: Option<String>,
	/// Its tracker's own word for where it stands.
	pub status: Option<String>,
	/// Whether it is still to be done.
	pub is_open: Option<bool>,
}

/// How long a program that shows the ledger waits for its turn at it: a person
/// sits before a screen that does not answer meanwhile.
const PATIENCE_SHOWN: Duration = Duration::from_secs(2);

/// The ledger, open. It holds the file for as long as it lives, so a program
/// that stays up opens it anew for each call and notices an upgrade.
#[derive(Debug)]
pub struct Ledger {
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

/// Has the file kept in write-ahead mode, in which reading never waits for a
/// writer. `SQLite` does not wait its turn for this one change, so two
/// programs making the file at once are told to try again.
fn keep_ahead(connection: &Connection) -> rusqlite::Result<()> {
	let until = Instant::now() + PATIENCE;
	loop {
		let tried =
			connection.query_row("PRAGMA journal_mode = WAL", [], |row| {
				row.get::<_, String>(0)
			});
		match tried {
			Err(error) if is_busy(&error) && Instant::now() < until => {
				std::thread::sleep(Duration::from_millis(20));
			}
			tried => return tried.map(drop),
		}
	}
}

/// Makes the tables, unless another program does so first. Of several making
/// one ledger only one need write, so the others look again between short
/// waits rather than each hold out for a turn at the lock.
fn make(connection: &mut Connection) -> rusqlite::Result<()> {
	let until = Instant::now() + PATIENCE;
	connection.busy_timeout(Duration::from_millis(100))?;
	while version_of(connection)? == 0 {
		let tried = connection
			.transaction_with_behavior(TransactionBehavior::Immediate);
		match tried {
			Err(error) if is_busy(&error) && Instant::now() < until => {}
			Err(error) => return Err(error),
			Ok(transaction) => {
				if version_of(&transaction)? == 0 {
					transaction.execute_batch(SCHEMA)?;
					take_steps(&transaction)?;
				}
				transaction.commit()?;
			}
		}
	}
	connection.busy_timeout(PATIENCE)
}

/// Takes the steps that a ledger of the fourth schema or a later one lacks.
fn take_steps(transaction: &Transaction<'_>) -> rusqlite::Result<()> {
	for (from, step) in (FIRST_STEP..).zip(STEPS) {
		if version_of(transaction)? == from {
			transaction.execute_batch(step)?;
		}
	}
	Ok(())
}

/// Takes a ledger of the fourth schema or a later one to the present, once it
/// has been copied. Those steps only add, so programs of the fourth go on
/// using the ledger. Several may do it at once: one that comes to it later
/// finds it done, whether as it copies or as it gets its turn to write.
fn take_on(path: &Path, connection: &mut Connection) -> Result<()> {
	loop {
		let version = version_of(connection)?;
		if !(FIRST_STEP..SCHEMA_VERSION).contains(&version) {
			return Ok(());
		}
		match copy::keep(path, version, &today()) {
			Ok(_) => break,
			Err(why) if version_of(connection)? == version => {
				return Err(LedgerError::Uncopied(why));
			}
			// Another program took it on meanwhile, maybe not all the way.
			Err(_) => {}
		}
	}
	let transaction =
		connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
	take_steps(&transaction)?;
	transaction.commit()?;
	Ok(())
}

/// Refuses a ledger of a schema this program cannot use. A newer one says
/// itself whether it can; one that does not say is not guessed at.
fn assert_usable(connection: &Connection) -> Result<()> {
	let version = version_of(connection)?;
	if version < SCHEMA_VERSION {
		return Err(LedgerError::Older(version));
	}
	if version > SCHEMA_VERSION {
		let oldest: Option<i64> = connection
			.query_row("SELECT oldest_reader FROM compatibility", [], |row| {
				row.get(0)
			})
			.ok();
		if oldest.is_none_or(|oldest| oldest > SCHEMA_VERSION) {
			return Err(LedgerError::Newer(version));
		}
	}
	Ok(())
}

/// Records one event about something of the project's. `key` is the tracker,
/// empty but for a ticket, and the ID.
fn log(
	transaction: &Transaction<'_>,
	project: &str,
	key: (&str, &str),
	title: &str,
	raiser: &Raiser,
	at: &str,
	action: &str,
) -> rusqlite::Result<()> {
	transaction
		.prepare_cached(
			"INSERT INTO events (project, tracker, item_id, title, session_id,
			   at, actor, action)
			 VALUES (:project, :tracker, :id, :title, :raiser, :at, 'agent',
			   :action)",
		)?
		.execute(named_params! {
			":project": project,
			":tracker": key.0,
			":id": key.1,
			":title": title,
			":raiser": raiser.as_str(),
			":at": at,
			":action": action,
		})
		.map(drop)
}

/// Records something the person did to an item, for the chat that raised it to
/// be told. `key` is as [`log`]'s; nothing is recorded of an item not there.
fn tell(
	transaction: &Transaction<'_>,
	project: &str,
	key: (&str, &str),
	at: &str,
	action: &str,
) -> rusqlite::Result<()> {
	transaction
		.execute(
			&format!(
				"INSERT INTO events (project, tracker, item_id, title,
				   session_id, at, actor, action)
				 SELECT project, tracker, id, title, session_id, :at, 'person',
				   :action
				 FROM items WHERE {NAMED}"
			),
			named_params! {
				":project": project,
				":tracker": key.0,
				":id": key.1,
				":at": at,
				":action": action,
			},
		)
		.map(drop)
}

/// The ledger session a chat writes to: not always the one it began, since
/// the person may have had Claude continue that one in another.
fn session_of(
	connection: &Connection,
	project: &str,
	raiser: &Raiser,
) -> rusqlite::Result<Option<String>> {
	connection
		.prepare_cached(
			"SELECT ledger_session FROM session_links
			 WHERE project = ?1 AND claude_session = ?2",
		)?
		.query_row([project, raiser.as_str()], |row| row.get(0))
		.optional()
}

/// When a decision was last reworded.
fn edited_at(
	connection: &Connection,
	project: &str,
	id: &str,
) -> rusqlite::Result<Option<String>> {
	connection.query_row(
		"SELECT MAX(at) FROM events WHERE project = ?1 AND tracker = ''
		   AND item_id = ?2 AND action = 'edited'",
		[project, id],
		|row| row.get(0),
	)
}

/// The ledger's word for who acts.
const fn actor(by: By<'_>) -> &'static str {
	match by {
		By::Agent(_) => "agent",
		By::Person => "person",
	}
}

/// The chat that acts; `None` for the person, whose change is told to the
/// item's own.
fn agent(by: By<'_>) -> Option<&str> {
	match by {
		By::Agent(raiser) => Some(raiser.as_str()),
		By::Person => None,
	}
}

/// Where the person moves an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
	/// Into a ledger session, by its ID.
	Session(String),
	/// Into a new one made for it.
	New {
		/// The topic it is in, by its ID; `None` for none.
		topic: Option<String>,
		/// Its name.
		name: String,
	},
}

/// Where a new item goes: the chat's ledger session, or one begun for it.
struct Place {
	/// The ledger session.
	session: String,
	/// Who the item is raised by.
	raiser: Raiser,
	/// The ledger session's ID again, when it was begun here.
	begun: Option<String>,
}

/// Finds where a chat's new item goes. Without a chat, or for one whose
/// ledger session has just been cleared, it begins a ledger session in no
/// topic, named by its day as the plugin's are.
fn place(
	transaction: &Transaction<'_>,
	project: &Project,
	chat: Option<&Raiser>,
	at: &str,
) -> rusqlite::Result<Place> {
	if let Some(raiser) = chat
		&& let Some(session) = session_of(transaction, &project.root, raiser)?
	{
		return Ok(Place {
			session,
			raiser: raiser.clone(),
			begun: None,
		});
	}
	transaction.execute(
		"INSERT INTO projects (root, remote, first_seen) VALUES (?1, ?2, ?3)
		 ON CONFLICT (root) DO UPDATE
		 SET remote = COALESCE(excluded.remote, projects.remote)",
		(&project.root, project.remote.as_deref().map(storable), at),
	)?;
	// Free of every chat's name too, even of one whose ledger session is
	// gone: the new chat would be told what waits for the old.
	let mut is_taken = transaction.prepare(
		"SELECT EXISTS (SELECT 1 FROM sessions
		     WHERE project = ?1 AND id = ?2)
		   OR EXISTS (SELECT 1 FROM session_links
		     WHERE project = ?1 AND claude_session = ?3)
		   OR EXISTS (SELECT 1 FROM events
		     WHERE project = ?1 AND session_id = ?3)",
	)?;
	let (session, raiser) = loop {
		let session = short_id('S');
		let raiser = Raiser::chat(&session);
		let key = (&project.root, &session, raiser.as_str());
		if !is_taken.query_row(key, |row| row.get(0))? {
			break (session, raiser);
		}
	};
	transaction.execute(
		"INSERT INTO sessions (project, id, name, name_source, created_at,
		   updated_at)
		 VALUES (?1, ?2, ?3, 'date', ?4, ?4)",
		(&project.root, &session, day_label(at), at),
	)?;
	transaction.execute(
		"INSERT INTO session_links (claude_session, project, ledger_session,
		   linked_at)
		 VALUES (?1, ?2, ?3, ?4)",
		(raiser.as_str(), &project.root, &session, at),
	)?;
	Ok(Place {
		session: session.clone(),
		raiser,
		begun: Some(session),
	})
}

/// The error for a decision's options that are not the JSON every version
/// writes.
fn unread(error: serde_json::Error) -> rusqlite::Error {
	rusqlite::Error::FromSqlConversionFailure(0, Type::Text, error.into())
}

/// A settled decision's outcome, from its status; `None` while it is open.
fn settlement(status: &str, words: Option<String>) -> Option<Settlement> {
	let outcome = match status {
		"open" => return None,
		"dropped" => Outcome::Dropped,
		_ => Outcome::Resolved,
	};
	Some(Settlement { outcome, words })
}

/// What an answering event says, from its action and detail.
fn said(action: &str, detail: Option<String>) -> Said {
	let text = detail.unwrap_or_default();
	if action == "answered" {
		Said::Option(text)
	} else {
		Said::Reply(text)
	}
}

/// Reads a row that [`Ledger::contents`] asks for.
fn item(row: &Row<'_>) -> rusqlite::Result<Item> {
	let status: String = row.get("status")?;
	let settled_at: Option<String> = row.get("settled_at")?;
	let kind = if row.get::<_, String>("kind")? == "ticket" {
		ItemKind::Ticket {
			tracker: row.get("tracker")?,
			status,
			url: row.get("url")?,
			reported_at: row
				.get::<_, Option<String>>("reported_at")?
				.unwrap_or_default(),
		}
	} else {
		let options: String = row.get("options")?;
		let answer = match row.get::<_, Option<String>>("answer_action")? {
			None => None,
			Some(action) => Some(Answer {
				said: said(&action, row.get("answer_detail")?),
				at: row.get("answer_at")?,
			}),
		};
		let held = match row.get::<_, Option<String>>("held_action")? {
			None => None,
			Some(action) => Some(HeldAnswer {
				said: said(&action, row.get("held_detail")?),
				stands: row.get("held_stands")?,
			}),
		};
		ItemKind::Decision {
			options: serde_json::from_str::<Vec<Value>>(&options)
				.map_err(unread)?
				.into_iter()
				.map(|option| match option {
					Value::String(text) => text,
					other => other.to_string(),
				})
				.collect(),
			// By the time it was settled, as every program tells whether an
			// item is outstanding: another version may have other words.
			settlement: settlement(&status, row.get("resolution")?)
				.filter(|_| settled_at.is_some()),
			answer,
			held,
			edited_at: row.get("edited_at")?,
			promoted_to: row.get("promoted_to")?,
		}
	};
	Ok(Item {
		id: row.get("id")?,
		ledger_session: row.get("ledger_session")?,
		title: row.get("title")?,
		raiser: Raiser::claude(&row.get::<_, String>("session_id")?),
		created_at: row.get("created_at")?,
		settled_at,
		kind,
	})
}

/// Whether answers are held, and how many would be sent.
fn batch(connection: &Connection) -> rusqlite::Result<Batch> {
	connection.query_row(
		&format!(
			"SELECT EXISTS (SELECT 1 FROM batch WHERE is_on = 1),
			   (SELECT COUNT(*) FROM held_answers JOIN items ON {HELD_FOR}
			     WHERE {STANDS})"
		),
		[],
		|row| {
			Ok(Batch {
				is_on: row.get(0)?,
				held: row.get(1)?,
			})
		},
	)
}

/// Lets go of the answer held to a decision, and returns how many there were:
/// one or none.
fn forget_held(
	transaction: &Transaction<'_>,
	project: &str,
	id: &str,
) -> rusqlite::Result<usize> {
	transaction.execute(
		"DELETE FROM held_answers
		 WHERE project = ?1 AND tracker = '' AND item_id = ?2",
		[project, id],
	)
}

/// Whether an answer is held to a decision.
fn is_held(
	transaction: &Transaction<'_>,
	project: &str,
	id: &str,
) -> rusqlite::Result<bool> {
	transaction.query_row(
		"SELECT EXISTS (SELECT 1 FROM held_answers
		   WHERE project = ?1 AND tracker = '' AND item_id = ?2)",
		[project, id],
		|row| row.get(0),
	)
}

/// Which of the answers held are to be sent.
#[derive(Clone, Copy)]
enum Sending<'a> {
	/// Every one, whichever project it is in.
	All,
	/// The one to this decision, by project and ID.
	One(&'a str, &'a str),
	/// Those of each set of an agent's other than Claude in which nothing is
	/// unanswered. A Claude chat may be about to ask more, which only the
	/// plugin in it can tell.
	OthersComplete,
}

/// Sends answers that are held and stand, in the order they were given: each
/// becomes the event an answer is, waiting for a Claude chat, which the
/// plugin tells, and told to any other, which asks. Returns how many went.
fn send(
	transaction: &Transaction<'_>,
	which: Sending<'_>,
) -> rusqlite::Result<usize> {
	let (project, id) = match which {
		Sending::All | Sending::OthersComplete => ("", ""),
		Sending::One(project, id) => (project, id),
	};
	let chosen = match which {
		Sending::All => "?1 = ?2".to_owned(),
		Sending::One(..) => "items.project = ?1 AND items.id = ?2".to_owned(),
		Sending::OthersComplete => format!(
			"?1 = ?2 AND items.session_id LIKE 'mcp:%'
			 AND {SET} NOT IN (SELECT {SET} FROM items
			   WHERE items.kind = 'decision' AND items.status = 'open'
			     AND ({STANDING_ANSWER}) IS NULL
			     AND NOT EXISTS (SELECT 1 FROM held_answers
			       WHERE {HELD_FOR} AND {STANDS}))"
		),
	};
	let going: Vec<(i64, bool)> = transaction
		.prepare(&format!(
			"SELECT held_answers.rowid, held_answers.receiver
			 FROM held_answers JOIN items ON {HELD_FOR}
			 WHERE {STANDS} AND {chosen} ORDER BY held_answers.rowid"
		))?
		.query_map([project, id], |row| {
			let receiver: String = row.get(1)?;
			Ok((row.get(0)?, !Raiser::claude(&receiver).is_claude()))
		})?
		.collect::<rusqlite::Result<_>>()?;
	let at = now();
	for (row, is_told) in &going {
		transaction.execute(
			&format!(
				"INSERT INTO events (project, tracker, item_id, title,
				   session_id, at, actor, action, detail, delivered,
				   is_from_pane)
				 SELECT items.project, items.tracker, items.id, items.title,
				   held_answers.receiver, ?2, 'person', held_answers.action,
				   held_answers.detail, ?3, held_answers.is_from_pane
				 FROM held_answers JOIN items ON {HELD_FOR}
				 WHERE held_answers.rowid = ?1"
			),
			(row, &at, is_told),
		)?;
		transaction
			.execute("DELETE FROM held_answers WHERE rowid = ?1", [row])?;
	}
	Ok(going.len())
}

/// How a decision stands by now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
	/// It waits on the person.
	Open,
	/// It was settled so.
	Settled(Outcome),
	/// The ledger does not hold it.
	Gone,
}

impl Ledger {
	/// Opens the ledger, making one of the present schema where there is
	/// none. One of another schema is left untouched.
	///
	/// # Errors
	/// See [`LedgerError`].
	pub fn open(path: &Path) -> Result<Self> {
		if let Some(folder) = path.parent() {
			fs::create_dir_all(folder).map_err(LedgerError::Folder)?;
		}
		let mut connection = Connection::open(path)?;
		connection.busy_timeout(PATIENCE)?;
		connection.pragma_update(None, "foreign_keys", true)?;
		if version_of(&connection)? == 0 {
			let is_empty: bool = connection.query_row(
				"SELECT NOT EXISTS (SELECT 1 FROM sqlite_master)",
				[],
				|row| row.get(0),
			)?;
			// Read again, as another program may just have made it.
			if !is_empty && version_of(&connection)? == 0 {
				return Err(LedgerError::Foreign);
			}
			keep_ahead(&connection)?;
			make(&mut connection)?;
		}
		take_on(path, &mut connection)?;
		assert_usable(&connection)?;
		// A copy put back in the ledger's place is not kept so.
		keep_ahead(&connection)?;
		Ok(Self { connection })
	}

	/// Opens a ledger that is there, for a program that only shows one: it
	/// makes none, and `None` says that there is none yet.
	///
	/// # Errors
	/// See [`LedgerError`].
	pub fn open_existing(path: &Path) -> Result<Option<Self>> {
		Self::open_there(path, true)
	}

	/// Opens a ledger as [`open_existing`](Self::open_existing) does, but never
	/// takes it to another form: one that is not of the form this program uses
	/// is left as it is. For a program that contains this one, whose version
	/// may be ahead of the plugin's that the person has.
	///
	/// # Errors
	/// See [`LedgerError`]; for another form, one that
	/// [is of that](LedgerError::is_of_other_form).
	pub fn open_as_it_is(path: &Path) -> Result<Option<Self>> {
		Self::open_there(path, false)
	}

	/// Opens a ledger that is there, and has it be of the present form first
	/// where that `is_taken_on`.
	fn open_there(path: &Path, is_taken_on: bool) -> Result<Option<Self>> {
		match fs::metadata(path) {
			Ok(_) => {}
			Err(error) if error.kind() == io::ErrorKind::NotFound => {
				return Ok(None);
			}
			Err(error) => return Err(LedgerError::Unreachable(error)),
		}
		let mut connection = Connection::open_with_flags(
			path,
			OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
		)?;
		connection.busy_timeout(PATIENCE_SHOWN)?;
		connection.pragma_update(None, "foreign_keys", true)?;
		if version_of(&connection)? == 0 {
			let is_empty: bool = connection.query_row(
				"SELECT NOT EXISTS (SELECT 1 FROM sqlite_master)",
				[],
				|row| row.get(0),
			)?;
			// Another program may be making it just now.
			return if is_empty || version_of(&connection)? != 0 {
				Ok(None)
			} else {
				Err(LedgerError::Foreign)
			};
		}
		if is_taken_on {
			take_on(path, &mut connection)?;
		}
		assert_usable(&connection)?;
		Ok(Some(Self { connection }))
	}

	/// Begins a write, holding the write lock from the start. While it waited
	/// for the lock, another program may have upgraded the ledger.
	fn write(&mut self) -> Result<Transaction<'_>> {
		let transaction = self
			.connection
			.transaction_with_behavior(TransactionBehavior::Immediate)?;
		assert_usable(&transaction)?;
		Ok(transaction)
	}

	/// The ledger session a chat writes to; `None` when it has none here,
	/// because it never did or the person cleared it.
	///
	/// # Errors
	/// When the file cannot be read.
	pub fn session_of(
		&self,
		project: &str,
		raiser: &Raiser,
	) -> Result<Option<String>> {
		Ok(session_of(&self.connection, project, raiser)?)
	}

	/// Records an open decision, beginning a ledger session when `chat` is
	/// `None`.
	///
	/// # Errors
	/// When the file cannot be written; nothing is then written at all.
	pub fn open_decision(
		&mut self,
		project: &Project,
		chat: Option<&Raiser>,
		title: &str,
		options: &[String],
	) -> Result<Recorded> {
		let at = now();
		let title = storable(title);
		let options: Vec<String> =
			options.iter().map(|option| storable(option)).collect();
		let transaction = self.write()?;
		let place = place(&transaction, project, chat, &at)?;
		let id = loop {
			let id = short_id('D');
			let is_taken: bool = transaction.query_row(
				"SELECT EXISTS (SELECT 1 FROM items
				   WHERE project = ?1 AND tracker = '' AND id = ?2)",
				[&project.root, &id],
				|row| row.get(0),
			)?;
			if !is_taken {
				break id;
			}
		};
		transaction.execute(
			"INSERT INTO items (project, id, ledger_session, kind, title,
			   status, options, source, session_id, created_at, updated_at)
			 VALUES (:project, :id, :session, 'decision', :title, 'open',
			   :options, 'tool', :raiser, :at, :at)",
			named_params! {
				":project": project.root,
				":id": id,
				":session": place.session,
				":title": title,
				":options": Value::from(options).to_string(),
				":raiser": place.raiser.as_str(),
				":at": at,
			},
		)?;
		let key = ("", id.as_str());
		let raiser = &place.raiser;
		log(
			&transaction,
			&project.root,
			key,
			&title,
			raiser,
			&at,
			"opened",
		)?;
		transaction.commit()?;
		Ok(Recorded {
			id,
			begun: place.begun,
		})
	}

	/// Rewords an open decision, which keeps its ID; the event keeps the old
	/// wording. `None` leaves a part as it is.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn edit_decision(
		&mut self,
		project: &str,
		id: &str,
		title: Option<&str>,
		options: Option<&[String]>,
		raiser: &Raiser,
	) -> Result<EditOutcome> {
		let title = title.map(storable);
		let options = options.map(|options| {
			let kept: Vec<String> =
				options.iter().map(|option| storable(option)).collect();
			Value::from(kept).to_string()
		});
		let transaction = self.write()?;
		let old: Option<(String, String, String, bool)> = transaction
			.query_row(
				&format!(
					"SELECT status, title, options, settled_at IS NULL
					 FROM items WHERE {NAMED} AND kind = 'decision'"
				),
				named_params! {":project": project, ":tracker": "", ":id": id},
				|row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
			)
			.optional()?;
		let Some((status, old_title, old_options, is_outstanding)) = old else {
			return Ok(EditOutcome::Missing);
		};
		if status != "open" {
			return Ok(if is_outstanding {
				EditOutcome::Unfamiliar
			} else {
				EditOutcome::Settled
			});
		}
		let title = title.unwrap_or_else(|| old_title.clone());
		let options = options.unwrap_or_else(|| old_options.clone());
		if title == old_title && options == old_options {
			return Ok(EditOutcome::Unchanged);
		}
		let at = now();
		transaction.execute(
			"INSERT INTO events (project, item_id, title, session_id, at,
			   actor, action, detail)
			 VALUES (:project, :id, :title, :raiser, :at, 'agent', 'edited',
			   json_object('title', :old_title, 'options', json(:old_options)))",
			named_params! {
				":project": project,
				":id": id,
				":title": title,
				":raiser": raiser.as_str(),
				":at": at,
				":old_title": old_title,
				":old_options": old_options,
			},
		)?;
		transaction.execute(
			&format!(
				"UPDATE items SET title = :title, options = :options,
				   updated_at = :at
				 WHERE {NAMED}"
			),
			named_params! {
				":project": project,
				":tracker": "",
				":id": id,
				":title": title,
				":options": options,
				":at": at,
			},
		)?;
		transaction.commit()?;
		Ok(EditOutcome::Edited)
	}

	/// Settles an open decision. Of several settling one, the first is kept
	/// and the others are told what stands; only the person can undo it.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn settle_decision(
		&mut self,
		project: &str,
		id: &str,
		settled: &Settlement,
		by: By<'_>,
	) -> Result<SettleOutcome> {
		self.settle(project, id, settled, by, None)
	}

	/// Settles an open decision for the person, as they read it: `seen` is
	/// when it had last been reworded then.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn settle_as_read(
		&mut self,
		project: &str,
		id: &str,
		settled: &Settlement,
		seen: Option<&str>,
	) -> Result<SettleOutcome> {
		self.settle(project, id, settled, By::Person, Some(seen))
	}

	/// See [`Ledger::settle_decision`] and [`Ledger::settle_as_read`].
	fn settle(
		&mut self,
		project: &str,
		id: &str,
		settled: &Settlement,
		by: By<'_>,
		seen: Option<Option<&str>>,
	) -> Result<SettleOutcome> {
		let at = now();
		let words = settled.words.as_deref().map(storable);
		let transaction = self.write()?;
		let found: Option<(String, Option<String>, bool)> = transaction
			.query_row(
				&format!(
					"SELECT status, resolution, settled_at IS NULL FROM items
					 WHERE {NAMED} AND kind = 'decision'"
				),
				named_params! {":project": project, ":tracker": "", ":id": id},
				|row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
			)
			.optional()?;
		let Some((status, resolution, is_outstanding)) = found else {
			return Ok(SettleOutcome::Missing);
		};
		if let Some(standing) = settlement(&status, resolution) {
			return Ok(if is_outstanding {
				SettleOutcome::Unfamiliar
			} else {
				SettleOutcome::Already(standing)
			});
		}
		if let Some(seen) = seen
			&& edited_at(&transaction, project, id)?.as_deref() > seen
		{
			return Ok(SettleOutcome::Reworded);
		}
		let named = named_params! {
			":project": project,
			":tracker": "",
			":id": id,
			":actor": actor(by),
			":raiser": agent(by),
			":at": at,
			":status": settled.outcome.as_str(),
			":words": words,
		};
		transaction.execute(
			&format!(
				"INSERT INTO events (project, tracker, item_id, title,
				   session_id, at, actor, action, detail)
				 SELECT project, tracker, id, title,
				   COALESCE(:raiser, session_id), :at, :actor, :status, :words
				 FROM items WHERE {NAMED}"
			),
			named,
		)?;
		transaction.execute(
			&format!(
				"UPDATE items SET status = :status, resolution = :words,
				   updated_at = :at, settled_at = :at
				 WHERE {NAMED}"
			),
			named_params! {
				":project": project,
				":tracker": "",
				":id": id,
				":at": at,
				":status": settled.outcome.as_str(),
				":words": words,
			},
		)?;
		forget_held(&transaction, project, id)?;
		send(&transaction, Sending::OthersComplete)?;
		transaction.commit()?;
		Ok(SettleOutcome::Settled)
	}

	/// Records a ticket new to the project, beginning a ledger session when
	/// `chat` is `None`. One already there is left as and where it is.
	///
	/// # Errors
	/// When the file cannot be written; nothing is then written at all.
	pub fn track_ticket(
		&mut self,
		project: &Project,
		chat: Option<&Raiser>,
		ticket: &NewTicket,
	) -> Result<TicketOutcome> {
		let at = now();
		let title = storable(&ticket.title);
		let transaction = self.write()?;
		let is_there: bool = transaction.query_row(
			&format!("SELECT EXISTS (SELECT 1 FROM items WHERE {NAMED})"),
			named_params! {
				":project": project.root,
				":tracker": ticket.tracker,
				":id": ticket.id,
			},
			|row| row.get(0),
		)?;
		if is_there {
			return Ok(TicketOutcome::Already);
		}
		let place = place(&transaction, project, chat, &at)?;
		transaction.execute(
			"INSERT INTO items (project, tracker, id, ledger_session, kind,
			   title, status, url, source, session_id, created_at, updated_at,
			   settled_at, reported_at)
			 VALUES (:project, :tracker, :id, :session, 'ticket', :title,
			   :status, :url, 'tool', :raiser, :at, :at,
			   CASE WHEN :is_open THEN NULL ELSE :at END, :at)",
			named_params! {
				":project": project.root,
				":tracker": ticket.tracker,
				":id": ticket.id,
				":session": place.session,
				":title": title,
				":status": storable(&ticket.status),
				":url": ticket.url,
				":raiser": place.raiser.as_str(),
				":at": at,
				":is_open": ticket.is_open,
			},
		)?;
		let key = (ticket.tracker.as_str(), ticket.id.as_str());
		let raiser = &place.raiser;
		log(
			&transaction,
			&project.root,
			key,
			&title,
			raiser,
			&at,
			"tracked",
		)?;
		transaction.commit()?;
		Ok(TicketOutcome::Tracked { begun: place.begun })
	}

	/// Changes a ticket by what someone says of it, and returns whether the
	/// project has it. It stays in its ledger session.
	///
	/// A status is dated now. So is a standing given alone, but only where no
	/// status is on record: a new day beside an old word would say the word
	/// was heard then. The event is named for what the change did.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn update_ticket(
		&mut self,
		project: &str,
		tracker: &str,
		id: &str,
		change: &TicketChange,
		by: By<'_>,
	) -> Result<bool> {
		let at = now();
		let status = change.status.as_deref().map(storable);
		let transaction = self.write()?;
		let found: Option<(String, bool, String)> = transaction
			.query_row(
				&format!(
					"SELECT title, settled_at IS NOT NULL, status FROM items
					 WHERE {NAMED} AND kind = 'ticket'"
				),
				named_params! {
					":project": project, ":tracker": tracker, ":id": id,
				},
				|row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
			)
			.optional()?;
		let Some((old_title, is_settled, old_status)) = found else {
			return Ok(false);
		};
		let title = change.title.as_deref().map_or(old_title, storable);
		let action = match (change.is_open, is_settled) {
			(Some(false), false) => "resolved",
			(Some(true), true) => "reopened",
			_ if status.is_some() || change.is_open.is_some() => "refreshed",
			_ => "edited",
		};
		// Marked as it stands already, a ticket is nothing to tell of.
		let is_told =
			by != By::Person || matches!(action, "resolved" | "reopened");
		let is_dated = status.is_some()
			|| (change.is_open.is_some() && old_status.is_empty());
		transaction.execute(
			&format!(
				"INSERT INTO events (project, tracker, item_id, title,
				   session_id, at, actor, action, detail)
				 SELECT project, tracker, id, :title,
				   COALESCE(:raiser, session_id), :at, :actor, :action, :status
				 FROM items WHERE {NAMED} AND :is_told"
			),
			named_params! {
				":project": project,
				":tracker": tracker,
				":id": id,
				":title": title,
				":actor": actor(by),
				":raiser": agent(by),
				":is_told": is_told,
				":at": at,
				":action": action,
				":status": status,
			},
		)?;
		transaction.execute(
			&format!(
				"UPDATE items SET title = :title, url = COALESCE(:url, url),
				   status = COALESCE(:status, status), updated_at = :at,
				   reported_at = CASE WHEN :is_dated THEN :at
				     ELSE reported_at END,
				   settled_at = CASE :is_open WHEN 1 THEN NULL
				     WHEN 0 THEN COALESCE(settled_at, :at)
				     ELSE settled_at END
				 WHERE {NAMED}"
			),
			named_params! {
				":project": project,
				":tracker": tracker,
				":id": id,
				":title": title,
				":url": change.url,
				":status": status,
				":at": at,
				":is_dated": is_dated,
				":is_open": change.is_open,
			},
		)?;
		transaction.commit()?;
		Ok(true)
	}

	/// Keeps the person's answer to an open decision, which stays open: the
	/// chat that asked judges whether that settles it. An answer to Claude's
	/// waits for the plugin to send it; any other agent is given it with its
	/// next call. `seen` is when the decision had last been reworded as the
	/// person read it.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn answer(
		&mut self,
		project: &str,
		id: &str,
		said: &Said,
		seen: Option<&str>,
	) -> Result<AnswerOutcome> {
		let action = match said {
			Said::Option(_) => "answered",
			Said::Reply(_) => "replied",
		};
		let transaction = self.write()?;
		let is_open: bool = transaction.query_row(
			&format!(
				"SELECT EXISTS (SELECT 1 FROM items
				   WHERE {NAMED} AND kind = 'decision' AND status = 'open')"
			),
			named_params! {":project": project, ":tracker": "", ":id": id},
			|row| row.get(0),
		)?;
		if !is_open {
			return Ok(AnswerOutcome::NotOpen);
		}
		if edited_at(&transaction, project, id)?.as_deref() > seen {
			return Ok(AnswerOutcome::Reworded);
		}
		// It is written as one of a batch even when none is on, and then sent.
		// Its time is no earlier than what it answers, though a clock may have
		// been set back since, or it would not stand.
		transaction.execute(
			&format!(
				"INSERT OR REPLACE INTO held_answers (project, tracker,
				   item_id, receiver, action, detail, is_from_pane, title,
				   options, after_seq, at)
				 SELECT project, tracker, id, session_id, :action, :detail, 0,
				   title, options,
				   (SELECT COALESCE(MAX(seq), 0) FROM events),
				   MAX(:at, COALESCE((SELECT MAX(at) FROM events
				     WHERE project = :project AND item_id = :id), ''))
				 FROM items WHERE {NAMED}"
			),
			named_params! {
				":project": project,
				":tracker": "",
				":id": id,
				":at": now(),
				":action": action,
				":detail": storable(said.text()),
			},
		)?;
		if batch(&transaction)?.is_on {
			// One that Claude has not been sent is not what they say now.
			transaction.execute(
				"DELETE FROM events WHERE project = ?1 AND tracker = ''
				   AND item_id = ?2 AND actor = 'person' AND delivered = 0
				   AND action IN ('answered', 'replied')",
				[project, id],
			)?;
			send(&transaction, Sending::OthersComplete)?;
		} else {
			send(&transaction, Sending::One(project, id))?;
		}
		let is_held = is_held(&transaction, project, id)?;
		transaction.commit()?;
		Ok(if is_held {
			AnswerOutcome::Held
		} else {
			AnswerOutcome::Saved
		})
	}

	/// Has the person's answers held from now on.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn begin_batch(&mut self) -> Result<()> {
		let transaction = self.write()?;
		transaction.execute("UPDATE batch SET is_on = 1", [])?;
		transaction.commit()?;
		Ok(())
	}

	/// Sends every answer that is held, in all projects, and holds no more.
	/// Returns how many went. One that no longer stands stays, unsent.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn leave_batch(&mut self) -> Result<usize> {
		let transaction = self.write()?;
		transaction.execute("UPDATE batch SET is_on = 0", [])?;
		let sent = send(&transaction, Sending::All)?;
		transaction.commit()?;
		Ok(sent)
	}

	/// Whether answers are held, and how many are, in the whole ledger.
	///
	/// # Errors
	/// When the file cannot be read.
	pub fn batch(&self) -> Result<Batch> {
		Ok(batch(&self.connection)?)
	}

	/// The decisions, each by its project's folder and its ID, to which an
	/// answer is held that would be sent: in the whole ledger.
	///
	/// # Errors
	/// When the file cannot be read.
	pub fn held_decisions(&self) -> Result<Vec<(String, String)>> {
		self.connection
			.prepare(&format!(
				"SELECT items.project, items.id FROM held_answers
				 JOIN items ON {HELD_FOR} WHERE {STANDS}
				 ORDER BY held_answers.rowid"
			))?
			.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
			.collect::<rusqlite::Result<_>>()
			.map_err(LedgerError::from)
	}

	/// How a decision stands: open, settled in a way, or not in the ledger.
	///
	/// # Errors
	/// When the file cannot be read.
	pub fn standing(&self, project: &str, id: &str) -> Result<Standing> {
		let status: Option<String> = self
			.connection
			.query_row(
				"SELECT status FROM items
				 WHERE project = ?1 AND id = ?2 AND kind = 'decision'",
				[project, id],
				|row| row.get(0),
			)
			.optional()?;
		Ok(status.map_or(Standing::Gone, |status| {
			settlement(&status, None)
				.map_or(Standing::Open, |one| Standing::Settled(one.outcome))
		}))
	}

	/// Takes back the answers held to the decisions named, and returns how
	/// many there were.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn take_back(&mut self, project: &str, ids: &[&str]) -> Result<usize> {
		let transaction = self.write()?;
		let mut taken = 0;
		for id in ids {
			taken += forget_held(&transaction, project, id)?;
		}
		transaction.commit()?;
		Ok(taken)
	}

	/// Gives open decisions of a Claude chat's to another, as the person asked
	/// for: with the answers to them that no chat was sent, held or not. The
	/// chat that asked is then told of them no more. Returns how many went.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn give(
		&mut self,
		project: &str,
		ids: &[&str],
		from: &str,
		to: &str,
	) -> Result<usize> {
		let transaction = self.write()?;
		let mut given = 0;
		for id in ids {
			let changed = transaction.execute(
				"UPDATE items SET session_id = ?4 WHERE project = ?1
				   AND tracker = '' AND id = ?2 AND session_id = ?3
				   AND kind = 'decision' AND status = 'open'",
				[project, id, from, to],
			)?;
			if changed == 0 {
				continue;
			}
			given += 1;
			transaction.execute(
				"UPDATE held_answers SET receiver = ?4 WHERE project = ?1
				   AND tracker = '' AND item_id = ?2 AND receiver = ?3",
				[project, id, from, to],
			)?;
			transaction.execute(
				"UPDATE events SET session_id = ?4 WHERE project = ?1
				   AND tracker = '' AND item_id = ?2 AND session_id = ?3
				   AND actor = 'person' AND delivered = 0",
				[project, id, from, to],
			)?;
		}
		transaction.commit()?;
		Ok(given)
	}

	/// Makes a settled decision open again for the person, who alone may,
	/// without the outcome it had. Returns whether it was settled.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn reopen_decision(&mut self, project: &str, id: &str) -> Result<bool> {
		let at = now();
		let transaction = self.write()?;
		let changed = transaction.execute(
			&format!(
				"UPDATE items SET status = 'open', resolution = NULL,
				   updated_at = :at, settled_at = NULL
				 WHERE {NAMED} AND kind = 'decision' AND status <> 'open'"
			),
			named_params! {
				":project": project, ":tracker": "", ":id": id, ":at": at,
			},
		)?;
		if changed == 0 {
			return Ok(false);
		}
		tell(&transaction, project, ("", id), &at, "reopened")?;
		transaction.commit()?;
		Ok(true)
	}

	/// Marks a ticket done or open for the person, and returns whether the
	/// project has it and may: a bead is left alone, since `bd` speaks for it.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn mark_ticket(
		&mut self,
		project: &str,
		tracker: &str,
		id: &str,
		is_open: bool,
	) -> Result<bool> {
		if tracker == BEADS {
			return Ok(false);
		}
		let change = TicketChange {
			is_open: Some(is_open),
			..TicketChange::default()
		};
		self.update_ticket(project, tracker, id, &change, By::Person)
	}

	/// Moves an item for the person to another ledger session of its project,
	/// and with it to that session's topic. Returns the session, or `None`
	/// when nothing moved: the item, the session or the topic is not there, or
	/// the item is in that session already.
	///
	/// # Errors
	/// When the file cannot be written; no session is then made either.
	pub fn move_item(
		&mut self,
		project: &str,
		tracker: &str,
		id: &str,
		target: &Target,
	) -> Result<Option<String>> {
		let at = now();
		let transaction = self.write()?;
		let session = match target {
			Target::Session(session) => session.clone(),
			Target::New { topic, name } => {
				let topic = topic.as_deref();
				let is_there: bool = transaction.query_row(
					"SELECT ?2 IS NULL OR EXISTS (SELECT 1 FROM topics
					   WHERE project = ?1 AND id = ?2)",
					(project, topic),
					|row| row.get(0),
				)?;
				if !is_there {
					return Ok(None);
				}
				let mut is_taken = transaction.prepare(
					"SELECT EXISTS (SELECT 1 FROM sessions
					   WHERE project = ?1 AND id = ?2)",
				)?;
				let session = loop {
					let id = short_id('S');
					if !is_taken.query_row((project, &id), |row| row.get(0))? {
						break id;
					}
				};
				// Made in a topic, or in none, by the person's own choice, so
				// they are not asked for one. It goes again with this
				// transaction when there is no item to move.
				transaction.execute(
					"INSERT INTO sessions (project, id, topic, name,
					   name_source, topic_asked_at, created_at, updated_at)
					 SELECT root, ?2, ?3, ?4, 'prompt', ?5, ?5, ?5
					 FROM projects WHERE root = ?1",
					(project, &session, topic, storable(name), &at),
				)?;
				session
			}
		};
		let moved = transaction.execute(
			&format!(
				"UPDATE items SET ledger_session = :session, updated_at = :at
				 WHERE {NAMED} AND ledger_session <> :session
				   AND EXISTS (SELECT 1 FROM sessions
				     WHERE project = :project AND id = :session)"
			),
			named_params! {
				":project": project, ":tracker": tracker, ":id": id,
				":at": at, ":session": session,
			},
		)?;
		if moved == 0 {
			return Ok(None);
		}
		// The words are the plugin's too.
		transaction.execute(
			"INSERT INTO events (project, tracker, item_id, title, session_id,
			   at, actor, action, detail)
			 SELECT i.project, i.tracker, i.id, i.title, i.session_id, ?4,
			   'person', 'moved', s.id || ' (' || s.name || ')' ||
			   CASE WHEN t.name IS NULL THEN ' in Unsorted'
			     ELSE ' in topic \"' || t.name || '\"' END
			 FROM items AS i
			 JOIN sessions AS s
			   ON s.project = i.project AND s.id = i.ledger_session
			 LEFT JOIN topics AS t
			   ON t.project = s.project AND t.id = s.topic
			 WHERE i.project = ?1 AND i.tracker = ?2 AND i.id = ?3",
			(project, tracker, id, &at),
		)?;
		transaction.commit()?;
		Ok(Some(session))
	}

	/// Stops tracking a ticket for the person, and returns whether the
	/// project had it.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn untrack(
		&mut self,
		project: &str,
		tracker: &str,
		id: &str,
	) -> Result<bool> {
		let transaction = self.write()?;
		tell(&transaction, project, (tracker, id), &now(), "untracked")?;
		let gone = transaction.execute(
			&format!("DELETE FROM items WHERE {NAMED} AND kind = 'ticket'"),
			named_params! {
				":project": project, ":tracker": tracker, ":id": id,
			},
		)?;
		if gone == 0 {
			return Ok(false);
		}
		transaction.commit()?;
		Ok(true)
	}

	/// Every project, by its folder, with how much waits on the person there.
	///
	/// # Errors
	/// When the file cannot be read.
	pub fn projects(&self) -> Result<Vec<ProjectSummary>> {
		use questions::IS_NEW;
		self.connection
			.prepare(&format!(
				"SELECT root,
				   (SELECT COUNT(*) FROM items WHERE project = root
				     AND kind = 'decision' AND settled_at IS NULL),
				   (SELECT COUNT(*) FROM items WHERE project = root
				     AND kind = 'ticket' AND settled_at IS NULL),
				   (SELECT COUNT(*) FROM items WHERE project = root
				     AND kind = 'ticket' AND tracker = '{BEADS}'
				     AND settled_at IS NULL),
				   (SELECT COUNT(*) FROM held_answers
				     JOIN items ON {HELD_FOR}
				     WHERE items.project = root AND {STANDS}),
				   (SELECT COUNT(*) FROM items WHERE project = root
				     AND kind = 'decision' AND status = 'open'
				     AND ({STANDING_ANSWER}) IS NULL
				     AND NOT EXISTS (SELECT 1 FROM held_answers
				       WHERE {HELD_FOR} AND {STANDS})),
				   (SELECT COUNT(*) FROM questions WHERE project = root
				     AND closed_at IS NULL),
				   (SELECT COUNT(*) FROM questions WHERE project = root
				     AND closed_at IS NULL AND {IS_NEW})
				 FROM projects ORDER BY root"
			))?
			.query_map([], |row| {
				Ok(ProjectSummary {
					root: row.get(0)?,
					decisions: row.get(1)?,
					tickets: row.get(2)?,
					beads: row.get(3)?,
					held: row.get(4)?,
					left: row.get(5)?,
					questions: row.get(6)?,
					answers: row.get(7)?,
				})
			})?
			.collect::<rusqlite::Result<_>>()
			.map_err(LedgerError::from)
	}

	/// All that the ledger holds of a project, as it stood at one moment.
	/// An item of a kind this version does not know is left out.
	///
	/// # Errors
	/// When the file cannot be read.
	pub fn contents(&mut self, project: &str) -> Result<Contents> {
		let transaction = self.connection.transaction()?;
		let items = transaction
			.prepare(&format!(
				"SELECT items.*, a.action AS answer_action,
				   a.detail AS answer_detail, a.at AS answer_at,
				   (SELECT MAX(e.at) FROM events AS e
				     WHERE e.project = items.project
				       AND e.tracker = items.tracker AND e.item_id = items.id
				       AND e.action = 'edited') AS edited_at,
				   held_answers.action AS held_action,
				   held_answers.detail AS held_detail, {STANDS} AS held_stands
				 FROM items LEFT JOIN held_answers ON {HELD_FOR}
				 LEFT JOIN events AS a ON a.seq = ({STANDING_ANSWER})
				 WHERE items.project = ?1
				   AND items.kind IN ('decision', 'ticket')
				 ORDER BY items.created_at DESC, items.id"
			))?
			.query_map([project], item)?
			.collect::<rusqlite::Result<_>>()?;
		let topics = transaction
			.prepare(
				"SELECT id, name, archived_at IS NOT NULL FROM topics
				 WHERE project = ?1 ORDER BY name COLLATE NOCASE, id",
			)?
			.query_map([project], |row| {
				Ok(Topic {
					id: row.get(0)?,
					name: row.get(1)?,
					is_archived: row.get(2)?,
				})
			})?
			.collect::<rusqlite::Result<_>>()?;
		let sessions = transaction
			.prepare(
				"SELECT id, name, topic FROM sessions
				 WHERE project = ?1 ORDER BY created_at DESC, id",
			)?
			.query_map([project], |row| {
				Ok(Session {
					id: row.get(0)?,
					name: row.get(1)?,
					topic: row.get(2)?,
				})
			})?
			.collect::<rusqlite::Result<_>>()?;
		Ok(Contents {
			questions: questions::all(&transaction, project)?,
			items,
			topics,
			sessions,
			batch: batch(&transaction)?,
		})
	}

	/// The Claude chats of a project, each with the topic it is in, if any.
	///
	/// # Errors
	/// When the file cannot be read.
	pub(crate) fn chats(&self, project: &str) -> Result<Vec<Value>> {
		self.connection
			.prepare(crate::read::CHATS)?
			.query_map([project], |row| {
				Ok(serde_json::json!({
					"id": row.get::<_, String>(0)?,
					"topic": row.get::<_, Option<String>>(1)?,
					"ledger_session": row.get::<_, String>(2)?,
				}))
			})?
			.collect::<rusqlite::Result<_>>()
			.map_err(LedgerError::from)
	}

	/// The open tickets of a project for another program, the newest first.
	///
	/// # Errors
	/// When the file cannot be read.
	pub(crate) fn open_tickets(&self, project: &str) -> Result<Vec<Value>> {
		self.connection
			.prepare(TICKETS)?
			.query_map([project], ticket)?
			.collect::<rusqlite::Result<_>>()
			.map_err(LedgerError::from)
	}

	/// The tickets that another program names, open or not. A name that several
	/// have, such as one ID in two trackers, gives none.
	///
	/// # Errors
	/// When the file cannot be read.
	pub(crate) fn named_tickets(&self, wanted: &Wanted) -> Result<Vec<Value>> {
		let mut asked = self.connection.prepare(NAMED_TICKETS)?;
		let mut all = Vec::new();
		for name in &wanted.tickets {
			let mut found = asked
				.query_map(
					named_params! {":project": wanted.project, ":name": name},
					|row| named_ticket(name, row),
				)?
				.collect::<rusqlite::Result<Vec<_>>>()?;
			let is_one = found.len() == 1
				|| found.first().is_some_and(|(is_whole, _)| *is_whole);
			if is_one {
				all.push(found.swap_remove(0).1);
			}
		}
		Ok(all)
	}

	/// How much of a project is open, for another program.
	///
	/// # Errors
	/// When the file cannot be read.
	pub(crate) fn open_counts(&self, project: &str) -> Result<Value> {
		self.connection
			.query_row(OPEN, [project], open)
			.map_err(LedgerError::from)
	}

	/// The decisions that another program asks for, as it is given them.
	///
	/// # Errors
	/// When the file cannot be read.
	pub(crate) fn decisions(&self, wanted: &Wanted) -> Result<Vec<Value>> {
		self.connection
			.prepare(DECISIONS)?
			.query_map(
				named_params! {
					":project": wanted.project,
					":since": wanted.since,
					":ids": Value::from(wanted.ids.clone()).to_string(),
				},
				decision,
			)?
			.collect::<rusqlite::Result<_>>()
			.map_err(LedgerError::from)
	}

	/// The person's answers to a chat's open decisions, each until the chat
	/// settles it. They are found by the decision and not by whom the answer
	/// was told to: an older plugin logs every answer as told to Claude.
	///
	/// # Errors
	/// When the file cannot be read.
	pub fn answers(
		&self,
		project: &str,
		raiser: &Raiser,
	) -> Result<Vec<WaitingAnswer>> {
		self.connection
			.prepare(&format!(
				"SELECT items.id, items.title, a.action, a.detail FROM items
				 JOIN events AS a ON a.seq = ({STANDING_ANSWER})
				 WHERE items.project = ?1 AND items.session_id = ?2
				 ORDER BY a.seq"
			))?
			.query_map([project, raiser.as_str()], |row| {
				Ok(WaitingAnswer {
					id: row.get(0)?,
					title: row.get(1)?,
					said: said(&row.get::<_, String>(2)?, row.get(3)?),
				})
			})?
			.collect::<rusqlite::Result<_>>()
			.map_err(LedgerError::from)
	}

	/// The person's changes a chat has not been told of, oldest first, which
	/// count as told from then on: unless `is_awaited` says, just before that
	/// is written, that no one waits for the answer any more. They are then
	/// left for the next call, and none is returned.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn take_changes(
		&mut self,
		project: &str,
		raiser: &Raiser,
		is_awaited: impl Fn() -> bool,
	) -> Result<Vec<Change>> {
		let named = named_params! {
			":project": project, ":raiser": raiser.as_str(),
		};
		// Most calls find none, and a write would make every open pane read
		// the ledger again.
		let has_any: bool = self.connection.query_row(
			&format!("SELECT EXISTS (SELECT 1 FROM events WHERE {UNTOLD})"),
			named,
			|row| row.get(0),
		)?;
		if !has_any {
			return Ok(Vec::new());
		}
		let transaction = self.write()?;
		let changes = transaction
			.prepare(&format!(
				"SELECT tracker, item_id, title, action, detail FROM events
				 WHERE {UNTOLD} ORDER BY seq"
			))?
			.query_map(named, |row| {
				Ok(Change {
					tracker: row.get(0)?,
					id: row.get(1)?,
					title: row.get(2)?,
					action: row.get(3)?,
					detail: row.get(4)?,
				})
			})?
			.collect::<rusqlite::Result<_>>()?;
		transaction.execute(
			&format!("UPDATE events SET delivered = 1 WHERE {UNTOLD}"),
			named,
		)?;
		if !is_awaited() {
			return Ok(Vec::new());
		}
		transaction.commit()?;
		Ok(changes)
	}

	/// All that a chat has to be told: see [`Ledger::answers`] and
	/// [`Ledger::take_changes`]. What cannot be read, as while another program
	/// holds the file, is said to be missing: the rest still stands, and so
	/// does whatever the call did.
	pub fn waiting(
		&mut self,
		project: &str,
		raiser: &Raiser,
		is_awaited: impl Fn() -> bool,
	) -> Waiting {
		let answers = self.answers(project, raiser);
		let changes = self.take_changes(project, raiser, is_awaited);
		Waiting {
			is_partial: answers.is_err() || changes.is_err(),
			answers: answers.unwrap_or_default(),
			changes: changes.unwrap_or_default(),
		}
	}
}
