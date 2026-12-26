//! The code a finding is about, as the file is now.

use std::{
	fs::{self, File},
	io::Read,
	path::Path,
	time::SystemTime,
};

use crate::{editor, text::plain};

/// The largest file that is shown. One of this size is no longer looked at
/// line by line, and it is read again whenever it changes.
const MOST: u64 = 8 * 1024 * 1024;

/// The longest line that is kept. No screen is as wide.
const WIDEST: usize = 1000;

/// A file that a finding names, or why it is not shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Code {
	/// The file, as the finding has it.
	pub(crate) file: String,
	/// The line the finding is about, from 1; 0 for none.
	pub(crate) line: usize,
	/// Its lines, or why there are none.
	pub(crate) lines: Result<Vec<String>, String>,
	/// What the person has to know of where it is from; mostly nothing.
	pub(crate) note: &'static str,
	/// What the file was like just before it was read.
	stamp: Option<(u64, Option<SystemTime>)>,
}

/// What a file of the project's is like now.
fn stamp(root: &Path, file: &str) -> Option<(u64, Option<SystemTime>)> {
	let found = fs::metadata(editor::inside_stored(root, file).ok()?).ok()?;
	Some((found.len(), found.modified().ok()))
}

/// A line as it is shown: a terminal draws no tab.
fn shown(line: &str) -> String {
	let mut line = plain(line).replace('\t', "    ").replace('\n', " ");
	if let Some((at, _)) = line.char_indices().nth(WIDEST) {
		line.truncate(at);
	}
	line
}

/// Reads the lines of a file of the project's.
fn lines(root: &Path, file: &str) -> Result<Vec<String>, String> {
	let path = editor::inside_stored(root, file)?;
	let failed = |error| format!("{file} cannot be read: {error}");
	let mut bytes = Vec::new();
	File::open(path)
		.and_then(|file| file.take(MOST + 1).read_to_end(&mut bytes))
		.map_err(failed)?;
	if bytes.len() as u64 > MOST {
		return Err(format!("{file} is too large to be shown here"));
	}
	if bytes.contains(&0) {
		return Err(format!("{file} is no text"));
	}
	let text = String::from_utf8_lossy(&bytes);
	Ok(text.lines().map(shown).collect())
}

impl Code {
	/// Reads the file a finding is about, of the project whose folder is `root`
	/// as the disk has it.
	pub(crate) fn read(root: &Path, file: &str, line: i64) -> Self {
		Self {
			// Before reading, so that a write meanwhile is seen as a change.
			stamp: stamp(root, file),
			lines: lines(root, file),
			file: file.to_owned(),
			line: usize::try_from(line).unwrap_or(0),
			note: "",
		}
	}

	/// Whether it still shows this place as it is.
	pub(crate) fn is_of(&self, root: &Path, file: &str, line: i64) -> bool {
		self.file == file
			&& usize::try_from(line).unwrap_or(0) == self.line
			&& self.stamp == stamp(root, file)
	}

	/// What is wrong, if the finding's line is past the file's end.
	pub(crate) fn is_short(&self) -> bool {
		self.lines.as_ref().is_ok_and(|all| all.len() < self.line)
	}

	/// The first line to show, counted from 0, of as many as `room`: with the
	/// finding's in the middle, where the person did not scroll. Then the last
	/// that can be the first.
	pub(crate) fn from(
		&self,
		room: usize,
		scrolled: Option<usize>,
	) -> (usize, usize) {
		let count = self.lines.as_ref().map_or(0, Vec::len);
		let last = count.saturating_sub(room);
		let middle = self.line.saturating_sub(1 + room / 2);
		(scrolled.unwrap_or(middle).min(last), last)
	}

	/// Code of a file that is not there.
	#[cfg(test)]
	pub(crate) fn none(file: &str, line: usize) -> Self {
		Self {
			file: file.to_owned(),
			line,
			lines: Err(format!("{file} is not there")),
			note: "",
			stamp: None,
		}
	}

	/// Code with these lines, made without a file.
	#[cfg(test)]
	pub(crate) fn made(file: &str, line: usize, text: &str) -> Self {
		Self {
			lines: Ok(text.lines().map(shown).collect()),
			..Self::none(file, line)
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The finding's line stands in the middle, but at the ends of the file.
	#[test]
	fn the_line_is_in_the_middle_where_it_can_be() {
		let text = "x\n".repeat(100);
		let from =
			|line, scrolled| Code::made("a", line, &text).from(9, scrolled).0;
		assert_eq!([from(50, None), from(1, None)], [45, 0]);
		assert_eq!([from(100, None), from(500, None)], [91, 91]);
		assert_eq!([from(50, Some(3)), from(50, Some(400))], [3, 91]);
		assert_eq!(Code::made("a", 2, "x").from(9, None), (0, 0));
	}

	/// A finding is a model's word on where to look, and what is there may be
	/// anything.
	#[test]
	fn only_text_inside_the_project_is_shown() {
		let folder = tempfile::tempdir().expect("a folder can be made");
		let root = crate::path::real(folder.path()).join("app");
		fs::create_dir(&root).expect("a folder can be made");
		fs::write(folder.path().join("secret"), "x").expect("it is written");
		fs::write(root.join("a.rs"), "one\r\n\tt\x1b[31mwo\r\nthree")
			.expect("it is written");
		fs::write(root.join("b.png"), b"\x89PNG\0").expect("it is written");
		fs::create_dir(root.join("src")).expect("a folder can be made");
		let large = File::create(root.join("large")).expect("it is made");
		large.set_len(MOST + 1).expect("it can be long");

		let code = Code::read(&root, "a.rs", 2);
		let lines = ["one", "    two", "three"].map(str::to_owned);
		assert_eq!(code.lines.as_deref(), Ok(&lines[..]));
		assert!(!code.is_short());
		assert!(Code::read(&root, "a.rs", 4).is_short());
		assert_eq!(Code::read(&root, "a.rs", -4).line, 0);
		for file in ["../secret", "b.png", "src", "large", "gone", ""] {
			let code = Code::read(&root, file, 1);
			assert!(code.lines.is_err(), "{file}");
		}
	}

	/// The person fixes it with the view open.
	#[test]
	fn a_file_that_changed_is_read_again() {
		let folder = tempfile::tempdir().expect("a folder can be made");
		let root = &crate::path::real(folder.path());
		let code = Code::read(root, "a.rs", 1);
		assert!(code.is_of(root, "a.rs", 1));
		assert!(!code.is_of(root, "a.rs", 2) && !code.is_of(root, "b", 1));
		fs::write(root.join("a.rs"), "one").expect("it is written");
		assert!(!code.is_of(root, "a.rs", 1));
		let code = Code::read(root, "a.rs", 1);
		assert!(code.is_of(root, "a.rs", 1));
	}
}
