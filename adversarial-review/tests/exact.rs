//! Reviews of an exact state: what is reviewed against what, the copy that its
//! reviewer reads, and what is left alone meanwhile.

mod common;

use std::{
	fs,
	path::{Path, PathBuf},
	time::{Duration, SystemTime},
};

use adversarial_review::{
	exact::{copy_of, let_go},
	run::facts,
};
use common::git;
use serde_json::{Value, json};
use tempfile::TempDir;

/// Where the copies go, from the home folder.
const COPIES: &str = ".cache/adversarial-review";

/// A repository with one commit, and a home folder that lets sessions start
/// reviews.
struct Project {
	/// Holds both, until the test is over.
	held: TempDir,
}

impl Project {
	/// Three files, all committed.
	fn new() -> Self {
		let held = tempfile::tempdir().expect("a folder can be made");
		let project = Self { held };
		let settings = "[agents]\nmay_start = true\n";
		project.write("home/.claude/adversarial-review.toml", settings);
		project.write("a project/README.md", "It adds up.\n");
		project.write("a project/src/a.py", "1\n");
		project.write("a project/src/b.py", "1\n");
		project.write("a project/docs/c.md", "1\n");
		let root = project.root();
		git(&root, &["init", "-q", "-b", "main", "--template="]);
		git(&root, &["config", "user.name", "t"]);
		git(&root, &["config", "user.email", "t@example.invalid"]);
		git(&root, &["config", "core.autocrlf", "false"]);
		project.commit();
		project
	}

	/// The project's root.
	fn root(&self) -> PathBuf {
		self.held.path().join("a project")
	}

	/// The home folder.
	fn home(&self) -> PathBuf {
		self.held.path().join("home")
	}

	/// Writes a file, from the folder that holds everything.
	fn write(&self, name: &str, text: &str) {
		let path = self.held.path().join(name);
		fs::create_dir_all(path.parent().expect("a folder")).expect("made");
		fs::write(path, text).expect("it is written");
	}

	/// Changes one of the project's files and stages that.
	fn stage(&self, name: &str, text: &str) {
		self.write(&format!("a project/{name}"), text);
		git(&self.root(), &["add", "-A", "--", name]);
	}

	/// Commits all there is, and gives the commit.
	fn commit(&self) -> String {
		git(&self.root(), &["add", "-A"]);
		git(&self.root(), &["commit", "-q", "-m", "x"]);
		self.id("HEAD")
	}

	/// The id of something git knows.
	fn id(&self, name: &str) -> String {
		git(&self.root(), &["rev-parse", name]).trim().to_owned()
	}

	/// Has one of Claude's tools do something here.
	fn tool(&self, name: &str, mut given: Value) -> Result<Value, String> {
		if given.get("cwd").is_none() {
			given["cwd"] = json!(self.root());
		}
		common::job(&self.home(), ["tool", name], &given)
	}

	/// Asks for a review as a session does.
	fn ask(&self, change: Value) -> Result<Value, String> {
		self.tool("start", json!({"change": change, "described": "it"}))
	}

	/// The same, which is not refused.
	fn begin(&self, change: Value) -> Begun {
		Begun(self.ask(change).expect("it begins"))
	}

	/// Ends a run whose reviewer looked and found nothing.
	fn finish(&self, begun: &Begun) -> Value {
		let run = &begun.0["run"];
		let check = json!({"name": "x", "covered": "all"});
		let noted = self.tool("note", json!({"run": run, "check": check}));
		noted.expect("it is noted");
		let ended = json!({"action": "finish", "run": run});
		self.tool("run", ended).expect("it ends")
	}

	/// The folders that hold copies.
	fn copies(&self) -> Vec<PathBuf> {
		let entries = fs::read_dir(self.home().join(COPIES));
		let mut all: Vec<PathBuf> = entries
			.into_iter()
			.flatten()
			.map(|entry| entry.expect("it is read").path())
			.collect();
		all.sort();
		all
	}

	/// How many runs there are.
	fn runs(&self) -> usize {
		let entries = fs::read_dir(self.root().join(".adversarial-review"));
		let entries = entries.into_iter().flatten().flatten();
		entries.filter(|entry| entry.path().is_dir()).count()
	}

	/// All that a review is to leave as it is.
	fn untouched(&self) -> (Vec<u8>, String, String, String) {
		let root = self.root();
		let index = fs::read(root.join(".git/index")).expect("there is one");
		let asked = ["for-each-ref", "--format=%(refname) %(objectname)"];
		let files = ["src/a.py", "src/b.py"].map(|name| {
			fs::read_to_string(root.join(name)).unwrap_or_default()
		});
		(
			index,
			files.concat(),
			git(&root, &asked),
			git(&root, &["worktree", "list"]),
		)
	}
}

/// What a start answered.
struct Begun(Value);

impl Begun {
	/// The run's folder.
	fn run(&self) -> PathBuf {
		self.0["run"].as_str().expect("there is a run").into()
	}

	/// The copy.
	fn copy(&self) -> PathBuf {
		self.0["copy"].as_str().expect("there is a copy").into()
	}

	/// A file of the copy.
	fn file(&self, name: &str) -> String {
		fs::read_to_string(self.copy().join(name)).expect("it is there")
	}

	/// A file of the run.
	fn kept(&self, name: &str) -> String {
		fs::read_to_string(self.run().join(name)).expect("it is there")
	}

	/// What `run.json` says of the state.
	fn exact(&self) -> Value {
		let text = self.kept("run.json");
		let facts: Value = serde_json::from_str(&text).expect("it is JSON");
		facts["exact"].clone()
	}

	/// The files that the kept change is about.
	fn changed(&self) -> Vec<String> {
		let patch = self.kept("change.patch");
		let lines = patch.lines();
		let names = lines.filter_map(|line| line.strip_prefix("diff --git a/"));
		names
			.map(|rest| rest.split(" b/").next().unwrap_or(rest).to_owned())
			.collect()
	}
}

/// The writer goes on after staging, and none of that is reviewed.
#[test]
fn what_is_staged_is_read_from_a_copy_of_it() {
	let project = Project::new();
	let head = project.id("HEAD");
	project.stage("src/a.py", "staged\n");
	project.write("a project/src/a.py", "live\n");
	project.write("a project/src/new.py", "live\n");
	let before = project.untouched();
	let begun = project.begin(json!({"scope": "staged"}));
	assert_eq!(project.untouched(), before);

	assert_eq!(begun.file("src/a.py"), "staged\n");
	assert_eq!(begun.file("src/b.py"), "1\n");
	assert_eq!(begun.file("docs/c.md"), "1\n");
	assert!(!begun.copy().join("src/new.py").exists());
	assert!(!begun.copy().join(".git").exists());
	assert!(begun.copy().starts_with(project.home().join(COPIES)));
	assert_eq!(begun.changed(), ["src/a.py"]);

	let exact = begun.exact();
	let tree = git(&project.root(), &["write-tree"]);
	assert_eq!(exact["kind"], "staged");
	assert_eq!(exact["tree"], tree.trim());
	assert_eq!(exact["base"], *head);
	assert_eq!(exact["is_held"], true);
	assert_eq!(begun.0["tree"], tree.trim());
	assert_eq!(begun.0["base"], *head);

	let notes = begun.0["notes"].to_string();
	assert!(notes.contains("1 file with changes that are not staged"));
	assert!(notes.contains("1 that git does not track"), "{notes}");
}

/// The reviewer is sent to the copy, and to the repository only by ids.
#[test]
fn the_brief_leads_to_the_copy() {
	let project = Project::new();
	project.stage("src/a.py", "2\n");
	let begun = project.begin(json!({"scope": "staged", "unit": "src"}));
	let brief = begun.kept("brief.md");
	let copy = begun.0["copy"].as_str().expect("a text");
	let command = begun.0["diff_command"].as_str().expect("a text");
	let ids = format!(
		"{} {}",
		begun.0["base"].as_str().expect("a text"),
		begun.0["tree"].as_str().expect("a text")
	);
	assert!(command.contains(&ids), "{command}");
	for words in [
		copy,
		command,
		"change.patch",
		"What is staged",
		"within `src`",
		"src/a.py",
		"stop and say so",
		"besides the run's folder",
		"Leave out a defect that was there before",
		&format!("- {copy}/README.md"),
	] {
		assert!(brief.contains(words), "{words}: {brief}");
	}
	assert!(!brief.contains("git status"), "{brief}");
	assert!(!brief.contains("{{"), "{brief}");
	assert_eq!(begun.0["agents"].as_array().expect("agents").len(), 1);
}

/// A commit is judged against its parent, a first one against nothing, and a
/// merge against the branch it was made on.
#[test]
fn a_commit_is_compared_with_its_parent() {
	let project = Project::new();
	let first = project.id("HEAD");
	project.stage("src/a.py", "2\n");
	let second = project.commit();
	project.stage("src/b.py", "2\n");
	project.commit();

	let begun = project.begin(json!({"scope": "commit", "commit": "HEAD~1"}));
	assert_eq!(begun.changed(), ["src/a.py"]);
	assert_eq!(begun.file("src/b.py"), "1\n");
	let exact = begun.exact();
	assert_eq!(exact["commit"], *second);
	assert_eq!(exact["name"], "HEAD~1");
	assert_eq!(exact["base"], *first);
	assert_eq!(exact["is_held"], false);

	let begun = project.begin(json!({"scope": "commit", "commit": first}));
	assert_eq!(begun.changed().len(), 4);

	let root = project.root();
	git(&root, &["checkout", "-q", "-b", "side", &first]);
	project.stage("docs/c.md", "2\n");
	project.commit();
	git(&root, &["checkout", "-q", "main"]);
	git(&root, &["merge", "-q", "--no-edit", "side"]);
	let begun = project.begin(json!({"scope": "commit", "commit": "HEAD"}));
	assert_eq!(begun.changed(), ["docs/c.md"]);
	assert_eq!(begun.exact()["is_held"], true);
}

/// Work done on the base meanwhile is not shown as taken out.
#[test]
fn a_commit_is_measured_from_where_it_left_its_base() {
	let project = Project::new();
	let first = project.id("HEAD");
	let root = project.root();
	git(&root, &["checkout", "-q", "-b", "side"]);
	project.stage("src/a.py", "2\n");
	project.commit();
	git(&root, &["checkout", "-q", "main"]);
	project.stage("src/b.py", "2\n");
	project.commit();
	let change = json!({"scope": "commit", "commit": "side", "base": "main"});
	let begun = project.begin(change);
	assert_eq!(begun.changed(), ["src/a.py"]);
	assert_eq!(begun.exact()["base"], *first);
}

/// Two trees are compared as they are, whatever their history.
#[test]
fn a_tree_is_compared_with_the_base_given() {
	let project = Project::new();
	let first = project.id("HEAD^{tree}");
	project.stage("src/a.py", "2\n");
	project.commit();
	let second = project.id("HEAD^{tree}");
	let change = json!({"scope": "tree", "tree": first, "base": second});
	let begun = project.begin(change);
	assert_eq!(begun.file("src/a.py"), "1\n");
	assert_eq!(begun.exact()["base"], *second);
	assert_eq!(begun.exact()["tree"], *first);
	let why = project.ask(json!({"scope": "tree", "tree": first}));
	assert!(why.expect_err("refused").contains("base"));
}

/// Each patch of a stack is judged apart, on what lies beneath it.
#[test]
fn a_stack_of_patches_is_a_run_for_each() {
	let project = Project::new();
	let mut patches = Vec::new();
	for (name, text) in [
		("src/a.py", "2\n"),
		("src/b.py", "2\n"),
		("src/a.py", "3\n"),
	] {
		project.stage(name, text);
		let patch = git(&project.root(), &["diff", "--cached", "--binary"]);
		patches.push(patch);
		project.commit();
	}
	git(&project.root(), &["reset", "-q", "--hard", "HEAD~3"]);
	let before = project.untouched();
	let mut base = json!("HEAD");
	let mut last = None;
	for (at, patch) in patches.iter().enumerate() {
		let name = format!("{at}.patch");
		project.write(&name, patch);
		let given = format!("../{name}");
		let change = json!({"scope": "patch", "patch": given, "base": base});
		let begun = project.begin(change);
		assert_eq!(begun.changed().len(), 1, "{at}");
		base = begun.0["tree"].clone();
		last = Some(begun);
	}
	let last = last.expect("there were three");
	assert_eq!(last.file("src/a.py"), "3\n");
	assert_eq!(last.file("src/b.py"), "2\n");
	assert_eq!(last.changed(), ["src/a.py"]);
	assert_eq!(project.untouched(), before);
	assert_eq!(project.runs(), 3);
}

/// Neither a run nor a copy is left behind by what cannot be reviewed.
#[test]
fn what_is_refused_leaves_nothing() {
	let project = Project::new();
	project.write(
		"bad.patch",
		"--- a/src/a.py\n+++ b/src/a.py\n@@ -1 +1 @@\n-7\n+8\n",
	);
	project.write("empty.patch", "");
	for (change, words) in [
		(json!({"scope": "commit", "commit": "nowhere"}), "nowhere"),
		(json!({"scope": "commit", "commit": "--all"}), "--all"),
		(json!({"scope": "staged", "base": "nowhere"}), "nowhere"),
		(
			json!({"scope": "tree", "tree": "HEAD:README.md", "base": "HEAD"}),
			"README",
		),
		(
			json!({"scope": "patch", "patch": "../bad.patch"}),
			"does not apply",
		),
		(
			json!({"scope": "patch", "patch": "../empty.patch"}),
			"patch",
		),
		(
			json!({"scope": "patch", "patch": "../none.patch"}),
			"none.patch",
		),
		(json!({"scope": "staged", "unit": "../x"}), "outside"),
	] {
		let why = project.ask(change.clone()).expect_err("it is refused");
		assert!(why.contains(words), "{change}: {why}");
	}
	let nothing = project.ask(json!({"scope": "staged"})).expect("no error");
	assert_eq!(nothing["run"], Value::Null);
	assert!(nothing["why"].to_string().contains("nothing to review"));

	let root = project.root();
	git(&root, &["checkout", "-q", "-b", "side"]);
	project.stage("src/a.py", "2\n");
	project.commit();
	git(&root, &["checkout", "-q", "main"]);
	project.stage("src/a.py", "3\n");
	project.commit();
	let _ = std::process::Command::new("git")
		.arg("-C")
		.arg(&root)
		.args(["merge", "-q", "side"])
		.output();
	let why = project
		.ask(json!({"scope": "staged"}))
		.expect_err("refused");
	assert!(
		why.contains("conflict") && why.contains("src/a.py"),
		"{why}"
	);
	assert_eq!((project.runs(), project.copies().len()), (0, 0));
}

/// It is said once the worktree has something else, and only then.
#[test]
fn it_is_told_when_the_worktree_moved_on() {
	let staged = || {
		let project = Project::new();
		project.stage("src/a.py", "2\n");
		let change = json!({"scope": "staged", "unit": "src"});
		let begun = project.begin(change);
		(project, begun)
	};
	let after = |act: &dyn Fn(&Project)| {
		let (project, begun) = staged();
		act(&project);
		let ended = project.finish(&begun);
		let page = begun.kept("report.html");
		let words = begun.exact()["moved_on"].clone();
		if let Some(words) = words.as_str() {
			assert!(page.contains(words), "{words}");
			assert_eq!(ended["moved_on"]["words"], *words);
		} else {
			assert!(!page.contains("moved on"));
			assert_eq!(ended["moved_on"], Value::Null);
		}
		ended["moved_on"].clone()
	};
	assert_eq!(after(&|_| ()), Value::Null);
	assert_eq!(after(&|project| drop(project.commit())), Value::Null);
	let live = |project: &Project| project.write("a project/src/a.py", "9\n");
	assert_eq!(after(&live), Value::Null);

	let more = after(&|project| {
		project.stage("docs/c.md", "2\n");
		project.stage("src/a.py", "3\n");
	});
	assert_eq!(more["files"], json!(["src/a.py", "docs/c.md"]));
	assert_eq!(more["in_change"], 1);
	let words = more["words"].as_str().expect("a text");
	assert!(words.contains("2 files differ"), "{words}");

	let words = |act: &dyn Fn(&Project)| {
		let told = after(act)["words"].clone();
		told.as_str().expect("a text").to_owned()
	};
	assert_eq!(
		words(&|project| project.stage("docs/c.md", "2\n")),
		"The worktree has moved on since: 1 file differs from what was \
		 reviewed, and it is not in the change (docs/c.md)."
	);
	assert_eq!(
		words(&|project| project.stage("src/a.py", "3\n")),
		"The worktree has moved on since: 1 file differs from what was \
		 reviewed, and it is in the change (src/a.py)."
	);

	let less = after(&|project| {
		git(&project.root(), &["reset", "-q"]);
	});
	assert_eq!(less["files"], json!(["src/a.py"]));

	let switched = after(&|project| {
		git(&project.root(), &["reset", "-q", "--hard"]);
		git(&project.root(), &["checkout", "-q", "-b", "other"]);
		project.stage("docs/c.md", "5\n");
		project.commit();
	});
	assert_eq!(switched["files"], json!(["src/a.py", "docs/c.md"]));
	assert_eq!(switched["in_change"], 1);
}

/// A state that was never in the worktree cannot leave it.
#[test]
fn a_state_not_held_is_not_compared() {
	let project = Project::new();
	project.stage("src/a.py", "2\n");
	project.commit();
	project.stage("src/a.py", "3\n");
	let begun = project.begin(json!({"scope": "commit", "commit": "HEAD"}));
	assert!(begun.0["notes"].to_string().contains("does not hold"));
	project.stage("src/a.py", "4\n");
	assert_eq!(project.finish(&begun)["moved_on"], Value::Null);
}

/// A copy lives as long as its run is open, and nothing else is ever taken.
#[test]
fn copies_go_when_their_runs_are_done() {
	let project = Project::new();
	project.write("home/.cache/adversarial-review/mine/file", "keep");
	project.stage("src/a.py", "2\n");
	let staged = json!({"scope": "staged"});
	let count = || project.copies().len();

	let begun = project.begin(staged.clone());
	project.finish(&begun);
	assert_eq!(count(), 2);
	let run = begun.0["run"].clone();
	let close = json!({"action": "close", "run": run, "by": "agent"});
	project.tool("run", close).expect("it closes");
	assert_eq!(count(), 1);
	assert!(begun.run().join("change.patch").is_file());

	// Its run is gone, as with a worktree that was removed.
	let begun = project.begin(staged.clone());
	fs::remove_dir_all(begun.run()).expect("it is removed");
	assert_eq!(count(), 2);
	let kept = project.begin(staged.clone());
	// The new one may have the name that has become free.
	assert!(kept.copy().exists());
	assert_eq!(count(), 2);

	// Whatever a run says of itself, only its own copy goes.
	let path = kept.run().join("run.json");
	let mut facts: Value =
		serde_json::from_str(&kept.kept("run.json")).expect("JSON");
	facts["exact"]["copy"] = json!(project.root().join("src"));
	fs::write(&path, facts.to_string()).expect("it is written");
	project.finish(&kept);
	let run = kept.0["run"].clone();
	let close = json!({"action": "close", "run": run, "by": "agent"});
	project.tool("run", close).expect("it closes");
	assert!(project.root().join("src/a.py").is_file());
	assert_eq!(count(), 1);
	let mine = project.home().join(COPIES).join("mine/file");
	assert_eq!(fs::read_to_string(mine).expect("it is there"), "keep");
}

/// What a worktree of the same repository has staged is that worktree's.
#[test]
fn another_worktree_has_its_own() {
	let project = Project::new();
	let other = project.held.path().join("other");
	let path = other.to_str().expect("a text");
	git(&project.root(), &["worktree", "add", "-q", "-b", "w", path]);
	project.stage("src/b.py", "main\n");
	project.write("other/src/a.py", "other\n");
	git(&other, &["add", "-A"]);
	let given = json!({
		"cwd": other, "change": {"scope": "staged"}, "described": "it",
	});
	let begun = Begun(project.tool("start", given).expect("it begins"));
	assert_eq!(begun.changed(), ["src/a.py"]);
	assert_eq!(begun.file("src/b.py"), "1\n");
	assert!(begun.run().starts_with(common::real(&other)));
}

/// Links, modes, odd names and a sparse checkout are copied as git has them.
#[test]
fn the_copy_is_whole() {
	let project = Project::new();
	let root = project.root();
	project.write("a project/src/it's [x] é.py", "1\n");
	project.write("a project/.gitattributes", "docs/ export-ignore\n");
	project.commit();
	#[cfg(unix)]
	{
		use std::os::unix::fs::{PermissionsExt, symlink};
		symlink("src/a.py", root.join("link")).expect("a link is made");
		let mode = fs::Permissions::from_mode(0o755);
		fs::set_permissions(root.join("src/b.py"), mode).expect("it is set");
		project.commit();
	}
	git(&root, &["sparse-checkout", "set", "src"]);
	assert!(!root.join("docs/c.md").exists());
	project.stage("src/a.py", "2\n");
	let begun = project.begin(json!({"scope": "staged"}));
	assert_eq!(begun.file("docs/c.md"), "1\n");
	assert_eq!(begun.file("src/it's [x] é.py"), "1\n");
	#[cfg(unix)]
	{
		use std::os::unix::fs::PermissionsExt;
		let link = fs::read_link(begun.copy().join("link")).expect("a link");
		assert_eq!(link, PathBuf::from("src/a.py"));
		let file = fs::metadata(begun.copy().join("src/b.py")).expect("a file");
		assert_eq!(file.permissions().mode() & 0o111, 0o111);
		let own = begun.copy();
		let own = fs::metadata(own.parent().expect("a folder")).expect("it is");
		assert_eq!(own.permissions().mode() & 0o777, 0o700);
	}
}

/// The settings of a person's git change neither the kept change nor the copy.
#[test]
fn settings_of_git_do_not_change_what_is_kept() {
	let project = Project::new();
	let root = project.root();
	for (key, value) in [
		("diff.noprefix", "true"),
		("diff.context", "0"),
		("color.ui", "always"),
		("diff.external", "false"),
		("apply.whitespace", "error-all"),
		("core.splitIndex", "true"),
	] {
		git(&root, &["config", key, value]);
	}
	project.stage("src/a.py", "1\n2\n3\n4\n");
	project.commit();
	project.stage("src/a.py", "1\n2 \n3\n4\n");
	let begun = project.begin(json!({"scope": "staged"}));
	assert_eq!(begun.changed(), ["src/a.py"]);
	assert!(!begun.kept("change.patch").contains('\u{1b}'));
	project.write("again.patch", &begun.kept("change.patch"));
	git(&root, &["reset", "-q", "--hard"]);
	let change = json!({"scope": "patch", "patch": "../again.patch"});
	let again = project.begin(change);
	assert_eq!(again.0["tree"], begun.0["tree"]);
}

/// The wovenspec tools speak of the live files.
#[test]
fn wovenspec_needs_the_state_in_the_worktree() {
	let project = Project::new();
	project.write("a project/wovenspec.toml", "");
	project.commit();
	project.stage("src/a.py", "2\n");
	let ask = |variant: Option<&str>| {
		let mut given =
			json!({"change": {"scope": "staged"}, "described": "it"});
		if let Some(variant) = variant {
			given["variant"] = json!(variant);
		}
		project.tool("start", given)
	};
	let begun = Begun(ask(Some("wovenspec")).expect("it begins"));
	assert!(
		begun
			.kept("run.json")
			.contains("\"variant\": \"wovenspec\"")
	);
	assert!(ask(None).expect_err("refused").contains("variant"));
	project.write("a project/src/a.py", "live\n");
	let why = ask(Some("wovenspec")).expect_err("it is refused");
	assert!(why.contains("live files"), "{why}");
	let begun = Begun(ask(None).expect("it begins"));
	assert!(begun.kept("run.json").contains("\"variant\": \"generic\""));
	assert!(begun.0["notes"].to_string().contains("wovenspec"));
}

/// At the edge of a shallow clone git knows of no parent, and all there is
/// would seem to be new.
#[test]
fn a_shallow_clone_is_not_taken_for_a_first_commit() {
	let project = Project::new();
	project.stage("src/a.py", "2\n");
	project.commit();
	let from = format!("file://{}", project.root().display());
	let from = from.replace('\\', "/");
	let to = project.held.path().join("shallow");
	let path = to.to_str().expect("a text");
	git(
		project.held.path(),
		&["clone", "-q", "--depth", "1", &from, path],
	);
	let given = json!({
		"cwd": to, "described": "it",
		"change": {"scope": "commit", "commit": "HEAD"},
	});
	let why = project.tool("start", given).expect_err("it is refused");
	assert!(why.contains("not in this clone"), "{why}");
}

/// The views find the copy by its mark, while there is one.
#[test]
fn a_copy_is_found_by_its_run() {
	let project = Project::new();
	project.stage("src/a.py", "2\n");
	let begun = project.begin(json!({"scope": "staged"}));
	let found = copy_of(&begun.run(), &project.home());
	assert_eq!(found, Some(common::real(&begun.copy())));
	let other = begun.run().with_file_name("another");
	assert_eq!(copy_of(&other, &project.home()), None);
	let_go(&begun.run(), &project.home());
	assert_eq!(copy_of(&begun.run(), &project.home()), None);
}

/// What a run says of its state goes to git, so nothing but an id is taken.
#[test]
fn a_run_names_its_state_by_ids() {
	let project = Project::new();
	project.stage("src/a.py", "2\n");
	let begun = project.begin(json!({"scope": "staged"}));
	let text = begun.kept("run.json");
	assert!(facts(&text).expect("it is read").exact.is_some());
	let mut raw: Value = serde_json::from_str(&text).expect("it is JSON");
	raw["exact"]["tree"] = json!("--output=x");
	let why = facts(&raw.to_string()).expect_err("it is refused");
	assert!(why.contains("tree"), "{why}");
}

/// A file that is only announced with `git add -N` is not staged.
#[test]
fn a_file_announced_is_not_staged() {
	let project = Project::new();
	let root = project.root();
	let announce = |name: &str| {
		project.write(&format!("a project/{name}"), "1\n");
		git(&root, &["add", "-N", "--", name]);
	};
	project.stage("src/a.py", "2\n");
	announce("src/new.py");
	let begun = project.begin(json!({"scope": "staged"}));
	assert_eq!(begun.exact()["is_held"], true);
	assert_eq!(begun.changed(), ["src/a.py"]);
	announce("src/more.py");
	assert_eq!(project.finish(&begun)["moved_on"], Value::Null);
}

/// The command is one that a shell takes, whatever the folder is called.
#[cfg(unix)]
#[test]
fn the_command_works_from_an_odd_folder() {
	let project = Project::new();
	let odd = project.held.path().join("it's $HOME");
	fs::rename(project.root(), &odd).expect("it is renamed");
	fs::write(odd.join("src/a.py"), "2\n").expect("it is written");
	git(&odd, &["add", "-A"]);
	let given = json!({
		"cwd": odd, "change": {"scope": "staged"}, "described": "it",
	});
	let begun = project.tool("start", given).expect("it begins");
	let command = begun["diff_command"].as_str().expect("a text");
	let ran = std::process::Command::new("sh")
		.args(["-c", command])
		.output()
		.expect("a shell runs");
	let shown = String::from_utf8_lossy(&ran.stdout);
	assert!(ran.status.success() && shown.contains("+2"), "{command}");
}

/// How files are written is up to the state, not to the live files.
#[test]
fn the_copy_goes_by_the_attributes_of_its_state() {
	let project = Project::new();
	project.write("a project/.gitattributes", "*.py text eol=crlf\n");
	project.commit();
	project.write("a project/.gitattributes", "*.py text eol=lf\n");
	let begun = project.begin(json!({"scope": "commit", "commit": "HEAD"}));
	assert_eq!(begun.file("src/a.py"), "1\r\n");
}

/// A hook would act on a change that the person never made.
#[cfg(unix)]
#[test]
fn no_hook_runs() {
	use std::os::unix::fs::PermissionsExt;
	let project = Project::new();
	project.stage("src/a.py", "2\n");
	let hooks = project.root().join(".git/hooks");
	fs::create_dir_all(&hooks).expect("a folder can be made");
	let seen = project.held.path().join("seen");
	for name in ["post-index-change", "post-checkout"] {
		let path = hooks.join(name);
		let text = format!("#!/bin/sh\necho {name} >>'{}'\n", seen.display());
		fs::write(&path, text).expect("it is written");
		let mode = fs::Permissions::from_mode(0o755);
		fs::set_permissions(path, mode).expect("it is set");
	}
	let begun = project.begin(json!({"scope": "staged"}));
	let patch = begun.run().join("change.patch");
	let base = json!({"scope": "patch", "patch": patch, "base": "HEAD"});
	project.begin(base);
	assert!(!seen.exists());
	// They do run otherwise.
	project.stage("src/a.py", "3\n");
	assert!(seen.exists());
}

/// Where the disk takes two names for one, the rest can still be reviewed,
/// and it is said what is missing.
#[test]
fn names_that_differ_only_by_case_are_told() {
	let project = Project::new();
	let root = project.root();
	let id = git(&root, &["hash-object", "-w", "src/a.py"]);
	for name in ["odd/F", "odd/f"] {
		let entry = format!("100644,{},{name}", id.trim());
		git(&root, &["update-index", "--add", "--cacheinfo", &entry]);
	}
	let begun = project.begin(json!({"scope": "staged"}));
	let count = fs::read_dir(begun.copy().join("odd"))
		.expect("read")
		.count();
	let notes = begun.0["notes"].to_string();
	let is_told = notes.contains("odd/F") && notes.contains("odd/f");
	assert_eq!(is_told, count == 1, "{count}: {notes}");
	assert_eq!(
		begun.kept("brief.md").contains("odd/F and odd/f"),
		count == 1
	);
}

/// The program's own files are beside the copy, on disks of any kind.
#[test]
fn a_project_may_be_called_as_the_program_s_files() {
	let project = Project::new();
	project.stage("src/a.py", "2\n");
	let mut root = project.root();
	for name in ["index", "Index", "RUN.txt"] {
		let to = project.held.path().join(name);
		fs::rename(&root, &to).expect("it is renamed");
		root = to;
		let given = json!({
			"cwd": root, "change": {"scope": "staged"}, "described": "it",
		});
		let begun = Begun(project.tool("start", given).expect(name));
		assert_eq!(begun.file("src/a.py"), "2\n");
	}
}

/// A start that was cut off leaves a copy without a run. One that is still
/// under way looks the same, and is let be.
#[test]
fn only_an_old_start_is_taken_for_cut_off() {
	let project = Project::new();
	project.stage("src/a.py", "2\n");
	let mark = |name: &str| {
		let name = format!("home/{COPIES}/{name}/run.txt");
		project.write(&name, "");
		project.held.path().join(name)
	};
	let (old, new) = (mark("old"), mark("new"));
	let long_ago = SystemTime::now() - Duration::from_secs(2 * 24 * 60 * 60);
	let file = fs::File::options()
		.write(true)
		.open(&old)
		.expect("it opens");
	file.set_modified(long_ago).expect("its time is set");
	drop(file);
	project.begin(json!({"scope": "staged"}));
	assert!(!old.exists() && new.exists());
}

/// Not to know is not the same as that nothing changed.
#[test]
fn a_comparison_that_fails_is_told() {
	let project = Project::new();
	project.stage("src/a.py", "2\n");
	let begun = project.begin(json!({"scope": "staged"}));
	// As git does in time with what nothing refers to.
	git(&project.root(), &["prune", "--expire=now"]);
	let ended = project.finish(&begun);
	let words = ended["moved_on"]["words"].as_str().expect("it is told");
	assert!(words.contains("is not known"), "{words}");
	assert!(begun.kept("report.html").contains("is not known"));
}

/// A deep review's agents are led to the copy as well.
#[test]
fn a_deep_review_reads_the_copy() {
	let project = Project::new();
	project.stage("src/a.py", "2\n");
	let given = json!({
		"action": "start",
		"change": {"scope": "staged", "dimensions": ["test-gaps"]},
		"choices": {
			"goal_source": "none", "variant": "generic", "mode": "deep",
			"described": "it",
		},
	});
	let begun = Begun(project.tool("run", given).expect("it begins"));
	assert_eq!(begun.0["workflow"]["repoRoot"], begun.0["copy"]);
	assert_eq!(begun.0["workflow"]["isGit"], false);
	// Whoever verifies a finding has to see what was there before.
	let change = begun.0["workflow"]["change"].as_str().expect("a text");
	assert!(change.contains("change.patch"), "{change}");
	assert!(change.contains(begun.0["diff_command"].as_str().expect("text")));
}

/// Writes what a build and a reviewer leave in a copy: output that git
/// ignores, 3000 bytes of it, and a test of the reviewer's own.
fn build(copy: &Path) {
	fs::create_dir_all(copy.join("out/deep")).expect("made");
	fs::write(copy.join("out/deep/x"), [0; 2000]).expect("written");
	fs::write(copy.join("out/y"), [0; 1000]).expect("written");
	fs::write(copy.join("own_test.py"), "1").expect("written");
}

/// A project whose git ignores `out`, but for one file that it tracks there.
fn building() -> Project {
	let project = Project::new();
	project.write("a project/.gitignore", "out/\n*.log\n");
	project.write("a project/out/kept", "1");
	git(&project.root(), &["add", "-f", "out/kept", ".gitignore"]);
	project
}

/// Build output is most of what a copy holds, and nobody reads it afterward.
#[test]
fn a_finish_removes_what_was_built() {
	let project = building();
	let begun = project.begin(json!({"scope": "staged"}));
	let (run, copy) = (begun.run(), begun.copy());
	build(&copy);
	fs::write(run.join("trial.log"), [0; 500]).expect("written");
	let before = project.untouched();
	let ended = project.finish(&begun);

	assert!(!copy.join("out/deep").exists() && !copy.join("out/y").exists());
	for name in ["out/kept", "own_test.py", "src/a.py", ".gitignore"] {
		assert!(copy.join(name).is_file(), "{name}");
	}
	assert!(run.join("trial.log").is_file(), "trials stay");
	assert_eq!(project.untouched(), before);

	let holds = &ended["holds"];
	let removed = &holds["removed"];
	assert_eq!(removed["names"], json!(["out/deep/", "out/y"]));
	assert_eq!(removed["bytes"], 3000);
	let words = holds["words"].as_str().expect("words");
	assert!(words.contains("3.0 KB that git ignores"), "{words}");
	assert!(words.contains("(out/deep/, out/y)"), "{words}");
	assert!(holds["copy"]["files"].as_u64() >= Some(6), "{holds}");
	assert!(holds["run"]["bytes"].as_u64() >= Some(500), "{holds}");
	let page = begun.kept("report.html");
	assert!(page.contains("that git ignores"), "{page}");
}

/// What a session is told of all its runs is what they hold by then.
#[test]
fn a_list_says_what_each_run_holds() {
	let project = building();
	let begun = project.begin(json!({"scope": "staged"}));
	project.finish(&begun);
	fs::write(begun.run().join("later"), vec![0; 3_000_000]).expect("written");
	let listed = project.tool("run", json!({"action": "list"}));
	let listed = listed.expect("it is listed");
	let holds = &listed["runs"][0]["holds"];
	assert!(holds["run"]["bytes"].as_u64() >= Some(3_000_000), "{holds}");
	assert!(holds["copy"]["files"].as_u64() >= Some(5), "{holds}");
	assert!(listed["holds"].as_str() == Some("3.0 MB"), "{listed}");
	let find = json!({"action": "find", "run": begun.0["run"]});
	let found = project.tool("run", find).expect("it is found");
	assert_eq!(found["holds"]["run"], holds["run"]);

	let run = &begun.0["run"];
	let close = json!({"action": "close", "run": run, "by": "agent"});
	project.tool("run", close).expect("it closes");
	let listed = project.tool("run", json!({"action": "list"}));
	let holds = listed.expect("it is listed")["runs"][0]["holds"].clone();
	assert_eq!(holds["copy"], Value::Null);
}

/// A review that failed has a copy too, and its output is of no more use.
#[test]
fn a_failed_review_keeps_no_output() {
	let project = building();
	let begun = project.begin(json!({"scope": "staged"}));
	build(&begun.copy());
	let run = &begun.0["run"];
	let wrong = json!({"action": "finish", "run": run, "failed": ["P9"]});
	project
		.tool("run", wrong)
		.expect_err("there is no such reviewer");
	assert!(begun.copy().join("out/y").exists(), "it was refused");
	let failed = json!({"action": "finish", "run": run, "is_failed": true});
	let ended = project.tool("run", failed).expect("it ends");
	assert_eq!(ended["state"], "failed");
	assert_eq!(ended["holds"]["removed"]["bytes"], 3000);
	assert!(!begun.copy().join("out/y").exists());
	assert!(begun.kept("run.json").contains("\"removed\""));
}

/// What git cannot say anything about is left as it is, which is told.
#[test]
fn without_the_tree_nothing_is_removed() {
	let project = building();
	let begun = project.begin(json!({"scope": "staged"}));
	build(&begun.copy());
	let path = begun.run().join("run.json");
	let mut facts: Value =
		serde_json::from_str(&begun.kept("run.json")).expect("JSON");
	facts["exact"]["tree"] = json!("0123456789012345678901234567890123456789");
	facts["exact"]["is_held"] = json!(false);
	fs::write(&path, facts.to_string()).expect("it is written");
	let ended = project.finish(&begun);
	assert!(begun.copy().join("out/y").exists());
	assert_eq!(ended["state"], "complete");
	let words = ended["holds"]["words"].as_str().expect("words");
	assert!(words.contains("nothing was removed"), "{words}");
}

/// What a finish of an older version, or a person's, left goes later, but
/// never under a reviewer that is at work.
#[test]
fn the_next_start_removes_what_was_missed() {
	let project = building();
	let staged = json!({"scope": "staged"});
	let over = project.begin(staged.clone());
	project.finish(&over);
	let running = project.begin(staged.clone());
	build(&over.copy());
	build(&running.copy());
	project.begin(staged);
	assert!(!over.copy().join("out/y").exists());
	assert!(over.copy().join("own_test.py").exists());
	assert!(running.copy().join("out/y").exists());
}

/// A link that lies in a copy may lead to what is the person's.
#[cfg(unix)]
#[test]
fn a_link_in_a_copy_is_not_followed() {
	let project = building();
	project.write("mine/out/deep/x", "keep");
	project.write("mine/y.log", "keep");
	let begun = project.begin(json!({"scope": "staged"}));
	let mine = project.held.path().join("mine");
	let link = std::os::unix::fs::symlink::<PathBuf, PathBuf>;
	link(mine.clone(), begun.copy().join("led.log")).expect("linked");
	link(mine.clone(), begun.copy().join("led")).expect("linked");
	fs::remove_dir_all(begun.copy().join("src")).expect("removed");
	link(mine.clone(), begun.copy().join("src")).expect("linked");
	project.finish(&begun);
	assert!(!begun.copy().join("led.log").is_symlink());
	assert!(mine.join("out/deep/x").is_file() && mine.join("y.log").is_file());
}

/// Settings of the person's that make git faster would leave a program at work
/// on the copy, and a hook would act on an index that is not theirs.
#[cfg(unix)]
#[test]
fn removing_runs_nothing_of_the_person_s() {
	use std::os::unix::fs::PermissionsExt;
	let project = building();
	let begun = project.begin(json!({"scope": "staged"}));
	build(&begun.copy());
	let ran = project.held.path().join("ran");
	let hook = format!("#!/bin/sh\npwd >> '{}'\n", ran.display());
	project.write("hook", &hook);
	let hook = project.held.path().join("hook");
	let all = fs::Permissions::from_mode(0o755);
	fs::set_permissions(&hook, all).expect("it may run");
	let hooks = project.root().join(".git/hooks");
	fs::create_dir_all(&hooks).expect("made");
	fs::copy(&hook, hooks.join("post-index-change")).expect("copied");
	let hook = hook.to_str().expect("a text");
	git(&project.root(), &["config", "core.fsmonitor", hook]);
	let _ = fs::remove_file(&ran);
	project.finish(&begun);
	assert!(!begun.copy().join("out/y").exists());
	// In their own worktree it is theirs to say what runs.
	let ran = fs::read_to_string(ran).unwrap_or_default();
	assert!(!ran.contains(COPIES), "{ran}");
}

/// Several sessions start reviews at once, and each looks at every copy.
#[test]
fn starts_at_once_take_no_tracked_file() {
	let project = building();
	let staged = json!({"scope": "staged"});
	let over: Vec<Begun> = (0..4)
		.map(|_| {
			let begun = project.begin(staged.clone());
			project.finish(&begun);
			begun
		})
		.collect();
	for _ in 0..3 {
		std::thread::scope(|scope| {
			for _ in 0..4 {
				scope.spawn(|| project.begin(staged.clone()));
			}
		});
	}
	for begun in over {
		assert!(begun.copy().join("out/kept").is_file());
	}
}

/// What git was stopped at once does not stand in the way for good.
#[test]
fn a_lock_left_behind_does_not_matter() {
	let project = building();
	let begun = project.begin(json!({"scope": "staged"}));
	build(&begun.copy());
	let beside = begun.copy().with_file_name("index.lock");
	fs::write(beside, "").expect("written");
	project.finish(&begun);
	assert!(!begun.copy().join("out/y").exists());
}

/// Where one file cannot go, the others in its folder may be gone, and nobody
/// is told that nothing was removed.
#[cfg(unix)]
#[test]
fn what_went_in_part_is_told() {
	use std::os::unix::fs::PermissionsExt;
	let project = building();
	let begun = project.begin(json!({"scope": "staged"}));
	let deep = begun.copy().join("out/deep");
	fs::create_dir_all(deep.join("fixed")).expect("made");
	fs::write(deep.join("fixed/x"), [0; 10]).expect("written");
	let mode = |mode| {
		let mode = fs::Permissions::from_mode(mode);
		fs::set_permissions(deep.join("fixed"), mode).expect("it is set");
	};
	mode(0o555);
	// Whichever of them the system names first, one goes before or after it.
	for name in ["a", "z"] {
		fs::write(deep.join(name), [0; 2500]).expect("written");
	}
	let ended = project.finish(&begun);
	let is_there = |name: &str| u64::from(deep.join(name).exists());
	let gone = 5000 - 2500 * (is_there("a") + is_there("z"));
	mode(0o755);
	let removed = &ended["holds"]["removed"];
	assert_eq!(removed["bytes"], gone, "{removed}");
	let words = ended["holds"]["words"].as_str().expect("words");
	assert!(words.contains("out/deep/: "), "{words}");
	assert_eq!(words.contains("nothing was removed"), gone == 0, "{words}");
}

/// Git may read a name from a Mac's disk otherwise than it is tracked.
#[cfg(target_os = "macos")]
#[test]
fn a_name_in_either_form_of_unicode_stays() {
	let project = building();
	let root = project.root();
	git(&root, &["config", "core.precomposeunicode", "false"]);
	for name in ["cafe\u{301}", "th\u{e9}"] {
		project.write(&format!("a project/{name}/k.log"), "1");
		git(&root, &["add", "-f", &format!("{name}/k.log")]);
	}
	for is_composed in ["true", "false"] {
		git(&root, &["config", "core.precomposeunicode", is_composed]);
		let begun = project.begin(json!({"scope": "staged"}));
		build(&begun.copy());
		project.finish(&begun);
		assert!(!begun.copy().join("out/y").exists());
		for name in ["cafe\u{301}", "th\u{e9}"] {
			let kept = begun.copy().join(name).join("k.log");
			assert!(kept.is_file(), "{name}, {is_composed}");
		}
	}
}

/// It is only told, so a review is not lost over it.
#[test]
fn a_run_with_an_odd_size_is_still_read() {
	let project = building();
	let begun = project.begin(json!({"scope": "staged"}));
	let mut kept: Value =
		serde_json::from_str(&begun.kept("run.json")).expect("JSON");
	kept["holds"] = json!({"words": "x"});
	let read = facts(&kept.to_string()).expect("it is read");
	assert_eq!(read.holds, None);
}

/// A start looks at the copies of every project, and waits for none of them.
#[test]
fn a_start_waits_for_no_other_review() {
	let project = building();
	let staged = json!({"scope": "staged"});
	let over = project.begin(staged.clone());
	project.finish(&over);
	build(&over.copy());
	let lock = fs::File::options()
		.write(true)
		.open(over.run().join("lock"))
		.expect("there is one");
	lock.lock().expect("it is held");
	let (tell, told) = std::sync::mpsc::channel();
	std::thread::scope(|scope| {
		scope.spawn(|| {
			project.begin(staged.clone());
			tell.send(()).expect("somebody waits");
		});
		let begun = told.recv_timeout(Duration::from_secs(20));
		// Else a start that waits would have the test wait for good.
		lock.unlock().expect("it is let go");
		begun.expect("it began while the other was held");
	});
	assert!(over.copy().join("out/y").exists(), "somebody was at it");
	project.begin(staged);
	assert!(!over.copy().join("out/y").exists());
}

/// On a disk that minds no case, two tracked folders may be one, and git finds
/// that out only where it is set to.
#[test]
fn folders_that_differ_by_case_keep_what_is_tracked() {
	let project = building();
	let root = project.root();
	git(&root, &["config", "core.ignorecase", "false"]);
	let object = project.id("HEAD:src/a.py");
	for name in ["Lib/A2.txt", "lib/k.log"] {
		let entry = format!("100644,{object},{name}");
		git(&root, &["update-index", "--add", "--cacheinfo", &entry]);
	}
	let begun = project.begin(json!({"scope": "staged"}));
	build(&begun.copy());
	project.finish(&begun);
	assert!(begun.copy().join("lib/k.log").is_file());
	assert!(!begun.copy().join("out/y").exists());
}
