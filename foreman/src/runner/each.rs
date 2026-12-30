//! The commands of a job as text: those of a file, one on each line, and how
//! one is written.

use std::{
	fs::{self, File},
	io::{BufRead, BufReader, Read},
	path::Path,
	process::Command,
};

use crate::{
	settings::GB,
	trouble::{Result, Trouble, refused},
};

/// The commands in a file: every line but empty ones and those that begin with
/// `#`.
pub(super) fn read(file: &Path) -> Result<Vec<String>> {
	let text = fs::read_to_string(file).map_err(|error| {
		Trouble::File(format!("{} cannot be read", file.display()), error)
	})?;
	let lines: Vec<String> = text
		.lines()
		.map(str::trim)
		.filter(|line| !line.is_empty() && !line.starts_with('#'))
		.map(str::to_owned)
		.collect();
	if lines.is_empty() {
		return refused(format!("{} has no command in it", file.display()));
	}
	Ok(lines)
}

/// The command that has the system's shell run a line.
#[cfg(unix)]
pub(super) fn shell(line: &str) -> Command {
	let mut command = Command::new("sh");
	command.args(["-c", line]);
	command
}

/// The command that has the system's shell run a line.
#[cfg(windows)]
pub(super) fn shell(line: &str) -> Command {
	use std::os::windows::process::CommandExt;
	let mut command = Command::new("cmd");
	// It reads what follows as it is, and not as other programs do.
	command.raw_arg(format!("/D /S /C \"{line}\""));
	command
}

/// A word as a shell would take it for one.
pub(super) fn quoted(word: &str) -> String {
	let is_plain = !word.is_empty()
		&& word
			.chars()
			.all(|c| c.is_alphanumeric() || "-_./:=@%+,".contains(c));
	if is_plain {
		word.to_owned()
	} else {
		format!("'{}'", word.replace('\'', r"'\''"))
	}
}

/// The commit or tree that a command on another computer said it ran on, in a
/// line `foreman-code: <id>`.
pub(super) fn code_named(log: &Path) -> Option<String> {
	last_said(log, "foreman-code:", |id| {
		let is_id = (40..=64).contains(&id.len())
			&& id.bytes().all(|byte| byte.is_ascii_hexdigit());
		is_id.then(|| id.to_owned())
	})
}

/// Whether what a command broke was noticed, as it said in a line
/// `foreman-break: caught` or `foreman-break: missed`. Of several faults one
/// that was missed counts.
pub(super) fn caught(log: &Path) -> Option<bool> {
	let mut has_missed = false;
	let last = last_said(log, "foreman-break:", |word| match word {
		"caught" => Some(true),
		"missed" => {
			has_missed = true;
			Some(false)
		}
		_ => None,
	});
	last.map(|_| !has_missed)
}

/// What a command said last in a line of its own that begins with `key`, of
/// what `read_it` takes for it.
fn last_said<T>(
	log: &Path,
	key: &str,
	mut read_it: impl FnMut(&str) -> Option<T>,
) -> Option<T> {
	/// The most that is read of a line. One that says it is shorter.
	const MOST: u64 = 256;
	let mut log = BufReader::new(File::open(log).ok()?);
	let mut is_begun = false;
	let lines = std::iter::from_fn(move || {
		loop {
			let mut line = Vec::new();
			let read = log.by_ref().take(MOST).read_until(b'\n', &mut line);
			if read.ok()? == 0 {
				return None;
			}
			// What follows on a long line is no line of its own.
			let is_whole = !is_begun;
			is_begun = line.last() != Some(&b'\n');
			if is_whole {
				return Some(line);
			}
		}
	});
	let all = lines.filter_map(|line| {
		let line = String::from_utf8_lossy(&line).into_owned();
		read_it(line.trim().strip_prefix(key)?.trim())
	});
	all.last()
}

/// How much memory, for a person: `5.4 GB` or `120 MB`.
pub(super) fn size(bytes: u64) -> String {
	if bytes >= GB {
		let tenths = bytes / (GB / 10);
		format!("{}.{} GB", tenths / 10, tenths % 10)
	} else {
		format!("{} MB", bytes / (GB / 1024))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_code_is_read_from_a_line_of_its_own() {
		let folder = tempfile::tempdir().expect("a folder is made");
		let log = folder.path().join("log");
		let id = "a".repeat(40);
		let long = "x".repeat(255);
		for (text, found) in [
			(format!("one\nforeman-code: {id}\r\ntwo\n"), true),
			(format!("{long}xforeman-code: {id}\n"), false),
			(format!("foreman-code: {}\n", "z".repeat(40)), false),
		] {
			fs::write(&log, text).expect("it is written");
			assert_eq!(code_named(&log), found.then(|| id.clone()));
		}
	}

	#[test]
	fn whether_a_fault_was_caught_is_read_likewise() {
		let folder = tempfile::tempdir().expect("a folder is made");
		let log = folder.path().join("log");
		for (text, says) in [
			("one\n", None),
			("foreman-break: perhaps\n", None),
			("one\nforeman-break: caught\r\ntwo\n", Some(true)),
			(
				"foreman-break: missed\nforeman-break: caught\n",
				Some(false),
			),
		] {
			fs::write(&log, text).expect("it is written");
			assert_eq!(caught(&log), says, "{text}");
		}
	}

	#[test]
	fn a_word_is_written_so_that_a_shell_takes_it_for_one() {
		for (word, written) in [
			("cargo", "cargo"),
			("--exact=a/b.rs", "--exact=a/b.rs"),
			("two words", "'two words'"),
			("it's", r"'it'\''s'"),
			("", "''"),
			("$HOME", "'$HOME'"),
		] {
			assert_eq!(quoted(word), written);
		}
	}

	#[test]
	fn a_size_is_short() {
		assert_eq!(size(5 * GB + GB / 2), "5.5 GB");
		assert_eq!(size(120 * (GB / 1024)), "120 MB");
	}
}
