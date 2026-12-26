//! A program that the reviewer can run: where it comes from, what its
//! reviewer is told, and what is left of the trials with it.

mod common;

use std::{
	fs,
	path::{Path, PathBuf},
};

use common::git;
use serde_json::{Value, json};
use tempfile::TempDir;

/// A repository with something staged, and a home folder that lets sessions
/// start reviews.
struct Project {
	/// Holds both, until the test is over.
	held: TempDir,
}

impl Project {
	/// One whose person has these settings besides.
	fn new(settings: &str) -> Self {
		let held = tempfile::tempdir().expect("a folder can be made");
		let project = Self { held };
		let settings = format!("[agents]\nmay_start = true\n{settings}");
		project.write("home/.claude/adversarial-review.toml", &settings);
		project.write("p/a.py", "1\n");
		let root = project.root();
		git(&root, &["init", "-q", "-b", "main", "--template="]);
		git(&root, &["config", "user.name", "t"]);
		git(&root, &["config", "user.email", "t@example.invalid"]);
		git(&root, &["config", "core.autocrlf", "false"]);
		git(&root, &["add", "-A"]);
		git(&root, &["commit", "-q", "-m", "x"]);
		project.write("p/a.py", "2\n");
		git(&root, &["add", "-A"]);
		project
	}

	/// The project's root.
	fn root(&self) -> PathBuf {
		self.held.path().join("p")
	}

	/// Writes a file, and gives its path.
	fn write(&self, name: &str, text: &str) -> String {
		let path = self.held.path().join(name);
		fs::create_dir_all(path.parent().expect("a folder")).expect("made");
		fs::write(&path, text).expect("it is written");
		path.to_str().expect("a text").replace('\\', "/")
	}

	/// The tree that is staged.
	fn tree(&self) -> String {
		git(&self.root(), &["write-tree"]).trim().to_owned()
	}

	/// Has one of Claude's tools do something here.
	fn tool(&self, name: &str, mut given: Value) -> Result<Value, String> {
		given["cwd"] = json!(self.root());
		let home = self.held.path().join("home");
		common::job(&home, ["tool", name], &given)
	}

	/// Asks for a review of what is staged with a program to run.
	fn ask(&self, program: Value) -> Result<Value, String> {
		self.ask_of("staged", program)
	}

	/// The same for a scope.
	fn ask_of(&self, scope: &str, program: Value) -> Result<Value, String> {
		let mut given = json!({"change": {"scope": scope}, "described": "it"});
		if !program.is_null() {
			given["program"] = program;
		}
		self.tool("start", given)
	}

	/// Starts one, and gives its run and its brief.
	fn begin(&self, program: Value) -> (PathBuf, String) {
		let begun = self.ask(program).expect("it begins");
		let run: PathBuf = begun["run"].as_str().expect("there is one").into();
		let brief = fs::read_to_string(run.join("brief.md")).expect("a brief");
		(run, brief)
	}

	/// Ends a run whose reviewer looked.
	fn finish(&self, run: &Path) -> Value {
		let check = json!({"name": "x", "covered": "all"});
		self.tool("note", json!({"run": run, "check": check}))
			.expect("it is noted");
		self.tool("run", json!({"action": "finish", "run": run}))
			.expect("it ends")
	}
}

/// What `run.json` has of the program.
fn kept(run: &Path) -> Value {
	let text = fs::read_to_string(run.join("run.json")).expect("it is there");
	let facts: Value = serde_json::from_str(&text).expect("it is JSON");
	facts["program"].clone()
}

/// The reviewer builds in its copy, which rules out a program that was left.
#[test]
fn a_reviewer_is_told_how_to_build() {
	let project = Project::new("");
	let (run, brief) = project.begin(json!({
		"build": "make `all`", "path": "out/shop", "kind": "release",
	}));
	for words in [
		"## Running the program",
		"```\nmake `all`\n```",
		"/p/out/shop`",
		"release build",
		"`--help`",
		"/trials/",
		"could_not_run",
		"also when a file is there already",
		"`git init`",
	] {
		assert!(brief.contains(words), "{words}: {brief}");
	}
	assert!(!brief.contains("{{"), "{brief}");
	assert_eq!(kept(&run)["build"], "make `all`");
	project.finish(&run);
	let page = fs::read_to_string(run.join("report.html")).expect("a report");
	assert!(page.contains("make `all`"), "{page}");
}

/// Times that a debug build shows say nothing.
#[test]
fn a_reviewer_is_told_what_kind_it_is() {
	let project = Project::new("");
	let (_, brief) = project.begin(json!({"build": "make", "kind": "debug"}));
	assert!(brief.contains("a debug build"), "{brief}");
	let (_, brief) = project.begin(json!({"build": "make"}));
	assert!(brief.contains("Nobody said"), "{brief}");
}

/// Without one the brief is as it always was.
#[test]
fn a_brief_without_a_program_says_nothing_of_one() {
	let project = Project::new("");
	let (run, brief) = project.begin(Value::Null);
	assert!(!brief.contains("Running the program"));
	assert!(!brief.contains("PROGRAM"));
	assert_eq!(kept(&run), Value::Null);
}

/// It has to be built from what is reviewed, by its tree and not by its name.
#[test]
fn a_ready_program_is_of_the_reviewed_state() {
	let project = Project::new("");
	let path = project.write("built/shop", "#!/bin/sh\n");
	let tree = project.tree();
	let program = json!({"path": path, "built_from": tree, "kind": "release"});
	let (run, brief) = project.begin(program);
	assert!(brief.contains(&format!("`{path}`")), "{brief}");
	assert!(!brief.contains("Build it"), "{brief}");
	assert_eq!(kept(&run)["built_from"], tree);

	for (program, words) in [
		(json!({"path": path}), "built_from"),
		(json!({"path": path, "built_from": "HEAD"}), "another state"),
		(
			json!({"path": path, "built_from": "gone"}),
			"no commit or tree",
		),
		(
			json!({"path": format!("{path}x"), "built_from": tree}),
			"is not there",
		),
		(
			json!({"path": "built/shop", "built_from": tree}),
			"whole path",
		),
		(
			json!({"build": "make", "path": "../shop"}),
			"within the copy",
		),
		(json!({"build": "make", "path": path}), "within the copy"),
		(json!({"build": " "}), "build"),
		(json!({}), "build or path"),
		(json!({"build": "make", "kind": "fast"}), "debug or release"),
		(
			json!({"build": "make", "built_from": tree}),
			"built_from is for",
		),
	] {
		let why = project.ask(program).expect_err("it is refused");
		assert!(why.contains(words), "{words}: {why}");
	}
	let copies = project.held.path().join("home/.cache/adversarial-review");
	let count = fs::read_dir(copies).expect("they are there").count();
	assert_eq!(count, 1, "a refused start leaves no copy");
}

/// The live files go on changing, so nobody could say what it is of.
#[test]
fn a_program_goes_with_an_exact_state_only() {
	let project = Project::new("");
	let program = json!({"build": "make"});
	let why = project.ask_of("uncommitted", program);
	let why = why.expect_err("it is refused");
	assert!(why.contains("exact state"), "{why}");
}

/// What a person always needs for a project they set once.
#[test]
fn a_person_s_settings_name_a_program() {
	let project = Project::new("");
	let own = "home/.claude/adversarial-review.toml";
	let settings = |project_folder: &str| {
		format!(
			"[agents]\nmay_start = true\n[[programs]]\n\
			 project = '{project_folder}'\nbuild = \"make\"\n\
			 path = \"out/shop\"\nkind = \"debug\"\n"
		)
	};
	let root = project.root().to_str().expect("a text").to_owned();
	project.write(own, &settings(&root));
	let (run, brief) = project.begin(Value::Null);
	assert!(brief.contains("```\nmake\n```"), "{brief}");
	assert_eq!(kept(&run)["is_set"], true);
	// What the call says counts before that, also that there is none.
	let (_, brief) = project.begin(json!({"build": "ninja"}));
	assert!(
		brief.contains("ninja") && !brief.contains("make\n"),
		"{brief}"
	);
	let (_, brief) = project.begin(json!({"none": true}));
	assert!(!brief.contains("Running the program"), "{brief}");
	// Live files are reviewed as ever.
	project
		.ask_of("uncommitted", Value::Null)
		.expect("it is not refused");
	// A whole path has a drive in it on Windows.
	let other = project.held.path().join("other");
	project.write(own, &settings(other.to_str().expect("a text")));
	let (_, brief) = project.begin(Value::Null);
	assert!(!brief.contains("Running the program"), "{brief}");
	for wrong in [
		settings("rel/ative"),
		settings(&root).replace("build = ", "bild = "),
		settings(&root).replace("debug", "fast"),
	] {
		project.write(own, &wrong);
		let why = project.ask(Value::Null).expect_err("it is refused");
		let is_told =
			why.contains("adversarial-review.toml") && why.contains("programs");
		assert!(is_told, "{why}");
	}
	project.write(own, &settings("rel/ative"));
	let why = project.ask(Value::Null).expect_err("it is refused");
	assert!(why.contains("a whole path or begin with ~/"), "{why}");
}

/// All folders of a repository are one project here, so a second program would
/// do nothing.
#[test]
fn a_second_program_of_a_project_is_told() {
	let project = Project::new("");
	let root = project.root().to_str().expect("a text").to_owned();
	let one = |build: &str| {
		format!("[[programs]]\nproject = '{root}'\nbuild = '{build}'\n")
	};
	let own = "home/.claude/adversarial-review.toml";
	project.write(own, &[one("make a"), one("make b")].concat());
	let told = project.tool("run", json!({"action": "settings"}));
	let told = told.expect("they are told");
	assert_eq!(told["program"]["build"], "make a");
	let unknown = told["unknown"].to_string();
	assert!(unknown.contains("make b"), "{unknown}");
}

/// A project's files may come with a clone, and so may what they would run.
#[test]
fn a_project_names_no_program() {
	let project = Project::new("");
	let root = project.root().to_str().expect("a text").to_owned();
	let settings =
		format!("[[programs]]\nproject = '{root}'\nbuild = 'make'\n");
	project.write("p/.claude/adversarial-review.toml", &settings);
	let (_, brief) = project.begin(Value::Null);
	assert!(!brief.contains("Running the program"), "{brief}");
	let told = project.tool("run", json!({"action": "settings"}));
	let told = told.expect("they are told")["unknown"].to_string();
	assert!(told.contains("programs"), "{told}");
}

/// A writer may build again while the review runs.
#[test]
fn a_program_that_was_replaced_is_told() {
	let project = Project::new("");
	let path = project.write("built/shop", "one\n");
	let program = json!({"path": path, "built_from": project.tree()});
	let (run, _) = project.begin(program.clone());
	assert_eq!(project.finish(&run)["program_replaced"], false);
	let (run, _) = project.begin(program);
	project.write("built/shop", "another\n");
	assert_eq!(project.finish(&run)["program_replaced"], true);
	let page = fs::read_to_string(run.join("report.html")).expect("a report");
	assert!(page.contains("replaced"), "{page}");
}

/// The trials stay, so that a mend can be tried against them.
#[test]
fn what_reviewers_left_is_counted() {
	let project = Project::new("");
	let (run, _) = project.begin(Value::Null);
	assert_eq!(project.finish(&run)["left"], Value::Null);

	let (run, _) = project.begin(Value::Null);
	fs::create_dir_all(run.join("trials/empty input")).expect("made");
	fs::write(run.join("trials/empty input/x"), [0; 1200]).expect("written");
	fs::write(run.join("note.txt"), [0; 300]).expect("written");
	// Each trial is a repository, and what git keeps there is no trial.
	git(&run.join("trials/empty input"), &["init", "-q"]);
	#[cfg(unix)]
	std::os::unix::fs::symlink(project.root(), run.join("trials/link"))
		.expect("linked");
	let left = project.finish(&run)["left"].clone();
	assert_eq!(left["words"], "2 files, 1.5 KB");
	assert_eq!(left["names"], json!(["note.txt", "trials"]));
	let page = fs::read_to_string(run.join("report.html")).expect("a report");
	assert!(page.contains("2 files, 1.5 KB"), "{page}");
	let find = json!({"action": "find", "run": run});
	let found = project.tool("run", find).expect("it is found");
	assert_eq!(found["left"]["words"], "2 files, 1.5 KB");
}
