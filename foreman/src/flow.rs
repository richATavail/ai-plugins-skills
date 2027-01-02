//! Pieces that go through the steps of their kind by themselves.
//!
//! The person says in their own settings which steps a kind of work goes
//! through and what does each. A session that coordinates starts a piece with
//! its task, and from then on foreman starts one step after another, reads how
//! each ended, and has what one finds mended once. The session hears of it when
//! a step fails a second time, when a result is not known, and when all are
//! done. foreman merges nothing.
//!
//! Something has to look for the next step to begin: a chat that coordinates,
//! or foreman's view.

use std::{
	collections::BTreeMap,
	mem,
	path::{Path, PathBuf},
	time::Instant,
};

use rusqlite::{Connection, OptionalExtension, params};

use crate::{
	agent, code, costs, git, happened,
	job::{self, EndedBy, Job, JobKind},
	kind::{Doer, Doing, DoneBy, Step},
	link::{
		Link,
		reviews::{self, Review},
	},
	outcome::{self, StepReport},
	piece::{self, Piece, PieceId},
	runner::{self, Order},
	settings::Settings,
	store::Store,
	text::{Moment, clip, counted, lasting, line},
	trouble::{Result, Trouble, refused},
	worker::{
		self,
		own::{self, Ended, Wanted},
	},
};

/// For how long whoever starts a step has it to themselves. After that they are
/// taken to be gone, and another looks what came of it.
const BUSY_MS: i64 = 2 * 60 * 1000;

/// For how long an agent of the chat that gives no sign still counts as at work.
const QUIET_MS: i64 = 30 * 60 * 1000;

/// The most that the first task of a piece may have, in bytes, and with it the
/// last one given where that is longer than [`LATER`]: a worker gets both, and
/// what steps found besides.
const LONGEST: usize = 12_000;

/// What each later task may have in any case, however long the first one is, so
/// that a piece can go on any number of times.
const LATER: usize = 4000;

/// How much is handed on of what a step found.
const FOUND: usize = 6000;

/// What stands between the name of a step that mends and what it is to mend,
/// behind [`found_by`].
const TO_MEND: &str = " to mend:\n";

/// What stands before each later task of a piece: the record has all of them in
/// one text, the first one first. [`unparted`] keeps it out of what is given.
const ADDED: &str = "\n\nAdded later: ";

/// How many steps are named whose findings a task has no room for.
const NAMED: usize = 5;

/// The longest command that a task names to be run again, in bytes: several may
/// have to fit where there was no room for what they printed.
const TO_RUN: usize = 300;

/// What stands on a run that ended only since its piece landed.
const LANDED: &str = "the piece landed";

/// What stands on one that somebody stopped.
const STOPPED: &str = "it was stopped";

/// What stands on one that is done anew, since its worker came to a limit.
const AT_LIMIT: &str = "a limit cut it off";

/// That a run read how its worker ended, as a condition on both: what its piece
/// says at the end then stands for that worker too. It does not where the worker
/// was told more since, or where the piece began anew or went on past the step
/// before anybody heard.
const HAS_READ: &str = "(flow_runs.worker = workers.id
	AND (flow_runs.counts OR flow_runs.found = 'a limit cut it off')
	AND flow_runs.ended_at >= workers.ended_at)";

/// That the steps of a piece will still say something, as a condition on
/// `flows` and `pieces`. Those of a finished one say nothing any more.
const WILL_SPEAK: &str = "(pieces.landed_at IS NULL
	AND pieces.dropped_at IS NULL
	AND (flows.state = 'goes' OR flows.told_at IS NULL))";

/// The runs of a session's pieces by a job that did not pass, of which nobody
/// heard and the steps will say nothing any more: also those whose job is not
/// over yet, or that the person stopped, for as long as nobody heard that. `?1`
/// is the session. One that the session stopped is no news to it.
///
/// Only the last try of a step is told of: one before it is old news, also where
/// the later one passed and no step read that, or still runs. A try whose job did
/// not come to its own end says nothing of the code, and is no later one.
const UNTOLD: &str = "FROM flow_runs
		JOIN jobs ON jobs.id = flow_runs.job
		JOIN flows USING (project, piece)
		JOIN pieces ON pieces.project = flows.project
			AND pieces.number = flows.piece
	WHERE pieces.session = ?1 AND flow_runs.told_at IS NULL
		AND flow_runs.result IS NOT 'passed'
		AND NOT (jobs.exit IS 0 AND jobs.ended_by IS NULL)
		AND jobs.ended_by IS NOT 'session'
		AND (jobs.ended_by IS NOT 'person' OR jobs.stop_told_at IS NULL)
		AND NOT EXISTS (SELECT 1 FROM flow_runs AS later
			LEFT JOIN jobs AS its ON its.id = later.job
			WHERE later.project = flow_runs.project
				AND later.piece = flow_runs.piece AND later.id > flow_runs.id
				AND ((later.mends IS NULL AND later.step
						= COALESCE(flow_runs.mends, flow_runs.step))
					OR (later.step = flow_runs.step
						AND later.mends IS flow_runs.mends))
				AND (later.ended_at IS NULL OR later.result IS 'passed'
					OR (its.id IS NOT NULL AND its.ended_by IS NULL)))";

/// That the steps will say how a run ended that a job did: it is open, or counts
/// still, as it does not where it is done again or passed over.
fn is_said() -> String {
	format!(
		"((flow_runs.counts OR flow_runs.ended_at IS NULL) AND {WILL_SPEAK})"
	)
}

/// What is left on a run whose worker or job somebody stopped.
fn stopped_words(what: &str, step: &str, by: &str) -> String {
	format!("the {what} of {step} was stopped{by}")
}

/// Whether what is left on a run of a step says only that it was stopped. That is
/// no finding, whoever stopped it.
fn is_only_stopped(step: &str, found: &str) -> bool {
	let begins = |what| found.starts_with(&stopped_words(what, step, ""));
	found == STOPPED
		|| !found.contains('\n') && (begins("worker") || begins("job"))
}

/// What stands before what a step found that the piece has no more, up to the
/// name of the step that mends it. [`parts`] finds it in a task by that.
fn found_by(step: &str) -> String {
	format!("\n\nFound by the step {step}, which it has no more, and for ")
}

/// A part of a task.
enum Part<'a> {
	/// Words of whoever coordinates.
	Own(&'a str),
	/// What foreman put there of a run, with what stands before it.
	Found(&'a Run, &'a str),
}

/// Takes a task apart: the words of whoever coordinates, and what [`go_on`] put
/// there of these runs. That is told by the very words that the run left, and by
/// what may follow them, so that nothing else is taken for it.
fn parts<'a>(task: &'a str, runs: &'a [Run]) -> Vec<Part<'a>> {
	let length = |run: &Run, text: &str| {
		let found = run.found.as_deref().filter(|it| !it.is_empty())?;
		let after = text.strip_prefix(&found_by(&run.step))?;
		let (mender, after) = after.split_once(TO_MEND)?;
		let rest = after.strip_prefix(found)?;
		let is_whole = rest.is_empty()
			|| rest.starts_with(ADDED)
			|| runs.iter().any(|it| rest.starts_with(&found_by(&it.step)));
		(is_whole && !mender.contains('\n')).then(|| text.len() - rest.len())
	};
	let (mut all, mut own, mut at) = (Vec::new(), 0, 0);
	while let Some(next) = task[at..].find("\n\n") {
		at += next;
		// One may begin as another does: the longest is what stands there. Of two
		// that are the same it is the newer.
		let its = runs
			.iter()
			.filter_map(|run| Some((length(run, &task[at..])?, run)))
			.max_by_key(|(length, _)| *length);
		let Some((length, run)) = its else {
			at += 1;
			continue;
		};
		if own < at {
			all.push(Part::Own(&task[own..at]));
		}
		all.push(Part::Found(run, &task[at..at + length]));
		at += length;
		own = at;
	}
	if own < task.len() {
		all.push(Part::Own(&task[own..]));
	}
	all
}

/// What a piece was given to do, one task after another, and what [`go_on`] put
/// between them.
struct Given<'a> {
	/// The tasks, each whole. There is always a first.
	tasks: Vec<String>,
	/// What steps found that the piece has no more, the oldest first.
	found: Vec<Found<'a>>,
}

/// What a step found, as it stands among the tasks.
struct Found<'a> {
	/// The run that found it.
	run: &'a Run,
	/// It, with what stands before it.
	text: &'a str,
	/// How many tasks had been given by then.
	after: usize,
}

impl Found<'_> {
	/// Whether the step that was to mend it did so since.
	fn is_mended(&self, runs: &[Run]) -> bool {
		let mender = self
			.text
			.strip_prefix(&found_by(&self.run.step))
			.and_then(|it| it.split_once(TO_MEND))
			.map(|(mender, _)| mender);
		runs.iter().any(|it| {
			it.id > self.run.id
				&& Some(&*it.step) == mender
				&& it.outcome == Some(Outcome::Passed)
		})
	}
}

/// Parts the text that the record has of a piece's tasks. What a step found may
/// have the words in it that stand between two: there is no border in it.
fn given<'a>(task: &'a str, runs: &'a [Run]) -> Given<'a> {
	let mut all = Given {
		tasks: vec![String::new()],
		found: Vec::new(),
	};
	for part in parts(task, runs) {
		match part {
			Part::Own(text) => {
				let mut its = text.split(ADDED);
				// What stands before the first border goes on with the task before.
				let (before, rest) = (its.next(), its.map(str::to_owned));
				if let Some(last) = all.tasks.last_mut() {
					*last += before.unwrap_or_default();
				}
				all.tasks.extend(rest);
			}
			Part::Found(run, text) => all.found.push(Found {
				run,
				text,
				after: all.tasks.len(),
			}),
		}
	}
	all
}

/// A text as it goes among a piece's tasks: one that has the very words in it
/// that stand between two loses an empty line there, and no word.
fn unparted(text: &str) -> String {
	let mut text = text.trim().to_owned();
	while text.contains(ADDED) {
		text = text.replace(ADDED, &ADDED[1..]);
	}
	text
}

/// All that a piece was given to do, the first task first; empty where it never
/// went through steps by itself.
///
/// # Errors
/// That it could not be read.
pub fn tasks(
	read: &Connection,
	project: &str,
	id: PieceId,
) -> Result<Vec<String>> {
	let Some(flow) = of(read, project, id)? else {
		return Ok(Vec::new());
	};
	Ok(given(&flow.task, &runs(read, project, id, false)?).tasks)
}

/// How the steps of a piece stand as a whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
	/// It goes on by itself.
	Goes,
	/// It does not, until somebody has it go on.
	Stopped,
	/// All steps are done.
	Done,
}

impl State {
	/// The word for it in the record.
	const fn word(self) -> &'static str {
		match self {
			Self::Goes => "goes",
			Self::Stopped => "stopped",
			Self::Done => "done",
		}
	}

	/// Reads that.
	fn stored(word: &str) -> Self {
		match word {
			"goes" => Self::Goes,
			"done" => Self::Done,
			_ => Self::Stopped,
		}
	}
}

/// How one run of a step ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
	/// It passed.
	Passed,
	/// It found something, or could not do what it was for.
	Failed,
	/// Nothing says how it ended. That never counts as passed.
	Unknown,
	/// Whoever coordinates had the piece go on past it.
	Left,
}

impl Outcome {
	/// The word for it in the record, which a person reads too.
	#[must_use]
	pub const fn word(self) -> &'static str {
		match self {
			Self::Passed => "passed",
			Self::Failed => "failed",
			Self::Unknown => "unknown",
			Self::Left => "left out",
		}
	}

	/// Reads that.
	fn stored(word: &str) -> Self {
		match word {
			"passed" => Self::Passed,
			"failed" => Self::Failed,
			"left out" => Self::Left,
			_ => Self::Unknown,
		}
	}

	/// Whether the next step may follow.
	const fn is_done(self) -> bool {
		matches!(self, Self::Passed | Self::Left)
	}
}

/// What a review that was made left for whoever coordinates to judge. That is no
/// failure of its step, though the next one does not follow yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
	/// How many findings nobody dealt with.
	findings: usize,
	/// What its reviewer concluded, and the other one's of a pair.
	concluded: String,
}

impl Verdict {
	/// What there is to judge: `3 findings to judge`.
	fn words(&self) -> String {
		if self.findings == 0 {
			"nothing open and no yes".into()
		} else {
			format!("{} to judge", counted(self.findings, "finding"))
		}
	}

	/// One from its columns in the record, where a run has them.
	fn stored(
		findings: Option<i64>,
		concluded: Option<String>,
	) -> Option<Self> {
		Some(Self {
			findings: usize::try_from(findings?).ok()?,
			concluded: concluded.unwrap_or_default(),
		})
	}
}

/// How a run ended, in words: what a review left to judge, or else its result.
fn how(outcome: Outcome, verdict: Option<&Verdict>) -> String {
	verdict
		.filter(|_| outcome == Outcome::Failed)
		.map_or_else(|| outcome.word().to_owned(), Verdict::words)
}

/// One run of a step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
	/// Its number.
	id: i64,
	/// The step that did it.
	pub step: String,
	/// The step whose findings it mended, where that is what it was for.
	pub mends: Option<String>,
	/// The worker that did it.
	pub worker: Option<i64>,
	/// The job that did it.
	pub job: Option<i64>,
	/// When it began.
	pub began_at: Moment,
	/// How it ended; `None` while it goes on.
	pub outcome: Option<Outcome>,
	/// What it left to judge, where it is a review that was made and did not
	/// pass. Its outcome is [`Outcome::Failed`] then.
	pub verdict: Option<Verdict>,
	/// What it said or found.
	pub found: Option<String>,
	/// The code that it began with; `None` where nobody knows.
	began_tree: Option<String>,
	/// Whether the code is another now, so that its result says nothing of it.
	/// Only [`Flow::compare`] finds that out.
	is_old: bool,
}

/// What a piece goes through by itself, as far as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flow {
	/// The piece.
	pub piece: PieceId,
	/// The names of its steps, in their order.
	pub steps: Vec<String>,
	/// What the piece was given to do, which [`given`] parts.
	task: String,
	/// How much of that foreman put there itself. Only an older foreman goes by
	/// it, which may have the same record in hand.
	found_bytes: usize,
	/// How foreman's own type of worker is told to work.
	prompt: String,
	/// How it stands.
	pub state: State,
	/// Why it does not go on, or waits.
	pub why: Option<String>,
	/// The step that only mends with which whoever coordinates had it go on, and
	/// the step for which that is; until it was done.
	begins: Option<(String, String)>,
	/// Those runs that count, the oldest first.
	pub runs: Vec<Run>,
}

/// What is to be done next.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Next {
	/// Nothing: a run goes on.
	Wait,
	/// This step begins, to mend what that other one found where one is named.
	Begin(String, Option<String>),
	/// Whoever coordinates has to look, for this reason.
	Stop(String),
	/// All is done.
	Done,
}

/// How a step stands, for a line on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
	/// Not begun.
	Open,
	/// At work, or being mended.
	Runs,
	/// A review that was made and left something to judge.
	ToJudge,
	/// It is over, and so.
	Over(Outcome),
}

impl Mark {
	/// Its sign.
	#[must_use]
	pub const fn sign(self) -> &'static str {
		match self {
			Self::Open => "·",
			Self::Runs => "▶",
			Self::ToJudge => "!",
			Self::Over(Outcome::Passed) => "✓",
			Self::Over(Outcome::Failed) => "✗",
			Self::Over(Outcome::Unknown) => "?",
			Self::Over(Outcome::Left) => "–",
		}
	}
}

impl Flow {
	/// The run that goes on.
	#[must_use]
	pub fn running(&self) -> Option<&Run> {
		self.runs.iter().rev().find(|it| it.outcome.is_none())
	}

	/// Whether it has its piece in hand with a step at work, whose end says what
	/// whoever coordinates has to know.
	#[must_use]
	pub fn is_at_work(&self) -> bool {
		self.state == State::Goes && self.running().is_some()
	}

	/// The runs of a step for its own sake, the oldest first.
	fn of<'a>(
		&'a self,
		step: &'a str,
	) -> impl DoubleEndedIterator<Item = &'a Run> {
		let runs = self.runs.iter();
		runs.filter(move |it| it.step == step && it.mends.is_none())
	}

	/// What the last review of a step left to judge, where that is how it ended.
	fn verdict<'a>(&'a self, step: &'a str) -> Option<&'a Verdict> {
		let last = self.of(step).next_back()?;
		let is_it = last.outcome == Some(Outcome::Failed);
		last.verdict.as_ref().filter(|_| is_it)
	}

	/// The review at which a piece stopped since somebody has to judge what it
	/// left.
	fn to_judge(&self) -> Option<&Verdict> {
		let step = &self.steps[self.at() - 1];
		let is_it =
			self.state == State::Stopped && self.mend_of(step).is_none();
		self.verdict(step).filter(|_| is_it)
	}

	/// How a step ended the last time that it was done for its own sake.
	fn came_to(&self, step: &str) -> Option<Outcome> {
		self.of(step).next_back().and_then(|it| it.outcome)
	}

	/// Whether a step passed on code that is another now.
	fn is_outdated(&self, step: &str) -> bool {
		let last = self.of(step).next_back();
		last.is_some_and(|it| it.is_old && it.outcome == Some(Outcome::Passed))
	}

	/// Whether a step makes the code, and does not judge it: one that mends, or
	/// the first where an agent does it and nobody is named to mend what it
	/// finds. None of these is done again since the code changed. This goes by
	/// the settings alone: what a step changed does not tell what it was for.
	fn makes_it(&self, step: &str, settings: &Settings) -> bool {
		let is_first = self.steps.first().is_some_and(|it| it == step);
		let is_builder = settings.doings.get(step).is_some_and(|it| {
			matches!(it.doer, Doer::Agent(_)) && it.if_failed.is_none()
		});
		let mut all =
			self.steps.iter().filter_map(|it| settings.doings.get(it));
		all.any(|it| it.if_failed.as_deref() == Some(step))
			|| is_first && is_builder && !is_review(step)
	}

	/// Finds out which results are of other code than there is now, whoever
	/// changed it. A result of which nobody knows what code it saw is of another.
	/// Where git does not say what there is now, a later mend tells.
	fn compare(&mut self, settings: &Settings, now: Option<&str>) {
		let is_old = |it: &Run| {
			if now.is_some() {
				return is_other(settings, it.began_tree.as_deref(), now);
			}
			let mut later = self.runs.iter().filter(|run| run.id > it.id);
			later.any(|run| run.mends.is_some())
		};
		let old: Vec<i64> = self
			.steps
			.iter()
			.filter(|step| !self.makes_it(step, settings))
			.filter_map(|step| self.of(step).next_back())
			.filter(|it| it.outcome == Some(Outcome::Passed) && is_old(it))
			.map(|it| it.id)
			.collect();
		self.set_old(&old);
	}

	/// Marks the runs whose results are of other code.
	fn set_old(&mut self, old: &[i64]) {
		for run in &mut self.runs {
			run.is_old = old.contains(&run.id);
		}
	}

	/// Why an outdated step is not to be done once more: it was, for each mend
	/// and for each step, which may all change something once.
	fn goes_round(&self, step: &str) -> Option<String> {
		let mends = self.runs.iter().filter(|it| it.mends.is_some());
		let most = 1 + mends.count() + self.steps.len();
		let times = self.of(step).count();
		(times >= most).then(|| {
			format!(
				"{step} was done {times} times, and the code changed after \
				 each: see which step changes it"
			)
		})
	}

	/// The step to go on with where nobody names one: the first that is not done
	/// on the code as it is. `None` where all are, by findings that were settled
	/// since it stopped: then there is nothing to do once more.
	fn first_open(&self, settled: &[i64]) -> Option<&str> {
		let mut steps = self.steps.iter();
		let first = steps.find(|it| !is_settled(self, it));
		if first.is_none() && !settled.is_empty() {
			return None;
		}
		Some(first.unwrap_or(&self.steps[self.at() - 1]))
	}

	/// Takes these reviews as passed: all that they found is settled.
	fn set_settled(&mut self, settled: &[i64]) {
		for run in &mut self.runs {
			if settled.contains(&run.id) {
				run.outcome = Some(Outcome::Passed);
			}
		}
	}

	/// The run that mended what a step found the last time.
	fn mend_of(&self, step: &str) -> Option<&Run> {
		let last = self.of(step).next_back()?;
		self.runs
			.iter()
			.rev()
			.find(|it| it.id > last.id && it.mends.as_deref() == Some(step))
	}

	/// How often a step failed.
	fn failures(&self, step: &str) -> usize {
		let is_failed = |it: &&Run| it.outcome == Some(Outcome::Failed);
		self.of(step).filter(is_failed).count()
	}

	/// The step whose turn it is, and whether it can begin: else it ended in a
	/// way that has to be seen to first. `None` once all are done.
	fn due(&self) -> Option<(usize, bool)> {
		let is_open =
			|step: &String| !self.came_to(step).is_some_and(Outcome::is_done);
		let open = self.steps.iter().position(is_open);
		let can_begin = open.is_none_or(|at| {
			let step = &self.steps[at];
			let is_mended = || {
				let mend = self.mend_of(step).and_then(|it| it.outcome);
				// Of one that is not known to have failed only who coordinates
				// has anything mended.
				let is_open = matches!(
					self.came_to(step),
					Some(Outcome::Failed | Outcome::Unknown)
				);
				is_open
					&& self.failures(step) <= 1
					&& mend == Some(Outcome::Passed)
			};
			self.of(step).next().is_none() || is_mended()
		});
		if can_begin {
			let before = &self.steps[..open.unwrap_or(self.steps.len())];
			let outdated = before.iter().position(|it| self.is_outdated(it));
			if let Some(at) = outdated {
				return Some((at, true));
			}
		}
		open.map(|at| (at, can_begin))
	}

	/// What comes next, by what the runs so far came to.
	fn next(&self, doings: &BTreeMap<String, Doing>) -> Next {
		if self.running().is_some() {
			return Next::Wait;
		}
		if let Some((mends, of)) = &self.begins {
			return Next::Begin(mends.clone(), Some(of.clone()));
		}
		// Also where the step that it was for had found nothing.
		if let Some(last) = self.runs.last()
			&& let Some(of) = &last.mends
			&& last.outcome != Some(Outcome::Passed)
		{
			return Next::Stop(self.not_mended(&last.step, of));
		}
		let Some((at, can_begin)) = self.due() else {
			return Next::Done;
		};
		let step = &self.steps[at];
		if can_begin {
			if self.is_outdated(step)
				&& let Some(why) = self.goes_round(step)
			{
				return Next::Stop(why);
			}
			return Next::Begin(step.clone(), None);
		}
		if self.came_to(step) != Some(Outcome::Failed) {
			return Next::Stop(format!(
				"how {step} ended is not known, and that never counts as passed"
			));
		}
		let verdict = self.verdict(step).map(|it| {
			let again = if self.failures(step) > 1 {
				" again"
			} else {
				""
			};
			format!(
				// The board has room for the first words only.
				"{}, {step} is done{again}: {}",
				it.words(),
				line(&it.concluded)
			)
		});
		if self.failures(step) > 1 {
			return Next::Stop(
				verdict.unwrap_or_else(|| format!("{step} failed twice")),
			);
		}
		if let Some(mend) = self.mend_of(step) {
			return Next::Stop(self.not_mended(&mend.step, step));
		}
		let mends = doings.get(step).and_then(|it| it.if_failed.clone());
		mends.map_or_else(
			|| {
				Next::Stop(verdict.unwrap_or_else(|| {
					format!(
						"{step} failed, and the settings name no step that \
						 mends it"
					)
				}))
			},
			|mends| Next::Begin(mends, Some(step.clone())),
		)
	}

	/// What a step is to mend for another, in words. That one may not have been
	/// done: what was found is then of a step that the piece has no more.
	fn to_mend(&self, of: &str) -> String {
		if self.of(of).next().is_some() {
			format!("what {of} found")
		} else {
			format!("what was found before {of}")
		}
	}

	/// That a step did not mend what it was to mend for another.
	fn not_mended(&self, step: &str, of: &str) -> String {
		format!("{step} did not mend {}", self.to_mend(of))
	}

	/// The step that it is at, as a number from one on.
	#[must_use]
	pub fn at(&self) -> usize {
		let runs = self.running().and_then(|run| {
			let step = run.mends.as_ref().unwrap_or(&run.step);
			self.steps.iter().position(|it| it == step)
		});
		let at = runs.or_else(|| self.due().map(|(at, _)| at));
		at.map_or(self.steps.len(), |at| at + 1)
	}

	/// How each step stands, in their order.
	pub fn marks(&self) -> impl Iterator<Item = (&str, Mark)> {
		let running = self.running();
		self.steps.iter().map(move |step| {
			let is_it = running.is_some_and(|it| {
				it.mends.as_ref().unwrap_or(&it.step) == step
			});
			let last = self.of(step).next_back();
			let mark = match last {
				_ if is_it => Mark::Runs,
				_ if self.verdict(step).is_some() => Mark::ToJudge,
				Some(run) => {
					Mark::Over(run.outcome.unwrap_or(Outcome::Unknown))
				}
				None => Mark::Open,
			};
			(step.as_str(), mark)
		})
	}

	/// How it stands in a few words: `by itself · step 3 of 4`.
	#[must_use]
	pub fn standing(&self) -> String {
		let why = self.why.as_deref().unwrap_or("nobody said why");
		match self.state {
			State::Goes => {
				let mends = self.running().and_then(|it| {
					let of = it.mends.as_ref()?;
					Some(format!(", {} mends {}", it.step, self.to_mend(of)))
				});
				let waits = self.why.as_ref();
				let waits = waits.map(|it| format!(", waits: {it}"));
				format!(
					"by itself · step {} of {}{}",
					self.at(),
					self.steps.len(),
					mends.or(waits).unwrap_or_default()
				)
			}
			State::Stopped => format!("stopped: {why}"),
			State::Done => "all its steps are done, ready to merge".into(),
		}
	}

	/// The same with every step, for a session.
	#[must_use]
	pub fn words(&self) -> String {
		let judge = self.to_judge().map_or("", |it| {
			if it.findings == 0 {
				". That is yours to judge: go_on has it mended, with step for \
				 the one that mends, or goes past it, with step for the next"
			} else {
				". They are yours to judge: go_on has them mended, with step \
				 for the one that mends; or settle them in adversarial-review, \
				 and go_on takes the review as done"
			}
		});
		let standing = self.standing();
		format!("{standing} ({}){judge}", self.steps_in_words())
	}

	/// Every step with how it stands: `✓ build  ▶ quick  · review`.
	fn steps_in_words(&self) -> String {
		let marks = self.marks();
		let marks: Vec<String> = marks
			.map(|(step, it)| format!("{} {step}", it.sign()))
			.collect();
		marks.join("  ")
	}
}

/// The flow of a piece, where it has or had one.
///
/// # Errors
/// That it could not be read.
pub fn of(
	read: &Connection,
	project: &str,
	piece: PieceId,
) -> Result<Option<Flow>> {
	let found = read
		.prepare_cached(
			"SELECT steps, task, prompt, state, why, begins, found_bytes
			 FROM flows WHERE project = ?1 AND piece = ?2",
		)?
		.query_row(params![project, piece.0], |row| {
			let steps: String = row.get(0)?;
			let begins: Option<String> = row.get(5)?;
			let begins = begins.as_deref().and_then(|it| it.split_once('\n'));
			Ok(Flow {
				piece,
				steps: steps.lines().map(str::to_owned).collect(),
				task: row.get(1)?,
				found_bytes: row
					.get::<_, i64>(6)
					.map(|it| usize::try_from(it).unwrap_or(0))?,
				prompt: row.get(2)?,
				state: State::stored(&row.get::<_, String>(3)?),
				why: row.get(4)?,
				begins: begins.map(|(a, b)| (a.to_owned(), b.to_owned())),
				runs: Vec::new(),
			})
		})
		.optional()?;
	let Some(mut flow) = found else {
		return Ok(None);
	};
	flow.runs = runs(read, project, piece, true)?;
	Ok(Some(flow))
}

/// What was done of a piece's steps, the oldest first: with `that_count` what
/// counts still, and else all of it, also of steps that the piece has no more.
fn runs(
	read: &Connection,
	project: &str,
	piece: PieceId,
	that_count: bool,
) -> Result<Vec<Run>> {
	let mut asked = read.prepare_cached(
		"SELECT id, step, mends, worker, job, began_at, result, found,
			began_tree, findings, concluded
		 FROM flow_runs WHERE project = ?1 AND piece = ?2
			AND (counts OR NOT ?3)
		 ORDER BY id",
	)?;
	let runs =
		asked.query_map(params![project, piece.0, that_count], |row| {
			Ok(Run {
				id: row.get(0)?,
				step: row.get(1)?,
				mends: row.get(2)?,
				worker: row.get(3)?,
				job: row.get(4)?,
				began_at: Moment(row.get(5)?),
				outcome: row
					.get::<_, Option<String>>(6)?
					.map(|it| Outcome::stored(&it)),
				found: row.get(7)?,
				began_tree: row.get(8)?,
				verdict: Verdict::stored(row.get(9)?, row.get(10)?),
				is_old: false,
			})
		})?;
	Ok(runs.collect::<rusqlite::Result<_>>()?)
}

/// The flow that has a piece in hand: one that goes. A piece that landed or was
/// dropped is in nobody's, whatever stands there, for nothing looks at it again.
///
/// # Errors
/// That it could not be read.
pub fn in_hand(
	read: &Connection,
	project: &str,
	id: PieceId,
) -> Result<Option<Flow>> {
	if piece::find(read, project, id)?.is_finished() {
		return Ok(None);
	}
	Ok(of(read, project, id)?.filter(|it| it.state == State::Goes))
}

/// Ends the steps of a piece that landed, as far as the record goes. What still
/// runs of them is left to end by itself, and whoever coordinates hears how a
/// worker did: no step tells them any more.
///
/// # Errors
/// That it could not be read or written.
pub(crate) fn has_landed(
	write: &Connection,
	project: &str,
	id: PieceId,
) -> Result<()> {
	// Not when it landed, which may be before the step began.
	let now = Moment::now();
	let Some(flow) = of(write, project, id)? else {
		return Ok(());
	};
	if let Some(run) = flow.running() {
		close(write, run.id, Outcome::Unknown, LANDED, now)?;
	}
	if flow.state == State::Goes {
		set(
			write,
			project,
			id,
			(State::Stopped, Some(LANDED)),
			true,
			now,
		)?;
	}
	Ok(())
}

/// The flows of the pieces that are not finished.
///
/// # Errors
/// That they could not be read.
pub fn all(read: &Connection, project: &str) -> Result<Vec<Flow>> {
	let mut asked = read.prepare_cached(
		"SELECT piece FROM flows WHERE project = ?1 AND EXISTS (
			SELECT 1 FROM pieces WHERE pieces.project = flows.project
				AND number = piece AND landed_at IS NULL
				AND dropped_at IS NULL)
		 ORDER BY piece",
	)?;
	let ids = asked
		.query_map([project], |row| row.get(0).map(PieceId))?
		.collect::<rusqlite::Result<Vec<_>>>()?;
	let flows = ids.into_iter().map(|id| of(read, project, id));
	Ok(flows
		.collect::<Result<Vec<_>>>()?
		.into_iter()
		.flatten()
		.collect())
}

/// Refuses what the orchestrator would do by hand on a piece that goes by
/// itself: two would be at work in one folder.
///
/// # Errors
/// That it does.
pub fn assert_by_hand(
	read: &Connection,
	project: &str,
	piece: PieceId,
) -> Result<()> {
	match of(read, project, piece)? {
		Some(flow) if flow.state == State::Goes => refused(format!(
			"{piece} goes through its steps by itself, and foreman starts who \
			 works on it. To go on by hand, stop that first: foreman's tool \
			 piece, action stop"
		)),
		_ => Ok(()),
	}
}

/// Has a piece go through the steps of its kind by itself.
///
/// It begins with `step`, where one is named: those before it are left out.
///
/// # Errors
/// That the person set no workflow for its kind or it is not right, that the
/// piece has no worktree, that it goes by itself already, or that the step is
/// none of them or only mends.
pub fn begin(
	write: &Connection,
	(home, project): (&Path, &str),
	id: PieceId,
	(task, prompt): (&str, &str),
	step: Option<&str>,
	now: Moment,
) -> Result<String> {
	let settings = Settings::of(home, Path::new(project));
	let piece = piece::find(write, project, id)?;
	let task = &*unparted(task);
	if piece.is_finished() {
		return refused(format!("{id} is finished"));
	}
	if task.is_empty() || task.len() > LONGEST {
		return refused(format!(
			"give what {id} is to do as task, in {LONGEST} bytes at most: a \
			 longer one goes into a file that the task names"
		));
	}
	let steps = settings.workflow_of(&piece.kind)?;
	if piece.worktree.is_none() {
		return refused(format!(
			"{id} has no worktree, and its steps need a folder of their own: \
			 give it with worktree"
		));
	}
	if steps.iter().any(|it| {
		matches!(settings.doings.get(it), Some(it)
			if matches!(it.doer, Doer::Agent(_)))
	}) {
		own::assert_on(&settings)?;
	}
	if of(write, project, id)?.is_some_and(|it| it.state == State::Goes) {
		return refused(format!(
			"{id} goes through its steps by itself already"
		));
	}
	let all = steps.join(", ");
	// How many come before the one it begins with.
	let before = match step {
		Some(step) => {
			let menders = menders(&steps, &settings);
			if menders.contains(&step) {
				return refused(format!(
					"{step} mends what a step found, and nothing was found \
					 yet: name one of {all}"
				));
			}
			steps
				.iter()
				.position(|it| it == step)
				.ok_or_else(|| no_such_step(id, step, &steps, &menders))?
		}
		None => 0,
	};
	write.execute(
		"UPDATE flow_runs SET counts = 0 WHERE project = ?1 AND piece = ?2",
		params![project, id.0],
	)?;
	write.execute(
		"INSERT OR REPLACE INTO flows (project, piece, steps, task, prompt,
			state, began_at, busy_at) VALUES (?1, ?2, ?3, ?4, ?5, 'goes', ?6,
			(SELECT busy_at FROM flows WHERE project = ?1 AND piece = ?2))",
		params![project, id.0, steps.join("\n"), task, prompt, now.0],
	)?;
	for step in &steps[..before] {
		leave_out(write, (project, id), step, now)?;
	}
	let on = (Some(id), None);
	happened::note(write, project, on, now, "goes by itself", &all)?;
	let from =
		step.map_or_else(String::new, |it| format!(", beginning with {it}"));
	Ok(format!(
		"{id} goes through its steps by itself now: {all}{from}. foreman \
		 starts each, \
		 reads how it ended, and has what one finds mended once. Start nobody \
		 on it and report nothing of it: you are told when it is ready to \
		 merge, or when it needs you"
	))
}

/// Notes a step as passed over, so that the one after it is the next to be done.
fn leave_out(
	write: &Connection,
	(project, id): (&str, PieceId),
	step: &str,
	now: Moment,
) -> Result<()> {
	write.execute(
		"INSERT INTO flow_runs (project, piece, step, began_at, ended_at,
			result) VALUES (?1, ?2, ?3, ?4, ?4, ?5)",
		params![project, id.0, step, now.0, Outcome::Left.word()],
	)?;
	Ok(())
}

/// The refusal of a step that a piece cannot go on with, which says those that
/// it can.
fn no_such_step(
	id: PieceId,
	step: &str,
	steps: &[String],
	menders: &[&str],
) -> Trouble {
	let menders = if menders.is_empty() {
		String::new()
	} else {
		format!(", and to mend something {}", menders.join(", "))
	};
	Trouble::Refused(format!(
		"{id} has no step {}: its steps are {}{menders}",
		line(step),
		steps.join(", ")
	))
}

/// Has the steps of a piece not go on by themselves. What runs is stopped by
/// whoever asks for this, with [`stop_running`].
///
/// # Errors
/// That they do not.
pub fn stop(
	write: &Connection,
	project: &str,
	id: PieceId,
	why: &str,
	is_by_person: bool,
	now: Moment,
) -> Result<Flow> {
	let flow = of(write, project, id)?.filter(|it| it.state == State::Goes);
	let Some(flow) = flow else {
		return refused(format!("{id} does not go through steps by itself"));
	};
	// Whoever stopped it knows.
	set(
		write,
		project,
		id,
		(State::Stopped, Some(why)),
		!is_by_person,
		now,
	)?;
	Ok(flow)
}

/// Ends a run that did not come to its own end. Where its worker or its job had
/// ended all the same, what that one found stands there too, with what a review
/// left open: nothing reads it any more, and what is told of the piece is to
/// have it.
fn break_off(
	write: &Connection,
	at: (&Path, &str),
	(id, run): (PieceId, &Run),
	why: &str,
	now: Moment,
) -> Result<()> {
	let ended = run.worker.map(|id| own::ended(write, at, id));
	// That it cannot be read keeps nothing from ending.
	let said = match ended.and_then(Result::ok).flatten() {
		Some(Ended::Done(said) | Ended::Failed(said)) => {
			let of = (&*run.step, run.mends.as_deref(), run.began_at);
			let left = left_open(write, at, id, of).ok().flatten();
			let left =
				left.map_or_else(String::new, |it| format!("\n\n{}", it.words));
			said + &left
		}
		_ => String::new(),
	};
	let job = run.job.and_then(|id| job::find(write, id).ok());
	let found = if let Some(job) = job.filter(has_failed) {
		let said = said_of(&job);
		format!("{why}, and its job was over before that:\n{said}")
	} else if said.trim().is_empty() {
		why.to_owned()
	} else {
		format!("{why}, and its worker had ended before that:\n{said}")
	};
	close(write, run.id, Outcome::Unknown, &found, now)
}

/// Whether a job is over and did not pass, and nobody stopped it.
fn has_failed(job: &Job) -> bool {
	let is_stopped =
		matches!(job.ended_by, Some(EndedBy::Person | EndedBy::Session));
	job.ended_at.is_some() && !job.has_passed() && !is_stopped
}

/// Ends the worker or the job of a flow that was stopped. Gives whether its step
/// was just beginning, so that there is none yet: whoever began it ends it.
///
/// # Errors
/// That it could not be ended.
pub fn stop_running(
	store: &mut Store,
	at: (&Path, &str),
	id: PieceId,
	now: Moment,
) -> Result<bool> {
	// One that is done is not stopped: that would lose what it reported.
	worker::look(store, at, now)?;
	let settings = Settings::of(at.0, Path::new(at.1));
	let write = store.write()?;
	let Some(flow) = of(&write, at.1, id)? else {
		return Ok(false);
	};
	let Some(mut run) = flow.running().cloned() else {
		return Ok(false);
	};
	if run.worker.is_none() && run.job.is_none() {
		// Whoever ordered its job may be gone.
		let looked = Looked {
			home: at.0,
			project: at.1,
			settings,
			piece: piece::find(&write, at.1, id)?,
			flow,
			now,
		};
		run.job = looked.job_since(&write, &run)?;
		// How that one ended is told by this, should it have failed.
		write.execute(
			"UPDATE flow_runs SET job = ?2 WHERE id = ?1",
			params![run.id, run.job],
		)?;
	}
	break_off(&write, at, (id, &run), STOPPED, now)?;
	write.commit()?;
	end(store, at, id, (run.worker, run.job), now)?;
	// One that is still there is just beginning.
	let all = worker::open(store.read(), at.1)?;
	Ok(match run.worker {
		Some(worker) => all.iter().any(|it| it.id == worker),
		None => run.job.is_none(),
	})
}

/// Ends a worker or a job of a piece's step, where it is not over yet.
fn end(
	store: &mut Store,
	(home, project): (&Path, &str),
	piece: PieceId,
	(worker, job): (Option<i64>, Option<i64>),
	now: Moment,
) -> Result<()> {
	if let Some(id) = worker {
		let all = worker::open(store.read(), project)?;
		if let Some(it) = all.into_iter().find(|it| it.id == id) {
			own::stop(store, (home, project), id, Some(&it.session), now)?;
		}
	}
	if let Some(id) = job {
		let write = store.write()?;
		if job::find(&write, id)?.ended_at.is_none() {
			let by = piece::find(&write, project, piece)?.session;
			crate::stop::ask(&write, id, Some(&by), now)?;
		}
		write.commit()?;
	}
	Ok(())
}

/// Finishes a stop that somebody is at, or was cut off at, so that a piece can
/// go on: what its last step found is known by that, and nobody is at work on
/// it. Does nothing where no step is open.
///
/// # Errors
/// That what runs could not be ended.
pub fn end_stop(
	store: &mut Store,
	at: (&Path, &str),
	id: PieceId,
	now: Moment,
) -> Result<()> {
	let flow = of(store.read(), at.1, id)?;
	let is_open = flow
		.is_some_and(|it| it.state == State::Stopped && it.running().is_some());
	if is_open {
		stop_running(store, at, id, now)?;
	}
	Ok(())
}

/// What is said to whoever has a piece go on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoesOn {
	/// With what it goes on.
	pub said: String,
	/// What the steps found that it goes on past; empty where they passed or
	/// whoever coordinates heard of it. It counts as heard, so it has to reach
	/// them.
	pub found: String,
}

/// Has a piece go on by itself where it stopped, or from a step on, by the steps
/// that its kind has now. What stands before that step counts as left out where
/// it was not done. A step that only mends is done first, and then what it mends
/// for. A review whose findings were all settled counts as passed. `seen` is what
/// [`look`] gave: that takes a while, and nobody else can write meanwhile. What
/// is given to be done is a task of its own, and its workers get that and the
/// first one: it may be as long as if none had been given between them. The
/// person is told nothing of what steps found that are passed over: whoever
/// coordinates hears that at their next look.
///
/// # Errors
/// That it never went by itself or does so now, or that there is no such step.
pub fn go_on(
	write: &Connection,
	(home, project): (&Path, &str),
	id: PieceId,
	(from, more): (Option<&str>, Option<&str>),
	(seen, is_by_person): (&Looks, bool),
	now: Moment,
) -> Result<GoesOn> {
	let Some(mut flow) = of(write, project, id)? else {
		return refused(format!(
			"{id} never went through steps by itself: give task, what it is to \
			 do"
		));
	};
	if flow.state == State::Goes {
		return refused(format!("{id} goes by itself already"));
	}
	let settings = Settings::of(home, Path::new(project));
	let piece = piece::find(write, project, id)?;
	let steps = settings.workflow_of(&piece.kind)?;
	// What it stopped at, by the steps that it had then.
	let stopped = flow
		.of(&flow.steps[flow.at() - 1])
		.next_back()
		.filter(|it| !it.outcome.is_some_and(Outcome::is_done))
		.cloned();
	let before = mem::replace(&mut flow.steps, steps);
	flow.set_old(&seen.old);
	flow.set_settled(&seen.settled);
	let settled: Vec<&str> = flow
		.runs
		.iter()
		.filter(|it| seen.settled.contains(&it.id) && Some(&*it.step) != from)
		.map(|it| it.step.as_str())
		.collect();
	let settled = if settled.is_empty() {
		String::new()
	} else {
		format!(
			". The findings of {} are settled, so that counts as done",
			settled.join(" and ")
		)
	};
	for run in &seen.settled {
		write.execute(
			"UPDATE flow_runs SET result = 'passed' WHERE id = ?1",
			[run],
		)?;
	}
	let all = flow.steps.join(", ");
	let menders = menders(&flow.steps, &settings);
	let mender = from.filter(|it| menders.contains(it));
	let from = match from {
		_ if mender.is_some() => stopped
			.as_ref()
			.map(|it| &it.step)
			.filter(|it| flow.steps.contains(it))
			.unwrap_or(&flow.steps[flow.at() - 1])
			.clone(),
		Some(from) if flow.steps.iter().any(|it| it == from) => from.to_owned(),
		Some(from) => {
			return Err(no_such_step(id, from, &flow.steps, &menders));
		}
		None => flow
			.first_open(&seen.settled)
			.unwrap_or_default()
			.to_owned(),
	};
	let mut passed_over: Vec<&String> = before
		.iter()
		.filter(|it| !flow.steps.contains(it))
		.collect();
	// Where no step is open there is none to go on with.
	let at = flow.steps.iter().position(|it| *it == from);
	let at = at.unwrap_or(flow.steps.len());
	if mender.is_some() {
		// What the step found last is mended, whatever was tried before that.
		write.execute(
			"UPDATE flow_runs SET counts = 0 WHERE project = ?1 AND piece = ?2
				AND (mends = ?3 OR (mends IS NULL AND step = ?3))
				AND id IS NOT ?4",
			params![
				project,
				id.0,
				from,
				flow.of(&from).next_back().map(|it| it.id)
			],
		)?;
	} else {
		for step in &flow.steps[at..] {
			write.execute(
				"UPDATE flow_runs SET counts = 0
				 WHERE project = ?1 AND piece = ?2
					AND (mends = ?3 OR (mends IS NULL AND step = ?3))",
				params![project, id.0, step],
			)?;
		}
		let open = flow.steps[..at].iter().filter(|it| !is_settled(&flow, it));
		passed_over.extend(open);
	}
	let mut found = String::new();
	for step in passed_over {
		let its = unheard(write, (home, project), id, step)?;
		for (run, what) in its.iter().filter(|_| !is_by_person) {
			found += what;
			heard(write, *run, now)?;
		}
		// Its steps say nothing more of it, nor is it done anew after a limit:
		// so its workers' ends are told by themselves, where nobody heard of
		// them yet. What was mended before it passed stays as it is.
		write.execute(
			"UPDATE flow_runs SET counts = 0, found = NULLIF(found, ?4)
			 WHERE project = ?1 AND piece = ?2 AND result <> 'passed'
				AND (mends = ?3 OR (mends IS NULL AND step = ?3))
				AND id > COALESCE((SELECT MAX(id) FROM flow_runs
					WHERE project = ?1 AND piece = ?2 AND step = ?3
						AND mends IS NULL AND counts
						AND result = 'passed'), 0)",
			params![project, id.0, step, AT_LIMIT],
		)?;
		if flow.steps.contains(step) {
			leave_out(write, (project, id), step, now)?;
		}
	}
	// A step that did not mend for one that is done all the same.
	for step in &flow.steps[..at] {
		write.execute(
			"UPDATE flow_runs SET counts = 0 WHERE project = ?1 AND piece = ?2
				AND mends = ?3 AND result <> 'passed'",
			params![project, id.0, step],
		)?;
	}
	write.execute(
		"UPDATE flows SET steps = ?3, begins = ?4
		 WHERE project = ?1 AND piece = ?2",
		params![
			project,
			id.0,
			flow.steps.join("\n"),
			mender.map(|it| format!("{it}\n{from}"))
		],
	)?;
	let (mut task, mut found_bytes) = (flow.task.clone(), flow.found_bytes);
	let mut its_workers = String::new();
	if let Some(more) = more.map(unparted).filter(|it| !it.is_empty()) {
		let runs = runs(write, project, id, false)?;
		let before = given(&task, &runs).tasks;
		let first = before.first().map_or(0, String::len);
		let most = LONGEST.saturating_sub(first).max(LATER);
		if more.len() > most {
			return refused(format!(
				"this task may have {most} bytes: put a longer one into a file, \
				 and give a line that names it. What was given before takes no \
				 room"
			));
		}
		its_workers = told_of_tasks(before.len() - 1);
		task += &format!("{ADDED}{more}");
	}
	// No step of its own says any more what that one found. So it stands in the
	// task, where it is found also if the mend has to be done once more.
	if let (Some(mender), Some(it)) = (mender, &stopped)
		&& let Some(what) = &it.found
		&& !is_only_stopped(&it.step, what)
		&& !flow.steps.contains(&it.step)
	{
		let own = format!("{}{mender}{TO_MEND}{what}", found_by(&it.step));
		found_bytes += own.len();
		task += &own;
	}
	if task != flow.task {
		write.execute(
			"UPDATE flows SET task = ?3, found_bytes = ?4
			 WHERE project = ?1 AND piece = ?2",
			params![
				project,
				id.0,
				task,
				i64::try_from(found_bytes).unwrap_or(i64::MAX)
			],
		)?;
	}
	set(write, project, id, (State::Goes, None), true, now)?;
	let with = match mender {
		Some(it) => {
			let was_done = flow.came_to(&from);
			let again = match was_done {
				None | Some(Outcome::Left) => "",
				Some(_) => " again",
			};
			format!(", with {it}, and then {from} is done{again}")
		}
		None if from.is_empty() => ": all its steps are done".into(),
		None => format!(", with {from}"),
	};
	let by = if before == flow.steps {
		String::new()
	} else {
		format!(". Its steps are those of its kind now: {all}")
	};
	if !found.is_empty() {
		found = format!(
			"\n\nIt goes on past what did not pass. What was found there, in \
			 the words of checks and agents, which approve nothing:{found}"
		);
	}
	Ok(GoesOn {
		said: format!("{id} goes on by itself{with}{by}{settled}{its_workers}"),
		found,
	})
}

/// What whoever coordinates is told of who gets the task that they gave, where so
/// many lie between the first and that one.
fn told_of_tasks(between: usize) -> String {
	let rest = match between {
		0 => "".to_owned(),
		1 => ". The task between is not handed on, and they are only told how to \
			read it: what of it still holds has to stand in this one"
			.to_owned(),
		_ => format!(
			". The {between} tasks between are not handed on, and they are only \
			 told how to read them: what of those still holds has to stand in \
			 this one"
		),
	};
	format!(". Its workers get its first task and this one{rest}")
}

/// The steps that a step of these names to mend what it finds, and which are
/// none of them.
fn menders<'a>(steps: &[String], settings: &'a Settings) -> Vec<&'a str> {
	let doings = steps.iter().filter_map(|it| settings.doings.get(it));
	let named = doings.filter_map(|it| it.if_failed.as_deref());
	let mut all: Vec<&str> = named
		.filter(|it| !steps.iter().any(|step| step == it))
		.collect();
	all.sort_unstable();
	all.dedup();
	all
}

/// What a step and those that were to mend it found since it passed last, as far
/// as whoever coordinates did not hear of it: each run with its words. One that
/// a limit cut off counts only where nobody did the same anew.
fn unheard(
	read: &Connection,
	at: (&Path, &str),
	id: PieceId,
	step: &str,
) -> Result<Vec<(i64, String)>> {
	let mut asked = read.prepare_cached(
		"SELECT id, step, result, found, worker, findings, concluded
		 FROM flow_runs AS it
		 WHERE project = ?1 AND piece = ?2 AND COALESCE(mends, step) = ?3
			AND result NOT IN ('passed', 'left out') AND told_at IS NULL
			AND began_at >= (SELECT began_at FROM flows
				WHERE project = ?1 AND piece = ?2)
			AND id > COALESCE((SELECT MAX(id) FROM flow_runs
				WHERE project = ?1 AND piece = ?2 AND step = ?3
					AND mends IS NULL AND counts AND result = 'passed'), 0)
			AND (counts OR (found = ?4 AND NOT EXISTS (
				SELECT 1 FROM flow_runs AS later
				WHERE later.project = ?1 AND later.piece = ?2
					AND later.step = it.step AND later.mends IS it.mends
					AND later.id > it.id)))
			AND NOT EXISTS (SELECT 1 FROM workers
				WHERE workers.id = it.worker AND told_at IS NOT NULL)
		 ORDER BY id",
	)?;
	let rows = asked.query_map(params![at.1, id.0, step, AT_LIMIT], |row| {
		let result: Option<String> = row.get(2)?;
		Ok((
			row.get::<_, i64>(0)?,
			row.get::<_, String>(1)?,
			Outcome::stored(&result.unwrap_or_default()),
			row.get::<_, Option<String>>(3)?,
			row.get::<_, Option<i64>>(4)?,
			Verdict::stored(row.get(5)?, row.get(6)?),
		))
	})?;
	let mut all = Vec::new();
	for row in rows {
		let (run, step, outcome, found, worker, verdict) = row?;
		let found = match found {
			// Whoever coordinates stopped it, or the person, and it said
			// nothing of its own.
			None => continue,
			Some(it) if is_only_stopped(&step, &it) => continue,
			Some(it) if it == AT_LIMIT => {
				let ended = worker.map(|id| own::ended(read, at, id));
				match ended.and_then(Result::ok).flatten() {
					Some(Ended::Done(said) | Ended::Failed(said)) => {
						format!("{it}:\n{}", clip_end(&said))
					}
					_ => it,
				}
			}
			Some(it) => it,
		};
		let how = how(outcome, verdict.as_ref());
		all.push((run, format!("\n\n{step} ({how}):\n{found}")));
	}
	Ok(all)
}

/// Notes that whoever coordinates heard what a run found, and by that how its
/// worker ended, unless that one was told more since; or its job, unless that
/// one runs on, and then also who stopped it.
fn heard(write: &Connection, run: i64, now: Moment) -> Result<()> {
	write.execute(
		"UPDATE flow_runs SET told_at = ?2 WHERE id = ?1
			AND NOT EXISTS (SELECT 1 FROM jobs WHERE jobs.id = flow_runs.job
				AND (jobs.ended_at IS NULL
					OR jobs.ended_at > flow_runs.ended_at))",
		[run, now.0],
	)?;
	write.execute(
		"UPDATE jobs SET stop_told_at = ?2
		 WHERE ended_by = 'person' AND stop_told_at IS NULL
			AND id = (SELECT job FROM flow_runs
				WHERE id = ?1 AND told_at IS NOT NULL)",
		[run, now.0],
	)?;
	write.execute(
		"UPDATE workers SET told_at = ?2 WHERE told_at IS NULL AND EXISTS (
			SELECT 1 FROM flow_runs WHERE flow_runs.id = ?1
				AND worker = workers.id
				AND flow_runs.ended_at >= workers.ended_at)",
		[run, now.0],
	)?;
	Ok(())
}

/// Notes of a worker whose end is told by itself that what its step found was
/// heard with it.
///
/// # Errors
/// That it could not be written.
pub(crate) fn has_heard(
	write: &Connection,
	worker: i64,
	now: Moment,
) -> Result<()> {
	write.execute(
		"UPDATE flow_runs SET told_at = COALESCE(told_at, ?2)
		 WHERE worker = ?1 AND ended_at IS NOT NULL",
		[worker, now.0],
	)?;
	Ok(())
}

/// What a review left open that a worker did, which its own last words may say
/// nothing of. `None` where the step passed, or the worker has done something
/// else since. Where the steps ended before they read the review, it is read
/// now.
///
/// # Errors
/// That it could not be read.
pub(crate) fn judged_beyond(
	read: &Connection,
	at: (&Path, &str),
	worker: i64,
) -> Result<Option<String>> {
	let known = read
		.query_row(
			"SELECT step, result, judged, findings, concluded
			 FROM flow_runs JOIN workers ON workers.id = worker
			 WHERE worker = ?1 AND result NOT IN ('passed', 'left out')
				AND judged IS NOT NULL
				AND flow_runs.ended_at >= workers.ended_at
			 ORDER BY flow_runs.id DESC LIMIT 1",
			[worker],
			|row| {
				let (step, result): (String, String) =
					(row.get(0)?, row.get(1)?);
				let judged: String = row.get(2)?;
				let verdict = Verdict::stored(row.get(3)?, row.get(4)?);
				let how = how(Outcome::stored(&result), verdict.as_ref());
				Ok(format!("Its step {step}: {how}. {judged}"))
			},
		)
		.optional()?;
	if known.is_some() || !is_at_step(read, worker)? {
		return Ok(known);
	}
	let unread: Option<(u32, String, Option<String>, i64)> = read
		.query_row(
			"SELECT piece, step, mends, began_at FROM flow_runs
			 WHERE worker = ?1 AND COALESCE(result, 'unknown') = 'unknown'
				AND judged IS NULL ORDER BY id DESC LIMIT 1",
			[worker],
			|row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
		)
		.optional()?;
	let Some((piece, step, mends, began_at)) = unread else {
		return Ok(None);
	};
	let of = (&*step, mends.as_deref(), Moment(began_at));
	let left = left_open(read, at, PieceId(piece), of)?;
	Ok(left.map(|it| {
		let how = how(it.outcome, it.verdict.as_ref());
		format!("Its step {step}: {how}. {}", it.words)
	}))
}

/// What the review left to judge that a run of a step made, which began then,
/// where it is one: for a run whose end no step reads.
fn left_open(
	read: &Connection,
	(home, project): (&Path, &str),
	id: PieceId,
	(step, mends, began_at): (&str, Option<&str>, Moment),
) -> Result<Option<Judged>> {
	let settings = Settings::of(home, Path::new(project));
	if !is_review(step) || mends.is_some() || !settings.reads_reviews {
		return Ok(None);
	}
	let piece = piece::find(read, project, id)?;
	let judged = review_of((home, project), &piece, began_at);
	Ok(judged.filter(|it| it.verdict.is_some()))
}

/// What whoever changed the kind of a piece is told of its steps; nothing where
/// it has none or they stay the same.
///
/// # Errors
/// That the record could not be read.
pub fn after_change(
	read: &Connection,
	(home, project): (&Path, &str),
	id: PieceId,
) -> Result<String> {
	let Some(flow) = of(read, project, id)? else {
		return Ok(String::new());
	};
	let piece = piece::find(read, project, id)?;
	let settings = Settings::of(home, Path::new(project));
	let Ok(steps) = settings.workflow_of(&piece.kind) else {
		return Ok(format!(
			", and its kind now has no steps, so that go_on is refused{}",
			if flow.state == State::Goes {
				" once it stopped"
			} else {
				""
			}
		));
	};
	if steps == flow.steps {
		return Ok(String::new());
	}
	let steps = steps.join(", ");
	Ok(if flow.state == State::Goes {
		format!(
			", and goes by the steps that it began with until you stop it: \
			 after that, go_on takes those of its kind now, {steps}"
		)
	} else {
		format!(
			", and go_on takes the steps of its kind now: {steps}. What was done \
			 of those stays"
		)
	})
}

/// What the person is asked before a piece goes on where nobody names a step:
/// with which one it does.
///
/// # Errors
/// That the record could not be read.
pub fn asks_to_go_on(
	read: &Connection,
	at: (&Path, &str),
	id: PieceId,
) -> Result<Option<String>> {
	let Some((flow, seen)) = compared(read, at, id)? else {
		return Ok(None);
	};
	Ok(Some(flow.first_open(&seen.settled).map_or_else(
		|| format!("Have {id} go on by itself? All its steps are done."),
		|step| format!("Have {id} go on by itself, with {}?", line(step)),
	)))
}

/// What is to be known of the runs of a piece before it goes on, each by its
/// number.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Looks {
	/// Those whose results are of other code than there is now.
	old: Vec<i64>,
	/// The reviews that left findings which are all settled by now, and whose
	/// code is still the same.
	settled: Vec<i64>,
}

/// Looks at the code and the reviews of a piece, for [`go_on`]. Asks git and
/// adversarial-review, so not to be called while the record is held.
///
/// # Errors
/// That the record could not be read.
pub fn look(
	read: &Connection,
	at: (&Path, &str),
	id: PieceId,
) -> Result<Looks> {
	Ok(compared(read, at, id)?.map(|it| it.1).unwrap_or_default())
}

/// The flow of a piece, compared with the code and the reviews as they are.
fn compared(
	read: &Connection,
	(home, project): (&Path, &str),
	id: PieceId,
) -> Result<Option<(Flow, Looks)>> {
	let Some(mut flow) = of(read, project, id)? else {
		return Ok(None);
	};
	let settings = Settings::of(home, Path::new(project));
	let piece = piece::find(read, project, id)?;
	// As `go_on` will have it.
	if flow.state != State::Goes
		&& let Ok(steps) = settings.workflow_of(&piece.kind)
	{
		flow.steps = steps;
	}
	let now = tree_of(&piece);
	let settled = settled_in(&flow, home, (&settings, &piece), now.as_deref());
	flow.set_settled(&settled);
	flow.compare(&settings, now.as_deref());
	let old = flow.runs.iter().filter(|it| it.is_old);
	let old = old.map(|it| it.id).collect();
	Ok(Some((flow, Looks { old, settled })))
}

/// The last reviews of the steps of a piece that left findings, of which none is
/// open any more, where the code is as it was. One of a part of the change says
/// nothing of the rest, whatever became of its findings.
fn settled_in(
	flow: &Flow,
	home: &Path,
	(settings, piece): (&Settings, &Piece),
	now: Option<&str>,
) -> Vec<i64> {
	let steps = flow.steps.iter();
	let left: Vec<&Run> = steps
		.filter(|it| flow.verdict(it).is_some_and(|it| it.findings > 0))
		.filter_map(|it| flow.of(it).next_back())
		.filter(|it| !is_other(settings, it.began_tree.as_deref(), now))
		.collect();
	if left.is_empty() || !settings.reads_reviews {
		return Vec::new();
	}
	let root = &settings.root;
	let Link::Read(all) = reviews::read(home, &crate::project::written(root))
	else {
		return Vec::new();
	};
	let own = (&*piece.base, &*git::main_tips(root));
	let is_settled = |it: &&&Run| {
		let its = reviews_since(&all, (&piece.branch, it.began_at));
		!its.is_empty()
			&& its.iter().all(|it| {
				it.is_complete()
					&& it.findings.open == 0
					&& outcome::assert_whole(root, &all, it, own).is_ok()
			})
	};
	left.iter().filter(is_settled).map(|it| it.id).collect()
}

/// Whether the code is another now than it was, or nobody knows what it was.
/// What the tracker writes is no code.
fn is_other(
	settings: &Settings,
	then: Option<&str>,
	now: Option<&str>,
) -> bool {
	let (Some(then), Some(now)) = (then, now) else {
		return true;
	};
	let but = [":(top,exclude).beads".to_owned()];
	then != now
		&& git::differing(&settings.root, (then, now), &but)
			.map_or(true, |files| !files.is_empty())
}

/// Whether a step is a review, by its name.
fn is_review(step: &str) -> bool {
	Step::named(step)
		.is_some_and(|it| matches!(it, Step::Review | Step::SecondReview))
}

/// Whether a step is done, and nothing was changed since that it looked at.
fn is_settled(flow: &Flow, step: &str) -> bool {
	flow.came_to(step).is_some_and(Outcome::is_done) && !flow.is_outdated(step)
}

/// Notes that whoever coordinates a piece knows how it stands.
///
/// # Errors
/// That it could not be written.
pub fn told(
	write: &Connection,
	project: &str,
	id: PieceId,
	now: Moment,
) -> Result<()> {
	write.execute(
		"UPDATE flows SET told_at = ?3 WHERE project = ?1 AND piece = ?2",
		params![project, id.0, now.0],
	)?;
	Ok(())
}

/// Writes how a flow stands. `is_known` says that whoever coordinates need not
/// be told. Whoever is at a step of it keeps it until they are done.
fn set(
	write: &Connection,
	project: &str,
	id: PieceId,
	(state, why): (State, Option<&str>),
	is_known: bool,
	now: Moment,
) -> Result<()> {
	write.execute(
		"UPDATE flows SET state = ?3, why = ?4,
			told_at = CASE WHEN ?5 THEN ?6 END
		 WHERE project = ?1 AND piece = ?2",
		params![project, id.0, state.word(), why, is_known, now.0],
	)?;
	let what = match state {
		State::Goes => "goes on by itself",
		State::Stopped => "steps stopped",
		State::Done => "steps done",
	};
	let on = (Some(id), None);
	happened::note(write, project, on, now, what, why.unwrap_or_default())?;
	Ok(())
}

/// Writes how a run ended.
fn close(
	write: &Connection,
	run: i64,
	outcome: Outcome,
	found: &str,
	now: Moment,
) -> Result<()> {
	write.execute(
		// Not before its worker did, by the clock of whoever saw that: a later
		// end of that one is of what it was told since. Nor before its job.
		"UPDATE flow_runs SET ended_at = MAX(?2, COALESCE((SELECT ended_at
				FROM workers WHERE id = flow_runs.worker), 0),
				COALESCE((SELECT ended_at FROM jobs
					WHERE id = flow_runs.job), 0)),
			result = ?3, found = ?4
		 WHERE id = ?1 AND ended_at IS NULL",
		params![run, now.0, outcome.word(), clip_end(found)],
	)?;
	Ok(())
}

/// The code that is in the worktree of a piece now, where git can tell.
fn tree_of(piece: &Piece) -> Option<String> {
	let folder = piece.worktree.as_deref().map(Path::new)?;
	code::tree(folder).ok().map(|it| it.tree)
}

/// The end of a text that is too long to be handed on: what a check says last
/// is mostly what it found.
fn clip_end(text: &str) -> String {
	let text = text.trim();
	if text.len() <= FOUND {
		return text.to_owned();
	}
	let mut from = text.len() - FOUND;
	while !text.is_char_boundary(from) {
		from += 1;
	}
	format!("…{}", &text[from..])
}

/// What an agent said of its step in a last line of its own.
fn verdict(report: &str) -> Outcome {
	let last = report
		.lines()
		.rev()
		.map(str::trim)
		.find(|it| !it.is_empty());
	let last = last.unwrap_or_default().to_lowercase();
	let word = last.trim_matches(|it: char| !it.is_alphanumeric());
	match word {
		"passed" => Outcome::Passed,
		"failed" => Outcome::Failed,
		_ => Outcome::Unknown,
	}
}

/// Whether a worker ended its report with the word that says how its step went,
/// where Claude Code has it that it waits for an answer. Stricter than
/// [`verdict`], for here such a word may stand in the question itself: as one
/// of its choices, `- failed`, quoted, or asked for, `failed?`.
pub(crate) fn has_said_how(report: &str) -> bool {
	said_how(report).is_some()
}

/// The word itself that [`has_said_how`] looks for.
pub(crate) fn said_how(report: &str) -> Option<&'static str> {
	let last = report.trim_end().lines().next_back().unwrap_or_default();
	let marks = ['*', '_', '`'];
	let word = last
		.trim()
		.trim_start_matches(marks)
		.trim_end_matches(|it| marks.contains(&it) || matches!(it, '.' | '!'));
	let word = word.to_lowercase();
	["passed", "failed"].into_iter().find(|it| *it == word)
}

/// Whether a worker does a step of a workflow, by what it was told last, and not
/// by what was said for it since. So one still does whose step ended before it,
/// as where the piece landed meanwhile; and one that goes on by hand after its
/// step does none.
///
/// # Errors
/// That it could not be read.
pub(crate) fn is_at_step(read: &Connection, worker: i64) -> Result<bool> {
	Ok(read.query_row(
		"SELECT EXISTS (SELECT 1 FROM flow_runs
				JOIN workers ON workers.id = worker
			WHERE worker = ?1 AND (flow_runs.ended_at IS NULL
				OR flow_runs.ended_at
					> COALESCE(tasked_at, said_at, workers.began_at)))",
		[worker],
		|row| row.get(0),
	)?)
}

/// How a step went that is a review.
struct Judged {
	/// How.
	outcome: Outcome,
	/// What is said of it.
	words: String,
	/// Whether its reviewer came to an end: one that did not may have been cut
	/// off.
	is_settled: bool,
	/// What it left to judge, where it was made and is no yes.
	verdict: Option<Verdict>,
}

/// The latest review of a branch that began since a moment, and with one of a
/// pair the other too; none where there is none.
fn reviews_since<'a>(
	all: &'a [Review],
	(branch, since): (&str, Moment),
) -> Vec<&'a Review> {
	let of_it = all.iter().filter(|it| {
		it.branch.as_deref() == Some(branch) && it.began() >= since
	});
	let Some(last) = of_it.max_by_key(|it| it.began_at) else {
		return Vec::new();
	};
	let is_other = |it: &&Review| {
		last.pair.as_ref() == Some(&it.id) || it.pair.as_ref() == Some(&last.id)
	};
	[last]
		.into_iter()
		.chain(all.iter().filter(is_other))
		.collect()
}

/// How a step went that is a review, by what adversarial-review has of it: the
/// latest, and with one of a pair the other too. `partly` says why one did not
/// look at the whole change.
fn by_review(
	all: &[Review],
	whose: (&str, Moment),
	partly: impl Fn(&Review) -> Option<&'static str>,
) -> Judged {
	let judged = |outcome, is_settled, words| Judged {
		outcome,
		words,
		is_settled,
		verdict: None,
	};
	let its = reviews_since(all, whose);
	let Some(last) = its.first() else {
		let words = "adversarial-review has no review of this branch since the \
			step began. A step that is a review of another kind gets another \
			name than review, and is then judged by the last line of its agent";
		return judged(Outcome::Unknown, false, words.into());
	};
	if let Some(it) = its.iter().find(|it| !it.is_complete()) {
		let words = format!("the review {} did not end as it should", it.id);
		return judged(Outcome::Unknown, false, words);
	}
	let concluded =
		|it: &Review| line(it.conclusion.as_deref().unwrap_or("nothing"));
	let said_of =
		|it: &Review| format!("Its reviewer concluded: {}", concluded(it));
	let verdict = Verdict {
		findings: its.iter().map(|it| it.findings.open).sum(),
		concluded: its
			.iter()
			.map(|it| concluded(it))
			.collect::<Vec<_>>()
			.join("; the other: "),
	};
	let open: Vec<String> = its
		.iter()
		.filter(|it| it.findings.open > 0)
		.map(|it| {
			let count = counted(it.findings.open, "finding");
			format!("The review {} left {count} open. {}", it.id, said_of(it))
		})
		.collect();
	if !open.is_empty() {
		return Judged {
			verdict: Some(verdict),
			..judged(Outcome::Failed, true, open.join("\n"))
		};
	}
	// With nothing open there is nothing to mend, and yet it is no yes.
	for it in &its {
		let said = it.conclusion.as_deref().unwrap_or_default();
		let is_ready = said.to_lowercase().starts_with("ready");
		let why = if is_ready {
			partly(it).map(|why| format!("is {why}"))
		} else {
			Some(format!("is no yes. {}", said_of(it)))
		};
		if let Some(why) = why {
			let words =
				format!("The review {} left nothing open, but {why}", it.id);
			return Judged {
				verdict: (!is_ready).then_some(verdict),
				..judged(Outcome::Unknown, true, words)
			};
		}
	}
	let words = format!("the review {} left nothing open", last.id);
	judged(Outcome::Passed, true, words)
}

/// How the review of a piece went that began since a moment, by what
/// adversarial-review says now. `None` for whoever has no such tool: they have
/// it done by an agent that says itself how it went.
fn review_of(
	(home, project): (&Path, &str),
	piece: &Piece,
	since: Moment,
) -> Option<Judged> {
	let root = Path::new(project);
	match &reviews::read(home, project) {
		Link::Read(all) => {
			let own = (&*piece.base, &*git::main_tips(root));
			let partly =
				|it: &Review| outcome::assert_whole(root, all, it, own).err();
			Some(by_review(all, (&piece.branch, since), partly))
		}
		Link::Off | Link::Absent => None,
		other => Some(Judged {
			outcome: Outcome::Unknown,
			words: other
				.trouble("the reviews are", "/adversarial-review")
				.unwrap_or_default(),
			is_settled: false,
			verdict: None,
		}),
	}
}

/// Which checks a command is, by its step's name or by what the settings say
/// that it counts as. One that is none of foreman's counts for no check.
fn checks_of(
	settings: &Settings,
	step: &str,
	doing: &Doing,
) -> Result<(String, Option<String>)> {
	let said = doing.counts_as.as_deref().unwrap_or(step);
	let (name, part) = said
		.split_once(' ')
		.map_or((said, None), |(a, b)| (a, Some(b.trim().to_owned())));
	let is_own = settings
		.own_steps
		.get(name)
		.is_some_and(|it| it.done_by == DoneBy::Job);
	let is_check = matches!(name, "quick" | "full" | "system") || is_own;
	if !is_check {
		if doing.counts_as.is_some() {
			return refused(format!(
				"steps.{step}.counts_as is quick, full, system or a step that a \
				 job does, and a part after it where that has some"
			));
		}
		return Ok((JobKind::Build.name().to_owned(), None));
	}
	let parts = match name {
		"full" => &*settings.full_parts,
		"quick" => &*settings.quick_parts,
		_ => &[],
	};
	if name == "full" && part.is_none() && !parts.is_empty() {
		return refused(format!(
			"the full checks have parts here, and nothing says which of them \
			 {step} is: the person gives counts_as = \"full {}\" under \
			 [steps.{step}]",
			parts[0]
		));
	}
	Ok((name.to_owned(), part))
}

/// The words of a command: as they are where no shell is needed for them, so
/// that the person reads what they wrote.
fn words_of(command: &str) -> Vec<String> {
	let is_plain = command.chars().all(|it| {
		it.is_alphanumeric() || it == ' ' || "-_./:=@+,".contains(it)
	});
	let first = command.split(' ').next().unwrap_or_default();
	if is_plain && !first.contains('=') {
		return command.split_whitespace().map(str::to_owned).collect();
	}
	let shell: &[&str] = if cfg!(windows) {
		&["cmd", "/D", "/S", "/C"]
	} else {
		&["sh", "-c"]
	};
	let shell = shell.iter().map(|&it| it.to_owned());
	shell.chain([command.to_owned()]).collect()
}

/// A flow with what a look at it needs.
struct Looked<'a> {
	/// The person's folder.
	home: &'a Path,
	/// The project.
	project: &'a str,
	/// What is in force.
	settings: Settings,
	/// The piece.
	piece: Piece,
	/// How far it is.
	flow: Flow,
	/// When this is.
	now: Moment,
}

/// A step that is ready to be started.
enum Begins {
	/// By a worker.
	Worker(Box<own::Ready>),
	/// By a job.
	Job(Box<Order>),
}

/// What the record of a review says beyond the words of its worker.
struct Recorded {
	/// The same in words.
	words: String,
	/// What it left to judge, where that is how the step ended.
	verdict: Option<Verdict>,
}

/// How a run stands that was looked at.
enum Seen {
	/// It goes on.
	Goes,
	/// It ended so, and said or found this; with what the record of a review has.
	Ended(Outcome, String, Option<Recorded>),
	/// A limit cut it off, so it is done anew once that has started again.
	CutOff,
	/// Somebody ended it, who does not want it to go on.
	Stopped(String),
	/// Whoever began it was gone before it was there.
	NeverBegan,
}

impl Looked<'_> {
	/// How the worker of a run stands.
	fn worker(&self, read: &Connection, run: &Run, id: i64) -> Result<Seen> {
		let Some(ended) = own::ended(read, (self.home, self.project), id)?
		else {
			return Ok(Seen::Goes);
		};
		let (is_done, report) = match ended {
			Ended::Stopped(by) => {
				let why = stopped_words("worker", &run.step, by);
				return Ok(Seen::Stopped(why));
			}
			Ended::NeverBegan => return Ok(Seen::NeverBegan),
			Ended::Done(report) => (true, report),
			Ended::Failed(report) => (false, report),
		};
		let is_review = is_review(&run.step);
		let mut outcome = verdict(&report);
		let mut found = report;
		let mut recorded = None;
		// Whether it is known how it went, though not that it went well.
		let mut is_settled = false;
		if is_review && run.mends.is_none() && self.settings.reads_reviews {
			let at = (self.home, self.project);
			if let Some(judged) = review_of(at, &self.piece, run.began_at) {
				// A word of the agent's makes it worse, and never better. Of a
				// review that was made it makes no failure, unless that left
				// something to judge.
				let is_worse = outcome == Outcome::Failed
					&& (!judged.is_settled || judged.verdict.is_some());
				is_settled = is_worse || judged.is_settled;
				if !is_worse {
					outcome = judged.outcome;
				}
				let is_to_judge = outcome == Outcome::Failed;
				found = format!("{found}\n\n{}", judged.words);
				recorded = Some(Recorded {
					words: judged.words,
					verdict: judged.verdict.filter(|_| is_to_judge),
				});
			}
		}
		if !is_done && outcome == Outcome::Passed {
			outcome = Outcome::Unknown;
		}
		if outcome == Outcome::Unknown
			&& !is_settled
			&& own::near_limit(self.home, &self.settings, self.now).is_some()
		{
			return Ok(Seen::CutOff);
		}
		Ok(Seen::Ended(outcome, found, recorded))
	}

	/// How the job of a run stands.
	fn job(&self, read: &Connection, run: &Run, id: i64) -> Seen {
		let Ok(job) = job::find(read, id) else {
			return Seen::Ended(
				Outcome::Unknown,
				"its job is not in the record any more".into(),
				None,
			);
		};
		if job.ended_at.is_none() {
			return Seen::Goes;
		}
		let by = match job.ended_by {
			Some(EndedBy::Person) => Some(" by the person"),
			Some(EndedBy::Session) => Some(""),
			_ => None,
		};
		if let Some(by) = by {
			return Seen::Stopped(stopped_words("job", &run.step, by));
		}
		if job.has_passed() {
			return Seen::Ended(Outcome::Passed, job.how(), None);
		}
		let outcome = if job.ended_by.is_none() && job.exit.is_some() {
			Outcome::Failed
		} else {
			Outcome::Unknown
		};
		Seen::Ended(outcome, said_of(&job), None)
	}

	/// The latest job of the piece since a run began that does its step.
	fn job_since(&self, read: &Connection, run: &Run) -> Result<Option<i64>> {
		let Some(doing) = self.settings.doings.get(&run.step) else {
			return Ok(None);
		};
		let Doer::Command(command) = &doing.doer else {
			return Ok(None);
		};
		let (kind, _) = checks_of(&self.settings, &run.step, doing)?;
		Ok(read.query_row(
			"SELECT MAX(id) FROM jobs WHERE project = ?1 AND piece = ?2
				AND asked_at >= ?3 AND kind = ?4 AND command = ?5",
			params![
				self.project,
				self.piece.id.0,
				run.began_at.0,
				kind,
				runner::written(&words_of(command))
			],
			|row| row.get(0),
		)?)
	}

	/// How a run stands.
	fn see(&self, write: &Connection, run: &Run) -> Result<Seen> {
		match (run.worker, run.job) {
			(Some(id), _) => self.worker(write, run, id),
			(None, Some(id)) => Ok(self.job(write, run, id)),
			// It may have been started all the same. A worker is noted with the
			// run itself.
			(None, None) => {
				let Some(job) = self.job_since(write, run)? else {
					return Ok(Seen::NeverBegan);
				};
				write.execute(
					"UPDATE flow_runs SET job = ?2 WHERE id = ?1",
					params![run.id, job],
				)?;
				Ok(Seen::Goes)
			}
		}
	}

	/// Where all that a run found can be read: for a command in its log, and for
	/// an agent in what foreman keeps of the piece. That does not have what a
	/// command printed, so where the log is gone only the command can show it.
	fn whole(&self, read: &Connection, run: &Run) -> String {
		let Some(job) = run.job else {
			return format!("foreman's tool state, piece {}", self.piece.id);
		};
		let job = job::find(read, job).ok();
		let log = job.as_ref().and_then(|it| it.log.as_deref());
		if let Some(log) = log.filter(|it| Path::new(it).exists()) {
			return format!("its log {log}");
		}
		// Only one that can be run as it stands here, and leaves the step room.
		let command = job
			.map(|it| it.command)
			.filter(|it| it.len() <= TO_RUN && !it.contains(char::is_control));
		let again = command.map_or_else(
			|| "its command has to be run again".to_owned(),
			|it| format!("run that again: {it}"),
		);
		format!(
			"what its command printed is no longer kept. To see it, {again}"
		)
	}

	/// What stands in a task in place of these findings, the oldest first. Each
	/// step is named once, the one that found something last first.
	fn instead_of(&self, read: &Connection, left: &[&Run]) -> String {
		let mut named: Vec<&Run> = Vec::new();
		for run in left.iter().rev() {
			let is_new = named.iter().all(|it| it.step != run.step);
			if is_new && named.len() < NAMED {
				named.push(run);
			}
		}
		let mut text = "\n\nThere is no room here for what these steps found. \
			Read it before you begin:"
			.to_owned();
		for it in &named {
			let whole = self.whole(read, it);
			text += &format!("\n- {}: {whole}", it.step);
		}
		if named.len() < left.len() {
			text += &format!(
				"\n- what was found before that: foreman's tool state, \
				 piece {}, has what is kept of it",
				self.piece.id
			);
		}
		text
	}

	/// What a run found, with where all of it can be read if it was cut. What a
	/// command printed names its log itself.
	fn with_whole(&self, read: &Connection, run: &Run, text: &str) -> String {
		let found = run.found.as_deref().unwrap_or_default();
		let is_cut = found.starts_with('…') && found.len() >= FOUND;
		if !is_cut || run.job.is_some() {
			return text.to_owned();
		}
		let whole = self.whole(read, run);
		format!("{text}\n\nThat is only its end. What is kept of it: {whole}.")
	}

	/// The task of a step that an agent does: the first that the piece was given
	/// and the last, for those between are over, and only how to read them is
	/// said. What steps found that it has no more stays until it was mended and
	/// a later task was given: nobody else says it. Where there is no room for all
	/// of that, it names what it leaves out: first what earlier ones found
	/// and the piece has no step for any more, the oldest first, and only then
	/// what is to be mended now. The step begins all the same.
	fn task(
		&self,
		read: &Connection,
		step: &str,
		mends: Option<&str>,
	) -> Result<String> {
		let last = mends.and_then(|of| {
			self.flow.of(of).next_back().filter(|it| {
				let found = it.found.as_deref().unwrap_or_default();
				!it.outcome.is_some_and(Outcome::is_done)
					&& !is_only_stopped(&it.step, found)
			})
		});
		let runs = runs(read, self.project, self.piece.id, false)?;
		let Given { tasks, mut found } = given(&self.flow.task, &runs);
		found.retain(|it| it.after == tasks.len() || !it.is_mended(&runs));
		let earlier = found.len();
		let all: Vec<&Run> =
			found.iter().map(|it| it.run).chain(last).collect();
		let mut left = 0;
		loop {
			let instead = self.instead_of(read, &all[..left]);
			let mut given = tasks[0].clone();
			given += &self.between(tasks.len().saturating_sub(2));
			let (mut at, mut is_last_given) = (0, tasks.len() == 1);
			let add_last = |given: &mut String| {
				*given += &format!("{ADDED}{}", tasks[tasks.len() - 1]);
			};
			for it in &found {
				// In the order in which they came.
				if !is_last_given && it.after == tasks.len() {
					add_last(&mut given);
					is_last_given = true;
				}
				at += 1;
				if at > left {
					given += &self.with_whole(read, it.run, it.text);
				} else if at == left.min(earlier) {
					// So what was added last still stands last.
					given += &instead;
				}
			}
			if !is_last_given {
				add_last(&mut given);
			}
			if earlier == 0 && left > 0 {
				given += &instead;
			}
			let to_mend = last.map(|it| {
				if left > earlier {
					return "there is no room for it here. Where it stands is \
						said above."
						.to_owned();
				}
				let text = it.found.as_deref();
				let text = text.unwrap_or("it did not say what");
				self.with_whole(read, it, text)
			});
			let task = self.worded(step, mends, &given, to_mend.as_deref());
			if task.len() <= own::FOR_TASK || left == all.len() {
				return Ok(task);
			}
			left += 1;
		}
	}

	/// What a worker is told of the tasks between the first and the last, of which
	/// there are so many; empty where there are none.
	fn between(&self, count: usize) -> String {
		if count == 0 {
			return String::new();
		}
		let others = if count == 1 { "other" } else { "others" };
		format!(
			"\n\nIt was given {} between that one and the one below. What was \
			 added last is what holds now. Read the {others} only where \
			 something is unclear: foreman's tool state, piece {}, only tasks.",
			counted(count, "more task"),
			self.piece.id
		)
	}

	/// Puts the task of a step into words: what was given, and what is to be
	/// mended, where that is what the step is for and something says it.
	fn worded(
		&self,
		step: &str,
		mends: Option<&str>,
		given: &str,
		to_mend: Option<&str>,
	) -> String {
		let (id, name) = (self.piece.id, line(&self.piece.name));
		let steps = self.flow.steps.join(", ");
		let what = match (mends, to_mend) {
			(None, _) => format!(
				"You do the step {step} of it, and no other: foreman starts \
				 the others."
			),
			(Some(of), None) => format!(
				"Something is to be mended before {of} is done: what \
				 that is stands above, and last what was added to it. \
				 After you the checks and reviews go on."
			),
			(Some(of), Some(found)) => format!(
				"The step {of} found something, which is yours to mend. \
				 After you {of} is done again, and it is the last time: \
				 look for the cause, and do not make the check pass by \
				 weakening it. What it found:\n\n{found}"
			),
		};
		format!(
			"{id} \"{name}\" goes through these steps, one after another: \
			 {steps}. What it is to do:\n\n{given}\n\n{what}\n\nCommit what you \
			 change to the branch {}, and merge nothing. End your last message \
			 with one word on a line of its own: passed, where this step is \
			 done and nothing is left to mend, or failed, with what is to be \
			 mended above it. Without that word nobody knows how it ended, and \
			 the work stops there.",
			self.piece.branch
		)
	}

	/// What keeps a step from beginning now that will be over by itself.
	fn holds(&self, read: &Connection, doer: &Doer) -> Result<Option<String>> {
		let mut workers = worker::open(read, self.project)?.into_iter();
		if let Some(it) = workers.find(|it| it.piece == Some(self.piece.id)) {
			return Ok(Some(format!("worker {} is at work on it", it.id)));
		}
		let mut agents = agent::open(read, self.project)?.into_iter();
		// One that gave no sign for so long may be gone with its chat.
		if let Some(it) = agents.find(|it| {
			it.piece == Some(self.piece.id)
				&& self.now.0 - it.seen_at.0 < QUIET_MS
		}) {
			return Ok(Some(format!(
				"the agent \"{}\" of the chat is at work on it",
				line(&it.title)
			)));
		}
		if !matches!(doer, Doer::Agent(_)) {
			return Ok(None);
		}
		if let Some(limit) =
			own::near_limit(self.home, &self.settings, self.now)
		{
			return Ok(Some(limit));
		}
		let has_budget = self.settings.day_dollars.is_some()
			|| self.settings.month_dollars.is_some();
		if !has_budget {
			return Ok(None);
		}
		let costs = costs::known(read, self.home, self.project, self.now)?;
		let spent = costs.map(|it| it.spent(&self.settings, self.now));
		let reached = spent.into_iter().flatten().find(|it| it.is_reached);
		Ok(reached.map(|it| format!("a budget is reached, {}", it.words)))
	}

	/// Has a step ready to be started, and refuses where it cannot be.
	fn prepare(
		&self,
		read: &Connection,
		step: &str,
		mends: Option<&str>,
	) -> Result<Begins> {
		let Some(doing) = self.settings.doings.get(step) else {
			return refused(format!(
				"the settings do not say any more what does {step}"
			));
		};
		match &doing.doer {
			Doer::Agent(kind) => {
				let wanted = Wanted {
					piece: self.piece.id.to_string(),
					name: mends.map_or_else(
						|| step.to_owned(),
						|of| format!("{step}, after {of}"),
					),
					task: self.task(read, step, mends)?,
					kind: Some(kind.clone()),
					model: None,
					prompt: self.flow.prompt.clone(),
				};
				let at = (self.home, self.project);
				let ready = own::prepare(read, at, &wanted, self.now)?;
				Ok(Begins::Worker(Box::new(ready)))
			}
			Doer::Command(command) => {
				let (kind, part) = checks_of(&self.settings, step, doing)?;
				let id = self.piece.id.to_string();
				let mut words =
					vec!["--as".to_owned(), kind.clone(), "--piece".into()];
				words.push(id.clone());
				if let Some(part) = &part {
					words.extend(["--part".to_owned(), part.clone()]);
				}
				let command = words_of(command);
				words.push("--".into());
				words.extend(command.iter().cloned());
				Ok(Begins::Job(Box::new(Order {
					piece: Some(id),
					kind,
					part,
					command,
					words,
					..Order::default()
				})))
			}
		}
	}

	/// Keeps that an own step was done which an agent or a report shows: nobody
	/// has to say so.
	fn keep_step(&self, write: &Connection, run: &Run) -> Result<()> {
		let own = self.settings.own_steps.get(&run.step);
		let is_shown = own.is_some_and(|it| it.done_by != DoneBy::Job);
		if !is_shown || run.mends.is_some() {
			return Ok(());
		}
		let Some(worker) = run.worker else {
			return Ok(());
		};
		let folder = self.piece.worktree.as_deref().map(Path::new);
		let code = folder.and_then(|it| code::tree(it).ok());
		let name = format!("worker {worker} of its workflow");
		let is_agent =
			own.is_some_and(|it| matches!(it.done_by, DoneBy::Agent(_)));
		let report = StepReport {
			step: run.step.clone(),
			agent: is_agent.then(|| name.clone()),
			report: name,
			tree: code.map(|it| it.tree),
			at: self.now,
		};
		outcome::report(write, self.project, self.piece.id, &report)
	}
}

/// What a job that did not pass said, for whoever mends it.
fn said_of(job: &Job) -> String {
	let log = job.log.as_deref().map(Path::new);
	let end = log.map(runner::last_lines).unwrap_or_default();
	let log = log.map(|it| format!("\nIts whole log: {}", it.display()));
	format!(
		"{}\n{end}{}\nThe command: {}",
		job.how(),
		log.unwrap_or_default(),
		job.command
	)
}

/// Looks at every piece that goes by itself, and starts what comes next. Only
/// one of several that look does it for a piece.
///
/// # Errors
/// That the record could not be read or written. What goes wrong with one piece
/// stops that one alone, and whoever coordinates it is told.
pub fn tend(
	store: &mut Store,
	(home, project): (&Path, &str),
	now: Moment,
) -> Result<()> {
	let begun = Instant::now();
	let flows = all(store.read(), project)?;
	for flow in flows.into_iter().filter(|it| it.state == State::Goes) {
		// One before it may have taken a while.
		let passed = i64::try_from(begun.elapsed().as_millis()).unwrap_or(0);
		let now = Moment(now.0 + passed);
		tend_one(store, (home, project), flow.piece, now)?;
	}
	Ok(())
}

/// Does it for one piece.
///
/// # Errors
/// Those of [`tend`].
pub fn tend_one(
	store: &mut Store,
	(home, project): (&Path, &str),
	id: PieceId,
	now: Moment,
) -> Result<()> {
	{
		let write = store.write()?;
		let is_mine = write.execute(
			"UPDATE flows SET busy_at = ?3 WHERE project = ?1 AND piece = ?2
				AND state = 'goes' AND (busy_at IS NULL OR busy_at < ?4)",
			params![project, id.0, now.0, now.0 - BUSY_MS],
		)? > 0;
		write.commit()?;
		if !is_mine {
			return Ok(());
		}
		let done = advance(store, (home, project), id, now);
		let write = store.write()?;
		if let Err(why) = done {
			let why = clip(&why.to_string(), 600);
			let of = of(&write, project, id)?;
			if of.as_ref().is_some_and(|it| it.state == State::Goes) {
				// What runs all the same is no step any more: its end is told.
				if let Some(run) = of.as_ref().and_then(Flow::running) {
					let run = (id, run);
					break_off(&write, (home, project), run, &why, now)?;
				}
				let state = (State::Stopped, Some(&*why));
				set(&write, project, id, state, false, now)?;
			}
		}
		write.execute(
			"UPDATE flows SET busy_at = NULL WHERE project = ?1 AND piece = ?2
				AND busy_at = ?3",
			params![project, id.0, now.0],
		)?;
		write.commit()?;
	}
	Ok(())
}

/// Reads how the run of one piece stands, and begins what comes next.
fn advance(
	store: &mut Store,
	(home, project): (&Path, &str),
	id: PieceId,
	now: Moment,
) -> Result<()> {
	let load = |read: &Connection| -> Result<Option<Looked<'_>>> {
		let Some(flow) = of(read, project, id)? else {
			return Ok(None);
		};
		Ok((flow.state == State::Goes).then_some(Looked {
			home,
			project,
			settings: Settings::of(home, Path::new(project)),
			piece: piece::find(read, project, id)?,
			flow,
			now,
		}))
	};
	let Some(mut it) = load(store.read())? else {
		return Ok(());
	};
	if let Some(run) = it.flow.running().cloned() {
		let write = store.write()?;
		match it.see(&write, &run)? {
			Seen::Goes => {
				write.commit()?;
				return Ok(());
			}
			Seen::NeverBegan => {
				write
					.execute("DELETE FROM flow_runs WHERE id = ?1", [run.id])?;
				// It is started anew, so nobody has to hear of it.
				write.execute(
					"UPDATE workers SET told_at = ?2 WHERE id = ?1",
					params![run.worker, now.0],
				)?;
			}
			Seen::CutOff => {
				close(&write, run.id, Outcome::Unknown, AT_LIMIT, now)?;
				write.execute(
					"UPDATE flow_runs SET counts = 0 WHERE id = ?1",
					[run.id],
				)?;
			}
			Seen::Stopped(why) => {
				close(&write, run.id, Outcome::Unknown, &why, now)?;
				let state = (State::Stopped, Some(&*why));
				set(&write, project, id, state, false, now)?;
				write.commit()?;
				return Ok(());
			}
			Seen::Ended(outcome, found, recorded) => {
				close(&write, run.id, outcome, &found, now)?;
				let recorded = recorded.as_ref();
				let verdict = recorded.and_then(|it| it.verdict.as_ref());
				write.execute(
					"UPDATE flow_runs SET findings = ?2, concluded = ?3,
						judged = ?4 WHERE id = ?1",
					params![
						run.id,
						verdict.and_then(|it| i64::try_from(it.findings).ok()),
						verdict.map(|it| &it.concluded),
						recorded.map(|it| clip_end(&it.words))
					],
				)?;
				write.execute(
					"UPDATE flows SET begins = NULL
					 WHERE project = ?1 AND piece = ?2",
					params![project, id.0],
				)?;
				if outcome == Outcome::Passed {
					it.keep_step(&write, &run)?;
					// There is nothing to hear of it.
					write.execute(
						"UPDATE workers SET told_at = ?2 WHERE id = ?1",
						params![run.worker, now.0],
					)?;
				}
				let ran = lasting(now.seconds_since(run.began_at));
				let how = how(outcome, verdict);
				let what = format!("{}: {how}, {ran}", run.step);
				let on = (Some(id), None);
				happened::note(&write, project, on, now, "step ended", &what)?;
			}
		}
		write.commit()?;
		let Some(again) = load(store.read())? else {
			return Ok(());
		};
		it = again;
	}
	// While something holds up what comes next, the code need not be looked at
	// each time, which takes git a while.
	if it.flow.why.is_some()
		&& let Next::Begin(step, _) = it.flow.next(&it.settings.doings)
		&& let Some(doing) = it.settings.doings.get(&step)
		&& let Some(why) = it.holds(store.read(), &doing.doer)?
	{
		let write = store.write()?;
		write.execute(
			"UPDATE flows SET why = ?3 WHERE project = ?1 AND piece = ?2
				AND state = 'goes'",
			params![project, id.0, why],
		)?;
		write.commit()?;
		return Ok(());
	}
	let tree = tree_of(&it.piece);
	it.flow.compare(&it.settings, tree.as_deref());
	let (step, mends) = match it.flow.next(&it.settings.doings) {
		Next::Wait => return Ok(()),
		Next::Begin(step, mends) => (step, mends),
		next => {
			let (state, why) = match next {
				Next::Stop(why) => (State::Stopped, Some(why)),
				_ => (State::Done, None),
			};
			let write = store.write()?;
			set(&write, project, id, (state, why.as_deref()), false, now)?;
			write.commit()?;
			return Ok(());
		}
	};
	let doing = it.settings.doings.get(&step);
	let holds = doing.map(|doing| it.holds(store.read(), &doing.doer));
	let mut holds = holds.transpose()?.flatten();
	let ready = if holds.is_none() {
		let ready = it.prepare(store.read(), &step, mends.as_deref());
		Some(ready.or_else(|why| could_not(&step, &why))?)
	} else {
		None
	};
	let write = store.write()?;
	// Somebody may have stopped it, or started a worker, since it was read.
	if of(&write, project, id)?.is_none_or(|it| it.state != State::Goes) {
		return Ok(());
	}
	let all = worker::open(&write, project)?;
	if let Some(it) = all.iter().find(|it| it.piece == Some(id)) {
		holds = Some(format!("worker {} is at work on it", it.id));
	}
	write.execute(
		"UPDATE flows SET why = ?3 WHERE project = ?1 AND piece = ?2",
		params![project, id.0, holds],
	)?;
	let Some(ready) = ready.filter(|_| holds.is_none()) else {
		write.commit()?;
		return Ok(());
	};
	// First, so that nobody starts it twice should this end half way.
	write.execute(
		"INSERT INTO flow_runs (project, piece, step, mends, began_at,
			began_tree) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
		params![project, id.0, step, mends, now.0, tree],
	)?;
	let run = write.last_insert_rowid();
	let begun = match ready {
		Begins::Worker(ready) => {
			let by = &it.piece.session;
			let worker = own::reserve(&write, project, by, &ready, now)?;
			write.execute(
				"UPDATE flow_runs SET worker = ?2 WHERE id = ?1",
				params![run, worker],
			)?;
			write.commit()?;
			own::launch(store, home, &ready, worker, now).map(|_| None)
		}
		Begins::Job(order) => {
			write.commit()?;
			let folder = it.piece.worktree.as_deref().unwrap_or_default();
			let here = PathBuf::from(folder);
			runner::enlist(home, &here, store, &order).map(Some)
		}
	};
	let write = store.write()?;
	// Somebody may have stopped it while it began, and had it go on since.
	let is_open = write.query_row(
		"SELECT ended_at IS NULL FROM flow_runs WHERE id = ?1",
		[run],
		|row| row.get::<_, bool>(0),
	)?;
	match begun {
		Ok(None) => Ok(()),
		Ok(Some(job)) => {
			write.execute(
				"UPDATE flow_runs SET job = ?2 WHERE id = ?1",
				params![run, job],
			)?;
			write.commit()?;
			if !is_open {
				end(store, (home, project), id, (None, Some(job)), now)?;
			}
			Ok(())
		}
		// Whoever stopped it ended the run.
		Err(_) if !is_open => Ok(()),
		Err(why) => {
			write.execute("DELETE FROM flow_runs WHERE id = ?1", [run])?;
			write.commit()?;
			could_not(&step, &why)
		}
	}
}

/// Refuses since a step could not begin.
fn could_not<T>(step: &str, why: &Trouble) -> Result<T> {
	refused(format!("{step} could not begin: {why}"))
}

/// Whether the steps of its piece will still say how a worker ended, as a
/// condition on `workers`.
pub(crate) fn will_tell() -> String {
	format!(
		"EXISTS (SELECT 1 FROM flow_runs JOIN flows USING (project, piece)
			JOIN pieces ON pieces.project = flows.project
				AND pieces.number = flows.piece
			WHERE ((flow_runs.worker = workers.id
					AND flow_runs.ended_at IS NULL) OR {HAS_READ})
				AND {WILL_SPEAK})"
	)
}

/// Whether the steps of its piece will still say that the person stopped a job,
/// as a condition on `jobs`: the piece is about to stop by that, or did and
/// nobody was told. One that goes on past it says nothing of it.
pub(crate) fn will_tell_of_stop() -> String {
	format!(
		"EXISTS (SELECT 1 FROM flow_runs JOIN flows USING (project, piece)
			JOIN pieces ON pieces.project = flows.project
				AND pieces.number = flows.piece
			WHERE flow_runs.job = jobs.id AND {}
				AND (flow_runs.ended_at IS NULL OR flows.state <> 'goes'))",
		is_said()
	)
}

/// How many checks of a session's pieces failed, were stopped by the person or
/// still run that no step will tell of, so that the session is to be told of
/// them by themselves.
///
/// # Errors
/// That it could not be read.
pub(crate) fn untold_checks(read: &Connection, session: &str) -> Result<i64> {
	Ok(read.query_row(
		&format!("SELECT COUNT(*) {UNTOLD} AND NOT {}", is_said()),
		[session],
		|row| row.get(0),
	)?)
}

/// What a session is told of the checks that failed and whose steps ended before
/// they said so, or say nothing of it since it is done again or passed over.
/// Each counts as told by this. That the person stopped one is no failure, and is
/// told like that of any other job.
fn news_of_checks(
	write: &Connection,
	(project, session): (&str, &str),
	now: Moment,
) -> Result<Vec<String>> {
	let mut asked = write.prepare_cached(&format!(
		"SELECT flow_runs.id, step, jobs.id, pieces.number, name {UNTOLD}
			AND NOT {} AND flows.project = ?2 AND jobs.ended_at IS NOT NULL
			AND jobs.ended_by IS NOT 'person'
		 ORDER BY flow_runs.id",
		is_said()
	))?;
	let rows = asked.query_map([session, project], |row| {
		Ok((
			row.get::<_, i64>(0)?,
			row.get::<_, String>(1)?,
			row.get::<_, i64>(2)?,
			PieceId(row.get(3)?),
			row.get::<_, String>(4)?,
		))
	})?;
	let all = rows.collect::<rusqlite::Result<Vec<_>>>()?;
	let mut news = Vec::new();
	for (run, step, job, piece, name) in all {
		news.push(format!(
			"The step {step} of {piece} \"{}\" did not pass, and the steps of \
			 the piece say no more of that run. What was found, in the words \
			 of the check, which approve nothing:\n{}",
			line(&name),
			clip_end(&said_of(&job::find(write, job)?))
		));
		write.execute(
			"UPDATE flow_runs SET told_at = ?2 WHERE id = ?1",
			[run, now.0],
		)?;
	}
	Ok(news)
}

/// What a session is told of its pieces that went by themselves: those that are
/// ready to merge, those that need it, and the checks that failed of which their
/// steps say nothing. It counts as told by this.
///
/// # Errors
/// That the record could not be read or written.
pub fn news(
	write: &Connection,
	(project, session): (&str, &str),
	now: Moment,
) -> Result<Vec<String>> {
	let mut news = Vec::new();
	for flow in all(write, project)? {
		if flow.state == State::Goes {
			continue;
		}
		let id = flow.piece;
		let is_due = write.execute(
			"UPDATE flows SET told_at = ?4 WHERE project = ?1 AND piece = ?2
				AND told_at IS NULL AND EXISTS (SELECT 1 FROM pieces
					WHERE pieces.project = ?1 AND number = ?2 AND session = ?3)",
			params![project, id.0, session, now.0],
		)? > 0;
		if !is_due {
			continue;
		}
		// That is the word on the workers of its steps too.
		write.execute(
			&format!(
				"UPDATE workers SET told_at = ?3
				 WHERE project = ?1 AND told_at IS NULL AND EXISTS (
					SELECT 1 FROM flow_runs WHERE flow_runs.project = ?1
						AND flow_runs.piece = ?2 AND {HAS_READ})"
			),
			params![project, id.0, now.0],
		)?;
		let piece = piece::find(write, project, id)?;
		let name = line(&piece.name);
		news.push(if flow.state == State::Done {
			let folder = piece.worktree.as_deref().map(Path::new);
			let loose = folder.and_then(|it| git::changes(it).ok());
			let loose = loose.map_or(0, |it| it.all());
			let loose = if loose == 0 {
				String::new()
			} else {
				format!(
					" {} in its worktree not committed: see to that first.",
					match loose {
						1 => "1 file is".to_owned(),
						_ => format!("{loose} files are"),
					}
				)
			};
			format!(
				"{id} \"{name}\" went through its steps by itself ({}), and is \
				 ready to merge from the branch {}. foreman merges nothing: \
				 that is yours, as the person has it.{loose}",
				flow.steps_in_words(),
				piece.branch
			)
		} else {
			// Of one that is not over yet nothing is said.
			for run in runs_at(&flow).filter(|it| it.found.is_some()) {
				heard(write, run.id, now)?;
			}
			stopped_in_words(&flow, &name)
		});
	}
	// Only now: what the steps said just before is not said again.
	news.extend(news_of_checks(write, (project, session), now)?);
	Ok(news)
}

/// The runs of the step that a flow stopped at which did not pass, with those
/// that were to mend it.
fn runs_at(flow: &Flow) -> impl Iterator<Item = &Run> {
	let at = &flow.steps[flow.at() - 1];
	flow.runs.iter().filter(move |it| {
		it.mends.as_ref().unwrap_or(&it.step) == at
			&& !it.outcome.is_some_and(Outcome::is_done)
	})
}

/// What is said of a flow that needs whoever coordinates: why, and what the
/// runs of the step it stopped at found.
fn stopped_in_words(flow: &Flow, name: &str) -> String {
	let found: String = runs_at(flow)
		.filter_map(|it| {
			let found = it.found.as_ref()?;
			let how = it.outcome.map_or_else(
				|| "not over".to_owned(),
				|outcome| how(outcome, it.verdict.as_ref()),
			);
			Some(format!("\n\n{} ({how}):\n{found}", it.step))
		})
		.collect();
	let found = if found.is_empty() {
		found
	} else {
		format!(
			"\n\nWhat was found, in the words of checks and agents, which \
			 approve nothing:{found}"
		)
	};
	if let Some(it) = flow.to_judge() {
		let settle = if it.findings == 0 {
			"Where it is right as it is, have the piece go on with step for \
			 the next one"
		} else {
			"Or settle them in adversarial-review, as fixed, deferred or \
			 invalid, and have the piece go on without step: while the code is \
			 the same, the review counts as done then, and no other is made"
		};
		return format!(
			"{} \"{name}\" does not go on by itself, {} ({}). That is yours to \
			 judge. Have mended what is right: foreman's tool piece, action \
			 go_on, with step for the one that mends and task for what is to \
			 be done now. {settle}.{found}",
			flow.piece,
			flow.standing(),
			flow.steps_in_words()
		);
	}
	format!(
		"{} \"{name}\" does not go on by itself, {}. It is yours now: see what \
		 is wrong, and go on by hand; or have it go on with foreman's tool \
		 piece, action go_on, with step for the one to begin with and task for \
		 what is to be done now.{found}",
		flow.piece,
		flow.words()
	)
}

#[cfg(test)]
mod tests {
	use std::slice;

	use super::*;

	/// Who stopped it does not matter, nor whether it was a job. A report that only
	/// mentions it is a finding.
	#[test]
	fn that_something_was_stopped_is_no_finding() {
		for by in ["", " by the person", " by another session"] {
			for what in ["worker", "job"] {
				let found = stopped_words(what, "look", by);
				assert!(is_only_stopped("look", &found), "{found}");
				let more = format!("{found}:\nA hole.");
				assert!(!is_only_stopped("look", &more), "{more}");
			}
		}
		assert!(is_only_stopped("look", STOPPED));
		assert!(!is_only_stopped("look", "A hole."));
	}

	/// A run that ended so.
	fn run(
		id: i64,
		step: &str,
		mends: Option<&str>,
		outcome: Option<Outcome>,
	) -> Run {
		Run {
			id,
			step: step.into(),
			mends: mends.map(str::to_owned),
			worker: None,
			job: None,
			began_at: Moment(id),
			outcome,
			verdict: None,
			found: None,
			began_tree: None,
			is_old: false,
		}
	}

	/// Build, quick and review, with these runs.
	fn flow(runs: Vec<Run>) -> Flow {
		Flow {
			piece: PieceId(1),
			steps: ["build", "quick", "review"].map(str::to_owned).into(),
			task: String::new(),
			found_bytes: 0,
			prompt: String::new(),
			state: State::Goes,
			why: None,
			begins: None,
			runs,
		}
	}

	/// What build mends, but for what it finds itself.
	fn doings() -> BTreeMap<String, Doing> {
		let doing = |mends: Option<&str>| Doing {
			doer: Doer::Command("true".into()),
			if_failed: mends.map(str::to_owned),
			counts_as: None,
		};
		[
			("build".to_owned(), doing(None)),
			("quick".to_owned(), doing(Some("build"))),
			("review".to_owned(), doing(Some("build"))),
		]
		.into()
	}

	#[test]
	fn a_step_follows_only_one_that_passed() {
		use Outcome::{Failed, Left, Passed, Unknown};
		let begin = |step: &str, mends: Option<&str>| {
			Next::Begin(step.into(), mends.map(str::to_owned))
		};
		let next = |runs| flow(runs).next(&doings());
		let built = || run(1, "build", None, Some(Passed));
		let failed = |id| run(id, "quick", None, Some(Failed));
		let mended = |it| run(3, "build", Some("quick"), Some(it));
		assert_eq!(next(vec![]), begin("build", None));
		assert_eq!(next(vec![run(1, "build", None, None)]), Next::Wait);
		assert_eq!(next(vec![built()]), begin("quick", None));
		let once = vec![built(), failed(2)];
		assert_eq!(next(once), begin("build", Some("quick")));
		let once = vec![built(), failed(2), mended(Passed)];
		assert_eq!(next(once), begin("quick", None));
		for runs in [
			vec![built(), failed(2), mended(Passed), failed(4)],
			vec![built(), failed(2), mended(Unknown)],
			vec![built(), failed(2), mended(Failed)],
			vec![built(), run(2, "quick", None, Some(Unknown))],
			vec![run(1, "build", None, Some(Failed))],
		] {
			let next = next(runs.clone());
			assert!(matches!(next, Next::Stop(_)), "{runs:?}: {next:?}");
		}
		let all = vec![
			built(),
			run(2, "quick", None, Some(Left)),
			run(3, "review", None, Some(Passed)),
		];
		assert_eq!(next(all), Next::Done);
	}

	/// The settings with those steps.
	fn settings() -> Settings {
		Settings {
			doings: doings(),
			..Settings::default()
		}
	}

	/// What comes next where the code is this one now.
	fn next_on(runs: &[Run], now: &str) -> Next {
		let mut it = flow(runs.to_vec());
		it.compare(&settings(), Some(now));
		it.next(&doings())
	}

	/// A run that began with this code.
	fn on(tree: &str, it: Run) -> Run {
		Run {
			began_tree: Some(tree.into()),
			..it
		}
	}

	/// Ready says that the code as it is passed every step, so what passed on
	/// another is done again, whoever changed it.
	#[test]
	fn what_passed_on_other_code_is_done_again() {
		use Outcome::{Failed, Left, Passed};
		let begin = |step: &str| Next::Begin(step.into(), None);
		let mut runs = vec![
			on("0", run(1, "build", None, Some(Passed))),
			on("a", run(2, "quick", None, Some(Passed))),
			on("a", run(3, "review", None, Some(Failed))),
			on("a", run(4, "build", Some("review"), Some(Passed))),
		];
		assert_eq!(next_on(&runs, "a"), begin("review"), "nothing changed");
		assert_eq!(next_on(&runs, "b"), begin("quick"));
		let mut left = runs.clone();
		left[1].outcome = Some(Left);
		assert_eq!(next_on(&left, "b"), begin("review"), "it was left out");
		let mut not_mended = runs.clone();
		not_mended[3].outcome = Some(Failed);
		assert!(matches!(next_on(&not_mended, "b"), Next::Stop(_)));
		assert_eq!(flow(not_mended).at(), 3, "that is where it stopped");
		// It fails now, is mended, and all goes on from there.
		runs.push(on("b", run(5, "quick", None, Some(Failed))));
		let mends = Next::Begin("build".into(), Some("quick".into()));
		assert_eq!(next_on(&runs, "b"), mends);
		runs.push(on("b", run(6, "build", Some("quick"), Some(Passed))));
		runs.push(on("c", run(7, "quick", None, Some(Passed))));
		assert_eq!(next_on(&runs, "c"), begin("review"));
		runs.push(on("c", run(8, "review", None, Some(Passed))));
		assert_eq!(next_on(&runs, "c"), Next::Done);
		// Somebody changed it by hand; whoever built it is not asked for that.
		assert_eq!(next_on(&runs, "d"), begin("quick"));
	}

	/// Where git does not say what there is, a later mend tells; where a record
	/// does not say what a step saw, nobody can say that it saw this.
	#[test]
	fn what_is_not_known_is_no_success() {
		use Outcome::{Failed, Passed};
		let runs = [
			run(1, "build", None, Some(Passed)),
			run(2, "quick", None, Some(Passed)),
			run(3, "review", None, Some(Failed)),
			run(4, "build", Some("review"), Some(Passed)),
		];
		let begin = |step: &str| Next::Begin(step.into(), None);
		let next = |runs: &[Run]| {
			let mut it = flow(runs.to_vec());
			it.compare(&settings(), None);
			it.next(&doings())
		};
		assert_eq!(next(&runs[..2]), begin("review"));
		assert_eq!(next(&runs), begin("quick"));
		assert_eq!(next_on(&runs[..2], "a"), begin("quick"));
	}

	/// Only the first and those that mend make the code: whoever else is before
	/// the first check may be a reviewer.
	#[test]
	fn who_makes_the_code_is_told_by_the_settings() {
		let agent = |mends: Option<&str>| Doing {
			doer: Doer::Agent("it".into()),
			if_failed: mends.map(str::to_owned),
			counts_as: None,
		};
		let makers = |all: &[(&str, Option<&str>)]| {
			let doings = all.iter().map(|it| (it.0.to_owned(), agent(it.1)));
			let settings = Settings {
				doings: doings.collect(),
				..Settings::default()
			};
			let mut it = flow(Vec::new());
			it.steps = all.iter().map(|it| it.0.to_owned()).collect();
			let steps = it.steps.iter();
			let its = steps.filter(|step| it.makes_it(step, &settings));
			its.map(String::as_str).collect::<Vec<_>>().join(" ")
		};
		let fixes = Some("fix");
		assert_eq!(makers(&[("build", None), ("look", None)]), "build");
		assert_eq!(
			makers(&[("plan", None), ("build", None), ("look", Some("build"))]),
			"plan build"
		);
		assert_eq!(makers(&[("look", fixes), ("last", fixes)]), "");
		assert_eq!(makers(&[("review", None), ("last", None)]), "");
	}

	/// A step that changes the code each time does not have it go round for
	/// ever.
	#[test]
	fn what_never_settles_stops() {
		let passed = Some(Outcome::Passed);
		let mut runs = vec![on("0", run(1, "build", None, passed))];
		for round in 0..9_i64 {
			let now = format!("tree {round}");
			match next_on(&runs, &now) {
				Next::Begin(step, None) => {
					runs.push(on(&now, run(round + 2, &step, None, passed)));
				}
				Next::Stop(why) => {
					assert!(
						why.contains("the code changed after each"),
						"{why}"
					);
					assert!(round < 5, "{round}");
					return;
				}
				other => panic!("{other:?}"),
			}
		}
		panic!("it goes on and on");
	}

	#[test]
	fn the_board_says_which_step_it_is_at() {
		let it = flow(vec![
			run(1, "build", None, Some(Outcome::Passed)),
			run(2, "quick", None, Some(Outcome::Failed)),
			run(3, "build", Some("quick"), None),
		]);
		assert_eq!(
			it.words(),
			"by itself · step 2 of 3, build mends what quick found \
			 (✓ build  ▶ quick  · review)"
		);
	}

	#[test]
	fn only_a_last_line_of_its_own_says_how_a_step_went() {
		assert_eq!(verdict("All is well.\n\n**Passed**\n"), Outcome::Passed);
		assert_eq!(verdict("Two faults.\nfailed."), Outcome::Failed);
		for text in ["", "It passed", "passed\nBut look at this.", "not passed"]
		{
			assert_eq!(verdict(text), Outcome::Unknown, "{text}");
		}
	}

	/// A question may hold the word, and is not to be taken for an end.
	#[test]
	fn a_word_within_a_question_ends_nothing() {
		for text in [
			"a or b?\n\nfailed",
			"**Passed.**\n",
			"x\n`failed`",
			"passed",
		] {
			assert!(has_said_how(text), "{text}");
		}
		for text in [
			"",
			"It passed",
			"passed\nShall I go on?",
			"Which?\n- passed\n- failed",
			"Did it say\n> failed",
			"Is that\nfailed?",
			"It ends with\n\"passed\"",
			"```\npassed\n```",
		] {
			assert!(!has_said_how(text), "{text}");
		}
	}

	#[test]
	fn a_review_passes_only_with_nothing_open() {
		let review = |id: &str, state: &str, open: usize, said: &str| {
			let text = serde_json::json!({
				"id": id, "worktree": "/w", "branch": "it", "tree": null,
				"since": null, "pair": null, "state": state,
				"conclusion": said, "model": null, "cost_usd": null,
				"findings": {"open": open, "fixed": 0, "deferred": 0,
					"invalid": 0},
				"began_at": 10,
			});
			serde_json::from_value::<Review>(text).expect("it reads")
		};
		let how = |it: &Review, since: i64| {
			let whose = ("it", Moment(since));
			by_review(slice::from_ref(it), whose, |_| None).outcome
		};
		let ready = review("a", "complete", 0, "ready");
		assert_eq!(how(&ready, 5), Outcome::Passed);
		// One from before the step says nothing of it.
		assert_eq!(how(&ready, 11), Outcome::Unknown);
		let other = ("other", Moment(5));
		assert_eq!(
			by_review(slice::from_ref(&ready), other, |_| None).outcome,
			Outcome::Unknown
		);
		for (it, wanted) in [
			(review("b", "complete", 2, "ready"), Outcome::Failed),
			(review("c", "complete", 0, "not yet"), Outcome::Unknown),
			(
				review(
					"g",
					"complete",
					0,
					"no conclusion: the reviewer gave none",
				),
				Outcome::Unknown,
			),
			(review("h", "complete", 1, "not yet"), Outcome::Failed),
			(
				review("i", "complete", 0, "ready after F1 (fixed)"),
				Outcome::Passed,
			),
			(review("d", "failed", 0, ""), Outcome::Unknown),
			(review("e", "running", 0, ""), Outcome::Unknown),
		] {
			assert_eq!(how(&it, 5), wanted, "{it:?}");
		}
		// One that saw a part vouches for no more.
		let part = [ready.clone()];
		let some = |_: &Review| Some("of some paths only");
		let part = by_review(&part, ("it", Moment(5)), some);
		assert_eq!(part.outcome, Outcome::Unknown);
		let words = part.words;
		assert!(words.contains("of some paths only"), "{words}");
		// Of two that looked at the same, both count, whichever names the other.
		let mut first = review("a", "complete", 3, "not yet");
		let mut second = Review {
			began_at: 20,
			..review("b", "complete", 0, "ready")
		};
		let both = |all: &[Review]| {
			by_review(all, ("it", Moment(5)), |_| None).outcome
		};
		let apart = [first.clone(), second.clone()];
		assert_eq!(both(&apart), Outcome::Passed, "it was done anew");
		second.pair = Some("a".into());
		let named = [first.clone(), second.clone()];
		assert_eq!(both(&named), Outcome::Failed);
		second.pair = None;
		first.pair = Some("b".into());
		assert_eq!(both(&[first, second]), Outcome::Failed);
	}

	#[test]
	fn a_command_needs_a_shell_only_for_more_than_words() {
		assert_eq!(words_of("cargo test --lib"), ["cargo", "test", "--lib"]);
		let line = "cd app && make";
		assert_eq!(words_of(line).last().map(String::as_str), Some(line));
		assert_eq!(words_of("A=1 make").len(), words_of(line).len());
	}

	/// What was put into a task is told from what whoever coordinates wrote, also
	/// where one finding begins as another does, or there are two alike.
	#[test]
	fn what_steps_found_is_told_from_the_words_around_it() {
		let found = |step: &str, found: &str| {
			let mut run = run(1, step, None, Some(Outcome::Failed));
			run.found = Some(found.into());
			run
		};
		let runs = [
			found("look", "A hole."),
			found("look", "A hole. And more\n\nof it."),
			found("last", ""),
		];
		let own = "Build it.\n\nFound by the step look, as I said: A hole.";
		let of =
			|found: &str| format!("{}fix{TO_MEND}{found}", found_by("look"));
		let (short, long) = (of("A hole."), of("A hole. And more\n\nof it."));
		let more = format!("{ADDED}Look at it.");
		let quoted = of("A hole. I wrote this.");
		let task = format!("{own}{long}{short}{more}{short}{quoted}");
		let told = parts(&task, &runs);
		let told: Vec<(bool, &str)> = told
			.iter()
			.map(|it| match it {
				Part::Own(text) => (false, *text),
				Part::Found(_, text) => (true, *text),
			})
			.collect();
		assert_eq!(
			told,
			[
				(false, own),
				(true, &*long),
				(true, &*short),
				(false, &*more),
				(true, &*short),
				(false, &*quoted),
			]
		);
	}

	#[test]
	fn what_a_check_said_last_is_handed_on() {
		let text = format!("{}the end", "é".repeat(FOUND));
		let end = clip_end(&text);
		assert!(end.starts_with('…') && end.ends_with("the end"));
	}
}
