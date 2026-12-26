//! What a review cost: what is kept of its agents, how that is priced, and
//! what is said where something is not known.

mod common;

use std::{
	fs,
	path::{Path, PathBuf},
};

use common::git;
use serde_json::{Value, json};
use tempfile::TempDir;

/// A repository with a change, and a home folder.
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
		let root = project.at("p");
		git(&root, &["init", "-q", "--template="]);
		git(&root, &["config", "user.name", "t"]);
		git(&root, &["config", "user.email", "t@example.invalid"]);
		git(&root, &["add", "-A"]);
		git(&root, &["commit", "-q", "-m", "x"]);
		project.write("p/a.py", "2\n");
		project
	}

	/// A folder of it.
	fn at(&self, name: &str) -> PathBuf {
		self.held.path().join(name)
	}

	/// Writes a file.
	fn write(&self, name: &str, text: &str) {
		let path = self.at(name);
		fs::create_dir_all(path.parent().expect("a folder")).expect("made");
		fs::write(path, text).expect("it is written");
	}

	/// Has the program do a job here.
	fn ask(&self, words: [&str; 2], mut given: Value) -> Result<Value, String> {
		if words[1] != "used" {
			given["cwd"] = json!(self.at("p"));
		}
		common::job(&self.at("home"), words, &given)
	}

	/// Does something with runs.
	fn run(&self, given: Value) -> Value {
		self.ask(["tool", "run"], given).expect("it is done")
	}

	/// Starts a review, a deep one of so many dimensions or a base one.
	fn start(&self, dimensions: &[&str]) -> PathBuf {
		let mode = if dimensions.is_empty() {
			"base"
		} else {
			"deep"
		};
		let begun = self.run(json!({
			"action": "start",
			"change": {"scope": "uncommitted", "dimensions": dimensions},
			"choices": {
				"goal_source": "none", "variant": "generic", "mode": mode,
				"described": "it",
			},
		}));
		begun["run"].as_str().expect("there is a run").into()
	}

	/// Tells of an agent whose turn ended.
	fn used(&self, run: &Path, agent: &str, part: Value) -> Result<(), String> {
		let mut given = json!({
			"run": run, "agent": agent, "role": "reviewer",
			"model": "claude-opus-5-6", "input": 38, "cache_write": 207_051,
			"cache_read": 2_465_439, "output": 30_883, "ms": 359_000,
		});
		for (key, value) in part.as_object().expect("an object") {
			given[key] = value.clone();
		}
		self.ask(["plugin", "used"], given).map(drop)
	}

	/// Ends a run whose reviewers looked, and gives what that answered.
	fn finish(&self, run: &Path) -> Value {
		let check = json!({"name": "x", "covered": "all"});
		self.ask(["tool", "note"], json!({"run": run, "check": check}))
			.expect("it is noted");
		self.run(json!({"action": "finish", "run": run}))
	}

	/// What a run of a base review cost, in words.
	fn words(&self, part: Value) -> String {
		let run = self.start(&[]);
		self.used(&run, "a", part).expect("it is kept");
		let cost = self.finish(&run)["cost"]["words"].clone();
		cost.as_str().expect("it is told").to_owned()
	}
}

/// A million of each, so that a price is the sum of its four.
fn million(model: &str) -> Value {
	let million = 1_000_000;
	json!({
		"model": model, "input": million, "cache_write": million,
		"cache_read": million, "output": million,
	})
}

/// The figures are those of a real review, worked out by hand.
#[test]
fn a_review_says_what_it_cost() {
	let project = Project::new("");
	let run = project.start(&[]);
	project.used(&run, "a", json!({})).expect("it is kept");
	let ended = project.finish(&run);
	let cost = &ended["cost"];
	// 38 × 4 + 207,051 × 5 + 2,465,439 × 0.2 + 30,883 × 20, by the million.
	assert_eq!(cost["dollars"], 2.146);
	assert_eq!(cost["words"], "$2.15 at list prices");
	assert_eq!(cost["models"][0]["cache_read"], 2_465_439);
	let page = fs::read_to_string(run.join("report.html")).expect("a report");
	for words in ["$2.15 at list prices", "claude-opus-5-6", "2,465,439"] {
		assert!(page.contains(words), "{words}");
	}
	let kept = fs::read_to_string(run.join("costs.jsonl")).expect("kept");
	assert!(!kept.contains('$') && !kept.contains("dollars"), "{kept}");
	assert!(kept.contains("\"at\""), "{kept}");
}

/// An agent that waits for something ends its turn more than once, and a review
/// may be done with several models.
#[test]
fn all_that_its_agents_used_is_added_up() {
	let project = Project::new("");
	let run = project.start(&["test-gaps", "public-interface"]);
	let opus = million("claude-opus-5-6");
	project.used(&run, "a", opus.clone()).expect("it is kept");
	project.used(&run, "a", opus.clone()).expect("it is kept");
	project.used(&run, "b", opus).expect("it is kept");
	let mut verifier = million("claude-sonnet-5-6");
	verifier["role"] = json!("verifier");
	project.used(&run, "c", verifier).expect("it is kept");
	let cost = project.finish(&run)["cost"].clone();
	// 29.20 for each of three, and 14.60.
	assert_eq!(cost["words"], "$102.20 at list prices");
	assert_eq!(cost["models"].as_array().expect("a list").len(), 2);
}

/// The report was made before the last agent's turn ended.
#[test]
fn what_comes_late_is_in_the_report_too() {
	let project = Project::new("");
	let run = project.start(&[]);
	let ended = project.finish(&run);
	assert_eq!(ended["cost"], Value::Null);
	let page = || fs::read_to_string(run.join("report.html")).expect("one");
	assert!(!page().contains("list prices"));
	project.used(&run, "a", json!({})).expect("it is kept");
	assert!(page().contains("$2.15 at list prices"));
	let find = json!({"action": "find", "run": run});
	assert_eq!(project.run(find)["cost"]["dollars"], 2.146);
}

/// Of a deep review whose chat was closed only some of the agents are known.
#[test]
fn what_is_missing_is_said() {
	let project = Project::new("");
	let run = project.start(&["test-gaps", "public-interface"]);
	project.used(&run, "a", json!({})).expect("it is kept");
	// Neither another turn nor a verifier stands for the second reviewer.
	let none = json!({
		"input": 0, "cache_write": 0, "cache_read": 0, "output": 0,
		"role": "verifier",
	});
	project.used(&run, "v", none.clone()).expect("it is kept");
	let mut again = none;
	again["role"] = json!("reviewer");
	project.used(&run, "a", again).expect("it is kept");
	let cost = project.finish(&run)["cost"].clone();
	assert_eq!(cost["words"], "$2.15 at list prices, so far as known");
	assert_eq!(cost["is_whole"], false);

	assert_eq!(
		project.words(million("claude-opus-9-1")),
		"4,000,000 tokens; there is no price for claude-opus-9-1"
	);
	// The price of a long prompt is higher, and a sum tells of none.
	assert_eq!(
		project.words(million("claude-haiku-5-5")),
		"at least $0.74 at list prices"
	);
	let few = json!({"cache_write": 1, "cache_read": 1, "output": 1});
	assert_eq!(project.words(few), "less than $0.01 at list prices");
}

/// The reviewers may all be known and something else be missing: a verifier, a
/// helper, or a turn that was cut off.
#[test]
fn whoever_began_is_to_end() {
	let project = Project::new("");
	let says = |run: &Path, agent: &str, role: &str, what: &str| {
		let given =
			json!({"run": run, "agent": agent, "role": role, "what": what});
		project.ask(["plugin", "used"], given).expect("it is kept");
	};
	let run = project.start(&[]);
	says(&run, "a", "reviewer", "began");
	project.used(&run, "a", json!({})).expect("it is kept");
	says(&run, "h", "helper", "began");
	let cost = project.finish(&run)["cost"].clone();
	assert_eq!(cost["words"], "$2.15 at list prices, so far as known");
	let helper = json!({"role": "helper"});
	project.used(&run, "h", helper).expect("it is kept");
	let find = json!({"action": "find", "run": run});
	let cost = project.run(find)["cost"].clone();
	assert_eq!(cost["words"], "$4.29 at list prices");

	let run = project.start(&[]);
	project.used(&run, "a", json!({})).expect("it is kept");
	says(&run, "a", "reviewer", "cut_off");
	let cost = project.finish(&run)["cost"].clone();
	assert_eq!(cost["is_whole"], false);
}

/// What a review that failed used was spent all the same. What it was cut off
/// at nobody knows.
#[test]
fn a_failed_review_says_its_cost() {
	let project = Project::new("");
	let run = project.start(&[]);
	project.used(&run, "a", json!({})).expect("it is kept");
	let end = json!({"action": "finish", "run": run, "is_failed": true});
	let ended = project.run(end);
	assert_eq!(ended["state"], "failed");
	let words = "$2.15 at list prices, so far as known";
	assert_eq!(ended["cost"]["words"], words);
}

/// A reviewer may be asked something days later.
#[test]
fn what_comes_after_the_review_does_not_lengthen_it() {
	let project = Project::new("");
	let run = project.start(&[]);
	project.used(&run, "a", json!({})).expect("it is kept");
	project.finish(&run);
	project.used(&run, "a", json!({})).expect("it is kept");
	let path = run.join("costs.jsonl");
	let kept = fs::read_to_string(&path).expect("it is there");
	let (first, last) = kept.trim_end().split_once('\n').expect("two");
	let last: Value = serde_json::from_str(last).expect("JSON");
	assert_eq!(last["is_late"], true);
	let mut last = last;
	last["at"] = json!("2099-01-01T00:00:00Z");
	fs::write(&path, format!("{first}\n{last}\n")).expect("written");
	let find = json!({"action": "find", "run": run});
	let took = project.run(find)["cost"]["took"].clone();
	assert!(took.as_str().expect("a text").ends_with(" s"), "{took}");
}

/// A model that is like another is not that one.
#[test]
fn a_price_is_found_by_the_whole_name() {
	let project = Project::new("");
	for (model, words) in [
		("claude-opus-5", "$36.75 at list prices"),
		("claude-opus-5-20260301", "$36.75 at list prices"),
		("claude-opus-5-6[1m]", "$29.20 at list prices"),
	] {
		assert_eq!(project.words(million(model)), words, "{model}");
	}
	for model in ["claude-opus-5-7", "claude-opus-55", "x.claude-opus-5-6"] {
		let words = project.words(million(model));
		assert!(words.contains("no price"), "{model}: {words}");
	}
}

/// An old review keeps the price of its day, and one from before all prices
/// has the first.
#[test]
fn a_price_counts_from_its_day() {
	let price = |since: &str, input: &str| {
		format!(
			"[[prices]]\nmodel = \"mine\"\nsince = {since}\ninput = {input}\n\
			 cache_write = 0\ncache_read = 0\noutput = 0\n"
		)
	};
	let settings = [
		price("2030-01-01", "9.0"),
		price("2020-01-01", "1.0"),
		price("2021-01-01", "2.0"),
	];
	let project = Project::new(&settings.concat());
	assert_eq!(project.words(million("mine")), "$2.00 at list prices");
	let project = Project::new(&settings[0]);
	assert_eq!(project.words(million("mine")), "$9.00 at list prices");
	// One's own of the same day goes before the shipped one.
	let own = price("2026-12-26", "7").replace("mine", "claude-opus-5-6");
	let project = Project::new(&own);
	assert_eq!(
		project.words(million("claude-opus-5-6")),
		"$7.00 at list prices"
	);
	// Also for a review from a day before both.
	let own = price("2099-01-01", "7");
	let both = [price("2099-01-01", "3"), own].concat();
	let project = Project::new(&both);
	assert_eq!(project.words(million("mine")), "$7.00 at list prices");
}

/// They may come with a clone, and make a review look cheap.
#[test]
fn a_project_s_prices_do_not_count() {
	let project = Project::new("");
	let file = "p/.claude/adversarial-review.toml";
	let price = "[[prices]]\nmodel = \"claude-opus-5-6\"\nsince = 2026-12-26\n\
	             input = 0\ncache_write = 0\ncache_read = 0\noutput = 0\n";
	project.write(file, price);
	assert_eq!(project.words(json!({})), "$2.15 at list prices");
	let told = project.run(json!({"action": "settings"}));
	assert!(told["unknown"].to_string().contains("prices"), "{told}");
}

/// A wrong price is refused where a review starts, with its file.
#[test]
fn a_wrong_price_is_refused() {
	for (part, words) in [
		("since = 2026-12-26", "input"),
		("since = \"soon\"\ninput = 1", "since"),
		("since = 2026-12-26\ninput = \"1\"", "input"),
		("since = 2026-12-26\ninput = -1", "input"),
	] {
		let rest = "cache_write = 1\ncache_read = 1\noutput = 1\n";
		let price = format!("[[prices]]\nmodel = \"m\"\n{part}\n{rest}");
		let project = Project::new(&price);
		let why = project
			.ask(["tool", "run"], json!({"action": "settings"}))
			.expect_err("it is refused");
		let is_told = why.contains("adversarial-review.toml")
			&& why.contains("prices")
			&& why.contains(words);
		assert!(is_told, "{part}: {why}");
	}
}

/// What is passed on is about a run, and nothing else is written to.
#[test]
fn only_a_run_takes_it() {
	let project = Project::new("");
	let other = project.at("p");
	assert!(project.used(&other, "a", json!({})).is_err());
	assert!(!other.join("costs.jsonl").exists());
	// A project may have a file of that name too.
	project.write("p/run.json", "{}");
	assert!(project.used(&other, "a", json!({})).is_err());
	assert!(!other.join("costs.jsonl").exists());
	let run = project.start(&[]);
	let wrong = json!({"role": "friend"});
	assert!(project.used(&run, "a", wrong).is_err());
	assert!(project.used(&run, "a", json!({"input": -1})).is_err());
	assert!(!run.join("costs.jsonl").exists());
}

/// The pane shows what the program makes of it.
#[test]
fn the_plugin_is_told_the_words() {
	let project = Project::new("");
	let run = project.start(&[]);
	let places = || project.ask(["plugin", "where"], json!({})).expect("told");
	assert_eq!(places()["costs"], json!({}));
	project.used(&run, "a", json!({})).expect("it is kept");
	let costs = places()["costs"].clone();
	let told = costs[run.to_str().expect("a text")].clone();
	assert_eq!(told, "$2.15 at list prices so far");
	project.finish(&run);
	let costs = places()["costs"].to_string();
	assert!(costs.contains("$2.15 at list prices"), "{costs}");
	assert!(!costs.contains("so far"), "{costs}");
}
