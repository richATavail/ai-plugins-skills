//! Points for a pull request, what is owed, and the text they are kept as.

mod common;

use std::path::PathBuf;

use common::{Ground, commit, git};
use foreman::{ask, notes, project, session, store::Store, text::Moment};
use serde_json::{Value, json};

/// A project, with the home beside it.
struct Work {
	/// The project.
	ground: Ground,
}

impl Work {
	/// One with a wave of two pieces, and a piece by itself.
	fn new() -> Self {
		let work = Self {
			ground: Ground::new(),
		};
		git(&work.ground.root, &["branch", "wave-auth"]);
		work.say(
			"piece",
			&json!({"action": "start_wave", "name": "auth",
				"branch": "wave-auth"}),
		);
		for (name, wave) in
			[("Login", "auth"), ("Logout", "auth"), ("Search", "")]
		{
			let tree = work.ground.worktree(name);
			let mut asked =
				json!({"action": "start", "name": name, "worktree": tree});
			if !wave.is_empty() {
				asked["wave"] = json!(wave);
			}
			work.say("piece", &asked);
			commit(&tree, &format!("{name}.txt"), "x");
		}
		work
	}

	/// The person's folder.
	fn home(&self) -> PathBuf {
		self.ground.folder.join("home")
	}

	/// Calls one of Claude's tools.
	fn call(&self, tool: &str, input: &Value) -> Result<String, String> {
		let given = json!({"session": "one", "folder": self.ground.root,
			"tokens": 1000, "window": 1_000_000, "tool": tool,
			"input": input});
		ask::answer(&self.home(), "tool", &given)
			.map(|said| said["text"].as_str().expect("a text").to_owned())
			.map_err(|why| why.to_string())
	}

	/// The same where it is done.
	fn say(&self, tool: &str, input: &Value) -> String {
		self.call(tool, input).expect("it is done")
	}

	/// Calls the tool of the notes.
	fn note(&self, input: &Value) -> String {
		self.say("follow_up", input)
	}

	/// The state page.
	fn page(&self) -> String {
		self.say("state", &json!({}))
	}

	/// The record.
	fn store(&self) -> Store {
		Store::open(&ask::record(&self.home())).expect("it opens")
	}

	/// The project's name in it.
	fn project(&self) -> String {
		project::of(&self.ground.root).expect("it is one")
	}

	/// All notes as text.
	fn export(&self) -> String {
		notes::export(self.store().read(), &self.project()).expect("written")
	}
}

/// The points of a wave come in one call, its own first, then by piece, with
/// a correction in place of what it corrects.
#[test]
fn the_points_of_a_wave_are_grouped_by_piece() {
	let work = Work::new();
	work.note(&json!({"action": "pr_point", "piece": "W-02",
		"what": "Old tokens end.\nWho has one signs in again."}));
	work.note(&json!({"action": "pr_point", "piece": "W-01",
		"several": ["The limit is per account.", "It is off by default."]}));
	work.note(&json!({"action": "pr_point", "wave": "auth",
		"what": "Needs the new table."}));
	work.note(&json!({"action": "pr_point", "piece": "W-03",
		"what": "Not of the wave."}));
	let said = work.note(&json!({"action": "pr_point", "corrects": 3,
		"what": "It is on by default."}));
	assert_eq!(said, "kept: PR point 6");
	let text = work.note(&json!({"action": "pr_points", "wave": "auth"}));
	assert_eq!(
		text,
		"wave auth\n- Needs the new table. [4]\n\n\
		 W-01 Login\n- The limit is per account. [2]\n\
		 - It is on by default. [6]\n\n\
		 W-02 Logout\n- Old tokens end.\n  Who has one signs in again. [1]"
	);
	let page = work.page();
	assert!(
		page.contains("2 on W-01 · 1 on W-02 · 1 on W-03 · 1 on wave auth"),
		"{page}"
	);
	for (wrong, why) in [
		(json!({"what": "x"}), "name the piece or the wave"),
		(json!({"piece": "W-09", "what": "x"}), "W-09"),
		(json!({"wave": "gone", "what": "x"}), "gone"),
		(json!({"piece": "W-01"}), "say it"),
		(json!({"piece": "W-01", "what": " "}), "say what"),
		(json!({"what": "x", "corrects": 3}), "corrected by 6"),
		(json!({"what": "x", "corrects": 99}), "no PR point 99"),
	] {
		let mut asked = wrong;
		asked["action"] = json!("pr_point");
		let said = work.call("follow_up", &asked).expect_err("it is refused");
		assert!(said.contains(why), "{said}");
	}
}

/// A point is over once it landed; what is owed goes on until it is said why
/// it is not any more.
#[test]
fn what_is_owed_outlives_its_piece() {
	let work = Work::new();
	work.note(&json!({"action": "pr_point", "piece": "W-03",
		"what": "Say how it sorts."}));
	work.note(&json!({"action": "owe", "piece": "W-03",
		"what": "Tell the shop about the new order."}));
	let asked = ["merge", "-q", "--no-ff", "-m", "bring", "Search"];
	git(&work.ground.root, &asked);
	let page = work.page();
	assert!(!page.contains("PR points"), "{page}");
	assert!(
		page.contains("1. Tell the shop about the new order. (W-03)"),
		"{page}"
	);
	let end = |input: Value| work.call("follow_up", &input);
	let why = end(json!({"action": "done", "id": 1})).expect_err("refused");
	assert!(why.contains("ends only by a word"), "{why}");
	let said = work.note(&json!({"action": "owe", "corrects": 1,
		"what": "Tell the shop and the depot."}));
	assert_eq!(said, "kept: owed, as 2");
	assert!(
		work.page()
			.contains("2. Tell the shop and the depot. (W-03)")
	);
	end(json!({"action": "done", "id": 2, "why": "told on the phone"}))
		.expect("it is done");
	let page = work.page();
	assert!(!page.contains("depot"), "{page}");
	let gone = json!({"action": "done", "id": 2, "why": "again"});
	assert!(end(gone).is_err());
}

/// The same notes give the same text, in this record and in one that took them
/// in; and what is there is passed over.
#[test]
fn notes_go_out_and_come_back_the_same() {
	let work = Work::new();
	work.note(&json!({"action": "pr_point", "piece": "W-01", "what": "One."}));
	work.note(
		&json!({"action": "pr_point", "wave": "auth", "what": "Two.\n3"}),
	);
	work.note(&json!({"action": "pr_point", "corrects": 1, "what": "1."}));
	work.note(&json!({"action": "owe", "what": "A word to the shop"}));
	work.note(&json!({"action": "owe", "corrects": 1, "what": "Two words"}));
	work.note(&json!({"action": "done", "id": 2, "why": "said"}));
	work.note(&json!({"action": "add", "what": "no note, but work"}));
	work.note(&json!({"action": "note", "what": "For you"}));
	let text = work.export();
	assert_eq!(text, work.export());
	assert!(!text.contains("no note"), "{text}");
	let taken = |new, there| notes::Taken {
		new,
		there,
		ended: 0,
	};
	let take = |store: &mut Store, project: &str| {
		let write = store.write().expect("it is free");
		let took = notes::import(&write, project, &text).expect("taken in");
		write.commit().expect("it is written");
		took
	};
	assert_eq!(take(&mut work.store(), &work.project()), taken(0, 6));
	assert_eq!(work.export(), text);
	// Another record has no such pieces, or others under their numbers.
	for has_others in [false, true] {
		let other = Ground::new();
		let mut store =
			Store::open(&other.folder.join("other.db")).expect("made");
		if has_others {
			store
				.read()
				.execute(
					"INSERT INTO pieces (project, number, session, name, kind,
						branch, base, rank, created_at)
					 SELECT 'there', 1, 'x', 'Another', 'code', 'b', 'c', 1, 1",
					[],
				)
				.expect("it is written");
		}
		assert_eq!(take(&mut store, "there"), taken(6, 0));
		let there = notes::export(store.read(), "there").expect("written");
		assert_eq!(there, text);
		assert_eq!(take(&mut store, "there"), taken(0, 6));
		let points = notes::points(store.read(), "there").expect("read");
		let on: Vec<_> = points.iter().map(notes::Kept::on).collect();
		let expected = ["wave auth", "W-01 Login"].map(|it| Some(it.into()));
		assert_eq!(on, expected, "they are on nothing that is not theirs");
		let page = notes::page(store.read(), "there", Moment::now());
		assert!(page.expect("written").contains("For you"));
	}
}

/// A text that is not one of ours takes nothing in.
#[test]
fn what_is_no_export_is_refused_whole() {
	let work = Work::new();
	let mut store = work.store();
	let good = json!({"kind": "pr", "on": "wave auth", "text": "x", "at": 5});
	for wrong in [
		"no JSON".to_owned(),
		json!({"format": 2, "notes": []}).to_string(),
		json!({"format": 1, "notes": [good, {"kind": "x", "text": "", "at": 1}]})
			.to_string(),
		json!({"format": 1, "notes": [
			{"kind": "pr", "text": "x", "at": 1, "corrects": 1}]})
		.to_string(),
		json!({"format": 1, "notes": [
			{"kind": "pr", "text": "x", "at": 1, "corrects": 7}]})
		.to_string(),
	] {
		let write = store.write().expect("it is free");
		assert!(notes::import(&write, &work.project(), &wrong).is_err());
		drop(write);
	}
	let all = notes::points(store.read(), &work.project()).expect("read");
	assert_eq!(all, []);
}

/// What was corrected or settled on the other computer ends here too, and what
/// is on work that this record does not have can still be read.
#[test]
fn what_ended_elsewhere_ends_here() {
	let work = Work::new();
	let mut store =
		Store::open(&work.ground.folder.join("other.db")).expect("made");
	let mut take = || {
		let write = store.write().expect("it is free");
		let took = notes::import(&write, "there", &work.export());
		write.commit().expect("it is written");
		let page = notes::page(store.read(), "there", Moment::now());
		(took.expect("taken in").ended, page.expect("written"))
	};
	work.note(&json!({"action": "owe", "what": "Tell the shop"}));
	work.note(&json!({"action": "pr_point", "piece": "W-01", "what": "New."}));
	let (ended, page) = take();
	assert_eq!(ended, 0);
	assert!(page.contains("another record's work\n- New."), "{page}");
	work.note(&json!({"action": "owe", "corrects": 1, "what": "Tell both"}));
	let (ended, page) = take();
	assert_eq!(ended, 1);
	assert!(!page.contains("Tell the shop"), "{page}");
	assert!(page.contains("Tell both"), "{page}");
	work.note(&json!({"action": "done", "id": 2, "why": "said"}));
	let (ended, page) = take();
	assert_eq!(ended, 1);
	assert!(!page.contains("Owed"), "{page}");
	assert_eq!(take().0, 0);
}

/// Whoever gave the work away changes none of its notes, and no wave can be
/// taken for a piece.
#[test]
fn notes_of_work_that_was_given_away_are_not_changed() {
	let work = Work::new();
	work.note(&json!({"action": "owe", "piece": "W-01", "what": "A word"}));
	work.note(&json!({"action": "pr_point", "piece": "W-01", "what": "New."}));
	let mut store = work.store();
	let write = store.write().expect("it is free");
	write
		.execute(
			"INSERT INTO sessions (id, project, began_at, seen_at)
			 SELECT 'two', project, began_at, seen_at FROM sessions
				WHERE id = 'one'",
			[],
		)
		.expect("it is there");
	session::give(&write, &work.project(), ("one", "two"), Moment::now())
		.expect("it is given");
	write.commit().expect("it is written");
	for input in [
		json!({"action": "pr_point", "wave": "auth", "what": "late"}),
		json!({"action": "pr_point", "corrects": 1, "what": "late"}),
		json!({"action": "owe", "corrects": 1, "what": "late"}),
		json!({"action": "drop", "id": 1, "why": "late"}),
	] {
		let why = work.call("follow_up", &input).expect_err("refused");
		assert!(why.contains("gave this session's work"), "{why}");
	}
	let named = json!({"action": "start_wave", "name": "W-01 Login",
		"branch": "wave-auth"});
	assert!(work.call("piece", &named).is_err());
}
