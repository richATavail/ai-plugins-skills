//! The person's questions for the agent, past what the shared cases hold both
//! programs to: the rows of foreman's plan, a topic that goes, and many
//! programs at once.

mod common;

use std::{fs, thread, time::SystemTime};

use common::{Held, ROOT, project};
use ledger_pane::{
	item::{Question, Speaker},
	store::{Ledger, Reply},
	telling,
};

/// The questions of the project, the oldest first.
fn all(ledger: &mut Ledger) -> Vec<Question> {
	let mut found = ledger.contents(ROOT).expect("it reads").questions;
	found.reverse();
	found
}

/// Puts one down in no topic.
fn put(ledger: &mut Ledger, words: &str) -> String {
	ledger
		.put_question(&project(), None, words, false)
		.expect("it is written")
}

/// The row comes, changes and goes with the plan, and a plan that says nothing
/// new writes nothing, by which every open pane would read the ledger again.
#[test]
fn a_question_shows_the_row_of_its_bead() {
	let held = Held::new();
	let mut ledger = held.ledger();
	let id = put(&mut ledger, "Could it take a date?");
	put(&mut ledger, "Another?");
	let mut row = |rows: &[(&str, &str)]| {
		let rows: Vec<(String, String)> = rows
			.iter()
			.map(|(bead, row)| ((*bead).to_owned(), (*row).to_owned()))
			.collect();
		ledger.set_plan_rows(ROOT, &rows).expect("it is written");
		let found = all(&mut ledger);
		assert!(
			found
				.iter()
				.filter(|it| it.id != id)
				.all(|it| it.plan_row.is_none())
		);
		found
			.into_iter()
			.find(|it| it.id == id)
			.expect("it is there")
			.plan_row
	};
	assert_eq!(row(&[("ws-1", "P-2 D")]), None);
	held.ledger()
		.give_question_bead(ROOT, &id, "ws-1")
		.expect("it is written");
	assert_eq!(row(&[("ws-1", "P-2 D")]).as_deref(), Some("P-2 D"));
	let raw = held.raw();
	let version = || -> i64 {
		raw.query_row("PRAGMA data_version", [], |row| row.get(0))
			.expect("the ledger answers")
	};
	let before = version();
	assert_eq!(row(&[("ws-1", "P-2 D")]).as_deref(), Some("P-2 D"));
	assert_eq!(version(), before, "nothing new was written");
	assert_eq!(row(&[("ws-1", "P-2 E")]).as_deref(), Some("P-2 E"));
	assert_eq!(row(&[("ws-2", "P-2 D")]), None);
}

/// An older plugin may delete a topic and know nothing of the question in it.
#[test]
fn a_question_outlives_its_topic() {
	let held = Held::new();
	let mut ledger = held.ledger();
	put(&mut ledger, "First?");
	let topic = "INSERT INTO topics (project, id, name, created_at, updated_at)
		VALUES (?1, 'T-0001', 'Parser', '', '')";
	held.raw().execute(topic, [ROOT]).expect("it is written");
	ledger
		.put_question(&project(), Some("T-0001"), "Why?", true)
		.expect("it is written");
	let waiting = |ledger: &Ledger, topic| {
		let found = ledger.questions_waiting(ROOT, topic).expect("it reads");
		found.into_iter().map(|it| it.topic).collect::<Vec<_>>()
	};
	let in_topic = Some("T-0001".to_owned());
	assert_eq!(waiting(&ledger, Some("T-0001")), [in_topic]);
	assert_eq!(waiting(&ledger, None).len(), 2);
	held.raw()
		.execute("DELETE FROM topics", [])
		.expect("the topic can go");
	assert_eq!(waiting(&ledger, None), [None, None]);
}

/// The person writes in one program while the agent answers in another.
#[test]
fn nothing_said_at_once_is_lost() {
	let held = Held::new();
	let id = put(&mut held.ledger(), "Why?");
	thread::scope(|scope| {
		for at in 0..6 {
			let (held, id) = (&held, &id);
			scope.spawn(move || {
				let words = format!("more {at}");
				let is_there =
					held.ledger().write_on_question(ROOT, id, &words);
				assert!(is_there.expect("it is written"));
			});
			scope.spawn(move || {
				let words = format!("answer {at}");
				let reply = held
					.ledger()
					.answer_question(ROOT, id, "one", (&words, false))
					.expect("it is written");
				assert!(matches!(reply, Reply::Taken | Reply::More(_)));
			});
		}
	});
	let said = all(&mut held.ledger()).remove(0).said;
	assert_eq!(said.len(), 13);
	let count = |who| said.iter().filter(|it| it.who == who).count();
	assert_eq!((count(Speaker::Person), count(Speaker::Agent)), (7, 6));
}

/// A program that contains this one gives a chat what waits for it, once: of
/// its topic and of none, and not what another open chat was given.
#[test]
fn a_chat_takes_what_waits_for_it_once() {
	let held = Held::new();
	assert_eq!(
		telling::take(&held.path, ROOT, "one").map_err(drop),
		Ok(vec![])
	);
	let mut ledger = held.ledger();
	let run = |sql: &str| {
		held.raw().execute_batch(sql).expect("it is written");
	};
	run(&format!(
		"INSERT INTO projects (root, first_seen)
		   VALUES ('{ROOT}', '') ON CONFLICT DO NOTHING;
		 INSERT INTO topics (project, id, name, created_at, updated_at) VALUES
		   ('{ROOT}', 'T-0001', 'Parser', '', ''),
		   ('{ROOT}', 'T-0002', 'View', '', '');
		 INSERT INTO sessions (project, id, topic, name, name_source,
		   created_at, updated_at)
		   VALUES ('{ROOT}', 'S-0001', 'T-0001', 'One', 'date', '', '');
		 INSERT INTO session_links (claude_session, project, ledger_session,
		   linked_at) VALUES ('one', '{ROOT}', 'S-0001', '');"
	));
	let mut ask = |topic: Option<&str>, words: &str| {
		ledger
			.put_question(&project(), topic, words, false)
			.expect("it is written")
	};
	let ids = [ask(Some("T-0001"), "Why?"), ask(None, "And how?")];
	let other = ask(Some("T-0002"), "Which?");
	let take = |chat: &str| {
		let taken = telling::take(&held.path, ROOT, chat).expect("it reads");
		let words = telling::words(&taken);
		let mut taken: Vec<String> =
			taken.into_iter().map(|one| one.question.id).collect();
		taken.sort_unstable();
		(taken, words)
	};
	let mut both = ids.to_vec();
	both.sort_unstable();
	let (taken, words) = take("one");
	assert_eq!(taken, both);
	assert!(words.contains(&format!("{}: Why?", ids[0])), "{words}");
	assert!(words.contains("2 questions") && !words.contains(&other));
	assert_eq!(take("one").0, Vec::<String>::new());
	// Another chat gets the one in no topic once the first is closed.
	let signs = held.path.with_file_name("chats");
	fs::create_dir_all(&signs).expect("it is made");
	let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
	let now = now.expect("a clock").as_millis();
	let sign = format!(r#"{{"project":"{ROOT}","at":{now}}}"#);
	fs::write(signs.join("one.json"), &sign).expect("it is written");
	assert_eq!(take("two").0, Vec::<String>::new());
	fs::remove_file(signs.join("one.json")).expect("it is gone");
	assert_eq!(take("two").0, [ids[1].clone()]);
	fs::write(signs.join("two.json"), sign).expect("it is written");
	// Written on, it is told again: whole, as the chat does not say what it
	// still has.
	held.ledger()
		.write_on_question(ROOT, &ids[0], "Well?")
		.expect("it is written");
	let (taken, words) = take("one");
	assert_eq!(taken, [ids[0].clone()]);
	assert!(words.contains("Why?\nWell?"), "{words}");
	// Where the chat says that it still has all of it, it gets what is new.
	let write = |words: &str| {
		let mut ledger = held.ledger();
		let is_written = ledger.write_on_question(ROOT, &ids[0], words);
		is_written.expect("it is written")
	};
	let keeps_since = |since: &str| {
		let sign =
			format!(r#"{{"project":"{ROOT}","at":{now},"since":"{since}"}}"#);
		fs::write(signs.join("one.json"), sign).expect("it is written");
	};
	keeps_since("2000-01-01T00:00:00.000Z");
	write("And then?");
	let words = take("one").1;
	assert!(words.contains("all of it): And then?"), "{words}");
	assert!(!words.contains("Well?"), "{words}");
	// It was compacted since it was told: it gets the whole again.
	keeps_since("2999-01-01T00:00:00.000Z");
	write("Hm?");
	let words = take("one").1;
	assert!(words.contains("Why?\nWell?\nAnd then?\nHm?"), "{words}");
	// And so does another chat, once this one is closed.
	fs::remove_file(signs.join("one.json")).expect("it is gone");
	write("Now?");
	let mut ledger = held.ledger();
	let moved = ledger.contents(ROOT).expect("it reads").questions;
	assert!(moved.iter().any(|one| one.id == ids[0] && !one.is_told));
}
