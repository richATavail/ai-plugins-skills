//! Which of a piece's steps are done, by the results there are.
//!
//! Nobody says that a step is done, but for those of the settings that nothing
//! shows, which are told apart. It is, when there is a result for the
//! code as it is now; when the code has changed since, the result is older by
//! the files that differ, and what that means is for the orchestrator to say.

use std::{collections::BTreeMap, path::Path};

use rusqlite::{Connection, OptionalExtension, params};

use crate::{
	agent::Agent,
	code::{self, Code, Compared},
	git,
	job::{Job, JobKind, RanOn},
	kind::{DoneBy, OwnStep, Step},
	link::reviews::Review,
	piece::{Piece, PieceId, Subject},
	text::{Moment, line},
	trouble::{Result, refused},
};

/// How a step stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepState {
	/// Nothing was run or reviewed.
	Missing,
	/// The piece does without it, for this reason.
	LeftOut(String),
	/// It is under way since then.
	Running(Moment),
	/// It passed, on the code as it is now.
	Passed,
	/// It passed on earlier code.
	Older {
		/// The files that differ.
		files: Vec<String>,
		/// Why it still holds, as the orchestrator said.
		holds: Option<String>,
		/// The folder it ran in, where that is another than the one it is for:
		/// nothing need have changed since then.
		ran_in: Option<String>,
	},
	/// It passed, on code that cannot be compared any more, or was never
	/// told, for this reason.
	Unknown(&'static str),
	/// It failed, or was ended.
	Failed(String),
}

impl StepState {
	/// How much is still wanting, by which the worst of several parts is
	/// taken.
	const fn lack(&self) -> u8 {
		match self {
			Self::Passed | Self::LeftOut(_) => 0,
			Self::Older { holds: Some(_), .. } => 1,
			Self::Older { .. } => 2,
			Self::Unknown(_) => 3,
			Self::Missing => 4,
			Self::Running(_) => 5,
			Self::Failed(_) => 6,
		}
	}
}

/// A step of a piece, with its parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepLine {
	/// Which step.
	pub step: Step,
	/// How it stands; with parts, how the one stands that wants most.
	pub state: StepState,
	/// Its parts by name, where it has any.
	pub parts: Vec<(String, StepState)>,
	/// The report by which its session said that it is done: nobody saw it.
	pub said: Option<String>,
}

impl StepLine {
	/// A step without parts, which stands so.
	#[must_use]
	pub const fn whole(step: Step, state: StepState) -> Self {
		Self {
			step,
			state,
			parts: Vec::new(),
			said: None,
		}
	}
}

/// That an own step of a piece was done, which no job shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepReport {
	/// The step, by name.
	pub step: String,
	/// What the agent was called that did it; `None` where the session said it.
	pub agent: Option<String>,
	/// The report that the session named.
	pub report: String,
	/// The code that was there then, where git could tell it.
	pub tree: Option<String>,
	/// When.
	pub at: Moment,
}

/// The reports on own steps of a piece, the newest first.
///
/// # Errors
/// That they could not be read.
pub fn reports(
	read: &Connection,
	project: &str,
	piece: PieceId,
) -> Result<Vec<StepReport>> {
	let mut asked = read.prepare_cached(
		"SELECT step, agent, report, tree, at FROM step_reports
		 WHERE project = ?1 AND piece = ?2 ORDER BY id DESC",
	)?;
	let rows = asked.query_map(params![project, piece.0], |row| {
		Ok(StepReport {
			step: row.get(0)?,
			agent: row.get(1)?,
			report: row.get(2)?,
			tree: row.get(3)?,
			at: Moment(row.get(4)?),
		})
	})?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Records that an own step of a piece was done.
///
/// # Errors
/// That it could not be written.
pub fn report(
	write: &Connection,
	project: &str,
	piece: PieceId,
	it: &StepReport,
) -> Result<()> {
	write.execute(
		"INSERT INTO step_reports (project, piece, step, agent, report, tree, at)
		 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
		params![
			project, piece.0, it.step, it.agent, it.report, it.tree, it.at.0
		],
	)?;
	let by = it.agent.as_ref().map_or_else(
		|| format!("said: {}", it.report),
		|agent| format!("by the agent {agent}"),
	);
	let what = format!("{}, {by}", Step::stored(&it.step).title());
	let whose = (Some(piece), None);
	crate::happened::note(write, project, whose, it.at, "step done", &what)
}

/// What the results of a piece or a wave are judged by.
#[derive(Debug, Clone, Copy)]
pub struct Evidence<'a> {
	/// The main checkout.
	pub root: &'a Path,
	/// Its code now; `None` where git cannot tell.
	pub code: Option<&'a Code>,
	/// The commit it began at.
	pub base: &'a str,
	/// The tips of the main branch.
	pub main: &'a [String],
	/// Its jobs that ended, the newest first.
	pub ended: &'a [Job],
	/// All jobs that run or wait.
	pub open: &'a [Job],
	/// Its reviews, the newest first.
	pub reviews: &'a [Review],
	/// What was said to hold.
	pub holds: &'a [Hold],
	/// The folder that its code is in, where that is there.
	pub folder: Option<&'a Path>,
	/// Files that do not make the quick checks older, by patterns.
	pub quick_ignore: &'a [String],
	/// The parts of the quick checks, where the settings name any.
	pub quick_parts: &'a [String],
	/// The steps that the settings add.
	pub own_steps: &'a BTreeMap<String, OwnStep>,
	/// The reports on those, the newest first.
	pub reports: &'a [StepReport],
	/// The agents at work on it.
	pub agents: &'a [Agent],
}

/// Whether a file's path is like a pattern: `*` stands for any part of a name,
/// `**` for any folders, and a pattern that ends in `/` for all in that folder.
/// Everything else is taken as written.
pub(crate) fn is_like(pattern: &str, file: &str) -> bool {
	let is_name = |pattern: &str, name: &str| {
		let pattern: Vec<char> = pattern.chars().collect();
		let name: Vec<char> = name.chars().collect();
		fits(&pattern, &name, |it| *it == '*', |one, other| one == other)
	};
	let whole = if pattern.ends_with('/') {
		format!("{pattern}**")
	} else {
		pattern.to_owned()
	};
	let parts: Vec<&str> = whole.split('/').collect();
	let names: Vec<&str> = file.split('/').collect();
	fits(
		&parts,
		&names,
		|it| *it == "**",
		|one, name| is_name(one, name),
	)
}

/// Whether some things are like the parts of a pattern, of which some stand for
/// any number of them. Only the last of those that was met is ever tried with
/// more: the pattern may be another person's, and to try them all with all
/// could take longer than anybody waits.
fn fits<P, N>(
	pattern: &[P],
	names: &[N],
	is_any: impl Fn(&P) -> bool,
	is_one: impl Fn(&P, &N) -> bool,
) -> bool {
	let (mut part, mut at) = (0, 0);
	// Where the last that stands for any is, and up to where it goes.
	let mut any: Option<(usize, usize)> = None;
	while at < names.len() {
		match pattern.get(part) {
			Some(one) if is_any(one) => {
				any = Some((part, at));
				part += 1;
			}
			Some(one) if is_one(one, &names[at]) => {
				part += 1;
				at += 1;
			}
			_ => {
				let Some((last, to)) = any else {
					return false;
				};
				any = Some((last, to + 1));
				(part, at) = (last + 1, to + 1);
			}
		}
	}
	pattern[part..].iter().all(is_any)
}

/// That an older result still counts, as the orchestrator said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hold {
	/// The step.
	pub step: Step,
	/// Its part; empty for the whole.
	pub part: String,
	/// The tree for which it was said: with other code it is over.
	pub tree: String,
	/// Why.
	pub why: String,
	/// When it was said: of a job that ended later it says nothing.
	pub at: Moment,
}

/// A step that has parts: it stands as the one does that wants most.
fn in_parts(step: Step, parts: Vec<(String, StepState)>) -> StepLine {
	let worst = parts
		.iter()
		.map(|(_, state)| state)
		.max_by_key(|state| state.lack())
		.cloned()
		.unwrap_or(StepState::Missing);
	StepLine {
		step,
		state: worst,
		parts,
		said: None,
	}
}

/// What was said to hold of a piece or a wave.
///
/// # Errors
/// That it could not be read.
pub fn holds(
	read: &Connection,
	project: &str,
	subject: &Subject,
) -> Result<Vec<Hold>> {
	let mut asked = read.prepare_cached(
		"SELECT step, part, tree, why, at FROM holds
		 WHERE project = ?1 AND subject = ?2",
	)?;
	let rows =
		asked.query_map(params![project, subject.to_string()], |row| {
			let step: String = row.get(0)?;
			Ok(Hold {
				step: Step::stored(&step),
				part: row.get(1)?,
				tree: row.get(2)?,
				why: row.get(3)?,
				at: Moment(row.get(4)?),
			})
		})?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Records why an older result still holds for the code as it is now.
///
/// # Errors
/// That no reason was given, or that git cannot tell the code.
pub fn hold(
	write: &Connection,
	project: &str,
	subject: &Subject,
	(step, part): (&Step, &str),
	code: Option<&Code>,
	why: &str,
	now: Moment,
) -> Result<()> {
	let why = line(why);
	if why.is_empty() {
		return refused("say why the older result still holds");
	}
	let Some(code) = code else {
		return refused("git cannot tell the code there is now");
	};
	write.execute(
		"INSERT OR REPLACE INTO holds
			(project, subject, step, part, tree, why, at)
		 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
		params![
			project,
			subject.to_string(),
			step.name(),
			part,
			code.tree,
			why,
			now.0
		],
	)?;
	crate::happened::note(
		write,
		project,
		subject.parts(),
		now,
		"holds",
		&format!("{}: {why}", step.title()),
	)
}

impl Evidence<'_> {
	/// How something stands that passed on `then`.
	fn passed_on(&self, then: &Code, step: &Step, part: &str) -> StepState {
		let Some(now) = self.code else {
			return StepState::Unknown("git cannot tell the code there is now");
		};
		match code::compare(self.root, then, now) {
			Compared::Same => StepState::Passed,
			Compared::Older(files)
				if *step == Step::Quick
					&& !files.is_empty()
					&& files.iter().all(|file| {
						self.quick_ignore
							.iter()
							.any(|pattern| is_like(pattern, file))
					}) =>
			{
				StepState::Older {
					files,
					holds: Some(
						"the person's settings let such files out".into(),
					),
					ran_in: None,
				}
			}
			Compared::Older(files) => StepState::Older {
				files,
				holds: self
					.holds
					.iter()
					.find(|it| {
						it.step == *step
							&& it.part == part
							&& it.tree == now.tree
					})
					.map(|it| it.why.clone()),
				ran_in: None,
			},
			Compared::Unknown => {
				StepState::Unknown("git no longer has the code it ran on")
			}
		}
	}

	/// What was said of a failed job, in words to go after it. It stays failed,
	/// and what was said of it stays in sight when the code changes, or it
	/// would look like one that nobody has judged.
	fn judged(&self, step: &Step, part: &str, job: &Job) -> String {
		let said = self.holds.iter().find(|it| {
			it.step == *step
				&& it.part == part
				&& job.ended_at.is_none_or(|ended| ended <= it.at)
		});
		said.map_or_else(String::new, |it| {
			let is_of_now = self.code.is_some_and(|now| now.tree == it.tree);
			let of = if is_of_now { "" } else { " for earlier code" };
			format!(", judged{of}: {}", it.why)
		})
	}

	/// How a step stands by the jobs run for it.
	fn by_jobs(
		&self,
		step: &Step,
		kind: JobKind,
		part: Option<&str>,
	) -> StepState {
		let is_it =
			|job: &&Job| job.kind == kind && job.part.as_deref() == part;
		// What is said of an own step is said of the whole of it.
		let of_step = part.filter(|_| !step.is_own()).unwrap_or_default();
		if let Some(job) = self.open.iter().find(is_it) {
			return StepState::Running(job.began_at.unwrap_or(job.asked_at));
		}
		let Some(job) = self.ended.iter().find(is_it) else {
			return StepState::Missing;
		};
		if !job.has_passed() {
			let mut why = job.ended_by.map_or_else(
				|| match job.failed.len() {
					_ if job.has_not_started() => job.how(),
					0 => format!("exit code {}", job.exit.unwrap_or(-1)),
					count => format!("{count} of its commands failed"),
				},
				|by| by.words().to_owned(),
			);
			// It may be mended since: nobody can tell before it runs again.
			if let (RanOn::Known(then), Some(now)) = (&job.code, self.code)
				&& let Compared::Older(files) =
					code::compare(self.root, then, now)
			{
				why += &format!(
					", before {} changed: not run again since",
					crate::text::counted(files.len(), "file")
				);
			}
			why += &self.judged(step, of_step, job);
			return StepState::Failed(why);
		}
		match &job.code {
			RanOn::Known(code) => {
				let mut state = self.passed_on(code, step, of_step);
				if let StepState::Older { ran_in, .. } = &mut state
					&& job.host.is_empty()
				{
					let own = self.folder.map(crate::project::written);
					*ran_in = own
						.is_some_and(|own| own != job.folder)
						.then(|| job.folder.clone());
				}
				state
			}
			RanOn::Changed => StepState::Unknown("files changed while it ran"),
			RanOn::Unconfirmed => StepState::Unknown("code not confirmed"),
			RanOn::None => StepState::Unknown("it ran in no repository"),
		}
	}

	/// The code that a review vouches for: its own, where it looked at the
	/// whole change, or carries on one that did.
	fn vouched(
		&self,
		review: &Review,
	) -> std::result::Result<Code, &'static str> {
		let own = (self.base, self.main);
		assert_whole(self.root, self.reviews, review, own)?;
		let tree = review.tree.clone().ok_or("of code not recorded")?;
		Ok(Code {
			tree,
			..Code::default()
		})
	}

	/// How the review stands, and how the second one does.
	fn by_reviews(&self, step: &Step) -> StepState {
		let is_second = *step == Step::SecondReview;
		// Of a pair, the later is the second.
		let is_it = |review: &&Review| {
			!is_second
				|| review.pair.as_ref().is_some_and(|other| *other < review.id)
		};
		if let Some(review) =
			self.reviews.iter().filter(is_it).find(|it| it.is_running())
		{
			return StepState::Running(review.began());
		}
		let mut other = StepState::Missing;
		for review in self.reviews.iter().filter(is_it) {
			if !review.is_complete() {
				if matches!(other, StepState::Missing) {
					other = StepState::Failed("the review failed".into());
				}
				continue;
			}
			if review.tree.is_none() {
				other = StepState::Unknown("of code not recorded");
				continue;
			}
			match self.vouched(review) {
				Ok(code) => return self.passed_on(&code, step, ""),
				Err(why) => other = StepState::Unknown(why),
			}
		}
		other
	}

	/// How an own step stands, by whatever shows that it was done.
	fn by_own(&self, step: &Step, name: &str) -> StepLine {
		let Some(own) = self.own_steps.get(name) else {
			return StepLine::whole(step.clone(), StepState::Missing);
		};
		let is_said = own.done_by == DoneBy::Report;
		let mut line = StepLine::whole(step.clone(), StepState::Missing);
		if own.done_by == DoneBy::Job {
			line.state = self.by_jobs(step, JobKind::Step, Some(name));
		} else {
			let mut reports = self.reports.iter();
			let report = reports
				.find(|it| it.step == name && it.agent.is_none() == is_said);
			line.said = report.filter(|_| is_said).map(|it| it.report.clone());
			if let Some(it) = report {
				line.state = it.tree.as_ref().map_or(
					StepState::Unknown("of code not recorded"),
					|tree| {
						let then = Code {
							tree: tree.clone(),
							..Code::default()
						};
						self.passed_on(&then, step, "")
					},
				);
			}
			if let DoneBy::Agent(kind) = &own.done_by
				&& let Some(agent) = self.agents.iter().find(|it| it.is_a(kind))
			{
				line.state = StepState::Running(agent.began_at);
			}
		}
		let is_older = matches!(
			line.state,
			StepState::Older { .. } | StepState::Unknown(_)
		);
		if own.lasts && is_older {
			line.state = StepState::Passed;
		}
		line
	}

	/// When the full checks, or a part of them, were last run.
	fn last_full(&self, part: Option<&str>) -> Option<Moment> {
		let is_it = |job: &&Job| {
			job.kind == JobKind::Full && job.part.as_deref() == part
		};
		let open = self.open.iter().filter(is_it).map(|job| job.asked_at);
		let ended = self.ended.iter().filter(is_it);
		open.chain(ended.filter_map(|job| job.ended_at)).max()
	}

	/// How one step stands. `parts` are those of the full checks.
	#[must_use]
	pub fn step(&self, step: &Step, parts: &[String]) -> StepLine {
		let whole = |state| StepLine::whole(step.clone(), state);
		match step {
			Step::Own(name) => self.by_own(step, name),
			Step::Quick if !self.quick_parts.is_empty() => {
				// One that names no part, as the checks of a mend alone, does
				// for none of them.
				let part = |part: &String| {
					let state = self.by_jobs(step, JobKind::Quick, Some(part));
					(part.clone(), state)
				};
				in_parts(
					step.clone(),
					self.quick_parts.iter().map(part).collect(),
				)
			}
			Step::Quick => whole(self.by_jobs(step, JobKind::Quick, None)),
			Step::System => whole(self.by_jobs(step, JobKind::System, None)),
			Step::Review | Step::SecondReview => whole(self.by_reviews(step)),
			Step::Full => {
				let full = self.by_jobs(step, JobKind::Full, None);
				let last = self.last_full(None);
				let is_newer =
					|part: &String| self.last_full(Some(part)) > last;
				// One run of everything does for all parts, unless one was run
				// by itself since.
				if parts.is_empty()
					|| (full.lack() <= 1 && !parts.iter().any(is_newer))
				{
					return whole(full);
				}
				let parts: Vec<_> = parts
					.iter()
					.map(|part| {
						let own = self.by_jobs(step, JobKind::Full, Some(part));
						let state =
							if !is_newer(part) && full.lack() < own.lack() {
								full.clone()
							} else {
								own
							};
						(part.clone(), state)
					})
					.collect();
				in_parts(step.clone(), parts)
			}
		}
	}

	/// How the steps of a piece stand that it should have. Its full checks are
	/// those of its wave, where it has one.
	#[must_use]
	pub fn steps(
		&self,
		piece: &Piece,
		steps: &[Step],
		parts: &[String],
		wave: Option<&Evidence<'_>>,
	) -> Vec<StepLine> {
		steps
			.iter()
			.map(|step| {
				let left_out =
					piece.left_out.iter().find(|(left, _)| left == step);
				if let Some((_, why)) = left_out {
					let state = StepState::LeftOut(why.clone());
					return StepLine::whole(step.clone(), state);
				}
				match (step, wave) {
					(Step::Full, Some(wave)) => wave.step(step, parts),
					_ => self.step(step, parts),
				}
			})
			.collect()
	}
}

/// The last job that ran in a folder itself. One whose session said that it
/// breaks only a copy put no fault there.
fn last_in(read: &Connection, folder: &str) -> Result<Option<Job>> {
	Ok(read
		.query_row(
			&format!(
				"SELECT {} FROM jobs WHERE folder = ?1 AND began_at IS NOT NULL
					AND NOT is_in_copy
				 ORDER BY began_at DESC, id DESC LIMIT 1",
				crate::job::JOB
			),
			[folder],
			crate::job::job_of,
		)
		.optional()?)
}

/// By what the record keeps that the files were seen as committed after a job.
/// A number alone would not do: that of a deleted job is given out again.
fn whole_after(job: &Job) -> String {
	let began = job.began_at.map_or(0, |it| it.0);
	format!("whole since job {} of {began}", job.id)
}

/// Whether the files were seen as committed after a job. Under which session
/// that stands does not matter, as a piece may change hands.
fn was_seen_whole(read: &Connection, job: &Job) -> Result<bool> {
	Ok(read.query_row(
		"SELECT EXISTS (SELECT 1 FROM told WHERE what = ?1)",
		[whole_after(job)],
		|row| row.get(0),
	)?)
}

/// Whether every other `break` job of a job's folder was over at a moment: one
/// at work may put its fault in later.
fn are_others_over(read: &Connection, job: &Job, at: Moment) -> Result<bool> {
	Ok(read.query_row(
		"SELECT NOT EXISTS (SELECT 1 FROM jobs WHERE folder = ?1
			AND kind = 'break' AND NOT is_in_copy AND began_at IS NOT NULL
			AND id != ?2 AND (ended_at IS NULL OR ended_at > ?3))",
		params![job.folder, job.id, at.0],
		|row| row.get(0),
	)?)
}

/// Whether the code of a folder is that of its commit, with no file beside it
/// that git does not know: such a one may hold a fault too.
fn is_committed(folder: &Path, code: &Code) -> bool {
	let commit = code.commit.as_deref();
	code.untracked.is_empty()
		&& commit
			.and_then(|commit| code::of_commit(folder, commit))
			.is_some_and(|it| it.tree == code.tree)
}

/// Whether a job shows by its own row that the files were as committed once
/// `last` was over: that one itself, whose code was the same before and after
/// it, or one in a copy that came later. What ran on another computer, or while
/// files changed, shows nothing of this folder.
fn has_run_whole(read: &Connection, last: &Job) -> Result<bool> {
	let Some(ended) = last.ended_at else {
		return Ok(false);
	};
	// None from before that end can pass what follows, so none is read.
	let mut asked = read.prepare_cached(&format!(
		"SELECT {} FROM jobs WHERE folder = ?1 AND host = ''
			AND ended_at IS NOT NULL
			AND (id = ?2 OR is_in_copy AND began_at >= ?3)
		 ORDER BY id",
		crate::job::JOB
	))?;
	let jobs = asked
		.query_map(params![last.folder, last.id, ended.0], crate::job::job_of)?
		.collect::<rusqlite::Result<Vec<_>>>()?;
	// Many may have run on the same code, and git is asked of each once.
	let mut seen: Vec<&Code> = Vec::new();
	for job in &jobs {
		let (RanOn::Known(code), Some(began)) = (&job.code, job.began_at)
		else {
			continue;
		};
		if seen.contains(&code) || !are_others_over(read, job, began)? {
			continue;
		}
		if is_committed(Path::new(&job.folder), code) {
			return Ok(true);
		}
		seen.push(code);
	}
	Ok(false)
}

/// What to keep in `told` where the last job in a folder was a `break` that is
/// over, and the files are as committed now. `None` where that is not so, is not
/// certain, or is kept already.
///
/// The folder is looked at anew: how a piece stands has a folder that git could
/// not look at as one without changes.
///
/// # Errors
/// That the jobs could not be read.
pub fn whole_since(
	read: &Connection,
	folder: &str,
	now: Moment,
) -> Result<Option<String>> {
	let Some(last) = last_in(read, folder)? else {
		return Ok(None);
	};
	if last.kind != JobKind::Break
		|| last.ended_at.is_none_or(|it| it > now)
		|| was_seen_whole(read, &last)?
		|| !are_others_over(read, &last, now)?
	{
		return Ok(None);
	}
	let folder = Path::new(folder);
	let is_whole =
		code::tree(folder).is_ok_and(|code| is_committed(folder, &code));
	Ok(is_whole.then(|| whole_after(&last)))
}

/// Whether the worktree of a piece may still hold a fault that a `break` job
/// was run with: it was the last to run there, the files are not as they are
/// committed, and nothing shows that they were since that job.
///
/// # Errors
/// That the jobs could not be read.
pub fn may_hold_a_fault(
	read: &Connection,
	folder: &str,
	code: Option<&Code>,
) -> Result<bool> {
	let last = last_in(read, folder)?;
	let Some(last) = last.filter(|job| job.kind == JobKind::Break) else {
		return Ok(false);
	};
	if was_seen_whole(read, &last)? {
		return Ok(false);
	}
	// The files as they are committed hold no fault that was put in to try.
	let Some(code) = code else {
		return Ok(true);
	};
	let committed = code
		.commit
		.as_deref()
		.and_then(|commit| code::of_commit(Path::new(folder), commit));
	let is_clean = committed.is_some_and(|it| it.tree == code.tree);
	if is_clean {
		return Ok(false);
	}
	// A job does not tell of a file that it left and git does not know. So
	// while there is one, only a look that found none settles it.
	if code.untracked.is_empty() && has_run_whole(read, &last)? {
		return Ok(false);
	}
	// Nor do files on which every check passes, where a check did fail with the
	// fault: that was put into a copy. That something builds says nothing, nor
	// do quick checks, which may not cover it.
	let is_caught = last.exit != Some(0);
	let is_sound: bool = is_caught
		&& read.query_row(
			"SELECT EXISTS (SELECT 1 FROM jobs WHERE folder = ?1 AND tree = ?2
				AND kind = 'full' AND part IS NULL AND exit = 0
				AND ended_by IS NULL)",
			[folder, &code.tree],
			|row| row.get(0),
		)?;
	Ok(!is_sound)
}

/// Whether a review looked at every file that its change has. One of an exact
/// state names its paths as git takes them, and with them what the settings have
/// it leave out: that counts only where the change has any of it, and what the
/// tracker writes is no code.
fn has_whole_change(
	root: &Path,
	review: &Review,
) -> std::result::Result<(), &'static str> {
	let left_out = |path: &&String| path.starts_with(":(top,exclude)");
	let (out, seen): (Vec<_>, Vec<_>) = review.paths.iter().partition(left_out);
	if !seen.iter().all(|path| *path == ":(top)")
		|| seen.is_empty() && !out.is_empty()
	{
		return Err("of some paths only");
	}
	let Some((base, tree)) = review.base.as_ref().zip(review.tree.as_ref())
	else {
		return Ok(());
	};
	if out.is_empty() {
		return Ok(());
	}
	let out: Vec<String> = out
		.iter()
		.map(|path| path.replacen(":(top,exclude)", ":(top)", 1))
		.collect();
	let changed = git::differing(root, (base, tree), &out)
		.map_err(|_| "of a change that git does not have any more")?;
	if changed.iter().all(|file| file.starts_with(".beads/")) {
		Ok(())
	} else {
		Err("of all but some files that it left out")
	}
}

/// Refuses a review, with why, that did not look at all that a branch has of its
/// own since `base`, itself or by the ones of `all` that it carries on.
pub(crate) fn assert_whole(
	root: &Path,
	all: &[Review],
	review: &Review,
	(base, main): (&str, &[String]),
) -> std::result::Result<(), &'static str> {
	let mut at = review;
	// A chain has no circle, as each was made after the one it names.
	for _ in 0..all.len() {
		has_whole_change(root, at)?;
		let Some(earlier) = &at.since else {
			break;
		};
		let found = all.iter().find(|it| it.id == *earlier);
		at = found.ok_or("after a review that is not there any more")?;
	}
	let is_whole = at
		.base
		.as_ref()
		.is_some_and(|from| git::is_whole_since(root, from, base, main));
	if is_whole {
		Ok(())
	} else {
		Err("of a part of the change only")
	}
}

#[cfg(test)]
mod tests {
	use super::is_like;

	/// A pattern may be another person's. With each star tried against each
	/// place this would not end.
	#[test]
	fn no_pattern_takes_long() {
		let name = "a".repeat(200);
		assert!(!is_like(&format!("{}b", "*a".repeat(40)), &name));
		assert!(is_like(&"*a".repeat(40), &name));
		let path = "a/".repeat(200);
		assert!(!is_like(&format!("{}b", "**/a/".repeat(40)), &path));
	}

	#[test]
	fn a_pattern_names_files_and_no_more() {
		for (pattern, file) in [
			("**/*.md", "README.md"),
			("**/*.md", "specs/a/b.md"),
			("specs/", "specs/a/b.txt"),
			("specs/*.md", "specs/a.md"),
			("a*b*c", "axxbyyc"),
			("docs/**/é*.txt", "docs/é1.txt"),
		] {
			assert!(is_like(pattern, file), "{pattern} {file}");
		}
		for (pattern, file) in [
			("*.md", "specs/a.md"),
			("**/*.md", "a.mdx"),
			("specs/*.md", "specs/a/b.md"),
			("specs/", "src/specs/a.md"),
			("specs", "specs/a.md"),
			("", "a.md"),
		] {
			assert!(!is_like(pattern, file), "{pattern} {file}");
		}
	}
}
