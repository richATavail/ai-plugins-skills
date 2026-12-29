//! A tool's settings as a person is shown them: what holds, where it comes
//! from, and what it stands over.
//!
//! Each tool lists its own, since only it knows which file counts over which.

use std::{
	fmt::Write as _,
	fs,
	path::{Path, PathBuf},
};

use toml::{Table, Value};

pub mod change;

use change::{Form, IN_ITS_FILE, typed};

/// Who said something, the least weight first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Origin {
	/// Nobody: it is what the tool begins with.
	Default,
	/// The person, for all their projects.
	Own,
	/// The project's file, which is for everybody in it.
	Project,
	/// The person, for this project.
	Local,
}

impl Origin {
	/// What a person reads for it.
	#[must_use]
	pub const fn words(self) -> &'static str {
		match self {
			Self::Default => "default",
			Self::Own => "you, everywhere",
			Self::Project => "this project, for all",
			Self::Local => "you, in this project",
		}
	}
}

/// What one file, or the tool itself, says of a setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Given {
	/// It, in words.
	pub value: String,
	/// It, as a person types it; empty where nothing is set.
	pub typed: String,
	/// Who says it.
	pub origin: Origin,
	/// The file; `None` for a default.
	pub file: Option<PathBuf>,
}

impl Given {
	/// What a tool begins with.
	#[must_use]
	pub fn default(value: &Value) -> Self {
		Self {
			value: words(value),
			typed: typed(value),
			origin: Origin::Default,
			file: None,
		}
	}

	/// That nothing is set to begin with, and what that means.
	#[must_use]
	pub fn unset(means: &str) -> Self {
		Self {
			value: means.to_owned(),
			typed: String::new(),
			origin: Origin::Default,
			file: None,
		}
	}

	/// What a file says.
	#[must_use]
	pub fn by(value: &Value, origin: Origin, file: PathBuf) -> Self {
		Self {
			value: words(value),
			typed: typed(value),
			origin,
			file: Some(file),
		}
	}
}

/// Whether a setting may go to others, or to another computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goes {
	/// It may.
	Along,
	/// It may once the person has looked at it, as it is in their own words.
	Words,
	/// It stays, and why.
	Stays(&'static str),
}

impl Goes {
	/// What concerns one computer.
	pub const COMPUTER: Self = Self::Stays("it is for this computer");
	/// What has to do with money.
	pub const COSTS: Self = Self::Stays("costs are each person's own");
	/// What starts a program.
	pub const PROGRAM: Self = Self::Stays("it names a program to run");
	/// How a screen looks.
	pub const LOOKS: Self = Self::Stays("looks are each person's own");
	/// What an agent is allowed.
	pub const PERMISSION: Self =
		Self::Stays("what agents may do is said on each computer");
	/// One that nobody has said it of.
	pub const UNKNOWN: Self = Self::Stays("it is not known whether it may go");
}

/// Whether a value names a place that others do not have: a whole path, one
/// from the home folder, or one that leads out of the project.
#[must_use]
pub fn holds_path(value: &Value) -> bool {
	let is_path = |word: &str| {
		let word = word.trim_matches(|it: char| "\"'`()[]<>,;".contains(it));
		let mut letters = word.chars();
		let is_drive =
			letters.next().is_some_and(|it| it.is_ascii_alphabetic())
				&& letters.next() == Some(':')
				&& matches!(letters.next(), Some('/' | '\\'));
		is_drive
			|| word.starts_with(['/', '\\', '~', '$', '%'])
			|| word.starts_with("file:")
			|| word.split(['/', '\\']).any(|part| part == "..")
	};
	match value {
		Value::String(text) => text
			.split(|it: char| it.is_whitespace() || "=:".contains(it))
			.chain(text.split_whitespace())
			.any(is_path),
		Value::Array(all) => all.iter().any(holds_path),
		Value::Table(all) => all.values().any(holds_path),
		_ => false,
	}
}

/// A setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setting {
	/// The names of the tables that it is in, and its own.
	pub path: Vec<String>,
	/// What holds, in words.
	pub value: String,
	/// What was said of it, that which counts most last. It begins with the
	/// default, where there is one.
	pub given: Vec<Given>,
	/// What it does, in a sentence.
	pub about: &'static str,
	/// How a person gives it.
	pub form: Form,
	/// Whether it may go to others.
	pub goes: Goes,
}

impl Setting {
	/// Its name with those of its tables, `limits.break.gb`.
	#[must_use]
	pub fn name(&self) -> String {
		self.path.join(".")
	}

	/// Who has the last word on it.
	#[must_use]
	pub fn origin(&self) -> Origin {
		self.given.last().map_or(Origin::Default, |it| it.origin)
	}

	/// The file with the last word on it.
	#[must_use]
	pub fn file(&self) -> Option<&Path> {
		self.given.last()?.file.as_deref()
	}
}

/// All settings of a tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
	/// What the tool is called.
	pub tool: &'static str,
	/// They, in the order in which they are shown.
	pub settings: Vec<Setting>,
	/// What in the files does not count, each naming its file.
	pub mistakes: Vec<String>,
	/// Why none of them counts, as the tool does nothing until that is right.
	pub broken: Option<String>,
	/// The files that can set something, by whose word they are, also those that
	/// are not there; none where the page does not change any.
	pub files: Vec<(Origin, PathBuf)>,
}

impl Listing {
	/// Them for a terminal, a line each: what is not a default first.
	#[must_use]
	pub fn page(&self) -> String {
		let mut text = String::new();
		for is_default in [false, true] {
			let is_it =
				|it: &&Setting| (it.origin() == Origin::Default) == is_default;
			let its: Vec<&Setting> =
				self.settings.iter().filter(is_it).collect();
			if its.is_empty() {
				continue;
			}
			let title = if is_default { "Defaults" } else { "Set" };
			let _ = writeln!(text, "{title}");
			let wide = its.iter().map(|it| it.name().len()).max().unwrap_or(0);
			for it in its {
				let _ = write!(text, "  {:<wide$}  {}", it.name(), it.value);
				if let Some(file) = it.file() {
					let _ = write!(
						text,
						"   ({}: {})",
						it.origin().words(),
						file.display()
					);
				}
				text.push('\n');
			}
		}
		if !self.mistakes.is_empty() {
			text.push_str("Does not count\n");
			for it in &self.mistakes {
				let _ = writeln!(text, "  {it}");
			}
		}
		text
	}
}

/// Every value in a table by its place, those of tables in it too. A list of
/// tables is one value.
#[must_use]
pub fn flat(table: &Table) -> Vec<(Vec<String>, Value)> {
	let mut all = Vec::new();
	for (key, value) in table {
		match value {
			Value::Table(more) => {
				all.extend(flat(more).into_iter().map(|(mut path, value)| {
					path.insert(0, key.clone());
					(path, value)
				}));
			}
			_ => all.push((vec![key.clone()], value.clone())),
		}
	}
	all
}

/// A value in words: `30, 45`, and of a list of tables how many there are.
#[must_use]
pub fn words(value: &Value) -> String {
	match value {
		Value::String(text) if text.is_empty() => "empty".into(),
		Value::String(text) => text.clone(),
		Value::Array(all) if all.is_empty() => "none".into(),
		Value::Array(all) if all.iter().all(Value::is_table) => {
			let names: Vec<&str> = all
				.iter()
				.filter_map(|it| it.get("name")?.as_str())
				.collect();
			if names.len() == all.len() {
				names.join(", ")
			} else {
				match all.len() {
					1 => "1 entry".into(),
					count => format!("{count} entries"),
				}
			}
		}
		Value::Array(all) => {
			all.iter().map(words).collect::<Vec<_>>().join(", ")
		}
		other => other.to_string(),
	}
}

/// The line of a file on which a setting stands, from 1 on; that of its table
/// where it is not found, and 1 where neither is.
#[must_use]
pub fn line_of(text: &str, path: &[String]) -> u64 {
	let Some((key, tables)) = path.split_last() else {
		return 1;
	};
	// The names of a line's key or table, without the quotes.
	let names = |text: &str| -> Vec<String> {
		let (mut names, mut quote) = (vec![String::new()], None);
		for letter in text.trim().chars() {
			match (quote, letter) {
				(None, '"' | '\'') => quote = Some(letter),
				(Some(open), _) if open == letter => quote = None,
				(None, '.') => names.push(String::new()),
				(None, _) if letter.is_whitespace() => {}
				_ => names.last_mut().expect("one is there").push(letter),
			}
		}
		names
	};
	let (mut here, mut of_table) = (Vec::new(), 1);
	for (at, line) in (1..).zip(text.lines()) {
		let line = line.trim_start();
		if let Some(table) = line.strip_prefix('[') {
			let table = table.trim_start_matches('[');
			here = names(table.split(']').next().unwrap_or_default());
			if here == path {
				return at;
			}
			if here == tables {
				of_table = at;
			}
			continue;
		}
		if line.starts_with('#') {
			continue;
		}
		let Some((own, _)) = line.split_once('=') else {
			continue;
		};
		let whole: Vec<String> =
			here.iter().cloned().chain(names(own)).collect();
		let is_it = whole.len() == path.len()
			&& whole.last() == Some(key)
			&& whole == path;
		// Its table may be written into the line, as `break = { gb = 4 }`.
		if is_it || (whole.len() < path.len() && path.starts_with(&whole)) {
			return at;
		}
	}
	of_table
}

/// How a tool's screen looks, as one setting: how much its file sets.
#[must_use]
pub fn looks(file: PathBuf) -> Setting {
	let begins = Given::unset("as it comes");
	let mut given = vec![begins];
	let text = fs::read_to_string(&file).unwrap_or_default();
	if let Ok(table) = text.parse::<Table>() {
		let count = flat(&table).len();
		if count > 0 {
			given.push(Given {
				value: format!("{count} set in view.toml"),
				typed: String::new(),
				origin: Origin::Own,
				file: Some(file),
			});
		}
	}
	Setting {
		path: vec!["looks".into()],
		value: given.last().map(|it| it.value.clone()).unwrap_or_default(),
		given,
		about: "The colors and the layout of the view in the terminal.",
		form: Form::Elsewhere(IN_ITS_FILE),
		goes: Goes::LOOKS,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A path of names.
	fn path(name: &str) -> Vec<String> {
		name.split('/').map(str::to_owned).collect()
	}

	#[test]
	fn a_setting_is_found_however_it_is_written() {
		let text = "# minutes = 1\n[limits]\nminutes = 5\nbreak = { gb = 4 }\n\
		            \n[open.with]\n\"*.md\" = \"code\"\n  'a.b' = 'x'\n\
		            [[screens]]\nname = \"Git\"\n[kinds]\ncode.x = 1\n";
		for (name, line) in [
			("limits/minutes", 3),
			("limits/break/gb", 4),
			("limits/none", 2),
			("open/with/*.md", 7),
			("open/with/a.b", 8),
			("screens", 9),
			("kinds/code/x", 12),
			("nowhere/at", 1),
		] {
			assert_eq!(line_of(text, &path(name)), line, "{name}");
		}
	}

	#[test]
	fn a_place_that_others_do_not_have_is_known() {
		for text in [
			"/etc/x",
			"~/notes.md",
			"../other",
			"a/../../b",
			"C:\\x",
			"run /opt/x now",
			"read `~/x`",
			"PATH=/opt/x",
			"file:///x",
			"$HOME/x",
			"\\\\server\\share",
		] {
			assert!(holds_path(&Value::from(text)), "{text}");
			let list = Value::Array(vec!["a".into(), text.into()]);
			assert!(holds_path(&list), "{text}");
		}
		for text in ["docs/a.md", "*.rs", "a..b", "Close its tickets.", "1/2"] {
			assert!(!holds_path(&Value::from(text)), "{text}");
		}
	}

	#[test]
	fn values_are_told_in_words() {
		let table: Table = "a = [1, 2]\nb = \"x\"\nc = []\nd = true\n\
			[[e]]\nname = \"Git\"\n[[f]]\nno = 1\n[g.h]\ni = 3\n"
			.parse()
			.expect("it is right");
		let all: Vec<(String, String)> = flat(&table)
			.iter()
			.map(|(path, value)| (path.join("."), words(value)))
			.collect();
		let mut all: Vec<String> = all
			.iter()
			.map(|(name, value)| format!("{name}={value}"))
			.collect();
		all.sort();
		let expected = [
			"a=1, 2",
			"b=x",
			"c=none",
			"d=true",
			"e=Git",
			"f=1 entry",
			"g.h.i=3",
		];
		assert_eq!(all, expected);
	}
}
