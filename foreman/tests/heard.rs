//! Who has heard the result of a job that a worker ran, and what the session
//! that coordinates is told of one that nobody waited for.

// A script stands in for Claude Code.
#![cfg(unix)]

mod common;
#[path = "common/standin.rs"]
mod standin;

use std::{
	fs,
	process::Command,
	thread,
	time::{Duration, Instant},
};

use serde_json::json;
use standin::Site;

/// Has an agent let go of a job after a second.
const LET_GO: &str = "on = true\n[agents]\nwatch_seconds = 1";

/// One step by an agent and one more, with the same.
const STEPS: &str = "on = true
[agents]
watch_seconds = 1
[workflows.code]
steps = [\"build\", \"look\"]
[steps.build]
run = \"worker-120k\"
[steps.look]
run = \"my-reviewer\"
";

/// Runs foreman in the piece's worktree as a command of this session, or of an
/// agent that does not say of which, and gives the exit code with what it said.
fn foreman(
	site: &Site,
	session: Option<&str>,
	words: &[&str],
) -> (i32, String) {
	let mut command = Command::new(env!("CARGO_BIN_EXE_foreman"));
	command
		.args(words)
		.current_dir(&site.tree)
		.env("HOME", site.home())
		.env_remove("FOREMAN_JOB")
		.env_remove("CLAUDE_CODE_SESSION_ID")
		.env("CLAUDECODE", "1");
	if let Some(session) = session {
		command.env("CLAUDE_CODE_SESSION_ID", session);
	}
	let ran = command.output().expect("it runs");
	let text = String::from_utf8_lossy(&ran.stdout).into_owned();
	let text = text + &String::from_utf8_lossy(&ran.stderr);
	(ran.status.code().unwrap_or(-1), text)
}

/// Has a session run a job for W-01 that takes longer than it may watch, and
/// waits until that is over.
fn leaves_a_job(site: &Site, session: Option<&str>) {
	let words = [
		"run", "--as", "quick", "--piece", "W-01", "--", "sleep", "3",
	];
	let (code, said) = foreman(site, session, &words);
	assert_eq!(code, 75, "{said}");
	let begun = Instant::now();
	let count = |site: &Site| {
		let record = rusqlite::Connection::open(site.ground.record());
		record
			.expect("it opens")
			.query_row(
				"SELECT COUNT(*) FROM jobs WHERE ended_at IS NULL",
				[],
				|row| row.get::<_, i64>(0),
			)
			.expect("it counts")
	};
	while count(site) > 0 {
		assert!(begun.elapsed() < Duration::from_secs(20), "never over");
		thread::sleep(Duration::from_millis(50));
	}
}

/// Has the jobs be over for so long that whoever wanted a result has asked.
fn long_after(site: &Site) {
	site.sql("UPDATE jobs SET ended_at = ended_at - 600000");
}

/// What the session is told of jobs at its next look, and has then.
fn over(site: &Site) -> String {
	let told = site.ask("one", "tick", &json!({})).expect("it looks");
	let mut all = String::new();
	for one in told["over"].as_array().into_iter().flatten() {
		all += one["text"].as_str().expect("it is text");
		site.ask("one", "told", &json!({"ids": one["ids"]}))
			.expect("it is noted");
	}
	all
}

/// Has W-01 go through its steps.
fn go(site: &Site) {
	let input = json!({"action": "go_on", "piece": "W-01",
		"task": "Build the retry.", "prompt": "You do one piece."});
	site.tool("one", "piece", &input).expect("it goes");
}

/// Has a worker end with these words.
fn ends(site: &Site, id: &str, text: &str) {
	site.says(id, text);
	site.does(id, "done");
}

/// The worker went on with the result, so there is nothing for the session to
/// see to, now or once the worker is over.
#[test]
fn a_result_that_a_worker_waited_for_is_heard() {
	let site = Site::new();
	site.set(LET_GO);
	site.start().expect("it is started");
	leaves_a_job(&site, Some("a0-0000"));
	assert_eq!(foreman(&site, Some("a0-0000"), &["wait", "1"]).0, 0);
	ends(&site, "a0", "Done.");
	assert_eq!(over(&site), "");
	long_after(&site);
	assert_eq!(over(&site), "");
}

/// Either is enough: that it is on the piece, whoever ordered the job, or that
/// it ordered the job itself in the same work, though it is on another piece.
#[test]
fn a_worker_hears_for_its_piece_and_for_what_it_ordered() {
	for (orders, hears) in [("one", "a0-0000"), ("a1-0000", "a1-0000")] {
		let site = Site::new();
		site.set(LET_GO);
		site.start().expect("it is started");
		starts_another(&site);
		leaves_a_job(&site, Some(orders));
		assert_eq!(foreman(&site, Some(hears), &["wait", "1"]).0, 0);
		ends(&site, "a0", "Done.");
		ends(&site, "a1", "Done.");
		long_after(&site);
		assert_eq!(over(&site), "", "{orders}, {hears}");
	}
}

/// Has a second worker at work, on a piece W-02 of the same session.
fn starts_another(site: &Site) {
	let other = site.ground.worktree("other");
	let input = json!({"action": "start", "name": "Else", "worktree": other});
	site.tool("one", "piece", &input).expect("it is started");
	let input = json!({"action": "start", "piece": "W-02", "name": "Else",
		"task": "Something else.", "prompt": "You do one piece."});
	site.tool("one", "worker", &input).expect("it is started");
}

/// One that is at work may still ask for the result, however long that takes.
/// Once it is over it does not, and the session hears whose job it was and
/// where to read on.
#[test]
fn a_job_is_left_only_once_its_worker_is_over() {
	let site = Site::new();
	site.set(LET_GO);
	site.start().expect("it is started");
	leaves_a_job(&site, Some("a0-0000"));
	long_after(&site);
	assert_eq!(over(&site), "", "it is at work");
	ends(&site, "a0", "I forgot to wait.");
	let told = over(&site);
	assert!(told.contains("A job of W-01 is over"), "{told}");
	assert!(told.contains("worker 1 \"Build it\" left it"), "{told}");
	assert!(told.contains("foreman notes W-01 --agents"), "{told}");
	assert!(!told.contains("no agent"), "{told}");
	assert!(!told.contains("go on yourself"), "{told}");
	assert!(told.contains("start a fresh agent"), "{told}");
	let (code, page) = foreman(&site, None, &["notes", "W-01", "--agents"]);
	assert!(code == 0 && page.contains("I forgot to wait."), "{page}");
	assert_eq!(over(&site), "", "it is told once");
}

/// No report is named that is not there.
#[test]
fn a_worker_without_a_report_is_not_said_to_have_one() {
	let site = Site::new();
	site.set(LET_GO);
	site.start().expect("it is started");
	leaves_a_job(&site, Some("a0-0000"));
	site.does("a0", "failed");
	let told = over(&site);
	assert!(told.contains("worker 1 \"Build it\" left it"), "{told}");
	assert!(told.contains("It left no report"), "{told}");
	assert!(!told.contains("--agents"), "{told}");
}

/// A worker of another piece, a session of other work and the person's own
/// terminal keep the result from nobody.
#[test]
fn who_is_not_of_the_work_has_heard_nothing_for_it() {
	let site = Site::new();
	site.set(LET_GO);
	site.start().expect("it is started");
	starts_another(&site);
	leaves_a_job(&site, Some("a0-0000"));
	for session in ["a1-0000", "two"] {
		assert_eq!(foreman(&site, Some(session), &["wait", "1"]).0, 0);
	}
	let mut person = Command::new(env!("CARGO_BIN_EXE_foreman"));
	let ran = person
		.args(["wait", "1"])
		.current_dir(&site.tree)
		.env("HOME", site.home())
		.env_remove("CLAUDECODE")
		.env_remove("CLAUDE_CODE_SESSION_ID")
		.output()
		.expect("it runs");
	assert!(ran.status.success());
	ends(&site, "a0", "Done.");
	assert!(over(&site).contains("that nobody waited for"));
}

/// Where nothing says which session ran a job, a worker on the piece may have,
/// and has as long to ask as an agent. The session is told then, and not to
/// put anybody beside that worker.
#[test]
fn a_worker_that_may_have_run_a_job_has_time_to_ask() {
	let site = Site::new();
	site.set(LET_GO);
	site.start().expect("it is started");
	leaves_a_job(&site, None);
	assert_eq!(over(&site), "", "it may ask");
	long_after(&site);
	let told = over(&site);
	assert!(told.contains("worker 1 \"Build it\", last heard"), "{told}");
	assert!(told.contains("start no other agent beside it"), "{told}");
	assert!(!told.contains("go on yourself"), "{told}");
}

/// While a step runs, its end says what matters, whoever left the job. What
/// somebody wrote for the session comes all the same. After the steps nothing
/// is lost.
#[test]
fn a_job_is_not_told_of_while_a_step_runs() {
	let site = Site::new();
	site.set(STEPS);
	go(&site);
	leaves_a_job(&site, Some("a0-0000"));
	leaves_a_job(&site, Some("one"));
	long_after(&site);
	assert_eq!(over(&site), "", "build runs");
	ends(&site, "a0", "passed");
	assert_eq!(over(&site), "", "look runs");
	assert!(site.file("args.a1").contains("the step look of it"));
	fs::write(site.tree.join("notes.md"), "Judge it.").expect("it is written");
	let words = ["run", "--as", "quick", "--piece", "W-01", "--then"];
	let words = [&words[..], &["notes.md", "--", "true"]].concat();
	let (code, said) = foreman(&site, Some("a1-0000"), &words);
	assert_eq!(code, 0, "{said}");
	let begun = Instant::now();
	let told = loop {
		let told = over(&site);
		if !told.is_empty() {
			break told;
		}
		assert!(begun.elapsed() < Duration::from_secs(20), "never told");
		thread::sleep(Duration::from_millis(100));
	};
	assert!(told.contains("Judge it."), "{told}");
	assert!(!told.contains("There are no notes"), "{told}");
	assert!(told.contains("goes through its steps by itself"), "{told}");
	ends(&site, "a1", "passed");
	let told = over(&site);
	assert!(
		told.contains("no notes on job 1: worker 1 \"build\""),
		"{told}"
	);
	assert!(
		told.contains("no notes on job 2: this session, or an agent of it"),
		"{told}"
	);
}

/// Between two steps nothing ends that would say what matters, and what holds
/// up the next one may take days.
#[test]
fn a_job_is_told_of_while_the_next_step_is_held_up() {
	let site = Site::new();
	site.set(STEPS);
	go(&site);
	leaves_a_job(&site, Some("a0-0000"));
	let limits = json!([{"kind": "seven_day", "percentUsed": 95,
		"resetsAt": "2099-01-01T00:00:00Z"}]);
	site.ask("one", "tick", &json!({"limits": limits}))
		.expect("it is heard");
	ends(&site, "a0", "passed");
	let told = over(&site);
	assert_eq!(site.file("args.a1"), "", "look is held up");
	assert!(told.contains("no notes on job 1: worker 1"), "{told}");
	assert!(told.contains("goes through its steps by itself"), "{told}");
}

/// The session ran it, so the worker that was on the piece is not to blame, and
/// its report says nothing of it.
#[test]
fn a_job_that_the_session_ran_is_put_on_no_worker() {
	let site = Site::new();
	site.set(LET_GO);
	site.start().expect("it is started");
	leaves_a_job(&site, Some("one"));
	ends(&site, "a0", "Done.");
	let told = over(&site);
	assert!(told.contains("this session, or an agent of it"), "{told}");
	assert!(!told.contains("Build it"), "{told}");
	assert!(
		told.contains("go on yourself where you handed it"),
		"{told}"
	);
	assert!(!told.contains("report"), "{told}");
}

/// The same of a job of another chat, which is no worker either.
#[test]
fn a_job_that_another_chat_ran_is_put_on_no_worker() {
	let site = Site::new();
	site.set(LET_GO);
	site.start().expect("it is started");
	leaves_a_job(&site, Some("two"));
	ends(&site, "a0", "Done.");
	let told = over(&site);
	assert!(told.contains("another session left it"), "{told}");
	assert!(!told.contains("Build it"), "{told}");
}

/// Whoever ordered a job, the worker on the piece may wait for it, and is given
/// the time to ask again before anybody is told; and no longer than that.
#[test]
fn a_worker_on_the_piece_may_wait_for_the_job_of_another() {
	for orders in ["one", "a0-0000"] {
		let site = Site::new();
		site.set(LET_GO);
		site.start().expect("it is started");
		if orders == "one" {
			leaves_a_job(&site, Some(orders));
		} else {
			leaves_a_job(&site, Some(orders));
			ends(&site, "a0", "Done.");
			site.news("one");
			site.start().expect("another is started");
		}
		assert_eq!(over(&site), "", "{orders}: it may ask");
		long_after(&site);
		let told = over(&site);
		assert!(told.contains("nobody waited for"), "{orders}: {told}");
		assert!(told.contains("start no other agent"), "{orders}: {told}");
	}
}

/// foreman keeps no report of one that it only watches, and so cannot say that
/// there is none: it names what it knows, as with its end.
#[test]
fn of_a_watched_worker_its_log_and_last_words_are_named() {
	let site = Site::new();
	site.set(LET_GO);
	let mut works = Command::new("sleep").arg("600").spawn().expect("it runs");
	let log = site.tree.join("w.log");
	fs::write(&log, "Built.").expect("it is written");
	let log = log.to_str().expect("it is text");
	site.says("w0", "My report: two tests fail.");
	let pid = works.id().to_string();
	let words = ["worker", "add", "--pid", &pid, "--piece", "W-01"];
	let more = ["--name", "Watched", "--session", "w0-0000", "--log", log];
	let (code, said) =
		foreman(&site, Some("one"), &[&words[..], &more].concat());
	assert_eq!(code, 0, "{said}");
	leaves_a_job(&site, Some("w0-0000"));
	works.kill().expect("it is ended");
	works.wait().expect("it is over");
	let told = over(&site);
	assert!(told.contains("worker 1 \"Watched\" left it"), "{told}");
	assert!(!told.contains("left no report"), "{told}");
	assert!(told.contains("two tests fail."), "{told}");
	assert!(told.contains("w.log"), "{told}");
}

/// A report from before the job says nothing of it.
#[test]
fn a_report_that_is_older_than_the_job_is_not_named() {
	let site = Site::new();
	site.set(LET_GO);
	site.start().expect("it is started");
	ends(&site, "a0", "First report.");
	assert!(site.news("one").contains("First report."));
	site.tell("Now run the checks.").expect("it is told");
	leaves_a_job(&site, Some("a0-0000"));
	site.does("a0", "failed");
	let told = over(&site);
	assert!(told.contains("It left no report"), "{told}");
	assert!(!told.contains("--agents"), "{told}");
}

/// A worker that another session coordinates may order a job for this work, and
/// that the result came to it helps nobody here.
#[test]
fn a_worker_of_other_work_hears_nothing_for_what_it_ordered() {
	let site = Site::new();
	site.set(LET_GO);
	let other = site.ground.worktree("other");
	let input = json!({"action": "start", "name": "Else", "worktree": other});
	site.tool("two", "piece", &input).expect("it is started");
	let input = json!({"action": "start", "piece": "W-02", "name": "Else",
		"task": "Something else.", "prompt": "You do one piece."});
	site.tool("two", "worker", &input).expect("it is started");
	leaves_a_job(&site, Some("a0-0000"));
	assert_eq!(foreman(&site, Some("a0-0000"), &["wait", "1"]).0, 0);
	ends(&site, "a0", "Done.");
	let told = over(&site);
	assert!(told.contains("that nobody waited for"), "{told}");
}

/// Has W-01 have landed while its first step runs, and a job fail after that
/// which the step's worker let go of. `lands` has it land.
fn fails_after_landing(lands: impl Fn(&Site)) -> Site {
	let site = Site::new();
	site.set(STEPS);
	go(&site);
	let words = ["run", "--as", "quick", "--piece", "W-01", "--"];
	let words = [&words[..], &["sh", "-c", "sleep 4; exit 1"]].concat();
	assert_eq!(foreman(&site, Some("a0-0000"), &words).0, 75);
	lands(&site);
	thread::sleep(Duration::from_secs(5));
	site
}

/// Nothing looks at the steps of a piece that landed, so its last run may stand
/// open for good, as one of an older foreman does. That holds up no word of a
/// failure.
#[test]
fn a_piece_that_landed_is_in_nobodys_hand() {
	let site = fails_after_landing(|site| {
		site.sql(
			"UPDATE pieces SET landed_at = (SELECT MAX(asked_at) + 1500
				FROM jobs), landed_commit = 'abcdef1234', is_told = 1",
		);
	});
	ends(&site, "a0", "passed");
	let told = over(&site);
	assert!(told.contains("exit 1"), "{told}");
	assert!(!told.contains("goes through its steps"), "{told}");
}

/// Its steps end as it lands, and the session hears how the worker ended that
/// was at the last, whose line still says that it did.
#[test]
fn a_piece_that_lands_ends_its_steps() {
	let site = fails_after_landing(|site| {
		let input = json!({"action": "landed", "piece": "W-01",
			"commit": "HEAD"});
		site.tool("one", "piece", &input).expect("it is kept");
	});
	let count = |what: &str| {
		rusqlite::Connection::open(site.ground.record())
			.expect("it opens")
			.query_row(what, [], |row| row.get::<_, i64>(0))
			.expect("it counts")
	};
	let runs = "SELECT COUNT(*) FROM flow_runs WHERE ended_at IS NULL";
	assert_eq!(count(runs), 0);
	assert_eq!(count("SELECT COUNT(*) FROM flows WHERE state = 'goes'"), 0);
	site.says("a0", "Shall I go on?\npassed");
	site.does("a0", "blocked");
	let told = site.ask("one", "tick", &json!({})).expect("it looks");
	let told = told.to_string();
	assert!(told.contains("is done after"), "{told}");
	assert!(!told.contains("waits for the person"), "{told}");
	assert!(told.contains("exit 1"), "{told}");
}
