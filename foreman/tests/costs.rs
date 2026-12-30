//! What work costs where Claude is billed by use, from what the plugin tells to
//! what the session, the page and the person are told.

mod common;

use std::{fs, path::PathBuf};

use common::Ground;
use foreman::ask;
use serde_json::{Value, json};

/// A project and a home.
struct Desk {
	/// The project, and the home beside it.
	ground: Ground,
}

impl Desk {
	/// One whose session `one` coordinates a piece, with these settings.
	fn new(settings: &str) -> Self {
		let desk = Self {
			ground: Ground::new(),
		};
		fs::create_dir_all(desk.home().join(".claude")).expect("it is made");
		fs::write(desk.home().join(".claude/foreman.toml"), settings)
			.expect("it is written");
		let tree = desk.ground.worktree("login");
		desk.ask(
			"one",
			"tool",
			&json!({"tool": "piece", "input": {"action": "start",
				"name": "Login", "worktree": tree}}),
		);
		desk
	}

	/// The person's folder.
	fn home(&self) -> PathBuf {
		self.ground.folder.join("home")
	}

	/// Asks something as a session, with more fields.
	fn ask(&self, session: &str, what: &str, more: &Value) -> Value {
		let mut given = json!({"session": session, "folder": self.ground.root});
		for (key, value) in more.as_object().expect("an object") {
			given[key] = value.clone();
		}
		ask::answer(&self.home(), what, &given).expect("it is done")
	}

	/// What a look gives a session that has cost so much.
	fn tick(&self, session: &str, usd: f64) -> Value {
		self.ask(session, "tick", &json!({"cost": cost(usd)}))
	}

	/// The state page of the one that coordinates.
	fn page(&self) -> String {
		let call = json!({"tool": "state", "input": {}});
		self.ask("one", "tool", &call)["text"]
			.as_str()
			.expect("it is text")
			.to_owned()
	}
}

/// What a session tells of its cost, all of it since the plugin first asked.
fn cost(usd: f64) -> Value {
	json!({"usd": usd, "since": 0.0, "run": 1})
}

#[test]
fn cost_is_added_up_and_shown_with_its_agents_and_pieces() {
	let desk = Desk::new("");
	assert!(!desk.page().contains("cost"), "a subscription shows none");
	desk.tick("one", 1.25);
	desk.tick("one", 3.5);
	// One that arrives late adds nothing.
	desk.tick("one", 2.0);
	// A session that coordinates nothing counts too.
	assert_eq!(
		desk.ask("two", "cost", &json!({"cost": cost(0.75)})),
		json!({"toast": null})
	);
	let told = json!([
		{"what": "began", "id": "a1", "title": "W-01", "task": "W-01",
			"model": "opus"},
		{"what": "costs", "costs": [{"id": "a1", "usd": 0.4}]},
		{"what": "costs", "costs": [{"id": "a1", "usd": 0.6}]},
	]);
	desk.ask("one", "agents", &json!({"cost": cost(3.5), "told": told}));
	let page = desk.page();
	assert!(page.contains("this session $3.50"), "{page}");
	assert!(page.contains("today $4.25 · "), "{page}");
	assert!(page.contains("estimated, not the bill"), "{page}");
	assert!(page.contains(", cost $0.60 (a1)"), "{page}");
	// Another run goes on from the total that is there.
	let later = json!({"usd": 4.0, "since": 3.5, "run": 2});
	desk.ask("one", "tick", &json!({"cost": later}));
	assert!(desk.page().contains("this session $4.00"));
}

/// The same session is open in two terminals, and each goes on from the total
/// that it was resumed with.
#[test]
fn a_session_that_is_open_twice_is_counted_once() {
	let desk = Desk::new("[cost]\ndollars_a_day = 50\n");
	let tell = |run: i64, since: f64, usd: f64| {
		let cost = json!({"usd": usd, "since": since, "run": run});
		desk.ask("one", "tick", &json!({"cost": cost}))
	};
	for (first, second) in
		[(15.0, 15.0), (25.0, 18.0), (26.0, 19.0), (27.0, 21.0)]
	{
		assert_eq!(tell(1, 0.0, first)["toast"], Value::Null);
		assert_eq!(tell(2, 15.0, second)["toast"], Value::Null);
	}
	assert!(desk.page().contains("this session $33.00"));
	// One that arrives late, of either, adds nothing.
	tell(1, 0.0, 26.0);
	tell(2, 15.0, 20.0);
	assert!(desk.page().contains("this session $33.00"));
	// One whose total began anew after a /clear counts from there.
	tell(3, 0.0, 2.0);
	assert!(desk.page().contains("this session $35.00"));
}

#[test]
fn costs_are_shown_on_the_first_of_a_month_too() {
	let desk = Desk::new("");
	desk.tick("one", 5.0);
	let store = foreman::store::Store::open(&ask::record(&desk.home()))
		.expect("it opens");
	let day = 24 * 60 * 60 * 1000;
	let settings =
		foreman::settings::Settings::of(&desk.home(), &desk.ground.root);
	let page = |days: i64| {
		let now =
			foreman::text::Moment(foreman::text::Moment::now().0 + days * day);
		foreman::costs::page(store.read(), &desk.home(), &settings, now)
			.expect("it is read")
	};
	assert!(page(30).contains("By day"), "{}", page(30));
	assert!(page(30).contains("today $0.00"), "{}", page(30));
	assert!(page(40).contains("Nothing was billed"), "{}", page(40));
}

/// Has an amount recorded for a day.
fn on(desk: &Desk, day: &str, usd: i64) {
	let record = rusqlite::Connection::open(ask::record(&desk.home()))
		.expect("it opens");
	record
		.execute(
			"INSERT INTO costs (session, project, day, amount, is_unsure)
			 VALUES ('old', 'elsewhere', ?1, ?2, 0)",
			rusqlite::params![day, usd * 1_000_000],
		)
		.expect("it is written");
}

#[test]
fn earlier_months_are_shown() {
	let desk = Desk::new("");
	let now = foreman::text::Moment::now();
	let year: i32 = now.day()[..4].parse().expect("a year");
	on(&desk, &format!("{}-03-31", year - 1), 70);
	on(&desk, &format!("{}-03-01", year - 1), 5);
	let settings =
		foreman::settings::Settings::of(&desk.home(), &desk.ground.root);
	let page = || {
		let store = foreman::store::Store::open(&ask::record(&desk.home()))
			.expect("it opens");
		let page =
			foreman::costs::page(store.read(), &desk.home(), &settings, now);
		let known = foreman::costs::known(store.read(), &desk.home(), "", now);
		(page.expect("it is read"), known.expect("it is read"))
	};
	let old = format!("  March {}       $75.00", year - 1);
	// Also where nothing is billed any more.
	let (text, known) = page();
	assert!(text.contains("Nothing was billed by use lately"), "{text}");
	assert!(text.contains(&old), "{text}");
	assert_eq!(known, None);
	desk.tick("one", 5.0);
	let (text, known) = page();
	let table = text.split("By month").nth(1).expect("there is one");
	assert!(table.contains(&format!("  {}", now.month_name())), "{text}");
	assert!(table.contains(&format!("March {}", year - 1)), "{text}");
	let (name, cost) = known.and_then(|it| it.earlier).expect("there is one");
	assert_eq!(name, format!("March {}", year - 1));
	assert_eq!(cost.to_string(), "$75.00");
}

#[test]
fn what_a_subscription_pays_for_is_taken_out_again() {
	let desk = Desk::new("");
	desk.tick("one", 5.0);
	assert!(desk.page().contains("today $5.00"));
	let limits = json!([{"kind": "spend_limit", "percentUsed": 40}]);
	let more = json!({"limits": limits, "cost": cost(6.0)});
	desk.ask("one", "tick", &more);
	let page = desk.page();
	assert!(page.contains("today $6.00"), "{page}");
	assert!(page.contains("the person's limits used: spend limit 40%"));
	let limits = json!([{"kind": "seven_day", "percentUsed": 40}]);
	desk.ask("one", "tick", &json!({"limits": limits, "cost": cost(7.0)}));
	assert!(!desk.page().contains("today $"));
}

#[test]
fn a_budget_is_told_of_once_and_stops_nothing() {
	let desk = Desk::new("[cost]\ndollars_a_day = 10\n");
	let first = desk.tick("one", 9.0);
	assert_eq!(first["toast"], Value::Null);
	assert!(desk.page().contains("today $9.00 of $10.00 · "));
	let reached = desk.tick("one", 10.5);
	let toast = reached["toast"].as_str().expect("the person is told");
	assert!(toast.contains("today $10.50 of $10.00"), "{toast}");
	let news = reached["news"].to_string();
	assert!(news.contains("budget that the person set"), "{news}");
	assert!(desk.page().contains("the budget is reached"));
	let again = desk.tick("one", 11.0);
	assert_eq!(again["toast"], Value::Null);
	assert_eq!(again["news"], json!([]));
	// Another session shows it to the person as well.
	let other = desk.ask("two", "cost", &json!({"cost": cost(0.1)}));
	assert!(other["toast"].is_string());
}

#[test]
fn a_budget_is_the_persons_alone_and_for_all_projects() {
	let desk = Desk::new("[cost]\ndollars_a_month = 100\n");
	let folder = desk.ground.root.join(".claude");
	fs::create_dir_all(&folder).expect("it is made");
	for name in ["foreman.toml", "foreman.local.toml"] {
		fs::write(folder.join(name), "[cost]\ndollars_a_month = 1\n")
			.expect("it is written");
	}
	let settings =
		foreman::settings::Settings::of(&desk.home(), &desk.ground.root);
	assert_eq!(settings.month_dollars, Some(100));
	assert_eq!(settings.mistakes.len(), 2, "{:?}", settings.mistakes);
	assert!(settings.to_toml().contains("dollars_a_month = 100"));
}

#[test]
fn without_a_record_a_session_leaves_none() {
	let ground = Ground::new();
	let home = ground.folder.join("home");
	let given = json!({"session": "one", "folder": ground.root,
		"cost": cost(4.0)});
	let said = ask::answer(&home, "cost", &given).expect("it is done");
	assert_eq!(said, Value::Null);
	assert!(!ask::record(&home).exists());
}
