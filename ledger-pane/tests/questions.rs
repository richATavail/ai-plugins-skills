//! The person's questions for the agent, past what the shared cases hold both
//! programs to: the rows of foreman's plan, a topic that goes, and many
//! programs at once.

mod common;

use std::thread;

use common::{Held, ROOT, project};
use ledger_pane::{
	item::{Question, Speaker},
	store::{Ledger, Reply},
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
