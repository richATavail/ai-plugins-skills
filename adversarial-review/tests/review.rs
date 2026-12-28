//! A review from its start to its end, through the program as the plugin runs
//! it.

mod common;

use std::{
	fs,
	path::{Path, PathBuf},
	process::Command,
	thread,
};

use common::{git, put};
use serde_json::{Value, json};
use tempfile::TempDir;

/// A project to review, and the home folder of a person with no settings.
struct Project {
	/// Holds both, until the test is over.
	held: TempDir,
}

impl Project {
	/// A repository whose branch `work` changed `src/a.py` since `main`.
	fn new() -> Self {
		let project = Self::plain();
		let root = project.root();
		git(&root, &["init", "-q", "-b", "main", "--template="]);
		git(&root, &["config", "user.name", "t"]);
		git(&root, &["config", "user.email", "t@example.invalid"]);
		// Or git on Windows warns of each file's line ends.
		git(&root, &["config", "core.autocrlf", "false"]);
		project.commit();
		git(&root, &["checkout", "-q", "-b", "work"]);
		project.write("src/a.py", "1\n2\n");
		project.commit();
		project
	}

	/// The same files, and no repository.
	fn plain() -> Self {
		let held = tempfile::tempdir().expect("a folder can be made");
		let project = Self { held };
		fs::create_dir(project.home()).expect("a folder can be made");
		project.write("src/a.py", "1\n");
		project.write("src/b.py", "1\n");
		project.write("lib/it's $x.py", "1\n");
		project
	}

	/// The project's root.
	fn root(&self) -> PathBuf {
		self.held.path().join("a project")
	}

	/// The person's own folder.
	fn home(&self) -> PathBuf {
		self.held.path().join("home")
	}

	/// Writes a file of the project.
	fn write(&self, name: &str, text: &str) {
		let files = json!({name: text});
		put(&self.root(), files.as_object().expect("files"));
	}

	/// Commits all there is.
	fn commit(&self) {
		git(&self.root(), &["add", "-A"]);
		git(&self.root(), &["commit", "-q", "-m", "x"]);
	}

	/// Has one of Claude's tools do something here.
	fn tool(&self, name: &str, mut given: Value) -> Result<Value, String> {
		if given.get("cwd").is_none() {
			given["cwd"] = json!(self.root());
		}
		common::job(&self.home(), ["tool", name], &given)
	}

	/// Begins a run on a change.
	fn start(&self, change: &Value) -> Result<Value, String> {
		let given = json!({
			"action": "start", "change": change, "choices": choices("base")
		});
		self.tool("run", given)
	}

	/// Begins a run on existing code with two reviewers.
	fn start_on_code(&self) -> PathBuf {
		let mut code = json!({
			"paths": ["src"],
			"parts": [
				{"id": "P1", "paths": ["src"]},
				{"id": "P2", "paths": ["src/b.py"]},
			],
		});
		let checked = self
			.tool("target", json!({"action": "divide", "code": code}))
			.expect("it divides");
		code["scope"] = checked["scope"].clone();
		let begun = self.tool(
			"run",
			json!({"action": "start", "code": code, "choices": choices("base")}),
		);
		run_of(&begun.expect("it begins"))
	}

	/// The names of the runs there are.
	fn runs(&self) -> Vec<String> {
		let out = self.root().join(".adversarial-review");
		let entries = fs::read_dir(out).into_iter().flatten().flatten();
		let folders = entries.filter(|entry| entry.path().is_dir());
		folders
			.map(|entry| entry.file_name().to_string_lossy().into_owned())
			.collect()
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
		"file": "src/a.py", "line": 2, "summary": format!("{id} it's \"so\" é"),
		"failure_scenario": "f\ng", "verdict": "confirmed", "status": "open",
	})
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

/// The branch's change, all of it.
fn branch() -> Value {
	json!({"scope": "branch", "base": "main"})
}

/// The files are those that the plugin's pane and the report look for.
#[test]
fn a_run_begins_with_all_that_it_needs() {
	let project = Project::new();
	project.write("new.py", "1\n");
	let begun = project.start(&branch()).expect("it begins");
	let run = run_of(&begun);
	let id = run.file_name().expect("a name").to_string_lossy();
	let base = git(&project.root(), &["rev-parse", "main"]);
	let short = git(&project.root(), &["rev-parse", "--short", "HEAD"]);
	assert!(id.ends_with(&format!("Z-{}", short.trim())), "{id}");
	assert_eq!(
		facts(&run),
		json!({
			"run_id": id, "variant": "generic", "review": "blind",
			"mode": "base", "scope": "the change", "base_commit": base.trim(),
			"reviewer_model": "fable",
			"reviewer_effort": "high", "started_by": "person", "agents": 1,
			"goal_source": "none", "goal": "",
			"state": "running",
		})
	);
	for name in ["findings.jsonl", "checks.jsonl"] {
		assert_eq!(fs::read(run.join(name)).expect("it is there"), b"");
	}
	let current = run.with_file_name("current");
	let current = fs::read_to_string(current).expect("it is there");
	assert_eq!(current, format!("{id}\n"));
	assert_eq!(begun["untracked"], json!(["new.py"]));
	let stat = begun["stat"].as_str().expect("a text");
	assert!(
		stat.contains("src/a.py") && !stat.contains("b.py"),
		"{stat}"
	);
}

/// Both within one second, too.
#[test]
fn two_runs_never_share_a_folder() {
	let project = Project::new();
	let first = run_of(&project.start(&branch()).expect("it begins"));
	let second = run_of(&project.start(&branch()).expect("it begins"));
	assert_ne!(first, second);
	assert_eq!(project.runs().len(), 2);
}

/// Git is told once, wherever the work is done.
#[test]
fn runs_are_kept_from_git() {
	let project = Project::new();
	let root = project.root();
	let info = root.join(".git/info");
	fs::create_dir_all(&info).expect("a folder can be made");
	fs::write(info.join("exclude"), "*.log").expect("it is written");
	project.write(".claude/adversarial-review.local.toml", "");
	let tree = project.held.path().join("tree");
	let tree = tree.to_str().expect("a text");
	git(&root, &["worktree", "add", "-q", "--detach", tree, "work"]);
	for cwd in [&*root, &*root, Path::new(tree)] {
		let given = json!({
			"action": "start", "cwd": cwd, "change": branch(),
			"choices": choices("base"),
		});
		project.tool("run", given).expect("it begins");
		assert_eq!(git(cwd, &["status", "--short"]), "");
	}
	let excluded = fs::read_to_string(info.join("exclude")).expect("it reads");
	assert_eq!(
		excluded,
		"*.log\n.adversarial-review/\n.claude/adversarial-review.local.toml\n"
	);
}

/// They are the person's, and one could keep a secret out of git.
#[cfg(unix)]
#[test]
fn lines_to_git_that_cannot_be_read_are_left_alone() {
	use std::os::unix::fs::PermissionsExt;
	let project = Project::new();
	let info = project.root().join(".git/info");
	fs::create_dir_all(&info).expect("a folder can be made");
	let path = info.join("exclude");
	fs::write(&path, "secret.env\n").expect("it is written");
	let allow = |mode| {
		let mode = fs::Permissions::from_mode(mode);
		fs::set_permissions(&path, mode).expect("it can be set");
	};
	allow(0o200);
	let begun = project.start(&branch());
	allow(0o600);
	let text = fs::read_to_string(&path).expect("it is there");
	assert!(text.starts_with("secret.env\n"), "{text}");
	assert!(begun.is_err());
}

/// Neither a run nor a line to git is left behind.
#[test]
fn with_nothing_to_review_nothing_is_made() {
	let project = Project::new();
	let none = json!({"scope": "uncommitted"});
	// The person's own settings for reviews are no part of a change.
	project.write(".claude/adversarial-review.local.toml", "");
	let begun = project.start(&none).expect("it answers");
	assert_eq!(begun["run"], Value::Null);
	assert!(!project.root().join(".adversarial-review").exists());
	for (change, why) in [
		(json!({"scope": "branch", "base": "gone"}), "no commit gone"),
		(
			json!({"scope": "branch", "base": "--all"}),
			"no commit --all",
		),
		(json!({"scope": "uncommitted", "unit": "../x"}), "outside"),
		(json!({"scope": "all"}), "all"),
	] {
		let refused = project.start(&change).expect_err("it is refused");
		assert!(refused.contains(why), "{refused}");
	}
	project.write("src/a.py", "3\n");
	let mut choices = choices("base");
	choices["goal"] = json!("a goal");
	let given = json!({
		"action": "start", "change": none, "choices": choices,
	});
	let refused = project.tool("run", given).expect_err("it is refused");
	assert!(refused.contains("source"), "{refused}");
	assert_eq!(project.runs(), Vec::<String>::new());
	let plain = Project::plain();
	let refused = plain.start(&branch()).expect_err("it is refused");
	assert!(refused.contains("no git repository"), "{refused}");
}

/// What a shell makes of the command, which it must not work anything out in.
#[test]
fn the_diff_command_is_read_alike_by_every_shell() {
	let project = Project::new();
	project.write("lib/it's $x.py", "changed\n");
	project.write("lib/other.py", "changed\n");
	project.write("lib/gen/deep.py", "changed\n");
	project.write("src/a.py", "3\n");
	git(&project.root(), &["add", "-A"]);
	let settings = r#"[ignore]
paths = ["it's/", "lib/gen/", "*other.py", ":(icase)SRC"]
"#;
	project.write(".claude/adversarial-review.toml", settings);
	let mut shells = vec!["sh"];
	for shell in ["pwsh", "powershell"] {
		let there = Command::new(shell).args(["-Command", "1"]).output();
		if there.is_ok_and(|ran| ran.status.success()) {
			shells.push(shell);
		}
	}
	for (change, expected) in [
		(json!({"scope": "uncommitted"}), vec!["lib/it's $x.py"]),
		(
			json!({"scope": "uncommitted", "unit": "lib/it's $x.py"}),
			vec!["lib/it's $x.py"],
		),
		(
			json!({"scope": "branch", "base": "main", "unit": "./lib/"}),
			vec!["lib/it's $x.py"],
		),
	] {
		let begun = project.start(&change).expect("it begins");
		let command = begun["diff_command"].as_str().expect("a text");
		assert!(
			!command.contains("$(") && !command.contains(['`', '"']),
			"{command}"
		);
		for shell in &shells {
			let flag = if *shell == "sh" { "-c" } else { "-Command" };
			let ran = Command::new(shell)
				.args([flag, command])
				.current_dir(project.root())
				.output();
			let ran = match ran {
				Ok(ran) => ran,
				// Windows without Git's own shell.
				Err(_) if cfg!(windows) => continue,
				Err(error) => panic!("{shell}: {error}"),
			};
			let diff = String::from_utf8_lossy(&ran.stdout).into_owned();
			let shown: Vec<&str> = diff
				.lines()
				.filter_map(|line| line.strip_prefix("+++ b/"))
				.map(str::trim_end)
				.collect();
			assert_eq!(shown, expected, "{shell}: {command}");
		}
	}
}

/// A reviewer's shell may be anywhere in the project.
#[test]
fn the_diff_command_shows_the_whole_change_from_any_folder() {
	let project = Project::new();
	for name in ["src/a.py", "lib/gen/x.py", "lib/other.py"] {
		project.write(name, "3\n");
	}
	git(&project.root(), &["add", "-A"]);
	let settings = "[ignore]\npaths = ['lib/gen/']\n";
	project.write(".claude/adversarial-review.toml", settings);
	let begun = project.start(&json!({"scope": "uncommitted"}));
	let begun = begun.expect("it begins");
	let command = begun["diff_command"].as_str().expect("a text");
	let shell = if cfg!(windows) { "powershell" } else { "sh" };
	let flag = if cfg!(windows) { "-Command" } else { "-c" };
	for folder in ["", "src"] {
		let ran = Command::new(shell)
			.args([flag, command])
			.current_dir(project.root().join(folder))
			.output()
			.expect("the shell starts");
		let diff = String::from_utf8_lossy(&ran.stdout).into_owned();
		let is_shown = |name: &str| diff.contains(&format!("+++ b/{name}"));
		assert!(is_shown("src/a.py") && is_shown("lib/other.py"), "{diff}");
		assert!(!is_shown("lib/gen/x.py"), "{diff}");
	}
}

/// Whatever is in its name, a unit is just that file or folder, and what is
/// ignored is left out.
#[test]
fn an_odd_name_is_still_found() {
	let project = Project::new();
	let names = [
		"app/[slug]/it's.tsx",
		"docs/it’s.md",
		"docs/plain [x].md",
		"..x/a.py",
		"it's/deep/a.py",
	];
	for name in names {
		project.write(name, "1\n");
	}
	project.write("app/s/it's.tsx", "1\n");
	project.write("docs/plain x.md", "1\n");
	git(&project.root(), &["add", "-A"]);
	for (unit, file) in names
		.map(|name| (name, name))
		.into_iter()
		.chain([("it's", "it's/deep/a.py"), ("..x", "..x/a.py")])
	{
		let change = json!({"scope": "uncommitted", "unit": unit});
		let begun = project.start(&change).expect(unit);
		let stat = begun["stat"].as_str().expect(unit);
		assert!(stat.contains("1 file changed"), "{unit} {file}: {stat}");
	}
	let settings = "[ignore]\npaths = [\"docs/it’s.md\", \"..x/\", \
	                \":(literal)app/[slug]/it's.tsx\", \"\"]\n";
	project.write(".claude/adversarial-review.toml", settings);
	let change = json!({"scope": "uncommitted"});
	let begun = project.start(&change).expect("it begins");
	let stat = begun["stat"].as_str().expect("a text");
	assert!(stat.contains("4 files changed"), "{stat}");
	project.write(
		".claude/adversarial-review.toml",
		"[ignore]\npaths = ['/']\n",
	);
	let refused = project.start(&change).expect_err("it is refused");
	assert!(refused.contains("'/'"), "{refused}");
}

/// All its lists are there before anything speaks of them.
#[test]
fn a_run_on_existing_code_has_its_lists() {
	for project in [Project::new(), Project::plain()] {
		let run = project.start_on_code();
		let read = |name: &str| {
			fs::read_to_string(run.join(name)).expect("it is there")
		};
		assert_eq!(read("scope.txt"), "src/a.py\nsrc/b.py\n");
		assert_eq!(read("parts/P1.txt"), "src/a.py\n");
		assert_eq!(read("parts/P2.txt"), "src/b.py\n");
		for name in ["coverage.jsonl", "left_out.jsonl", "git_ignored.jsonl"] {
			assert_eq!(read(name), "", "{name}");
		}
		let facts = facts(&run);
		assert_eq!(facts["target"], "path");
		assert_eq!(facts["paths"], json!(["src"]));
		assert_eq!(
			facts["reviewers"],
			json!([
				{"id": "P1", "files": "parts/P1.txt"},
				{"id": "P2", "files": "parts/P2.txt"},
			])
		);
	}
}

/// What is reviewed is what the person confirmed.
#[test]
fn a_file_that_came_since_stops_the_start() {
	let project = Project::plain();
	let part = json!([{"id": "P1", "paths": ["src"]}]);
	let mut code = json!({"paths": ["src"], "parts": part});
	let given = json!({"action": "divide", "code": code});
	let checked = project.tool("target", given).expect("it divides");
	assert_eq!(
		checked["parts"],
		json!([{"id": "P1", "files": 2, "lines": 2}])
	);
	project.write("src/c.py", "1\n");
	code["scope"] = checked["scope"].clone();
	let mut given = json!({
		"action": "start", "code": code, "choices": choices("base")
	});
	let refused = project.tool("run", given.clone()).expect_err("refused");
	assert!(refused.contains("changed since"), "{refused}");
	fs::remove_file(project.root().join("src/c.py")).expect("it goes");
	given["choices"] = choices("deep");
	let refused = project.tool("run", given.clone()).expect_err("refused");
	assert!(refused.contains("dimensions"), "{refused}");
	assert_eq!(project.runs(), Vec::<String>::new());
	given["code"]["dimensions"] = json!(["test-gaps", "public-interface"]);
	let run = run_of(&project.tool("run", given).expect("it begins"));
	let reviewers = &facts(&run)["reviewers"];
	assert_eq!(
		reviewers[1],
		json!({"id": "P1-D2", "files": "parts/P1.txt"})
	);
}

/// Reviewers work at once, and each line of theirs is one that they found.
#[test]
fn notes_written_at_once_are_all_there_and_whole() {
	let project = Project::new();
	let run = run_of(&project.start(&branch()).expect("it begins"));
	thread::scope(|scope| {
		for reviewer in 0..20 {
			let (project, run) = (&project, &run);
			scope.spawn(move || {
				for n in 0..10 {
					let id = format!("P{reviewer}-F{n}");
					let covered = "é".repeat(3000);
					let check = json!({"name": id, "covered": covered});
					let given = json!({"run": run, "check": check});
					project.tool("note", given).expect("it is recorded");
					let finding = finding(&id, "low");
					let given = json!({"run": run, "finding": finding});
					project.tool("note", given).expect("it is recorded");
				}
			});
		}
	});
	for (name, key) in [("findings.jsonl", "id"), ("checks.jsonl", "name")] {
		let text = fs::read_to_string(run.join(name)).expect("it is there");
		let mut ids: Vec<String> = text
			.lines()
			.map(|line| {
				let line: Value = serde_json::from_str(line).expect("whole");
				line[key].as_str().expect("a text").to_owned()
			})
			.collect();
		ids.sort();
		ids.dedup();
		assert_eq!(ids.len(), 200, "{name}");
	}
}

/// It is told while its reviewer can still mend it.
#[test]
fn a_note_that_is_wrong_is_refused_with_what_is_wrong() {
	let project = Project::plain();
	let run = project.start_on_code();
	let note = |mut given: Value| {
		given["run"] = json!(run);
		project.tool("note", given)
	};
	let with = |key: &str, value: Value| {
		let mut finding = finding("P1-F1", "high");
		finding[key] = value;
		json!({"finding": finding})
	};
	let mut missing = finding("P1-F1", "high");
	missing
		.as_object_mut()
		.expect("an object")
		.remove("summary");
	let read = |who: &str, files: Value| json!({"read": {"reviewer": who, "files": files}});
	for (given, why) in [
		(with("severity", json!("grave")), "severity"),
		(with("summary", json!(" ")), "summary"),
		(json!({"finding": missing}), "summary"),
		(with("line", json!("7")), "line"),
		(with("line", json!(-1)), "line"),
		(with("status", json!("fixed")), "open"),
		(with("evidense", json!("x")), "evidense"),
		(with("also_at", json!("a.py:3")), "also_at"),
		(json!({"check": {"name": "x"}}), "covered"),
		(read("P9", json!(["src/a.py"])), "P9"),
		(read("P1", json!(["src/a.py", "src/b.py"])), "src/b.py"),
		(read("P1", json!([])), "no file"),
		(json!({}), "one of"),
		(
			json!({"finding": finding("P1-F1", "low"), "check": {}}),
			"one of",
		),
	] {
		let refused = note(given).expect_err("it is refused");
		assert!(refused.contains(why), "{why}: {refused}");
	}
	for name in ["findings.jsonl", "checks.jsonl", "coverage.jsonl"] {
		assert_eq!(fs::read(run.join(name)).expect("it is there"), b"");
	}
	note(json!({"finding": finding("P1-F1", "high")})).expect("it is recorded");
	let refused = note(json!({"finding": finding("P1-F1", "low")}));
	assert!(refused.expect_err("it is refused").contains("taken"));
	note(read("P1", json!(["src/a.py"]))).expect("it is recorded");
	// What another program was cut off writing does not spoil what follows.
	for cut in [&b"{\"id\": \"P1-F2\", \"se"[..], b"{\"id\": \"\xe2"] {
		let path = run.join("findings.jsonl");
		let mut bytes = fs::read(&path).expect("it is there");
		bytes.extend(cut);
		fs::write(&path, bytes).expect("it is written");
		let id = format!("P1-F{}", cut.len());
		note(json!({"finding": finding(&id, "low")})).expect("recorded");
		let text = fs::read_to_string(&path).expect("it is text");
		let is_whole = |line: &str| serde_json::from_str::<Value>(line).is_ok();
		assert!(text.lines().all(is_whole), "{text}");
	}
}

/// Nothing is written anywhere but in a run that goes on.
#[test]
fn only_a_run_that_goes_on_takes_notes() {
	let project = Project::new();
	let run = run_of(&project.start(&branch()).expect("it begins"));
	let check = json!({"name": "a", "covered": "b"});
	let note = |run: &Path| {
		let given = json!({"run": run, "check": check});
		project.tool("note", given)
	};
	note(&run).expect("it is recorded");
	let finish = json!({"action": "finish", "run": run});
	project.tool("run", finish.clone()).expect("it ends");
	assert!(note(&run).expect_err("refused").contains("over"));
	assert!(
		note(&project.root())
			.expect_err("refused")
			.contains("no run")
	);
	let again = project.tool("run", finish).expect_err("refused");
	assert!(again.contains("already"), "{again}");
}

/// What the person is told is what the report has.
#[test]
fn a_run_ends_with_its_report_and_counts() {
	let project = Project::plain();
	let run = project.start_on_code();
	let note = |mut given: Value| {
		given["run"] = json!(run);
		project.tool("note", given).expect("it is recorded");
	};
	for (id, severity) in [
		("P1-F10", "high"),
		("P1-F2", "high"),
		("P1-F3", "low"),
		("P1-F4", "high"),
	] {
		note(json!({"finding": finding(id, severity)}));
	}
	note(json!({"read": {"reviewer": "P1", "files": ["src/a.py"]}}));
	note(json!({"read": {"reviewer": "P2", "files": ["src/b.py"]}}));
	let refuted = json!([{
		"id": "P1-F4", "refuted": true, "verdict": "plausible", "reason": "no"
	}]);
	let given = json!({"action": "verdicts", "run": run, "verdicts": refuted});
	project.tool("run", given).expect("they are recorded");
	let given = json!({"action": "finish", "run": run, "failed": ["P9"]});
	assert!(
		project
			.tool("run", given)
			.expect_err("refused")
			.contains("P9")
	);
	assert_eq!(facts(&run)["state"], "running");
	let given = json!({"action": "finish", "run": run, "failed": ["P2"]});
	let ended = project.tool("run", given).expect("it ends");
	assert_eq!(ended["state"], "complete");
	assert_eq!(ended["counts"], json!({"high": 2, "medium": 0, "low": 1}));
	assert_eq!(
		ended["coverage"],
		json!({"files_read_in_full": 1, "files": 2})
	);
	assert_eq!(
		ended["high"],
		json!([
			{"id": "P1-F2", "summary": "P1-F2 it's \"so\" é"},
			{"id": "P1-F10", "summary": "P1-F10 it's \"so\" é"},
		])
	);
	let address = ended["report"].as_str().expect("a text");
	assert!(address.starts_with("file:///"), "{address}");
	assert!(address.contains("/a%20project/"), "{address}");
	let page = fs::read_to_string(run.join("report.html")).expect("a report");
	assert!(page.contains("1 of 2 files read in full"));
	assert!(page.contains("P2 did not finish"));
	assert!(page.contains("State: complete"));
	assert_eq!(facts(&run)["reviewers"][1]["failed"], true);
}

/// With no findings and no checks nobody looked, which must not read as good.
#[test]
fn a_review_that_shows_no_work_has_failed() {
	let project = Project::plain();
	for given in [
		json!({}),
		json!({"failed": ["P1", "P2"]}),
		json!({"is_failed": true}),
	] {
		let run = project.start_on_code();
		if given != json!({}) {
			let finding = finding("P1-F1", "high");
			let note = json!({"run": run, "finding": finding});
			project.tool("note", note).expect("it is recorded");
		}
		let mut given = given;
		given["action"] = json!("finish");
		given["run"] = json!(run);
		let ended = project.tool("run", given).expect("it ends");
		assert_eq!(ended["state"], "failed");
		assert_eq!(ended["report"], Value::Null);
		assert_eq!(facts(&run)["state"], "failed");
	}
}

/// It is not lost: the person mends it or gives the run up.
#[test]
fn a_damaged_file_keeps_a_run_from_its_end() {
	let project = Project::new();
	let run = run_of(&project.start(&branch()).expect("it begins"));
	let bad = "{\"id\": \n{}\n";
	fs::write(run.join("findings.jsonl"), bad).expect("it is written");
	let given = json!({"action": "finish", "run": run});
	let refused = project.tool("run", given).expect_err("it is refused");
	assert!(refused.contains("findings.jsonl line 1"), "{refused}");
	assert_eq!(facts(&run)["state"], "running");
}

/// When the report is open elsewhere, the counts are not lost with it.
#[test]
fn an_end_that_failed_can_be_tried_again() {
	let project = Project::new();
	let run = run_of(&project.start(&branch()).expect("it begins"));
	let given = json!({"run": run, "finding": finding("F1", "high")});
	project.tool("note", given).expect("it is recorded");
	let page = run.join("report.html");
	fs::create_dir(&page).expect("a folder in its place");
	fs::write(page.join("x"), "").expect("it is written");
	let given = json!({"action": "finish", "run": run});
	project
		.tool("run", given.clone())
		.expect_err("it has no place");
	assert_eq!(facts(&run)["state"], "running");
	fs::remove_dir_all(&page).expect("it goes");
	let ended = project.tool("run", given).expect("it ends");
	assert_eq!(ended["counts"]["high"], 1);
}

/// Windows lets no file be replaced while a program such as a virus scanner has
/// it open.
#[cfg(windows)]
#[test]
fn a_report_that_is_open_for_a_moment_is_waited_for() {
	use std::os::windows::fs::OpenOptionsExt;
	let project = Project::new();
	let run = run_of(&project.start(&branch()).expect("it begins"));
	let given = json!({"run": run, "finding": finding("F1", "high")});
	project.tool("note", given).expect("it is recorded");
	let page = run.join("report.html");
	fs::write(&page, "old").expect("it is written");
	// To be read by others meanwhile, and nothing else.
	let held = fs::OpenOptions::new().read(true).share_mode(1).open(&page);
	let held = held.expect("it opens");
	thread::scope(|scope| {
		scope.spawn(move || {
			thread::sleep(std::time::Duration::from_millis(400));
			drop(held);
		});
		let given = json!({"action": "finish", "run": run});
		let ended = project.tool("run", given).expect("it ends");
		assert_eq!(ended["state"], "complete");
	});
}

/// Agents record several things at a time, and none undoes another.
#[test]
fn findings_settled_at_once_are_all_settled() {
	let project = Project::new();
	let run = run_of(&project.start(&branch()).expect("it begins"));
	let ids: Vec<String> = (1..=16).map(|n| format!("F{n}")).collect();
	for id in &ids {
		let given = json!({"run": run, "finding": finding(id, "low")});
		project.tool("note", given).expect("it is recorded");
	}
	let given = json!({"action": "finish", "run": run});
	project.tool("run", given).expect("it ends");
	thread::scope(|scope| {
		for id in &ids {
			let (project, run) = (&project, &run);
			scope.spawn(move || {
				let given = json!({
					"action": "set", "run": run, "findings": [id],
					"status": "fixed", "resolution": "done",
				});
				project.tool("run", given).expect("it is recorded");
			});
		}
	});
	let id = run.file_name().expect("a name").to_string_lossy();
	let given = json!({"action": "find", "run": id});
	let found = project.tool("run", given).expect("it is found");
	assert_eq!(found["findings"]["fixed"], 16);
	assert_eq!(found["status"], "resolved");
}

/// From the last word on a finding to a folder that is gone.
#[test]
fn a_run_is_closed_and_then_deleted() {
	let project = Project::new();
	let goal = format!("Pay back {}\n\nand tell them", "in whole ".repeat(40));
	let mut choices = choices("base");
	choices["goal"] = goal.trim().into();
	choices["goal_source"] = "argument".into();
	let given =
		json!({"action": "start", "change": branch(), "choices": choices});
	let run = run_of(&project.tool("run", given).expect("it begins"));
	let note = json!({"run": run, "check": {"name": "a", "covered": "b"}});
	project.tool("note", note).expect("it is recorded");
	let ask = |action: &str, more: Value| {
		let mut given = json!({"action": action, "run": run});
		for (key, value) in more.as_object().expect("an object") {
			given[key] = value.clone();
		}
		project.tool("run", given)
	};
	ask("finish", json!({})).expect("it ends");
	let delete = || project.tool("delete", json!({"run": run}));
	assert!(delete().expect_err("refused").contains("closed"));
	ask("close", json!({"by": "agent", "note": "abc"})).expect("it closes");
	let opened = ask("reopen", json!({})).expect("it opens");
	let closed = ask("close", json!({"by": "person"})).expect("it closes");
	assert_eq!(closed["status"], "closed");
	// Who changes a run knows what it is about: it is told again only to one
	// who looks a run up, and whole only where it is one.
	for changed in [&opened, &closed] {
		assert_eq!(changed.get("asked"), None);
		assert_eq!(changed.get("age_days"), None);
	}
	let found = ask("find", json!({})).expect("it is found");
	assert_eq!(found["asked"], goal.trim());
	assert_eq!(found["age_days"], 0);
	let list = |status: &str| {
		let given = json!({"action": "list", "status": status});
		project.tool("run", given)
	};
	let listed = list("closed").expect("it lists");
	assert_eq!(listed["runs"].as_array().map(Vec::len), Some(1));
	let asked = listed["runs"][0]["asked"].as_str().expect("a text");
	assert!(asked.starts_with("Pay back in whole in"), "{asked}");
	assert!(asked.ends_with('…') && !asked.contains('\n'), "{asked}");
	assert_eq!(asked.chars().count(), 120);
	assert_eq!(list("pending").expect("it lists")["runs"], json!([]));
	assert!(list("open").is_err());
	delete().expect("it is deleted");
	assert!(!run.exists() && !run.with_file_name("current").exists());
}

/// The pane shows it, so the pane can delete it.
#[test]
fn a_run_from_before_the_repository_is_deleted_by_its_folder() {
	let project = Project::plain();
	let run = project.start_on_code();
	let id = run.file_name().expect("a name").to_string_lossy();
	for given in [
		json!({"action": "finish", "run": run, "is_failed": true}),
		json!({"action": "close", "run": run, "by": "person"}),
	] {
		project.tool("run", given).expect("it is done");
	}
	git(project.held.path(), &["init", "-q", "--template="]);
	let delete = |run: Value| project.tool("delete", json!({"run": run}));
	assert!(delete(json!(id)).expect_err("refused").contains("no run"));
	// A folder that only lies beside a run is still none.
	let within = run.join("parts");
	fs::write(within.join("run.json"), "{\"closed\": {}}").expect("written");
	assert!(delete(json!(within)).is_err());
	delete(json!(run)).expect("it is deleted");
	assert!(!run.exists());
}

/// An agent reads this and tries again.
#[test]
fn what_is_not_understood_is_said() {
	let project = Project::plain();
	for (tool, given, why) in [
		("run", json!({"action": "stop"}), "stop"),
		("run", json!({"action": "close", "run": "x"}), "by"),
		(
			"target",
			json!({"action": "measure", "code": {"path": 1}}),
			"path",
		),
		("sing", json!({}), "sing"),
	] {
		let refused = project.tool(tool, given).expect_err("it is refused");
		assert!(refused.contains(why), "{refused}");
	}
}
