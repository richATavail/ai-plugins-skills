//! What the person approved for a whole program of work.
//!
//! Approvals are read from the ledger. The standing ones alone are kept here
//! too, word for word as the ledger had them, since it deletes what is settled
//! after some days and the work may go on for longer. Nothing that an agent
//! says gets into them.

use rusqlite::{Connection, OptionalExtension, params};

use crate::{
	happened,
	link::ledger::{Decision, Source},
	text::{Moment, line},
	trouble::{Result, refused},
};

/// A standing approval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
	/// The decision's ID in the ledger.
	pub decision: String,
	/// The question.
	pub question: String,
	/// The person's answer.
	pub answer: String,
	/// When they gave it.
	pub given_at: Moment,
}

/// Keeps a decision's answer as a standing approval.
///
/// # Errors
/// That it is not settled, or that the person did not answer it themselves.
pub fn mark(
	write: &Connection,
	(project, session): (&str, &str),
	decision: &Decision,
	now: Moment,
) -> Result<()> {
	let id = line(&decision.id);
	let Some((answer, source)) = decision.outcome() else {
		return refused(format!("{id} is not settled: settle it first"));
	};
	if source != Source::Person {
		return refused(format!(
			"{id} was not answered by the person themselves ({}): put the \
			 question to them in the ledger or the question dialog",
			source.words()
		));
	}
	if decision
		.settled
		.as_ref()
		.is_some_and(|it| it.outcome != "resolved")
	{
		return refused(format!("{id} was dropped, and approves nothing"));
	}
	let was_ended: Option<bool> = write
		.query_row(
			"SELECT ended_at IS NOT NULL FROM approvals
			 WHERE project = ?1 AND decision = ?2",
			[project, &id],
			|row| row.get(0),
		)
		.optional()?;
	match was_ended {
		Some(true) => {
			return refused(format!(
				"the person ended the standing approval {id}: put the question \
				 to them anew"
			));
		}
		Some(false) => return Ok(()),
		None => {}
	}
	let given_at = decision.answer.as_ref().map_or(now, |answer| answer.at);
	write.execute(
		"INSERT INTO approvals (project, decision, session, question, answer,
			given_at, marked_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
		params![
			project,
			id,
			session,
			line(&decision.title),
			line(answer),
			given_at.0,
			now.0
		],
	)?;
	happened::note(write, project, (None, None), now, "standing", &id)
}

/// The approvals of a project that stand.
///
/// # Errors
/// That they could not be read.
pub fn standing(read: &Connection, project: &str) -> Result<Vec<Approval>> {
	let mut asked = read.prepare_cached(
		"SELECT decision, question, answer, given_at FROM approvals
		 WHERE project = ?1 AND ended_at IS NULL ORDER BY marked_at",
	)?;
	let rows = asked.query_map([project], |row| {
		Ok(Approval {
			decision: row.get(0)?,
			question: row.get(1)?,
			answer: row.get(2)?,
			given_at: Moment(row.get(3)?),
		})
	})?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The decisions whose standing approval the person ended.
///
/// # Errors
/// That they could not be read.
pub fn ended(read: &Connection, project: &str) -> Result<Vec<String>> {
	let mut asked = read.prepare_cached(
		"SELECT decision FROM approvals
		 WHERE project = ?1 AND ended_at IS NOT NULL",
	)?;
	let rows = asked.query_map([project], |row| row.get(0))?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Ends an approval. Only the person does, in the view.
///
/// # Errors
/// That it could not be written.
pub fn end(
	write: &Connection,
	project: &str,
	decision: &str,
	now: Moment,
) -> Result<()> {
	write.execute(
		"UPDATE approvals SET ended_at = ?3
		 WHERE project = ?1 AND decision = ?2 AND ended_at IS NULL",
		params![project, decision, now.0],
	)?;
	happened::note(
		write,
		project,
		(None, None),
		now,
		"approval ended",
		decision,
	)
}
