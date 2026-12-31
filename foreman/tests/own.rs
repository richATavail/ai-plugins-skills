//! Workers that foreman has Claude Code start in the background: started on a
//! piece, watched, told more, answered by the person, and stopped.

// A script stands in for Claude Code.
#![cfg(unix)]

mod common;
#[path = "common/shown.rs"]
mod shown;
#[path = "common/standin.rs"]
mod standin;

use std::{fs, thread, time::Duration};

use serde_json::json;
use shown::Shown;
use standin::Site;

/// It begins in the worktree of its piece with all that it needs, and is on the
/// page with the piece though nobody named it. Its end is told once, with its
/// report, which is kept on the piece.
#[test]
fn one_works_on_its_piece_and_hands_in_its_report() {
	let site = Site::new();
	let said = site.start().expect("it is started");
	assert!(
		said.contains("worker 1 \"Build it\" works on W-01"),
		"{said}"
	);
	let tree = site.tree.canonicalize().expect("it is there");
	assert_eq!(site.file("folder.a0").trim(), tree.to_str().expect("text"));
	let args = site.file("args.a0");
	for part in [
		"W-01 Build it",
		"--agent\nforeman-worker",
		"You do one piece.",
		"CLAUDE_CODE_AUTO_COMPACT_WINDOW",
		"--model\nhaiku",
		"Build the retry.",
		"nobody watches",
	] {
		assert!(args.contains(part), "{part}: {args}");
	}
	assert!(!args.contains("permission-mode"), "{args}");
	let page = site.tool("one", "state", &json!({})).expect("a page");
	assert!(page.contains("worker 1 \"Build it\" works, "), "{page}");
	assert!(!page.contains("on no piece"), "{page}");
	assert_eq!(site.news("one"), "");
	// Nobody else is to work in that folder meanwhile.
	assert!(
		site.start()
			.is_err_and(|it| it.contains("two in one folder"))
	);

	site.says("a0", "Done.\nAll 14 tests pass.");
	site.does("a0", "done");
	let news = site.news("one");
	assert!(
		news.contains("\"Build it\" on W-01 is done after "),
		"{news}"
	);
	assert!(news.contains("Done.\nAll 14 tests pass."), "{news}");
	assert_eq!(site.news("one"), "");
	let input = json!({"piece": "W-01"});
	let page = site.tool("one", "state", &input).expect("a page");
	assert!(page.contains("All 14 tests pass."), "{page}");
	// The person may still have it open; later its process goes.
	assert!(!site.file("calls").contains("stop a0"));
	site.sql("UPDATE workers SET ended_at = ended_at - 660000");
	site.news("one");
	site.news("one");
	assert_eq!(site.file("calls").matches("stop a0").count(), 1);
}

/// What it is told while it works waits until it is done, and has it go on in
/// the same conversation; so does what it is told later.
#[test]
fn one_is_told_more() {
	let site = Site::new();
	site.start().expect("it is started");
	let said = site.tell("Mind the log.").expect("it is kept");
	assert!(said.contains("once it is done with that"), "{said}");
	site.tell("And the docs.").expect("it is kept");
	site.news("one");
	assert_eq!(site.file("told.a0"), "");
	site.does("a0", "done");
	assert_eq!(site.news("one"), "", "it is not over: it goes on");
	assert_eq!(site.file("told.a0"), "Mind the log.\n\nAnd the docs.");
	assert_eq!(site.file("state.a0").trim(), "working");
	site.does("a0", "done");
	assert!(site.news("one").contains("is done after "));
	let said = site.tell("Once more.").expect("it is told");
	assert!(said.contains("goes on with that"), "{said}");
	assert_eq!(site.file("told.a0"), "Once more.");
	let page = site.tool("one", "state", &json!({})).expect("a page");
	assert!(page.contains("worker 1 \"Build it\" works, "), "{page}");
	let stop = json!({"action": "stop", "worker": 1});
	site.tool("one", "worker", &stop).expect("it is stopped");
	assert_eq!(site.news("one"), "", "who stopped it knows");
	assert!(site.tell(" ").is_err());
	assert!(site.tool("one", "worker", &stop).is_err());
}

/// One that waits for the person is told of once, each time that it does, and
/// is theirs to answer.
#[test]
fn one_that_waits_is_for_the_person() {
	let site = Site::new();
	site.start().expect("it is started");
	site.does("a0", "blocked");
	let news = site.news("one");
	assert!(
		news.contains("waits for the person: permission prompt"),
		"{news}"
	);
	assert!(news.contains("theirs to answer"), "{news}");
	assert_eq!(site.news("one"), "");
	site.sql("UPDATE workers SET seen_at = seen_at - 9999 * 60000");
	assert_eq!(site.news("one"), "", "it is not silent: it waits");
	site.does("a0", "working");
	site.news("one");
	site.does("a0", "blocked");
	assert!(site.news("one").contains("waits for the person"));

	let mut shown = Shown::of(&site.ground, (128, 44), None);
	shown.see("waits for you");
	shown.click("Retry it");
	shown.press_for("\r", "needs you: permission prompt");
	shown.click("Build it");
	shown.press_for("\r", "the worker a0 itself");
	shown.see("needs you: permission prompt");
	shown.press_for("x", "Stop \"Build it\"?");
	shown.press_for("y", "worker 1 \"Build it\" is stopped");
	shown.quit();
	let news = site.news("one");
	assert!(news.contains("the person stopped it"), "{news}");
}

/// Only who does a step was told to end with such a word: from any other it is
/// no sign that it needs nobody.
#[test]
fn one_of_no_step_waits_whatever_its_last_line() {
	let site = Site::new();
	site.start().expect("it is started");
	site.says("a0", "Mend it, or leave it as it is?\n\nfailed");
	site.does("a0", "blocked");
	let news = site.news("one");
	assert!(news.contains("waits for the person"), "{news}");
	assert!(site.start().is_err(), "it is at work");
}

/// Nor is one done that Claude Code calls working, where foreman asked it for
/// no such line.
#[test]
fn one_of_no_step_works_as_long_as_it_is_said_to() {
	let site = Site::new();
	site.start().expect("it is started");
	site.is_idle("a0");
	site.said("a0", "It is built.\n\npassed", 3600);
	assert_eq!(site.news("one"), "");
	assert!(site.start().is_err(), "it is at work");
}

/// One goes on when the chat that started it is over, and another chat that
/// takes the work hears of it.
#[test]
fn one_outlives_its_chat() {
	let site = Site::new();
	site.start().expect("it is started");
	site.ask("two", "tick", &json!({})).expect("it looks");
	site.ask("one", "ended", &json!({})).expect("it ends");
	site.ask("two", "take", &json!({"which": "one yes"}))
		.expect("it is taken");
	site.does("a0", "done");
	assert!(site.news("two").contains("is done after "));
}

/// After the computer was started anew it has no process and says nothing: it
/// counts as stopped, and goes on when it is told to.
#[test]
fn one_that_went_with_the_computer_goes_on_when_told() {
	let site = Site::new();
	site.start().expect("it is started");
	fs::remove_file(site.claude().join("there.a0")).expect("it is gone");
	let news = site.news("one");
	assert!(news.contains("was stopped after "), "{news}");
	site.tell("Go on.").expect("it is told");
	assert_eq!(site.file("told.a0"), "Go on.");
}

/// None is started unless the person wants such, while a limit is nearly used
/// up, or where Claude Code would not; and a worker keeps no record.
#[test]
fn one_is_refused_and_says_why() {
	let site = Site::new();
	let refused = |why: &str| {
		let said = site.start().expect_err("it is refused");
		assert!(said.contains(why), "{said}");
	};
	site.set("");
	refused("the person has not switched on");
	// Nor does a file that came with the project.
	let tracked = site.ground.root.join(".claude");
	fs::create_dir_all(&tracked).expect("it is made");
	fs::write(tracked.join("foreman.toml"), "[background]\non = true\n")
		.expect("it is written");
	refused("the person has not switched on");
	site.set("on = true\nuntil_percent = 80");
	let limit = |used: u32| {
		site.ask(
			"one",
			"tick",
			&json!({"limits": [{"kind": "seven_day", "percentUsed": used,
				"resetsAt": "2099-01-01T00:00:00Z"}]}),
		)
		.expect("it is heard");
	};
	limit(81);
	refused("used by 80% or more");
	site.set("on = true\nuntil_percent = 100");
	fs::write(site.claude().join("refuses"), "").expect("it is written");
	refused("Workspace not trusted");
	fs::remove_file(site.claude().join("refuses")).expect("it is gone");
	// It says that it started one also where that ends at once.
	fs::write(site.claude().join("first"), "failed").expect("it is written");
	refused("it ended at once");
	let page = site.tool("one", "state", &json!({})).expect("a page");
	assert!(!page.contains("worker 1"), "{page}");
	fs::remove_file(site.claude().join("first")).expect("it is gone");

	site.start().expect("it is started");
	let start = json!({"action": "start", "name": "x", "branch": "main"});
	let said = site.tool("a1-0000", "piece", &start);
	assert!(
		said.is_err_and(|it| it.contains("only the session that coordinates")),
	);
	assert!(site.tool("a1-0000", "state", &json!({})).is_ok());
}

/// How often the stand-in was called with this first word.
fn calls(site: &Site, word: &str) -> usize {
	let calls = site.file("calls");
	calls.lines().filter(|it| it.starts_with(word)).count()
}

/// A text is a text, also where it looks like an option.
#[test]
fn a_text_that_begins_with_a_dash_reaches_it() {
	let site = Site::new();
	site.start().expect("it is started");
	site.does("a0", "done");
	site.news("one");
	site.tell("- Mend the log.\n- Add a test.")
		.expect("it is told");
	assert_eq!(site.file("told.a0"), "- Mend the log.\n- Add a test.");
}

/// What is told to one that finishes at that moment is handed over all the same,
/// though another look had read it before.
#[test]
fn a_text_kept_while_somebody_looks_is_not_lost() {
	let site = Site::new();
	site.start().expect("it is started");
	fs::write(site.claude().join("slow.agents"), "2").expect("it is written");
	thread::scope(|scope| {
		let looks = scope.spawn(|| site.news("one"));
		site.waits_for("under-way");
		let said = site.tell("And mind the log.").expect("it is kept");
		assert!(said.contains("once it is done"), "{said}");
		site.does("a0", "done");
		let news = looks.join().expect("it looked");
		assert_eq!(news, "", "it is not over");
	});
	site.news("one");
	assert_eq!(site.file("told.a0"), "And mind the log.");
	site.does("a0", "done");
	assert!(site.news("one").contains("is done after "));
	assert_eq!(calls(&site, "--resume"), 1, "it is told it once");
}

/// Of two that tell it something at the same moment, the second waits its turn:
/// the session is not continued twice at once.
#[test]
fn one_that_is_done_is_told_one_thing_at_a_time() {
	let site = Site::new();
	site.start().expect("it is started");
	site.does("a0", "done");
	site.news("one");
	fs::write(site.claude().join("slow.--resume"), "2").expect("it is written");
	thread::scope(|scope| {
		let first = scope.spawn(|| site.tell("One."));
		site.waits_for("under-way");
		let said = site.tell("Two.").expect("it is kept");
		assert!(said.contains("once it is done"), "{said}");
		assert_eq!(site.news("one"), "");
		assert_eq!(calls(&site, "--resume"), 1);
		first.join().expect("it ran").expect("it is told");
	});
	assert_eq!(site.file("told.a0"), "One.");
	site.does("a0", "done");
	site.news("one");
	site.news("one");
	assert_eq!(site.file("told.a0"), "Two.");
	assert_eq!(calls(&site, "--resume"), 2);
}

/// The same where the first was kept until it was done.
#[test]
fn a_text_that_comes_while_another_is_handed_over_waits() {
	let site = Site::new();
	site.start().expect("it is started");
	site.tell("One.").expect("it is kept");
	site.does("a0", "done");
	fs::write(site.claude().join("slow.--resume"), "3").expect("it is written");
	thread::scope(|scope| {
		let first = scope.spawn(|| site.news("one"));
		site.waits_for("under-way");
		site.tell("Two.").expect("it is kept");
		assert_eq!(site.news("one"), "");
		assert_eq!(calls(&site, "--resume"), 1);
		assert_eq!(first.join().expect("it ran"), "");
	});
	assert_eq!(site.file("told.a0"), "One.");
}

/// A list that arrives late says nothing of one that was told something since.
#[test]
fn a_late_answer_ends_none_that_goes_on() {
	let site = Site::new();
	site.start().expect("it is started");
	site.does("a0", "done");
	fs::write(site.claude().join("late"), "4").expect("it is written");
	thread::scope(|scope| {
		let late = scope.spawn(|| site.news("one"));
		site.waits_for("lated");
		site.does("a0", "working");
		site.tell("More.").expect("it is kept");
		site.does("a0", "done");
		site.news("one");
		assert_eq!(site.file("told.a0"), "More.");
		assert_eq!(late.join().expect("it ran"), "");
	});
	assert!(site.start().is_err(), "it is at work");
	site.does("a0", "done");
	assert!(site.news("one").contains("is done after "));
}

/// Of two that start one at once, the second hears of the first.
#[test]
fn two_starts_at_once_are_one() {
	let site = Site::new();
	fs::write(site.claude().join("slow.--bg"), "2").expect("it is written");
	thread::scope(|scope| {
		let first = scope.spawn(|| site.start());
		site.waits_for("under-way");
		let no = site.start().expect_err("the first is on its way");
		assert!(no.contains("at work on W-01"), "{no}");
		first.join().expect("it ran").expect("it is started");
	});
	assert_eq!(calls(&site, "--bg"), 1);
}

/// One that was told something by a program that was cut off is at work, and
/// its end is told, with what may not have reached it.
#[test]
fn one_goes_on_where_its_teller_was_cut_off() {
	let site = Site::new();
	site.start().expect("it is started");
	site.does("a0", "done");
	site.news("one");
	fs::write(site.claude().join("slow.--resume"), "2").expect("it is written");
	let input = json!({"action": "tell", "worker": 1, "task": "More."});
	let call = json!({"tool": "worker", "input": input});
	site.cut_off("tool", &call);
	assert!(site.start().is_err(), "nobody knows yet how it does");
	assert_eq!(site.file("told.a0"), "More.");
	site.waits_long_enough();
	assert_eq!(site.news("one"), "");
	assert!(site.start().is_err(), "it is at work");
	site.does("a0", "done");
	let news = site.news("one");
	assert!(news.contains("is done after "), "{news}");
	assert!(news.contains("cut off while it told it"), "{news}");
}

/// The same where its folder has a file with a date to come.
#[test]
fn a_file_of_tomorrow_keeps_nothing_up() {
	let site = Site::new();
	site.start().expect("it is started");
	let file = site.tree.join("loose.txt");
	fs::write(&file, "x").expect("it is written");
	let at = std::time::SystemTime::now() + Duration::from_secs(9_000_000);
	let file = fs::File::options().write(true).open(&file).expect("so");
	file.set_modified(at).expect("it is dated");
	site.sql("UPDATE workers SET state = 'begins', turn = turn + 1");
	site.does("a0", "done");
	site.news("one");
	site.waits_long_enough();
	assert!(site.news("one").contains("is done after "));
}

/// One whose starter was cut off before anything began is over, and is told of.
#[test]
fn one_that_never_began_is_told_of() {
	let site = Site::new();
	fs::write(site.claude().join("slow.--bg"), "2").expect("it is written");
	let input = json!({"action": "start", "piece": "W-01", "name": "Build it",
		"task": "Build the retry."});
	let call = json!({"tool": "worker", "input": input});
	fs::write(site.claude().join("refuses"), "").expect("it is written");
	site.cut_off("tool", &call);
	assert_eq!(site.news("one"), "");
	site.waits_long_enough();
	let news = site.news("one");
	assert!(news.contains("it never began"), "{news}");
	fs::remove_file(site.claude().join("refuses")).expect("it is gone");
	site.start().expect("the piece is free");
}

/// An app that is opened from the Dock has a short `PATH`, and so has a chat in
/// it: Claude Code is found where it is installed, and where it is not there
/// that is said at once.
#[test]
fn claude_code_is_found_though_the_path_is_short() {
	let site = Site::new();
	let settings = site.home().join(".claude/foreman.toml");
	// The usual folders of the system may have a real one.
	let none = "[background]\non = true\nprogram = \"no-such-claude\"\n";
	fs::write(&settings, none).expect("it is written");
	let input = json!({"action": "start", "piece": "W-01", "name": "Build it",
		"task": "Build the retry."});
	let path = "/usr/bin:/bin:/usr/sbin:/sbin";
	let start = || site.with_path(path, &input);
	let why = start().expect_err("there is none");
	assert!(why.contains("there is no program no-such-claude"), "{why}");
	assert_eq!(site.news("one"), "", "whoever started it knows");
	let folder = site.home().join(".local/bin");
	fs::create_dir_all(&folder).expect("it is made");
	site.has_program(&folder);
	fs::write(&settings, "[background]\non = true\n").expect("it is written");
	let said = start().expect("the piece is free, and it is found");
	assert!(said.contains("works on W-01"), "{said}");
}

/// Claude Code's own installer puts it into the person's folder, which is no
/// project: it is found there by the `PATH`, before one that lies elsewhere.
#[test]
fn claude_code_is_found_in_the_persons_own_folder() {
	let site = Site::new();
	let settings = site.home().join(".claude/foreman.toml");
	fs::write(&settings, "[background]\non = true\n").expect("it is written");
	let folder = site.home().join(".own/bin");
	fs::create_dir_all(&folder).expect("it is made");
	site.has_program(&folder);
	let input = json!({"action": "start", "piece": "W-01", "name": "Build it",
		"task": "Build the retry."});
	let path = format!("{}:/usr/bin:/bin", folder.display());
	let said = site.with_path(&path, &input).expect("it is found");
	assert!(said.contains("works on W-01"), "{said}");
}

/// One that began though Claude Code named no session is found by a later look,
/// and no second one is started beside it.
#[test]
fn one_that_nobody_named_is_not_started_twice() {
	let site = Site::new();
	fs::write(site.claude().join("nameless"), "").expect("it is written");
	fs::write(site.claude().join("unreadable"), "").expect("it is written");
	let said = site.start().expect("it may have begun");
	assert!(said.contains("did not say yet"), "{said}");
	assert!(site.start().is_err(), "it may be at work");
	assert_eq!(site.at_work(), 1);
	site.waits_long_enough();
	site.news("one");
	site.does("a0", "done");
	assert!(site.news("one").contains("is done after "));
}

/// So it is where the list has it only a moment later, and where one that is
/// done is told more.
#[test]
fn one_that_nobody_named_is_known_all_the_same() {
	let site = Site::new();
	fs::write(site.claude().join("nameless"), "").expect("it is written");
	fs::write(site.claude().join("behind"), "").expect("it is written");
	let said = site.start().expect("it began");
	assert!(said.contains("works on W-01"), "{said}");
	site.does("a0", "done");
	site.news("one");
	let said = site.tell("More.").expect("it goes on");
	assert!(said.contains("goes on with that"), "{said}");
	assert_eq!(site.file("told.a0"), "More.");
	assert!(site.start().is_err(), "it is at work");
	assert_eq!(site.at_work(), 1);
}

/// One that was stopped as it began, and of which nothing can be learned since,
/// may be at work all the same: whoever stopped it is told so.
#[test]
fn one_that_was_stopped_unseen_is_told_of() {
	let site = Site::new();
	fs::write(site.claude().join("slow.--bg"), "1").expect("it is written");
	let input = json!({"action": "start", "piece": "W-01", "name": "Build it",
		"task": "Build the retry."});
	site.cut_off("tool", &json!({"tool": "worker", "input": input}));
	let stop = json!({"action": "stop", "worker": 1});
	site.tool("one", "worker", &stop).expect("it is heard");
	let program = site.claude().join("claude");
	fs::rename(&program, site.claude().join("away")).expect("it is away");
	for _ in 0..3 {
		site.waits_long_enough();
	}
	let news = site.news("one");
	assert!(news.contains("cannot be asked about it"), "{news}");
}

/// What one is told while there is no Claude Code is refused with the reason,
/// and keeps the piece from nobody.
#[test]
fn one_is_told_nothing_without_claude_code() {
	let site = Site::new();
	site.start().expect("it is started");
	site.does("a0", "done");
	site.news("one");
	let program = site.claude().join("claude");
	let away = site.claude().join("away");
	fs::rename(&program, &away).expect("it is away");
	let why = site.tell("More.").expect_err("nobody hears it");
	assert!(why.contains("there is no program"), "{why}");
	fs::rename(&away, &program).expect("it is back");
	site.start().expect("the piece is free");
	// One that was cut off while it was told something, and then for long
	// nobody can be asked.
	site.sql("UPDATE workers SET state = 'begins', said = 'It began.'");
	fs::rename(&program, &away).expect("it is away");
	for _ in 0..3 {
		site.waits_long_enough();
	}
	let news = site.news("one");
	assert!(news.contains("It began. Then Claude Code cannot"), "{news}");
}

/// Where Claude Code cannot be asked for long whether one began, that is told
/// with the reason, and the piece is free.
#[test]
fn one_of_which_nothing_can_be_learned_is_told_of() {
	let site = Site::new();
	fs::write(site.claude().join("slow.--bg"), "1").expect("it is written");
	fs::write(site.claude().join("refuses"), "").expect("it is written");
	let input = json!({"action": "start", "piece": "W-01", "name": "Build it",
		"task": "Build the retry."});
	site.cut_off("tool", &json!({"tool": "worker", "input": input}));
	fs::remove_file(site.claude().join("refuses")).expect("it is gone");
	let program = site.claude().join("claude");
	let away = site.claude().join("away");
	fs::rename(&program, &away).expect("it is away");
	site.waits_long_enough();
	assert_eq!(site.news("one"), "", "it may be there again in a moment");
	site.waits_long_enough();
	site.waits_long_enough();
	let news = site.news("one");
	assert!(news.contains("cannot be asked"), "{news}");
	assert!(news.contains("there is no program"), "{news}");
	fs::rename(&away, &program).expect("it is back");
	site.start().expect("the piece is free");
}

/// One that is stopped while it begins is ended by whoever began it.
#[test]
fn one_is_stopped_while_it_begins() {
	let site = Site::new();
	fs::write(site.claude().join("slow.--bg"), "2").expect("it is written");
	thread::scope(|scope| {
		let first = scope.spawn(|| site.start());
		site.waits_for("under-way");
		let stop = json!({"action": "stop", "worker": 1});
		let said = site.tool("one", "worker", &stop).expect("it is heard");
		assert!(said.contains("just beginning"), "{said}");
		assert!(site.tell("More.").is_err());
		let no = first.join().expect("it ran").expect_err("it is stopped");
		assert!(no.contains("stopped while it began"), "{no}");
	});
	assert_eq!(site.at_work(), 0);
	assert_eq!(site.news("one"), "");
	site.start().expect("the piece is free");
}

/// What came from another computer is over, and nobody hears of it again.
#[test]
fn one_of_another_computer_stays_over() {
	let site = Site::new();
	site.start().expect("it is started");
	site.sql("UPDATE workers SET ended_at = 5, told_at = 5, job = NULL");
	assert_eq!(site.news("one"), "");
	assert_eq!(site.news("one"), "");
}

/// What could not be told is given back to whoever wanted it told.
#[test]
fn a_text_that_did_not_reach_it_comes_back() {
	let site = Site::new();
	site.start().expect("it is started");
	site.tell("Mind the log.").expect("it is kept");
	site.does("a0", "done");
	site.set("on = false");
	site.news("one");
	let news = site.news("one");
	assert!(news.contains("was not told"), "{news}");
	assert!(news.contains("Mind the log."), "{news}");
}

/// One whose first look went wrong is at work all the same, and is known.
#[test]
fn one_is_known_as_soon_as_it_is_started() {
	let site = Site::new();
	fs::write(site.claude().join("unreadable"), "").expect("it is written");
	site.start().expect("it is started");
	assert!(site.start().is_err(), "it is at work");
	assert_eq!(calls(&site, "--bg"), 1);
	site.does("a0", "done");
	assert!(site.news("one").contains("is done after "));
	site.tell("More.").expect("its conversation is known");
}

/// Once the person gave the work to another session, its workers are that one's.
#[test]
fn the_workers_go_with_the_work() {
	let site = Site::new();
	site.start().expect("it is started");
	site.ask("two", "tick", &json!({})).expect("it looks");
	site.ask("two", "take", &json!({"which": "one yes"}))
		.expect("it is taken");
	for input in [
		json!({"action": "stop", "worker": 1}),
		json!({"action": "tell", "worker": 1, "task": "Do it otherwise."}),
		json!({"action": "start", "piece": "W-01", "name": "x", "task": "y"}),
	] {
		let no = site.tool("one", "worker", &input).expect_err("not its own");
		assert!(no.contains("to another session"), "{no}");
	}
	assert_eq!(calls(&site, "stop"), 0);
	let stop = json!({"action": "stop", "worker": 1});
	site.tool("two", "worker", &stop).expect("it is its own");
}

/// Whoever coordinates hears that another session stopped its worker.
#[test]
fn one_that_another_session_stopped_is_told_of() {
	let site = Site::new();
	site.start().expect("it is started");
	site.ask("two", "tick", &json!({})).expect("it looks");
	let stop = json!({"action": "stop", "worker": 1});
	site.tool("two", "worker", &stop).expect("it is stopped");
	let news = site.news("one");
	assert!(news.contains("another session stopped it"), "{news}");
}

/// A program of an older version that is still open takes one for gone, since it
/// has no process in the record. Nothing follows from that.
#[test]
fn an_older_program_cannot_end_one() {
	let site = Site::new();
	site.start().expect("it is started");
	site.sql("UPDATE workers SET ended_at = 5, is_done = 0");
	assert_eq!(site.news("one"), "");
	let page = site.tool("one", "state", &json!({})).expect("a page");
	assert!(page.contains("worker 1 \"Build it\" works, "), "{page}");
	site.news("one");
	assert_eq!(calls(&site, "stop"), 0);
	site.does("a0", "done");
	assert!(site.news("one").contains("is done after "));
}

/// Where telling it one thing fails, what was kept meanwhile is told next.
#[test]
fn a_kept_text_outlives_a_telling_that_failed() {
	let site = Site::new();
	site.start().expect("it is started");
	site.does("a0", "done");
	site.news("one");
	fs::write(site.claude().join("slow.--resume"), "2").expect("it is written");
	thread::scope(|scope| {
		let first = scope.spawn(|| site.tell("One."));
		site.waits_for("under-way");
		site.tell("Two.").expect("it is kept");
		// It has a process again, so Claude Code would start a copy.
		fs::write(site.claude().join("there.a0"), "").expect("it is there");
		first.join().expect("it ran").expect_err("it did not go on");
	});
	site.news("one");
	site.news("one");
	assert_eq!(site.file("told.a0"), "Two.");
}

/// That a text did not reach it is told, whatever it is told in between.
#[test]
fn it_is_told_what_did_not_reach_it() {
	let site = Site::new();
	site.start().expect("it is started");
	site.tell("One.").expect("it is kept");
	site.does("a0", "done");
	site.set("on = false");
	assert_eq!(site.news("one"), "");
	site.set("on = true");
	site.tell("Two.").expect("it is told, or kept");
	site.news("one");
	site.news("one");
	assert_eq!(site.file("told.a0"), "Two.");
	site.does("a0", "done");
	let news = site.news("one");
	assert!(news.contains("was not told"), "{news}");
	assert!(news.contains("One."), "{news}");
	// Once is enough.
	site.tell("Three.").expect("it is told");
	site.does("a0", "done");
	let news = site.news("one");
	assert!(news.contains("is done after "), "{news}");
	assert!(!news.contains("One."), "{news}");
}

/// Whoever starts one while the computer sleeps does not end it when a look
/// found it at work first.
#[test]
fn one_that_was_found_first_goes_on() {
	let site = Site::new();
	fs::write(site.claude().join("slow.agents"), "3").expect("it is written");
	thread::scope(|scope| {
		let first = scope.spawn(|| site.start());
		site.waits_for("under-way");
		site.waits_long_enough();
		site.news("one");
		first.join().expect("it ran").expect("it is started");
	});
	assert_eq!(site.at_work(), 1);
	assert_eq!(calls(&site, "stop"), 0);
}
