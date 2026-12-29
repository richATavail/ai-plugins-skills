//! One ledger used by the ledger's program and by the Claude Code plugin's own
//! code, which runs here over that program as it does in Claude Code.

#[path = "../../ledger-pane/tests/common/mod.rs"]
mod common;

use std::{path::Path, thread};

use common::{Held, ROOT, project};
use ledger_pane::item::{By, ItemKind, Outcome, Raiser, Said, Settlement};
use ledger_pane::store::AnswerOutcome;
use rusqlite::Connection;
use serde_json::{Value, json};

/// What every script begins with: the plugin's store, and a runner over the
/// ledger at `given.db`, through the program at `given.build`.
const PLUGIN: &str = "
import { execFile } from 'testing'
import * as store from 'HOOKS/store.ts'
import { programOf } from 'HOOKS/program.ts'
const { db, build, argument } = given
const program = programOf((job, input) => new Promise(resolve => {
  const child = execFile(build, ['plugin', job], (error, stdout, stderr) =>
    resolve({ exitCode: error?.code ?? 0, stdout, stderr }))
  child.stdin.end(input)
}))
const run = store.runnerOn(program, db)
const ROOT = '/work/project', NOW = new Date().toISOString()
await store.open(run)
";

/// Runs a script on the plugin's store, and gives what it exports.
fn plugin(db: &Path, script: &str, argument: &str) -> Value {
	let here = Path::new(env!("CARGO_MANIFEST_DIR"));
	let hooks = here.join("../plugins/claude-code/ledger-pane/hooks");
	// Such a path is whole on Windows too, and needs nothing escaped.
	let hooks = hooks.to_string_lossy().replace('\\', "/");
	std::fs::create_dir_all(db.parent().expect("it is in a folder"))
		.expect("a folder can be made");
	let build = std::env::var_os("LEDGER_PANE_PROGRAM").map_or_else(
		|| {
			let file = format!("ledger-pane{}", std::env::consts::EXE_SUFFIX);
			here.join("../ledger-pane/target/debug").join(file)
		},
		Into::into,
	);
	let given = json!({ "db": db, "build": build, "argument": argument });
	let source = format!("{}{script}", PLUGIN.replace("HOOKS", &hooks));
	plugin_tests::script(source, given).unwrap_or_else(|why| panic!("{why}"))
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
		export default { item, isSaved }",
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
		"const key = { project: ROOT, tracker: '', id: argument }
		export default await store.settleDecision(run, key,
		  { status: 'dropped', resolution: null }, 'person', 's1', NOW)",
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
	let held = Held::new();
	let begun = "await store.ensureProject(run, ROOT, null, NOW)
		const s = await store.linkSession(run, { project: ROOT,
		  claudeSession: 'chat-1', name: 'x', topic: null,
		  topicAskedAt: null }, NOW)
		export default await store.openDecision(run,
		  { project: ROOT, ledgerSession: s, title: 'Which store?',
		    options: ['SQLite'], source: 'tool', sessionId: 'chat-1',
		    status: 'open', resolution: null }, 'agent', NOW)";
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
		export default [chats, first.key.id, first.said,
		  await store.takeAnswers(run, chats)]",
		"",
	);
	let said = json!({"kind": "reply", "text": words});
	assert_eq!(taken, json!([["chat-1"], id, said, []]));
}

/// What the plugin leaves an agent when the person clears its work must be
/// found by the agent's name, whose ledger session is gone.
#[test]
fn word_of_a_clear_reaches_the_agent() {
	let held = Held::new();
	let opened = held
		.ledger()
		.open_decision(&project(), None, "Which store?", &[])
		.expect("it is written");
	let session = opened.begun.expect("a session was begun");
	plugin(
		&held.path,
		"await store.clearTier(run, { tier: 'session', project: ROOT,
		  session: argument }, 'Oct 22', 's1', NOW)",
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

/// A question whose message is held back is given to no chat, and the plugin
/// knows until when, since nothing is written once that is over.
#[test]
fn a_question_held_back_is_known_with_its_time() {
	let held = Held::new();
	let taken = plugin(
		&held.path,
		"const key = { project: ROOT, session: 's1', kind: 'chat' }
const of = async () => {
  const { questions, heldUntil } = await store.waitingQuestions(run, key)
  const left = heldUntil === null ? null : Date.parse(heldUntil) - Date.now()
  return [questions.length, left]
}
const id = await store.putQuestion(run, { project: ROOT, topic: null,
  words: 'Why?', isUrgent: false }, NOW)
const before = await of()
await store.holdQuestion(run, { project: ROOT, id }, 'Why?')
const during = await of()
await store.releaseQuestion(run, { project: ROOT, id })
export default [before, during, await of()]",
		"",
	);
	assert_eq!(
		(&taken[0], &taken[2]),
		(&json!([1, null]), &json!([1, null]))
	);
	assert_eq!(taken[1][0], json!(0));
	let left = taken[1][1].as_i64().expect("it is a time");
	assert!((90_000..=120_000).contains(&left), "{left}");
}

/// Both programs run all day beside each other. Nothing either writes may be
/// lost, and both must read all of it.
#[test]
fn both_write_one_ledger_at_once() {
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
					  claudeSession: 'c' + argument, name: 'x', topic: null,
					  topicAskedAt: null }, NOW)
					for (let i = 0; i < 4; i++) await store.openDecision(run,
					  { project: ROOT, ledgerSession: s, title: 'theirs',
					    options: [], source: 'tool', sessionId: 'c' + argument,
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
		"export default (await store.load(run)).items.length",
		"",
	);
	assert_eq!(seen, json!(2 * WRITERS * EACH));
}
