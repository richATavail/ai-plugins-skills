//! Deleting what finished work left behind, once the person says so.
//!
//! The lasting history is git's and the tickets'. Of each piece one line stays
//! here: its name, its tickets, its branch, and when and with which commit it
//! landed. Nothing of open work is touched.

use std::{
	fs,
	path::{Path, PathBuf},
};

use rusqlite::{Connection, params};

use crate::{
	happened, session,
	store::Store,
	text::Moment,
	trouble::{Result, refused},
};

/// How long an agent of a finished piece may have been silent and still count
/// as at work, in milliseconds. One whose chat crashed never says that it
/// ended.
const DAY: i64 = 24 * 60 * 60 * 1000;

/// What can be deleted by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
	/// What jobs printed.
	Output,
	/// What agents left for the next one.
	Notes,
	/// The jobs, reviews, agents and events of finished pieces.
	Results,
	/// The rows of closed plans.
	Plans,
	/// All there is of the project.
	Whole,
}

impl Part {
	/// Each, as they are listed.
	pub const ALL: [Self; 5] = [
		Self::Output,
		Self::Notes,
		Self::Results,
		Self::Plans,
		Self::Whole,
	];

	/// What a person reads for it.
	#[must_use]
	pub const fn title(self) -> &'static str {
		match self {
			Self::Output => "Output of finished jobs",
			Self::Notes => "Notes of agents and handovers",
			Self::Results => "Results, reviews and events in full",
			Self::Plans => "Closed plans",
			Self::Whole => "The whole project",
		}
	}
}

/// How long ago work has to be finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Age {
	/// However short.
	Any,
	/// More than a week.
	Week,
	/// More than thirty days.
	Month,
}

impl Age {
	/// Each, as they are listed.
	pub const ALL: [Self; 3] = [Self::Any, Self::Week, Self::Month];

	/// What a person reads for it.
	#[must_use]
	pub const fn title(self) -> &'static str {
		match self {
			Self::Any => "any time",
			Self::Week => "more than 7 days ago",
			Self::Month => "more than 30 days ago",
		}
	}

	/// The next one, around in a circle.
	#[must_use]
	pub const fn next(self) -> Self {
		match self {
			Self::Any => Self::Week,
			Self::Week => Self::Month,
			Self::Month => Self::Any,
		}
	}

	/// The last moment at which it may have been finished.
	const fn until(self, now: Moment) -> i64 {
		match self {
			Self::Any => now.0,
			Self::Week => now.0 - 7 * DAY,
			Self::Month => now.0 - 30 * DAY,
		}
	}
}

/// How much something is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Amount {
	/// Of how many.
	pub count: u64,
	/// In bytes; of the record's about, as the texts take.
	pub bytes: u64,
}

impl Amount {
	/// Adds another.
	const fn add(&mut self, other: Self) {
		self.count += other.count;
		self.bytes += other.bytes;
	}
}

/// What there is to delete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
	/// For work finished how long ago.
	pub age: Age,
	/// How many finished pieces it is about.
	pub pieces: u64,
	/// How much of each part, in the order of [`Part::ALL`].
	pub parts: [Amount; 5],
	/// Why the whole project cannot be deleted; `None` where it can.
	pub why_not_whole: Option<String>,
}

impl Look {
	/// How much there is of a part.
	#[must_use]
	pub fn of(&self, part: Part) -> Amount {
		let mut all = Part::ALL.iter().zip(self.parts);
		all.find(|(one, _)| **one == part)
			.map_or_else(Amount::default, |(_, amount)| amount)
	}

	/// How much these are together. The whole project holds all others.
	#[must_use]
	pub fn sum(&self, parts: &[Part]) -> Amount {
		if parts.contains(&Part::Whole) {
			return self.of(Part::Whole);
		}
		let mut sum = Amount::default();
		for part in parts {
			sum.add(self.of(*part));
		}
		sum
	}
}

/// The pieces whose details may go: finished and acknowledged, with nothing
/// about them open. `?1` is the project, `?2` until when they have to be
/// finished, `?3` since when an agent that did not end counts as at work.
const PIECES: &str = "SELECT p.number FROM pieces AS p WHERE p.project = ?1
	AND p.retired_at IS NOT NULL AND COALESCE(p.landed_at, p.dropped_at) <= ?2
	AND NOT EXISTS (SELECT 1 FROM flags WHERE project = ?1
		AND piece = p.number AND closed_at IS NULL)
	AND NOT EXISTS (SELECT 1 FROM follow_ups WHERE project = ?1
		AND done_at IS NULL AND dropped_at IS NULL AND (piece = p.number
			OR wave = p.wave OR (due = 'wave' AND due_on = p.wave)
			OR (due = 'piece' AND due_on = CAST(p.number AS TEXT))))
	AND NOT EXISTS (SELECT 1 FROM jobs WHERE project = ?1
		AND piece = p.number AND ended_at IS NULL)
	AND NOT EXISTS (SELECT 1 FROM agents WHERE project = ?1
		AND piece = p.number AND ended_at IS NULL AND seen_at > ?3)
	AND NOT EXISTS (SELECT 1 FROM workers WHERE project = ?1
		AND piece = p.number AND ended_at IS NULL)
	AND NOT EXISTS (SELECT 1 FROM handoffs WHERE project = ?1
		AND piece = p.number AND told_at IS NULL AND job IS NOT NULL)
	AND NOT EXISTS (SELECT 1 FROM landings WHERE project = ?1
		AND piece = p.number AND lacks IS NULL)";

/// The waves likewise: all their pieces have to be among those.
fn waves() -> String {
	format!(
		"SELECT w.name FROM waves AS w WHERE w.project = ?1
			AND w.retired_at IS NOT NULL
			AND COALESCE(w.landed_at, w.dropped_at) <= ?2
			AND NOT EXISTS (SELECT 1 FROM pieces WHERE project = ?1
				AND wave = w.name AND number NOT IN ({PIECES}))
			AND NOT EXISTS (SELECT 1 FROM follow_ups WHERE project = ?1
				AND done_at IS NULL AND dropped_at IS NULL
				AND (wave = w.name OR (due = 'wave' AND due_on = w.name)))
			AND NOT EXISTS (SELECT 1 FROM jobs WHERE project = ?1
				AND wave = w.name AND ended_at IS NULL)
			AND NOT EXISTS (SELECT 1 FROM handoffs WHERE project = ?1
				AND wave = w.name AND told_at IS NULL AND job IS NOT NULL)
			AND NOT EXISTS (SELECT 1 FROM landings WHERE project = ?1
				AND wave = w.name AND piece IS NULL AND lacks IS NULL)"
	)
}

/// Rows of a table with a piece and a wave that are of finished work, or of
/// none and as old as this column says.
fn of_finished(at: &str) -> String {
	let waves = waves();
	format!(
		"project = ?1 AND (piece IN ({PIECES})
			OR (piece IS NULL AND wave IN ({waves}))
			OR (piece IS NULL AND wave IS NULL AND {at} <= ?2))"
	)
}

/// What is deleted of a table for a part, as a condition on its rows.
///
/// Of every table whose numbers people and agents are told, the last row stays:
/// SQLite would give its number again.
fn cuts() -> Vec<(Part, &'static str, String)> {
	let keep_last = |table: &str| {
		format!("AND id <> (SELECT COALESCE(MAX(id), 0) FROM {table})")
	};
	let by_piece = format!("project = ?1 AND piece IN ({PIECES})");
	let waves = waves();
	let plans = "project = ?1 AND plan IN (SELECT number FROM plans
		WHERE project = ?1 AND closed_at <= ?2)";
	vec![
		(
			Part::Notes,
			"agent_notes",
			format!("{} {}", of_finished("at"), keep_last("agent_notes")),
		),
		(
			Part::Notes,
			"handoffs",
			format!(
				"{} AND told_at IS NOT NULL {}",
				of_finished("created_at"),
				keep_last("handoffs")
			),
		),
		(
			Part::Results,
			"jobs",
			// By the last that passed of each command foreman knows how long
			// the next takes, and with how much memory.
			format!(
				"{} AND ended_at IS NOT NULL {}
				 AND NOT (exit IS 0 AND ended_by IS NULL
					AND NOT EXISTS (SELECT 1 FROM jobs AS later
						WHERE later.project = jobs.project
						AND later.command = jobs.command
						AND later.host = jobs.host
						AND later.exit = 0 AND later.ended_by IS NULL
						AND (later.ended_at, later.id)
							> (jobs.ended_at, jobs.id)))",
				of_finished("ended_at"),
				keep_last("jobs")
			),
		),
		(
			Part::Results,
			"happened",
			format!("{} {}", of_finished("at"), keep_last("happened")),
		),
		(Part::Results, "reviews_kept", by_piece.clone()),
		(Part::Results, "step_reports", by_piece.clone()),
		(
			Part::Results,
			"holds",
			format!(
				"project = ?1 AND (subject IN ({waves}) OR subject IN
					(SELECT printf('W-%02d', number) FROM pieces
					 WHERE project = ?1 AND number IN ({PIECES})))"
			),
		),
		(
			Part::Results,
			"agents",
			// What a piece cost is the sum of its agents'.
			format!("{by_piece} AND cost IS NULL"),
		),
		(
			Part::Results,
			"workers",
			format!(
				"project = ?1 AND ended_at IS NOT NULL AND (piece IN ({PIECES})
					OR (piece IS NULL AND ended_at <= ?2))"
			),
		),
		(
			Part::Results,
			"flag_lines",
			format!("flag IN (SELECT id FROM flags WHERE {by_piece})"),
		),
		(Part::Results, "flags", by_piece.clone()),
		(Part::Results, "flows", by_piece.clone()),
		(Part::Results, "flow_runs", by_piece.clone()),
		(
			Part::Results,
			"follow_ups",
			format!(
				"{} AND (done_at IS NOT NULL OR dropped_at IS NOT NULL) {}",
				of_finished("COALESCE(done_at, dropped_at)"),
				keep_last("follow_ups")
			),
		),
		(
			Part::Results,
			"notes",
			// A line to the person that belongs to nothing goes once it was
			// put away.
			format!(
				"{} AND (piece IS NOT NULL OR wave IS NOT NULL
					OR retired_at IS NOT NULL) {}",
				of_finished("at"),
				keep_last("notes")
			),
		),
		(
			Part::Results,
			"piece_refs",
			format!("{by_piece} AND what NOT IN ('ticket', 'section', 'row')"),
		),
		(Part::Plans, "plan_rows", plans.to_owned()),
		(Part::Plans, "plan_ties", plans.to_owned()),
		(Part::Plans, "plan_told", plans.to_owned()),
		(Part::Plans, "plan_changes", plans.to_owned()),
		(Part::Plans, "plan_releases", plans.to_owned()),
		(Part::Plans, "plan_mended", plans.to_owned()),
	]
}

/// Every table of the record, with the rows of a project in it.
pub(crate) const TABLES: [(&str, &str); 33] = [
	("told", OF_SESSIONS),
	("session_runs", OF_SESSIONS),
	("cost_seen", OF_SESSIONS),
	(
		"flag_lines",
		"flag IN (SELECT id FROM flags WHERE project = ?1)",
	),
	("sessions", OF_PROJECT),
	("waves", OF_PROJECT),
	("pieces", OF_PROJECT),
	("piece_refs", OF_PROJECT),
	("follow_ups", OF_PROJECT),
	("approvals", OF_PROJECT),
	("notes", OF_PROJECT),
	("flags", OF_PROJECT),
	("agents", OF_PROJECT),
	("workers", OF_PROJECT),
	("flows", OF_PROJECT),
	("flow_runs", OF_PROJECT),
	("jobs", OF_PROJECT),
	("holds", OF_PROJECT),
	("reviews_kept", OF_PROJECT),
	("step_reports", OF_PROJECT),
	("happened", OF_PROJECT),
	("looks", OF_PROJECT),
	("handoffs", OF_PROJECT),
	("agent_notes", OF_PROJECT),
	("landings", OF_PROJECT),
	("costs", OF_PROJECT),
	("plans", OF_PROJECT),
	("plan_rows", OF_PROJECT),
	("plan_ties", OF_PROJECT),
	("plan_told", OF_PROJECT),
	("plan_changes", OF_PROJECT),
	("plan_releases", OF_PROJECT),
	("plan_mended", OF_PROJECT),
];

/// A size in words, `6.1 MB`.
#[must_use]
pub fn size(bytes: u64) -> String {
	const KB: u64 = 1000;
	let tenths = |unit: u64| {
		let tenths = bytes.saturating_mul(10).div_ceil(unit);
		format!("{}.{}", tenths / 10, tenths % 10)
	};
	match bytes {
		0..KB => format!("{bytes} bytes"),
		KB..1_000_000 => format!("{} KB", bytes.div_ceil(KB)),
		1_000_000..1_000_000_000 => format!("{} MB", tenths(1_000_000)),
		_ => format!("{} GB", tenths(1_000_000_000)),
	}
}

/// What there is to delete, for a person or an agent to read. It deletes
/// nothing.
///
/// # Errors
/// That the record could not be read.
pub fn page(
	read: &Connection,
	home: &Path,
	project: &str,
	now: Moment,
) -> Result<String> {
	let looks = Age::ALL
		.map(|age| look(read, home, project, age, now))
		.into_iter()
		.collect::<Result<Vec<_>>>()?;
	let row = |part: Part, amount: Amount| {
		format!(
			"  {:<36} {:>6}   {}",
			part.title(),
			amount.count,
			size(amount.bytes)
		)
	};
	let mut lines = vec![format!(
		"What foreman keeps of finished work in {}",
		crate::text::line(project)
	)];
	for look in &looks {
		lines.push(String::new());
		lines.push(format!(
			"finished {}: {}",
			look.age.title(),
			crate::text::counted(
				usize::try_from(look.pieces).unwrap_or(0),
				"piece"
			)
		));
		for (part, amount) in Part::ALL.iter().zip(look.parts) {
			if *part != Part::Whole {
				lines.push(row(*part, amount));
			}
		}
	}
	// The same whatever the age.
	if let Some(look) = looks.first() {
		lines.push(String::new());
		lines.push(row(Part::Whole, look.parts[4]));
		if let Some(why) = &look.why_not_whole {
			lines.push(format!("  It cannot go now: {why}."));
		}
	}
	lines.push(String::new());
	lines.push(
		"Nothing is deleted here. Only the person can do that, in foreman \
		 view: h, then D. Open work is never touched, and one line of each \
		 piece stays."
			.to_owned(),
	);
	Ok(lines.join("\n"))
}

/// Rows that name their project.
const OF_PROJECT: &str = "project = ?1";

/// Rows that name a session of the project.
const OF_SESSIONS: &str =
	"session IN (SELECT id FROM sessions WHERE project = ?1)";

/// How many rows of a table fit a condition, and how much text is in them.
fn weigh(
	read: &Connection,
	(table, clause): (&str, &str),
	(project, until, since): (&str, i64, i64),
) -> Result<Amount> {
	let mut asked =
		read.prepare_cached("SELECT name FROM pragma_table_info(?1)")?;
	let columns: Vec<String> = asked
		.query_map([table], |row| {
			let name: String = row.get(0)?;
			Ok(format!("COALESCE(LENGTH(CAST(\"{name}\" AS BLOB)), 0)"))
		})?
		.collect::<rusqlite::Result<_>>()?;
	let sum = columns.join(" + ");
	// Every condition is given all three, whether it asks for them or not.
	Ok(read.query_row(
		&format!(
			"SELECT COUNT(*), COALESCE(SUM({sum}), 0) FROM {table}
			 WHERE ({clause}) AND ?1 IS NOT NULL AND ?2 IS NOT NULL
				AND ?3 IS NOT NULL"
		),
		params![project, until, since],
		|row| {
			let number = |at| {
				Ok::<_, rusqlite::Error>(row.get::<_, i64>(at)?.unsigned_abs())
			};
			Ok(Amount {
				count: number(0)?,
				bytes: number(1)?,
			})
		},
	)?)
}

/// Adds the files of a folder, those of folders in it too.
fn add_all(folder: &Path, files: &mut Vec<PathBuf>) {
	for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
		if entry.file_type().is_ok_and(|it| it.is_dir()) {
			add_all(&entry.path(), files);
		} else {
			files.push(entry.path());
		}
	}
}

/// The logs of some jobs, and what was brought from other computers. Only a file that foreman made for a job is one,
/// whatever the record says.
fn logs_of(
	read: &Connection,
	home: &Path,
	clause: &str,
	(project, until, since): (&str, i64, i64),
) -> Result<Vec<PathBuf>> {
	let folder = home.join(".claude/foreman/logs");
	let mut asked = read.prepare(&format!(
		"SELECT id FROM jobs WHERE ({clause}) AND log IS NOT NULL
			AND ?1 IS NOT NULL AND ?2 IS NOT NULL AND ?3 IS NOT NULL"
	))?;
	let rows = asked.query_map(params![project, until, since], |row| {
		row.get::<_, i64>(0)
	})?;
	let mut files = Vec::new();
	for id in rows {
		let id = id?;
		files.push(folder.join(format!("{id}.log")));
		add_all(&crate::runner::afar::brought_at(home, id), &mut files);
	}
	Ok(files)
}

/// How much files are, those of them that are there.
fn size_of(files: &[PathBuf]) -> Amount {
	let mut sum = Amount::default();
	for file in files {
		if let Ok(known) = fs::symlink_metadata(file) {
			sum.add(Amount {
				count: 1,
				bytes: known.len(),
			});
		}
	}
	sum
}

/// The jobs whose output may go.
fn ended_jobs() -> String {
	format!("{} AND ended_at IS NOT NULL", of_finished("ended_at"))
}

/// Why a project cannot be deleted whole; `None` where it can.
fn why_not_whole(
	read: &Connection,
	home: &Path,
	project: &str,
	now: Moment,
) -> Result<Option<String>> {
	let sessions = session::all(read, home, project, now)?;
	if sessions.iter().any(|one| !one.is_gone(now)) {
		return Ok(Some("a chat is open in it".to_owned()));
	}
	for (table, clause, why) in [
		(
			"pieces",
			"landed_at IS NULL AND dropped_at IS NULL",
			"a piece is open",
		),
		(
			"waves",
			"landed_at IS NULL AND dropped_at IS NULL",
			"a wave is open",
		),
		("plans", "closed_at IS NULL", "a plan is not closed"),
		("jobs", "ended_at IS NULL", "a job runs or waits"),
	] {
		let is_there: bool = read.query_row(
			&format!(
				"SELECT EXISTS (SELECT 1 FROM {table}
				 WHERE project = ?1 AND {clause})"
			),
			[project],
			|row| row.get(0),
		)?;
		if is_there {
			return Ok(Some(why.to_owned()));
		}
	}
	Ok(None)
}

/// The three numbers and names that every condition goes by.
fn limits(project: &str, age: Age, now: Moment) -> (&str, i64, i64) {
	(project, age.until(now), now.0 - DAY)
}

/// What there is to delete of a project.
///
/// # Errors
/// That the record could not be read.
pub fn look(
	read: &Connection,
	home: &Path,
	project: &str,
	age: Age,
	now: Moment,
) -> Result<Look> {
	let by = limits(project, age, now);
	let mut parts = [Amount::default(); 5];
	parts[0] = size_of(&logs_of(read, home, &ended_jobs(), by)?);
	for (part, table, clause) in cuts() {
		let at = Part::ALL.iter().position(|one| *one == part);
		if let Some(sum) = at.and_then(|at| parts.get_mut(at)) {
			sum.add(weigh(read, (table, &clause), by)?);
		}
	}
	let mut whole = size_of(&logs_of(read, home, OF_PROJECT, by)?);
	for (table, clause) in TABLES {
		whole.add(weigh(read, (table, clause), by)?);
	}
	parts[4] = whole;
	Ok(Look {
		age,
		pieces: weigh(
			read,
			("pieces", &format!("{OF_PROJECT} AND number IN ({PIECES})")),
			by,
		)?
		.count,
		parts,
		why_not_whole: why_not_whole(read, home, project, now)?,
	})
}

/// These parts with what goes with them: the output of a job that is deleted
/// would be found by nobody.
#[must_use]
pub fn with_theirs(parts: &[Part]) -> Vec<Part> {
	let is_in = |part: Part| {
		parts.contains(&part)
			|| (part == Part::Output && parts.contains(&Part::Results))
	};
	Part::ALL.into_iter().filter(|part| is_in(*part)).collect()
}

/// Deletes parts of a project's data. Gives how much it was, and whether the
/// record's file could be made smaller.
///
/// # Errors
/// That the whole project was asked for and cannot go, or that something could
/// not be deleted. The record is then as it was.
pub fn clean(
	store: &mut Store,
	home: &Path,
	project: &str,
	(parts, age): (&[Part], Age),
	now: Moment,
) -> Result<(Amount, bool)> {
	let parts = with_theirs(parts);
	let by = limits(project, age, now);
	// What is deleted is written over, and not only forgotten.
	store.read().pragma_update(None, "secure_delete", true)?;
	let write = store.write()?;
	let sum = look(&write, home, project, age, now)?.sum(&parts);
	let run = |script: &str| -> Result<()> {
		write.execute(
			&format!(
				"{script} AND ?1 IS NOT NULL AND ?2 IS NOT NULL
				 AND ?3 IS NOT NULL"
			),
			params![by.0, by.1, by.2],
		)?;
		Ok(())
	};
	let files = if parts.contains(&Part::Whole) {
		if let Some(why) = why_not_whole(&write, home, project, now)? {
			return refused(format!(
				"the project cannot be deleted whole: {why}"
			));
		}
		let files = logs_of(&write, home, OF_PROJECT, by)?;
		for (table, clause) in TABLES {
			// Others are found by it.
			if !matches!(table, "sessions" | "flags") {
				run(&format!("DELETE FROM {table} WHERE ({clause})"))?;
			}
		}
		run(&format!("DELETE FROM flags WHERE {OF_PROJECT}"))?;
		run(&format!("DELETE FROM sessions WHERE {OF_PROJECT}"))?;
		files
	} else {
		let mut files = Vec::new();
		if parts.contains(&Part::Output) {
			let jobs = ended_jobs();
			files = logs_of(&write, home, &jobs, by)?;
			run(&format!("UPDATE jobs SET log = NULL WHERE ({jobs})"))?;
		}
		if parts.contains(&Part::Results) {
			let at = now.0;
			run(&format!(
				"UPDATE agents SET task = '', keep = NULL, transcript = NULL
				 WHERE project = ?1 AND piece IN ({PIECES})"
			))?;
			let waves = waves();
			run(&format!(
				"UPDATE waves SET cleaned_at = {at} WHERE project = ?1
					AND cleaned_at IS NULL AND name IN ({waves})"
			))?;
			run(&format!(
				"UPDATE pieces SET cleaned_at = {at} WHERE project = ?1
					AND cleaned_at IS NULL AND number IN ({PIECES})"
			))?;
		}
		for (part, table, clause) in cuts() {
			if parts.contains(&part) {
				run(&format!("DELETE FROM {table} WHERE ({clause})"))?;
			}
		}
		if parts.contains(&Part::Plans) {
			run("UPDATE plans SET about = '' WHERE project = ?1
				AND closed_at <= ?2")?;
		}
		let what: Vec<&str> = parts.iter().map(|part| part.title()).collect();
		let detail = format!(
			"{}, finished {}: {} in {}",
			what.join(" · ").to_lowercase(),
			age.title(),
			size(sum.bytes),
			crate::text::counted(
				usize::try_from(sum.count).unwrap_or(0),
				"item"
			)
		);
		happened::note(&write, project, (None, None), now, "cleaned", &detail)?;
		files
	};
	// Before the record lets go of them: a program that ends in between leaves
	// the record as it was, and the next cleanup finds them again.
	for file in files {
		match fs::remove_file(&file) {
			Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
				let file = file.display();
				return Err(crate::trouble::Trouble::File(
					format!("{file} could not be deleted"),
					error,
				));
			}
			_ => {}
		}
		// What was brought is in folders, which are empty by now.
		for folder in file.ancestors().skip(1) {
			if folder.ends_with("logs") || fs::remove_dir(folder).is_err() {
				break;
			}
		}
	}
	write.commit()?;
	let is_smaller = store.shrink();
	Ok((sum, is_smaller))
}
