//! What the tests share: a home of their own, and a project in it.
#![allow(dead_code, reason = "each test file uses some of it")]

use std::{
	fs,
	path::{Path, PathBuf},
	process::Command,
};

use foreman::store::Store;
use tempfile::TempDir;

/// A folder that is gone once the test is over, with a repository in it.
pub struct Ground {
	/// Keeps the folder.
	_held: TempDir,
	/// The folder, its links resolved.
	pub folder: PathBuf,
	/// The repository's main checkout.
	pub root: PathBuf,
}

/// Runs git in a folder as somebody else, and gives what it printed.
pub fn git(folder: &Path, arguments: &[&str]) -> String {
	let none = if cfg!(windows) { "NUL" } else { "/dev/null" };
	let ran = Command::new("git")
		.current_dir(folder)
		.args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"])
		.args(["-c", "core.autocrlf=false", "-c", "commit.gpgsign=false"])
		.args(arguments)
		.env("GIT_CONFIG_GLOBAL", none)
		.env("GIT_CONFIG_NOSYSTEM", "1")
		.output()
		.expect("git runs");
	assert!(
		ran.status.success(),
		"git {arguments:?}: {}",
		String::from_utf8_lossy(&ran.stderr)
	);
	String::from_utf8_lossy(&ran.stdout).trim_end().to_owned()
}

/// Writes a file, commits it, and gives the commit.
pub fn commit(folder: &Path, file: &str, text: &str) -> String {
	fs::write(folder.join(file), text).expect("the file is written");
	git(folder, &["add", "-A"]);
	git(folder, &["commit", "-q", "-m", &format!("change {file}")]);
	git(folder, &["rev-parse", "HEAD"])
}

/// Makes a ledger in this home folder whose form this program does not know.
pub fn ledger_of_other_form(home: &Path) {
	let database = foreman::link::ledger::database(home);
	drop(ledger_pane::store::Ledger::open(&database).expect("it is made"));
	rusqlite::Connection::open(&database)
		.and_then(|raw| {
			raw.execute_batch(
				"PRAGMA user_version = 99;
				 UPDATE compatibility SET oldest_reader = 99;",
			)
		})
		.expect("its form can be changed");
}

/// Has this very test stand for the Claude Code of a session, which was last
/// heard an hour ago.
pub fn unheard(home: &Path, store: &mut Store, session: &str) {
	let folder = home.join(".claude/sessions");
	fs::create_dir_all(&folder).expect("it is made");
	let own = std::process::id();
	let now = std::time::UNIX_EPOCH.elapsed().expect("it is after 1970");
	let text = serde_json::json!({"pid": own, "sessionId": session,
		"startedAt": u64::try_from(now.as_millis()).expect("it fits")});
	fs::write(folder.join(format!("{own}.json")), text.to_string())
		.expect("it is written");
	let write = store.write().expect("it writes");
	write
		.execute(
			"UPDATE sessions SET seen_at = seen_at - 3600000 WHERE id = ?1",
			[session],
		)
		.expect("it is set back");
	write.commit().expect("it is kept");
}

/// Has a job not wait for what else runs on this computer.
pub const ALONE: &str = "[machine]\nwait_minutes = 0\n";

impl Ground {
	/// A repository with one commit on `main`, in a folder whose name has a
	/// space and a letter outside ASCII.
	pub fn new() -> Self {
		let held = tempfile::Builder::new()
			.prefix("a ground é ")
			.tempdir()
			.expect("a folder is made");
		let folder = fs::canonicalize(held.path()).expect("it is there");
		// As git prints it, without what Windows puts before a resolved path.
		let folder = PathBuf::from(foreman::project::written(&folder));
		let root = folder.join("app");
		fs::create_dir(&root).expect("the repository's folder is made");
		git(&root, &["init", "-q", "-b", "main", "--template="]);
		commit(&root, "first.txt", "1\n");
		// What else runs on this computer must not decide how a test goes.
		let own = folder.join("home/.claude");
		fs::create_dir_all(&own).expect("the settings' folder is made");
		fs::write(own.join("foreman.toml"), ALONE).expect("they are written");
		Self {
			_held: held,
			folder,
			root,
		}
	}

	/// A worktree beside the main checkout, on a new branch.
	pub fn worktree(&self, branch: &str) -> PathBuf {
		let folder = self.folder.join(format!("tree {branch}"));
		let path = folder.to_str().expect("it is text");
		git(&self.root, &["worktree", "add", "-q", "-b", branch, path]);
		folder
	}

	/// The project, as the record names it.
	pub fn project(&self) -> String {
		foreman::project::of(&self.root).expect("it is a project")
	}

	/// The record's file.
	pub fn record(&self) -> PathBuf {
		foreman::ask::record(&self.folder.join("home"))
	}

	/// Has the record be of schema 99, as a newer foreman leaves it. `oldest` is
	/// the oldest schema whose programs may go on with it: with 99 this one is
	/// refused.
	pub fn is_newer(&self, oldest: i64) {
		drop(self.store());
		let raw = rusqlite::Connection::open(self.record()).expect("it opens");
		raw.pragma_update(None, "user_version", 99)
			.expect("it is set");
		raw.pragma_update(None, "application_id", oldest)
			.expect("it is set");
	}

	/// The record, open.
	pub fn store(&self) -> Store {
		Store::open(&self.record()).expect("the record opens")
	}
}

/// Writes a chat of Claude Code's into its files in a home folder, one answer
/// after the other.
pub struct Chat {
	/// Its file, or that of one of its agents.
	file: PathBuf,
	/// The folder it is in.
	folder: PathBuf,
}

impl Chat {
	/// One of this ID, in a folder.
	pub fn new(home: &Path, id: &str, folder: &Path) -> Self {
		Self {
			file: home.join(format!(".claude/projects/some/{id}.jsonl")),
			folder: folder.to_owned(),
		}
	}

	/// An agent of it, of a type and with a name and a task.
	pub fn agent(&self, id: &str, about: [&str; 3]) -> Self {
		let folder = self.file.with_extension("").join("subagents");
		let agent = Self {
			file: folder.join(format!("agent-{id}.jsonl")),
			folder: self.folder.clone(),
		};
		let [kind, name, task] = about;
		agent.write(&format!(
			"{}\n",
			serde_json::json!({"type": "user",
				"message": {"role": "user", "content": task}})
		));
		let beside =
			serde_json::json!({"agentType": kind, "description": name});
		fs::write(agent.file.with_extension("meta.json"), beside.to_string())
			.expect("it is written");
		agent
	}

	/// Adds to the file.
	pub fn write(&self, text: &str) {
		use std::io::Write;
		fs::create_dir_all(self.file.parent().expect("it is in a folder"))
			.expect("it is made");
		let mut file = fs::OpenOptions::new()
			.create(true)
			.append(true)
			.open(&self.file)
			.expect("it opens");
		file.write_all(text.as_bytes()).expect("it is written");
	}

	/// The line of an answer with so many thousand tokens of output, on a day soon
	/// after noon.
	pub fn line(
		&self,
		id: &str,
		model: &str,
		day: &str,
		thousand: u64,
	) -> String {
		let at = foreman::text::Moment::noon_of(day).expect("it is a day").0;
		// A while after what is there: no two have the same time.
		let there = fs::metadata(&self.file).map_or(0, |it| it.len());
		let at = at + i64::try_from(there).expect("it is short");
		let at = jiff::Timestamp::from_millisecond(at).expect("it is a time");
		let line = serde_json::json!({"type": "assistant",
			"timestamp": at.to_string(), "cwd": self.folder,
			"message": {"id": id, "model": model,
				"content": [{"type": "text", "text": "a \"usage\" of words"}],
				"usage": {"input_tokens": 0, "output_tokens": thousand * 1000,
					"cache_read_input_tokens": null}}});
		format!("{line}\n")
	}

	/// Adds such an answer.
	pub fn answers(&self, id: &str, model: &str, day: &str, thousand: u64) {
		self.write(&self.line(id, model, day, thousand));
	}

	/// Ends it with what it cost all in all, as Claude Code does, and what it
	/// used of a model: thousands of tokens of output, and dollars.
	pub fn ends(
		&self,
		dollars: f64,
		model: &str,
		(thousand, paid): (u64, f64),
	) {
		let line = serde_json::json!({"type": "cost-state",
			"totalCostUSD": dollars, "modelUsage": {model: {
				"inputTokens": 0, "outputTokens": thousand * 1000,
				"cacheReadInputTokens": 0, "cacheCreationInputTokens": 0,
				"cacheCreationEphemeral1hInputTokens": 0,
				"webSearchRequests": 0, "costUSD": paid}}});
		self.write(&format!("{line}\n"));
	}

	/// Deletes its file, as Claude Code does after some weeks.
	pub fn goes(&self) {
		fs::remove_file(&self.file).expect("it was there");
	}
}
