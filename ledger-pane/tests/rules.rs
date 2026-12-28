//! The ledger's rules that the plugin has no part in, and so are not among
//! the shared cases: how a chat of another agent's comes by its ledger
//! session, and keeps it.

mod common;

use std::thread;

use common::{Held, ROOT, project};
use ledger_pane::{
	item::{By, ItemKind, Outcome, Raiser, Said, Settlement},
	project::Project,
	store::{
		AnswerOutcome, EditOutcome, Ledger, LedgerError, NewTicket,
		SettleOutcome, Standing, Target, TicketOutcome,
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
		.settle_decision(ROOT, "D-0000", &resolved("x"), By::Agent(&nobody))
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
							By::Agent(&Raiser::unnamed()),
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
			"UPDATE compatibility SET oldest_reader = 7;
			 PRAGMA user_version = 7;",
		)
		.expect("the version can be set");
	let refused = ledger.open_decision(&project(), None, "Which?", &[]);
	assert!(matches!(refused, Err(LedgerError::Newer(7))));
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
	let settled =
		ledger.settle_decision(ROOT, id, &resolved("x"), By::Agent(&nobody));
	assert_eq!(settled.expect("it reads"), SettleOutcome::Unfamiliar);
	let edited = ledger.edit_decision(ROOT, id, Some("Now?"), None, &nobody);
	assert_eq!(edited.expect("it reads"), EditOutcome::Unfamiliar);
}

/// `bd` is asked about its own, so a bead marked here would be put back, and
/// the person told something that is not so.
#[test]
fn a_bead_is_not_marked_by_hand() {
	let held = Held::new();
	let mut ledger = held.ledger();
	ledger
		.track_ticket(
			&project(),
			None,
			&NewTicket {
				tracker: "bd".to_owned(),
				..ticket("ab-1")
			},
		)
		.expect("it is written");
	let is_marked = ledger.mark_ticket(ROOT, "bd", "ab-1", false);
	assert!(!is_marked.expect("it reads"));
	let items = ledger.contents(ROOT).expect("it reads").items;
	assert!(items[0].is_outstanding());
}

/// A decision's ID is no ticket's, and a decision is dropped, not removed: it
/// is the record of what the agent asked.
#[test]
fn only_a_ticket_is_untracked() {
	let held = Held::new();
	let mut ledger = held.ledger();
	let opened = ledger
		.open_decision(&project(), None, "Which store?", &[])
		.expect("it is written");
	assert!(!ledger.untrack(ROOT, "", &opened.id).expect("it reads"));
	assert!(!ledger.untrack(ROOT, "jira", "PROJ-9").expect("it reads"));
	assert_eq!(ledger.contents(ROOT).expect("it reads").items.len(), 1);
	let changes: i64 = held
		.raw()
		.query_row(
			"SELECT COUNT(*) FROM events WHERE actor = 'person'",
			[],
			|row| row.get(0),
		)
		.expect("the ledger answers");
	assert_eq!(changes, 0);
}

/// The person chooses where to go by what waits there, in every project.
#[test]
fn projects_are_counted_by_what_waits_in_them() {
	let held = Held::new();
	let mut ledger = held.ledger();
	let other = Project {
		root: "/work/other".to_owned(),
		remote: None,
	};
	let settled = ledger
		.open_decision(&project(), None, "Which store?", &[])
		.expect("it is written");
	ledger
		.settle_decision(ROOT, &settled.id, &resolved("x"), By::Person)
		.expect("it is written");
	for title in ["One?", "Two?"] {
		ledger
			.open_decision(&other, None, title, &[])
			.expect("it is written");
	}
	for (id, is_open) in [("1", true), ("2", false)] {
		ledger
			.track_ticket(
				&other,
				None,
				&NewTicket {
					is_open,
					..ticket(id)
				},
			)
			.expect("it is written");
	}
	let found: Vec<(String, u32, u32)> = ledger
		.projects()
		.expect("it reads")
		.into_iter()
		.map(|one| (one.root, one.decisions, one.tickets))
		.collect();
	let expected = [(other.root, 2, 1), (ROOT.to_owned(), 0, 0)];
	assert_eq!(found, expected);
}

/// A field may be open for a long while, and the agent may turn its question
/// around meanwhile: `No` would then settle the opposite.
#[test]
fn the_person_settles_only_the_wording_they_read() {
	let held = Held::new();
	let mut ledger = held.ledger();
	let opened = ledger
		.open_decision(&project(), None, "Delete the copies?", &[])
		.expect("it is written");
	let raiser = Raiser::unnamed();
	ledger
		.edit_decision(ROOT, &opened.id, Some("Keep them?"), None, &raiser)
		.expect("it is written");
	let mut settle = |seen: Option<&str>| {
		ledger
			.settle_as_read(ROOT, &opened.id, &resolved("No"), seen)
			.expect("the ledger answers")
	};
	assert_eq!(settle(None), SettleOutcome::Reworded);
	let read = held.ledger().contents(ROOT).expect("it reads");
	let ItemKind::Decision { edited_at, .. } = &read.items[0].kind else {
		panic!("it is a decision");
	};
	assert_eq!(settle(edited_at.as_deref()), SettleOutcome::Settled);
}

/// A topic may be cleared while an item is on its way to it, and a ledger
/// session of another project may have the ID of one here.
#[test]
fn an_item_goes_nowhere_that_is_gone_or_another_projects() {
	let held = Held::new();
	let mut ledger = held.ledger();
	let opened = ledger
		.open_decision(&project(), None, "Which store?", &[])
		.expect("it is written");
	let other = Project {
		root: "/work/other".to_owned(),
		remote: None,
	};
	let theirs = ledger
		.open_decision(&other, None, "Theirs?", &[])
		.expect("it is written");
	let topic = Some("T-0404".to_owned());
	for target in [
		Target::New {
			topic,
			name: "Dec 23".to_owned(),
		},
		Target::Session(theirs.begun.expect("a session was begun")),
	] {
		let moved = ledger.move_item(ROOT, "", &opened.id, &target);
		assert_eq!(moved.expect("the ledger answers"), None);
	}
	assert_eq!((count(&held, "sessions"), count(&held, "events")), (2, 2));
}

/// Opens as many decisions of one chat's as are asked for, and gives their
/// IDs. While one of them is unanswered, answers to the others are held.
fn asked(ledger: &mut Ledger, many: usize) -> Vec<String> {
	let mut chat = None;
	(0..many)
		.map(|_| {
			let opened = ledger
				.open_decision(&project(), chat.as_ref(), "Which?", &[])
				.expect("it is written");
			if let Some(session) = opened.begun {
				chat = Some(Raiser::chat(&session));
			}
			opened.id
		})
		.collect()
}

/// The person may answer in one window while they leave the batch in another.
/// Whichever is first, every answer is sent once and none is left held.
#[test]
fn an_answer_given_as_the_batch_is_left_is_sent_once() {
	let held = Held::new();
	let mut ledger = held.ledger();
	// The last is never answered.
	let ids = asked(&mut ledger, 41);
	for pair in ids.as_chunks::<2>().0 {
		ledger.begin_batch().expect("it is written");
		let answer = |id: &str| {
			let said = Said::Reply(id.to_owned());
			let given = held.ledger().answer(ROOT, id, &said, None);
			given.expect("it is written");
		};
		answer(&pair[0]);
		assert_eq!(count(&held, "held_answers"), 1);
		thread::scope(|scope| {
			scope.spawn(|| answer(&pair[1]));
			scope.spawn(|| held.ledger().leave_batch().expect("it is sent"));
		});
		assert_eq!(count(&held, "held_answers"), 0);
	}
	assert_eq!(count(&held, "events WHERE action = 'replied'"), 40);
}

/// A computer's clock may be set back between a question and its answer.
#[test]
fn an_answer_stands_though_the_clock_was_set_back() {
	let held = Held::new();
	let mut ledger = held.ledger();
	let asked = ledger
		.open_decision(&project(), None, "Which?", &[])
		.expect("it is written");
	let nobody = Raiser::unnamed();
	ledger
		.edit_decision(ROOT, &asked.id, Some("Which one?"), None, &nobody)
		.expect("it is written");
	held.raw()
		.execute_batch("UPDATE events SET at = '2999-01-01T00:00:00.000Z'")
		.expect("the events can be changed");
	let said = Said::Reply("this".to_owned());
	let seen = Some("2999-01-01T00:00:00.000Z");
	let given = ledger.answer(ROOT, &asked.id, &said, seen);
	assert_eq!(given.expect("it is written"), AnswerOutcome::Saved);
}

/// What an older program does to a decision settled and opened again: it
/// knows of no held answer to let go of.
fn reopened_by_an_older_one(held: &Held, id: &str) {
	held.raw()
		.execute(
			"INSERT INTO events (project, item_id, title, session_id, at,
			   actor, action)
			 VALUES (?1, ?2, 'Which?', 's', strftime('%Y-%m-%dT%H:%M:%fZ'),
			   'person', 'reopened')",
			(ROOT, id),
		)
		.expect("the event can be written");
}

/// Holds an answer to the first of two decisions, and gives their IDs.
fn holding(held: &Held) -> Vec<String> {
	let mut ledger = held.ledger();
	let ids = asked(&mut ledger, 2);
	ledger.begin_batch().expect("it is written");
	let said = Said::Reply("this".to_owned());
	let given = ledger.answer(ROOT, &ids[0], &said, None);
	assert_eq!(given.expect("it is written"), AnswerOutcome::Held);
	ids
}

/// `SQLite` gives the number of a deleted last event to the next one, and
/// clearing deletes events: the number alone would miss what was done.
#[test]
fn a_reopening_is_noticed_though_events_were_deleted() {
	let held = Held::new();
	let ids = holding(&held);
	held.raw()
		.execute_batch("DELETE FROM events")
		.expect("events can go");
	thread::sleep(std::time::Duration::from_millis(5));
	reopened_by_an_older_one(&held, &ids[0]);
	assert_eq!(held.ledger().leave_batch().expect("it is written"), 0);
}

/// Two programs may write within one tick of the clock, or it may be set
/// back after an answer: the time alone would miss what was done.
#[test]
fn a_reopening_is_noticed_whatever_the_clock_says() {
	let held = Held::new();
	let ids = holding(&held);
	held.raw()
		.execute_batch("UPDATE held_answers SET at = '2999-01-01'")
		.expect("the row can be changed");
	reopened_by_an_older_one(&held, &ids[0]);
	assert_eq!(held.ledger().leave_batch().expect("it is written"), 0);
}

/// The plugin prunes old events, those of open decisions too, and a held
/// answer may wait longer. It must not then be sent to other words.
#[test]
fn a_rewording_is_noticed_though_its_event_was_pruned() {
	let held = Held::new();
	let ids = holding(&held);
	let nobody = Raiser::unnamed();
	held.ledger()
		.edit_decision(ROOT, &ids[0], Some("Delete it?"), None, &nobody)
		.expect("it is written");
	held.raw()
		.execute_batch("DELETE FROM events")
		.expect("events can go");
	assert_eq!(held.ledger().leave_batch().expect("it is written"), 0);
}

/// What a project's row counts and what is taken back from it is its own, and
/// an answer that would not be sent is not counted.
#[test]
fn a_projects_held_answers_are_its_own() {
	let held = Held::new();
	let mut ledger = held.ledger();
	let elsewhere = Project {
		root: "/work/elsewhere".to_owned(),
		remote: None,
	};
	let ids = asked(&mut ledger, 4);
	let first = ledger
		.open_decision(&elsewhere, None, "One?", &[])
		.expect("it is written");
	let chat = first.begun.map(|session| Raiser::chat(&session));
	ledger
		.open_decision(&elsewhere, chat.as_ref(), "Two?", &[])
		.expect("it is written");
	// Sent, it is neither held nor left.
	let sent = Said::Reply("that".to_owned());
	let outcome = ledger.answer(ROOT, &ids[2], &sent, None);
	assert_eq!(outcome.expect("it is written"), AnswerOutcome::Saved);
	ledger.begin_batch().expect("it is written");
	let said = Said::Reply("this".to_owned());
	let given = [
		(ROOT, &ids[0]),
		(ROOT, &ids[1]),
		(&*elsewhere.root, &first.id),
	];
	for (root, id) in given {
		let outcome = ledger.answer(root, id, &said, None);
		assert_eq!(outcome.expect("it is written"), AnswerOutcome::Held);
	}
	ledger
		.edit_decision(ROOT, &ids[1], Some("Whom?"), None, &Raiser::unnamed())
		.expect("it is written");
	let counts = |ledger: &mut Ledger| {
		let projects = ledger.projects().expect("it reads");
		let of = |root: &str| {
			projects
				.iter()
				.find(|one| one.root == root)
				.map(|one| (one.held, one.left))
		};
		[of(ROOT), of(&elsewhere.root)]
	};
	assert_eq!(counts(&mut ledger), [Some((1, 2)), Some((1, 1))]);
	assert_eq!(ledger.batch().expect("it reads").held, 2);
	let standing = ledger.held_decisions().expect("it reads");
	let own = |root: &str, id: &str| (root.to_owned(), id.to_owned());
	assert_eq!(
		standing,
		[own(ROOT, &ids[0]), own(&elsewhere.root, &first.id)]
	);
	let of = |ledger: &Ledger, id: &str| {
		ledger.standing(ROOT, id).expect("it reads")
	};
	assert_eq!(of(&ledger, &ids[0]), Standing::Open);
	assert_eq!(of(&ledger, &first.id), Standing::Gone);
	let dropped = Settlement {
		outcome: Outcome::Dropped,
		words: None,
	};
	ledger
		.settle_decision(ROOT, &ids[0], &dropped, By::Person)
		.expect("it is written");
	assert_eq!(of(&ledger, &ids[0]), Standing::Settled(Outcome::Dropped));
}

/// Decisions of a chat that is closed go to another as the person says, with
/// the answers that no chat was sent; what was settled, and what others asked,
/// stays.
#[test]
fn decisions_are_given_to_another_chat_with_their_answers() {
	let held = Held::new();
	let mut ledger = held.ledger();
	let ids: Vec<String> = ["Sent", "Held", "Bare", "Settled", "Other's"]
		.iter()
		.map(|title| {
			let opened = ledger
				.open_decision(&project(), None, title, &["Yes".to_owned()])
				.expect("it is written");
			opened.id
		})
		.collect();
	let raw = held.raw();
	raw.execute("UPDATE items SET session_id = 'old'", [])
		.expect("it is written");
	raw.execute(
		"UPDATE items SET session_id = 'third' WHERE id = ?1",
		[&ids[4]],
	)
	.expect("it is written");
	let yes = Said::Option("Yes".to_owned());
	ledger.answer(ROOT, &ids[0], &yes, None).expect("written");
	ledger.begin_batch().expect("written");
	ledger.answer(ROOT, &ids[1], &yes, None).expect("written");
	ledger
		.settle_as_read(ROOT, &ids[3], &resolved("done"), None)
		.expect("written");
	let all: Vec<&str> = ids.iter().map(String::as_str).collect();
	assert_eq!(ledger.give(ROOT, &all, "old", "new").expect("written"), 3);
	let of = |query: &str| -> Vec<(String, String)> {
		raw.prepare(query)
			.expect("it is SQL")
			.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
			.expect("it reads")
			.map(|row| row.expect("a row"))
			.collect()
	};
	let owners = of("SELECT id, session_id FROM items");
	for (id, owner) in ids.iter().zip(["new", "new", "new", "old", "third"]) {
		assert!(
			owners.contains(&(id.clone(), owner.to_owned())),
			"{owners:?}"
		);
	}
	let to = |id: &str| (id.to_owned(), "new".to_owned());
	let waits = "SELECT item_id, session_id FROM events
		WHERE action = 'answered' AND delivered = 0";
	assert_eq!(of(waits), [to(&ids[0])]);
	let kept = "SELECT item_id, receiver FROM held_answers";
	assert_eq!(of(kept), [to(&ids[1])]);
	// What is sent later goes to the new one as well, and it is done once.
	ledger.leave_batch().expect("written");
	assert_eq!(of(waits).len(), 2);
	assert_eq!(ledger.give(ROOT, &all, "old", "new").expect("written"), 0);
}
