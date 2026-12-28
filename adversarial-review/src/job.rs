//! How the plugin asks for what this program does: one job at a time, with a
//! JSON object that says what for, and a JSON value as the answer.
//!
//! The jobs of [`tool`] are Claude's own tools, so a refusal is worded for
//! an agent to act on.

use std::{
	env, fs,
	io::Read,
	path::{Path, PathBuf},
	time::SystemTime,
};

use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::{
	access::Access,
	conclusion::Outcome,
	cost,
	disk::{Holds, size},
	editor::{self, Places},
	exact::{self, Named, Wanted},
	finish::{address, finish},
	gaps, git,
	handoff::{self, Chat},
	install,
	json::{self, Object},
	launch::{Order, What, launch, launch_two},
	note::{self, Note},
	pair,
	path::told,
	place::{Place, reviewed},
	program::Said,
	run::{self, Run, SEVERITIES, STATUSES},
	runs::{self, FOLDER, Settlement, Summary},
	second,
	settings::{Asked, Settings},
	start::Change,
	target::{self, Measurement, Parts, Selection},
	text::{clip, trim},
	writer::Checked,
};

/// A folder the agent leaves out, and why.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LeaveOut {
	/// The folder, from the root.
	path: String,
	/// Why.
	reason: String,
}

/// What one reviewer is to read.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Part {
	/// `P1`, `P2` and so on.
	id: String,
	/// Files and folders, from the root.
	paths: Vec<String>,
}

/// What is picked for a review of existing code, and how it is divided.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct Code {
	/// What the person picked, from the session's folder.
	paths: Vec<String>,
	/// What the person excluded, from the same.
	exclude: Vec<String>,
	/// Flagged folders that are reviewed, from the root.
	keep: Vec<String>,
	/// What the agent leaves out.
	leave_out: Vec<LeaveOut>,
	/// The reviewers' parts.
	parts: Vec<Part>,
	/// The scope that the person confirmed.
	scope: String,
	/// The dimensions of a deep review.
	dimensions: Vec<String>,
}

impl Code {
	/// Works out what was picked.
	fn measure(&self, cwd: &Path) -> Result<Measurement, String> {
		let leave_outs = self.leave_out.iter();
		let selection = Selection {
			cwd: cwd.to_owned(),
			paths: self.paths.clone(),
			excludes: self.exclude.clone(),
			keeps: self.keep.clone(),
			leave_outs: leave_outs
				.map(|one| (one.path.clone(), one.reason.clone()))
				.collect(),
		};
		target::measure(&selection, home().as_deref())
	}

	/// Divides it among the reviewers.
	fn divide(&self, target: &Measurement) -> Result<Parts, String> {
		let parts = self.parts.iter();
		let given: Parts = parts
			.map(|part| (part.id.clone(), part.paths.clone()))
			.collect();
		target::divide(target, &given)
	}
}

/// What `review_target` is given.
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
enum Target {
	/// To say what a selection comes to.
	Measure {
		/// The session's folder.
		cwd: PathBuf,
		/// The selection.
		code: Code,
	},
	/// To check how it is divided.
	Divide {
		/// The session's folder.
		cwd: PathBuf,
		/// The selection, with its parts.
		code: Code,
	},
}

/// Which change is reviewed.
#[derive(Deserialize)]
#[serde(tag = "scope", rename_all = "lowercase", deny_unknown_fields)]
enum Changed {
	/// All since the branch left another.
	Branch {
		/// The other.
		base: String,
		/// The only file or folder that counts.
		unit: Option<String>,
		/// Deep: the dimensions, each with a reviewer.
		#[serde(default)]
		dimensions: Vec<String>,
	},
	/// What is not committed.
	Uncommitted {
		/// The only file or folder that counts.
		unit: Option<String>,
		/// As for a branch.
		#[serde(default)]
		dimensions: Vec<String>,
	},
	/// What is staged.
	Staged {
		/// The commit or tree to compare with; `HEAD` when not given.
		base: Option<String>,
		/// The only file or folder that counts.
		unit: Option<String>,
		/// As for a branch.
		#[serde(default)]
		dimensions: Vec<String>,
	},
	/// A commit.
	Commit {
		/// Its name.
		commit: String,
		/// As for what is staged; its parent when not given.
		base: Option<String>,
		/// The only file or folder that counts.
		unit: Option<String>,
		/// As for a branch.
		#[serde(default)]
		dimensions: Vec<String>,
	},
	/// A tree.
	Tree {
		/// Its name.
		tree: String,
		/// As for what is staged, but needed.
		base: Option<String>,
		/// The only file or folder that counts.
		unit: Option<String>,
		/// As for a branch.
		#[serde(default)]
		dimensions: Vec<String>,
	},
	/// A base with a patch applied.
	Patch {
		/// The patch's file, from the session's folder.
		patch: PathBuf,
		/// As for what is staged.
		base: Option<String>,
		/// The only file or folder that counts.
		unit: Option<String>,
		/// As for a branch.
		#[serde(default)]
		dimensions: Vec<String>,
	},
}

impl Changed {
	/// What of is to be reviewed, for a session in `cwd`.
	fn what(self, cwd: &Path) -> What {
		let (named, base, unit, dimensions) = match self {
			Self::Branch {
				base,
				unit,
				dimensions,
			} => {
				return What::Change(Change {
					base: Some(base),
					unit,
					dimensions,
				});
			}
			Self::Uncommitted { unit, dimensions } => {
				return What::Change(Change {
					base: None,
					unit,
					dimensions,
				});
			}
			Self::Staged {
				base,
				unit,
				dimensions,
			} => (Named::Staged, base, unit, dimensions),
			Self::Commit {
				commit,
				base,
				unit,
				dimensions,
			} => (Named::Commit(commit), base, unit, dimensions),
			Self::Tree {
				tree,
				base,
				unit,
				dimensions,
			} => (Named::Tree(tree), base, unit, dimensions),
			Self::Patch {
				patch,
				base,
				unit,
				dimensions,
			} => (Named::Patch(cwd.join(patch)), base, unit, dimensions),
		};
		What::Exact(Wanted {
			named,
			base,
			unit,
			dimensions,
			since: None,
		})
	}
}

/// What the person decided about a review.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Decided {
	/// The goal in the person's words; none for a blind review.
	#[serde(default)]
	goal: String,
	/// `none`, `argument` or `tracker`.
	goal_source: String,
	/// `generic` or `wovenspec`.
	variant: String,
	/// `base` or `deep`.
	mode: String,
	/// The model that reviews; as set where it is not given.
	reviewer_model: Option<String>,
	/// How hard it thinks; likewise.
	reviewer_effort: Option<String>,
	/// The model that verifies in a deep review; likewise.
	verifier_model: Option<String>,
	/// A profile by name.
	profile: Option<String>,
	/// What is reviewed, in words.
	described: String,
}

/// What `review_run` is given.
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
enum Runs {
	/// To begin a run.
	Start {
		/// The session's folder.
		cwd: PathBuf,
		/// The change to review; else there is `code`.
		change: Option<Changed>,
		/// The existing code to review.
		code: Option<Box<Code>>,
		/// What else was decided.
		choices: Box<Decided>,
		/// What there is to run; as set where it is not given.
		program: Option<Box<Said>>,
		/// What is said of building; as set where it is not given.
		building: Option<String>,
		/// The run of an earlier review, for what changed since.
		since: Option<String>,
		/// What another review of the same is done with.
		second: Option<Box<Second>>,
		/// Places the reviewers are asked about once they have concluded.
		#[serde(default)]
		look_at: Vec<String>,
	},
	/// To say what is set here.
	Settings {
		/// The session's folder.
		cwd: PathBuf,
	},
	/// To end one.
	Finish {
		/// The session's folder.
		cwd: PathBuf,
		/// The run.
		run: String,
		/// The reviewers that did not finish.
		#[serde(default)]
		failed: Vec<String>,
		/// Whether none did.
		#[serde(default)]
		is_failed: bool,
	},
	/// To say where each stands.
	List {
		/// The session's folder.
		cwd: PathBuf,
		/// Only those that stand here.
		status: Option<String>,
	},
	/// To say where one stands, and where it is.
	Find {
		/// The session's folder.
		cwd: PathBuf,
		/// The run.
		run: String,
	},
	/// To record what became of findings.
	Set {
		/// The session's folder.
		cwd: PathBuf,
		/// The run.
		run: String,
		/// The findings' IDs.
		findings: Option<Vec<String>>,
		/// In their place, the IDs of what was not checked.
		gaps: Option<Vec<String>>,
		/// What the findings are now.
		status: Option<String>,
		/// What was done.
		resolution: Option<String>,
		/// How severe whoever acted on them holds them to be.
		severity: Option<String>,
		/// The command that showed it.
		command: Option<String>,
		/// What that showed.
		showed: Option<String>,
	},
	/// To put two reviews of the same side by side.
	Compare {
		/// The session's folder.
		cwd: PathBuf,
		/// Either run.
		run: String,
		/// Another run of the same state; the other of its pair where it is
		/// not given.
		with: Option<String>,
		/// The findings that are one defect, this run's first; only told where
		/// it is not given.
		same: Option<Vec<Vec<String>>>,
	},
	/// To record what verifiers made of findings.
	Verdicts {
		/// The session's folder.
		cwd: PathBuf,
		/// The run.
		run: String,
		/// Each with `id`, `refuted`, `verdict` and `reason`.
		verdicts: Vec<Object>,
	},
	/// To close a run.
	Close {
		/// The session's folder.
		cwd: PathBuf,
		/// The run.
		run: String,
		/// `agent` or `person`.
		by: String,
		/// Such as the commit.
		#[serde(default)]
		note: String,
	},
	/// To open a closed one again.
	Reopen {
		/// The session's folder.
		cwd: PathBuf,
		/// The run.
		run: String,
	},
}

/// What `review_start` is given.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToStart {
	/// The session's folder.
	cwd: PathBuf,
	/// The change to review; else there is `code`.
	change: Option<Changed>,
	/// The existing code to review.
	code: Option<Box<Code>>,
	/// The model, as set where it is not given.
	model: Option<String>,
	/// How hard it thinks; likewise.
	effort: Option<String>,
	/// A profile by name.
	profile: Option<String>,
	/// The goal; none for a blind review.
	#[serde(default)]
	goal: String,
	/// Where the goal is from.
	goal_source: Option<String>,
	/// `generic` or `wovenspec`.
	variant: Option<String>,
	/// What is reviewed, in words.
	described: String,
	/// What there is to run; as set where it is not given.
	program: Option<Said>,
	/// What is said of building; as set where it is not given.
	building: Option<String>,
	/// The run of an earlier review, for what changed since.
	since: Option<String>,
	/// What the writer states of their own checks.
	#[serde(default)]
	checks: Vec<Checked>,
	/// What another review of the same is done with.
	second: Option<Second>,
	/// Places the reviewer is asked about once it has concluded.
	#[serde(default)]
	look_at: Vec<String>,
}

/// What the second of two reviews is done with.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Second {
	/// A profile by name.
	profile: Option<String>,
	/// A model by its name in the settings.
	model: Option<String>,
	/// How hard it thinks.
	effort: Option<String>,
	/// What it is held to; that of the first where it is not given.
	goal: Option<String>,
}

/// Starts a review, or two where a second is wanted.
fn begun(
	cwd: &Path,
	order: Order<'_>,
	second: Option<&Second>,
	now: SystemTime,
) -> Result<Value, String> {
	let home = home();
	let Some(second) = second else {
		return launch(cwd, order, home.as_deref(), now);
	};
	let goal = second.goal.clone();
	let second = Asked {
		profile: second.profile.as_deref(),
		model: second.model.as_deref(),
		effort: second.effort.as_deref(),
	};
	launch_two(cwd, order, second, goal, home.as_deref(), now)
}

/// What `review_note` is given.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Noted {
	/// The session's folder.
	cwd: PathBuf,
	/// The run.
	run: String,
	/// A defect.
	finding: Option<Object>,
	/// Something checked.
	check: Option<Object>,
	/// Something not checked.
	not_checked: Option<Object>,
	/// What became of something an earlier review found.
	rechecked: Option<Object>,
	/// Whether it can go in.
	conclusion: Option<Object>,
	/// Files read in full.
	read: Option<ReadFiles>,
}

/// Which files a reviewer read.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadFiles {
	/// Its ID.
	reviewer: String,
	/// The files.
	files: Vec<String>,
}

/// What `review_delete` is given.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToDelete {
	/// The session's folder.
	cwd: PathBuf,
	/// The run.
	run: String,
}

/// What the plugin's pane gives to have a file opened.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToOpen {
	/// The project's root.
	root: PathBuf,
	/// The file, as the finding has it.
	file: String,
	/// The line; 0 for none.
	#[serde(default)]
	line: u64,
}

/// What the plugin gives of an agent of a review whose turn ended.
#[derive(Deserialize)]
struct ToCost {
	/// The run's folder.
	run: PathBuf,
	/// What is to be kept, as a line of the file has it but for the time.
	#[serde(flatten)]
	used: Object,
}

/// What the plugin gives of an agent of a review that stopped.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToLook {
	/// The run's folder.
	run: PathBuf,
	/// The file with all that the agent was told and did.
	transcript: PathBuf,
}

/// What the plugin gives to learn where the reviews are.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToLocate {
	/// The session's folder.
	cwd: PathBuf,
}

/// What the plugin gives of its chat, to answer views and take a review.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToMeet {
	/// The session's folder.
	cwd: PathBuf,
	/// The chat.
	chat: Chat,
}

/// What the plugin gives to have a copy of this program made.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToInstall {
	/// The folder it goes in, made where there is none.
	folder: PathBuf,
	/// Whether only a copy that is there already is brought up to date.
	is_update: bool,
}

/// The person's own folder.
fn home() -> Option<PathBuf> {
	env::home_dir().filter(|home| !home.as_os_str().is_empty())
}

/// Removes the copy that a run's reviewer read, if it had one.
fn let_go(run: &Path) {
	if let Some(home) = home() {
		exact::let_go(run, &home);
	}
}

/// Reads what a job is given.
fn read<T: DeserializeOwned>(input: impl Read) -> Result<T, String> {
	serde_json::from_reader(input).map_err(|error| {
		// The place in a text that the agent never saw helps nobody.
		let why = error.to_string();
		let why = why.split(" at line ").next().unwrap_or_default();
		format!("this was not understood: {why}")
	})
}

/// A run, by what names it, in the project a folder is in.
fn find(run: &str, cwd: &Path) -> Result<PathBuf, String> {
	let place = Place::of(cwd, home().as_deref())?;
	let looked = place.folders.iter().map(|out| runs::find(run, cwd, out));
	let mut found: Vec<PathBuf> = Vec::new();
	let mut why = String::new();
	for one in looked {
		match one {
			Ok(one) if !found.contains(&one) => found.push(one),
			Ok(_) => {}
			Err(error) => why = error,
		}
	}
	let Some(one) = found.first() else {
		return Err(why);
	};
	if found.len() > 1 {
		let all: Vec<String> = found.iter().map(|one| told(one)).collect();
		return Err(format!(
			"there are several runs '{run}'; name one by its folder: {}",
			all.join(", ")
		));
	}
	Ok(one.clone())
}

/// The most characters that a list says of what a run was asked: enough to know
/// it by, where a goal may be a page long.
const ASKED_MOST: usize = 120;

/// Where a run stands, as it is told to who changed it: they know what it is
/// about, and are told so after each of many findings.
fn standing(run: &Summary) -> Value {
	let counts: Object = STATUSES
		.iter()
		.zip(run.counts)
		.map(|(status, count)| ((*status).to_owned(), count.into()))
		.collect();
	let conclusion = match &run.outcome {
		Ok(outcome) => outcome.as_ref().map(Outcome::words),
		Err(why) => Some(format!("not readable: {why}")),
	};
	json!({
		"id": run.id,
		"status": run.status,
		"review": run.review,
		"findings": counts,
		"conclusion": conclusion,
	})
}

/// Adds where a run lies and what it is of, for a repository whose worktrees
/// share one place, and for a run from when they did.
fn locate(told_of: &mut Value, run: &Path, is_shared: bool) {
	let Ok((facts, _)) = Run::standing(run) else {
		return;
	};
	if !is_shared && facts.worktree.is_empty() {
		return;
	}
	let of = reviewed(run, &facts);
	told_of["run"] = told(run).into();
	told_of["root"] = told(&of.root).into();
	told_of["is_worktree_gone"] = of.is_gone.into();
	if !facts.branch.is_empty() {
		told_of["branch"] = facts.branch.into();
	}
}

/// Does what one of Claude's tools asks for.
///
/// # Errors
/// Why it was not done, in one line.
pub fn tool(name: &str, input: impl Read) -> Result<Value, String> {
	match name {
		"target" => match read(input)? {
			Target::Measure { cwd, code } => Ok(code.measure(&cwd)?.told()),
			Target::Divide { cwd, code } => divided(&cwd, &code),
		},
		"run" => of_run(read(input)?),
		"start" => asked_for(read(input)?, SystemTime::now()),
		"note" => noted(read(input)?),
		"delete" => {
			let ToDelete { cwd, run } = read(input)?;
			let run = find(&run, &cwd)?;
			// The folder it lies in: another worktree's, or, for a run made
			// before there was a repository, one of its own.
			let own = run.parent().filter(|own| own.ends_with(FOLDER));
			let out = match own {
				Some(own) => own.to_owned(),
				None => Place::of(&cwd, home().as_deref())?.out,
			};
			runs::delete(&run, &out)?;
			let_go(&run);
			Ok(json!({"deleted": told(&run)}))
		}
		_ => Err(format!("there is no tool {name}")),
	}
}

/// Checks a division, and says what each part comes to.
fn divided(cwd: &Path, code: &Code) -> Result<Value, String> {
	let target = code.measure(cwd)?;
	let parts: Value = code
		.divide(&target)?
		.iter()
		.map(|(id, files)| {
			let lines = target.lines_of(files);
			json!({"id": id, "files": files.len(), "lines": lines})
		})
		.collect();
	Ok(json!({"scope": target.scope(), "parts": parts}))
}

/// Does what is asked of runs.
fn of_run(asked: Runs) -> Result<Value, String> {
	let now = SystemTime::now();
	match asked {
		Runs::Start {
			cwd,
			change,
			code,
			choices,
			program,
			building,
			since,
			second,
			look_at,
		} => {
			let second = second.map(|one| *one);
			let since = since.map(|run| find(&run, &cwd)).transpose()?;
			let program = program.map(|one| *one);
			let more = More {
				program,
				building,
				since,
				second,
				look_at,
			};
			started(&cwd, change, code, *choices, more, now)
		}
		Runs::Settings { cwd } => {
			let root = git::root(&cwd)?.unwrap_or(cwd);
			let home = home();
			let mut told_of = Settings::read(&root, home.as_deref())?.told();
			let copies = home.map(|home| Access::find(&root, &home).told());
			told_of["copies"] = copies.into();
			Ok(told_of)
		}
		Runs::Finish {
			cwd,
			run,
			failed,
			is_failed,
		} => {
			let run = find(&run, &cwd)?;
			let ended = finish(&run, &failed, is_failed, home().as_deref())?;
			let counts: Object = SEVERITIES
				.iter()
				.zip(ended.counts)
				.map(|(severity, count)| ((*severity).to_owned(), count.into()))
				.collect();
			let coverage = ended.coverage.map(
				|(read, all)| json!({"files_read_in_full": read, "files": all}),
			);
			let high: Value = ended
				.high
				.iter()
				.map(|(id, summary)| json!({"id": id, "summary": summary}))
				.collect();
			let older: Value = ended
				.older
				.iter()
				.map(|(id, severity, summary)| {
					json!({"id": id, "severity": severity, "summary": summary})
				})
				.collect();
			let followed = &ended.followed;
			Ok(json!({
				"state": ended.state,
				"report": ended.report.map(|report| address(&report)),
				"counts": counts,
				"coverage": coverage,
				"high": high,
				"older": older,
				"look_at": ended.look_at,
				"conclusion": ended.outcome.map(|one| one.told()),
				"not_checked": ended
					.gaps
					.as_deref()
					.map(|gaps| gaps::told(gaps, followed)),
				"moved_on": ended.moved_on.map(|one| one.told()),
				"program_replaced": ended.is_replaced,
				"earlier": ended.earlier.as_deref().map(second::told),
				"since_gap": (!ended.since_gap.is_empty())
					.then_some(ended.since_gap),
				"left": ended.left.map(|one| one.told()),
				"holds": ended.holds.map(|one| one.told()),
				"cost": ended.cost.map(|one| one.told()),
			}))
		}
		Runs::List { cwd, status } => {
			let known = ["pending", "resolved", "closed", "unreadable"];
			let status = status.as_deref();
			if status.is_some_and(|status| !known.contains(&status)) {
				let known = known.join(", ");
				return Err(format!("the status must be one of {known}"));
			}
			let place = Place::of(&cwd, home().as_deref())?;
			let mut listed: Vec<(&PathBuf, Summary)> = Vec::new();
			for out in &place.folders {
				let runs = runs::list(out, now).into_iter();
				listed.extend(runs.map(|run| (out, run)));
			}
			// As one folder's are: the oldest first, and the closed ones last.
			listed.sort_by(|(_, a), (_, b)| {
				let key = |run: &Summary| run.status == "closed";
				key(a).cmp(&key(b)).then_with(|| a.id.cmp(&b.id))
			});
			let home = home();
			let mut bytes = 0;
			let listed: Value = listed
				.iter()
				.filter(|(_, run)| status.is_none_or(|one| run.status == one))
				.map(|(out, run)| {
					let mut told_of = standing(run);
					let first = trim(&run.asked).lines().next();
					let first = first.unwrap_or_default();
					let is_cut = first.len() < trim(&run.asked).len();
					let more = if is_cut { " …" } else { "" };
					told_of["asked"] =
						clip(&format!("{first}{more}"), ASKED_MOST).into();
					told_of["age_days"] = run.age_days.into();
					let run = out.join(&run.id);
					locate(&mut told_of, &run, place.is_shared());
					let holds = Holds::now(&run, home.as_deref());
					bytes += holds.bytes();
					told_of["holds"] = holds.told();
					told_of
				})
				.collect();
			Ok(json!({
				"folder": told(&place.out), "runs": listed, "holds": size(bytes),
			}))
		}
		Runs::Find { cwd, run } => {
			let run = find(&run, &cwd)?;
			let report = run.join("report.html");
			let summary = runs::summary(&run, now);
			let mut told_of = standing(&summary);
			told_of["asked"] = summary.asked.clone().into();
			told_of["age_days"] = summary.age_days.into();
			let unchecked = run::gaps(&run);
			let followed = run::followed(&run);
			let trouble = [
				summary.outcome.as_ref().err(),
				unchecked.as_ref().err(),
				followed.as_ref().err(),
			];
			told_of["unreadable"] =
				trouble.into_iter().flatten().cloned().collect();
			let outcome = summary.outcome.ok().flatten();
			told_of["conclusion"] = outcome.map(|one| one.told()).into();
			let unchecked = unchecked.ok().flatten();
			let followed = followed.unwrap_or_default();
			told_of["not_checked"] = unchecked
				.as_deref()
				.map(|gaps| gaps::told(gaps, &followed))
				.into();
			told_of["run"] = told(&run).into();
			if let Some(cost) = Run::standing(&run)
				.ok()
				.and_then(|(it, _)| cost::of_run(&run, &it))
			{
				told_of["cost"] = cost.told();
			}
			let left = Run::standing(&run).ok().and_then(|(it, _)| it.left);
			if let Some(left) = left {
				told_of["left"] = left.told();
			}
			let home = home();
			told_of["holds"] = Holds::now(&run, home.as_deref()).told();
			let place = Place::of(&cwd, home.as_deref())?;
			locate(&mut told_of, &run, place.is_shared());
			told_of["report"] =
				report.is_file().then(|| address(&report)).into();
			Ok(told_of)
		}
		Runs::Set {
			cwd,
			run,
			findings,
			gaps,
			status,
			resolution,
			severity,
			command,
			showed,
		} => {
			let run = find(&run, &cwd)?;
			let proof = (command.is_some() || showed.is_some()).then(|| {
				let text = Option::as_deref;
				(
					text(&command).unwrap_or_default(),
					text(&showed).unwrap_or_default(),
				)
			});
			let findings = match (findings, gaps) {
				(Some(findings), None) => findings,
				(None, Some(gaps)) => {
					if status.is_some() || severity.is_some() {
						return Err(
							"a gap has no status and no severity: give \
						            resolution, what was done about it"
								.into(),
						);
					}
					let resolution = resolution.as_deref();
					gaps::follow_up(&run, &gaps, resolution, proof)?;
					return Ok(standing(&runs::summary(&run, now)));
				}
				_ => return Err("give either gaps or findings".into()),
			};
			let known = STATUSES.join(", ");
			let status = status
				.ok_or_else(|| format!("findings need a status: {known}"))?;
			let given = Settlement {
				status: &status,
				resolution: resolution.as_deref(),
				severity: severity.as_deref(),
				proof,
			};
			runs::set(&run, &findings, given)?;
			Ok(standing(&runs::summary(&run, now)))
		}
		Runs::Compare {
			cwd,
			run,
			with,
			same,
		} => {
			let run = find(&run, &cwd)?;
			let with = with.map(|with| find(&with, &cwd)).transpose()?;
			pair::compare(&run, with.as_deref(), same.as_deref())
		}
		Runs::Verdicts { cwd, run, verdicts } => {
			let run = find(&run, &cwd)?;
			runs::apply_verdicts(&run, &verdicts)?;
			Ok(standing(&runs::summary(&run, now)))
		}
		Runs::Close { cwd, run, by, note } => {
			let run = find(&run, &cwd)?;
			runs::close(&run, &by, &note, now)?;
			let_go(&run);
			let mut told_of = standing(&runs::summary(&run, now));
			match gaps::left(&run) {
				Ok(left) => told_of["not_followed_up"] = left.into(),
				Err(why) => told_of["unreadable"] = json!([why]),
			}
			Ok(told_of)
		}
		Runs::Reopen { cwd, run } => {
			let run = find(&run, &cwd)?;
			runs::reopen(&run)?;
			Ok(standing(&runs::summary(&run, now)))
		}
	}
}

/// Works out what is to be reviewed. `has_scope` says that the person
/// confirmed one, which is then to be the same still.
fn what(
	cwd: &Path,
	change: Option<Changed>,
	code: Option<Box<Code>>,
	has_scope: bool,
) -> Result<What, String> {
	let code = match (change, code) {
		(Some(change), None) => return Ok(change.what(cwd)),
		(None, Some(code)) => code,
		_ => return Err("give either change or code".into()),
	};
	let target = code.measure(cwd)?;
	if has_scope {
		if code.parts.is_empty() {
			return Err("no part is given to a reviewer".into());
		}
		code.divide(&target)?;
		if target.scope() != code.scope {
			return Err("the files have changed since they were \
			            confirmed; measure and confirm again"
				.into());
		}
	} else if !target.flagged.is_empty() {
		let waiting = target.flagged.iter().map(|one| &*one.path);
		let waiting = waiting.collect::<Vec<_>>().join(", ");
		return Err(format!(
			"these look like dependencies or build output: {waiting}. Name \
			 each in keep, or in leave_out with a reason"
		));
	}
	let parts = code.parts.iter();
	Ok(What::Code {
		parts: parts
			.map(|part| (part.id.clone(), part.paths.clone()))
			.collect(),
		dimensions: code.dimensions.clone(),
		target,
	})
}

/// What may go with a review that a person asks for.
struct More {
	/// What there is to run.
	program: Option<Said>,
	/// What is said of building.
	building: Option<String>,
	/// The run of an earlier review.
	since: Option<PathBuf>,
	/// What another review of the same is done with.
	second: Option<Second>,
	/// Places the reviewers are asked about once they have concluded.
	look_at: Vec<String>,
}

/// Begins a run that a person asked for.
fn started(
	cwd: &Path,
	change: Option<Changed>,
	code: Option<Box<Code>>,
	choices: Decided,
	more: More,
	now: SystemTime,
) -> Result<Value, String> {
	let is_deep = match &*choices.mode {
		"base" => false,
		"deep" => true,
		other => {
			return Err(format!(
				"the mode must be base or deep, not '{other}'"
			));
		}
	};
	let order = Order {
		what: what(cwd, change, code, true)?,
		asked: Asked {
			profile: choices.profile.as_deref(),
			model: choices.reviewer_model.as_deref(),
			effort: choices.reviewer_effort.as_deref(),
		},
		like: None,
		verifier_model: choices.verifier_model.as_deref(),
		goal: choices.goal,
		goal_source: choices.goal_source,
		variant: Some(choices.variant),
		is_deep,
		described: choices.described,
		program: more.program,
		building: more.building,
		since: more.since,
		checks: Vec::new(),
		look_at: more.look_at,
		is_by_session: false,
	};
	begun(cwd, order, more.second.as_ref(), now)
}

/// Begins a run that a session asks for by itself.
fn asked_for(given: ToStart, now: SystemTime) -> Result<Value, String> {
	let cwd = given.cwd;
	let since = given.since.map(|run| find(&run, &cwd)).transpose()?;
	let source = if given.goal.trim().is_empty() {
		"none"
	} else {
		"argument"
	};
	let order = Order {
		what: what(&cwd, given.change, given.code, false)?,
		asked: Asked {
			profile: given.profile.as_deref(),
			model: given.model.as_deref(),
			effort: given.effort.as_deref(),
		},
		like: None,
		verifier_model: None,
		goal: given.goal,
		goal_source: given.goal_source.unwrap_or_else(|| source.into()),
		variant: given.variant,
		is_deep: false,
		described: given.described,
		program: given.program,
		building: given.building,
		since,
		checks: given.checks,
		look_at: given.look_at,
		is_by_session: true,
	};
	begun(&cwd, order, given.second.as_ref(), now)
}

/// Adds a reviewer's note.
fn noted(given: Noted) -> Result<Value, String> {
	let read = given.read.map(|read| Note::Read {
		reviewer: read.reviewer,
		files: read.files,
	});
	let notes = [
		given.finding.map(Note::Finding),
		given.check.map(Note::Check),
		given.not_checked.map(Note::Gap),
		given.rechecked.map(Note::Rechecked),
		given.conclusion.map(Note::Conclusion),
		read,
	];
	let mut notes = notes.into_iter().flatten();
	let (Some(note), None) = (notes.next(), notes.next()) else {
		return Err("give one of finding, check, not_checked, rechecked, \
		            conclusion or read"
			.into());
	};
	let answer = note::add(&find(&given.run, &given.cwd)?, &note)?;
	let mut told_of = json!({"recorded": true});
	for (key, value) in answer {
		told_of[key] = value;
	}
	Ok(told_of)
}

/// Keeps that an agent of a review began, was cut off, or what it used. The
/// report is made again where it was there already: the last agent's turn may
/// end after the review.
fn cost_of_agent(run: &Path, used: Object) -> Result<(), String> {
	if !run.parent().is_some_and(|out| out.ends_with(FOLDER)) {
		return Err(format!("{} is not a run", run.display()));
	}
	let held = runs::hold(run)?;
	let state = Run::standing(run)?.0.state;
	let line = cost::line_of(used, SystemTime::now(), state != "running")?;
	note::append(run, cost::FILE, &json::line(&line))?;
	if state == "complete" {
		runs::render(run)?;
	}
	drop(held);
	runs::refresh_other(run);
	Ok(())
}

/// Does a job for the plugin itself, which is no part of a review.
///
/// # Errors
/// Why it was not done, in one line.
pub fn plugin(name: &str, input: impl Read) -> Result<Value, String> {
	match name {
		"open" => {
			let ToOpen { root, file, line } = read(input)?;
			let places = Places::here(home());
			let editor = editor::open(&root, &file, line, &places)?;
			Ok(json!({"editor": editor}))
		}
		"used" => {
			let ToCost { run, used } = read(input)?;
			cost_of_agent(&run, used)?;
			Ok(json!({"recorded": true}))
		}
		"saw" => {
			let ToLook { run, transcript } = read(input)?;
			pair::saw(&run, &transcript)?;
			Ok(json!({"looked": true}))
		}
		"where" => {
			let ToLocate { cwd } = read(input)?;
			let place = Place::of(&cwd, home().as_deref())?;
			let all = |all: &[PathBuf]| -> Value {
				all.iter().map(|one| told(one)).collect()
			};
			// Where each keeps its own, the plugin finds them itself.
			let folders = if place.is_shared() {
				&*place.folders
			} else {
				&[]
			};
			let home = home();
			let copies = home.as_ref().map_or_else(Vec::new, |home| {
				exact::copies_in(&place.folders, home)
			});
			let copies: Object = copies
				.iter()
				.map(|(run, copy)| (told(run), told(copy).into()))
				.collect();
			let costs: Object = place
				.folders
				.iter()
				.filter_map(|out| fs::read_dir(out).ok())
				.flatten()
				.flatten()
				.filter_map(|entry| {
					let run = entry.path();
					if !run.join(cost::FILE).is_file() {
						return None;
					}
					let (facts, _) = Run::standing(&run).ok()?;
					let cost = cost::of_run(&run, &facts)?;
					let mut words = cost.words();
					let time = cost.time();
					if !time.is_empty() && !cost.is_running {
						words.push_str(&format!(" · {time}"));
					}
					Some((told(&run), words.into()))
				})
				.collect();
			Ok(json!({
				"costs": costs,
				"folders": all(folders),
				"worktrees": all(&place.known()),
				"copies": copies,
			}))
		}
		"meet" => {
			let ToMeet { cwd, chat } = read(input)?;
			let home = home().ok_or("the home folder is not known")?;
			let root = runs::project_of(&cwd)?;
			let folder = handoff::folder_in(&home);
			let asked =
				handoff::meet(&folder, &root, &chat, SystemTime::now())?;
			Ok(json!({"review": asked}))
		}
		"install" => {
			let ToInstall { folder, is_update } = read(input)?;
			let copy = install::keep(&folder, is_update)?;
			Ok(copy.map_or(
				Value::Null,
				|copy| json!({"path": told(&copy.path), "version": copy.version}),
			))
		}
		_ => Err(format!("there is no job {name}")),
	}
}
