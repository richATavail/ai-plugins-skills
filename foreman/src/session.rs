//! The Claude sessions that coordinate work.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::{
	happened, running,
	text::{Moment, clip, line, tokens},
	trouble::{Result, refused},
};

/// After how many seconds without a sign of life a session counts as gone.
/// The plugin gives one at least every minute.
pub const GONE_AFTER: u64 = 10 * 60;

/// How long the name of a session is shown at most.
const LONGEST_NAME: usize = 40;

/// How much of its context a session has used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Context {
	/// The tokens in use.
	pub tokens: u64,
	/// The tokens there is room for.
	pub window: u64,
}

impl Context {
	/// The part in use, in whole percent.
	#[must_use]
	pub const fn percent(self) -> u64 {
		match (self.tokens * 100).checked_div(self.window) {
			Some(percent) => percent,
			None => 0,
		}
	}

	/// It in words: `358k of 1M (35%)`.
	#[must_use]
	pub fn words(self) -> String {
		format!(
			"{} of {} ({}%)",
			tokens(self.tokens),
			tokens(self.window),
			self.percent()
		)
	}
}

/// A Claude session that the record knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
	/// Claude's own ID of it.
	pub id: String,
	/// What Claude Code calls it, or called it last; `None` where that was never
	/// known.
	pub name: Option<String>,
	/// When it was first heard of.
	pub began_at: Moment,
	/// When it last gave a sign of life.
	pub seen_at: Moment,
	/// When it ended.
	pub ended_at: Option<Moment>,
	/// Whether the person turned orchestrating on by hand.
	pub is_on: bool,
	/// How full its context was when last heard.
	pub context: Option<Context>,
	/// When it was last compacted.
	pub compacted_at: Option<Moment>,
	/// What it last asked its compaction to keep, and when.
	pub kept: Option<(String, Moment)>,
	/// The session that has its work now.
	pub given_to: Option<String>,
	/// The session whose work it took over.
	pub taken_from: Option<String>,
	/// Whether its Claude Code still runs, which is asked only of one that has
	/// not been heard for long: see [`all`].
	pub still_runs: bool,
}

impl Session {
	/// What a person names it by when they type: the beginning of its ID.
	#[must_use]
	pub fn short(&self) -> &str {
		self.id.get(..8).unwrap_or(&self.id)
	}

	/// When it began, by which a person knows one without a name.
	#[must_use]
	pub fn label(&self) -> String {
		self.began_at.full()
	}

	/// What a person knows it by, for a line of its own: its name, or else when
	/// it began.
	#[must_use]
	pub fn called(&self) -> String {
		self.name.as_deref().map_or_else(
			|| format!("Session of {}", self.label()),
			|name| clip(&line(name), LONGEST_NAME),
		)
	}

	/// The same within a sentence, after `the`.
	#[must_use]
	pub fn in_words(&self) -> String {
		self.name.as_ref().map_or_else(
			|| format!("session of {}", self.label()),
			|_| format!("session \"{}\"", self.called()),
		)
	}

	/// Whether nothing was heard of it for long, though it did not end.
	fn is_unheard(&self, now: Moment) -> bool {
		self.ended_at.is_none() && now.seconds_since(self.seen_at) > GONE_AFTER
	}

	/// Whether nobody is there any more.
	#[must_use]
	pub fn is_gone(&self, now: Moment) -> bool {
		self.ended_at.is_some() || (self.is_unheard(now) && !self.still_runs)
	}

	/// Whether its Claude Code runs, but nothing is heard of it. Its plugin
	/// cannot start foreman then, as after an update that took away the folder
	/// it was in.
	#[must_use]
	pub fn is_silent(&self, now: Moment) -> bool {
		self.is_unheard(now) && self.still_runs
	}

	/// Whether it is there and hears what it is told.
	#[must_use]
	pub fn hears(&self, now: Moment) -> bool {
		!self.is_gone(now) && !self.is_silent(now)
	}
}

/// The columns that [`session_of`] reads.
const SESSION: &str = "id, began_at, seen_at, ended_at, is_on, tokens, window,
	compacted_at, kept, kept_at, given_to, taken_from, name";

/// A session from a row of [`SESSION`].
fn session_of(row: &Row<'_>) -> rusqlite::Result<Session> {
	let number = |at| {
		Ok::<_, rusqlite::Error>(
			row.get::<_, Option<i64>>(at)?
				.and_then(|it| u64::try_from(it).ok()),
		)
	};
	let kept: Option<String> = row.get(8)?;
	let kept_at: Option<i64> = row.get(9)?;
	Ok(Session {
		id: row.get(0)?,
		began_at: Moment(row.get(1)?),
		seen_at: Moment(row.get(2)?),
		ended_at: row.get::<_, Option<i64>>(3)?.map(Moment),
		is_on: row.get(4)?,
		context: number(5)?
			.zip(number(6)?)
			.map(|(tokens, window)| Context { tokens, window }),
		compacted_at: row.get::<_, Option<i64>>(7)?.map(Moment),
		kept: kept.zip(kept_at.map(Moment)),
		given_to: row.get(10)?,
		taken_from: row.get(11)?,
		name: row.get(12)?,
		still_runs: false,
	})
}

/// Records a sign of life, and the session itself at its first.
///
/// # Errors
/// That it could not be written.
pub fn seen(
	write: &Connection,
	project: &str,
	id: &str,
	context: Option<Context>,
	now: Moment,
) -> Result<()> {
	let signed = |number: u64| i64::try_from(number).unwrap_or(i64::MAX);
	write.execute(
		"INSERT INTO sessions (id, project, began_at, seen_at, tokens, window)
		 VALUES (?1, ?2, ?3, ?3, ?4, ?5)
		 ON CONFLICT (id) DO UPDATE SET project = ?2, seen_at = ?3,
			ended_at = NULL, tokens = COALESCE(?4, tokens),
			window = COALESCE(?5, window)",
		params![
			id,
			project,
			now.0,
			context.map(|it| signed(it.tokens)),
			context.map(|it| signed(it.window))
		],
	)?;
	Ok(())
}

/// One session, where the record knows it.
///
/// # Errors
/// That it could not be read.
pub fn find(read: &Connection, id: &str) -> Result<Option<Session>> {
	Ok(read
		.query_row(
			&format!("SELECT {SESSION} FROM sessions WHERE id = ?1"),
			[id],
			session_of,
		)
		.optional()?)
}

/// A project's sessions as the record has them, those heard of last first.
pub(crate) fn recorded(
	read: &Connection,
	project: &str,
) -> Result<Vec<Session>> {
	let mut asked = read.prepare_cached(&format!(
		"SELECT {SESSION} FROM sessions WHERE project = ?1
		 ORDER BY seen_at DESC, id"
	))?;
	let rows = asked.query_map([project], session_of)?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Keeps what Claude Code calls a session, which it does not say of one that
/// has ended.
///
/// # Errors
/// That it could not be written.
pub fn name(write: &Connection, id: &str, name: &str) -> Result<()> {
	write.execute(
		"UPDATE sessions SET name = ?2 WHERE id = ?1 AND name IS NOT ?2",
		params![id, name],
	)?;
	Ok(())
}

/// A project's sessions as Claude Code calls them now. Of those not heard for
/// long it is looked up whether their Claude Code still runs.
///
/// Those that are there come first, in the order they began: each tells of
/// itself every few seconds, and by that they would change places all the time
/// before the person's eyes. Then come the others, those heard of last first.
///
/// # Errors
/// That they could not be read.
pub fn all(
	read: &Connection,
	home: &Path,
	project: &str,
	now: Moment,
) -> Result<Vec<Session>> {
	let mut all = recorded(read, project)?;
	if all.is_empty() {
		return Ok(all);
	}
	let running = running::all(home);
	for session in &mut all {
		let mut its = running.iter().filter(|it| it.session_id == session.id);
		if let Some(name) = its.clone().find_map(running::Running::named) {
			session.name = Some(name.to_owned());
		}
		session.still_runs =
			session.is_unheard(now) && its.any(running::Running::is_there);
	}
	// What is equal in this keeps its place.
	all.sort_by_key(|it| match it.is_gone(now) {
		false => (false, it.began_at.0),
		true => (true, 0),
	});
	Ok(all)
}

/// How many open pieces and waves a session has.
///
/// # Errors
/// That they could not be counted.
pub fn open_work(read: &Connection, id: &str) -> Result<usize> {
	let count: i64 = read.query_row(
		"SELECT (SELECT COUNT(*) FROM pieces WHERE session = ?1
				AND landed_at IS NULL AND dropped_at IS NULL)
			+ (SELECT COUNT(*) FROM waves WHERE session = ?1
				AND landed_at IS NULL AND dropped_at IS NULL)",
		[id],
		|row| row.get(0),
	)?;
	Ok(usize::try_from(count).unwrap_or(0))
}

/// What besides pieces, waves and follow-ups has a session coordinate work, by
/// what [`orchestrates`] goes by, in words for the person.
///
/// # Errors
/// That it could not be read.
pub fn other_work(read: &Connection, id: &str) -> Result<Vec<String>> {
	let (is_on, flags, workers, results, landings): (bool, i64, i64, i64, i64) =
		read.query_row(
			"SELECT EXISTS (SELECT 1 FROM sessions WHERE id = ?1 AND is_on),
				(SELECT COUNT(*) FROM flags JOIN pieces
					ON pieces.project = flags.project AND number = piece
					WHERE session = ?1 AND closed_at IS NULL),
				(SELECT COUNT(*) FROM workers WHERE session = ?1
					AND (ended_at IS NULL OR told_at IS NULL)),
				(SELECT COUNT(*) FROM handoffs AS h
					LEFT JOIN pieces ON pieces.project = h.project
						AND pieces.number = h.piece
					LEFT JOIN waves ON waves.project = h.project
						AND waves.name = h.wave
					WHERE h.told_at IS NULL AND h.job IS NOT NULL
						AND COALESCE(pieces.session, waves.session) = ?1),
				(SELECT COUNT(*) FROM landings AS l
					LEFT JOIN pieces ON pieces.project = l.project
						AND pieces.number = l.piece
					LEFT JOIN waves ON waves.project = l.project
						AND waves.name = l.wave
					WHERE l.asked_at IS NULL AND l.why IS NULL AND l.lacks != ''
						AND COALESCE(pieces.session, waves.session) = ?1)",
			[id],
			|row| {
				Ok((
					row.get(0)?,
					row.get(1)?,
					row.get(2)?,
					row.get(3)?,
					row.get(4)?,
				))
			},
		)?;
	let checks = crate::flow::untold_checks(read, id)?;
	let plans = crate::plan::all_open(read)?;
	let plans = plans.into_iter().filter(|it| it.owner == id);
	let mut all: Vec<String> =
		plans.map(|it| format!("its plan {}", it.id)).collect();
	for (count, noun) in [
		(flags, "flag"),
		(workers, "worker outside a chat"),
		(results, "result it was not told of"),
		(checks, "check of a step it was not told of"),
		(landings, "landing without a reason for what it lacked"),
	] {
		match count {
			0 => {}
			1 => all.push(format!("1 {noun}")),
			_ => {
				let (first, rest) = noun.split_once(' ').unwrap_or((noun, ""));
				all.push(format!("{count} {first}s {rest}").trim_end().into());
			}
		}
	}
	if all.is_empty() && is_on {
		all.push("turned on by you, without a piece".into());
	}
	Ok(all)
}

/// Whether a session coordinates work: it has open work, or an open flag or
/// follow-up of work that is finished, or a worker outside a chat that is
/// watched or whose end it was not told of, or a check of its steps that may
/// still fail or did so unheard, or is still to be asked or told something of it,
/// or the person turned it on.
///
/// # Errors
/// That it could not be read.
pub fn orchestrates(read: &Connection, id: &str) -> Result<bool> {
	let has_work: bool = read.query_row(
		"SELECT EXISTS (SELECT 1 FROM sessions WHERE id = ?1 AND is_on)
			OR EXISTS (SELECT 1 FROM pieces WHERE session = ?1
				AND landed_at IS NULL AND dropped_at IS NULL)
			OR EXISTS (SELECT 1 FROM waves WHERE session = ?1
				AND landed_at IS NULL AND dropped_at IS NULL)
			OR EXISTS (SELECT 1 FROM follow_ups WHERE session = ?1
				AND done_at IS NULL AND dropped_at IS NULL
				AND due <> 'owed')
			OR EXISTS (SELECT 1 FROM flags JOIN pieces
				ON pieces.project = flags.project AND number = piece
				WHERE session = ?1 AND closed_at IS NULL)
			OR EXISTS (SELECT 1 FROM workers WHERE session = ?1
				AND (ended_at IS NULL OR told_at IS NULL))
			OR EXISTS (SELECT 1 FROM handoffs AS h
				LEFT JOIN pieces ON pieces.project = h.project
					AND pieces.number = h.piece
				LEFT JOIN waves ON waves.project = h.project
					AND waves.name = h.wave
				WHERE h.told_at IS NULL AND h.job IS NOT NULL
					AND COALESCE(pieces.session, waves.session) = ?1)
			OR EXISTS (SELECT 1 FROM landings AS l
				LEFT JOIN pieces ON pieces.project = l.project
					AND pieces.number = l.piece
				LEFT JOIN waves ON waves.project = l.project
					AND waves.name = l.wave
				WHERE l.asked_at IS NULL AND l.why IS NULL AND l.lacks != ''
					AND COALESCE(pieces.session, waves.session) = ?1)",
		[id],
		|row| row.get(0),
	)?;
	Ok(has_work
		|| crate::flow::untold_checks(read, id)? > 0
		|| crate::plan::is_open_in(read, id)?)
}

/// The sessions whose work a session has by now: those that gave it theirs, and
/// those that had given theirs to these before. One that goes on has work of its
/// own since: see [`given_at`].
///
/// # Errors
/// That they could not be read.
pub fn formers(read: &Connection, id: &str) -> Result<Vec<String>> {
	let mut asked = read.prepare_cached(
		"WITH RECURSIVE formers(id) AS (
			SELECT id FROM sessions WHERE given_to = ?1
			UNION SELECT s.id FROM sessions AS s
				JOIN formers ON s.given_to = formers.id)
		 SELECT id FROM formers WHERE id <> ?1",
	)?;
	let rows = asked.query_map([id], |row| row.get(0))?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Turns orchestrating on or off by hand.
///
/// # Errors
/// That it could not be written.
pub fn turn(write: &Connection, id: &str, is_on: bool) -> Result<()> {
	write.execute(
		"UPDATE sessions SET is_on = ?2 WHERE id = ?1",
		params![id, is_on],
	)?;
	Ok(())
}

/// The mark of the context's size that a session has passed since it was last
/// told, which counts as told by this.
///
/// # Errors
/// That it could not be read or written.
pub fn passed_mark(
	write: &Connection,
	id: &str,
	context: Context,
	marks: &[u64],
) -> Result<Option<u64>> {
	let told: Option<i64> = write
		.query_row(
			"SELECT told_percent FROM sessions WHERE id = ?1",
			[id],
			|row| row.get(0),
		)
		.optional()?;
	let told = told.and_then(|it| u64::try_from(it).ok()).unwrap_or(0);
	let percent = context.percent();
	let passed = marks.iter().copied().filter(|&it| it <= percent).max();
	let passed = passed.filter(|&mark| mark > told);
	if let Some(mark) = passed {
		write.execute(
			"UPDATE sessions SET told_percent = ?2 WHERE id = ?1",
			params![id, i64::try_from(mark).unwrap_or(0)],
		)?;
	}
	Ok(passed)
}

/// Keeps what a session asks its compaction to keep.
///
/// # Errors
/// That it could not be written.
pub fn keep(
	write: &Connection,
	id: &str,
	kept: &str,
	now: Moment,
) -> Result<()> {
	write.execute(
		"UPDATE sessions SET kept = ?2, kept_at = ?3 WHERE id = ?1",
		params![id, kept, now.0],
	)?;
	Ok(())
}

/// Records that a session was compacted. Its size is not known until its next
/// answer, and is to be told anew.
///
/// # Errors
/// That it could not be written.
pub fn compacted(
	write: &Connection,
	project: &str,
	id: &str,
	how: &str,
	now: Moment,
) -> Result<()> {
	write.execute(
		"UPDATE sessions SET compacted_at = ?2, told_percent = 0, tokens = NULL
		 WHERE id = ?1",
		params![id, now.0],
	)?;
	happened::note(write, project, (None, None), now, "compacted", how)
}

/// Sets when a session was last compacted: what was settled since is on its
/// page.
///
/// # Errors
/// That it could not be written.
pub fn set_compacted_at(
	write: &Connection,
	id: &str,
	at: Option<Moment>,
) -> Result<()> {
	write.execute(
		"UPDATE sessions SET compacted_at = ?2 WHERE id = ?1",
		params![id, at.map(|at| at.0)],
	)?;
	Ok(())
}

/// Records that a session ended.
///
/// # Errors
/// That it could not be written.
pub fn ended(write: &Connection, id: &str, now: Moment) -> Result<()> {
	write.execute(
		"UPDATE sessions SET ended_at = ?2 WHERE id = ?1",
		params![id, now.0],
	)?;
	Ok(())
}

/// Until when what a session began went to another with its work; `None` where
/// it gave none away. What it began since is its own.
///
/// # Errors
/// That it could not be read.
pub fn given_at(read: &Connection, id: &str) -> Result<Option<Moment>> {
	Ok(read
		.query_row(
			"SELECT given_at FROM sessions WHERE id = ?1
				AND given_to IS NOT NULL",
			[id],
			|row| row.get::<_, Option<i64>>(0),
		)
		.optional()?
		.flatten()
		.map(Moment))
}

/// Gives all the open work of one session to another, in one step.
///
/// # Errors
/// That one of them is not of this project, or that there is nothing to give.
pub fn give(
	write: &Connection,
	project: &str,
	(from, to): (&str, &str),
	now: Moment,
) -> Result<()> {
	if from == to {
		return refused("that session has the work already");
	}
	let known = recorded(write, project)?;
	let find = |id: &str| known.iter().find(|session| session.id == id);
	let (Some(giver), Some(_)) = (find(from), find(to)) else {
		return refused("this project has no such session");
	};
	if !orchestrates(write, from)? {
		return refused("that session has no open work to take over");
	}
	// Why something landed as it did only the one before could tell.
	write.execute(
		"UPDATE landings SET asked_at = ?3 WHERE project = ?2
			AND asked_at IS NULL
			AND (EXISTS (SELECT 1 FROM pieces
					WHERE pieces.project = ?2 AND number = landings.piece
					AND session = ?1)
				OR EXISTS (SELECT 1 FROM waves
					WHERE waves.project = ?2 AND name = landings.wave
					AND session = ?1))",
		params![from, project, now.0],
	)?;
	for table in ["pieces", "waves", "plans"] {
		write.execute(
			&format!(
				"UPDATE {table} SET session = ?2 WHERE session = ?1
					AND project = ?3"
			),
			params![from, to, project],
		)?;
	}
	// Whoever takes it goes on by that, and was not cut off itself.
	crate::waking::went_on(write, from, Moment(now.0 + 1))?;
	for table in ["follow_ups", "notes", "approvals", "workers"] {
		write.execute(
			&format!("UPDATE {table} SET session = ?2 WHERE session = ?1"),
			[from, to],
		)?;
	}
	// What it was given of these is not given anew: the page shows them.
	write.execute(
		"INSERT OR IGNORE INTO told (session, what)
			SELECT ?2, what FROM told WHERE session = ?1 AND what LIKE 'due %'",
		[from, to],
	)?;
	// What the one before had yet to hear of the plan, whoever took it hears.
	write.execute(
		"INSERT OR IGNORE INTO told (session, what)
			SELECT ?2, what FROM told
			WHERE session = ?1 AND what LIKE 'to tell %'",
		[from, to],
	)?;
	write.execute(
		"DELETE FROM told WHERE session = ?1 AND what LIKE 'to tell %'",
		[from],
	)?;
	write.execute(
		"UPDATE sessions SET given_to = ?2, given_at = ?3, given_told_at = NULL,
			is_on = 0 WHERE id = ?1",
		params![from, to, now.0],
	)?;
	// Whoever took it may have given its own away before.
	write.execute(
		"UPDATE sessions SET taken_from = ?2, taken_shown_at = NULL, is_on = 1,
			given_to = NULL WHERE id = ?1",
		[to, from],
	)?;
	happened::note(
		write,
		project,
		(None, None),
		now,
		"handed over",
		&format!("the work of the session of {}", giver.label()),
	)
}
