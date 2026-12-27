//! Where a repository's reviews are kept: with each worktree, or all of them
//! in the main checkout.

mod common;

use std::{
	fs,
	path::{Path, PathBuf},
};

use common::{git, real};
use serde_json::{Value, json};
use tempfile::TempDir;

/// The folder of the runs.
const RUNS: &str = ".adversarial-review";

/// A repository with a worktree beside it, and a home folder.
struct Project {
	/// Holds them, until the test is over.
	held: TempDir,
}

impl Project {
	/// The main checkout on `main` and a worktree `w` on `feature`, with a
	/// change in each. `place` is what the person set, if anything.
	fn new(place: Option<&str>) -> Self {
		let held = tempfile::tempdir().expect("a folder can be made");
		let project = Self { held };
		let set = place.map_or(String::new(), |place| {
			format!("[runs]\nplace = \"{place}\"\n")
		});
		project.set(&format!("[agents]\nmay_start = true\n{set}"));
		project.write("main/src/a.py", "1\n");
		let main = project.at("main");
		git(&main, &["init", "-q", "-b", "main", "--template="]);
		git(&main, &["config", "user.name", "t"]);
		git(&main, &["config", "user.email", "t@example.invalid"]);
		git(&main, &["config", "core.autocrlf", "false"]);
		git(&main, &["add", "-A"]);
		git(&main, &["commit", "-q", "-m", "x"]);
		git(&main, &["worktree", "add", "-q", "-b", "feature", "../w"]);
		project.write("main/src/a.py", "main\n");
		project.write("w/src/a.py", "worktree\n");
		project
	}

	/// Writes the person's settings.
	fn set(&self, settings: &str) {
		self.write("home/.claude/adversarial-review.toml", settings);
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

	/// Has one of Claude's tools do something for a session in a folder.
	fn tool(
		&self,
		cwd: &str,
		name: &str,
		mut given: Value,
	) -> Result<Value, String> {
		given["cwd"] = json!(self.at(cwd));
		common::job(&self.at("home"), ["tool", name], &given)
	}

	/// The same of `review_run`, which is not refused.
	fn run(&self, cwd: &str, given: Value) -> Value {
		self.tool(cwd, "run", given).expect("it is done")
	}

	/// Starts a review of what is not committed in a folder.
	fn start(&self, cwd: &str) -> Value {
		let change = json!({"scope": "uncommitted"});
		self.ask(cwd, change).expect("it begins")
	}

	/// The same of any change.
	fn ask(&self, cwd: &str, change: Value) -> Result<Value, String> {
		self.tool(cwd, "start", json!({"change": change, "described": "it"}))
	}

	/// Has a run's reviewer look and be done, for a session in a folder.
	fn finish(&self, cwd: &str, run: &Path) -> Value {
		let check = json!({"name": "x", "covered": "all"});
		let noted = json!({"run": run, "check": check});
		self.tool(cwd, "note", noted).expect("it is noted");
		self.run(cwd, json!({"action": "finish", "run": run}))
	}

	/// Where the plugin is told that the runs are.
	fn places(&self, cwd: &str) -> Value {
		let given = json!({"cwd": self.at(cwd)});
		common::job(&self.at("home"), ["plugin", "where"], &given)
			.expect("it is told")
	}

	/// How many runs a folder has.
	fn count(&self, name: &str) -> usize {
		let entries = fs::read_dir(self.at(name).join(RUNS));
		let entries = entries.into_iter().flatten().flatten();
		entries.filter(|entry| entry.path().is_dir()).count()
	}
}

/// The run that a start gave.
fn run_of(begun: &Value) -> PathBuf {
	begun["run"].as_str().expect("there is a run").into()
}

/// A run's name.
fn id(run: &Path) -> String {
	run.file_name()
		.expect("a name")
		.to_string_lossy()
		.into_owned()
}

/// A run's `run.json`.
fn facts(run: &Path) -> Value {
	let text = fs::read_to_string(run.join("run.json")).expect("it is there");
	serde_json::from_str(&text).expect("it is JSON")
}

/// Nothing is another way for whoever set nothing, or the shipped word.
#[test]
fn each_worktree_keeps_its_own_unless_it_is_set() {
	for place in [None, Some("worktree")] {
		let project = Project::new(place);
		let run = run_of(&project.start("w"));
		assert!(run.starts_with(real(&project.at("w")).join(RUNS)));
		let facts = facts(&run);
		assert!(facts.get("worktree").is_none(), "{facts}");
		assert!(facts.get("branch").is_none(), "{facts}");
		assert_eq!(project.count("main"), 0);
		let listed = project.run("main", json!({"action": "list"}));
		assert_eq!(listed["runs"], json!([]));
		let places = project.places("w");
		assert_eq!(places["folders"], json!([]), "{places}");
		let told = project.run("w", json!({"action": "find", "run": id(&run)}));
		assert!(told.get("root").is_none(), "{told}");
	}
}

/// A review is kept beside the others, and goes on about its own files.
#[test]
fn all_are_kept_in_the_main_checkout() {
	let project = Project::new(Some("main"));
	let begun = project.start("w");
	let run = run_of(&begun);
	let (main, w) = (real(&project.at("main")), real(&project.at("w")));
	assert!(run.starts_with(main.join(RUNS)), "{}", run.display());
	assert_eq!(project.count("w"), 0);
	let kept = facts(&run);
	assert_eq!(Path::new(kept["worktree"].as_str().expect("a text")), w);
	assert_eq!(kept["branch"], "feature");
	let brief = fs::read_to_string(run.join("brief.md")).expect("a brief");
	assert!(brief.contains(begun["root"].as_str().expect("a text")));
	assert_eq!(Path::new(begun["root"].as_str().expect("a text")), w);
	// Git passes over it there, as anywhere.
	assert!(!git(&main, &["status", "--short"]).contains(RUNS));

	let own = facts(&run_of(&project.start("main")));
	assert!(own.get("worktree").is_none(), "{own}");
	assert_eq!(own["branch"], "main");
	assert_eq!(project.count("main"), 2);
}

/// Whoever acts on it may be in any worktree, or name it by its ID alone.
#[test]
fn a_run_is_dealt_with_from_any_worktree() {
	let project = Project::new(None);
	let old = run_of(&project.start("w"));
	project.set("[agents]\nmay_start = true\n[runs]\nplace = \"main\"\n");
	let new = run_of(&project.start("w"));
	for cwd in ["main", "w"] {
		let listed = project.run(cwd, json!({"action": "list"}));
		let runs = listed["runs"].as_array().expect("a list");
		let ids: Vec<&str> =
			runs.iter().filter_map(|run| run["id"].as_str()).collect();
		let mut all = [id(&old), id(&new)];
		all.sort();
		assert_eq!(ids, all, "{cwd}");
		assert_eq!(runs[0]["branch"].as_str().is_some(), id(&new) == all[0]);
	}
	for (cwd, run) in [("main", &old), ("w", &new)] {
		project.finish(cwd, run);
		let told = project.run(cwd, json!({"action": "find", "run": id(run)}));
		let root = told["root"].as_str().expect("a text");
		assert_eq!(Path::new(root), real(&project.at("w")), "{told}");
		assert_eq!(told["is_worktree_gone"], false);
		let close = json!({"action": "close", "run": id(run), "by": "agent"});
		assert_eq!(project.run(cwd, close)["status"], "closed");
		project
			.tool(cwd, "delete", json!({"run": id(run)}))
			.expect("it is deleted");
		assert!(!run.exists());
	}
}

/// A review outlives what it is of.
#[test]
fn a_review_outlives_its_worktree() {
	let project = Project::new(Some("main"));
	git(&project.at("w"), &["add", "-A"]);
	let begun = project.ask("w", json!({"scope": "staged"}));
	let run = run_of(&begun.expect("it begins"));
	let main = project.at("main");
	git(&main, &["worktree", "remove", "--force", "../w"]);
	let ended = project.finish("main", &run);
	assert_eq!(ended["state"], "complete");
	let words = ended["moved_on"]["words"].as_str().expect("it is told");
	assert!(
		words.contains("not known") && words.contains("gone"),
		"{words}"
	);
	let find = json!({"action": "find", "run": id(&run)});
	let told = project.run("main", find);
	assert_eq!(told["is_worktree_gone"], true);
	assert_eq!(
		Path::new(told["root"].as_str().expect("a text")),
		real(&main)
	);
}

/// A `run.json` may come from anybody, and leads nowhere else.
#[test]
fn only_a_worktree_of_the_repository_is_believed() {
	let project = Project::new(Some("main"));
	let run = run_of(&project.start("w"));
	project.write("secret/src/a.py", "secret\n");
	let mut kept = facts(&run);
	kept["worktree"] = json!(real(&project.at("secret")));
	fs::write(run.join("run.json"), kept.to_string()).expect("written");
	let told = project.run("main", json!({"action": "find", "run": id(&run)}));
	assert_eq!(told["is_worktree_gone"], true);
	assert_eq!(
		Path::new(told["root"].as_str().expect("a text")),
		real(&project.at("main"))
	);
	// Nor does it help to be a repository, or another one's worktree.
	let secret = project.at("secret");
	git(&secret, &["init", "-q"]);
	let gone = || {
		let find = json!({"action": "find", "run": id(&run)});
		project.run("main", find)["is_worktree_gone"].clone()
	};
	assert_eq!(gone(), true);
	let who = ["-c", "user.name=t", "-c", "user.email=t@example.invalid"];
	let commit = ["commit", "-q", "--allow-empty", "-m", "x"];
	git(&secret, &[&who[..], &commit[..]].concat());
	git(&secret, &["worktree", "add", "-q", "../theirs"]);
	kept["worktree"] = json!(real(&project.at("theirs")));
	fs::write(run.join("run.json"), kept.to_string()).expect("written");
	assert_eq!(gone(), true);
}

/// All worktrees go by one answer: that of the main checkout's own files.
#[test]
fn a_worktree_s_copy_of_the_settings_does_not_count() {
	let project = Project::new(None);
	let file = ".claude/adversarial-review.toml";
	project.write(&format!("w/{file}"), "[runs]\nplace = \"main\"\n");
	let run = run_of(&project.start("w"));
	assert!(run.starts_with(real(&project.at("w"))));
	let told = project.run("w", json!({"action": "settings"}));
	assert_eq!(told["settings"]["runs"]["place"], "worktree");
	let unknown = told["unknown"].to_string();
	assert!(unknown.contains("runs.place"), "{unknown}");
	assert!(unknown.contains("main checkout"), "{unknown}");

	project.write(&format!("main/{file}"), "[runs]\nplace = \"main\"\n");
	let run = run_of(&project.start("w"));
	assert!(run.starts_with(real(&project.at("main"))));
	let told = project.run("w", json!({"action": "settings"}));
	assert_eq!(told["settings"]["runs"]["place"], "main");
	assert_eq!(told["unknown"], json!([]));

	project.write(&format!("main/{file}"), "[runs]\nplace = \"here\"\n");
	let why = project.ask("w", json!({"scope": "uncommitted"}));
	let why = why.expect_err("it is refused");
	assert!(why.contains("place") && why.contains("here"), "{why}");
}

/// Where there is no main checkout each keeps its own, and it is said.
#[test]
fn without_a_main_checkout_it_is_said() {
	let project = Project::new(Some("main"));
	git(&project.at("main"), &["add", "-A"]);
	git(&project.at("main"), &["commit", "-q", "-m", "y"]);
	let held = project.held.path();
	git(held, &["clone", "-q", "--bare", "main", "bare.git"]);
	git(
		&project.at("bare.git"),
		&["worktree", "add", "-q", "../b", "main"],
	);
	git(
		held,
		&["init", "-q", "--separate-git-dir", "apart.git", "a"],
	);
	// The same as the bare one, with a name that a checkout's own has.
	git(held, &["clone", "-q", "--bare", "main", "proj/.git"]);
	let dot = project.at("proj/.git");
	git(&dot, &["worktree", "add", "-q", "../w", "main"]);
	let commit = ["commit", "-q", "--allow-empty", "-m", "x"];
	let who = ["-c", "user.name=t", "-c", "user.email=t@example.invalid"];
	git(&project.at("a"), &[&who[..], &commit[..]].concat());
	git(&project.at("a"), &["worktree", "add", "-q", "../aw"]);
	for (name, is_said) in
		[("b", true), ("proj/w", true), ("aw", true), ("a", false)]
	{
		project.write(&format!("{name}/new.py"), "1\n");
		let begun = project.start(name);
		let run = run_of(&begun);
		assert!(run.starts_with(real(&project.at(name))), "{name}");
		let notes = begun["notes"].to_string();
		assert_eq!(notes.contains("no main checkout"), is_said, "{name}");
		let worktrees = project.places(name)["worktrees"].to_string();
		assert!(!worktrees.contains("proj\""), "{worktrees}");
	}
}

/// A submodule is a repository of its own.
#[test]
fn a_submodule_keeps_its_own() {
	let project = Project::new(Some("main"));
	let main = project.at("main");
	project.write("lib/a.py", "1\n");
	let lib = project.at("lib");
	git(&lib, &["init", "-q"]);
	git(&lib, &["add", "-A"]);
	let who = ["-c", "user.name=t", "-c", "user.email=t@example.invalid"];
	git(&lib, &[&who[..], &["commit", "-q", "-m", "x"]].concat());
	let add = ["-c", "protocol.file.allow=always", "submodule", "--quiet"];
	git(&main, &[&add[..], &["add", "../lib", "sub"]].concat());
	project.write("main/sub/a.py", "2\n");
	let run = run_of(&project.start("main/sub"));
	assert!(run.starts_with(real(&main).join("sub").join(RUNS)));
}

/// Of two with one name neither is taken for the other.
#[test]
fn two_of_one_name_are_told_apart() {
	let project = Project::new(None);
	let one = run_of(&project.start("w"));
	let other = project.at("main").join(RUNS).join(id(&one));
	fs::create_dir_all(&other).expect("a folder can be made");
	for name in ["run.json", "findings.jsonl", "checks.jsonl"] {
		fs::copy(one.join(name), other.join(name)).expect("it is copied");
	}
	project.set("[runs]\nplace = \"main\"\n");
	let find = |run: Value| {
		project.tool("w", "run", json!({"action": "find", "run": run}))
	};
	let why = find(json!(id(&one))).expect_err("it is refused");
	assert!(why.contains("main") && why.contains("/w/"), "{why}");
	assert!(find(json!(one)).is_ok() && find(json!(other)).is_ok());
}

/// Six writers' work may be started at one moment.
#[test]
fn starts_at_once_are_all_kept() {
	let project = Project::new(Some("main"));
	std::thread::scope(|scope| {
		for at in 0..6 {
			let project = &project;
			let cwd = if at % 2 == 0 { "w" } else { "main" };
			scope.spawn(move || project.start(cwd));
		}
	});
	assert_eq!(project.count("main"), 6);
	let listed = project.run("w", json!({"action": "list"}));
	assert_eq!(listed["runs"].as_array().expect("a list").len(), 6);
}

/// One that begins now has a name that no worktree's older one has.
#[test]
fn a_new_run_shares_no_name_with_an_older_one() {
	let project = Project::new(None);
	// Those begun at one moment are named by the seconds that follow it.
	let old: Vec<String> =
		(0..8).map(|_| id(&run_of(&project.start("w")))).collect();
	project.set("[agents]\nmay_start = true\n[runs]\nplace = \"main\"\n");
	let new = id(&run_of(&project.start("w")));
	assert!(!old.contains(&new), "{new}: {old:?}");
}

/// The setting says where new runs go. What one there is of stays as it is.
#[test]
fn a_run_names_its_worktree_also_once_the_setting_is_taken_back() {
	let project = Project::new(Some("main"));
	let run = run_of(&project.start("w"));
	project.set("");
	let told = project.run("main", json!({"action": "find", "run": id(&run)}));
	assert_eq!(told["is_worktree_gone"], false, "{told}");
	let root = Path::new(told["root"].as_str().expect("a text"));
	assert_eq!(root, real(&project.at("w")));
	let listed = project.run("main", json!({"action": "list"}));
	assert_eq!(listed["runs"][0]["branch"], "feature");
	let places = project.places("main");
	assert_eq!(places["folders"], json!([]));
	assert_eq!(places["worktrees"].as_array().expect("a list").len(), 2);
}

/// Where the worktree is gone the copy still has what was reviewed.
#[test]
fn the_plugin_is_told_of_copies() {
	let project = Project::new(Some("main"));
	git(&project.at("w"), &["add", "-A"]);
	let begun = project.ask("w", json!({"scope": "staged"}));
	let begun = begun.expect("it begins");
	let copies = project.places("main")["copies"].clone();
	let run = begun["run"].as_str().expect("a text");
	let copy = copies[run].as_str().expect("there is one");
	let file = fs::read_to_string(Path::new(copy).join("src/a.py"));
	assert_eq!(file.expect("it is there"), "worktree\n");
}

/// Git learns of neither by itself, and lists the folder that was.
#[test]
fn a_worktree_moved_or_deleted_by_hand_is_no_trouble() {
	let project = Project::new(Some("main"));
	let run = run_of(&project.start("w"));
	fs::rename(project.at("w"), project.at("moved")).expect("it is moved");
	let find = json!({"action": "find", "run": id(&run)});
	assert_eq!(project.run("main", find.clone())["is_worktree_gone"], true);
	let again = run_of(&project.start("moved"));
	assert!(again.starts_with(real(&project.at("main"))));
	for cwd in ["main", "moved"] {
		let find = json!({"action": "find", "run": id(&again)});
		let told = project.run(cwd, find);
		assert_eq!(told["is_worktree_gone"], false, "{cwd}: {told}");
		let root = told["root"].as_str().expect("a text");
		assert_eq!(Path::new(root), real(&project.at("moved")));
		let places = project.places(cwd)["worktrees"].to_string();
		assert!(places.contains("moved"), "{cwd}: {places}");
	}
	assert_eq!(project.places("moved")["worktrees"][1], {
		let moved = real(&project.at("moved"));
		json!(moved.to_str().expect("a text").replace('\\', "/"))
	});
	fs::remove_dir_all(project.at("moved")).expect("it is deleted");
	assert_eq!(project.run("main", find)["is_worktree_gone"], true);
	project.finish("main", &run);
}

/// The pane reads the folders itself once it knows them.
#[test]
fn the_plugin_is_told_where_to_look() {
	let project = Project::new(None);
	project.start("w");
	project.set("[runs]\nplace = \"main\"\n");
	let places = project.places("w/src");
	let paths = |key: &str| -> Vec<PathBuf> {
		let all = places[key].as_array().expect("a list").iter();
		all.map(|one| one.as_str().expect("a text").into())
			.collect()
	};
	let (main, w) = (real(&project.at("main")), real(&project.at("w")));
	assert_eq!(paths("folders"), [main.join(RUNS), w.join(RUNS)]);
	assert_eq!(paths("worktrees"), [main, w]);
}

/// Another program reads those of every worktree, wherever they are kept.
#[test]
fn others_read_the_reviews_of_every_worktree() {
	for place in [None, Some("main")] {
		let project = Project::new(place);
		let runs = ["main", "w"].map(|cwd| run_of(&project.start(cwd)));
		// Asked from either folder, the same is given.
		for asked in ["main", "w"] {
			let all = common::read(&project.at("home"), &project.at(asked));
			assert_eq!(all.len(), 2, "{place:?} {asked}");
			for (run, cwd) in runs.iter().zip(["main", "w"]) {
				// Two begun in one second may have one ID where each worktree
				// keeps its own.
				let tree = json!(real(&project.at(cwd)));
				let one = all.iter().find(|one| one["worktree"] == tree);
				let one = one.expect("it is there");
				assert_eq!(one["id"], id(run));
				// What was not committed has no exact state.
				assert_eq!(one["tree"], Value::Null);
			}
		}
	}
}
