//! Opening the ledger: made where there is none, and left alone where this
//! program cannot use it.

mod common;

use std::{collections::BTreeMap, fs, path::PathBuf, thread};

use common::Held;
use ledger_pane::store::{Ledger, LedgerError};

/// Sets the schema version a ledger says it has, and the oldest it says may
/// use it.
fn pretend(held: &Held, version: i64, oldest_reader: i64) {
	drop(held.ledger());
	held.raw()
		.execute_batch(&format!(
			"PRAGMA user_version = {version};
			 UPDATE compatibility SET oldest_reader = {oldest_reader};"
		))
		.expect("the version can be set");
}

/// A person without the plugin has no ledger until an agent records to one,
/// and the plugin must be able to use it afterward.
#[test]
fn a_ledger_is_made_where_there_is_none() {
	let held = Held::new();
	drop(held.ledger());
	let raw = held.raw();
	let one = |sql: &str| -> String {
		raw.query_row(sql, [], |row| {
			row.get_ref(0).map(|value| match value {
				rusqlite::types::ValueRef::Integer(n) => n.to_string(),
				other => other.as_str().unwrap_or_default().to_owned(),
			})
		})
		.expect("the ledger answers")
	};
	assert_eq!(one("PRAGMA journal_mode"), "wal");
	assert_eq!(one("PRAGMA user_version"), "6");
	assert_eq!(one("SELECT oldest_reader FROM compatibility"), "4");
}

/// Only the plugin upgrades one older than the fourth, having copied it
/// first, so nothing of such a one may change here.
#[test]
fn an_older_ledger_is_refused_and_untouched() {
	let held = Held::new();
	pretend(&held, 3, 3);
	let before = fs::read(&held.path).expect("the file reads");
	assert!(matches!(
		Ledger::open(&held.path),
		Err(LedgerError::Older(3))
	));
	assert_eq!(fs::read(&held.path).expect("the file reads"), before);
}

/// A newer ledger says itself whether this program may use it; one that does
/// not say may not be guessed at.
#[test]
fn a_newer_ledger_is_used_only_when_it_allows() {
	let held = Held::new();
	pretend(&held, 7, 4);
	assert!(Ledger::open(&held.path).is_ok());
	pretend_newer_only(&held);
	assert!(matches!(
		Ledger::open(&held.path),
		Err(LedgerError::Newer(7))
	));
	held.raw()
		.execute_batch("DROP TABLE compatibility")
		.expect("the table can go");
	assert!(matches!(
		Ledger::open(&held.path),
		Err(LedgerError::Newer(7))
	));
}

/// Raises the oldest version that may use a ledger already at the seventh.
fn pretend_newer_only(held: &Held) {
	held.raw()
		.execute_batch("UPDATE compatibility SET oldest_reader = 7")
		.expect("the version can be set");
}

/// Makes a ledger as the fourth schema had it, with a decision in it.
fn fourth(held: &Held) {
	let mut ledger = held.ledger();
	ledger
		.open_decision(&common::project(), None, "Which?", &[])
		.expect("it is written");
	drop(ledger);
	held.raw()
		.execute_batch(
			"DROP TABLE question_words; DROP TABLE questions;
			 DROP TABLE held_answers; DROP TABLE batch;
			 DROP INDEX events_of;
			 ALTER TABLE events DROP COLUMN is_from_pane;
			 PRAGMA user_version = 4;",
		)
		.expect("the step can be undone");
}

/// The copies beside a ledger, and one's schema and number of items.
fn copies(held: &Held) -> Vec<(i64, i64)> {
	let folder = held.path.parent().expect("it is in a folder");
	let found = fs::read_dir(folder).expect("the folder lists");
	found
		.map(|entry| entry.expect("the folder lists"))
		.filter(|entry| {
			entry
				.file_name()
				.to_string_lossy()
				.starts_with("ledger-v4-")
		})
		.map(|entry| {
			rusqlite::Connection::open(entry.path())
				.and_then(|copy| {
					copy.query_row(
						"SELECT user_version, (SELECT count(*) FROM items)
						 FROM pragma_user_version",
						[],
						|row| Ok((row.get(0)?, row.get(1)?)),
					)
				})
				.expect("the copy reads")
		})
		.collect()
}

/// Someone may use this program with no Claude Code, and nothing else would
/// take their ledger on. Every way of opening it does so, after a copy, and
/// what was there stays; version 4 may go on using it.
#[test]
fn a_ledger_of_the_fourth_schema_is_taken_on_after_a_copy() {
	for is_shown_only in [false, true] {
		let held = Held::new();
		fourth(&held);
		let mut ledger = if is_shown_only {
			let found = Ledger::open_existing(&held.path).expect("it opens");
			found.expect("it is there")
		} else {
			held.ledger()
		};
		let contents = ledger.contents(common::ROOT).expect("it reads");
		assert_eq!(contents.items.len(), 1);
		assert!(!contents.batch.is_on);
		assert_eq!(copies(&held), [(4, 1)]);
		let kept: (i64, i64) = held
			.raw()
			.query_row(
				"SELECT user_version, (SELECT oldest_reader FROM compatibility)
				 FROM pragma_user_version",
				[],
				|row| Ok((row.get(0)?, row.get(1)?)),
			)
			.expect("the ledger answers");
		assert_eq!(kept, (6, 4));
	}
}

/// The view, an agent's server and the plugin may all start on it together.
#[test]
fn many_taking_one_on_at_once_do_it_once() {
	let held = Held::new();
	fourth(&held);
	thread::scope(|scope| {
		for _ in 0..12 {
			scope.spawn(|| held.ledger());
		}
	});
	let switches: i64 = held
		.raw()
		.query_row("SELECT count(*) FROM batch", [], |row| row.get(0))
		.expect("the ledger answers");
	assert_eq!(switches, 1);
	assert!(!copies(&held).is_empty());
}

/// Without a copy there is no way back, so nothing may change.
#[cfg(unix)]
#[test]
fn a_ledger_that_cannot_be_copied_is_not_taken_on() {
	use std::os::unix::fs::PermissionsExt;

	let held = Held::new();
	fourth(&held);
	// Kept open, so that the files beside the ledger are there already.
	let open = held.raw();
	open.execute_batch("SELECT count(*) FROM items; BEGIN; COMMIT;")
		.expect("the ledger answers");
	let folder = held.path.parent().expect("it is in a folder");
	let allow = |mode| {
		fs::set_permissions(folder, fs::Permissions::from_mode(mode))
			.expect("they can be set");
	};
	allow(0o500);
	let refused = Ledger::open(&held.path);
	allow(0o700);
	assert!(matches!(refused, Err(LedgerError::Uncopied(_))));
	let version: i64 = open
		.query_row("PRAGMA user_version", [], |row| row.get(0))
		.expect("the ledger answers");
	assert_eq!(version, 4);
}

/// Some other file in the ledger's place must not be written over.
#[test]
fn a_file_that_is_no_ledger_is_refused_and_untouched() {
	let held = Held::new();
	fs::create_dir_all(held.path.parent().expect("it is in a folder"))
		.expect("a folder can be made");
	let text = "Not a database, but long enough to be looked at.".repeat(40);
	fs::write(&held.path, &text).expect("a file can be written");
	assert!(matches!(
		Ledger::open(&held.path),
		Err(LedgerError::Unusable(_))
	));
	assert_eq!(fs::read_to_string(&held.path).expect("it reads"), text);
}

/// Two agents may be the first to record at the same moment. Connections of
/// one process wait on each other as those of two do.
#[test]
fn many_opening_none_at_once_make_one() {
	for _ in 0..8 {
		let held = Held::new();
		thread::scope(|scope| {
			for _ in 0..8 {
				scope.spawn(|| held.ledger());
			}
		});
		let tables: i64 = held
			.raw()
			.query_row(
				"SELECT count(*) FROM sqlite_master WHERE name = 'items'",
				[],
				|row| row.get(0),
			)
			.expect("the ledger answers");
		assert_eq!(tables, 1);
	}
}

/// A path given by mistake may lead to another program's database, which must
/// not gain the ledger's tables.
#[test]
fn another_programs_database_is_refused_and_untouched() {
	let held = Held::new();
	fs::create_dir_all(held.path.parent().expect("it is in a folder"))
		.expect("a folder can be made");
	held.raw()
		.execute_batch("CREATE TABLE theirs (x)")
		.expect("a table can be made");
	let before = fs::read(&held.path).expect("the file reads");
	assert!(matches!(
		Ledger::open(&held.path),
		Err(LedgerError::Foreign)
	));
	assert_eq!(fs::read(&held.path).expect("the file reads"), before);
}

/// A copy put back in the ledger's place is not in write-ahead mode, without
/// which reading waits for every writer.
#[test]
fn a_restored_copy_is_put_in_write_ahead_mode() {
	let held = Held::new();
	drop(held.ledger());
	let mode = |sql: &str| -> String {
		held.raw()
			.query_row(sql, [], |row| row.get(0))
			.expect("the ledger answers")
	};
	assert_eq!(mode("PRAGMA journal_mode = DELETE"), "delete");
	drop(held.ledger());
	assert_eq!(mode("PRAGMA journal_mode"), "wal");
}

/// A program that only shows the ledger must not be what makes it: the person
/// would be shown an empty one for a mistyped path.
#[test]
fn opening_one_that_is_there_makes_none() {
	let held = Held::new();
	let found = Ledger::open_existing(&held.path).expect("it can look");
	assert!(found.is_none());
	assert!(!held.path.parent().expect("it has a folder").exists());
	drop(held.ledger());
	let found = Ledger::open_existing(&held.path).expect("it opens");
	assert!(found.is_some_and(|ledger| ledger.projects().is_ok()));
	held.raw()
		.execute_batch("PRAGMA user_version = 3")
		.expect("it can be set");
	let refused = Ledger::open_existing(&held.path);
	assert!(matches!(refused, Err(LedgerError::Older(3))));
}

/// Something else's file, and one another program has only begun to make.
#[test]
fn opening_what_is_no_ledger_changes_nothing() {
	let held = Held::new();
	let folder = held.path.parent().expect("it has a folder");
	std::fs::create_dir_all(folder).expect("a folder can be made");
	std::fs::write(&held.path, "").expect("a file can be written");
	assert!(Ledger::open_existing(&held.path).is_ok_and(|one| one.is_none()));
	held.raw()
		.execute_batch("CREATE TABLE notes (text)")
		.expect("a table can be made");
	let refused = Ledger::open_existing(&held.path);
	assert!(matches!(refused, Err(LedgerError::Foreign)));
}

/// One that may not be looked at is not one that is missing.
#[cfg(unix)]
#[test]
fn a_ledger_that_cannot_be_looked_at_is_not_taken_for_none() {
	use std::os::unix::fs::PermissionsExt;

	let held = Held::new();
	drop(held.ledger());
	let folder = held.path.parent().expect("it has a folder");
	let allow = |mode| {
		fs::set_permissions(folder, fs::Permissions::from_mode(mode))
			.expect("they can be set");
	};
	allow(0o000);
	let found = Ledger::open_existing(&held.path);
	allow(0o700);
	assert!(matches!(found, Err(LedgerError::Unreachable(_))));
}

/// What lies in a ledger's folder, each file with its bytes.
fn whole_folder(held: &Held) -> BTreeMap<PathBuf, Vec<u8>> {
	let folder = held.path.parent().expect("it is in a folder");
	let found = fs::read_dir(folder).expect("the folder lists");
	found
		.map(|entry| entry.expect("the folder lists").path())
		.filter(|path| path.is_file())
		.map(|path| (path.clone(), fs::read(path).expect("it reads")))
		.collect()
}

/// A program that contains this one may be ahead of the plugin that the person
/// has, which would be left behind by a ledger that was taken on.
#[test]
fn a_ledger_of_another_form_can_be_left_as_it_is() {
	let older = Held::new();
	fourth(&older);
	let newer = Held::new();
	pretend(&newer, 7, 7);
	for (held, version) in [(older, 4), (newer, 7)] {
		let before = whole_folder(&held);
		let opened = Ledger::open_as_it_is(&held.path);
		let error = opened.expect_err("it is refused");
		assert!(error.is_of_other_form(), "{error}");
		assert!(error.to_string().contains(&version.to_string()), "{error}");
		assert_eq!(whole_folder(&held), before);
	}
	// One of this form can be written to as well, and none is made.
	let held = Held::new();
	assert!(
		Ledger::open_as_it_is(&held.path)
			.expect("none is no error")
			.is_none()
	);
	assert!(!held.path.exists());
	drop(held.ledger());
	let ledger = Ledger::open_as_it_is(&held.path).expect("it opens");
	let mut ledger = ledger.expect("it is there");
	ledger
		.open_decision(&common::project(), None, "Which?", &[])
		.expect("it is written");
}
