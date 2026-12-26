//! What a reviewer may build, and how: by lines that the person wrote for a
//! project, or, where a start says so, not at all.
//!
//! It is said and not enforced: the reviewer goes by its brief, under Claude
//! Code's own permissions. The lines come from the person's own settings alone,
//! since a project's file may have come with a clone.

use std::path::Path;

use serde_json::{Value, json};
use toml::Table;

use crate::{json::Object, path::told};

/// The word by which a start has nothing built.
const NONE: &str = "none";

/// What a person wrote on building in a project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lines {
	/// How it is done, in their words.
	pub how: String,
	/// The folders that it may write to besides, as they wrote them.
	pub folders: Vec<String>,
}

/// What holds for building in a review.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Building {
	/// Nobody said anything.
	#[default]
	Free,
	/// It is done by these.
	By(Lines),
	/// Nothing is built or run.
	None,
}

/// Lines that are set for a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Set {
	/// The project's folder, as it was written.
	pub(crate) project: String,
	/// The lines.
	pub(crate) lines: Lines,
}

/// Reads what a person's own file sets. `is_whole` says whether a folder does
/// not depend on where one is.
///
/// # Errors
/// Which entry is wrong, and how.
pub(crate) fn set_in(
	table: &Table,
	is_whole: impl Fn(&str) -> bool,
) -> Result<Vec<Set>, String> {
	let Some(all) = table.get("building") else {
		return Ok(Vec::new());
	};
	let all = all.as_array().ok_or("must be [[building]] tables")?;
	let read = |(at, one): (usize, &toml::Value)| {
		let wrong = |why: String| format!("number {}: {why}", at + 1);
		let one = one.as_table();
		let one = one.ok_or_else(|| wrong("it must be a table".into()))?;
		let mut set = Set {
			project: String::new(),
			lines: Lines::default(),
		};
		for (key, value) in one {
			let text = || {
				let text = value.as_str().map(str::to_owned);
				text.ok_or_else(|| wrong(format!("{key} must be a text")))
			};
			match &**key {
				"project" => set.project = text()?,
				"how" => set.lines.how = text()?,
				"folders" => {
					let all = value.as_array().and_then(|all| {
						let all = all.iter().map(toml::Value::as_str);
						all.collect::<Option<Vec<&str>>>()
					});
					let all = all.ok_or_else(|| {
						wrong("folders must list texts".into())
					})?;
					if let Some(one) = all.iter().find(|one| !is_whole(one)) {
						return Err(wrong(format!(
							"folders: '{one}' must be a whole path or begin \
							 with ~/"
						)));
					}
					set.lines.folders =
						all.into_iter().map(str::to_owned).collect();
				}
				_ => {
					return Err(wrong(format!(
						"{key} is no part of it; there are project, how and \
						 folders"
					)));
				}
			}
		}
		if set.lines.how.trim().is_empty() {
			return Err(wrong(
				"it needs how, the lines for the reviewer".into(),
			));
		}
		Ok(set)
	};
	all.iter().enumerate().map(read).collect()
}

impl Building {
	/// What holds by what a start says, or else by what is set.
	///
	/// # Errors
	/// That there is no such word.
	pub(crate) fn of(
		said: Option<&str>,
		set: Option<&Lines>,
	) -> Result<Self, String> {
		match said {
			Some(NONE) => Ok(Self::None),
			Some(other) => Err(format!(
				"building can only be {NONE}, for a review in which nothing is \
				 built or run, and not '{other}'"
			)),
			None => Ok(set.cloned().map_or(Self::Free, Self::By)),
		}
	}

	/// The folders that a build may write to besides, each as a whole path.
	pub(crate) fn folders(&self, home: Option<&Path>) -> Vec<String> {
		let Self::By(lines) = self else {
			return Vec::new();
		};
		let whole = |folder: &String| match (folder.strip_prefix('~'), home) {
			(Some(rest), Some(home)) => {
				told(&home.join(rest.trim_start_matches('/')))
			}
			_ => folder.clone(),
		};
		lines.folders.iter().map(whole).collect()
	}

	/// What `run.json` keeps of it, as the pane reads it too; `None` where
	/// nobody said anything.
	pub(crate) fn kept(&self) -> Option<Value> {
		match self {
			Self::Free => None,
			Self::By(lines) => Some(lines.told()),
			Self::None => Some(NONE.into()),
		}
	}

	/// Reads it from what `run.json` kept.
	pub(crate) fn read(raw: &Object) -> Self {
		match raw.get("building") {
			Some(Value::String(word)) if word == NONE => Self::None,
			Some(Value::Object(kept)) => {
				let folders = kept.get("folders").and_then(Value::as_array);
				let folders = folders.into_iter().flatten();
				let folders = folders.filter_map(Value::as_str);
				let how = kept.get("how").and_then(Value::as_str);
				Self::By(Lines {
					how: how.unwrap_or_default().to_owned(),
					folders: folders.map(str::to_owned).collect(),
				})
			}
			_ => Self::Free,
		}
	}

	/// What a start answers of it.
	pub(crate) fn told(&self) -> Value {
		match self {
			Self::Free => Value::Null,
			Self::By(_) => "as set".into(),
			Self::None => NONE.into(),
		}
	}

	/// What whoever reads the review is to know of it; empty for nothing.
	#[must_use]
	pub const fn words(&self) -> &'static str {
		match self {
			Self::None => "Nothing was to be built or run",
			Self::Free | Self::By(_) => "",
		}
	}
}

impl Lines {
	/// As they are told, and kept.
	pub(crate) fn told(&self) -> Value {
		json!({"how": self.how, "folders": self.folders})
	}
}
