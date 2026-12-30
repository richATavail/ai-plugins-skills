//! The ledger's and the reviews' screens within the view, in a terminal of the
//! test's own. The person's home folder is one of the test's too.

// Windows' own terminal has to be asked for in other ways, and is tried by
// hand.
#![cfg(unix)]

mod common;
#[path = "common/shown.rs"]
mod shown;

use std::{
	fs,
	os::unix::fs::PermissionsExt,
	path::{Path, PathBuf},
	process::Command,
	thread,
	time::{Duration, Instant},
};

use common::{Ground, commit};
use foreman::{ask, link::ledger};
use ledger_pane::{item::Raiser, project::project_of, store::Ledger};
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use serde_json::{Value, json};
use shown::{PATIENCE, Shown};

/// Enter, as a terminal sends it.
const ENTER: &str = "\r";
/// Escape.
const ESC: &str = "\x1b";

/// The person's folder.
fn home(ground: &Ground) -> PathBuf {
	ground.folder.join("home")
}

/// Has the person's ledger hold these questions of the project, all asked in
/// one chat, and gives their IDs.
fn questions<const N: usize>(
	ground: &Ground,
	titles: [&str; N],
) -> [String; N] {
	let project = project_of(&ground.project()).expect("it is a project");
	let mut ledger = Ledger::open(&ledger::database(&home(ground)))
		.expect("the ledger opens");
	let options = ["Never".to_owned(), "With a reason".to_owned()];
	let mut chat = None;
	titles.map(|title| {
		let recorded = ledger
			.open_decision(&project, chat.as_ref(), title, &options)
			.expect("it is recorded");
		chat = chat.take().or(recorded.begun.as_deref().map(Raiser::chat));
		recorded.id
	})
}

/// Calls one of Claude's tools, as the session that coordinates.
fn tool(ground: &Ground, tool: &str, input: &Value) {
	let given = json!({"session": "one", "folder": ground.root,
		"tokens": 358_000, "window": 1_000_000, "tool": tool,
		"input": input});
	ask::answer(&home(ground), "tool", &given).expect("it is done");
}

/// Puts a review with one open finding into a folder.
fn review(folder: &Path, id: &str) {
	let run = folder.join(".adversarial-review").join(id);
	fs::create_dir_all(&run).expect("it is made");
	let facts = json!({
		"run_id": id, "variant": "generic", "review": "blind", "mode": "base",
		"scope": format!("what {id} is of"), "base_commit": "",
		"reviewer_model": "m", "goal_source": "none", "state": "complete",
	});
	let finding = json!({
		"id": "D1-1", "severity": "high", "dimension": "d", "file": "a.rs",
		"line": 1, "summary": "A slip", "failure_scenario": "It fails.",
		"verdict": "confirmed", "status": "open",
	});
	for (name, text) in [
		("run.json", facts.to_string()),
		("findings.jsonl", format!("{finding}\n")),
		("checks.jsonl", String::new()),
	] {
		fs::write(run.join(name), text).expect("it is written");
	}
}

/// A project whose own checkout has a review, and a piece with another in its
/// worktree.
fn with_reviews() -> (Ground, PathBuf) {
	let ground = Ground::new();
	fs::create_dir_all(home(&ground).join(".claude/adversarial-review"))
		.expect("it is made");
	let tree = ground.worktree("retry");
	fs::create_dir_all(ground.root.join(".git/info")).expect("it is made");
	fs::write(
		ground.root.join(".git/info/exclude"),
		".adversarial-review\n",
	)
	.expect("it is written");
	tool(
		&ground,
		"piece",
		&json!({"action": "start", "name": "Retry it", "worktree": tree}),
	);
	commit(&tree, "a.rs", "x\n");
	review(&ground.root, "20260104T120000Z-aaa");
	review(&tree, "20260105T120000Z-bbb");
	(ground, tree)
}

/// The words of each question of the person's, and the chat it is for.
fn asked(ground: &Ground) -> Vec<(String, Option<String>)> {
	let project = project_of(&ground.project()).expect("it is a project");
	let ledger = Ledger::open(&ledger::database(&home(ground)))
		.expect("the ledger opens");
	let all = ledger.questions_waiting(&project.root, None);
	all.expect("it reads")
		.into_iter()
		.map(|it| {
			// Before it stands what was selected, which it is about.
			let words = it.said[0].words.rsplit(": ").next();
			(words.unwrap_or_default().to_owned(), it.chat)
		})
		.collect()
}

/// With one chat picked the person speaks to that one; with all it goes by the
/// topic. What was written to a chat goes on with its work.
#[test]
fn a_question_is_for_the_chat_that_is_picked() {
	let (ground, _) = with_reviews();
	questions(&ground, ["Which port?"]);
	let given = json!({"session": "two", "folder": ground.root,
		"is_on": true});
	ask::answer(&home(&ground), "turn", &given).expect("it is done");
	let mut shown = Shown::of(&ground, (140, 44), None);
	shown.see("Retry it");
	let ask = |shown: &mut Shown, head: &str, words: &str| {
		shown.press("n");
		shown.see(head);
		shown.press(words);
		shown.see(words);
		shown.press("\r");
		shown.see("is put down");
		shown.press("[");
		shown.see("Retry it");
	};
	ask(&mut shown, "Ask the agent, in", "For all?");
	shown.press("T");
	shown.see("What the board shows");
	shown.press("\x1b[B");
	// Both were heard of just now, and which is first may change.
	let text = shown.press_for("\r", "Esc shows all");
	let is_one = text.contains("Retry it");
	assert!(text.contains("Session of"), "{text}");
	// A key right after the list has changed is not taken.
	shown.rest();
	shown.press("n");
	shown.see("Ask Session of");
	shown.press("For you?\r");
	shown.see("is put down");
	shown.press("[");
	shown.see("Esc shows all");
	shown.quit();
	let all = asked(&ground);
	assert_eq!(all[0], ("For all?".to_owned(), None));
	let (picked, other) = if is_one {
		("one", "two")
	} else {
		("two", "one")
	};
	assert_eq!(all[1], ("For you?".to_owned(), Some(picked.to_owned())));
	let take = json!({"session": other, "folder": ground.root,
		"which": format!("{picked} yes")});
	ask::answer(&home(&ground), "take", &take).expect("it is done");
	assert_eq!(asked(&ground)[1].1.as_deref(), Some(other));
}

/// Makes a program for the tests that is a shell script.
fn script(path: &Path, text: &str) {
	fs::create_dir_all(path.parent().expect("a folder")).expect("made");
	fs::write(path, format!("#!/bin/sh\n{text}\n")).expect("it is written");
	fs::set_permissions(path, fs::Permissions::from_mode(0o755))
		.expect("it may run");
}

/// Waits until the options of a question take an answer: not right after they
/// came to be where they are.
fn settle(shown: &mut Shown) {
	thread::sleep(Duration::from_millis(900));
	shown.settle();
}

/// Types an answer to the one question there is, and puts it aside.
fn type_answer(shown: &mut Shown, id: &str) {
	shown.press("]");
	shown.see("[Ledger 1]");
	shown.press(ENTER);
	shown.see("With a reason");
	shown.see(id);
	settle(shown);
	// The digit after the last option is for words of one's own.
	shown.press("3");
	settle(shown);
	shown.press("a [half] thought");
	shown.see("a [half] thought");
}

#[test]
fn what_is_typed_survives_all_the_tabs_and_is_asked_about_at_the_end() {
	let (ground, _) = with_reviews();
	let [id] = questions(&ground, ["May a refund go past 90 days?"]);
	let mut shown = Shown::of(&ground, (120, 40), None);
	shown.see("Retry it");
	let text = shown.see(" [foreman]  Ledger 1   Reviews 2 ");
	let top = text.lines().next().unwrap_or_default().trim_end();
	assert!(top.ends_with("app"), "{top}");
	type_answer(&mut shown, &id);
	// Pasted text is for what is shown, whatever a key of it would do.
	shown.press("\x1b[200~ ] pasted\x1b[201~");
	shown.see("a [half] thought ] pasted");
	shown.press(ESC);
	shown.lose("a [half] thought");
	shown.press("]");
	shown.see("[Reviews 2]");
	shown.press("\x1b[200~elsewhere\x1b[201~");
	shown.press("]");
	shown.see("[foreman]");
	shown.see("Retry it");
	shown.press("\x1b[200~elsewhere\x1b[201~");
	shown.press("[");
	shown.see("[Reviews 2]");
	shown.press("[");
	shown.see("[Ledger 1]");
	settle(&mut shown);
	shown.press("3");
	let text = shown.see("a [half] thought ] pasted");
	assert!(!text.contains("elsewhere"), "{text}");
	// Leaving the tab with it still open loses nothing, and asks nothing.
	shown.click("foreman");
	shown.see("Retry it");
	shown.press("]");
	shown.see("a [half] thought");
	shown.press(ESC);
	settle(&mut shown);
	shown.press("q");
	shown.see("[foreman]");
	shown.press("q");
	shown.see(&format!("did not send it, for {id} in app. Quit, and lose"));
	shown.press("n");
	shown.see("Left as it is.");
	shown.press("[[");
	settle(&mut shown);
	shown.press("3");
	shown.see("a [half] thought");
	// Meant all the same when it is said twice.
	shown.press("\x03");
	shown.see("Quit, and lose");
	shown.press("\x03");
	shown.ends();
}

#[test]
fn the_mouse_is_for_the_tab_that_is_shown() {
	let (ground, _) = with_reviews();
	let [_, second] = questions(&ground, ["Which port?", "Which store?"]);
	let mut shown = Shown::of(&ground, (120, 44), None);
	shown.see("Retry it");
	shown.click("Reviews 2");
	shown.see("[Reviews 2]");
	shown.see("what 20260105T120000Z-bbb is of");
	// What stands in the same place of another tab is left alone.
	shown.click("Ledger 2");
	shown.see("[Ledger 2]");
	shown.click("Unsorted");
	shown.see("Which store?");
	shown.click("Which store?");
	shown.settle();
	shown.click("Which store?");
	shown.see(&second);
	shown.click("foreman");
	shown.see("[foreman]");
	// Its own rows are one lower than where it has them.
	shown.rest();
	shown.click_key("? all keys", "Keys here");
	shown.press("?");
	shown.see("acknowledges a finished piece");
	// It is further down than the window goes.
	shown.press("\t\x1b[F");
	shown.see("the next of the tabs at the top");
	shown.press(ESC);
	shown.see("Retry it");
	shown.press("T");
	shown.see("What the board shows");
	shown.click("Every topic");
	shown.press_for("\r", "Which port?");
	shown.click("Which port?");
	shown.settle();
	shown.click("Which port?");
	shown.see("[Ledger 2]");
	shown.press("q");
	shown.see("[foreman]");
	shown.quit();
}

/// Marked text is copied on every tab, and Ctrl-C ends the view only where none
/// is.
#[test]
fn text_is_marked_and_copied_on_every_tab() {
	let (ground, _) = with_reviews();
	questions(&ground, ["Which port?"]);
	let mut shown = Shown::of(&ground, (120, 44), None);
	let copies = |shown: &mut Shown, count: usize, text: &str| {
		let begun = Instant::now();
		while shown.copied().0 < count {
			assert!(begun.elapsed() < PATIENCE, "{}", shown.text());
			shown.take();
		}
		assert_eq!(shown.copied(), (count, text.to_owned()));
		shown.settle();
	};
	shown.see("Retry it");
	shown.drag("Retry it");
	copies(&mut shown, 1, "UmV0cnkgaXQ=");
	assert!(shown.text().contains("Given to your terminal to copy."));
	shown.press("\x03");
	copies(&mut shown, 2, "UmV0cnkgaXQ=");
	shown.click("Ledger 1");
	shown.see("[Ledger 1]");
	shown.drag("Unsorted");
	copies(&mut shown, 3, "VW5zb3J0ZWQ=");
	shown.press("\x03");
	copies(&mut shown, 4, "VW5zb3J0ZWQ=");
	assert!(shown.text().contains("[Ledger 1]"));
	shown.press("\x03");
	shown.ends();
}

#[test]
fn the_board_keeps_its_lanes_in_a_small_window() {
	let (ground, _) = with_reviews();
	questions(&ground, ["Which port?"]);
	let mut shown = Shown::of(&ground, (80, 23), None);
	let text = shown.see("Retry it");
	assert!(
		text.starts_with(" [foreman]  Ledger 1   Reviews 2 "),
		"{text}"
	);
	assert!(text.contains("In development"), "{text}");
	assert!(
		text.contains("? all keys") || text.contains("Enter open"),
		"{text}"
	);
	shown.quit();
}

#[test]
fn a_question_leads_to_the_ledger_and_a_review_to_the_pieces_own() {
	let (ground, tree) = with_reviews();
	let [id, _] = questions(&ground, ["Which port?", "Which store?"]);
	tool(
		&ground,
		"piece",
		&json!({"action": "change", "piece": "W-01", "waits_for": [id]}),
	);
	let bin = home(&ground).join("bin");
	script(
		&bin.join("claude"),
		"echo \"$PWD\" >\"$HOME/said\"\necho Claude is here\nread line",
	);
	let mut shown = Shown::of(&ground, (120, 44), Some(&bin));
	shown.see("Retry it");
	shown.press(ENTER);
	shown.see("What happened");
	shown.click("Which port?");
	shown.settle();
	shown.click("Which port?");
	shown.see("[Ledger 2]");
	let text = shown.see("With a reason");
	assert!(text.contains(&id) && !text.contains("has no"), "{text}");
	// Back a step at a time, and to where one came from.
	while shown.text().contains("[Ledger 2]") {
		let before = shown.text();
		shown.press(ESC);
		// A second one too early would go a step too far.
		shown.until("a step back", |text| text != before);
	}
	shown.see("What happened");
	shown.click("1 open");
	shown.settle();
	shown.click("1 open");
	shown.see("[Reviews 2]");
	let text = shown.see("a all reviews");
	assert!(text.contains("what 20260105T120000Z-bbb is of"), "{text}");
	assert!(!text.contains("what 20260104T120000Z-aaa is of"), "{text}");
	// One begun there is of the piece's worktree, in Claude Code, after which
	// all tabs are as they were.
	shown.press("n");
	shown.see("new review of");
	shown.see("+1 -0");
	shown.press("1\r");
	shown.see("No Claude chat is open in this project");
	thread::sleep(Duration::from_millis(800));
	shown.settle();
	shown.keep("tabs-start");
	shown.press("1");
	shown.see("Claude is here");
	shown.press("]]]\r");
	shown.see("[Reviews 2]");
	let said = fs::read_to_string(home(&ground).join("said"));
	let said = said.expect("it was started");
	assert_eq!(Path::new(said.trim()), tree);
	for _ in 0..4 {
		if shown.text().contains("a all reviews") {
			break;
		}
		shown.press("u");
		thread::sleep(Duration::from_millis(300));
		shown.settle();
	}
	shown.press("a");
	shown.see("what 20260104T120000Z-aaa is of");
	shown.press("q");
	shown.see("[foreman]");
	shown.see("What happened");
	shown.quit();
}

/// Another program may take the ledger's file to another form at any time.
#[test]
fn a_ledger_of_another_form_goes_to_its_own_program() {
	let ground = Ground::new();
	let [id] = questions(&ground, ["Which port?"]);
	let program = foreman::link::program(&home(&ground), "ledger-pane");
	let answer = json!({"format": 1, "decisions": [],
		"open": {"decisions": 5, "beads": 0, "tickets": 0}});
	script(
		&program,
		&format!(
			"if [ \"$1\" = view ]; then echo \"ITS OWN: $*\"; read key; exit; \
			 fi\necho '{answer}'"
		),
	);
	let mut shown = Shown::of(&ground, (120, 40), None);
	shown.see("Ledger 1");
	type_answer(&mut shown, &id);
	common::ledger_of_other_form(&home(&ground));
	let text = shown.see("has another form");
	assert!(text.contains("did not send"), "{text}");
	assert!(text.contains(&id), "{text}");
	assert!(text.contains("a [half] thought"), "{text}");
	shown.see("[Ledger 5]");
	settle(&mut shown);
	shown.press(ENTER);
	shown.see("ITS OWN: view --from-foreman");
	shown.press("\n");
	shown.see("has another form");
	shown.press(ESC);
	shown.see("[foreman]");
	shown.press("q");
	shown.see(&format!("for {id} in app"));
	shown.press("y");
	shown.ends();
}

#[test]
fn held_answers_are_sent_or_left_at_the_end() {
	for (key, held) in [("y", 0), ("q", 1)] {
		let ground = Ground::new();
		questions(&ground, ["Which port?", "Which store?"]);
		let mut shown = Shown::of(&ground, (120, 40), None);
		shown.see("Ledger 2");
		shown.press("]");
		shown.see("[Ledger 2]");
		shown.press("b");
		shown.see("held from now on");
		shown.press(ENTER);
		shown.see("With a reason");
		settle(&mut shown);
		shown.press("1");
		shown.see("Held.");
		settle(&mut shown);
		// Leaving the tab leaves nothing, so it asks nothing.
		shown.press("q");
		shown.see("[foreman]");
		shown.press("q");
		shown.see("1 answer is held in the ledger");
		shown.press(ESC);
		shown.lose("1 answer is held in the ledger");
		shown.press("q");
		shown.see("1 answer is held in the ledger");
		shown.press(key);
		shown.ends();
		let ledger = Ledger::open(&ledger::database(&home(&ground)))
			.expect("the ledger opens");
		assert_eq!(ledger.batch().expect("it is told").held, held, "{key}");
	}
}

#[test]
fn a_tool_that_is_turned_off_has_no_tab() {
	let (ground, _) = with_reviews();
	questions(&ground, ["Which port?"]);
	let folder = |tool: &str| home(&ground).join(".claude").join(tool);
	let switch = |tool: &str| folder(tool).join("off");
	fs::write(switch("ledger-pane"), "").expect("it is written");
	let mut shown = Shown::of(&ground, (120, 40), None);
	shown.see("Retry it");
	let text = shown.see(" [foreman]  Reviews 2 ");
	assert!(!text.contains("Ledger"), "{text}");
	// It goes away and comes back in a view that is open.
	shown.press("]");
	shown.see("[Reviews 2]");
	fs::write(switch("adversarial-review"), "").expect("it is written");
	shown.lose("Reviews");
	shown.see(" Foreman   app");
	fs::remove_file(switch("ledger-pane")).expect("it is taken away");
	shown.see(" [foreman]  Ledger 1 ");
	shown.quit();
}

/// Sets other programs of the person's: each its name and its command, as they
/// are written in the settings.
fn programs(folder: &Path, all: &[(&str, &str)]) {
	let all = all.iter().map(|(name, command)| {
		format!("[[screens]]\nname = \"{name}\"\ncommand = {command}\n")
	});
	let path = folder.join(".claude/foreman.toml");
	fs::create_dir_all(path.parent().expect("a folder")).expect("made");
	fs::write(path, all.collect::<String>()).expect("it is written");
}

#[test]
fn another_program_has_the_window_until_it_ends() {
	let ground = Ground::new();
	let [id] = questions(&ground, ["Which port?"]);
	let bin = ground.folder.join("bin");
	script(
		&bin.join("woven"),
		"echo \"WOVEN $# $1 $2 IN $(pwd -P)\"\nread key\nexit $key",
	);
	script(&bin.join("last"), "echo THE LAST ONE\nexec sleep 60");
	// Of the project's own nothing is run, and it is said.
	script(&bin.join("theirs"), "touch \"$HOME/theirs\"");
	programs(&ground.root, &[("theirs", "[\"theirs\"]")]);
	programs(
		&home(&ground),
		&[
			("woven", "[\"woven\", \"view\", \"; touch x\"]"),
			("last", "[\"last\"]"),
		],
	);
	let mut shown = Shown::of(&ground, (160, 40), Some(&bin));
	shown.see(" [foreman]  Ledger 1   woven   last ");
	let text = shown.see("screens is ignored");
	assert!(!text.contains(" theirs "), "{text}");
	type_answer(&mut shown, &id);
	shown.press(ESC);
	shown.see("[Ledger 1]");
	shown.click("woven");
	let root = ground.root.canonicalize().expect("it is there");
	let text = shown.see("WOVEN 2 view ; touch x IN");
	let flat = text.replace('\n', "");
	assert!(flat.contains(&root.display().to_string()), "{text}");
	assert!(
		!text.contains("[foreman]"),
		"it has the whole window: {text}"
	);
	shown.press("0\n");
	shown.see(" [foreman] ");
	// One that ends with an error is told of.
	shown.click("woven");
	shown.see("WOVEN 2");
	shown.press("3\n");
	shown.see("woven ended with an error");
	// The keys go on from where they were, though foreman's tab is shown, and
	// what ends a program by its terminal ends only that.
	shown.press("]");
	shown.see("THE LAST ONE");
	settle(&mut shown);
	shown.press("\x03");
	shown.see(" [foreman] ");
	settle(&mut shown);
	shown.press("]");
	shown.see("[Ledger 1]");
	settle(&mut shown);
	shown.press("3");
	let text = shown.see("a [half] thought");
	assert!(text.contains(&id), "{text}");
	assert!(!ground.root.join("x").exists());
	assert!(!home(&ground).join("theirs").exists());
	shown.press("\x03");
	shown.see("Quit, and lose");
	shown.press("y");
	shown.ends();
}

/// One that is killed leaves the terminal as it had it, which is not to be taken
/// for how the person's shell has it.
#[test]
fn a_program_that_is_killed_leaves_no_mode_of_its_own() {
	let ground = Ground::new();
	let bin = ground.folder.join("bin");
	script(&bin.join("killed"), "stty raw -echo\nkill -9 $$");
	script(&bin.join("mode"), "stty -a\nexec sleep 60");
	let all = [("killed", "[\"killed\"]"), ("mode", "[\"mode\"]")];
	programs(&home(&ground), &all);
	let mut shown = Shown::of(&ground, (160, 40), Some(&bin));
	shown.see(" killed   mode ");
	shown.click("killed");
	shown.see("killed ended with an error");
	settle(&mut shown);
	shown.click("mode");
	let text = shown.see("icanon");
	assert!(!text.contains("-icanon"), "{text}");
	assert!(!text.contains("-isig"), "{text}");
	shown.press("\x03");
	shown.see(" [foreman] ");
	shown.quit();
}

#[test]
fn a_program_that_is_not_there_or_is_the_projects_is_not_run() {
	let ground = Ground::new();
	let own = ground.root.join("bin");
	script(&own.join("woven"), "echo FROM THE PROJECT\nread key");
	let whole = own.join("woven");
	programs(
		&home(&ground),
		&[
			("bare", "[\"woven\"]"),
			("gone", "[\"no-such-program\"]"),
			("whole", &format!("[{:?}]", whole.display().to_string())),
		],
	);
	let mut shown = Shown::of(&ground, (160, 40), Some(&own));
	shown.see(" [foreman]  bare   gone   whole ");
	shown.click("bare");
	shown.see("bare was not started: woven lies inside the project");
	shown.click("gone");
	shown.see("gone was not started: there is no program no-such-program");
	// Named by its whole path it is the person's own choice.
	shown.click("whole");
	shown.see("FROM THE PROJECT");
	shown.press("\n");
	shown.see(" [foreman] ");
	shown.quit();
}

/// The tabs of a folder that is gone say so, and the rest goes on.
#[test]
fn a_projects_folder_may_go_while_it_is_shown() {
	let (ground, _) = with_reviews();
	questions(&ground, ["Which port?"]);
	let mut shown = Shown::of(&ground, (120, 40), None);
	shown.see("Retry it");
	shown.press("]");
	shown.see("[Ledger 1]");
	fs::rename(&ground.root, ground.folder.join("elsewhere"))
		.expect("it can be moved");
	shown.press("]");
	shown.see("The reviews cannot be shown");
	thread::sleep(Duration::from_secs(3));
	shown.press(ENTER);
	// The words are the same before and after: the key has to be done with.
	thread::sleep(Duration::from_secs(1));
	shown.settle();
	shown.see("The reviews cannot be shown");
	fs::rename(ground.folder.join("elsewhere"), &ground.root)
		.expect("it can be moved");
	shown.press(ENTER);
	shown.see("what 20260104T120000Z-aaa is of");
	shown.press("[");
	shown.see("Unsorted");
	shown.press("[");
	shown.see("[foreman]");
	shown.quit();
}

/// Told to stop from outside, it ends by itself, also after another program had
/// the terminal.
#[test]
fn it_ends_when_it_is_told_to() {
	for has_program in [false, true] {
		let ground = Ground::new();
		let bin = ground.folder.join("bin");
		script(&bin.join("other"), "echo THE OTHER\nread key");
		programs(&home(&ground), &[("other", "[\"other\"]")]);
		let mut shown = Shown::of(&ground, (120, 40), Some(&bin));
		shown.see(" [foreman]  other ");
		if has_program {
			shown.press("]");
			shown.see("THE OTHER");
		}
		let id = shown.child.process_id().expect("it runs").to_string();
		let told = Command::new("kill").arg(id).status();
		assert!(told.expect("it is told").success());
		if has_program {
			// What has the terminal is let finish.
			thread::sleep(Duration::from_millis(1500));
			assert!(shown.child.try_wait().expect("asked").is_none());
			shown.press("\n");
		}
		shown.ends();
	}
}

/// Whoever runs the view may keep word of its terminal's closing to itself. It
/// ends all the same, and does not look for keys for ever.
#[test]
fn it_ends_with_its_terminal_though_nobody_tells_it() {
	let ground = Ground::new();
	let ended = ground.folder.join("ended");
	fs::create_dir_all(home(&ground).join(".claude")).expect("it is made");
	let pair = native_pty_system()
		.openpty(PtySize::default())
		.expect("a terminal");
	let mut command = CommandBuilder::new("/bin/sh");
	command.args([
		"-c",
		"trap '' HUP; \"$0\" view; echo > \"$1\"",
		env!("CARGO_BIN_EXE_foreman"),
		ended.to_str().expect("text"),
	]);
	command.cwd(&ground.root);
	command.env("HOME", home(&ground));
	command.env("TERM", "xterm-256color");
	let mut child = pair.slave.spawn_command(command).expect("it starts");
	drop(pair.slave);
	let mut reader = pair.master.try_clone_reader().expect("it is read");
	// It waits for keys once it has drawn all there is.
	let mut shown = Vec::new();
	while !String::from_utf8_lossy(&shown).contains("orchestrat") {
		let mut part = [0; 1024];
		let count = reader.read(&mut part).expect("it draws");
		assert!(count > 0, "it ended");
		shown.extend_from_slice(&part[..count]);
	}
	thread::sleep(Duration::from_millis(600));
	drop(reader);
	drop(pair.master);
	let begun = Instant::now();
	while !ended.exists() {
		assert!(begun.elapsed() < PATIENCE, "it runs on");
		thread::sleep(Duration::from_millis(20));
	}
	let _ = child.wait();
}

/// On the board one asks the agent about what is selected, and a question that
/// became a bead leads back to the row of the plan that has it.
#[test]
fn a_question_is_asked_from_the_board_and_leads_to_the_plan() {
	let (ground, _) = with_reviews();
	tool(
		&ground,
		"plan",
		&json!({"action": "create", "name": "All of it",
			"rows": [{"label": "D", "title": "Clearer retries"}]}),
	);
	let project = project_of(&ground.project()).expect("it is a project");
	let open = || {
		Ledger::open(&ledger::database(&home(&ground)))
			.expect("the ledger opens")
	};
	open();
	let mut shown = Shown::of(&ground, (140, 40), None);
	shown.see("Retry it");
	shown.click("Retry it");
	shown.settle();
	shown.press("n");
	shown.see("[Ledger]");
	shown.see("Ask the agent, in no topic, about W-01 (Retry it)");
	shown.press("Why three times?\r");
	shown.see("is put down");
	let mut ledger = open();
	let asked = ledger.contents(&project.root).expect("it reads").questions;
	assert_eq!(
		asked[0].said[0].words,
		"About W-01 (Retry it): Why three times?"
	);
	let rows = [("b-1".to_owned(), "P-1 D".to_owned())];
	ledger
		.give_question_bead(&project.root, &asked[0].id, "b-1")
		.expect("it is written");
	tool(
		&ground,
		"plan",
		&json!({"action": "change", "rows": [{"row": "D", "tickets": ["b-1"]}]}),
	);
	ledger
		.set_plan_rows(&project.root, &rows)
		.expect("it is written");
	shown.see("plan P-1 D");
	settle(&mut shown);
	shown.press("\r");
	shown.see("enter to the plan");
	shown.press("\r");
	shown.see("[foreman]");
	shown.see("Clearer retries");
	shown.see("row of the plan");
	// Also where another session's plan is the one at hand.
	let input = json!({"action": "create", "name": "Next",
		"rows": [{"label": "D", "title": "Something else"}]});
	let given = json!({"session": "two", "folder": ground.project(),
		"tool": "plan", "input": input});
	ask::answer(&home(&ground), "tool", &given).expect("it is done");
	shown.press_for(ESC, "app › Plan");
	shown.press_for(ESC, "app › Retry it");
	shown.press_for(ESC, "Plan P-2 Next");
	settle(&mut shown);
	shown.press("]");
	shown.see("enter to the plan");
	settle(&mut shown);
	shown.press("\r");
	shown.see("Clearer retries");
	assert!(!shown.text().contains("Something else"));
	shown.press_for(ESC, "app › Plan");
	shown.press_for(ESC, "Plan P-2 Next");
	shown.quit();
}
