//! What a session does now: the row it works on, whether it works or stopped,
//! and what goes on without it.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;

use crate::{
	agent::Agent,
	background::{self, Seen},
	plan::{self, Look, RowLook},
	session::Session,
	text::{Moment, clip, counted, lasting, line},
	trouble::Result,
	worker::WorkerLook,
};

/// The most rows, pieces or commands that are named in one line.
const NAMED: usize = 3;

/// Something that runs in the background, as Claude Code tells of it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Told {
	/// Claude Code's ID of it.
	id: String,
	/// What it is, in the words it was started with.
	what: String,
}

/// What a session says of itself with whatever it asks.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Doing {
	/// Whether a turn of it runs.
	is_working: bool,
	/// Since when that is so, in milliseconds since 1970.
	since: i64,
	/// What still ran when it stopped; `None` where Claude Code did not say.
	runs: Option<Vec<Told>>,
	/// When the last turn began, as far as that is known.
	began: Option<i64>,
	/// Since when a turn that is open only waits for what runs in the
	/// background.
	waits_since: Option<i64>,
}

/// How long after a wait began it is looked up what runs, in milliseconds: what
/// was started with it may be written down a moment later.
const LOOKS_MS: i64 = 20_000;

impl Doing {
	/// What runs in the background of a turn that waits, where it is to be
	/// looked up now. By itself, before the record is held: it reads a file.
	#[must_use]
	pub fn look(
		&self,
		home: &Path,
		session: &str,
		now: Moment,
	) -> Option<Seen> {
		let since = self.waits_since.filter(|_| self.is_working)?;
		(now.0 - since < LOOKS_MS).then(|| background::look(home, session))
	}
}

/// Something that ran when the session last stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
	/// What it is.
	pub what: String,
	/// When it was first heard of.
	pub since: Moment,
}

/// What a session does now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Now {
	/// The session.
	pub session: String,
	/// What it works on, in words, as far as that is known.
	pub on: Option<String>,
	/// Whether it works, and since when it does or does not.
	pub turn: Option<(bool, Moment)>,
	/// Since when its open turn only waits.
	pub waits: Option<Moment>,
	/// What ran in the background when it last stopped or waited.
	pub runs: Vec<Run>,
	/// How many agents of its are at work.
	pub agents: usize,
	/// How many workers of its are watched that were started outside a chat.
	pub workers: usize,
	/// Its agents that handed in while something of theirs still runs.
	pub left: Vec<Agent>,
	/// When foreman gives it a prompt by the clock next.
	pub wakes: Option<Moment>,
}

/// Records what a session says it does. What still ran when it last stopped is
/// kept while it works: it is told anew at the end of the turn, or `seen` where
/// it waits before that.
///
/// # Errors
/// That it could not be written.
pub fn take(
	write: &Connection,
	session: &str,
	doing: &Doing,
	seen: Option<&Seen>,
) -> Result<()> {
	if let Some(began) = doing.began {
		crate::waking::went_on(write, session, Moment(began))?;
	}
	for id in seen.into_iter().flat_map(|it| &it.ended) {
		write.execute(
			"DELETE FROM session_runs WHERE session = ?1 AND id = ?2",
			[session, id],
		)?;
	}
	for run in seen.into_iter().flat_map(|it| &it.runs) {
		let at = run.at.map(|it| it.0);
		// What was there before this turn is known by the end of the last one.
		if at.zip(doing.began).is_some_and(|(at, began)| at < began) {
			continue;
		}
		let at = at.or(doing.waits_since);
		write.execute(
			"INSERT OR IGNORE INTO session_runs (session, id, what, since)
			 VALUES (?1, ?2, ?3, ?4)",
			params![session, run.id, run.what, at.unwrap_or(doing.since)],
		)?;
	}
	let is_known: bool = write.query_row(
		"SELECT EXISTS (SELECT 1 FROM sessions WHERE id = ?1
			AND is_working = ?2 AND turned_at = ?3 AND waits_since IS ?4)",
		params![session, doing.is_working, doing.since, doing.waits_since],
		|row| row.get(0),
	)?;
	if is_known {
		return Ok(());
	}
	write.execute(
		"UPDATE sessions SET is_working = ?2, turned_at = ?3, waits_since = ?4
		 WHERE id = ?1",
		params![session, doing.is_working, doing.since, doing.waits_since],
	)?;
	if doing.is_working {
		return Ok(());
	}
	let runs = doing.runs.as_deref().unwrap_or_default();
	let mut asked =
		write.prepare("SELECT id FROM session_runs WHERE session = ?1")?;
	let known = asked
		.query_map([session], |row| row.get::<_, String>(0))?
		.collect::<rusqlite::Result<Vec<_>>>()?;
	for id in known {
		if !runs.iter().any(|it| it.id == id) {
			write.execute(
				"DELETE FROM session_runs WHERE session = ?1 AND id = ?2",
				[session, &id],
			)?;
		}
	}
	for run in runs {
		write.execute(
			"INSERT OR IGNORE INTO session_runs (session, id, what, since)
			 VALUES (?1, ?2, ?3, ?4)",
			params![session, run.id, line(&run.what), doing.since],
		)?;
	}
	Ok(())
}

/// Forgets what a session did: it ended, or the turn it was in is no more.
///
/// # Errors
/// That it could not be written.
pub fn forget(write: &Connection, session: &str) -> Result<()> {
	write.execute(
		"UPDATE sessions SET is_working = NULL, turned_at = NULL,
			waits_since = NULL WHERE id = ?1",
		[session],
	)?;
	write.execute("DELETE FROM session_runs WHERE session = ?1", [session])?;
	Ok(())
}

/// Forgets that a session is in a turn. What it said last was before the plugin
/// was loaded, and that turn may never have come to its end.
///
/// # Errors
/// That it could not be written.
pub fn forget_turn(write: &Connection, session: &str) -> Result<()> {
	write.execute(
		"UPDATE sessions SET is_working = NULL, turned_at = NULL,
			waits_since = NULL WHERE id = ?1 AND is_working",
		[session],
	)?;
	Ok(())
}

/// Names in one line, not too many.
fn few(all: &[String]) -> Option<String> {
	let mut text = all.iter().take(NAMED).cloned().collect::<Vec<_>>();
	if all.len() > NAMED {
		text.push(format!("{} more", all.len() - NAMED));
	}
	(!text.is_empty()).then(|| text.join(", "))
}

/// A row by its name and title.
fn row_in_words(plan: &plan::Plan, row: &plan::Row) -> String {
	let name = row
		.label
		.as_deref()
		.map_or_else(|| format!("{}.{}", plan.id, row.number), line);
	format!("{name} {}", clip(&line(&row.title), 60))
}

/// What a session works on: the rows it said last that it began, or else those
/// of its plan with a ticket in progress.
fn on(
	read: &Connection,
	project: &str,
	session: &str,
	look: Option<&Look>,
) -> Result<Option<String>> {
	let plan = plan::of(read, project, &[session.to_owned()])?;
	if let Some(plan) = &plan {
		let begun = || {
			plan.rows
				.iter()
				.filter(|row| !row.is_over() && row.built_at.is_none())
				.filter_map(|row| Some((row.begun_at?, row)))
		};
		let last = begun().map(|(at, _)| at).max();
		let rows: Vec<String> = begun()
			.filter(|(at, _)| Some(*at) == last)
			.map(|(_, row)| row_in_words(plan, row))
			.collect();
		if !rows.is_empty() {
			return Ok(few(&rows));
		}
		// Which of its tickets somebody works on is known only of the plan that
		// was looked at.
		if let Some(look) = look.filter(|it| it.plan.id == plan.id) {
			let is_busy = |it: &&RowLook| {
				!it.busy_tickets.is_empty()
					&& it.parts.1 == 0
					&& !it.row.is_over()
					&& it.row.built_at.is_none()
			};
			let rows: Vec<String> = look
				.rows
				.iter()
				.filter(is_busy)
				.map(|it| row_in_words(plan, &it.row))
				.collect();
			if !rows.is_empty() {
				return Ok(few(&rows));
			}
		}
	}
	Ok(None)
}

/// What each session does that is there and coordinates work.
///
/// # Errors
/// That it could not be read.
pub fn all(
	read: &Connection,
	project: &str,
	sessions: &[Session],
	(look, agents, workers): (Option<&Look>, &[Agent], &[WorkerLook]),
	now: Moment,
) -> Result<Vec<Now>> {
	let left = crate::agent::with_left(read, project)?;
	let to_do = crate::follow::open(read, project)?;
	let mut all = Vec::new();
	for session in sessions.iter().filter(|it| it.hears(now)) {
		if !crate::session::orchestrates(read, &session.id)? {
			continue;
		}
		let turn: Option<(Option<bool>, Option<i64>, Option<i64>)> = read
			.query_row(
				"SELECT is_working, turned_at, waits_since FROM sessions
				 WHERE id = ?1",
				[&session.id],
				|row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
			)
			.optional()?;
		let mut asked = read.prepare_cached(
			"SELECT what, since FROM session_runs WHERE session = ?1
			 ORDER BY since, id",
		)?;
		let runs = asked
			.query_map([&session.id], |row| {
				Ok(Run {
					what: row.get(0)?,
					since: Moment(row.get(1)?),
				})
			})?
			.collect::<rusqlite::Result<_>>()?;
		let is_its = |agent: &&Agent| agent.session == session.id;
		all.push(Now {
			session: session.id.clone(),
			on: on(read, project, &session.id, look)?,
			turn: turn
				.and_then(|(is_working, at, _)| is_working.zip(at.map(Moment))),
			waits: turn.and_then(|(.., waits)| waits).map(Moment),
			runs,
			agents: agents.iter().filter(is_its).count(),
			workers: workers
				.iter()
				.filter(|it| it.worker.session == session.id)
				.count(),
			left: left.iter().filter(is_its).cloned().collect(),
			wakes: to_do
				.iter()
				.filter(|it| it.session == session.id)
				.filter_map(|it| it.due.wakes_at())
				.filter(|at| *at > now)
				.min(),
		});
	}
	Ok(all)
}

impl Now {
	/// Whether anything is known that is worth a line.
	#[must_use]
	pub const fn is_known(&self) -> bool {
		self.on.is_some() || self.turn.is_some() || !self.left.is_empty()
	}

	/// Whether it works itself, and does not only wait.
	#[must_use]
	pub fn is_working(&self) -> bool {
		self.waits.is_none()
			&& self.turn.is_some_and(|(is_working, _)| is_working)
	}

	/// What ran when it last stopped or waited, each with how long it has been there.
	#[must_use]
	pub fn runs_in_words(&self, now: Moment) -> Option<String> {
		let runs: Vec<String> = self
			.runs
			.iter()
			.map(|run| {
				let since = lasting(now.seconds_since(run.since));
				format!("{} ({since})", clip(&line(&run.what), 80))
			})
			.collect();
		few(&runs)
	}

	/// Whether it works, waits or stopped, in words. `questions` is how many of
	/// its questions the person has not answered.
	#[must_use]
	pub fn doing(&self, questions: usize, now: Moment) -> Option<String> {
		let (is_working, since) = self.turn?;
		if is_working && self.waits.is_none() {
			let since = lasting(now.seconds_since(since));
			return Some(format!("working, {since}"));
		}
		let asks = match questions {
			0 => String::new(),
			1 => ", 1 question waits on you".into(),
			count => format!(", {count} questions wait on you"),
		};
		let mut waits = Vec::new();
		if self.agents > 0 {
			waits.push(counted(self.agents, "agent"));
		}
		if self.workers > 0 {
			waits.push(counted(self.workers, "worker"));
		}
		waits.extend(self.runs_in_words(now));
		if !waits.is_empty() {
			return Some(format!("waits for: {}{asks}", waits.join(", ")));
		}
		// What for is not known, but that it does nothing meanwhile is.
		if let Some(since) = self.waits {
			let since = lasting(now.seconds_since(since));
			return Some(format!("waits, {since}{asks}"));
		}
		let wakes = self
			.wakes
			.map_or_else(String::new, |at| format!(", wakes {}", at.full()));
		Some(format!("stopped {}{wakes}{asks}", since.label(now)))
	}

	/// Its agents that handed in and left something running, a line each.
	pub fn left_in_words(&self, now: Moment) -> impl Iterator<Item = String> {
		self.left.iter().map(move |agent| {
			let since = agent.left_since.unwrap_or(now);
			format!(
				"{} · handed in, something of its still runs, {}",
				clip(&line(&agent.title), 80),
				lasting(now.seconds_since(since))
			)
		})
	}
}
