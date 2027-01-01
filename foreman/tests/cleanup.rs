//! Deleting what finished work left behind: what goes, and above all what
//! stays; and a project in one file, there and back.

mod common;

use std::{
	collections::BTreeMap,
	fs,
	path::{Path, PathBuf},
};

use common::Ground;
use foreman::{
	ask,
	cleanup::{self, Age, Part},
	export::{self, Moved},
	store::Store,
	text::Moment,
};
use rusqlite::Connection;
use serde_json::json;

/// A day, in milliseconds.
const DAY: i64 = 24 * 60 * 60 * 1000;

/// A project whose pieces stand differently, each with everything that a piece
/// can have.
struct Yard {
	/// The project.
	ground: Ground,
	/// When it is looked at.
	now: Moment,
}

/// The pieces, by what keeps the details of all but the first two.
const PIECES: [&str; 9] = [
	"landed",
	"dropped",
	"open",
	"not acknowledged",
	"flagged",
	"something owed",
	"a job runs",
	"an agent is at work",
	"not judged",
];

impl Yard {
	/// One with those pieces, all finished ten days ago but the open one.
	fn new() -> Self {
		let ground = Ground::new();
		let now = Moment::now();
		let yard = Self { ground, now };
		let project = yard.ground.project();
		let (then, late) = (now.0 - 10 * DAY, now.0 - 1000);
		fs::create_dir_all(yard.logs()).expect("a folder");
		let mut sql = format!(
			"INSERT INTO sessions (id, project, began_at, seen_at, ended_at,
				is_on) VALUES ('s', '{project}', {then}, {then}, {then}, 1);"
		);
		for (at, what) in PIECES.iter().enumerate() {
			let (id, job) = (at + 1, 10 * (at + 1));
			let is = |one: &str| *what == one;
			let or_null = |is_it: bool, value: i64| {
				if is_it {
					value.to_string()
				} else {
					"NULL".into()
				}
			};
			let is_done = !is("open");
			let landed = or_null(is_done && !is("dropped"), then);
			let dropped = or_null(is("dropped"), then);
			let retired = or_null(is_done && !is("not acknowledged"), then + 1);
			let runs = or_null(!is("a job runs"), then);
			let agent = or_null(!is("an agent is at work"), then);
			let judged = if is("not judged") { "NULL" } else { "''" };
			let closed = or_null(!is("flagged"), then);
			let settled = or_null(!is("something owed"), then);
			sql += &format!(
				"INSERT INTO pieces (project, number, session, name, kind,
					branch, base, rank, created_at, landed_at, landed_commit,
					dropped_at, dropped_why, retired_at)
				 VALUES ('{project}', {id}, 's', '{what}', 'code', 'b{id}',
					'base', {id}, {then}, {landed}, 'abcdef0', {dropped},
					'why', {retired});
				 INSERT INTO piece_refs VALUES
					('{project}', {id}, 'ticket', 'T-{id}', NULL),
					('{project}', {id}, 'read', 'brief-{id}.md', NULL);
				 INSERT INTO jobs (id, project, piece, kind, command, folder,
					expects, is_alone, most_seconds, asked_at, began_at,
					ended_at, exit, ran_ms, peak, log)
				 VALUES ({job}, '{project}', {id}, 'quick', 'check', 'f', 1, 0,
					60, {then}, {then}, {then}, 1, 5000, 77, 'x'),
					({job} + 1, '{project}', {id}, 'quick', 'check', 'f', 1, 0,
					60, {then}, {then}, {runs}, 0, 6000, 78, 'x');
				 INSERT INTO agents (id, project, session, piece, title, task,
					began_at, seen_at, ended_at, cost)
				 VALUES ('a{id}', '{project}', 's', {id}, 'Build', 'task of
					{id}', {then}, {late}, {agent}, NULL),
					('c{id}', '{project}', 's', {id}, 'Review', 'task of
					{id}', {then}, {then}, {then}, 5);
				 INSERT INTO agent_notes (project, piece, kind, text, at)
					VALUES ('{project}', {id}, 'status', 'note of {id}',
					{then});
				 INSERT INTO handoffs (project, piece, job, notes, only_failed,
					code, created_at, told_at) VALUES ('{project}', {id},
					{job}, 'handover of {id}', 0, 'c', {then}, {then});
				 INSERT INTO landings (project, piece, at, lacks)
					VALUES ('{project}', {id}, {then}, {judged});
				 INSERT INTO flags (id, project, piece, opened_at, closed_at)
					VALUES ({id}, '{project}', {id}, {then}, {closed});
				 INSERT INTO flag_lines (flag, is_persons, text, at)
					VALUES ({id}, 1, 'flag of {id}', {then});
				 INSERT INTO follow_ups (project, session, piece, what, due,
					created_at, done_at) VALUES ('{project}', 's', {id},
					'do for {id}', 'now', {then}, {settled});
				 INSERT INTO happened (project, piece, at, what, detail)
					VALUES ('{project}', {id}, {then}, 'landed', 'of {id}');
				 INSERT INTO reviews_kept
					VALUES ('{project}', {id}, 'r{id}', '{{}}');
				 INSERT INTO holds VALUES
					('{project}', 'W-0{id}', 'quick', '', 't', 'w', {then});"
			);
			for id in [job, job + 1] {
				fs::write(yard.log(id), "printed").expect("a log");
			}
		}
		sql += &format!(
			"INSERT INTO plans (project, number, session, name, about,
				created_at, began, closed_at) VALUES
				('{project}', 1, 's', 'Old', 'about it', {then}, 0, {then}),
				('{project}', 2, 's', 'New', 'about it', {then}, 0, NULL);
			 INSERT INTO plan_rows (project, plan, number, title, rank,
				added_at) VALUES ('{project}', 1, 1, 'Row', 1, {then}),
				('{project}', 2, 1, 'Row', 1, {then});
			 INSERT INTO costs VALUES ('s', '{project}', '2026-12-01', 9, 0);"
		);
		yard.sql(&sql);
		yard
	}

	/// Changes the record past the program.
	fn sql(&self, script: &str) {
		let raw = Connection::open(self.ground.record());
		drop(self.ground.store());
		let done = raw.and_then(|raw| raw.execute_batch(script));
		done.expect("it is done");
	}

	/// The person's folder.
	fn home(&self) -> PathBuf {
		self.ground.folder.join("home")
	}

	/// Where the logs are.
	fn logs(&self) -> PathBuf {
		self.home().join(".claude/foreman/logs")
	}

	/// The log of a job.
	fn log(&self, id: usize) -> PathBuf {
		self.logs().join(format!("{id}.log"))
	}

	/// What there is to delete.
	fn look(&self, age: Age) -> cleanup::Look {
		let store = self.ground.store();
		let project = self.ground.project();
		cleanup::look(store.read(), &self.home(), &project, age, self.now)
			.expect("it is looked at")
	}

	/// Deletes.
	fn clean(&self, parts: &[Part], age: Age) -> Result<(), String> {
		let mut store = self.ground.store();
		let project = self.ground.project();
		let by = (parts, age);
		cleanup::clean(&mut store, &self.home(), &project, by, self.now)
			.map(|_| ())
			.map_err(|why| why.to_string())
	}

	/// Every row of the record as text, by its table.
	fn rows(&self) -> BTreeMap<String, Vec<String>> {
		all_rows(self.ground.store().read())
	}

	/// What Claude reads of the project.
	fn page(&self, input: &serde_json::Value) -> String {
		let given = json!({"session": "other", "folder": self.ground.root,
			"tool": "state", "input": input});
		let said = ask::answer(&self.home(), "tool", &given).expect("a page");
		said["text"].as_str().expect("it is text").to_owned()
	}
}

/// Every row of a record as text, by its table.
fn all_rows(read: &Connection) -> BTreeMap<String, Vec<String>> {
	let mut tables = read
		.prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
		.expect("it reads");
	let names: Vec<String> = tables
		.query_map([], |row| row.get(0))
		.and_then(Iterator::collect)
		.expect("they are read");
	let rows_of = |name: &String| {
		let mut asked = read
			.prepare(&format!("SELECT * FROM {name}"))
			.expect("it reads");
		let wide = asked.column_count();
		let rows = asked.query_map([], |row| {
			let cells = (0..wide).map(|at| {
				let cell: rusqlite::types::Value = row.get(at)?;
				Ok(format!("{cell:?}"))
			});
			Ok(cells.collect::<rusqlite::Result<Vec<_>>>()?.join(" "))
		});
		let mut rows: Vec<String> =
			rows.and_then(Iterator::collect).expect("they are read");
		rows.sort();
		(name.clone(), rows)
	};
	names.iter().map(rows_of).collect()
}

#[test]
fn only_details_of_what_is_finished_go() {
	let yard = Yard::new();
	let found = yard.look(Age::Week);
	assert_eq!(found.pieces, 2, "{found:?}");
	assert_eq!(found.of(Part::Output).count, 4);
	let open = yard.page(&json!({"piece": "W-03"}));
	// Looking judges what nobody had judged, and ends a job without a runner.
	yard.sql(
		"UPDATE landings SET lacks = NULL WHERE piece = 9;
		 UPDATE jobs SET ended_at = NULL, ended_by = NULL WHERE id = 71;",
	);
	let before = yard.rows();
	let parts = [Part::Output, Part::Notes, Part::Results, Part::Plans];
	yard.clean(&parts, Age::Week).expect("it is done");
	// There is nothing more to delete.
	let left = yard.look(Age::Week);
	assert_eq!(left.sum(&parts).count, 0, "{left:?}");
	let after = yard.rows();
	let of =
		|rows: &BTreeMap<String, Vec<String>>, table: &str| rows[table].len();
	for table in [
		"agent_notes",
		"handoffs",
		"reviews_kept",
		"holds",
		"flags",
		"flag_lines",
		"follow_ups",
		"agents",
	] {
		assert_eq!(of(&after, table), of(&before, table) - 2, "{table}");
	}
	for table in ["pieces", "waves", "landings", "costs", "sessions", "plans"] {
		assert_eq!(of(&after, table), of(&before, table), "{table}");
	}
	// Of the closed plan its name stays, and of the open one everything.
	assert_eq!(after["plan_rows"].len(), 1);
	for (at, _) in PIECES.iter().enumerate() {
		let is_there = yard.log(10 * (at + 1)).exists();
		assert_eq!(is_there, at > 1, "{}", PIECES[at]);
	}
	// What is open reads as before.
	assert_eq!(yard.page(&json!({"piece": "W-03"})), open);
	// A piece that was cleaned says so, and not that it had no review.
	let page = yard.page(&json!({"piece": "W-01"}));
	assert!(
		page.contains("had its results, reviews and events"),
		"{page}"
	);
	assert!(page.contains("T-1") && page.contains("b1"), "{page}");
	assert!(!page.contains("no review"), "{page}");
}

/// Each row that goes is of a finished piece, in every table.
#[test]
fn what_goes_names_no_other_piece() {
	let yard = Yard::new();
	let before = yard.rows();
	let parts = [Part::Output, Part::Notes, Part::Results];
	yard.clean(&parts, Age::Any).expect("it is done");
	let after = yard.rows();
	let project = yard.ground.project();
	for (table, rows) in &before {
		for row in rows.iter().filter(|row| !after[table].contains(row)) {
			// What follows the project's name is the piece, where a table has
			// it so; and the texts name theirs.
			let texts = ["of 1", "of 2", "Text(\"W-01\")", "Text(\"W-02\")"];
			let own = [1, 2].map(|id| format!("Integer({id})"));
			let is_own = own.iter().any(|it| row.contains(it))
				|| texts.iter().any(|it| row.contains(it));
			assert!(is_own, "{table} of {project}: {row}");
		}
	}
}

#[test]
fn how_long_ago_it_was_finished_counts() {
	let yard = Yard::new();
	assert_eq!(yard.look(Age::Month).pieces, 0);
	assert_eq!(yard.look(Age::Any).pieces, 2);
	let before = yard.rows();
	yard.clean(&Part::ALL[..4], Age::Month).expect("it is done");
	let mut after = yard.rows();
	// Only that it was asked for.
	assert!(after.get_mut("happened").and_then(Vec::pop).is_some());
	for (table, rows) in &before {
		if table != "happened" {
			assert_eq!(&after[table], rows, "{table}");
		}
	}
}

/// A new job is judged by how long the last one took that passed, and with how
/// much memory; and no number is given a second time.
#[test]
fn what_foreman_learned_from_jobs_stays() {
	let yard = Yard::new();
	let project = yard.ground.project();
	let usual = || {
		let store = yard.ground.store();
		foreman::line::usual(store.read(), &project, "check", "")
			.expect("it reads")
			.map(|it| (it.seconds, it.peak))
	};
	// Only finished work is left, so that the last job is of it.
	yard.sql(
		"DELETE FROM pieces WHERE number > 2;
		 DELETE FROM jobs WHERE piece > 2;
		 DELETE FROM agent_notes WHERE piece > 2;",
	);
	let before = usual();
	assert_eq!(before, Some((6, 78)));
	yard.clean(&[Part::Notes, Part::Results], Age::Any)
		.expect("it is done");
	assert_eq!(usual(), before);
	let next = |table: &str| -> i64 {
		let store = yard.ground.store();
		let script = format!("SELECT MAX(id) FROM {table}");
		let last = store.read().query_row(&script, [], |row| row.get(0));
		last.expect("there is one")
	};
	assert_eq!((next("jobs"), next("agent_notes")), (21, 2));
}

#[test]
fn a_whole_project_goes_only_where_nothing_is_open() {
	let yard = Yard::new();
	let refused = |why: &str| {
		let look = yard.look(Age::Any);
		assert_eq!(look.why_not_whole.as_deref(), Some(why));
		let before = yard.rows();
		let said = yard.clean(&[Part::Whole], Age::Any);
		assert!(said.is_err_and(|it| it.contains(why)), "{why}");
		assert_eq!(yard.rows(), before);
	};
	yard.sql(&format!(
		"UPDATE sessions SET ended_at = NULL, seen_at = {}",
		yard.now.0
	));
	refused("a chat is open in it");
	yard.sql("UPDATE sessions SET ended_at = 1");
	refused("a piece is open");
	yard.sql("UPDATE pieces SET dropped_at = 1 WHERE landed_at IS NULL");
	refused("a plan is not closed");
	yard.sql("UPDATE plans SET closed_at = 1");
	refused("a job runs or waits");
	yard.sql("UPDATE jobs SET ended_at = 1");
	// That of another project is no part of it.
	yard.sql(
		"INSERT INTO sessions (id, project, began_at, seen_at)
			VALUES ('t', '/other', 1, 1);
		 INSERT INTO told VALUES ('t', 'x'), ('s', 'x');
		 INSERT INTO jobs (id, project, kind, command, folder, expects,
			is_alone, most_seconds, asked_at, ended_at, log)
			VALUES (900, '/other', 'quick', 'c', 'f', 1, 0, 1, 1, 1, 'x');",
	);
	fs::write(yard.log(900), "of another").expect("a log");
	yard.clean(&[Part::Whole], Age::Any).expect("it is done");
	let left: BTreeMap<String, usize> = yard
		.rows()
		.into_iter()
		.map(|(table, rows)| (table, rows.len()))
		.filter(|(_, count)| *count > 0)
		.collect();
	let only = [("jobs", 1), ("sessions", 1), ("told", 1)];
	let only = only.map(|(table, count)| (table.to_owned(), count));
	assert_eq!(left, BTreeMap::from(only));
	let logs = fs::read_dir(yard.logs()).expect("a folder").count();
	assert_eq!(logs, 1);
}

/// Somebody may delete because of what is in it.
#[test]
fn what_was_deleted_is_not_left_in_the_file() {
	let yard = Yard::new();
	let has = |words: &str| {
		let files = ["", "-wal"].map(|end| {
			let name = format!("{}{end}", yard.ground.record().display());
			fs::read(Path::new(&name)).unwrap_or_default()
		});
		files
			.concat()
			.windows(words.len())
			.any(|it| it == words.as_bytes())
	};
	assert!(has("note of 1"));
	yard.clean(&[Part::Notes], Age::Any).expect("it is done");
	assert!(!has("note of 1") && !has("handover of 1"));
	assert!(has("note of 3"));
	drop(Store::open(&yard.ground.record()).expect("it is whole"));
}

/// What a session was not told yet stands nowhere else. And should a job of such
/// a message be gone, the session gets all else that is new.
#[test]
fn a_result_that_the_session_was_not_told_stays() {
	let yard = Yard::new();
	let has = |id: i64| {
		let store = yard.ground.store();
		foreman::job::find(store.read(), id).is_ok()
	};
	yard.sql("UPDATE handoffs SET told_at = NULL WHERE piece = 1");
	let all = [Part::Output, Part::Notes, Part::Results];
	yard.clean(&all, Age::Any).expect("it is done");
	assert!(has(10) && yard.log(10).exists());
	let tick = || {
		let given = serde_json::json!({"session": "s",
			"folder": yard.ground.root});
		foreman::ask::answer(&yard.home(), "tick", &given)
	};
	yard.sql("DELETE FROM jobs WHERE id = 10");
	let news = tick().expect("it is told what is new");
	assert_eq!(news["over"].as_array().map(Vec::len), Some(0), "{news}");
	yard.clean(&all, Age::Any).expect("it is done");
	assert!(!has(11), "nothing holds it any more");
	let store = yard.ground.store();
	let said: String = store
		.read()
		.query_row(
			"SELECT detail FROM happened WHERE what = 'cleaned'
			 ORDER BY id DESC LIMIT 1",
			[],
			|row| row.get(0),
		)
		.expect("it is kept");
	assert!(said.contains(" items"), "{said}");
}

/// The person may have turned foreman on in a chat before they take the project
/// in.
#[test]
fn a_chat_that_coordinates_goes_on_after_an_import() {
	let (here, there) = (Yard::new(), Yard::new());
	let file = here.ground.folder.join("copy.zip");
	export(&here, &file, false).expect("it is written");
	there.sql(
		"UPDATE agents SET id = 'there-' || id, session = 't';
		 UPDATE sessions SET id = 't'; UPDATE costs SET session = 't';
		 INSERT INTO sessions (id, project, began_at, seen_at, is_on) VALUES
			('mine', '/new/place', 1, 1, 1), ('gone', '/new/place', 1, 1, 0);",
	);
	import(&there, "/new/place", &file).expect("it comes");
	let store = there.ground.store();
	let has = |id: &str| -> bool {
		let asked = "SELECT EXISTS (SELECT 1 FROM sessions WHERE id = ?1)";
		let read = store.read();
		read.query_row(asked, [id], |row| row.get(0)).expect("so")
	};
	assert!(has("mine") && has("s") && !has("gone"));
}

/// As of workers and of what was handed over, nobody is told here of a check that
/// failed on the other computer. A file of an older foreman does not say whether
/// somebody was.
#[test]
fn a_check_that_failed_elsewhere_counts_as_told() {
	let (here, there) = (Yard::new(), Yard::new());
	here.sql(
		"INSERT INTO flow_runs (project, piece, step, job, began_at, ended_at,
			result) SELECT project, 1, 'quick', 10, 1, 2, 'failed'
			FROM pieces WHERE number = 1",
	);
	let file = here.ground.folder.join("copy.zip");
	export(&here, &file, false).expect("it is written");
	there.sql(
		"UPDATE agents SET id = 'there-' || id, session = 't';
		 UPDATE sessions SET id = 't'; UPDATE costs SET session = 't';",
	);
	import(&there, "/new/place", &file).expect("it comes");
	let (all, told): (i64, i64) = there
		.ground
		.store()
		.read()
		.query_row(
			"SELECT COUNT(*), COUNT(told_at) FROM flow_runs
			 WHERE project = '/new/place' AND step = 'quick'",
			[],
			|row| Ok((row.get(0)?, row.get(1)?)),
		)
		.expect("it counts");
	assert_eq!((all, told), (1, 1));
}

/// Writes a project into a file.
fn export(yard: &Yard, file: &Path, has_logs: bool) -> Result<Moved, String> {
	let mut store = yard.ground.store();
	let project = yard.ground.project();
	let to = (file, has_logs);
	export::export(&mut store, &yard.home(), &project, to, yard.now)
		.map_err(|why| why.to_string())
}

/// Takes a project in from a file.
fn import(yard: &Yard, project: &str, file: &Path) -> Result<Moved, String> {
	let mut store = yard.ground.store();
	export::import(&mut store, &yard.home(), project, file)
		.map_err(|why| why.to_string())
}

/// Ends all that is open, so that the project can go whole.
fn end_all(yard: &Yard) {
	yard.sql(
		"UPDATE pieces SET dropped_at = 1 WHERE landed_at IS NULL;
		 UPDATE plans SET closed_at = 1; UPDATE jobs SET ended_at = 1
			WHERE ended_at IS NULL; UPDATE agents SET ended_at = 1
			WHERE ended_at IS NULL; UPDATE sessions SET is_working = 0;",
	);
}

#[test]
fn a_project_comes_back_as_it_was() {
	let yard = Yard::new();
	end_all(&yard);
	let before = yard.rows();
	let file = yard.ground.folder.join("copy.zip");
	let done = export(&yard, &file, true).expect("it is written");
	assert_eq!((done.pieces, done.logs), (9, 18));
	#[cfg(unix)]
	{
		use std::os::unix::fs::PermissionsExt;
		let mode = fs::metadata(&file).expect("it is there").permissions();
		assert_eq!(mode.mode() & 0o777, 0o600);
	}
	// It is not written over, and not taken in beside what is there.
	assert!(export(&yard, &file, false).is_err());
	let project = yard.ground.project();
	let said = import(&yard, &project, &file).expect_err("it is there");
	assert!(said.contains("has work of this project already"), "{said}");
	assert_eq!(yard.rows(), before);
	yard.clean(&[Part::Whole], Age::Any).expect("it goes");
	assert!(!yard.log(10).exists());
	let done = import(&yard, &project, &file).expect("it comes");
	assert_eq!((done.pieces, done.logs), (9, 18));
	let after = yard.rows();
	for (table, rows) in &before {
		if table != "jobs" {
			assert_eq!(&after[table], rows, "{table}");
		}
	}
	// Each log is found where it is now.
	let store = yard.ground.store();
	let job = foreman::job::find(store.read(), 10).expect("a job");
	let log = job.log.expect("its log");
	assert_eq!(fs::read_to_string(log).expect("it is there"), "printed");
}

/// Another computer has another folder for it, and other work with numbers of
/// its own.
#[test]
fn a_project_goes_to_another_computer() {
	let (here, there) = (Yard::new(), Yard::new());
	let (old, theirs) = (here.ground.project(), there.ground.project());
	here.sql(&format!(
		"UPDATE pieces SET worktree = '{old}/trees/one' WHERE number = 1;
		 UPDATE pieces SET worktree = '{old}-other' WHERE number = 2;
		 INSERT INTO follow_ups (id, project, session, what, due, created_at,
			corrects) VALUES (50, '{old}', 's', 'again', 'now', 1, 3);"
	));
	// Its chat and its agents are other ones than those here.
	there.sql(
		"UPDATE agents SET id = 'there-' || id, session = 't';
		 UPDATE sessions SET id = 't'; UPDATE costs SET session = 't';",
	);
	let before = there.rows();
	let file = here.ground.folder.join("copy.zip");
	export(&here, &file, false).expect("it is written");
	let new = "/new/place";
	let done = import(&there, new, &file).expect("it comes");
	assert_eq!((done.pieces, done.logs), (9, 0));
	let after = there.rows();
	// What was there is as it was.
	for (table, rows) in &before {
		for row in rows {
			assert!(after[table].contains(row), "{table}: {row}");
		}
	}
	let store = there.ground.store();
	let ask = |script: &str| -> String {
		let script = script.replace("NEW", &format!("project = '{new}'"));
		let cell = store.read().query_row(&script, [], |row| {
			row.get::<_, rusqlite::types::Value>(0)
		});
		format!("{:?}", cell.expect("it is there"))
	};
	let text = |it: &str| format!("Text({it:?})");
	let tree = "SELECT worktree FROM pieces WHERE NEW AND number = ";
	assert_eq!(ask(&format!("{tree}1")), text("/new/place/trees/one"));
	assert_eq!(ask(&format!("{tree}2")), text(&format!("{old}-other")));
	// Numbers that were taken are others now, and what names them follows.
	let line = "SELECT l.text FROM flags AS f JOIN flag_lines AS l
		ON l.flag = f.id WHERE f.NEW AND f.piece = 5";
	assert_eq!(ask(line), text("flag of 5"));
	let job = "SELECT j.piece FROM handoffs AS h JOIN jobs AS j ON j.id = h.job
		WHERE h.NEW AND h.piece = 4";
	assert_eq!(ask(&job.replace("h.NEW", "j.NEW")), "Integer(4)");
	let what = "SELECT b.what FROM follow_ups AS a JOIN follow_ups AS b
		ON b.id = a.corrects WHERE a.what = 'again'";
	assert_eq!(ask(what), text("do for 3"));
	// Nothing is at work there that was here.
	for table in ["sessions", "agents", "jobs"] {
		let open = format!(
			"SELECT COUNT(*) FROM {table} WHERE NEW AND ended_at IS NULL"
		);
		assert_eq!(ask(&open), "Integer(0)", "{table}");
	}
	assert_eq!(ask("SELECT COUNT(log) FROM jobs WHERE NEW"), "Integer(0)");
	assert!(theirs != new);
}

/// What was at work there is over here, and the file says why where somebody
/// had it stopped.
#[test]
fn an_open_job_that_is_imported_keeps_why_it_was_stopped() {
	let (here, there) = (Yard::new(), Yard::new());
	there.sql(
		"UPDATE agents SET id = 'there-' || id, session = 't';
		 UPDATE sessions SET id = 't'; UPDATE costs SET session = 't';",
	);
	let cases = [
		("NULL", "NULL", "cut off"),
		("7", "'session'", "session"),
		("7", "'low'", "low"),
		("7", "NULL", "person"),
	];
	for (at, (asked, by, _)) in cases.iter().enumerate() {
		let id = 10 * (at + 1);
		here.sql(&format!(
			"UPDATE jobs SET ended_at = NULL, exit = NULL, why = 'case {at}',
				stop_asked_at = {asked}, ended_by = {by} WHERE id = {id}"
		));
	}
	let file = here.ground.folder.join("copy.zip");
	export(&here, &file, false).expect("it is written");
	import(&there, "/new/place", &file).expect("it comes");
	let store = there.ground.store();
	for (at, (.., kept)) in cases.iter().enumerate() {
		let asked = "SELECT ended_by, ended_at IS NOT NULL FROM jobs
			WHERE project = '/new/place' AND why = ?1";
		let is: (String, bool) = store
			.read()
			.query_row(asked, [format!("case {at}")], |row| {
				Ok((row.get(0)?, row.get(1)?))
			})
			.expect("it is there");
		assert_eq!(is, ((*kept).to_owned(), true));
	}
}

/// Writes a zip with these files.
fn zip_of(file: &Path, all: &[(&str, &str)]) {
	use std::io::Write;
	let made = fs::File::create(file).expect("a file");
	let mut zip = zip::ZipWriter::new(made);
	for (name, text) in all {
		let options = zip::write::SimpleFileOptions::default();
		zip.start_file(*name, options).expect("it begins");
		zip.write_all(text.as_bytes()).expect("it is written");
	}
	zip.finish().expect("it ends");
}

/// A file may come from anybody.
#[test]
fn a_file_that_is_none_of_foremans_changes_nothing() {
	let yard = Yard::new();
	let before = yard.rows();
	let file = yard.ground.folder.join("bad.zip");
	let rows = |table: &str, columns: &str, row: &str, schema: i64| {
		format!(
			r#"{{"foreman": "9", "schema": {schema}, "project": "/a",
			"made_at": 1, "tables": {{"{table}": {{"columns": [{columns}],
			"rows": [[{row}]]}}}}}}"#
		)
	};
	let of = r#""project", "decision", "session", "question", "answer",
		"given_at", "marked_at""#;
	let row = r#""/a", "D-1", "s", "q", "a", 1, 1"#;
	let bad = [
		("not json".to_owned(), "no file that foreman export"),
		(rows("approvals", of, row, 99), "of a newer foreman"),
		// Names that would become a command.
		(
			rows("approvals", r#""project) SELECT 1; --""#, r#""/a""#, 9),
			"no file that foreman export",
		),
		// Fewer than there are columns.
		(
			rows("approvals", of, r#""/a""#, 9),
			"no file that foreman export",
		),
		// What claims to be of another project than the file is.
		(
			rows("approvals", of, &row.replace("/a", "/b"), 9),
			"no file that foreman export",
		),
		(
			rows("jobs", r#""id""#, "-5", 9),
			"no file that foreman export",
		),
	];
	for (text, why) in &bad {
		zip_of(&file, &[("foreman.json", text)]);
		let said = import(&yard, "/new", &file).expect_err(why);
		assert!(said.contains(why), "{said}: {text}");
		assert_eq!(yard.rows(), before, "{text}");
	}
	fs::write(&file, "no zip").expect("a file");
	assert!(import(&yard, "/new", &file).is_err());
	// A table that is not known is passed over, and a log's name is no path.
	let evil = "logs/../../../evil.log";
	let text = rows("approvals", of, row, 9);
	zip_of(
		&file,
		&[("foreman.json", &text), (evil, "x"), ("logs/77.log", "x")],
	);
	import(&yard, "/new", &file).expect("it comes");
	assert_eq!(yard.rows()["approvals"].len(), 1);
	assert!(!yard.log(77).exists());
	assert!(!yard.home().join("evil.log").exists());
	assert!(!yard.logs().join("../../../evil.log").exists());
}

/// Every table that a later version adds has to be thought of here too.
#[test]
fn no_table_of_the_record_is_forgotten() {
	let yard = Yard::new();
	let file = yard.ground.folder.join("copy.zip");
	export(&yard, &file, false).expect("it is written");
	let mut zip = zip::ZipArchive::new(fs::File::open(&file).expect("a file"))
		.expect("a zip");
	let held = zip.by_name("foreman.json").expect("its rows");
	let held: serde_json::Value =
		serde_json::from_reader(held).expect("it is JSON");
	let tables = held["tables"].as_object().expect("tables");
	for table in yard.rows().keys() {
		// The last is of no project.
		let left_out = ["told", "session_runs", "computers"];
		let is_left_out = left_out.contains(&&**table);
		assert_eq!(tables.contains_key(table), !is_left_out, "{table}");
	}
}
