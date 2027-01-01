//! What the runner was asked to run, and what came of it.

use std::{fs, path::Path, time::UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::{
	code::Code,
	kind::Step,
	link::reviews,
	piece::{PieceId, Subject},
	runner,
	text::{Moment, line},
	trouble::{Result, refused},
};

/// What a job is run for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobKind {
	/// To build something.
	Build,
	/// The tests and checks of what a piece touches.
	Quick,
	/// All checks, or a part of them.
	Full,
	/// A run on another system.
	System,
	/// A test that breaks something on purpose.
	Break,
	/// Something that is measured. It counts for no step, and whatever it ends
	/// with is no failure.
	Measure,
	/// A step that the settings add, whose name is the job's part.
	Step,
}

impl JobKind {
	/// Every kind.
	pub const ALL: [Self; 7] = [
		Self::Build,
		Self::Quick,
		Self::Full,
		Self::System,
		Self::Break,
		Self::Measure,
		Self::Step,
	];

	/// Its name, as it is given and stored.
	#[must_use]
	pub const fn name(self) -> &'static str {
		match self {
			Self::Build => "build",
			Self::Quick => "quick",
			Self::Full => "full",
			Self::System => "system",
			Self::Break => "break",
			Self::Measure => "measure",
			Self::Step => "step",
		}
	}

	/// What a person reads for it.
	#[must_use]
	pub const fn title(self) -> &'static str {
		match self {
			Self::Build => "build",
			Self::Quick => "quick checks",
			Self::Full => "full checks",
			Self::System => "other system",
			Self::Break => "breaking",
			Self::Measure => "measurement",
			Self::Step => "own step",
		}
	}

	/// The same of one with this part that runs in this folder: a reviewer's job is for the
	/// piece as well, and is not to be taken for the writer's.
	#[must_use]
	pub fn title_with(self, part: Option<&str>, folder: &str) -> String {
		let own = part.filter(|_| self == Self::Step);
		let title = own.map_or_else(
			|| self.title().to_owned(),
			|own| Step::stored(own).title().into_owned(),
		);
		if reviews::is_in_copy(Path::new(folder)) {
			format!("review's {title}")
		} else {
			title
		}
	}

	/// The kind with this name.
	#[must_use]
	pub fn named(name: &str) -> Option<Self> {
		Self::ALL.into_iter().find(|kind| kind.name() == name)
	}
}

/// Why a job ended otherwise than by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndedBy {
	/// It held more memory than it may.
	Memory,
	/// It ran for longer than it may.
	Time,
	/// All jobs together held too much, and it was furthest over what it
	/// expected.
	Share,
	/// The person stopped it.
	Person,
	/// A session that ordered it, or whose work it is for, took it back.
	Session,
	/// Its runner is gone, as after the computer was restarted.
	CutOff,
	/// It was given up while it waited.
	GivenUp,
	/// The computer had almost no memory left.
	Low,
	/// It printed more than a log may hold.
	Log,
}

impl EndedBy {
	/// Every way.
	const ALL: [Self; 9] = [
		Self::Memory,
		Self::Time,
		Self::Share,
		Self::Person,
		Self::Session,
		Self::CutOff,
		Self::GivenUp,
		Self::Low,
		Self::Log,
	];

	/// The one that is stored so.
	#[must_use]
	pub fn named(name: &str) -> Option<Self> {
		Self::ALL.into_iter().find(|it| it.name() == name)
	}

	/// Its name, as it is stored.
	#[must_use]
	pub const fn name(self) -> &'static str {
		match self {
			Self::Memory => "memory",
			Self::Time => "time",
			Self::Share => "share",
			Self::Person => "person",
			Self::Session => "session",
			Self::CutOff => "cut off",
			Self::GivenUp => "given up",
			Self::Low => "low",
			Self::Log => "log",
		}
	}

	/// What a person or an agent reads for it.
	#[must_use]
	pub const fn words(self) -> &'static str {
		match self {
			Self::Memory => "ended at its memory limit",
			Self::Time => "ended at its time limit",
			Self::Share => {
				"ended, since all jobs together held more memory than there \
				 is to share, and it was furthest over what it expected"
			}
			Self::Person => "stopped by the person",
			Self::Session => "stopped by a Claude session",
			Self::CutOff => {
				"cut off: its runner was ended or stood still, by no limit"
			}
			Self::GivenUp => "given up while it waited",
			Self::Low => "ended, since the computer had almost no memory left",
			Self::Log => "ended, since it printed more than 2 GB",
		}
	}
}

/// Whether the code that a job ran on is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RanOn {
	/// This code.
	Known(Code),
	/// Files changed while it ran, so it counts for no code.
	Changed,
	/// It ran on another computer, which did not say what code it has.
	Unconfirmed,
	/// It ran in no repository.
	None,
}

/// Something the runner was asked to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
	/// Its number.
	pub id: i64,
	/// The project it is for.
	pub project: String,
	/// What it is for.
	pub subject: Option<Subject>,
	/// What it is run for.
	pub kind: JobKind,
	/// Which part of the full checks it is.
	pub part: Option<String>,
	/// What it breaks, and to see what.
	pub why: Option<String>,
	/// Whether it breaks that only in a copy of its folder, as was said of it.
	pub is_in_copy: bool,
	/// The command, as one text.
	pub command: String,
	/// The folder it runs in.
	pub folder: String,
	/// The name it was given with `--on`, for whose system its result counts;
	/// empty without one. Whether it runs there is another question:
	/// [`Self::is_here`].
	pub host: String,
	/// How much memory it expects to hold, in bytes.
	pub expects: u64,
	/// Whether that is only foreman's guess, as the rule of the line takes it:
	/// it waits for less of it to be free. Told of one that waits, as
	/// [`find`] and [`open`] give it, since only there it counts.
	pub is_guess: bool,
	/// How many cores it takes, by its own word or by what it used the last
	/// time; 0 where nobody knows.
	pub cores: u64,
	/// Whether it wants the computer to itself.
	pub is_alone: bool,
	/// The most it may hold, where it is held to that.
	pub most_bytes: Option<u64>,
	/// The longest it may run.
	pub most_seconds: u64,
	/// When it was asked for, which is its place in line.
	pub asked_at: Moment,
	/// When its runner last said that it waits.
	pub waits_seen_at: Option<Moment>,
	/// When it began to run.
	pub began_at: Option<Moment>,
	/// When it ended.
	pub ended_at: Option<Moment>,
	/// The runner's process: its number and when it started.
	pub runner: Option<String>,
	/// The process of whoever ordered it and watches it, and with which it ends;
	/// `None` where it goes on by itself.
	pub watcher: Option<String>,
	/// By what its processes are found, should the runner be gone. Only what runs
	/// here has any: until it begins it is empty for one under a name that is no
	/// other computer's, and `None` for every other.
	pub process: Option<String>,
	/// How much memory it holds now.
	pub held: u64,
	/// The most it held.
	pub peak: u64,
	/// How long it ran while the computer was awake, in milliseconds.
	pub ran_ms: u64,
	/// How long its processes had a core, all together, in milliseconds.
	pub cpu_ms: u64,
	/// What it waits for, or waited for to the end of its patience, because
	/// something that is not foreman's uses it: `memory`, `cores`. `memory to
	/// come free` where a job would be ended for want of it.
	pub busy: Option<String>,
	/// How many commands it has, one after another.
	pub steps: u64,
	/// How many of them are over.
	pub steps_done: u64,
	/// When the person or a session asked to stop it, or its own runner claimed
	/// that it is the one to end for want of memory.
	pub stop_asked_at: Option<Moment>,
	/// What it ended with.
	pub exit: Option<i32>,
	/// Why it ended, where not by itself.
	pub ended_by: Option<EndedBy>,
	/// The code it ran on.
	pub code: RanOn,
	/// Which of its commands failed, where it had several.
	pub failed: Vec<String>,
	/// The file with what it printed.
	pub log: Option<String>,
}

impl Job {
	/// Whether its command runs on this computer, or will once it is its turn,
	/// whatever name it was given: then it takes of what there is here.
	#[must_use]
	pub const fn is_here(&self) -> bool {
		self.host.is_empty() || self.process.is_some()
	}

	/// Whether it ended by itself, and well.
	#[must_use]
	pub fn has_passed(&self) -> bool {
		self.ended_at.is_some()
			&& self.exit == Some(0)
			&& self.ended_by.is_none()
	}

	/// When it last printed something, by the age of its log; `None` for one that
	/// does not run.
	#[must_use]
	pub fn printed_at(&self) -> Option<Moment> {
		if self.began_at.is_none() || self.ended_at.is_some() {
			return None;
		}
		let written = fs::metadata(self.log.as_ref()?).ok()?.modified().ok()?;
		let since = written.duration_since(UNIX_EPOCH).ok()?;
		i64::try_from(since.as_millis()).ok().map(Moment)
	}

	/// How far one of several commands is, `, 38 of 62`; empty for a single one.
	#[must_use]
	pub fn progress(&self) -> String {
		if self.steps > 1 {
			format!(", {} of {}", self.steps_done, self.steps)
		} else {
			String::new()
		}
	}

	/// Whether its command could not be started at all, by what a shell ends with
	/// then: nothing was checked.
	#[must_use]
	pub fn has_not_started(&self) -> bool {
		matches!(self.exit, Some(126 | 127))
			&& self.ended_by.is_none()
			&& self.steps <= 1
			// A shell alone may take seconds to start on a busy computer.
			&& self.ran_ms < 10_000
	}

	/// What held the most memory as it was ended at a limit of that, with the
	/// words for the limit: foreman writes it last into the log, and anything
	/// that stands before something else is a program's own. `None` for any
	/// other end, for a log that is gone, and for one of a foreman that did not
	/// write it yet.
	fn most_held(&self, by: EndedBy) -> Option<String> {
		if !matches!(by, EndedBy::Memory | EndedBy::Share) {
			return None;
		}
		let end = runner::last_lines(Path::new(self.log.as_ref()?));
		let told = end.lines().last()?.strip_prefix("foreman: ")?;
		let rest = told.strip_prefix(by.words())?;
		rest.starts_with(": ").then(|| line(told))
	}

	/// How it ended, in words: at a limit of memory with what held the most of
	/// it, where the log tells. One that breaks something is meant to have a
	/// check fail, so an exit code says the opposite there.
	#[must_use]
	pub fn how(&self) -> String {
		if let Some(by) = self.ended_by {
			return self.most_held(by).unwrap_or_else(|| by.words().to_owned());
		}
		let exit = self.exit.unwrap_or(-1);
		if self.has_not_started() {
			return format!("the command could not be started (exit {exit})");
		}
		match (self.kind, exit) {
			(JobKind::Break, 0) => "nothing failed (exit 0)".into(),
			(JobKind::Break, _) => {
				format!(
					"something failed: see whether by what was broken \
					 (exit {exit})"
				)
			}
			(JobKind::Measure, 0) => "done".into(),
			(JobKind::Measure, _) => format!("done (exit {exit})"),
			(JobKind::Build, 0) if self.ran_ms < 1000 => {
				"passed at once, perhaps with nothing to build".into()
			}
			(_, 0) => "passed".into(),
			_ => format!("exit {exit}"),
		}
	}

	/// What it was run for, without its part: an own step by its name.
	#[must_use]
	pub fn what(&self) -> String {
		self.kind.title_with(self.part.as_deref(), &self.folder)
	}

	/// How it is called in a line: `full checks (docs), 1226-4`.
	#[must_use]
	pub fn title(&self) -> String {
		let part = self.part.as_ref().filter(|_| self.kind != JobKind::Step);
		let part = part.map(|part| format!(" ({part})"));
		let part = part.or_else(|| {
			self.is_in_copy
				.then(|| " (in a copy, by its session's word)".to_owned())
		});
		let subject = self.subject.as_ref().map(|it| format!(", {it}"));
		format!(
			"{}{}{}",
			self.what(),
			part.unwrap_or_default(),
			subject.unwrap_or_default()
		)
	}
}

/// What [`Job::is_here`] says, asked of the record.
pub(crate) const IS_HERE: &str = "(host = '' OR process IS NOT NULL)";

/// Why a job ended, where whoever writes its end down does not know, asked of
/// its row with the reason that it would give as the third parameter. What
/// stands there goes first, and then that a stop was asked for without a reason,
/// as a view that was opened before an update does for the person.
pub(crate) const KEPT_REASON: &str = "COALESCE(ended_by,
	CASE WHEN stop_asked_at IS NOT NULL THEN 'person' ELSE ?3 END)";

/// The columns that [`job_of`] reads.
pub(crate) const JOB: &str =
	"id, project, piece, wave, kind, part, why, command,
	folder, host, expects, is_alone, most_bytes, most_seconds, asked_at,
	waits_seen_at, began_at, ended_at, runner, process, held, peak, ran_ms,
	stop_asked_at, exit, ended_by, tree, commit_id, untracked, code, failed, log,
	cores, cpu_ms, steps, steps_done, is_in_copy, watcher, busy";

/// A count that the record holds as a signed number.
fn count(row: &Row<'_>, at: usize) -> rusqlite::Result<u64> {
	Ok(u64::try_from(row.get::<_, i64>(at)?).unwrap_or(0))
}

/// A job from a row of [`JOB`].
pub(crate) fn job_of(row: &Row<'_>) -> rusqlite::Result<Job> {
	let moment = |at| {
		Ok::<_, rusqlite::Error>(row.get::<_, Option<i64>>(at)?.map(Moment))
	};
	let piece: Option<u32> = row.get(2)?;
	let wave: Option<String> = row.get(3)?;
	let kind: String = row.get(4)?;
	let ended_by: Option<String> = row.get(25)?;
	let tree: Option<String> = row.get(26)?;
	let untracked: Option<String> = row.get(28)?;
	let code: Option<String> = row.get(29)?;
	let failed: Option<String> = row.get(30)?;
	let code = match (code.as_deref(), tree) {
		(Some("changed"), _) => RanOn::Changed,
		(Some("unconfirmed"), _) => RanOn::Unconfirmed,
		(_, Some(tree)) => RanOn::Known(Code {
			tree,
			commit: row.get(27)?,
			untracked: untracked
				.and_then(|text| serde_json::from_str(&text).ok())
				.unwrap_or_default(),
		}),
		_ => RanOn::None,
	};
	Ok(Job {
		id: row.get(0)?,
		project: row.get(1)?,
		subject: piece
			.map(|id| Subject::Piece(PieceId(id)))
			.or_else(|| wave.map(Subject::Wave)),
		kind: JobKind::named(&kind).unwrap_or(JobKind::Build),
		part: row.get(5)?,
		why: row.get(6)?,
		command: row.get(7)?,
		folder: row.get(8)?,
		host: row.get(9)?,
		expects: count(row, 10)?,
		is_guess: false,
		is_alone: row.get(11)?,
		most_bytes: row
			.get::<_, Option<i64>>(12)?
			.and_then(|it| u64::try_from(it).ok()),
		most_seconds: count(row, 13)?,
		asked_at: Moment(row.get(14)?),
		waits_seen_at: moment(15)?,
		began_at: moment(16)?,
		ended_at: moment(17)?,
		runner: row.get(18)?,
		process: row.get(19)?,
		held: count(row, 20)?,
		peak: count(row, 21)?,
		ran_ms: count(row, 22)?,
		stop_asked_at: moment(23)?,
		exit: row.get(24)?,
		ended_by: ended_by.and_then(|name| EndedBy::named(&name)),
		code,
		failed: failed
			.and_then(|text| serde_json::from_str(&text).ok())
			.unwrap_or_default(),
		log: row.get(31)?,
		cores: count(row, 32)?,
		cpu_ms: count(row, 33)?,
		steps: count(row, 34)?,
		steps_done: count(row, 35)?,
		is_in_copy: row.get(36)?,
		watcher: row.get(37)?,
		busy: row.get(38)?,
	})
}

/// One job.
///
/// # Errors
/// That there is none of this number.
pub fn find(read: &Connection, id: i64) -> Result<Job> {
	let found = read
		.query_row(
			&format!("SELECT {JOB} FROM jobs WHERE id = ?1"),
			[id],
			job_of,
		)
		.optional()?;
	let Some(mut job) = found else {
		return refused(format!("there is no job {id}"));
	};
	job.is_guess = crate::line::is_guess(read, &job)?;
	Ok(job)
}

/// The jobs that run or wait, of every project, in the order they came.
///
/// # Errors
/// That they could not be read.
pub fn open(read: &Connection) -> Result<Vec<Job>> {
	let mut asked = read.prepare_cached(&format!(
		"SELECT {JOB} FROM jobs WHERE ended_at IS NULL ORDER BY asked_at, id"
	))?;
	let rows = asked.query_map([], job_of)?;
	let mut jobs: Vec<Job> = rows.collect::<rusqlite::Result<_>>()?;
	for job in &mut jobs {
		job.is_guess = crate::line::is_guess(read, job)?;
	}
	Ok(jobs)
}

/// The jobs of a piece or a wave that ran, the newest first.
///
/// # Errors
/// That they could not be read.
pub fn ended(
	read: &Connection,
	project: &str,
	subject: &Subject,
) -> Result<Vec<Job>> {
	let (piece, wave) = subject.parts();
	let mut asked = read.prepare_cached(&format!(
		"SELECT {JOB} FROM jobs WHERE project = ?1 AND ended_at IS NOT NULL
			AND began_at IS NOT NULL
			AND (piece = ?2 OR (?2 IS NULL AND wave = ?3))
		 ORDER BY ended_at DESC, id DESC"
	))?;
	let rows = asked
		.query_map(params![project, piece.map(|it| it.0), wave], job_of)?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}
