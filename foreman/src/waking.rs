//! Giving a session work by the clock: what it left itself for a time, and,
//! where a usage limit cut it off, a word to go on once that starts anew.
//!
//! Being cut off is kept as a follow-up like any other. So it is on the board,
//! the person can call it off, and whoever takes over the work has it too.

use std::path::Path;

use rusqlite::{Connection, params};

use crate::{
	follow::{self, Due, FollowUp},
	limits, session,
	text::{Moment, line},
	trouble::Result,
};

/// What is to be done by a session that was cut off, as the board has it.
const GO_ON: &str = "Go on where a usage limit cut this off";

/// How long before a session was cut off its agents may have been, in
/// milliseconds: it hears of that only when it is next at work itself.
const BEFORE_MS: i64 = 60 * 60 * 1000;

/// Ends what stands for this session's being cut off before `until`.
fn end_cuts(write: &Connection, session: &str, until: Moment) -> Result<()> {
	write.execute(
		"UPDATE follow_ups SET done_at = ?2 WHERE session = ?1 AND due = 'cut'
			AND done_at IS NULL AND dropped_at IS NULL AND created_at < ?2",
		params![session, until.0],
	)?;
	Ok(())
}

/// Records that a turn of a session began: nobody need wake it any more, for
/// Claude Code or the person had it go on.
///
/// # Errors
/// That it could not be written.
pub fn went_on(write: &Connection, session: &str, at: Moment) -> Result<()> {
	end_cuts(write, session, at)
}

/// Records that a turn of a session was ended by a limit, where the session
/// coordinates work and it is known which limit that may be.
///
/// # Errors
/// That it could not be written.
pub fn cut_off(
	write: &Connection,
	whose: (&str, &str),
	home: &Path,
	now: Moment,
) -> Result<()> {
	if !session::orchestrates(write, whose.1)? {
		return Ok(());
	}
	let Some((limit, at)) = limits::that_cut(&limits::known(home, now)) else {
		return Ok(());
	};
	// One is enough, however often it is tried meanwhile.
	end_cuts(write, whose.1, Moment(now.0 + 1))?;
	let due = Due::Reset {
		limit,
		at,
		is_cut: true,
	};
	follow::add(write, whose, None, GO_ON, &due, now)?;
	Ok(())
}

/// The agents of a session that failed since shortly before a moment, by name
/// and ID, where no later one took up their piece.
fn cut_agents(
	read: &Connection,
	(project, session): (&str, &str),
	since: Moment,
) -> Result<Vec<String>> {
	let mut asked = read.prepare_cached(
		"SELECT title, id FROM agents AS it WHERE project = ?1 AND session = ?2
			AND ended_how = 'failed' AND ended_at >= ?3
			AND NOT EXISTS (SELECT 1 FROM agents AS later
				WHERE later.project = it.project AND later.piece = it.piece
				AND later.began_at > it.began_at)
		 ORDER BY ended_at",
	)?;
	let rows = asked.query_map(
		params![project, session, since.0 - BEFORE_MS],
		|row| {
			let (title, id): (String, String) = (row.get(0)?, row.get(1)?);
			Ok(format!("\"{}\" ({id})", line(&title)))
		},
	)?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// What a session is told now that it left for this time, or since a limit
/// that cut it off has started anew; all that is new in one, and once. While a
/// limit is used up it waits: the session would only be cut off again. Where the
/// settings have it that nobody `wakes`, what cut it off is forgotten.
///
/// # Errors
/// That it could not be read or written.
pub fn news(
	write: &Connection,
	whose: (&str, &str),
	(home, now): (&Path, Moment),
	wakes: bool,
) -> Result<Option<String>> {
	let (project, session) = whose;
	if !wakes {
		end_cuts(write, session, Moment(now.0 + 1))?;
	}
	let is_ready = |it: &FollowUp| {
		it.session == session && it.due.wakes_at().is_some_and(|at| at <= now)
	};
	let mut ready = follow::open(write, project)?;
	ready.retain(is_ready);
	if ready.is_empty() || limits::is_any_full(&limits::known(home, now)) {
		return Ok(None);
	}
	let mut new = Vec::new();
	for it in ready {
		let count = write.execute(
			"INSERT OR IGNORE INTO told (session, what) VALUES (?1, ?2)",
			params![session, format!("due {}", it.id)],
		)?;
		if count > 0 {
			new.push(it);
		}
	}
	if new.is_empty() {
		return Ok(None);
	}
	let is_cut =
		|it: &&FollowUp| matches!(it.due, Due::Reset { is_cut, .. } if is_cut);
	let cut = new.iter().find(is_cut);
	let reset = new.iter().find_map(|it| match &it.due {
		Due::Reset { limit, .. } => Some(limits::span(limit)),
		_ => None,
	});
	let mut text = Vec::new();
	if let Some(span) = reset {
		text.push(format!("The usage limit of {span} has started anew."));
	}
	if let Some(cut) = cut {
		let since: i64 = write.query_row(
			"SELECT created_at FROM follow_ups WHERE id = ?1",
			[cut.id],
			|row| row.get(0),
		)?;
		let since = Moment(since);
		text.push(format!(
			"It cut you off on {}, and foreman has you go on.",
			since.full()
		));
		let agents = cut_agents(write, whose, since)?;
		if !agents.is_empty() {
			text.push(format!(
				"These agents of yours failed around then: {}. A message to an \
				 agent's ID has it go on with all it knows, if it can still be \
				 reached.",
				agents.join(", ")
			));
		}
		// It is said by this.
		end_cuts(write, session, now)?;
	}
	let left: Vec<String> = new
		.iter()
		.filter(|it| !is_cut(it))
		.map(|it| format!("\n{}. {}", it.id, line(&it.what)))
		.collect();
	if !left.is_empty() {
		text.push(format!(
			"You left this for now:{}\nTake off what is done: follow_up, action \
			 done, with its number.",
			left.concat()
		));
	}
	text.push(
		"Call foreman's tool state first: it says where the work stands. Then \
		 go on."
			.into(),
	);
	Ok(Some(text.join(" ")))
}
