//! The project's worktrees: how each stands, and how large it is.

mod common;

use std::{
	cell::Cell,
	fs,
	path::{Path, PathBuf},
};

use common::{Ground, commit, git};
use foreman::{
	project::written,
	text::Moment,
	worktrees::{self, Standing, Tree, size},
};
use serde_json::{Value, json};

/// A project whose pieces are made by the tool.
struct Project(Ground);

impl Project {
	/// Its home folder.
	fn home(&self) -> PathBuf {
		self.0.folder.join("home")
	}

	/// Calls a tool as the session that coordinates.
	fn tool(&self, tool: &str, input: &Value) -> String {
		let asked = json!({"session": "one", "folder": self.0.root,
			"tokens": 1, "window": 1000, "tool": tool, "input": input});
		let said = foreman::ask::answer(&self.home(), "tool", &asked);
		said.expect("it is answered").to_string()
	}

	/// A piece with a worktree and a commit of its own.
	fn piece(&self, branch: &str) -> PathBuf {
		let folder = self.0.worktree(branch);
		self.tool(
			"piece",
			&json!({"action": "start", "name": branch, "branch": branch,
				"kind": "code", "worktree": folder}),
		);
		commit(&folder, &format!("{branch}.txt"), "new\n");
		folder
	}

	/// What there is.
	fn look(&self) -> Vec<Tree> {
		let store = self.0.store();
		worktrees::look(store.read(), &self.home(), &self.0.project())
			.expect("it is looked at")
	}

	/// How the worktree in this folder stands, and why.
	fn stands(&self, folder: &Path) -> (Standing, String, String) {
		let all = self.look();
		let name = written(folder);
		let its = all.iter().find(|it| it.folder == name);
		let its = its.unwrap_or_else(|| panic!("{name} is not in {all:#?}"));
		(its.standing, its.whose.join(", "), its.why.join(", "))
	}
}

#[test]
fn a_worktree_is_free_once_its_work_landed() {
	let it = Project(Ground::new());
	let login = it.piece("login");
	let (standing, whose, _) = it.stands(&login);
	assert_eq!(standing, Standing::InUse);
	assert!(whose.contains("login"), "{whose}");
	assert_eq!(it.stands(&it.0.root).0, Standing::Main);

	git(
		&it.0.root,
		&["merge", "-q", "--no-ff", "-m", "bring", "login"],
	);
	it.tool("state", &json!({}));
	let (standing, whose, why) = it.stands(&login);
	assert_eq!((standing, &*why), (Standing::Free, ""));
	assert!(whose.contains("login"), "whose it was: {whose}");

	// A file that nobody committed is work, and one of a build tool's is not.
	fs::write(login.join("half.txt"), "half").expect("it is written");
	let (standing, _, why) = it.stands(&login);
	assert_eq!(standing, Standing::HasWork);
	assert_eq!(why, "1 file not committed");
	fs::remove_file(login.join("half.txt")).expect("it goes");
	fs::create_dir(login.join("target")).expect("it is made");
	fs::write(login.join("target/CACHEDIR.TAG"), "").expect("it is written");
	assert_eq!(it.stands(&login).0, Standing::Free);
}

/// The commits of a squash are nowhere in the main branch, and it is known from
/// the record that they landed; but not one that came after.
#[test]
fn what_a_squash_brought_has_landed() {
	let it = Project(Ground::new());
	let login = it.piece("login");
	it.tool("state", &json!({}));
	git(&it.0.root, &["merge", "-q", "--squash", "login"]);
	git(&it.0.root, &["commit", "-q", "-m", "all of login"]);
	let landed = git(&it.0.root, &["rev-parse", "HEAD"]);
	it.tool(
		"piece",
		&json!({"action": "landed", "piece": "W-01", "commit": landed}),
	);
	assert_eq!(it.stands(&login).0, Standing::Free);
	commit(&login, "after.txt", "more\n");
	let (standing, _, why) = it.stands(&login);
	assert_eq!(standing, Standing::HasWork);
	assert!(why.contains("not landed"), "{why}");
}

#[test]
fn one_without_a_piece_is_judged_by_git_and_who_is_there() {
	let it = Project(Ground::new());
	let spare = it.0.worktree("spare");
	assert_eq!(it.stands(&spare).0, Standing::Free);
	// A detached commit is in no branch at all.
	git(&spare, &["checkout", "-q", "--detach"]);
	assert_eq!(it.stands(&spare).0, Standing::Free);
	commit(&spare, "lost.txt", "lost\n");
	let (standing, _, why) = it.stands(&spare);
	assert_eq!(
		(standing, &*why),
		(Standing::HasWork, "1 commit not landed")
	);

	let kept = it.0.worktree("kept");
	git(&it.0.root, &["worktree", "lock", written(&kept).as_str()]);
	assert_eq!(it.stands(&kept).0, Standing::InUse);

	// A session that runs in a folder of it, and one that ended.
	let sat_in = it.0.worktree("sat-in");
	let inner = sat_in.join("inner");
	fs::create_dir(&inner).expect("it is made");
	let sessions = it.home().join(".claude/sessions");
	fs::create_dir_all(&sessions).expect("it is made");
	let says = |pid: u32| {
		let text = json!({"pid": pid, "cwd": inner}).to_string();
		fs::write(sessions.join("1.json"), text).expect("it is written");
	};
	says(u32::MAX - 7);
	assert_eq!(it.stands(&sat_in).0, Standing::Free);
	says(std::process::id());
	let (standing, whose, _) = it.stands(&sat_in);
	assert_eq!(standing, Standing::InUse);
	assert_eq!(whose, "a Claude session");
	assert_eq!(it.stands(&it.0.root).0, Standing::Main);

	let gone = it.0.worktree("gone");
	let name = written(&gone);
	fs::remove_dir_all(&gone).expect("it goes");
	let all = it.look();
	let its = all
		.iter()
		.find(|it| it.folder == name)
		.expect("it is listed");
	assert_eq!(its.standing, Standing::Gone);
}

#[test]
fn a_rebase_that_stopped_is_work() {
	let it = Project(Ground::new());
	let spare = it.0.worktree("spare");
	let own = git(&spare, &["rev-parse", "--absolute-git-dir"]);
	fs::create_dir(Path::new(&own).join("rebase-merge")).expect("it is made");
	let (standing, _, why) = it.stands(&spare);
	assert_eq!(standing, Standing::HasWork);
	assert_eq!(why, "a rebase is under way");
}

/// A file of so many bytes, with the folders above it.
fn file(folder: &Path, name: &str, bytes: usize) {
	let path = folder.join(name);
	let above = path.parent().expect("it is in a folder");
	fs::create_dir_all(above).expect("it is made");
	fs::write(path, vec![7; bytes]).expect("it is written");
}

#[test]
fn only_what_a_build_tool_made_and_git_leaves_out_is_a_build_folder() {
	let ground = Ground::new();
	let root = &ground.root;
	let ignored = "target/\nnode_modules/\nout/\nbuild/\ncopy/\n";
	commit(root, ".gitignore", ignored);
	const MB: usize = 1 << 20;
	file(root, "target/debug/big", 3 * MB);
	file(root, "target/CACHEDIR.TAG", 1);
	// Within one that is counted already.
	file(root, "target/inner/CACHEDIR.TAG", 1);
	file(root, "web/package.json", 1);
	file(root, "web/node_modules/a/index", 2 * MB);
	// Marked, and git would keep it.
	file(root, "kept/CACHEDIR.TAG", 1);
	file(root, "kept/work", MB);
	// Left out by git, and nothing says that a tool made it.
	file(root, "build/work", MB);
	file(root, "out/work", MB);
	file(root, "copy/own/file", 5 * MB);
	let count = |named: &[String]| {
		let others = [root.join("copy/own")];
		let now = Moment::now();
		size::count(root, &others, named, now, &|| true).expect("it is counted")
	};
	let names = |size: &size::Size| -> Vec<String> {
		size.builds.iter().map(|it| it.name.clone()).collect()
	};
	let size = count(&[]);
	assert_eq!(names(&size), ["target", "web/node_modules"]);
	let mb = |bytes: u64| bytes >> 20;
	assert_eq!(mb(size.built()), 5);
	assert_eq!(mb(size.all), 8, "without the worktree within");
	let size = count(&["out".to_owned()]);
	assert_eq!(names(&size), ["target", "web/node_modules", "out"]);

	// Once nobody wants it, it ends.
	let asked = Cell::new(0);
	let is_wanted = || {
		asked.set(asked.get() + 1);
		asked.get() < 3
	};
	let size = size::count(root, &[], &[], Moment::now(), &is_wanted);
	assert_eq!((size, asked.get()), (None, 3));
}

/// Cargo gives one file several names, and the disk holds it once.
#[cfg(unix)]
#[test]
fn a_file_with_two_names_counts_once() {
	let ground = Ground::new();
	let root = &ground.root;
	file(root, "one", 4 << 20);
	fs::hard_link(root.join("one"), root.join("two")).expect("it is linked");
	let size = size::count(root, &[], &[], Moment::now(), &|| true);
	assert_eq!(size.expect("it is counted").all >> 20, 4);
}

/// An agent hears of them only when it asks, and nothing is counted unless it
/// says so.
#[test]
fn an_agent_asks_for_them_and_for_their_sizes() {
	let it = Project(Ground::new());
	let login = it.piece("login");
	let spare = it.0.worktree("spare");
	let page = it.tool("state", &json!({}));
	assert!(!page.contains("worktrees"), "{page}");
	assert!(!page.contains(&written(&spare)), "{page}");

	let said = it.tool("state", &json!({"only": "worktrees"}));
	assert!(said.contains("2 worktrees beside"), "{said}");
	assert!(said.contains(&written(&login)), "{said}");
	assert!(said.contains("3 sizes not counted"), "{said}");
	let sizes = it.home().join(".claude/foreman/sizes.json");
	assert!(!sizes.exists(), "nothing is counted by itself");

	let asked = json!({"only": "worktrees", "measure": true});
	let said = it.tool("state", &asked);
	assert!(said.contains("build folders, counted"), "{said}");
	assert!(!said.contains("not counted in"), "{said}");
	assert!(sizes.exists());
	// It is not counted again so soon.
	let before = fs::read(&sizes).expect("it reads");
	it.tool("state", &asked);
	assert_eq!(fs::read(&sizes).expect("it reads"), before);
	let bad = json!({"session": "one", "folder": it.0.root, "tokens": 1,
		"window": 1000, "tool": "state", "input": {"only": "trees"}});
	let bad = foreman::ask::answer(&it.home(), "tool", &bad);
	assert!(bad.is_err() || bad.expect("said").to_string().contains("only is"));
}

/// A job for another computer needs the folder until its code was sent from
/// there, and no longer. One that runs here needs it to its end, whatever name
/// it was given.
#[test]
fn a_job_needs_its_folder_while_it_reads_from_there() {
	let it = Project(Ground::new());
	let spare = it.0.worktree("spare");
	let mut store = it.0.store();
	for (case, host, began, process, token, standing) in [
		(
			"waits for it",
			"ci",
			"NULL",
			"NULL",
			"NULL",
			Standing::InUse,
		),
		("is being sent", "ci", "1", "NULL", "NULL", Standing::InUse),
		("was sent", "ci", "1", "NULL", "'t'", Standing::Free),
		("waits here", "", "NULL", "NULL", "NULL", Standing::InUse),
		("runs here", "ci", "1", "'x'", "NULL", Standing::InUse),
	] {
		let write = store.write().expect("it writes");
		write
			.execute_batch(&format!(
				"DELETE FROM jobs;
				 INSERT INTO jobs (project, kind, command, folder, host,
					expects, is_alone, most_seconds, asked_at, began_at, process,
					token)
				 VALUES ('p', 'build', 'x', '{}', '{host}', 1, 0, 1, 1, {began},
					{process}, {token})",
				written(&spare)
			))
			.expect("it is there");
		write.commit().expect("it is kept");
		let (stands, whose, _) = it.stands(&spare);
		assert_eq!(stands, standing, "{case}");
		let is_named = whose.contains("job build");
		assert_eq!(is_named, standing == Standing::InUse, "{case}: {whose}");
	}
}
