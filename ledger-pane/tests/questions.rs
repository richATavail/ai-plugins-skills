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
	assert!(
		words.contains(&format!("{} (topic Parser): Why?", ids[0])),
		"{words}"
	);
	assert!(words.contains("2 questions") && !words.contains(&other));
	assert_eq!(take("one").0, Vec::<String>::new());
	// Another chat gets the one in no topic once the first is closed.
	let signs = held.path.with_file_name("chats");
	fs::create_dir_all(&signs).expect("it is made");
	let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
	let now = now.expect("a clock").as_millis();
	let sign = format!(r#"{{"project":"{ROOT}","at":{now}}}"#);
	fs::write(signs.join("one.json"), &sign).expect("it is written");
	fs::write(signs.join("two.json"), &sign).expect("it is written");
	assert_eq!(take("two").0, Vec::<String>::new());
	fs::remove_file(signs.join("one.json")).expect("it is gone");
	assert_eq!(take("two").0, [ids[1].clone()]);
	fs::write(signs.join("one.json"), sign).expect("it is written");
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

/// One in the background that nobody has come to takes none, and what it was
/// told by mistake goes whole to one that the person uses.
#[test]
fn a_chat_that_nobody_uses_takes_none_and_keeps_none() {
	let held = Held::new();
	let mut ledger = held.ledger();
	let id = put(&mut ledger, "Why?");
	let take = |chat: &str| {
		let taken = telling::take(&held.path, ROOT, chat).expect("it reads");
		let known = taken.iter().map(|it| it.known).collect::<Vec<_>>();
		(telling::words(&taken).contains(&id), known)
	};
	sign_with(&held, "worker", r#","attended":false"#);
	sign(&held, "one");
	assert_eq!(take("worker"), (false, vec![]));
	assert_eq!(given(&mut ledger, "worker"), std::slice::from_ref(&id));
	let answer = ledger.answer_question(ROOT, &id, "worker", ("So.", false));
	answer.expect("it is written");
	ledger
		.write_on_question(ROOT, &id, "And now?")
		.expect("it is written");
	assert_eq!(take("worker"), (false, vec![]));
	// Told that too, it is still not the worker's.
	assert_eq!(given(&mut ledger, "worker"), std::slice::from_ref(&id));
	assert_eq!(take("one"), (true, vec![0]));
	// One written to it waits until the person comes there.
	let to = (None, Some("worker"));
	ledger
		.put_question_for(&project(), to, "Which?", false)
		.expect("it is written");
	assert_eq!(take("one"), (false, vec![]));
	assert_eq!(take("worker"), (false, vec![]));
	sign_with(&held, "worker", r#","attended":true"#);
	assert_eq!(take("worker").1, [0]);
}

/// One without a sign may be a worker that has just begun: it is given nothing
/// until its sign says otherwise, and nothing is noted as told to it.
#[test]
fn a_chat_that_gave_no_sign_yet_takes_none() {
	let held = Held::new();
	let mut ledger = held.ledger();
	let id = put(&mut ledger, "Why?");
	let take = |chat: &str| {
		let taken = telling::take(&held.path, ROOT, chat).expect("it reads");
		taken.len()
	};
	sign(&held, "one");
	assert_eq!(take("worker"), 0);
	// Nor where its last sign is from before the computer slept.
	let chats = held.path.with_file_name("chats");
	let old = format!(r#"{{"project":"{ROOT}","at":1,"attended":true}}"#);
	fs::write(chats.join("worker.json"), old).expect("it is written");
	assert_eq!(take("worker"), 0);
	// Nor where every other chat has gone, and taken its sign along.
	for chat in ["one", "worker"] {
		let file = chats.join(format!("{chat}.json"));
		fs::remove_file(file).expect("it is gone");
	}
	assert_eq!(take("worker"), 0);
	let one = all(&mut ledger).remove(0);
	assert_eq!((one.id, one.told_to), (id, None));
	// It is still there once the chat says that the person uses it.
	sign_with(&held, "worker", r#","attended":true"#);
	assert_eq!(take("worker"), 1);
}

/// With foreman alone no chat signs, and the person's questions go out still.
#[test]
fn where_no_chat_ever_signed_one_is_given_what_waits() {
	let held = Held::new();
	let mut ledger = held.ledger();
	put(&mut ledger, "Why?");
	assert!(!held.path.with_file_name("chats").exists());
	let taken = telling::take(&held.path, ROOT, "one").expect("it reads");
	assert_eq!(taken.len(), 1);
}

/// The person picked the chat it is for, which says more than the topic.
#[test]
fn one_written_to_a_chat_goes_to_that_chat_alone() {
	let held = Held::new();
	let mut ledger = held.ledger();
	let to = |ledger: &mut Ledger, chat: &str| {
		ledger
			.put_question_for(&project(), (None, Some(chat)), "Why?", false)
			.expect("it is written")
	};
	let id = to(&mut ledger, "one");
	let take = |chat: &str| {
		let taken = telling::take(&held.path, ROOT, chat).expect("it reads");
		taken
			.into_iter()
			.map(|it| it.question.id)
			.collect::<Vec<_>>()
	};
	// Not even where that one is closed: it may be opened again.
	assert_eq!(take("two"), Vec::<String>::new());
	assert_eq!(take("one"), [id]);
	// What a chat has yet to be told goes on with its work.
	let next = to(&mut ledger, "one");
	let count = ledger.pass_questions(ROOT, "one", "two").expect("written");
	assert_eq!(count, 2);
	assert_eq!(take("one"), Vec::<String>::new());
	assert!(take("two").contains(&next));
	// And the person can have it go by its topic after all.
	let last = to(&mut ledger, "gone");
	assert!(ledger.free_question(ROOT, &last).expect("it is written"));
	assert!(!ledger.free_question(ROOT, &last).expect("it is written"));
	assert_eq!(take("three").last(), Some(&last));
}

/// One that a chat was given is answered by it while it is open, whoever has
/// its work by then; what the person adds goes to who has that.
#[test]
fn one_that_was_given_is_not_given_twice_as_the_work_goes_on() {
	let held = Held::new();
	let mut ledger = held.ledger();
	let to = (None, Some("one"));
	let id = ledger
		.put_question_for(&project(), to, "Why?", false)
		.expect("it is written");
	let take = |chat: &str| {
		let taken = telling::take(&held.path, ROOT, chat).expect("it reads");
		taken.len()
	};
	assert_eq!(take("one"), 1);
	sign(&held, "one");
	sign(&held, "two");
	ledger.pass_questions(ROOT, "one", "two").expect("written");
	assert_eq!((take("one"), take("two")), (0, 0));
	ledger
		.write_on_question(ROOT, &id, "And now?")
		.expect("it is written");
	assert_eq!((take("one"), take("two")), (0, 1));
}

/// A chat's sign of being open, as its plugin leaves it beside the ledger.
fn sign(held: &Held, chat: &str) {
	sign_with(held, chat, "");
}

/// Such a sign that says this as well.
fn sign_with(held: &Held, chat: &str, more: &str) {
	let chats = held.path.with_file_name("chats");
	fs::create_dir_all(&chats).expect("it is made");
	let now = SystemTime::now()
		.duration_since(SystemTime::UNIX_EPOCH)
		.expect("a clock")
		.as_millis();
	let text = format!(r#"{{"project":"{ROOT}","at":{now}{more}}}"#);
	fs::write(chats.join(format!("{chat}.json")), text).expect("written");
}

/// A chat that another started joins that one's topic, and only from none: where
/// the person put it stays.
#[test]
fn a_chat_joins_the_topic_of_the_one_that_started_it() {
	let held = Held::new();
	let mut ledger = held.ledger();
	put(&mut ledger, "So that the project is there");
	let raw = rusqlite::Connection::open(&held.path).expect("it opens");
	raw.execute_batch(&format!(
		"INSERT INTO topics (project, id, name, created_at, updated_at) VALUES
			('{ROOT}', 'T-AAAA', 'Shop', '1', '1'),
			('{ROOT}', 'T-BBBB', 'Till', '1', '1');
		 INSERT INTO sessions (project, id, topic, name, name_source,
			created_at, updated_at) VALUES
			('{ROOT}', 'S-AAAA', 'T-AAAA', 'one', 'date', '1', '1'),
			('{ROOT}', 'S-BBBB', NULL, 'two', 'date', '1', '1'),
			('{ROOT}', 'S-CCCC', 'T-BBBB', 'three', 'date', '1', '1');
		 INSERT INTO session_links (claude_session, project, ledger_session,
			linked_at) VALUES ('one', '{ROOT}', 'S-AAAA', '1'),
			('two', '{ROOT}', 'S-BBBB', '1'),
			('three', '{ROOT}', 'S-CCCC', '1');"
	))
	.expect("they are there");
	let mut join = |chat: &str, of: &str| {
		ledger.join_topic(ROOT, chat, of).expect("it is written")
	};
	assert!(!join("two", "two") && !join("two", "nobody"));
	assert!(!join("nobody", "one"));
	assert!(join("two", "one"));
	assert!(!join("two", "one") && !join("three", "one"));
	let topic = |chat: &str| ledger.topic_of_chat(ROOT, chat).expect("read");
	assert_eq!(topic("two").as_deref(), Some("T-AAAA"));
	assert_eq!(topic("three").as_deref(), Some("T-BBBB"));
}

/// The questions that wait for a chat, by ID, and are given to it now.
fn given(ledger: &mut Ledger, chat: &str) -> Vec<String> {
	let waiting = ledger.questions_waiting(ROOT, None).expect("it reads");
	ledger
		.tell_questions(ROOT, chat, &waiting)
		.expect("it is written")
}

/// What was said on the only question, as who said it and the words.
fn said(ledger: &mut Ledger) -> Vec<(Speaker, String)> {
	let one = all(ledger).remove(0);
	one.said.into_iter().map(|it| (it.who, it.words)).collect()
}

/// While the person changes what they wrote, no chat gets it; then it gets the
/// new words alone.
#[test]
fn what_is_being_changed_is_held_back() {
	let held = Held::new();
	let mut ledger = held.ledger();
	let id = put(&mut ledger, "Wyh?");
	let read = ledger.questions_waiting(ROOT, None).expect("it reads");
	assert!(ledger.hold_question(ROOT, &id, "Wyh?").expect("written"));
	let one = all(&mut ledger).remove(0);
	assert!(one.is_held && one.waits && one.changeable().is_some());
	assert!(given(&mut ledger, "one").is_empty());
	// Nor one that read it before that.
	let told = ledger.tell_questions(ROOT, "one", &read);
	assert!(told.expect("it is written").is_empty());
	let changed = ledger.change_question_words(ROOT, &id, "Wyh?", "Why?");
	assert!(changed.expect("it is written"));
	assert!(!all(&mut ledger).remove(0).is_held);
	// Nor does such a one get the old words now, and count as told the new.
	let told = ledger.tell_questions(ROOT, "one", &read);
	assert!(told.expect("it is written").is_empty());
	assert_eq!(said(&mut ledger), [(Speaker::Person, "Why?".to_owned())]);
	assert_eq!(given(&mut ledger, "one"), [id]);
}

/// Left as it was, or by a window that is gone, it goes out as it was.
#[test]
fn what_is_held_back_no_more_goes_out() {
	let held = Held::new();
	let mut ledger = held.ledger();
	let id = put(&mut ledger, "Why?");
	assert!(ledger.hold_question(ROOT, &id, "Why?").expect("written"));
	ledger.release_question(ROOT, &id).expect("it is written");
	assert_eq!(given(&mut ledger, "one"), [id]);
	let id = put(&mut ledger, "How?");
	assert!(ledger.hold_question(ROOT, &id, "How?").expect("written"));
	held.raw()
		.execute(
			"UPDATE questions SET held_until = '2026-01-01T00:00:00.000Z'
			 WHERE held_until IS NOT NULL",
			[],
		)
		.expect("it is written");
	assert_eq!(given(&mut ledger, "one"), [id]);
}

/// What a chat was given, or was answered, or was changed elsewhere meanwhile,
/// stays as it is.
#[test]
fn nothing_that_an_agent_was_given_can_be_changed() {
	let held = Held::new();
	let mut ledger = held.ledger();
	let id = put(&mut ledger, "Why?");
	let refuses = |ledger: &mut Ledger, before: &str| {
		let is_held = ledger.hold_question(ROOT, &id, before);
		let is_changed =
			ledger.change_question_words(ROOT, &id, before, "Other");
		assert!(!is_held.expect("it reads"), "{before}");
		assert!(!is_changed.expect("it reads"), "{before}");
	};
	refuses(&mut ledger, "What the person had read before");
	given(&mut ledger, "one");
	refuses(&mut ledger, "Why?");
	assert!(all(&mut ledger).remove(0).changeable().is_none());
	// Made urgent it is to be given again, yet a chat has it.
	ledger.mark_urgent(ROOT, &id, true).expect("it is written");
	refuses(&mut ledger, "Why?");
	let answer = ledger.answer_question(ROOT, &id, "one", ("So.", false));
	answer.expect("it is written");
	refuses(&mut ledger, "So.");
	// What is written after that can be, until it is closed.
	let written = ledger.write_on_question(ROOT, &id, "And?");
	assert!(written.expect("it is written"));
	assert!(ledger.hold_question(ROOT, &id, "And?").expect("written"));
	ledger.close_question(ROOT, &id).expect("it is written");
	refuses(&mut ledger, "And?");
}

/// The agent answers what it was given while the person changes what they
/// wrote since: it is not given that, and it stays the last.
#[test]
fn an_answer_goes_before_what_is_being_changed() {
	let held = Held::new();
	let mut ledger = held.ledger();
	let id = put(&mut ledger, "Why?");
	given(&mut ledger, "one");
	for words in ["Also this.", "And taht?"] {
		let written = ledger.write_on_question(ROOT, &id, words);
		assert!(written.expect("it is written"));
	}
	ledger.see_question(ROOT, &id, 3).expect("it is written");
	assert!(ledger.hold_question(ROOT, &id, "And taht?").expect("ok"));
	let reply = ledger.answer_question(ROOT, &id, "one", ("So.", false));
	let more = Reply::More(vec!["Also this.".to_owned()]);
	assert_eq!(reply.expect("it is written"), more);
	let one = all(&mut ledger).remove(0);
	assert!(one.is_new && one.waits && !one.is_told, "{one:?}");
	let changed =
		ledger.change_question_words(ROOT, &id, "And taht?", "And that?");
	assert!(changed.expect("it is written"));
	let words: Vec<String> =
		said(&mut ledger).into_iter().map(|it| it.1).collect();
	assert_eq!(words, ["Why?", "Also this.", "So.", "And that?"]);
	assert_eq!(given(&mut ledger, "one"), [id]);
}
