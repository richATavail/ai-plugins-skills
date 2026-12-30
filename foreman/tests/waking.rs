//! What a session is given by the clock: what it left itself for a time, and
//! the word to go on after a usage limit cut it off.

mod common;

use std::fs;

use common::Ground;
use foreman::{ask, now::Now, text::Moment};
use serde_json::{Value, json};

/// A minute, in milliseconds.
const MINUTE: i64 = 60_000;

/// A project with a session that coordinates work.
struct Desk(Ground);

impl Desk {
	/// One with a piece.
	fn new() -> Self {
		let desk = Self(Ground::new());
		let tree = desk.0.worktree("side");
		let piece =
			json!({"action": "start", "name": "Side", "worktree": tree});
		desk.tool("piece", &piece).expect("it starts");
		desk
	}

	/// Asks as a session, with more fields.
	fn ask(&self, session: &str, what: &str, more: &Value) -> Value {
		let mut given = json!({"session": session, "folder": self.0.root});
		let fields = given.as_object_mut().expect("it is an object");
		fields.extend(more.as_object().expect("it is an object").clone());
		let home = self.0.folder.join("home");
		ask::answer(&home, what, &given).expect("it is answered")
	}

	/// Calls a tool as the session.
	fn tool(&self, tool: &str, input: &Value) -> Result<String, String> {
		let given = json!({"session": "one", "folder": self.0.root,
			"tool": tool, "input": input});
		let home = self.0.folder.join("home");
		let said = ask::answer(&home, "tool", &given);
		let said = said.map_err(|why| why.to_string())?;
		Ok(said["text"].as_str().expect("it is text").to_owned())
	}

	/// Leaves something for then.
	fn leave(&self, what: &str, when: &Value) -> Result<String, String> {
		let given = json!({"action": "add", "what": what, "when": when});
		self.tool("follow_up", &given)
	}

	/// What a session is told at its next look.
	fn news(&self, session: &str) -> String {
		let said = self.ask(session, "tick", &json!({}));
		let news = said["news"].as_array().expect("a list");
		let news = news.iter().map(|it| it.as_str().expect("it is text"));
		news.collect::<Vec<_>>().join("\n")
	}

	/// Tells how much of the limits is used, each with the minutes until it
	/// starts anew.
	fn used(&self, limits: &[(&str, f64, i64)]) -> Value {
		let all = limits.iter().map(|(kind, percent, minutes)| {
			let at = jiff::Timestamp::now().as_millisecond() + minutes * MINUTE;
			let at = jiff::Timestamp::from_millisecond(at).expect("a time");
			json!({"kind": kind, "percentUsed": percent,
				"resetsAt": at.to_string()})
		});
		json!({"limits": all.collect::<Vec<_>>()})
	}

	/// Lets a limit cut the session off.
	fn cut(&self, limits: &[(&str, f64, i64)]) {
		self.ask("one", "cut_off", &self.used(limits));
	}

	/// Has so many minutes pass: all that waits is due by so much sooner, and
	/// what was known of the limits is over with them.
	fn pass(&self, minutes: i64) {
		self.0
			.store()
			.write()
			.and_then(|write| {
				write.execute_batch(&format!(
					"UPDATE follow_ups SET due_on = CASE due
						WHEN 'at' THEN CAST(due_on - {0} AS TEXT)
						ELSE substr(due_on, 1, instr(due_on, ' ')) ||
							(substr(due_on, instr(due_on, ' ') + 1) - {0}) END
					 WHERE due IN ('at', 'cut', 'reset')",
					minutes * MINUTE
				))?;
				Ok(write.commit()?)
			})
			.expect("it is written");
	}

	/// Forgets what is known of the limits, as when they started anew.
	fn anew(&self) {
		let file = self.0.folder.join("home/.claude/foreman/limits.json");
		fs::remove_file(file).expect("it is there");
	}

	/// What the page says under a label.
	fn has(&self, words: &str) -> bool {
		let page = self.tool("state", &json!({})).expect("the page");
		page.contains(words)
	}
}

#[test]
fn what_is_left_for_a_time_comes_then_and_once() {
	let desk = Desk::new();
	for (when, why) in [
		(json!({"at": "tomorrow"}), "such as 2026-12-31T13:00"),
		(json!({"at": "2020-01-01T10:00"}), "is over"),
		(
			json!({"at": "2090-01-01T10:00", "lands": "W-01"}),
			"is one of",
		),
		(json!({"reset": "week"}), "does not know yet"),
	] {
		let refused = desk.leave("Go on", &when).expect_err("it is refused");
		assert!(refused.contains(why), "{refused}");
	}
	let in_an_hour = jiff::Zoned::now() + jiff::Span::new().hours(1);
	let at = in_an_hour.strftime("%Y-%m-%dT%H:%M").to_string();
	let said = desk.leave("Merge the wave", &json!({"at": at}));
	assert!(said.expect("it is kept").contains("as a prompt on"));
	assert_eq!(desk.news("one"), "");
	assert!(desk.has("2. on ") || desk.has("1. on "));
	desk.pass(61);
	let news = desk.news("one");
	assert!(news.contains("You left this for now:\n1. Merge the wave"));
	assert!(!news.contains("limit"), "{news}");
	assert_eq!(desk.news("one"), "", "it is told once");
	assert!(desk.has("1. Merge the wave"), "until it is taken off");
}

#[test]
fn what_is_left_for_a_reset_comes_two_minutes_after_it() {
	let desk = Desk::new();
	let used = desk.used(&[("seven_day", 97.0, 600), ("five_hour", 9.0, 60)]);
	let said = desk.ask("one", "tick", &used);
	let near = said["news"][0].as_str().expect("it is told");
	assert!(near.contains("when {reset: \"week\"}"), "{near}");
	let wrong = desk.leave("x", &json!({"reset": "month"}));
	assert!(wrong.expect_err("no such").contains("5 hours, week"));
	desk.leave("Go on with W-01", &json!({"reset": "week"}))
		.expect("it is kept");
	assert!(desk.has("when the limit of the week starts anew, "));
	desk.pass(601);
	assert_eq!(desk.news("one"), "", "Claude Code may go on by itself");
	desk.pass(2);
	let news = desk.news("one");
	assert!(
		news.contains("limit of the week has started anew"),
		"{news}"
	);
	assert!(news.contains("1. Go on with W-01"), "{news}");
	assert!(!news.contains("cut you off"), "{news}");
}

/// Nothing was left, and it goes on all the same, with the agents it lost.
#[test]
fn a_session_that_a_limit_cut_off_is_woken() {
	let desk = Desk::new();
	let told = json!({"told": [
		{"what": "began", "id": "a1", "title": "Write it", "task": "W-01"},
		{"what": "ended", "id": "a1", "how": "failed", "has_reported": false},
	]});
	desk.ask("one", "agents", &told);
	// The one that is used up, and not the one that is over first.
	desk.cut(&[("seven_day", 100.0, 600), ("five_hour", 85.0, 60)]);
	desk.cut(&[("seven_day", 100.0, 600), ("five_hour", 85.0, 60)]);
	let stopped = json!({"doing": {"is_working": false,
		"since": jiff::Timestamp::now().as_millisecond()}});
	desk.ask("one", "tick", &stopped);
	assert!(desk.has("when the limit of the week starts anew"));
	desk.pass(603);
	assert_eq!(desk.news("one"), "", "a limit is said to be used up still");
	desk.anew();
	let news = desk.news("one");
	assert!(news.contains("It cut you off on "), "{news}");
	assert!(news.contains("\"Write it\" (a1)"), "{news}");
	assert!(news.contains("state first"), "{news}");
	assert!(!news.contains("You left this"), "{news}");
	assert_eq!(desk.news("one"), "");
	assert!(
		!desk.has("Go on where a usage limit"),
		"nothing is left of it"
	);
}

#[test]
fn one_that_goes_on_by_itself_is_not_woken() {
	let desk = Desk::new();
	desk.cut(&[("five_hour", 99.0, 60)]);
	let now = jiff::Timestamp::now().as_millisecond();
	let doing = |began: i64| json!({"doing": {"is_working": false, "since": now, "began": began}});
	// The turn that was cut off began before.
	desk.ask("one", "tick", &doing(now - MINUTE));
	assert!(desk.has("Go on where a usage limit"));
	desk.ask("one", "tick", &doing(now + MINUTE));
	assert!(!desk.has("Go on where a usage limit"));
}

#[test]
fn not_everything_is_a_limit_and_not_everybody_is_woken() {
	let desk = Desk::new();
	// Too many asked at once: that passes by itself.
	desk.cut(&[("five_hour", 20.0, 60)]);
	assert!(!desk.has("Go on where a usage limit"));
	// One that coordinates nothing leaves no trace.
	let used = desk.used(&[("five_hour", 100.0, 60)]);
	desk.ask("other", "cut_off", &used);
	assert!(!desk.has("Go on where a usage limit"));
	let own = desk.0.folder.join("home/.claude/foreman.toml");
	let before = fs::read_to_string(&own).unwrap_or_default();
	fs::write(&own, format!("{before}\n[subscription]\nwake = false\n"))
		.expect("it is written");
	desk.cut(&[("five_hour", 100.0, 60)]);
	assert!(!desk.has("Go on where a usage limit"));
}

/// What was given before is not given again beside it, nor its limit named.
#[test]
fn each_thing_is_given_once_and_with_its_own_reason() {
	let desk = Desk::new();
	desk.ask(
		"one",
		"tick",
		&desk.used(&[("seven_day", 50.0, 600), ("five_hour", 9.0, 60)]),
	);
	desk.leave("Go on with W-01", &json!({"reset": "week"}))
		.expect("it is kept");
	desk.pass(603);
	assert!(desk.news("one").contains("Go on with W-01"));
	let in_an_hour = jiff::Zoned::now() + jiff::Span::new().hours(1);
	let at = in_an_hour.strftime("%Y-%m-%dT%H:%M").to_string();
	desk.leave("Look at the queue", &json!({"at": at}))
		.expect("it is kept");
	desk.pass(61);
	let news = desk.news("one");
	assert!(news.contains("Look at the queue"), "{news}");
	assert!(!news.contains("W-01"), "{news}");
	assert!(!news.contains("limit"), "{news}");
	// Whoever takes over has them on the page, and not as a prompt anew.
	desk.ask("two", "take", &json!({"which": "one yes"}));
	let news = desk.news("two");
	assert!(!news.contains("You left this for now"), "{news}");
}

#[test]
fn who_turns_the_waking_off_is_not_woken_by_an_earlier_cut() {
	let desk = Desk::new();
	desk.cut(&[("five_hour", 100.0, 60)]);
	let own = desk.0.folder.join("home/.claude/foreman.toml");
	let before = fs::read_to_string(&own).unwrap_or_default();
	fs::write(&own, format!("{before}\n[subscription]\nwake = false\n"))
		.expect("it is written");
	assert!(desk.news("one").contains("nearly used up"));
	assert!(!desk.has("Go on where a usage limit"), "nor is it said so");
	desk.pass(63);
	desk.anew();
	assert_eq!(desk.news("one"), "");
}

/// Whoever has the work now gets what the one before left, and is not taken for
/// the one that was cut off.
#[test]
fn it_goes_to_whoever_takes_over_the_work() {
	let desk = Desk::new();
	desk.cut(&[("five_hour", 100.0, 60)]);
	desk.leave("Look at the queue", &json!({"reset": "5 hours"}))
		.expect("it is kept");
	desk.ask("two", "take", &json!({"which": "one yes"}));
	desk.pass(63);
	desk.anew();
	assert!(!desk.news("one").contains("Look at the queue"));
	let news = desk.news("two");
	assert!(news.contains("Look at the queue"), "{news}");
	assert!(!news.contains("cut you off"), "{news}");
}

/// The person sees on the board when it goes on, but not while it works.
#[test]
fn the_board_says_when_a_session_wakes() {
	let at = |minutes: i64| Moment(1_798_000_000_000 + minutes * MINUTE);
	let mut now = Now {
		session: "one".into(),
		on: None,
		turn: Some((false, at(0))),
		waits: None,
		runs: Vec::new(),
		agents: 0,
		workers: 0,
		left: Vec::new(),
		wakes: Some(at(300)),
	};
	let words =
		format!("stopped {}, wakes {}", at(0).label(at(1)), at(300).full());
	assert_eq!(now.doing(0, at(1)), Some(words));
	now.turn = Some((true, at(0)));
	assert_eq!(now.doing(0, at(1)).as_deref(), Some("working, 1 min"));
	assert!(now.is_working());
	// It waits, and nothing is known that it waits for.
	now.waits = Some(at(3));
	assert_eq!(now.doing(0, at(5)).as_deref(), Some("waits, 2 min"));
	now.agents = 1;
	assert_eq!(now.doing(0, at(5)).as_deref(), Some("waits for: 1 agent"));
	assert!(!now.is_working());
}
