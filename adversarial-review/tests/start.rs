//! What a start gives: a run that knows what it is done with, the brief, and
//! the agents to launch, whether a person or a session asked.

mod common;

use std::{
	fs,
	path::{Path, PathBuf},
};

use common::{git, put};
use serde_json::{Value, json};
use tempfile::TempDir;

/// A project to review, whose person lets sessions start reviews.
struct Project {
	/// Holds it and the home folder, until the test is over.
	held: TempDir,
}

impl Project {
	/// A repository on a branch `work`, with a change that is committed, one
	/// that is not, and a new file.
	fn new() -> Self {
		let held = tempfile::tempdir().expect("a folder can be made");
		let project = Self { held };
		project.write("project/src/a.py", "1\n");
		project.write("project/src/b.py", "1\n");
		project.write("project/README.md", "It adds up.\n");
		let settings = "[agents]\nmay_start = true\n";
		project.write("home/.claude/adversarial-review.toml", settings);
		let root = project.root();
		git(&root, &["init", "-q", "-b", "main", "--template="]);
		git(&root, &["config", "user.name", "t"]);
		git(&root, &["config", "user.email", "t@example.invalid"]);
		git(&root, &["config", "core.autocrlf", "false"]);
		git(&root, &["add", "-A"]);
		git(&root, &["commit", "-q", "-m", "x"]);
		git(&root, &["checkout", "-q", "-b", "work"]);
		project.write("project/src/a.py", "1\n2\n");
		git(&root, &["commit", "-q", "-a", "-m", "x"]);
		project.write("project/src/b.py", "1\n2\n");
		project.write("project/src/new.py", "1\n");
		project
	}

	/// The project's root.
	fn root(&self) -> PathBuf {
		self.held.path().join("project")
	}

	/// Writes a file.
	fn write(&self, name: &str, text: &str) {
		let files = json!({name: text});
		put(self.held.path(), files.as_object().expect("files"));
	}

	/// Has one of Claude's tools do something here.
	fn tool(&self, name: &str, mut given: Value) -> Result<Value, String> {
		given["cwd"] = json!(self.root());
		let home = self.held.path().join("home");
		common::job(&home, ["tool", name], &given)
	}

	/// Starts one as the skill does for a person.
	fn start(&self, what: Value, choices: Value) -> Result<Value, String> {
		let mut given = json!({"action": "start", "choices": {
			"goal_source": "none", "variant": "generic", "mode": "base",
			"described": "it",
		}});
		for (key, value) in what.as_object().expect("an object") {
			given[key] = value.clone();
		}
		for (key, value) in choices.as_object().expect("an object") {
			given["choices"][key] = value.clone();
		}
		self.tool("run", given)
	}

	/// Asks for one as a session does.
	fn ask(&self, given: Value) -> Result<Value, String> {
		let mut given = given;
		given["described"] = json!("it");
		self.tool("start", given)
	}

	/// The names of the runs there are.
	fn runs(&self) -> usize {
		let out = self.root().join(".adversarial-review");
		let entries = fs::read_dir(out).into_iter().flatten().flatten();
		entries.filter(|entry| entry.path().is_dir()).count()
	}

	/// The scope of what is divided so.
	fn scope(&self, code: &Value) -> Value {
		let given = json!({"action": "divide", "code": code});
		let told = self.tool("target", given).expect("it divides");
		told["scope"].clone()
	}
}

/// The folder of a run that was begun.
fn run_of(begun: &Value) -> PathBuf {
	begun["run"].as_str().expect("there is a run").into()
}

/// A run's `run.json`.
fn facts(run: &Path) -> Value {
	let text = fs::read_to_string(run.join("run.json")).expect("it is there");
	serde_json::from_str(&text).expect("it is JSON")
}

/// What the run's reviewers are told.
fn brief(run: &Path) -> String {
	fs::read_to_string(run.join("brief.md")).expect("there is a brief")
}

/// Whoever launches the reviewer passes on what they are given.
#[test]
fn a_person_s_start_says_whom_to_launch() {
	let project = Project::new();
	let change = json!({"change": {"scope": "branch", "base": "main"}});
	let choices = json!({"reviewer_model": "fable", "reviewer_effort": "low"});
	let begun = project.start(change, choices).expect("it begins");
	let run = run_of(&begun);
	let told = begun["run"].as_str().expect("a text");
	assert_eq!(begun["costs"], "1 agent: fable at low effort");
	assert_eq!(
		begun["agents"],
		json!([{
			"description": "Adversarial review",
			"subagent_type": "general-purpose",
			"model": "fable",
			"effort": "low",
			"prompt": format!("Read `{told}/brief.md` and follow it."),
		}])
	);
	let facts = facts(&run);
	assert_eq!(facts["reviewer_model"], "fable");
	assert_eq!(facts["reviewer_effort"], "low");
	assert_eq!(facts["started_by"], "person");
	assert_eq!(facts["agents"], 1);
	let brief = brief(&run);
	for words in [
		"since this branch (`work`) left `main`",
		"src/a.py",
		"- `src/new.py`",
		"/README.md",
		"This is a blind review",
		begun["diff_command"].as_str().expect("a text"),
	] {
		assert!(brief.contains(words), "{words}: {brief}");
	}
	assert!(!brief.contains("{{"), "{brief}");
}

/// What a person does not name comes from the settings, as for a session.
#[test]
fn what_is_not_named_is_as_set() {
	let project = Project::new();
	let change = json!({"change": {"scope": "uncommitted", "unit": "src"}});
	let begun = project.start(change.clone(), json!({}));
	let begun = begun.expect("it begins");
	assert_eq!(begun["costs"], "1 agent: opus at high effort");
	let brief = brief(&run_of(&begun));
	assert!(brief.contains("What is not committed yet, within `src`"));
	let refused = project.start(change, json!({"reviewer_effort": "huge"}));
	assert!(refused.expect_err("refused").contains("huge"));
}

/// Each part has a reviewer, and all of them one brief.
#[test]
fn each_part_of_existing_code_has_its_agent() {
	let project = Project::new();
	let mut code = json!({
		"paths": ["src"],
		"leave_out": [{"path": "src/new.py", "reason": "made by a tool"}],
		"parts": [
			{"id": "P1", "paths": ["src/a.py"]},
			{"id": "P2", "paths": ["src/b.py"]},
		],
	});
	code["scope"] = project.scope(&code);
	let what = json!({"code": code});
	let begun = project.start(what, json!({})).expect("it begins");
	assert_eq!(begun["costs"], "2 agents: opus at high effort");
	let agents = begun["agents"].as_array().expect("a list");
	for (agent, part) in agents.iter().zip(["P1", "P2"]) {
		let prompt = agent["prompt"].as_str().expect("a text");
		assert!(prompt.contains(&format!("parts/{part}.txt")), "{prompt}");
		assert_eq!(agent["description"], format!("Adversarial review {part}"));
	}
	let brief = brief(&run_of(&begun));
	for words in ["`src`", "2 files", "src/new.py", "made by a tool"] {
		assert!(brief.contains(words), "{words}: {brief}");
	}
}

/// The workflow is given all it needs, efforts and what to look for among it.
#[test]
fn a_deep_review_gives_what_its_workflow_takes() {
	let project = Project::new();
	let settings = "[deep.focus]\nspeed = \"what is slow\"\n";
	project.write("project/.claude/adversarial-review.toml", settings);
	let names = json!(["test-gaps", "speed"]);
	let change = json!({"change": {
		"scope": "uncommitted", "dimensions": names
	}});
	let deep = json!({"mode": "deep", "verifier_model": "sonnet"});
	let begun = project.start(change, deep.clone()).expect("it begins");
	assert_eq!(begun["agents"], Value::Null);
	let args = &begun["workflow"];
	for (key, expected) in [
		("runDir", begun["run"].clone()),
		("isGit", json!(true)),
		("reviewerModel", json!("opus")),
		("reviewerEffort", json!("high")),
		("verifierModel", json!("sonnet")),
		("verifierEffort", json!("medium")),
		("verifierBatch", json!(1)),
	] {
		assert_eq!(args[key], expected, "{key}");
	}
	assert!(args["brief"].as_str().expect("text").contains("brief.md"));
	assert_eq!(args["dimensions"][1]["focus"], "what is slow");
	let focus = args["dimensions"][0]["focus"].as_str().expect("a text");
	assert!(focus.contains("no test pins"), "{focus}");
	assert_eq!(
		begun["costs"],
		"2 agents: opus at high effort, then sonnet at medium effort to \
		 verify, 1 for every finding"
	);
	assert_eq!(facts(&run_of(&begun))["agents"], 2);
	let mut code = json!({
		"paths": ["src"], "dimensions": names,
		"parts": [{"id": "P1", "paths": ["src"]}],
	});
	code["scope"] = project.scope(&json!({
		"paths": ["src"], "parts": [{"id": "P1", "paths": ["src"]}],
	}));
	let begun = project.start(json!({"code": code}), deep.clone());
	let begun = begun.expect("it begins");
	assert_eq!(begun["workflow"]["parts"], json!(["P1"]));
	assert_eq!(begun["workflow"]["brief"], Value::Null);
	let change = json!({"change": {
		"scope": "uncommitted", "dimensions": ["no-such"]
	}});
	let before = project.runs();
	let refused = project.start(change, deep).expect_err("refused");
	assert!(refused.contains("no-such"), "{refused}");
	let change = json!({"change": {
		"scope": "uncommitted", "dimensions": ["test-gaps"]
	}});
	let odd = json!({"mode": "deep", "verifier_model": "gpt"});
	let refused = project.start(change, odd).expect_err("refused");
	assert!(refused.contains("gpt"), "{refused}");
	assert_eq!(project.runs(), before);
}

/// Its dimensions are the things on its own checklist.
#[test]
fn a_plan_can_have_a_deep_review_too() {
	let project = Project::new();
	let given = json!({"action": "settings"});
	let told = project.tool("run", given).expect("they are told");
	let code = json!({
		"paths": ["README.md"],
		"parts": [{"id": "P1", "paths": ["README.md"]}],
	});
	let mut deep = code.clone();
	deep["scope"] = project.scope(&code);
	deep["dimensions"] = told["checklists"]["plan"].clone();
	let begun = project
		.start(
			json!({"code": deep}),
			json!({"mode": "deep", "profile": "plan"}),
		)
		.expect("it begins");
	let dimensions = begun["workflow"]["dimensions"].as_array();
	assert_eq!(dimensions.expect("a list").len(), 5);
}

/// One call, and nothing is asked.
#[test]
fn a_session_starts_a_review_in_one_call() {
	let project = Project::new();
	let begun = project
		.ask(json!({
			"change": {"scope": "branch", "base": "main"},
			"goal": "It adds up",
		}))
		.expect("it begins");
	let facts = facts(&run_of(&begun));
	assert_eq!(facts["started_by"], "session");
	assert_eq!(facts["review"], "goal-checked");
	assert_eq!(facts["goal_source"], "argument");
	assert_eq!(begun["agents"].as_array().expect("a list").len(), 1);
	let then = begun["then"].as_str().expect("a text");
	for word in ["finish", "set", "close", "Add nothing"] {
		assert!(then.contains(word), "{word}: {then}");
	}
	// Existing code is one part where nobody divides it.
	let begun = project
		.ask(json!({"code": {"paths": ["src"]}}))
		.expect("it begins");
	let run = run_of(&begun);
	let scope = fs::read_to_string(run.join("parts/P1.txt")).expect("a part");
	assert_eq!(scope.lines().count(), 3);
	let begun = project
		.ask(json!({"code": {"paths": ["README.md"]}, "profile": "plan"}))
		.expect("it begins");
	let run = run_of(&begun);
	assert!(brief(&run).contains("**unsupported-assumptions**"));
	assert_eq!(self::facts(&run)["profile"], "plan");
}

/// Nothing is made that nobody then reviews.
#[test]
fn what_a_session_may_not_ask_for_makes_nothing() {
	let project = Project::new();
	project.write("project/build/x.py", "1\n");
	let change = json!({"scope": "uncommitted"});
	for (given, why) in [
		(json!({}), "change or code"),
		(
			json!({"change": change, "code": {"paths": ["src"]}}),
			"change or code",
		),
		(
			json!({"change": {"scope": "uncommitted", "dimensions": ["a"]}}),
			"deep",
		),
		(
			json!({"code": {"paths": ["src"], "dimensions": ["a"]}}),
			"deep",
		),
		(json!({"change": change, "mode": "deep"}), "mode"),
		(
			json!({"code": {"paths": ["."]}}),
			"build. Name each in keep",
		),
		(
			json!({"change": change, "goal": "x", "goal_source": "none"}),
			"goal",
		),
		(json!({"change": change, "variant": "odd"}), "variant"),
		(json!({"change": change, "profile": "plan"}), "not a change"),
	] {
		let refused = project.ask(given).expect_err("it is refused");
		assert!(refused.contains(why), "{why}: {refused}");
	}
	project.write("project/wovenspec.toml", "");
	let refused = project.ask(json!({"change": change}));
	let refused = refused.expect_err("nobody said whether its tools are there");
	assert!(refused.contains("variant"), "{refused}");
	assert_eq!(project.runs(), 0);
	let given = json!({"change": change, "variant": "wovenspec"});
	let begun = project.ask(given).expect("it begins");
	assert!(brief(&run_of(&begun)).contains("## Wovenspec variant"));
	// Where it is switched off nobody is asked, and it cannot be had.
	let settings = "[wovenspec]\nno_wovenspec = true\n";
	project.write("project/.claude/adversarial-review.toml", settings);
	let given = json!({"change": change, "variant": "wovenspec"});
	let refused = project.ask(given).expect_err("it is switched off");
	assert!(refused.contains("no_wovenspec"), "{refused}");
	let begun = project.ask(json!({"change": change})).expect("it begins");
	assert_eq!(facts(&run_of(&begun))["variant"], "generic");
}

/// Where nothing changed there is nobody to launch.
#[test]
fn with_nothing_to_review_nobody_is_launched() {
	let project = Project::new();
	let given =
		json!({"change": {"scope": "uncommitted", "unit": "README.md"}});
	let told = project.ask(given).expect("it is no mistake");
	assert_eq!(told["run"], Value::Null);
	assert_eq!(told.get("agents"), None);
	assert_eq!(project.runs(), 0);
}

/// Who started it and how hard it thought is told where a review is read.
#[test]
fn the_report_says_what_reviewed_and_who_asked() {
	let project = Project::new();
	let given = json!({
		"code": {"paths": ["README.md"]}, "profile": "plan",
	});
	let begun = project.ask(given).expect("it begins");
	let run = begun["run"].clone();
	let check = json!({"run": run, "check": {"name": "a", "covered": "b"}});
	project.tool("note", check).expect("it is recorded");
	let given = json!({"action": "finish", "run": run});
	project.tool("run", given).expect("it ends");
	let page = fs::read_to_string(run_of(&begun).join("report.html"));
	let page = page.expect("a report");
	for words in [
		"<dt>Reviewer model</dt><dd>opus at high effort</dd>",
		"<dt>Profile</dt><dd>plan</dd>",
		"<dt>Started by</dt><dd>a session</dd>",
	] {
		assert!(page.contains(words), "{words}: {page}");
	}
}
