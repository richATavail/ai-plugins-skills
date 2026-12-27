//! What a reviewer records besides its findings: corrections, older defects,
//! what became of what it did not check, and places it is asked about.

mod common;

use std::{
	fs,
	path::{Path, PathBuf},
};

use adversarial_review::run::Run;
use common::git;
use serde_json::{Value, json};
use tempfile::TempDir;

/// The leave that a person gives sessions here.
const LEAVE: &str = "[agents]\nmay_start = true\n\
                     efforts = [\"high\", \"medium\"]\n";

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
}

/// What a file of a run holds.
fn text(run: &Path, name: &str) -> String {
	fs::read_to_string(run.join(name)).expect("it is there")
}

/// A finding that a reviewer may record.
fn finding(id: &str, severity: &str) -> Value {
	json!({
		"id": id, "severity": severity, "dimension": "d", "file": "a.py",
		"line": 10, "summary": format!("{id} is wrong"),
		"failure_scenario": "it fails", "verdict": "confirmed",
	})
}

/// The same with more in it.
fn with(mut value: Value, more: Value) -> Value {
	for (key, given) in more.as_object().expect("an object") {
		value[key] = given.clone();
	}
	value
}

impl Project {
	/// Notes something, and gives what the reviewer is answered.
	fn noted(
		&self,
		run: &Path,
		key: &str,
		what: Value,
	) -> Result<Value, String> {
		let mut given = json!({"run": run});
		given[key] = what;
		self.tool("note", given)
	}

	/// Concludes, and gives the answer.
	fn conclude(&self, run: &Path, says: Value) -> Value {
		let given = with(json!({"why": "x"}), says);
		self.noted(run, "conclusion", given).expect("it is noted")
	}

	/// Has something done with a run.
	fn act(&self, run: &Path, given: Value) -> Result<Value, String> {
		self.tool("run", with(given, json!({"run": run})))
	}

	/// Begins a review of all since the last commit as the files are.
	fn live(&self) -> PathBuf {
		self.begin(json!({"change": {"scope": "uncommitted"}}))
	}
}

/// A slip in a line number is mended where it stands, and what was said before
/// is kept.
#[test]
fn a_finding_is_corrected_by_its_reviewer() {
	let project = Project::new(LEAVE);
	let run = project.begin(json!({}));
	let found = |what: Value| project.note(&run, "finding", what);
	found(finding("F1", "high")).expect("it is noted");
	found(finding("F2", "low")).expect("it is noted");
	let why = found(finding("F1", "low")).expect_err("the ID is taken");
	assert!(why.contains("replaces"), "{why}");
	let again = json!({"replaces": true, "line": 42, "severity": "medium"});
	found(with(finding("F1", "high"), again)).expect("it is corrected");
	let other = with(finding("F1", "high"), json!({"replaces": true}));
	let other = with(other, json!({"summary": "it loses data"}));
	found(other).expect("it is corrected once more");
	let why = found(with(finding("F9", "low"), json!({"replaces": true})));
	assert!(why.expect_err("there is none").contains("F9"));

	let findings = Run::standing(&run).expect("it is read").1;
	let ids: Vec<&str> = findings.iter().map(|one| &*one.id).collect();
	assert_eq!(ids, ["F1", "F2"], "each keeps its place");
	assert_eq!(findings[0].summary, "it loses data");
	let was: Vec<(&str, i64)> = findings[0]
		.was
		.iter()
		.map(|one| (&*one.severity, one.line))
		.collect();
	assert_eq!(was, [("high", 10), ("medium", 42)]);
	project.finish(&run);
	let page = text(&run, "report.html");
	assert!(page.contains("Corrected by its reviewer"), "{page}");
	assert!(page.contains("a.py:42"), "{page}");

	// What somebody decided on is not changed beneath them.
	let run = project.begin(json!({}));
	let found = |what: Value| project.note(&run, "finding", what);
	found(finding("F1", "high")).expect("it is noted");
	let set = json!({
		"action": "set", "findings": ["F1"], "status": "fixed",
		"resolution": "x",
	});
	project.act(&run, set).expect("it is recorded");
	let again = with(finding("F1", "low"), json!({"replaces": true}));
	let why = found(again).expect_err("it is settled");
	assert!(why.contains("fixed"), "{why}");
}

/// Whoever counts by hand counts wrong.
#[test]
fn a_reviewer_is_given_its_counts() {
	let project = Project::new(LEAVE);
	let run = project.begin(json!({}));
	for (id, severity) in [("F1", "medium"), ("F2", "low"), ("F3", "low")] {
		project
			.note(&run, "finding", finding(id, severity))
			.expect("it is noted");
	}
	let older = with(finding("F4", "high"), json!({"older": true}));
	project.note(&run, "finding", older).expect("it is noted");
	let told = project.conclude(&run, json!({"says": "ready"}));
	assert_eq!(told["line"], "0 high, 1 medium, 2 low, 1 older");
	assert_eq!(told["counts"]["low"], 2);
	let again = json!({"replaces": true});
	let again = with(finding("F2", "medium"), again);
	project.note(&run, "finding", again).expect("it is noted");
	let told = project.conclude(&run, json!({"says": "ready"}));
	assert_eq!(told["line"], "0 high, 2 medium, 1 low, 1 older");
	assert!(text(&run, "brief.md").contains("the line that the tool gave"));

	// Of several each is given its own.
	let start = json!({
		"action": "start",
		"change": {"scope": "staged", "dimensions": ["test-gaps", "public-interface"]},
		"choices": {
			"goal_source": "none", "variant": "generic", "mode": "deep",
			"described": "it",
		},
	});
	let begun = project.tool("run", start).expect("it begins");
	let run = PathBuf::from(begun["run"].as_str().expect("there is one"));
	for id in ["D1-F1", "D2-F1", "D2-F2"] {
		project
			.note(&run, "finding", finding(id, "low"))
			.expect("it is noted");
	}
	let told =
		project.conclude(&run, json!({"says": "ready", "reviewer": "D2"}));
	assert_eq!(told["line"], "0 high, 0 medium, 2 low");
}

/// What was wrong before the change does not hold it up, and is not lost.
#[test]
fn an_older_defect_stands_apart() {
	let project = Project::new(LEAVE);
	let first = project.live();
	assert!(text(&first, "brief.md").contains("\"older\": true"));
	let run = project.begin(json!({}));
	assert!(text(&run, "brief.md").contains("\"older\": true"));
	let found = |what: Value| project.note(&run, "finding", what);
	let older = |id: &str, severity: &str| {
		with(finding(id, severity), json!({"older": true}))
	};
	found(older("F1", "high")).expect("it is noted");
	let why = found(older("F2", "low")).expect_err("it is not serious");
	assert!(why.contains("leave it out"), "{why}");
	found(finding("F2", "low")).expect("it is noted");
	let after = json!({"says": "ready_after", "after": ["F1"], "why": "x"});
	let why = project.note(&run, "conclusion", after);
	assert!(why.expect_err("it is older").contains("older"));
	project.conclude(&run, json!({"says": "ready"}));
	let ended = project.finish(&run);
	assert_eq!(ended["conclusion"]["words"], "ready");
	assert_eq!(ended["counts"], json!({"high": 0, "medium": 0, "low": 1}));
	assert_eq!(ended["high"], json!([]));
	assert_eq!(ended["older"][0]["id"], "F1");
	assert_eq!(ended["older"][0]["severity"], "high");
	let page = text(&run, "report.html");
	let (above, below) = page
		.split_once("Older than the change")
		.expect("it has a part of its own");
	assert!(!above.contains("F1 is wrong") && below.contains("F1 is wrong"));
	assert!(above.contains("<b>0</b>high"), "{page}");

	// It is settled like any other.
	let close = json!({"action": "close", "by": "agent"});
	let set = |id: &str, status: &str| {
		let given = json!({
			"action": "set", "findings": [id], "status": status,
			"resolution": "#12",
		});
		project.act(&run, given).expect("it is recorded");
	};
	set("F2", "fixed");
	let why = project.act(&run, close.clone()).expect_err("one is open");
	assert!(why.contains("F1"), "{why}");
	set("F1", "deferred");
	project.act(&run, close).expect("it closes");

	// It was not of the change, so it is not looked at with the mend.
	project.stage("3\n");
	let begun = project.ask(json!({"since": run})).expect("it begins");
	assert!(begun["notes"].to_string().contains("1 finding"), "{begun}");
	let next = PathBuf::from(begun["run"].as_str().expect("there is one"));
	let brief = text(&next, "brief.md");
	assert!(brief.contains("### F2") && !brief.contains("### F1"));
}

/// All of existing code is old.
#[test]
fn existing_code_has_no_older_defects() {
	let project = Project::new(LEAVE);
	let given = json!({
		"cwd": project.root(), "described": "it", "code": {"paths": ["a.py"]},
	});
	let begun = project.tool("start", given).expect("it begins");
	let run = PathBuf::from(begun["run"].as_str().expect("there is one"));
	assert!(!text(&run, "brief.md").contains("\"older\""));
	let older = with(finding("F1", "high"), json!({"older": true}));
	let why = project.note(&run, "finding", older);
	assert!(why.expect_err("it is refused").contains("existing code"));
}

/// One that turns out to be older holds the change up until its reviewer, who
/// named it, concludes again.
#[test]
fn a_finding_may_turn_out_to_be_older() {
	let project = Project::new(LEAVE);
	let run = project.begin(json!({}));
	let one = finding("F1", "high");
	project
		.note(&run, "finding", one.clone())
		.expect("it is noted");
	project.conclude(&run, json!({"says": "ready_after", "after": ["F1"]}));
	let again = with(one, json!({"replaces": true, "older": true}));
	project
		.note(&run, "finding", again)
		.expect("it is corrected");
	project.conclude(&run, json!({"says": "ready"}));
	let ended = project.finish(&run);
	assert_eq!(ended["conclusion"]["words"], "ready");
}

/// A gap is the best hint at the next test, and somebody may have written it.
#[test]
fn what_was_not_checked_is_followed_up() {
	let project = Project::new(LEAVE);
	let run = project.begin(json!({}));
	for what in ["a restart", "a full disk", "Windows"] {
		let gap = json!({"what": what, "kind": "left_out", "why": "y"});
		project.note(&run, "not_checked", gap).expect("it is noted");
	}
	let ended = project.finish(&run);
	assert_eq!(ended["not_checked"][1]["id"], "N2");
	assert_eq!(ended["not_checked"][1]["what"], "a full disk");
	let set =
		|given: Value| project.act(&run, with(json!({"action": "set"}), given));
	for (given, words) in [
		(json!({"gaps": ["N4"], "resolution": "x"}), "N1, N2, N3"),
		(json!({"gaps": ["N1"]}), "resolution"),
		(json!({"gaps": ["N1"], "resolution": " "}), "resolution"),
		(json!({"gaps": [], "resolution": "x"}), "names"),
		(
			json!({"gaps": ["N1"], "resolution": "x", "status": "fixed"}),
			"no status",
		),
		(
			json!({"gaps": ["N1"], "resolution": "x", "command": "make"}),
			"showed",
		),
		(
			json!({"gaps": ["N1"], "findings": ["F1"], "resolution": "x"}),
			"gaps or findings",
		),
		(json!({"findings": ["F1"], "resolution": "x"}), "status"),
	] {
		let why = set(given.clone()).expect_err("it is refused");
		assert!(why.contains(words), "{given}: {why}");
	}
	let given = json!({"gaps": ["N1", "N3"], "resolution": "first"});
	set(given).expect("it is recorded");
	let given = json!({
		"gaps": ["N1"], "resolution": "a test for it", "command": "make t",
		"showed": "3 passed",
	});
	set(given).expect("the last word counts");
	let found = project.act(&run, json!({"action": "find"}));
	let gaps = found.expect("it is found")["not_checked"].clone();
	assert_eq!(gaps[0]["resolution"], "a test for it");
	assert_eq!(gaps[0]["showed"], "3 passed");
	assert_eq!(gaps[1]["resolution"], Value::Null);
	let page = text(&run, "report.html");
	for words in ["N2", "a test for it", "make t", "3 passed"] {
		assert!(page.contains(words), "{words}: {page}");
	}
	let close = json!({"action": "close", "by": "agent"});
	let closed = project.act(&run, close).expect("it closes all the same");
	assert_eq!(closed["not_followed_up"][0]["id"], "N2");
	assert_eq!(closed["not_followed_up"][0]["what"], "a full disk");
	assert_eq!(closed["not_followed_up"][1], Value::Null);
	let why = set(json!({"gaps": ["N2"], "resolution": "x"}));
	assert!(why.expect_err("it is closed").contains("closed"));
}

/// The places that somebody asks about.
fn places() -> Value {
	json!({"look_at": ["totals(): what of a sum past the end?", "the lock"]})
}

/// In a brief they would steer, so they come once the reviewer has concluded.
#[test]
fn places_come_after_the_first_conclusion() {
	let project = Project::new(LEAVE);
	let begun = project.ask(places()).expect("it begins");
	let run = PathBuf::from(begun["run"].as_str().expect("there is one"));
	assert_eq!(begun["look_at"], 2);
	assert!(begun["then"].as_str().expect("words").contains("look_at"));
	assert!(!begun["agents"].to_string().contains("look_at"));
	let is_told = || {
		let files = fs::read_dir(&run).expect("it is there").flatten();
		let mut files = files.filter(|file| file.path().is_file());
		files.any(|file| {
			let text = fs::read_to_string(file.path()).unwrap_or_default();
			text.contains("past the end") || text.contains("look_at")
		})
	};
	assert!(!is_told());
	project
		.note(&run, "finding", finding("F1", "low"))
		.expect("it is noted");
	// Somebody may rate a finding early, which makes a report there.
	let rate = json!({
		"action": "set", "findings": ["F1"], "status": "open", "severity": "low",
	});
	project.act(&run, rate).expect("it is recorded");
	assert!(run.join("report.html").exists() && !is_told());
	let first = json!({"says": "ready"});
	let told = project.conclude(&run, first.clone());
	let asked = told["look_at"].as_str().expect("it is asked");
	for words in ["past the end", "the lock", "conclude again", "no hint"] {
		assert!(asked.contains(words), "{words}: {asked}");
	}
	assert!(!is_told());
	project
		.note(&run, "finding", finding("F2", "high"))
		.expect("it is noted");
	let last = json!({"says": "ready_after", "after": ["F2"]});
	let told = project.conclude(&run, last);
	assert_eq!(told["look_at"], Value::Null, "it is asked once");
	let ended = project.finish(&run);
	let looked = &ended["look_at"];
	assert_eq!(looked["places"][1], "the lock");
	assert_eq!(looked["reviewers"][0]["before"], "ready");
	assert_eq!(looked["reviewers"][0]["after"], "ready after F2");
	assert!(is_told());
	let page = text(&run, "report.html");
	for words in ["past the end", "ready after F2", "after it was asked"] {
		assert!(page.contains(words), "{words}: {page}");
	}
	let look = Run::standing(&run).expect("it is read").0.look_at;
	assert_eq!(look.expect("it is kept").found, ["F2"]);

	// One that says no more is told so.
	let run = project.begin(places());
	project.conclude(&run, first);
	let ended = project.finish(&run);
	assert_eq!(ended["look_at"]["reviewers"][0]["after"], Value::Null);
	let page = text(&run, "report.html");
	assert!(page.contains("did not conclude again"), "{page}");
	let run = project.begin(json!({}));
	let told = project.conclude(&run, json!({"says": "ready"}));
	assert_eq!(told["look_at"], Value::Null);
	assert_eq!(project.finish(&run)["look_at"], Value::Null);
}

/// Both of two are asked, and each once it has concluded.
#[test]
fn both_of_a_pair_are_asked() {
	let project = Project::new(LEAVE);
	let given = with(places(), json!({"second": {"effort": "medium"}}));
	let begun = project.ask(given).expect("it begins");
	let run = |of: &Value| PathBuf::from(of["run"].as_str().expect("one"));
	let (one, two) = (run(&begun), run(&begun["second"]));
	for run in [&one, &two] {
		let told = project.conclude(run, json!({"says": "ready"}));
		assert!(told["look_at"].is_string(), "{told}");
	}
	for run in [&one, &two] {
		let ended = project.finish(run);
		assert_eq!(ended["look_at"]["reviewers"][0]["before"], "ready");
	}
	let told = project.act(&one, json!({"action": "compare"}));
	told.expect("they are still a pair");

	// The comparison says which are older, as the rest of the report does.
	let pair = json!({"second": {"effort": "medium"}});
	let begun = project.ask(pair).expect("it begins");
	let (one, two) = (run(&begun), run(&begun["second"]));
	for run in [&one, &two] {
		let older = with(finding("F1", "high"), json!({"older": true}));
		project.note(run, "finding", older).expect("it is noted");
		project.finish(run);
	}
	let page = text(&one, "report.html");
	assert!(
		page.contains("F1 (high, older than the change, open)"),
		"{page}"
	);
}

/// What is asked has to be something, and not a second brief.
#[test]
fn places_are_few_and_not_empty() {
	let project = Project::new(LEAVE);
	for (given, words) in
		[(json!([" "]), "empty"), (json!(vec!["x"; 11]), "10")]
	{
		let why = project.ask(json!({"look_at": given}));
		assert!(why.expect_err("it is refused").contains(words));
	}
	let runs = project.root().join(".adversarial-review");
	assert!(!runs.exists());
	// Live files and existing code have reviewers too.
	let live = json!({"change": {"scope": "uncommitted"}});
	let run = project.begin(with(places(), live));
	let told = project.conclude(&run, json!({"says": "ready"}));
	assert!(told["look_at"].is_string(), "{told}");
	// A person gives them by a command.
	let given = json!({
		"action": "start", "change": {"scope": "staged"},
		"choices": {
			"goal_source": "none", "variant": "generic", "mode": "base",
			"described": "it",
		},
		"look_at": ["the lock"],
	});
	let begun = project.tool("run", given).expect("it begins");
	assert_eq!(begun["look_at"], 1);
}

impl Project {
	/// Begins a deep review of existing code with two dimensions, whose one
	/// part puts no name before the IDs of its findings.
	fn deep_on_code(&self, more: Value) -> PathBuf {
		let selection = json!({"paths": ["a.py"]});
		let measured = json!({"action": "measure", "code": selection});
		self.tool("target", measured).expect("it is measured");
		let parts = json!([{"id": "P1", "paths": ["a.py"]}]);
		let code = with(selection, json!({"parts": parts}));
		let divided = json!({"action": "divide", "code": code});
		let divided = self.tool("target", divided).expect("it is divided");
		let names = json!(["test-gaps", "public-interface"]);
		let start = json!({
			"action": "start",
			"code": with(code, json!({
				"scope": divided["scope"], "dimensions": names,
			})),
			"choices": {
				"goal_source": "none", "variant": "generic", "mode": "deep",
				"described": "it",
			},
		});
		let begun = self.tool("run", with(start, more)).expect("it begins");
		PathBuf::from(begun["run"].as_str().expect("there is one"))
	}
}

/// With one part a reviewer is P1-D1, and its findings are D1-F1 and so on.
#[test]
fn each_of_a_deep_review_of_code_has_its_own() {
	let project = Project::new(LEAVE);
	let run = project.deep_on_code(places());
	let found = |id: &str| {
		project
			.note(&run, "finding", finding(id, "medium"))
			.expect("it is noted");
	};
	found("D1-F1");
	found("D1-F2");
	found("D2-F1");
	let refute = json!({
		"action": "verdicts",
		"verdicts": [{
			"id": "D1-F2", "refuted": true, "verdict": "confirmed",
			"reason": "no",
		}],
	});
	project.act(&run, refute).expect("it is recorded");
	let first = json!({"says": "ready", "reviewer": "P1-D1"});
	let told = project.conclude(&run, first);
	assert_eq!(told["line"], "0 high, 1 medium, 0 low");
	found("D1-F3");
	found("D2-F2");
	let ended = project.finish(&run);
	assert_eq!(ended["look_at"]["found"], json!(["D1-F3"]));
	let of = &ended["look_at"]["reviewers"];
	assert_eq!(of[0]["before"], "ready");
	assert_eq!(of[1]["before"], Value::Null, "it never concluded");
}

/// What a reviewer named has to be judged by it again, and by nobody else.
#[test]
fn a_correction_leaves_the_conclusion_to_its_reviewer() {
	let project = Project::new(LEAVE);
	let run = project.begin(json!({}));
	let one = finding("F1", "high");
	project.note(&run, "finding", one.clone()).expect("noted");
	let again = with(one, json!({"replaces": true, "older": true}));
	let told = project
		.noted(&run, "finding", again.clone())
		.expect("noted");
	assert_eq!(told["then"], Value::Null);
	project.conclude(&run, json!({"says": "ready"}));
	let told = project.noted(&run, "finding", again).expect("noted");
	let then = told["then"].as_str().expect("it is told");
	// What cannot be read is told before anything changes.
	let before = text(&run, "findings.jsonl");
	fs::write(run.join("conclusions.jsonl"), "odd\n{}\n").expect("written");
	let again = with(finding("F1", "low"), json!({"replaces": true}));
	project
		.note(&run, "finding", again)
		.expect_err("it is damaged");
	assert_eq!(text(&run, "findings.jsonl"), before);
	assert!(then.contains("conclude again"), "{then}");
}

/// An earlier defect that is still there cannot be put aside as older.
#[test]
fn a_second_look_does_not_pass_over_what_is_still_there() {
	let project = Project::new(LEAVE);
	let first = project.begin(json!({}));
	let one = finding("F1", "high");
	project.note(&first, "finding", one.clone()).expect("noted");
	project.finish(&first);
	project.stage("3\n");
	let run = project.begin(json!({"since": first}));
	let brief = text(&run, "brief.md");
	assert!(brief.contains("do not give it `older`"), "{brief}");
	project.note(&run, "finding", one.clone()).expect("noted");
	let recheck = json!({"finding": "F1", "says": "still_there", "why": "x"});
	project.note(&run, "rechecked", recheck).expect("noted");
	project.conclude(&run, json!({"says": "ready_after", "after": ["F1"]}));
	let again = with(one, json!({"replaces": true, "older": true}));
	project.note(&run, "finding", again).expect("noted");
	let ended = project.finish(&run);
	assert_eq!(ended["conclusion"]["words"], "ready after F1 (open)");
}

/// A slip in an ID must not wipe out what another reviewer found.
#[test]
fn a_correction_among_several_names_its_reviewer() {
	let project = Project::new(LEAVE);
	let run = project.deep_on_code(json!({}));
	let found = |what: Value| project.note(&run, "finding", what);
	let again = json!({"replaces": true});
	let why = found(finding("F1", "high")).expect_err("whose is it?");
	assert!(why.contains("D1-F1"), "{why}");
	found(finding("D1-F1", "high")).expect("it is noted");
	let why = found(finding("D1-F1", "low")).expect_err("it is taken");
	assert!(!why.contains("replaces"), "{why}");
	found(with(finding("D1-F1", "low"), again)).expect("it is corrected");
}

/// What others said of a finding is kept where it is theirs, and what a
/// verifier said of the old wording is not said of the new.
#[test]
fn a_correction_keeps_what_others_said() {
	let project = Project::new(LEAVE);
	let run = project.deep_on_code(json!({}));
	let one = finding("D1-F1", "high");
	project.note(&run, "finding", one.clone()).expect("noted");
	let verdict = json!({
		"action": "verdicts",
		"verdicts": [{
			"id": "D1-F1", "refuted": false, "verdict": "confirmed",
			"reason": "yes",
		}],
	});
	project.act(&run, verdict).expect("it is recorded");
	let set = json!({
		"action": "set", "findings": ["D1-F1"], "status": "open",
		"resolution": "seen", "severity": "low", "command": "make",
		"showed": "ok",
	});
	project.act(&run, set).expect("it is recorded");
	assert!(Run::standing(&run).expect("read").1[0].is_verified);
	let again = with(one, json!({"replaces": true}));
	project
		.note(&run, "finding", again)
		.expect("it is corrected");
	let one = Run::standing(&run).expect("it is read").1.remove(0);
	assert!(!one.is_verified);
	assert_eq!([&*one.own_severity, &*one.resolution], ["low", "seen"]);
	assert_eq!(
		[&*one.settled_command, &*one.settled_showed],
		["make", "ok"]
	);
}

/// Asking was worth it also where a finding it led back to was corrected.
#[test]
fn a_correction_after_asking_counts_for_it() {
	let project = Project::new(LEAVE);
	let run = project.begin(places());
	let one = finding("F1", "low");
	project.note(&run, "finding", one.clone()).expect("noted");
	project.conclude(&run, json!({"says": "ready"}));
	let again = json!({"replaces": true, "severity": "high"});
	for _ in 0..2 {
		let again = with(one.clone(), again.clone());
		project
			.note(&run, "finding", again)
			.expect("it is corrected");
	}
	// Nor is it lost where the review fails after all.
	let failed = json!({"action": "finish", "is_failed": true});
	let ended = project.act(&run, failed).expect("it ends");
	assert_eq!(ended["look_at"]["found"], json!(["F1"]));
	assert_eq!(ended["look_at"]["reviewers"][0]["before"], "ready");
}

/// Only the reviewer that concluded is told to do so again. Several may note
/// at once, and each is asked about the places once.
#[test]
fn several_reviewers_note_at_once() {
	let project = Project::new(LEAVE);
	let run = project.deep_on_code(places());
	std::thread::scope(|all| {
		for one in ["D1", "D2"] {
			let (project, run) = (&project, &run);
			all.spawn(move || {
				let id = |n: usize| format!("{one}-F{n}");
				let note = |what: Value| {
					project.noted(run, "finding", what).expect("it is noted")
				};
				note(finding(&id(1), "low"));
				let again = json!({"replaces": true});
				let told = note(with(finding(&id(1), "medium"), again.clone()));
				assert_eq!(told["then"], Value::Null, "it has not concluded");
				let says =
					json!({"says": "ready", "reviewer": format!("P1-{one}")});
				let told = project.conclude(run, says.clone());
				assert!(told["look_at"].is_string(), "{told}");
				note(finding(&id(2), "low"));
				let told = note(with(finding(&id(1), "low"), again));
				assert!(told["then"].is_string(), "{told}");
				let told = project.conclude(run, says);
				assert_eq!(told["look_at"], Value::Null);
				assert_eq!(told["line"], "0 high, 0 medium, 2 low");
			});
		}
	});
	let ended = project.finish(&run);
	let found = &ended["look_at"]["found"];
	assert_eq!(found.as_array().expect("a list").len(), 4, "{found}");
}

/// Lines of an older version have no IDs, and get the same ones.
#[test]
fn gaps_of_an_older_run_have_ids() {
	let project = Project::new(LEAVE);
	let run = project.begin(json!({}));
	project.finish(&run);
	let gap = json!({"what": "a", "kind": "left_out", "why": "b"});
	let lines = format!("{gap}\n{gap}\n");
	fs::write(run.join("not_checked.jsonl"), lines).expect("written");
	let set = json!({"action": "set", "gaps": ["N2"], "resolution": "x"});
	project.act(&run, set).expect("it is recorded");
	let found = project.act(&run, json!({"action": "find"}));
	let gaps = found.expect("it is found")["not_checked"].clone();
	assert_eq!([&gaps[0]["id"], &gaps[1]["id"]], ["N1", "N2"]);
	assert_eq!(gaps[1]["resolution"], "x");
}

/// What cannot be read is told, and a note is recorded whole or refused.
#[test]
fn damage_is_told_and_not_passed_over() {
	let project = Project::new(LEAVE);
	let run = project.begin(json!({}));
	project.finish(&run);
	fs::write(run.join("not_checked.jsonl"), "odd\n{}\n").expect("written");
	let close = json!({"action": "close", "by": "agent"});
	let closed = project.act(&run, close).expect("it closes");
	let why = closed["unreadable"].to_string();
	assert!(why.contains("not_checked.jsonl"), "{closed}");

	let run = project.begin(places());
	let odd = "{\"id\": \"F1\", \"severity\": \"odd\"}\n";
	fs::write(run.join("findings.jsonl"), odd).expect("written");
	let ready = json!({"says": "ready", "why": "x"});
	project
		.note(&run, "conclusion", ready)
		.expect_err("the counts cannot be made");
	assert_eq!(text(&run, "conclusions.jsonl"), "");
}
