//! What is reviewed, held to what the Python script picked from the same
//! folders.

mod common;

#[cfg(unix)]
use std::process::Command;
use std::{fs, path::Path, thread};

use adversarial_review::target::{Parts, Selection, divide, measure};
use common::{cases, git, put};
use serde_json::{Map, Value, json};

/// Makes a link; `false` where Windows does not let this person.
fn link(from: &Path, to: &Path) -> bool {
	#[cfg(unix)]
	let made = std::os::unix::fs::symlink(to, from);
	#[cfg(windows)]
	let made = if to.is_dir() {
		std::os::windows::fs::symlink_dir(to, from)
	} else {
		std::os::windows::fs::symlink_file(to, from)
	};
	made.is_ok()
}

/// Builds the folders of a case; `false` where this system cannot.
fn build(base: &Path, home: &Path, steps: &[Value]) -> bool {
	let none = Map::new();
	for step in steps {
		put(base, step["write"].as_object().unwrap_or(&none));
		put(home, step["home"].as_object().unwrap_or(&none));
		for name in step["remove"].as_array().into_iter().flatten() {
			let name = name.as_str().expect("a name");
			fs::remove_file(base.join(name)).expect("it can be removed");
		}
		for (from, to) in step["link"].as_object().unwrap_or(&none) {
			let to = base.join(to.as_str().expect("a path"));
			if !link(&base.join(from), &to) {
				return false;
			}
		}
		if let Some(git_step) = step["git"].as_array() {
			let words: Vec<&str> = git_step
				.iter()
				.map(|one| one.as_str().expect("text"))
				.collect();
			git(&base.join(words[0]), &words[1..]);
		}
		if let Some(module) = step["submodule"].as_str() {
			let head = git(&base.join(module), &["rev-parse", "HEAD"]);
			let entry = format!("160000,{},{module}", head.trim());
			git(base, &["update-index", "--add", "--cacheinfo", &entry]);
		}
	}
	true
}

/// The texts of a list.
fn texts(list: &Value) -> Vec<String> {
	let list = list.as_array().into_iter().flatten();
	list.map(|one| one.as_str().expect("a text").to_owned())
		.collect()
}

/// Answers what a case asks, in the form the cases have.
fn answer(base: &Path, home: &Path, asked: &Value) -> Result<Value, String> {
	let leave_outs = asked["leave_out"].as_array().into_iter().flatten();
	let text = |of: &Value| of.as_str().expect("a text").to_owned();
	let selection = Selection {
		cwd: base.join(text(&asked["cwd"])),
		paths: texts(&asked["paths"]),
		excludes: texts(&asked["exclude"]),
		keeps: texts(&asked["keep"]),
		leave_outs: leave_outs
			.map(|one| (text(&one["path"]), text(&one["reason"])))
			.collect(),
	};
	let target = measure(&selection, Some(home))?;
	if let Some(parts) = asked["parts"].as_array() {
		let parts: Parts = parts
			.iter()
			.map(|one| (text(&one["id"]), texts(&one["paths"])))
			.collect();
		let parts: Map<String, Value> = divide(&target, &parts)?
			.into_iter()
			.map(|(id, files)| (id, files.into()))
			.collect();
		return Ok(json!({"scope": target.scope(), "parts": parts}));
	}
	let mut told = target.told();
	let base = base.canonicalize().expect("it is there");
	let root = target.root.canonicalize().expect("it is there");
	let root = root.strip_prefix(&base).expect("the root is within");
	let root = root.to_string_lossy().replace('\\', "/");
	told["root"] = if root.is_empty() {
		".".into()
	} else {
		root.into()
	};
	let has_head = told["head"] != "";
	if has_head {
		let head = git(&target.root, &["rev-parse", "HEAD"]);
		assert_eq!(told["head"], head.trim());
		let suffix = told["run_suffix"].as_str().expect("a text");
		assert!(suffix.len() >= 4 && head.starts_with(suffix), "{suffix}");
		told.as_object_mut()
			.expect("an object")
			.shift_remove("run_suffix");
	}
	told["head"] = has_head.into();
	Ok(told)
}

/// Every pick, exclusion and refusal, with git and without.
#[test]
fn what_is_reviewed_is_what_python_picked() {
	let cases = cases("targets.json");
	// Each spends its time waiting for git, so four go at once.
	thread::scope(|scope| {
		for some in cases.chunks(cases.len().div_ceil(4)) {
			scope.spawn(|| some.iter().for_each(check));
		}
	});
}

/// Builds the folders of one case and asks all that it asks.
fn check(case: &Value) {
	let name = &case["case"];
	if case["unix"] == true && cfg!(windows) {
		return;
	}
	let held = tempfile::tempdir().expect("a folder can be made");
	let (base, home) = (held.path().join("base"), held.path().join("home"));
	for folder in [&base, &home] {
		fs::create_dir(folder).expect("a folder can be made");
	}
	if !build(&base, &home, case["make"].as_array().expect("steps")) {
		eprintln!("{name}: no link can be made here");
		return;
	}
	for one in case["answers"].as_array().expect("answers") {
		let ask = &one["ask"];
		match (answer(&base, &home, ask), one["refused"].as_str()) {
			(Ok(given), None) => {
				assert_eq!(given, one["gives"], "{name}: {ask}");
			}
			(Err(why), Some(refused)) => {
				// What it is about comes last, and each has its own words
				// before; settings are named by their file.
				let about = refused.rsplit(": ").next().unwrap_or_default();
				let about = about.trim_matches(['\'', ' ', '=']);
				let is_named = why.contains(about)
					|| why.contains("adversarial-review.local.toml")
					|| refused.contains("':(glob)x'")
						&& why.contains("':(glob)x'")
					|| refused.starts_with("at least one");
				assert!(is_named, "{name}: {ask}: {why} | {refused}");
			}
			(given, refused) => {
				panic!("{name}: {ask}: {given:?} for {refused:?}");
			}
		}
	}
}

/// Without git's word, all that it ignores would be reviewed.
#[cfg(unix)]
#[test]
fn a_git_that_cannot_be_started_is_told_of() {
	let held = tempfile::tempdir().expect("a folder can be made");
	let project = held.path().join("project");
	fs::create_dir(&project).expect("a folder can be made");
	fs::write(project.join("a.py"), "1\n").expect("it is written");
	fs::write(held.path().join("git"), "").expect("it is written");
	let given = json!({
		"action": "measure", "cwd": project, "code": {"paths": ["."]},
	});
	let ran = Command::new(env!("CARGO_BIN_EXE_adversarial-review"))
		.args(["tool", "target"])
		.env("PATH", held.path())
		.stdin({
			let path = held.path().join("given");
			fs::write(&path, given.to_string()).expect("it is written");
			fs::File::open(path).expect("it opens")
		})
		.output()
		.expect("the program starts");
	let why = String::from_utf8_lossy(&ran.stderr);
	assert!(!ran.status.success() && why.contains("git"), "{why}");
}

/// People and agents on Windows write a path in any of these ways.
#[cfg(windows)]
#[test]
fn a_path_on_windows_is_the_same_however_it_is_written() {
	let held = tempfile::tempdir().expect("a folder can be made");
	let base = held.path().join("Project");
	let files = json!({"Src/Deep/a.py": "1\n", "Src/b.py": "1\n"});
	put(&base, files.as_object().expect("files"));
	let whole = base.to_str().expect("a text").to_owned();
	let long = base.canonicalize().expect("it is there");
	for is_git in [false, true] {
		if is_git {
			git(&base, &["init", "-q", "--template="]);
			git(&base, &["add", "-A"]);
		}
		for cwd in [
			whole.clone(),
			whole.to_lowercase(),
			whole.replace('\\', "/"),
			long.to_str().expect("a text").to_owned(),
		] {
			for path in [r"src\DEEP", "Src/Deep/", r".\Src\Deep\a.py"] {
				let selection = Selection {
					cwd: cwd.clone().into(),
					paths: vec![".".to_owned()],
					excludes: vec![path.to_owned()],
					..Selection::default()
				};
				let told = measure(&selection, None).expect(path).told();
				assert_eq!(
					told["files"],
					json!([{"path": "Src/b.py", "lines": 1}]),
					"{cwd} {path}"
				);
				assert_eq!(told["is_git"], is_git);
				let root = told["root"].as_str().expect("a text");
				assert!(root.ends_with("/Project"), "{root}");
				assert!(!root.contains('\\') && !root.contains('?'), "{root}");
			}
		}
	}
}

/// A folder that git ignores and that is picked by itself is read whole, also
/// when one file in it was added by force.
#[test]
fn an_ignored_folder_is_read_whole_when_it_is_picked() {
	let held = tempfile::tempdir().expect("a folder can be made");
	let root = held.path();
	git(root, &["init", "-q"]);
	std::fs::create_dir(root.join("out")).expect("it is made");
	for (name, text) in
		[(".gitignore", "out\n"), ("out/a", "x\n"), ("out/b", "x\n")]
	{
		std::fs::write(root.join(name), text).expect("it is written");
	}
	git(root, &["add", "-f", "out/a"]);
	let selection = Selection {
		cwd: root.to_owned(),
		paths: vec!["out".to_owned()],
		..Selection::default()
	};
	let found = measure(&selection, None).expect("there is something");
	let paths: Vec<&str> = found.files.iter().map(|one| &*one.path).collect();
	assert_eq!(paths, ["out/a", "out/b"]);
}
