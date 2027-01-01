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
	/// something is open, it names nothing that is known, or it seems to name a
	/// range: what lies within that is not looked up.
	pub is_done: Vec<String>,
}

impl Approval {
	/// Finds out whether all is done that it was given for: the pieces, the
	/// rows of the plan and their tickets that its question or its answer names,
	/// and the pieces and rows that waited for it. A ticket of `bd` that no row
	/// has counts as the tracker knows it.
	pub(crate) fn weigh(&mut self, pieces: &[Piece], plan: Option<&Look>) {
		let text = format!("{} {}", self.question, self.answer);
		let words: Vec<&str> =
			words_at(&text).into_iter().map(|(_, it)| it).collect();
		let mut found: Vec<(String, bool)> = Vec::new();
		for piece in pieces {
			let id = piece.id.to_string();
			if words.contains(&&*id) || piece.waits_for.contains(&self.decision)
			{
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
		for bead in beads.iter().flat_map(|it| it.iter()) {
			let is_named = words.contains(&&*bead.id);
			if is_named
				&& bead.outside.is_none()
				&& found.iter().all(|(name, _)| *name != bead.id)
			{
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
					&& found.iter().all(|(name, _)| name != it)
			});
		let is_name = |word: &str| {
			word != self.decision
				&& (is_like_a_name(word)
					|| found.iter().any(|(name, _)| name == word))
		};
		if !is_unknown
			&& !names_a_range(&text, is_name)
			&& found.iter().all(|(_, is_over)| *is_over)
		{
			self.is_done = found.into_iter().map(|(name, _)| name).collect();
			self.is_done.dedup();
		}
	}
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

/// Whether a text seems to name a range, such as `W-01 to W-04` or `from W-01 on`,
/// of which only the ends are names. No sentence is understood here: whatever may
/// be one counts, since a mark that is missing costs nothing, and a wrong one may
/// cost an approval. `is_name` says which words are names.
fn names_a_range(text: &str, is_name: impl Fn(&str) -> bool) -> bool {
	/// What may stand right before an end of one.
	const BEFORE: [&str; 10] = [
		"from", "until", "till", "through", "since", "after", "before",
		"between", "beyond", "past",
	];
	/// What may stand right after one.
	const AFTER: [&str; 11] = [
		"on",
		"onward",
		"onwards",
		"up",
		"upward",
		"upwards",
		"ff",
		"following",
		"through",
		"until",
		"till",
	];
	let words = words_at(text);
	let word = |at: usize| {
		words
			.get(at)
			.map_or_else(String::new, |it| it.1.to_lowercase())
	};
	let is_number =
		|it: &str| !it.is_empty() && it.bytes().all(|it| it.is_ascii_digit());
	if words.iter().any(|(_, it)| it.contains("..")) {
		return true;
	}
	let mut last: Option<(usize, &str)> = None;
	for (at, &(start, name)) in words.iter().enumerate() {
		if !is_name(name) {
			continue;
		}
		let before = at.checked_sub(1).map(word).unwrap_or_default();
		let is_up_to = before == "to"
			&& at.checked_sub(2).is_some_and(|it| word(it) == "up");
		// `W-01 and following` is as open as `W-01 following`.
		let next = at + 1 + usize::from(word(at + 1) == "and");
		if is_up_to
			|| BEFORE.contains(&&*before)
			|| AFTER.contains(&&*word(next))
			|| is_number(&word(at + 1))
			|| is_number(&word(at + 2))
		{
			return true;
		}
		if let Some((end, other)) = last
			&& are_apart(other, name)
			&& !is_list(&text[end..start])
		{
			return true;
		}
		last = Some((start + name.len(), name));
	}
	false
}

/// The words of a text that may be names, each with where it begins. A point at
/// the end of one is the sentence's.
fn words_at(text: &str) -> Vec<(usize, &str)> {
	let mut words = Vec::new();
	let mut from = 0;
	while let Some(start) = text[from..].find(is_part).map(|it| from + it) {
		let rest = &text[start..];
		let length = rest.find(|c| !is_part(c)).unwrap_or(rest.len());
		let word = rest[..length].trim_end_matches('.');
		if !word.is_empty() {
			words.push((start, word));
		}
		from = start + length;
	}
	words
}

/// Whether a letter may be part of a name.
const fn is_part(letter: char) -> bool {
	letter.is_ascii_alphanumeric() || matches!(letter, '-' | '.' | '_')
}

/// Whether others may lie between two names: they begin alike, and their numbers
/// are not neighbors.
fn are_apart(one: &str, other: &str) -> bool {
	let parts = |name: &str| {
		let start = name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
		let number = name[start..].parse::<u64>().ok()?;
		Some((name[..start].to_owned(), number))
	};
	match (parts(one), parts(other)) {
		(Some((one, first)), Some((other, last))) => {
			one == other && first.abs_diff(last) > 1
		}
		_ => false,
	}
}

/// Whether what stands between two names only lists them.
fn is_list(between: &str) -> bool {
	let is_mark = |c: char| {
		c.is_whitespace()
			|| matches!(c, ',' | ';' | '/' | '&' | '+' | '(' | ')' | '[' | ']')
			// How a name is set off in a text.
			|| matches!(c, '`' | '*' | '"')
	};
	let mut words = between.split(is_mark).filter(|it| !it.is_empty());
	words.all(|it| matches!(&*it.to_lowercase(), "and" | "or"))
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

#[cfg(test)]
mod tests {
	use super::*;

	/// What may be a range is taken for one, and a plain list is not: else
	/// hardly any approval would be marked any more.
	#[test]
	fn a_range_is_told_from_a_list() {
		for text in [
			"Build W-01 to W-04?",
			"Build W-01 through W-04",
			"Build W-04 down to W-01",
			"W-01 - W-04",
			"W-01–W-04",
			"W-01 … W-04",
			"W-01...W-04",
			"W-01..04",
			"W-01, W-02 to W-04",
			"rows P-2.1 to P-2.4",
			"W-01 to 04",
			"W-01, 02",
			"W-01 up to 04",
			"from W-01",
			"From W-01 to W-02",
			"all until W-02",
			"till W-02",
			"through W-02",
			"since W-01",
			"after W-01",
			"before W-02",
			"between W-01 and W-02",
			"beyond W-01",
			"past W-01",
			"up to W-02",
			"W-01 on",
			"W-01 onward",
			"W-01 onwards",
			"W-01 up",
			"W-01 upward",
			"W-01 upwards",
			"W-01 ff.",
			"W-01 following",
			"W-01 and following",
			"W-01 through the end",
			"W-01 until it is done",
			"W-01 till then",
		] {
			assert!(names_a_range(text, is_like_a_name), "{text}");
		}
		for text in [
			"Build W-01?",
			"Build W-01 and W-02? Yes",
			"W-01, W-03",
			"W-01, W-03, and W-07 (or W-09)",
			"`W-01` and **W-04**",
			"W-01/W-03; W-05 & W-07 + W-09",
			"W-01 to W-02",
			"W-02. Then W-01.",
			"W-01 with ha-212",
			"ps-4uu then ps-9ab",
			"Build W-01...",
			"Merge it by itself, from now on?",
		] {
			assert!(!names_a_range(text, is_like_a_name), "{text}");
		}
	}
}
