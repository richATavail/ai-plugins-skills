//! Two reviews of one state, blind to each other, and their comparison.

mod common;

use std::{
	fs,
	path::{Path, PathBuf},
	time::{Duration, Instant},
};

use adversarial_review::{run::Run, runs};
use common::git;
use serde_json::{Value, json};
use tempfile::TempDir;

/// The leave that a person gives sessions here.
const LEAVE: &str = "[agents]\nmay_start = true\nmodels = [\"opus\", \"sonnet\"]\n\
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

/// The second of the two, as most tests have it.
fn other() -> Value {
	json!({"model": "sonnet", "effort": "medium"})
}

impl Project {
	/// Starts two reviews, and gives their runs.
	fn two(&self) -> (PathBuf, PathBuf) {
		let begun = self.ask(json!({"second": other()})).expect("it begins");
		let run = |of: &Value| of["run"].as_str().expect("one").into();
		(run(&begun), run(&begun["second"]))
	}

	/// Records a finding.
	fn found(&self, run: &Path, id: &str, line: u32, what: &str) {
		let finding = json!({
			"id": id, "severity": "high", "dimension": "d", "file": "a.py",
			"line": line, "summary": what, "failure_scenario": "it fails",
			"verdict": "confirmed", "also_at": [format!("b.py:{line} - too")],
		});
		self.note(run, "finding", finding).expect("it is noted");
	}

	/// Asks for the comparison.
	fn compare(&self, run: &Path, same: Value) -> Result<Value, String> {
		let mut given = json!({"action": "compare", "run": run});
		if !same.is_null() {
			given["same"] = same;
		}
		self.tool("run", given)
	}

	/// Has git put each file it writes through a command.
	#[cfg(unix)]
	fn filter(&self, command: &str) {
		let root = self.root();
		self.write("p/.git/info/attributes", "a.py filter=odd\n");
		git(&root, &["config", "filter.odd.smudge", command]);
		git(&root, &["config", "filter.odd.clean", "cat"]);
		git(&root, &["config", "filter.odd.required", "true"]);
	}

	/// Two reviews that are over: F1 of the first and F2 of the other are one
	/// defect, and each has one that only it found.
	fn compared(&self) -> (PathBuf, PathBuf) {
		let (one, two) = self.two();
		self.found(&one, "F1", 10, "it loses data");
		self.found(&one, "F2", 90, "it is slow");
		self.found(&two, "F1", 300, "it says too little");
		self.found(&two, "F2", 14, "data goes missing");
		let used = json!({
			"run": one, "agent": "a", "role": "reviewer",
			"model": "claude-opus-5-6", "input": 38, "cache_write": 207_051,
			"cache_read": 2_465_439, "output": 30_883, "ms": 359_000,
		});
		let home = self.held.path().join("home");
		common::job(&home, ["plugin", "used"], &used).expect("it is kept");
		self.finish(&one);
		self.finish(&two);
		(one, two)
	}
}

/// Each has its own model and folder, and neither hears of the other.
#[test]
fn one_start_gives_two_reviews() {
	let project = Project::new(LEAVE);
	let begun = project.ask(json!({"second": other()})).expect("it begins");
	let agents = begun["agents"].as_array().expect("a list");
	assert_eq!(agents.len(), 2);
	assert_eq!(agents[0]["model"], "opus");
	assert_eq!(agents[1]["model"], "sonnet");
	assert_eq!(agents[1]["effort"], "medium");
	let costs = begun["costs"].as_str().expect("a text");
	assert_eq!(
		costs,
		"1 agent: opus at high effort, and 1 agent: sonnet at medium effort"
	);
	assert!(begun["then"].as_str().expect("a text").contains("compare"));
	let paths = |of: &Value| {
		["run", "copy"].map(|key| of[key].as_str().expect("one").to_owned())
	};
	let (one, two) = (paths(&begun), paths(&begun["second"]));
	assert_ne!(one, two);
	assert_eq!(begun["tree"], begun["second"]["tree"]);
	let brief = |paths: &[String; 2]| {
		let brief = text(Path::new(&paths[0]), "brief.md");
		brief.replace(&paths[0], "RUN").replace(&paths[1], "COPY")
	};
	assert_eq!(brief(&one), brief(&two));
	let id = |paths: &[String; 2]| {
		paths[0].rsplit('/').next().expect("a name").to_owned()
	};
	assert!(!text(Path::new(&one[0]), "brief.md").contains(&id(&two)));
	for (own, other) in [(&one, &two), (&two, &one)] {
		let facts = text(Path::new(&own[0]), "run.json");
		let facts: Value = serde_json::from_str(&facts).expect("JSON");
		assert_eq!(facts["pair"]["run"], id(other));
	}
}

/// A refused start leaves nothing behind.
#[test]
fn two_reviews_need_leave_and_one_state() {
	let project = Project::new(LEAVE);
	let refused = |given: Value, words: &str| {
		let why = project.ask(given).expect_err("it is refused");
		assert!(why.contains(words), "{words}: {why}");
	};
	refused(json!({"second": {"model": "fable"}}), "may not use fable");
	refused(json!({"second": {"model": "none"}}), "no model 'none'");
	refused(json!({"second": {}}), "profile, model or effort");
	let live = json!({"scope": "uncommitted"});
	refused(json!({"second": other(), "change": live}), "exact state");
	let runs = project.root().join(".adversarial-review");
	assert!(!runs.exists());
	let start = json!({
		"action": "start",
		"change": {"scope": "staged", "dimensions": ["test-gaps"]},
		"choices": {
			"goal_source": "none", "variant": "generic", "mode": "deep",
			"described": "it",
		},
		"second": other(),
	});
	let why = project.tool("run", start).expect_err("it is refused");
	assert!(why.contains("deep"), "{why}");
}

/// The first is made by the time that the second is refused.
#[cfg(unix)]
#[test]
fn a_second_that_fails_takes_the_first_along() {
	let project = Project::new(LEAVE);
	let before = project.begin(json!({}));
	let out = project.root().join(".adversarial-review");
	let current = || fs::read_to_string(out.join("current")).expect("it names");
	let shown = current();
	let copies = project.held.path().join("home/.cache/adversarial-review");
	let count = |folder: &Path| fs::read_dir(folder).expect("there").count();
	let had = (count(&out), count(&copies));
	// Git cannot write the file a second time.
	let made = project.held.path().join("made");
	let made = made.display();
	project.filter(&format!("test -e {made} && exit 1; touch {made}; cat"));
	let given = json!({"second": other()});
	project.ask(given).expect_err("it is refused");
	assert_eq!((count(&out), count(&copies)), had);
	assert_eq!(current(), shown);
	project.finish(&before);
}

/// Somebody may stage something else just then.
#[cfg(unix)]
#[test]
fn two_reviews_are_of_one_state() {
	let project = Project::new(LEAVE);
	// What git runs as it writes the first copy.
	let (made, root) = (project.held.path().join("made"), project.root());
	let (made, root) = (made.display(), root.display());
	project.filter(&format!(
		"test -e {made} || {{ touch {made}; echo 9 > {root}/new.py; \
		 env -u GIT_INDEX_FILE -u GIT_DIR -u GIT_WORK_TREE \
		 git -C {root} add new.py; }}; cat"
	));
	let given = json!({"second": other()});
	let why = project.ask(given).expect_err("it is refused");
	assert!(why.contains("changed while"), "{why}");
	let out = project.root().join(".adversarial-review");
	assert_eq!(fs::read_dir(out).expect("it is there").count(), 0);
}

/// What is compared is who reviewed, so both are asked the same.
#[test]
fn both_have_the_first_one_s_checklist() {
	let settings = "[profiles.data]\nchecklist = \"db\"\n\
	                documents = [\"why.md\"]\n\
	                [profiles.quick]\nmodel = \"sonnet\"\n\
	                effort = \"medium\"\n\
	                [checklists.db]\nmigrations = \"what is lost\"\n";
	let project = Project::new(&format!("{LEAVE}{settings}"));
	project.write("p/why.md", "why\n");
	let quick = json!({"profile": "quick"});
	for (first, second, words) in [
		(
			json!({"profile": "data"}),
			quick.clone(),
			"quick, asked as data",
		),
		(json!({"profile": "data"}), other(), "none, asked as data"),
		(
			quick.clone(),
			json!({"profile": "data"}),
			"data, asked as quick",
		),
		(json!({}), json!({"profile": "data"}), "data, asked as none"),
		// These two ask the same, so there is nothing to say.
		(json!({}), quick, "quick"),
	] {
		let mut given = first.clone();
		given["second"] = second;
		let begun = project.ask(given).expect("it begins");
		let run = |of: &Value| {
			PathBuf::from(of["run"].as_str().expect("there is one"))
		};
		let runs = [run(&begun), run(&begun["second"])];
		for run in &runs {
			let brief = text(run, "brief.md");
			let is_data = first["profile"] == "data";
			assert_eq!(brief.contains("**migrations**"), is_data, "{words}");
			assert_eq!(brief.contains("why.md"), is_data, "{words}");
			project.finish(run);
		}
		// Whose questions they were is said where they are not its own.
		let page = text(&runs[1], "report.html");
		let row = format!("<dt>Profile</dt><dd>{words}</dd>");
		assert!(page.contains(&row), "{row}: {page}");
		assert!(!text(&runs[0], "report.html").contains("asked as"));
	}
}

/// Whether two findings are one defect says whoever read both.
#[test]
fn what_both_found_is_told_apart() {
	let project = Project::new(LEAVE);
	let (one, two) = project.compared();
	let told = project.compare(&one, Value::Null).expect("it is told");
	assert_eq!(told["is_compared"], false);
	assert_eq!(told["this"]["cost"]["words"], "$2.15 at list prices");
	assert_eq!(told["other"]["cost"], Value::Null);
	// Nobody said yet which are one, so none is known to be only of one.
	for run in [&one, &two] {
		let page = text(run, "report.html");
		assert!(page.contains("not compared yet"), "{page}");
		assert!(!page.contains("Only by"), "{page}");
	}
	assert_eq!(told["maybe"], json!([["F1", "F2"]]));
	assert_eq!(told["only_this"][0]["summary"], "it loses data");
	assert_eq!(told["only_this"][0]["failure_scenario"], "it fails");
	assert_eq!(told["only_other"][1]["summary"], "data goes missing");
	// One review may say in a line of a finding what the other has as its own.
	assert_eq!(told["only_other"][1]["also_at"], json!(["b.py:14 - too"]));
	let how = told["how"].as_str().expect("a text");
	assert!(how.contains("also_at"), "{how}");
	for (same, words) in [
		(json!([["F9", "F2"]]), "F9"),
		(json!([["F1", "F9"]]), "F9"),
		(json!([["F1"]]), "pair"),
	] {
		let why = project.compare(&one, same).expect_err("it is refused");
		assert!(why.contains(words), "{words}: {why}");
	}
	let told = project
		.compare(&one, json!([["F1", "F2"]]))
		.expect("it is kept");
	assert_eq!(told["is_compared"], true);
	let words = "1 found by both, 1 only by opus at high effort, 1 only by \
	             sonnet at medium effort";
	assert_eq!(told["words"], words);
	assert_eq!(told["both"][0]["this"]["id"], "F1");
	assert_eq!(told["both"][0]["other"]["id"], "F2");
	// From the other side it is the same the other way around.
	let told = project.compare(&two, Value::Null).expect("it is told");
	assert_eq!(told["both"][0]["this"]["id"], "F2");
	assert_eq!(told["only_this"][0]["id"], "F1");
	assert_eq!(told["maybe"], json!([]));
	for run in [&one, &two] {
		let page = text(run, "report.html");
		for words in ["found by both", "it loses data", "it says too little"] {
			assert!(page.contains(words), "{words}: {page}");
		}
	}
	assert!(text(&two, "report.html").contains("$2.15 at list prices"));
	// What one says as two is one defect all the same.
	let same = json!([["F1", "F1"], ["F1", "F2"]]);
	let told = project.compare(&one, same).expect("it is kept");
	let words = told["words"].as_str().expect("a text");
	assert!(
		words.starts_with("1 found by both, 1 only by opus"),
		"{words}"
	);
	project
		.compare(&one, json!([["F1", "F2"]]))
		.expect("it is kept");
	// What becomes of a finding shows in the other's report too.
	let set = json!({
		"action": "set", "run": two, "findings": ["F1"],
		"status": "invalid", "resolution": "x",
	});
	project.tool("run", set).expect("it is recorded");
	let page = text(&one, "report.html");
	assert!(page.contains("F1 (high, invalid)"), "{page}");
	// None may be the same, which is said by naming none.
	let told = project.compare(&one, json!([])).expect("it is kept");
	assert_eq!(told["is_compared"], true);
	assert_eq!(told["both"], json!([]));
}

/// A defect that both found is settled in both, often at the same moment.
#[test]
fn both_reports_are_right_when_both_are_settled_at_once() {
	let project = Project::new(LEAVE);
	let (one, two) = project.compared();
	project
		.compare(&one, json!([["F1", "F2"]]))
		.expect("it is kept");
	for round in 0..12 {
		let status = ["fixed", "deferred"][round % 2];
		std::thread::scope(|both| {
			for (run, id) in [(&one, "F1"), (&two, "F2")] {
				let set = json!({
					"action": "set", "run": run, "findings": [id],
					"status": status, "resolution": "x",
				});
				both.spawn(|| project.tool("run", set).expect("recorded"));
			}
		});
		for (run, this, that) in [(&one, "F1", "F2"), (&two, "F2", "F1")] {
			let page = text(run, "report.html");
			for id in [this, that] {
				let words = format!("{id} (high, {status})");
				assert!(page.contains(&words), "{round}: {words}");
			}
		}
	}
}

/// The other's report is made anew only while nobody else holds that run, or
/// an older one could take the place of a newer.
#[test]
fn the_other_s_report_waits_for_who_holds_it() {
	let project = Project::new(LEAVE);
	let (one, two) = project.compared();
	let held = fs::File::options()
		.write(true)
		.open(two.join("lock"))
		.expect("it is there");
	held.lock().expect("it can be held");
	let set = json!({
		"action": "set", "run": one, "findings": ["F1"],
		"status": "deferred", "resolution": "x",
	});
	let words = "F1 (high, deferred)";
	std::thread::scope(|both| {
		let settled = both.spawn(|| project.tool("run", set));
		// Its own comes first, and right after it the other's.
		let start = Instant::now();
		while !text(&one, "report.html").contains(words) {
			assert!(start.elapsed() < Duration::from_secs(60), "it hangs");
			std::thread::sleep(Duration::from_millis(5));
		}
		std::thread::sleep(Duration::from_millis(400));
		assert!(!text(&two, "report.html").contains(words));
		assert!(!settled.is_finished());
		drop(held);
		settled.join().expect("no panic").expect("it is recorded");
	});
	assert!(text(&two, "report.html").contains(words));
}

/// Whatever changes in one shows in the report of the other.
#[test]
fn the_other_s_report_keeps_up() {
	let project = Project::new(LEAVE);
	let (one, two) = project.compared();
	let (_, findings) = Run::standing(&two).expect("it is read");
	// As a person does it in the terminal view.
	runs::settle_as_read(&two, &findings[0], "invalid", Some("no"))
		.expect("it is recorded");
	let page = text(&one, "report.html");
	assert!(page.contains("F1 (high, invalid)"), "{page}");
	// The last turn of an agent may end after the review.
	let used = json!({
		"run": two, "agent": "b", "role": "reviewer",
		"model": "claude-opus-5-6", "input": 38, "cache_write": 207_051,
		"cache_read": 2_465_439, "output": 30_883, "ms": 359_000,
	});
	let words = "sonnet at medium effort: $2.15 at list prices";
	assert!(!page.contains(words), "{page}");
	let home = project.held.path().join("home");
	common::job(&home, ["plugin", "used"], &used).expect("it is kept");
	let page = text(&one, "report.html");
	assert!(page.contains(words), "{page}");
}

/// There is nothing to compare before both are over, or with only one.
#[test]
fn only_two_that_are_over_are_compared() {
	let project = Project::new(LEAVE);
	let (one, two) = project.two();
	project.finish(&one);
	let why = project.compare(&one, Value::Null).expect_err("one runs");
	assert!(why.contains("not complete"), "{why}");
	fs::remove_dir_all(&two).expect("it is gone");
	let why = project.compare(&one, Value::Null).expect_err("one is gone");
	assert!(why.contains("not there"), "{why}");
	// It is a review like any other all the same.
	let find = json!({"action": "find", "run": one});
	project.tool("run", find).expect("it is found");
	let single = project.begin(json!({}));
	project.finish(&single);
	let why = project
		.compare(&single, Value::Null)
		.expect_err("it is one");
	assert!(why.contains("second"), "{why}");
}

/// Nothing holds an agent back from reading what it can, so it is looked at.
#[test]
fn it_is_told_whether_one_saw_the_other() {
	let project = Project::new(LEAVE);
	let home = project.held.path().join("home");
	let saw = |run: &Path, text: &str| {
		project.write("transcript.jsonl", text);
		let transcript = project.held.path().join("transcript.jsonl");
		let given = json!({"run": run, "transcript": transcript});
		common::job(&home, ["plugin", "saw"], &given).expect("it is looked at")
	};
	let seen = |run: &Path| {
		let told = project.compare(run, Value::Null).expect("it is told");
		told["seen"].as_str().expect("a text").to_owned()
	};
	let name = |run: &Path| {
		let name = run.file_name().expect("a name");
		name.to_str().expect("a text").to_owned()
	};
	let (one, two) = project.two();
	saw(&one, &format!("{{\"text\": \"ls\\n{}\"}}\n", name(&two)));
	// What was seen is not unseen by another agent of the same review.
	saw(&one, "{}\n");
	project.finish(&one);
	project.finish(&two);
	let words = "opus at high effort came across";
	assert!(seen(&one).contains(words), "{}", seen(&one));
	assert!(seen(&one).contains("not looked at"), "{}", seen(&one));
	let page = text(&two, "report.html");
	assert!(page.contains(words), "{page}");

	let (one, two) = project.two();
	saw(&one, "{}\n");
	project.finish(&one);
	project.finish(&two);
	// The word that an agent stopped may come after its review was ended.
	saw(&two, "{}\n");
	assert!(seen(&one).starts_with("Neither"), "{}", seen(&one));
	// Afterwards the session may well ask the one about the other.
	saw(&one, &format!("{}\n", name(&two)));
	assert!(seen(&one).starts_with("Neither"), "{}", seen(&one));

	let single = project.begin(json!({}));
	saw(&single, "{}\n");
	assert!(!text(&single, "run.json").contains("pair"));
}
