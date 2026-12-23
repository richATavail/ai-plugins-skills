//! The ledger's rules that the plugin has no part in, and so are not among
//! the shared cases: how a chat of another agent's comes by its ledger
//! session, and keeps it.

mod common;

use std::thread;

use common::{Held, ROOT, project};
use ledger_pane::{
	item::{ItemKind, Outcome, Raiser, Settlement},
	project::Project,
	store::{
		EditOutcome, LedgerError, NewTicket, SettleOutcome, TicketOutcome,
	},
};

/// How many rows a table has.
fn count(held: &Held, table: &str) -> i64 {
	held.raw()
		.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
			row.get(0)
		})
		.expect("the ledger answers")
}

/// A decision resolved in the given words.
fn resolved(words: &str) -> Settlement {
	Settlement {
		outcome: Outcome::Resolved,
		words: Some(words.to_owned()),
	}
}

/// A ticket not yet recorded.
fn ticket(id: &str) -> NewTicket {
	NewTicket {
		tracker: "jira".to_owned(),
		id: id.to_owned(),
		title: "Fix login".to_owned(),
		status: String::new(),
		is_open: true,
		url: None,
	}
}

/// A chat is known by the ledger session its first recording began, and the
/// plugin tells by the mark on its items that they are not Claude's.
#[test]
fn a_first_recording_begins_the_chats_ledger_session() {
	let held = Held::new();
	let mut ledger = held.ledger();
	let first = ledger
		.open_decision(&project(), None, "Which store?", &[])
		.expect("it is written");
	let session = first.begun.expect("a ledger session was begun");
	let chat = Raiser::chat(&session);
	let second = ledger
		.track_ticket(&project(), Some(&chat), &ticket("PROJ-1"))
		.expect("it is written");
	assert_eq!(second, TicketOutcome::Tracked { begun: None });
	assert_eq!(count(&held, "sessions"), 1);
	let contents = ledger.contents(ROOT).expect("it reads");
	assert_eq!(contents.items.len(), 2);
	for item in contents.items {
		assert_eq!(item.ledger_session, session);
		assert_eq!(item.raiser.as_str(), format!("mcp:{session}"));
	}
}

/// The person would otherwise find empty ledger sessions left by calls that
/// recorded nothing.
#[test]
fn what_records_nothing_begins_no_ledger_session() {
	let held = Held::new();
	let mut ledger = held.ledger();
	let begin = ledger
		.track_ticket(&project(), None, &ticket("PROJ-1"))
		.expect("it is written");
	assert!(matches!(begin, TicketOutcome::Tracked { begun: Some(_) }));
	let again = ledger
		.track_ticket(&project(), None, &ticket("PROJ-1"))
		.expect("it is written");
	assert_eq!(again, TicketOutcome::Already);
	let nobody = Raiser::unnamed();
	let settled = ledger
		.settle_decision(ROOT, "D-0000", &resolved("x"), &nobody)
		.expect("it is written");
	assert_eq!(settled, SettleOutcome::Missing);
	assert_eq!(count(&held, "sessions"), 1);
}

/// The person may have Claude continue an agent's ledger session, which can
/// fold it into another. The agent goes on with the ID it was given, and its
/// work must follow.
#[test]
fn a_chat_follows_its_ledger_session_into_another() {
	let held = Held::new();
	let mut ledger = held.ledger();
	let mut begin = |title| {
		ledger
			.open_decision(&project(), None, title, &[])
			.expect("it is written")
			.begun
			.expect("a ledger session was begun")
	};
	let (own, other) = (begin("Mine"), begin("Another's"));
	held.raw()
		.execute_batch(&format!(
			"BEGIN;
			 UPDATE items SET ledger_session = '{other}';
			 UPDATE session_links SET ledger_session = '{other}';
			 DELETE FROM sessions WHERE id = '{own}';
			 COMMIT;"
		))
		.expect("the session can be continued");
	let chat = Raiser::chat(&own);
	let found = ledger.session_of(ROOT, &chat).expect("it reads");
	assert_eq!(found, Some(other.clone()));
	let more = ledger
		.open_decision(&project(), Some(&chat), "More", &[])
		.expect("it is written");
	assert_eq!(more.begun, None);
	let contents = ledger.contents(ROOT).expect("it reads");
	assert!(contents.items.iter().all(|i| i.ledger_session == other));
}

/// An agent sees other chats' ledger sessions in what it reads. Taking one of
/// Claude's for its own, it would be told what is Claude's to hear.
#[test]
fn a_ledger_session_of_claudes_or_another_projects_is_not_a_chats() {
	let held = Held::new();
	let mut ledger = held.ledger();
	let elsewhere = Project {
		root: "/work/other".to_owned(),
		remote: None,
	};
	let theirs = ledger
		.open_decision(&elsewhere, None, "Theirs", &[])
		.expect("it is written")
		.begun
		.expect("a ledger session was begun");
	held.raw()
		.execute_batch(&format!(
			"INSERT INTO projects (root, first_seen) VALUES ('{ROOT}', 'x');
			 INSERT INTO sessions (project, id, name, name_source, created_at,
			   updated_at) VALUES ('{ROOT}', 'S-C1AD', 'x', 'date', 'x', 'x');
			 INSERT INTO session_links VALUES ('uuid', '{ROOT}', 'S-C1AD', 'x');"
		))
		.expect("Claude's session can be written");
	for given in ["S-C1AD", &theirs, "S-0000", "uuid", ""] {
		let chat = Raiser::chat(given);
		let found = ledger.session_of(ROOT, &chat).expect("it reads");
		assert_eq!(found, None, "{given}");
	}
}

/// Two projects may each have a chat of the same name, and one must not be
/// told, or use up, what is the other's.
#[test]
fn a_chat_is_told_only_what_is_its_projects() {
	let held = Held::new();
	let mut ledger = held.ledger();
	let chat = Raiser::chat("S-0001");
	held.raw()
		.execute_batch(
			"INSERT INTO events (project, item_id, title, session_id, at,
			   actor, action)
			 VALUES ('/work/other', 'D-1', 'x', 'mcp:S-0001', 'x', 'person',
			   'dropped');",
		)
		.expect("the event can be written");
	let told = |project: &str, ledger: &mut ledger_pane::store::Ledger| {
		ledger
			.take_changes(project, &chat, || true)
			.expect("it reads")
			.len()
	};
	assert_eq!(told(ROOT, &mut ledger), 0);
	assert_eq!(told("/work/other", &mut ledger), 1);
	assert_eq!(told("/work/other", &mut ledger), 0);
}

/// Several agents and the person may settle one decision at the same moment:
/// one outcome is kept, and everyone else learns which.
#[test]
fn of_many_settling_one_decision_one_does() {
	let held = Held::new();
	let opened = held
		.ledger()
		.open_decision(&project(), None, "Which store?", &[])
		.expect("it is written");
	let outcomes: Vec<(String, SettleOutcome)> = thread::scope(|scope| {
		let settling: Vec<_> = (0..12)
			.map(|n| {
				let (held, id) = (&held, &opened.id);
				scope.spawn(move || {
					let words = format!("choice {n}");
					let outcome = held
						.ledger()
						.settle_decision(
							ROOT,
							id,
							&resolved(&words),
							&Raiser::unnamed(),
						)
						.expect("it waits its turn");
					(words, outcome)
				})
			})
			.collect();
		settling
			.into_iter()
			.map(|one| one.join().expect("it does not panic"))
			.collect()
	});
	let first: Vec<_> = outcomes
		.iter()
		.filter(|(_, outcome)| *outcome == SettleOutcome::Settled)
		.collect();
	assert_eq!(first.len(), 1);
	let standing = SettleOutcome::Already(resolved(&first[0].0));
	let others = outcomes.iter().filter(|one| *one != first[0]);
	assert!(others.into_iter().all(|(_, outcome)| *outcome == standing));
}

/// A client that gives up on a call gets no answer to it. What the ledger
/// tells once, such as how the person settled something they then cleared,
/// must be there for the next.
#[test]
fn what_no_one_waits_for_is_not_marked_told() {
	let held = Held::new();
	let mut ledger = held.ledger();
	held.raw()
		.execute_batch(&format!(
			"INSERT INTO events (project, item_id, title, session_id, at,
			   actor, action)
			 VALUES ('{ROOT}', 'D-1', 'x', 'mcp:S-1', 'x', 'person', 'moved')"
		))
		.expect("the event can be written");
	let chat = Raiser::chat("S-1");
	let mut told = |is_awaited: bool| {
		let changes = ledger.take_changes(ROOT, &chat, || is_awaited);
		changes.expect("it is written").len()
	};
	assert_eq!(told(false), 0);
	assert_eq!(told(true), 1);
	assert_eq!(told(true), 0);
}

/// The plugin may upgrade the ledger while a call waits its turn to write,
/// and what this program would write may then no longer be right.
#[test]
fn nothing_is_written_to_a_ledger_upgraded_meanwhile() {
	let held = Held::new();
	let mut ledger = held.ledger();
	held.raw()
		.execute_batch(
			"UPDATE compatibility SET oldest_reader = 5;
			 PRAGMA user_version = 5;",
		)
		.expect("the version can be set");
	let refused = ledger.open_decision(&project(), None, "Which?", &[]);
	assert!(matches!(refused, Err(LedgerError::Newer(5))));
	assert_eq!(count(&held, "items"), 0);
}

/// Another version may offer something else than text as an option, and that
/// must not keep an agent from everything else in the project.
#[test]
fn a_row_of_another_versions_stops_no_answer() {
	let held = Held::new();
	let mut ledger = held.ledger();
	ledger
		.open_decision(&project(), None, "Which?", &["a".to_owned()])
		.expect("it is written");
	held.raw()
		.execute_batch(
			r#"UPDATE items SET status = 'waiting', options = '[1, "a"]'"#,
		)
		.expect("the row can be changed");
	let contents = ledger.contents(ROOT).expect("it reads");
	assert!(matches!(
		&contents.items[0].kind,
		ItemKind::Decision { settlement: None, options, .. }
			if options == &["1", "a"]
	));
	// Neither settled nor open as this version knows it: calling it either
	// would be untrue.
	let (id, nobody) = (contents.items[0].id.as_str(), Raiser::unnamed());
	let settled = ledger.settle_decision(ROOT, id, &resolved("x"), &nobody);
	assert_eq!(settled.expect("it reads"), SettleOutcome::Unfamiliar);
	let edited = ledger.edit_decision(ROOT, id, Some("Now?"), None, &nobody);
	assert_eq!(edited.expect("it reads"), EditOutcome::Unfamiliar);
}
