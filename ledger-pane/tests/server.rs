//! The built program, spoken to as a client speaks to it: a line of JSON for
//! each message, over its standard input and output.

mod common;

use std::{
	io::{BufRead, BufReader, Write},
	path::Path,
	process::{Child, ChildStdin, ChildStdout, Command, Stdio},
	thread,
	time::{Duration, Instant},
};

use common::Held;
use ledger_pane::{item::Said, store::AnswerOutcome};
use serde_json::{Value, json};
use tempfile::TempDir;

/// The protocol whose every request says for itself who asks and how.
const PRESENT: &str = "2026-07-28";

/// The program running, and a client's side of it.
struct Client {
	/// The program.
	child: Child,
	/// What the client writes to; taken to close it.
	input: Option<ChildStdin>,
	/// What the program writes.
	output: BufReader<ChildStdout>,
	/// The protocol's version spoken.
	protocol: &'static str,
	/// The number of the last request.
	last: u64,
	/// The project's folder, given in every call.
	folder: TempDir,
}

impl Client {
	/// Starts the program on a ledger, and greets it as clients of that
	/// version do.
	fn new(database: &Path, protocol: &'static str) -> Self {
		let mut child = Command::new(env!("CARGO_BIN_EXE_ledger-pane"))
			.args(["mcp", "--database"])
			.arg(database)
			// As in a server that a git hook started: it must not count.
			.env("GIT_DIR", "/no/such/repository")
			.stdin(Stdio::piped())
			.stdout(Stdio::piped())
			.spawn()
			.expect("the program starts");
		let input = child.stdin.take();
		let output = child.stdout.take().expect("it has an output");
		let mut client = Self {
			child,
			input,
			output: BufReader::new(output),
			protocol,
			last: 0,
			folder: TempDir::new().expect("a folder can be made"),
		};
		if protocol == PRESENT {
			let found = client.request("server/discover", json!({}));
			let versions = found["result"]["supportedVersions"].to_string();
			assert!(versions.contains(PRESENT), "{found}");
		} else {
			let greeting = json!({
				"protocolVersion": protocol, "capabilities": {},
				"clientInfo": {"name": "test", "version": "0"},
			});
			let greeted = client.request("initialize", greeting);
			assert_eq!(greeted["result"]["protocolVersion"], protocol);
			client.send(&json!({
				"jsonrpc": "2.0", "method": "notifications/initialized",
			}));
		}
		client
	}

	/// Writes one message.
	fn send(&mut self, message: &Value) {
		let input = self.input.as_mut().expect("the input is open");
		writeln!(input, "{message}").expect("the program reads");
	}

	/// Makes a request and waits for its answer. Whatever else the program
	/// writes must be protocol too, or this panics.
	fn request(&mut self, method: &str, mut params: Value) -> Value {
		self.last += 1;
		if self.protocol == PRESENT {
			params["_meta"] = json!({
				"io.modelcontextprotocol/protocolVersion": PRESENT,
				"io.modelcontextprotocol/clientInfo":
					{"name": "test", "version": "0"},
				"io.modelcontextprotocol/clientCapabilities": {},
			});
		}
		self.send(&json!({
			"jsonrpc": "2.0", "id": self.last, "method": method,
			"params": params,
		}));
		loop {
			let mut line = String::new();
			self.output
				.read_line(&mut line)
				.expect("the program writes");
			assert!(!line.is_empty(), "the program ended");
			let message: Value =
				serde_json::from_str(&line).expect("only protocol is written");
			if message["id"] == self.last {
				return message;
			}
		}
	}

	/// Calls a tool with exactly these arguments, and returns whether it was
	/// refused, and its text.
	fn call_bare(&mut self, tool: &str, arguments: Value) -> (bool, String) {
		let params = json!({"name": tool, "arguments": arguments});
		let answer = self.request("tools/call", params);
		let result = &answer["result"];
		let text = result["content"][0]["text"].as_str();
		let text = text.unwrap_or_else(|| panic!("no text in {answer}"));
		(result["isError"] == true, text.to_owned())
	}

	/// Calls a tool from the project's folder; panics when it is refused.
	fn call(&mut self, tool: &str, arguments: Value) -> String {
		let (is_refused, text) = self.try_call(tool, arguments);
		assert!(!is_refused, "{text}");
		text
	}

	/// The same, for a call that may be refused.
	fn try_call(&mut self, tool: &str, mut arguments: Value) -> (bool, String) {
		arguments["folder"] = json!(self.folder.path());
		self.call_bare(tool, arguments)
	}
}

impl Drop for Client {
	/// Leaves no program running after a test that failed.
	fn drop(&mut self) {
		drop(self.input.take());
		let _ = self.child.kill();
		let _ = self.child.wait();
	}
}

/// The word after another in a text, without the punctuation at its end: how
/// an agent takes an ID from an answer.
fn word_after(text: &str, before: &str) -> String {
	let (_, rest) = text
		.split_once(before)
		.unwrap_or_else(|| panic!("no {before:?} in {text}"));
	rest.trim_start()
		.chars()
		.take_while(|c| c.is_alphanumeric() || *c == '-')
		.collect()
}

/// An answer logged by the pane, or another change of the person's, as the
/// plugin writes them.
fn person(held: &Held, id: &str, session: &str, action: &str, words: &str) {
	let is_answer = action == "answered";
	held.raw()
		.execute(
			"INSERT INTO events (project, item_id, title, session_id, at,
			   actor, action, detail, delivered)
			 SELECT project, id, title, 'mcp:' || ?1, 'x', 'person', ?2, ?3, ?4
			 FROM items WHERE id = ?5",
			(session, action, words, is_answer, id),
		)
		.expect("the event can be written");
}

/// Clients of each version still met with must be served: which one a person
/// has is not theirs to choose.
#[test]
fn clients_old_and_new_are_served() {
	for protocol in [PRESENT, "2025-11-25", "2024-11-05"] {
		let held = Held::new();
		let mut client = Client::new(&held.path, protocol);
		let listed = client.request("tools/list", json!({}));
		let tools = listed["result"]["tools"].as_array().expect("a list");
		let names: Vec<&Value> = tools.iter().map(|one| &one["name"]).collect();
		assert_eq!(names, ["record_decision", "record_ticket", "query_ledger"]);
		let asked = json!({"action": "open", "title": "Which store?"});
		let opened = client.call("record_decision", asked);
		assert!(opened.starts_with("Opened D-"), "{protocol}: {opened}");
	}
}

/// What an agent does from first to last, going by nothing but the answers.
#[test]
fn a_decision_is_opened_settled_and_gone_from_what_is_open() {
	let held = Held::new();
	let mut client = Client::new(&held.path, PRESENT);
	let asked = json!({
		"action": "open", "title": "Which store?",
		"options": ["SQLite", "JSON"],
	});
	let opened = client.call("record_decision", asked);
	let id = word_after(&opened, "Opened");
	let session = word_after(&opened, "ledger session is");
	let open = client.call("query_ledger", json!({"session": session}));
	assert_eq!(
		open,
		format!("This project: 1 open\n{id}  decision  open  Which store?")
	);
	let answered = json!({
		"action": "resolve", "id": id, "resolution": "SQLite",
		"session": session,
	});
	let resolved = client.call("record_decision", answered.clone());
	assert_eq!(resolved, format!("Resolved {id}."));
	let (is_refused, why) = client.try_call("record_decision", answered);
	assert!(is_refused);
	assert!(why.contains("already resolved: SQLite"), "{why}");
	let open = client.call("query_ledger", json!({"session": session}));
	assert!(open.starts_with("This project: 0 open"), "{open}");
}

/// A ticket is recorded once and then changed, by the same call.
#[test]
fn a_ticket_is_recorded_and_then_changed() {
	let held = Held::new();
	let mut client = Client::new(&held.path, PRESENT);
	let named = |more: Value| {
		let mut all = json!({"tracker": "GitHub", "id": "o/r#12"});
		for (key, value) in more.as_object().expect("an object") {
			all[key] = value.clone();
		}
		all
	};
	let (is_refused, why) = client.try_call("record_ticket", named(json!({})));
	assert!(is_refused && why.contains("title is needed"), "{why}");
	let first = named(json!({"title": "Fix login", "status": "Open"}));
	let tracked = client.call("record_ticket", first);
	assert!(tracked.starts_with("Tracking github o/r#12."), "{tracked}");
	let session = word_after(&tracked, "ledger session is");
	let done = named(json!({"is_open": false, "session": session}));
	let updated = client.call("record_ticket", done);
	assert_eq!(updated, "Updated github o/r#12.");
	let (is_refused, why) = client.try_call("record_ticket", named(json!({})));
	assert!(is_refused && why.contains("Nothing to update"), "{why}");
	let closed = client.call("query_ledger", json!({"status": "closed"}));
	assert!(closed.contains("github o/r#12  ticket  closed"), "{closed}");
}

/// The person answers in the pane while the agent is at something else. It
/// must hear of it whatever it calls next, a refusal included, for as long as
/// it has not acted on it; and of any other change, once.
#[test]
fn what_the_person_does_is_told_with_the_next_reply() {
	let held = Held::new();
	let mut client = Client::new(&held.path, PRESENT);
	let asked = json!({"action": "open", "title": "Which store?"});
	let opened = client.call("record_decision", asked);
	let id = word_after(&opened, "Opened");
	let session = word_after(&opened, "ledger session is");
	person(&held, &id, &session, "answered", "SQLite");
	person(&held, &id, &session, "moved", "S-9");

	let told = format!(
		"Answered in the ledger: {id} \"Which store?\": SQLite. Resolve it \
		 if this settles it."
	);
	let first = client.call("query_ledger", json!({"session": session}));
	assert!(first.contains(&told), "{first}");
	assert!(first.contains("the person moved"), "{first}");
	let bad = json!({"action": "edit", "session": session});
	let (is_refused, why) = client.try_call("record_decision", bad);
	assert!(is_refused && why.contains(&told), "{why}");
	assert!(!why.contains("the person moved"), "{why}");
	let unnamed = client.call("query_ledger", json!({}));
	assert!(!unnamed.contains(&told), "{unnamed}");

	let settle = json!({
		"action": "resolve", "id": id, "resolution": "SQLite",
		"session": session,
	});
	let settled = client.call("record_decision", settle);
	assert_eq!(settled, format!("Resolved {id}."));
}

/// Cleared, the chat has no ledger session any more: it must hear what went,
/// and how to go on.
#[test]
fn a_cleared_chat_hears_what_went_and_how_to_go_on() {
	let held = Held::new();
	let mut client = Client::new(&held.path, PRESENT);
	let ask = |title: &str| json!({"action": "open", "title": title});
	let opened = client.call("record_decision", ask("Which store?"));
	let id = word_after(&opened, "Opened");
	let session = word_after(&opened, "ledger session is");
	let detail = json!({
		"tier": "session",
		"items": [{"tracker": "", "id": id, "title": "Which store?",
			"untold": {"action": "resolved", "detail": "SQLite"}}],
	});
	person(&held, &id, &session, "cleared", &detail.to_string());
	held.raw()
		.execute_batch(
			"DELETE FROM items; DELETE FROM session_links;
			 DELETE FROM sessions;",
		)
		.expect("the session can be cleared");
	let mut again = ask("Next?");
	again["session"] = json!(session);
	let (is_refused, why) = client.try_call("record_decision", again);
	assert!(is_refused);
	assert!(why.contains("Leave session out to begin one"), "{why}");
	assert!(why.contains("which they had resolved: SQLite"), "{why}");
	let begun = client.call("record_decision", ask("Next?"));
	assert_ne!(word_after(&begun, "ledger session is"), session);
}

/// Refused by the protocol, a call's reason may never reach the agent; and
/// nothing may be written for it.
#[test]
fn a_call_that_cannot_be_placed_is_refused_to_the_agent() {
	let held = Held::new();
	let mut client = Client::new(&held.path, PRESENT);
	let ask = json!({"action": "open", "title": "Which store?"});
	let (is_refused, why) = client.call_bare("record_decision", ask.clone());
	assert!(is_refused && why.contains("folder is needed"), "{why}");
	let mut nowhere = ask.clone();
	nowhere["folder"] = json!(client.folder.path().join("gone"));
	let (is_refused, why) = client.call_bare("record_decision", nowhere);
	assert!(is_refused && why.contains("no folder"), "{why}");
	let mut unknown = ask;
	unknown["session"] = json!("S-0000");
	let (is_refused, why) = client.try_call("record_decision", unknown);
	assert!(is_refused && why.contains("no ledger session"), "{why}");
	let items: i64 = held
		.raw()
		.query_row("SELECT count(*) FROM items", [], |row| row.get(0))
		.expect("the ledger answers");
	assert_eq!(items, 0);
}

/// The plugin may upgrade the ledger while an agent's client is running: the
/// next call must say what to do, and not go on with what it knew.
#[test]
fn a_ledger_changed_since_is_noticed_at_the_next_call() {
	let held = Held::new();
	let mut client = Client::new(&held.path, PRESENT);
	client.call("query_ledger", json!({}));
	let set = |version: i64| {
		held.raw()
			.execute_batch(&format!("PRAGMA user_version = {version}"))
			.expect("the version can be set");
	};
	set(3);
	let (is_refused, why) = client.try_call("query_ledger", json!({}));
	assert!(is_refused && why.contains("Open Claude Code"), "{why}");
	set(5);
	client.call("query_ledger", json!({}));
}

/// A client that ends closes the program's input, and must leave none behind.
#[test]
fn the_program_ends_when_its_input_closes() {
	let held = Held::new();
	let mut client = Client::new(&held.path, PRESENT);
	client.call("query_ledger", json!({}));
	drop(client.input.take());
	let until = Instant::now() + Duration::from_secs(5);
	loop {
		if let Some(status) = client.child.try_wait().expect("it is ours") {
			assert!(status.success());
			return;
		}
		assert!(Instant::now() < until, "it is still running");
		thread::sleep(Duration::from_millis(10));
	}
}

/// A wrong command line in a client's settings is seen only in its log.
#[test]
fn a_command_line_not_understood_says_so() {
	let run = |arguments: &[&str]| {
		Command::new(env!("CARGO_BIN_EXE_ledger-pane"))
			.args(arguments)
			.output()
			.expect("the program starts")
	};
	assert!(run(&["--version"]).stdout.starts_with(b"ledger-pane "));
	assert!(run(&["--help"]).status.success());
	for wrong in [
		&[][..],
		&["serve"],
		&["mcp", "--db"],
		&["mcp", "--database"],
	] {
		let output = run(wrong);
		assert!(!output.status.success(), "{wrong:?}");
		assert!(output.stdout.is_empty(), "{wrong:?}");
		assert!(!output.stderr.is_empty(), "{wrong:?}");
	}
}

/// Holds the write lock on a ledger, as another program does while it
/// writes, until the connection is dropped.
fn lock(held: &Held) -> rusqlite::Connection {
	let raw = held.raw();
	raw.execute_batch("BEGIN IMMEDIATE")
		.expect("the lock is free");
	raw
}

/// Told that nothing is open while the ledger was busy, an agent that looked
/// for the person's answer would take it that there is none.
#[test]
fn an_answer_is_told_while_the_ledger_is_busy() {
	let held = Held::new();
	let mut client = Client::new(&held.path, PRESENT);
	let asked = json!({"action": "open", "title": "Which store?"});
	let opened = client.call("record_decision", asked);
	let id = word_after(&opened, "Opened");
	let session = word_after(&opened, "ledger session is");
	person(&held, &id, &session, "answered", "SQLite");
	person(&held, &id, &session, "moved", "S-9");
	let other = lock(&held);
	let busy = client.call("query_ledger", json!({"session": session}));
	assert!(busy.contains("SQLite. Resolve it if this settles it."));
	assert!(busy.contains("Call query_ledger again"), "{busy}");
	drop(other);
	let after = client.call("query_ledger", json!({"session": session}));
	assert!(after.contains("the person moved"), "{after}");
}

/// The person holds their answers so that the agent does not act on the first
/// while they are at the next. Nothing it can call may tell it of one.
#[test]
fn a_held_answer_is_not_told_until_it_is_sent() {
	let held = Held::new();
	let mut client = Client::new(&held.path, PRESENT);
	let asked = json!({"action": "open", "title": "Which store?"});
	let opened = client.call("record_decision", asked);
	let first = word_after(&opened, "Opened");
	let session = word_after(&opened, "ledger session is");
	let ask = json!({"action": "open", "title": "And where?",
		"session": session});
	let second = word_after(&client.call("record_decision", ask), "Opened");
	let mut ledger = held.ledger();
	let root = ledger.projects().expect("it reads")[0].root.clone();
	let mut answer = |id: &str, words: &str| {
		let said = Said::Reply(words.to_owned());
		ledger
			.answer(&root, id, &said, None)
			.expect("it is written")
	};
	let without = |session: &str| {
		[json!({"session": session}), json!({"id": first}), json!({})]
	};
	let before: Vec<String> = without(&session)
		.map(|input| client.call("query_ledger", input))
		.to_vec();
	held.ledger().begin_batch().expect("it is written");
	assert_eq!(answer(&first, "zinnia"), AnswerOutcome::Held);
	let after: Vec<String> = without(&session)
		.map(|input| client.call("query_ledger", input))
		.to_vec();
	assert_eq!(after, before);
	assert_eq!(answer(&second, "aster"), AnswerOutcome::Saved);
	let told = client.call("query_ledger", json!({"session": session}));
	assert!(told.contains("zinnia") && told.contains("aster"), "{told}");
}

/// A client gives up on a call that takes long, and never shows its answer.
#[test]
fn a_call_given_up_on_uses_up_nothing() {
	let held = Held::new();
	let mut client = Client::new(&held.path, "2025-11-25");
	let asked = json!({"action": "open", "title": "Which store?"});
	let opened = client.call("record_decision", asked);
	let id = word_after(&opened, "Opened");
	let session = word_after(&opened, "ledger session is");
	person(&held, &id, &session, "moved", "S-9");
	let other = lock(&held);
	let folder = client.folder.path().to_owned();
	client.send(&json!({
		"jsonrpc": "2.0", "id": 99, "method": "tools/call",
		"params": {"name": "query_ledger", "arguments":
			{"folder": folder, "session": session}},
	}));
	thread::sleep(Duration::from_millis(500));
	client.send(&json!({
		"jsonrpc": "2.0", "method": "notifications/cancelled",
		"params": {"requestId": 99, "reason": "it took too long"},
	}));
	thread::sleep(Duration::from_millis(300));
	drop(other);
	thread::sleep(Duration::from_millis(500));
	let next = client.call("query_ledger", json!({"session": session}));
	assert!(next.contains("the person moved"), "{next}");
}

/// Something another version keeps under the ticket's name is not changed by
/// this one, which must not say that it was.
#[test]
fn a_ticket_not_written_is_not_said_to_be() {
	let held = Held::new();
	let mut client = Client::new(&held.path, PRESENT);
	let named = json!({"tracker": "jira", "id": "E-1", "title": "Epic"});
	client.call("record_ticket", named.clone());
	held.raw()
		.execute_batch("UPDATE items SET kind = 'epic'")
		.expect("the row can be changed");
	let (is_refused, why) = client.try_call("record_ticket", named);
	assert!(is_refused && why.contains("was not recorded"), "{why}");
}

/// A client may be started from a git hook, whose surroundings name another
/// repository; the folder given is what counts, wherever in it that is.
#[test]
fn the_project_is_the_folders_whatever_the_surroundings_say() {
	let held = Held::new();
	let mut client = Client::new(&held.path, PRESENT);
	let top = client.folder.path().canonicalize().expect("it is there");
	let made = Command::new("git")
		.args(["init", "-q"])
		.current_dir(&top)
		.status()
		.expect("git can be run");
	assert!(made.success());
	let below = top.join("a/b");
	std::fs::create_dir_all(&below).expect("a folder can be made");
	let asked = json!({
		"action": "open", "title": "Which store?", "folder": below,
	});
	let (is_refused, text) = client.call_bare("record_decision", asked);
	assert!(!is_refused, "{text}");
	let root: String = held
		.raw()
		.query_row("SELECT root FROM projects", [], |row| row.get(0))
		.expect("the ledger answers");
	// Written as git prints it, which on Windows is not as the system does.
	let shown = Command::new("git")
		.args(["rev-parse", "--show-toplevel"])
		.current_dir(&below)
		.output()
		.expect("git can be run");
	assert_eq!(root, String::from_utf8_lossy(&shown.stdout).trim_end());
}
