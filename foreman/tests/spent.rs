//! What the files of Claude Code say of cost: of chats from before foreman was
//! there, and of those that it does not watch.

mod common;

use std::{fs, path::PathBuf};

use common::{Chat, Ground};
use foreman::{
	ask, costs, settings::Settings, spent, store::Store, text::Moment,
};
use serde_json::{Value, json};

/// A model whose output costs 20 dollars for a million tokens.
const OPUS: &str = "claude-opus-5-6";

/// A home and a project in which one session said that it is billed by use.
struct Desk {
	/// The project, and the home beside it.
	ground: Ground,
}

impl Desk {
	/// One where the session `one` cost a dollar so far.
	fn new(settings: &str) -> Self {
		let desk = Self {
			ground: Ground::new(),
		};
		fs::create_dir_all(desk.home().join(".claude")).expect("it is made");
		fs::write(desk.home().join(".claude/foreman.toml"), settings)
			.expect("it is written");
		let tree = desk.ground.worktree("login");
		desk.ask(
			"tool",
			&json!({"tool": "piece", "input": {"action": "start",
				"name": "Login", "worktree": tree}}),
		);
		desk.tick(1.0);
		desk
	}

	/// The person's folder.
	fn home(&self) -> PathBuf {
		self.ground.folder.join("home")
	}

	/// Asks something as the session.
	fn ask(&self, what: &str, more: &Value) -> Value {
		let mut given = json!({"session": "one", "folder": self.ground.root});
		for (key, value) in more.as_object().expect("an object") {
			given[key] = value.clone();
		}
		ask::answer(&self.home(), what, &given).expect("it is done")
	}

	/// The session tells what it cost so far.
	fn tick(&self, usd: f64) -> Value {
		let cost = json!({"usd": usd, "since": 0.0, "run": 1});
		self.ask("tick", &json!({"cost": cost}))
	}

	/// A chat of this project.
	fn chat(&self, id: &str) -> Chat {
		Chat::new(&self.home(), id, &self.ground.root)
	}

	/// Reads what is new, and gives this month's cost in words.
	fn month(&self) -> String {
		let read = spent::read_on(&self.home(), None).expect("it is read");
		assert!(read.is_done, "{read:?}");
		self.known().month.to_string()
	}

	/// What is known of the cost.
	fn known(&self) -> costs::Costs {
		let store = Store::open(&ask::record(&self.home())).expect("it opens");
		let project = self.ground.root.to_string_lossy();
		costs::known(store.read(), &self.home(), &project, Moment::now())
			.expect("it is read")
			.expect("it is billed")
	}
}

/// Today, as the lines of a chat have it.
fn today() -> String {
	Moment::now().day()
}

#[test]
fn a_chat_that_foreman_never_saw_counts_with_its_agents() {
	let desk = Desk::new("");
	assert_eq!(desk.month(), "$1.00");
	let chat = desk.chat("two");
	chat.answers("m1", OPUS, &today(), 100);
	// A line for each part of an answer: the last one has all of its tokens.
	chat.answers("m2", OPUS, &today(), 1);
	chat.answers("m2", OPUS, &today(), 50);
	chat.agent("a1", ["Explore", "Look around", "Look"])
		.answers("m3", "claude-haiku-4-5-20251001", &today(), 200);
	assert_eq!(desk.month(), "$5.00");
	assert_eq!(desk.known().sessions["two"].to_string(), "$4.00");
	// Read again, nothing counts twice.
	assert_eq!(desk.month(), "$5.00");
}

#[test]
fn a_file_is_read_on_where_it_was_left() {
	let desk = Desk::new("");
	let chat = desk.chat("two");
	chat.answers("m1", OPUS, &today(), 100);
	let next = chat.line("m2", OPUS, &today(), 100);
	let (begun, rest) = next.split_at(70);
	chat.write(begun);
	assert_eq!(desk.month(), "$3.00");
	// What is still being written counts once it is whole.
	assert_eq!(desk.month(), "$3.00");
	chat.write(rest);
	assert_eq!(desk.month(), "$5.00");
	// Claude Code deletes it some day: what was spent stays spent.
	chat.goes();
	assert_eq!(desk.month(), "$5.00");
}

#[test]
fn what_a_chat_took_over_from_another_counts_once() {
	let desk = Desk::new("");
	let chat = desk.chat("two");
	chat.answers("m1", OPUS, &today(), 100);
	assert_eq!(desk.month(), "$3.00");
	let next = desk.chat("three");
	next.answers("m1", OPUS, &today(), 100);
	next.answers("m2", OPUS, &today(), 50);
	assert_eq!(desk.month(), "$4.00");
}

/// Compactions are no answers, but the total at a chat's end has them.
#[test]
fn a_chats_own_total_has_what_its_answers_lack() {
	let desk = Desk::new("");
	let chat = desk.chat("two");
	chat.answers("m1", OPUS, &today(), 100);
	chat.agent("a1", ["Plan", "Think", "Think"]).answers(
		"m2",
		OPUS,
		&today(),
		100,
	);
	chat.ends(4.5, OPUS, (225, 4.5));
	assert_eq!(desk.month(), "$5.50");
	// It goes on, and its next answer is not in that total.
	chat.answers("m3", OPUS, &today(), 100);
	assert_eq!(desk.month(), "$7.50");
	// One that began to count anew takes nothing away.
	chat.ends(2.0, OPUS, (100, 2.0));
	assert_eq!(desk.month(), "$7.50");
}

/// The total of a chat that went on another has all that this one cost.
#[test]
fn a_chat_that_went_on_another_does_not_count_that_again() {
	let desk = Desk::new("");
	let first = desk.chat("two");
	first.answers("m1", OPUS, &today(), 100);
	first.agent("a1", ["Plan", "Think", "Think"]).answers(
		"m2",
		OPUS,
		&today(),
		100,
	);
	first.ends(5.0, OPUS, (250, 5.0));
	std::thread::sleep(std::time::Duration::from_millis(20));
	let next = desk.chat("three");
	next.answers("m1", OPUS, &today(), 100);
	next.answers("m3", OPUS, &today(), 100);
	next.ends(7.5, OPUS, (375, 7.5));
	// The first goes on too, and is written to last.
	first.answers("m4", OPUS, &today(), 50);
	// 5 of the first, 2.50 more of the second, and 1 of the first again.
	assert_eq!(desk.month(), "$9.50");
	assert_eq!(desk.known().sessions["three"].to_string(), "$2.50");
	// So too where the first is watched, and said itself what it cost.
	let desk = Desk::new("");
	let next = desk.chat("other");
	next.answers("m1", OPUS, &today(), 50);
	desk.chat("one").answers("m1", OPUS, &today(), 50);
	assert_eq!(desk.month(), "$1.00");
}

/// Each has compactions of its own, before and after the two went apart. The
/// order in which their files were made says nothing where they were copied.
#[test]
fn what_is_in_no_answer_counts_for_the_chat_that_it_was_in() {
	for is_branch_first in [false, true] {
		let desk = Desk::new("");
		let make = |id: &str| {
			let chat = desk.chat(id);
			chat.answers("m1", OPUS, &today(), 100);
			std::thread::sleep(std::time::Duration::from_millis(20));
			chat
		};
		let (first, next) = if is_branch_first {
			let next = make("three");
			(make("two"), next)
		} else {
			let first = make("two");
			(first, make("three"))
		};
		first.ends(3.0, OPUS, (150, 3.0));
		next.answers("m2", OPUS, &today(), 100);
		next.ends(10.0, OPUS, (500, 10.0));
		first.answers("m3", OPUS, &today(), 100);
		first.ends(9.0, OPUS, (450, 9.0));
		// 1 of the watched one, 9 of the first, and 7 of the branch.
		let month = desk.month();
		if is_branch_first {
			// It is not known then what was before: rather less than twice.
			let cost = desk.known().month.0;
			assert!((7_000_000..=17_000_000).contains(&cost), "{month}");
		} else {
			assert_eq!(month, "$17.00");
			assert_eq!(desk.known().sessions["three"].to_string(), "$7.00");
		}
		assert_eq!(desk.month(), month);
	}
}

/// One chat may be gone on from many times, as by a program that tries things.
#[test]
fn many_branches_of_one_chat_are_worked_out_at_once() {
	let desk = Desk::new("");
	let first = desk.chat("two");
	first.answers("m1", OPUS, &today(), 100);
	first.ends(2.0, OPUS, (100, 2.0));
	for at in 0..40 {
		std::thread::sleep(std::time::Duration::from_millis(2));
		let next = desk.chat(&format!("branch-{at}"));
		next.answers("m1", OPUS, &today(), 100);
		next.answers(&format!("b{at}"), OPUS, &today(), 50);
		next.ends(3.0, OPUS, (150, 3.0));
	}
	let begun = std::time::Instant::now();
	assert_eq!(desk.month(), "$43.00");
	assert!(begun.elapsed() < std::time::Duration::from_secs(20));
}

/// Each went on the one before it, and so on all of them, with a compaction of
/// its own.
#[test]
fn a_long_chain_of_branches_is_worked_out_at_once() {
	let desk = Desk::new("");
	let mut before = String::new();
	for at in 0..25_u32 {
		std::thread::sleep(std::time::Duration::from_millis(2));
		let next = desk.chat(&format!("link-{at}"));
		next.write(&before);
		let line = next.line(&format!("m{at}"), OPUS, &today(), 50);
		next.write(&line);
		before += &line;
		let count = f64::from(at + 1);
		next.ends(3.0 * count, OPUS, (150, 3.0));
	}
	let begun = std::time::Instant::now();
	assert_eq!(desk.month(), "$76.00");
	assert!(begun.elapsed() < std::time::Duration::from_secs(20));
}

/// A branch that is open says what it cost since it was opened, which has
/// nothing of the chat that it went on.
#[test]
fn an_open_branch_that_is_watched_keeps_its_compactions() {
	let desk = Desk::new("");
	desk.chat("two").answers("m1", OPUS, &today(), 100);
	std::thread::sleep(std::time::Duration::from_millis(20));
	let next = desk.chat("three");
	next.answers("m1", OPUS, &today(), 100);
	next.answers("m2", OPUS, &today(), 100);
	let says = |session: &str, since: f64, usd: f64| {
		let given = json!({"session": session, "folder": desk.ground.root,
			"cost": {"usd": usd, "since": since, "run": 1}});
		ask::answer(&desk.home(), "tick", &given).expect("it is done");
	};
	says("three", 2.0, 7.0);
	assert_eq!(desk.month(), "$8.00");
	// One within the same program counted the other too.
	let last = desk.chat("four");
	last.answers("m1", OPUS, &today(), 100);
	last.answers("m4", OPUS, &today(), 100);
	says("four", 0.0, 5.0);
	assert_eq!(desk.month(), "$11.00");
}

/// A chat that moved to another folder has a file in each, the later one with
/// all that the first had.
#[test]
fn a_chat_with_two_files_counts_once() {
	let desk = Desk::new("");
	let first = desk.chat("two");
	first.answers("m1", OPUS, &today(), 100);
	first.answers("m2", OPUS, &today(), 100);
	first.ends(4.0, OPUS, (200, 4.0));
	std::thread::sleep(std::time::Duration::from_millis(20));
	let home = desk.home();
	let from = home.join(".claude/projects/some/two.jsonl");
	let to = home.join(".claude/projects/other/two.jsonl");
	fs::create_dir_all(to.parent().expect("it is in one")).expect("made");
	fs::write(&to, fs::read(from).expect("it is read")).expect("written");
	assert_eq!(desk.month(), "$5.00");
}

/// A chat's total has no time. An agent may have answered after the chat did.
#[test]
fn an_agent_that_answers_last_is_in_the_total_already() {
	let desk = Desk::new("");
	let now = Moment::now();
	let before = format!("{}-15", now.months_before(1));
	let chat = desk.chat("two");
	chat.answers("m1", OPUS, &before, 100);
	chat.agent("a1", ["Plan", "Think", "Think"]).answers(
		"m2",
		OPUS,
		&today(),
		500,
	);
	chat.ends(12.0, OPUS, (600, 12.0));
	desk.month();
	assert_eq!(desk.known().sessions["two"].to_string(), "$12.00");
}

/// An answer that was cut off may end with a line that has no tokens.
#[test]
fn a_last_line_without_tokens_takes_nothing_away() {
	let desk = Desk::new("");
	let chat = desk.chat("two");
	chat.answers("m1", OPUS, &today(), 100);
	chat.answers("m1", OPUS, &today(), 0);
	assert_eq!(desk.month(), "$3.00");
}

/// Prices are seldom a half: amounts stay whole numbers all the same.
#[test]
fn a_price_may_be_any_part_of_the_public_one() {
	let desk = Desk::new("");
	let chat = desk.chat("two");
	chat.write(
		&chat
			.line("m1", OPUS, &today(), 137)
			.replace("137000", "137013"),
	);
	chat.ends(2.4, OPUS, (137, 2.328_345_67));
	assert_eq!(desk.month(), "$3.40");
	desk.chat("three").answers("m2", OPUS, &today(), 100);
	assert_eq!(desk.month(), "$5.10");
}

/// What was answered faster costs more, which is no price of the model.
#[test]
fn fast_answers_teach_no_price_not_even_as_a_copy() {
	let desk = Desk::new("");
	let chat = desk.chat("two");
	let fast = chat
		.line("m1", OPUS, &today(), 100)
		.replace("\"input_tokens\"", "\"speed\":\"fast\",\"input_tokens\"");
	chat.write(&fast);
	assert_eq!(desk.month(), "$5.00");
	let next = desk.chat("three");
	next.write(&fast);
	next.answers("m2", OPUS, &today(), 100);
	next.ends(6.0, OPUS, (200, 6.0));
	assert_eq!(desk.month(), "$7.00");
}

/// The sums can be made again, and nothing else may fail by them.
#[test]
fn a_damaged_file_of_sums_is_made_anew() {
	let desk = Desk::new("");
	desk.chat("two").answers("m1", OPUS, &today(), 100);
	assert_eq!(desk.month(), "$3.00");
	let file = desk.home().join(".claude/foreman/spent.db");
	fs::write(&file, "no database, and long enough to be read as one")
		.expect("it is written");
	assert_eq!(desk.known().month.to_string(), "$1.00");
	desk.tick(1.5);
	assert_eq!(desk.month(), "$3.50");
	assert!(file.with_extension("db.damaged").exists());
}

#[test]
fn a_companys_own_prices_are_learned() {
	let desk = Desk::new("");
	let chat = desk.chat("two");
	chat.answers("m1", OPUS, &today(), 100);
	assert_eq!(desk.month(), "$3.00");
	chat.ends(1.5, OPUS, (100, 1.5));
	assert_eq!(desk.month(), "$2.50");
	// They count for other chats too, and for a model that was not known.
	desk.chat("three").answers("m2", OPUS, &today(), 100);
	assert_eq!(desk.month(), "$4.00");
	let new = desk.chat("four");
	new.answers("m3", "claude-opus-9", &today(), 100);
	assert_eq!(desk.month(), "$6.00");
	assert!(desk.known().is_unsure);
	new.ends(3.0, "claude-opus-9", (100, 3.0));
	assert_eq!(desk.month(), "$7.00");
	assert!(!desk.known().is_unsure);
}

/// Of the chat that is watched, the larger of the two is taken, not both.
#[test]
fn a_watched_chat_counts_once() {
	let desk = Desk::new("");
	desk.chat("one").answers("m1", OPUS, &today(), 100);
	assert_eq!(desk.month(), "$2.00");
	desk.tick(2.5);
	assert_eq!(desk.month(), "$2.50");
	assert_eq!(desk.known().sessions["one"].to_string(), "$2.50");
}

#[test]
fn a_budget_counts_what_was_spent_without_foreman() {
	let desk = Desk::new("[cost]\ndollars_a_day = 10\n");
	desk.chat("two").answers("m1", OPUS, &today(), 500);
	let told = desk.tick(1.5);
	let toast = told["toast"].as_str().expect("the person is told");
	assert!(toast.contains("today $11.50 of $10.00"), "{toast}");
}

/// Whoever has a subscription and is billed for one chat is not told that the
/// others cost anything.
#[test]
fn with_a_subscription_only_a_billed_chat_costs() {
	let desk = Desk::new("");
	desk.chat("two").answers("m1", OPUS, &today(), 500);
	assert_eq!(desk.month(), "$11.00");
	let limits = json!([{"kind": "seven_day", "percentUsed": 40}]);
	let given = json!({"session": "three", "folder": desk.ground.root,
		"limits": limits});
	ask::answer(&desk.home(), "tick", &given).expect("it is done");
	assert_eq!(desk.month(), "$1.00");
}

#[test]
fn earlier_months_are_there_at_once() {
	let desk = Desk::new("");
	let chat = desk.chat("two");
	let now = Moment::now();
	let before = format!("{}-15", now.months_before(1));
	chat.answers("m1", OPUS, &before, 5000);
	assert_eq!(desk.month(), "$1.00");
	let (_, cost) = desk.known().earlier.expect("there is one");
	assert_eq!(cost.to_string(), "$100.00");
	let store = Store::open(&ask::record(&desk.home())).expect("it opens");
	let settings = Settings::of(&desk.home(), &desk.ground.root);
	let page = costs::page(store.read(), &desk.home(), &settings, now)
		.expect("it is read");
	assert!(page.contains(&format!("  {before}")), "{page}");
}

/// What foreman keeps of the files has nothing of what was said in them.
#[test]
fn nothing_that_was_said_is_kept() {
	let desk = Desk::new("");
	let chat = desk.chat("two");
	chat.answers("m1", OPUS, &today(), 100);
	chat.agent("a1", ["Plan", "Name of it", "Task of it"])
		.answers("m2", OPUS, &today(), 100);
	desk.month();
	let file = desk.home().join(".claude/foreman/spent.db");
	let store = rusqlite::Connection::open(&file).expect("it opens");
	store
		.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
		.expect("it is written out");
	let bytes = fs::read(file).expect("it is read");
	let has = |words: &str| {
		bytes.windows(words.len()).any(|it| it == words.as_bytes())
	};
	assert!(has("Plan"));
	for words in ["of words", "Name of", "Task of"] {
		assert!(!has(words), "{words}");
	}
}
