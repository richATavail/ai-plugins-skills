//! The record's file, and what a project is.

mod common;

use std::{
	collections::BTreeSet,
	io::Write,
	path::Path,
	process::{Command, Stdio},
	thread,
};

use common::{Ground, commit, git};
use foreman::{git as asked, project, store::Store, trouble::Trouble};
use rusqlite::Connection;

/// The version of a record, and every table with its columns.
fn made_of(path: &Path) -> (i64, BTreeSet<String>) {
	let raw = Connection::open(path).expect("it opens");
	let version = raw
		.query_row("PRAGMA user_version", [], |row| row.get(0))
		.expect("it has one");
	let mut asked = raw
		.prepare(
			"SELECT t.name || '.' || c.name FROM sqlite_master AS t,
				pragma_table_info(t.name) AS c WHERE t.type = 'table'",
		)
		.expect("it is understood");
	let rows = asked.query_map([], |row| row.get(0)).expect("it is asked");
	(version, rows.collect::<Result<_, _>>().expect("it reads"))
}

#[test]
fn many_programs_open_and_write_a_new_record_at_once() {
	let ground = Ground::new();
	let path = ground.record();
	// Each waits five seconds for its turn, which many more would take where a
	// disk is slow, as on GitHub's Windows.
	let (programs, turns) = if cfg!(windows) { (8, 4) } else { (20, 10) };
	thread::scope(|scope| {
		for each in 0..programs {
			let path = &path;
			scope.spawn(move || {
				for turn in 0..turns {
					let mut store = Store::open(path).expect("it opens");
					let write = store.write().expect("it gets its turn");
					write
						.execute(
							"INSERT INTO notes (project, session, text, at)
							 VALUES ('p', 's', ?1, 0)",
							[format!("{each}-{turn}")],
						)
						.expect("it writes");
					write.commit().expect("it is kept");
				}
			});
		}
	});
	let count: i64 = ground
		.store()
		.read()
		.query_row("SELECT COUNT(DISTINCT text) FROM notes", [], |row| {
			row.get(0)
		})
		.expect("it counts");
	assert_eq!(count, programs * turns);
}

/// By many programs at once, as after the plugin was updated: each finds it
/// whole, and nothing in it is lost.
#[test]
fn a_record_of_an_earlier_version_is_brought_up_to_date() {
	let second = "ALTER TABLE agents DROP COLUMN compacts_at;
		 ALTER TABLE agents DROP COLUMN keep;";
	let first = "ALTER TABLE agents DROP COLUMN tokens;
		 ALTER TABLE agents DROP COLUMN window;
		 ALTER TABLE agents DROP COLUMN compactions;
		 ALTER TABLE agents DROP COLUMN full_told_at;";
	let third = "ALTER TABLE jobs DROP COLUMN cores;
		 ALTER TABLE jobs DROP COLUMN cpu_ms;";
	let fifth = "DROP TABLE plans; DROP TABLE plan_rows;
		 DROP TABLE plan_ties; DROP TABLE plan_changes; DROP TABLE plan_told;";
	let fourth = "DROP TABLE handoffs; ALTER TABLE jobs DROP COLUMN steps;
		 ALTER TABLE jobs DROP COLUMN steps_done;";
	let sixth = "DROP TABLE landings; ALTER TABLE jobs DROP COLUMN is_in_copy;
		 ALTER TABLE follow_ups DROP COLUMN wave;
		 ALTER TABLE follow_ups DROP COLUMN corrects;
		 ALTER TABLE follow_ups DROP COLUMN ended_why;
		 ALTER TABLE notes DROP COLUMN kind; ALTER TABLE notes DROP COLUMN wave;
		 ALTER TABLE notes DROP COLUMN corrects;";
	let seventh = "DROP TABLE costs; DROP TABLE cost_seen;
		 ALTER TABLE agents DROP COLUMN cost;
		 ALTER TABLE agents DROP COLUMN cost_total;
		 ALTER TABLE agents DROP COLUMN cost_run;";
	let eighth = "DROP TABLE session_runs; DROP TABLE agent_notes;
		 ALTER TABLE sessions DROP COLUMN is_working;
		 ALTER TABLE sessions DROP COLUMN turned_at;
		 ALTER TABLE agents DROP COLUMN left_since;
		 ALTER TABLE jobs DROP COLUMN watcher;
		 ALTER TABLE jobs DROP COLUMN said;
		 ALTER TABLE pieces DROP COLUMN cleaned_at;
		 ALTER TABLE waves DROP COLUMN cleaned_at;";
	let eleventh = "ALTER TABLE jobs DROP COLUMN session; DROP TABLE workers;
		 ALTER TABLE sessions DROP COLUMN name;";
	let tenth = "ALTER TABLE jobs DROP COLUMN session; DROP TABLE workers;
		 ALTER TABLE sessions DROP COLUMN name;
		 ALTER TABLE jobs DROP COLUMN token; DROP TABLE computers;
		 ALTER TABLE jobs DROP COLUMN bring;";
	let ninth = format!("{tenth}ALTER TABLE jobs DROP COLUMN busy;");
	let eighth = format!("{ninth}{eighth}");
	let seventh = format!("{eighth}{seventh}");
	// The tables of the plans came with the fifth, that of handing over with the
	// fourth.
	let hands = "ALTER TABLE handoffs DROP COLUMN agent;
		 ALTER TABLE handoffs DROP COLUMN name;";
	let rows = "ALTER TABLE plan_rows DROP COLUMN begun_at;
		 ALTER TABLE plan_rows DROP COLUMN built_at;";
	let ground = Ground::new();
	drop(ground.store());
	let new = made_of(&ground.record());
	for (version, without) in [
		(
			1,
			format!("{seventh}{sixth}{fifth}{fourth}{third}{second}{first}"),
		),
		(2, format!("{seventh}{sixth}{fifth}{fourth}{third}{second}")),
		(3, format!("{seventh}{sixth}{fifth}{fourth}{third}")),
		(4, format!("{seventh}{sixth}{fifth}{fourth}")),
		(5, format!("{seventh}{sixth}{fifth}{hands}")),
		(6, format!("{seventh}{sixth}{rows}{hands}")),
		(7, format!("{seventh}{rows}{hands}")),
		(8, format!("{eighth}{rows}{hands}")),
		(9, ninth),
		(10, tenth.to_owned()),
		(11, eleventh.to_owned()),
		(12, "ALTER TABLE jobs DROP COLUMN session;".to_owned()),
		(13, String::new()),
		(14, String::new()),
		(15, String::new()),
		(16, String::new()),
		(17, String::new()),
	] {
		let ground = Ground::new();
		drop(ground.store());
		let raw = Connection::open(ground.record()).expect("it opens");
		let fourteenth = if version < 14 {
			"ALTER TABLE agents DROP COLUMN kind;
			 ALTER TABLE cost_seen DROP COLUMN since;
			 ALTER TABLE agents DROP COLUMN parent;"
		} else {
			""
		};
		let own = ["job", "state", "needs", "to_say", "waits_told_at"]
			.into_iter()
			.chain(["is_there", "turn"])
			.map(|it| format!("ALTER TABLE workers DROP COLUMN {it};"))
			.collect::<String>();
		let fifteenth = if version < 15 {
			"DROP TABLE step_reports; DROP INDEX agents_on;
			 ALTER TABLE agents DROP COLUMN began_tree;"
		} else {
			""
		};
		let seventeenth = "ALTER TABLE flow_runs DROP COLUMN began_tree;";
		let eighteenth = "ALTER TABLE workers DROP COLUMN tasked_at;";
		let nineteenth = "ALTER TABLE flow_runs DROP COLUMN told_at;
			ALTER TABLE flow_runs DROP COLUMN findings;
			ALTER TABLE flow_runs DROP COLUMN concluded;
			ALTER TABLE flow_runs DROP COLUMN judged;
			ALTER TABLE flows DROP COLUMN begins;";
		let twentieth = "ALTER TABLE jobs DROP COLUMN stopped_by;";
		let last = "ALTER TABLE flows DROP COLUMN found_bytes;";
		let before = if version < 16 {
			format!(
				"{eighteenth} {twentieth}
				 ALTER TABLE sessions DROP COLUMN waits_since; {own}
				 DROP TABLE plan_releases; DROP TABLE plan_mended;
				 DROP TABLE flows; DROP TABLE flow_runs;
				 {fifteenth} {fourteenth} {without}"
			)
		} else if version < 17 {
			format!(
				"{seventeenth} {eighteenth} {nineteenth} {twentieth} {last}"
			)
		} else {
			format!("{eighteenth} {nineteenth} {twentieth} {last}")
		};
		raw.execute_batch(&format!(
			"{before}
			 INSERT INTO agents (id, project, session, title, task, began_at,
				seen_at) VALUES ('a', 'p', 's', 'Do it', 'It', 1, 1);
			 PRAGMA user_version = {version};"
		))
		.expect("it is as that version made it");
		drop(raw);
		let path = ground.record();
		thread::scope(|scope| {
			for _ in 0..8 {
				scope.spawn(|| {
					let store = Store::open(&path).expect("it opens");
					let found = foreman::agent::find(store.read(), "a");
					let agent = found.expect("it reads").expect("it is there");
					assert_eq!((&*agent.title, agent.context), ("Do it", None));
					assert_eq!((agent.compactions, agent.keep), (0, None));
				});
			}
		});
		assert_eq!(made_of(&path), new, "from version {version}");
	}
}

#[test]
fn a_record_of_a_newer_program_is_refused_and_left() {
	let ground = Ground::new();
	ground.is_newer(99);
	let refusal = Store::open(&ground.record()).expect_err("it is newer");
	assert!(matches!(refusal, Trouble::Newer(99)));
	let words = refusal.to_string();
	assert!(words.contains("/reload-plugins"), "{words}");
	// In a shell that is not the chat to type it in.
	assert!(words.contains("any open chat"), "{words}");
}

/// Asks the program what the plugin asks it, in a home folder, and gives its
/// exit code and what it said.
fn plugin(ground: &Ground, what: &str, given: &str) -> (Option<i32>, String) {
	let mut asked = Command::new(env!("CARGO_BIN_EXE_foreman"))
		.args(["plugin", what])
		.env("HOME", ground.folder.join("home"))
		.env("USERPROFILE", ground.folder.join("home"))
		.env_remove("FOREMAN_JOB")
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.expect("it starts");
	let mut input = asked.stdin.take().expect("it is open");
	input.write_all(given.as_bytes()).expect("it is written");
	drop(input);
	let said = asked.wait_with_output().expect("it ends");
	let words = [said.stdout, said.stderr].concat();
	(said.status.code(), String::from_utf8_lossy(&words).into())
}

/// The plugin tells this one refusal from all others by the exit code: a sign
/// that came with another failure would send the person to type something that
/// mends nothing.
#[test]
fn only_a_record_that_is_too_new_has_its_own_exit_code() {
	let ground = Ground::new();
	let given = serde_json::json!({"session": "one", "folder": ground.root,
		"tokens": 1000, "window": 1_000_000, "tool": "state", "input": {}})
	.to_string();
	let ask = |what: &str| plugin(&ground, what, &given);
	// One that it may use, though it is newer.
	ground.is_newer(5);
	for what in ["tick", "cost", "tool"] {
		let (code, words) = ask(what);
		assert_eq!(code, Some(0), "{what}: {words}");
	}
	assert_eq!(ask("no such thing").0, Some(1));
	assert_eq!(plugin(&ground, "tick", "no JSON").0, Some(1));
	ground.is_newer(99);
	for what in ["tick", "cost", "tool", "agents", "compacted"] {
		let (code, words) = ask(what);
		assert_eq!(code, Some(3), "{what}: {words}");
	}
	// What never opens the record goes on.
	assert_eq!(
		plugin(&ground, "install", r#"{"is_update": true}"#).0,
		Some(0)
	);
	// Broken, and no newer one.
	std::fs::write(ground.record(), "no record at all, but words".repeat(99))
		.expect("it is written");
	assert_eq!(ask("tick").0, Some(1));
}

/// In a shell the exit codes stay what they were, as scripts may go by them, and
/// the words say what the person can do from there.
#[test]
fn a_shell_is_told_what_renews_its_program() {
	let ground = Ground::new();
	ground.is_newer(99);
	for words in [["plan"].as_slice(), &["note", "x"], &["cost"]] {
		let said = Command::new(env!("CARGO_BIN_EXE_foreman"))
			.args(words)
			.current_dir(&ground.root)
			.env("HOME", ground.folder.join("home"))
			.env("USERPROFILE", ground.folder.join("home"))
			.env_remove("FOREMAN_JOB")
			.stdin(Stdio::null())
			.output()
			.expect("it runs");
		assert_eq!(said.status.code(), Some(1), "{words:?}");
		let text = String::from_utf8_lossy(&said.stderr);
		assert!(text.contains("any open chat"), "{words:?}: {text}");
	}
}

#[test]
fn a_file_with_other_tables_is_refused_and_left() {
	let ground = Ground::new();
	let path = ground.folder.join("other.db");
	let raw = Connection::open(&path).expect("it opens");
	raw.execute_batch("CREATE TABLE mine (a)")
		.expect("it is made");
	drop(raw);
	assert!(matches!(Store::open(&path), Err(Trouble::Foreign)));
	let raw = Connection::open(&path).expect("it opens");
	let tables: i64 = raw
		.query_row("SELECT COUNT(*) FROM sqlite_master", [], |row| row.get(0))
		.expect("it counts");
	assert_eq!(tables, 1);
}

#[test]
fn a_worktree_and_a_subfolder_are_of_the_main_checkouts_project() {
	let ground = Ground::new();
	let tree = ground.worktree("side");
	std::fs::create_dir(tree.join("deep")).expect("it is made");
	let expected = project::written(&ground.root);
	for folder in [&ground.root, &tree, &tree.join("deep")] {
		assert_eq!(project::of(folder).expect("it is known"), expected);
	}
	let outside = ground.folder.join("plain");
	std::fs::create_dir(&outside).expect("it is made");
	assert_eq!(
		project::of(&outside).expect("it is known"),
		project::written(&outside)
	);
}

#[test]
fn the_commit_that_brought_another_is_found() {
	let ground = Ground::new();
	let root = &ground.root;
	let tree = ground.worktree("side");
	commit(&tree, "a.txt", "a");
	let last = commit(&tree, "b.txt", "b");
	commit(root, "c.txt", "c");
	assert_eq!(asked::brought_by(root, &last, "main"), None);
	git(
		root,
		&["merge", "-q", "--no-ff", "-m", "bring side", "side"],
	);
	let merge = git(root, &["rev-parse", "HEAD"]);
	commit(root, "d.txt", "d");
	assert_eq!(asked::brought_by(root, &last, "main"), Some(merge));
	// A branch that main is simply moved on to brings itself.
	let ahead = ground.worktree("ahead");
	commit(&ahead, "e.txt", "e");
	let last = commit(&ahead, "f.txt", "f");
	git(root, &["merge", "-q", "--ff-only", "ahead"]);
	assert_eq!(asked::brought_by(root, &last, "main"), Some(last.clone()));
	commit(root, "g.txt", "g");
	assert_eq!(asked::brought_by(root, &last, "main"), Some(last));
}

#[test]
fn a_worktrees_changes_are_counted_with_new_and_renamed_files() {
	let ground = Ground::new();
	let root = &ground.root;
	commit(root, "old name.txt", "some words that stay the same\n");
	assert_eq!(asked::changes(root).expect("git looks").all(), 0);
	git(root, &["mv", "old name.txt", "new name.txt"]);
	std::fs::write(root.join("unknown.txt"), "x").expect("it is written");
	assert_eq!(asked::changes(root).expect("git looks").all(), 2);
	assert!(asked::changes(&ground.folder.join("gone")).is_err());
}

/// A chat that is not loaded again yet keeps its tools where a newer program
/// only added to the record, and said so.
#[test]
fn a_newer_record_is_used_where_it_allows_that() {
	let folder = tempfile::tempdir().expect("there is room");
	let path = folder.path().join("foreman.db");
	drop(Store::open(&path).expect("it is made"));
	let set = |script: &str| {
		let made = rusqlite::Connection::open(&path).expect("it opens");
		made.execute_batch(script).expect("it is set");
	};
	set("PRAGMA user_version = 99; PRAGMA application_id = 0");
	assert!(Store::open(&path).is_err());
	set("PRAGMA application_id = 98");
	assert!(Store::open(&path).is_err());
	set("PRAGMA application_id = 5");
	assert!(Store::open(&path).is_ok());
}

/// foreman 0.14.1 left it open whether the session had heard how the worker of a
/// step ended, since the step said so. The upgrade notes it, so that no old one
/// is told of; but not where nothing said it, or the steps still will.
#[test]
fn old_workers_of_steps_count_as_told() {
	let ground = Ground::new();
	drop(ground.store());
	let raw = Connection::open(ground.record()).expect("it opens");
	// Each piece has the worker of the same number, which ended at 10.
	let pieces = [
		// Landed, and its steps had come to their end.
		(1, Some(20), "done", Some(15), Some(10), 1),
		// The same, still to be merged.
		(2, None, "done", Some(15), Some(10), 1),
		// Landed while the step ran.
		(3, Some(5), "goes", None, None, 1),
		// Its steps go on, and have read this one.
		(4, None, "goes", None, Some(10), 1),
		// They stopped, and nobody was told yet.
		(5, None, "stopped", None, Some(12), 1),
		// They go on, and it is of a time before that.
		(6, None, "goes", None, Some(10), 0),
		// It was told more by hand after its step, and ended after that.
		(7, None, "done", Some(8), Some(7), 1),
	];
	let mut script = "ALTER TABLE workers DROP COLUMN tasked_at;
		ALTER TABLE flow_runs DROP COLUMN told_at;
		ALTER TABLE flow_runs DROP COLUMN findings;
		ALTER TABLE flow_runs DROP COLUMN concluded;
		ALTER TABLE flow_runs DROP COLUMN judged;
		ALTER TABLE flows DROP COLUMN begins;
		ALTER TABLE flows DROP COLUMN found_bytes;
		ALTER TABLE jobs DROP COLUMN stopped_by;"
		.to_owned();
	for (id, landed, state, told, ended, counts) in pieces {
		let sql = |it: Option<i32>| {
			it.map_or_else(|| "NULL".to_owned(), |it| it.to_string())
		};
		let (landed, told, ended) = (sql(landed), sql(told), sql(ended));
		script += &format!(
			"INSERT INTO pieces (project, number, session, name, branch, base,
				kind, rank, created_at, landed_at)
				VALUES ('p', {id}, 's', 'x', 'x', 'x', 'code', 1, 1,
					{landed});
			 INSERT INTO flows (project, piece, steps, task, prompt, state,
				began_at, told_at)
				VALUES ('p', {id}, 'build', 'x', '', '{state}', 1, {told});
			 INSERT INTO workers (id, project, session, piece, name, process,
				began_at, seen_at, ended_at, job, state)
				VALUES ({id}, 'p', 's', {id}, 'x', '', 1, 1, 10, 'j', 'done');
			 INSERT INTO flow_runs (project, piece, step, worker, began_at,
				ended_at, counts)
				VALUES ('p', {id}, 'build', {id}, 1, {ended}, {counts});"
		);
	}
	// One of no step that the session was not told of yet.
	script += "INSERT INTO workers (id, project, session, name, process,
			began_at, seen_at, ended_at, job, state)
			VALUES (8, 'p', 's', 'x', '', 1, 1, 10, 'j', 'done');
		PRAGMA user_version = 17;";
	raw.execute_batch(&script).expect("it is as 0.14.1 had it");
	drop(raw);
	let store = ground.store();
	let mut asked = store
		.read()
		.prepare("SELECT id FROM workers WHERE told_at IS NULL ORDER BY id")
		.expect("it is understood");
	let open = asked
		.query_map([], |row| row.get::<_, i64>(0))
		.expect("it is asked")
		.collect::<Result<Vec<_>, _>>()
		.expect("it reads");
	assert_eq!(open, [3, 4, 5, 7, 8]);
}

/// What a check of a step came to before the update is not told of after it. Two
/// stay open: one whose steps will still say it, and one that still runs on a
/// piece that landed.
#[test]
fn old_checks_of_steps_count_as_told() {
	let ground = Ground::new();
	drop(ground.store());
	let raw = Connection::open(ground.record()).expect("it opens");
	// Each piece has the run and the job of the same number.
	let runs = [
		// Landed, and the run was closed, or never was.
		(1, Some(20), "stopped", Some(20), Some(10), Some(10), 1),
		(2, Some(20), "goes", None, None, Some(10), 1),
		// The same, and it still runs.
		(3, Some(20), "goes", None, None, None, 1),
		// It is being mended.
		(4, None, "goes", None, Some(10), Some(10), 1),
		// The piece went on past it.
		(5, None, "goes", None, Some(10), Some(10), 0),
		// The session stopped the steps.
		(6, None, "stopped", Some(9), Some(10), Some(10), 1),
	];
	let sql = |it: Option<i32>| {
		it.map_or_else(|| "NULL".to_owned(), |it| it.to_string())
	};
	let mut script = String::new();
	for (id, landed, state, told, ended, over, counts) in runs {
		let (landed, told) = (sql(landed), sql(told));
		let (ended, over) = (sql(ended), sql(over));
		script += &format!(
			"INSERT INTO pieces (project, number, session, name, branch, base,
				kind, rank, created_at, landed_at)
				VALUES ('p', {id}, 's', 'x', 'x', 'x', 'code', 1, 1,
					{landed});
			 INSERT INTO flows (project, piece, steps, task, prompt, state,
				began_at, told_at)
				VALUES ('p', {id}, 'quick', 'x', '', '{state}', 1, {told});
			 INSERT INTO jobs (id, project, piece, kind, command, folder,
				expects, is_alone, most_seconds, asked_at, began_at, ended_at,
				exit)
				VALUES ({id}, 'p', {id}, 'quick', 'x', '/', 1, 0, 1, 1, 1,
					{over}, 1);
			 INSERT INTO flow_runs (project, piece, step, job, began_at,
				ended_at, result, counts)
				VALUES ('p', {id}, 'quick', {id}, 1, {ended},
					IIF({ended} IS NULL, NULL, 'failed'), {counts});"
		);
	}
	// It goes by itself, and the check passed after it was mended.
	// The next one went on past it: 0.14.1 had the session told before that,
	// and its run counts still.
	script += "INSERT INTO flow_runs (project, piece, step, job, began_at,
			ended_at, result)
			VALUES ('p', 7, 'quick', 1, 1, 10, 'failed'),
				('p', 7, 'quick', 2, 1, 11, 'passed'),
				('p', 8, 'quick', 1, 1, 10, 'failed'),
				('p', 8, 'quick', NULL, 11, 11, 'left out');
		INSERT INTO pieces (project, number, session, name, branch, base,
			kind, rank, created_at)
			VALUES ('p', 7, 's', 'x', 'x', 'x', 'code', 1, 1),
				('p', 8, 's', 'x', 'x', 'x', 'code', 1, 1);
		INSERT INTO flows (project, piece, steps, task, prompt, state,
			began_at) VALUES ('p', 7, 'quick', 'x', '', 'goes', 1),
				('p', 8, 'quick', 'x', '', 'done', 1);
		PRAGMA user_version = 21;";
	raw.execute_batch(&script).expect("it is as it was");
	drop(raw);
	let store = ground.store();
	let mut asked = store
		.read()
		.prepare(
			"SELECT piece FROM flow_runs WHERE told_at IS NULL
				AND job IS NOT NULL AND result IS NOT 'passed'
			 ORDER BY id",
		)
		.expect("it is understood");
	let open = asked
		.query_map([], |row| row.get::<_, i64>(0))
		.expect("it is asked")
		.collect::<Result<Vec<_>, _>>()
		.expect("it reads");
	assert_eq!(open, [3, 4]);
}
