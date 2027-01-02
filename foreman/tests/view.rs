//! The built program's view, in a terminal of the test's own. The person's
//! home folder is one of the test's too, so that no settings of theirs count.

// Windows' own terminal has to be asked for in other ways, and is tried by
// hand.
#![cfg(unix)]

mod common;
#[path = "common/shown.rs"]
mod shown;

use std::{
	env, fs,
	os::unix::fs::PermissionsExt,
	path::{Path, PathBuf},
	thread,
	time::{Duration, Instant},
};

use common::{Ground, commit, git};
use foreman::ask;
use portable_pty::PtySize;
use serde_json::{Value, json};
use shown::Shown;

/// A project with work in every lane, as an orchestrating session has it.
struct Project {
	/// The project, and the home beside it.
	ground: Ground,
}

impl Project {
	/// One without any work.
	fn new() -> Self {
		let project = Self {
			ground: Ground::new(),
		};
		fs::create_dir_all(project.home().join(".claude")).expect("made");
		project
	}

	/// The person's folder.
	fn home(&self) -> PathBuf {
		self.ground.folder.join("home")
	}

	/// Asks something as a session.
	fn ask(&self, session: &str, what: &str, more: &Value) -> Value {
		let mut given = json!({"session": session, "folder": self.ground.root,
			"tokens": 358_000, "window": 1_000_000});
		for (key, value) in more.as_object().expect("an object") {
			given[key] = value.clone();
		}
		ask::answer(&self.home(), what, &given).expect("it is done")
	}

	/// Calls one of Claude's tools.
	fn tool(&self, tool: &str, input: Value) -> String {
		let call = json!({"tool": tool, "input": input});
		let said = self.ask("one", "tool", &call);
		said["text"].as_str().expect("it is text").to_owned()
	}

	/// The state page for a session whose plugin gives these sizes with the ask.
	fn page_with(&self, sizes: &Value) -> String {
		let call = json!({"tool": "state", "input": {}, "sizes": sizes});
		let said = self.ask("one", "tool", &call);
		said["text"].as_str().expect("it is text").to_owned()
	}

	/// What a session is told at a look, but for the one question on what landed.
	fn news(&self, session: &str) -> String {
		let all = self.ask(session, "tick", &json!({}))["news"].take();
		let mut all: Vec<String> = serde_json::from_value(all).expect("texts");
		all.retain(|it| !it.starts_with("Landed: "));
		all.join("\n")
	}

	/// Starts a piece on a worktree of its own with some commits.
	fn piece(&self, name: &str, branch: &str, commits: usize) -> PathBuf {
		let tree = self.ground.worktree(branch);
		self.tool(
			"piece",
			json!({"action": "start", "name": name,
			"worktree": tree}),
		);
		for at in 0..commits {
			commit(&tree, &format!("{branch}{at}.txt"), "x");
		}
		tree
	}

	/// Brings a branch into the main one.
	fn merge(&self, branch: &str) {
		let asked = ["merge", "-q", "--no-ff", "-m", "bring", branch];
		git(&self.ground.root, &asked);
	}

	/// One with work: two pieces under way, one committed, two landed, and a
	/// question.
	fn at_work() -> Self {
		let project = Self::new();
		project.piece("Login limits", "login", 3);
		project.piece("Guest checkout", "guest", 5);
		project.merge("login");
		project.merge("guest");
		project.tool("state", json!({}));
		project.piece("Order totals", "totals", 4);
		let refund = project.piece("Refund window", "refund", 3);
		project.piece("Search index", "search", 1);
		fs::write(refund.join("half.txt"), "half").expect("it is written");
		project.tool(
			"piece",
			json!({"action": "change", "piece": "W-04",
			"waits_for": ["D-7KQ2"], "tickets": ["ha-212"],
			"read": ["docs/refunds-brief.md"],
			"leave_out": {"review": "only words"}}),
		);
		project.tool(
			"follow_up",
			json!({"action": "add", "piece": "W-04",
			"what": "close ha-212", "when": {"lands": "W-04"}}),
		);
		project.ask(
			"one",
			"agents",
			&json!({"told": [
				{"what": "began", "id": "a1", "title": "Fix 3 findings",
					"task": "W-04", "model": "claude-opus-5-6"},
				{"what": "began", "id": "a2", "title": "Write it", "task": "W-05",
					"model": "opus"},
				{"what": "sizes", "sizes": [
					{"id": "a1", "tokens": 144_000, "window": 200_000}]},
			]}),
		);
		project.ledger();
		project
	}

	/// Puts a stand-in for the ledger's program there: it prints a question,
	/// and for a view a line that it was opened. The ledger beside it has a form
	/// that only that program knows.
	fn ledger(&self) {
		let folder = self.home().join(".claude/ledger-pane/bin");
		fs::create_dir_all(&folder).expect("it is made");
		common::ledger_of_other_form(&self.home());
		let ago = foreman::text::Moment::now().0 - 2 * 3_600_000;
		let ago = jiff::Timestamp::from_millisecond(ago).expect("a time");
		let answer = json!({"format": 1,
			"open": {"decisions": 4, "beads": 12, "tickets": 1},
 "tickets": [
				{"name": "ps-a41", "title": "Close the old endpoint",
					"status": "in_progress", "is_bead": true},
				{"name": "ps-b01", "title": "Say it in the help",
					"status": "open", "is_bead": true},
				{"name": "ps-b02", "title": "Bead 2", "status": "open",
					"is_bead": true},
				{"name": "ps-b03", "title": "Bead 3", "status": "open",
					"is_bead": true},
				{"name": "ps-b04", "title": "Bead 4", "status": "open",
					"is_bead": true},
				{"name": "ps-b05", "title": "Bead 5", "status": "open",
					"is_bead": true},
				{"name": "github o/r#212", "title": "Off by a cent",
					"status": "open", "is_bead": false}],
			"decisions": [{
			"id": "D-7KQ2", "title": "May a refund go past 90 days?",
			"options": ["Never", "With a reason", "Up to a year"],
			"raised_at": format!("{ago:.3}"), "raised_by_session": "one",
			"answer": null, "settled": null}]});
		fs::write(folder.join("answer.json"), answer.to_string())
			.expect("it is written");
		let script = folder.join("ledger-pane");
		fs::write(
			&script,
			"#!/bin/sh\nif [ \"$1\" = view ]; then\n\
			 echo \"LEDGER OPEN AT $3 ON $5 WITH $6 $7\"; read key; exit 0\nfi\n\
			 cat \"$(dirname \"$0\")/answer.json\"\n",
		)
		.expect("it is written");
		fs::set_permissions(&script, fs::Permissions::from_mode(0o755))
			.expect("it may run");
	}
}

impl Shown {
	/// Starts the view of a project in a window of this size.
	fn new(project: &Project, size: (u16, u16)) -> Self {
		Self::of(&project.ground, size, None)
	}

	/// The same with a folder of programs that are found first.
	fn with(
		project: &Project,
		size: (u16, u16),
		programs: Option<&Path>,
	) -> Self {
		Self::of(&project.ground, size, programs)
	}
}

/// Down, right, up, left, Enter and Escape, as a terminal sends them.
const DOWN: &str = "\x1b[B";
const RIGHT: &str = "\x1b[C";
const UP: &str = "\x1b[A";
const LEFT: &str = "\x1b[D";
/// Goes back.
const ESC: &str = "\x1b";
const ENTER: &str = "\r";

#[test]
fn a_project_without_work_says_how_it_begins() {
	let project = Project::new();
	let mut shown = Shown::new(&project, (110, 30));
	let text = shown.see("No work yet");
	shown.keep("empty");
	assert!(text.contains("Coordinate this with foreman"), "{text}");
	shown.quit();
	assert!(!project.ground.record().exists() || cfg!(unix));
}

#[test]
fn the_board_has_each_piece_in_its_lane() {
	let begun = Instant::now();
	let project = Project::at_work();
	let mut shown = Shown::new(&project, (128, 40));
	let text = shown.see("Order totals");
	let most = begun.elapsed().as_secs();
	shown.keep("board");
	let line = |name: &str| {
		let found = text.lines().find(|line| line.contains(name));
		found
			.unwrap_or_else(|| panic!("no {name}:\n{text}"))
			.to_owned()
	};
	let column = |name: &str| {
		let line = line(name);
		line[..line.find(name).unwrap_or(0)].chars().count() / 43
	};
	for (name, lane) in [
		("Refund window         ", 0),
		("Search index", 0),
		("Order totals", 1),
		("Login limits", 2),
		("Guest checkout", 2),
	] {
		assert_eq!(column(name), lane, "{name}:\n{text}");
	}
	assert!(line("May a refund").contains("holds Refund window"));
	// On a busy computer seconds pass before the board is drawn, and it says so.
	let is_timed = (0..=most).any(|seconds| {
		let time = foreman::text::lasting(seconds);
		text.contains(&format!("Opus, {time}, 72% full"))
	});
	assert!(is_timed, "at most {most} s:\n{text}");
	assert!(
		text.contains("orchestrator 358k of 1M · 2 agents"),
		"{text}"
	);
	let tabs = "Ledger [All 17]  Decisions 4   Beads 12   Tickets 1";
	assert!(line("Ledger [").contains(tabs), "{text}");
	assert!(text.contains("2 to acknowledge"), "{text}");
	shown.quit();
}

#[test]
fn it_fits_a_narrow_window_and_a_low_one() {
	let project = Project::at_work();
	let mut shown = Shown::new(&project, (60, 40));
	let text = shown.see("Refund window");
	shown.keep("narrow");
	assert!(text.lines().all(|line| line.chars().count() <= 60));
	// Whatever is far below comes with the selection.
	for _ in 0..12 {
		shown.press(DOWN);
	}
	shown.see("Guest checkout");
	shown.quit();
	let mut shown = Shown::new(&project, (128, 20));
	let text = shown.see("Order totals");
	shown.keep("low");
	assert!(text.contains("May a refund"), "{text}");
	assert!(text.contains("q quit"), "{text}");
	// The size changes, and nothing is lost.
	let size = PtySize {
		rows: 44,
		cols: 90,
		..PtySize::default()
	};
	shown.master.resize(size).expect("it is resized");
	shown.screen.screen_mut().set_size(44, 90);
	shown.see("Decisions 4");
	shown.see("May a refund");
	shown.quit();
}

/// The help says first where to look for what, and all of it can be reached in
/// a window that has no room for it.
#[test]
fn the_help_begins_with_what_the_screens_are_good_for() {
	let project = Project::at_work();
	for size in [(100, 24), (60, 20)] {
		let mut shown = Shown::new(&project, size);
		shown.see("Refund window");
		shown.press("?");
		shown.see("Keys here");
		shown.press("?");
		let text = shown.see("Where to look");
		shown.keep(&format!("help-{}", size.0));
		assert!(text.contains("the plan: how far all"), "{text}");
		let version = concat!("foreman ", env!("CARGO_PKG_VERSION"));
		assert!(text.contains(version), "{text}");
		assert!(!text.contains("is installed"), "{text}");
		for _ in 0..45 {
			shown.press(DOWN);
		}
		shown.see("are changed from the settings");
		shown.quit();
	}
}

/// The way out and the way to all keys stood last in one line, and were the
/// first to be cut.
#[test]
fn no_important_key_is_cut_at_the_foot() {
	let project = Project::at_work();
	// Two lines where one is too short, and one where rows are few.
	for (size, is_all) in [
		((150, 40), true),
		((80, 40), true),
		((80, 20), false),
		((40, 12), false),
	] {
		let mut shown = Shown::new(&project, size);
		let text = shown.see("q quit");
		assert!(text.contains("? all keys"), "{size:?}: {text}");
		assert_eq!(text.contains("s sessions"), is_all, "{size:?}: {text}");
		shown.quit();
	}
}

/// Every key of a screen is in a window over it, to press or to click.
#[test]
fn all_keys_of_a_screen_are_shown_over_it() {
	let project = Project::at_work();
	let mut shown = Shown::new(&project, (80, 40));
	shown.see("Refund window");
	shown.press("?");
	let text = shown.see("Keys here");
	shown.keep("keys-80");
	for words in [
		concat!("foreman ", env!("CARGO_PKG_VERSION")),
		"m   ",
		"next tab above",
		"box beside",
		"this computer",
		"pick what is shown",
		"the whole help",
	] {
		assert!(text.contains(words), "{words}: {text}");
	}
	assert!(!text.contains("more"), "{text}");
	// One that it does not name leaves it there, and Esc puts it away.
	shown.press("z");
	shown.see("Keys here");
	shown.press(ESC);
	shown.until("put away", |text| !text.contains("Keys here"));
	shown.press("?");
	shown.see("Keys here");
	shown.press("P");
	shown.see("Enter opens one");
	shown.press(ESC);
	shown.see("Refund window");
	shown.press("?");
	shown.see("Keys here");
	shown.rest();
	shown.click_key("this computer", "This computer");
	shown.until("put away", |text| !text.contains("Keys here"));
	shown.quit();
	// In a small window it says how many it has no room for.
	let mut shown = Shown::new(&project, (40, 12));
	shown.see("q quit");
	shown.press("?");
	let text = shown.see("Keys here");
	shown.keep("keys-40");
	assert!(
		text.contains("? help, ") && text.contains("Esc close"),
		"{text}"
	);
	shown.quit();
}

#[test]
fn a_piece_opens_and_what_it_waits_for_is_answered_in_the_ledger() {
	let project = Project::at_work();
	let mut shown = Shown::new(&project, (128, 44));
	shown.see("Refund window");
	shown.press(ENTER);
	let text = shown.see("What happened");
	shown.keep("piece");
	for words in [
		"Refund window   W-04 · code · in development",
		"left out: only words",
		"2 With a reason",
		"3 commits · 1 file not committed",
		"when W-04 lands  close ha-212",
		"docs/refunds-brief.md",
		"Opus",
	] {
		assert!(text.contains(words), "{words}:\n{text}");
	}
	// Beside the steps is what there is of it now, and then the question.
	shown.press("\t");
	shown.press("\t");
	shown.press(ENTER);
	shown.see("LEDGER OPEN AT D-7KQ2");
	shown.press("\n");
	shown.see("What happened");
	shown.press("\x1b");
	shown.see("Order totals");
	shown.quit();
}

#[test]
fn landed_work_is_acknowledged_brought_back_and_flagged() {
	let project = Project::at_work();
	let mut shown = Shown::new(&project, (128, 40));
	shown.see("Login limits");
	shown.press(RIGHT);
	shown.press(RIGHT);
	shown.press("a");
	shown.see("is acknowledged");
	shown.see("1 to acknowledge");
	shown.press("h");
	let text = shown.see("Retired by you");
	shown.keep("history");
	assert!(text.contains("1 piece · record"), "{text}");
	shown.press("u");
	shown.see("is back on the board");
	shown.press("h");
	shown.see("2 to acknowledge");
	shown.press_for("f", "Enter send");
	shown.press("Does this also work with gift cards?");
	let text = shown.see("gift cards?");
	shown.keep("flag");
	assert!(text.contains("the orchestrator gets this"), "{text}");
	shown.press(ENTER);
	shown.see("1 flagged");
	// The orchestrator is told, answers, and the person sees that.
	let news = project.ask("one", "tick", &json!({}));
	assert!(
		news["news"][0]
			.as_str()
			.expect("text")
			.contains("gift cards?")
	);
	let id = &news["news"][0].as_str().expect("text")[19..23];
	project.tool(
		"piece",
		json!({"action": "answer_flag", "piece": id,
		"text": "Not yet: W-06 will."}),
	);
	shown.see("answered");
	shown.press("A");
	let text = shown.see("Acknowledge all that is finished");
	assert!(text.contains("2 pieces and waves"), "{text}");
	shown.press("n");
	shown.see("Left as it is.");
	shown.press("A");
	shown.see("y yes");
	shown.press("y");
	shown.lose("to acknowledge");
	// A flagged one stays before both.
	shown.see("⚑");
	shown.quit();
}

#[test]
fn a_draft_is_put_aside_and_keys_typed_into_it_do_nothing_else() {
	let project = Project::at_work();
	let mut shown = Shown::new(&project, (128, 40));
	shown.see("Login limits");
	shown.press(RIGHT);
	shown.press(RIGHT);
	shown.press("f");
	shown.see("Enter send");
	shown.press("quit? A half thought");
	shown.see("half thought");
	shown.press("\x1b");
	shown.see("Put aside");
	shown.press("f");
	shown.see("quit? A half thought");
	shown.press("\x1b");
	shown.see("Put aside");
	// Quitting would lose it, which is asked first.
	shown.press("q");
	shown.see("did not send it, for the flag on W-02 in app. Quit, and lose");
	shown.press("n");
	shown.see("Left as it is.");
	shown.press("q");
	shown.see("Quit, and lose");
	shown.press("y");
	shown.ends();
}

/// With the bytes that terminals send, and not what they are read as.
#[test]
fn what_is_typed_is_edited_by_words_and_clicks() {
	let project = Project::at_work();
	let mut shown = Shown::new(&project, (128, 40));
	shown.see("Login limits");
	shown.press(RIGHT);
	shown.press(RIGHT);
	shown.press_for("f", "Enter send");
	shown.press("cards and stamps");
	shown.see("cards and stamps");
	// Option with an arrow, as Macs send it and as others do.
	shown.press("\x1bb");
	shown.press("\x1b[1;3D");
	shown.press("gifts ");
	shown.see("cards gifts and stamps");
	// Ctrl-W, and Ctrl-Z.
	shown.press("\x17");
	shown.see("cards and stamps");
	shown.press("\x1a");
	shown.see("cards gifts and stamps");
	shown.click("stamps");
	shown.press("old ");
	shown.see("cards gifts and old stamps");
	// A long text shows the part that is being written, and is clicked there.
	for number in 0..40 {
		shown.press(&format!("\x1b\rline {number}"));
	}
	shown.see("line 39");
	shown.click("line 30");
	shown.press("this is ");
	shown.see("this is line 30");
	shown.press_for("\x1b", "Put aside");
}

#[test]
fn the_keys_at_the_foot_are_clicked() {
	let project = Project::at_work();
	let mut shown = Shown::new(&project, (140, 40));
	shown.see("Login limits");
	shown.click_key("p plan", "Enter open a row");
	shown.click_key("Esc back", "f flag");
	shown.press(RIGHT);
	shown.press(RIGHT);
	shown.click_key("f flag", "Enter send");
	shown.press("one");
	shown.see("one");
	shown.click_key("Alt-Enter new line", "Enter send");
	shown.press("two");
	shown.see("two");
	shown.click_key("Esc put aside", "Put aside");
	shown.click_key("f flag", "Enter send");
	// The break shows.
	shown.see("  two");
	let ((x, above), (same, below)) =
		(shown.place_of("  one "), shown.place_of("  two "));
	assert_eq!((same, below), (x, above + 1));
	shown.click_key("Enter send", "1 flagged");
	shown.click_key("h history", "/ search");
	shown.click_key("/ search", "Esc show all");
	shown.click_key("Esc show all", "u bring back");
	shown.rest();
	shown.click("q quit");
	shown.ends();
}

#[test]
fn a_question_is_answered_by_a_click_and_not_by_the_one_before_it() {
	let project = Project::at_work();
	let mut shown = Shown::new(&project, (140, 40));
	shown.see("Login limits");
	shown.press("A");
	shown.see("y yes");
	// The second click of a double one, made for what stood there before.
	shown.click("y yes");
	shown.rest();
	let text = shown.see("y yes");
	assert!(text.contains("2 to acknowledge"), "{text}");
	shown.click_key("any other key: no", "Left as it is.");
	// Let go somewhere else, it is not meant.
	shown.press("A");
	shown.see("y yes");
	shown.rest();
	let (column, row) = shown.place_of("y yes");
	shown.press(&format!("\x1b[<0;{column};{row}M\x1b[<0;{column};3m"));
	shown.rest();
	let text = shown.see("y yes");
	assert!(text.contains("2 to acknowledge"), "{text}");
	shown.click("y yes");
	shown.lose("to acknowledge");
	shown.quit();
}

/// Many jobs leave the boards their room; what runs is seen first, and each has
/// its number.
#[test]
fn many_jobs_leave_the_boards_their_room() {
	let project = Project::at_work();
	let mut run = std::process::Command::new(env!("CARGO_BIN_EXE_foreman"))
		.env_remove("FOREMAN_JOB")
		.args(["run", "--piece", "W-05", "--as", "measure", "--"])
		.args(["sleep", "20"])
		.current_dir(&project.ground.root)
		.env("HOME", project.home())
		.stdout(std::process::Stdio::null())
		.spawn()
		.expect("it starts");
	let mut shown = Shown::new(&project, (128, 40));
	shown.see("▶ 1 measurement");
	let mut store = project.ground.store();
	let write = store.write().expect("it writes");
	// Asked for before it, so that they stand before it in the line.
	for _ in 0..12 {
		write
			.execute_batch(
				"INSERT INTO jobs (project, piece, kind, command, folder,
					expects, is_alone, most_seconds, asked_at, waits_seen_at,
					runner, watcher)
				 SELECT project, piece, kind, command, folder, expects, 1,
					most_seconds, asked_at - 1000, waits_seen_at, runner, watcher
				 FROM jobs WHERE id = 1",
			)
			.expect("it is there");
	}
	write.commit().expect("it is kept");
	drop(store);
	let text = shown.see("1 running, 12 waiting");
	let rows = text.lines().filter(|it| it.contains(" measurement, W-05"));
	let rows: Vec<&str> = rows.collect();
	assert_eq!(rows.len(), 5, "{text}");
	assert!(rows[0].contains("▶ 1 measurement"), "{text}");
	assert!(rows[1].contains("⧗ 2 measurement"), "{text}");
	run.kill().expect("it is ended");
	run.wait().expect("it ends");
	shown.quit();
}

#[test]
fn a_job_is_stopped_after_a_yes() {
	let project = Project::at_work();
	let mut run = std::process::Command::new(env!("CARGO_BIN_EXE_foreman"))
		.env_remove("FOREMAN_JOB")
		.args([
			"run",
			"--piece",
			"W-05",
			"--as",
			"break",
			"--why",
			"the index without its lock",
			"--minutes",
			"1",
			"--",
			"sleep",
			"20",
		])
		.current_dir(&project.ground.root)
		.env("HOME", project.home())
		.stdout(std::process::Stdio::null())
		.spawn()
		.expect("it starts");
	let mut shown = Shown::new(&project, (128, 40));
	let text = shown.see("breaking: the index without its lock");
	shown.keep("jobs");
	assert!(text.contains("at most 6 GB and 1 min"), "{text}");
	for _ in 0..3 {
		shown.press(DOWN);
	}
	shown.press("x");
	shown.see("Stop job 1, \"");
	shown.see("with all it started?");
	shown.press("y");
	shown.see("It is being stopped");
	assert_eq!(run.wait().expect("it ends").code(), Some(143));
	shown.lose("breaking: the index");
	shown.press("e");
	let text = shown.see("stopped by the person");
	shown.keep("happened");
	assert!(text.contains("job ended"), "{text}");
	shown.quit();
}

/// The view itself says in the record whose stop it is, and keeps when one was
/// asked for first: the job's own runner may be gone, or not know it.
#[test]
fn a_stop_in_the_view_says_that_it_is_the_person_s() {
	let project = Project::at_work();
	let own = foreman::runner::processes::own().expect("it has a name");
	let mut store = project.ground.store();
	let write = store.write().expect("it writes");
	write
		.execute(
			"INSERT INTO jobs (project, piece, kind, why, command, folder,
				expects, is_alone, most_seconds, asked_at, began_at, runner,
				stop_asked_at, ended_by)
			 VALUES (?1, 5, 'break', 'the index without its lock', 'x', '/',
				1, 0, 60, 1, 1, ?2, 5, 'cut off')",
			[project.ground.project(), own],
		)
		.expect("it is there");
	write.commit().expect("it is kept");
	let mut shown = Shown::new(&project, (128, 40));
	shown.see("breaking: the index without its lock");
	for _ in 0..3 {
		shown.press(DOWN);
	}
	shown.press("x");
	shown.see("Stop job 1, \"");
	shown.press("y");
	shown.see("It is being stopped");
	let job = foreman::job::find(store.read(), 1).expect("it is there");
	assert_eq!(job.ended_by, Some(foreman::job::EndedBy::Person));
	assert_eq!(job.stop_asked_at, Some(foreman::text::Moment(5)));
	shown.quit();
}

#[test]
fn the_work_of_a_lost_session_is_given_to_another() {
	let project = Project::at_work();
	project.ask("two", "turn", &json!({"is_on": true}));
	project.ask("one", "ended", &json!({}));
	let mut shown = Shown::new(&project, (128, 40));
	shown.see("orchestrator");
	shown.press("s");
	let text = shown.see("Gone, with open work");
	shown.keep("sessions");
	assert!(text.contains("3 open pieces"), "{text}");
	assert!(text.contains("g gives its work to another"), "{text}");
	shown.press("g");
	shown.see("Give the work of the session to which other?");
	shown.keep("give");
	// A digit stays whose it was, whatever signs of life come meanwhile.
	for session in ["three", "two", "three"] {
		project.ask(session, "turn", &json!({"is_on": true}));
	}
	shown.see("Give the work");
	thread::sleep(Duration::from_millis(2500));
	shown.press("1");
	shown.see("(two), without open pieces?");
	shown.press("y");
	shown.see("Its work is the other session's now");
	shown.lose("Gone, with open work");
	shown.quit();
	let page = project.ask(
		"two",
		"tool",
		&json!({"tool": "state",
		"input": {}}),
	);
	let page = page["text"].as_str().expect("text");
	assert!(page.contains("W-04 Refund window"), "{page}");
}

/// Its plugin could not start foreman any more, after an update that took its
/// folder away; the view said that it was gone and offered its work to others.
#[test]
fn a_session_that_runs_unheard_is_not_taken_for_gone() {
	let project = Project::at_work();
	common::unheard(&project.home(), &mut project.ground.store(), "one");
	let mut shown = Shown::new(&project, (128, 40));
	let text = shown.see("nothing heard of the orchestrator since");
	assert!(text.contains("type /reload-plugins there"), "{text}");
	assert!(!text.contains("orchestrator gone"), "{text}");
	shown.press("s");
	let text = shown.see("/reload-plugins there");
	assert!(!text.contains("Gone, with open work"), "{text}");
	// Once Claude Code has ended, it is gone.
	let folder = project.home().join(".claude/sessions");
	fs::remove_dir_all(folder).expect("it is deleted");
	shown.see("Gone, with open work");
	shown.quit();
}

/// In a low window the box shows a few lines of it, and Enter did nothing though
/// the foot named it.
#[test]
fn what_happened_is_read_whole() {
	let project = Project::at_work();
	let why = format!(
		"Its checks ran elsewhere: {}the very end.",
		"and so on ".repeat(60)
	);
	project.tool(
		"piece",
		json!({"action": "explain", "piece": "W-01", "why": why}),
	);
	let mut shown = Shown::new(&project, (100, 26));
	shown.see("Login limits");
	shown.click("Login limits");
	shown.press_for(ENTER, "explained");
	let text = shown.text();
	assert!(!text.contains("the very end"), "{text}");
	shown.click("explained");
	shown.press_for(ENTER, "the very end.");
	shown.press("\x1b");
	shown.see("Steps");
	shown.quit();
}

/// An approval may be for more than it names, which the view cannot know: it
/// says what is done, and not that this is all.
#[test]
fn an_approval_says_what_is_done_of_it_and_not_that_it_is_all() {
	let project = Project::at_work();
	let mut store = project.ground.store();
	let write = store.write().expect("it writes");
	write
		.execute(
			"INSERT INTO approvals (project, decision, session, question,
				answer, given_at, marked_at)
			 VALUES (?1, 'D-1', 'one', 'Build W-01 to the last one?', 'Yes',
				1, 1)",
			[project.ground.project()],
		)
		.expect("it is written");
	write.commit().expect("it is kept");
	let mut shown = Shown::new(&project, (128, 40));
	shown.see("Refund window");
	shown.press("e");
	shown.see("Build W-01 to the last one?");
	shown.see("done so far, and only you can say if it is for more: W-01");
	assert!(!shown.text().contains("all it names"), "{}", shown.text());
	shown.quit();
}

/// Everywhere a row had no room for its text, that was not to be read.
#[test]
fn whatever_is_cut_opens_whole() {
	let project = Project::at_work();
	let long = |what: &str| format!("{what} {}THE END", "word ".repeat(50));
	let follow_up = |more: Value| project.tool("follow_up", more);
	follow_up(json!({"action": "add", "piece": "W-05",
		"what": long("Measure")}));
	follow_up(json!({"action": "pr_point", "piece": "W-05",
		"what": long("The index")}));
	let step = long("a plain change");
	project.tool(
		"piece",
		json!({"action": "change", "piece": "W-05",
			"leave_out": {"review": step}}),
	);
	let plan = json!({"action": "create", "name": "Search",
		"about": long("All of the search"),
		"rows": [{"label": "A", "title": "Words"}]});
	project.tool("plan", plan);
	let mut shown = Shown::new(&project, (100, 40));
	shown.see("Search index");
	shown.click("Search index");
	shown.press_for(ENTER, "Measure");
	for (row, title) in [
		("due  Measure", "─ To be done ─"),
		("for the PR", "─ For the pull request ─"),
		("left out", "─ Left out ─"),
	] {
		shown.click(row);
		let text = shown.press_for(ENTER, title);
		assert!(text.contains("THE END"), "{text}");
		shown.press("\x1b");
		shown.see("Steps");
	}
	shown.press("\x1b");
	shown.see("p opens it");
	shown.press("p");
	shown.see("All of the search");
	shown.click("All of the search");
	shown.press_for(ENTER, "THE END");
	shown.quit();
}

/// It said "0 open pieces" of one that had something else open, and not what.
#[test]
fn what_a_session_without_a_piece_has_open_is_said() {
	let project = Project::at_work();
	project.ask("two", "turn", &json!({"is_on": true}));
	project.ask("two", "ended", &json!({}));
	let create = json!({"tool": "plan", "input": {"action": "create",
		"name": "Search", "rows": [{"label": "A", "title": "Words"}]}});
	project.ask("three", "tool", &create);
	project.ask("three", "ended", &json!({}));
	let mut shown = Shown::new(&project, (128, 40));
	shown.see("Login limits");
	shown.press("s");
	let text = shown.see("Gone, with open work");
	assert!(text.contains("turned on by you, without a piece"), "{text}");
	assert!(text.contains("its plan P-1"), "{text}");
	assert!(!text.contains("0 open pieces"), "{text}");
	shown.quit();
}

#[test]
fn a_session_that_is_given_work_in_the_view_is_told_of_it() {
	let project = Project::at_work();
	project.ask("two", "turn", &json!({"is_on": true}));
	project.ask("one", "ended", &json!({}));
	let mut store = project.ground.store();
	let write = store.write().expect("it writes");
	let now = foreman::text::Moment::now();
	let root = project.ground.project();
	foreman::session::give(&write, &root, ("one", "two"), now)
		.expect("it is given");
	write.commit().expect("it is kept");
	// An agent that looks does not take the first page from its session.
	let agents = json!({"tool": "state", "input": {}, "agent": "a9"});
	let page = project.ask("two", "tool", &agents);
	assert!(!page.to_string().contains("you go on with the work"));
	let news = project.ask("two", "tick", &json!({}))["news"].clone();
	let first = news[0].as_str().expect("it is told");
	assert!(first.contains("you go on with the work"), "{first}");
	assert!(first.contains("W-04 Refund window"), "{first}");
	let again = project.ask("two", "tick", &json!({}))["news"].clone();
	assert_eq!(again, json!([]));
	// The person answers what the one before had asked.
	let path = project.home().join(".claude/ledger-pane/bin/answer.json");
	let text = fs::read_to_string(&path).expect("it reads");
	let at = "2026-12-26T11:00:00.000Z";
	let answer =
		format!(r#""answer":{{"words":"Never","at":"{at}","by":"ledger"}}"#);
	let text = text.replace(r#""answer":null"#, &answer);
	fs::write(&path, text).expect("it is written");
	let mut store = project.ground.store();
	let write = store.write().expect("it writes");
	write
		.execute("UPDATE sessions SET asked_ledger_at = 0", [])
		.expect("it is due");
	write.commit().expect("it is kept");
	let news = project.ask("two", "tick", &json!({}))["news"].to_string();
	assert!(news.contains("answered D-7KQ2"), "{news}");
}

#[test]
fn what_is_to_be_done_is_shown_and_called_off() {
	let project = Project::at_work();
	project.tool(
		"follow_up",
		json!({"action": "add",
		"what": "Tell the support team"}),
	);
	let of_piece = json!({"action": "add", "piece": "W-05",
		"what": "Measure it again"});
	project.tool("follow_up", of_piece);
	let mut shown = Shown::new(&project, (128, 40));
	shown.see("2 due, e shows them");
	shown.press("e");
	shown.see("W-05  Measure it again");
	shown.see("due  Tell the support team");
	shown.see("x calls one off");
	shown.press("x");
	shown.see("Call this follow-up off?");
	shown.press("y");
	shown.lose("due  Tell the support team");
	shown.see("W-05  Measure it again");
	// What is owed is shown there too, and on its piece with what its pull
	// request is to say.
	project.tool(
		"follow_up",
		json!({"action": "owe", "piece": "W-05",
		"what": "Tell the shop"}),
	);
	project.tool(
		"follow_up",
		json!({"action": "pr_point", "piece": "W-05",
		"what": "The index is new"}),
	);
	shown.see("owed  W-05  Tell the shop");
	shown.press(DOWN);
	shown.press_for("x", "Call this follow-up off?");
	shown.press("y");
	shown.lose("owed  W-05");
	shown.press("e");
	shown.see("Search index");
	shown.click("Search index");
	shown.press_for(ENTER, "for the PR  The index is new");
	shown.quit();
}

#[test]
fn a_flags_text_outlives_a_record_that_is_out_of_reach() {
	let project = Project::at_work();
	let mut shown = Shown::new(&project, (128, 40));
	shown.see("Login limits");
	shown.press(RIGHT);
	shown.press(RIGHT);
	shown.press("f");
	shown.see("Enter send");
	shown.press("A long thought");
	shown.see("A long thought");
	let mut store = project.ground.store();
	let held = store.write().expect("it is held");
	shown.press(ENTER);
	shown.see("locked");
	drop(held);
	shown.press("f");
	shown.see("A long thought");
	shown.press(ENTER);
	shown.see("1 flagged");
	shown.quit();
}

#[test]
fn a_wave_goes_to_the_history_with_its_pieces_and_comes_back() {
	let project = Project::new();
	git(&project.ground.root, &["branch", "wave"]);
	project.tool(
		"piece",
		json!({"action": "start_wave", "name": "12",
		"branch": "wave"}),
	);
	project.piece("Order totals", "totals", 1);
	project.tool(
		"piece",
		json!({"action": "change", "piece": "W-01",
		"wave": "12"}),
	);
	git(&project.ground.root, &["branch", "-f", "wave", "totals"]);
	project.tool("state", json!({}));
	project.merge("wave");
	project.tool("state", json!({}));
	let mut shown = Shown::new(&project, (128, 40));
	shown.see("2 to acknowledge");
	shown.press(UP);
	shown.press("a");
	shown.see("12 is acknowledged");
	shown.lose("to acknowledge");
	shown.press("h");
	shown.see("Wave 12");
	shown.press(DOWN);
	shown.press("u");
	shown.see("12 is back on the board");
	shown.press("h");
	shown.see("2 to acknowledge");
	shown.quit();
}

/// What waits on the person is never hidden by a long list, and each tab has its
/// own items, by the key and by the mouse.
#[test]
fn the_ledgers_box_has_a_tab_for_each_kind() {
	let project = Project::at_work();
	let mut shown = Shown::new(&project, (128, 44));
	shown.see("[All 17]");
	shown.see("May a refund");
	shown.see("Close the old endpoint");
	// Six rows at most, and the rest is said to be there.
	shown.see("▾ 2");
	shown.press(">");
	shown.see("[Decisions 4]");
	shown.lose("Close the old endpoint");
	shown.press(">");
	shown.see("[Beads 12]");
	shown.lose("May a refund");
	shown.see("bd ps-a41 · in_progress");
	shown.press(ENTER);
	shown.see("LEDGER OPEN AT ps-a41 ON beads");
	shown.press(ENTER);
	shown.see("[Beads 12]");
	shown.press(">");
	shown.see("github o/r#212 · open");
	shown.press("<");
	shown.see("[Beads 12]");
	shown.click("Decisions 4");
	shown.see("[Decisions 4]");
	shown.see("May a refund");
	shown.quit();
}

/// In the view and on the page at any size, and with its end, to look back on.
/// No session is told of it: a prompt is a turn over all it knows, and the
/// answer was always to let the agent go on.
#[test]
fn how_full_an_agent_is_is_shown_where_it_helps() {
	let project = Project::at_work();
	let size = |tokens: u64| {
		let size = json!({"id": "a2", "tokens": tokens, "window": 1_000_000});
		let told = json!({"told": [{"what": "sizes", "sizes": [size]}]});
		project.ask("one", "agents", &told);
		let first = json!({"id": "a1", "tokens": 144_000, "window": 200_000});
		project.page_with(&json!([first, size]))
	};
	let tick = || project.news("one");
	let page = size(690_000);
	assert!(page.contains("context 144k of 200k (72%)"), "{page}");
	assert!(page.contains("context 690k of 1M (69%)"), "{page}");
	// One was full from the start, and the other becomes it.
	assert_eq!(tick(), "");
	size(700_000);
	assert_eq!(tick(), "");
	let compacted = json!({"told": [{"what": "compacted", "id": "a2"}]});
	project.ask("one", "agents", &compacted);
	assert_eq!(tick(), "");
	let page = size(40_000);
	assert!(page.contains("40k of 1M (4%), compacted 1×"), "{page}");
	size(700_000);
	assert_eq!(tick(), "");
	let mut shown = Shown::new(&project, (90, 40));
	shown.see("Search index");
	shown.press(DOWN);
	shown.press(ENTER);
	shown.see("700k of 1M · compacted 1×");
	shown.quit();
	let ended = json!({"told": [{"what": "ended", "id": "a2",
		"how": "completed", "has_reported": true}]});
	project.ask("one", "agents", &ended);
	let mut shown = Shown::new(&project, (128, 40));
	shown.press("e");
	shown.see("Write it: completed, 700k of 1M, compacted 1×");
	shown.quit();
}

/// The record has a size with no time, so a page that says as of when it is gives
/// none that did not come with the ask for it.
#[test]
fn a_page_gives_no_size_of_before() {
	let told = json!([{"id": "a2", "tokens": 690_000, "window": 1_000_000}]);
	let is_right = |page: &str, case: &str| {
		assert!(
			page.contains("context 690k of 1M (69%) (a2)"),
			"{case}: {page}"
		);
		assert!(page.contains("context not known (a1)"), "{case}: {page}");
		assert!(!page.contains("144k"), "{case}: {page}");
		assert!(!page.contains("55k"), "{case}: {page}");
	};
	let project = Project::at_work();
	// One that waits for long would say how much it has to load again, and one
	// on no piece stands apart.
	let more = json!({"told": [
		{"what": "waits", "id": "a1"},
		{"what": "began", "id": "a3", "title": "Look", "task": ""},
		{"what": "sizes", "sizes": [
			{"id": "a3", "tokens": 55_000, "window": 200_000}]}]});
	project.ask("one", "agents", &more);
	let mut store = project.ground.store();
	let write = store.write().expect("it writes");
	write
		.execute("UPDATE agents SET waits_since = 1 WHERE id = 'a1'", [])
		.expect("it is set back");
	write.commit().expect("it is kept");
	is_right(&project.page_with(&told), "state");
	let more = json!({"trigger": "auto", "sizes": told});
	let page = project.ask("one", "compacted", &more)["text"].to_string();
	is_right(&page, "after a compaction");
	// The list of agents failed, and so there is none at all.
	let page = project.tool("state", json!({}));
	assert_eq!(page.matches("context not known").count(), 3, "{page}");
	// None of it went into the record, which the view shows.
	let mut shown = Shown::new(&project, (90, 40));
	let text = shown.see("72% full");
	assert!(!text.contains("69% full"), "{text}");
	shown.quit();

	// Those of the session before are still on the page of the next one.
	let more = json!({"which": "one yes", "sizes": told});
	let page = project.ask("two", "take", &more)["prompt"].to_string();
	is_right(&page, "taken over");
}

/// The same where the person gave the work in the view: the page comes with the
/// next look then.
#[test]
fn a_page_with_work_that_was_given_has_no_size_of_before() {
	let project = Project::at_work();
	project.ask("two", "turn", &json!({"is_on": true}));
	let mut store = project.ground.store();
	let write = store.write().expect("it writes");
	let whose = project.ground.project();
	let now = foreman::text::Moment::now();
	foreman::session::give(&write, &whose, ("one", "two"), now)
		.expect("it is given");
	write.commit().expect("it is kept");
	let sizes = json!([{"id": "a2", "tokens": 690_000, "window": 1_000_000}]);
	let news = project.ask("two", "tick", &json!({"sizes": sizes}));
	let news = news["news"].to_string();
	assert!(news.contains("context 690k of 1M (69%) (a2)"), "{news}");
	assert!(news.contains("context not known (a1)"), "{news}");
	assert!(!news.contains("144k"), "{news}");
}

/// Once, and only the session that started it: that an agent forgets for the
/// third time may be worth a turn, and each time after it is not.
#[test]
fn a_session_is_told_once_of_an_agent_compacted_for_the_third_time() {
	let project = Project::at_work();
	// Another session that coordinates work of its own in the same project.
	let tree = project.ground.worktree("other");
	let input = json!({"action": "start", "name": "Other", "worktree": tree});
	let call = json!({"tool": "piece", "input": input});
	project.ask("two", "tool", &call);
	let told = |what: &str| {
		let more = json!({"what": what, "id": "a2", "how": "completed",
			"has_reported": true});
		project.ask("one", "agents", &json!({"told": [more]}));
	};
	let tick = |session: &str| project.news(session);
	for _ in 0..2 {
		told("compacted");
		assert_eq!(tick("one"), "");
	}
	told("compacted");
	assert_eq!(tick("two"), "");
	let news = tick("one");
	for words in ["Write it", "on W-05 (a2)", "compacted 3 times", "as of "] {
		assert!(news.contains(words), "no {words}: {news}");
	}
	assert_eq!(tick("one"), "");
	told("compacted");
	assert_eq!(tick("one"), "");
	told("ended");
	told("woke");
	assert_eq!(tick("one"), "");
}

/// The record of an earlier version has agents that were compacted more often
/// before anybody was told so, and one that ended is of no use to tell of.
#[test]
fn an_agent_compacted_more_often_before_is_told_of_if_it_is_at_work() {
	let project = Project::at_work();
	let mut all = vec![json!({"what": "compacted", "id": "a1"}); 4];
	all.extend(vec![json!({"what": "compacted", "id": "a2"}); 3]);
	all.push(json!({"what": "ended", "id": "a2", "how": "completed",
		"has_reported": true}));
	project.ask("one", "agents", &json!({"told": all}));
	let news = project.news("one");
	assert!(news.contains("compacted 4 times"), "{news}");
	assert!(!news.contains("(a2)"), "{news}");
}

/// Before its first piece a session's agents are not followed, and it is not
/// told that there are none. The page comes to one that asked to be compacted.
#[test]
fn a_session_without_a_piece_is_told_no_untruth() {
	let project = Project::new();
	let given = json!({"tool": "state", "input": {}});
	let page = project.ask("new", "tool", &given)["text"].to_string();
	assert!(page.contains("agents not followed yet"), "{page}");
	let asked = project.ask("new", "compacted", &json!({"trigger": "plugin"}));
	assert!(asked["text"].to_string().contains("foreman's state page"));
	let itself = project.ask("new", "compacted", &json!({"trigger": "auto"}));
	assert!(itself.is_null());
}

/// A wrong number is seen by its title, or refused.
#[test]
fn a_question_that_holds_a_piece_up_is_named() {
	let project = Project::at_work();
	let hold = |id: &str| {
		let input = json!({"action": "change", "piece": "W-05",
			"waits_for": [id]});
		let given = json!({"session": "one", "folder": project.ground.root,
			"tool": "piece", "input": input});
		foreman::ask::answer(&project.home(), "tool", &given)
	};
	let said = hold("D-7KQ2").expect("it is there")["text"].to_string();
	assert!(said.contains("May a refund go past 90 days?"), "{said}");
	let refused = hold("D-0000").expect_err("it is not");
	assert!(refused.to_string().contains("no decision D-0000"));
}

/// The answers it was given a session knows, until it is compacted. They are
/// named then, but for those that something waits for.
#[test]
fn answers_are_given_in_full_where_they_are_needed() {
	let project = Project::at_work();
	let path = project.home().join(".claude/ledger-pane/bin/answer.json");
	let text = fs::read_to_string(&path).expect("it reads");
	let mut answer: serde_json::Value =
		serde_json::from_str(&text).expect("it is JSON");
	let mut other = answer["decisions"][0].clone();
	let at = other["raised_at"].clone();
	other["id"] = json!("D-OLD1");
	other["title"] = json!("Which rounding?");
	other["answer"] = json!({"words": "Half to even, in all of it",
		"at": at, "by": "ledger"});
	other["settled"] = json!({"outcome": "resolved",
		"words": "Half to even, in all of it", "at": at});
	answer["decisions"]
		.as_array_mut()
		.expect("a list")
		.push(other);
	fs::write(&path, answer.to_string()).expect("it is written");
	let page = || project.tool("state", json!({})).to_string();
	assert!(page().contains("D-OLD1") && page().contains("Which rounding?"));
	assert!(!page().contains("Half to even"), "{}", page());
	let after = project.ask("one", "compacted", &json!({"trigger": "auto"}));
	assert!(after.to_string().contains("Half to even"), "{after}");
	project.tool(
		"piece",
		json!({"action": "change", "piece": "W-05",
		"waits_for": ["D-OLD1"]}),
	);
	assert!(page().contains("Half to even"), "{}", page());
}

/// A ledger in which a chat that is gone left 16 questions and a bead in a
/// topic of its own, while the session at work, in another, asked none.
/// `tells` is whether it gives the topics of sessions and tickets.
fn old_questions(project: &Project, tells: bool, has_asked: bool) {
	let path = project.home().join(".claude/ledger-pane/bin/answer.json");
	let text = fs::read_to_string(&path).expect("it reads");
	let mut answer: serde_json::Value =
		serde_json::from_str(&text).expect("it is JSON");
	let asked = answer["decisions"][0].clone();
	let decisions = answer["decisions"].as_array_mut().expect("a list");
	decisions.clear();
	for number in 0..16 {
		let mut old = asked.clone();
		old["id"] = json!(format!("D-OLD{number}"));
		old["title"] = json!(format!("Old question {number}?"));
		old["raised_by_session"] = json!("gone");
		old["topic"] = json!("bulk-bead-review");
		decisions.push(old);
	}
	if has_asked {
		let mut own = asked;
		let at = own["raised_at"].clone();
		own["id"] = json!("D-OWN");
		own["topic"] = json!("code-spec-changes");
		own["settled"] =
			json!({"outcome": "resolved", "words": "Yes", "at": at});
		decisions.push(own);
	}
	let ticket = |name: &str, topic: &str| {
		let mut it = json!({"name": name, "title": format!("Bead {name}"),
			"status": "open", "is_bead": true});
		if tells {
			it["topic"] = json!(topic);
			it["raised_by_session"] = json!("whoever");
		}
		it
	};
	answer["tickets"] = json!([
		ticket("ps-new", "code-spec-changes"),
		ticket("ps-old", "bulk-bead-review")
	]);
	answer["open"] = json!({"decisions": 16, "beads": 2, "tickets": 0});
	if tells {
		answer["chats"] = json!([
			{"id": "gone", "topic": "bulk-bead-review"},
			{"id": "one", "topic": "code-spec-changes"}]);
	}
	fs::write(&path, answer.to_string()).expect("it is written");
	project.tool(
		"piece",
		json!({"action": "change", "piece": "W-04", "waits_for": [],
			"tickets": []}),
	);
}

/// The person took a gone chat's questions for those of the work at hand.
#[test]
fn the_ledger_is_shown_for_the_topic_of_the_work_at_hand() {
	let project = Project::at_work();
	old_questions(&project, true, false);
	let mut shown = Shown::new(&project, (128, 44));
	shown.see("[All 1]");
	shown.see(" › code-spec-changes");
	shown.see("Bead ps-new");
	let text =
		shown.see("T shows 17 more, of other topics: 17 in bulk-bead-review");
	assert!(!text.contains("Old question"), "{text}");
	assert!(!text.contains("16 waiting"), "{text}");
	// It opens in that topic, and not where all are listed.
	shown.press(">");
	shown.see("[Decisions 0]");
	shown.press("l");
	shown.see("[Beads 1]");
	// A key right after a list has changed is not taken.
	thread::sleep(Duration::from_secs(1));
	shown.press(ENTER);
	shown.see("LEDGER OPEN AT ps-new ON beads WITH --topic code-spec-changes");
	shown.press(ENTER);
	shown.see("[Beads 1]");
	shown.press("T");
	shown.see("What the board shows");
	shown.click("Every topic");
	shown.press_for(ENTER, "[Beads 2]");
	shown.see("Shown is every topic's");
	shown.see(" › every topic");
	shown.press("L");
	shown.see("Old question");
	shown.press("\x1b");
	shown.lose("Old question");
	// A piece that waits for one brings that one back.
	project.tool(
		"piece",
		json!({"action": "change", "piece": "W-04",
			"waits_for": ["D-OLD3"]}),
	);
	shown.see("Old question 3?");
	shown.lose("Old question 4?");
	shown.quit();
	let page = project.tool("state", json!({})).to_string();
	assert!(
		page.contains("D-OLD3") && !page.contains("D-OLD4"),
		"{page}"
	);
	assert!(page.contains("15 questions of other sessions"), "{page}");
}

/// Has Claude Code say what these sessions are called.
fn call(project: &Project, names: &[(&str, &str)]) {
	let folder = project.home().join(".claude/sessions");
	fs::create_dir_all(&folder).expect("it is made");
	for (at, (session, name)) in names.iter().enumerate() {
		let text = json!({"pid": at + 1, "sessionId": session, "name": name});
		fs::write(folder.join(format!("{at}.json")), text.to_string())
			.expect("it is written");
	}
}

/// A project in which two chats coordinate work, each in a topic of its own,
/// with a question each.
fn of_two_chats() -> Project {
	let project = Project::at_work();
	call(
		&project,
		&[("one", "Checkout rewrite"), ("two", "Zed trial")],
	);
	let tree = project.ground.worktree("zed");
	let call = json!({"tool": "piece", "input": {"action": "start",
		"name": "Editor window", "worktree": tree}});
	project.ask("two", "tool", &call);
	project.ask(
		"two",
		"agents",
		&json!({"told": [
		{"what": "began", "id": "b1", "title": "Draw it", "task": "W-06",
			"model": "opus"}]}),
	);
	// One coordinates by nothing but the person's word.
	project.tool("state", json!({}));
	let path = project.home().join(".claude/ledger-pane/bin/answer.json");
	let text = fs::read_to_string(&path).expect("it reads");
	let mut answer: Value = serde_json::from_str(&text).expect("it is JSON");
	let mut other = answer["decisions"][0].clone();
	answer["decisions"][0]["topic"] = json!("shop");
	other["id"] = json!("D-ZED");
	other["title"] = json!("Which editor first?");
	other["raised_by_session"] = json!("two");
	other["topic"] = json!("editors");
	let mut old = other.clone();
	old["id"] = json!("D-OLD");
	old["title"] = json!("What of the old site?");
	old["raised_by_session"] = json!("gone");
	old["topic"] = json!("old-site");
	let all = answer["decisions"].as_array_mut().expect("a list");
	all.extend([other, old]);
	answer["tickets"] = json!([]);
	answer["open"] = json!({"decisions": 3, "beads": 0, "tickets": 0});
	answer["chats"] = json!([{"id": "gone", "topic": "old-site"},
		{"id": "one", "topic": "shop"}, {"id": "two", "topic": "editors"}]);
	fs::write(&path, answer.to_string()).expect("it is written");
	project
}

/// With two of them it was not to be told whose a piece was, and sessions were
/// named by nothing but when they began.
#[test]
fn work_is_named_by_its_chat_where_there_are_several() {
	let project = of_two_chats();
	let mut shown = Shown::new(&project, (150, 50));
	let text = shown.see("Editor window");
	assert!(text.contains("Zed trial"), "{text}");
	// Below the board each has its own context and its own agents.
	assert!(
		text.contains("Checkout rewrite 358k of 1M · 2 agents"),
		"{text}"
	);
	assert!(text.contains("Zed trial 358k of 1M · 1 agent"), "{text}");
	shown.press("s");
	let text = shown.see("Sessions");
	assert!(text.contains("Zed trial"), "{text}");
	assert!(text.contains("editors · 1 open piece"), "{text}");
	shown.press("s");
	shown.see("Editor window");
	shown.click("Editor window");
	shown.press_for(ENTER, "coordinated by Zed trial");
	// What it was called is known also once it is gone.
	project.ask("two", "tick", &json!({}));
	fs::remove_dir_all(project.home().join(".claude/sessions"))
		.expect("it is deleted");
	thread::sleep(Duration::from_secs(3));
	shown.see("coordinated by Zed trial");
	shown.quit();
}

/// Each chat tells of itself every few seconds, and the lines of two of them
/// changed places each time.
#[test]
fn chats_keep_their_places_while_they_are_there() {
	let project = of_two_chats();
	let root = project.ground.project();
	let order = || -> Vec<String> {
		let store = project.ground.store();
		let now = foreman::text::Moment::now();
		foreman::session::all(store.read(), &project.home(), &root, now)
			.expect("they are read")
			.into_iter()
			.map(|it| it.id)
			.collect()
	};
	for last in ["two", "one", "two"] {
		thread::sleep(Duration::from_millis(5));
		project.ask(last, "tick", &json!({}));
		assert_eq!(order(), ["one", "two"], "{last} was heard of last");
	}
	// One that ended goes below those that are there.
	project.ask("one", "ended", &json!({"session": "one"}));
	assert_eq!(order(), ["two", "one"]);
}

/// Where there is one, its name says nothing that is not known.
#[test]
fn the_only_chat_is_not_named_with_its_work() {
	let project = Project::at_work();
	call(&project, &[("one", "Checkout rewrite")]);
	let mut shown = Shown::new(&project, (150, 50));
	let text = shown.see("orchestrator 358k of 1M · 2 agents");
	assert!(!text.contains("Checkout rewrite"), "{text}");
	shown.quit();
}

#[test]
fn the_work_of_one_chat_is_shown_alone() {
	let project = of_two_chats();
	let mut shown = Shown::new(&project, (150, 50));
	shown.see("Editor window");
	shown.see("Refund window");
	shown.press("T");
	let text = shown.see("What the board shows");
	for words in [
		"All chats",
		"Checkout rewrite",
		"Zed trial",
		"topic old-site",
		"Every topic",
	] {
		assert!(text.contains(words), "no {words}:\n{text}");
	}
	shown.click("Zed trial");
	shown.press_for(ENTER, " › Zed trial");
	let text = shown.lose("Refund window");
	assert!(text.contains("Editor window"), "{text}");
	assert!(text.contains("Which editor first?"), "{text}");
	assert!(!text.contains("May a refund go past"), "{text}");
	assert!(text.contains("1 waiting"), "{text}");
	assert!(
		text.contains("Hidden of other chats: 5 pieces, 2 agents"),
		"{text}"
	);
	assert!(text.contains("Esc shows all"), "{text}");
	// What is there of others can still be come to where all of it is told.
	shown.press("e");
	shown.see("What happened");
	shown.press("e");
	shown.see("Editor window");
	// One key goes back.
	shown.press("\x1b");
	shown.see("Refund window");
	shown.see("Editor window");
	// The page of the sessions leads there as well.
	shown.press("s");
	shown.see("Sessions");
	// It was heard of last, and so is the first and selected.
	shown.press_for(ENTER, " › Checkout rewrite");
	let text = shown.lose("Editor window");
	assert!(text.contains("Hidden of other chats: 1 piece, 1 agent"));
	shown.quit();
}

/// A chat whose work another took over, and that goes on, has what it began
/// since for itself; and what else it does is not denied.
#[test]
fn what_a_chat_began_after_it_gave_its_work_away_is_its_own() {
	let project = of_two_chats();
	project.ask("two", "take", &json!({"which": "one yes"}));
	let tree = project.ground.worktree("own-new");
	project.ask(
		"one",
		"tool",
		&json!({"tool": "piece", "input":
		{"action": "start", "name": "Own new thing", "worktree": tree}}),
	);
	let mut shown = Shown::new(&project, (150, 50));
	shown.see("Own new thing");
	shown.press("T");
	shown.see("What the board shows");
	shown.click("Zed trial");
	shown.press_for(ENTER, " › Zed trial");
	let text = shown.lose("Own new thing");
	assert!(text.contains("Refund window"), "it was taken over: {text}");
	assert!(text.contains("Hidden of other chats: 1 piece"), "{text}");
	shown.quit();
}

/// So is a ticket, while those of before went along; and neither what is long
/// done and off the board nor a plan is told wrongly.
#[test]
fn what_is_hidden_of_a_chat_is_told_as_it_is() {
	let project = of_two_chats();
	let path = project.home().join(".claude/ledger-pane/bin/answer.json");
	let text = fs::read_to_string(&path).expect("it reads");
	let mut answer: Value = serde_json::from_str(&text).expect("it is JSON");
	let ticket = |name: &str, at: &str| {
		json!({"name": name, "title": name, "status": "open",
			"is_bead": false, "topic": "shop", "raised_by_session": "one",
			"tracked_at": at})
	};
	answer["tickets"] = json!([
		ticket("gh old#1", "2020-01-01T00:00:00Z"),
		ticket("gh new#2", "2999-01-01T00:00:00Z")
	]);
	fs::write(&path, answer.to_string()).expect("it is written");
	project.ask("two", "take", &json!({"which": "one yes"}));
	let plan = json!({"tool": "plan", "input": {"action": "create",
		"name": "One", "rows": [{"label": "A", "title": "Words"}]}});
	project.ask("one", "tool", &plan);
	let mut shown = Shown::new(&project, (150, 50));
	shown.see("gh new#2");
	shown.press("T");
	shown.see("What the board shows");
	shown.click("Zed trial");
	shown.press_for(ENTER, " › Zed trial");
	let text = shown.lose("gh new#2");
	assert!(text.contains("gh old#1"), "{text}");
	assert!(text.contains("What other chats have is hidden"), "{text}");
	shown.quit();
}

/// A row of another's plan that has no piece stood on the board, and is said to
/// be hidden.
#[test]
fn a_hidden_row_of_a_plan_is_told() {
	let project = of_two_chats();
	project.ask(
		"two",
		"tool",
		&json!({"tool": "piece", "input":
		{"action": "drop", "piece": "W-06", "why": "not needed"}}),
	);
	project.ask(
		"two",
		"tool",
		&json!({"tool": "plan", "input":
		{"action": "create", "name": "Two", "rows":
			[{"label": "A", "title": "Words of two"}]}}),
	);
	project.ask(
		"two",
		"tool",
		&json!({"tool": "plan", "input":
		{"action": "begin", "row": "A"}}),
	);
	let mut shown = Shown::new(&project, (150, 50));
	shown.see("Words of two");
	shown.press("T");
	shown.see("What the board shows");
	shown.click("Checkout rewrite");
	shown.press_for(ENTER, " › Checkout rewrite");
	let text = shown.lose("Words of two");
	assert!(text.contains("Hidden of other chats: "), "{text}");
	assert!(text.contains("1 plan row"), "{text}");
	shown.quit();
}

/// A topic is of the ledger alone: what is at work stays in view.
#[test]
fn one_topic_changes_only_what_is_shown_of_the_ledger() {
	let project = of_two_chats();
	let mut shown = Shown::new(&project, (150, 50));
	shown.see("Editor window");
	// A click on what is shown opens the list too.
	shown.rest();
	shown.click("editors, shop");
	shown.see("What the board shows");
	shown.click("topic old-site");
	shown.press_for(ENTER, "What of the old site?");
	let text = shown.see(" › topic old-site");
	assert!(!text.contains("Which editor first?"), "{text}");
	assert!(text.contains("Editor window"), "{text}");
	assert!(text.contains("Refund window"), "{text}");
	assert!(text.contains("[All 1]"), "{text}");
	shown.press("\x1b");
	shown.lose("What of the old site?");
	shown.see("Which editor first?");
	shown.quit();
}

/// A project of many topics does not fill the head of the board with them, nor
/// the line of what is left out.
#[test]
fn many_topics_are_counted_and_not_all_named() {
	let project = Project::at_work();
	old_questions(&project, true, false);
	let path = project.home().join(".claude/ledger-pane/bin/answer.json");
	let text = fs::read_to_string(&path).expect("it reads");
	let mut answer: Value = serde_json::from_str(&text).expect("it is JSON");
	for number in 0..8 {
		answer["decisions"][number]["topic"] =
			json!(format!("old-{}", number / 2));
	}
	let with = |own: usize| {
		let mut all = answer.clone();
		let chats = (0..own)
			.map(|it| json!({"id": "one", "topic": format!("topic-{it}")}));
		all["chats"] = chats.collect();
		fs::write(&path, all.to_string()).expect("it is written");
	};
	with(2);
	let mut shown = Shown::new(&project, (128, 44));
	shown.see(" › topic-0, topic-1 ");
	shown.see(
		"of other topics: 9 in bulk-bead-review, 2 in old-0, 2 in old-1, \
		 5 in 3 others",
	);
	with(9);
	shown.see(" › 9 topics");
	assert!(!shown.text().contains("topic-0"), "{}", shown.text());
	shown.quit();
}

/// A ledger that does not tell a session's topic yet has it by what that asked.
#[test]
fn an_older_ledger_tells_the_topic_by_what_the_session_asked() {
	let project = Project::at_work();
	old_questions(&project, false, true);
	let mut shown = Shown::new(&project, (128, 44));
	shown.see("T shows 16 more, of other topics: 16 in bulk-bead-review");
	// Of tickets it does not tell, and an option it does not know is not given.
	shown.see("Bead ps-old");
	shown.press("ll");
	shown.see("[Beads 2]");
	shown.press(ENTER);
	let text = shown.see("LEDGER OPEN AT ps-new ON beads WITH");
	assert!(!text.contains("--topic"), "{text}");
	shown.press(ENTER);
	shown.see("[Beads 2]");
	shown.quit();
	// One that asked nothing at all leaves nothing out, and says so.
	let project = Project::at_work();
	old_questions(&project, false, false);
	let path = project.home().join(".claude/ledger-pane/bin/answer.json");
	let text = fs::read_to_string(&path).expect("it reads");
	let text = text.replacen("bulk-bead-review", "round9", 1);
	fs::write(&path, text).expect("it is written");
	let mut shown = Shown::new(&project, (128, 44));
	shown.see("does not tell the topic of the work here");
	shown.see("Old question");
	shown.quit();
}

/// Those that wait for others are named by where they were asked.
#[test]
fn questions_of_other_sessions_say_whose_they_are() {
	let project = Project::at_work();
	let path = project.home().join(".claude/ledger-pane/bin/answer.json");
	let text = fs::read_to_string(&path).expect("it reads");
	let mut answer: serde_json::Value =
		serde_json::from_str(&text).expect("it is JSON");
	let asked = answer["decisions"][0].clone();
	let all = answer["decisions"].as_array_mut().expect("a list");
	for (id, topic) in [("D-1", "parser"), ("D-2", "parser"), ("D-3", "")] {
		let mut other = asked.clone();
		other["id"] = json!(id);
		other["raised_by_session"] = json!("two");
		other["topic"] = if topic.is_empty() {
			json!(null)
		} else {
			json!(topic)
		};
		all.push(other);
	}
	fs::write(&path, answer.to_string()).expect("it is written");
	let page = project.tool("state", json!({})).to_string();
	let words = "3 questions of other sessions of this project: 1 in no \
		topic, 2 in ";
	assert!(page.contains(words) && page.contains("parser"), "{page}");
}

/// The worktree of a piece, by its number.
fn worktree(project: &Project, number: u32) -> std::path::PathBuf {
	let store = project.ground.store();
	let asked = "SELECT worktree FROM pieces WHERE number = ?1";
	let found: String = store
		.read()
		.query_row(asked, [number], |row| row.get(0))
		.expect("it has a worktree");
	found.into()
}

/// What an agent left is told by what is there now, and by whether it handed in.
#[test]
fn an_agent_that_handed_in_is_not_called_unfinished() {
	let project = Project::at_work();
	let agents = |told: &serde_json::Value| {
		project.ask("one", "agents", &json!({"told": told}));
	};
	let tree = worktree(&project, 5);
	let tree = tree.as_path();
	fs::write(tree.join("left.txt"), "1").expect("it is written");
	let end = |id: &str, has_reported: bool| {
		agents(&json!([
			{"what": "began", "id": id, "title": "W-05 the mend", "task": "W-05"},
			{"what": "ended", "id": id, "how": "completed",
				"has_reported": has_reported}]));
	};
	let page = || project.tool("state", json!({})).to_string();
	agents(&json!([{"what": "ended", "id": "a2", "how": "completed",
		"has_reported": true}]));
	end("c1", true);
	assert!(
		page().contains("handed in, not committed: the mend"),
		"{}",
		page()
	);
	common::git(tree, &["add", "-A"]);
	common::git(tree, &["commit", "-qm", "It"]);
	assert!(!page().contains("handed in"), "{}", page());
	assert!(!page().contains("unfinished"), "{}", page());
}

/// A reload of the plugin is no end of the session: who still works is known
/// all the while, and a second is not started on the same work.
#[test]
fn agents_stay_known_when_the_plugin_is_loaded_again() {
	let project = Project::at_work();
	let start = |agents: &[&str]| {
		project.ask("one", "tick", &json!({"is_start": true, "agents": agents}))
	};
	let page = || project.tool("state", json!({})).to_string();
	assert!(page().contains("2 agents at work"), "{}", page());
	start(&["a1", "a2"]);
	assert!(page().contains("2 agents at work"), "{}", page());
	start(&["a1"]);
	assert!(page().contains("1 agent at work"), "{}", page());
	start(&[]);
	assert!(page().contains("no agents at work"), "{}", page());
}

/// The plan has a screen, each of its rows too, and beads are seen there.
#[test]
fn the_plan_is_a_screen_of_the_view() {
	let project = Project::at_work();
	project.tool(
		"plan",
		json!({"action": "create", "name": "Shop", "about": "Till by till.",
			"rows": [
				{"label": "A", "title": "Refunds", "waits_for": ["D-7KQ2"]},
				{"label": "B", "title": "Search", "target": "first release"},
				{"label": "C", "title": "Later", "after": ["B"]}]}),
	);
	project.tool(
		"piece",
		json!({"action": "change", "piece": "W-05", "rows": ["B"]}),
	);
	let mut shown = Shown::new(&project, (128, 44));
	shown.see("Plan P-1 Shop: 0 of 3 done · now B");
	shown.see("[All 5]");
	shown.see("Beads 0");
	shown.press("p");
	shown.see("Till by till.");
	shown.see("? A  Refunds");
	shown.see("waits for the person's answer, D-7KQ2");
	shown.see("▶ B  Search");
	shown.see("W-05 open · first release");
	shown.see("after B");
	shown.press(DOWN);
	shown.press(ENTER);
	shown.see("W-05  Search index");
	shown.press(ENTER);
	shown.see("Search index");
	shown.quit();
}

/// The person puts rows into releases by a key, closes a list, and sees how far
/// each is; the board names the one that is under way.
#[test]
fn a_release_is_picked_for_a_row_and_its_list_closed() {
	let project = Project::at_work();
	project.tool(
		"plan",
		json!({"action": "create", "name": "Shop", "about": "Till by till.",
			"rows": [
				{"label": "A", "title": "Refunds"},
				{"label": "B", "title": "Search", "after": ["A"]},
				{"label": "C", "title": "Later"}]}),
	);
	let mut shown = Shown::new(&project, (128, 44));
	shown.see("Plan P-1 Shop");
	shown.press("p");
	shown.see("○ A  Refunds");
	shown.lose("Releases");
	shown.press_for("r", "The new name of the plan:");
	shown.press("s");
	shown.press(ENTER);
	shown.see("P-1 is called Shops now");
	shown.see("P-1 Shops");
	// The first one is made with its first row.
	shown.press(DOWN);
	shown.press_for("t", "B Search goes into which release?");
	shown.lose("1-9 pick");
	shown.press("n");
	shown.see("The name of the new release");
	shown.press("1.0");
	shown.press(ENTER);
	shown.see("B goes into 1.0");
	shown.see("· 1.0  list open");
	shown.see("0 of 1 built · 1 to do · needs A, not in it");
	shown.keep("releases-in-the-plan");
	// The next picks from those there are.
	shown.press(DOWN);
	shown.press("t");
	shown.see("C Later goes into which release?");
	shown.see("1  1.0");
	shown.keep("release-pick");
	shown.press("1");
	shown.see("0 of 2 built");
	shown.click("list open");
	shown.press(ENTER);
	shown.see("Needed, and not in it");
	shown.see("B comes after it");
	shown.keep("release");
	shown.press("c");
	shown.see("The list of 1.0 is closed: a session has to ask you");
	shown.see("list closed by you");
	project.tool(
		"plan",
		json!({"action": "release", "target": "1.0", "step": "begin"}),
	);
	shown.press("\x1b");
	shown.see("▶ 1.0  list closed by you");
	// Out of it again: none is a choice too.
	shown.click("C  Later");
	shown.press_for("t", "1  1.0  list closed");
	shown.press("0");
	shown.see("C is in no release now");
	shown.press("p");
	shown.see("Release 1.0 · 0 of 1 built");
	shown.quit();
}

/// A piece says which row of the plan it is of, and leads there and back; one
/// of none says so, and nothing is said where there is no plan.
#[test]
fn a_piece_names_its_row_of_the_plan() {
	let project = Project::at_work();
	let open = |piece: &str, wanted: &str| {
		let mut shown = Shown::new(&project, (128, 44));
		shown.see("In development");
		shown.click(piece);
		shown.press_for(ENTER, "What happened");
		shown.see(wanted);
		shown
	};
	let mut shown = open("Search index", "Steps");
	assert!(!shown.see("Now").contains("Plan  "), "there is none");
	shown.quit();
	let plan = |session: &str, name: &str, title: &str| {
		let input = json!({"action": "create", "name": name,
			"rows": [{"label": "B", "title": title}]});
		let given = json!({"tool": "plan", "input": input});
		project.ask(session, "tool", &given);
	};
	plan("one", "Shop", "Better words");
	open("Search index", "Plan  not in the plan").quit();
	project.tool(
		"piece",
		json!({"action": "change", "piece": "W-05", "rows": ["B"]}),
	);
	let mut shown =
		open("Search index", "Plan  P-1.1  B  Better words · in progress");
	// It stands out in its own color, and so is not what is selected at first:
	// Enter pressed at once is not to lead away from the piece.
	let screen = shown.screen.screen();
	let color = (0..screen.size().0).find_map(|row| {
		let text = screen.contents_between(row, 0, row, screen.size().1);
		let at = text
			.find("Plan  P-1.1")
			.map(|it| text[..it].chars().count())?;
		let cell = screen.cell(row, u16::try_from(at).ok()?)?;
		Some((cell.fgcolor(), cell.bold()))
	});
	assert_eq!(color, Some((vt100::Color::Idx(6), true)));
	shown.see("Enter opens it");
	shown.click("Plan  P-1.1");
	shown.press_for(ENTER, "Its work");
	shown.press_for("\x1b", "Plan  P-1.1  B  Better words");
	shown.quit();
	// Another session's plan, made last, is the one that is shown then.
	plan("two", "Papers", "A guide");
	let mut shown = open("Search index", "Plan  P-1.1 · of another plan");
	shown.click("Plan  P-1.1");
	shown.press_for(ENTER, "Better words");
	shown.press_for("\x1b", "Plan  P-1.1  B  Better words");
	shown.quit();
}

/// Two sessions may each keep a plan here, and one that is closed can still be
/// read.
#[test]
fn every_plan_of_the_project_can_be_looked_at() {
	let project = Project::at_work();
	let plan = |session: &str, input: Value| {
		let given = json!({"tool": "plan", "input": input});
		project.ask(session, "tool", &given);
	};
	let make = |session: &str, name: &str, row: &str| {
		plan(
			session,
			json!({"action": "create", "name": name,
				"rows": [{"label": "A", "title": row}]}),
		);
	};
	make("one", "Old shop", "Old refunds");
	plan("one", json!({"action": "close"}));
	make("two", "Search", "Better words");
	make("one", "Shop", "Refunds");
	let mut shown = Shown::new(&project, (128, 44));
	shown.see("Plan P-3 Shop");
	shown.press("p");
	shown.see("A  Refunds");
	shown.press("l");
	let text = shown.see("closed ");
	for words in ["P-3   Shop  the work at hand", "0 of 1 done"] {
		assert!(text.contains(words), "{words:?} is not in {text}");
	}
	let at = |words: &str| text.find(words).expect("it is listed");
	assert!(at("P-3 ") < at("P-2 ") && at("P-2 ") < at("P-1 "), "{text}");
	shown.click("P-2   Search");
	shown.press_for(ENTER, "Better words");
	shown.press_for("l", "P-1   Old shop");
	shown.click("P-1   Old shop");
	shown.press_for(ENTER, "Old refunds");
	// The board is of the work at hand, and so is its plan again.
	shown.press_for("\x1b", "Plan P-3 Shop");
	shown.press_for("p", "A  Refunds");
	shown.quit();
}

/// The limits are the account's: told by one session, known to all.
#[test]
fn the_subscriptions_limits_are_shown_and_told_of_once() {
	let project = Project::at_work();
	let later =
		foreman::text::Moment(foreman::text::Moment::now().0 + 40 * 60 * 1000);
	let at = jiff::Timestamp::from_millisecond(later.0).expect("a time");
	let tell = |percent: f64| {
		let limits = json!([{"kind": "five_hour", "percentUsed": percent,
			"resetsAt": at.to_string()}, {"kind": "seven_day",
			"percentUsed": 31}]);
		project.ask("one", "tick", &json!({"limits": limits}))["news"]
			.to_string()
	};
	assert!(!tell(62.0).contains("subscription"));
	let page = project.tool("state", json!({})).to_string();
	assert!(page.contains("used: 5 h 62%, starts anew "), "{page}");
	assert!(page.contains(" · week 31%"), "{page}");
	let news = tell(91.0);
	assert!(news.contains("nearly used up: 5 h 91%"), "{news}");
	assert!(news.contains("on W-04 (a1)"), "{news}");
	assert!(!tell(93.0).contains("nearly"));
}

/// Where Claude is billed by use, the board says what that comes to.
#[test]
fn what_work_costs_is_on_the_board_and_in_the_piece() {
	let project = Project::at_work();
	fs::write(
		project.home().join(".claude/foreman.toml"),
		"[cost]\ndollars_a_day = 5\n",
	)
	.expect("it is written");
	let cost = json!({"usd": 12.5, "since": 0, "run": 1});
	project.ask(
		"one",
		"agents",
		&json!({"cost": cost, "told": [
			{"what": "costs", "costs": [{"id": "a1", "usd": 1.75}]}]}),
	);
	let mut shown = Shown::new(&project, (128, 40));
	let text = shown.see("Cost, estimated: today $12.50 of $5.00");
	shown.keep("cost");
	assert!(text.contains("$12.50 with its agents"), "{text}");
	shown.press(ENTER);
	let text = shown.see("$1.75 so far by its agents, estimated");
	assert!(text.contains(" · $1.75"), "{text}");
	shown.press("P");
	shown.see("$12.50 in ");
	shown.quit();
	// The month is there in a low window too, and in a narrow one.
	for size in [(128, 20), (80, 40)] {
		let mut shown = Shown::new(&project, size);
		let month = foreman::text::Moment::now().month_name();
		shown.see(&format!("today $12.50 of $5.00 · {month} $12.50"));
		shown.quit();
	}
}

/// The page on cost has every chat on this computer, by whom, by project, by
/// piece and by day, and the months before this one.
#[test]
fn the_page_on_cost_says_where_it_went() {
	let project = Project::at_work();
	fs::write(
		project.home().join(".claude/foreman.toml"),
		"[cost]\ndollars_a_month = 40\n",
	)
	.expect("it is written");
	let opus = "claude-opus-5-6";
	let now = foreman::text::Moment::now();
	let chat = common::Chat::new(&project.home(), "two", &project.ground.root);
	chat.answers("m1", opus, &now.day(), 100);
	chat.agent("r1", ["general-purpose", "Review the refunds", "Look"])
		.answers("m2", opus, &now.day(), 300);
	chat.agent("a1", ["general-purpose", "Fix 3 findings", "W-04"])
		.answers("m3", "claude-sonnet-5-6", &now.day(), 200);
	let before = format!("{}-15", now.months_before(1));
	chat.answers("m0", opus, &before, 1000);
	let cost = json!({"usd": 0.5, "since": 0, "run": 1});
	project.ask("one", "cost", &json!({"cost": cost}));

	let mut shown = Shown::new(&project, (128, 50));
	shown.see("Cost, estimated");
	shown.press("$");
	let text = shown.see("$10.50 of $40.00  26%");
	shown.keep("spending");
	let has = |name: &str, ends: &str| {
		assert!(
			text.lines()
				.any(|it| it.contains(name) && it.contains(ends)),
			"{name} {ends}: {text}"
		);
	};
	has("today", "$10.50");
	has("the chats themselves", "$2.00   19%");
	has("their agents", "$8.00   76%");
	has("reviewers", "$6.00   57%");
	has("workers on pieces", "$2.00   19%");
	has("not told apart", "$0.50    5%");
	has("sonnet-5-6", "$2.00   19%");
	has("W-04  Refund window", "$2.00   19%");
	has("chat of ", "$10.00   95%");
	shown.press(LEFT);
	shown.see("$20.00 of $40.00  50%");
	// There is none before that.
	shown.press(LEFT);
	shown.press(RIGHT);
	shown.see("$10.50 of $40.00  26%");
	shown.press(ESC);
	shown.see("Committed");
	shown.quit();
}

/// With a subscription it is the limits and the shares, and no dollars.
#[test]
fn the_page_on_use_has_no_dollars_with_a_subscription() {
	let project = Project::at_work();
	let now = foreman::text::Moment::now();
	let half = jiff::Timestamp::from_millisecond(now.0 + 302_400_000)
		.expect("a time")
		.to_string();
	let limits = json!([{"kind": "seven_day", "percentUsed": 60,
		"resetsAt": half}]);
	project.ask("one", "tick", &json!({"limits": limits}));
	let chat = common::Chat::new(&project.home(), "two", &project.ground.root);
	chat.answers("m1", "claude-opus-5-6", &now.day(), 1200);
	let mut shown = Shown::new(&project, (128, 50));
	shown.see("Subscription used");
	shown.press("$");
	let text = shown.see("the chats themselves");
	shown.keep("use");
	assert!(text.contains("60% used, 50% of its time gone"), "{text}");
	assert!(text.contains("1.2M  100%"), "{text}");
	assert!(!text.contains('$'), "{text}");
	shown.quit();
}

/// A worker says by its name when it compacts, an agent of the person's in its
/// file, and any other is seen to.
#[test]
fn an_agent_is_as_full_as_its_own_limit_says() {
	let project = Project::at_work();
	let folder = project.home().join(".claude/agents/mine");
	fs::create_dir_all(&folder).expect("it is made");
	fs::write(
		folder.join("careful.md"),
		"---\nname: careful\nautoCompactWindow: 183000 # to 150k\n---\nDo.\n",
	)
	.expect("it is written");
	let agents = |told: serde_json::Value| {
		project.ask("one", "agents", &json!({"told": told}));
	};
	let began = |id: &str, kind: &str| {
		json!({"what": "began", "id": id, "title": id, "task": "W-05",
			"kind": kind, "reserve": 33_000})
	};
	agents(json!([
		began("b1", "foreman:worker-120k"),
		began("b2", "careful"),
		began("b3", "general-purpose"),
		{"what": "sizes", "sizes": [
			{"id": "b1", "tokens": 90_000, "window": 1_000_000},
			{"id": "b2", "tokens": 75_000, "window": 1_000_000},
			{"id": "b3", "tokens": 75_000, "window": 1_000_000}]},
	]));
	let page = project.page_with(&json!([
		{"id": "b1", "tokens": 90_000, "window": 1_000_000},
		{"id": "b2", "tokens": 75_000, "window": 1_000_000},
		{"id": "b3", "tokens": 75_000, "window": 1_000_000}]));
	assert!(page.contains("context 90k, compacts at 120k (75%) (b1)"));
	assert!(page.contains("context 75k, compacts at 150k (50%) (b2)"));
	assert!(page.contains("context 75k of 1M (7%) (b3)"));
	let tree = worktree(&project, 5);
	fs::write(tree.join("own.txt"), "1").expect("it is written");
	common::git(&tree, &["add", "-A"]);
	common::git(&tree, &["commit", "-qm", "Its own"]);
	fs::write(tree.join("next.txt"), "1").expect("it is written");
	let thrice = |id: &str| {
		agents(json!(vec![json!({"what": "compacted", "id": id}); 3]));
		project.news("one")
	};
	let news = thrice("b2");
	assert!(news.contains("(b2) has been compacted 3 times"), "{news}");
	// What was there before it began is not its own.
	assert!(news.contains("Since it began there are "), "{news}");
	assert!(news.contains(" and 1 file not committed. If"), "{news}");
	// Nothing came since this one began, whatever lies there.
	let folder = project.piece("Look around", "look", 1);
	fs::write(folder.join("old.txt"), "1").expect("it is written");
	thread::sleep(Duration::from_millis(1100));
	agents(json!([{"what": "began", "id": "b9", "title": "Look",
		"task": "W-06"}]));
	let news = thrice("b9");
	assert!(
		news.contains("Nothing in the worktree has changed since it began"),
		"{news}"
	);
	assert!(!news.contains("(b2)"), "{news}");
	// Of one that works on no piece, foreman cannot say that.
	agents(json!([{"what": "began", "id": "b8", "title": "Look",
		"task": ""}]));
	let news = thrice("b8");
	assert!(news.contains("(b8)"), "{news}");
	assert!(!news.contains("in the worktree has changed"), "{news}");
	// What the person set for all counts for each, unless its own is less.
	let mut all = began("b4", "general-purpose");
	all["window"] = json!(200_000);
	agents(json!([all]));
	let page = project.page_with(&json!([
		{"id": "b4", "tokens": 50_000, "window": 1_000_000}]));
	assert!(page.contains("50k, compacts at 167k (29%) (b4)"), "{page}");
	// A limit that nothing told of is known once it was met. One that is met
	// where it was expected stays.
	agents(json!([
		{"what": "compacted", "id": "b3", "before": 167_000},
		{"what": "compacted", "id": "b1", "before": 118_000},
		{"what": "sizes", "sizes": [
			{"id": "b1", "tokens": 30_000, "window": 1_000_000},
			{"id": "b3", "tokens": 30_000, "window": 1_000_000}]},
	]));
	let now = project.page_with(&json!([
		{"id": "b1", "tokens": 30_000, "window": 1_000_000},
		{"id": "b3", "tokens": 30_000, "window": 1_000_000}]));
	assert!(
		now.contains("30k, compacts at 167k (17%), compacted 1×"),
		"{now}"
	);
	assert!(
		now.contains("30k, compacts at 120k (25%), compacted 1×"),
		"{now}"
	);
}

/// What every agent keeps, and what its session wants kept besides.
#[test]
fn an_agents_summary_is_told_what_to_keep() {
	let project = Project::at_work();
	let keeps = || {
		let said = project.ask("one", "agent_compacting", &json!({"id": "a1"}));
		said["text"].as_str().expect("it says").to_owned()
	};
	assert!(keeps().contains("the task it was given"));
	assert!(keeps().contains("piece W-04, Refund window: branch refund"));
	assert!(!keeps().contains("above all"));
	let mut words = json!({"agent": "a1", "keep": "The lock-order rule."});
	// The size that the record has of it may be an old one.
	let said = project.ask("one", "compacting", &words);
	let text = said["text"].as_str().expect("it says");
	assert!(text.contains("kept for \"Fix 3 findings\": its"), "{text}");
	words["sizes"] = json!([{"id": "a1", "tokens": 145_000,
		"window": 200_000}]);
	let said = project.ask("one", "compacting", &words);
	assert_eq!(said["is_for_agent"], true);
	let text = said["text"].as_str().expect("it says");
	assert!(text.contains("145k of 200k as of "), "{text}");
	assert!(keeps().contains("above all:\nThe lock-order rule."));
	// Only for an agent of its own that is there; and nothing is said of one
	// that nobody knows.
	let given = |session: &str, id: &str| {
		let given = json!({"session": session, "folder": project.ground.root,
			"agent": id, "keep": "x"});
		foreman::ask::answer(&project.home(), "compacting", &given)
	};
	assert!(given("one", "zz").is_err() && given("two", "a1").is_err());
	let unknown = project.ask("one", "agent_compacting", &json!({"id": "zz"}));
	assert!(unknown.is_null());
}

#[test]
fn a_failed_part_opens_its_own_log() {
	let project = Project::at_work();
	fs::write(
		project.home().join(".claude/foreman.toml"),
		"[full]\nparts = [\"docs\", \"tests\"]\n",
	)
	.expect("it is written");
	for (part, says, code) in [("docs", "a dead link", 1), ("tests", "fine", 0)]
	{
		let line = format!("echo {says}; exit {code}");
		let ran = std::process::Command::new(env!("CARGO_BIN_EXE_foreman"))
			.env_remove("FOREMAN_JOB")
			.args(["run", "--piece", "W-05", "--as", "full", "--part", part])
			.args(["--", "sh", "-c", &line])
			.current_dir(project.ground.folder.join("tree search"))
			.env("HOME", project.home())
			.stdout(std::process::Stdio::null())
			.status()
			.expect("it runs");
		assert_eq!(ran.code(), Some(code));
	}
	let mut shown = Shown::new(&project, (128, 44));
	shown.see("Search index");
	shown.press(DOWN);
	shown.press(ENTER);
	// With its time, the job is known too.
	shown.see("exit code 1, ");
	shown.press(DOWN);
	shown.press(DOWN);
	shown.press(ENTER);
	shown.see("a dead link");
	shown.quit();
}

#[test]
fn colors_change_in_an_open_view_and_a_mistake_is_named() {
	let project = Project::at_work();
	let mut shown = Shown::new(&project, (128, 40));
	shown.see("Refund window");
	let at = |shown: &Shown| {
		let cell = shown.screen.screen().cell(39, 100).expect("a cell");
		cell.bgcolor()
	};
	assert_eq!(at(&shown), vt100::Color::Default);
	let path = project.home().join(".claude/foreman/view.toml");
	let text = "background = \"#16181d\"\n[colors]\nlandd = \"red\"\n";
	fs::write(path, text).expect("it is written");
	shown.see("view.toml, line 3: there is no tag \"landd\"");
	assert_eq!(at(&shown), vt100::Color::Rgb(0x16, 0x18, 0x1d));
	shown.quit();
}

#[test]
fn every_screen_opens_and_goes_back() {
	let project = Project::at_work();
	let mut shown = Shown::new(&project, (128, 40));
	shown.see("Refund window");
	for (key, words) in [
		("P", "Enter opens one"),
		("e", "newest first"),
		("s", "Session of"),
		("h", "Nothing yet. a on the board"),
	] {
		shown.press(key);
		shown.see(words);
		shown.press(key);
		shown.see("Committed");
	}
	shown.press("x");
	shown.see("Select a job, a follow-up or an approval");
	shown.press(UP);
	shown.press("v");
	shown.until("stacked", |text| {
		!text.lines().any(|line| {
			line.contains("In development") && line.contains("Committed")
		})
	});
	shown.quit();
}

/// Stands in for the person's editor: it writes down what it was given.
fn editor(project: &Project) -> PathBuf {
	let told = project.home().join("told");
	let program = project.home().join("my editor");
	let script = format!("#!/bin/sh\necho \"$@\" >> '{}'\n", told.display());
	fs::write(&program, script).expect("it is written");
	let mode = fs::Permissions::from_mode(0o755);
	fs::set_permissions(&program, mode).expect("it may be run");
	fs::write(
		project.home().join(".claude/foreman.toml"),
		"[open]\neditor = \"~/my editor\"\n",
	)
	.expect("it is written");
	told
}

/// A file that is named opens by a key and by a click, that of the piece's own
/// worktree; where several may be meant, the person says which.
#[test]
fn a_file_that_is_named_opens_in_the_editor() {
	let project = Project::at_work();
	let told = editor(&project);
	let tree = project.ground.folder.join("tree refund");
	let tree = tree.canonicalize().expect("it is there");
	fs::create_dir_all(tree.join("docs/old")).expect("made");
	for name in [
		"docs/refunds-brief.md",
		"docs/old/rules.md",
		"docs/rules.md",
	] {
		commit(&tree, name, "x");
	}
	let opened = |shown: &mut Shown, name: &str| {
		shown.see("is open in my editor");
		let text = fs::read_to_string(&told).expect("it was started");
		let path = tree.join(name);
		assert_eq!(text.lines().last(), Some(&*path.display().to_string()));
	};
	let mut shown = Shown::new(&project, (128, 44));
	shown.see("Refund window");
	shown.press_for("o", "docs/refunds-brief.md is open in my editor");
	opened(&mut shown, "docs/refunds-brief.md");
	shown.press(ENTER);
	shown.see("read: docs/refunds-brief.md");
	fs::remove_file(&told).expect("it goes");
	shown.click("refunds-brief.md");
	opened(&mut shown, "docs/refunds-brief.md");
	project.tool(
		"follow_up",
		json!({"action": "add", "piece": "W-04", "what": "Mend rules.md"}),
	);
	shown.see("Mend rules.md");
	shown.click("rules.md");
	shown.see("Which file?");
	shown.see("1  docs/old/rules.md");
	shown.press("2");
	opened(&mut shown, "docs/rules.md");
	shown.quit();
}

/// A row of the plan leads to the text of its beads, and that to its files.
#[test]
fn a_bead_of_the_plan_is_read_and_its_files_open() {
	let project = Project::at_work();
	let told = editor(&project);
	commit(&project.ground.root, "guide.md", "x");
	fs::create_dir(project.ground.root.join(".beads")).expect("made");
	let bin = project.home().join("bin");
	fs::create_dir(&bin).expect("made");
	let one = json!([{"id": "ps-9", "title": "Say how", "status": "open",
		"issue_type": "task", "description": "First.\n\nThen guide.md:4 too.",
		"notes": "Asked for twice."}]);
	let script = format!("#!/bin/sh\ncat <<'E'\n{one}\nE\n");
	fs::write(bin.join("bd"), script).expect("it is written");
	let mode = fs::Permissions::from_mode(0o755);
	fs::set_permissions(bin.join("bd"), mode).expect("it may be run");
	project.tool(
		"plan",
		json!({"action": "create", "name": "Shop", "rows": [
			{"label": "A", "title": "Refunds", "tickets": ["ps-9"]}]}),
	);
	let mut shown = Shown::with(&project, (128, 44), Some(&bin));
	shown.see("Plan P-1 Shop");
	shown.press("p");
	shown.see("A  Refunds");
	shown.press(ENTER);
	shown.see("Enter reads it");
	shown.press_for(ENTER, "Asked for twice.");
	let text = shown.see("ps-9 Say how");
	assert!(
		text.contains("open · task") && text.contains("NOTES"),
		"{text}"
	);
	shown.press_for("o", "guide.md:4 is open in my editor");
	assert!(fs::read_to_string(told).expect("told").contains("guide.md"));
	shown.press("\x1b");
	shown.see("Enter reads it");
	shown.quit();
}

/// A name at the end of a row is read by itself, whatever stands to the right of
/// it; and files that are found only once the person has gone on to another row
/// are not offered there.
#[test]
fn a_file_is_that_of_the_row_it_was_asked_on() {
	let project = Project::at_work();
	let told = editor(&project);
	let root = &project.ground.root;
	fs::create_dir_all(root.join("docs/old")).expect("made");
	commit(root, "docs/rules.md", "x");
	commit(root, "docs/old/rules.md", "x");
	let bin = project.home().join("bin");
	fs::create_dir(&bin).expect("made");
	let path = env::var("PATH").expect("there is one");
	let git = env::split_paths(&path)
		.map(|folder| folder.join("git"))
		.find(|it| it.is_file())
		.expect("git is there");
	let script = format!(
		"#!/bin/sh\ncase \"$*\" in *--cached*) sleep 2;; esac\nexec '{}' \"$@\"\n",
		git.display()
	);
	fs::write(bin.join("git"), script).expect("it is written");
	let mode = fs::Permissions::from_mode(0o755);
	fs::set_permissions(bin.join("git"), mode).expect("it may be run");
	let answer = project.home().join(".claude/ledger-pane/bin/answer.json");
	let asks = |title: &str| {
		let text = fs::read_to_string(&answer).expect("it is there");
		let mut all: Value = serde_json::from_str(&text).expect("it is JSON");
		all["decisions"][0]["title"] = json!(title);
		fs::write(&answer, all.to_string()).expect("it is written");
	};
	asks("Change docs/rules.md:1");
	let mut shown = Shown::with(&project, (128, 44), Some(&bin));
	shown.see("Change docs/rules.md:1");
	shown.click("Change");
	shown.press_for("o", "docs/rules.md:1 is open in my editor");
	let text = fs::read_to_string(told).expect("it was started");
	assert!(text.contains("docs/rules.md"), "{text}");
	asks("Which rules.md counts?");
	shown.see("Which rules.md counts?");
	thread::sleep(Duration::from_millis(1500));
	shown.press_for("o", "Which file?");
	shown.press("\x1b");
	shown.lose("Which file?");
	shown.press("o");
	shown.see("Looking for the file");
	shown.press(DOWN);
	let begun = Instant::now();
	while begun.elapsed() < Duration::from_millis(3500) {
		shown.take();
		assert!(!shown.text().contains("Which file?"), "{}", shown.text());
	}
	shown.quit();
}

/// What the session is at stands at the top of the board, whether it works,
/// waits or stopped; in a low window too.
#[test]
fn the_board_says_what_the_session_does_now() {
	let project = Project::at_work();
	project.tool(
		"plan",
		json!({"action": "create", "name": "Shop", "about": "Till by till.",
			"rows": [{"label": "A", "title": "Refunds"},
				{"label": "B", "title": "Search"}]}),
	);
	project.tool("plan", json!({"action": "built", "row": "A"}));
	project.tool("plan", json!({"action": "begin", "row": "B"}));
	let at = jiff::Timestamp::now().as_millisecond() - 8 * 60_000;
	let does = |doing: Value| {
		project.ask("one", "tick", &json!({"doing": doing}));
	};
	does(json!({"is_working": true, "since": at}));
	let mut shown = Shown::new(&project, (128, 44));
	shown.see("Now  B Search · working, 8 min");
	shown.see("0 of 2 done, 1 built");
	// No piece is there for either, and the board shows them all the same.
	shown.see("begun, by the plan");
	shown.see("built, by the plan");
	let text = shown.text();
	assert!(!text.contains("Nothing waits to land"), "{text}");
	shown.click("begun, by the plan");
	shown.press(ENTER);
	shown.see("B Search");
	shown.press("\x1b");
	shown.see("0 of 2 done, 1 built");
	let runs = json!([{"id": "b1", "what": "Watch GitHub's tests"}]);
	does(json!({"is_working": false, "since": at + 1, "runs": runs}));
	shown.see("waits for: 2 agents, Watch GitHub's tests (8 min)");
	// A turn that is open and only waits: what it started in this turn stands in
	// the file that Claude Code keeps of the chat.
	let now = jiff::Timestamp::now();
	let chats = project.home().join(".claude/projects/app");
	fs::create_dir_all(&chats).expect("it is made");
	let rows = [
		json!({"type": "assistant", "message": {"content": [
			{"type": "tool_use", "id": "c1", "name": "Bash", "input":
				{"command": "gh run watch", "description": "Release 0.12.0",
				"run_in_background": true}}]}}),
		json!({"type": "user", "timestamp": now.to_string(),
			"message": {"content": [
				{"type": "tool_result", "tool_use_id": "c1"}]},
			"toolUseResult": {"backgroundTaskId": "b2"}}),
	];
	let rows = rows.map(|it| it.to_string()).join("\n");
	fs::write(chats.join("one.jsonl"), rows).expect("it is written");
	let now = now.as_millisecond();
	does(
		json!({"is_working": true, "since": now - 9000, "began": now - 9000,
		"waits_since": now}),
	);
	shown.see("tests (8 min), Release 0.12.0 (");
	does(json!({"is_working": true, "since": now - 9000,
		"began": now - 9000}));
	shown.see("Now  B Search · working, ");
	project.ask(
		"one",
		"agents",
		&json!({"told": [
			{"what": "ended", "id": "a1", "how": "completed",
				"has_reported": true},
			{"what": "ended", "id": "a2", "how": "completed",
				"has_reported": true},
			{"what": "left", "id": "a2", "is_running": true}]}),
	);
	does(json!({"is_working": false, "since": at + 2, "runs": []}));
	shown.see("Now  B Search · stopped ");
	shown.see("Write it · handed in, something of its still runs, ");
	shown.press("p");
	shown.see("● A  Refunds");
	shown.see("built, not landed");
	shown.quit();
	let mut low = Shown::new(&project, (80, 20));
	low.see("Now  B Search · stopped ");
	low.quit();
}

/// What agents left on a piece is on its page, each read whole; and the page of
/// the session names what waits for the next one.
#[test]
fn the_notes_of_agents_are_read_on_their_piece() {
	let project = Project::at_work();
	let told = json!({"told": [
		{"what": "ended", "id": "a1", "how": "completed", "has_reported": true,
			"report": "## Done.\n\nThe bound is in limits.rs.\nAll passed."},
	]});
	project.ask("one", "agents", &told);
	let page = || project.tool("state", json!({})).to_string();
	assert!(!page().contains("notes left"), "{}", page());
	let folder = project.home().join(".claude/projects/-app/one/subagents");
	fs::create_dir_all(&folder).expect("it is made");
	let said = json!({"type": "assistant", "message": {"content": [
		{"type": "text", "text": "I look at the sums."},
		{"type": "text", "text": "Half of the totals add up."}]}});
	fs::write(folder.join("agent-a3.jsonl"), said.to_string())
		.expect("it is written");
	let told = json!({"told": [
		{"what": "began", "id": "a3", "title": "Go on", "task": "W-04"},
		{"what": "ended", "id": "a3", "how": "stopped", "has_reported": false},
	]});
	project.ask("one", "agents", &told);
	let left = "notes left for the next agent: last words · Go on";
	assert!(page().contains(left), "{}", page());
	let whole = project.tool("state", json!({"piece": "W-04"}));
	assert!(whole.contains("Fix 3 findings"), "{whole}");
	assert!(whole.contains("foreman notes W-04 --agents"), "{whole}");
	let mut shown = Shown::new(&project, (128, 50));
	shown.see("Refund window");
	shown.press(ENTER);
	let text = shown.see("Notes of its agents");
	shown.keep("agent-notes");
	assert!(
		text.contains("last words  Half of the totals add up."),
		"{text}"
	);
	assert!(
		text.contains("report      Done. The bound is in limits.rs."),
		"{text}"
	);
	shown.click("report      Done. The bound is in limits.rs.");
	shown.rest();
	shown.press(ENTER);
	let text = shown.see("W-04 · report · Fix 3 findings");
	assert!(text.contains("The bound is in limits.rs."), "{text}");
	shown.press("\x1b");
	shown.see("Notes of its agents");
	shown.quit();
	let print = |words: &[&str]| {
		let done = std::process::Command::new(env!("CARGO_BIN_EXE_foreman"))
			.args(words)
			.current_dir(&project.ground.root)
			.env("HOME", project.home())
			.output()
			.expect("it runs");
		let text = |bytes| String::from_utf8(bytes).expect("it is text");
		(text(done.stdout), text(done.stderr))
	};
	let (text, _) = print(&["notes", "W-04", "--agents"]);
	let at = |words| text.find(words).unwrap_or_else(|| panic!("{text}"));
	assert!(at("[report") < at("[last words"), "the newest last: {text}");
	// The text for a pull request has nothing of them.
	let (text, beside) = print(&["notes", "W-04"]);
	assert!(!text.contains("limits.rs"), "{text}");
	assert!(beside.contains("its agents left 2 notes too"), "{beside}");
}

/// Nothing goes without a yes, and a copy can be taken back.
#[test]
fn finished_work_is_cleaned_up_after_a_copy_and_a_yes() {
	let project = Project::at_work();
	let mut shown = Shown::new(&project, (128, 40));
	shown.see("Login limits");
	shown.press("A");
	shown.press_for("y", "You have seen all that landed");
	shown.press_for("h", "D clean up");
	shown.press_for("D", "The whole project");
	let text = shown.see("not now: ");
	assert!(text.contains("[x] Output of finished jobs"), "{text}");
	assert!(text.contains("[ ] The whole project"), "{text}");
	// What was finished just now is not a week old.
	shown.press_for("d", "nothing of that to delete");
	// To the age, and around to any time.
	shown.press("\x1b[F");
	shown.press_for(" ", "[more than 30 days ago]");
	shown.press_for(" ", "[any time]");
	shown.see("2 finished pieces");
	shown.keep("cleanup");
	shown.press_for("d", "You saved no copy");
	shown.press("n");
	shown.press_for("s", "Saved as");
	let text = shown.press_for("d", "The copy is");
	shown.keep("cleanup-asked");
	assert!(text.contains("it does not come back"), "{text}");
	let count = |table: &str| -> i64 {
		let store = project.ground.store();
		let script = format!("SELECT COUNT(*) FROM {table}");
		let count = store.read().query_row(&script, [], |row| row.get(0));
		count.expect("it counts")
	};
	let (pieces, events) = (count("pieces"), count("happened"));
	shown.press_for("y", "deleted");
	assert_eq!(count("pieces"), pieces);
	assert!(count("happened") < events);
	shown.press_for("\x1b", "Retired by you");
	shown.quit();
}

/// The person sees the sessions of every project. A session of one hears
/// nothing of the others.
#[test]
fn what_the_computer_is_busy_with_is_for_the_person_alone() {
	let project = Project::new();
	project.piece("Side", "side", 1);
	let folder = project.home().join(".claude/sessions");
	fs::create_dir_all(&folder).expect("it is made");
	// This very test stands for a session of Claude Code.
	let now = std::time::UNIX_EPOCH.elapsed().expect("it is after 1970");
	let own = std::process::id();
	let text = json!({"pid": own, "cwd": "/elsewhere/harbor-secret",
		"name": "quiet chat", "status": "busy",
		"startedAt": u64::try_from(now.as_millis()).expect("it fits")});
	fs::write(folder.join(format!("{own}.json")), text.to_string())
		.expect("it is written");
	let mut shown = Shown::of(&project.ground, (120, 40), None);
	shown.see("In development");
	shown.press("m");
	let text = shown.see("Everything else");
	assert!(
		text.contains("harbor-secret  quiet chat  working"),
		"{text}"
	);
	assert!(text.contains(" free"), "{text}");
	shown.keep("computer");
	// The view is a program that this session started.
	let text = shown.press_for("\r", &format!("{own}"));
	assert!(text.contains("harbor-secret"), "{text}");
	shown.press_for("\x1b", "Everything else");
	let page = project.tool("state", json!({}));
	let tick = project.ask("one", "tick", &json!({"is_start": true}));
	for told in [page, tick.to_string()] {
		assert!(!told.contains("harbor"), "{told}");
		assert!(!told.contains("quiet"), "{told}");
	}
	shown.quit();
}

/// The worktrees are looked at while their page is open, and one of them whole.
#[test]
fn the_worktrees_are_counted_once_their_page_is_open() {
	let project = Project::new();
	project.piece("Side", "side", 1);
	let done = project.piece("Done", "done", 1);
	project.merge("done");
	project.tool("state", json!({}));
	let built = done.join("target");
	fs::create_dir(&built).expect("it is made");
	fs::write(built.join("CACHEDIR.TAG"), "x").expect("it is written");
	fs::write(built.join("big"), vec![7; 3_000_000]).expect("it is written");
	fs::write(done.join(".gitignore"), "target/\n").expect("it is written");
	let sizes = project.home().join(".claude/foreman/sizes.json");
	let mut shown = Shown::of(&project.ground, (120, 40), None);
	shown.see("In development");
	assert!(!sizes.exists(), "nothing is counted by itself");
	shown.press("w");
	shown.see("counted just now");
	let text = shown.see("1 file not committed");
	for words in [
		"In use",
		"Has work that has not landed",
		"The main checkout",
	] {
		assert!(text.contains(words), "{words}: {text}");
	}
	shown.keep("worktrees");
	shown.press(DOWN);
	shown.press("\r");
	let text = shown.see("everything else");
	for words in [".gitignore", "target", "1 build folder"] {
		assert!(text.contains(words), "{words}: {text}");
	}
	shown.press_for("\x1b", "The main checkout");
	// What is there now is seen when it is asked for.
	fs::remove_file(done.join(".gitignore")).expect("it goes");
	shown.press("r");
	shown.see("Free: landed");
	shown.quit();
}

/// What a free worktree takes can be deleted there, after a yes to what is
/// named; and of one that is in use nothing.
#[test]
fn a_free_worktree_is_cleared_and_removed_after_a_yes() {
	let project = Project::new();
	let side = project.piece("Side", "side", 1);
	let done = project.piece("Done", "done", 1);
	project.merge("done");
	project.tool("state", json!({}));
	let exclude = project.ground.root.join(".git/info");
	fs::create_dir_all(&exclude).expect("it is made");
	fs::write(exclude.join("exclude"), "target/\n.env\n").expect("written");
	for tree in [&side, &done] {
		let built = tree.join("target");
		fs::create_dir(&built).expect("it is made");
		fs::write(built.join("CACHEDIR.TAG"), "x").expect("it is written");
		fs::write(built.join("big"), vec![7; 3_000_000]).expect("written");
	}
	fs::write(done.join(".env"), "KEY=1").expect("it is written");
	let mut shown = Shown::of(&project.ground, (120, 40), None);
	shown.see("In development");
	shown.press("w");
	shown.see("counted just now");
	shown.press("d");
	shown.see("is left as it is, in use");
	shown.press("D");
	shown.see("is left as it is, in use");
	shown.press(DOWN);
	shown.press("d");
	let text = shown.see("Delete the build folders of tree done");
	assert!(text.contains("target (3"), "{text}");
	shown.press("n");
	shown.see("Left as it is");
	assert!(done.join("target/big").exists());
	shown.press("d");
	shown.see("Delete the build folders of tree done");
	shown.press("y");
	shown.see("Deleted: the build folders of tree done");
	assert!(!done.join("target").exists());
	assert!(done.join(".env").exists() && side.join("target/big").exists());

	shown.press("D");
	let text = shown.see("Remove the worktree tree done");
	assert!(text.contains("Its branch done stays"), "{text}");
	assert!(text.contains("NO copy of these"), "{text}");
	assert!(text.contains(".env"), "{text}");
	shown.press("y");
	shown.see("Deleted: the worktree tree done");
	assert!(!done.exists() && side.exists());
	shown.quit();
}

/// A setting is changed from the page: what is written is shown first, and the
/// rest of the file stays.
#[test]
fn a_setting_is_changed_from_its_page() {
	let project = Project::new();
	let own = project.home().join(".claude/foreman.toml");
	let before = "# Mine.\n[machine]\nwait_minutes = 0 # at once\n\
	              \n[links]\nreviews = true\n";
	fs::write(&own, before).expect("it is written");
	let mut shown = Shown::of(&project.ground, (100, 40), None);
	shown.see("no orchestrator");
	shown.press(",");
	shown.see("links.reviews");
	shown.press("/");
	shown.press("wait_minutes");
	shown.press("\r");
	shown.see("How long a job waits");
	shown.press("\r");
	shown.see("counts for: [you, everywhere]");
	shown.press("\x7f");
	shown.press("x");
	shown.press("\r");
	shown.see("x is no whole number");
	shown.press("\x7f");
	shown.press("15");
	shown.press("\t");
	shown.press("\r");
	shown.see("[this project, for all]");
	shown.see("is ignored in a tracked file");
	shown.press("\x1b[Z");
	shown.press("\r");
	let text = shown.see("Write this into ~/.claude/foreman.toml");
	assert!(text.contains("- wait_minutes = 0 # at once"), "{text}");
	assert!(text.contains("+ wait_minutes = 15 # at once"), "{text}");
	assert_eq!(fs::read_to_string(&own).expect("it reads"), before);
	shown.press("y");
	shown.see("Written into");
	let after = before.replace("= 0", "= 15");
	assert_eq!(fs::read_to_string(&own).expect("it reads"), after);

	// One to pick, and a file that is changed while the person is asked.
	shown.press_for("\x1b", "no orchestrator");
	shown.press_for(",", "links.reviews");
	shown.press("/");
	shown.press("links.reviews");
	shown.press("\r");
	shown.see("Whether foreman reads the reviews");
	shown.press("\r");
	shown.see("[true]");
	shown.press("\x1b[C");
	shown.see("[false]");
	shown.press("\r");
	shown.see("+ reviews = false");
	fs::write(&own, before).expect("it is written");
	shown.press("y");
	shown.see("was changed meanwhile");
	assert_eq!(fs::read_to_string(&own).expect("it reads"), before);
	shown.quit();
}

/// Colors are picked on a page of their own, seen before they are written, and
/// written into the file of each tool that is meant.
#[test]
fn colors_are_picked_and_seen_before_they_are_written() {
	let project = Project::new();
	let own = |tool: &str| {
		project.home().join(".claude").join(tool).join("view.toml")
	};
	let foreman = "# Mine.\n[colors]\nfailed = \"blue\" # calm\n";
	let folder = project.home().join(".claude/foreman");
	fs::create_dir_all(folder).expect("it is made");
	fs::write(own("foreman"), foreman).expect("it is written");
	let mut shown = Shown::of(&project.ground, (110, 44), None);
	shown.see("no orchestrator");
	shown.press_for(",", "c colors");
	shown.press("c");
	shown.see("For  [foreman]");
	let text = shown.see("What went wrong.");
	assert!(text.contains("The box of what landed."), "{text}");
	shown.click("failed ");
	shown.press(ENTER);
	shown.see("[■ blue]");
	shown.see("# a color of your own");
	// The page itself shows it before anything is written.
	shown.press("#12345");
	shown.press(ENTER);
	shown.see("#12345 is no color");
	shown.press("6");
	shown.see("[■ #123456]");
	shown.press(DOWN);
	shown.press(DOWN);
	shown.press("\x1b[C");
	let text = shown.see("#123456, bold · set");
	assert!(text.contains("As it comes: red, bold."), "{text}");
	assert!(text.contains("[on]"), "{text}");
	assert_eq!(fs::read_to_string(own("foreman")).expect("reads"), foreman);
	shown.press(ENTER);
	let text = shown.see("Write this into ~/.claude/foreman/view.toml");
	assert!(text.contains("- failed = \"blue\" # calm"), "{text}");
	shown.press("y");
	shown.see("Written into");
	let after = "# Mine.\n[colors]\n\
	             failed = { text = \"#123456\", bold = true } # calm\n";
	assert_eq!(fs::read_to_string(own("foreman")).expect("reads"), after);

	// All three at once: only what each of them has.
	shown.press("\x1b[Z");
	shown.see("[all three]");
	shown.lose("landed");
	// A key right after a list has changed is not taken.
	thread::sleep(Duration::from_secs(1));
	shown.click("heading ");
	shown.press(ENTER);
	shown.see("▸ text");
	shown.press("\x1b[D");
	shown.see("[■ bright-white]");
	shown.press(ENTER);
	shown.see("Write this into ~/.claude/ledger-pane/view.toml");
	shown.see("Write this into ~/.claude/adversarial-review/view.toml");
	shown.press("y");
	shown.see("Written into");
	for tool in ["foreman", "ledger-pane", "adversarial-review"] {
		let text = fs::read_to_string(own(tool)).expect("reads");
		let line = "heading = { text = \"bright-white\" }\n";
		assert!(text.contains(line), "{tool}: {text}");
	}
	shown.quit();
}

/// What the person set for themselves goes into the project's files once they
/// ticked it and said yes.
#[test]
fn a_project_is_given_what_the_person_ticks() {
	let project = Project::new();
	let own = project.home().join(".claude/foreman.toml");
	let text = format!(
		"{}\n[limits]\nminutes = 90\n[full]\nparts = [\"unit\"]\n",
		common::ALONE
	);
	fs::write(&own, &text).expect("it is written");
	let shared = project.ground.root.join(".claude/foreman.toml");
	let mut shown = Shown::of(&project.ground, (100, 40), None);
	shown.see("no orchestrator");
	shown.press_for(",", "limits.minutes");
	shown.press("g");
	shown.see("May go into the project");
	shown.see("machine.wait_minutes  it is for this");
	shown.press("g");
	shown.see("Tick what is to go");
	shown.press(" ");
	shown.see("[x] foreman limits.minutes");
	shown.press("g");
	let text = shown.see("Write this into .claude/foreman.toml");
	assert!(text.contains("+ minutes = 90"), "{text}");
	assert!(!text.contains("+ parts"), "{text}");
	assert!(!shared.exists());
	shown.press("y");
	shown.see("Written into .claude/foreman.toml");
	let written = fs::read_to_string(&shared).expect("it is there");
	assert_eq!(written, "[limits]\nminutes = 90\n");
	let text = shown.see("[ ] foreman full.parts");
	assert!(!text.contains("foreman limits.minutes"), "{text}");
	shown.quit();
}

/// The settings of all three tools are on one page, each with whose word it
/// is, and lead to the line of their file.
#[test]
fn the_settings_say_which_file_each_comes_from() {
	let project = Project::new();
	project.piece("Side", "side", 1);
	let own = project.home().join(".claude");
	let text = format!("{}\n[limits]\nminutes = 240\n", common::ALONE);
	fs::write(own.join("foreman.toml"), text).expect("it is written");
	let shared = project.ground.root.join(".claude");
	fs::create_dir_all(&shared).expect("it is made");
	fs::write(shared.join("foreman.toml"), "[limits]\nminutes = 100\n")
		.expect("it is written");
	fs::write(
		shared.join("adversarial-review.toml"),
		"[defaults]\nreviewer_effort = \"max\"\n[agents]\nmay_start = true\n",
	)
	.expect("it is written");
	let mut shown = Shown::of(&project.ground, (120, 44), None);
	shown.see("In development");
	let text = shown.press_for(",", "reviewer_effort");
	let line = |text: &str, words: &str| -> String {
		let mut lines = text.lines().filter(|it| it.contains(words));
		lines.next().unwrap_or_default().to_owned()
	};
	let minutes = line(&text, "limits.minutes");
	assert!(minutes.contains("100"), "{minutes}");
	assert!(minutes.contains("this project, for all"), "{minutes}");
	let wrong = ".claude/adversarial-review.toml: agents, which only counts";
	assert!(text.contains(&format!("│ {wrong}")), "{text}");
	assert!(
		!text.contains("agents.silent_minutes"),
		"nobody set it: {text}"
	);
	shown.keep("settings");
	// The first that is set is `machine.wait_minutes`.
	shown.press(DOWN);
	shown.see("in place of 240 (you, everywhere), 180 (default)");
	shown.press("a");
	shown.see("All settings");
	shown.see("machine.leaves_running");
	shown.press("/");
	shown.press("silent");
	shown.press("\r");
	let text = shown.see("agents.silent_minutes");
	assert!(!text.contains("leaves_running"), "{text}");
	assert!(!text.contains("Add a computer for jobs"), "{text}");
	shown.quit();
}

/// How to have jobs run on another computer stands there, to be copied.
#[test]
fn the_settings_say_how_to_add_a_computer() {
	let project = Project::new();
	project.piece("Side", "side", 1);
	let mut shown = Shown::of(&project.ground, (120, 44), None);
	shown.see("In development");
	shown.press_for(",", "Add a computer for jobs");
	let command = "~/.claude/foreman/bin/foreman computer add NAME SSH-NAME";
	shown.see(command);
	let same = "fi8uY2xhdWRlL2ZvcmVtYW4vYmluL2ZvcmVtYW4gY29tcHV0ZXIgYWRkIE5BTUUgU1NILU5BTUU=";
	shown.press("C");
	shown.rest();
	assert_eq!(shown.copied(), (1, same.to_owned()));
	shown.click("C copy");
	shown.rest();
	assert_eq!(shown.copied(), (2, same.to_owned()));
	// The row does it too, by Enter or a second click.
	shown.click(command);
	shown.press("\r");
	shown.rest();
	assert_eq!(shown.copied(), (3, same.to_owned()));
	shown.see("Given to your terminal to copy");
	// It is found by words, as a setting is.
	shown.press("/");
	shown.press("another computer");
	shown.press("\r");
	let text = shown.see("What has these words");
	assert!(text.contains(command), "{text}");
	shown.keep("settings-computer");
	shown.quit();
}

/// What a job under a name that is no computer's uses is this computer's, and
/// is measured here. It does not wait for an answer of any other.
#[test]
fn a_job_here_under_another_name_is_shown_as_one_of_here() {
	let project = Project::new();
	project.piece("Side", "side", 1);
	let mut store = project.ground.store();
	let write = store.write().expect("it writes");
	let insert =
		"INSERT INTO jobs (project, piece, kind, command, folder, host,
			expects, is_alone, most_seconds, asked_at, began_at, runner, held,
			process)
		 VALUES (?1, 1, 'build', 'x', '/', ?2, 1, 0, 60, 1, 1, ?3, ?4, ?5)";
	let own = foreman::runner::processes::own().expect("it has a name");
	let root = project.ground.project();
	for (host, gb, process) in [("ci", 3_i64, Some("x")), ("pc", 5, None)] {
		let held = gb << 30;
		write
			.execute(insert, rusqlite::params![root, host, own, held, process])
			.expect("it is there");
		let silent =
			"INSERT INTO computers (name, silent_since) VALUES (?1, 1)";
		write.execute(silent, [host]).expect("it is there");
	}
	write.commit().expect("it is kept");
	drop(store);
	let line_of = |text: &str, host: &str| {
		let mut lines = text.lines();
		let found = lines.find(|it| it.contains(&format!("on {host}")));
		found.unwrap_or_else(|| panic!("{host}: {text}")).to_owned()
	};
	let mut shown = Shown::of(&project.ground, (150, 40), None);
	let text = shown.see(" in use");
	assert!(text.contains("3 of "), "of the two only its memory: {text}");
	assert!(!line_of(&text, "ci").contains("no answer"), "{text}");
	assert!(line_of(&text, "pc").contains("no answer"), "{text}");
	shown.press("m");
	let text = shown.see("foreman's jobs");
	// Nothing of it runs in truth, so nothing is measured.
	assert!(!line_of(&text, "ci").contains("3.0 GB"), "{text}");
	assert!(line_of(&text, "pc").contains("5.0 GB"), "{text}");
	shown.quit();
}

/// A view that is open as foreman is updated can do nothing more. It says what
/// helps there, keeps what it showed, and one that is begun on such a record
/// says what renews it.
#[test]
fn a_view_that_is_too_old_says_to_open_it_anew() {
	let project = Project::at_work();
	let mut shown = Shown::new(&project, (128, 40));
	shown.see("Login limits");
	project.ground.is_newer(99);
	let anew = "Close this view and open it anew";
	let text = shown.see(anew);
	shown.keep("too-old");
	assert!(text.contains("Order totals"), "{text}");
	assert!(!text.contains("reload-plugins"), "{text}");
	// What a key asks for is refused in the same words.
	shown.press(RIGHT);
	shown.press(RIGHT);
	shown.press("a");
	let text = shown.until("a refusal", |text| {
		text.contains(anew) || text.contains("any open chat")
	});
	assert!(text.contains(anew), "{text}");
	assert!(text.contains("Order totals"), "{text}");
	shown.quit();
	let mut late = Shown::new(&project, (128, 40));
	let text = late.see("any open chat");
	assert!(text.contains("/reload-plugins"), "{text}");
}
