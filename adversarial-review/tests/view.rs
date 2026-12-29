//! The built program's view, in a terminal of the test's own. The person's
//! home folder is one of the test's too, so that no settings of theirs count.

// Windows' own terminal has to be asked for in other ways, and is tried by
// hand.
#![cfg(unix)]

mod common;

use std::{
	env,
	ffi::OsStr,
	fs,
	io::{Read, Write},
	os::unix::fs::PermissionsExt,
	path::{Path, PathBuf},
	process::{Command, Stdio},
	sync::mpsc::{Receiver, channel},
	thread,
	time::{Duration, Instant},
};

use adversarial_review::{
	run::{Finding, Run},
	runs::{self, FOLDER},
};
use portable_pty::{
	Child, CommandBuilder, MasterPty, PtySize, native_pty_system,
};
use serde_json::{Value, json};
use tempfile::TempDir;

/// The longest anything may take to show.
const PATIENCE: Duration = Duration::from_secs(20);

/// The review of the tests.
const RUN: &str = "20260104T120000Z-abc";

/// The program showing the view, and the terminal it does so in.
struct Shown {
	/// The program.
	child: Box<dyn Child + Send + Sync>,
	/// What the person types goes in here.
	keys: Box<dyn Write + Send>,
	/// The terminal's own side, held for as long as the program runs.
	master: Box<dyn MasterPty + Send>,
	/// What the program writes, as it comes.
	output: Receiver<Vec<u8>>,
	/// The terminal as all of that has left it.
	screen: vt100::Parser,
	/// All of it, as written.
	written: Vec<u8>,
	/// The person's home folder.
	home: TempDir,
}

impl Shown {
	/// Starts the view in a folder.
	fn new(folder: &Path) -> Self {
		Self::opened(folder, None, &[])
	}

	/// The same, where the computer's own programs are found as well.
	fn with_programs(folder: &Path, programs: Option<&OsStr>) -> Self {
		Self::opened(folder, programs, &[])
	}

	/// The same with more options.
	fn opened(
		folder: &Path,
		programs: Option<&OsStr>,
		options: &[&str],
	) -> Self {
		let home = TempDir::new().expect("a folder can be made");
		let size = PtySize {
			rows: 24,
			cols: 112,
			..PtySize::default()
		};
		let pair = native_pty_system().openpty(size).expect("a terminal");
		let mut command =
			CommandBuilder::new(env!("CARGO_BIN_EXE_adversarial-review"));
		command.arg("view");
		command.args(options);
		command.cwd(folder);
		command.env("HOME", home.path());
		command.env("TZ", "UTC");
		// An editor of the test's own, and none of the computer's.
		let mut path = home.path().join("bin").into_os_string();
		if let Some(programs) = programs {
			path.push(":");
			path.push(programs);
		}
		command.env("PATH", path);
		command.env("TERM", "xterm-256color");
		// As over a network, where the terminal is asked to copy: the clipboard
		// is the person's.
		command.env("SSH_CONNECTION", "10.0.0.2 50000 10.0.0.1 22");
		command.env_remove("NO_COLOR");
		let child = pair.slave.spawn_command(command).expect("it starts");
		drop(pair.slave);
		let mut reader = pair.master.try_clone_reader().expect("it is read");
		let (sender, output) = channel();
		thread::spawn(move || {
			let mut buffer = [0; 4096];
			while let Ok(count @ 1..) = reader.read(&mut buffer) {
				if sender.send(buffer[..count].to_vec()).is_err() {
					break;
				}
			}
		});
		Self {
			child,
			keys: pair.master.take_writer().expect("it can be typed to"),
			master: pair.master,
			output,
			screen: vt100::Parser::new(24, 112, 0),
			written: Vec::new(),
			home,
		}
	}

	/// Takes in what the program has written by now, waiting a little for it.
	fn take(&mut self) {
		if let Ok(bytes) = self.output.recv_timeout(Duration::from_millis(50)) {
			self.screen.process(&bytes);
			self.written.extend(bytes);
		}
	}

	/// Waits until the screen is as `is_so` says.
	fn until(&mut self, what: &str, is_so: impl Fn(&vt100::Screen) -> bool) {
		let begun = Instant::now();
		while !is_so(self.screen.screen()) {
			let shown = self.screen.screen().contents();
			assert!(begun.elapsed() < PATIENCE, "not {what}:\n{shown}");
			self.take();
		}
	}

	/// Waits until the screen shows some words.
	fn see(&mut self, words: &str) {
		self.until(words, |screen| screen.contents().contains(words));
	}

	/// Types.
	fn press(&mut self, keys: &str) {
		self.keys.write_all(keys.as_bytes()).expect("it reads");
		self.keys.flush().expect("it reads");
	}

	/// Writes the person's settings.
	fn set(&self, settings: &str) {
		let folder = self.home.path().join(".claude/adversarial-review");
		fs::create_dir_all(&folder).expect("a folder can be made");
		fs::write(folder.join("view.toml"), settings).expect("it is written");
	}

	/// The first place that shows some words, by its line and column.
	fn place_of(&self, words: &str) -> (u16, u16) {
		let screen = self.screen.screen();
		let mut lines = screen.rows(0, screen.size().1).zip(0..);
		let at = lines.find_map(|(line, row)| {
			let before = &line[..line.find(words)?];
			Some((row, u16::try_from(before.chars().count()).ok()?))
		});
		at.unwrap_or_else(|| panic!("no {words}:\n{}", screen.contents()))
	}

	/// Clicks on a place.
	fn click(&mut self, (line, column): (u16, u16)) {
		let at = format!("{};{}", column + 1, line + 1);
		self.press(&format!("\x1b[<0;{at}M\x1b[<0;{at}m"));
	}

	/// Waits for the program to end, and returns whether it did well.
	fn end(&mut self) -> bool {
		let begun = Instant::now();
		loop {
			self.take();
			if let Some(status) = self.child.try_wait().expect("it is a child")
			{
				// What it wrote last may still be on its way.
				while let Ok(bytes) =
					self.output.recv_timeout(Duration::from_millis(200))
				{
					self.screen.process(&bytes);
					self.written.extend(bytes);
				}
				return status.success();
			}
			assert!(begun.elapsed() < PATIENCE, "it goes on");
		}
	}

	/// Whether the terminal is as a program finds it: its own screen shown,
	/// the cursor on it, and neither the mouse nor pastes taken.
	fn is_put_back(&self) -> bool {
		let screen = self.screen.screen();
		!screen.alternate_screen()
			&& !screen.hide_cursor()
			&& !screen.bracketed_paste()
			&& screen.mouse_protocol_mode() == vt100::MouseProtocolMode::None
	}
}

impl Drop for Shown {
	/// A test that fails leaves no program running.
	fn drop(&mut self) {
		let _ = self.child.kill();
	}
}

/// A project with a review in it.
struct Project {
	/// Its folder, for as long as the test runs.
	held: TempDir,
}

impl Project {
	/// Makes one whose review has two findings.
	fn new(state: &str) -> Self {
		let held = TempDir::new().expect("a folder can be made");
		let project = Self { held };
		fs::create_dir_all(project.run()).expect("a folder can be made");
		fs::create_dir_all(project.root().join("src/deep")).expect("made");
		let code: String = (1..=60).map(|n| format!("line {n};\n")).collect();
		fs::write(project.root().join("src/a.rs"), code).expect("written");
		project.state(state);
		project.write(&[finding("F1", "It breaks"), finding("F2", "It leaks")]);
		fs::write(project.run().join("checks.jsonl"), "").expect("written");
		project
	}

	/// Its folder.
	fn root(&self) -> PathBuf {
		self.held.path().canonicalize().expect("it is there")
	}

	/// The review's folder.
	fn run(&self) -> PathBuf {
		self.held.path().join(FOLDER).join(RUN)
	}

	/// Writes the review's facts.
	fn state(&self, state: &str) {
		let facts = json!({
			"run_id": RUN, "variant": "generic", "review": "goal-checked",
			"mode": "base", "scope": "the branch", "base_commit": "",
			"reviewer_model": "m", "goal_source": "argument",
			"goal": "Nothing breaks", "state": state,
		});
		fs::write(self.run().join("run.json"), format!("{facts}\n"))
			.expect("it is written");
	}

	/// Writes the review's findings.
	fn write(&self, findings: &[Value]) {
		let lines: String =
			findings.iter().map(|one| format!("{one}\n")).collect();
		fs::write(self.run().join("findings.jsonl"), lines).expect("written");
	}

	/// The findings as they are now.
	fn findings(&self) -> Vec<Finding> {
		Run::standing(&self.run()).expect("it reads").1
	}

	/// Shows its review's findings.
	fn shown(&self) -> Shown {
		let mut shown = Shown::new(&self.root());
		shown.see("Nothing breaks");
		shown.press("\r");
		shown.see("line 30;");
		shown
	}
}

/// A line of `findings.jsonl`.
fn finding(id: &str, summary: &str) -> Value {
	json!({
		"id": id, "severity": "high", "dimension": "tests",
		"file": "src/a.rs", "line": 30, "summary": summary,
		"failure_scenario": "It is run twice.", "verdict": "confirmed",
		"status": "open",
	})
}

/// Opened by foreman's view, it says how to come back there. Esc leaves what is
/// open first, as it does in that one.
#[test]
fn the_way_back_to_foreman_is_named_and_works() {
	let project = Project::new("complete");
	for way in ["q", "\x1b"] {
		let mut shown =
			Shown::opened(&project.root(), None, &["--from-foreman"]);
		shown.see("2 open");
		shown.see("esc back to foreman");
		shown.press("\r");
		shown.see("esc all reviews");
		shown.see("q back to foreman");
		if way == "\x1b" {
			shown.press(way);
			shown.see("esc back to foreman");
		}
		shown.press(way);
		assert!(shown.end(), "{way}");
	}
	// Who went on by a click goes back a step too.
	let mut shown = Shown::opened(&project.root(), None, &["--from-foreman"]);
	shown.see("esc back to foreman");
	thread::sleep(Duration::from_millis(600));
	shown.click(shown.place_of("Nothing breaks"));
	shown.see("esc all reviews");
	shown.press("\x1b");
	shown.see("esc back to foreman");
	shown.press("\x1b");
	assert!(shown.end());
}

/// The person's whole way: they find the review from a folder within the
/// project, decide on what it found, and close it.
#[test]
fn a_review_is_read_decided_on_and_closed() {
	let project = Project::new("complete");
	let mut shown = Shown::new(&project.root().join("src/deep"));
	shown.see("2 open");
	shown.see("Jan 4");
	shown.press("\r");
	shown.see("▸30 line 30;");
	shown.press("1");
	shown.see("F1: Fixed. What changed?");
	shown.press("One key\x1b\rper order\r");
	shown.see("F1 is fixed.");
	shown.see("1 high");
	let first = &project.findings()[0];
	assert_eq!(
		(&*first.status, &*first.resolution),
		("fixed", "One key\nper order")
	);
	// What was selected has gone from the list, so a key waits a moment.
	thread::sleep(Duration::from_millis(800));
	shown.click(shown.place_of("Not a defect"));
	shown.see("F2: Not a defect.");
	shown.press("by design\r");
	shown.see("all dealt with");
	assert_eq!(project.findings()[1].status, "invalid");
	thread::sleep(Duration::from_millis(800));
	shown.press("4");
	shown.see("is open again.");
	thread::sleep(Duration::from_millis(800));
	shown.press("2");
	shown.see("Not a defect. Why");
	shown.press("it is\r");
	shown.see("all dealt with");
	thread::sleep(Duration::from_millis(800));
	shown.press("c");
	shown.see("The review is closed.");
	let listed =
		runs::list(&project.root().join(FOLDER), std::time::SystemTime::now());
	assert_eq!(listed[0].status, "closed");
	thread::sleep(Duration::from_millis(800));
	shown.press("x");
	shown.see("This cannot be undone");
	shown.press("y");
	shown.see("No review was made in this project yet.");
	assert!(!project.run().exists());
	shown.press("q");
	assert!(shown.end() && shown.is_put_back());
}

/// The lines beside a finding are those its reviewer read, not what the
/// writer made of the file since; the copy goes once the review is closed.
#[test]
fn the_code_is_that_of_the_state_reviewed() {
	let project = Project::new("complete");
	let path = project.run().join("run.json");
	let text = fs::read_to_string(&path).expect("it is there");
	let mut facts: Value = serde_json::from_str(&text).expect("it is JSON");
	facts["exact"] = json!({"kind": "staged", "tree": "ab", "base": "cd"});
	fs::write(&path, facts.to_string()).expect("it is written");
	let mut shown = Shown::new(&project.root());
	shown.see("2 open");
	let place = shown.home.path().join(".cache/adversarial-review/1");
	let copy = place.join("project/src");
	fs::create_dir_all(&copy).expect("a folder can be made");
	let lines: String = (1..=40).map(|n| format!("as read {n};\n")).collect();
	fs::write(copy.join("a.rs"), lines).expect("it is written");
	let run = project.run().canonicalize().expect("it is there");
	fs::write(place.join("run.txt"), run.to_str().expect("a text"))
		.expect("it is written");
	shown.press("\r");
	shown.see("▸30 as read 30;");
	for (id, says) in [("F1", "F1 is fixed."), ("F2", "all dealt with")] {
		thread::sleep(Duration::from_millis(800));
		shown.press("1");
		shown.see(&format!("{id}: Fixed. What changed?"));
		shown.press("done\r");
		shown.see(says);
	}
	thread::sleep(Duration::from_millis(800));
	shown.press("c");
	shown.see("The review is closed.");
	assert!(!place.exists());
}

/// With one place for a repository the reviews of every worktree are there. A
/// file is that of the worktree reviewed, and of the main checkout once that
/// is gone.
#[test]
fn the_reviews_of_other_worktrees_are_there_too() {
	// To ask git.
	let path = env::var_os("PATH");
	let held = TempDir::new().expect("a folder can be made");
	let main = held.path().join("main");
	let write = |name: &str, text: &str| {
		let path = held.path().join(name);
		fs::create_dir_all(path.parent().expect("a folder")).expect("made");
		fs::write(path, text).expect("it is written");
	};
	let lines = |word: &str| -> String {
		(1..=40).map(|n| format!("{word} {n};\n")).collect()
	};
	write("main/src/a.rs", &lines("in main"));
	write(
		"main/.claude/adversarial-review.toml",
		"[runs]\nplace = \"main\"\n",
	);
	let git = |arguments: &[&str]| common::git(&main, arguments);
	git(&["init", "-q", "-b", "main", "--template="]);
	git(&["config", "user.name", "t"]);
	git(&["config", "user.email", "t@example.invalid"]);
	git(&["add", "-A"]);
	git(&["commit", "-q", "-m", "x"]);
	git(&["worktree", "add", "-q", "-b", "feature", "../w"]);
	write("w/src/a.rs", &lines("in w"));
	let facts = |id: &str, goal: &str| {
		json!({
			"run_id": id, "variant": "generic", "review": "goal-checked",
			"mode": "base", "scope": "it", "base_commit": "",
			"reviewer_model": "m", "goal_source": "argument", "goal": goal,
			"state": "complete",
		})
	};
	let run = |folder: &str, id: &str, facts: &Value| {
		let at = format!("{folder}/{FOLDER}/{id}");
		write(&format!("{at}/run.json"), &facts.to_string());
		write(
			&format!("{at}/findings.jsonl"),
			&format!("{}\n", finding("F1", "It breaks")),
		);
		write(&format!("{at}/checks.jsonl"), "");
	};
	let mut kept = facts(RUN, "Kept in main");
	let w = common::real(&held.path().join("w"));
	kept["worktree"] = json!(w);
	kept["branch"] = json!("feature");
	run("main", RUN, &kept);
	run(
		"w",
		"20260101T120000Z-abc",
		&facts("20260101T120000Z-abc", "From before"),
	);

	let mut shown = Shown::with_programs(&main, path.as_deref());
	shown.see("Kept in main");
	shown.see("From before");
	shown.see("feature");
	shown.press("\r");
	shown.see("▸30 in w 30;");
	shown.press("q");
	assert!(shown.end());

	git(&["worktree", "remove", "--force", "../w"]);
	let mut shown = Shown::with_programs(&main, path.as_deref());
	shown.see("Kept in main");
	shown.press("\r");
	shown.see("▸30 in main 30;");
	shown.see("Its worktree is gone");
	shown.press("1");
	shown.see("F1: Fixed. What changed?");
	shown.press("done\r");
	shown.see("all dealt with");
	thread::sleep(Duration::from_millis(800));
	shown.press("c");
	shown.see("The review is closed.");
	assert!(!held.path().join("w").exists());
}

/// Reviewers write while the person watches.
#[test]
fn a_review_that_runs_fills_in() {
	let project = Project::new("running");
	let mut shown = Shown::new(&project.root());
	shown.see("1 running");
	shown.see("F2  It leaks");
	project.write(&[
		finding("F1", "It breaks"),
		finding("F2", "It leaks"),
		finding("F3", "It burns"),
	]);
	shown.see("F3  It burns");
	shown.press("\r");
	shown.see("line 30;");
	shown.press("1");
	shown.see("The review is still running.");
	project.state("complete");
	shown.see("1-3 decide");
	shown.press("u");
	shown.see("3 open");
}

/// An agent settles it while the person writes. Both are told apart, and no
/// word of the person's is lost.
#[test]
fn what_an_agent_settled_first_stands() {
	let project = Project::new("complete");
	let mut shown = project.shown();
	shown.press("3Issue 9");
	shown.see("Issue 9");
	let given = runs::Settlement {
		status: "fixed",
		resolution: Some("by an agent"),
		..runs::Settlement::default()
	};
	runs::set(&project.run(), &["F1".into()], given).expect("it is set");
	shown.press("\r");
	shown.see("F1 has changed since you read it");
	shown.see("Issue 9");
	assert_eq!(project.findings()[0].resolution, "by an agent");
}

/// Their editor opens at the line, and the view goes on.
#[test]
fn a_place_is_opened_in_the_editor() {
	let project = Project::new("complete");
	let mut shown = project.shown();
	let bin = shown.home.path().join("bin");
	fs::create_dir(&bin).expect("a folder can be made");
	let code = bin.join("code");
	let script = "#!/bin/sh\necho \"$@\" >\"$HOME/opened\"\n";
	fs::write(&code, script).expect("it is written");
	fs::set_permissions(&code, fs::Permissions::from_mode(0o755))
		.expect("it may run");
	fs::write(
		shown.home.path().join(".claude/adversarial-review.toml"),
		"[pane]\neditor = \"code\"\n",
	)
	.or_else(|_| {
		fs::create_dir_all(shown.home.path().join(".claude"))?;
		fs::write(
			shown.home.path().join(".claude/adversarial-review.toml"),
			"[pane]\neditor = \"code\"\n",
		)
	})
	.expect("it is written");
	shown.press("o");
	shown.see("Opened in code.");
	let opened = fs::read_to_string(shown.home.path().join("opened"))
		.expect("it was started");
	let place = project.root().join("src/a.rs");
	let root = place.ancestors().nth(2).expect("the project").display();
	assert_eq!(opened, format!("{root} -g {}:30\n", place.display()));
	fs::remove_file(&place).expect("it goes");
	shown.see("src/a.rs is not there.");
	shown.click(shown.place_of("src/a.rs:30"));
	shown.see("Not opened: src/a.rs is not there.");
}

/// The person tries out colors with the view open.
#[test]
fn settings_count_as_soon_as_they_are_saved() {
	let project = Project::new("complete");
	let mut shown = project.shown();
	shown.set("layout = \"stacked\"\n[colors]\nhigh = \"#010203\"\n");
	let color = vt100::Color::Rgb(1, 2, 3);
	shown.until("in the color", |screen| {
		let (rows, columns) = screen.size();
		let mut cells =
			(0..rows).flat_map(|row| (0..columns).map(move |at| (row, at)));
		cells.any(|(row, at)| {
			screen
				.cell(row, at)
				.is_some_and(|one| one.fgcolor() == color)
		})
	});
	shown.until("stacked", |screen| !screen.contents().contains('│'));
	shown.press("v");
	shown.see("│");
	shown.set("layot = \"side\"\n");
	shown.see("view.toml, line 1: there is no setting \"layot\"");
}

/// The wheel over the code goes through the file.
#[test]
fn the_code_is_scrolled_with_the_wheel() {
	let project = Project::new("complete");
	let mut shown = project.shown();
	let (line, column) = shown.place_of("line 30;");
	let up = format!("\x1b[<64;{};{}M", column + 1, line + 1);
	for _ in 0..12 {
		shown.press(&up);
	}
	shown.see(" 1 line 1;");
	shown.press("j");
	shown.see("▸30 line 30;");
}

/// Code is copied without the numbers beside it, and a finding whole.
#[test]
fn code_and_a_finding_are_copied() {
	/// What the terminal was last asked to copy.
	fn copied(shown: &mut Shown) -> String {
		shown.see("Given to your terminal to copy.");
		let written = String::from_utf8_lossy(&shown.written).into_owned();
		let start = written.rfind("\u{1b}]52;c;").expect("it is asked");
		let text = &written[start + 7..];
		text[..text.find('\u{7}').expect("it ends")].to_owned()
	}
	let project = Project::new("complete");
	let mut shown = project.shown();
	let (line, column) = shown.place_of("line 30;");
	let (x, y) = (column + 1, line + 1);
	// From the numbers of one line to past the end of the next.
	shown.press(&format!("\u{1b}[<0;{x};{y}M"));
	shown.press(&format!("\u{1b}[<32;{};{}M", x + 20, y + 1));
	shown.press(&format!("\u{1b}[<0;{};{}m", x + 20, y + 1));
	// `line 30;` and `line 31;`, in the 64 characters.
	assert_eq!(copied(&mut shown), "bGluZSAzMDsKbGluZSAzMTs=");
	shown.press("j");
	shown.until("the notice gone", |it| !it.contents().contains("Given to"));
	shown.press("y");
	assert!(copied(&mut shown).len() > 30);
	shown.press("q");
	assert!(shown.end());
}

/// Whatever ends it, the next command finds its terminal as before.
#[test]
fn the_terminal_is_put_back_however_it_ends() {
	let project = Project::new("complete");
	for how in ["q", "\x03", "TERM"] {
		let mut shown = project.shown();
		if how == "TERM" {
			let id = shown.child.process_id().expect("it runs").to_string();
			let ran = Command::new("/bin/kill").args(["-TERM", &id]).status();
			assert!(ran.expect("it runs").success());
		} else {
			shown.press("1");
			shown.see("What changed?");
			shown.press(if how == "q" { "\x1b" } else { "" });
			if how == "q" {
				shown.see("1-3 decide");
			}
			shown.press(how);
		}
		shown.end();
		assert!(shown.is_put_back(), "{how:?}");
	}
	assert!(project.findings().iter().all(|one| one.status == "open"));
}

/// A view whose terminal can be closed: it is read here and by no thread,
/// which would hold it open.
struct Closing {
	/// The program.
	child: Box<dyn Child + Send + Sync>,
	/// What the person types goes in here.
	keys: Box<dyn Write + Send>,
	/// What the program writes.
	reader: Box<dyn Read + Send>,
	/// The terminal as that has left it.
	screen: vt100::Parser,
	/// The terminal's own side.
	master: Box<dyn MasterPty + Send>,
}

impl Closing {
	/// Starts the view in a folder, with this home folder.
	fn new(folder: &Path, home: &Path) -> Self {
		let size = PtySize {
			rows: 24,
			cols: 112,
			..PtySize::default()
		};
		let pair = native_pty_system().openpty(size).expect("a terminal");
		let mut command =
			CommandBuilder::new(env!("CARGO_BIN_EXE_adversarial-review"));
		command.arg("view");
		command.cwd(folder);
		command.env("HOME", home);
		let child = pair.slave.spawn_command(command).expect("it starts");
		drop(pair.slave);
		Self {
			child,
			keys: pair.master.take_writer().expect("it can be typed to"),
			reader: pair.master.try_clone_reader().expect("it is read"),
			screen: vt100::Parser::new(24, 112, 0),
			master: pair.master,
		}
	}

	/// Waits until the screen shows some words.
	fn see(&mut self, words: &str) {
		let mut buffer = [0; 4096];
		while !self.screen.screen().contents().contains(words) {
			let count = self.reader.read(&mut buffer).expect("it is shown");
			self.screen.process(&buffer[..count]);
		}
	}

	/// Types.
	fn press(&mut self, keys: &str) {
		self.keys.write_all(keys.as_bytes()).expect("it reads");
	}

	/// Closes the terminal, and waits for the view to end by itself: not
	/// brought down by there being nobody left to tell.
	fn close(mut self) {
		drop((self.reader, self.keys, self.master));
		let begun = Instant::now();
		let status = loop {
			if let Some(status) = self.child.try_wait().expect("a child") {
				break status;
			}
			if begun.elapsed() > PATIENCE {
				let _ = self.child.kill();
				panic!("it goes on without a terminal");
			}
			thread::sleep(Duration::from_millis(50));
		};
		assert_eq!(status.signal(), None);
	}
}

/// Its panel in an editor is closed.
#[test]
fn it_ends_when_its_terminal_is_closed() {
	let project = Project::new("complete");
	let mut shown = Closing::new(&project.root(), &project.root());
	shown.see("q quit");
	shown.close();
}

/// The same while a review waits for its chat, which must not begin it then.
#[test]
fn a_review_does_not_start_after_the_terminal_was_closed() {
	let project = Project::new("complete");
	let (root, home) = (project.root(), TempDir::new().expect("a folder"));
	let mut shown = Closing::new(&root, home.path());
	shown.see("Nothing breaks");
	shown.press("n");
	shown.see("What should be reviewed?");
	shown.press("3\r");
	shown.see("▸ src/");
	shown.press(" ");
	shown.see("1 file, 60 lines");
	assert_eq!(meet(home.path(), &root, "one"), Value::Null);
	shown.see("1  Zed");
	// A number means something else than before, and waits for a moment.
	thread::sleep(Duration::from_millis(800));
	shown.press("1");
	shown.see("Handed to Zed");
	shown.close();
	assert_eq!(meet(home.path(), &root, "one"), Value::Null);
}

/// A person starts it before there is any review, and watches the first come.
#[test]
fn a_project_without_reviews_is_no_mistake() {
	let folder = TempDir::new().expect("a folder can be made");
	let mut shown = Shown::new(folder.path());
	shown.see("No review was made in this project yet.");
	assert!(!folder.path().join(FOLDER).exists());
	let made = Project::new("complete");
	fs::rename(made.held.path().join(FOLDER), folder.path().join(FOLDER))
		.expect("it can be moved");
	shown.see("Nothing breaks");
}

/// Runs the program without a terminal.
fn plain(home: &Path, arguments: &[&str]) -> (bool, String, String) {
	let ran = Command::new(env!("CARGO_BIN_EXE_adversarial-review"))
		.args(arguments)
		.env("HOME", home)
		.env_remove("NO_COLOR")
		.current_dir(home)
		.stdin(Stdio::null())
		.output()
		.expect("it runs");
	let text = |bytes| String::from_utf8(bytes).expect("it is text");
	(ran.status.success(), text(ran.stdout), text(ran.stderr))
}

/// A script that starts it by mistake must not hang.
#[test]
fn without_a_terminal_it_says_so_and_ends() {
	let home = TempDir::new().expect("a folder can be made");
	let (is_good, printed, why) = plain(home.path(), &["view"]);
	assert!(!is_good && printed.is_empty());
	assert_eq!(why, "the view needs a terminal\n");
}

/// The person starts their settings from what is printed.
#[test]
fn the_looks_in_force_are_printed() {
	let home = TempDir::new().expect("a folder can be made");
	let folder = home.path().join(".claude/adversarial-review");
	fs::create_dir_all(&folder).expect("a folder can be made");
	let settings = folder.join("view.toml");
	let print = || {
		let (is_good, printed, wrong) =
			plain(home.path(), &["view", "--looks"]);
		assert!(is_good);
		(printed, wrong)
	};
	let (built_in, _) = print();
	assert!(built_in.contains("high     = { text = \"red\", bold = true }"));
	fs::write(&settings, "colors.place = \"red\"\nfont = 1\n")
		.expect("written");
	let (changed, wrong) = print();
	assert!(changed.contains("place    = { text = \"red\" }"));
	assert_eq!(wrong, "view.toml, line 2: there is no setting \"font\"\n");
	fs::write(&settings, &changed).expect("written");
	assert_eq!(print(), (changed, String::new()));
}

/// A panel is dragged wider and narrower while the person writes.
#[test]
fn it_can_be_resized_with_a_field_open() {
	let project = Project::new("complete");
	let mut shown = project.shown();
	shown.press("1As before");
	shown.see("As before");
	for (rows, cols) in [(6, 20), (5, 19), (40, 60), (24, 112)] {
		let size = PtySize {
			rows,
			cols,
			..PtySize::default()
		};
		shown.master.resize(size).expect("it can be resized");
		shown.screen.screen_mut().set_size(rows, cols);
		let words = if cols < 20 { "Too small" } else { "As before" };
		shown.see(words);
	}
	shown.press("\r");
	shown.see("F1 is fixed.");
}

/// Has a chat of the plugin's look once, as its timer does, and gives what it
/// took.
fn meet(home: &Path, root: &Path, id: &str) -> Value {
	let mut child = Command::new(env!("CARGO_BIN_EXE_adversarial-review"))
		.args(["plugin", "meet"])
		.env("HOME", home)
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.spawn()
		.expect("it starts");
	let chat = json!({
		"id": id, "app": "Zed", "name": "Fix rounding", "is_busy": false,
	});
	let given = json!({"cwd": root, "chat": chat}).to_string();
	let mut stdin = child.stdin.take().expect("it reads");
	stdin.write_all(given.as_bytes()).expect("it reads");
	drop(stdin);
	let ended = child.wait_with_output().expect("it ends");
	assert!(ended.status.success());
	let said: Value = serde_json::from_slice(&ended.stdout).expect("JSON");
	said["review"].clone()
}

/// Has a chat answer until it is listed: a busy computer may take longer than
/// an answer counts.
fn answer(shown: &mut Shown, root: &Path, id: &str) {
	let begun = Instant::now();
	while !shown.screen.screen().contents().contains("1  Zed") {
		assert!(begun.elapsed() < PATIENCE, "no chat is listed");
		assert_eq!(meet(shown.home.path(), root, id), Value::Null);
		for _ in 0..10 {
			shown.take();
		}
	}
	// A number means something else than before, and waits for a moment.
	thread::sleep(Duration::from_millis(800));
}

/// The person's whole way: they pick a folder, hand it to a chat, and are at
/// the review once it begins there.
#[test]
fn a_review_is_picked_and_handed_to_a_chat() {
	let project = Project::new("complete");
	let root = project.root();
	fs::write(root.join("src/deep/b.rs"), "one\ntwo\n").expect("written");
	let mut shown = Shown::new(&root);
	shown.see("Nothing breaks");
	shown.press("n");
	shown.see("What should be reviewed?");
	// It is no repository, so there is one kind only.
	shown.until("only code", |screen| {
		!screen.contents().contains("This branch")
	});
	shown.press("\r");
	shown.see("▸ src/");
	shown.see("Looking for open Claude chats");
	shown.press("j\r");
	shown.see("▸ deep/");
	shown.press("j ");
	shown.see("1 picked");
	shown.see("1 file, 2 lines");
	answer(&mut shown, &root, "one");
	shown.press("d1");
	shown.see("Handed to Zed");
	let asked = meet(shown.home.path(), &root, "one");
	let what = json!({"scope": "code", "marks": {"src/deep": "picked"}});
	assert_eq!((&asked["what"], &asked["deep"]), (&what, &json!(true)));
	shown.see("Zed has it");
	let begun = Project::new("running");
	let facts = begun.run().join("run.json");
	let text = fs::read_to_string(&facts).expect("it reads");
	let of = r#"{"target": "path", "paths": ["src/deep"], "excluded": [],
		"reviewers": [{"id": "P1", "files": "parts/P1.txt"}], "#;
	fs::create_dir(begun.run().join("parts")).expect("it is made");
	fs::write(&facts, text.replacen('{', of, 1)).expect("it is written");
	for name in ["scope.txt", "left_out.jsonl", "parts/P1.txt"] {
		fs::write(begun.run().join(name), "").expect("it is written");
	}
	let to = root.join(FOLDER).join("20260104T130000Z-def");
	fs::rename(begun.run(), &to).expect("it can be moved");
	shown.see("The review has begun.");
	shown.see("F1  It breaks");
	shown.press("q");
	assert!(shown.end());
	let folder = shown.home.path().join(".claude/adversarial-review/handoff");
	let left = fs::read_dir(folder).expect("it is there").flatten();
	let left: Vec<_> = left.map(|entry| entry.file_name()).collect();
	assert!(left.iter().all(|name| name == "chat-one.json"), "{left:?}");
}

/// What the person took back, or left with, does not start later.
#[test]
fn a_review_taken_back_is_not_there_any_more() {
	let project = Project::new("complete");
	let root = project.root();
	let mut shown = Shown::new(&root);
	for how in ["x", "q"] {
		if how == "x" {
			shown.see("Nothing breaks");
			shown.press("n");
			shown.see("What should be reviewed?");
			shown.press("3\r");
			shown.see("▸ src/");
			shown.press(" ");
			shown.see("1 picked");
		}
		answer(&mut shown, &root, "one");
		shown.see("1 file, 60 lines");
		shown.press("1");
		shown.see("Handed to Zed");
		shown.press(how);
		if how == "x" {
			shown.see("Taken back. Nothing starts.");
		} else {
			assert!(shown.end());
		}
		assert_eq!(meet(shown.home.path(), &root, "one"), Value::Null, "{how}");
	}
}

/// With no chat open Claude Code is started in the same terminal, with what was
/// picked, and the view is there again after it.
#[test]
fn claude_code_is_started_and_the_view_comes_back() {
	let project = Project::new("complete");
	let root = project.root();
	let mut shown = Shown::new(&root);
	let bin = shown.home.path().join("bin");
	fs::create_dir_all(&bin).expect("a folder can be made");
	let script = "#!/bin/sh\necho \"$# $PWD $1\" >\"$HOME/said\"\n\
	              echo Claude is here\nread line\n";
	fs::write(bin.join("claude"), script).expect("it is written");
	fs::set_permissions(bin.join("claude"), fs::Permissions::from_mode(0o755))
		.expect("it may run");
	shown.see("Nothing breaks");
	shown.press("n");
	shown.see("What should be reviewed?");
	shown.press("3\r");
	shown.see("▸ src/");
	shown.press("j ");
	shown.see("No Claude chat is open in this project");
	shown.see("--path src");
	thread::sleep(Duration::from_millis(800));
	shown.press("1");
	shown.see("Claude is here");
	assert!(shown.is_put_back());
	shown.press("\r");
	shown.see("What should be read?");
	let said = fs::read_to_string(shown.home.path().join("said"));
	let command = "/adversarial-review:adversarial-review --path src";
	assert_eq!(
		said.expect("it was started"),
		format!("1 {} {command}\n", root.display())
	);
	shown.press("q");
	assert!(shown.end() && shown.is_put_back());
}

/// Whoever runs the view may keep word of its terminal's closing to itself. It
/// ends all the same, and does not look for keys for ever.
#[test]
fn it_ends_with_its_terminal_though_nobody_tells_it() {
	let home = TempDir::new().expect("a folder can be made");
	let ended = home.path().join("ended");
	let pair = native_pty_system()
		.openpty(PtySize::default())
		.expect("a terminal");
	let mut command = CommandBuilder::new("/bin/sh");
	command.args([
		"-c",
		"trap '' HUP; \"$0\" view; echo > \"$1\"",
		env!("CARGO_BIN_EXE_adversarial-review"),
		ended.to_str().expect("text"),
	]);
	command.cwd(home.path());
	command.env("HOME", home.path());
	command.env("TERM", "xterm-256color");
	let mut child = pair.slave.spawn_command(command).expect("it starts");
	drop(pair.slave);
	let mut reader = pair.master.try_clone_reader().expect("it is read");
	// It waits for keys once it has drawn all there is.
	let mut shown = Vec::new();
	while !String::from_utf8_lossy(&shown).contains("starts") {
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
