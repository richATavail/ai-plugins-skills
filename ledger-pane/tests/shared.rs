//! One ledger used by this program and by the Claude Code plugin's own code,
//! which `node` runs over this program as the plugin does. Where there is no
//! `node` the tests say so and pass: they can show nothing there.

mod common;

use std::{
	io::Write,
	path::Path,
	process::{Command, Stdio},
	thread,
};

use common::{Held, ROOT, project};
use ledger_pane::item::{By, ItemKind, Outcome, Raiser, Said, Settlement};
use ledger_pane::store::AnswerOutcome;
use rusqlite::Connection;
use serde_json::{Value, json};

/// What every script begins with: the plugin's store, and a runner over the
/// ledger named by the first argument, through the program named by the third.
const PLUGIN: &str = "
import { execFile } from 'node:child_process'
import { pathToFileURL } from 'node:url'
const [db, hooks, build, ...rest] = process.argv.slice(2)
const [store, { programOf }] = await Promise.all(
  ['store', 'program'].map(name => import(pathToFileURL(hooks + '/' + name + '.ts'))))
const program = programOf((job, input) => new Promise(resolve => {
  const child = execFile(build, ['plugin', job], (error, stdout, stderr) =>
    resolve({ exitCode: error?.code ?? 0, stdout, stderr }))
  child.stdin.end(input)
}))
const run = store.runnerOn(program, db)
const ROOT = '/work/project', NOW = new Date().toISOString()
await store.open(run)
";

/// Whether the plugin's code can be run here.
fn has_plugin() -> bool {
	let has = Command::new("node")
		.arg("--version")
		.output()
		.is_ok_and(|output| output.status.success());
	if !has {
		eprintln!("skipped: it takes node");
	}
	has
}

/// Runs a script on the plugin's store, and returns what it printed as JSON.
fn plugin(db: &Path, script: &str, argument: &str) -> Value {
	let hooks = Path::new(env!("CARGO_MANIFEST_DIR"))
		.join("../plugins/claude-code/ledger-pane/hooks")
		.canonicalize()
		.expect("the plugin is in the same repository");
	std::fs::create_dir_all(db.parent().expect("it is in a folder"))
		.expect("a folder can be made");
	let mut child = Command::new("node")
		.args(["--input-type=module", "-"])
		.args([db, hooks.as_path()])
		.arg(env!("CARGO_BIN_EXE_ledger-pane"))
		.arg(argument)
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.expect("node starts");
	child
		.stdin
		.take()
		.expect("it has an input")
		.write_all(format!("{PLUGIN}{script}").as_bytes())
		.expect("node reads the script");
	let output = child.wait_with_output().expect("node ends");
	assert!(
		output.status.success(),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	serde_json::from_slice(&output.stdout).unwrap_or(Value::Null)
}

/// Every table and index of a ledger, white space aside.
fn schema(raw: &Connection) -> Vec<(String, String)> {
	raw.prepare(
		"SELECT name, COALESCE(sql, '') FROM sqlite_master ORDER BY name",
	)
	.expect("the ledger answers")
	.query_map([], |row| {
		let sql: String = row.get(1)?;
		let words: Vec<&str> = sql.split_whitespace().collect();
		Ok((row.get(0)?, words.join(" ")))
	})
	.expect("the ledger answers")
	.map(|row| row.expect("the row reads"))
	.collect()
}

/// Whichever program is first makes the ledger, and the other goes on with it.
#[test]
fn both_make_the_same_ledger() {
	if !has_plugin() {
		return;
	}
	let (ours, theirs) = (Held::new(), Held::new());
	drop(ours.ledger());
	plugin(&theirs.path, "", "");
	assert_eq!(schema(&ours.raw()), schema(&theirs.raw()));
	assert!(schema(&ours.raw()).len() > 7);
}

/// A decision's whole way: an agent asks, the person answers in the pane, the
/// agent is told and settles it, and the pane sees that it has.
#[test]
fn an_answer_in_the_pane_reaches_the_agent() {
	if !has_plugin() {
		return;
	}
	let held = Held::new();
	let options = ["SQLite".to_owned(), "it's \"JSON\"\n✓".to_owned()];
	let opened = held
		.ledger()
		.open_decision(&project(), None, "Which store?", &options)
		.expect("it is written");
	let chat = Raiser::chat(&opened.begun.expect("a session was begun"));
	let seen = plugin(
		&held.path,
		"const [item] = (await store.load(run)).items
		const key = { project: ROOT, tracker: '', id: item.id }
		const isSaved = await store.logAnswer(run, key,
		  { kind: 'option', option: item.options[1] }, item.sessionId, NOW,
		  { editedAt: item.editedAt })
		console.log(JSON.stringify({ item, isSaved }))",
		"",
	);
	assert_eq!(seen["isSaved"], true);
	assert_eq!(seen["item"]["title"], "Which store?");
	assert_eq!(seen["item"]["options"], json!(options));
	assert_eq!(seen["item"]["sessionId"], chat.as_str());

	let mut ledger = held.ledger();
	let answers = ledger.answers(ROOT, &chat).expect("it reads");
	assert_eq!(answers.len(), 1);
	assert_eq!(answers[0].said, Said::Option(options[1].clone()));
	let settlement = Settlement {
		outcome: Outcome::Resolved,
		words: Some(options[1].clone()),
	};
	ledger
		.settle_decision(ROOT, &opened.id, &settlement, By::Agent(&chat))
		.expect("it is written");
	let seen = plugin(
		&held.path,
		"const key = { project: ROOT, tracker: '', id: rest[0] }
		console.log(JSON.stringify(await store.settleDecision(run, key,
		  { status: 'dropped', resolution: null }, 'person', 's1', NOW)))",
		&opened.id,
	);
	assert_eq!(
		seen,
		json!({
			"kind": "already", "status": "resolved", "resolution": options[1],
		})
	);
}

/// An answer given outside Claude Code reaches Claude only if the plugin finds
/// it as this program left it: for the chat that asked, whole, and once.
#[test]
fn an_answer_to_claude_is_the_plugins_to_send() {
	if !has_plugin() {
		return;
	}
	let held = Held::new();
	let begun = "await store.ensureProject(run, ROOT, null, NOW)
		const s = await store.linkSession(run, { project: ROOT,
		  claudeSession: 'chat-1', name: 'x', topic: null,
		  topicAskedAt: null }, NOW)
		console.log(JSON.stringify(await store.openDecision(run,
		  { project: ROOT, ledgerSession: s, title: 'Which store?',
		    options: ['SQLite'], source: 'tool', sessionId: 'chat-1',
		    status: 'open', resolution: null }, 'agent', NOW)))";
	std::fs::create_dir_all(held.path.parent().expect("it has a folder"))
		.expect("a folder can be made");
	let id = plugin(&held.path, begun, "");
	let id = id.as_str().expect("the plugin gives its ID");
	let words = "it's \"JSON\"\n✓";
	let outcome = held
		.ledger()
		.answer(ROOT, id, &Said::Reply(words.to_owned()), None)
		.expect("it is written");
	assert_eq!(outcome, AnswerOutcome::Saved);
	let taken = plugin(
		&held.path,
		"const chats = await store.awaitedChats(run)
		const [first] = await store.takeAnswers(run, chats)
		console.log(JSON.stringify([chats, first.key.id, first.said,
		  await store.takeAnswers(run, chats)]))",
		"",
	);
	let said = json!({"kind": "reply", "text": words});
	assert_eq!(taken, json!([["chat-1"], id, said, []]));
}

/// What the plugin leaves an agent when the person clears its work must be
/// found by the agent's name, whose ledger session is gone.
#[test]
fn word_of_a_clear_reaches_the_agent() {
	if !has_plugin() {
		return;
	}
	let held = Held::new();
	let opened = held
		.ledger()
		.open_decision(&project(), None, "Which store?", &[])
		.expect("it is written");
	let session = opened.begun.expect("a session was begun");
	plugin(
		&held.path,
		"await store.clearTier(run, { tier: 'session', project: ROOT,
		  session: rest[0] }, 'Oct 22', 's1', NOW)",
		&session,
	);
	let mut ledger = held.ledger();
	let chat = Raiser::chat(&session);
	assert_eq!(ledger.session_of(ROOT, &chat).expect("it reads"), None);
	let changes = ledger.take_changes(ROOT, &chat, || true).expect("it reads");
	assert_eq!(changes.len(), 1);
	assert_eq!(changes[0].action, "cleared");
	let detail = changes[0].detail.as_deref().expect("it says what went");
	assert!(detail.contains(&opened.id), "{detail}");
}

/// Both programs run all day beside each other. Nothing either writes may be
/// lost, and both must read all of it.
#[test]
fn both_write_one_ledger_at_once() {
	if !has_plugin() {
		return;
	}
	/// How many of each program write.
	const WRITERS: usize = 3;
	/// How many decisions each writes.
	const EACH: usize = 4;
	let held = Held::new();
	// Making it at once is another test's.
	drop(held.ledger());
	thread::scope(|scope| {
		for n in 0..WRITERS {
			let held = &held;
			scope.spawn(move || {
				plugin(
					&held.path,
					"await store.ensureProject(run, ROOT, null, NOW)
					const s = await store.linkSession(run, { project: ROOT,
					  claudeSession: 'c' + rest[0], name: 'x', topic: null,
					  topicAskedAt: null }, NOW)
					for (let i = 0; i < 4; i++) await store.openDecision(run,
					  { project: ROOT, ledgerSession: s, title: 'theirs',
					    options: [], source: 'tool', sessionId: 'c' + rest[0],
					    status: 'open', resolution: null }, 'agent', NOW)",
					&n.to_string(),
				)
			});
			scope.spawn(move || {
				for _ in 0..EACH {
					held.ledger()
						.open_decision(&project(), None, "ours", &[])
						.expect("it waits its turn");
				}
			});
		}
	});
	let contents = held.ledger().contents(ROOT).expect("it reads");
	let titled = |title: &str| {
		contents
			.items
			.iter()
			.filter(|item| item.title == title)
			.count()
	};
	assert_eq!(titled("ours"), WRITERS * EACH);
	assert_eq!(titled("theirs"), WRITERS * EACH);
	assert!(contents.items.iter().all(|item| matches!(
		item.kind,
		ItemKind::Decision {
			settlement: None,
			..
		}
	)));
	let sound: String = held
		.raw()
		.query_row("PRAGMA integrity_check", [], |row| row.get(0))
		.expect("the ledger answers");
	assert_eq!(sound, "ok");
	let seen = plugin(
		&held.path,
		"console.log((await store.load(run)).items.length)",
		"",
	);
	assert_eq!(seen, json!(2 * WRITERS * EACH));
}
