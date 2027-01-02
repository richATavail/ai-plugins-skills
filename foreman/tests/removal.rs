//! Deleting what a free worktree takes, and leaving every other one alone.

mod common;

use std::{
	fs,
	path::{Path, PathBuf},
};

use common::{Ground, commit, git};
use foreman::{
	project::written,
	store::Store,
	worktrees::removal::{self, Removal, What},
};
use serde_json::{Value, json};

/// Both that can go.
const BOTH: [What; 2] = [What::Builds, What::Whole];

/// A project with a free worktree, in which are a build folder and a file that
/// git leaves out.
struct Project {
	/// It.
	ground: Ground,
	/// The worktree.
	tree: PathBuf,
}

/// Makes a build folder as Cargo does.
fn build(folder: &Path) {
	let target = folder.join("target");
	fs::create_dir_all(target.join("debug")).expect("it is made");
	fs::write(target.join("CACHEDIR.TAG"), "").expect("it is written");
	fs::write(target.join("debug/big"), vec![7; 1 << 20]).expect("written");
}

impl Project {
	/// Makes it.
	fn new() -> Self {
		let ground = Ground::new();
		commit(&ground.root, ".gitignore", "target/\n.env\nkeep/\nout/\n");
		let tree = ground.worktree("spare");
		build(&tree);
		fs::write(tree.join(".env"), "KEY=1").expect("it is written");
		Self { ground, tree }
	}

	/// Its home folder.
	fn home(&self) -> PathBuf {
		self.ground.folder.join("home")
	}

	/// What the person would be asked, or why nothing goes.
	fn prepare(&self, folder: &Path, what: What) -> Result<Removal, String> {
		let store = self.ground.store();
		let folder = written(folder);
		let of = (&*folder, what);
		let project = self.ground.project();
		removal::prepare(store.read(), &self.home(), &project, of)
			.map_err(|why| why.to_string())
	}

	/// Does it, as after a yes.
	fn run(&self, removal: &Removal) -> Result<String, String> {
		let done = removal.run(&self.home(), &self.ground.record());
		done.map_err(|why| why.to_string())
	}

	/// Calls a tool as the session that coordinates.
	fn tool(&self, tool: &str, input: &Value) {
		let asked = json!({"session": "one", "folder": self.ground.root,
			"tokens": 1, "window": 1000, "tool": tool, "input": input});
		foreman::ask::answer(&self.home(), "tool", &asked)
			.expect("it is answered");
	}

	/// Whether all is there still.
	fn is_whole(&self) -> bool {
		self.tree.join("target/debug/big").exists()
			&& self.tree.join(".env").exists()
			&& self.tree.join("first.txt").exists()
	}
}

#[test]
fn the_build_folders_go_and_the_rest_stays() {
	let it = Project::new();
	let asked = it.prepare(&it.tree, What::Builds).expect("it is free");
	let question = asked.question();
	assert!(question.contains("target ("), "{question}");
	assert!(!question.contains(".env"), "{question}");
	assert!(it.is_whole(), "to ask changes nothing");
	it.run(&asked).expect("it is deleted");
	assert!(!it.tree.join("target").exists());
	assert!(it.tree.join(".env").exists());
	assert_eq!(git(&it.tree, &["status", "--porcelain"]), "");
	// And it can be looked back on.
	let store = Store::open(&it.ground.record()).expect("it opens");
	let noted: String = store
		.read()
		.query_row(
			"SELECT detail FROM happened WHERE what = 'deleted'",
			[],
			|row| row.get(0),
		)
		.expect("it is noted");
	assert!(noted.contains("by the person"), "{noted}");
	let why = it
		.prepare(&it.tree, What::Builds)
		.expect_err("none is left");
	assert!(why.contains("no build folder"), "{why}");
}

#[test]
fn a_worktree_goes_and_its_branch_stays() {
	let it = Project::new();
	let asked = it.prepare(&it.tree, What::Whole).expect("it is free");
	let question = asked.question();
	assert!(question.contains("NO copy of these"), "{question}");
	assert!(question.contains(": .env."), "no build folder: {question}");
	assert!(question.contains("Its branch spare stays"), "{question}");
	it.run(&asked).expect("it is removed");
	assert!(!it.tree.exists());
	git(&it.ground.root, &["rev-parse", "--verify", "spare"]);
	let listed = git(&it.ground.root, &["worktree", "list"]);
	assert!(!listed.contains("spare"), "{listed}");
}

/// What makes a worktree one that is not free.
type Taking = fn(&Project);

/// Every way in which one is not free, with what is said of it.
const TAKEN: [(Taking, &str); 6] = [
	(
		|it| {
			fs::write(it.tree.join("half.txt"), "x").expect("written");
		},
		"1 file not committed",
	),
	(
		|it| {
			commit(&it.tree, "own.txt", "x");
		},
		"1 commit not landed",
	),
	(
		|it| {
			let tree = written(&it.tree);
			git(&it.ground.root, &["worktree", "lock", &tree]);
		},
		"locked",
	),
	(
		|it| {
			it.tool(
				"piece",
				&json!({"action": "start", "name": "Login", "kind": "code",
					"branch": "spare", "worktree": it.tree}),
			);
		},
		"Login",
	),
	(
		|it| {
			let sessions = it.home().join(".claude/sessions");
			fs::create_dir_all(&sessions).expect("it is made");
			let text = json!({"pid": std::process::id(), "cwd": it.tree});
			fs::write(sessions.join("1.json"), text.to_string())
				.expect("it is written");
		},
		"a Claude session",
	),
	// Its files are sent from there once it is its turn.
	(
		|it| {
			let mut store = it.ground.store();
			let write = store.write().expect("it writes");
			write
				.execute(
					"INSERT INTO jobs (project, kind, command, folder, host,
						expects, is_alone, most_seconds, asked_at)
					 VALUES ('p', 'build', 'x', ?1, 'windows', 1, 0, 1, 1)",
					[written(&it.tree)],
				)
				.expect("it is there");
			write.commit().expect("it is kept");
		},
		"job build",
	),
];

#[test]
fn nothing_goes_of_one_that_is_not_free() {
	for (take, says) in TAKEN {
		for what in BOTH {
			let it = Project::new();
			take(&it);
			let why = it.prepare(&it.tree, what).expect_err("it is taken");
			assert!(why.contains(says), "{says}: {why}");
			assert!(it.is_whole());
		}
	}
	let it = Project::new();
	build(&it.ground.root);
	for what in BOTH {
		let why = it.prepare(&it.ground.root, what).expect_err("it is main");
		assert!(why.contains("main checkout"), "{why}");
		let other = it.ground.folder.join("home");
		let why = it.prepare(&other, what).expect_err("it is none");
		assert!(why.contains("no worktree"), "{why}");
	}
}

#[test]
fn nothing_goes_of_one_that_was_taken_between_the_question_and_the_yes() {
	for (take, says) in TAKEN {
		for what in BOTH {
			let it = Project::new();
			let asked = it.prepare(&it.tree, what).expect("it is free");
			take(&it);
			let why = it.run(&asked).expect_err("it is taken");
			assert!(why.contains(says), "{says}: {why}");
			assert!(it.is_whole(), "{says}");
		}
	}
	// Free still, and not what the question was about.
	for what in BOTH {
		let it = Project::new();
		let asked = it.prepare(&it.tree, what).expect("it is free");
		commit(&it.ground.root, "next.txt", "x");
		git(&it.tree, &["merge", "-q", "--ff-only", "main"]);
		let why = it.run(&asked).expect_err("it has moved");
		assert!(why.contains("another commit"), "{why}");
		assert!(it.is_whole());
	}
	let it = Project::new();
	let asked = it.prepare(&it.tree, What::Whole).expect("it is free");
	fs::create_dir(it.tree.join("keep")).expect("it is made");
	fs::write(it.tree.join("keep/data"), "x").expect("it is written");
	let why = it.run(&asked).expect_err("there is more in it");
	assert!(why.contains("keep"), "{why}");
	assert!(it.is_whole());
}

/// git says nothing of what is in a folder that it leaves out.
#[test]
fn a_repository_or_worktree_within_is_not_deleted_with_it() {
	let it = Project::new();
	let own = it.tree.join("keep/own");
	fs::create_dir_all(&own).expect("it is made");
	git(&own, &["init", "-q", "--template="]);
	let why = it.prepare(&it.tree, What::Whole).expect_err("it is held");
	assert!(why.contains("repository of its own"), "{why}");
	fs::remove_dir_all(it.tree.join("keep")).expect("it goes");

	let inner = written(&it.tree.join("target/inner"));
	git(
		&it.ground.root,
		&["worktree", "add", "-q", "-b", "in", &inner],
	);
	for what in BOTH {
		let why = it.prepare(&it.tree, what).expect_err("it is held");
		assert!(why.contains("another worktree"), "{why}");
	}
	assert!(it.is_whole() && Path::new(&inner).join("first.txt").exists());
}

/// An environment of Python can hold a clone that somebody works in, and so can
/// any folder that a build made.
#[test]
fn a_repository_in_a_build_folder_stays_while_it_has_work() {
	for name in [".venv", "target"] {
		let it = Project::new();
		let ignored = format!("target/\n.env\n{name}/\n");
		commit(&it.ground.root, ".gitignore", &ignored);
		git(&it.tree, &["merge", "-q", "--ff-only", "main"]);
		let built = it.tree.join(name);
		fs::create_dir_all(built.join("src")).expect("it is made");
		if name == ".venv" {
			fs::write(built.join("pyvenv.cfg"), "").expect("it is written");
		}
		// A clone without anything of its own: a build fetches it again.
		let from = it.ground.folder.join("package");
		fs::create_dir(&from).expect("it is made");
		git(&from, &["init", "-q", "-b", "main", "--template="]);
		commit(&from, "code.txt", "x");
		let own = built.join("src/package");
		let (from, to) = (written(&from), written(&own));
		git(&it.tree, &["clone", "-q", &from, &to]);
		it.prepare(&it.tree, What::Builds).expect("it is no work");
		let asked = it.prepare(&it.tree, What::Whole).expect("no work");

		fs::write(own.join("mine.txt"), "work").expect("it is written");
		for what in BOTH {
			let why = it.prepare(&it.tree, what).expect_err("it is work");
			assert!(why.contains("repository of its own"), "{name}: {why}");
		}
		let why = it.run(&asked).expect_err("it came meanwhile");
		assert!(why.contains("repository of its own"), "{name}: {why}");
		git(&own, &["add", "-A"]);
		git(&own, &["commit", "-q", "-m", "mine"]);
		for what in BOTH {
			it.prepare(&it.tree, what).expect_err("it is a commit");
		}
		assert!(own.join("mine.txt").exists());
	}
}

/// What only the settings call a build folder can hold anything, so it is
/// named; and a project's file, which comes with a clone, has no say in it.
#[test]
fn a_folder_that_only_the_settings_name_is_told() {
	let it = Project::new();
	let kept = it.tree.join("keep");
	fs::create_dir(&kept).expect("it is made");
	fs::write(kept.join("results.db"), "x").expect("it is written");
	let names = "[worktrees]\nbuild_folders = [\"keep\"]\n";
	let shared = it.ground.root.join(".claude");
	fs::create_dir_all(&shared).expect("it is made");
	fs::write(shared.join("foreman.toml"), names).expect("it is written");
	let asked = it.prepare(&it.tree, What::Builds).expect("it is free");
	assert!(!asked.question().contains("keep"), "{}", asked.question());

	let own = it.home().join(".claude/foreman.toml");
	fs::write(own, names).expect("it is written");
	let question = it.prepare(&it.tree, What::Builds).expect("free").question();
	assert!(question.contains("Only by your settings"), "{question}");
	let question = it.prepare(&it.tree, What::Whole).expect("free").question();
	let (_, lost) = question.split_once("NO copy").expect("it is said");
	assert!(lost.contains("keep") && lost.contains(".env"), "{question}");
	assert!(!lost.contains("target"), "{question}");
}

/// An environment that was made in a folder with other things does not make them
/// a build's.
#[test]
fn an_environment_among_other_files_is_no_build_folder() {
	let it = Project::new();
	let kept = it.tree.join("keep");
	fs::create_dir(&kept).expect("it is made");
	fs::write(kept.join("pyvenv.cfg"), "").expect("it is written");
	fs::write(kept.join("notes.md"), "work").expect("it is written");
	let question = it.prepare(&it.tree, What::Builds).expect("free").question();
	assert!(!question.contains("keep"), "{question}");
}

/// git says nothing of an edited file that it was told to pass over.
#[test]
fn an_edit_that_git_passes_over_is_work() {
	for flag in ["--skip-worktree", "--assume-unchanged"] {
		let it = Project::new();
		git(&it.tree, &["update-index", flag, "first.txt"]);
		let asked = it.prepare(&it.tree, What::Whole).expect("unchanged");
		fs::write(it.tree.join("first.txt"), "mine").expect("it is written");
		for what in BOTH {
			let why = it.prepare(&it.tree, what).expect_err("it is work");
			assert!(why.contains("told to pass over"), "{flag}: {why}");
		}
		it.run(&asked).expect_err("it was edited meanwhile");
		assert!(it.is_whole());
	}
}

#[test]
fn what_git_keeps_in_a_build_folder_stays() {
	let it = Project::new();
	fs::write(it.ground.root.join("made.txt"), "x").expect("it is written");
	let own = it.ground.root.join("target");
	fs::create_dir(&own).expect("it is made");
	fs::write(own.join("notes"), "work").expect("it is written");
	git(&it.ground.root, &["add", "-f", "target/notes"]);
	git(&it.ground.root, &["commit", "-q", "-m", "notes"]);
	git(&it.tree, &["merge", "-q", "--ff-only", "main"]);
	let why = it.prepare(&it.tree, What::Builds).expect_err("it is kept");
	assert!(why.contains("no build folder"), "{why}");
	assert!(it.tree.join("target/notes").exists());
}

/// A commit that only the worktree knows is lost with it, also where the record
/// says that its work landed.
#[test]
fn a_commit_that_no_branch_has_is_not_left_behind() {
	let it = Project::new();
	it.tool(
		"piece",
		&json!({"action": "start", "name": "Login", "kind": "code",
			"branch": "spare", "worktree": it.tree}),
	);
	commit(&it.tree, "login.txt", "x");
	it.tool("state", &json!({}));
	git(&it.ground.root, &["merge", "-q", "--squash", "spare"]);
	git(&it.ground.root, &["commit", "-q", "-m", "all of it"]);
	let landed = git(&it.ground.root, &["rev-parse", "HEAD"]);
	it.tool(
		"piece",
		&json!({"action": "landed", "piece": "W-01", "commit": landed}),
	);
	it.prepare(&it.tree, What::Whole)
		.expect("its branch has it");
	git(&it.tree, &["checkout", "-q", "--detach"]);
	git(&it.ground.root, &["branch", "-q", "-D", "spare"]);
	let why = it.prepare(&it.tree, What::Whole).expect_err("it is alone");
	assert!(why.contains("no branch has"), "{why}");
	it.prepare(&it.tree, What::Builds)
		.expect("they are no work");
}

/// What a link leads to is not in the worktree.
#[cfg(unix)]
#[test]
fn no_link_is_followed() {
	use std::os::unix::fs::symlink;
	let it = Project::new();
	let outside = it.ground.folder.join("outside");
	build(&outside);
	symlink(&outside, it.tree.join("target/debug/link")).expect("linked");
	let asked = it.prepare(&it.tree, What::Builds).expect("it is free");
	it.run(&asked).expect("it is deleted");
	assert!(!it.tree.join("target").exists());
	assert!(outside.join("target/debug/big").exists());

	// Put in the place of the folder between the question and the yes.
	build(&it.tree);
	let asked = it.prepare(&it.tree, What::Builds).expect("it is free");
	fs::remove_dir_all(it.tree.join("target")).expect("it goes");
	symlink(outside.join("target"), it.tree.join("target")).expect("linked");
	it.run(&asked).expect_err("it is another now");
	assert!(outside.join("target/debug/big").exists());
}

/// The question names the programs that are in the worktree, and another that
/// comes after it stops the deleting.
#[cfg(unix)]
#[test]
fn the_programs_in_it_are_named() {
	let it = Project::new();
	let start = || {
		std::process::Command::new("sleep")
			.arg("60")
			.current_dir(&it.tree)
			.spawn()
			.expect("it starts")
	};
	let mut first = start();
	let asked = it.prepare(&it.tree, What::Builds).expect("it is free");
	let mut second = start();
	let done = it.run(&asked);
	for program in [&mut first, &mut second] {
		program.kill().expect("it is ended");
		program.wait().expect("it has ended");
	}
	let question = asked.question();
	assert!(
		question.contains("At work in it now: sleep ("),
		"{question}"
	);
	let why = done.expect_err("another has come");
	assert!(why.contains("sleep ("), "{why}");
	assert!(it.is_whole());
}
