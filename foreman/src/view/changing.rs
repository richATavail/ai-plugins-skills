//! Changing a setting from its page: the value is typed or picked, and for whom
//! it is to count. What comes of it is shown before anything is written.

use std::path::{Path, PathBuf};

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use tool_screen::settings::{
	Origin, Setting,
	change::{Change, difference},
};

use super::{
	field::{Field, Laid},
	looks::Tag,
	paint::{Part, part},
	screens::{bare, muted},
};
use crate::{git, project::written, text::line};

/// How many lines that go, and how many that come, are shown.
const LINES: usize = 8;

/// How the new value is given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Input {
	/// It is typed.
	Typed(Field),
	/// One of these is picked, by its place among them. The last one is empty,
	/// and stands for not setting it.
	Picked(Vec<String>, usize),
}

impl Input {
	/// It, as it would be typed.
	fn text(&self) -> &str {
		match self {
			Self::Typed(field) => field.text(),
			Self::Picked(all, at) => all.get(*at).map_or("", String::as_str),
		}
	}

	/// Has it hold this.
	fn take(&mut self, text: &str) {
		match self {
			Self::Typed(field) => *field = Field::new(text.to_owned()),
			Self::Picked(all, at) => {
				let found = all.iter().position(|it| it == text);
				*at = found.unwrap_or(all.len() - 1);
			}
		}
	}
}

/// A setting that is being changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Changing {
	/// Whose it is, `foreman`.
	pub(crate) tool: &'static str,
	/// Its names.
	pub(crate) path: Vec<String>,
	/// What it does.
	pub(crate) about: &'static str,
	/// The new value.
	pub(crate) input: Input,
	/// For whom it may count.
	places: Vec<Origin>,
	/// Which of them is picked.
	at: usize,
	/// What was said of it by whom, as it would be typed.
	given: Vec<(Origin, String)>,
	/// Why the last try was refused.
	pub(crate) wrong: Option<String>,
}

impl Changing {
	/// Begins with what holds now, and with whoever has the last word on it.
	pub(crate) fn new(
		tool: &'static str,
		setting: &Setting,
		files: &[(Origin, PathBuf)],
	) -> Self {
		let mut choices = setting.form.choices();
		let input = if choices.is_empty() {
			Input::Typed(Field::default())
		} else {
			choices.push(String::new());
			Input::Picked(choices, 0)
		};
		let places: Vec<Origin> = files.iter().map(|(it, _)| *it).collect();
		let last = setting.origin();
		let at = places.iter().position(|it| *it == last).unwrap_or(0);
		let given = setting.given.iter();
		let mut new = Self {
			tool,
			path: setting.path.clone(),
			about: setting.about,
			input,
			places,
			at,
			given: given.map(|it| (it.origin, it.typed.clone())).collect(),
			wrong: None,
		};
		let begins = new.begins_with().to_owned();
		new.input.take(&begins);
		new
	}

	/// For whom it is to count.
	pub(crate) fn origin(&self) -> Origin {
		self.places.get(self.at).copied().unwrap_or(Origin::Own)
	}

	/// The new value, as it would be typed.
	pub(crate) fn typed(&self) -> &str {
		self.input.text()
	}

	/// What the picked file says of it, else what holds.
	fn begins_with(&self) -> &str {
		let origin = self.origin();
		let mut its = self.given.iter().rev();
		let own = its.clone().find(|(of, _)| *of == origin);
		own.or_else(|| its.next()).map_or("", |(_, typed)| typed)
	}

	/// Picks the next one for whom it can count, or the one before.
	fn turn(&mut self, is_back: bool) {
		let is_as_begun = self.typed() == self.begins_with();
		let count = self.places.len().max(1);
		let by = if is_back { count - 1 } else { 1 };
		self.at = (self.at + by) % count;
		// What the person gave already stays.
		if is_as_begun {
			let begins = self.begins_with().to_owned();
			self.input.take(&begins);
		}
	}

	/// Does what a key does but Enter and Esc.
	pub(crate) fn key(&mut self, key: KeyEvent, laid: Laid) {
		self.wrong = None;
		match (key.code, &mut self.input) {
			(KeyCode::Tab, _) => self.turn(false),
			(KeyCode::BackTab, _) => self.turn(true),
			(_, Input::Typed(field)) => field.key(key, laid),
			(KeyCode::Right, Input::Picked(all, at)) => {
				*at = (*at + 1) % all.len();
			}
			(KeyCode::Left, Input::Picked(all, at)) => {
				*at = (*at + all.len() - 1) % all.len();
			}
			_ => {}
		}
	}

	/// Those to pick from, that which is picked in brackets.
	pub(crate) fn picks(&self) -> Option<Vec<Part>> {
		let Input::Picked(all, at) = &self.input else {
			return None;
		};
		let words = all.iter().map(|it| match it.as_str() {
			"" => "not set",
			it => it,
		});
		Some(row(words, *at))
	}

	/// For whom it can count, the picked one in brackets.
	pub(crate) fn whom(&self) -> Vec<Part> {
		let mut parts = vec![muted("counts for: ")];
		parts.extend(row(self.places.iter().map(|it| it.words()), self.at));
		parts
	}
}

/// Words in a row, one of which is picked.
fn row<'a>(all: impl Iterator<Item = &'a str>, picked: usize) -> Vec<Part> {
	let of = |(at, words): (usize, &str)| {
		if at == picked {
			part(format!("[{words}]  "), &[Tag::Heading])
		} else {
			bare(format!(" {words}   "))
		}
	};
	all.enumerate().map(of).collect()
}

/// A file as the person knows it: from the project's folder on, else from their
/// own.
fn named(file: &Path, home: &Path, root: &Path) -> String {
	if let Ok(rest) = file.strip_prefix(root) {
		written(rest)
	} else if let Ok(rest) = file.strip_prefix(home) {
		format!("~/{}", written(rest))
	} else {
		written(file)
	}
}

/// What the person is asked before a change is made.
pub(crate) fn question(change: &Change, home: &Path, root: &Path) -> String {
	let before = change.before.as_deref().unwrap_or_default();
	let (went, came) = difference(before, &change.after);
	let mut lines = vec![format!(
		"Write this into {} ({})?",
		named(&change.file, home, root),
		change.origin.words()
	)];
	for (sign, all) in [('-', went), ('+', came)] {
		let count = all.len();
		let shown = all.iter().take(LINES);
		lines.extend(shown.map(|it| format!("{sign} {}", line(it))));
		if count > LINES {
			lines.push(format!("{sign} … {} more lines", count - LINES));
		}
	}
	if let Some((value, origin)) = &change.instead {
		lines.push(format!(
			"In this project it stays {}, by the word of: {}.",
			line(value),
			origin.words()
		));
	}
	match change.origin {
		Origin::Project => lines.push(
			"The file is for everybody in the project. It is not committed by \
			 this."
				.into(),
		),
		Origin::Local if git::ignored(root, &[&change.file]).is_empty() => {
			lines.push(
				"git is not told to leave this file out: keep it out of \
				 commits, or it counts as the project's."
					.into(),
			);
		}
		_ => {}
	}
	lines.join("\n")
}

/// What is said once it is written.
pub(crate) fn done(change: &Change, home: &Path, root: &Path) -> String {
	format!("Written into {}", named(&change.file, home, root))
}
