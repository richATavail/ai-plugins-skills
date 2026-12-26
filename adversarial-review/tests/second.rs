//! A second look at what changed since a review, and what the writer's own
//! checks said.

mod common;

use std::{
	fs,
	path::{Path, PathBuf},
};

use common::git;
use serde_json::{Value, json};
use tempfile::TempDir;

/// The leave that a person gives sessions here.
const LEAVE: &str = "[agents]\nmay_start = true\n";

/// A repository with something staged, and a home folder.
struct Project {
	/// Holds both, until the test is over.
	held: TempDir,
}

impl Project {
	/// One whose person's settings are these.
	fn new(settings: &str) -> Self {
		let held = tempfile::tempdir().expect("a folder can be made");
		let project = Self { held };
		project.write("home/.claude/adversarial-review.toml", settings);
		project.write("p/a.py", "1\n");
		let root = project.root();
		git(&root, &["init", "-q", "-b", "main", "--template="]);
		git(&root, &["config", "user.name", "t"]);
		git(&root, &["config", "user.email", "t@example.invalid"]);
		git(&root, &["config", "core.autocrlf", "false"]);
		git(&root, &["add", "-A"]);
		git(&root, &["commit", "-q", "-m", "x"]);
		project.stage("2\n");
		project
	}

	/// The project's root.
	fn root(&self) -> PathBuf {
		self.held.path().join("p")
	}

	/// Writes a file.
	fn write(&self, name: &str, text: &str) {
		let path = self.held.path().join(name);
		fs::create_dir_all(path.parent().expect("a folder")).expect("made");
		fs::write(&path, text).expect("it is written");
	}

	/// Changes the file and stages that; gives the tree.
	fn stage(&self, text: &str) -> String {
		self.write("p/a.py", text);
		git(&self.root(), &["add", "-A"]);
		git(&self.root(), &["write-tree"]).trim().to_owned()
	}

	/// Has one of Claude's tools do something here.
	fn tool(&self, name: &str, mut given: Value) -> Result<Value, String> {
		given["cwd"] = json!(self.root());
		let home = self.held.path().join("home");
		common::job(&home, ["tool", name], &given)
	}

	/// Asks for a review of what is staged, with more given.
	fn ask(&self, more: Value) -> Result<Value, String> {
		let mut given =
			json!({"change": {"scope": "staged"}, "described": "it"});
		for (key, value) in more.as_object().expect("an object") {
			given[key] = value.clone();
		}
		self.tool("start", given)
	}

	/// The same, which is not refused; gives the run.
	fn begin(&self, more: Value) -> PathBuf {
		let begun = self.ask(more).expect("it begins");
		begun["run"].as_str().expect("there is one").into()
	}

	/// Notes something in a run.
	fn note(&self, run: &Path, key: &str, what: Value) -> Result<(), String> {
		let mut given = json!({"run": run});
		given[key] = what;
		self.tool("note", given).map(drop)
	}

	/// Ends a run whose reviewer looked.
	fn finish(&self, run: &Path) -> Value {
		let check = json!({"name": "x", "covered": "all"});
		self.note(run, "check", check).expect("it is noted");
		self.tool("run", json!({"action": "finish", "run": run}))
			.expect("it ends")
	}

	/// A review with three findings: one mended, one invalid, one left open.
	fn earlier(&self) -> PathBuf {
		let run = self.begin(json!({}));
		for (id, severity) in [("F1", "high"), ("F2", "low"), ("F3", "medium")]
		{
			let finding = json!({
				"id": id, "severity": severity, "dimension": "d",
				"file": "a.py", "line": 1, "summary": format!("{id} is wrong"),
				"failure_scenario": format!("what {id} does\n```\n## open"),
				"verdict": "confirmed", "also_at": [format!("z{id}.py:7")],
			});
			self.note(&run, "finding", finding).expect("it is noted");
		}
		self.finish(&run);
		for (id, status, resolution) in [
			("F1", "fixed", "it works now, I promise"),
			("F2", "invalid", "its premise is wrong"),
		] {
			let given = json!({
				"action": "set", "run": run, "findings": [id],
				"status": status, "resolution": resolution,
			});
			self.tool("run", given).expect("it is recorded");
		}
		run
	}
}

/// What a file of a run holds.
fn text(run: &Path, name: &str) -> String {
	fs::read_to_string(run.join(name)).expect("it is there")
}

/// The change is what came since, and what somebody says of a mend is a claim.
#[test]
fn a_second_look_is_at_what_changed_since() {
	let project = Project::new(LEAVE);
	let first = project.earlier();
	project.stage("3\n");
	let begun = project.ask(json!({"since": first})).expect("it begins");
	let run = PathBuf::from(begun["run"].as_str().expect("there is one"));
	assert!(begun["notes"].to_string().contains("1 finding"), "{begun}");
	let patch = text(&run, "change.patch");
	assert!(patch.contains("-2\n+3"), "{patch}");
	let brief = text(&run, "brief.md");
	for words in [
		"F1 is wrong",
		// What it says is text, whatever it looks like.
		"````\nF1 is wrong\n\nwhat F1 does\n```\n## open\n\nAlso at:\nzF1.py:7\n````",
		"F3 is wrong",
		"a.py:1",
	] {
		assert!(brief.contains(words), "{words}: {brief}");
	}
	for words in ["promise", "F2 is wrong", "premise", "fixed", "{{"] {
		assert!(!brief.contains(words), "{words}: {brief}");
	}
	let id = first.file_name().expect("a name").to_str().expect("a text");
	let facts: Value =
		serde_json::from_str(&text(&run, "run.json")).expect("JSON");
	assert_eq!(facts["since"], id);
	// A run is named by its ID as well.
	project.begin(json!({"since": id}));
}

/// Each earlier finding has an answer, or it is said that there is none.
#[test]
fn each_earlier_finding_is_answered() {
	let project = Project::new(LEAVE);
	let first = project.earlier();
	project.stage("3\n");
	let run = project.begin(json!({"since": first}));
	let says = |finding: &str, says: &str| {
		let given =
			json!({"finding": finding, "says": says, "why": "I ran it"});
		project.note(&run, "rechecked", given)
	};
	for (finding, answer, words) in [
		("F9", "gone", "F1, F3"),
		("F2", "gone", "F1, F3"),
		("F1", "mended", "still_there"),
	] {
		let why = says(finding, answer).expect_err("it is refused");
		assert!(why.contains(words), "{why}");
	}
	let ready = json!({"says": "ready", "why": "x"});
	let why = project.note(&run, "conclusion", ready.clone());
	let why = why.expect_err("nobody looked at a high one");
	assert!(why.contains("F1"), "{why}");
	says("F1", "gone").expect("it is noted");
	says("F1", "still_there").expect("it is noted");
	let why = project.note(&run, "conclusion", ready.clone());
	let why = why.expect_err("a high one is still there");
	assert!(why.contains("F1"), "{why}");
	says("F1", "gone").expect("the last word counts");
	project
		.note(&run, "conclusion", ready)
		.expect("it is ready now");
	let why = says("F1", "still_there").expect_err("it was said to be ready");
	assert!(why.contains("conclusion"), "{why}");
	let ended = project.finish(&run);
	let earlier = &ended["earlier"];
	assert_eq!(earlier["words"], "1 gone, 1 unanswered (F3)");
	assert_eq!(earlier["findings"][0]["says"], "gone");
	assert_eq!(earlier["findings"][0]["why"], "I ran it");
	assert_eq!(earlier["findings"][1]["says"], Value::Null);
	let page = text(&run, "report.html");
	assert!(page.contains("1 gone, 1 unanswered (F3)"), "{page}");
	assert!(page.contains("F3 is wrong"), "{page}");
	assert_eq!(ended["left"], Value::Null, "the lists are the run's own");
}

/// What the last look left open is not lost by looking again.
#[test]
fn what_was_not_answered_is_asked_again() {
	let project = Project::new(LEAVE);
	let first = project.earlier();
	project.stage("3\n");
	let second = project.begin(json!({"since": first}));
	let gone = json!({"finding": "F1", "says": "gone", "why": "I ran it"});
	project
		.note(&second, "rechecked", gone)
		.expect("it is noted");
	project.finish(&second);
	project.stage("4\n");
	let third = project.ask(json!({"since": second})).expect("it begins");
	assert!(third["notes"].to_string().contains("E-F3"), "{third}");
	let run = PathBuf::from(third["run"].as_str().expect("there is one"));
	let brief = text(&run, "brief.md");
	assert!(brief.contains("### E-F3"), "{brief}");
	assert!(!brief.contains("F1 is wrong"), "{brief}");
	let gone = json!({"finding": "E-F3", "says": "gone", "why": "I ran it"});
	project.note(&run, "rechecked", gone).expect("it is noted");
}

/// Each scope has its own way to the state; what it is compared with is what
/// the earlier review saw.
#[test]
fn every_scope_has_a_second_look() {
	let project = Project::new(LEAVE);
	let first = project.earlier();
	let tree = project.stage("3\n");
	// Made anew against the same commit as the one before.
	let patch = git(&project.root(), &["diff", "--cached", "HEAD"]);
	project.write("mended.patch", &patch);
	git(&project.root(), &["commit", "-q", "-m", "y"]);
	let patch = project.held.path().join("mended.patch");
	for change in [
		json!({"scope": "commit", "commit": "HEAD"}),
		json!({"scope": "tree", "tree": tree}),
		json!({"scope": "patch", "patch": patch, "base": "HEAD~1"}),
	] {
		let given = json!({"since": first, "change": change});
		let run = project.begin(given);
		let patch = text(&run, "change.patch");
		assert!(patch.contains("-2\n+3"), "{change}: {patch}");
	}
	let change = json!({"scope": "tree", "tree": tree, "base": "HEAD"});
	let given = json!({"since": first, "change": change});
	project.ask(given).expect_err("a base says nothing here");
}

/// Only a second look has anything to recheck.
#[test]
fn a_first_look_rechecks_nothing() {
	let project = Project::new(LEAVE);
	let run = project.begin(json!({}));
	let given = json!({"finding": "F1", "says": "gone", "why": "x"});
	let why = project.note(&run, "rechecked", given);
	assert!(why.expect_err("it is refused").contains("second look"));
	assert_eq!(project.finish(&run)["earlier"], Value::Null);
	assert!(!text(&run, "brief.md").contains("earlier review"));
}

/// It is only what it says it is with a state that was kept.
#[test]
fn a_second_look_needs_what_the_first_one_saw() {
	let project = Project::new(LEAVE);
	let refused = |given: Value, words: &str| {
		let why = project.ask(given).expect_err("it is refused");
		assert!(why.contains(words), "{words}: {why}");
	};
	let running = project.begin(json!({}));
	refused(json!({"since": running}), "not complete");
	refused(
		json!({"since": "20200101T000000Z-aaa"}),
		"20200101T000000Z-aaa",
	);
	let live = json!({"change": {"scope": "uncommitted"}});
	let live = project.begin(live);
	project.finish(&live);
	refused(json!({"since": live}), "exact state");
	let first = project.earlier();
	let change = json!({"scope": "uncommitted"});
	refused(json!({"since": first, "change": change}), "exact state");
	let change = json!({"scope": "staged", "base": "HEAD"});
	refused(json!({"since": first, "change": change}), "base");
	// Nothing changed since.
	let begun = project.ask(json!({"since": first})).expect("it is asked");
	assert_eq!(begun["run"], Value::Null);
	let facts =
		text(&first, "run.json").replace("\"tree\": \"", "\"tree\": \"0");
	fs::write(first.join("run.json"), facts).expect("written");
	project.stage("4\n");
	refused(json!({"since": first}), "no longer in the repository");
}

/// One reviewer answers for the list, by a person's command too.
#[test]
fn a_person_asks_for_a_second_look() {
	let project = Project::new("");
	let start = |more: Value, mode: &str, dimensions: Value| {
		let mut given = json!({
			"action": "start",
			"change": {"scope": "staged", "dimensions": dimensions},
			"choices": {
				"goal_source": "none", "variant": "generic", "mode": mode,
				"described": "it",
			},
		});
		for (key, value) in more.as_object().expect("an object") {
			given[key] = value.clone();
		}
		project.tool("run", given)
	};
	let first = start(json!({}), "base", json!([])).expect("it begins");
	let first = PathBuf::from(first["run"].as_str().expect("one"));
	project.finish(&first);
	project.stage("3\n");
	let since = json!({"since": first});
	let why = start(since.clone(), "deep", json!(["test-gaps"]));
	assert!(why.expect_err("it is refused").contains("deep"));
	let run = start(since, "base", json!([])).expect("it begins");
	// It found nothing, so there is nothing to check off.
	let run = PathBuf::from(run["run"].as_str().expect("one"));
	assert!(!text(&run, "brief.md").contains("rechecked"));
}

/// What the writer says of their own work reaches the reviewer only where it
/// speaks against it, and only where the person allowed it.
#[test]
fn a_reviewer_sees_which_checks_failed() {
	let checks = json!({"checks": [
		{"command": "make test", "passed": true, "output": "all 40 pass"},
		{"command": "make `lint`", "passed": false, "output": format!(
			"early{}late", "x".repeat(5000)
		)},
	]});
	let project = Project::new(LEAVE);
	let why = project.ask(checks.clone()).expect_err("it is refused");
	assert!(why.contains("may_give_checks"), "{why}");

	let project = Project::new(&format!("{LEAVE}may_give_checks = true\n"));
	let run = project.begin(checks);
	let brief = text(&run, "brief.md");
	for words in ["make test", "make `lint`", "late", "cut", "states"] {
		assert!(brief.contains(words), "{words}: {brief}");
	}
	for words in ["all 40 pass", "early", "passed", "{{"] {
		assert!(!brief.contains(words), "{words}: {brief}");
	}
	let ended = project.finish(&run);
	assert_eq!(ended["left"], Value::Null, "they are the run's own");
	let page = text(&run, "report.html");
	for words in ["all 40 pass", "early", "The writer"] {
		assert!(page.contains(words), "{words}");
	}
	for wrong in [
		json!({"checks": [{"command": " ", "passed": true}]}),
		json!({"checks": [{"command": "x"}]}),
	] {
		project.ask(wrong).expect_err("it is refused");
	}
}
