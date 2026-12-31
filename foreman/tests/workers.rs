//! Workers that were started outside of a chat: named on the command line,
//! seen at work, and told of once they end.

// The workers are programs that every Unix has.
#![cfg(unix)]

mod common;
#[path = "common/shown.rs"]
mod shown;

use std::{
	fs,
	path::{Path, PathBuf},
	process::{Child, Command, Stdio},
	thread,
	time::Duration,
};

use common::Ground;
use foreman::ask;
use serde_json::{Value, json};
use shown::Shown;

/// A program that works, which is ended with the test.
struct Works(Child);

impl Works {
	/// One that does nothing for a long time.
	fn new() -> Self {
		let child = Command::new("sleep").arg("600").spawn();
		Self(child.expect("it starts"))
	}

	/// Ends it.
	fn end(&mut self) {
		let _ = self.0.kill();
		self.0.wait().expect("it is over");
	}

	/// The number of its process.
	fn pid(&self) -> String {
		self.0.id().to_string()
	}
}

impl Drop for Works {
	fn drop(&mut self) {
		self.end();
	}
}

/// A project with a session that coordinates, and one piece.
struct Site {
	/// The project.
	ground: Ground,
	/// The piece's worktree.
	tree: PathBuf,
}

impl Site {
	/// A project with the piece W-01.
	fn new() -> Self {
		let ground = Ground::new();
		let tree = ground.worktree("retry");
		let site = Self { ground, tree };
		let start = json!({"action": "start", "name": "Retry it",
			"worktree": site.tree});
		site.tool("piece", &start);
		site
	}

	/// The person's folder.
	fn home(&self) -> PathBuf {
		self.ground.folder.join("home")
	}

	/// Asks as this session.
	fn ask(&self, session: &str, what: &str, more: &Value) -> Value {
		let mut given = json!({"session": session, "folder": self.ground.root});
		for (key, value) in more.as_object().expect("it is an object") {
			given[key] = value.clone();
		}
		ask::answer(&self.home(), what, &given).expect("it is done")
	}

	/// Calls a tool, and gives its text.
	fn tool(&self, tool: &str, input: &Value) -> String {
		let given = json!({"tool": tool, "input": input});
		let answer = self.ask("one", "tool", &given);
		answer["text"].as_str().expect("it is text").to_owned()
	}

	/// The state page.
	fn page(&self) -> String {
		self.tool("state", &json!({}))
	}

	/// What a session is told at its next look.
	fn news(&self, session: &str) -> String {
		let told = self.ask(session, "tick", &json!({}));
		let news = told["news"].as_array().expect("there is a list");
		let news = news.iter().filter_map(Value::as_str);
		news.collect::<Vec<_>>().join("\n")
	}

	/// Runs the program in a folder: what it printed, or why it would not.
	fn run(&self, here: &Path, words: &[&str]) -> Result<String, String> {
		let ran = Command::new(env!("CARGO_BIN_EXE_foreman"))
			.args(words)
			.current_dir(here)
			.env("HOME", self.home())
			.env_remove("CLAUDE_CODE_SESSION_ID")
			.stdin(Stdio::null())
			.output()
			.expect("it runs");
		let text = |bytes| String::from_utf8_lossy(bytes).trim().to_owned();
		if ran.status.success() {
			Ok(text(&ran.stdout))
		} else {
			Err(text(&ran.stderr))
		}
	}

	/// Has a worker watched on the piece, with more options.
	fn add(&self, works: &Works, more: &[&str]) -> String {
		let pid = works.pid();
		let words = ["worker", "add", "--pid", &pid, "--piece", "W-01"];
		let words = [&words[..], &["--name", "Build the view"], more].concat();
		self.run(&self.ground.root, &words).expect("it is watched")
	}

	/// Changes the record past foreman's back.
	fn sql(&self, script: &str) {
		let record = rusqlite::Connection::open(ask::record(&self.home()));
		record
			.expect("it opens")
			.execute_batch(script)
			.expect("it is run");
	}
}

/// It stands under its piece with what it is at, and who coordinates is told
/// once that it finished: by the file that it writes at its end.
#[test]
fn one_is_watched_until_it_writes_its_file() {
	let site = Site::new();
	let works = Works::new();
	let done = site.ground.folder.join("done");
	fs::write(site.ground.folder.join("log"), "one\nAt the board\n\n")
		.expect("it is written");
	let said = site.add(&works, &["--done", "../done", "--log", "../log"]);
	assert!(said.contains("worker 1"), "{said}");
	let page = site.page();
	assert!(page.contains("1 worker from outside the chat"), "{page}");
	let seen = "worker 1 \"Build the view\" works, ";
	assert!(page.contains(seen), "{page}");
	assert!(page.contains("ago: \"At the board\""), "{page}");
	// Its own words come before those of its log.
	let words = ["note", "--piece", "W-01", "The board is drawn"];
	site.run(&site.tree, &words).expect("it is kept");
	assert!(site.page().contains("\"The board is drawn\""));
	let words = ["worker", "says", "waiting", "for the review"];
	site.run(&site.tree, &words).expect("it is kept");
	let list = site.run(&site.ground.root, &["worker"]).expect("a list");
	assert!(list.contains("on W-01: waits, "), "{list}");
	assert!(list.contains("waiting for the review"), "{list}");
	assert_eq!(site.news("one"), "");

	fs::write(&done, "").expect("it is written");
	let news = site.news("one");
	assert!(
		news.contains("The worker 1 \"Build the view\" on W-01"),
		"{news}"
	);
	assert!(news.contains("finished after "), "{news}");
	assert_eq!(site.news("one"), "");
	assert!(!site.page().contains("worker"), "{}", site.page());
}

/// One that is gone without its file did not finish, and of one that has none
/// nobody knows.
#[test]
fn one_that_is_gone_did_not_finish() {
	let site = Site::new();
	let (mut one, mut two) = (Works::new(), Works::new());
	// Of an earlier one.
	fs::write(site.ground.folder.join("done"), "").expect("it is written");
	let old = std::time::SystemTime::UNIX_EPOCH;
	let file = fs::File::options()
		.write(true)
		.open(site.ground.folder.join("done"));
	file.and_then(|it| it.set_modified(old)).expect("it is set");
	site.add(&one, &["--done", "../done"]);
	site.add(&two, &[]);
	assert_eq!(site.news("one"), "");
	one.end();
	let news = site.news("one");
	assert!(news.contains("so it did not finish"), "{news}");
	two.end();
	let news = site.news("one");
	assert!(news.contains("Whether it finished is not known"), "{news}");
}

/// A session is told once of one that is quiet, and again only after it gave a
/// sign; later where it was said to wait.
#[test]
fn one_that_is_quiet_is_told_of_once() {
	let site = Site::new();
	let works = Works::new();
	site.add(&works, &[]);
	let quiet = |minutes: u32| {
		site.sql(&format!(
			"UPDATE workers SET seen_at = seen_at - {minutes} * 60000"
		));
	};
	quiet(30);
	let news = site.news("one");
	assert!(news.contains("no sign for 30 minutes"), "{news}");
	assert_eq!(site.news("one"), "");
	// A file in its folder is a sign.
	fs::write(site.tree.join("new.rs"), "").expect("it is written");
	assert_eq!(site.news("one"), "");
	// Some seconds on a busy computer, but not the half hour.
	let page = site.page();
	let sign = page.split_once("last sign ").expect("it is there").1;
	let sign = sign.split(" ago").next().unwrap_or_default();
	assert!(sign.ends_with(" s"), "{page}");
	fs::remove_file(site.tree.join("new.rs")).expect("it is gone");
	let words = ["worker", "says", "1", "Waiting for the build"];
	site.run(&site.tree, &words).expect("it is kept");
	quiet(30);
	assert_eq!(site.news("one"), "");
	quiet(30);
	assert!(site.news("one").contains("no sign for 60 minutes"));
}

/// A session is told of the end of one also where it has nothing else to do any
/// more, and only then is it done coordinating.
#[test]
fn one_that_outlives_the_work_is_told_of_all_the_same() {
	let site = Site::new();
	let mut works = Works::new();
	site.add(&works, &[]);
	site.tool(
		"piece",
		&json!({"action": "drop", "piece": "W-01", "why": "not needed"}),
	);
	assert_eq!(site.news("one"), "");
	let told = site.ask("one", "tick", &json!({}));
	assert_eq!(told["orchestrates"], json!(true));
	works.end();
	assert!(site.news("one").contains("The worker 1"));
	let told = site.ask("one", "tick", &json!({}));
	assert_eq!(told["orchestrates"], json!(false));
}

/// A chat that foreman knows nothing of would never be told, so it is not
/// promised.
#[test]
fn an_unknown_chat_is_not_promised_to_be_told() {
	let site = Site::new();
	let works = Works::new();
	let add = |session: &str| {
		let pid = works.pid();
		let ran = Command::new(env!("CARGO_BIN_EXE_foreman"))
			.args(["worker", "add", "--pid", &pid, "--name", "x"])
			.current_dir(&site.ground.root)
			.env("HOME", site.home())
			.env("CLAUDE_CODE_SESSION_ID", session)
			.stdin(Stdio::null())
			.output()
			.expect("it runs");
		let said = String::from_utf8_lossy(&ran.stderr).into_owned();
		(ran.status.success(), said)
	};
	let (is_done, said) = add("nobody");
	assert!(
		!is_done && said.contains("does not know this chat"),
		"{said}"
	);
	assert!(add("one").0);
}

/// One on no piece is not on the board: whoever coordinates is told so and how
/// to change it, and the worker goes there while it runs.
#[test]
fn one_on_no_piece_is_put_onto_one() {
	let site = Site::new();
	let works = Works::new();
	let pid = works.pid();
	let ran = Command::new(env!("CARGO_BIN_EXE_foreman"))
		.args(["worker", "add", "--pid", &pid, "--name", "Draw it"])
		.current_dir(&site.ground.root)
		.env("HOME", site.home())
		.env("CLAUDE_CODE_SESSION_ID", "one")
		.stdin(Stdio::null())
		.output()
		.expect("it runs");
	let said = String::from_utf8_lossy(&ran.stdout).into_owned();
	let how = "foreman worker move <number> <W-12>";
	assert!(said.contains(how), "{said}");
	let page = site.page();
	assert!(page.contains("on no piece") && page.contains(how), "{page}");
	let go = |id: &str, piece: &str| {
		site.run(&site.ground.root, &["worker", "move", id, piece])
	};
	assert!(go("7", "W-01").is_err_and(|it| it.contains("no worker 7")));
	assert!(go("1", "W-09").is_err_and(|it| it.contains("W-09")));
	assert!(go("1", "it").is_err_and(|it| it.contains("is no piece")));
	let said = go("1", "W-01").expect("it is moved");
	assert!(said.contains("is on W-01 \"Retry it\" now"), "{said}");
	let page = site.page();
	assert!(!page.contains("on no piece"), "{page}");
	assert!(page.contains("worker 1 \"Draw it\" works"), "{page}");
	// Its folder is the piece's, so a change there is a sign of life.
	let words = ["worker", "says", "At the frame"];
	site.run(&site.tree, &words)
		.expect("it is found by its folder");
}

/// What was noted after something was said for it is the latest.
#[test]
fn a_later_note_takes_the_place_of_what_was_said() {
	let site = Site::new();
	let works = Works::new();
	site.add(&works, &[]);
	let words = ["worker", "says", "1", "waiting for the review"];
	site.run(&site.tree, &words).expect("it is kept");
	thread::sleep(Duration::from_millis(20));
	let words = ["note", "--piece", "W-01", "The mends are under way"];
	site.run(&site.tree, &words).expect("it is kept");
	let list = site.run(&site.ground.root, &["worker"]).expect("a list");
	assert!(list.contains("on W-01: works, "), "{list}");
	assert!(list.contains("The mends are under way"), "{list}");
	thread::sleep(Duration::from_millis(20));
	let words = ["worker", "says", "1", "waiting again"];
	site.run(&site.tree, &words).expect("it is kept");
	let list = site.run(&site.ground.root, &["worker"]).expect("a list");
	assert!(list.contains("on W-01: waits, "), "{list}");
}

/// It goes to another session with the rest of the work.
#[test]
fn one_goes_with_the_work_that_is_taken_over() {
	let site = Site::new();
	let mut works = Works::new();
	site.add(&works, &[]);
	site.ask("two", "tick", &json!({}));
	site.ask("two", "take", &json!({"which": "one yes"}));
	works.end();
	assert!(!site.news("one").contains("worker"));
	assert!(site.news("two").contains("The worker 1"));
}

/// What cannot be watched is refused, and says why.
#[test]
fn what_is_no_worker_is_refused() {
	let site = Site::new();
	let works = Works::new();
	let pid = works.pid();
	let add = |more: &[&str]| {
		let words = [&["worker", "add"], more].concat();
		site.run(&site.ground.root, &words)
			.expect_err("it is refused")
	};
	assert!(add(&["--name", "x"]).contains("--pid"));
	assert!(add(&["--pid", &pid]).contains("--name"));
	let named = ["--pid", &pid, "--name", "x"];
	assert!(add(&named).contains("--piece"));
	let on = |piece| [&named[..], &["--piece", piece]].concat();
	assert!(add(&on("W-09")).contains("W-09"));
	let gone = ["--pid", "4000000", "--name", "x", "--piece", "W-01"];
	assert!(add(&gone).contains("no process"));
	site.add(&works, &[]);
	assert!(add(&on("W-01")).contains("watched already"));
	// It can be named by mistake.
	let forget = ["worker", "forget", "1"];
	site.run(&site.tree, &forget).expect("it is forgotten");
	assert!(site.run(&site.tree, &forget).is_err());
	assert!(!site.page().contains("worker"));
}

/// The person sees it on the board and with its piece.
#[test]
fn the_view_shows_one_with_its_piece() {
	let site = Site::new();
	let works = Works::new();
	site.add(&works, &[]);
	let words = ["worker", "says", "1", "Draws the board"];
	site.run(&site.tree, &words).expect("it is kept");
	let mut shown = Shown::of(&site.ground, (100, 40), None);
	shown.see("Build the view, ");
	shown.see("1 worker");
	shown.press("\r");
	shown.see("outside the chat, process");
	shown.see("Draws the board");
	// More than its line has room for is read over the whole window.
	let long = format!("Draws {}to THE END", "the board anew ".repeat(20));
	let words = ["worker", "says", "1", &long];
	site.run(&site.tree, &words).expect("it is kept");
	shown.see("the board anew the");
	shown.click("Draws the board");
	shown.press_for("\r", "to THE END");
}
