//! What a run says of itself: its gaps, its conclusion, who reviewed it, and
//! how its findings were settled. All of it through the program, as the
//! plugin runs it.

mod common;

use std::{
	fs,
	path::{Path, PathBuf},
};

use common::{cases, git, put};
use serde_json::{Value, json};
use tempfile::TempDir;

/// A project with a change to review, and an empty home folder.
struct Project {
	/// Holds both, until the test is over.
	held: TempDir,
}

impl Project {
	/// A repository with a file that is changed and not committed.
	fn new() -> Self {
		let held = tempfile::tempdir().expect("a folder can be made");
		let project = Self { held };
		let root = project.root();
		let files = json!({"src/a.py": "1\n", "src/b.py": "1\n"});
		put(&root, files.as_object().expect("files"));
		git(&root, &["init", "-q", "-b", "main", "--template="]);
		git(&root, &["config", "user.name", "t"]);
		git(&root, &["config", "user.email", "t@example.invalid"]);
		git(&root, &["config", "core.autocrlf", "false"]);
		git(&root, &["add", "-A"]);
		git(&root, &["commit", "-q", "-m", "x"]);
		let files = json!({"src/a.py": "1\n2\n"});
		put(&root, files.as_object().expect("files"));
		project
	}

	/// The project's root.
	fn root(&self) -> PathBuf {
		self.held.path().join("project")
	}

	/// Has one of Claude's tools do something here.
	fn tool(&self, name: &str, mut given: Value) -> Result<Value, String> {
		given["cwd"] = json!(self.root());
		common::job(self.held.path(), ["tool", name], &given)
	}

	/// Begins a run on the change.
	fn begin(&self, mode: &str, change: Value) -> Result<PathBuf, String> {
		let begun = self.tool(
			"run",
			json!({"action": "start", "change": change, "choices": choices(mode)}),
		)?;
		Ok(begun["run"].as_str().expect("there is a run").into())
	}

	/// Begins one that one reviewer does.
	fn begin_base(&self) -> PathBuf {
		self.begin("base", json!({"scope": "uncommitted"}))
			.expect("it begins")
	}

	/// Begins one with a reviewer for each of these dimensions.
	fn begin_deep(&self, dimensions: &[&str]) -> PathBuf {
		let change = json!({"scope": "uncommitted", "dimensions": dimensions});
		self.begin("deep", change).expect("it begins")
	}

	/// Begins one on existing code with these parts, a file each.
	fn begin_on_code(&self, parts: &[(&str, &str)]) -> PathBuf {
		let paths: Vec<&str> = parts.iter().map(|part| part.1).collect();
		let parts: Value = parts
			.iter()
			.map(|(id, path)| json!({"id": id, "paths": [path]}))
			.collect();
		let mut code = json!({"paths": paths, "parts": parts});
		let given = json!({"action": "divide", "code": code});
		let checked = self.tool("target", given).expect("it divides");
		code["scope"] = checked["scope"].clone();
		let given = json!({"action": "start", "code": code, "choices": choices("base")});
		let begun = self.tool("run", given).expect("it begins");
		begun["run"].as_str().expect("there is a run").into()
	}

	/// Has a reviewer record something.
	fn note(&self, run: &Path, mut given: Value) -> Result<Value, String> {
		given["run"] = json!(run);
		self.tool("note", given)
	}

	/// Has something done with a run.
	fn act(
		&self,
		run: &Path,
		action: &str,
		mut given: Value,
	) -> Result<Value, String> {
		given["run"] = json!(run);
		given["action"] = json!(action);
		self.tool("run", given)
	}

	/// Records a finding and a check, so that somebody looked.
	fn look(&self, run: &Path, id: &str, severity: &str) {
		let check = json!({"check": {"name": "a", "covered": "b"}});
		self.note(run, check).expect("it is recorded");
		self.note(run, json!({"finding": finding(id, severity)}))
			.expect("it is recorded");
	}
}

/// What was decided, for a blind review.
fn choices(mode: &str) -> Value {
	json!({
		"goal_source": "none", "variant": "generic", "mode": mode,
		"reviewer_model": "fable", "described": "the change",
	})
}

/// A finding with nothing wrong with it.
fn finding(id: &str, severity: &str) -> Value {
	json!({
		"id": id, "severity": severity, "dimension": "test-gaps",
		"summary": id, "failure_scenario": "f", "verdict": "confirmed",
	})
}

/// A conclusion of a reviewer's; of the only one where it has no name.
fn conclusion(reviewer: &str, says: &str, after: &[&str]) -> Value {
	let mut given = json!({"says": says, "why": "because"});
	if !reviewer.is_empty() {
		given["reviewer"] = json!(reviewer);
	}
	if !after.is_empty() {
		given["after"] = json!(after);
	}
	json!({"conclusion": given})
}

/// A run's `run.json`.
fn facts(run: &Path) -> Value {
	let text = fs::read_to_string(run.join("run.json")).expect("it is there");
	serde_json::from_str(&text).expect("it is JSON")
}

/// The findings as they are written.
fn findings(run: &Path) -> Vec<Value> {
	let text = fs::read_to_string(run.join("findings.jsonl"));
	let text = text.expect("it is there");
	let line = |line| serde_json::from_str(line).expect("it is JSON");
	text.lines().map(line).collect()
}

/// Both reach whoever asks how the review ended, or finds it later.
#[test]
fn a_run_tells_its_gaps_and_its_conclusion() {
	let project = Project::new();
	let run = project.begin_base();
	for name in ["not_checked.jsonl", "conclusions.jsonl"] {
		assert_eq!(fs::read(run.join(name)).expect("it is there"), b"");
	}
	project.look(&run, "F1", "high");
	let gap = json!({
		"what": "a reinstall", "kind": "could_not_run", "why": "no Windows"
	});
	project
		.note(&run, json!({"not_checked": gap}))
		.expect("it is recorded");
	project
		.note(&run, conclusion("", "ready_after", &["F1"]))
		.expect("it is recorded");
	let found = project.act(&run, "find", json!({})).expect("it is found");
	assert_eq!(found["conclusion"], Value::Null, "it is still running");
	let ended = project.act(&run, "finish", json!({})).expect("it ends");
	let mut named = gap.clone();
	named["id"] = json!("N1");
	assert_eq!(ended["not_checked"], json!([named]));
	let said = json!({
		"says": "ready_after",
		"words": "ready after F1 (open)",
		"after": [{"id": "F1", "status": "open"}],
		"missing": [],
		"given": [{
			"reviewer": "", "says": "ready_after", "after": ["F1"],
			"why": "because",
		}],
	});
	assert_eq!(ended["conclusion"], said);
	let found = project.act(&run, "find", json!({})).expect("it is found");
	assert_eq!(found["conclusion"], said);
	assert_eq!(found["not_checked"], json!([named]));
	let given = json!({"action": "list"});
	let listed = project.tool("run", given).expect("they are listed");
	assert_eq!(listed["runs"][0]["conclusion"], "ready after F1 (open)");
	let given =
		json!({"findings": ["F1"], "status": "fixed", "resolution": "x"});
	project.act(&run, "set", given).expect("it is settled");
	let found = project.act(&run, "find", json!({})).expect("it is found");
	assert_eq!(found["conclusion"]["words"], "ready after F1 (fixed)");
}

/// It is told while its reviewer can still mend it, and nothing is written.
#[test]
fn a_gap_or_conclusion_that_is_wrong_is_refused() {
	let project = Project::new();
	let run = project.begin_base();
	project.look(&run, "F1", "high");
	let gap = |what: &str, kind: &str, why: &str| json!({"not_checked": {"what": what, "kind": kind, "why": why}});
	let mut stray = conclusion("", "not_yet", &[]);
	stray["conclusion"]["verdict"] = json!("x");
	let mut unsaid = conclusion("", "not_yet", &[]);
	unsaid["conclusion"]["why"] = json!(" ");
	for (given, why) in [
		(gap(" ", "left_out", "x"), "what"),
		(gap("x", "left_out", ""), "why"),
		(gap("x", "forgot", "x"), "kind"),
		(
			json!({"not_checked": {"what": "x", "kind": "left_out"}}),
			"why",
		),
		(conclusion("", "fine", &[]), "says"),
		(conclusion("", "ready", &["F1"]), "after"),
		(conclusion("", "not_yet", &["F1"]), "after"),
		(conclusion("", "ready_after", &[]), "after"),
		(conclusion("", "ready_after", &["F1", "F7"]), "F7"),
		(conclusion("", "ready", &[]), "F1"),
		(conclusion("P1", "not_yet", &[]), "P1"),
		(stray, "verdict"),
		(unsaid, "why"),
	] {
		let refused = project.note(&run, given).expect_err("it is refused");
		assert!(refused.contains(why), "{why}: {refused}");
	}
	for name in ["not_checked.jsonl", "conclusions.jsonl"] {
		assert_eq!(fs::read(run.join(name)).expect("it is there"), b"");
	}
}

/// Of several reviewers each speaks for itself, and is named.
#[test]
fn each_of_several_reviewers_gives_its_own_conclusion() {
	let project = Project::new();
	let run = project.begin_on_code(&[("P1", "src/a.py"), ("P2", "src/b.py")]);
	project.look(&run, "P1-F1", "high");
	for (reviewer, why) in [("", "reviewer"), ("P3", "P3")] {
		let given = conclusion(reviewer, "ready", &[]);
		let refused = project.note(&run, given).expect_err("it is refused");
		assert!(refused.contains(why), "{refused}");
	}
	// What the others found is not known to one that is ready with its own.
	project
		.note(&run, conclusion("P2", "ready", &[]))
		.expect("it is recorded");
	let failed = json!({"failed": ["P1"]});
	let ended = project.act(&run, "finish", failed).expect("it ends");
	assert_eq!(ended["conclusion"]["says"], Value::Null);
	assert_eq!(ended["conclusion"]["missing"], json!(["P1"]));
	assert_eq!(
		ended["conclusion"]["words"],
		"no conclusion for the whole: P1 did not finish"
	);
	// The only one there is need not be named.
	let run = project.begin_on_code(&[("P1", "src/a.py")]);
	project.look(&run, "F1", "low");
	project
		.note(&run, conclusion("", "ready", &[]))
		.expect("it is recorded");
	let ended = project.act(&run, "finish", json!({})).expect("it ends");
	assert_eq!(ended["conclusion"]["words"], "ready");
	assert_eq!(ended["conclusion"]["given"][0]["reviewer"], "P1");
}

/// The rule for the whole run, which the plugin's pane goes by too.
#[test]
fn the_whole_goes_by_the_strictest() {
	for case in cases("conclusions.json") {
		let name = &case["case"];
		let folder = tempfile::tempdir().expect("a folder can be made");
		let id = "20260101T000000Z-abc1234";
		let failed = case["failed"].as_array().expect("a list");
		let reviewers = case["reviewers"].as_array().expect("a list");
		let mut facts = json!({
			"run_id": id, "variant": "generic", "review": "blind",
			"mode": "base", "scope": "s", "base_commit": "",
			"reviewer_model": "m", "goal_source": "none",
			"state": "complete",
		});
		// Those of existing code are P1 and so on, those of a change D1.
		let first = reviewers[0].as_str().expect("an ID");
		if !first.is_empty() {
			let named = reviewers.iter().map(|id| {
				let is_failed = failed.contains(id);
				json!({
					"id": id, "dimension": "d", "files": "parts/P1.txt",
					"failed": is_failed,
				})
			});
			let is_code = first.starts_with('P');
			let key = if is_code {
				"reviewers"
			} else {
				"dimension_reviewers"
			};
			facts[key] = named.collect();
			if is_code {
				facts["target"] = json!("path");
				facts["paths"] = json!(["src"]);
			} else {
				facts["mode"] = json!("deep");
			}
		}
		let lines = |key: &str, line: &dyn Fn(&Value) -> Value| -> String {
			let all = case[key].as_array().expect("a list").iter();
			all.map(|one| format!("{}\n", line(one))).collect()
		};
		let found = lines("findings", &|one| {
			let mut line = finding(one[0].as_str().expect("an ID"), "low");
			line["severity"] = one[1].clone();
			line["status"] = one[2].clone();
			line["older"] = json!(one[3] == "older");
			line
		});
		let given = lines(
			"given",
			&|one| json!({"reviewer": one[0], "says": one[1], "after": one[2], "why": "w"}),
		);
		let project = folder.path().join("project");
		let run = project.join(".adversarial-review").join(id);
		let files = json!({
			"run.json": facts.to_string(), "findings.jsonl": found,
			"checks.jsonl": "", "not_checked.jsonl": "",
			"conclusions.jsonl": given,
		});
		put(&run, files.as_object().expect("files"));
		let asked = json!({"action": "find", "run": run, "cwd": project});
		let told = common::job(folder.path(), ["tool", "run"], &asked);
		let said = &told.expect("it is found")["conclusion"];
		let after: Value = said["after"]
			.as_array()
			.expect("a list")
			.iter()
			.map(|one| json!([one["id"], one["status"]]))
			.collect();
		assert_eq!(said["says"], case["whole"], "{name}");
		assert_eq!(after, case["after"], "{name}");
		assert_eq!(said["missing"], case["missing"], "{name}");
		// The pane begins a line with the same words.
		let words = said["words"].as_str().expect("a text");
		let title = case["title"].as_str().expect("a text");
		assert_eq!(words.to_lowercase(), title.to_lowercase(), "{name}");
	}
}

/// A gap says that nobody looked there, not that somebody looked elsewhere.
#[test]
fn gaps_alone_do_not_make_a_review() {
	let project = Project::new();
	let run = project.begin_base();
	let gap = json!({"what": "all", "kind": "left_out", "why": "no time"});
	project
		.note(&run, json!({"not_checked": gap}))
		.expect("it is recorded");
	project
		.note(&run, conclusion("", "ready", &[]))
		.expect("it is recorded");
	let ended = project.act(&run, "finish", json!({})).expect("it ends");
	assert_eq!(ended["state"], "failed");
	assert_eq!(ended["conclusion"], Value::Null);
}

/// One recorded before there was any of this says nothing of it, and is
/// settled, closed and deleted as it was.
#[test]
fn a_run_from_before_goes_on_as_it_did() {
	let project = Project::new();
	let run = project.begin_base();
	project.look(&run, "F1", "low");
	for name in ["not_checked.jsonl", "conclusions.jsonl"] {
		fs::remove_file(run.join(name)).expect("it goes");
	}
	let ended = project.act(&run, "finish", json!({})).expect("it ends");
	assert_eq!(ended["conclusion"], Value::Null);
	assert_eq!(ended["not_checked"], Value::Null);
	let page = fs::read_to_string(run.join("report.html")).expect("a report");
	assert!(!page.contains("Conclusion"), "{page}");
	assert!(!page.contains("Not checked"), "{page}");
	let given = json!({"findings": ["F1"], "status": "fixed"});
	project.act(&run, "set", given).expect("it is settled");
	project
		.act(&run, "close", json!({"by": "agent"}))
		.expect("it is closed");
	project
		.tool("delete", json!({"run": run}))
		.expect("it is deleted");
}

/// A review begun by a program from before still takes these notes, as when
/// the plugin is updated meanwhile.
#[test]
fn a_run_that_goes_on_over_an_update_takes_them() {
	let project = Project::new();
	let run = project.begin_base();
	for name in ["not_checked.jsonl", "conclusions.jsonl"] {
		fs::remove_file(run.join(name)).expect("it goes");
	}
	project
		.note(&run, conclusion("", "ready", &[]))
		.expect("it is recorded");
	project.look(&run, "F1", "low");
	let ended = project.act(&run, "finish", json!({})).expect("it ends");
	assert_eq!(ended["conclusion"]["words"], "ready");
}

/// What a dimension's reviewer did not do must not look done.
#[test]
fn a_deep_review_of_a_change_knows_its_reviewers() {
	let project = Project::new();
	let run = project.begin_deep(&["test-gaps", "public-interface"]);
	assert_eq!(
		facts(&run)["dimension_reviewers"],
		json!([
			{"id": "D1", "dimension": "test-gaps"},
			{"id": "D2", "dimension": "public-interface"},
		])
	);
	project.look(&run, "D1-F1", "medium");
	project
		.note(&run, conclusion("D1", "ready", &[]))
		.expect("it is recorded");
	let given = json!({"failed": ["D3"]});
	let refused = project.act(&run, "finish", given).expect_err("refused");
	assert!(refused.contains("D3"), "{refused}");
	assert_eq!(facts(&run)["state"], "running");
	let given = json!({"failed": ["D2"]});
	let ended = project.act(&run, "finish", given).expect("it ends");
	assert_eq!(ended["conclusion"]["missing"], json!(["D2"]));
	assert_eq!(facts(&run)["dimension_reviewers"][1]["failed"], true);
	let page = fs::read_to_string(run.join("report.html")).expect("a report");
	assert!(
		page.contains(
			"public-interface &mdash; its reviewer (D2) did not finish"
		)
	);
}

/// Each finding of a deep review says itself whether a verifier answered on
/// it, so that none is forgotten when its reviewer or verifier was lost.
#[test]
fn a_finding_that_no_verifier_answered_says_so() {
	let project = Project::new();
	let run = project.begin_deep(&["test-gaps", "public-interface"]);
	project.look(&run, "D1-F1", "medium");
	project.look(&run, "D2-F1", "low");
	let verdict = |id: &str, is_refuted: bool| {
		json!({"verdicts": [{
			"id": id, "refuted": is_refuted, "verdict": "confirmed",
			"reason": "seen",
		}]})
	};
	project
		.act(&run, "verdicts", verdict("D1-F1", false))
		.expect("it is applied");
	let given = json!({"failed": ["D2"]});
	project.act(&run, "finish", given).expect("it ends");
	let count = || {
		let page = fs::read_to_string(run.join("report.html"));
		page.expect("a report").matches("not verified").count()
	};
	assert_eq!(count(), 1);
	// One that is settled, and only then refuted, keeps nothing of before.
	let given = json!({
		"findings": ["D2-F1"], "status": "fixed", "resolution": "x",
		"command": "cargo test", "showed": "ok",
	});
	project.act(&run, "set", given).expect("it is settled");
	project
		.act(&run, "verdicts", verdict("D2-F1", true))
		.expect("it is applied");
	assert_eq!(count(), 0);
	assert_eq!(findings(&run)[1].get("settled_command"), None);
	// Nobody verifies a base review, and nothing is said of it.
	let run = project.begin_base();
	project.look(&run, "F1", "low");
	project.act(&run, "finish", json!({})).expect("it ends");
	let page = fs::read_to_string(run.join("report.html")).expect("a report");
	assert!(!page.contains("not verified"));
}

/// It is over, but nobody reviewed anything.
#[test]
fn a_change_has_failed_when_all_its_reviewers_did() {
	let project = Project::new();
	let run = project.begin_deep(&["test-gaps"]);
	project.look(&run, "D1-F1", "low");
	let given = json!({"failed": ["D1"]});
	let ended = project.act(&run, "finish", given).expect("it ends");
	assert_eq!(ended["state"], "failed");
}

/// Without their names the last of several reviewers would speak for all.
#[test]
fn a_deep_review_and_no_other_names_its_dimensions() {
	let project = Project::new();
	for (mode, dimensions) in [
		("base", json!(["a"])),
		("deep", json!([" "])),
		("deep", json!([])),
	] {
		let change = json!({"scope": "uncommitted", "dimensions": dimensions});
		let refused = project.begin(mode, change).expect_err("refused");
		assert!(refused.contains("dimension"), "{refused}");
	}
}

/// One that began before its reviewers were named takes no conclusion, as
/// nobody could tell whose it is.
#[test]
fn unnamed_reviewers_do_not_speak_for_each_other() {
	let project = Project::new();
	let run = project.begin_deep(&["test-gaps"]);
	let mut before = facts(&run);
	let known = before.as_object_mut().expect("an object");
	known.remove("dimension_reviewers");
	fs::write(run.join("run.json"), before.to_string()).expect("written");
	for reviewer in ["", "D1"] {
		let given = conclusion(reviewer, "ready", &[]);
		let refused = project.note(&run, given).expect_err("refused");
		assert!(refused.contains("takes no conclusion"), "{refused}");
	}
	project.look(&run, "D1-F1", "low");
	let ended = project.act(&run, "finish", json!({})).expect("it ends");
	assert_eq!(ended["conclusion"], Value::Null);
}

/// An agent may be stopped in the middle of a line, here as elsewhere.
#[test]
fn a_line_that_was_cut_off_is_passed_over() {
	let project = Project::new();
	let run = project.begin_base();
	project.look(&run, "F1", "low");
	project
		.note(&run, conclusion("", "ready", &[]))
		.expect("it is recorded");
	for name in ["not_checked.jsonl", "conclusions.jsonl"] {
		let mut text = fs::read_to_string(run.join(name)).expect("there");
		text.push_str("{\"says\": \"not");
		fs::write(run.join(name), text).expect("it is written");
	}
	let ended = project.act(&run, "finish", json!({})).expect("it ends");
	assert_eq!(ended["conclusion"]["words"], "ready");
	assert_eq!(ended["not_checked"], json!([]));
}

/// A damaged word of the whole hides neither the run nor itself.
#[test]
fn what_cannot_be_read_is_told_and_the_rest_with_it() {
	let project = Project::new();
	let run = project.begin_base();
	project.look(&run, "F1", "low");
	project.act(&run, "finish", json!({})).expect("it ends");
	for name in ["not_checked.jsonl", "conclusions.jsonl"] {
		fs::write(run.join(name), "{}\n").expect("it is written");
		let found = project.act(&run, "find", json!({})).expect("found");
		assert_eq!(found["status"], "pending");
		let trouble = found["unreadable"].to_string();
		assert!(trouble.contains(&format!("{name} line 1")), "{trouble}");
		fs::write(run.join(name), "").expect("it is written");
	}
	fs::write(run.join("conclusions.jsonl"), "{}\n").expect("written");
	let listed = project.tool("run", json!({"action": "list"}));
	let listed = listed.expect("they are listed");
	let words = listed["runs"][0]["conclusion"].as_str().expect("a text");
	assert!(words.contains("conclusions.jsonl line 1"), "{words}");
}

/// Who said what, and of what kind each gap is, decides what one reads next.
#[test]
fn the_report_says_who_said_what() {
	let project = Project::new();
	let run = project.begin_deep(&["test-gaps", "public-interface"]);
	project.look(&run, "D1-F1", "low");
	for given in [
		conclusion("D2", "ready", &[]),
		conclusion("D1", "ready_after", &["D1-F1"]),
	] {
		project.note(&run, given).expect("it is recorded");
	}
	for kind in ["left_out", "could_not_run", "taken_on_trust"] {
		let gap = json!({"what": kind, "kind": kind, "why": "x"});
		project
			.note(&run, json!({"not_checked": gap}))
			.expect("it is recorded");
	}
	project.act(&run, "finish", json!({})).expect("it ends");
	let page = fs::read_to_string(run.join("report.html")).expect("a report");
	for words in [
		"D1, test-gaps: ready after D1-F1 &mdash; because",
		"D2, public-interface: ready &mdash; because",
		"left_out &mdash; left out: x",
		"could_not_run &mdash; could not be run: x",
		"taken_on_trust &mdash; taken on trust: x",
	] {
		assert!(page.contains(words), "{words}: {page}");
	}
	let run = project.begin_base();
	project.look(&run, "F1", "low");
	project.act(&run, "finish", json!({})).expect("it ends");
	let page = fs::read_to_string(run.join("report.html")).expect("a report");
	assert!(page.contains("named nothing it left unchecked"), "{page}");
	assert!(page.contains("No conclusion: the reviewer gave none"));
}

/// Whoever acts on a finding may see it otherwise than its reviewer.
#[test]
fn a_finding_keeps_what_settled_it_and_whose_severity() {
	let project = Project::new();
	let run = project.begin_base();
	project.look(&run, "F1", "high");
	project.look(&run, "F2", "low");
	project.act(&run, "finish", json!({})).expect("it ends");
	let before = findings(&run);
	for (given, why) in [
		(json!({"command": "cargo test"}), "showed"),
		(json!({"showed": "ok"}), "command"),
		(json!({"command": " ", "showed": "ok"}), "command"),
		(json!({"severity": "grave"}), "severity"),
	] {
		let mut given = given;
		given["findings"] = json!(["F1"]);
		given["status"] = json!("fixed");
		let refused = project.act(&run, "set", given).expect_err("refused");
		assert!(refused.contains(why), "{why}: {refused}");
	}
	assert_eq!(findings(&run), before);
	// To disagree is not to settle.
	let given =
		json!({"findings": ["F1"], "status": "open", "severity": "low"});
	project.act(&run, "set", given).expect("it is recorded");
	let given = json!({
		"findings": ["F1", "F2"], "status": "fixed", "resolution": "a guard",
		"command": "cargo test", "showed": "all pass",
	});
	project.act(&run, "set", given).expect("they are settled");
	let mut expected = before;
	for (one, own) in expected.iter_mut().zip([Some("low"), None]) {
		if let Some(own) = own {
			one["own_severity"] = json!(own);
		}
		one["status"] = json!("fixed");
		one["resolution"] = json!("a guard");
		one["settled_command"] = json!("cargo test");
		one["settled_showed"] = json!("all pass");
	}
	assert_eq!(findings(&run), expected);
	let page = fs::read_to_string(run.join("report.html")).expect("a report");
	assert!(page.contains("high, rated low since"), "{page}");
	assert!(page.contains("cargo test") && page.contains("all pass"));
	assert!(
		page.contains("<div class=\"count high\"><b>1</b>"),
		"{page}"
	);
	// What showed the last decision does not speak for the next.
	let given = json!({
		"findings": ["F1"], "status": "invalid", "resolution": "by intent"
	});
	project.act(&run, "set", given).expect("it is settled");
	let line = &findings(&run)[0];
	assert_eq!(line.get("settled_command"), None);
	assert_eq!(line.get("settled_showed"), None);
	assert_eq!(line["own_severity"], "low");
	// Nor for one that is open again, though its words are kept.
	let given = json!({"findings": ["F2"], "status": "open"});
	project.act(&run, "set", given).expect("it is open again");
	let line = &findings(&run)[1];
	assert_eq!(line.get("settled_command"), None);
	assert_eq!(line.get("settled_showed"), None);
	assert_eq!(line["resolution"], "a guard");
	let given =
		json!({"findings": ["F2"], "status": "fixed", "resolution": "x"});
	project.act(&run, "set", given).expect("it is settled");
	project
		.act(&run, "close", json!({"by": "person"}))
		.expect("it is closed");
	let given =
		json!({"findings": ["F1"], "status": "invalid", "severity": "low"});
	let refused = project.act(&run, "set", given).expect_err("refused");
	assert!(refused.contains("closed"), "{refused}");
}

/// Only who settles a finding says how, not who reports it.
#[test]
fn a_new_finding_is_not_settled() {
	let project = Project::new();
	let run = project.begin_base();
	for key in ["own_severity", "settled_command", "settled_showed"] {
		let mut finding = finding("F1", "low");
		finding[key] = json!("low");
		let refused = project.note(&run, json!({"finding": finding}));
		assert!(refused.expect_err("refused").contains(key));
	}
}

/// Agents wrote all of it, and a browser would run what is not escaped.
#[test]
fn what_is_said_is_escaped_in_the_report() {
	let project = Project::new();
	let run = project.begin_base();
	project.look(&run, "F1", "low");
	let gap = json!({"what": "<i>w", "kind": "taken_on_trust", "why": "<i>y"});
	project
		.note(&run, json!({"not_checked": gap}))
		.expect("it is recorded");
	let mut given = conclusion("", "not_yet", &[]);
	given["conclusion"]["why"] = json!("<i>because");
	project.note(&run, given).expect("it is recorded");
	project.act(&run, "finish", json!({})).expect("it ends");
	let given = json!({
		"findings": ["F1"], "status": "fixed",
		"command": "<i>c", "showed": "<i>s",
	});
	project.act(&run, "set", given).expect("it is settled");
	let page = fs::read_to_string(run.join("report.html")).expect("a report");
	assert!(!page.contains("<i>"), "{page}");
	for word in ["w", "y", "because", "c", "s"] {
		assert!(page.contains(&format!("&lt;i&gt;{word}")), "{word}");
	}
	let conclusion = page.find("<h2>Conclusion</h2>").expect("it is there");
	let gaps = page.find("<h2>Not checked</h2>").expect("they are there");
	let counts = page.find("<h2>Findings by severity").expect("as before");
	assert!(conclusion < gaps && gaps < counts);
}
