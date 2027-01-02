//! Pieces that go through the steps of their kind by themselves: one step after
//! another, with what one finds mended once, and with an end for whoever
//! coordinates.

// A script stands in for Claude Code.
#![cfg(unix)]

mod common;
#[path = "common/shown.rs"]
mod shown;
#[path = "common/standin.rs"]
mod standin;

use std::{
	fs,
	io::Write as _,
	process::{Command, Stdio},
	thread,
	time::{Duration, Instant},
};

use common::{commit, git};
use serde_json::{Value, json};
use shown::Shown;
use standin::Site;

/// Build by an agent, a check by a command, and an agent that looks at it.
const STEPS: &str = "on = true
[workflows.code]
steps = [\"build\", \"quick\", \"look\"]
[steps.build]
run = \"worker-120k\"
[steps.quick]
command = \"test -e done.txt\"
if_failed = \"build\"
[steps.look]
run = \"my-reviewer\"
if_failed = \"build\"
";

/// Asks the program itself, whose jobs are run by it again.
fn ask(site: &Site, what: &str, more: &Value) -> Result<Value, String> {
	let mut given = json!({"session": "one", "folder": site.ground.root});
	for (key, value) in more.as_object().expect("it is an object") {
		given[key] = value.clone();
	}
	let session = given["session"].as_str().expect("it is text").to_owned();
	let mut asked = Command::new(env!("CARGO_BIN_EXE_foreman"))
		.args(["plugin", what])
		.env("HOME", site.home())
		// These tests may run in a job of foreman's themselves.
		.env_remove("FOREMAN_JOB")
		.env_remove("CLAUDECODE")
		// As where Claude Code gives it to what its plugins start.
		.env("CLAUDE_CODE_SESSION_ID", session)
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.expect("it starts");
	let mut input = asked.stdin.take().expect("it is open");
	input
		.write_all(given.to_string().as_bytes())
		.expect("it is written");
	drop(input);
	let said = asked.wait_with_output().expect("it ends");
	let text = String::from_utf8_lossy(&said.stdout).into_owned();
	if !said.status.success() {
		return Err(text + &String::from_utf8_lossy(&said.stderr));
	}
	serde_json::from_str(&text).map_err(|why| format!("{why}: {text}"))
}

/// Calls the tool `piece`, and gives its text.
fn piece(site: &Site, input: &Value) -> Result<String, String> {
	let answer = ask(site, "tool", &json!({"tool": "piece", "input": input}))?;
	Ok(answer["text"].as_str().unwrap_or_default().to_owned())
}

/// What the session is told at its next look.
fn news(site: &Site) -> String {
	let told = ask(site, "tick", &json!({})).expect("it looks");
	let news = told["news"].as_array().expect("there is a list");
	let news = news.iter().filter_map(Value::as_str);
	news.collect::<Vec<_>>().join("\n")
}

/// Looks until the state page has these words, and gives all that the session
/// was told on the way.
fn until(site: &Site, words: &str) -> String {
	let begun = Instant::now();
	let mut told = String::new();
	loop {
		told += &news(site);
		let page = site.tool("one", "state", &json!({})).expect("a page");
		if page.contains(words) {
			return told;
		}
		assert!(
			begun.elapsed() < Duration::from_secs(40),
			"{words}: {page}\n{told}"
		);
		thread::sleep(Duration::from_millis(100));
	}
}

/// Has a worker end with these words.
fn ends(site: &Site, id: &str, text: &str) {
	site.says(id, text);
	site.does(id, "done");
}

/// Has W-01 go through its steps.
fn go(site: &Site) -> Result<String, String> {
	piece(
		site,
		&json!({"action": "go_on", "piece": "W-01",
			"task": "Build the retry.", "prompt": "You do one piece."}),
	)
}

/// Nobody but foreman starts, reports or reads anything on the way: what the
/// check finds goes back to the step that mends it, and the session hears of
/// the piece once, at its end.
#[test]
fn a_piece_goes_through_its_steps_and_is_ready_to_merge() {
	let site = Site::new();
	site.set(STEPS);
	let said = go(&site).expect("it goes");
	assert!(said.contains("build, quick, look"), "{said}");
	let args = site.file("args.a0");
	for part in ["Build the retry.", "the step build of it", "You do one"] {
		assert!(args.contains(part), "{part}: {args}");
	}
	let by_hand = site.start().expect_err("it is foreman's");
	assert!(by_hand.contains("by itself"), "{by_hand}");
	assert_eq!(until(&site, "▶ build"), "");
	ends(&site, "a0", "I built it.\n\npassed");
	// The check fails, and the same step mends it.
	assert_eq!(until(&site, "build mends what quick found"), "");
	let args = site.file("args.a1");
	assert!(args.contains("exit 1"), "{args}");
	assert!(args.contains("test -e done.txt"), "{args}");
	commit(&site.tree, "done.txt", "done");
	ends(&site, "a1", "Mended.\npassed");
	assert_eq!(until(&site, "▶ look"), "");
	assert!(site.file("args.a2").contains("--agent\nmy-reviewer"));
	ends(&site, "a2", "Nothing to say.\n**passed**");
	let told = until(&site, "ready to merge");
	assert!(told.contains("W-01 \"Retry it\" went through"), "{told}");
	assert!(told.contains("✓ build  ✓ quick  ✓ look"), "{told}");
	assert!(!told.contains("The worker"), "{told}");
	assert_eq!(news(&site), "");
	// The check counts as the one that the piece needs.
	let page = site.tool("one", "state", &json!({"piece": "W-01"}));
	let page = page.expect("a page");
	assert!(page.contains("quick checks: passed"), "{page}");
	assert!(page.contains("itself   all its steps are done"), "{page}");
	assert_eq!(
		git(&site.ground.root, &["log", "--oneline"])
			.lines()
			.count(),
		1
	);
}

/// Build, a check that counts how often it ran, and two that look at it.
const FOUR: &str = "on = true
[workflows.code]
steps = [\"build\", \"quick\", \"look\", \"last\"]
[steps.build]
run = \"worker-120k\"
[steps.quick]
command = \"echo ran >> \\\"$HOME/.claude/checks\\\"\"
if_failed = \"build\"
[steps.look]
run = \"my-reviewer\"
if_failed = \"build\"
[steps.last]
run = \"my-reviewer\"
if_failed = \"build\"
";

/// How often that check ran.
fn checks(site: &Site) -> usize {
	let ran = fs::read_to_string(site.home().join(".claude/checks"));
	ran.unwrap_or_default().lines().count()
}

/// A piece with those steps that is built and checked, and is looked at.
fn looked_at() -> Site {
	let site = Site::new();
	site.set(FOUR);
	go(&site).expect("it goes");
	commit(&site.tree, "retry.txt", "once");
	ends(&site, "a0", "passed");
	until(&site, "▶ look");
	assert_eq!(checks(&site), 1);
	site
}

/// Ready means that the code as it is passed every step: a check that passed is
/// done again where a mend came after it, and not where that changed nothing.
#[test]
fn what_a_later_mend_changed_is_checked_again() {
	let site = looked_at();
	ends(&site, "a1", "It never ends.\nfailed");
	until(&site, "build mends what look found");
	commit(&site.tree, "retry.txt", "thrice");
	ends(&site, "a2", "passed");
	until(&site, "✓ quick  ▶ look");
	assert_eq!(checks(&site), 2, "the mend was not checked");
	ends(&site, "a3", "passed");
	until(&site, "▶ last");
	ends(&site, "a4", "Still not.\nfailed");
	until(&site, "build mends what last found");
	ends(&site, "a5", "It is right as it is.\npassed");
	until(&site, "▶ last");
	assert_eq!(checks(&site), 2, "nothing was changed");
	ends(&site, "a6", "passed");
	let told = until(&site, "ready to merge");
	assert!(told.contains("✓ build  ✓ quick  ✓ look  ✓ last"), "{told}");
}

/// The same where whoever coordinates mended it by hand, and where the view asks
/// with which step it goes on.
#[test]
fn what_was_changed_by_hand_is_checked_again() {
	let site = looked_at();
	ends(&site, "a1", "Bad.\nfailed");
	until(&site, "build mends what look found");
	let stop = json!({"action": "stop", "piece": "W-01"});
	piece(&site, &stop).expect("it is stopped");
	commit(&site.tree, "retry.txt", "by hand");
	let mut shown = Shown::of(&site.ground, (128, 44), None);
	shown.see("stopped");
	shown.click("Retry it");
	shown.click("stopped: taken over");
	shown.press_for("\r", "Have W-01 go on by itself, with quick?");
	// Whoever begins a step is not to leave in the middle of it.
	shown.press_for("y", "by itself · step 3 of 4");
	shown.quit();
	until(&site, "✓ quick  ▶ look");
	assert_eq!(checks(&site), 2);
}

/// One that judges and changes something itself is asked again too: nobody
/// looked at that.
#[test]
fn what_a_reviewer_changed_is_looked_at() {
	let site = looked_at();
	commit(&site.tree, "typo.txt", "by the reviewer");
	ends(&site, "a1", "passed");
	until(&site, "✓ quick  ▶ look");
	assert_eq!(checks(&site), 2);
	ends(&site, "a2", "passed");
	until(&site, "✓ look  ▶ last");
	ends(&site, "a3", "passed");
	until(&site, "ready to merge");
}

/// A reviewer that has no step to mend what it finds is one all the same, also
/// before the first check.
#[test]
fn a_reviewer_before_the_first_check_is_asked_again() {
	let site = Site::new();
	site.set(
		"on = true
[workflows.code]
steps = [\"build\", \"look\", \"last\"]
[steps.build]
run = \"worker-120k\"
[steps.look]
run = \"my-reviewer\"
[steps.last]
run = \"my-reviewer\"
if_failed = \"fix\"
[steps.fix]
run = \"worker-120k\"
",
	);
	go(&site).expect("it goes");
	commit(&site.tree, "retry.txt", "once");
	ends(&site, "a0", "passed");
	until(&site, "✓ build  ▶ look");
	ends(&site, "a1", "passed");
	until(&site, "✓ look  ▶ last");
	ends(&site, "a2", "Bad.\nfailed");
	until(&site, "fix mends what last found");
	commit(&site.tree, "retry.txt", "twice");
	ends(&site, "a3", "passed");
	until(&site, "✓ build  ▶ look");
	ends(&site, "a4", "passed");
	until(&site, "✓ look  ▶ last");
	ends(&site, "a5", "passed");
	until(&site, "ready to merge");
}

/// Two reviewers that each mend a trifle themselves are no endless round.
#[test]
fn two_that_change_something_once_come_to_an_end() {
	let site = looked_at();
	commit(&site.tree, "typo.txt", "by the first");
	ends(&site, "a1", "passed");
	until(&site, "✓ quick  ▶ look");
	ends(&site, "a2", "passed");
	until(&site, "▶ last");
	commit(&site.tree, "typo.txt", "by the second");
	ends(&site, "a3", "passed");
	until(&site, "✓ quick  ▶ look");
	ends(&site, "a4", "passed");
	until(&site, "▶ last");
	ends(&site, "a5", "passed");
	until(&site, "ready to merge");
	assert_eq!(checks(&site), 3);
}

/// A mend that a limit cut off may have changed something all the same.
#[test]
fn what_a_mend_changed_that_was_cut_off_is_checked_again() {
	let site = looked_at();
	ends(&site, "a1", "Bad.\nfailed");
	until(&site, "build mends what look found");
	commit(&site.tree, "retry.txt", "mended");
	let limits = json!([{"kind": "seven_day", "percentUsed": 95,
		"resetsAt": "2099-01-01T00:00:00Z"}]);
	ask(&site, "tick", &json!({"limits": limits})).expect("it is heard");
	ends(&site, "a2", "You have hit your limit.");
	until(&site, "waits: no worker is started");
	site.set(&FOUR.replacen("on = true", "on = true\nuntil_percent = 99", 1));
	until(&site, "build mends what look found");
	ends(&site, "a3", "It is mended already.\npassed");
	let begun = Instant::now();
	while site.file("args.a4").is_empty() {
		assert!(
			begun.elapsed() < Duration::from_secs(20),
			"look never began"
		);
		news(&site);
		thread::sleep(Duration::from_millis(100));
	}
	assert_eq!(checks(&site), 2);
}

/// What fails a second time is the session's, with what was found both times.
/// It has the piece go on from where it wants.
#[test]
fn the_session_gets_what_fails_twice_and_has_it_go_on() {
	let site = Site::new();
	site.set(STEPS);
	go(&site).expect("it goes");
	ends(&site, "a0", "passed");
	until(&site, "build mends what quick found");
	ends(&site, "a1", "I thought so.\npassed");
	let told = until(&site, "stopped: quick failed twice");
	assert!(told.contains("does not go on by itself"), "{told}");
	assert_eq!(told.matches("quick (failed):").count(), 2, "{told}");
	assert_eq!(news(&site), "");
	let input = json!({"action": "go_on", "piece": "W-01", "step": "look",
		"task": "The check is wrong, leave it."});
	piece(&site, &input).expect("it goes on");
	until(&site, "✓ build  – quick  ▶ look");
	let args = site.file("args.a2");
	assert!(args.contains("Added later: The check is wrong"), "{args}");
}

/// Without the one word nobody knows how it went, and that is no success.
#[test]
fn an_end_that_says_nothing_counts_as_no_success() {
	let site = Site::new();
	site.set(STEPS);
	go(&site).expect("it goes");
	ends(&site, "a0", "I think that it works.");
	let told = until(&site, "stopped: how build ended is not known");
	assert!(told.contains("I think that it works."), "{told}");
	assert_eq!(site.file("args.a1"), "");
}

/// It is off until the person sets it, and says at once what is missing.
#[test]
fn nothing_goes_by_itself_that_the_person_did_not_set() {
	let site = Site::new();
	let why = go(&site).expect_err("there is no workflow");
	assert!(why.contains("[workflows.code]"), "{why}");
	let project = site.ground.root.join(".claude");
	fs::create_dir_all(&project).expect("it is made");
	let shared = STEPS.replace("on = true\n", "");
	fs::write(project.join("foreman.toml"), shared).expect("it is written");
	let why = go(&site).expect_err("a project cannot switch it on");
	assert!(why.contains("[workflows.code]"), "{why}");
	site.set(&STEPS.replace("on = true", "on = false"));
	let why = go(&site).expect_err("no workers");
	assert!(why.contains("[background]"), "{why}");
	assert_eq!(site.file("calls"), "");
}

/// Stopped by hand it stays so with nobody at work, and the session has it back.
#[test]
fn it_is_stopped_with_what_runs() {
	let site = Site::new();
	site.set(STEPS);
	go(&site).expect("it goes");
	piece(&site, &json!({"action": "stop", "piece": "W-01"}))
		.expect("it is stopped");
	assert!(site.file("calls").contains("stop a0"));
	assert_eq!(until(&site, "stopped: taken over by hand"), "");
	site.start().expect("it is the session's again");
}

/// Of several that look at once, one starts the next step.
#[test]
fn several_that_look_start_a_step_once() {
	let site = Site::new();
	site.set(&STEPS.replace("test -e done.txt", "true"));
	go(&site).expect("it goes");
	ends(&site, "a0", "passed");
	thread::scope(|scope| {
		for _ in 0..6 {
			scope.spawn(|| news(&site));
		}
	});
	until(&site, "▶ look");
	let calls = site.file("calls");
	assert_eq!(calls.lines().filter(|it| it.starts_with("--bg")).count(), 2);
}

/// Whichever chat's look begins the next step, its job is not that chat's.
#[test]
fn a_step_is_not_of_the_chat_whose_look_began_it() {
	let site = Site::new();
	site.set(&STEPS.replace("test -e done.txt", "sleep 20"));
	go(&site).expect("it goes");
	ends(&site, "a0", "passed");
	site.tool("two", "state", &json!({}))
		.expect("it coordinates too");
	let record = rusqlite::Connection::open(foreman::ask::record(&site.home()))
		.expect("it opens");
	let ordered = || {
		let mut asked = record
			.prepare("SELECT session FROM jobs WHERE kind = 'quick'")
			.expect("it is asked");
		let rows = asked.query_map([], |row| row.get(0)).expect("rows");
		rows.map(|it| it.expect("a row"))
			.collect::<Vec<Option<String>>>()
	};
	let begun = Instant::now();
	while ordered().is_empty() {
		assert!(begun.elapsed() < Duration::from_secs(20), "never begun");
		ask(&site, "tick", &json!({"session": "two"})).expect("it looks");
		thread::sleep(Duration::from_millis(100));
	}
	assert_eq!(ordered(), [None]);
	piece(&site, &json!({"action": "stop", "piece": "W-01"}))
		.expect("it is stopped");
}

/// The board says how far it is, though nobody told foreman anything. The person
/// stops it there and has it go on; the view starts the next step itself, with
/// no chat open.
#[test]
fn the_person_sees_it_stops_it_and_has_it_go_on() {
	let site = Site::new();
	site.set(STEPS);
	go(&site).expect("it goes");
	let mut shown = Shown::of(&site.ground, (128, 44), None);
	shown.see("by itself · step 1 of 3");
	shown.click("Retry it");
	shown.see("▶ build  · quick  · look");
	shown.click("by itself · step 1 of 3");
	shown.press_for("x", "Have W-01 not go on by itself");
	shown.press_for("y", "stopped: you stopped it in the view");
	assert!(site.file("calls").contains("stop a0"));
	shown.press_for("\r", "Have W-01 go on by itself, with build?");
	shown.press_for("y", "by itself · step 1 of 3");
	shown.see("▶ build");
	let begun = Instant::now();
	while site.file("args.a1").is_empty() {
		assert!(begun.elapsed() < Duration::from_secs(20), "none began");
		thread::sleep(Duration::from_millis(100));
	}
	commit(&site.tree, "done.txt", "done");
	ends(&site, "a1", "passed");
	// Each may take a look of its own, which come less often on a busy computer.
	shown.see("✓ build");
	shown.see("✓ build  ✓ quick");
	shown.see("✓ build  ✓ quick  ▶ look");
	shown.quit();
}

/// A worker that a limit cut off found nothing: its step waits for the limit to
/// start anew, and is done again then with nobody told in between.
#[test]
fn it_waits_out_a_limit_and_goes_on_from_the_same_step() {
	let site = Site::new();
	site.set(STEPS);
	go(&site).expect("it goes");
	let limits = json!([{"kind": "seven_day", "percentUsed": 95,
		"resetsAt": "2099-01-01T00:00:00Z"}]);
	ask(&site, "tick", &json!({"limits": limits})).expect("it is heard");
	ends(&site, "a0", "You have hit your limit.");
	let told = until(&site, "step 1 of 3, waits: no worker is started");
	assert!(!told.contains("does not go on"), "{told}");
	assert_eq!(site.file("args.a1"), "");
	site.set(&STEPS.replace("on = true", "on = true\nuntil_percent = 99"));
	until(&site, "▶ build");
	assert!(site.file("args.a1").contains("the step build of it"));
}

/// How often the stand-in was asked to start one.
fn started(site: &Site) -> usize {
	let calls = site.file("calls");
	calls.lines().filter(|it| it.starts_with("--bg")).count()
}

/// Has the next worker take so many seconds to start.
fn starts_slowly(site: &Site, seconds: &str) {
	fs::write(site.claude().join("slow.--bg"), seconds).expect("it is written");
}

/// A worker of a step that goes on by hand is one like any other: the session
/// hears of its end.
#[test]
fn a_worker_that_goes_on_by_hand_is_told_of() {
	let site = Site::new();
	site.set(STEPS);
	go(&site).expect("it goes");
	ends(&site, "a0", "I think that it works.");
	until(&site, "stopped: how build ended is not known");
	thread::sleep(Duration::from_millis(20));
	site.tell("Say how it ended.").expect("it is told");
	assert_eq!(news(&site), "");
	ends(&site, "a0", "FOUND IT");
	let told = news(&site);
	assert!(told.contains("is done after "), "{told}");
	assert!(told.contains("FOUND IT"), "{told}");
	assert_eq!(news(&site), "");
}

/// Stopped while a step just begins, nobody stays at work either.
#[test]
fn a_step_that_is_beginning_is_stopped_too() {
	let site = Site::new();
	site.set(STEPS);
	starts_slowly(&site, "3");
	thread::scope(|scope| {
		let goes = scope.spawn(|| go(&site));
		site.waits_for("under-way");
		let stop = json!({"action": "stop", "piece": "W-01"});
		let said = piece(&site, &stop).expect("it is stopped");
		assert!(said.contains("just beginning"), "{said}");
		let _ = goes.join().expect("it ran");
	});
	assert!(site.file("calls").contains("stop a0"));
	assert_eq!(news(&site), "");
	site.start().expect("nobody is at work");
}

/// Stopped and gone on with at once, the first worker is gone before the second
/// is started.
#[test]
fn two_are_never_at_work_on_one_piece() {
	let site = Site::new();
	site.set(STEPS);
	starts_slowly(&site, "3");
	thread::scope(|scope| {
		let goes = scope.spawn(|| go(&site));
		site.waits_for("under-way");
		piece(&site, &json!({"action": "stop", "piece": "W-01"}))
			.expect("it is stopped");
		piece(&site, &json!({"action": "go_on", "piece": "W-01"}))
			.expect("it goes on");
		assert_eq!(started(&site), 1, "the first is not there yet");
		let _ = goes.join().expect("it ran");
	});
	until(&site, "▶ build");
	let begun = Instant::now();
	while site.file("args.a1").is_empty() {
		assert!(begun.elapsed() < Duration::from_secs(20), "none began");
		news(&site);
	}
	let calls = site.file("calls");
	let gone = calls.find("stop a0").expect("the first is stopped");
	assert!(gone < calls.rfind("--bg").expect("a second"), "{calls}");
	assert_eq!(started(&site), 2);
}

/// What has W-01 go through its steps, for a program that is cut off at it.
fn going() -> Value {
	json!({"tool": "piece", "input": {"action": "go_on", "piece": "W-01",
		"task": "Build the retry.", "prompt": "You do one piece."}})
}

/// A worker whose starter was cut off is found again, and no second one is
/// started.
#[test]
fn a_worker_that_nobody_noted_is_found_again() {
	let site = Site::new();
	site.set(STEPS);
	starts_slowly(&site, "2");
	site.cut_off("tool", &going());
	site.waits_long_enough();
	fs::write(site.claude().join("unreadable"), "").expect("it is written");
	news(&site);
	until(&site, "▶ build");
	news(&site);
	let page = site.tool("one", "state", &json!({})).expect("a page");
	assert!(!page.contains("cannot be read"), "{page}");
	assert_eq!((started(&site), site.at_work()), (1, 1));
	ends(&site, "a0", "passed");
	until(&site, "build mends what quick found");
}

/// Stopped before it is found, it is ended all the same, and only then another
/// is started.
#[test]
fn a_worker_that_nobody_noted_is_stopped_too() {
	let site = Site::new();
	site.set(STEPS);
	starts_slowly(&site, "2");
	site.cut_off("tool", &going());
	piece(&site, &json!({"action": "stop", "piece": "W-01"})).expect("it is");
	piece(&site, &json!({"action": "go_on", "piece": "W-01"})).expect("so");
	news(&site);
	assert_eq!((started(&site), site.at_work()), (1, 1));
	site.waits_long_enough();
	for _ in 0..4 {
		// It works on meanwhile.
		site.says("a0", "I am at it.");
		news(&site);
	}
	assert_eq!((started(&site), site.at_work()), (2, 1));
	assert!(site.file("calls").contains("stop a0"));
}

/// One that somebody stopped is not begun anew, also where it never began.
#[test]
fn a_stopped_step_is_not_begun_anew() {
	let site = Site::new();
	site.set(STEPS);
	starts_slowly(&site, "2");
	fs::write(site.claude().join("refuses"), "").expect("it is written");
	site.cut_off("tool", &going());
	fs::remove_file(site.claude().join("refuses")).expect("it is gone");
	let stop = json!({"action": "stop", "worker": 1});
	site.tool("one", "worker", &stop).expect("it is heard");
	site.waits_long_enough();
	until(&site, "stopped: the worker of build was stopped");
	assert_eq!(started(&site), 1);
}

/// The job of a step whose starter was cut off ends with the piece.
#[test]
fn a_job_that_nobody_noted_is_stopped_too() {
	let site = Site::new();
	site.set(
		"on = true
[workflows.code]
steps = [\"quick\"]
[steps.quick]
command = \"sleep 30; test -e done.txt\"
",
	);
	go(&site).expect("it goes");
	site.sql("UPDATE flow_runs SET job = NULL; UPDATE flows SET busy_at = 1");
	piece(&site, &json!({"action": "stop", "piece": "W-01"})).expect("it is");
	let begun = Instant::now();
	loop {
		let page = site.tool("one", "state", &json!({"piece": "W-01"}));
		let page = page.expect("a page");
		if page.contains("quick checks: ended") || page.contains("stopped by") {
			break;
		}
		assert!(begun.elapsed() < Duration::from_secs(20), "{page}");
		thread::sleep(Duration::from_millis(200));
	}
}

/// Where none was started, the step is begun anew, and what others run on the
/// piece meanwhile is not taken for it.
#[test]
fn a_step_that_never_began_is_begun_anew() {
	let site = Site::new();
	site.set(STEPS);
	starts_slowly(&site, "2");
	fs::write(site.claude().join("refuses"), "").expect("it is written");
	site.cut_off("tool", &going());
	fs::remove_file(site.claude().join("refuses")).expect("it is gone");
	let ran = Command::new(env!("CARGO_BIN_EXE_foreman"))
		.args(["run", "--as", "quick", "--piece", "W-01", "--", "true"])
		.current_dir(&site.tree)
		.env("HOME", site.home())
		.env_remove("FOREMAN_JOB")
		.env_remove("CLAUDECODE")
		.env_remove("CLAUDE_CODE_SESSION_ID")
		.output()
		.expect("it runs");
	assert!(ran.status.success(), "{ran:?}");
	site.waits_long_enough();
	let told = news(&site) + &news(&site);
	assert!(!told.contains("never began"), "{told}");
	assert_eq!((started(&site), site.at_work()), (2, 1));
	until(&site, "▶ build");
}

/// A piece does not go on beside a worker that the session is just starting, or
/// telling something.
#[test]
fn it_waits_for_a_worker_that_is_beginning() {
	let site = Site::new();
	site.set(STEPS);
	go(&site).expect("it goes");
	piece(&site, &json!({"action": "stop", "piece": "W-01"})).expect("it is");
	let on = json!({"action": "go_on", "piece": "W-01"});
	thread::scope(|scope| {
		starts_slowly(&site, "2");
		let hand = scope.spawn(|| site.start());
		site.waits_for("under-way");
		piece(&site, &on).expect("it goes on, and waits");
		hand.join().expect("it ran").expect("it is started");
	});
	news(&site);
	assert_eq!((started(&site), site.at_work()), (2, 1));
	let page = site.tool("one", "state", &json!({})).expect("a page");
	assert!(page.contains("worker 2 is at work on it"), "{page}");
	piece(&site, &json!({"action": "stop", "piece": "W-01"})).expect("it is");
	site.does("a1", "done");
	news(&site);
	thread::scope(|scope| {
		fs::write(site.claude().join("slow.--resume"), "2").expect("so");
		let tell = json!({"action": "tell", "worker": 2, "task": "More."});
		let site = &site;
		let hand = scope.spawn(move || site.tool("one", "worker", &tell));
		site.waits_for("under-way");
		piece(site, &on).expect("it goes on, and waits");
		hand.join().expect("it ran").expect("it is told");
	});
	news(&site);
	assert_eq!((started(&site), site.at_work()), (2, 1));
}

/// One step that is a review.
const REVIEW: &str = "on = true
[workflows.code]
steps = [\"review\"]
[steps.review]
run = \"my-reviewer\"
";

/// The agent's own word is no review where adversarial-review is there: neither
/// where it has none, nor where it cannot be read.
#[test]
fn a_review_that_nobody_can_show_does_not_pass() {
	let none = json!({"format": 1, "reviews": []});
	for (says, why) in [(Value::Null, "reviews are"), (none, "has no review")] {
		let site = Site::new();
		site.set(REVIEW);
		site.plugin("adversarial-review", &says);
		go(&site).expect("it goes");
		ends(&site, "a0", "passed");
		let told = until(&site, "stopped: how review ended is not known");
		assert!(told.contains(why), "{told}");
	}
	let site = Site::new();
	site.set(REVIEW);
	go(&site).expect("it goes");
	ends(&site, "a0", "passed");
	until(&site, "ready to merge");
}

/// A review that came to its end is not done again for a limit that is near.
#[test]
fn a_verdict_near_a_limit_is_told() {
	let site = Site::new();
	site.set(REVIEW);
	go(&site).expect("it goes");
	let at = jiff::Timestamp::now().as_millisecond();
	let nothing = json!({"open": 0, "fixed": 0, "deferred": 0, "invalid": 0});
	let review = json!({"id": "r", "worktree": site.tree, "branch": "retry",
		"tree": null, "since": null, "pair": null, "state": "complete",
		"conclusion": "not yet", "findings": nothing, "model": null,
		"cost_usd": null, "began_at": at});
	let all = json!({"format": 1, "reviews": [review]});
	site.plugin("adversarial-review", &all);
	let limits = json!([{"kind": "seven_day", "percentUsed": 95,
		"resetsAt": "2099-01-01T00:00:00Z"}]);
	ask(&site, "tick", &json!({"limits": limits})).expect("it is heard");
	ends(&site, "a0", "The approach is wrong.\nfailed");
	let told = until(
		&site,
		"stopped: nothing open and no yes, review is done: not yet",
	);
	assert!(told.contains("The approach is wrong."), "{told}");
	assert!(told.contains("concluded: not yet"), "{told}");
	assert!(told.contains("yours to judge"), "{told}");
	assert!(!told.contains("adversarial-review"), "{told}");
}

/// Build, a review whose findings the session judges, and a last look.
const JUDGED: &str = "on = true
[workflows.code]
steps = [\"build\", \"review\", \"last\"]
[steps.build]
run = \"worker-120k\"
[steps.review]
run = \"my-reviewer\"
[steps.last]
run = \"my-reviewer\"
";

/// The latest review of the piece's branch, of all that it changed, which began
/// now and left so many findings open.
fn review_of(site: &Site, state: &str, open: usize, concluded: &str) -> Value {
	let findings = json!({"open": open, "fixed": 0, "deferred": 1,
		"invalid": 0});
	json!({"id": "r1", "worktree": site.tree, "branch": "retry",
		"tree": null, "base": git(&site.ground.root, &["rev-parse", "main"]),
		"since": null, "pair": null, "state": state,
		"conclusion": concluded, "findings": findings, "model": null,
		"cost_usd": null,
		"began_at": jiff::Timestamp::now().as_millisecond()})
}

/// Has adversarial-review have that one alone.
fn has_review(site: &Site, review: &Value) {
	let all = json!({"format": 1, "reviews": [review]});
	site.plugin("adversarial-review", &all);
}

/// W-01 at its review with these settings, which left three findings; and the
/// review.
fn judged(settings: &str) -> (Site, Value) {
	let site = Site::new();
	site.set(settings);
	go(&site).expect("it goes");
	commit(&site.tree, "retry.txt", "once");
	ends(&site, "a0", "passed");
	until(&site, "▶ review");
	let review = review_of(&site, "complete", 3, "ready after F1");
	has_review(&site, &review);
	ends(&site, "a1", "The review is recorded.\npassed");
	(site, review)
}

/// The review was made and nothing failed: what it left is the session's to
/// judge, and every place says so.
#[test]
fn findings_of_a_review_are_to_be_judged_and_no_failure() {
	let (site, _) = judged(JUDGED);
	let told = until(
		&site,
		"stopped: 3 findings to judge, review is done: ready after F1",
	);
	for part in [
		"Its reviewer concluded: ready after F1",
		"✓ build  ! review  · last",
		"yours to judge",
		"action go_on, with step for the one that mends",
		"settle them in adversarial-review",
		"review (3 findings to judge):",
		"The review r1 left 3 findings open",
	] {
		assert!(told.contains(part), "{part}: {told}");
	}
	let page = site.tool("one", "state", &json!({"piece": "W-01"}));
	let page = page.expect("a page");
	assert!(page.contains("yours to judge"), "{page}");
	for text in [&told, &page] {
		assert!(!text.contains("failed"), "{text}");
		assert!(!text.contains("names no step"), "{text}");
		assert!(!text.contains("✗ review"), "{text}");
	}
	let mut shown = Shown::of(&site.ground, (128, 44), None);
	shown.see("stopped: 3 findings to judge");
	shown.click("Retry it");
	shown.see("review is done: ready after F1");
	shown.see("! review");
	shown.quit();
	assert_eq!(news(&site), "");
}

/// A worker that was stopped over a review had its findings told by themselves,
/// and not as a failure either.
#[test]
fn a_worker_is_told_of_with_the_findings_to_judge() {
	let mends = "run = \"my-reviewer\"\nif_failed = \"build\"\n[steps.last]";
	let settings = JUDGED.replace("run = \"my-reviewer\"\n[steps.last]", mends);
	let (site, _) = judged(&settings);
	until(&site, "build mends what review found");
	piece(&site, &json!({"action": "stop", "piece": "W-01"}))
		.expect("it is stopped");
	let told = news(&site);
	assert!(
		told.contains("Its step review: 3 findings to judge."),
		"{told}"
	);
	assert!(!told.contains("failed"), "{told}");
}

/// Where the settings name who mends them, findings start that one. What is left
/// after that is the session's.
#[test]
fn findings_are_mended_first_where_a_step_is_named() {
	let mends = "run = \"my-reviewer\"\nif_failed = \"build\"\n[steps.last]";
	let settings = JUDGED.replace("run = \"my-reviewer\"\n[steps.last]", mends);
	let (site, _) = judged(&settings);
	assert_eq!(until(&site, "build mends what review found"), "");
	assert!(site.file("args.a2").contains("left 3 findings open"));
	commit(&site.tree, "retry.txt", "twice");
	ends(&site, "a2", "passed");
	until(&site, "▶ review");
	has_review(&site, &review_of(&site, "complete", 1, "not yet"));
	ends(&site, "a3", "passed");
	let told = until(
		&site,
		"stopped: 1 finding to judge, review is done again: not yet",
	);
	assert!(!told.contains("failed twice"), "{told}");
}

/// The review did not come to its end, so there is nothing to judge.
#[test]
fn a_review_that_broke_off_is_not_done() {
	let site = Site::new();
	site.set(JUDGED);
	go(&site).expect("it goes");
	ends(&site, "a0", "passed");
	until(&site, "▶ review");
	has_review(&site, &review_of(&site, "failed", 2, ""));
	ends(&site, "a1", "It broke off.\nfailed");
	let told = until(&site, "stopped: review failed");
	assert!(told.contains("✗ review"), "{told}");
	assert!(!told.contains("to judge"), "{told}");
}

/// Once the session dealt with each finding, the review is done: none is made
/// anew, also where the piece goes on from a later step.
#[test]
fn a_review_whose_findings_are_settled_is_done() {
	for step in [None, Some("last")] {
		let (site, mut review) = judged(JUDGED);
		until(&site, "3 findings to judge");
		review["findings"] =
			json!({"open": 0, "fixed": 0, "deferred": 2, "invalid": 2});
		has_review(&site, &review);
		let said = goes_on(&site, step).expect("it goes on");
		assert!(said.contains("with last"), "{said}");
		assert!(said.contains("findings of review are settled"), "{said}");
		assert!(!said.contains("goes on past"), "{said}");
		until(&site, "✓ build  ✓ review  ▶ last");
		ends(&site, "a2", "passed");
		until(&site, "ready to merge");
	}
}

/// It was the last step, and then nothing is left to do.
#[test]
fn a_piece_is_ready_with_its_last_findings_settled() {
	let last = JUDGED.replace("\"review\", \"last\"", "\"review\"");
	for by_person in [false, true] {
		let (site, mut review) = judged(&last);
		until(&site, "3 findings to judge");
		review["findings"]["open"] = 0.into();
		has_review(&site, &review);
		if by_person {
			let mut shown = Shown::of(&site.ground, (128, 44), None);
			shown.see("3 findings to judge");
			shown.click("Retry it");
			shown.click("stopped: 3 findings");
			shown.press_for("\r", "Have W-01 go on by itself? All its steps");
			shown.press_for("y", "ready to merge");
			shown.quit();
		} else {
			let said = goes_on(&site, None).expect("it goes on");
			assert!(said.contains("all its steps are done"), "{said}");
		}
		let told = until(&site, "ready to merge");
		assert!(told.contains("✓ build  ✓ review"), "{told}");
		assert_eq!(site.file("args.a2"), "");
	}
}

/// What was changed since was seen by nobody; a finding that is open still
/// waits; and a review of a part says nothing of the rest. Then another is made.
#[test]
fn a_review_is_made_anew_where_its_findings_do_not_settle_it() {
	for case in ["changed", "open", "part", "named"] {
		let (site, mut review) = judged(JUDGED);
		until(&site, "3 findings to judge");
		if case != "open" {
			review["findings"]["open"] = 0.into();
		}
		if case == "part" {
			review["paths"] = json!(["retry.txt"]);
		}
		if case == "changed" {
			commit(&site.tree, "retry.txt", "by hand");
		}
		has_review(&site, &review);
		let step = (case == "named").then_some("review");
		let said = goes_on(&site, step).expect("it goes on");
		assert!(said.contains("with review"), "{case}: {said}");
		assert!(!said.contains("settled"), "{case}: {said}");
		until(&site, "▶ review");
		assert!(site.file("args.a2").contains("the step review of it"));
	}
}

/// The longest task and the longest findings go to one worker together.
#[test]
fn a_long_task_with_long_findings_is_handed_over() {
	let site = Site::new();
	let long = "é".repeat(9000);
	let check = format!("echo {long}; test -e done.txt");
	site.set(&STEPS.replace("test -e done.txt", &check));
	let task = format!("Build it. {}", "x".repeat(11_900));
	let input = json!({"action": "go_on", "piece": "W-01", "task": task,
		"prompt": "You do one piece."});
	piece(&site, &input).expect("it goes");
	ends(&site, "a0", &format!("{long}\npassed"));
	until(&site, "build mends what quick found");
}

/// Has a worker end with these words where Claude Code takes them for a
/// question to the person.
fn ends_as_blocked(site: &Site, id: &str, text: &str) {
	site.says(id, text);
	site.does(id, "blocked");
}

/// Claude Code marks one as blocked whose last words ask something. Its last
/// line says all the same that the step is over, and the session gets the
/// report, which stands on the piece as any other.
#[test]
fn a_step_that_failed_with_a_question_is_over() {
	let site = Site::new();
	site.set(STEPS);
	go(&site).expect("it goes");
	let report = "The brief is wrong.\n\nTo be decided: a or b?\n\nfailed";
	ends_as_blocked(&site, "a0", report);
	let told = until(&site, "stopped: build failed");
	assert!(told.contains("To be decided: a or b?"), "{told}");
	assert!(!told.contains("waits for the person"), "{told}");
	assert_eq!(news(&site), "");
	let page = site.tool("one", "state", &json!({"piece": "W-01"}));
	let page = page.expect("a page");
	assert!(page.contains("The brief is wrong."), "{page}");
	assert!(!page.contains("waits for the person"), "{page}");
}

/// The same line has the next step begin, or the one that mends.
#[test]
fn a_blocked_worker_with_its_last_line_has_the_piece_go_on() {
	let site = looked_at();
	ends_as_blocked(&site, "a1", "Shall it retry for good?\n\n**failed**");
	assert_eq!(until(&site, "build mends what look found"), "");
	assert!(site.file("args.a2").contains("Shall it retry for good?"));
	ends_as_blocked(&site, "a2", "Is once enough?\npassed");
	assert_eq!(until(&site, "▶ look"), "");
}

/// One whose process Claude Code has ended meanwhile was not stopped: it had
/// said how its step went.
#[test]
fn a_blocked_worker_without_a_process_has_ended_as_it_said() {
	let site = Site::new();
	site.set(STEPS);
	go(&site).expect("it goes");
	ends_as_blocked(&site, "a0", "Which one?\nfailed");
	fs::remove_file(site.claude().join("there.a0")).expect("it is gone");
	until(&site, "stopped: build failed");
}

/// What it left running may still change the code, so its step is not over; and
/// that may be what waits for a permission, which nobody else would tell of.
#[test]
fn a_blocked_worker_that_left_something_running_waits_for_the_person() {
	for in_flight in [json!({"tasks": 1}), json!({"tasks": 0, "queued": 1})] {
		let site = Site::new();
		site.set(STEPS);
		go(&site).expect("it goes");
		let needs = "permission to use Bash";
		site.keeps("a0", &json!({"needs": needs, "inFlight": in_flight}));
		ends_as_blocked(&site, "a0", "Which one?\nfailed");
		let told = news(&site);
		let words = format!("waits for the person: {needs}");
		assert!(told.contains(&words), "{in_flight}: {told}");
		let page = site.tool("one", "state", &json!({})).expect("a page");
		assert!(page.contains("▶ build"), "{page}");
		site.keeps("a0", &json!({"inFlight": {"tasks": 0, "queued": 0}}));
		until(&site, "stopped: build failed");
	}
}

/// What Claude Code keeps of one whose turn is over and of which a shell runs,
/// begun so many minutes ago, beside one that is over.
fn leaves_running(minutes: i64) -> Value {
	let now = jiff::Timestamp::now().as_millisecond();
	let began = now - minutes * 60 * 1000;
	json!({"tempo": "idle", "inFlight": {"tasks": 1, "queued": 0},
		"fan": [
			{"id": "b1", "kind": "shell", "label": "cargo build",
				"startedAt": began, "doneAt": now},
			{"id": "b2", "kind": "shell", "label": "cat >\n notes.txt",
				"startedAt": began}]})
}

/// A command that a worker forgot, such as one that waits for input, holds its
/// step for ever. Whether it works nobody can tell, so the step goes on; but the
/// session hears of it soon, and once for each time that the worker ends.
#[test]
fn a_worker_that_said_how_it_went_and_left_something_running_is_told_of() {
	for state in ["done", "working"] {
		let site = Site::new();
		site.set(&STEPS.replace("test -e done.txt", "true"));
		go(&site).expect("it goes");
		site.does("a0", state);
		site.keeps("a0", &leaves_running(16));
		// It may end in a moment.
		site.said("a0", "It is built.\n\npassed", 10);
		assert_eq!(news(&site), "", "{state}");
		site.said("a0", "It is built.\n\npassed", 90);
		let told = news(&site);
		for words in [
			"The worker 1 \"build\" on W-01 ended with passed",
			"still runs: \"cat > notes.txt\", for 16 min",
			"Its step goes on until that has ended",
		] {
			assert!(told.contains(words), "{state}, {words}: {told}");
		}
		assert!(!told.contains("cargo build"), "that is over: {told}");
		assert_eq!(news(&site) + &news(&site), "", "{state}: it is told once");
		let page = site.tool("one", "state", &json!({})).expect("a page");
		assert!(page.contains("▶ build"), "{state}: {page}");
		// It spoke again, and still something runs.
		site.said("a0", "Still built.\n\n**failed**", 70);
		let told = news(&site);
		assert!(told.contains("ended with failed"), "{state}: {told}");
		assert_eq!(news(&site), "", "{state}");
		site.said("a0", "It is built after all.\n\npassed", 70);
		site.is_idle("a0");
		assert_eq!(until(&site, "✓ quick  ▶ look"), "", "{state}");
	}
}

/// Of several that look at once, one tells it.
#[test]
fn what_a_worker_left_running_is_told_by_one_that_looks() {
	let site = Site::new();
	site.set(STEPS);
	go(&site).expect("it goes");
	site.does("a0", "done");
	site.keeps("a0", &leaves_running(3));
	site.said("a0", "passed", 90);
	let told: usize = thread::scope(|scope| {
		let all: Vec<_> = (0..6).map(|_| scope.spawn(|| news(&site))).collect();
		let all = all.into_iter().map(|it| it.join().expect("it looks"));
		all.map(|it| it.matches("ended with passed").count()).sum()
	});
	assert_eq!(told, 1);
}

/// Nothing is said of one that may still go on by itself, and no command is
/// named where it is not certain which one runs.
#[test]
fn a_worker_is_said_to_have_left_something_only_where_that_is_known() {
	let site = Site::new();
	site.set(STEPS);
	go(&site).expect("it goes");
	let with = |key: &str, value: Value| {
		let mut all = leaves_running(3);
		all[key] = value;
		all
	};
	let user = json!({"type": "user", "message":
		{"content": [{"type": "text", "text": "And the log?"}]}});
	for (what, kept, text, more) in [
		("nothing is kept", Value::Null, "passed", None),
		(
			"it is to hear more",
			with("inFlight", json!({"tasks": 1, "queued": 1})),
			"passed",
			None,
		),
		(
			"in its turn",
			with("tempo", json!("active")),
			"passed",
			None,
		),
		("told something", leaves_running(3), "passed", Some(user)),
		("no last line", leaves_running(3), "I wait for it.", None),
	] {
		site.keeps("a0", &kept);
		site.said("a0", text, 90);
		if let Some(more) = more {
			site.adds("a0", &[more]);
		}
		assert_eq!(news(&site), "", "{what}");
	}
	for (tasks, words) in [
		(1, "something that it started still runs. "),
		(3, "3 things that it started still run. "),
	] {
		let mut kept = leaves_running(3);
		kept["inFlight"] = json!({"tasks": tasks});
		kept["fan"] = json!([{"label": "one"}, {"label": "two"}]);
		site.keeps("a0", &kept);
		site.said("a0", "passed", 90 + tasks);
		let told = news(&site);
		assert!(told.contains(words), "{told}");
		assert!(!told.contains("\"one\""), "{told}");
	}
}

/// After a long silence the session is told the same facts, and not to look
/// whether the worker still works.
#[test]
fn a_silent_worker_that_left_something_running_is_told_of_with_that() {
	let site = Site::new();
	site.set(STEPS);
	go(&site).expect("it goes");
	site.does("a0", "done");
	site.keeps("a0", &leaves_running(30));
	site.said("a0", "passed", 90);
	assert!(news(&site).contains("ended with passed"));
	// Its files were all written just now.
	let file = site.home().join(".claude/projects/it/a0-0000.jsonl");
	let at = std::time::SystemTime::now() - Duration::from_secs(25 * 60);
	let file = fs::File::options().write(true).open(file);
	file.expect("it opens").set_modified(at).expect("it is set");
	site.sql("UPDATE workers SET seen_at = seen_at - 1500000");
	let told = news(&site);
	assert!(told.contains("has given no sign for 25 minutes"), "{told}");
	assert!(told.contains("ended with passed"), "{told}");
	assert!(told.contains("\"cat > notes.txt\", for 30 min"), "{told}");
	assert!(!told.contains("whether it still works"), "{told}");
	assert_eq!(news(&site), "");
	// Where nobody looked until then, it is one message and not two.
	site.sql("DELETE FROM told; UPDATE workers SET silence_told_at = NULL");
	let told = news(&site);
	assert_eq!(told.matches("ended with passed").count(), 1, "{told}");
	assert_eq!(news(&site), "");
}

/// One that the session started by hand does no step, and none is spoken of.
#[test]
fn a_worker_without_a_step_that_left_something_is_told_of_without_one() {
	let site = Site::new();
	site.start().expect("it is started");
	site.does("a0", "done");
	site.keeps("a0", &leaves_running(3));
	site.said("a0", "passed", 90);
	let told = news(&site);
	assert!(told.contains("ended with passed"), "{told}");
	assert!(!told.contains("step"), "{told}");
}

/// Claude Code goes by how the words sound, and calls one at work whose report
/// says that something is still to come. Its last line ends the step at once.
#[test]
fn a_worker_whose_turn_is_over_has_ended_though_it_is_called_working() {
	let site = looked_at();
	site.is_idle("a1");
	site.says("a1", "The review is still to come.\n\nfailed");
	assert_eq!(until(&site, "build mends what look found"), "");
	assert!(
		site.file("args.a2")
			.contains("The review is still to come.")
	);
	site.is_idle("a2");
	site.says("a2", "Waiting on its report.\npassed");
	assert_eq!(until(&site, "▶ look"), "");
}

/// It is taken for done only where all says so: what Claude Code keeps, which
/// may be of another form, and the conversation, whichever was written first.
#[test]
fn a_worker_that_may_still_do_something_is_at_work() {
	let idle =
		|| json!({"tempo": "idle", "inFlight": {"tasks": 0, "queued": 0}});
	let with = |key: &str, value: Value| {
		let mut all = idle();
		all[key] = value;
		all
	};
	let user = json!({"type": "user", "message":
		{"content": [{"type": "text", "text": "And the log?"}]}});
	let tool = json!({"type": "assistant", "message":
		{"stop_reason": "tool_use",
			"content": [{"type": "tool_use", "name": "Bash"}]}});
	let site = Site::new();
	site.set(STEPS);
	go(&site).expect("it goes");
	for (what, kept, more) in [
		("nothing is kept", Value::Null, None),
		("no tempo", with("tempo", Value::Null), None),
		("in its turn", with("tempo", json!("active")), None),
		("no word of what runs", with("inFlight", Value::Null), None),
		(
			"an agent runs",
			with("inFlight", json!({"tasks": 1, "queued": 0})),
			None,
		),
		(
			"it is to hear more",
			with("inFlight", json!({"tasks": 0, "queued": 1})),
			None,
		),
		("a new turn", idle(), Some(user)),
		("a tool", idle(), Some(tool)),
	] {
		site.keeps("a0", &kept);
		site.said("a0", "It is built.\npassed", 3600);
		if let Some(more) = more {
			site.adds("a0", &[more]);
		}
		let told = news(&site) + &news(&site);
		// That something runs on is said, and ends nothing.
		let left = told.matches("still runs").count();
		assert_eq!(left, usize::from(what == "an agent runs"), "{what}");
		assert!(left == 1 || told.is_empty(), "{what}: {told}");
		let page = site.tool("one", "state", &json!({})).expect("a page");
		assert!(page.contains("▶ build"), "{what}: {page}");
	}
}

/// One that forgot the line goes on no more either. That is said only after a
/// while, since it may still be about to begin with something.
#[test]
fn a_worker_that_forgot_its_line_has_ended_after_five_minutes() {
	let site = Site::new();
	site.set(STEPS);
	go(&site).expect("it goes");
	// Its agent may have run on long after its words, and it goes on with what
	// that one says.
	for (words, still) in [(4 * 60, 3600), (20 * 60, 0), (20 * 60, 4 * 60)] {
		site.is_idle_since("a0", still);
		site.said("a0", "Waiting on the report.", words);
		assert_eq!(news(&site) + &news(&site), "", "{words}, {still}");
		let page = site.tool("one", "state", &json!({})).expect("a page");
		assert!(page.contains("▶ build"), "{words}, {still}: {page}");
	}
	site.is_idle_since("a0", 5 * 60 + 5);
	site.said("a0", "Waiting on the report.", 5 * 60 + 5);
	let told = until(&site, "stopped: how build ended is not known");
	assert!(told.contains("Waiting on the report."), "{told}");
}

/// One whose process is gone in the middle of its work was cut off, whatever it
/// had said before; and so was what one had left running.
#[test]
fn a_worker_that_was_cut_off_has_not_ended_as_it_said() {
	for (state, kept) in [
		(
			"working",
			json!({"tempo": "active", "inFlight": {"tasks": 0, "queued": 0}}),
		),
		("blocked", json!({"inFlight": {"tasks": 1}})),
	] {
		let site = Site::new();
		site.set(STEPS);
		go(&site).expect("it goes");
		site.keeps("a0", &kept);
		site.says("a0", "It is built.\npassed");
		site.does("a0", state);
		fs::remove_file(site.claude().join("there.a0")).expect("it is gone");
		until(&site, "stopped: the worker of build was stopped");
	}
}

/// One that really needs an answer waits for the person: where its last words
/// have no such line, and where that line is older than what it waits with.
#[test]
fn a_step_that_waits_for_the_person_is_not_over() {
	let text = |text: &str| {
		json!({"type": "assistant", "message": {"stop_reason": "end_turn",
			"content": [{"type": "text", "text": text}]}})
	};
	let wants = |tool: &str| {
		json!({"type": "assistant", "message": {"stop_reason": "tool_use",
			"content": [{"type": "tool_use", "name": tool}]}})
	};
	let told = json!({"type": "user", "message": {"content": "And the log?"}});
	let beside = json!({"type": "assistant", "isSidechain": true,
		"message": {"stop_reason": "end_turn",
			"content": [{"type": "text", "text": "passed"}]}});
	let before_tool = json!({"type": "assistant",
		"message": {"stop_reason": "tool_use",
			"content": [{"type": "text", "text": "They passed:\npassed"}]}});
	for (what, lines) in [
		("no such line", vec![text("Shall I go on?")]),
		("a permission", vec![told.clone(), wants("Bash")]),
		(
			"words, then a permission",
			vec![told.clone(), text("I look."), wants("Bash")],
		),
		("told more, and nothing said", vec![told.clone()]),
		("words before a tool", vec![told.clone(), before_tool]),
		("an agent of its own", vec![told, wants("Agent"), beside]),
		(
			"choices",
			vec![text("How does it end?\n- passed\n- failed")],
		),
	] {
		let site = Site::new();
		site.set(STEPS);
		go(&site).expect("it goes");
		site.says("a0", "It is built.\npassed");
		site.adds("a0", &lines);
		site.does("a0", "blocked");
		let told = news(&site);
		assert!(told.contains("waits for the person"), "{what}: {told}");
		assert_eq!(news(&site), "", "{what}");
		let page = site.tool("one", "state", &json!({})).expect("a page");
		assert!(page.contains("▶ build"), "{what}: {page}");
	}
}

/// Two steps by agents, where the first mends what the second finds.
const LOOKED: &str = "on = true
[workflows.code]
steps = [\"build\", \"look\"]
[steps.build]
run = \"worker-120k\"
[steps.look]
run = \"my-reviewer\"
if_failed = \"build\"
";

/// How many messages the session has in so many looks.
fn messages(site: &Site, looks: usize) -> Vec<String> {
	(0..looks)
		.flat_map(|_| {
			let told = ask(site, "tick", &json!({})).expect("it looks");
			told["news"].as_array().expect("there is a list").clone()
		})
		.map(|it| it.as_str().unwrap_or_default().to_owned())
		.collect()
}

/// Of a whole run of steps the session has one message, at its end: none on a
/// worker whose finding was mended, and none on one that a limit cut off. Where
/// the steps stop it is one too, and going on brings none of them back.
#[test]
fn a_run_of_steps_gives_one_message() {
	for is_mended in [true, false] {
		let site = Site::new();
		site.set(LOOKED);
		go(&site).expect("it goes");
		let limits = json!([{"kind": "seven_day", "percentUsed": 95,
			"resetsAt": "2099-01-01T00:00:00Z"}]);
		ask(&site, "tick", &json!({"limits": limits})).expect("it is heard");
		ends(&site, "a0", "You have hit your limit.");
		let mut all = messages(&site, 3);
		site.set(&LOOKED.replace("on = true", "on = true\nuntil_percent = 99"));
		all.extend(messages(&site, 3));
		ends(&site, "a1", "passed");
		all.extend(messages(&site, 3));
		ends(&site, "a2", "I found a hole in it.\nfailed");
		all.extend(messages(&site, 3));
		assert!(site.file("args.a3").contains("I found a hole in it."));
		ends(&site, "a3", "Mended.\npassed");
		all.extend(messages(&site, 3));
		assert_eq!(all, Vec::<String>::new());
		let last = if is_mended { "passed" } else { "failed" };
		ends(&site, "a4", last);
		let all = messages(&site, 3);
		assert_eq!(all.len(), 1, "{all:?}");
		if is_mended {
			assert!(all[0].contains("ready to merge"), "{all:?}");
			continue;
		}
		assert!(all[0].contains("look failed twice"), "{all:?}");
		assert!(all[0].contains("I found a hole in it."), "{all:?}");
		let input = json!({"action": "go_on", "piece": "W-01"});
		piece(&site, &input).expect("it goes on");
		assert_eq!(messages(&site, 3), Vec::<String>::new());
		ends(&site, "a5", "passed");
		let all = messages(&site, 3);
		assert_eq!(all.len(), 1, "{all:?}");
		assert!(all[0].contains("ready to merge"), "{all:?}");
	}
}

/// Two kinds of work, where the second has a step of its own in place of one of
/// the first, and one that only an `if_failed` names.
const KINDS: &str = "on = true
[workflows.code]
steps = [\"build\", \"look\", \"review\"]
[workflows.chore]
steps = [\"build\", \"quick\", \"review\"]
[steps.build]
run = \"worker-120k\"
[steps.look]
run = \"my-reviewer\"
[steps.review]
run = \"my-reviewer\"
[steps.quick]
command = \"true\"
if_failed = \"fix\"
[steps.fix]
run = \"worker-250k\"
";

/// Has W-01 be of another kind.
fn becomes(site: &Site, kind: &str) -> String {
	let input = json!({"action": "change", "piece": "W-01", "kind": kind});
	piece(site, &input).expect("it is changed")
}

/// Has W-01 go on, with this step if one is named.
fn goes_on(site: &Site, step: Option<&str>) -> Result<String, String> {
	let mut input = json!({"action": "go_on", "piece": "W-01"});
	if let Some(step) = step {
		input["step"] = step.into();
	}
	piece(site, &input)
}

/// What was done of the steps that both kinds have stays. What a step found that
/// the new kind does not have is said, for nothing is done about it.
#[test]
fn a_stopped_piece_goes_by_the_steps_of_its_new_kind() {
	let site = Site::new();
	site.set(KINDS);
	assert!(!becomes(&site, "code").contains("steps"), "it has none");
	go(&site).expect("it goes");
	ends(&site, "a0", "passed");
	until(&site, "▶ look");
	ends(&site, "a1", "A hole.\nfailed");
	until(&site, "stopped: look failed");
	let said = becomes(&site, "chore");
	assert!(said.contains("build, quick, review"), "{said}");
	assert!(said.contains("go_on"), "{said}");
	let said = goes_on(&site, None).expect("it goes on");
	assert!(said.contains("with quick"), "{said}");
	assert!(!said.contains("A hole."), "it was told: {said}");
	until(&site, "✓ build  ✓ quick  ▶ review");
	// One that goes keeps its steps until it is stopped.
	let said = becomes(&site, "code");
	assert!(said.contains("it began with"), "{said}");
	until(&site, "✓ build  ✓ quick  ▶ review");
	ends(&site, "a2", "passed");
	until(&site, "ready to merge");
	// And one whose new kind has none says so at once.
	let said = becomes(&site, "data");
	assert!(said.contains("no steps"), "{said}");
}

/// The same where nobody heard yet what was found.
#[test]
fn what_a_step_found_that_the_new_kind_lacks_is_told() {
	let site = Site::new();
	site.set(KINDS);
	go(&site).expect("it goes");
	ends(&site, "a0", "passed");
	until(&site, "▶ look");
	ends(&site, "a1", "A hole.\nfailed");
	piece(&site, &json!({"action": "stop", "piece": "W-01"}))
		.expect("it is stopped");
	becomes(&site, "chore");
	let said = goes_on(&site, None).expect("it goes on");
	assert!(
		said.contains("look (") && said.contains("A hole."),
		"{said}"
	);
	until(&site, "✓ build  ✓ quick  ▶ review");
	ends(&site, "a2", "passed");
	assert!(!until(&site, "ready to merge").contains("A hole."));
}

/// The view asks by the steps of the new kind too.
#[test]
fn the_view_goes_on_by_the_new_kind() {
	let site = Site::new();
	site.set(KINDS);
	go(&site).expect("it goes");
	ends(&site, "a0", "passed");
	until(&site, "▶ look");
	piece(&site, &json!({"action": "stop", "piece": "W-01"}))
		.expect("it is stopped");
	becomes(&site, "chore");
	let mut shown = Shown::of(&site.ground, (128, 44), None);
	shown.see("stopped");
	shown.click("Retry it");
	shown.click("stopped: taken over");
	shown.press_for("\r", "Have W-01 go on by itself, with quick?");
	shown.press_for("y", "✓ build  ✓ quick  ▶ review");
	shown.quit();
}

/// A step that only mends is begun on what the last step found, though the
/// settings name none for that one on purpose. Then that is judged again. It
/// waits for a limit as any other does.
#[test]
fn a_step_that_only_mends_can_be_gone_on_with() {
	let site = Site::new();
	site.set(KINDS);
	becomes(&site, "chore");
	go(&site).expect("it goes");
	commit(&site.tree, "retry.txt", "once");
	ends(&site, "a0", "passed");
	until(&site, "▶ review");
	ends(&site, "a1", "A hole.\nfailed");
	until(&site, "stopped: review failed");
	let why = goes_on(&site, Some("look")).expect_err("it is another kind's");
	assert!(why.contains("build, quick, review"), "{why}");
	assert!(why.contains("fix"), "{why}");
	let near = json!([{"kind": "seven_day", "percentUsed": 95,
		"resetsAt": "2099-01-01T00:00:00Z"}]);
	ask(&site, "tick", &json!({"limits": near})).expect("it is heard");
	let said = goes_on(&site, Some("fix")).expect("it goes on");
	assert!(said.contains("with fix"), "{said}");
	until(&site, "waits: no worker is started");
	assert_eq!(site.file("args.a2"), "");
	let far = json!([{"kind": "seven_day", "percentUsed": 5,
		"resetsAt": "2099-02-01T00:00:00Z"}]);
	ask(&site, "tick", &json!({"limits": far})).expect("it is heard");
	until(&site, "fix mends what review found");
	let args = site.file("args.a2");
	assert!(args.contains("A hole."), "{args}");
	commit(&site.tree, "retry.txt", "twice");
	ends(&site, "a2", "passed");
	// The check saw other code, and comes first.
	until(&site, "✓ quick  ▶ review");
	ends(&site, "a3", "passed");
	until(&site, "ready to merge");
}

/// Also where nothing failed: what is to be mended is in the task then. One that
/// did not mend it ends there, and is not gone past.
#[test]
fn a_step_that_mends_may_come_where_nothing_failed() {
	for passes in [true, false] {
		let site = Site::new();
		site.set(KINDS);
		becomes(&site, "chore");
		go(&site).expect("it goes");
		ends(&site, "a0", "passed");
		until(&site, "▶ review");
		piece(&site, &json!({"action": "stop", "piece": "W-01"}))
			.expect("it is stopped");
		let input = json!({"action": "go_on", "piece": "W-01", "step": "fix",
			"task": "UNIQUE trifle."});
		piece(&site, &input).expect("it goes on");
		until(&site, "fix mends");
		let args = site.file("args.a2");
		assert!(args.contains("UNIQUE trifle."), "{args}");
		ends(&site, "a2", if passes { "passed" } else { "failed" });
		if passes {
			until(&site, "✓ quick  ▶ review");
		} else {
			until(&site, "stopped: fix did not mend what review found");
			goes_on(&site, None).expect("it goes on");
			until(&site, "✓ quick  ▶ review");
		}
	}
}

/// It failed twice already, and the session has it mended once more all the
/// same.
#[test]
fn what_failed_twice_can_be_mended_once_more() {
	let site = Site::new();
	site.set(LOOKED);
	go(&site).expect("it goes");
	ends(&site, "a0", "passed");
	until(&site, "▶ look");
	site.set(&LOOKED.replace(
		"if_failed = \"build\"\n",
		"if_failed = \"fix\"\n[steps.fix]\nrun = \"worker-120k\"\n",
	));
	ends(&site, "a1", "One.\nfailed");
	until(&site, "fix mends what look found");
	ends(&site, "a2", "passed");
	until(&site, "▶ look");
	ends(&site, "a3", "Two.\nfailed");
	until(&site, "stopped: look failed twice");
	goes_on(&site, Some("fix")).expect("it goes on");
	until(&site, "fix mends what look found");
	let args = site.file("args.a4");
	assert!(args.contains("Two.") && !args.contains("One."), "{args}");
	ends(&site, "a4", "passed");
	until(&site, "▶ look");
	ends(&site, "a5", "passed");
	until(&site, "ready to merge");
}

/// What a check found has no worker whose end would be told. It is in the answer
/// to who goes on past it, once.
#[test]
fn what_a_check_found_is_told_where_it_is_passed_over() {
	let site = Site::new();
	site.set(
		&STEPS
			.replace("test -e done.txt", "echo UNIQUE-fault; test -e done.txt"),
	);
	go(&site).expect("it goes");
	ends(&site, "a0", "passed");
	assert_eq!(until(&site, "build mends what quick found"), "");
	let stop = json!({"action": "stop", "piece": "W-01"});
	piece(&site, &stop).expect("it is stopped");
	let said = goes_on(&site, Some("look")).expect("it goes on");
	assert!(said.contains("\nUNIQUE-fault\n"), "{said}");
	piece(&site, &stop).expect("it is stopped");
	let said = goes_on(&site, Some("look")).expect("it goes on");
	assert!(!said.contains("UNIQUE-fault"), "{said}");
}

/// What was found where the piece stopped goes to the step that mends, also where
/// its new kind lacks the step that found it, and where the mend has to be tried
/// again. That the next step was never done before is not said to be "again".
#[test]
fn a_step_that_mends_gets_what_a_step_of_the_old_kind_found() {
	let site = Site::new();
	site.set(KINDS);
	go(&site).expect("it goes");
	ends(&site, "a0", "passed");
	until(&site, "▶ look");
	ends(&site, "a1", "A hole.\nfailed");
	until(&site, "stopped: look failed");
	becomes(&site, "chore");
	let said = goes_on(&site, Some("fix")).expect("it goes on");
	assert!(said.contains("with fix, and then quick is done"), "{said}");
	assert!(!said.contains("done again"), "{said}");
	until(&site, "fix mends what was found before quick");
	assert!(site.file("args.a2").contains("A hole."));
	ends(&site, "a2", "I could not.\nfailed");
	until(
		&site,
		"stopped: fix did not mend what was found before quick",
	);
	goes_on(&site, Some("fix")).expect("it goes on");
	until(&site, "fix mends");
	let args = site.file("args.a3");
	assert_eq!(args.matches("A hole.").count(), 1, "{args}");
	ends(&site, "a3", "passed");
	until(&site, "✓ build  ✓ quick  ▶ review");
}

/// Both kinds have the step that found it, and the new one has another before
/// that, which was never done. What was found is mended all the same, and both
/// are done then.
#[test]
fn a_step_that_mends_does_so_for_the_step_that_found_it() {
	let site = Site::new();
	site.set(KINDS);
	go(&site).expect("it goes");
	for (id, words) in [
		("a0", "passed"),
		("a1", "passed"),
		("a2", "A hole.\nfailed"),
	] {
		news(&site);
		ends(&site, id, words);
	}
	until(&site, "stopped: review failed");
	becomes(&site, "chore");
	let said = goes_on(&site, Some("fix")).expect("it goes on");
	assert!(said.contains("then review is done again"), "{said}");
	until(&site, "fix mends what review found");
	assert!(site.file("args.a3").contains("A hole."));
	ends(&site, "a3", "passed");
	until(&site, "✓ build  ✓ quick  ▶ review");
	ends(&site, "a4", "passed");
	until(&site, "ready to merge");
}

/// What a review left open is told whole, whatever words its worker's report
/// shares with it.
#[test]
fn a_short_report_cuts_nothing_of_what_a_review_left() {
	let mends = "run = \"my-reviewer\"\nif_failed = \"build\"\n[steps.last]";
	let settings = JUDGED.replace("run = \"my-reviewer\"\n[steps.last]", mends);
	for (report, told_more) in
		[("passed", false), ("", false), ("passed", true)]
	{
		let site = Site::new();
		site.set(&settings);
		go(&site).expect("it goes");
		ends(&site, "a0", "passed");
		until(&site, "▶ review");
		let concluded = "not yet: what passed before may lose data";
		has_review(&site, &review_of(&site, "complete", 3, concluded));
		ends(&site, "a1", report);
		until(&site, "build mends what review found");
		piece(&site, &json!({"action": "stop", "piece": "W-01"}))
			.expect("it is stopped");
		if told_more {
			let more = json!({"action": "tell", "worker": 2, "task": "More."});
			site.tool("one", "worker", &more).expect("it is told");
			ends(&site, "a1", "Something else.");
		}
		let told = news(&site);
		let whole = format!(
			"Its step review: 3 findings to judge. The review r1 left 3 \
			 findings open. Its reviewer concluded: {concluded}"
		);
		assert_eq!(told.contains(&whole), !told_more, "{report:?}: {told}");
	}
}

/// A review that was made is no failure, whatever its agent's last word is: with
/// nothing open and a yes it passed. Of one that saw only a part it is not known
/// how the rest is.
#[test]
fn a_review_that_was_made_has_not_failed_by_its_agents_word() {
	for is_part in [false, true] {
		let site = Site::new();
		site.set(JUDGED);
		go(&site).expect("it goes");
		commit(&site.tree, "retry.txt", "once");
		ends(&site, "a0", "passed");
		until(&site, "▶ review");
		let mut review = review_of(&site, "complete", 0, "ready");
		if is_part {
			review["paths"] = json!(["retry.txt"]);
		}
		has_review(&site, &review);
		ends(&site, "a1", "I found three, all settled.\nfailed");
		if is_part {
			let told = until(&site, "stopped: how review ended is not known");
			assert!(!told.contains("✗ review"), "{told}");
		} else {
			until(&site, "✓ build  ✓ review  ▶ last");
		}
	}
}

/// Nothing was found by a step that was only stopped, whoever did that, and
/// nothing is said of it to the one that mends, whether its kind has that step or
/// not, nor to whoever has the piece go on past it.
#[test]
fn a_step_that_mends_is_told_of_no_step_that_was_only_stopped() {
	for (stops, has_it) in [
		("the piece", false),
		("the session", false),
		("the person", false),
		("the session", true),
	] {
		let site = Site::new();
		site.set(KINDS);
		if has_it {
			becomes(&site, "chore");
		}
		go(&site).expect("it goes");
		ends(&site, "a0", "passed");
		until(&site, if has_it { "▶ review" } else { "▶ look" });
		if stops == "the piece" {
			piece(&site, &json!({"action": "stop", "piece": "W-01"}))
				.expect("it is stopped");
		} else {
			let stop = json!({"action": "stop", "worker": 2});
			site.tool("one", "worker", &stop).expect("it is stopped");
			if stops == "the person" {
				// As the view has it stopped.
				site.sql(
					"UPDATE workers SET said = 'the person stopped it'
					 WHERE id = 2",
				);
			}
			becomes(&site, "chore");
			until(&site, "was stopped");
		}
		becomes(&site, "chore");
		goes_on(&site, Some("fix")).expect("it goes on");
		until(&site, "fix mends");
		let args = site.file("args.a2");
		let case = format!("{stops} {has_it}: {args}");
		assert!(args.contains("the step fix of") || args.contains("is to be"));
		assert!(!args.contains("Found by the step"), "{case}");
		assert!(!args.contains("was stopped"), "{case}");
		assert!(!args.contains("found something"), "{case}");
	}
}

/// What foreman itself puts into the task takes nothing from what the session may
/// say. Its own words are still counted, beside those of the first task.
#[test]
fn what_was_found_takes_no_room_from_the_sessions_words() {
	let site = Site::new();
	site.set(KINDS);
	let task = "x".repeat(7000);
	piece(
		&site,
		&json!({"action": "go_on", "piece": "W-01", "task": task,
			"prompt": "You do one piece."}),
	)
	.expect("it goes");
	ends(&site, "a0", "passed");
	until(&site, "▶ look");
	ends(&site, "a1", &format!("{}\nfailed", "A hole. ".repeat(725)));
	until(&site, "stopped: look failed");
	becomes(&site, "chore");
	goes_on(&site, Some("fix")).expect("it goes on");
	until(&site, "fix mends");
	ends(&site, "a2", "Which file?\nfailed");
	until(&site, "stopped: fix did not mend");
	let more = |text: &str| {
		piece(
			&site,
			&json!({"action": "go_on", "piece": "W-01", "step": "fix",
				"task": text}),
		)
	};
	let why = more(&"y".repeat(5001)).expect_err("these are its own words");
	assert!(why.contains("may have 5000 bytes"), "{why}");
	more("It is retry.rs.").expect("there is room for that");
	until(&site, "fix mends");
	let args = site.file("args.a3");
	assert!(args.contains("It is retry.rs."), "{args}");
	assert!(args.contains("A hole."), "{args}");
}

/// [`KINDS`] with a check that prints much and fails.
fn much_is_found() -> String {
	let long = "é".repeat(4000);
	KINDS.replace("\"true\"", &format!("\"echo {long}; echo THE-END; false\""))
}

/// Has W-01 begin with a task that leaves little room for what steps find.
fn begins_with_a_long_task(site: &Site) -> String {
	let task = format!("Build it. {} ALL-OF-IT", "x".repeat(11_880));
	let input = json!({"action": "go_on", "piece": "W-01", "task": task,
		"prompt": "You do one piece."});
	piece(site, &input).expect("it goes");
	task
}

/// What a step of the old kind found stays in the task for good. Where that has
/// no room for what the next one finds, the step that mends begins all the same,
/// and is told where the earlier findings stand.
#[test]
fn a_step_that_mends_begins_however_long_the_findings_are() {
	let site = Site::new();
	site.set(&much_is_found());
	let task = begins_with_a_long_task(&site);
	ends(&site, "a0", "passed");
	until(&site, "▶ look");
	let hole = format!("{}\nfailed", "A hole. ".repeat(900));
	ends(&site, "a1", &hole);
	until(&site, "stopped: look failed");
	becomes(&site, "chore");
	goes_on(&site, Some("fix")).expect("it goes on");
	until(&site, "fix mends what was found before quick");
	let args = site.file("args.a2");
	assert!(args.contains("A hole."), "there is room for it: {args}");
	ends(&site, "a2", "passed");
	until(&site, "fix mends what quick found");
	let args = site.file("args.a3");
	assert!(args.contains(&task), "its own words are whole: {args}");
	assert!(args.contains("THE-END"), "{args}");
	assert!(!args.contains("Found by the step look"), "{args}");
	let named = "- look: foreman's tool state, piece W-01";
	assert!(args.contains(named), "{args}");
	// There it stands.
	let page = site.tool("one", "state", &json!({"piece": "W-01"}));
	let page = page.expect("a page");
	assert!(page.contains("A hole."), "{page}");
}

/// Has W-01, whose build is at work, have a task with what these steps found
/// that it has no more, each with the log of its job if it was a command: as a
/// foreman leaves it that put no end to that.
fn has_lost(site: &Site, own: &str, lost: &[(&str, &str, Option<&str>)]) {
	let project = site.ground.project();
	let raw = rusqlite::Connection::open(site.ground.record());
	let raw = raw.expect("it opens");
	let (mut task, mut added) = (own.to_owned(), 0);
	for (step, found, log) in lost {
		if let Some(log) = log {
			raw.execute(
				"INSERT INTO jobs (project, piece, kind, command, folder, host,
					expects, is_alone, most_seconds, asked_at, ended_at, exit,
					log)
				 VALUES (?1, 1, 'step', 'x', '/', '', 1, 0, 1, 1, 1, 1, ?2)",
				[&project, *log],
			)
			.expect("it is there");
		}
		raw.execute(
			"INSERT INTO flow_runs (project, piece, step, began_at, ended_at,
				result, found, counts, job)
			 VALUES (?1, 1, ?2, 1, 1, 'failed', ?3, 0, ?4)",
			rusqlite::params![
				project,
				step,
				found,
				log.map(|_| raw.last_insert_rowid())
			],
		)
		.expect("it is there");
		let one = format!(
			"\n\nFound by the step {step}, which it has no more, and for fix \
			 to mend:\n{found}"
		);
		added += one.len();
		task += &one;
	}
	raw.execute(
		"UPDATE flows SET task = ?1, found_bytes = ?2",
		rusqlite::params![task, i64::try_from(added).expect("it fits")],
	)
	.expect("it is set");
}

/// What the step that mends is given where W-01 has such a task and its check
/// fails.
fn given_with(own: &str, lost: &[(&str, &str, Option<&str>)]) -> String {
	let site = Site::new();
	site.set(&much_is_found());
	becomes(&site, "chore");
	go(&site).expect("it goes");
	has_lost(&site, own, lost);
	ends(&site, "a0", "passed");
	until(&site, "fix mends what quick found");
	let args = site.file("args.a1");
	assert!(args.contains(own), "its own words are whole: {args}");
	assert!(args.contains("THE-END"), "{args}");
	args
}

/// Of several it is the oldest that goes, and no more of them than has to, also
/// in a record that is too long already.
#[test]
fn the_oldest_findings_make_room_first() {
	let (hole, crack) = ("A hole. ".repeat(730), "A crack.".repeat(730));
	let lost = [("look", hole.trim(), None), ("last", &*crack, None)];
	let args = given_with(&"x".repeat(7000), &lost);
	assert!(!args.contains("A hole."), "{args}");
	assert!(args.contains("A crack."), "{args}");
	assert!(args.contains("- look: foreman's tool state"), "{args}");
	assert!(!args.contains("- last:"), "{args}");

	let args = given_with(&"x".repeat(11_900), &lost);
	assert!(!args.contains("A hole."), "{args}");
	assert!(!args.contains("A crack."), "{args}");
	assert!(args.contains("- last: "), "{args}");
	assert!(args.contains("- look: "), "{args}");
}

/// What a command printed stands in its log, while that is there. After that the
/// command has to be run again, and no page is named that does not have it. Each
/// step is named once, the newest five of them, and for the rest it is said where
/// to look.
#[test]
fn what_is_left_out_is_named_with_its_place() {
	let logs = tempfile::tempdir().expect("a folder is made");
	let log = logs.path().join("it.log");
	fs::write(&log, "all of it").expect("it is written");
	let log = log.to_str().expect("it is text");
	let gone = format!("{log}.gone");
	let long = "A hole. ".repeat(700);
	let long = long.trim();
	let lost = [
		("one", long, None),
		("two", long, None),
		("three", long, None),
		("four", long, None),
		("five", long, Some(&*gone)),
		("five", long, None),
		("six", long, Some(&*gone)),
		("seven", long, Some(log)),
	];
	let args = given_with(&"x".repeat(11_900), &lost);
	assert!(!args.contains("A hole."), "{args}");
	assert!(
		args.contains(&format!("- seven: its log {log}\n")),
		"{args}"
	);
	// Its job has the command x.
	let again = "- six: what its command printed is no longer kept. To see it, \
		run that again: x\n";
	assert_eq!(args.matches(again).count(), 1, "{args}");
	for step in ["five", "four", "three"] {
		let named = format!("- {step}: foreman's tool state, piece W-01\n");
		assert_eq!(args.matches(&named).count(), 1, "{step}: {args}");
	}
	assert!(
		!args.contains("- two:") && !args.contains("- one:"),
		"{args}"
	);
	let rest = "- what was found before that: foreman's tool state, \
		piece W-01, has what is kept of it";
	assert!(args.contains(rest), "{args}");
}

/// A command is named whole or not at all, so that it can be run as it stands and
/// takes no room that the step needs. Of a job that is not in the record any more
/// it is not known.
#[test]
fn a_command_to_run_again_is_named_where_it_is_known_and_short() {
	let long = "A hole. ".repeat(700);
	let lost = [("six", long.trim(), Some("/no/such.log"))];
	let bare = "To see it, its command has to be run again";
	let most = "y".repeat(300);
	let named = format!("To see it, run that again: {most}");
	for (sql, says) in [
		(format!("UPDATE jobs SET command = '{most}'"), &*named),
		(format!("UPDATE jobs SET command = '{most}y'"), bare),
		(
			"UPDATE jobs SET command = 'a' || char(10) || 'b'".into(),
			bare,
		),
		(
			"UPDATE flow_runs SET job = 999 WHERE step = 'six'".into(),
			bare,
		),
	] {
		let site = Site::new();
		site.set(&much_is_found());
		becomes(&site, "chore");
		go(&site).expect("it goes");
		has_lost(&site, &"x".repeat(11_900), &lost);
		site.sql(&sql);
		ends(&site, "a0", "passed");
		until(&site, "fix mends what quick found");
		let args = site.file("args.a1");
		let says = format!(
			"- six: what its command printed is no longer kept. {says}\n"
		);
		assert!(args.contains(&says), "{sql}: {args}");
		assert!(!args.contains("tool state"), "{sql}: {args}");
	}
}

/// A report that is too long is handed on with its end alone, which says so, now
/// and where it stands in the task later. One that is whole says nothing.
#[test]
fn a_report_that_was_cut_says_where_all_of_it_is() {
	let says = "That is only its end. What is kept of it: foreman's tool \
		state, piece W-01.";
	for (count, is_cut) in [(900, true), (10, false)] {
		let site = looked_at();
		let report = format!("{}\nfailed", "A hole. ".repeat(count));
		ends(&site, "a1", &report);
		until(&site, "build mends what look found");
		let args = site.file("args.a2");
		assert_eq!(args.contains(says), is_cut, "{args}");
	}
	let cut = format!("…{}", "é".repeat(3000));
	let site = Site::new();
	site.set(KINDS);
	becomes(&site, "chore");
	go(&site).expect("it goes");
	has_lost(&site, "Build it.", &[("look", &cut, None)]);
	ends(&site, "a0", "passed");
	until(&site, "▶ review");
	let args = site.file("args.a1");
	assert!(args.contains(&format!("{cut}\n\n{says}")), "{args}");
}

/// What the check finds that fails, as it stands in its log and nowhere else.
const FAULT: &str = "\nUNIQUE-fault\n";

/// The steps of [`STEPS`] with a check that says so. It fails until there is a
/// `done.txt`, and where nobody mends it the piece stops there.
fn faulty(is_mended: bool) -> String {
	let steps = STEPS
		.replace("test -e done.txt", "echo UNIQUE-fault; test -e done.txt");
	if is_mended {
		steps
	} else {
		steps.replacen("if_failed = \"build\"\n", "", 1)
	}
}

/// Waits until no job is under way, which no look is needed for.
fn jobs_end(site: &Site) {
	let begun = Instant::now();
	let count = || {
		rusqlite::Connection::open(site.ground.record())
			.expect("it opens")
			.query_row(
				"SELECT COUNT(*) FROM jobs WHERE ended_at IS NULL",
				[],
				|row| row.get::<_, i64>(0),
			)
			.expect("it counts")
	};
	while count() > 0 {
		assert!(begun.elapsed() < Duration::from_secs(40), "never over");
		thread::sleep(Duration::from_millis(50));
	}
}

/// W-01 with such steps, whose check runs by now.
fn checked(settings: &str) -> Site {
	let site = Site::new();
	site.set(settings);
	go(&site).expect("it goes");
	ends(&site, "a0", "passed");
	assert_eq!(news(&site), "");
	site
}

/// What foreman's view does at a look: it reads how the step went, and the
/// session hears nothing by that.
fn views(site: &Site) {
	let mut store = site.ground.store();
	let (home, root) = (site.home(), site.ground.root.display().to_string());
	let at = (&*home, &*root);
	let now = foreman::text::Moment::now();
	foreman::worker::look(&mut store, at, now).expect("it looks");
	foreman::flow::tend(&mut store, at, now).expect("it tends");
}

/// Has the session do that with W-01.
fn does(site: &Site, action: &str) -> String {
	let input = json!({"action": action, "piece": "W-01", "why": "enough",
		"commit": "HEAD"});
	piece(site, &input).expect("it is done")
}

/// A check has no worker whose end would be told. So where the steps end before
/// the session heard that it failed, it hears that by itself, once: whether the
/// view had read it or nobody, and whether it was being mended.
#[test]
fn a_check_that_failed_is_told_where_the_steps_end_before_that() {
	for (is_mended, is_read, action) in [
		(true, true, "landed"),
		(true, true, "drop"),
		(true, true, "stop"),
		(true, false, "stop"),
		(false, true, "landed"),
		(false, true, "drop"),
		(false, false, "landed"),
		(false, false, "drop"),
	] {
		let site = checked(&faulty(is_mended));
		jobs_end(&site);
		if is_read {
			views(&site);
		}
		let case = format!("{is_mended} {is_read} {action}");
		assert_eq!(!site.file("args.a1").is_empty(), is_mended && is_read);
		does(&site, action);
		if is_mended && is_read && action != "stop" {
			ends(&site, "a1", "passed");
		}
		let all = messages(&site, 4).join("\n");
		assert_eq!(all.matches(FAULT).count(), 1, "{case}: {all}");
		assert!(all.contains("The step quick of W-01"), "{case}: {all}");
		assert!(all.contains("exit 1"), "{case}: {all}");
	}
}

/// What still runs as the piece lands ends by itself, and no step says how. The
/// session hears that it failed, though it has no other work by then; that it
/// passed, or was stopped by itself, is no news.
#[test]
fn a_check_that_ends_after_the_landing_is_told_where_it_failed() {
	for how in ["fails", "passes", "stopped by the person", "taken back"] {
		let site = checked(&faulty(false).replace(
			"echo UNIQUE-fault;",
			"until test -e ../end; do sleep 0.1; done; echo UNIQUE-fault;",
		));
		does(&site, "landed");
		let before = messages(&site, 3).join("\n");
		assert!(!before.contains("quick of"), "{how}: {before}");
		match how {
			"stopped by the person" => {
				site.sql("UPDATE jobs SET stop_asked_at = 1");
			}
			"taken back" => {
				let mut store = site.ground.store();
				let write = store.write().expect("it is its turn");
				let now = foreman::text::Moment::now();
				foreman::stop::ask(&write, 1, Some("one"), now)
					.expect("it is its own");
				write.commit().expect("it is kept");
			}
			_ => {
				if how == "passes" {
					fs::write(site.tree.join("done.txt"), "").expect("it is");
				}
				let end = site.tree.parent().expect("it has one").join("end");
				fs::write(end, "").expect("it is written");
			}
		}
		jobs_end(&site);
		let all = messages(&site, 4);
		let text = all.join("\n");
		let is_told = how == "fails";
		let count = usize::from(is_told || how == "stopped by the person");
		assert_eq!(all.len(), count, "{how}: {text}");
		assert_eq!(text.contains(FAULT), is_told, "{how}: {text}");
		let by_person = text.contains("The person stopped a job");
		assert_eq!(by_person, count == 1 && !is_told, "{how}: {text}");
	}
}

/// A check that is done again after a stop. That it failed before is heard only
/// where the piece goes on past it, in the answer: else the later try says how it
/// stands, and of that one the steps tell, once, should it fail too.
#[test]
fn a_check_that_is_done_again_speaks_for_the_time_before() {
	for (from, is_mended, is_done) in [
		("quick", true, true),
		("quick", false, false),
		("look", true, true),
	] {
		let site = checked(&faulty(is_mended));
		jobs_end(&site);
		does(&site, "stop");
		if is_done {
			commit(&site.tree, "done.txt", "done");
		}
		let said = goes_on(&site, Some(from)).expect("it goes on");
		let answered = said.matches(FAULT).count();
		assert_eq!(answered, usize::from(from == "look"), "{from}: {said}");
		jobs_end(&site);
		let all = messages(&site, 4).join("\n");
		let told = all.matches(FAULT).count();
		assert_eq!(told, usize::from(!is_done), "{from}: {all}");
		assert!(!all.contains("The step quick"), "{from}: {all}");
		let page = site.tool("one", "state", &json!({})).expect("a page");
		assert_eq!(page.contains("▶ look"), is_done, "{from}: {page}");
	}
}

/// The person passes over a failed check in the view, where no answer reaches the
/// session.
#[test]
fn a_check_that_the_person_passes_over_is_told() {
	let site = checked(&faulty(false));
	jobs_end(&site);
	views(&site);
	let mut store = site.ground.store();
	let (home, root) = (site.home(), site.ground.root.display().to_string());
	let (at, id) = ((&*home, &*root), foreman::piece::PieceId(1));
	let seen = foreman::flow::look(store.read(), at, id).expect("it looks");
	let now = foreman::text::Moment::now();
	let write = store.write().expect("it is its turn");
	let (from, seen) = ((Some("look"), None), (&seen, true));
	foreman::flow::go_on(&write, at, id, from, seen, now).expect("it goes on");
	write.commit().expect("it is kept");
	drop(store);
	let all = messages(&site, 4).join("\n");
	assert_eq!(all.matches(FAULT).count(), 1, "{all}");
}

/// What was mended and passed since is nobody's to hear, whatever becomes of the
/// piece after that.
#[test]
fn a_check_that_passed_since_is_not_told_of() {
	for then in ["done", "landed", "stop", "anew"] {
		let site = checked(&faulty(true));
		assert_eq!(until(&site, "build mends what quick found"), "");
		assert_eq!(news(&site), "", "it is being mended");
		commit(&site.tree, "done.txt", "done");
		ends(&site, "a1", "passed");
		assert_eq!(until(&site, "▶ look"), "");
		match then {
			"done" => ends(&site, "a2", "passed"),
			"anew" => {
				does(&site, "stop");
				goes_on(&site, Some("build")).expect("it goes on");
			}
			_ => {
				does(&site, then);
			}
		}
		let all = messages(&site, 4).join("\n");
		assert!(!all.contains(FAULT), "{then}: {all}");
		assert!(!all.contains("The step quick"), "{then}: {all}");
	}
}

/// What a check says of itself is told only where no later try of it says more.
/// So one that passed since is the end of it, whether the piece ended after that
/// or before it, and though no step read it; one that fails is told in place of
/// the first. One that the session stopped says nothing of the code.
#[test]
fn of_a_check_done_again_only_the_last_try_is_told() {
	for (action, is_over, how) in [
		("landed", true, "passes"),
		("landed", false, "passes"),
		("stop", true, "passes"),
		("drop", true, "passes"),
		("landed", true, "fails"),
		("landed", false, "fails"),
		("landed", false, "taken back"),
	] {
		let case = format!("{action} {is_over} {how}");
		let site = checked(&faulty(true).replace(
			"echo UNIQUE-fault;",
			"echo UNIQUE-fault; cat ../try; \
			 until test -e ../end; do sleep 0.1; done;",
		));
		let beside = site.tree.parent().expect("it has one").to_owned();
		let end = beside.join("end");
		fs::write(beside.join("try"), "try-one\n").expect("it is written");
		fs::write(&end, "").expect("it is written");
		// The first may have looked for its words before they were there.
		assert_eq!(until(&site, "build mends what quick found"), "", "{case}");
		fs::remove_file(&end).expect("it was there");
		fs::write(beside.join("try"), "try-two\n").expect("it is written");
		if how == "passes" {
			commit(&site.tree, "done.txt", "done");
		}
		ends(&site, "a1", "passed");
		assert_eq!(until(&site, "▶ quick"), "", "{case}");
		if is_over {
			fs::write(&end, "").expect("it is written");
			jobs_end(&site);
		}
		does(&site, action);
		if !is_over {
			let before = messages(&site, 3).join("\n");
			assert!(!before.contains(FAULT), "{case}: {before}");
			if how == "taken back" {
				let mut store = site.ground.store();
				let write = store.write().expect("it is its turn");
				let now = foreman::text::Moment::now();
				foreman::stop::ask(&write, 2, Some("one"), now)
					.expect("it is its own");
				write.commit().expect("it is kept");
			} else {
				fs::write(&end, "").expect("it is written");
			}
			jobs_end(&site);
		}
		let all = messages(&site, 4).join("\n");
		let told = usize::from(how != "passes");
		assert_eq!(all.matches(FAULT).count(), told, "{case}: {all}");
		assert_eq!(all.matches("The step quick").count(), told, "{case}");
		let is_second = all.contains("\ntry-two\n");
		assert_eq!(is_second, how == "fails", "{case}: {all}");
	}
}

/// A command that was to mend a check and failed is old news too, once the check
/// itself has passed.
#[test]
fn a_command_that_did_not_mend_is_no_news_once_the_check_passed() {
	let steps = faulty(true).replacen(
		"if_failed = \"build\"",
		"if_failed = \"fix\"",
		1,
	) + "[steps.fix]\ncommand = \"echo NO-fix; false\"\n";
	for is_passed in [true, false] {
		let site = checked(&steps);
		jobs_end(&site);
		// This look reads the check and starts what is to mend it.
		assert_eq!(news(&site), "");
		jobs_end(&site);
		if is_passed {
			// It stops there, and the session has not heard that yet.
			views(&site);
			commit(&site.tree, "done.txt", "done");
			goes_on(&site, Some("quick")).expect("it goes on");
			jobs_end(&site);
		} else {
			does(&site, "landed");
		}
		let all = messages(&site, 4).join("\n");
		assert_eq!(all.contains("\nNO-fix\n"), !is_passed, "{all}");
		assert_eq!(all.contains(FAULT), !is_passed, "{all}");
	}
}

/// Which runs count as a later try of a check that failed, by what the record
/// says of them: also one whose job is not noted yet, and one that an agent did
/// since the settings changed. What mends is a try of its own.
#[test]
fn what_counts_as_a_later_try_of_a_check() {
	for (step, later, is_told) in [
		// It is just beginning.
		("'quick', NULL", "'quick', NULL, NULL, NULL", false),
		// It was stopped as it began, or passed over.
		("'quick', NULL", "'quick', NULL, 9, 'unknown'", true),
		("'quick', NULL", "'quick', NULL, 9, 'left out'", true),
		// An agent did it.
		("'quick', NULL", "'quick', NULL, 9, 'passed'", false),
		// What is to mend it says nothing of the check itself.
		("'quick', NULL", "'fix', 'quick', 9, 'passed'", true),
		// A command that mends, done again for the same step or another.
		("'fix', 'quick'", "'fix', 'quick', 9, 'passed'", false),
		("'fix', 'quick'", "'fix', 'look', 9, 'passed'", true),
	] {
		let site = checked(&faulty(false));
		jobs_end(&site);
		does(&site, "landed");
		site.sql(&format!(
			"UPDATE flow_runs SET (step, mends) = (SELECT {step})
				WHERE job IS NOT NULL;
			 INSERT INTO flow_runs (project, piece, began_at, step, mends,
				ended_at, result)
				SELECT project, number, 1, {later} FROM pieces;"
		));
		let all = messages(&site, 2).join("\n");
		let count = all.matches(FAULT).count();
		assert_eq!(count, usize::from(is_told), "{step} {later}: {all}");
	}
}

/// Where the steps stop at a failed check they say so themselves, and nothing
/// says it again, whatever becomes of the piece.
#[test]
fn a_check_at_which_the_steps_stopped_is_told_once() {
	for then in ["landed", "drop", "go_on"] {
		let site = checked(&faulty(false));
		jobs_end(&site);
		let first = messages(&site, 2);
		assert_eq!(first.len(), 1, "{first:?}");
		assert!(first[0].contains("does not go on by itself"), "{first:?}");
		assert_eq!(first[0].matches(FAULT).count(), 1, "{first:?}");
		commit(&site.tree, "done.txt", "done");
		does(&site, then);
		jobs_end(&site);
		let all = messages(&site, 4).join("\n");
		assert!(!all.contains(FAULT), "{then}: {all}");
	}
}

/// The person stops the job of a step in the view. The piece stops with that, and
/// the one message on it says who it was.
#[test]
fn a_check_that_the_person_stopped_is_told_once() {
	let site = checked(&faulty(true).replace("echo UNIQUE-fault", "sleep 60"));
	site.sql("UPDATE jobs SET stop_asked_at = 1");
	jobs_end(&site);
	// Another look is at it just now, and the steps have not read it yet.
	let now = foreman::text::Moment::now().0;
	site.sql(&format!("UPDATE flows SET busy_at = {now}"));
	assert_eq!(messages(&site, 1), Vec::<String>::new());
	site.sql("UPDATE flows SET busy_at = NULL");
	let all = messages(&site, 4);
	assert_eq!(all.len(), 1, "{all:?}");
	assert!(all[0].contains("does not go on by itself"), "{all:?}");
	assert!(all[0].contains("stopped by the person"), "{all:?}");
}

/// An agent of the chat that handed in may be woken by its own shell and edit
/// files again. No step begins beside it in the same worktree.
#[test]
fn a_step_waits_for_an_agent_that_its_own_shell_woke() {
	const NOTICE: &str =
		"<task-notification>\n<task-id>b1</task-id>\n</task-notification>";
	let site = Site::new();
	site.set(STEPS);
	let woken = |task: &str| json!({"what": "began", "id": "c1", "title": "Write", "task": task});
	let told = json!({"told": [
		woken("You work on W-01."),
		{"what": "ended", "id": "c1", "how": "completed",
			"has_reported": true},
		woken(NOTICE),
		{"what": "seen", "ids": ["c1"]},
	]});
	ask(&site, "agents", &told).expect("it is told");
	go(&site).expect("it goes on");
	news(&site);
	assert_eq!(started(&site), 0);
	let page = site.tool("one", "state", &json!({})).expect("a page");
	assert!(page.contains("the agent \"Write\" of the chat"), "{page}");
}

/// Stops W-01 and has it go on with this task, and gives what is said to that.
fn given(site: &Site, task: &str) -> Result<String, String> {
	let stop = json!({"action": "stop", "piece": "W-01"});
	piece(site, &stop).expect("it is stopped");
	let more = json!({"action": "go_on", "piece": "W-01", "task": task});
	piece(site, &more)
}

/// The task of W-01 as foreman 0.14.5 left it, with all of these in one text.
fn has_joined(site: &Site, tasks: &[String]) {
	site.sql(&format!(
		"UPDATE flows SET task = '{}'",
		tasks.join("\n\nAdded later: ").replace('\'', "''")
	));
}

/// A piece goes on as often as somebody has it: what is over neither takes the
/// room of what comes next, nor is it given to another worker.
#[test]
fn a_piece_goes_on_with_any_number_of_tasks() {
	let site = Site::new();
	site.set(STEPS);
	go(&site).expect("it goes");
	let said = given(&site, "Only the tests are left.").expect("it goes on");
	assert!(
		said.ends_with("Its workers get its first task and this one"),
		"{said}"
	);
	assert!(!site.file("args.a1").contains("more task"));
	for number in 0..13 {
		let task = format!("TASK-{number}. {}", "x".repeat(950));
		given(&site, &task).unwrap_or_else(|why| panic!("{number}: {why}"));
	}
	let said = given(&site, "Read next.md.").expect("it goes on");
	assert!(
		said.contains("The 14 tasks between are not handed on"),
		"{said}"
	);
	let args = site.file("args.a15");
	let at = |words: &str| {
		args.find(words)
			.unwrap_or_else(|| panic!("{words} is missing: {args}"))
	};
	let between =
		at("It was given 14 more tasks between that one and the one \
		below.");
	assert!(at("Build the retry.") < between, "{args}");
	assert!(between < at("Added later: Read next.md."), "{args}");
	assert!(
		args.contains("tool state, piece W-01, only tasks"),
		"{args}"
	);
	assert!(!args.contains("TASK-"), "{args}");
	// Without a task it is the same as before, and nothing is said of any.
	let stop = json!({"action": "stop", "piece": "W-01"});
	piece(&site, &stop).expect("it is stopped");
	let said = goes_on(&site, None).expect("it goes on");
	assert!(!said.contains("task"), "{said}");
	let task = |args: &str| {
		let (_, task) = args.split_once("What it is to do:").expect("so");
		let (task, _) = task.split_once("You do the step").expect("so");
		task.to_owned()
	};
	assert_eq!(task(&site.file("args.a16")), task(&args));
}

/// What a worker is not given can be read whole, however much it is, and the
/// page of the piece says how.
#[test]
fn all_tasks_of_a_piece_can_be_read() {
	let site = Site::new();
	let state = |more: Value| {
		let mut input = json!({"piece": "W-01"});
		for (key, value) in more.as_object().expect("an object") {
			input[key] = value.clone();
		}
		site.tool("one", "state", &input).expect("it is shown")
	};
	assert_eq!(
		state(json!({"only": "tasks"})),
		"W-01 never went through steps by itself, so it was given no task"
	);
	site.set(STEPS);
	go(&site).expect("it goes");
	let page = state(json!({}));
	assert!(page.contains("tasks    1 of 1: Build the retry."), "{page}");
	assert!(!page.contains("only tasks"), "{page}");
	let all: Vec<String> = (1..=30)
		.map(|number| {
			format!("TASK-{number}.\n{} END-{number}", "x".repeat(900))
		})
		.collect();
	has_joined(&site, &all);
	let page = state(json!({}));
	assert!(page.contains("tasks    30 of 30: TASK-30."), "{page}");
	assert!(page.contains("23 of 30: TASK-23."), "{page}");
	assert!(!page.contains("22 of 30"), "{page}");
	let whole = "30 tasks, whole: foreman's tool state, piece W-01, only tasks";
	assert!(page.contains(whole), "{page}");
	let first = state(json!({"only": "tasks"}));
	assert!(first.starts_with("[task 30 of 30]\nTASK-30.\n"), "{first}");
	assert!(first.len() < 21_000, "{}", first.len());
	let (_, from) = first
		.rsplit_once("more: ask again with from: ")
		.expect("so");
	let from: usize = from.parse().expect("it is a number");
	let second = state(json!({"only": "tasks", "from": from}));
	assert!(second.contains("[task 1 of 30, the first]\n"), "{second}");
	assert!(!second.contains("ask again"), "{second}");
	let both = first + &second;
	for task in &all {
		assert_eq!(both.matches(&**task).count(), 1, "{task}");
	}
	let none = state(json!({"only": "tasks", "from": 30}));
	assert!(none.contains("was given 30 tasks"), "{none}");
	// One that is longer than a page is given all the same.
	has_joined(&site, &["A".into(), "b".repeat(30_000)]);
	let long = state(json!({"only": "tasks"}));
	assert!(long.contains(&"b".repeat(30_000)) && long.contains("from: 1"));
	let input = json!({"only": "tasks"});
	let why = site.tool("one", "state", &input).expect_err("of which?");
	assert!(why.contains("piece"), "{why}");
}

/// The longest tasks there can be leave a step room to begin, and what is longer
/// is refused with how long it may be.
#[test]
fn a_step_begins_with_the_longest_tasks() {
	let site = Site::new();
	site.set(&much_is_found());
	let task = begins_with_a_long_task(&site);
	ends(&site, "a0", "passed");
	until(&site, "▶ look");
	let hole = format!("{}\nfailed", "A hole. ".repeat(900));
	ends(&site, "a1", &hole);
	until(&site, "stopped: look failed");
	becomes(&site, "chore");
	let more = |length: usize| {
		let more = json!({"action": "go_on", "piece": "W-01", "step": "fix",
			"task": "y".repeat(length)});
		piece(&site, &more)
	};
	let why = more(4001).expect_err("it is too long");
	assert!(why.contains("may have 4000 bytes"), "{why}");
	more(4000).expect("it goes on");
	until(&site, "fix mends what was found before quick");
	let args = site.file("args.a2");
	assert!(args.contains(&task), "{args}");
	assert!(args.contains(&"y".repeat(4000)), "{args}");
	assert!(args.contains("A hole."), "there is room for one: {args}");
	ends(&site, "a2", "passed");
	until(&site, "fix mends what quick found");
	let args = site.file("args.a3");
	assert!(args.contains(&task), "{args}");
	assert!(args.contains(&"y".repeat(4000)), "{args}");
	assert!(args.contains("THE-END"), "{args}");
	assert!(args.contains("- look: foreman's tool state"), "{args}");
}

/// A record of foreman 0.14.5 has all tasks in one text, and what steps found
/// among them, which may have the very words that stand between two. And what
/// somebody gives may have them too: it stays one task, with every word.
#[test]
fn tasks_are_parted_where_they_were_given() {
	let site = Site::new();
	site.set(&much_is_found());
	becomes(&site, "chore");
	go(&site).expect("it goes");
	let found = "A hole.\n\nAdded later: no task, but found.";
	has_lost(
		&site,
		"Build the retry.\n\nAdded later: MIDDLE",
		&[("look", found, None)],
	);
	site.sql(
		"UPDATE flows SET task = task || char(10, 10) || 'Added later: LAST'",
	);
	ends(&site, "a0", "passed");
	until(&site, "fix mends what quick found");
	let args = site.file("args.a1");
	assert!(args.contains("Build the retry."), "{args}");
	assert!(args.contains("It was given 1 more task between"), "{args}");
	assert!(args.contains(found), "nobody mended that: {args}");
	assert!(args.contains("\n\nAdded later: LAST"), "{args}");
	assert!(!args.contains("MIDDLE"), "{args}");

	let words = "Say this:\n\n\nAdded later: a note.";
	given(&site, words).expect("it goes on");
	let input = json!({"piece": "W-01", "only": "tasks"});
	let all = site.tool("one", "state", &input).expect("it is shown");
	assert!(
		all.starts_with("[task 4 of 4]\nSay this:\nAdded later: a note."),
		"{all}"
	);
	// So it is with the first.
	let site = Site::new();
	site.set(STEPS);
	let first = json!({"action": "go_on", "piece": "W-01", "task": words});
	piece(&site, &first).expect("it goes");
	let args = site.file("args.a0");
	assert!(args.contains("Say this:\nAdded later: a note."), "{args}");
	assert!(!args.contains("more task"), "{args}");
}

/// What a step found that the piece has no more is handed on until it was mended
/// and a later task was given: nobody else says it any more.
#[test]
fn what_was_found_stays_until_it_is_mended_and_over() {
	let hole = |is_mended: bool| {
		let site = Site::new();
		site.set(KINDS);
		go(&site).expect("it goes");
		ends(&site, "a0", "passed");
		until(&site, "▶ look");
		ends(&site, "a1", "A hole.\nfailed");
		until(&site, "stopped: look failed");
		becomes(&site, "chore");
		goes_on(&site, Some("fix")).expect("it goes on");
		until(&site, "fix mends");
		if is_mended {
			ends(&site, "a2", "passed");
			until(&site, "▶ review");
			let args = site.file("args.a3");
			assert!(args.contains("A hole."), "no later task: {args}");
			ends(&site, "a3", "It is slow.\nfailed");
			until(&site, "stopped: review failed");
		} else {
			ends(&site, "a2", "Which file?\nfailed");
			until(&site, "stopped: fix did not mend");
		}
		let input = json!({"action": "go_on", "piece": "W-01", "step": "fix",
			"task": "It is retry.rs."});
		piece(&site, &input).expect("it goes on");
		until(&site, "fix mends");
		let args = site.file(if is_mended { "args.a4" } else { "args.a3" });
		assert!(args.contains("It is retry.rs."), "{args}");
		args.contains("A hole.")
	};
	assert!(hole(false), "nobody mended it yet");
	assert!(!hole(true), "it is over");
}

/// A piece that never went through steps begins with the one that is named, by
/// `go_on` as by `start`: those before it are left out.
#[test]
fn a_new_piece_begins_with_the_step_that_is_named() {
	let site = Site::new();
	site.set(KINDS);
	becomes(&site, "chore");
	let said = piece(
		&site,
		&json!({"action": "go_on", "piece": "W-01", "step": "quick",
			"task": "Build the retry."}),
	)
	.expect("it goes");
	let says = "build, quick, review, beginning with quick. foreman";
	assert!(said.contains(says), "{said}");
	until(&site, "– build  ✓ quick  ▶ review");
	let args = site.file("args.a0");
	assert!(args.contains("--agent\nmy-reviewer"), "{args}");
	assert_eq!(site.file("args.a1"), "", "no worker for the first");

	let tree = site.ground.worktree("two");
	let said = piece(
		&site,
		&json!({"action": "start", "name": "Two", "kind": "chore",
			"worktree": tree, "task": "Build more.", "step": "review"}),
	)
	.expect("it starts");
	assert!(said.contains("beginning with review"), "{said}");
	until(&site, "– build  – quick  ▶ review");

	// A field that was filled without meaning it names none.
	let tree = site.ground.worktree("three");
	let said = piece(
		&site,
		&json!({"action": "start", "name": "Three", "kind": "chore",
			"worktree": tree, "task": "Build on.", "step": " "}),
	)
	.expect("it starts");
	assert!(said.contains("build, quick, review. foreman"), "{said}");
}

/// A step that the kind lacks, or one that only mends, is no step to begin
/// with, and nothing is left behind.
#[test]
fn a_new_piece_is_not_begun_with_a_wrong_step() {
	let site = Site::new();
	site.set(KINDS);
	becomes(&site, "chore");
	let tree = site.ground.worktree("two");
	let wrong = [
		(
			"nonsense",
			"has no step nonsense: its steps are build, quick, review, and to \
			 mend something fix",
		),
		(
			"fix",
			"fix mends what a step found, and nothing was found yet: name one \
			 of build, quick, review",
		),
	];
	for (step, says) in wrong {
		for input in [
			json!({"action": "go_on", "piece": "W-01", "step": step,
				"task": "Build the retry."}),
			json!({"action": "start", "name": "Two", "kind": "chore",
				"worktree": tree, "task": "Build more.", "step": step}),
		] {
			let why = piece(&site, &input).expect_err("it is refused");
			assert!(why.contains(says), "{why}");
		}
	}
	let why = goes_on(&site, None).expect_err("nothing was begun");
	assert!(why.contains("never went through steps"), "{why}");
	let page = site.tool("one", "state", &json!({})).expect("a page");
	assert!(!page.contains("W-02"), "{page}");
	let runs: i64 = site
		.ground
		.store()
		.read()
		.query_row("SELECT count(*) FROM flow_runs", [], |row| row.get(0))
		.expect("it is read");
	assert_eq!(runs, 0);
}
