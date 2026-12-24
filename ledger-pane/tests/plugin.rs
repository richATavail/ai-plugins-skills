//! The jobs the Claude Code plugin has the program do, run as it runs them:
//! JSON in, JSON out, by the program that was built.

mod common;

use std::{
	env::consts::EXE_SUFFIX,
	fs,
	io::Write,
	path::{Path, PathBuf},
	process::{Command, Output, Stdio},
	thread,
	time::Duration,
};

use common::Held;
use rusqlite::Connection;
use serde_json::{Value, json};
use tempfile::TempDir;

/// Runs one job on `input`, given as it is.
fn run(job: &str, input: &str) -> Output {
	let mut child = Command::new(env!("CARGO_BIN_EXE_ledger-pane"))
		.args(["plugin", job])
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.expect("the program starts");
	// One that refuses the job may end without reading what it was sent.
	let _ = child
		.stdin
		.take()
		.expect("it has an input")
		.write_all(input.as_bytes());
	child.wait_with_output().expect("the program ends")
}

/// What a job gave, or why it failed.
fn done(job: &str, input: &Value) -> Result<Value, String> {
	let output = run(job, &input.to_string());
	if output.status.success() {
		assert_eq!(output.stderr, b"", "a job that worked says nothing else");
		return Ok(serde_json::from_slice(&output.stdout).expect("it is JSON"));
	}
	assert_eq!(output.stdout, b"", "a job that failed gives nothing");
	let why = String::from_utf8(output.stderr).expect("it is text");
	Err(why.trim_end().to_owned())
}

/// Runs a script on a database.
fn sql(database: &Path, script: &str) -> Result<Value, String> {
	let database = database.to_str().expect("the path is text");
	done("sql", &json!({"database": database, "sql": script}))
}

/// The plugin's scripts end in the one statement whose rows it wants, and
/// some have others before it that give rows too.
#[test]
fn the_last_rows_are_given() {
	let held = Held::new();
	let script = "SELECT 1 AS a;
		SELECT 2 AS b, NULL AS c, 1.5 AS d, 'é\n' AS e UNION ALL
		SELECT 3, 4, 5, 'x';
		CREATE TABLE t (x); -- and a remark";
	assert_eq!(
		sql(&held.path, script),
		Ok(json!([
			{"b": 2, "c": null, "d": 1.5, "e": "é\n"},
			{"b": 3, "c": 4, "d": 5, "e": "x"},
		]))
	);
	assert_eq!(sql(&held.path, "SELECT x FROM t"), Ok(json!([])));
	assert_eq!(sql(&held.path, ""), Ok(json!([])));
}

/// A script is one change: the plugin tells a name that is taken by the words
/// of the failure, and nothing of the script may then be there.
#[test]
fn the_first_failure_ends_the_script() {
	let held = Held::new();
	sql(&held.path, "CREATE TABLE t (x PRIMARY KEY)").expect("it is made");
	let why = sql(
		&held.path,
		"BEGIN; INSERT INTO t VALUES (1); INSERT INTO t VALUES (1); COMMIT;
		 SELECT 1 AS a",
	)
	.expect_err("the key is taken");
	assert!(why.starts_with("UNIQUE constraint failed: t.x"), "{why}");
	assert_eq!(sql(&held.path, "SELECT x FROM t"), Ok(json!([])));
}

/// `SQLite` checks them only when asked to, for each connection anew.
#[test]
fn foreign_keys_are_on() {
	let held = Held::new();
	sql(
		&held.path,
		"CREATE TABLE a (x PRIMARY KEY); CREATE TABLE b (x REFERENCES a(x))",
	)
	.expect("they are made");
	let why = sql(&held.path, "INSERT INTO b VALUES (1)");
	assert!(
		why.as_ref()
			.is_err_and(|why| why.contains("FOREIGN KEY constraint failed")),
		"{why:?}"
	);
}

/// Several sessions write to one ledger, and none may lose what it records
/// for another being at it.
#[test]
fn it_waits_for_another_writer() {
	let held = Held::new();
	sql(&held.path, "CREATE TABLE t (x)").expect("it is made");
	let other = held.raw();
	other
		.execute_batch("BEGIN IMMEDIATE; INSERT INTO t VALUES (1)")
		.expect("the lock is free");
	thread::scope(|scope| {
		let waiting =
			scope.spawn(|| sql(&held.path, "INSERT INTO t VALUES (2)"));
		thread::sleep(Duration::from_secs(1));
		assert!(!waiting.is_finished(), "it did not wait");
		other.execute_batch("COMMIT").expect("it is written");
		assert_eq!(waiting.join().expect("it ran"), Ok(json!([])));
	});
	assert_eq!(
		sql(&held.path, "SELECT COUNT(*) AS n FROM t"),
		Ok(json!([{"n": 2}]))
	);
}

/// The ledger's folder is not there before the first session.
#[test]
fn the_folder_is_made() {
	let held = Held::new();
	let below = held.path.with_file_name("a b/é/ledger.db");
	assert_eq!(sql(&below, "SELECT 1 AS a"), Ok(json!([{"a": 1}])));
	assert!(below.exists());
}

/// The script holds what the person wrote, which has no place in a pane's
/// line about a failure.
#[test]
fn a_script_it_cannot_read_is_not_repeated() {
	let held = Held::new();
	let why = sql(&held.path, "SELECT 'private' FROM nowhere");
	assert_eq!(why, Err("no such table: nowhere".to_owned()));
}

/// JSON holds no bytes, and to leave some out unsaid would lose them.
#[test]
fn bytes_are_refused() {
	let held = Held::new();
	let why = sql(&held.path, "SELECT x'00ff' AS a");
	assert_eq!(why, Err("the column a holds bytes".to_owned()));
}

/// What is wrong is shown in the plugin's pane after a colon, on one line.
#[test]
fn what_is_no_job_is_refused() {
	assert_eq!(
		done("no-such", &json!({})),
		Err("there is no job no-such".to_owned())
	);
	for input in ["", "{", "[]", "{\"database\": 1}"] {
		let output = run("sql", input);
		let why = String::from_utf8_lossy(&output.stderr);
		assert_eq!(output.status.code(), Some(1), "{input}: {why}");
		assert_eq!(why.lines().count(), 1, "{input}: {why}");
	}
}

/// An older ledger as the copy before an upgrade finds it.
fn older() -> Held {
	let held = Held::new();
	sql(
		&held.path,
		"PRAGMA journal_mode = WAL; CREATE TABLE t (x);
		 INSERT INTO t VALUES ('é'), ('two'); PRAGMA user_version = 3",
	)
	.expect("it is made");
	held
}

/// Copies the ledger as of version 3, on the day given.
fn copy_on(held: &Held, day: &str) -> Result<Value, String> {
	let database = held.path.to_str().expect("the path is text");
	done(
		"copy",
		&json!({"database": database, "version": 3, "day": day}),
	)
}

/// Copies the ledger on the day the tests' copies are made.
fn copy(held: &Held) -> Result<Value, String> {
	copy_on(held, "2026-12-21")
}

/// The names in the ledger's folder but for the ledger's own, in order.
fn beside(held: &Held) -> Vec<String> {
	let folder = held.path.parent().expect("it is in a folder");
	let mut names: Vec<String> = fs::read_dir(folder)
		.expect("the folder can be listed")
		.map(|entry| entry.expect("it can be read").file_name())
		.map(|name| name.into_string().expect("it is text"))
		.filter(|name| !name.starts_with("ledger.db"))
		.collect();
	names.sort();
	names
}

/// The first name of the day.
const FIRST: &str = "ledger-v3-2026-12-21.db";
/// The next one that day.
const SECOND: &str = "ledger-v3-2026-12-21-2.db";

/// The one way back to an older plugin: every row, at the version it reads.
#[test]
fn a_copy_is_whole_and_of_the_version_asked_for() {
	let held = older();
	assert_eq!(copy(&held), Ok(json!({"name": FIRST})));
	assert_eq!(beside(&held), [FIRST]);
	let copied = Connection::open(held.path.with_file_name(FIRST))
		.expect("the copy opens");
	let found: (String, i64) = copied
		.query_row(
			"SELECT group_concat(x), (SELECT user_version FROM
				pragma_user_version) FROM t",
			[],
			|row| Ok((row.get(0)?, row.get(1)?)),
		)
		.expect("the copy reads");
	assert_eq!(found, ("é,two".to_owned(), 3));
}

/// It holds what the ledger does, which may be closed to other people.
#[cfg(unix)]
#[test]
fn a_copy_is_the_persons_alone() {
	use std::os::unix::fs::PermissionsExt;
	let held = older();
	copy(&held).expect("it is copied");
	let about = fs::metadata(held.path.with_file_name(FIRST));
	let mode = about.expect("it is there").permissions().mode();
	assert_eq!(mode & 0o777, 0o600);
}

/// The person restarts several sessions at once after an update.
#[test]
fn sessions_at_once_leave_one_copy() {
	let held = older();
	thread::scope(|scope| {
		let all: Vec<_> = (0..8).map(|_| scope.spawn(|| copy(&held))).collect();
		for one in all {
			let given = one.join().expect("it ran");
			assert_eq!(given, Ok(json!({"name": FIRST})));
		}
	});
	assert_eq!(beside(&held), [FIRST]);
}

/// Someone who went back and upgrades again the same day has two ledgers, and
/// neither copy may cost them the other.
#[test]
fn another_ledgers_copy_is_kept() {
	let held = older();
	let first = held.path.with_file_name(FIRST);
	fs::write(&first, "theirs").expect("it is written");
	fs::create_dir(held.path.with_file_name(SECOND)).expect("it is made");
	let third = "ledger-v3-2026-12-21-3.db";
	assert_eq!(copy(&held), Ok(json!({"name": third})));
	assert_eq!(beside(&held), [SECOND, third, FIRST]);
	assert_eq!(fs::read(first).expect("it reads"), b"theirs");
}

/// Another session may upgrade the ledger first; a copy of what it then is
/// would be named for a version it does not hold.
#[test]
fn a_ledger_upgraded_meanwhile_is_refused() {
	let held = older();
	sql(&held.path, "PRAGMA user_version = 4").expect("it is upgraded");
	assert_eq!(copy(&held), Err("the copy has schema 4, not 3".to_owned()));
	assert_eq!(beside(&held), [""; 0]);
}

/// A damaged ledger is when a copy would be needed most, and a bad one would
/// only pass for a way back.
#[test]
fn a_damaged_ledger_is_not_copied() {
	let held = older();
	sql(
		&held.path,
		"INSERT INTO t SELECT hex(randomblob(500)) FROM t a, t b, t c, t d;
		 PRAGMA journal_mode = DELETE",
	)
	.expect("it is filled");
	let mut bytes = fs::read(&held.path).expect("it reads");
	let half = bytes.len() / 2;
	bytes[half..half + 4096].fill(0xff);
	fs::write(&held.path, bytes).expect("it is written");
	assert_eq!(
		copy(&held),
		Err("database disk image is malformed".to_owned())
	);
	assert_eq!(beside(&held), [""; 0]);
}

/// More than a few in a day means that something is wrong, and more would
/// only fill the disk.
#[test]
fn twenty_a_day_and_no_more() {
	let held = older();
	fs::write(held.path.with_file_name(FIRST), "x").expect("it is written");
	for nth in 2..=20 {
		let name = format!("ledger-v3-2026-12-21-{nth}.db");
		fs::write(held.path.with_file_name(name), "x").expect("it is written");
	}
	assert_eq!(
		copy(&held),
		Err("there are 20 copies from today already".to_owned())
	);
	assert_eq!(beside(&held).len(), 20);
}

/// The day goes into a file's name, which may lead nowhere else, and a name
/// the plugin does not know is never deleted.
#[test]
fn a_day_that_is_no_day_is_refused() {
	let held = older();
	for day in ["../x", "2026-12-1", "2026-12-21x", "2026/12/21", ""] {
		assert_eq!(copy_on(&held, day), Err(format!("{day:?} is no day")));
	}
	assert_eq!(beside(&held), [""; 0]);
}

/// To make an empty ledger and copy it would pass for a way back.
#[test]
fn a_ledger_that_is_not_there_is_not_copied() {
	let held = older();
	fs::remove_file(&held.path).expect("it goes");
	let why = copy(&held).expect_err("there is nothing to copy");
	assert!(why.starts_with("unable to open database file"), "{why}");
	assert!(!held.path.exists());
	assert_eq!(beside(&held), [""; 0]);
}

/// The line by which Claude Code says what a session was forked from.
fn derived(from: &str) -> String {
	json!({"type": "derived-from", "sessions": [{"id": from, "via": "fork"}]})
		.to_string()
}

/// Claude Code's `projects` folder, holding these transcripts by their path.
fn projects(transcripts: &[(&str, &[u8])]) -> TempDir {
	let folder = TempDir::new().expect("a folder can be made");
	for (path, text) in transcripts {
		let path = folder.path().join(path);
		fs::create_dir_all(path.parent().expect("it is in a folder"))
			.expect("the folder is made");
		fs::write(path, text).expect("it is written");
	}
	folder
}

/// The lines naming what each of these chats was forked from.
fn forks(folder: &Path, chats: &[&str]) -> Value {
	let folder = folder.to_str().expect("the path is text");
	done(
		"chats",
		&json!({
			"folder": folder,
			"type": "derived-from",
			"chats": chats,
			"is_first_only": true,
		}),
	)
	.expect("it is looked for")
}

/// Which folder a chat's transcript is in is not known, and one that moved
/// between projects leaves a transcript in each.
#[test]
fn lines_are_found_in_every_folder() {
	let (old, older) = (derived("old"), derived("older"));
	let folder = projects(&[
		("-a/new.jsonl", format!("{{}}\n{old}\n{{}}\n").as_bytes()),
		("-b/c/new.jsonl", older.as_bytes()),
		("-b/old.jsonl", b"{\"type\":\"user\"}\n"),
		("-b/new.jsonl.bak", old.as_bytes()),
	]);
	let mut found = forks(folder.path(), &["new", "old", "gone"]);
	let lines = found["new"].as_array_mut().expect("it is a list");
	lines.sort_by_key(ToString::to_string);
	let mut both = [json!(old), json!(older)];
	both.sort_by_key(ToString::to_string);
	assert_eq!(found, json!({"new": both, "old": [], "gone": []}));
}

/// What a chat was forked from is near the top of its transcript, which may
/// be very long. What it went on as is at the end, and may be said again.
#[test]
fn only_the_first_of_a_file_when_asked() {
	let text = format!("{}\r\n{}\n", derived("a"), derived("b"));
	let folder = projects(&[("-a/new.jsonl", text.as_bytes())]);
	assert_eq!(
		forks(folder.path(), &["new"]),
		json!({"new": [derived("a")]})
	);
	let path = folder.path().to_str().expect("the path is text");
	let all = done(
		"chats",
		&json!({"folder": path, "type": "derived-from", "chats": ["new"],
			"is_first_only": false}),
	);
	assert_eq!(all, Ok(json!({"new": [derived("a"), derived("b")]})));
}

/// Some keep Claude Code's folder elsewhere, behind a link.
#[cfg(unix)]
#[test]
fn a_projects_folder_that_is_a_link_is_entered() {
	let folder = projects(&[("-a/new.jsonl", derived("old").as_bytes())]);
	let other = TempDir::new().expect("a folder can be made");
	let link = other.path().join("projects");
	std::os::unix::fs::symlink(folder.path(), &link).expect("it is linked");
	// One inside that leads back would otherwise be walked without end.
	std::os::unix::fs::symlink(folder.path(), folder.path().join("-a/up"))
		.expect("it is linked");
	assert_eq!(forks(&link, &["new"]), json!({"new": [derived("old")]}));
}

/// Another project's folder may be closed to this session.
#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_read_hides_no_other() {
	use std::os::unix::fs::PermissionsExt;
	let folder = projects(&[
		("-a/new.jsonl", derived("a").as_bytes()),
		("-b/new.jsonl", derived("b").as_bytes()),
		("-c/new.jsonl", derived("c").as_bytes()),
	]);
	let closed = folder.path().join("-b");
	let allow = |mode| {
		fs::set_permissions(&closed, fs::Permissions::from_mode(mode))
			.expect("it can be set");
	};
	allow(0o000);
	let found = forks(folder.path(), &["new"]);
	allow(0o700);
	assert_eq!(found["new"].as_array().map(Vec::len), Some(2));
}

/// An ID comes from a transcript, and names one file whatever is in it.
#[test]
fn an_id_is_a_name_and_no_pattern() {
	let folder = projects(&[("-a/new.jsonl", derived("old").as_bytes())]);
	assert_eq!(
		forks(folder.path(), &["*", "../-a/new"]),
		json!({"*": [], "../-a/new": []})
	);
}

/// A transcript cut off in the middle of a character, or not there at all,
/// costs only what it would have said.
#[test]
fn a_line_that_is_not_text_is_passed_over() {
	let good = derived("old");
	let mut text = b"\xff\"type\":\"derived-from\"\n".to_vec();
	text.extend_from_slice(good.as_bytes());
	let folder = projects(&[("-a/new.jsonl", &text)]);
	assert_eq!(forks(folder.path(), &["new"]), json!({"new": [good]}));
	let nowhere = folder.path().join("nowhere");
	assert_eq!(forks(&nowhere, &["new"]), json!({"new": []}));
}

/// Runs git in a folder, with an identity of its own.
fn git(folder: &Path, arguments: &[&str]) {
	let done = Command::new("git")
		.arg("-C")
		.arg(folder)
		.args(["-c", "user.name=t", "-c", "user.email=t@t.test"])
		.args(arguments)
		.output()
		.expect("git runs");
	assert!(done.status.success(), "{done:?}");
}

/// The project a folder is in, by the rule the server files an agent's items
/// by, so that the plugin files the same work in the same place.
#[test]
fn a_folders_project_is_told() {
	let top = TempDir::new().expect("a folder can be made");
	let (app, below) = (top.path().join("App"), top.path().join("App/src"));
	fs::create_dir_all(&below).expect("the folder is made");
	git(&app, &["init", "-q"]);
	git(&app, &["remote", "add", "origin", "https://git.test/app"]);
	let told = |folder: &Path| {
		done(
			"project",
			&json!({"folder": folder.to_str().expect("text")}),
		)
	};
	let given = told(&below).expect("it is told");
	assert_eq!(given["remote"], "https://git.test/app");
	let root = given["root"].as_str().expect("it is text");
	assert!(root.ends_with("/App"), "{root}");
	assert_eq!(told(&app), Ok(given));
	assert!(told(&top.path().join("nowhere")).is_err());
}

/// Windows opens a folder in whatever letter case it is typed, and a terminal
/// keeps what was typed: one project would be two.
#[cfg(windows)]
#[test]
fn a_folder_has_one_project_in_any_letter_case() {
	let top = TempDir::new().expect("a folder can be made");
	let app = top.path().join("App");
	let plain = top.path().join("Plain");
	fs::create_dir_all(&app).expect("the folder is made");
	fs::create_dir_all(&plain).expect("the folder is made");
	git(&app, &["init", "-q"]);
	for folder in [&app, &plain] {
		let folder = folder.to_str().expect("it is text");
		let told = |folder: &str| done("project", &json!({"folder": folder}));
		let given = told(folder).expect("it is told");
		assert_eq!(told(&folder.to_uppercase()), Ok(given.clone()));
		assert_eq!(told(&folder.to_lowercase()), Ok(given));
	}
}

/// This program's version, which is the plugin's.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// People tell of a problem by a version, and have one of the plugin's.
#[test]
fn the_program_and_the_plugin_have_one_version() {
	let manifest = Path::new(env!("CARGO_MANIFEST_DIR"))
		.join("../plugins/claude-code/ledger-pane/.claude-plugin/plugin.json");
	let manifest = fs::read(manifest).expect("the plugin is beside it");
	let manifest: Value =
		serde_json::from_slice(&manifest).expect("it is JSON");
	assert_eq!(manifest["version"], VERSION);
}

/// A home for the copy, whose folder is not made yet, and the copy's path.
fn home() -> (TempDir, PathBuf) {
	let home = tempfile::tempdir().expect("a folder can be made");
	// People's names have spaces, and so have their home folders.
	let copy = home.path().join("a home/bin");
	(home, copy.join(format!("ledger-pane{EXE_SUFFIX}")))
}

/// Has the program copy itself to where `copy` is to be.
fn install(copy: &Path, is_update: bool) -> Result<Value, String> {
	let folder = copy.parent().expect("it is in a folder");
	done(
		"install",
		&json!({"folder": folder, "is_update": is_update}),
	)
}

/// What a copy at `copy` is told of as, at a version.
fn at(copy: &Path, version: &str) -> Result<Value, String> {
	Ok(json!({"path": copy, "version": version}))
}

/// What a copy says of itself, run as a person runs it.
fn told_by(copy: &Path) -> String {
	let output = Command::new(copy).arg("--version").output();
	let output = output.expect("the copy starts");
	String::from_utf8(output.stdout).expect("it is text")
}

/// What is in the copy's folder but the copy.
fn left_beside(copy: &Path) -> Vec<String> {
	let folder = copy.parent().expect("it is in a folder");
	fs::read_dir(folder)
		.expect("the folder reads")
		.map(|entry| entry.expect("it reads").path())
		.filter(|path| path != copy)
		.map(|path| path.display().to_string())
		.collect()
}

/// Puts something else where the copy goes.
fn put(copy: &Path, text: &str) {
	fs::create_dir_all(copy.parent().expect("it is in a folder"))
		.expect("the folder is made");
	fs::write(copy, text).expect("it is written");
	#[cfg(unix)]
	{
		use std::os::unix::fs::PermissionsExt;
		fs::set_permissions(copy, fs::Permissions::from_mode(0o755))
			.expect("it may be run");
	}
}

#[test]
fn the_program_copies_itself() {
	let (_home, copy) = home();
	assert_eq!(install(&copy, false), at(&copy, VERSION));
	assert_eq!(told_by(&copy).trim_end(), format!("ledger-pane {VERSION}"));
	assert_eq!(left_beside(&copy), [""; 0]);
	#[cfg(unix)]
	{
		use std::os::unix::fs::PermissionsExt;
		let mode = fs::metadata(&copy).expect("it is there").permissions();
		assert_eq!(mode.mode() & 0o777, 0o755);
	}
	assert_eq!(install(&copy, false), at(&copy, VERSION), "a second time");
}

/// The plugin asks at each start, and most people never wanted a copy.
#[test]
fn an_update_makes_no_first_copy() {
	let (_home, copy) = home();
	assert_eq!(install(&copy, true), Ok(Value::Null));
	assert!(!copy.parent().expect("it is in a folder").exists());
}

#[test]
fn what_is_no_program_is_replaced() {
	let (_home, copy) = home();
	put(&copy, "no program");
	assert_eq!(install(&copy, true), at(&copy, VERSION));
	assert_eq!(told_by(&copy).trim_end(), format!("ledger-pane {VERSION}"));
}

/// Two sessions may run two versions of the plugin.
#[cfg(unix)]
#[test]
fn an_older_copy_is_replaced_and_a_newer_one_is_not() {
	let (_home, copy) = home();
	put(&copy, "#!/bin/sh\necho ledger-pane 3.0.9\n");
	assert_eq!(install(&copy, true), at(&copy, VERSION));
	assert_eq!(told_by(&copy).trim_end(), format!("ledger-pane {VERSION}"));

	put(&copy, "#!/bin/sh\necho ledger-pane 99.0.0\n");
	for is_update in [true, false] {
		assert_eq!(install(&copy, is_update), at(&copy, "99.0.0"));
	}
	assert_eq!(told_by(&copy).trim_end(), "ledger-pane 99.0.0");
}

/// Windows may look a program over for longer than anyone waits before it
/// first starts, so one that says nothing may be a newer one. Only a person
/// who asks for the copy has it replaced.
#[cfg(unix)]
#[test]
fn a_copy_that_says_nothing_is_replaced_only_when_asked_for() {
	let (_home, copy) = home();
	let silent = "#!/bin/sh\nexec sleep 60\n";
	put(&copy, silent);
	assert_eq!(install(&copy, true), Ok(Value::Null));
	assert_eq!(fs::read_to_string(&copy).expect("it reads"), silent);
	assert_eq!(install(&copy, false), at(&copy, VERSION));
	assert_eq!(told_by(&copy).trim_end(), format!("ledger-pane {VERSION}"));
}

/// A session with a newer plugin may start while this one asks the old copy.
#[cfg(unix)]
#[test]
fn a_newer_copy_that_comes_meanwhile_stays() {
	let (_home, copy) = home();
	put(&copy, "#!/bin/sh\nsleep 2\necho ledger-pane 3.0.9\n");
	thread::scope(|scope| {
		let slow = scope.spawn(|| install(&copy, true));
		thread::sleep(Duration::from_millis(1_000));
		let newer = copy.with_file_name("newer");
		put(&newer, "#!/bin/sh\necho ledger-pane 99.0.0\n");
		fs::rename(&newer, &copy).expect("it takes the name");
		assert_eq!(slow.join().expect("it ends"), at(&copy, "99.0.0"));
	});
	assert_eq!(told_by(&copy).trim_end(), "ledger-pane 99.0.0");
	assert_eq!(left_beside(&copy), [""; 0]);
}

/// On Windows the old copy is moved aside before the new one takes its name,
/// and a computer may be turned off between the two.
#[test]
fn a_copy_lost_half_way_is_made_again() {
	let (_home, copy) = home();
	let aside = copy.with_file_name(format!("ledger-pane.1a.old{EXE_SUFFIX}"));
	put(&aside, "the old one");
	assert_eq!(install(&copy, true), at(&copy, VERSION));
	install(&copy, true).expect("the copy is looked at");
	assert_eq!(left_beside(&copy), [""; 0]);
}

/// Several chats start together after an update.
#[test]
fn sessions_that_update_together_leave_one_whole_copy() {
	let (_home, copy) = home();
	put(&copy, "no program");
	thread::scope(|scope| {
		let started: Vec<_> = (0..4)
			.map(|_| scope.spawn(|| install(&copy, true)))
			.collect();
		for one in started {
			let given = one.join().expect("it ends");
			assert_eq!(given, at(&copy, VERSION));
		}
	});
	assert_eq!(told_by(&copy).trim_end(), format!("ledger-pane {VERSION}"));
	// One of them may have looked while another's file was still in use.
	assert_eq!(install(&copy, true), at(&copy, VERSION));
	assert_eq!(left_beside(&copy), [""; 0]);
}

/// What a program that was stopped half way left there goes in time, and
/// what is not the program's own stays.
#[test]
fn old_leftovers_are_deleted() {
	let (_home, copy) = home();
	install(&copy, false).expect("the copy is made");
	let beside = |name: &str| copy.with_file_name(name);
	for name in ["ledger-pane.1a.part", "ledger-pane.2b.part", "notes.part"] {
		fs::write(beside(name), "").expect("it is written");
	}
	let long_ago = std::time::SystemTime::now() - Duration::from_secs(7200);
	for name in ["ledger-pane.1a.part", "notes.part"] {
		fs::File::options()
			.write(true)
			.open(beside(name))
			.and_then(|file| file.set_modified(long_ago))
			.expect("it is made older");
	}
	install(&copy, true).expect("the copy is looked at");
	assert!(!beside("ledger-pane.1a.part").exists());
	assert!(beside("ledger-pane.2b.part").exists(), "it may be in use");
	assert!(beside("notes.part").exists(), "it is somebody's own");
}

/// The person is told why, and keeps what they had.
#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_written_to_is_told_of() {
	use std::os::unix::fs::PermissionsExt;
	let (_home, copy) = home();
	put(&copy, "#!/bin/sh\necho ledger-pane 3.0.9\n");
	let folder = copy.parent().expect("it is in a folder");
	let closed = |mode| {
		fs::set_permissions(folder, fs::Permissions::from_mode(mode))
			.expect("the folder is closed or opened");
	};
	closed(0o555);
	let given = install(&copy, false);
	closed(0o755);
	let why = given.expect_err("nothing can be written there");
	assert!(why.starts_with("the program could not be copied"), "{why}");
	assert_eq!(told_by(&copy).trim_end(), "ledger-pane 3.0.9");
}
