//! The copy of the ledger kept from before an upgrade: the one way back to
//! an older plugin, which cannot read what a newer one wrote.
//!
//! A copy's name says all that is known of it, the schema it holds and the
//! day it was made: `ledger-v3-2026-12-21.db`, then `-2` and so on for others
//! that day. The plugin finds and deletes copies by these names, so what is
//! made here is named in no other way.

use std::{
	fs::{self, File, OpenOptions},
	io::{self, BufReader, Read},
	path::{Path, PathBuf},
	time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use rusqlite::{Connection, OpenFlags};

use super::{PATIENCE, reason};

/// How many copies a day may leave. Past it something is wrong, and more
/// would only fill the disk.
const MOST_A_DAY: u32 = 20;

/// How long a name claimed by an empty file is given to get its copy.
const CLAIMED: Duration = Duration::from_secs(1);

/// A copy still being made, under a name of its own. It goes when this does,
/// whether or not it was given its lasting name.
struct Part(PathBuf);

impl Part {
	/// Makes the file, empty and the person's alone to read from the start:
	/// it will hold what the ledger does, which may be closed to others.
	fn new(folder: &Path, stem: &str) -> io::Result<Self> {
		let since = SystemTime::now()
			.duration_since(UNIX_EPOCH)
			.unwrap_or_default();
		// Letters and digits alone, as the plugin knows such a name by.
		let token = format!("{:x}{:x}", since.as_micros(), fastrand::u32(..));
		let path = folder.join(format!("{stem}.db.{token}.part"));
		let mut options = OpenOptions::new();
		options.write(true).create_new(true);
		#[cfg(unix)]
		std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
		options.open(&path)?;
		Ok(Self(path))
	}
}

impl Drop for Part {
	fn drop(&mut self) {
		// The plugin deletes one that is left, as it does old copies.
		let _ = fs::remove_file(&self.0);
	}
}

/// Copies a ledger that is about to be upgraded from schema `version`, beside
/// itself, and gives the copy's name. A copy already there is not replaced;
/// one that is the same to the byte, as when sessions start together, is
/// taken for this one.
pub(super) fn keep(
	database: &Path,
	version: i64,
	day: &str,
) -> Result<String, String> {
	if !is_day(day) {
		return Err(format!("{day:?} is no day"));
	}
	let stem = format!("ledger-v{version}-{day}");
	let folder = database.parent().unwrap_or(Path::new(""));
	let ledger = Connection::open_with_flags(
		database,
		OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
	)
	.and_then(|ledger| ledger.busy_timeout(PATIENCE).map(|()| ledger))
	.map_err(|error| reason(&error))?;
	let part = Part::new(folder, &stem)
		.map_err(|error| format!("a copy could not be begun: {error}"))?;
	let path = part.0.to_str().ok_or("the ledger's folder is not text")?;
	// Unlike a file copied from under a running session, this one is whole,
	// and it is one file, since it is not in WAL mode.
	ledger
		.execute("VACUUM INTO ?1", [path])
		.map_err(|error| reason(&error))?;
	assert_good(&part.0, version)?;
	for nth in 1..=MOST_A_DAY {
		let name = match nth {
			1 => format!("{stem}.db"),
			_ => format!("{stem}-{nth}.db"),
		};
		let place = folder.join(&name);
		let is_kept =
			settle(&part.0, &place, |from, to| fs::hard_link(from, to))
				.map_err(|error| {
					format!("the copy could not be named: {error}")
				})?;
		if is_kept || is_same(&part.0, &place) {
			return Ok(name);
		}
	}
	Err(format!("there are {MOST_A_DAY} copies from today already"))
}

/// Whether a text is a day as a copy's name has it.
fn is_day(text: &str) -> bool {
	text.len() == 10
		&& text.bytes().enumerate().all(|(at, byte)| match at {
			4 | 7 => byte == b'-',
			_ => byte.is_ascii_digit(),
		})
}

/// Refuses a copy that is damaged, or no longer of the schema asked for,
/// since another session may have upgraded the ledger first.
fn assert_good(copy: &Path, version: i64) -> Result<(), String> {
	let (soundness, found): (String, i64) =
		Connection::open_with_flags(copy, OpenFlags::SQLITE_OPEN_READ_ONLY)
			.and_then(|copy| {
				let one = "PRAGMA integrity_check(1)";
				Ok((
					copy.query_row(one, [], |row| row.get(0))?,
					copy.query_row("PRAGMA user_version", [], |row| {
						row.get(0)
					})?,
				))
			})
			.map_err(|error| reason(&error))?;
	if soundness != "ok" {
		return Err("the copy is not sound".to_owned());
	}
	if found != version {
		return Err(format!("the copy has schema {found}, not {version}"));
	}
	Ok(())
}

/// Gives a finished copy a lasting name, unless something has that name.
///
/// `link` gives a file a second name, and fails where the name is taken, so
/// that of two sessions only one gets it and what stands there is always
/// whole. Some disks have no such links. There the name is first claimed by
/// an empty file, which [`is_same`] waits for. A session stopped just then
/// leaves it, and the next keeps its copy under the next name.
fn settle(
	part: &Path,
	place: &Path,
	link: impl Fn(&Path, &Path) -> io::Result<()>,
) -> io::Result<bool> {
	let is_taken = || fs::symlink_metadata(place).is_ok();
	if is_taken() {
		return Ok(false);
	}
	if link(part, place).is_ok() {
		return Ok(true);
	}
	match File::create_new(place) {
		// An empty file left there would pass for a copy.
		Ok(_) => fs::rename(part, place)
			.map(|()| true)
			.inspect_err(|_| drop(fs::remove_file(place))),
		Err(_) if is_taken() => Ok(false),
		Err(error) => Err(error),
	}
}

/// Whether a copy and what has its name are the same to the byte, once that
/// is more than the empty file which claims a name for a moment. Where that cannot be told they
/// are kept as two.
fn is_same(one: &Path, other: &Path) -> bool {
	let until = Instant::now() + CLAIMED;
	while fs::metadata(other).is_ok_and(|it| it.is_file() && it.len() == 0)
		&& Instant::now() < until
	{
		std::thread::sleep(Duration::from_millis(20));
	}
	let compared = || -> io::Result<bool> {
		let (one, other) = (File::open(one)?, File::open(other)?);
		if one.metadata()?.len() != other.metadata()?.len() {
			return Ok(false);
		}
		let mut others = BufReader::new(other).bytes();
		for byte in BufReader::new(one).bytes() {
			if others.next().transpose()? != Some(byte?) {
				return Ok(false);
			}
		}
		Ok(true)
	};
	compared().unwrap_or(false)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A folder with a finished copy in it, and the name it is to get.
	fn finished() -> (tempfile::TempDir, PathBuf, PathBuf) {
		let folder = tempfile::tempdir().expect("a folder can be made");
		let (part, place) = (folder.path().join("a"), folder.path().join("b"));
		fs::write(&part, "whole").expect("it is written");
		(folder, part, place)
	}

	/// Memory cards and some shared folders have no links.
	fn no_link(_: &Path, _: &Path) -> io::Result<()> {
		Err(io::ErrorKind::Unsupported.into())
	}

	/// Going without a ledger would be worse than going without links.
	#[test]
	fn a_disk_without_links_keeps_a_copy_too() {
		let (_held, part, place) = finished();
		assert!(settle(&part, &place, no_link).expect("it is named"));
		assert_eq!(fs::read(&place).expect("it reads"), b"whole");
		assert!(!part.exists());
	}

	/// Another session may take the name after this one saw it free.
	#[test]
	fn a_name_taken_at_the_last_moment_is_not_replaced() {
		let (_held, part, place) = finished();
		let is_kept = settle(&part, &place, |_, to| {
			fs::write(to, "theirs")?;
			Err(io::ErrorKind::AlreadyExists.into())
		});
		assert!(!is_kept.expect("it can be told"));
		assert_eq!(fs::read(&place).expect("it reads"), b"theirs");
		assert!(part.exists());
	}

	/// A folder that cannot be written is no name that is taken.
	#[test]
	fn a_copy_that_cannot_be_named_is_a_failure() {
		let (_held, part, _) = finished();
		let nowhere = part.with_file_name("no/such/folder");
		assert!(settle(&part, &nowhere, no_link).is_err());
	}

	/// `SQLite` finds some damage only when it is asked to look, and a copy
	/// with any is no way back.
	#[test]
	fn a_copy_that_is_not_sound_is_refused() {
		let folder = tempfile::tempdir().expect("a folder can be made");
		let path = folder.path().join("copy.db");
		let copy = Connection::open(&path).expect("it opens");
		// An index that lacks a row its table has.
		copy.execute_batch(
			"CREATE TABLE t (x); CREATE INDEX i ON t (x);
			 PRAGMA writable_schema = ON;
			 UPDATE sqlite_schema SET sql = 'CREATE INDEX i ON t (x) WHERE x = 1'
				WHERE name = 'i';
			 PRAGMA writable_schema = RESET;
			 INSERT INTO t VALUES (2);
			 PRAGMA writable_schema = ON;
			 UPDATE sqlite_schema SET sql = 'CREATE INDEX i ON t (x)'
				WHERE name = 'i';",
		)
		.expect("it is spoiled");
		drop(copy);
		assert_eq!(
			assert_good(&path, 0),
			Err("the copy is not sound".to_owned())
		);
	}

	/// Where there are no links, another session's copy is an empty file for
	/// a moment, and must not be taken for a different one.
	#[test]
	fn a_name_just_claimed_is_waited_for() {
		let (_held, part, place) = finished();
		fs::write(&place, "").expect("it is claimed");
		std::thread::scope(|scope| {
			scope.spawn(|| {
				std::thread::sleep(Duration::from_millis(100));
				fs::write(&place, "whole").expect("it is written");
			});
			assert!(is_same(&part, &place));
		});
	}

	/// It is closed to others before anything is in it, and goes with what
	/// was making it.
	#[test]
	fn a_part_is_the_persons_alone_and_does_not_stay() {
		let folder = tempfile::tempdir().expect("a folder can be made");
		let part = Part::new(folder.path(), "ledger-v3-2026-12-21")
			.expect("it is made");
		let path = part.0.clone();
		#[cfg(unix)]
		{
			use std::os::unix::fs::PermissionsExt;
			let about = fs::metadata(&path).expect("it is there");
			assert_eq!(about.permissions().mode() & 0o777, 0o600);
		}
		assert!(path.exists());
		drop(part);
		assert!(!path.exists());
	}
}
