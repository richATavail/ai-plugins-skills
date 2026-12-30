//! What is to be done once something else has happened, and notes.

use rusqlite::{Connection, Row, params};

use crate::{
	happened,
	piece::{PieceId, Subject, find, find_wave},
	text::{Moment, line},
	trouble::{Result, refused},
};

/// When something is to be done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Due {
	/// At once.
	Now,
	/// Once this has landed.
	Landed(Subject),
	/// Once this decision in the ledger is settled.
	Settled(String),
	/// At this time.
	At(Moment),
	/// Once a limit of the subscription starts anew.
	Reset {
		/// Which, as Claude Code names it.
		limit: String,
		/// When that is.
		at: Moment,
		/// Whether nobody asked for it: the limit cut the session off, which
		/// is to be woken then.
		is_cut: bool,
	},
}

/// How long after a limit starts anew a session is told: Claude Code may go on
/// by itself then, and is not to be got in the way of.
const AFTER_RESET_MS: i64 = 2 * 60 * 1000;

impl Due {
	/// When the session gets it as a prompt; `None` for what no clock tells.
	#[must_use]
	pub const fn wakes_at(&self) -> Option<Moment> {
		match self {
			Self::At(at) => Some(*at),
			Self::Reset { at, .. } => Some(Moment(at.0 + AFTER_RESET_MS)),
			Self::Now | Self::Landed(_) | Self::Settled(_) => None,
		}
	}

	/// When it is due, in words that come before what is to be done.
	#[must_use]
	pub fn words(&self) -> String {
		match self {
			Self::Now => "due".into(),
			Self::Landed(subject) => {
				format!("when {} lands", line(&subject.to_string()))
			}
			Self::Settled(id) => format!("when {} is settled", line(id)),
			Self::At(at) => format!("on {}", at.full()),
			Self::Reset { limit, at, .. } => format!(
				"when the limit of {} starts anew, {}",
				crate::limits::span(limit),
				at.full()
			),
		}
	}
}

/// Something that is to be done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FollowUp {
	/// Its number, by which it is marked done.
	pub id: i64,
	/// The session it is for.
	pub session: String,
	/// The piece that it is about.
	pub piece: Option<PieceId>,
	/// What to do.
	pub what: String,
	/// When.
	pub due: Due,
}

/// A follow-up from its row.
fn follow_up_of(row: &Row<'_>) -> rusqlite::Result<FollowUp> {
	let due: String = row.get(4)?;
	let on: String = row.get::<_, Option<String>>(5)?.unwrap_or_default();
	Ok(FollowUp {
		id: row.get(0)?,
		session: row.get(1)?,
		piece: row.get::<_, Option<u32>>(2)?.map(PieceId),
		what: row.get(3)?,
		due: match due.as_str() {
			"piece" => Due::Landed(Subject::Piece(PieceId(
				on.parse().unwrap_or_default(),
			))),
			"wave" => Due::Landed(Subject::Wave(on)),
			"decision" => Due::Settled(on),
			"at" => Due::At(Moment(on.parse().unwrap_or_default())),
			"reset" | "cut" => {
				let (limit, at) = on.rsplit_once(' ').unwrap_or_default();
				Due::Reset {
					limit: limit.to_owned(),
					at: Moment(at.parse().unwrap_or_default()),
					is_cut: due == "cut",
				}
			}
			_ => Due::Now,
		},
	})
}

/// Adds something to be done.
///
/// # Errors
/// That nothing was said, or that there is no such piece or wave.
pub fn add(
	write: &Connection,
	(project, session): (&str, &str),
	piece: Option<PieceId>,
	what: &str,
	due: &Due,
	now: Moment,
) -> Result<i64> {
	let what = line(what);
	if what.is_empty() {
		return refused("say what is to be done");
	}
	if let Some(id) = piece {
		find(write, project, id)?;
	}
	let (sort, on) = match due {
		Due::Now => ("now", None),
		Due::Landed(Subject::Piece(id)) => {
			find(write, project, *id)?;
			("piece", Some(id.0.to_string()))
		}
		Due::Landed(Subject::Wave(name)) => {
			find_wave(write, project, name)?;
			("wave", Some(name.clone()))
		}
		Due::Settled(decision) => ("decision", Some(line(decision))),
		Due::At(at) => ("at", Some(at.0.to_string())),
		Due::Reset { limit, at, is_cut } => (
			if *is_cut { "cut" } else { "reset" },
			Some(format!("{limit} {}", at.0)),
		),
	};
	write.execute(
		"INSERT INTO follow_ups (project, session, piece, what, due, due_on,
			created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
		params![
			project,
			session,
			piece.map(|it| it.0),
			what,
			sort,
			on,
			now.0
		],
	)?;
	Ok(write.last_insert_rowid())
}

/// What is still to be done in a project; what is owed is told by
/// [`crate::notes`].
///
/// # Errors
/// That it could not be read.
pub fn open(read: &Connection, project: &str) -> Result<Vec<FollowUp>> {
	let mut asked = read.prepare_cached(
		"SELECT id, session, piece, what, due, due_on FROM follow_ups
		 WHERE project = ?1 AND done_at IS NULL AND dropped_at IS NULL
			AND due <> 'owed' ORDER BY id",
	)?;
	let rows = asked.query_map([project], follow_up_of)?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// How a follow-up ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
	/// It was done.
	Done,
	/// It is not to be done any more.
	Dropped,
}

/// Ends a follow-up, and gives what it was.
///
/// # Errors
/// That there is none that is open.
pub fn end(
	write: &Connection,
	project: &str,
	id: i64,
	how: End,
	now: Moment,
) -> Result<String> {
	let Some(it) = open(write, project)?.into_iter().find(|it| it.id == id)
	else {
		return refused(format!("there is no open follow-up {id}"));
	};
	let (column, word) = match how {
		End::Done => ("done_at", "done"),
		End::Dropped => ("dropped_at", "called off"),
	};
	write.execute(
		&format!("UPDATE follow_ups SET {column} = ?2 WHERE id = ?1"),
		params![id, now.0],
	)?;
	happened::note(write, project, (it.piece, None), now, word, &it.what)?;
	Ok(it.what)
}

/// Whether something is to be done `now`. `has_landed` says it of a piece or a
/// wave, and `is_settled` of a decision.
pub fn is_due(
	due: &Due,
	now: Moment,
	has_landed: impl Fn(&Subject) -> bool,
	is_settled: impl Fn(&str) -> bool,
) -> bool {
	match due {
		Due::Now => true,
		Due::Landed(subject) => has_landed(subject),
		Due::Settled(decision) => is_settled(decision),
		Due::At(_) | Due::Reset { .. } => {
			due.wakes_at().is_some_and(|at| at <= now)
		}
	}
}

/// A line that the orchestrator left for the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
	/// The piece it is on.
	pub piece: Option<PieceId>,
	/// What it says.
	pub text: String,
	/// When.
	pub at: Moment,
}

/// Leaves a note for the person.
///
/// # Errors
/// That nothing was said, or that there is no such piece.
pub fn note(
	write: &Connection,
	(project, session): (&str, &str),
	piece: Option<PieceId>,
	text: &str,
	now: Moment,
) -> Result<()> {
	let text = line(text);
	if text.is_empty() {
		return refused("say what the note is");
	}
	if let Some(id) = piece {
		find(write, project, id)?;
	}
	write.execute(
		"INSERT INTO notes (project, session, piece, text, at)
		 VALUES (?1, ?2, ?3, ?4, ?5)",
		params![project, session, piece.map(|it| it.0), text, now.0],
	)?;
	happened::note(write, project, (piece, None), now, "note", &text)
}

/// A project's notes for the person, the newest first.
///
/// # Errors
/// That they could not be read.
pub fn notes(read: &Connection, project: &str) -> Result<Vec<Note>> {
	let mut asked = read.prepare_cached(
		"SELECT piece, text, at FROM notes
		 WHERE project = ?1 AND kind = 'person' ORDER BY at DESC, id DESC",
	)?;
	let rows = asked.query_map([project], |row| {
		Ok(Note {
			piece: row.get::<_, Option<u32>>(0)?.map(PieceId),
			text: row.get(1)?,
			at: Moment(row.get(2)?),
		})
	})?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}
