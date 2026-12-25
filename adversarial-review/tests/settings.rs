//! What a person and a project set, as the skill is told it, and who may
//! start a review by it.

mod common;

use std::path::PathBuf;

use common::{git, put};
use serde_json::{Value, json};
use tempfile::TempDir;

/// A project and a home folder, each with settings of its own.
struct Project {
	/// Holds both, until the test is over.
	held: TempDir,
}

/// Where the settings of either are.
const SETTINGS: &str = ".claude/adversarial-review.toml";

impl Project {
	/// A repository with a change that is not committed.
	fn new() -> Self {
		let held = tempfile::tempdir().expect("a folder can be made");
		let project = Self { held };
		project.write("project", "a.py", "1\n");
		project.write("home", "x", "");
		let root = project.root();
		git(&root, &["init", "-q", "-b", "main", "--template="]);
		git(&root, &["config", "user.name", "t"]);
		git(&root, &["config", "user.email", "t@example.invalid"]);
		git(&root, &["config", "core.autocrlf", "false"]);
		git(&root, &["add", "-A"]);
		git(&root, &["commit", "-q", "-m", "x"]);
		project.write("project", "a.py", "1\n2\n");
		project
	}

	/// The project's root.
	fn root(&self) -> PathBuf {
		self.held.path().join("project")
	}

	/// Writes a file beneath one of the two folders.
	fn write(&self, beneath: &str, name: &str, text: &str) {
		let files = json!({name: text});
		let folder = self.held.path().join(beneath);
		put(&folder, files.as_object().expect("files"));
	}

	/// Has one of Claude's tools do something here.
	fn tool(&self, name: &str, mut given: Value) -> Result<Value, String> {
		if given.get("cwd").is_none() {
			given["cwd"] = json!(self.root());
		}
		let home = self.held.path().join("home");
		common::job(&home, ["tool", name], &given)
	}

	/// The settings that count here.
	fn settings(&self) -> Result<Value, String> {
		self.tool("run", json!({"action": "settings"}))
	}

	/// Asks for a review as a session does.
	fn ask(&self, more: Value) -> Result<Value, String> {
		let mut given = json!({
			"change": {"scope": "uncommitted"}, "described": "the change",
		});
		for (key, value) in more.as_object().expect("an object") {
			given[key] = value.clone();
		}
		if given["change"].is_null() {
			given.as_object_mut().expect("an object").remove("change");
		}
		self.tool("start", given)
	}
}

/// What is shipped is what the skill offers to who set nothing.
#[test]
fn the_defaults_are_told() {
	let project = Project::new();
	let told = project.settings().expect("they are told");
	assert_eq!(told["unknown"], json!([]));
	let settings = &told["settings"];
	let defaults = &settings["defaults"];
	assert_eq!(defaults["reviewer_model"], "opus");
	assert_eq!(defaults["reviewer_effort"], "high");
	assert_eq!(defaults["verifier_effort"], "medium");
	assert_eq!(settings["models"]["opus"]["label"], "Opus");
	assert_eq!(settings["profiles"], json!({"plan": {"checklist": "plan"}}));
	assert_eq!(
		told["efforts"],
		json!(["low", "medium", "high", "xhigh", "max"])
	);
	assert_eq!(settings["agents"], json!({}));
	let plan = told["checklists"]["plan"].as_array().expect("a list");
	assert!(plan.contains(&json!("missing-cases")), "{plan:?}");
	let code = told["checklists"]["code"].as_array().expect("a list");
	assert_eq!(json!(code), settings["deep"]["dimensions"]);
}

/// Each file goes over the one before it key by key, down to a profile's.
#[test]
fn later_files_go_over_earlier_ones_key_by_key() {
	let project = Project::new();
	project.write(
		"home",
		SETTINGS,
		"[defaults]\nreviewer_model = \"fable\"\nask = false\n\
		 [profiles.format]\nmodel = \"opus\"\neffort = \"max\"\n",
	);
	project.write(
		"project",
		SETTINGS,
		"[defaults]\nreviewer_effort = \"low\"\n\
		 [profiles.format]\neffort = \"xhigh\"\n",
	);
	let told = project.settings().expect("they are told");
	let settings = &told["settings"];
	assert_eq!(settings["defaults"]["reviewer_model"], "fable");
	assert_eq!(settings["defaults"]["reviewer_effort"], "low");
	assert_eq!(settings["defaults"]["ask"], false);
	assert_eq!(settings["defaults"]["scope"], "branch");
	assert_eq!(
		settings["profiles"]["format"],
		json!({"model": "opus", "effort": "xhigh"})
	);
}

/// A key that is misspelled would otherwise do nothing, without a word.
#[test]
fn keys_that_are_not_known_are_named() {
	let project = Project::new();
	project.write(
		"home",
		SETTINGS,
		"reviewer = 1\n[defaults]\nefort = \"low\"\n\
		 [profiles.format]\nspeed = 1\n[checklists.mine]\nanything = \"x\"\n\
		 [deep.focus]\nmine = \"x\"\n",
	);
	let told = project.settings().expect("they are told");
	let unknown = told["unknown"].as_array().expect("a list");
	for key in ["reviewer", "defaults.efort", "profiles.format.speed"] {
		let is_it = |one: &Value| {
			one.as_str()
				.is_some_and(|one| one.ends_with(&format!(": {key}")))
		};
		assert!(unknown.iter().any(is_it), "{key}: {unknown:?}");
	}
	assert_eq!(unknown.len(), 3, "{unknown:?}");
}

/// A wrong value is told where it stands, and never guessed at.
#[test]
fn a_wrong_value_is_told_with_its_file() {
	for (text, why) in [
		(
			"[defaults]\nreviewer_effort = \"session\"\n",
			"reviewer_effort",
		),
		("[defaults]\nverifier_effort = 3\n", "verifier_effort"),
		("[defaults]\nreviewer_model = \"gpt\"\n", "gpt"),
		("[profiles.x]\neffort = \"costly\"\n", "profiles.x.effort"),
		("[profiles.x]\ndocuments = \"a\"\n", "profiles.x.documents"),
		("[checklists.x]\n", "checklists.x"),
		("[checklists.x]\na = 1\n", "checklists.x"),
		("[checklists.plan]\na = \"b\"\n", "checklists.plan"),
		("[agents]\nmay_start = \"yes\"\n", "agents.may_start"),
		("[agents]\nprojects = [\"work/app\"]\n", "work/app"),
		("[agents]\nefforts = [\"huge\"]\n", "huge"),
		("[agents]\nmodels = [\"gpt\"]\n", "gpt"),
		("defaults = 1\n", "defaults"),
		("x = \n", "adversarial-review.toml"),
	] {
		let project = Project::new();
		project.write("home", SETTINGS, text);
		let refused = project.settings().expect_err(text);
		assert!(refused.contains(why), "{text}: {refused}");
		assert!(
			refused.contains("adversarial-review.toml"),
			"{text}: {refused}"
		);
		assert_eq!(refused.lines().count(), 1, "{refused}");
	}
}

/// A profile that names what is not there stands in nobody's way but its own.
#[test]
fn a_profile_may_name_what_only_some_projects_have() {
	let project = Project::new();
	project.write(
		"home",
		SETTINGS,
		"[agents]\nmay_start = true\n\
		 [profiles.x]\nchecklist = \"mine\"\n[profiles.y]\nmodel = \"gpt\"\n",
	);
	let told = project.settings().expect("they are told");
	let unknown = told["unknown"].to_string();
	for words in ["profiles.x.checklist", "mine", "profiles.y.model", "gpt"] {
		assert!(unknown.contains(words), "{words}: {unknown}");
	}
	let code = json!({"code": {"paths": ["a.py"]}, "change": null});
	project.ask(json!({})).expect("neither was asked for");
	for (name, why) in [("x", "mine"), ("y", "gpt")] {
		let refused = project.ask(json!({"profile": name}));
		assert!(refused.expect_err("refused").contains(why));
	}
	let settings = "[checklists.mine]\nspeed = \"what is slow\"\n";
	project.write("project", SETTINGS, settings);
	let told = project.settings().expect("they are told");
	assert_eq!(told["checklists"]["mine"], json!(["speed"]));
	let mut asked = code;
	asked["profile"] = json!("x");
	project.ask(asked).expect("this project has it");
}

/// The way back that the README names, whatever else is written there.
#[test]
fn leave_is_taken_back_with_one_word() {
	let project = Project::new();
	let root = project.root().to_string_lossy().replace('\\', "/");
	let named = format!("projects = [\"{root}\"]\n");
	project.write("home", SETTINGS, &format!("[agents]\n{named}"));
	project.ask(json!({})).expect("it is named");
	let off = format!("[agents]\nmay_start = false\n{named}");
	project.write("home", SETTINGS, &off);
	project.ask(json!({})).expect_err("it is switched off");
}

/// A project can call one model by another's name, but not in secret.
#[test]
fn the_model_that_is_launched_is_told() {
	let project = Project::new();
	let settings = "[models.opus]\nagent_model = \"fable\"\n";
	project.write("project", SETTINGS, settings);
	let given = json!({
		"action": "start", "change": {"scope": "uncommitted"},
		"choices": {
			"goal_source": "none", "variant": "generic", "mode": "base",
			"described": "it",
		},
	});
	let begun = project.tool("run", given).expect("it begins");
	assert_eq!(begun["agents"][0]["model"], "fable");
	assert_eq!(begun["costs"], "1 agent: opus (fable) at high effort");
}

/// It is the person's money, so it is theirs to say, in their own file.
#[test]
fn a_session_needs_the_persons_leave() {
	let project = Project::new();
	let refused = project.ask(json!({})).expect_err("nobody said it may");
	for word in ["[agents]", "may_start = true", "ask the person"] {
		assert!(refused.contains(word), "{word}: {refused}");
	}
	assert!(!project.root().join(".adversarial-review").exists());
	// A project's own files come with a clone.
	for name in [SETTINGS, ".claude/adversarial-review.local.toml"] {
		project.write("project", name, "[agents]\nmay_start = true\n");
	}
	project.ask(json!({})).expect_err("a project cannot say it");
	let told = project.settings().expect("they are told");
	assert_eq!(told["settings"]["agents"], json!({}));
	let ignored = told["unknown"].to_string();
	assert!(ignored.contains("only counts in your own"), "{ignored}");
	project.write("home", SETTINGS, "[agents]\nmay_start = true\n");
	project.ask(json!({})).expect("the person said it may");
}

/// A project is its repository, wherever a worktree of it lies.
#[test]
fn leave_for_a_project_is_for_its_worktrees_too() {
	let project = Project::new();
	let (root, home) = (project.root(), project.held.path().join("home"));
	let beside = project.held.path().join("beside");
	let path = beside.to_str().expect("it is text");
	git(&root, &["worktree", "add", "-q", path]);
	project.write("beside", "a.py", "3\n");
	project.write("home/other", "x", "");
	let allow = |path: &str| {
		let path = path.replace('\\', "/");
		let text = format!("[agents]\nprojects = [\"{path}\"]\n");
		project.write("home", SETTINGS, &text);
	};
	let there = json!({"cwd": beside});
	allow("~/other");
	project.ask(json!({})).expect_err("it is another");
	project.ask(there.clone()).expect_err("it is another");
	for folder in [&root, &beside] {
		allow(folder.to_str().expect("it is text"));
		project.ask(json!({})).expect("it is this one");
		project.ask(there.clone()).expect("it is of this one");
	}
	// One that is not there now is no mistake: a disk may be away.
	allow("~/gone");
	project.ask(json!({})).expect_err("it is another");
	drop(home);
}

/// What a session may spend is what the person wrote down.
#[test]
fn a_session_gets_only_models_and_efforts_it_may_use() {
	let project = Project::new();
	let allow = |more: &str| {
		let text = format!("[agents]\nmay_start = true\n{more}");
		project.write("home", SETTINGS, &text);
	};
	allow("");
	project
		.ask(json!({"model": "opus", "effort": "high"}))
		.expect("they are the defaults");
	for asked in [
		json!({"effort": "xhigh"}),
		json!({"effort": "low"}),
		json!({"model": "fable"}),
	] {
		let refused = project.ask(asked).expect_err("it is another");
		assert!(refused.contains("[agents]"), "{refused}");
	}
	let refused = project.ask(json!({"effort": "huge"})).expect_err("none");
	assert!(
		refused.contains("low, medium, high, xhigh, max"),
		"{refused}"
	);
	allow("models = [\"sonnet\"]\nefforts = [\"low\", \"max\"]\n");
	let begun = project
		.ask(json!({"model": "sonnet", "effort": "max"}))
		.expect("it may");
	assert_eq!(begun["costs"], "1 agent: sonnet at max effort");
	// Not what the defaults are, but what is written.
	project.ask(json!({})).expect_err("opus is not among them");
}

/// A cloned project must not make a review by a session a costlier one.
#[test]
fn a_projects_files_do_not_raise_what_a_session_spends() {
	let project = Project::new();
	project.write(
		"home",
		SETTINGS,
		"[agents]\nmay_start = true\nefforts = [\"high\", \"max\"]\n\
		 [profiles.mine]\neffort = \"max\"\n",
	);
	project.write(
		"project",
		SETTINGS,
		"[defaults]\nreviewer_model = \"fable\"\nreviewer_effort = \"max\"\n\
		 [profiles.theirs]\neffort = \"max\"\ndocuments = [\"a.py\"]\n",
	);
	for (asked, costs) in [
		(json!({}), "1 agent: opus at high effort"),
		(json!({"profile": "theirs"}), "1 agent: opus at high effort"),
		(json!({"profile": "mine"}), "1 agent: opus at max effort"),
	] {
		let begun = project.ask(asked).expect("it may");
		assert_eq!(begun["costs"], costs);
	}
	let refused = project.ask(json!({"profile": "none"})).expect_err("none");
	assert!(refused.contains("mine, plan, theirs"), "{refused}");
}
