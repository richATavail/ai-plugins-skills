//! Reading the ledger and the reviews themselves, as this program does wherever
//! it knows their form.

mod common;

use std::{collections::BTreeMap, fs, path::PathBuf};

use common::{Ground, git};
use foreman::{
	link::{Link, ledger, reviews},
	text::Moment,
};
use ledger_pane::{project, store::Ledger};
use serde_json::json;

/// A ground whose person has a ledger with a question in it, and the
/// question's ID.
fn with_ledger() -> (Ground, String) {
	let ground = Ground::new();
	let of = ground.project();
	let project = project::project_of(&of).expect("it is a project");
	let mut open = Ledger::open(&ledger::database(&ground.folder.join("home")))
		.expect("it is made");
	let options = ["Never".to_owned(), "With a reason".to_owned()];
	let recorded = open
		.open_decision(
			&project,
			None,
			"May a refund go past 90 days?",
			&options,
		)
		.expect("it is recorded");
	(ground, recorded.id)
}

/// What lies in the ledger's folder, each file with its bytes.
fn whole_folder(ground: &Ground) -> BTreeMap<PathBuf, Vec<u8>> {
	let folder = ground.folder.join("home/.claude/ledger-pane");
	let found = fs::read_dir(folder).expect("it lists");
	found
		.map(|entry| entry.expect("it lists").path())
		.filter(|path| path.is_file())
		.map(|path| (path.clone(), fs::read(path).expect("it reads")))
		.collect()
}

/// Reads the ledger of the ground's project.
fn read(ground: &Ground) -> Link<ledger::Found> {
	let home = ground.folder.join("home");
	ledger::read(&home, &ground.project(), Moment(0), &[])
}

#[test]
fn the_ledger_is_read_without_its_program() {
	let (ground, id) = with_ledger();
	// From a worktree it is the same project.
	let tree = ground.worktree("side");
	let home = ground.folder.join("home");
	let tree = tree.to_str().expect("text");
	for found in [
		read(&ground),
		ledger::read(&home, tree, Moment(0), std::slice::from_ref(&id)),
	] {
		let Link::Read(found) = found else {
			panic!("{found:?}");
		};
		assert_eq!(found.decisions.len(), 1);
		assert_eq!(found.decisions[0].id, id);
		assert_eq!(found.decisions[0].options, ["Never", "With a reason"]);
		assert_eq!(found.open.expect("it is counted").decisions, 1);
	}
}

/// It may be of a version before or after the one in this program. Only the
/// program that the person has may change it.
#[test]
fn an_older_and_a_newer_ledger_stay_byte_for_byte() {
	for version in [5, 99] {
		let (ground, _) = with_ledger();
		let database = ledger::database(&ground.folder.join("home"));
		rusqlite::Connection::open(&database)
			.and_then(|raw| {
				raw.execute_batch(&format!(
					"PRAGMA user_version = {version};
					 UPDATE compatibility SET oldest_reader = {version};"
				))
			})
			.expect("the version can be set");
		let before = whole_folder(&ground);
		assert_eq!(read(&ground), Link::Missing, "{version}");
		assert_eq!(whole_folder(&ground), before, "{version}");
	}
}

#[cfg(unix)]
#[test]
fn the_ledgers_program_is_asked_for_another_form() {
	use std::os::unix::fs::PermissionsExt;
	let (ground, _) = with_ledger();
	let home = ground.folder.join("home");
	let program = foreman::link::program(&home, "ledger-pane");
	fs::create_dir_all(program.parent().expect("a folder")).expect("made");
	let answer = json!({"format": 1, "decisions": [],
		"open": {"decisions": 7, "beads": 0, "tickets": 0}});
	fs::write(&program, format!("#!/bin/sh\necho '{answer}'\n"))
		.expect("it is written");
	fs::set_permissions(&program, fs::Permissions::from_mode(0o755))
		.expect("it may run");
	let count = |ground: &Ground| {
		let read = read(ground);
		read.read()
			.expect("it is read")
			.open
			.expect("told")
			.decisions
	};
	// While the form is known it is not.
	assert_eq!(count(&ground), 1);
	rusqlite::Connection::open(ledger::database(&home))
		.and_then(|raw| raw.execute_batch("PRAGMA user_version = 4;"))
		.expect("the version can be set");
	assert_eq!(count(&ground), 7);
}

#[test]
fn a_person_without_a_ledger_yet_has_nothing_open() {
	let ground = Ground::new();
	assert_eq!(read(&ground), Link::Absent);
	// The plugin is there, and nothing was recorded yet.
	let folder = ground.folder.join("home/.claude/ledger-pane");
	fs::create_dir_all(&folder).expect("it is made");
	let found = read(&ground);
	let found = found.read().expect("it is read");
	assert!(found.decisions.is_empty());
	assert_eq!(found.open.expect("it is counted").decisions, 0);
	// And none is made by looking.
	assert_eq!(fs::read_dir(&folder).expect("it lists").count(), 0);
}

/// Each worktree keeps its own unless it is set otherwise.
#[test]
fn the_reviews_of_all_worktrees_are_read_without_their_program() {
	let ground = Ground::new();
	let home = ground.folder.join("home");
	let tree = ground.worktree("side");
	for (folder, id) in [
		(&ground.root, "20260104T120000Z-aaa"),
		(&tree, "20260105T120000Z-bbb"),
	] {
		let run = folder.join(".adversarial-review").join(id);
		fs::create_dir_all(&run).expect("it is made");
		let facts = json!({
			"run_id": id, "variant": "generic", "review": "blind",
			"mode": "base", "scope": "s", "base_commit": "",
			"reviewer_model": "m", "goal_source": "none", "state": "complete",
		});
		let finding = json!({
			"id": "F1", "severity": "low", "dimension": "d", "summary": "s",
			"failure_scenario": "f", "verdict": "confirmed",
		});
		fs::write(run.join("run.json"), facts.to_string()).expect("written");
		fs::write(run.join("findings.jsonl"), format!("{finding}\n"))
			.expect("written");
	}
	let project = ground.project();
	assert_eq!(reviews::read(&home, &project), Link::Absent);
	fs::create_dir_all(home.join(".claude/adversarial-review"))
		.expect("it is made");
	let found = reviews::read(&home, &project);
	let found = found.read().expect("they are read");
	let told: Vec<_> = found
		.iter()
		.map(|one| (one.id.as_str(), one.findings.open, &*one.worktree))
		.collect();
	let of = |folder: &PathBuf| foreman::project::real(folder).expect("there");
	let (tree, root) = (of(&tree), of(&ground.root));
	let expected = [
		("20260105T120000Z-bbb", 1, tree.as_str()),
		("20260104T120000Z-aaa", 1, root.as_str()),
	];
	assert_eq!(told, expected);
	assert!(found.iter().all(reviews::Review::is_open));
	// One that the person closed waits for nothing, whatever is left in it.
	let run = ground
		.root
		.join(".adversarial-review/20260104T120000Z-aaa/run.json");
	let facts = fs::read_to_string(&run).expect("it reads");
	let mut facts: serde_json::Value =
		serde_json::from_str(&facts).expect("it is JSON");
	facts["closed"] = json!({"at": "2026-01-06T12:00:00Z"});
	fs::write(&run, facts.to_string()).expect("written");
	let found = reviews::read(&home, &project);
	let found = found.read().expect("they are read");
	let open: Vec<bool> = found.iter().map(|one| one.is_open()).collect();
	assert_eq!(open, [true, false]);
	// Nothing was written beside what was there.
	let status = git(&ground.root, &["status", "--short", "-uall"]);
	assert_eq!(status.lines().count(), 2, "{status}");
}
