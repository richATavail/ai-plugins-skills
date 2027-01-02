//! Who has heard the result of a job that a worker ran, and what the session
//! that coordinates is told of one that nobody waited for.

// A script stands in for Claude Code.
#![cfg(unix)]

mod common;
#[path = "common/standin.rs"]
mod standin;

use std::{
	fs,
	process::{Child, Command, Stdio},
	thread,
	time::{Duration, Instant},
};

use common::commit;
use serde_json::{Value, json};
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
	lets_go(site, session);
	job_ends(site, 0);
}

/// Has a session run a job for W-01 and let go of it, and gives what foreman says
/// to that. It runs until [`job_ends`].
fn lets_go(site: &Site, session: Option<&str>) -> String {
	let words = ["run", "--as", "quick", "--piece", "W-01", "--"];
	let words = [&words[..], &["sh", "-c", WAITS]].concat();
	let (code, said) = foreman(site, session, &words);
	assert_eq!(code, 75, "{said}");
	said
}

/// Has all jobs end with this exit code, and waits until they are over.
fn job_ends(site: &Site, code: i32) {
	let end = site.home().join("end");
	// At once with what is in it.
	fs::write(site.home().join("ending"), code.to_string()).expect("it is");
	fs::rename(site.home().join("ending"), &end).expect("it is there");
	is_over(site);
	fs::remove_file(end).expect("it was there");
}

/// Waits until all jobs are over.
fn is_over(site: &Site) {
	are_left(site, 0);
}

/// Waits until no more than this many jobs are under way.
fn are_left(site: &Site, most: i64) {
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
	while count(site) > most {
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

/// A job that ran on after its worker was over is told of, with whose job it was
/// and where to read on.
#[test]
fn a_job_is_left_only_once_its_worker_is_over() {
	let site = Site::new();
	site.set(LET_GO);
	site.start().expect("it is started");
	lets_go(&site, Some("a0-0000"));
	assert_eq!(over(&site), "", "both are at work");
	ends(&site, "a0", "I forgot to wait.");
	assert_eq!(over(&site), "", "the job is not over");
	job_ends(&site, 0);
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

/// A job that ended while the one that ran it was at work, which has reported
/// since, is never told of: neither before that, nor then, nor later. So it is
/// for a worker and for an agent of the chat, however the job ended.
#[test]
fn a_job_that_ended_at_work_is_never_told_of() {
	for is_worker in [true, false] {
		for is_seen in [true, false] {
			let site = Site::new();
			site.set(LET_GO);
			if is_worker {
				site.start().expect("it is started");
				lets_go(&site, Some("a0-0000"));
			} else {
				has_an_agent(&site);
				let said = lets_go(&site, Some("one"));
				agent_goes_on(&site, &[gives(&said)]);
			}
			job_ends(&site, 1);
			let case = format!("{is_worker} {is_seen}");
			if is_seen {
				assert_eq!(over(&site), "", "{case}");
			}
			if is_worker {
				ends(&site, "a0", "It fails.");
			} else {
				agent_goes_on(&site, &hands_in());
				agent_ends(&site, "completed", true);
			}
			assert_eq!(over(&site), "", "{case}");
			long_after(&site);
			assert_eq!(over(&site), "", "{case}");
		}
	}
}

/// An agent of the session that is at work on W-01 alone.
fn has_an_agent(site: &Site) {
	site.sql(
		"INSERT INTO agents (id, project, session, piece, title, task,
			began_at, seen_at)
		 SELECT 'g1', project, 'one', 1, 'Mend it', 'x', 1, 1 FROM pieces",
	);
}

/// It ends now, in this way, with a report or without.
fn agent_ends(site: &Site, how: &str, has_reported: bool) {
	let now = jiff::Timestamp::now().as_millisecond();
	site.sql(&format!(
		"UPDATE agents SET ended_at = {now}, ended_how = '{how}',
			reported_at = IIF({has_reported}, {now}, reported_at)"
	));
}

/// Adds these lines to what that agent said and did, all of now.
fn agent_goes_on(site: &Site, lines: &[Value]) {
	let folder = site.home().join(".claude/projects/it/one/subagents");
	fs::create_dir_all(&folder).expect("it is made");
	let file = folder.join("agent-g1.jsonl");
	let mut text = fs::read_to_string(&file).unwrap_or_default();
	for line in lines {
		let mut line = line.clone();
		line["isSidechain"] = json!(true);
		text += &format!("{}\n", at_now(line));
	}
	fs::write(file, text).expect("it is written");
}

/// A line of a conversation with the time that it is.
fn at_now(mut line: Value) -> Value {
	line["timestamp"] = json!(jiff::Timestamp::now().to_string());
	line
}

/// The line with what a command gave.
fn gives(said: &str) -> Value {
	json!({"type": "user", "message": {"content": [
		{"type": "tool_result", "content": format!("Exit code 75\n{said}")}]}})
}

/// The line with which somebody is given something to do.
fn is_told(text: &str) -> Value {
	json!({"type": "user", "message": {"content": text}})
}

/// The lines with which an agent hands its report in: by a tool, so that no
/// words of its own stand last.
fn hands_in() -> [Value; 2] {
	[
		json!({"type": "assistant", "message": {"stop_reason": "tool_use",
			"content": [{"type": "tool_use", "name": "SubagentHandback"}]}}),
		gives("It is handed in."),
	]
}

/// That an agent was the only one on the piece does not say that it ran the job:
/// the session may have, or nothing tells. Its conversation has to hold that
/// foreman let go of this very job.
#[test]
fn a_job_that_an_agent_is_not_known_to_have_run_is_told_of() {
	for case in ["no file", "nothing", "another", "its task", "a wait"] {
		let site = Site::new();
		site.set(LET_GO);
		has_an_agent(&site);
		let said = lets_go(&site, Some("one"));
		let line = match case {
			"no file" => None,
			"another" => Some(gives(&said.replace("job 1,", "job 11,"))),
			"its task" => Some(is_told(&said)),
			"a wait" => {
				let (code, said) = foreman(&site, Some("one"), &["wait", "1"]);
				assert_eq!(code, 75, "{said}");
				Some(gives(&said))
			}
			_ => Some(gives("nothing")),
		};
		agent_goes_on(&site, line.as_slice());
		job_ends(&site, 1);
		assert_eq!(over(&site), "", "{case}: it is at work");
		if case != "no file" {
			agent_goes_on(&site, &hands_in());
		}
		agent_ends(&site, "completed", true);
		let told = over(&site);
		assert!(told.contains("exit 1"), "{case}: {told}");
	}
}

/// Of an agent that did not get to report nobody else tells of the job, and the
/// session hears of it, also where it looked while that one was at work.
#[test]
fn a_job_of_an_agent_that_never_reported_is_told_of() {
	for (how, has_said) in [
		("failed", false),
		// What came of it was an error.
		("failed", true),
		("stopped", false),
		("completed", false),
		("with its session", false),
	] {
		for is_seen in [true, false] {
			let site = Site::new();
			site.set(LET_GO);
			has_an_agent(&site);
			// What it reported before it was given this is of something else.
			agent_ends(&site, "completed", true);
			let given = json!({"told": [{"what": "began", "id": "g1",
				"title": "Mend it", "task": "Now mend line 7."}]});
			site.ask("one", "agents", &given).expect("it is given more");
			let said = lets_go(&site, Some("one"));
			agent_goes_on(&site, &[gives(&said)]);
			job_ends(&site, 1);
			let case = format!("{how} {has_said} {is_seen}");
			if is_seen {
				assert_eq!(over(&site), "", "{case}: it is at work");
			}
			agent_goes_on(&site, &hands_in());
			agent_ends(&site, how, has_said);
			let told = over(&site);
			assert!(
				told.contains("no notes on job 1: Mend it left"),
				"{case}: {told}"
			);
		}
	}
}

/// So it is of a worker that failed, was stopped, or is done without a word,
/// and of one that foreman only watches, which hands in nothing.
#[test]
fn a_job_of_a_worker_that_never_reported_is_told_of() {
	for how in ["failed", "stopped", "done", "watched", "said and failed"] {
		for is_seen in [true, false] {
			let site = Site::new();
			site.set(LET_GO);
			let done = site.home().join("done");
			let mut works = None;
			if how == "watched" {
				let (child, mut words) = watched();
				works = Some(child);
				let done = done.display().to_string();
				words.extend(
					["--session", "a0-0000", "--done", &done]
						.map(str::to_owned),
				);
				let (code, said) =
					foreman(&site, Some("one"), &as_words(&words));
				assert_eq!(code, 0, "{said}");
			} else {
				site.start().expect("it is started");
			}
			lets_go(&site, Some("a0-0000"));
			job_ends(&site, 1);
			let case = format!("{how} {is_seen}");
			let before = if is_seen { over(&site) } else { String::new() };
			if let Some(mut works) = works {
				site.says("a0", "It fails.");
				fs::write(&done, "").expect("it is written");
				works.kill().expect("it is ended");
				works.wait().expect("it is over");
			} else {
				match how.strip_prefix("said and ") {
					Some(how) => {
						site.says("a0", "The connection was lost.");
						site.does("a0", how);
					}
					None => {
						let calls = json!({"type": "assistant", "message": {
							"stop_reason": "tool_use", "content": [
								{"type": "tool_use", "name": "Bash"}]}});
						site.adds("a0", &[at_now(calls)]);
						site.does("a0", how);
					}
				}
			}
			assert_eq!(before, "", "{case}: it is at work");
			let told = over(&site);
			assert!(told.contains("exit 1"), "{case}: {told}");
		}
	}
}

/// A worker counts as at work by its own words and not by when somebody looked:
/// one that said its last before the job was over did not hear of it, also where
/// it was told more since. So it is of one that was cut off, and of an agent that
/// is woken. A line without a time says nothing of when.
#[test]
fn a_job_that_outlived_who_ran_it_is_told_of() {
	// So much that the end of a conversation begins after the job.
	let long = "x".repeat(300_000);
	let says = json!({"type": "assistant", "message": {
		"stop_reason": "end_turn",
		"content": [{"type": "text", "text": "The rest too."}]}});
	for case in ["over", "told more", "cut off", "an agent"] {
		let site = Site::new();
		site.set(LET_GO);
		if case == "an agent" {
			has_an_agent(&site);
			let said = lets_go(&site, Some("one"));
			agent_goes_on(&site, &[gives(&said)]);
			agent_goes_on(&site, &hands_in());
			job_ends(&site, 1);
			agent_goes_on(&site, &[is_told(&long), says.clone()]);
			assert_eq!(over(&site), "", "it is at work");
			agent_ends(&site, "completed", true);
		} else {
			site.start().expect("it is started");
			lets_go(&site, Some("a0-0000"));
			if case == "cut off" {
				site.adds("a0", &[at_now(gives("nothing"))]);
			} else {
				site.says("a0", "Done.");
			}
			job_ends(&site, 1);
			site.does("a0", if case == "cut off" { "failed" } else { "done" });
			if case != "over" {
				site.tell("Now the rest.").expect("it is told");
				assert_eq!(over(&site), "", "{case}: it is at work");
				let timeless = json!({"type": "file-history-snapshot"});
				let lines =
					[at_now(is_told(&long)), timeless, at_now(says.clone())];
				site.adds("a0", &lines);
				site.does("a0", "done");
			}
		}
		let told = over(&site);
		assert!(told.contains("exit 1"), "{case}: {told}");
	}
}

/// What this session or its worker stopped is known there, whenever that one
/// ended. That another chat stopped a job nobody else tells, nor does a record
/// say who it was that an older foreman wrote.
#[test]
fn a_job_is_told_of_unless_the_work_itself_stopped_it() {
	for (orders, stops, is_known) in [
		(Some("a0-0000"), "a0-0000", true),
		(Some("a0-0000"), "one", true),
		(Some("one"), "one", true),
		(None, "one", true),
		(Some("two"), "two", false),
		(Some("two"), "nobody knows", false),
	] {
		let site = Site::new();
		site.set(LET_GO);
		site.start().expect("it is started");
		site.tool("two", "state", &json!({})).expect("a page");
		lets_go(&site, orders);
		ends(&site, "a0", "Done.");
		over(&site);
		if stops == "nobody knows" {
			site.sql("UPDATE jobs SET ended_by = 'session', stop_asked_at = 1");
		} else {
			let (code, said) = foreman(&site, Some(stops), &["stop", "1"]);
			assert_eq!(code, 0, "{said}");
		}
		is_over(&site);
		let told = over(&site);
		let case = format!("{orders:?} {stops}: {told}");
		assert_eq!(told.is_empty(), is_known, "{case}");
		assert!(is_known || told.contains("stopped by"), "{case}");
	}
}

/// A worker of another chat tells that one how it ended, and not the session
/// whose piece its job was for.
#[test]
fn a_job_of_another_chats_worker_is_told_of() {
	let site = Site::new();
	site.set(LET_GO);
	let other = site.ground.worktree("other");
	let input = json!({"action": "start", "name": "Else", "worktree": other});
	site.tool("two", "piece", &input).expect("it is started");
	let input = json!({"action": "start", "piece": "W-02", "name": "Else",
		"task": "Something else.", "prompt": "You do one piece."});
	site.tool("two", "worker", &input).expect("it is started");
	lets_go(&site, Some("a0-0000"));
	job_ends(&site, 1);
	ends(&site, "a0", "It fails.");
	let told = over(&site);
	assert!(told.contains("exit 1"), "{told}");
}

/// Several are said to be several.
#[test]
fn jobs_that_nobody_waited_for_are_counted() {
	let site = Site::new();
	site.set(LET_GO);
	leaves_a_job(&site, Some("two"));
	leaves_a_job(&site, Some("two"));
	let told = over(&site);
	assert!(
		told.starts_with("2 jobs of W-01 are over that nobody waited for."),
		"{told}"
	);
}

/// The session was promised word of what it started itself, so it gets that and
/// nothing of agents or notes. An agent of another chat, or one that was over
/// before, is no reason to doubt who started it.
#[test]
fn a_job_of_the_sessions_own_is_told_of_as_its_own() {
	let site = Site::new();
	site.set(LET_GO);
	has_an_agent(&site);
	agent_ends(&site, "completed", true);
	site.sql(
		"INSERT INTO agents (id, project, session, piece, title, task,
			began_at, seen_at)
		 SELECT 'g2', project, 'two', NULL, 'Else', 'x', 1, 1 FROM pieces",
	);
	leaves_a_job(&site, Some("one"));
	long_after(&site);
	let told = over(&site);
	assert!(
		told.starts_with("Your job 1 of W-01 is over: quick checks, passed, "),
		"{told}"
	);
	assert!(told.contains(" · it printed nothing"), "{told}");
	assert_eq!(told.lines().count(), 1, "{told}");
	assert_eq!(over(&site), "", "it is told once");
	// What another left beside them is told as ever, in words of its own.
	lets_go(&site, Some("one"));
	lets_go(&site, Some("one"));
	lets_go(&site, Some("two"));
	job_ends(&site, 1);
	long_after(&site);
	let told = over(&site);
	assert!(
		told.contains(
			"Your jobs 2 and 3 of W-01 are over:\n- 2: quick checks, "
		),
		"{told}"
	);
	assert!(told.contains("\n- 3: quick checks, "), "{told}");
	assert!(
		told.contains("A job of W-01 is over that nobody waited for."),
		"{told}"
	);
	assert!(!told.contains("no notes on job 2"), "{told}");
	assert!(
		told.contains("no notes on job 4: another session"),
		"{told}"
	);
}

/// An agent of the chat has the session's ID, so the record cannot tell which of
/// them started a job while one was at work, on the piece or not. The words hold
/// for both, and name the agent as no more than one that was there.
#[test]
fn a_job_that_an_agent_may_have_started_is_put_on_neither() {
	for is_on_it in [true, false] {
		let site = Site::new();
		site.set(LET_GO);
		has_an_agent(&site);
		if !is_on_it {
			site.sql("UPDATE agents SET piece = NULL");
		}
		lets_go(&site, Some("one"));
		agent_ends(&site, "completed", true);
		job_ends(&site, 1);
		let told = over(&site);
		assert!(
			told.starts_with(
				"A job of W-01 that this session or an agent of it started is \
				 over."
			),
			"{is_on_it}: {told}"
		);
		assert!(!told.contains("nobody waited"), "{is_on_it}: {told}");
		assert!(
			told.contains(
				"no notes on job 1: this session, or an agent of it,"
			),
			"{is_on_it}: {told}"
		);
		assert_eq!(
			told.contains("On the piece then: Mend it."),
			is_on_it,
			"{told}"
		);
	}
}

/// Who started a job is looked up only once its message would be given: while
/// another that was handed over for the piece runs, nothing is decided.
#[test]
fn who_ran_a_job_is_not_looked_up_while_its_message_waits() {
	let site = Site::new();
	site.set(LET_GO);
	has_an_agent(&site);
	let said = lets_go(&site, Some("one"));
	agent_goes_on(&site, &[gives(&said)]);
	job_ends(&site, 1);
	agent_goes_on(&site, &hands_in());
	agent_ends(&site, "completed", true);
	lets_go(&site, Some("one"));
	fs::write(site.tree.join("notes.md"), "Judge it.").expect("it is written");
	let hand = ["hand", "2", "--then", "notes.md"];
	let (code, said) = foreman(&site, Some("one"), &hand);
	assert_eq!(code, 0, "{said}");
	let decided = || {
		rusqlite::Connection::open(site.ground.record())
			.expect("it opens")
			.query_row(
				"SELECT COUNT(*) FROM handoffs WHERE told_at IS NOT NULL",
				[],
				|row| row.get::<_, i64>(0),
			)
			.expect("it counts")
	};
	assert_eq!(over(&site), "", "job 2 runs");
	assert_eq!(decided(), 0, "its conversation was read");
	job_ends(&site, 0);
	let told = over(&site);
	assert!(told.contains("Judge it."), "{told}");
	assert!(!told.contains("exit 1"), "its agent reported: {told}");
	assert_eq!(decided(), 2);
}

/// A failure that was held back while whoever ran the job was at work is not
/// lost by the landing: it is told of unless that one has reported since. What
/// was told before is not told again.
#[test]
fn a_failure_from_before_the_landing_is_still_told_of() {
	for is_worker in [true, false] {
		for reports in [true, false] {
			let site = Site::new();
			site.set(LET_GO);
			if is_worker {
				site.start().expect("it is started");
				lets_go(&site, Some("a0-0000"));
			} else {
				has_an_agent(&site);
				let said = lets_go(&site, Some("one"));
				agent_goes_on(&site, &[gives(&said)]);
			}
			job_ends(&site, 1);
			let case = format!("{is_worker} {reports}");
			assert_eq!(over(&site), "", "{case}: it is at work");
			lands(&site);
			assert_eq!(over(&site), "", "{case}: it is at work still");
			match (is_worker, reports) {
				(true, true) => ends(&site, "a0", "It fails."),
				(true, false) => site.does("a0", "failed"),
				(false, _) => {
					agent_goes_on(&site, &hands_in());
					let how = if reports { "completed" } else { "failed" };
					agent_ends(&site, how, reports);
				}
			}
			let told = over(&site);
			assert_eq!(told.contains("exit 1"), !reports, "{case}: {told}");
			assert_eq!(over(&site), "", "{case}: it is told once");
		}
	}
	// One that was told of before the landing, and one that passed.
	let site = Site::new();
	site.set(LET_GO);
	lets_go(&site, Some("two"));
	job_ends(&site, 1);
	assert!(over(&site).contains("exit 1"));
	leaves_a_job(&site, Some("two"));
	lands(&site);
	assert_eq!(over(&site), "");
}

/// A job may end by itself just as the session asks to have it stopped. Then it
/// was not stopped, and what came of it is news.
#[test]
fn a_job_that_failed_before_it_was_stopped_is_told_of() {
	let site = Site::new();
	site.set(LET_GO);
	lets_go(&site, Some("one"));
	// Who asked is written, and the runner has not read it.
	site.sql("UPDATE jobs SET stopped_by = 'one', ended_by = 'session'");
	job_ends(&site, 1);
	let told = over(&site);
	assert!(told.contains("exit 1"), "{told}");
}

/// Has a session hand over a job for W-01 with these notes, under `option`.
fn hands(
	site: &Site,
	session: &str,
	(option, notes): (&str, &str),
	command: &str,
) {
	// Not in the worktree, where it would be a change of the code.
	let file = site.home().join("handed.md");
	fs::write(&file, notes).expect("it is written");
	let file = file.to_str().expect("it is text");
	let words = ["run", "--as", "quick", "--piece", "W-01", option, file];
	let words = [&words[..], &["--", "sh", "-c", command]].concat();
	let (code, said) = foreman(site, Some(session), &words);
	assert_eq!(code, 0, "{said}");
}

/// A command that runs until [`job_ends`].
const WAITS: &str = "until [ -e \"$HOME/end\" ]; do sleep 0.1; done; \
	exit $(cat \"$HOME/end\")";

/// Notes change nothing of it: what this session or its worker stopped is known
/// there. What somebody else stopped is news, and the notes stay with the piece
/// either way.
#[test]
fn a_job_with_notes_is_told_of_unless_the_work_itself_stopped_it() {
	for (orders, stops, is_known) in [
		("one", "one", true),
		("a0-0000", "one", true),
		("a0-0000", "a0-0000", true),
		("two", "two", false),
		("one", "the person", false),
	] {
		let site = Site::new();
		site.set(LET_GO);
		site.start().expect("it is started");
		site.tool("two", "state", &json!({})).expect("a page");
		hands(&site, orders, ("--then", "Mend the second bound."), WAITS);
		ends(&site, "a0", "Done.");
		over(&site);
		if stops == "the person" {
			site.sql("UPDATE jobs SET stop_asked_at = 1");
		} else {
			let (code, said) = foreman(&site, Some(stops), &["stop", "1"]);
			assert_eq!(code, 0, "{said}");
		}
		is_over(&site);
		let told = over(&site);
		let case = format!("{orders} {stops}: {told}");
		assert_eq!(told.is_empty(), is_known, "{case}");
		assert!(is_known || told.contains("Mend the second"), "{case}");
		assert_eq!(over(&site), "", "{case}");
		let words = ["notes", "W-01", "--agents"];
		let (code, kept) = foreman(&site, Some("one"), &words);
		assert_eq!(code, 0, "{kept}");
		assert!(kept.contains("Mend the second bound."), "{case}: {kept}");
	}
}

/// A job with notes that ended by itself before the stop reached it is told of,
/// also where the session looked in between; and so is one that passed before
/// the piece landed, for the notes say what comes next.
#[test]
fn a_job_with_notes_that_ended_by_itself_is_told_of() {
	let site = Site::new();
	site.set(LET_GO);
	hands(&site, "one", ("--then", "Mend the second bound."), WAITS);
	// Who asked is written, and the runner has not read it.
	site.sql("UPDATE jobs SET stopped_by = 'one', ended_by = 'session'");
	assert_eq!(over(&site), "");
	job_ends(&site, 1);
	let told = over(&site);
	assert!(told.contains("exit 1"), "{told}");
	assert!(told.contains("Mend the second bound."), "{told}");
	hands(&site, "one", ("--then", "Say that it is out."), WAITS);
	job_ends(&site, 0);
	lands(&site);
	let told = over(&site);
	assert!(told.contains("Say that it is out."), "{told}");
}

/// An agent of the chat has the session's ID, so the record cannot tell which
/// of them stopped a job. What an agent may have stopped is told of with its
/// notes, for it may have ended without a word. So it is where it was over just
/// before the job was, which takes a while to end. A worker has an ID of its
/// own.
#[test]
fn a_job_with_notes_that_an_agent_may_have_stopped_is_told_of() {
	for (case, is_told) in [
		("on it", true),
		("over before the job was", true),
		("noted after the stop", true),
		("over before the stop", false),
		("on no piece that is known", true),
		("on another piece", false),
		("in another project", false),
		("of another session", false),
		("stopped by a worker", false),
	] {
		let site = Site::new();
		site.set(LET_GO);
		has_an_agent(&site);
		if case == "on another piece" {
			site.sql("UPDATE agents SET piece = 2");
		}
		// Each project numbers its pieces for itself.
		if case == "in another project" {
			site.sql("UPDATE agents SET project = '/elsewhere'");
		}
		if case == "on no piece that is known" {
			site.sql("UPDATE agents SET piece = NULL");
		}
		if case == "of another session" {
			site.sql("UPDATE agents SET session = 'two'");
		}
		let mut who = "one";
		if case == "stopped by a worker" {
			site.start().expect("it is started");
			who = "a0-0000";
		}
		hands(&site, who, ("--then", "Mend the second bound."), WAITS);
		let (code, said) = foreman(&site, Some(who), &["stop", "1"]);
		assert_eq!(code, 0, "{said}");
		is_over(&site);
		agent_ends(&site, "failed", false);
		site.sql("UPDATE jobs SET stop_asked_at = ended_at - 2000");
		if let Some(before) = match case {
			"over before the job was" => Some(1000),
			"over before the stop" => Some(3000),
			_ => None,
		} {
			site.sql(&format!(
				"UPDATE agents SET ended_at =
					(SELECT ended_at - {before} FROM jobs)"
			));
		}
		if case == "noted after the stop" {
			site.sql(
				"UPDATE agents SET began_at =
					(SELECT ended_at - 1000 FROM jobs)",
			);
		}
		let told = over(&site);
		assert_eq!(told.contains("stopped by"), is_told, "{case}: {told}");
		assert_eq!(told.contains("Mend the second"), is_told, "{case}: {told}");
		assert_eq!(told.is_empty(), !is_told, "{case}: {told}");
		assert_eq!(over(&site), "", "{case}");
	}
}

/// Of a wave nobody knows which agents work for it, so any agent of the
/// session may have stopped its job. One of another session has another ID.
#[test]
fn a_waves_job_with_notes_that_any_agent_of_the_session_may_have_stopped_is_told_of()
 {
	for (case, is_told) in [
		("at work", true),
		("at work on a piece", true),
		("over", false),
		("of another session", false),
	] {
		let site = Site::new();
		site.set(LET_GO);
		let wave = json!({"action": "start_wave", "name": "all",
			"branch": "retry"});
		site.tool("one", "piece", &wave).expect("it is started");
		has_an_agent(&site);
		if case != "at work on a piece" {
			site.sql("UPDATE agents SET piece = NULL");
		}
		if case == "over" {
			agent_ends(&site, "completed", true);
		}
		if case == "of another session" {
			site.sql("UPDATE agents SET session = 'two'");
		}
		let file = site.home().join("handed.md");
		fs::write(&file, "Merge it.").expect("it is written");
		let file = file.to_str().expect("it is text");
		let words = ["run", "--as", "quick", "--wave", "all", "--then", file];
		let words = [&words[..], &["--", "sh", "-c", WAITS]].concat();
		let (code, said) = foreman(&site, Some("one"), &words);
		assert_eq!(code, 0, "{said}");
		let (code, said) = foreman(&site, Some("one"), &["stop", "1"]);
		assert_eq!(code, 0, "{said}");
		is_over(&site);
		let told = over(&site);
		assert_eq!(told.contains("Merge it."), is_told, "{case}: {told}");
		assert_eq!(told.is_empty(), !is_told, "{case}: {told}");
	}
}

/// Of several jobs of a piece, those that the session stopped are left out, and
/// the others are told of once none is under way.
#[test]
fn only_the_jobs_that_the_session_did_not_stop_are_listed() {
	let site = Site::new();
	site.set(LET_GO);
	hands(&site, "one", ("--then", "Mend the first bound."), WAITS);
	hands(&site, "one", ("--then", "Mend the second bound."), WAITS);
	let (code, said) = foreman(&site, Some("one"), &["stop", "1"]);
	assert_eq!(code, 0, "{said}");
	are_left(&site, 1);
	assert_eq!(over(&site), "");
	job_ends(&site, 1);
	let told = over(&site);
	assert!(told.contains("handed over for W-01 is over"), "{told}");
	assert_eq!(told.matches("\n- Job ").count(), 1, "{told}");
	assert!(told.contains("\n- Job 2: quick checks, "), "{told}");
	assert!(told.contains("exit 1"), "{told}");
	assert!(!told.contains("stopped by"), "{told}");
	assert!(told.contains("Mend the second bound."), "{told}");
	assert!(!told.contains("Mend the first bound."), "{told}");
	assert_eq!(over(&site), "");
}

/// Notes that others of the message repeat, with lines added at their end or
/// without, are read there, in whichever order they came. What differs stays,
/// also where it stands within a line or behind the beginning of others, and so
/// does what stands only in notes that the message leaves out, as nothing
/// failed.
#[test]
fn notes_that_stand_in_others_are_left_out() {
	const SHORT: &str = "Mend the bound.\nThen ask.\n";
	const LONG: &str = "Mend the bound.\nThen ask.\nThen land it.\n";
	const OTHER: &str = "Mend the bound.\nThen wait.\nThen land it.\n";
	const LAND: &str = "If it passes, land it\n";
	const ASKS: &str = "If it passes, land it only once the person agreed.\n";
	const DROP: &str = "drop the table\n";
	const KEEP: &str = "Do not drop the table\n";
	const LAST: &str = "Then land it.\n";
	for (given, shown) in [
		(&[("--then", SHORT), ("--then", LONG)][..], &[LONG][..]),
		(&[("--then", LONG), ("--then", SHORT)], &[LONG]),
		(&[("--then", SHORT), ("--then", SHORT)], &[SHORT]),
		(
			&[
				("--then", SHORT),
				("--then", "\nMend the bound.\nThen ask."),
			],
			&[SHORT],
		),
		(&[("--then", LONG), ("--then", OTHER)], &[LONG, OTHER]),
		(&[("--then", LAND), ("--then", ASKS)], &[LAND, ASKS]),
		(&[("--then", ASKS), ("--then", LAND)], &[LAND, ASKS]),
		(&[("--then", DROP), ("--then", KEEP)], &[DROP, KEEP]),
		(
			&[("--then", "Land W-1"), ("--then", "Land W-12")],
			&["Land W-1\n", "Land W-12\n"],
		),
		(&[("--then", LAST), ("--then", LONG)], &[LAST, LONG]),
		(&[("--then", LONG), ("--then", LAST)], &[LAST, LONG]),
		(
			&[("--then", "Then ask."), ("--then", LONG)],
			&["Then ask.\n", LONG],
		),
		(
			&[("--then", "Ask."), ("--then", "Ask.  \r\nThen go.")],
			&["Ask.  \r\nThen go."],
		),
		(&[("--then", SHORT), ("--if-failed", LONG)], &[SHORT]),
		(&[("--if-failed", SHORT), ("--then", SHORT)], &[SHORT]),
	] {
		let site = Site::new();
		site.set(LET_GO);
		for one in given {
			hands(&site, "one", *one, "exit 0");
		}
		is_over(&site);
		let told = over(&site);
		let case = format!("{given:?}: {told}");
		let blocks: Vec<&str> = told.split("\nNotes on job ").skip(1).collect();
		assert_eq!(blocks.len(), shown.len(), "{case}");
		for one in shown {
			assert!(
				blocks.iter().any(|it| it
					.split_once(":\n")
					.is_some_and(|(_, notes)| notes.starts_with(one))),
				"{case}"
			);
		}
		assert_eq!(
			told.matches("land it").count(),
			shown.iter().filter(|it| it.contains("land it")).count(),
			"{case}"
		);
	}
}

/// Each job with notes is named with how it ended and its code, beside its
/// notes, or beside the job whose notes say the same: with several jobs nobody
/// could tell else which is which, nor for which code one of them ran.
#[test]
fn each_job_with_notes_is_named_with_its_code() {
	const NOTES: &str = "Mend the bound.";
	const MORE: &str = "Mend the bound.\nThen ask.";
	const MOST: &str = "Mend the bound.\nThen ask.\nThen land it.";
	const SAME: &str = "has the same notes as job";
	const LESS: &str = ", but for the last lines there";
	// Each with whether something is committed before it.
	for (given, says) in [
		(
			&[(NOTES, false), (NOTES, false)][..],
			vec![(2, format!("{SAME} 1."))],
		),
		(
			&[(NOTES, false), (MORE, false)],
			vec![(1, format!("{SAME} 2{LESS}."))],
		),
		(
			&[(NOTES, false), (NOTES, true)],
			vec![(2, format!("{SAME} 1."))],
		),
		(
			&[(NOTES, false), (MORE, true)],
			vec![(1, format!("{SAME} 2{LESS}."))],
		),
		(
			&[(MORE, false), (NOTES, true)],
			vec![(2, format!("{SAME} 1{LESS}."))],
		),
		(
			&[(NOTES, false), (MORE, true), (MOST, true)],
			vec![
				(1, format!("{SAME} 3{LESS}.")),
				(2, format!("{SAME} 3{LESS}.")),
			],
		),
		// Two go on from the first: the earlier of them is named.
		(
			&[
				(NOTES, false),
				("Mend the bound.\nThen wait.", true),
				(MORE, false),
			],
			vec![(1, format!("{SAME} 2{LESS}."))],
		),
	] {
		let site = Site::new();
		site.set(LET_GO);
		let (mut code, mut codes) = (String::new(), Vec::new());
		for (at, (notes, is_new)) in given.iter().enumerate() {
			if *is_new || at == 0 {
				code = commit(&site.tree, &format!("{at}.rs"), "x");
			}
			codes.push(code[..7].to_owned());
			hands(&site, "one", ("--then", notes), "exit 3");
			is_over(&site);
		}
		let told = over(&site);
		let case = format!("{given:?}: {told}");
		assert_eq!(told.matches(SAME).count(), says.len(), "{case}");
		for job in 1..=given.len() {
			let begins = format!("- Job {job}: ");
			let rows: Vec<&str> =
				told.lines().filter(|it| it.starts_with(&begins)).collect();
			let [row] = rows[..] else {
				panic!("one row of job {job}: {case}");
			};
			assert!(row.contains(", exit 3, "), "{job}: {case}");
			let line =
				format!(" at {}; everything was committed.", codes[job - 1]);
			assert!(row.ends_with(&line), "{job}: {line}{case}");
			let notes = format!("\nNotes on job {job}:\n");
			let said = says.iter().find(|(it, _)| *it == job);
			assert_eq!(told.contains(&notes), said.is_none(), "{job}: {case}");
			if let Some((_, said)) = said {
				let said = format!("\nJob {job} {said}\n");
				assert!(told.contains(&said), "{said}{case}");
			}
		}
	}
}

/// With several jobs nobody could tell which result is for which code, unless
/// each has one row that says all of it.
#[test]
fn each_job_of_a_message_has_its_number_its_result_and_its_code_in_one_row() {
	let row = |told: &str, job: i64| {
		let begins = format!("- Job {job}: ");
		let rows: Vec<&str> =
			told.lines().filter(|it| it.starts_with(&begins)).collect();
		assert_eq!(rows.len(), 1, "{begins}{told}");
		rows[0].to_owned()
	};

	let site = Site::new();
	site.set(LET_GO);
	let first = commit(&site.tree, "first.rs", "x");
	hands(&site, "one", ("--then", "Mend it."), "exit 1");
	is_over(&site);
	let second = commit(&site.tree, "second.rs", "x");
	hands(&site, "one", ("--if-failed", "Look why."), "exit 0");
	is_over(&site);
	let told = over(&site);
	for (job, how, code) in [(1, "exit 1", &first), (2, "passed", &second)] {
		let row = row(&told, job);
		assert!(row.contains(how), "{row}");
		assert!(row.contains(&code[..7]), "{row}");
	}

	let site = Site::new();
	site.set(LET_GO);
	commit(&site.tree, "meanwhile.rs", "x");
	let changes = "echo y > meanwhile.rs; exit 1";
	hands(&site, "one", ("--then", "Mend it."), changes);
	is_over(&site);
	commit(&site.tree, "clean.rs", "x");
	hands(&site, "one", ("--then", "Mend that."), "exit 1");
	is_over(&site);
	let told = over(&site);
	let [changed, clean] = [row(&told, 1), row(&told, 2)];
	assert!(changed.contains("counts for no code"), "{changed}");
	assert!(!clean.contains("counts for no code"), "{clean}");
}

/// What a job ran on is only settled when its turn comes, and its row says so
/// where that is not what it was handed over with.
#[test]
fn a_row_says_what_became_of_the_code_while_the_job_waited_for_its_turn() {
	const NOT: &str = "that is not the code it was handed over with";
	let file = |site: &Site, text: &str| {
		fs::write(site.tree.join("first.rs"), text).expect("it is written");
	};
	type Act<'a> = &'a dyn Fn(&Site);
	let nothing: Act<'_> = &|_| {};
	let changes: Act<'_> = &|site| file(site, "changed");
	let adds: Act<'_> = &|site| {
		fs::write(site.tree.join("new.rs"), "x").expect("it is written");
	};
	let commits: Act<'_> = &|site| {
		commit(&site.tree, "second.rs", "x");
	};
	let takes_back: Act<'_> = &|site| file(site, "x");
	for (case, before, meanwhile, says) in [
		("nothing", nothing, nothing, None),
		(
			"a change",
			nothing,
			changes,
			Some("changes that were not committed"),
		),
		(
			"a new file",
			nothing,
			adds,
			Some("changes that were not committed"),
		),
		("a commit", nothing, commits, Some(", on ")),
		(
			"taken back",
			changes,
			takes_back,
			Some("everything committed"),
		),
		("changed still", changes, nothing, None),
	] {
		let site = Site::new();
		site.set(LET_GO);
		commit(&site.tree, "first.rs", "x");
		hands(&site, "one", ("--then", "Look."), WAITS);
		before(&site);
		let notes = site.home().join("handed.md");
		let notes = notes.to_str().expect("it is text");
		let words = [
			"run", "--alone", "--as", "full", "--piece", "W-01", "--then",
			notes, "--", "sh", "-c", "exit 1",
		];
		let (code, said) = foreman(&site, Some("one"), &words);
		assert_eq!(code, 0, "{case}: {said}");
		meanwhile(&site);
		job_ends(&site, 0);
		let told = over(&site);
		let row = told.lines().find(|it| it.starts_with("- Job 2: "));
		let row = row.unwrap_or_else(|| panic!("{case}: {told}"));
		assert_eq!(row.contains(NOT), says.is_some(), "{case}: {row}");
		assert!(says.is_none_or(|it| row.contains(it)), "{case}: {row}");
	}
}

/// Hands over job 1 once more, which runs already, with these notes.
fn hands_again(site: &Site, notes: &str) {
	let file = site.home().join("handed.md");
	fs::write(&file, notes).expect("it is written");
	let file = file.to_str().expect("it is text");
	let words = ["hand", "1", "--then", file];
	let (code, said) = foreman(site, Some("one"), &words);
	assert_eq!(code, 0, "{said}");
}

/// A job that was handed over twice is one job still: its notes are not said
/// to be those of itself.
#[test]
fn a_job_that_was_handed_over_twice_is_not_held_against_itself() {
	const NOTES: &str = "Mend the bound.";
	const MORE: &str = "Mend the bound.\nThen ask.";
	for (first, second) in [(NOTES, NOTES), (NOTES, MORE), (MORE, NOTES)] {
		let site = Site::new();
		site.set(LET_GO);
		hands(&site, "one", ("--then", first), WAITS);
		hands_again(&site, second);
		job_ends(&site, 0);
		let told = over(&site);
		let case = format!("{first:?}, {second:?}: {told}");
		assert_eq!(told.matches("\n- Job 1: ").count(), 1, "{case}");
		assert_eq!(told.matches("\nNotes on job ").count(), 1, "{case}");
		assert!(!told.contains("same notes"), "{case}");
	}
}

/// A job whose notes stand in those of another is said so once, also where it
/// was handed over twice.
#[test]
fn a_job_handed_over_twice_is_held_against_another_once() {
	let site = Site::new();
	site.set(LET_GO);
	hands(&site, "one", ("--then", "Mend the bound."), WAITS);
	hands_again(&site, "Mend the bound.");
	let more = "Mend the bound.\nThen ask.";
	hands(&site, "one", ("--then", more), "exit 0");
	job_ends(&site, 0);
	let told = over(&site);
	assert_eq!(told.matches("\nJob 1 has ").count(), 1, "{told}");
	assert_eq!(told.matches("same notes as job 2").count(), 1, "{told}");
}

/// Who reads the log in place of asking is not seen to have the result.
#[test]
fn who_lets_go_is_told_to_ask_for_the_result() {
	let site = Site::new();
	site.set(LET_GO);
	let words = ["run", "--as", "quick", "--piece", "W-01", "--"];
	let words = [&words[..], &["sleep", "2"]].concat();
	let (code, said) = foreman(&site, Some("one"), &words);
	assert_eq!(code, 75, "{said}");
	assert!(said.contains("foreman wait 1"), "{said}");
	assert!(said.contains("and not from its log"), "{said}");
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
	lets_go(&site, Some("a0-0000"));
	ends(&site, "a0", "Done.");
	job_ends(&site, 0);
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
	lets_go(&site, Some("a0-0000"));
	lets_go(&site, Some("one"));
	assert_eq!(over(&site), "", "build runs");
	ends(&site, "a0", "passed");
	job_ends(&site, 0);
	site.sql("UPDATE jobs SET ended_at = ended_at - 600000 WHERE id = 2");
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
		told.contains("Your job 2 of W-01 is over: quick checks, passed, "),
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
	lets_go(&site, Some("a0-0000"));
	let limits = json!([{"kind": "seven_day", "percentUsed": 95,
		"resetsAt": "2099-01-01T00:00:00Z"}]);
	site.ask("one", "tick", &json!({"limits": limits}))
		.expect("it is heard");
	ends(&site, "a0", "passed");
	job_ends(&site, 0);
	let told = over(&site);
	assert_eq!(site.file("args.a1"), "", "look is held up");
	assert!(told.contains("no notes on job 1: worker 1"), "{told}");
	assert!(told.contains("goes through its steps by itself"), "{told}");
}

/// The session ran it, so the worker that was on the piece is not to blame, its
/// report says nothing of it, and nobody else is to go on.
#[test]
fn a_job_that_the_session_ran_is_put_on_no_worker() {
	let site = Site::new();
	site.set(LET_GO);
	site.start().expect("it is started");
	leaves_a_job(&site, Some("one"));
	ends(&site, "a0", "Done.");
	let told = over(&site);
	assert!(told.starts_with("Your job 1 of W-01 is over: "), "{told}");
	assert!(!told.contains("Build it"), "{told}");
	assert!(!told.contains("go on yourself"), "{told}");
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
			lets_go(&site, Some(orders));
			ends(&site, "a0", "Done.");
			site.news("one");
			site.start().expect("another is started");
			job_ends(&site, 0);
		}
		assert_eq!(over(&site), "", "{orders}: it may ask");
		if orders != "one" {
			// It was over before its job, also by the times that are set here.
			site.said("a0", "Done.", 700);
		}
		long_after(&site);
		let told = over(&site);
		if orders == "one" {
			assert!(told.starts_with("Your job 1 of W-01"), "{told}");
		} else {
			assert!(told.contains("nobody waited for"), "{told}");
			assert!(told.contains("start no other agent"), "{told}");
		}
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
	lets_go(&site, Some("w0-0000"));
	works.kill().expect("it is ended");
	works.wait().expect("it is over");
	job_ends(&site, 0);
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
	lets_go(&site, Some("a0-0000"));
	site.does("a0", "failed");
	over(&site);
	job_ends(&site, 0);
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
	lets_go(&site, Some("a0-0000"));
	ends(&site, "a0", "Done.");
	job_ends(&site, 0);
	assert_eq!(foreman(&site, Some("a0-0000"), &["wait", "1"]).0, 0);
	let told = over(&site);
	assert!(told.contains("that nobody waited for"), "{told}");
}

/// Has W-01 have landed while its first step runs, whose worker ends after that
/// with these words, as Claude Code has it; and then a job fail which that one let
/// go of. `lands` has it land.
fn fails_after_landing(
	(words, state): (&str, &str),
	lands: impl Fn(&Site),
) -> Site {
	let site = Site::new();
	site.set(STEPS);
	go(&site);
	lets_go(&site, Some("a0-0000"));
	lands(&site);
	site.says("a0", words);
	site.does("a0", state);
	job_ends(&site, 1);
	site
}

/// Nothing looks at the steps of a piece that landed, so its last run may stand
/// open for good, as one of an older foreman does. That holds up no word of a
/// failure.
#[test]
fn a_piece_that_landed_is_in_nobodys_hand() {
	let site = fails_after_landing(("passed", "done"), |site| {
		site.sql(
			"UPDATE pieces SET landed_at = (SELECT MAX(asked_at) + 1
				FROM jobs), landed_commit = 'abcdef1234', is_told = 1",
		);
	});
	let told = over(&site);
	assert!(told.contains("exit 1"), "{told}");
	assert!(!told.contains("goes through its steps"), "{told}");
}

/// Its steps end as it lands, and the session hears how the worker ended that
/// was at the last, whose line still says that it did.
#[test]
fn a_piece_that_lands_ends_its_steps() {
	let ended = ("Shall I go on?\npassed", "blocked");
	let site = fails_after_landing(ended, |site| {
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
	let told = site.ask("one", "tick", &json!({})).expect("it looks");
	let told = told.to_string();
	assert!(told.contains("is done after"), "{told}");
	assert!(!told.contains("waits for the person"), "{told}");
	assert!(told.contains("exit 1"), "{told}");
}

/// All that the session is told at its next look, as one text.
fn told(site: &Site) -> String {
	let told = site.ask("one", "tick", &json!({})).expect("it looks");
	told.to_string()
}

/// Has the session note that W-01 landed.
fn lands(site: &Site) {
	let input = json!({"action": "landed", "piece": "W-01", "commit": "HEAD"});
	site.tool("one", "piece", &input).expect("it is kept");
}

/// The landing ends the run and says nothing of how the worker did. So the
/// worker's own end is told, whichever of the two was seen first, and once.
#[test]
fn a_step_that_a_landing_ended_keeps_no_report_back() {
	for is_seen_first in [true, false] {
		let site = Site::new();
		site.set(STEPS);
		go(&site);
		ends(&site, "a0", "I found a hole in it.\nfailed");
		if is_seen_first {
			// It looks at the workers, and not at the steps.
			site.tool("one", "state", &json!({})).expect("a page");
		}
		lands(&site);
		let all = told(&site) + &told(&site);
		assert_eq!(
			all.matches("I found a hole in it.").count(),
			1,
			"{is_seen_first}: {all}"
		);
		assert!(all.contains("is done after"), "{is_seen_first}: {all}");
	}
}

/// One look may see both, as where the session merged meanwhile: first that the
/// worker is over, and then that git has the branch.
#[test]
fn an_end_that_is_seen_with_the_landing_is_told() {
	let site = Site::new();
	site.set(STEPS);
	go(&site);
	let git = |at: &std::path::Path, words: &[&str]| {
		let ran = Command::new("git")
			.arg("-C")
			.arg(at)
			.args(["-c", "user.name=a", "-c", "user.email=a@b"])
			.args(["-c", "commit.gpgsign=false"])
			.args(words)
			.output()
			.expect("it runs");
		assert!(ran.status.success(), "{words:?}: {ran:?}");
		String::from_utf8_lossy(&ran.stdout).trim().to_owned()
	};
	fs::write(site.tree.join("new.txt"), "x").expect("it is written");
	git(&site.tree, &["add", "new.txt"]);
	git(&site.tree, &["commit", "-m", "new"]);
	site.tool("one", "state", &json!({})).expect("a page");
	let tip = git(&site.tree, &["rev-parse", "HEAD"]);
	git(&site.ground.root, &["merge", "--no-ff", "-m", "it", &tip]);
	ends(&site, "a0", "I found a hole in it.\nfailed");
	site.tool("one", "state", &json!({})).expect("a page");
	let all = told(&site) + &told(&site);
	assert_eq!(all.matches("I found a hole in it.").count(), 1, "{all}");
}

/// A status is said for a worker and not to it: it is still at the step that it
/// was given. What it is told by hand is something else.
#[test]
fn a_status_takes_no_worker_from_its_step() {
	for says in [false, true] {
		let site = Site::new();
		site.set(STEPS);
		go(&site);
		lands(&site);
		if says {
			let words = ["worker", "says", "1", "tidying up"];
			let (code, said) = foreman(&site, Some("a0-0000"), &words);
			assert_eq!(code, 0, "{said}");
		}
		site.says("a0", "Shall I go on?\npassed");
		site.does("a0", "blocked");
		let all = told(&site);
		assert!(all.contains("is done after"), "{says}: {all}");
		assert!(!all.contains("waits for the person"), "{says}: {all}");
	}
	// The same words from one that was told more by hand.
	let site = Site::new();
	site.set(STEPS);
	go(&site);
	site.tool("one", "piece", &json!({"action": "stop", "piece": "W-01"}))
		.expect("it is stopped");
	site.tell("See to the log.").expect("it is told");
	site.says("a0", "Shall I go on?\npassed");
	site.does("a0", "blocked");
	let all = told(&site);
	assert!(all.contains("waits for the person"), "{all}");
	// And from one that was given it only once it was done with the step.
	let site = Site::new();
	site.set(STEPS);
	go(&site);
	lands(&site);
	let said = site.tell("See to the log.").expect("it is kept");
	assert!(said.contains("once it is done"), "{said}");
	ends(&site, "a0", "passed");
	assert!(!told(&site).contains("is done after"));
	assert_eq!(site.file("told.a0"), "See to the log.");
	site.says("a0", "Shall I go on?\npassed");
	site.does("a0", "blocked");
	let all = told(&site);
	assert!(all.contains("waits for the person"), "{all}");
}

/// It ran again and says the same again: that is a report on the job, though no
/// word of it is new.
#[test]
fn a_report_in_the_same_words_is_a_new_one() {
	let site = Site::new();
	site.set(LET_GO);
	site.start().expect("it is started");
	ends(&site, "a0", "All checks pass.");
	site.news("one");
	site.tell("Run them again.").expect("it is told");
	lets_go(&site, Some("a0-0000"));
	ends(&site, "a0", "All checks pass.");
	job_ends(&site, 0);
	let told = over(&site);
	assert!(told.contains("foreman notes W-01 --agents"), "{told}");
	assert!(!told.contains("left no report"), "{told}");
}

/// Of a worker whose session nobody named, being on the piece says nothing of
/// who ran a job: another chat may have, or the session itself, or whoever does
/// not say who it is.
#[test]
fn a_job_is_put_on_nobody_where_it_is_not_certain() {
	for (orders, by) in [
		(Some("two"), "another session left it"),
		(Some("one"), "this session, or an agent of it, left it"),
		(None, "whoever ran it left it"),
	] {
		let site = Site::new();
		site.set(LET_GO);
		let (mut works, words) = watched();
		let (code, said) = foreman(&site, Some("one"), &as_words(&words));
		assert_eq!(code, 0, "{said}");
		// foreman knows it as a chat by that.
		site.tool("two", "state", &json!({})).expect("a page");
		leaves_a_job(&site, orders);
		works.kill().expect("it is ended");
		works.wait().expect("it is over");
		let told = over(&site);
		assert!(told.contains(by), "{orders:?}: {told}");
		assert!(!told.contains("Watched"), "{orders:?}: {told}");
	}
}

/// A process, and the words that have it watched as a worker on W-01 whose
/// session is not named.
fn watched() -> (Child, Vec<String>) {
	// Where a test fails it goes on, and is not to hold up who reads the output.
	let works = Command::new("sleep")
		.arg("600")
		.stdin(Stdio::null())
		.stdout(Stdio::null())
		.stderr(Stdio::null())
		.spawn()
		.expect("it runs");
	let pid = works.id().to_string();
	let words = ["worker", "add", "--pid", &pid, "--piece", "W-01"];
	let words = [&words[..], &["--name", "Watched"]].concat();
	(works, words.into_iter().map(str::to_owned).collect())
}

/// The same words, as a command takes them.
fn as_words(words: &[String]) -> Vec<&str> {
	words.iter().map(String::as_str).collect()
}

/// An agent of the chat left the job and is over. The worker that is on the
/// piece beside it may want the result all the same, and has the time to ask.
#[test]
fn a_worker_may_wait_for_the_job_of_an_agent() {
	let site = Site::new();
	site.set(LET_GO);
	has_an_agent(&site);
	lets_go(&site, Some("one"));
	site.sql(
		"UPDATE agents SET ended_at = (SELECT MAX(asked_at) + 1 FROM jobs)",
	);
	job_ends(&site, 0);
	let (mut works, words) = watched();
	let (code, said) = foreman(&site, Some("one"), &as_words(&words));
	assert_eq!(code, 0, "{said}");
	let at_once = over(&site);
	site.sql("UPDATE agents SET ended_at = ended_at - 600000");
	long_after(&site);
	let told = over(&site);
	works.kill().expect("it is ended");
	works.wait().expect("it is over");
	assert_eq!(at_once, "", "the worker may ask");
	assert!(told.contains("On the piece then: Mend it."), "{told}");
}

/// Two steps by agents, where the first mends what the second finds.
const MENDED: &str = "on = true
[workflows.code]
steps = [\"build\", \"look\"]
[steps.build]
run = \"worker-120k\"
[steps.look]
run = \"my-reviewer\"
if_failed = \"build\"
";

/// What the worker of a step found.
const HOLE: &str = "I found a hole in it.\nfailed";

/// How often all that the session was told has that.
fn holes(told: &str) -> usize {
	told.matches("I found a hole in it.").count()
}

/// W-01 at its second step, whose worker found a hole. Nobody looked yet.
fn finds_a_hole() -> Site {
	let site = Site::new();
	site.set(MENDED);
	go(&site);
	ends(&site, "a0", "passed");
	told(&site);
	assert!(site.file("args.a1").contains("the step look of it"));
	ends(&site, "a1", HOLE);
	site
}

/// Has the week's limit be as good as reached, so that no worker is started.
fn is_near_a_limit(site: &Site) {
	let limits = json!([{"kind": "seven_day", "percentUsed": 95,
		"resetsAt": "2099-01-01T00:00:00Z"}]);
	site.ask("one", "tick", &json!({"limits": limits}))
		.expect("it is heard");
}

/// Has the session do that with W-01.
fn does(site: &Site, action: &str) {
	let input = json!({"action": action, "piece": "W-01", "why": "enough",
		"commit": "HEAD"});
	site.tool("one", "piece", &input).expect("it is done");
}

/// What foreman's view does at each look: it reads how a step went, and the
/// session hears nothing by that. `then` is what the person does in it.
fn views(
	site: &Site,
	then: impl Fn(&mut foreman::store::Store, (&std::path::Path, &str)),
) {
	let mut store = site.ground.store();
	let (home, root) = (site.home(), site.ground.root.display().to_string());
	let at = (&*home, &*root);
	let now = foreman::text::Moment::now();
	foreman::worker::look(&mut store, at, now).expect("it looks");
	foreman::flow::tend(&mut store, at, now).expect("it tends");
	then(&mut store, at);
}

/// The view read how the step went and stopped there, and the piece is finished
/// before the session looks: no step tells it any more.
#[test]
fn an_end_that_the_view_read_is_told_after_the_landing() {
	for action in ["landed", "drop"] {
		let site = Site::new();
		site.set(STEPS);
		go(&site);
		ends(&site, "a0", HOLE);
		views(&site, |_, _| ());
		does(&site, action);
		let all = told(&site) + &told(&site);
		assert_eq!(holes(&all), 1, "{action}: {all}");
	}
}

/// What a step found is not mended yet, as at a limit or while that is at work,
/// and the piece goes no further by itself: then the session hears of it.
#[test]
fn what_was_not_mended_is_told_where_the_steps_end() {
	for is_held in [true, false] {
		for action in ["landed", "drop", "stop"] {
			let site = finds_a_hole();
			if is_held {
				is_near_a_limit(&site);
			}
			let before = told(&site) + &told(&site);
			assert_eq!(holes(&before), 0, "{is_held} {action}: {before}");
			let mends = site.file("args.a2");
			assert_eq!(mends.contains("I found a hole"), !is_held, "{mends}");
			does(&site, action);
			if !is_held && action != "stop" {
				ends(&site, "a2", "passed");
			}
			let all = told(&site) + &told(&site);
			assert_eq!(holes(&all), 1, "{is_held} {action}: {all}");
			// One that passed has nothing to say.
			assert!(!all.contains("The worker 1 "), "{action}: {all}");
		}
	}
}

/// Three steps by agents, where the first mends what the second finds.
const PAST: &str = "on = true
[workflows.code]
steps = [\"build\", \"look\", \"last\"]
[steps.build]
run = \"worker-120k\"
[steps.look]
run = \"my-reviewer\"
if_failed = \"build\"
[steps.last]
run = \"my-reviewer\"
";

/// The same, where nobody mends it.
fn unmended() -> String {
	PAST.replace("if_failed = \"build\"\n", "")
}

/// W-01 with these settings at its second step, whose worker ended so.
fn looked(settings: &str, words: &str) -> Site {
	let site = Site::new();
	site.set(settings);
	go(&site);
	ends(&site, "a0", "passed");
	told(&site);
	ends(&site, "a1", words);
	site
}

/// Has the session have W-01 go on from a step, and gives what it is told by
/// that.
fn goes_on_from(site: &Site, step: &str) -> String {
	let input = json!({"action": "go_on", "piece": "W-01", "step": step});
	site.tool("one", "piece", &input).expect("it goes on")
}

/// Has each step that is begun from this worker on pass, and the piece land, and
/// gives all that the session was told.
fn passes_from(site: &Site, first: usize) -> String {
	let mut all = told(site);
	for id in first.. {
		let id = format!("a{id}");
		if site.file(&format!("args.{id}")).is_empty() {
			break;
		}
		ends(site, &id, "passed");
		all += &told(site);
	}
	assert!(all.contains("ready to merge"), "{all}");
	lands(site);
	all + &told(site) + &told(site)
}

/// Once the piece goes on past a step, its steps say no more of it than that it
/// was left out. What it found stands in the answer to who had it go on, whether
/// the steps had read it, were having it mended or had failed to. Where the step
/// itself is done again, its worker's end is told as any other.
#[test]
fn what_a_step_found_is_told_where_the_piece_goes_on_past_it() {
	let no_word = "I found a hole in it.";
	for (words, from, is_read) in [
		(HOLE, "last", true),
		(HOLE, "last", false),
		(no_word, "last", true),
		(HOLE, "look", false),
		(HOLE, "build", true),
	] {
		let site = looked(&unmended(), words);
		if is_read {
			views(&site, |_, _| ());
		} else {
			does(&site, "stop");
		}
		let said = goes_on_from(&site, from);
		let all = said.clone() + &passes_from(&site, 2);
		let case = format!("{words:?} {from} {is_read}: {all}");
		assert_eq!(holes(&said), usize::from(from == "last"), "{case}");
		assert_eq!(holes(&all), 1, "{case}");
		let mark = if from == "last" {
			"– look"
		} else {
			"✓ look"
		};
		let marks = format!("(✓ build  {mark}  ✓ last)");
		assert!(all.contains(&marks), "{case}");
	}
	for is_over in [true, false] {
		let site = looked(PAST, HOLE);
		assert_eq!(holes(&told(&site)), 0, "it is being mended");
		if is_over {
			ends(&site, "a2", "I could not mend it.\nfailed");
			views(&site, |_, _| ());
		} else {
			does(&site, "stop");
		}
		let said = goes_on_from(&site, "last");
		assert_eq!(holes(&said), 1, "{is_over}: {said}");
		let all = said + &passes_from(&site, 3);
		assert_eq!(holes(&all), 1, "{is_over}: {all}");
		let mends = all.matches("I could not mend it.").count();
		assert_eq!(mends, usize::from(is_over), "{all}");
	}
}

/// What the session heard as the steps stopped is not told again because they go
/// on past it.
#[test]
fn what_was_heard_is_not_told_again_where_the_piece_goes_on_past_it() {
	let site = looked(&unmended(), HOLE);
	let first = told(&site);
	assert_eq!(holes(&first), 1, "{first}");
	let all = goes_on_from(&site, "last") + &passes_from(&site, 2);
	assert_eq!(holes(&all), 0, "{all}");
}

/// Four steps by agents, where nobody mends anything.
const REDONE: &str = "on = true
[workflows.code]
steps = [\"build\", \"look\", \"more\", \"final\"]
[steps.build]
run = \"worker-120k\"
[steps.look]
run = \"my-reviewer\"
[steps.more]
run = \"my-reviewer\"
[steps.final]
run = \"my-reviewer\"
";

/// A step that passed is done again, since the one after it changed the code.
/// What it finds then is told where it is passed over, also where a limit cut it
/// off; that it passed before says nothing.
#[test]
fn what_a_step_found_when_it_was_done_again_is_told_too() {
	for (words, is_limit) in
		[(HOLE, false), ("I found a hole in it. And the", true)]
	{
		let site = Site::new();
		site.set(REDONE);
		go(&site);
		ends(&site, "a0", "passed");
		told(&site);
		ends(&site, "a1", "passed");
		told(&site);
		commit(&site.tree, "more.txt", "changed");
		ends(&site, "a2", "passed");
		told(&site);
		assert!(site.file("args.a3").contains("the step look of it"));
		if is_limit {
			is_near_a_limit(&site);
		}
		ends(&site, "a3", words);
		views(&site, |_, _| ());
		if is_limit {
			// It waits, and is not stopped yet.
			does(&site, "stop");
		}
		let said = goes_on_from(&site, "final");
		assert_eq!(holes(&said), 1, "{is_limit}: {said}");
		let all = told(&site) + &told(&site);
		assert_eq!(holes(&all), 0, "{is_limit}: {all}");
	}
}

/// What was mended and passed since is nobody's to hear, though the step is
/// passed over on other code.
#[test]
fn what_was_mended_is_not_told_where_it_is_passed_over() {
	let site = Site::new();
	site.set(
		&REDONE
			.replace("[steps.look]\n", "[steps.look]\nif_failed = \"build\"\n"),
	);
	go(&site);
	for (id, words) in [
		("a0", "passed"),
		("a1", HOLE),
		("a2", "passed"),
		("a3", "passed"),
	] {
		ends(&site, id, words);
		told(&site);
	}
	assert!(site.file("args.a4").contains("the step more of it"));
	commit(&site.tree, "more.txt", "changed");
	does(&site, "stop");
	let said = goes_on_from(&site, "final");
	assert!(!said.contains("look ("), "{said}");
	let all = said + &passes_from(&site, 5);
	assert_eq!(holes(&all), 0, "{all}");
}

/// A record of adversarial-review with one review of the piece's branch that
/// began now.
fn reviewed(site: &Site, open: usize, concluded: &str) {
	let at = jiff::Timestamp::now().as_millisecond();
	let findings =
		json!({"open": open, "fixed": 0, "deferred": 0, "invalid": 0});
	let review = json!({"id": "r1", "worktree": site.tree, "branch": "retry",
		"tree": null, "since": null, "pair": null, "state": "complete",
		"conclusion": concluded, "findings": findings, "model": null,
		"cost_usd": null, "began_at": at});
	let all = json!({"format": 1, "reviews": [review]});
	site.plugin("adversarial-review", &all);
}

/// The worker of a review says that it passed, for it recorded the review. What
/// that left open is told too, by whichever message comes: the answer to who
/// goes on past it, or the one on the worker.
#[test]
fn what_a_review_left_open_is_told_with_its_workers_words() {
	for is_mended in [false, true] {
		let site = Site::new();
		let settings = if is_mended {
			PAST.to_owned()
		} else {
			unmended()
		};
		site.set(&settings.replace("look", "review"));
		go(&site);
		ends(&site, "a0", "passed");
		told(&site);
		reviewed(&site, 3, "not yet");
		ends(&site, "a1", "The review is recorded.\npassed");
		views(&site, |_, _| ());
		let before = if is_mended {
			// It is being mended, and nobody will judge that.
			does(&site, "stop");
			told(&site)
		} else {
			String::new()
		};
		let said = goes_on_from(&site, "last");
		let found = "left 3 findings open";
		assert_eq!(before.contains(found), is_mended, "{before}");
		assert_eq!(said.contains(found), !is_mended, "{said}");
		let all = told(&site) + &told(&site);
		assert!(!all.contains(found), "{all}");
	}
}

/// Somebody stopped the steps and was cut off before the step's worker was seen
/// to: whoever has the piece go on ends that first, and hears what it found.
#[test]
fn a_stop_that_was_not_finished_loses_no_finding() {
	for is_over in [true, false] {
		let site = looked(&unmended(), HOLE);
		if !is_over {
			site.does("a1", "working");
		}
		let mut store = site.ground.store();
		let root = site.ground.root.display().to_string();
		let now = foreman::text::Moment::now();
		let piece = foreman::piece::PieceId(1);
		let write = store.write().expect("it is its turn");
		foreman::flow::stop(&write, &root, piece, "enough", true, now)
			.expect("they go");
		write.commit().expect("it is kept");
		drop(store);
		let said = goes_on_from(&site, "last");
		assert_eq!(holes(&said), usize::from(is_over), "{said}");
		assert_eq!(site.file("calls").contains("stop a1"), !is_over);
		let all = told(&site) + &told(&site);
		assert_eq!(holes(&all), 0, "{all}");
		assert!(site.file("args.a2").contains("the step last of it"));
	}
}

/// The next step cannot begin, which is said in place of the answer: what was
/// found is not to be lost with it.
#[test]
fn what_was_found_is_told_where_the_next_step_cannot_begin() {
	let site = looked(&unmended(), HOLE);
	views(&site, |_, _| ());
	fs::write(site.claude().join("refuses"), "").expect("it is written");
	let input = json!({"action": "go_on", "piece": "W-01", "step": "last"});
	let why = site.tool("one", "piece", &input).expect_err("it cannot");
	assert!(why.contains("last could not begin"), "{why}");
	assert_eq!(holes(&why), 1, "{why}");
}

/// A step that a limit cut off is done anew, and nobody has to hear of it. Where
/// the piece goes on past it, it is not.
#[test]
fn a_step_that_a_limit_cut_off_is_told_where_it_is_passed_over() {
	for (from, count) in [("last", 1), ("look", 0)] {
		let site = Site::new();
		site.set(&unmended());
		go(&site);
		ends(&site, "a0", "passed");
		told(&site);
		is_near_a_limit(&site);
		ends(&site, "a1", "UNIQUE limit.");
		let first = told(&site);
		assert!(!first.contains("UNIQUE limit."), "{first}");
		assert!(site.file("args.a2").is_empty(), "it waits");
		does(&site, "stop");
		let limits = json!([{"kind": "seven_day", "percentUsed": 5,
			"resetsAt": "2099-02-01T00:00:00Z"}]);
		let said = goes_on_from(&site, from);
		let first = site.ask("one", "tick", &json!({"limits": limits}));
		let first = said + &first.expect("it is heard").to_string();
		let all = first + &passes_from(&site, 2);
		assert_eq!(all.matches("UNIQUE limit.").count(), count, "{all}");
	}
}

/// The steps are stopped before they read how the last one went, which a look
/// may have seen or not. Going on at once takes nothing back.
#[test]
fn a_stop_before_the_end_was_read_loses_no_report() {
	for (is_seen, goes_on) in [(true, false), (false, false), (true, true)] {
		let site = Site::new();
		site.set(STEPS);
		go(&site);
		ends(&site, "a0", HOLE);
		if is_seen {
			site.tool("one", "state", &json!({})).expect("a page");
		}
		does(&site, "stop");
		if goes_on {
			does(&site, "go_on");
		}
		let all = told(&site) + &told(&site);
		assert_eq!(holes(&all), 1, "{is_seen} {goes_on}: {all}");
	}
}

/// Of a stop by the person the session has one message, which has it all.
#[test]
fn a_stop_by_the_person_gives_the_report_too() {
	let site = Site::new();
	site.set(STEPS);
	go(&site);
	let now = foreman::text::Moment::now();
	views(&site, |store, at| {
		// It ends just after the steps were looked at.
		ends(&site, "a0", HOLE);
		let piece = foreman::piece::PieceId(1);
		let write = store.write().expect("it is its turn");
		foreman::flow::stop(&write, at.1, piece, "enough", true, now)
			.expect("they go");
		write.commit().expect("it is kept");
		foreman::flow::stop_running(store, at, piece, now).expect("it ends");
	});
	let first = told(&site);
	assert!(first.contains("does not go on by itself"), "{first}");
	let all = first + &told(&site);
	assert_eq!(holes(&all), 1, "{all}");
}

/// foreman 0.14.1 left the last run of a piece that landed open for good.
#[test]
fn a_piece_that_an_older_foreman_landed_keeps_no_report_back() {
	let site = Site::new();
	site.set(STEPS);
	go(&site);
	site.sql(
		"UPDATE pieces SET landed_at = 1, landed_commit = 'abcdef1234',
			is_told = 1;
		 UPDATE workers SET tasked_at = NULL;",
	);
	ends(&site, "a0", HOLE);
	let all = told(&site) + &told(&site);
	assert_eq!(holes(&all), 1, "{all}");
}

/// A text that foreman could not hand over gave the worker nothing to do: it is
/// still at the step that it was given, and has ended as it says.
#[test]
fn a_text_that_did_not_arrive_takes_no_worker_from_its_step() {
	for state in ["blocked", "working"] {
		let site = Site::new();
		site.set(STEPS);
		go(&site);
		lands(&site);
		site.tell("See to the log.").expect("it is kept");
		is_near_a_limit(&site);
		site.says("a0", "Shall I go on?\npassed");
		site.is_idle("a0");
		site.does("a0", state);
		let all = told(&site) + &told(&site) + &told(&site);
		assert_eq!(all.matches("is done after").count(), 1, "{state}: {all}");
		assert!(all.contains("See to the log."), "{state}: {all}");
		assert!(!all.contains("waits for the person"), "{state}: {all}");
	}
}

/// The reports that are kept on W-01.
fn kept(site: &Site) -> String {
	let (code, page) = foreman(site, None, &["notes", "W-01", "--agents"]);
	assert_eq!(code, 0, "{page}");
	page
}

/// Whoever told it more was cut off. Where that never reached it, its old words
/// are no second report; where it was at work with it, the same words are one.
#[test]
fn a_report_is_kept_again_only_after_more_work() {
	for (slow, count) in [("slow.stop", 1), ("slow.--resume", 2)] {
		let site = Site::new();
		site.start().expect("it is started");
		ends(&site, "a0", "UNIQUE report.");
		told(&site);
		fs::write(site.claude().join(slow), "2").expect("it is written");
		let input = json!({"action": "tell", "worker": 1, "task": "More."});
		site.cut_off("tool", &json!({"tool": "worker", "input": input}));
		if count == 2 {
			site.waits_for("told.a0");
		}
		site.waits_long_enough();
		told(&site);
		ends(&site, "a0", "UNIQUE report.");
		told(&site);
		let page = kept(&site);
		let is = page.matches("UNIQUE report.").count();
		assert_eq!(is, count, "{slow}: {page}");
	}
}

/// What a worker reported before it got a text that was kept for it stays on
/// the piece, and the message on its end says so, also of a step's.
#[test]
fn a_report_before_a_kept_text_is_not_lost() {
	for is_step in [false, true] {
		let site = Site::new();
		if is_step {
			site.set(STEPS);
			go(&site);
			lands(&site);
		} else {
			site.start().expect("it is started");
		}
		site.tell("Then do more.").expect("it is kept");
		ends(&site, "a0", "UNIQUE report.");
		let first = told(&site);
		assert!(!first.contains("is done after"), "{is_step}: {first}");
		assert_eq!(site.file("told.a0"), "Then do more.");
		assert!(kept(&site).contains("UNIQUE report."));
		ends(&site, "a0", "Second.");
		let all = told(&site);
		assert!(all.contains("Second."), "{is_step}: {all}");
		assert!(
			all.contains("before is kept: foreman notes W-01 --agents"),
			"{is_step}: {all}"
		);
	}
	// One that has reported once has nothing before that, and a text that does
	// not reach it makes no second report.
	let site = Site::new();
	site.start().expect("it is started");
	site.tell("Then do more.").expect("it is kept");
	is_near_a_limit(&site);
	ends(&site, "a0", "UNIQUE report.");
	let all = told(&site) + &told(&site);
	assert!(all.contains("is done after"), "{all}");
	assert!(!all.contains("before is kept"), "{all}");
	assert_eq!(kept(&site).matches("UNIQUE report.").count(), 1);
}

/// Has the session tell the first worker more, which Claude Code does not take.
fn is_refused(site: &Site) {
	// It has a process again, so Claude Code would start a copy.
	fs::write(site.claude().join("slow.--resume"), "2").expect("it is written");
	thread::scope(|scope| {
		let first = scope.spawn(|| site.tell("More."));
		site.waits_for("under-way");
		fs::write(site.claude().join("there.a0"), "").expect("it is there");
		first.join().expect("it ran").expect_err("it did not go on");
	});
}

/// Telling it more before the session heard how it ended, which fails, is no
/// word of that end.
#[test]
fn a_telling_that_failed_keeps_no_end_back() {
	let site = Site::new();
	site.start().expect("it is started");
	ends(&site, "a0", "UNIQUE report.");
	site.tool("one", "state", &json!({})).expect("a page");
	is_refused(&site);
	let all = told(&site) + &told(&site);
	assert_eq!(all.matches("UNIQUE report.").count(), 1, "{all}");
}

/// The person stopped it, and the session told it more before it heard of that,
/// which failed: what it hears then still says who stopped it.
#[test]
fn a_telling_that_failed_keeps_who_stopped_it() {
	let site = Site::new();
	site.start().expect("it is started");
	site.says("a0", "UNIQUE report.");
	views(&site, |store, at| {
		let now = foreman::text::Moment::now();
		foreman::worker::own::stop(store, at, 1, None, now)
			.expect("it is stopped");
	});
	is_refused(&site);
	let all = told(&site) + &told(&site);
	assert_eq!(all.matches("the person stopped it").count(), 1, "{all}");
	assert_eq!(all.matches("UNIQUE report.").count(), 1, "{all}");
}

/// Whoever told it more after its step was cut off. It has new words since, so
/// what it asks in them is the person's, whatever its last line is. Where the
/// text never reached it, its old words still say how its step went. A status
/// that it notes itself changes nothing of that.
#[test]
fn a_question_after_a_text_by_hand_is_no_end_of_a_step() {
	for (is_reached, notes) in [(true, false), (true, true), (false, false)] {
		let site = Site::new();
		site.set(STEPS);
		go(&site);
		site.says("a0", "Shall I go on?\npassed");
		does(&site, "stop");
		told(&site);
		let slow = if is_reached {
			"slow.--resume"
		} else {
			"slow.stop"
		};
		fs::write(site.claude().join(slow), "2").expect("it is written");
		let input = json!({"action": "tell", "worker": 1, "task": "More."});
		site.cut_off("tool", &json!({"tool": "worker", "input": input}));
		if is_reached {
			site.waits_for("told.a0");
			if notes {
				let words = ["worker", "says", "1", "reading the log"];
				let (code, said) = foreman(&site, Some("a0-0000"), &words);
				assert_eq!(code, 0, "{said}");
			}
			site.says("a0", "May I delete the old log?\npassed");
		}
		site.does("a0", "blocked");
		site.waits_long_enough();
		let all = told(&site) + &told(&site);
		let waits = all.matches("waits for the person").count();
		assert_eq!(waits, usize::from(is_reached), "{all}");
		let is_done = all.contains("is done after");
		assert_eq!(is_done, !is_reached, "{all}");
	}
}

/// Another chat ordered the job, as the record has it. Then no agent of this one
/// left it, nor this session itself, though they alone were on the piece.
#[test]
fn a_job_of_another_chat_is_put_on_no_agent() {
	for (orders, by) in [
		(Some("two"), "another session left it"),
		(None, "whoever ran it left it"),
	] {
		for has_agent in [true, false] {
			let site = Site::new();
			site.set(LET_GO);
			if has_agent {
				site.sql(
					"INSERT INTO agents (id, project, session, piece, title,
						task, began_at, seen_at)
					 SELECT 'g1', project, 'one', 1, 'Mend it', 'x', 1, 1
						FROM pieces",
				);
			}
			site.tool("two", "state", &json!({})).expect("a page");
			leaves_a_job(&site, orders);
			// Its agent is still at work, which has nothing to do with this.
			long_after(&site);
			let told = over(&site);
			assert!(told.contains(by), "{orders:?} {has_agent}: {told}");
			assert!(!told.contains("Mend it left"), "{orders:?}: {told}");
			assert!(!told.contains("the session left"), "{orders:?}: {told}");
		}
	}
}

/// All that the session is told at its next look, of jobs and of anything else,
/// and has then.
fn hears(site: &Site) -> Vec<String> {
	let told = site.ask("one", "tick", &json!({})).expect("it looks");
	let mut all: Vec<String> = Vec::new();
	for one in told["over"].as_array().into_iter().flatten() {
		all.push(one["text"].as_str().expect("it is text").to_owned());
		site.ask("one", "told", &json!({"ids": one["ids"]}))
			.expect("it is noted");
	}
	let news = told["news"].as_array().into_iter().flatten();
	all.extend(news.filter_map(Value::as_str).map(str::to_owned));
	all
}

/// Whoever let go of a job, the person stopped it in the view, and the session
/// has one message that says so. Where the one that ran it has reported since,
/// that is the short one.
#[test]
fn a_job_that_the_person_stopped_is_told_of_once() {
	for (by, words) in [
		("one", "Your job 1 of W-01 is over"),
		("two", "A job of W-01 is over that nobody waited for"),
		("a0-0000", "The person stopped a job"),
	] {
		let site = Site::new();
		site.set(LET_GO);
		if by == "a0-0000" {
			site.start().expect("it is started");
		}
		lets_go(&site, Some(by));
		site.sql("UPDATE jobs SET stop_asked_at = 1");
		is_over(&site);
		if by == "a0-0000" {
			ends(&site, "a0", "It was stopped.");
		}
		let all: Vec<String> = (0..4).flat_map(|_| hears(&site)).collect();
		let of_it =
			|it: &&String| it.contains("The person") || it.contains("job");
		let its: Vec<&String> = all.iter().filter(of_it).collect();
		assert_eq!(its.len(), 1, "{by}: {all:?}");
		assert!(its[0].contains(words), "{by}: {its:?}");
		assert!(its[0].contains("person"), "{by}: {its:?}");
	}
}

/// A message that did not arrive is given again, and no other in its place.
#[test]
fn a_stop_by_the_person_is_told_until_it_is_heard() {
	let site = Site::new();
	site.set(LET_GO);
	lets_go(&site, Some("one"));
	site.sql("UPDATE jobs SET stop_asked_at = 1");
	is_over(&site);
	for _ in 0..2 {
		let told = told(&site);
		assert!(told.contains("stopped by the person"), "{told}");
		assert!(!told.contains("The person stopped a job"), "{told}");
	}
	assert_eq!(hears(&site).len(), 1);
	assert_eq!(hears(&site), Vec::<String>::new());
}

/// The worker of a review is over, and its steps end before they read that, or
/// it ends after them: what the review left open is told with the worker's words
/// all the same, or in the answer to who goes on past it.
#[test]
fn what_a_review_left_open_is_told_though_no_step_read_it() {
	for (is_first, action) in [
		(true, "stop"),
		(true, "landed"),
		(true, "drop"),
		(false, "landed"),
		(true, "go_on"),
	] {
		let site = Site::new();
		site.set(&unmended().replace("look", "review"));
		go(&site);
		ends(&site, "a0", "passed");
		told(&site);
		reviewed(&site, 3, "not yet");
		let words = "The review is recorded.\npassed";
		if is_first {
			ends(&site, "a1", words);
		}
		let case = format!("{is_first} {action}");
		let mut all = Vec::new();
		if action == "go_on" {
			does(&site, "stop");
			all.push(goes_on_from(&site, "last"));
		} else {
			does(&site, action);
		}
		if !is_first {
			ends(&site, "a1", words);
		}
		all.extend((0..4).flat_map(|_| hears(&site)));
		let text = all.join("\n");
		let open = text.matches("left 3 findings open").count();
		assert_eq!(open, 1, "{case}: {text}");
		let said = text.matches("The review is recorded.").count();
		assert_eq!(said, 1, "{case}: {text}");
		if action != "go_on" {
			let words = "Its step review: 3 findings to judge";
			assert!(text.contains(words), "{case}: {text}");
		}
	}
}

/// Of a review that left nothing open nothing is added, whenever the steps ended.
#[test]
fn a_review_with_nothing_open_adds_nothing_to_its_workers_words() {
	let site = Site::new();
	site.set(&unmended().replace("look", "review"));
	go(&site);
	ends(&site, "a0", "passed");
	told(&site);
	reviewed(&site, 0, "ready");
	ends(&site, "a1", "The review is recorded.\npassed");
	lands(&site);
	let all = (0..3).flat_map(|_| hears(&site)).collect::<String>();
	assert!(all.contains("The review is recorded."), "{all}");
	assert!(!all.contains("Its step review"), "{all}");
}
