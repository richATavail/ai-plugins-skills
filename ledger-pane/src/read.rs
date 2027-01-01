//! What other programs read of the ledger: `ledger-pane read`.
//!
//! It gives the decisions of a project as JSON, and never what is private to
//! the person: an answer held in a batch is not told of until it is sent. The
//! answer names its form in `format`, which changes only when an older reader
//! would misread it; a new field is no such change.

use std::path::Path;

use rusqlite::Row;
use serde_json::{Value, json};

use crate::{
	item::BEADS,
	project::project_of,
	store::{Ledger, LedgerError},
};

/// The form of the answer.
const FORMAT: u32 = 1;

/// Which decisions are asked for: those of one project that are open, those
/// settled since a time, and those named.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wanted {
	/// The project, by its folder.
	pub project: String,
	/// A time as the ledger writes it; `None` for none that are settled.
	pub since: Option<String>,
	/// IDs of decisions that are given however long ago they were settled.
	pub ids: Vec<String>,
	/// Tickets that are given though they are closed, by what the ledger calls
	/// them, `jira PROJ-41`, or by their ID or link alone.
	pub tickets: Vec<String>,
}

/// A decision's row with what the person said of it, as `answer_words`,
/// `answer_at` and `answer_by`.
///
/// Who answered is told apart so: an answer that was sent from the ledger is
/// an event by the person, and so is a decision they settled there. One from
/// a chat's question dialog is in the row alone, which was made settled; what
/// they wrote there without answering is an event too. The dialog's own closing
/// is written as another source. Anything else is what an agent settled the
/// decision with. An answer to an older wording, or from
/// before it was reopened, counts for nothing.
pub(crate) const DECISIONS: &str = "
WITH asked AS (
  SELECT items.*, COALESCE((SELECT MAX(x.seq) FROM events AS x
      WHERE x.project = items.project AND x.tracker = items.tracker
        AND x.item_id = items.id AND x.action IN ('edited', 'reopened')), 0)
    AS turned
  FROM items
  WHERE items.project = :project AND items.kind = 'decision'
    AND (items.settled_at IS NULL OR items.settled_at >= :since
      OR items.id IN (SELECT value FROM json_each(:ids)))
), said AS (
  SELECT asked.*, (SELECT MAX(e.seq) FROM events AS e
      WHERE e.project = asked.project AND e.tracker = asked.tracker
        AND e.item_id = asked.id AND e.actor = 'person'
        AND e.seq > asked.turned
        AND (e.action IN ('answered', 'replied')
          OR (e.action = 'resolved' AND e.detail IS NOT NULL)))
    AS answered
  FROM asked
)
SELECT said.id, said.title, said.options, said.status, said.resolution,
  said.created_at, said.settled_at, said.session_id, topics.name AS topic,
  CASE WHEN e.seq IS NOT NULL THEN e.detail
    WHEN said.source IN ('question', 'timeout')
      AND said.settled_at = said.created_at THEN said.resolution
    END AS answer_words,
  COALESCE(e.at, said.settled_at) AS answer_at,
  CASE WHEN e.seq IS NOT NULL THEN 'ledger'
    WHEN said.source = 'timeout' THEN 'nobody' ELSE 'dialog'
    END AS answer_by
FROM said LEFT JOIN events AS e ON e.seq = said.answered
LEFT JOIN sessions ON sessions.project = said.project
  AND sessions.id = said.ledger_session
LEFT JOIN topics ON topics.project = sessions.project
  AND topics.id = sessions.topic
ORDER BY said.created_at, said.id";

/// The tickets of a project that go by a name: what the ledger calls them, or
/// their ID or link alone. The first of those is only ever one ticket's.
pub(crate) const NAMED_TICKETS: &str = "
SELECT tracker, id, title, status, url, settled_at,
  COALESCE(MAX(checked_at, COALESCE(reported_at, '')), reported_at, updated_at)
    AS seen_at,
  (tracker || ' ' || id) = :name AS is_whole
FROM items WHERE project = :project AND kind <> 'decision'
  AND ((tracker || ' ' || id) = :name OR id = :name OR url = :name)
ORDER BY is_whole DESC, tracker, id LIMIT 2";

/// Reads a row of [`NAMED_TICKETS`], and says whether it goes by its whole name.
/// `asked` is the name by which it was asked for, and `seen_at` when somebody
/// last told how it stands, a check of the tracker or an agent.
pub(crate) fn named_ticket(
	asked: &str,
	row: &Row<'_>,
) -> rusqlite::Result<(bool, Value)> {
	let text = |name: &str| row.get::<_, Option<String>>(name);
	let tracker = text("tracker")?.unwrap_or_default();
	let id = text("id")?.unwrap_or_default();
	let settled = text("settled_at")?;
	let one = json!({
		"asked": asked,
		"name": crate::item::name(&tracker, &id),
		"id": id,
		"title": text("title")?,
		"status": text("status")?,
		"url": text("url")?,
		"is_bead": tracker == BEADS,
		"is_open": settled.is_none(),
		// One that closed is not looked at again.
		"seen_at": settled.max(text("seen_at")?),
	});
	Ok((row.get("is_whole")?, one))
}

/// How much of a project is open: its decisions, the tickets of `bd`, which are
/// called beads, and those of all other trackers.
pub(crate) const OPEN: &str = "
SELECT COALESCE(SUM(kind = 'decision'), 0) AS decisions,
  COALESCE(SUM(kind <> 'decision' AND tracker = 'bd'), 0) AS beads,
  COALESCE(SUM(kind <> 'decision' AND tracker <> 'bd'), 0) AS tickets
FROM items WHERE project = :project AND settled_at IS NULL";

/// The open tickets of a project.
pub(crate) const TICKETS: &str = "
SELECT items.tracker, items.id, items.title, items.status, items.url,
  items.created_at, items.session_id, topics.name AS topic
FROM items LEFT JOIN sessions ON sessions.project = items.project
  AND sessions.id = items.ledger_session
LEFT JOIN topics ON topics.project = sessions.project
  AND topics.id = sessions.topic
WHERE items.project = :project AND items.kind <> 'decision'
  AND items.settled_at IS NULL
ORDER BY items.created_at DESC, items.tracker, items.id";

/// The Claude chats that have a ledger session in a project, with its topic.
pub(crate) const CHATS: &str = "
SELECT links.claude_session, topics.name AS topic, sessions.id
FROM session_links AS links JOIN sessions
  ON sessions.project = links.project AND sessions.id = links.ledger_session
LEFT JOIN topics ON topics.project = sessions.project
  AND topics.id = sessions.topic
WHERE links.project = :project ORDER BY links.linked_at, links.claude_session";

/// Reads a row of [`TICKETS`]. `name` is what the ledger calls it, by which
/// `view --item` finds it.
pub(crate) fn ticket(row: &Row<'_>) -> rusqlite::Result<Value> {
	let text = |name: &str| row.get::<_, Option<String>>(name);
	let tracker = text("tracker")?.unwrap_or_default();
	let id = text("id")?.unwrap_or_default();
	Ok(json!({
		"name": crate::item::name(&tracker, &id),
		"tracker": tracker,
		"id": id,
		"title": text("title")?,
		"status": text("status")?,
		"url": text("url")?,
		"is_bead": tracker == BEADS,
		"tracked_at": text("created_at")?,
		"topic": text("topic")?,
		"raised_by_session": text("session_id")?,
	}))
}

/// Reads the row of [`OPEN`].
pub(crate) fn open(row: &Row<'_>) -> rusqlite::Result<Value> {
	let count = |name: &str| row.get::<_, i64>(name);
	Ok(json!({
		"decisions": count("decisions")?,
		"beads": count("beads")?,
		"tickets": count("tickets")?,
	}))
}

/// Reads a row of [`DECISIONS`].
pub(crate) fn decision(row: &Row<'_>) -> rusqlite::Result<Value> {
	let text = |name: &str| row.get::<_, Option<String>>(name);
	let options = text("options")?.unwrap_or_default();
	let answer = text("answer_words")?;
	let settled = text("settled_at")?;
	let status = text("status")?.unwrap_or_default();
	Ok(json!({
		"id": text("id")?,
		"title": text("title")?,
		"options": serde_json::from_str::<Value>(&options)
			.unwrap_or_else(|_| json!([])),
		"topic": text("topic")?,
		"raised_at": text("created_at")?,
		"raised_by_session": text("session_id")?,
		"answer": answer.map(|words| Ok::<_, rusqlite::Error>(json!({
			"words": words,
			"at": text("answer_at")?,
			"by": text("answer_by")?,
		}))).transpose()?,
		"settled": settled.map(|at| Ok::<_, rusqlite::Error>(json!({
			"outcome": if status == "dropped" { "dropped" } else { "resolved" },
			"words": text("resolution")?,
			"at": at,
		}))).transpose()?,
	}))
}

/// Gives the decisions of a ledger that are asked for, the oldest first; its
/// open tickets; how much of the project is open; in which topic each Claude
/// chat is; the tickets that were named, closed ones too; and the person's
/// questions that wait for the agent, the oldest first. There is none where
/// there is no ledger yet.
///
/// # Errors
/// That the ledger cannot be read.
pub fn decisions(
	database: &Path,
	wanted: &Wanted,
) -> Result<Value, LedgerError> {
	answer(Ledger::open_existing(database)?, wanted)
}

/// Gives the same of a ledger that is left in the form it has; `None` where
/// there is no ledger yet.
///
/// # Errors
/// That the ledger cannot be read, or has another form.
pub fn decisions_as_it_is(
	database: &Path,
	wanted: &Wanted,
) -> Result<Option<Value>, LedgerError> {
	let ledger = Ledger::open_as_it_is(database)?;
	ledger
		.map(|ledger| answer(Some(ledger), wanted))
		.transpose()
}

/// A project as the ledger names it, from whichever folder of it is given. One
/// that is not there is looked up as it is given.
#[must_use]
pub fn project_named(given: &str) -> String {
	let mut name = given.to_owned();
	if Path::new(given).is_dir()
		&& let Ok(whole) = std::path::absolute(given)
	{
		name = whole.to_string_lossy().into_owned();
	}
	project_of(&name).map_or(name, |project| project.root)
}

/// What is given of a ledger, or of there being none.
fn answer(
	ledger: Option<Ledger>,
	wanted: &Wanted,
) -> Result<Value, LedgerError> {
	let (decisions, tickets, open, chats, named, questions) = match ledger {
		Some(ledger) => (
			ledger.decisions(wanted)?,
			ledger.open_tickets(&wanted.project)?,
			ledger.open_counts(&wanted.project)?,
			ledger.chats(&wanted.project)?,
			ledger.named_tickets(wanted)?,
			waiting(&ledger, &wanted.project)?,
		),
		None => (
			Vec::new(),
			Vec::new(),
			json!({"decisions": 0, "beads": 0, "tickets": 0}),
			Vec::new(),
			Vec::new(),
			Vec::new(),
		),
	};
	Ok(json!({
		"format": FORMAT,
		"decisions": decisions,
		"tickets": tickets,
		"open": open,
		"chats": chats,
		"named_tickets": named,
		"questions": questions,
	}))
}

/// The person's questions that wait for the agent, by what they are and which
/// topic they are in. What was said on one the agent reads with its own tool.
fn waiting(ledger: &Ledger, project: &str) -> Result<Vec<Value>, LedgerError> {
	let waiting = ledger.questions_waiting(project, None)?;
	waiting
		.into_iter()
		.map(|one| {
			let topic = one.topic.as_deref();
			let topic = topic
				.map(|id| ledger.topic_name(project, id))
				.transpose()?
				.flatten();
			Ok(json!({
				"id": one.id,
				"words": one.said.first().map(|word| &word.words),
				"topic": topic,
				"is_urgent": one.is_urgent,
				"told_to_session": one.told_to,
			}))
		})
		.collect()
}
