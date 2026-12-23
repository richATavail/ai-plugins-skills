//! Finding, in Claude Code's own records, what a chat was carried on from.
//!
//! Claude Code may go on with a conversation under a new ID and tell a plugin
//! nothing of the old one. What says so is a line in a transcript, a file of
//! one JSON object to a line named for its chat. This finds such lines. What
//! one means is for the plugin to judge, since the form is not documented
//! and may change.

use std::{
	collections::VecDeque,
	fs::{self, File},
	io::{self, BufRead, BufReader},
	path::{Path, PathBuf},
};

use serde_json::{Map, Value};

/// The lines of type `kind` in the transcripts of each of the chats, by the
/// chat's ID. The transcripts are those anywhere in `folder`, since which
/// project's holds one is not known, and more than one may. What cannot be
/// read has no lines. With `is_first_only`, a file is read no further than
/// the first.
pub(super) fn lines(
	folder: &Path,
	kind: &str,
	chats: &[String],
	is_first_only: bool,
) -> Map<String, Value> {
	let mark = format!("\"type\":\"{kind}\"").into_bytes();
	let most = if is_first_only { 1 } else { usize::MAX };
	let mut found: Vec<(String, Vec<Value>)> = chats
		.iter()
		.map(|chat| (format!("{chat}.jsonl"), Vec::new()))
		.collect();
	for (name, path) in files(folder) {
		for (_, lines) in found.iter_mut().filter(|(file, _)| *file == name) {
			// What was read before a failure still counts.
			let _ = read(&path, &mark, most, lines);
		}
	}
	chats
		.iter()
		.cloned()
		.zip(found.into_iter().map(|(_, lines)| lines.into()))
		.collect()
}

/// Every file in a folder and those within, with its name. A link to another
/// folder is not followed, since it may lead back, but for `folder` itself.
fn files(folder: &Path) -> Vec<(String, PathBuf)> {
	let mut folders = VecDeque::from([folder.to_owned()]);
	let mut files = Vec::new();
	while let Some(folder) = folders.pop_front() {
		// Another project's may be closed to this session.
		for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
			match entry.file_type() {
				Ok(kind) if kind.is_dir() => folders.push_back(entry.path()),
				Ok(kind) if kind.is_file() => {
					if let Ok(name) = entry.file_name().into_string() {
						files.push((name, entry.path()));
					}
				}
				_ => {}
			}
		}
	}
	files
}

/// Adds to `lines` those of a file that hold `mark`, `most` at the most.
fn read(
	path: &Path,
	mark: &[u8],
	most: usize,
	lines: &mut Vec<Value>,
) -> io::Result<()> {
	let mut file = BufReader::new(File::open(path)?);
	let (mut line, mut taken) = (Vec::new(), 0);
	while taken < most && file.read_until(b'\n', &mut line)? > 0 {
		if line.windows(mark.len()).any(|part| part == mark)
			&& let Ok(text) = str::from_utf8(&line)
		{
			lines.push(text.trim_end_matches(['\r', '\n']).into());
			taken += 1;
		}
		line.clear();
	}
	Ok(())
}
