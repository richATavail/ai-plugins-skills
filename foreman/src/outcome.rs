//! Which of a piece's steps are done, by the results there are.
//!
//! Nobody says that a step is done. It is, when there is a result for the
//! code as it is now; when the code has changed since, the result is older by
//! the files that differ, and what that means is for the orchestrator to say.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

use crate::{
	code::{self, Code, Compared},
	git,
	job::{Job, JobKind, RanOn},
	kind::Step,
	link::reviews::Review,
	piece::{Piece, Subject},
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
			Ok(Step::named(&step).map(|step| {
				(step, row.get(1), row.get(2), row.get(3), row.get(4))
			}))
		})?;
	let mut holds = Vec::new();
	for row in rows {
		if let Some((step, part, tree, why, at)) = row? {
			holds.push(Hold {
				step,
				part: part?,
				tree: tree?,
				why: why?,
				at: Moment(at?),
			});
		}
	}
	Ok(holds)
}

/// Records why an older result still holds for the code as it is now.
///
/// # Errors
/// That no reason was given, or that git cannot tell the code.
pub fn hold(
	write: &Connection,
	project: &str,
	subject: &Subject,
	(step, part): (Step, &str),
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
	fn passed_on(&self, then: &Code, step: Step, part: &str) -> StepState {
		let Some(now) = self.code else {
			return StepState::Unknown("git cannot tell the code there is now");
		};
		match code::compare(self.root, then, now) {
			Compared::Same => StepState::Passed,
			Compared::Older(files)
				if step == Step::Quick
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
						it.step == step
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
	fn judged(&self, step: Step, part: &str, job: &Job) -> String {
		let said = self.holds.iter().find(|it| {
			it.step == step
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
		step: Step,
		kind: JobKind,
		part: Option<&str>,
	) -> StepState {
		let is_it =
			|job: &&Job| job.kind == kind && job.part.as_deref() == part;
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
			why += &self.judged(step, part.unwrap_or_default(), job);
			return StepState::Failed(why);
		}
		match &job.code {
			RanOn::Known(code) => {
				let mut state =
					self.passed_on(code, step, part.unwrap_or_default());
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

	/// Whether a review looked at every file that its change has. One of an
	/// exact state names its paths as git takes them, and with them what the
	/// settings have it leave out: that counts only where the change has any of
	/// it, and what the tracker writes is no code.
	fn has_whole_change(
		&self,
		review: &Review,
	) -> std::result::Result<(), &'static str> {
		let left_out = |path: &&String| path.starts_with(":(top,exclude)");
		let (out, seen): (Vec<_>, Vec<_>) =
			review.paths.iter().partition(left_out);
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
		let changed = git::differing(self.root, (base, tree), &out)
			.map_err(|_| "of a change that git does not have any more")?;
		if changed.iter().all(|file| file.starts_with(".beads/")) {
			Ok(())
		} else {
			Err("of all but some files that it left out")
		}
	}

	/// The code that a review vouches for: its own, where it looked at the
	/// whole change, or carries on one that did.
	fn vouched(
		&self,
		review: &Review,
	) -> std::result::Result<Code, &'static str> {
		let mut at = review;
		// A chain has no circle, as each was made after the one it names.
		for _ in 0..self.reviews.len() {
			self.has_whole_change(at)?;
			let Some(earlier) = &at.since else {
				break;
			};
			let found = self.reviews.iter().find(|it| it.id == *earlier);
			at = found.ok_or("after a review that is not there any more")?;
		}
		let is_whole = at.base.as_ref().is_some_and(|from| {
			git::is_whole_since(self.root, from, self.base, self.main)
		});
		if !is_whole {
			return Err("of a part of the change only");
		}
		let tree = review.tree.clone().ok_or("of code not recorded")?;
		Ok(Code {
			tree,
			..Code::default()
		})
	}

	/// How the review stands, and how the second one does.
	fn by_reviews(&self, step: Step) -> StepState {
		let is_second = step == Step::SecondReview;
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
	pub fn step(&self, step: Step, parts: &[String]) -> StepLine {
		let whole = |state| StepLine {
			step,
			state,
			parts: Vec::new(),
		};
		match step {
			Step::Quick if !self.quick_parts.is_empty() => {
				// One that names no part, as the checks of a mend alone, does
				// for none of them.
				let part = |part: &String| {
					let state = self.by_jobs(step, JobKind::Quick, Some(part));
					(part.clone(), state)
				};
				in_parts(step, self.quick_parts.iter().map(part).collect())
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
				in_parts(step, parts)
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
			.map(|&step| {
				let left_out =
					piece.left_out.iter().find(|(left, _)| *left == step);
				if let Some((_, why)) = left_out {
					return StepLine {
						step,
						state: StepState::LeftOut(why.clone()),
						parts: Vec::new(),
					};
				}
				match (step, wave) {
					(Step::Full, Some(wave)) => wave.step(step, parts),
					_ => self.step(step, parts),
				}
			})
			.collect()
	}
}

/// Whether the worktree of a piece may still hold a fault that a `break` job
/// was run with: it was the last to run there, and the files are not as they are
/// committed. One whose session said that it breaks only a copy put none there.
///
/// # Errors
/// That the jobs could not be read.
pub fn may_hold_a_fault(
	read: &Connection,
	folder: &str,
	code: Option<&Code>,
) -> Result<bool> {
	let last = read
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
		.optional()?;
	if last.as_ref().is_none_or(|job| job.kind != JobKind::Break) {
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
	// Nor do files on which every check passes, where a check did fail with the
	// fault: that was put into a copy. That something builds says nothing, nor
	// do quick checks, which may not cover it.
	let is_caught = last.is_some_and(|job| job.exit != Some(0));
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
