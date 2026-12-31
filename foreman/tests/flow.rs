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
	let mut asked = Command::new(env!("CARGO_BIN_EXE_foreman"))
		.args(["plugin", what])
		.env("HOME", site.home())
		.env_remove("CLAUDECODE")
		.env_remove("CLAUDE_CODE_SESSION_ID")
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
	shown.press_for("\r", "▶ build  · quick  · look");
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
		thread::sleep(Duration::from_millis(1500));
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
		thread::sleep(Duration::from_millis(1500));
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

/// A worker that was started by a program that ended before it could note it is
/// found again, and no second one is started.
#[test]
fn a_worker_that_nobody_noted_is_found_again() {
	let site = Site::new();
	site.set(&STEPS.replace("\"build\", \"quick\"", "\"quick\", \"build\""));
	commit(&site.tree, "done.txt", "done");
	go(&site).expect("it goes");
	// The step that an agent does begins with a look, which is cut off.
	starts_slowly(&site, "2");
	let given = json!({"session": "one", "folder": site.ground.root});
	let begun = Instant::now();
	while site.file("calls").is_empty() {
		assert!(begun.elapsed() < Duration::from_secs(20), "none began");
		let mut looks = Command::new(env!("CARGO_BIN_EXE_foreman"))
			.args(["plugin", "tick"])
			.env("HOME", site.home())
			.stdin(Stdio::piped())
			.stdout(Stdio::null())
			.stderr(Stdio::null())
			.spawn()
			.expect("it starts");
		let mut input = looks.stdin.take().expect("it is open");
		input
			.write_all(given.to_string().as_bytes())
			.expect("it is written");
		drop(input);
		thread::sleep(Duration::from_millis(1000));
		looks.kill().expect("it is ended");
		looks.wait().expect("it is over");
	}
	while site.file("args.a0").is_empty() {
		assert!(begun.elapsed() < Duration::from_secs(20), "none is there");
		thread::sleep(Duration::from_millis(100));
	}
	site.sql("UPDATE flows SET busy_at = 1");
	until(&site, "▶ build");
	news(&site);
	assert_eq!(started(&site), 1);
	ends(&site, "a0", "passed");
	until(&site, "▶ look");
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
