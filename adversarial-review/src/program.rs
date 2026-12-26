//! A program that the reviewer may run: how it is built, or where it lies,
//! and what it was built from.
//!
//! Nothing here runs anything. The reviewer does, by its brief and under
//! Claude Code's own permissions. A command to build comes from the call or
//! from the person's own settings, and never from a project's file, which may
//! have come with a clone.

use std::{
	fs,
	path::{Component, Path, PathBuf},
	time::UNIX_EPOCH,
};

use serde::Deserialize;
use serde_json::{Value, json};
use toml::Table;

use crate::{exact::State, json::Object, path::told};

/// What a build may be.
const KINDS: [&str; 2] = ["debug", "release"];

/// What somebody says of a program.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Said {
	/// The command that builds it, in the copy's top folder.
	pub build: String,
	/// Where it is: from the copy's top once it is built, or else the whole
	/// path of one that is there.
	pub path: String,
	/// For one that is there, the commit or the tree it was built from.
	pub built_from: String,
	/// `debug` or `release`; empty where nobody says.
	pub kind: String,
	/// That there is to be none, whatever is set.
	pub none: bool,
	/// That the one is meant which the person set.
	pub set: bool,
}

impl Said {
	/// Checks what can be, without looking at any file.
	fn check(&self) -> Result<(), String> {
		if !self.kind.is_empty() && !KINDS.contains(&&*self.kind) {
			return Err(format!(
				"kind must be {}, not '{}'",
				KINDS.join(" or "),
				self.kind
			));
		}
		if self.build.trim().is_empty() {
			if !self.build.is_empty() {
				return Err("build names no command".into());
			}
			if self.path.is_empty() {
				return Err("a program needs build or path".into());
			}
			return Ok(());
		}
		if !self.built_from.is_empty() {
			return Err("built_from is for a program that is there already; \
			            with build it is built from the copy"
				.into());
		}
		let mut parts = Path::new(&self.path).components();
		let is_within = |part| matches!(part, Component::Normal(_));
		// A drive's path begins with no slash elsewhere than on Windows.
		if !parts.all(|part| is_within(part) || part == Component::CurDir)
			|| self.path.get(1..2) == Some(":")
		{
			return Err(format!(
				"with build, path is where the program is within the copy, \
				 from its top folder, and not '{}'",
				self.path
			));
		}
		Ok(())
	}
}

/// A program that is set for a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Set {
	/// The project's folder, as it was written.
	pub(crate) project: String,
	/// The program.
	pub(crate) said: Said,
	/// Whether it waits until a start asks for it.
	pub(crate) is_asked: bool,
}

/// When a program that is set is built: with each review it can go with, or
/// once a start asks for it.
const USES: [&str; 2] = ["always", "asked"];

impl Set {
	/// As the skill is told of it.
	pub(crate) fn told(&self) -> Value {
		json!({
			"build": self.said.build, "path": self.said.path,
			"kind": self.said.kind, "use": USES[usize::from(self.is_asked)],
		})
	}
}

/// Reads the programs that a person's own file sets.
///
/// # Errors
/// Which one is wrong, and how.
pub(crate) fn set_in(table: &Table) -> Result<Vec<Set>, String> {
	let Some(all) = table.get("programs") else {
		return Ok(Vec::new());
	};
	let all = all.as_array().ok_or("must be [[programs]] tables")?;
	let read = |(at, one): (usize, &toml::Value)| {
		let wrong = |why: String| format!("number {}: {why}", at + 1);
		let one = one.as_table();
		let one = one.ok_or_else(|| wrong("it must be a table".into()))?;
		let mut set = Set {
			project: String::new(),
			said: Said::default(),
			is_asked: false,
		};
		let mut used = USES[0].to_owned();
		for (key, value) in one {
			let place = match &**key {
				"project" => &mut set.project,
				"build" => &mut set.said.build,
				"path" => &mut set.said.path,
				"kind" => &mut set.said.kind,
				"use" => &mut used,
				_ => {
					return Err(wrong(format!(
						"{key} is no part of a program"
					)));
				}
			};
			let value = value.as_str();
			let value =
				value.ok_or_else(|| wrong(format!("{key} must be a text")))?;
			value.clone_into(place);
		}
		if !USES.contains(&&*used) {
			let known = USES.join(" or ");
			return Err(wrong(format!("use must be {known}, not '{used}'")));
		}
		set.is_asked = used == USES[1];
		if set.said.build.is_empty() {
			return Err(wrong(
				"it needs build, since a program that is there already is of \
				 one state only"
					.into(),
			));
		}
		set.said.check().map_err(wrong)?;
		Ok(set)
	};
	all.iter().enumerate().map(read).collect()
}

/// A program that a review has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
	/// As in [`Said`]; empty for one that is there already.
	pub build: String,
	/// Where it is, as in [`Said`]; may be empty with `build`.
	pub path: String,
	/// The tree it was built from; empty with `build`.
	pub built_from: String,
	/// As in [`Said`].
	pub kind: String,
	/// Whether it is from the person's settings.
	pub is_set: bool,
	/// The size and the time of one that was there already, by which it is
	/// known again; empty with `build`.
	pub mark: String,
	/// Whether that was another at the end.
	pub is_replaced: bool,
}

/// The size of a file and when it was written; empty where there is none.
fn mark(path: &Path) -> String {
	let Ok(about) = fs::metadata(path) else {
		return String::new();
	};
	let written = about.modified().ok();
	let written = written.and_then(|at| at.duration_since(UNIX_EPOCH).ok());
	let written = written.unwrap_or_default().as_nanos();
	format!("{}-{written}", about.len())
}

impl Program {
	/// The program for a review of a state, by what the call says or else what
	/// is set.
	///
	/// # Errors
	/// Why it cannot be run for it.
	pub(crate) fn of(
		said: Option<Said>,
		set: Option<&Set>,
		state: &State,
	) -> Result<Option<Self>, String> {
		let is_set = said.as_ref().is_none_or(|said| said.set);
		let said = match said {
			Some(said) if said.set => {
				let alone = Said {
					set: true,
					..Said::default()
				};
				if said != alone {
					return Err("set is for the program that the person set, \
					            and goes with nothing else of a program"
						.into());
				}
				let set = set.ok_or(
					"no program is set for this project: the person can, \
					 under [[programs]] in their own settings file. Give build \
					 here, or leave program out",
				)?;
				set.said.clone()
			}
			Some(said) => said,
			None => match set.filter(|set| !set.is_asked) {
				Some(set) => set.said.clone(),
				None => return Ok(None),
			},
		};
		if said.none {
			return Ok(None);
		}
		said.check()?;
		let mut program = Self {
			build: said.build,
			path: said.path,
			built_from: String::new(),
			kind: said.kind,
			is_set,
			mark: String::new(),
			is_replaced: false,
		};
		if !program.build.is_empty() {
			return Ok(Some(program));
		}
		if said.built_from.is_empty() {
			return Err(
				"a program that is there already needs built_from, the \
			            commit or tree it was built from. Do not guess it: \
			            without that, give build, and the reviewer builds it"
					.into(),
			);
		}
		let path = PathBuf::from(&program.path);
		if !path.is_absolute() {
			return Err(format!(
				"without build, path must be a program's whole path, and not \
				 '{}'",
				program.path
			));
		}
		if !path.is_file() {
			return Err(format!("the program {} is not there", program.path));
		}
		let tree = state.tree_of(&said.built_from)?;
		if tree != state.tree {
			return Err(format!(
				"the program was built from another state than the reviewed \
				 one: {} is tree {tree}, and what is reviewed is {}. Build it \
				 anew, or give build",
				said.built_from, state.tree
			));
		}
		program.path = told(&path);
		program.built_from = tree;
		program.mark = mark(&path);
		Ok(Some(program))
	}

	/// Whether it is another file by now than at the start.
	pub(crate) fn has_changed(&self) -> bool {
		self.build.is_empty() && mark(Path::new(&self.path)) != self.mark
	}

	/// What `run.json` keeps of it.
	pub(crate) fn kept(&self) -> Value {
		let mut kept = json!({"is_set": self.is_set});
		for (key, value) in [
			("build", &self.build),
			("path", &self.path),
			("built_from", &self.built_from),
			("kind", &self.kind),
			("mark", &self.mark),
		] {
			if !value.is_empty() {
				kept[key] = value.clone().into();
			}
		}
		kept
	}

	/// Reads it from what `run.json` kept.
	///
	/// # Errors
	/// Which field is wrong.
	pub(crate) fn read(raw: &Object) -> Result<Self, String> {
		let text = |key: &str| match raw.get(key) {
			None => Ok(String::new()),
			Some(Value::String(text)) => Ok(text.clone()),
			Some(_) => Err(format!("field '{key}' must be a string")),
		};
		let is = |key: &str| raw.get(key) == Some(&true.into());
		Ok(Self {
			build: text("build")?,
			path: text("path")?,
			built_from: text("built_from")?,
			kind: text("kind")?,
			is_set: is("is_set"),
			mark: text("mark")?,
			is_replaced: is("is_replaced"),
		})
	}

	/// What it is, in a line for the report.
	#[must_use]
	pub fn words(&self) -> String {
		let kind = if self.kind.is_empty() {
			String::new()
		} else {
			format!(", a {} build as stated", self.kind)
		};
		let words = if self.build.is_empty() {
			format!("{}, built before{kind}", self.path)
		} else {
			format!("built by the reviewer with {}{kind}", self.build)
		};
		if self.is_replaced {
			return format!("{words}; it was replaced while the review ran");
		}
		words
	}
}
