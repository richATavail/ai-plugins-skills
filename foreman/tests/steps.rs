//! Kinds of work and steps that a project adds: how each is seen to be done,
//! what makes it older, and what a session is told of one it passed over.

mod common;

use std::{fs, path::PathBuf, process::Command};

use common::{Ground, commit, git};
use foreman::ask;
use serde_json::{Value, json};

/// What the project's own file has.
const TRACKED: &str = "[agents]\nwithout_notes = [\"newcomer\"]\n\
	[steps.design]\ndone_by = \"report\"\nlasts = true\n\
	[steps.words]\ndone_by = \"report\"\n\
	[steps.new_eyes]\ndone_by = \"agent\"\nagent = \"newcomer\"\n\
	[steps.fuzz]\ndone_by = \"job\"\n\
	[kinds]\n\
	format = [\"design\", \"quick\", \"fuzz\", \"words\", \"new_eyes\", \"full\"]\n";

/// A project with steps of its own, and a piece of its own kind.
struct Desk {
	/// The project.
	ground: Ground,
	/// The piece's worktree.
	tree: PathBuf,
}

impl Desk {
	/// One whose piece has a commit.
	fn new() -> Self {
		let ground = Ground::new();
		let tree = ground.worktree("side");
		commit(&tree, "a.txt", "a");
		let desk = Self { ground, tree };
		desk.settle(TRACKED);
		desk.piece(&json!({"action": "start", "name": "Keys",
			"kind": "format", "worktree": desk.tree}))
			.expect("it starts");
		desk
	}

	/// Writes the project's settings.
	fn settle(&self, text: &str) {
		let folder = self.ground.root.join(".claude");
		fs::create_dir_all(&folder).expect("it is made");
		fs::write(folder.join("foreman.toml"), text).expect("it is written");
	}

	/// The person's folder.
	fn home(&self) -> PathBuf {
		self.ground.folder.join("home")
	}

	/// Asks as the session, with more fields.
	fn ask(&self, what: &str, more: &Value) -> Result<Value, String> {
		let mut given = json!({"session": "one", "folder": self.ground.root});
		let fields = given.as_object_mut().expect("it is an object");
		fields.extend(more.as_object().expect("it is an object").clone());
		ask::answer(&self.home(), what, &given).map_err(|why| why.to_string())
	}

	/// Calls the tool `piece`.
	fn piece(&self, input: &Value) -> Result<String, String> {
		let said =
			self.ask("tool", &json!({"tool": "piece", "input": input}))?;
		Ok(said["text"].as_str().expect("it is text").to_owned())
	}

	/// Says that a step was done.
	fn did(&self, step: &str, report: &str) -> Result<String, String> {
		self.piece(&json!({"action": "did", "piece": "W-01", "step": step,
			"report": report}))
	}

	/// The page of the piece, or the state page.
	fn page(&self, input: &Value) -> String {
		let given = json!({"tool": "state", "input": input});
		let said = self.ask("tool", &given).expect("the page is made");
		said["text"].as_str().expect("it is text").to_owned()
	}

	/// How the steps of the piece stand, a line each.
	fn steps(&self) -> Vec<String> {
		let page = self.page(&json!({"piece": "W-01"}));
		page.lines()
			.skip_while(|line| !line.starts_with("steps"))
			.enumerate()
			.take_while(|(at, line)| *at == 0 || line.starts_with(' '))
			.map(|(_, line)| line.get(9..).unwrap_or_default().to_owned())
			.collect()
	}

	/// Runs a command as a kind of job, and says whether it passed, with what
	/// was printed.
	fn run(&self, kind: &str, command: &str) -> (bool, String) {
		let mut run = Command::new(env!("CARGO_BIN_EXE_foreman"));
		run.current_dir(&self.tree)
			.env("HOME", self.home())
			.env("USERPROFILE", self.home())
			// These tests may run in a job of foreman's themselves.
			.env_remove("FOREMAN_JOB")
			.env_remove("CLAUDE_CODE_SESSION_ID")
			.args(["run", "--as", kind, "--", "git", command]);
		let ran = run.output().expect("it runs");
		let said = String::from_utf8_lossy(&ran.stderr).into_owned();
		(ran.status.success(), said)
	}

	/// Tells of an agent of a type that works on the piece.
	fn agent(&self, id: &str, kind: &str) {
		let told = json!({"told": [{"what": "began", "id": id,
			"title": "Try it", "task": "Work on W-01.", "kind": kind}]});
		self.ask("agents", &told).expect("it is told");
	}

	/// Tells that it ended.
	fn ends(&self, id: &str, has_reported: bool) {
		let told = json!({"told": [{"what": "ended", "id": id,
			"how": if has_reported { "completed" } else { "failed" },
			"has_reported": has_reported, "report": "It is fine."}]});
		self.ask("agents", &told).expect("it is told");
	}

	/// What the session is told between its turns. The plugin asks for it only
	/// where the look of every few seconds says so.
	fn news(&self) -> Option<String> {
		let tick = self.ask("tick", &json!({})).expect("it is answered");
		if tick["has_plan"] != true {
			return None;
		}
		let said = self.ask("landed", &json!({})).expect("it is answered");
		said["news"].as_str().map(str::to_owned)
	}
}

#[test]
fn each_step_is_done_by_what_shows_it() {
	let desk = Desk::new();
	assert_eq!(
		desk.steps(),
		[
			"no design yet",
			"no quick checks yet",
			"no fuzz yet",
			"no words yet",
			"no new eyes yet",
			"no full checks yet"
		]
	);
	fs::write(desk.tree.join("keys.md"), "Keys.").expect("it is written");
	git(&desk.tree, &["add", "-A"]);
	git(&desk.tree, &["commit", "-qm", "Say it"]);
	desk.did("design", "keys.md").expect("it is there");
	desk.did("words", "keys.md").expect("it is there");
	// One of another type, and one that did not report, count for nothing.
	desk.agent("a1", "other");
	desk.ends("a1", true);
	desk.agent("a2", "newcomer");
	assert!(desk.steps()[4].contains("new eyes running"));
	desk.ends("a2", false);
	assert_eq!(desk.steps()[4], "no new eyes yet");
	desk.agent("a3", "some-plugin:newcomer");
	desk.ends("a3", true);
	let (passed, said) = desk.run("fuzz", "status");
	assert!(passed && said.contains("job 1, fuzz, W-01"), "{said}");
	let steps = desk.steps();
	assert_eq!(steps[0], "design: said to be done: keys.md");
	assert_eq!(steps[2], "fuzz: passed");
	assert_eq!(steps[3], "words: said to be done: keys.md");
	assert_eq!(steps[4], "new eyes: passed");
	// Other code makes them older, but for the one that lasts.
	commit(&desk.tree, "b.txt", "b");
	let steps = desk.steps();
	assert_eq!(steps[0], "design: said to be done: keys.md");
	assert!(steps[2].starts_with("fuzz older by 1 file"), "{steps:?}");
	let words = "words (said: keys.md) older by 1 file";
	assert!(steps[3].starts_with(words), "{steps:?}");
	assert!(
		steps[4].starts_with("new eyes older by 1 file"),
		"{steps:?}"
	);
	// An older one holds where the session says why.
	desk.piece(&json!({"action": "holds", "piece": "W-01", "step": "fuzz",
		"why": "b is only words"}))
		.expect("it is kept");
	assert!(desk.steps()[2].contains("said to hold: b is only words"));
	let (passed, _) = desk.run("fuzz", "no-such-command");
	assert!(!passed);
	assert!(desk.steps()[2].starts_with("fuzz failed"));
}

#[test]
fn a_report_has_to_be_there_and_only_what_nothing_shows_is_said() {
	let desk = Desk::new();
	for (step, report, why) in [
		("design", "none.md", "there is no none.md"),
		("design", "../outside.md", "there is no ../outside.md"),
		("design", "D-7KQ2", "there is no D-7KQ2"),
		("fuzz", "a.txt", "give design or words"),
		("quick", "a.txt", "give design or words"),
		("dance", "a.txt", "give design or words"),
	] {
		fs::write(desk.ground.folder.join("outside.md"), "x").expect("written");
		let said = desk.did(step, report).expect_err("it is refused");
		assert!(said.contains(why), "{step} {report}: {said}");
	}
	desk.piece(&json!({"action": "change", "piece": "W-01", "kind": "code"}))
		.expect("it is changed");
	let said = desk.did("design", "a.txt").expect_err("code has none");
	assert!(said.contains("has no step design"), "{said}");
	for (kind, why) in [
		("design", "design is no step that a job is run as"),
		("dance", "break, measure or fuzz"),
		("step", "break, measure or fuzz"),
	] {
		let (passed, said) = desk.run(kind, "status");
		assert!(!passed && said.contains(why), "{kind}: {said}");
	}
}

#[test]
fn a_kind_is_known_by_the_settings_and_kept_without_them() {
	let desk = Desk::new();
	let page = desk.page(&json!({}));
	let kinds = "format (design, quick, fuzz, words, new_eyes, full)";
	assert!(page.contains(kinds), "{page}");
	let said = desk
		.piece(&json!({"action": "change", "piece": "W-01", "kind": "dance"}))
		.expect_err("there is none");
	assert!(said.contains("chore or format"), "{said}");
	let said = desk
		.piece(&json!({"action": "change", "piece": "W-01",
			"leave_out": {"dance": "no music"}}))
		.expect_err("there is none");
	assert!(said.contains("there is no step dance: leave out"), "{said}");
	desk.piece(&json!({"action": "change", "piece": "W-01",
		"leave_out": {"new_eyes": "nothing to see"}}))
		.expect("it is left out");
	let steps = desk.steps();
	assert_eq!(steps[4], "new eyes: left out: nothing to see");
	// Without them it needs what code does, and says so.
	desk.settle("");
	let page = desk.page(&json!({"piece": "W-01"}));
	assert!(page.contains("format (kind not known here)"), "{page}");
	assert_eq!(
		desk.steps(),
		["no quick checks yet", "no review yet", "no full checks yet"]
	);
	let own = desk.home().join(".claude/foreman.toml");
	let before = fs::read_to_string(&own).unwrap_or_default();
	fs::write(&own, format!("{before}\n[kinds]\ncode = [\"quick\"]\n"))
		.expect("it is written");
	assert_eq!(desk.steps(), ["no quick checks yet"], "as code does here");
}

/// What an agent has not seen, or did not finish, is not shown as its step.
#[test]
fn an_agents_step_is_of_what_it_saw_to_the_end() {
	let desk = Desk::new();
	let ends = |id: &str, how: &str, has_reported: bool| {
		let told = json!({"told": [{"what": "ended", "id": id, "how": how,
			"has_reported": has_reported, "report": "Said."}]});
		desk.ask("agents", &told).expect("it is told");
	};
	for (id, how) in [("a1", "failed"), ("a2", "stopped")] {
		desk.agent(id, "newcomer");
		ends(id, how, true);
		assert_eq!(desk.steps()[4], "no new eyes yet", "{how}");
	}
	desk.agent("a3", "newcomer");
	commit(&desk.tree, "b.txt", "b");
	ends("a3", "completed", true);
	let step = &desk.steps()[4];
	assert!(step.starts_with("new eyes older by 1 file"), "{step}");
	// Nor what one began with that was only found at work.
	let told = json!({"told": [{"what": "began", "id": "a5", "title": "Try it",
		"task": "Work on W-01.", "kind": "newcomer", "is_there": true}]});
	desk.ask("agents", &told).expect("it is told");
	ends("a5", "completed", true);
	let step = &desk.steps()[4];
	assert!(step.contains("of code not recorded"), "{step}");
	desk.agent("a6", "newcomer");
	ends("a6", "completed", true);
	commit(&desk.tree, "c.txt", "c");
	// It is not known what a second look saw.
	desk.ask("agents", &json!({"told": [{"what": "woke", "id": "a3"}]}))
		.expect("it is told");
	ends("a3", "completed", false);
	let step = &desk.steps()[4];
	assert!(step.starts_with("new eyes older by 1 file"), "{step}");
	desk.agent("a4", "newcomer");
	ends("a4", "completed", true);
	assert_eq!(desk.steps()[4], "new eyes: passed");
}

#[test]
fn a_step_that_was_passed_over_is_told_once() {
	let desk = Desk::new();
	assert_eq!(desk.news(), None, "nothing has begun");
	desk.agent("a1", "general-purpose");
	assert_eq!(desk.news(), None, "whoever writes it does no step");
	let (passed, _) = desk.run("quick", "status");
	assert!(passed);
	let said = desk.news().expect("the design is lacking");
	let words = "W-01 has no design yet, which comes before its quick checks";
	assert!(said.contains(words), "{said}");
	assert!(!said.contains("fuzz"), "{said}");
	assert_eq!(desk.news(), None, "it is told once");
	desk.agent("a2", "newcomer");
	let said = desk.news().expect("two more are lacking");
	assert!(!said.contains("design"), "{said}");
	for step in ["fuzz", "words"] {
		let words = format!("has no {step} yet, which comes before its new");
		assert!(said.contains(&words), "{said}");
	}
}

#[test]
fn a_merge_into_the_wave_tells_of_what_is_lacking() {
	let desk = Desk::new();
	let wave = desk.ground.worktree("wave");
	desk.piece(&json!({"action": "start_wave", "name": "one",
		"branch": "wave", "worktree": wave}))
		.expect("it starts");
	desk.piece(&json!({"action": "change", "piece": "W-01", "wave": "one"}))
		.expect("it is in it");
	assert_eq!(desk.news(), None, "it is not merged");
	git(&wave, &["merge", "-q", "--no-ff", "-m", "Take it", "side"]);
	let said = desk.news().expect("they are lacking");
	assert!(said.contains("W-01 has no quick checks yet"), "{said}");
	let words = "W-01 has no design yet, and is merged into its wave";
	assert!(said.contains(words), "{said}");
	assert_eq!(desk.news(), None, "it is told once");
}

#[test]
fn a_review_that_begins_tells_of_what_comes_before_it() {
	let desk = Desk::new();
	desk.settle(
		"[steps.design]\ndone_by = \"report\"\n\
		 [kinds]\ncode = [\"design\", \"quick\", \"review\", \"full\"]\n",
	);
	desk.piece(&json!({"action": "change", "piece": "W-01", "kind": "code"}))
		.expect("it is changed");
	let begins = || {
		let given = json!({"at": desk.tree});
		let said = desk.ask("unchecked", &given).expect("it is answered");
		said["text"].as_str().unwrap_or_default().to_owned()
	};
	let words = "W-01 has no design yet, which comes before its review";
	let said = begins();
	assert!(said.contains(words), "{said}");
	assert!(!begins().contains(words), "it is told once");
}
