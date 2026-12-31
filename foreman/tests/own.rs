//! Workers that foreman has Claude Code start in the background: started on a
//! piece, watched, told more, answered by the person, and stopped.

// A script stands in for Claude Code.
#![cfg(unix)]

mod common;
#[path = "common/shown.rs"]
mod shown;

use std::{fs, os::unix::fs::PermissionsExt as _, path::PathBuf};

use common::Ground;
use foreman::ask;
use serde_json::{Value, json};
use shown::Shown;

/// What stands in for Claude Code. It keeps a file for each session with how it
/// does, and says what the real one says.
const CLAUDE: &str = r#"#!/bin/sh
at=$(dirname "$0")
printf '%s\n' "$*" >>"$at/calls"
state() { cat "$at/state.$1"; }
case "$1" in
agents)
	echo '['
	sep=
	for file in "$at"/state.*; do
		[ -e "$file" ] || continue
		id=${file##*.}
		pid='"pid":1,'
		[ -e "$at/there.$id" ] || pid=
		printf '%s{"id":"%s","sessionId":"%s-0000",%s"state":"%s","waitingFor":"permission prompt"}' \
			"$sep" "$id" "$id" "$pid" "$(cat "$file")"
		sep=,
	done
	echo ']'
	;;
stop)
	rm -f "$at/there.$2"
	[ "$(state "$2")" = done ] || echo stopped >"$at/state.$2"
	echo "stopped $2"
	;;
attach)
	echo "the worker $2 itself"
	sleep 1
	;;
--resume)
	id=${2%-0000}
	if [ -e "$at/there.$id" ]; then
		echo "backgrounded · c0c0"
		exit
	fi
	echo working >"$at/state.$id"
	: >"$at/there.$id"
	printf '%s' "$4" >"$at/told.$id"
	echo "backgrounded · $id · it"
	;;
--bg)
	[ ! -e "$at/refuses" ] || { echo "Workspace not trusted." >&2; exit 1; }
	id=a$(ls "$at" | grep -c '^state')
	cat "$at/first" >"$at/state.$id" 2>/dev/null || echo working >"$at/state.$id"
	: >"$at/there.$id"
	pwd >"$at/folder.$id"
	printf '%s\n' "$@" >"$at/args.$id"
	[ -z "$CLAUDE_CODE_CHILD_SESSION" ] || : >"$at/not-clean"
	echo "backgrounded · $id · it"
	;;
esac
"#;

/// A project with a session that coordinates, and one piece.
struct Site {
	/// The project.
	ground: Ground,
	/// The piece's worktree.
	tree: PathBuf,
}

impl Site {
	/// A project with the piece W-01, where such workers are switched on.
	fn new() -> Self {
		let ground = Ground::new();
		let tree = ground.worktree("retry");
		let site = Self { ground, tree };
		fs::create_dir_all(site.claude()).expect("it is made");
		let program = site.claude().join("claude");
		fs::write(&program, CLAUDE).expect("it is written");
		let runs = fs::Permissions::from_mode(0o755);
		fs::set_permissions(&program, runs).expect("it may run");
		fs::create_dir_all(site.home().join(".claude")).expect("it is made");
		site.set("on = true");
		site.tool(
			"one",
			"piece",
			&json!({"action": "start", "name": "Retry it",
				"worktree": site.tree}),
		)
		.expect("it is started");
		site
	}

	/// The person's folder.
	fn home(&self) -> PathBuf {
		self.ground.folder.join("home")
	}

	/// Where the stand-in and its files are.
	fn claude(&self) -> PathBuf {
		self.ground.folder.join("claude")
	}

	/// Writes the person's own settings.
	fn set(&self, more: &str) {
		let program = self.claude().join("claude");
		let text = format!(
			"[background]\nprogram = {:?}\n{more}\n",
			program.as_path()
		);
		fs::write(self.home().join(".claude/foreman.toml"), text)
			.expect("it is written");
	}

	/// A file of the stand-in; empty where it is not there.
	fn file(&self, name: &str) -> String {
		fs::read_to_string(self.claude().join(name)).unwrap_or_default()
	}

	/// Has a session do so from now on.
	fn does(&self, id: &str, state: &str) {
		let file = self.claude().join(format!("state.{id}"));
		fs::write(file, state).expect("it is written");
	}

	/// Has a session say this.
	fn says(&self, id: &str, text: &str) {
		let folder = self.home().join(".claude/projects/it");
		fs::create_dir_all(&folder).expect("it is made");
		let said = json!({"type": "assistant",
			"message": {"content": [{"type": "text", "text": text}]}});
		fs::write(folder.join(format!("{id}-0000.jsonl")), said.to_string())
			.expect("it is written");
	}

	/// Asks as a session.
	fn ask(
		&self,
		session: &str,
		what: &str,
		more: &Value,
	) -> Result<Value, String> {
		let mut given = json!({"session": session, "folder": self.ground.root});
		for (key, value) in more.as_object().expect("it is an object") {
			given[key] = value.clone();
		}
		ask::answer(&self.home(), what, &given).map_err(|why| why.to_string())
	}

	/// Calls a tool as a session, and gives its text.
	fn tool(
		&self,
		session: &str,
		tool: &str,
		input: &Value,
	) -> Result<String, String> {
		let answer =
			self.ask(session, "tool", &json!({"tool": tool, "input": input}))?;
		Ok(answer["text"].as_str().expect("it is text").to_owned())
	}

	/// Starts a worker on W-01.
	fn start(&self) -> Result<String, String> {
		self.tool(
			"one",
			"worker",
			&json!({"action": "start", "piece": "W-01", "name": "Build it",
				"task": "Build the retry.", "model": "haiku",
				"prompt": "You do one piece."}),
		)
	}

	/// Tells the first worker something.
	fn tell(&self, text: &str) -> Result<String, String> {
		let input = json!({"action": "tell", "worker": 1, "task": text});
		self.tool("one", "worker", &input)
	}

	/// What a session is told at its next look.
	fn news(&self, session: &str) -> String {
		let told = self.ask(session, "tick", &json!({})).expect("it looks");
		let news = told["news"].as_array().expect("there is a list");
		let news = news.iter().filter_map(Value::as_str);
		news.collect::<Vec<_>>().join("\n")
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

/// It begins in the worktree of its piece with all that it needs, and is on the
/// page with the piece though nobody named it. Its end is told once, with its
/// report, which is kept on the piece.
#[test]
fn one_works_on_its_piece_and_hands_in_its_report() {
	let site = Site::new();
	let said = site.start().expect("it is started");
	assert!(
		said.contains("worker 1 \"Build it\" works on W-01"),
		"{said}"
	);
	let tree = site.tree.canonicalize().expect("it is there");
	assert_eq!(site.file("folder.a0").trim(), tree.to_str().expect("text"));
	let args = site.file("args.a0");
	for part in [
		"W-01 Build it",
		"--agent\nforeman-worker",
		"You do one piece.",
		"CLAUDE_CODE_AUTO_COMPACT_WINDOW",
		"--model\nhaiku",
		"Build the retry.",
		"nobody watches",
	] {
		assert!(args.contains(part), "{part}: {args}");
	}
	assert!(!args.contains("permission-mode"), "{args}");
	let page = site.tool("one", "state", &json!({})).expect("a page");
	assert!(page.contains("worker 1 \"Build it\" works, "), "{page}");
	assert!(!page.contains("on no piece"), "{page}");
	assert_eq!(site.news("one"), "");
	// Nobody else is to work in that folder meanwhile.
	assert!(
		site.start()
			.is_err_and(|it| it.contains("two in one folder"))
	);

	site.says("a0", "Done.\nAll 14 tests pass.");
	site.does("a0", "done");
	let news = site.news("one");
	assert!(
		news.contains("\"Build it\" on W-01 is done after "),
		"{news}"
	);
	assert!(news.contains("Done.\nAll 14 tests pass."), "{news}");
	assert_eq!(site.news("one"), "");
	let input = json!({"piece": "W-01"});
	let page = site.tool("one", "state", &input).expect("a page");
	assert!(page.contains("All 14 tests pass."), "{page}");
	// The person may still have it open; later its process goes.
	assert!(!site.file("calls").contains("stop a0"));
	site.sql("UPDATE workers SET ended_at = ended_at - 660000");
	site.news("one");
	site.news("one");
	assert_eq!(site.file("calls").matches("stop a0").count(), 1);
}

/// What it is told while it works waits until it is done, and has it go on in
/// the same conversation; so does what it is told later.
#[test]
fn one_is_told_more() {
	let site = Site::new();
	site.start().expect("it is started");
	let said = site.tell("Mind the log.").expect("it is kept");
	assert!(said.contains("once it is done with that"), "{said}");
	site.tell("And the docs.").expect("it is kept");
	site.news("one");
	assert_eq!(site.file("told.a0"), "");
	site.does("a0", "done");
	assert_eq!(site.news("one"), "", "it is not over: it goes on");
	assert_eq!(site.file("told.a0"), "Mind the log.\n\nAnd the docs.");
	assert_eq!(site.file("state.a0").trim(), "working");
	site.does("a0", "done");
	assert!(site.news("one").contains("is done after "));
	let said = site.tell("Once more.").expect("it is told");
	assert!(said.contains("goes on with that"), "{said}");
	assert_eq!(site.file("told.a0"), "Once more.");
	let page = site.tool("one", "state", &json!({})).expect("a page");
	assert!(page.contains("worker 1 \"Build it\" works, "), "{page}");
	let stop = json!({"action": "stop", "worker": 1});
	site.tool("one", "worker", &stop).expect("it is stopped");
	assert_eq!(site.news("one"), "", "who stopped it knows");
	assert!(site.tell(" ").is_err());
	assert!(site.tool("one", "worker", &stop).is_err());
}

/// One that waits for the person is told of once, each time that it does, and
/// is theirs to answer.
#[test]
fn one_that_waits_is_for_the_person() {
	let site = Site::new();
	site.start().expect("it is started");
	site.does("a0", "blocked");
	let news = site.news("one");
	assert!(
		news.contains("waits for the person: permission prompt"),
		"{news}"
	);
	assert!(news.contains("theirs to answer"), "{news}");
	assert_eq!(site.news("one"), "");
	site.sql("UPDATE workers SET seen_at = seen_at - 9999 * 60000");
	assert_eq!(site.news("one"), "", "it is not silent: it waits");
	site.does("a0", "working");
	site.news("one");
	site.does("a0", "blocked");
	assert!(site.news("one").contains("waits for the person"));

	let mut shown = Shown::of(&site.ground, (128, 44), None);
	shown.see("waits for you");
	shown.click("Retry it");
	shown.press_for("\r", "needs you: permission prompt");
	shown.click("Build it");
	shown.press_for("\r", "the worker a0 itself");
	shown.see("needs you: permission prompt");
	shown.press_for("x", "Stop \"Build it\"?");
	shown.press_for("y", "worker 1 \"Build it\" is stopped");
	shown.quit();
	let news = site.news("one");
	assert!(news.contains("the person stopped it"), "{news}");
}

/// One goes on when the chat that started it is over, and another chat that
/// takes the work hears of it.
#[test]
fn one_outlives_its_chat() {
	let site = Site::new();
	site.start().expect("it is started");
	site.ask("two", "tick", &json!({})).expect("it looks");
	site.ask("one", "ended", &json!({})).expect("it ends");
	site.ask("two", "take", &json!({"which": "one yes"}))
		.expect("it is taken");
	site.does("a0", "done");
	assert!(site.news("two").contains("is done after "));
}

/// After the computer was started anew it has no process and says nothing: it
/// counts as stopped, and goes on when it is told to.
#[test]
fn one_that_went_with_the_computer_goes_on_when_told() {
	let site = Site::new();
	site.start().expect("it is started");
	fs::remove_file(site.claude().join("there.a0")).expect("it is gone");
	let news = site.news("one");
	assert!(news.contains("was stopped after "), "{news}");
	site.tell("Go on.").expect("it is told");
	assert_eq!(site.file("told.a0"), "Go on.");
}

/// None is started unless the person wants such, while a limit is nearly used
/// up, or where Claude Code would not; and a worker keeps no record.
#[test]
fn one_is_refused_and_says_why() {
	let site = Site::new();
	let refused = |why: &str| {
		let said = site.start().expect_err("it is refused");
		assert!(said.contains(why), "{said}");
	};
	site.set("");
	refused("the person has not switched on");
	// Nor does a file that came with the project.
	let tracked = site.ground.root.join(".claude");
	fs::create_dir_all(&tracked).expect("it is made");
	fs::write(tracked.join("foreman.toml"), "[background]\non = true\n")
		.expect("it is written");
	refused("the person has not switched on");
	site.set("on = true\nuntil_percent = 80");
	let limit = |used: u32| {
		site.ask(
			"one",
			"tick",
			&json!({"limits": [{"kind": "seven_day", "percentUsed": used,
				"resetsAt": "2099-01-01T00:00:00Z"}]}),
		)
		.expect("it is heard");
	};
	limit(81);
	refused("used by 80% or more");
	site.set("on = true\nuntil_percent = 100");
	fs::write(site.claude().join("refuses"), "").expect("it is written");
	refused("Workspace not trusted");
	fs::remove_file(site.claude().join("refuses")).expect("it is gone");
	// It says that it started one also where that ends at once.
	fs::write(site.claude().join("first"), "failed").expect("it is written");
	refused("it ended at once");
	let page = site.tool("one", "state", &json!({})).expect("a page");
	assert!(!page.contains("worker 1"), "{page}");
	fs::remove_file(site.claude().join("first")).expect("it is gone");

	site.start().expect("it is started");
	let start = json!({"action": "start", "name": "x", "branch": "main"});
	let said = site.tool("a1-0000", "piece", &start);
	assert!(
		said.is_err_and(|it| it.contains("only the session that coordinates")),
	);
	assert!(site.tool("a1-0000", "state", &json!({})).is_ok());
}
