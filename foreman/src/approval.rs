//! What the person approved for a whole program of work.
//!
//! Approvals are read from the ledger. The standing ones alone are kept here
//! too, word for word as the ledger had them, since it deletes what is settled
//! after some days and the work may go on for longer. Nothing that an agent
//! says gets into them.

use rusqlite::{Connection, OptionalExtension, params};

use crate::{
	happened,
	link::{
		ledger::{Decision, Source},
		tickets::Bead,
	},
	piece::Piece,
	plan::{Look, Standing},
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
	/// What it names or was given for, where all of that is done: it may stand
	/// for nothing any more, which only the person can say. Empty where
	/// something is open, or it names nothing that is known.
	pub is_done: Vec<String>,
}

impl Approval {
	/// Finds out whether all is done that it was given for: the pieces, the
	/// rows of the plan and their tickets that its question or its answer names,
	/// and the pieces and rows that waited for it. A ticket of `bd` that no row
	/// has counts as the tracker knows it.
	pub(crate) fn weigh(&mut self, pieces: &[Piece], plan: Option<&Look>) {
		let text = format!("{} {}", self.question, self.answer);
		let is_part =
			|c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_');
		let words: Vec<&str> = text
			.split(|c| !is_part(c))
			.map(|it| it.trim_end_matches('.'))
			.collect();
		let mut found: Vec<(String, bool)> = Vec::new();
		// The tickets of what waited for it.
		let mut waited: Vec<&str> = Vec::new();
		for piece in pieces {
			let id = piece.id.to_string();
			let is_for = piece.waits_for.contains(&self.decision);
			if is_for {
				waited.extend(piece.tickets.iter().map(|it| &**it));
			}
			if is_for || words.contains(&&*id) {
				found.push((id, piece.is_finished()));
			}
		}
		for look in plan.iter().flat_map(|it| &it.rows) {
			let row = &look.row;
			let name = plan.map(|it| it.plan.fixed(row)).unwrap_or_default();
			let is_for = row.waits_for.contains(&self.decision)
				|| row
					.pointers
					.iter()
					.any(|it| it.kind == "decision" && it.to == self.decision);
			if is_for {
				waited.extend(row.tickets.iter().map(|it| &**it));
			}
			if is_for || words.contains(&&*name) {
				let is_over = matches!(
					look.standing,
					Standing::Done | Standing::Dropped(_)
				);
				found.push((name, is_over));
			}
			for ticket in &row.tickets {
				if words.contains(&&**ticket) {
					let is_open = [
						&look.open_tickets,
						&look.named_open,
						&look.unseen_tickets,
					]
					.iter()
					.any(|all| all.contains(ticket))
						|| look.unsure.iter().any(|(id, _)| id == ticket);
					found.push((ticket.clone(), !is_open));
				}
			}
		}
		let beads = plan.and_then(|it| it.beads.as_ref());
		let beads = beads.map_or(&[][..], |it| it.as_slice());
		let others: Vec<&Bead> = beads
			.iter()
			.filter(|it| it.outside.is_none() && words.contains(&&*it.id))
			.filter(|it| found.iter().all(|(name, _)| *name != it.id))
			.collect();
		// Open epics that say nothing of whether its work is done.
		let mut passed_over: Vec<&str> = Vec::new();
		for bead in others {
			if bead.is_open() && is_of_other_work(bead, &waited, beads) {
				passed_over.push(&bead.id);
			} else {
				found.push((bead.id.clone(), !bead.is_open()));
			}
		}
		// A piece or a ticket that is not known may be open. A tracker's own form,
		// `#12`, is not looked up here.
		let has_number = text
			.split('#')
			.skip(1)
			.any(|it| it.starts_with(|first: char| first.is_ascii_digit()));
		let rows = plan.iter().flat_map(|it| &it.rows);
		let tickets = rows.flat_map(|it| &it.row.tickets);
		let tickets = tickets.chain(pieces.iter().flat_map(|it| &it.tickets));
		let trackers: Vec<&str> = tickets
			.filter_map(|it| it.split_once('-').map(|(before, _)| before))
			.collect();
		let is_unknown = has_number
			|| words.iter().any(|it| {
				let before = it.split_once('-').map(|(before, _)| before);
				(is_like_a_name(it)
					|| before.is_some_and(|it| trackers.contains(&it)))
					&& **it != self.decision
					&& !passed_over.contains(it)
					&& found.iter().all(|(name, _)| name != it)
			});
		if !is_unknown && found.iter().all(|(_, is_over)| *is_over) {
			self.is_done = found.into_iter().map(|(name, _)| name).collect();
			self.is_done.dedup();
		}
	}
}

/// Whether a question names an epic only for what its work is no part of, as in
/// "Start ab-1.2 (outside ab-9)?": something waited for the answer, and none of
/// its tickets lies below the epic. Where nothing did, or the place of a ticket
/// is not known, the epic may be what was approved.
fn is_of_other_work(epic: &Bead, waited: &[&str], beads: &[Bead]) -> bool {
	let find = |id: &str| beads.iter().find(|it| it.id == id);
	let holds_some = beads
		.iter()
		.any(|it| it.parent.as_deref() == Some(&*epic.id));
	// A tracker's epics are no deeper than this, and might have a circle.
	let is_within = |id: &str| {
		std::iter::successors(Some(id), |at| find(at)?.parent.as_deref())
			.take(16)
			.any(|at| at == epic.id)
	};
	epic.is_epic
		&& holds_some
		&& !waited.is_empty()
		&& waited.iter().all(|id| find(id).is_some() && !is_within(id))
}

/// Whether a word looks like the name of a piece, a row or a ticket: `W-12`,
/// `ps-4uu`, and not another decision of the ledger.
fn is_like_a_name(word: &str) -> bool {
	let Some((before, after)) = word.split_once('-') else {
		return false;
	};
	(1..=10).contains(&before.len())
		&& before.bytes().all(|it| it.is_ascii_alphanumeric())
		&& !matches!(before, "D" | "Q")
		&& after.bytes().any(|it| it.is_ascii_digit())
}

/// What the person themselves answered to a decision, with its ID.
///
/// # Errors
/// That it is not settled, was dropped, or that somebody else answered it.
pub fn answered(decision: &Decision) -> Result<(&str, String)> {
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
	Ok((answer, id))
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
	let (answer, id) = answered(decision)?;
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
			is_done: Vec::new(),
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
