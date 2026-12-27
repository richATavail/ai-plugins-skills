//! The commands of a job as text: those of a file, one on each line, and how
//! one is written.

use std::{
	fs::{self, File},
	io::{BufRead, BufReader},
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
	let lines = BufReader::new(File::open(log).ok()?).split(b'\n');
	let ids = lines.map_while(std::io::Result::ok).filter_map(|line| {
		let line = String::from_utf8_lossy(&line).into_owned();
		let id = line.trim().strip_prefix("foreman-code:")?.trim().to_owned();
		let is_id = (40..=64).contains(&id.len())
			&& id.bytes().all(|byte| byte.is_ascii_hexdigit());
		is_id.then_some(id)
	});
	ids.last()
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
