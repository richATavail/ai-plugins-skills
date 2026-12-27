//! Starts a review: finds out what it is done with, whether whoever asks may,
//! makes the run, and says which agents to launch.
//!
//! It launches none. That is for the chat that asked, whose tool for it takes
//! an effort, which a plugin's does not.

use std::{
	fs,
	path::{Path, PathBuf},
	time::SystemTime,
};

use serde_json::{Value, json};

use crate::{
	brief::{focus, on_building, prompt},
	building::Building,
	config,
	exact::{Named, State, Wanted},
	git,
	json::Object,
	look, pair,
	path::told,
	place::Place,
	program::{Program, Said},
	runs::replace,
	second::Since,
	settings::{Asked, Checklist, Chosen, Settings},
	start::{self, Change, Choices, Exactly},
	target::{self, Measurement, Parts},
	writer::{self, Checked},
};

/// What a session does once the reviewers are done.
const THEN: &str = "Launch each of agents with the Agent tool as it stands: \
	its model, its effort, its prompt. Add nothing to the prompt, least of all \
	what you think of the code or that it works. Wait until all have returned. \
	Then call review_run with action finish and this run, naming in failed \
	those that did not finish, or with is_failed where none did. It gives the \
	conclusion, what was not checked, the counts, the report, and in holds what \
	the review holds on disk until it is closed, which the person should hear. Once a finding \
	has been acted on, record it with action set, and when none is open, end \
	with action close, by agent. Do not delete the run.";

/// What to do so that a reviewer can read a copy.
const ACCESS: &str = "The reviewer reads copy, which is outside of the \
	project, so Claude Code may ask the person or refuse. They can allow it once \
	for all, in permissions.additionalDirectories of their own settings.json: \
	~/.cache/adversarial-review. Do not write that yourself. A reviewer that \
	may not read it stops: finish then with is_failed, and tell the person. For \
	the next patch of a stack, give tree as its base.";

/// What is to be reviewed.
#[derive(Clone)]
pub(crate) enum What {
	/// A change.
	Change(Change),
	/// A state and its base, by their names.
	Exact(Wanted),
	/// Existing code.
	Code {
		/// What was picked.
		target: Measurement,
		/// How it is divided; empty for one reviewer of it all.
		parts: Parts,
		/// The dimensions of a deep review.
		dimensions: Vec<String>,
	},
}

/// A review that somebody wants.
#[derive(Clone)]
pub(crate) struct Order<'a> {
	/// What of.
	pub(crate) what: What,
	/// What with.
	pub(crate) asked: Asked<'a>,
	/// For the second of two, what the first is done with: both go by its
	/// checklist and its documents.
	pub(crate) like: Option<Chosen>,
	/// For a deep review, the model that verifies; as set where it is `None`.
	pub(crate) verifier_model: Option<&'a str>,
	/// The goal; empty for a blind review.
	pub(crate) goal: String,
	/// Where that is from.
	pub(crate) goal_source: String,
	/// `generic` or `wovenspec`; `None` where nobody said.
	pub(crate) variant: Option<String>,
	/// Whether it is a deep one.
	pub(crate) is_deep: bool,
	/// What is reviewed, in words.
	pub(crate) described: String,
	/// The run of an earlier review, for what changed since.
	pub(crate) since: Option<PathBuf>,
	/// What the writer states of their own checks.
	pub(crate) checks: Vec<Checked>,
	/// Places that the reviewer is asked about once it has concluded.
	pub(crate) look_at: Vec<String>,
	/// What there is to run; as set where nobody said.
	pub(crate) program: Option<Said>,
	/// What is said of building: `none`, or as set where nobody said.
	pub(crate) building: Option<String>,
	/// Whether a session asks by itself, and not a person.
	pub(crate) is_by_session: bool,
}

/// What a session does besides where there are two reviews.
const COMPARE: &str = " There are two reviews of the same state here, this run \
	and the one in second, with an agent each. Tell neither agent of the \
	other. Finish each run as above, then call review_run with action compare \
	and this run, and do what it says. Each run is settled and closed by \
	itself, a defect that both found in both.";

/// What a session does besides where the reviewer is asked about places.
const ASKS: &str = " The places in look_at reach the reviewer with the answer \
	to its first conclusion, so that they do not steer it: tell it nothing of \
	them, nor that something is to come.";

/// How many agents there are of what, such as `2 agents: opus at high effort`.
fn costs(count: usize, chosen: &Chosen) -> String {
	let agents = if count == 1 { "agent" } else { "agents" };
	format!(
		"{count} {agents}: {} at {} effort",
		chosen.model, chosen.effort
	)
}

/// The agents of a review that is not a deep one.
fn agents(run: &Path, root: &Path, parts: &Parts, chosen: &Chosen) -> Value {
	let agent = |name: &str, prompt: String| {
		json!({
			"description": format!("Adversarial review{name}"),
			"subagent_type": "general-purpose",
			"model": chosen.agent_model,
			"effort": chosen.effort,
			"prompt": prompt,
		})
	};
	if parts.is_empty() {
		return json!([agent("", prompt(run, root, None, true))]);
	}
	let is_only = parts.len() == 1;
	let all = parts.iter().map(|(id, _)| {
		let name = if is_only {
			String::new()
		} else {
			format!(" {id}")
		};
		agent(&name, prompt(run, root, Some(id), is_only))
	});
	all.collect()
}

/// What to look for in each dimension of a deep review.
fn dimensions(
	settings: &Settings,
	chosen: &Chosen,
	is_path: bool,
	names: &[String],
) -> Result<Value, String> {
	let one = |name: &String| {
		settings
			.focus(name)
			.or_else(|| focus(&chosen.checklist, is_path, name))
			.map(|focus| json!({"name": name, "focus": focus}))
			.ok_or_else(|| {
				format!(
					"nothing says what to look for in the dimension '{name}'; \
					 [deep.focus] can"
				)
			})
	};
	names.iter().map(one).collect()
}

/// Has a review begin at the state that an earlier one saw, unless it was given
/// a base.
fn start_from(
	root: &Path,
	since: &Since,
	order: &mut Order<'_>,
) -> Result<(), String> {
	if order.is_deep {
		return Err("a second look is by one reviewer, who answers for the \
		            whole list, so it is not deep"
			.into());
	}
	let What::Exact(wanted) = &mut order.what else {
		return Err("a second look is at an exact state: give the scope \
		            staged, commit, tree or patch"
			.into());
	};
	let is_patch = matches!(wanted.named, Named::Patch(_));
	if wanted.base.is_some() && !is_patch {
		// The change is measured from there, as without an earlier review.
		return Ok(());
	}
	let name = format!("{}^{{tree}}", since.tree);
	let asked = ["rev-parse", "--verify", "-q", "--end-of-options", &name];
	if !git::run(root, &asked).is_ok_and(|ran| ran.status.success()) {
		return Err(format!(
			"what the review {} saw is no longer in the repository: git \
			 removes after some weeks what nothing refers to. Review the change \
			 as a whole",
			since.run_id
		));
	}
	wanted.since = Some(since.tree.clone());
	Ok(())
}

/// Starts two reviews of the same, the second done with something else or, with
/// `goal`, for something else, and says how they go on.
///
/// # Errors
/// Why they are not, with nothing made.
pub(crate) fn launch_two(
	cwd: &Path,
	order: Order<'_>,
	second: Asked<'_>,
	goal: Option<String>,
	home: Option<&Path>,
	now: SystemTime,
) -> Result<Value, String> {
	let is_other = second.profile.or(second.model).or(second.effort).is_some();
	if !is_other && goal.is_none() {
		return Err("second needs a profile, model, effort or goal: what the \
		            other review is done with, or what for"
			.into());
	}
	// With another goal alone it is done as the first is.
	let second = if is_other { second } else { order.asked };
	if order.is_deep {
		return Err(
			"a deep review has several reviewers already, so there is \
		            no second to it"
				.into(),
		);
	}
	if !matches!(order.what, What::Exact(_)) {
		return Err("two reviews have to see the same, which only an exact \
		            state is: give the scope staged, commit, tree or patch"
			.into());
	}
	let root = git::root(cwd)?.unwrap_or_else(|| cwd.to_owned());
	let settings = Settings::read(&root, home)?;
	let chosen = settings.choose(second, order.is_by_session)?;
	if order.is_by_session {
		settings.allow(&chosen, &root, home)?;
	}
	let (goal, goal_source) = match goal {
		None => (order.goal.clone(), order.goal_source.clone()),
		Some(goal) if goal.trim().is_empty() => (goal, "none".into()),
		Some(goal) => (goal, "argument".into()),
	};
	let other = Order {
		asked: second,
		goal,
		goal_source,
		like: Some(settings.choose(order.asked, order.is_by_session)?),
		..order.clone()
	};
	let is_by_session = order.is_by_session;
	let current = Place::of(&root, home)?.out.join("current");
	let shown = fs::read_to_string(&current);
	let mut first = launch(cwd, order, home, now)?;
	let run_of = |told_of: &Value| told_of["run"].as_str().map(PathBuf::from);
	let Some(run) = run_of(&first) else {
		return Ok(first);
	};
	let made = launch(cwd, other, home, now).and_then(|mut second| {
		let other = run_of(&second).ok_or("there is nothing to review")?;
		let told = second.as_object_mut();
		let asked_as = told.and_then(|told| told.remove("asked_as"));
		let joined =
			if first["tree"] == second["tree"] {
				pair::join(&run, &other, asked_as)
			} else {
				Err("what is staged changed while the reviews began; start them \
			     again"
				.into())
			};
		joined.inspect_err(|_| pair::undo(&other, home))?;
		// They are said once.
		for key in ["then", "access", "stat", look::FIELD] {
			second.as_object_mut().and_then(|told| told.remove(key));
		}
		Ok(second)
	});
	let mut second = made.inspect_err(|_| {
		pair::undo(&run, home);
		// The pane shows the review that it did.
		let _ = match &shown {
			Ok(shown) => replace(&current, shown),
			Err(_) => fs::remove_file(&current).map_err(|e| e.to_string()),
		};
	})?;
	let agents = second["agents"].take();
	if let (Some(all), Value::Array(agents)) =
		(first["agents"].as_array_mut(), agents)
	{
		all.extend(agents);
	}
	second
		.as_object_mut()
		.and_then(|told| told.remove("agents"));
	let costs = |of: &Value| of["costs"].as_str().unwrap_or("").to_owned();
	first["costs"] =
		format!("{}, and {}", costs(&first), costs(&second)).into();
	if is_by_session {
		let then = first["then"].as_str().unwrap_or(THEN);
		first["then"] = format!("{then}{COMPARE}").into();
	}
	first["second"] = second;
	Ok(first)
}

/// Starts it, and says how it goes on.
///
/// # Errors
/// Why it is not, with nothing made.
pub(crate) fn launch(
	cwd: &Path,
	mut order: Order<'_>,
	home: Option<&Path>,
	now: SystemTime,
) -> Result<Value, String> {
	let root = match &order.what {
		What::Change(_) | What::Exact(_) => git::root(cwd)?.ok_or(
			"this is no git repository, so there is no change to review",
		)?,
		What::Code { target, .. } => target.root.clone(),
	};
	let settings = Settings::read(&root, home)?;
	let mut chosen = settings.choose(order.asked, order.is_by_session)?;
	if let Some(first) = &order.like {
		let own = (&chosen.checklist, &chosen.documents);
		if own != (&first.checklist, &first.documents) {
			chosen.asked_as = Some(first.profile.clone());
		}
		chosen.checklist = first.checklist.clone();
		chosen.documents.clone_from(&first.documents);
	}
	if order.is_by_session {
		settings.allow(&chosen, &root, home)?;
	}
	look::check(&order.look_at)?;
	if !order.checks.is_empty() {
		settings.allow_checks()?;
		writer::check(&order.checks)?;
	}
	let since = order.since.as_deref().map(Since::read).transpose()?;
	if let Some(since) = &since {
		start_from(&root, since, &mut order)?;
	}
	if !matches!(order.what, What::Code { .. })
		&& chosen.checklist == Checklist::Plan
	{
		return Err("the checklist for plans is for a text as it stands, and \
		            not a change: give the file as code, which is --path for \
		            a person"
			.into());
	}
	let place = if git::root(&root)?.is_some() {
		Place::of(&root, home)?
	} else {
		Place::own(root.clone())
	};
	let kept = place.note;
	// Before anything is made, since it may be refused.
	let verifier = settings.verifier(order.verifier_model)?;
	let is_off = order.is_by_session && settings.is_without_wovenspec();
	let state = match &order.what {
		What::Exact(wanted) => Some(State::find(&root, wanted, home, now)?),
		_ => None,
	};
	let building =
		Building::of(order.building.as_deref(), settings.building())?;
	let is_none = building == Building::None;
	if is_none && order.program.as_ref().is_some_and(|said| !said.none) {
		return Err(
			"with building none nothing is built or run, so no program \
		            goes with it: leave out the one or the other"
				.into(),
		);
	}
	let program = match &state {
		Some(_) if is_none => None,
		Some(state) => Program::of(order.program, settings.program(), state)?,
		None if order.program.is_some_and(|said| !said.none) => {
			return Err("a program goes with an exact state only: the live \
			            files change while they are reviewed, so nothing could \
			            say what it was built from. Give the scope staged, \
			            commit, tree or patch"
				.into());
		}
		None => None,
	};
	// Its tools answer on the live files, whatever the reviewer reads.
	let is_apart = state.as_ref().is_some_and(|state| !state.is_live);
	let has_wovenspec = root.join("wovenspec.toml").is_file();
	let variant = match order.variant {
		Some(variant) if is_apart && variant == "wovenspec" => {
			return Err("the wovenspec tools answer on the live files, which \
			            are not in the state to be reviewed: give generic as \
			            the variant"
				.into());
		}
		Some(variant) if is_off && variant == "wovenspec" => {
			return Err("the wovenspec review is switched off here, by \
			            no_wovenspec in the settings: leave out variant"
				.into());
		}
		Some(variant) => variant,
		None if is_off => "generic".into(),
		None if has_wovenspec && !is_apart => {
			return Err("this project has a wovenspec.toml: give variant, \
			            wovenspec if the wovenspec_* tools are connected in \
			            this session, else generic"
				.into());
		}
		None => "generic".into(),
	};
	let choices = Choices {
		goal: order.goal,
		goal_source: order.goal_source,
		variant,
		mode: if order.is_deep { "deep" } else { "base" }.into(),
		chosen: chosen.clone(),
		is_by_session: order.is_by_session,
		described: order.described,
		place,
		program,
		folders: building.folders(home),
		building,
		since: since.clone(),
		checks: order.checks,
	};
	let ignored = config::ignored(&root, home)?;
	// How to see what a copy no longer has, for whoever verifies.
	let mut was = String::new();
	let (mut told_of, names, parts, is_git, run, read) = match order.what {
		What::Change(change) => {
			let names =
				dimensions(&settings, &chosen, false, &change.dimensions)?;
			let begun = start::on_change(&root, &change, &choices, home, now)?;
			let Some(begun) = begun else {
				return Ok(json!({
					"run": null, "why": "there is nothing to review"
				}));
			};
			let told_of = json!({
				"run": told(&begun.run),
				"root": told(&begun.root),
				"diff_command": begun.diff_command,
				"stat": begun.stat,
				"untracked": begun.untracked,
			});
			(told_of, names, Parts::new(), true, begun.run, root.clone())
		}
		What::Exact(wanted) => {
			let names =
				dimensions(&settings, &chosen, false, &wanted.dimensions)?;
			let state = state.ok_or("there is no state to review")?;
			let mut notes = state.notes()?;
			notes.extend(since.iter().flat_map(Since::notes));
			let left = since.iter().flat_map(|one| one.left_over());
			let left: Vec<&str> = left.collect();
			if !left.is_empty() {
				notes.push(format!(
					"Taken over, since the last look did not find them gone: {}.",
					left.join(", ")
				));
			}
			if is_apart && has_wovenspec {
				notes.push(
					"The wovenspec review is left out: its tools answer on the \
					 live files, which are not in that state."
						.into(),
				);
			}
			let (kind, base) = (state.kind, state.base.clone());
			let tree = state.tree.clone();
			let begun = start::on_exact(state, &wanted, &choices, home, now)?;
			let begun = match begun {
				Exactly::Begun(begun) => begun,
				Exactly::Nothing(more) => {
					notes.extend(more);
					return Ok(json!({
						"run": null, "why": "there is nothing to review",
						"notes": notes,
					}));
				}
			};
			notes.extend(begun.notes);
			if !begun.lacks.is_empty() {
				notes.push(begun.lacks);
			}
			was = format!(
				"The change as a patch is in {}/change.patch, and {} shows it. \
				 What was there before is only in the repository: ask git for \
				 it by the first of the two ids, and open no file there.",
				told(&begun.run),
				begun.diff_command
			);
			let told_of = json!({
				"run": told(&begun.run),
				"root": told(&root),
				"kind": kind,
				"base": base,
				"tree": tree,
				"copy": told(&begun.copy),
				"diff_command": begun.diff_command,
				"stat": begun.stat,
				"notes": notes,
				"access": ACCESS,
			});
			// The copy is no repository, and its paths are what is cited.
			(told_of, names, Parts::new(), false, begun.run, begun.copy)
		}
		What::Code {
			target,
			parts,
			dimensions: given,
		} => {
			let names = dimensions(&settings, &chosen, true, &given)?;
			let parts = if parts.is_empty() {
				vec![("P1".to_owned(), vec![".".to_owned()])]
			} else {
				parts
			};
			let parts = target::divide(&target, &parts)?;
			let run = start::on_code(
				&target, &parts, &given, &choices, &ignored, now,
			)?;
			let told_of = json!({
				"run": told(&run),
				"root": told(&root),
				"is_git": target.is_git,
			});
			(told_of, names, parts, target.is_git, run, root.clone())
		}
	};
	if !kept.is_empty() {
		let notes = told_of["notes"].as_array().cloned().unwrap_or_default();
		let kept = Value::from(kept);
		told_of["notes"] = notes.into_iter().chain([kept]).collect();
	}
	if !order.look_at.is_empty() {
		look::keep(&run, &order.look_at)
			.inspect_err(|_| pair::undo(&run, home))?;
		told_of[look::FIELD] = order.look_at.len().into();
	}
	told_of["building"] = choices.building.told();
	if let Some(first) = &chosen.asked_as {
		// For who joins the two: it says that there is a first.
		told_of["asked_as"] = first.clone().into();
	}
	if !order.is_deep {
		let agents = agents(&run, &root, &parts, &chosen);
		let count = agents.as_array().map_or(0, Vec::len);
		told_of["costs"] = costs(count, &chosen).into();
		told_of["agents"] = agents;
		if order.is_by_session {
			let asks = if order.look_at.is_empty() { "" } else { ASKS };
			told_of["then"] = format!("{THEN}{asks}").into();
		}
		return Ok(told_of);
	}
	let count = names.as_array().map_or(0, Vec::len) * parts.len().max(1);
	let every = if verifier.batch == 1 {
		"every finding".to_owned()
	} else {
		format!("every {} findings", verifier.batch)
	};
	told_of["costs"] = format!(
		"{}, then {} at {} effort to verify, 1 for {every}",
		costs(count, &chosen),
		verifier.model,
		verifier.effort,
	)
	.into();
	let mut args = Object::new();
	let mut add = |key: &str, value: Value| {
		args.insert(key.to_owned(), value);
	};
	add("runDir", told(&run).into());
	add("repoRoot", told(&read).into());
	add("isGit", is_git.into());
	if !was.is_empty() {
		add("change", was.into());
	}
	if parts.is_empty() {
		add("brief", prompt(&run, &root, None, true).into());
	} else {
		add("parts", parts.iter().map(|(id, _)| id.clone()).collect());
	}
	if let Some(words) = on_building(&choices.building, &choices.folders, true)
	{
		add("building", words.into());
	}
	add("dimensions", names);
	add("reviewerModel", chosen.agent_model.into());
	add("reviewerEffort", chosen.effort.into());
	add("verifierModel", verifier.agent_model.into());
	add("verifierEffort", verifier.effort.into());
	add("verifierBatch", verifier.batch.into());
	told_of["workflow"] = args.into();
	Ok(told_of)
}
