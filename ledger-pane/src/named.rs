//! Finds the files that some text names.
//!
//! A word is a file only if it is there, in the project or a worktree of it:
//! of what only looks like a path nothing is made. The text may be anybody's,
//! so nothing outside of the project is found, and what would lead there is
//! told by its words alone, without asking the disk.

use std::{
	collections::HashSet,
	path::{Component, Path, PathBuf},
	process::{Command, Stdio},
};

/// What may stand around a name in a text.
const AROUND: &[char] = &[
	'(', ')', '[', ']', '{', '}', '<', '>', '"', '\'', '`', ',', ';', '|', '=',
	'*', '“', '”', '‘', '’', '«', '»', '…',
];

/// What may stand after one.
const AFTER: &[char] = &['.', ':', '!', '?'];

/// A path as the ledger writes it.
pub(crate) fn written(path: &Path) -> String {
	crate::project::written(&path.to_string_lossy())
}

/// What git prints for a folder; nothing where it does not do it.
fn git(folder: &Path, arguments: &[&str]) -> Vec<u8> {
	let ran = Command::new("git")
		.arg("-C")
		.arg(folder)
		.args(arguments)
		// Set around this program, these would name another repository.
		.env_remove("GIT_DIR")
		.env_remove("GIT_WORK_TREE")
		.env_remove("GIT_COMMON_DIR")
		.env_remove("GIT_INDEX_FILE")
		// Only to look is not to write.
		.env("GIT_OPTIONAL_LOCKS", "0")
		.env("GIT_LITERAL_PATHSPECS", "1")
		.stdin(Stdio::null())
		.output();
	ran.ok()
		.filter(|ran| ran.status.success())
		.map(|ran| ran.stdout)
		.unwrap_or_default()
}

/// Whether git knows a file as one of the repository it lies in, however its
/// name is written: a disk may take one letter case for the other. Links are
/// followed, as whoever reads the file does.
pub(crate) fn is_tracked(file: &Path) -> bool {
	let knows = |file: &Path| {
		let (Some(folder), Some(name)) = (file.parent(), file.file_name())
		else {
			return false;
		};
		let name = name.to_string_lossy().to_lowercase();
		// The names beside it, since a pattern would be read otherwise.
		let said = git(folder, &["ls-files", "-z"]);
		said.split(|&byte| byte == 0)
			.any(|one| String::from_utf8_lossy(one).to_lowercase() == name)
	};
	knows(file) || file.canonicalize().is_ok_and(|real| knows(&real))
}

/// The folders of a project's worktrees that are there.
pub(crate) fn worktrees(root: &Path) -> Vec<PathBuf> {
	let said = git(root, &["worktree", "list", "--porcelain"]);
	let said = String::from_utf8_lossy(&said).into_owned();
	said.lines()
		.filter_map(|line| line.strip_prefix("worktree "))
		.filter_map(|folder| Path::new(folder).canonicalize().ok())
		.map(|folder| PathBuf::from(written(&folder)))
		.collect()
}

/// The most files that a short name is looked up in. Fewer have a digit to be
/// chosen by, but that there are more is said.
const MOST: usize = 99;

/// The longest name with a space that is looked for.
const LONGEST: usize = 400;

/// The most words that are looked at.
const WORDS: usize = 20_000;

/// A place in a file that a text names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
	/// The project's folder, or the worktree of it, that has the file.
	pub folder: PathBuf,
	/// The file's whole path.
	pub file: PathBuf,
	/// The line that was named; 0 for none.
	pub line: u64,
}

impl Place {
	/// The file's path from its folder on, and its line.
	#[must_use]
	pub fn shown(&self) -> String {
		let path = self.file.strip_prefix(&self.folder);
		let path = written(path.unwrap_or(&self.file));
		match self.line {
			0 => path,
			line => format!("{path}:{line}"),
		}
	}
}

/// Where files are looked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Folders {
	/// Those that the text is about, if that is known, and then the project's own. Here a short name counts too.
	pub near: Vec<PathBuf>,
	/// The project's other worktrees.
	pub others: Vec<PathBuf>,
}

impl Folders {
	/// Those of a project, with the ones the text is about.
	#[must_use]
	pub fn of(root: &Path, about: &[PathBuf]) -> Self {
		let mut near: Vec<PathBuf> = Vec::new();
		for folder in about.iter().map(PathBuf::as_path).chain([root]) {
			// By its real path, as that of a file is compared with it.
			let Ok(folder) = folder.canonicalize() else {
				continue;
			};
			let folder = PathBuf::from(written(&folder));
			if !near.contains(&folder) {
				near.push(folder);
			}
		}
		let others = worktrees(root).into_iter();
		Self {
			others: others.filter(|it| !near.contains(it)).collect(),
			near,
		}
	}
}

/// A path without `.` and `..`, by its words alone.
fn normal(path: &Path) -> PathBuf {
	let mut normal = PathBuf::new();
	for part in path.components() {
		match part {
			Component::CurDir => {}
			Component::ParentDir => {
				normal.pop();
			}
			part => normal.push(part),
		}
	}
	normal
}

/// The file of a folder that a path names. It is there, and in the folder once
/// every link in it is followed.
fn inside(folder: &Path, path: &str) -> Option<PathBuf> {
	// By its words first: Windows would ask another computer for a name such
	// as `\\server\x`, and tell it who the person is.
	let path = normal(&folder.join(path));
	if !path.starts_with(folder) || path == folder || !path.is_file() {
		return None;
	}
	let real = PathBuf::from(written(&path.canonicalize().ok()?));
	real.starts_with(folder).then_some(real)
}

/// The number that a text begins with.
fn number(text: &str) -> Option<u64> {
	let end = text.find(|c: char| !c.is_ascii_digit());
	text[..end.unwrap_or(text.len())].parse().ok()
}

/// A word as a path and a line: `a.rs:12:5`, `a.rs:12-20` and `a.rs#L12` name
/// one, and what else follows a colon or `#` is no part of the path.
fn with_line(word: &str) -> (&str, u64) {
	if let Some((path, after)) = word.split_once('#') {
		let line = after.strip_prefix('L').and_then(number);
		return (path, line.unwrap_or(0));
	}
	// The colon of `C:/` is part of the path.
	let has_drive = word.get(1..2) == Some(":")
		&& word.starts_with(|c: char| c.is_ascii_alphabetic());
	let from = usize::from(has_drive) * 2;
	let colon = word[from.min(word.len())..].find(':').map(|at| at + from);
	colon.map_or((word, 0), |at| {
		(&word[..at], number(&word[at + 1..]).unwrap_or(0))
	})
}

/// Whether a word is written as a path or a file's name is: with a folder, or
/// an ending that is no number.
fn is_like_path(word: &str) -> bool {
	let has_letter = |text: &str| text.chars().any(char::is_alphabetic);
	if word.contains("://") {
		return false;
	}
	word.contains('/')
		|| word.rsplit_once('.').is_some_and(|(_, ending)| {
			has_letter(ending) && ending.chars().all(char::is_alphanumeric)
		})
}

/// A word without the marks that a sentence has around it.
pub(crate) fn bare(word: &str) -> &str {
	let word = word.trim_matches(AROUND).trim_end_matches(AFTER);
	word.trim_end_matches(AROUND)
}

/// Whether a word may name a file, by how it is written.
#[must_use]
pub fn may_be_one(word: &str) -> bool {
	word.split(AROUND)
		.any(|part| is_like_path(with_line(part.trim_end_matches(AFTER)).0))
}

/// Whether all of a name, maybe with a line, is written as a file's is.
pub(crate) fn is_one(name: &str) -> bool {
	is_like_path(with_line(name).0)
}

/// The files that git knows in a folder, and new ones that it does not pass
/// over.
fn files_of(folder: &Path) -> Vec<String> {
	let asked = [
		"ls-files",
		"-z",
		"--cached",
		"--others",
		"--exclude-standard",
	];
	let said = git(folder, &asked);
	said.split(|&byte| byte == 0)
		// A repository within this one is named as a folder.
		.filter(|name| !name.is_empty() && !name.ends_with(b"/"))
		.map(|name| String::from_utf8_lossy(name).into_owned())
		.collect()
}

/// Looking for files, with what is known of the folders by now.
struct Looking<'a> {
	/// Where.
	folders: &'a Folders,
	/// The files of the near folders, once they were asked for.
	files: Vec<Option<Vec<String>>>,
}

impl Looking<'_> {
	/// The files that a path names, each with its folder: of the first folder
	/// that has it, else all of the first that has some whose paths end so.
	fn at(&mut self, path: &str) -> Vec<(PathBuf, PathBuf)> {
		let path = path.strip_prefix("./").unwrap_or(path);
		if path.is_empty() || path.contains('\0') {
			return Vec::new();
		}
		let is_like_path = is_like_path(path);
		let others = self.folders.others.iter().filter(|_| is_like_path);
		let whole = self
			.folders
			.near
			.iter()
			.chain(others)
			.find_map(|it| Some((it.clone(), inside(it, path)?)));
		if let Some(found) = whole {
			return vec![found];
		}
		if !is_like_path || Path::new(path).is_absolute() {
			return Vec::new();
		}
		let end = format!("/{}", path.trim_start_matches('/'));
		for (at, folder) in self.folders.near.iter().enumerate() {
			let files = self.files[at].get_or_insert_with(|| files_of(folder));
			let found: Vec<_> = files
				.iter()
				.filter(|file| file.ends_with(&end))
				.filter_map(|it| Some((folder.clone(), inside(folder, it)?)))
				.take(MOST)
				.collect();
			if !found.is_empty() {
				return found;
			}
		}
		Vec::new()
	}

	/// The places that a name is of, taken as it is; `None` for none.
	fn whole(&mut self, name: &str) -> Option<Vec<Place>> {
		let (path, line) = with_line(name);
		let path = if cfg!(windows) {
			path.replace('\\', "/")
		} else {
			path.to_owned()
		};
		let found = self.at(&path).into_iter();
		let found: Vec<Place> = found
			.map(|(folder, file)| Place { folder, file, line })
			.collect();
		(!found.is_empty()).then_some(found)
	}

	/// The places that a word names, with what stands around it or without, or
	/// that its parts do.
	fn of(&mut self, word: &str) -> Vec<Place> {
		let trimmed = bare(word);
		if let Some(found) = self.whole(word).or_else(|| self.whole(trimmed)) {
			return found;
		}
		let parts = word.split(AROUND);
		let parts = parts.map(|part| part.trim_end_matches(AFTER));
		parts
			.filter(|part| *part != word && *part != trimmed)
			.filter_map(|part| self.whole(part))
			.flatten()
			.collect()
	}
}

/// The words that a line's end has cut in two: whoever wraps a text breaks a
/// long path after a hyphen or a slash.
fn mended(text: &str) -> Vec<String> {
	let lines: Vec<&str> = text.lines().collect();
	let halves = lines.windows(2).filter_map(|two| {
		let first = two[0].split_whitespace().last()?;
		let second = two[1].split_whitespace().next()?;
		(first.contains('/') && first.ends_with(['-', '/']))
			.then(|| format!("{first}{second}"))
	});
	halves.collect()
}

/// Whether a word is a half of a path that a line's end has cut, as [`mended`]
/// has them: the first, up to a hyphen or a slash, or the last.
fn is_half(word: &str, place: &Place) -> bool {
	let path = Place {
		line: 0,
		..place.clone()
	};
	let path = path.shown();
	word.contains('/')
		&& word.contains(char::is_alphanumeric)
		&& (path.ends_with(word)
			|| word.ends_with(['-', '/']) && path.contains(word))
}

/// The places that a word on the screen names. Of a path that was cut in two at
/// a line's end it may be a half: then it is the one that `texts` name whole.
#[must_use]
pub fn meant<T: AsRef<str>>(
	word: &str,
	texts: &[T],
	folders: &Folders,
) -> Vec<Place> {
	if !may_be_one(word) {
		return Vec::new();
	}
	let mut found = places(&[word], folders);
	if found.is_empty() {
		let half = with_line(word.trim_matches(AROUND)).0;
		let half = half.trim_end_matches(AFTER).trim_end_matches(AROUND);
		found = places(texts, folders);
		found.retain(|it| is_half(half, it));
	}
	found
}

/// The places that each of these names is of, taken as it is.
pub(crate) fn each(
	names: Vec<String>,
	folders: &Folders,
) -> Vec<(String, Vec<Place>)> {
	let mut looking = Looking {
		folders,
		files: vec![None; folders.near.len()],
	};
	let names = names.into_iter().take(WORDS);
	names
		.map(|name| {
			let places = looking.whole(&name).unwrap_or_default();
			(name, places)
		})
		.collect()
}

/// The places that some texts name, in their order, each once.
#[must_use]
pub fn places<T: AsRef<str>>(texts: &[T], folders: &Folders) -> Vec<Place> {
	let mut looking = Looking {
		folders,
		files: vec![None; folders.near.len()],
	};
	let mut found: Vec<Place> = Vec::new();
	let mut seen = HashSet::new();
	let mut left = WORDS;
	for text in texts {
		let text = text.as_ref();
		// A name with a space is known by what stands around it, or by having
		// the text to itself.
		let quoted = ['`', '"']
			.into_iter()
			.flat_map(|c| text.split(c).skip(1).step_by(2));
		let spaced = std::iter::once(text.trim()).chain(quoted);
		let mut spaced = spaced.filter(|it| {
			it.len() <= LONGEST && it.contains(' ') && may_be_one(it)
		});
		let mut its: Vec<Place> =
			spaced.find_map(|it| looking.whole(it)).unwrap_or_default();
		if its.is_empty() {
			let words = text.split_whitespace().filter(|it| seen.insert(*it));
			for word in words.take(left).collect::<Vec<_>>() {
				left -= 1;
				its.extend(looking.of(word));
			}
			for word in mended(text) {
				its.extend(looking.of(&word));
			}
		}
		for place in its {
			if !found.contains(&place) {
				found.push(place);
			}
		}
	}
	// Named with a line and without, it is the line that is meant.
	let lined: Vec<PathBuf> = found
		.iter()
		.filter(|it| it.line > 0)
		.map(|it| it.file.clone())
		.collect();
	found.retain(|it| it.line > 0 || !lined.contains(&it.file));
	found
}
