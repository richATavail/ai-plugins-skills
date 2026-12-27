//! Whether Claude Code may read the copies that reviewers read, as far as its
//! settings files say.
//!
//! They lie outside of the project, so a person has to allow it. One had written
//! that at the top level of a file, where it does nothing, and nothing said so.
//! What is not found may be allowed otherwise, as by `--add-dir`, a rule or the
//! session's mode, so this only tells and never refuses. Nothing else in those
//! files is told, and none is written.

use std::{
	env, fs,
	path::{Path, PathBuf},
};

use serde_json::{Value, json};

use crate::{
	exact::copies,
	path::{normal, real, told},
	place::main_of,
};

/// The setting's name, which stands under `permissions`.
const KEY: &str = "additionalDirectories";

/// What the settings files say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Access {
	/// The folder of the copies.
	folder: String,
	/// The first file that has it where it counts.
	listed_in: Option<String>,
	/// Whether that file is a project's, or what it has starts from there, and
	/// so counts only for sessions that were started there.
	is_of_project: bool,
	/// Those that have the setting where it does nothing.
	misplaced: Vec<String>,
	/// Those that could not be read.
	unreadable: Vec<String>,
	/// All that are there.
	looked: Vec<String>,
}

/// Where the files are that somebody set up for the whole computer.
fn managed() -> PathBuf {
	if cfg!(target_os = "macos") {
		"/Library/Application Support/ClaudeCode".into()
	} else if cfg!(windows) {
		r"C:\Program Files\ClaudeCode".into()
	} else {
		"/etc/claude-code".into()
	}
}

/// The files that Claude Code reads for a project, whether they are there or
/// not, each with whether it is a project's. Those that count everywhere come
/// first.
fn files(root: &Path, home: &Path) -> Vec<(PathBuf, bool)> {
	let managed = managed();
	let mut files = vec![managed.join("managed-settings.json")];
	let more = fs::read_dir(managed.join("managed-settings.d"));
	let more = more.into_iter().flatten().flatten();
	files.extend(
		more.map(|entry| entry.path())
			.filter(|path| path.extension().is_some_and(|it| it == "json")),
	);
	let own = env::var_os("CLAUDE_CONFIG_DIR").filter(|own| !own.is_empty());
	let own = own.map_or_else(|| home.join(".claude"), PathBuf::from);
	files.push(own.join("settings.json"));
	let everywhere = files.len();
	let project = root.join(".claude");
	files.push(project.join("settings.json"));
	files.push(project.join("settings.local.json"));
	// What is allowed in a worktree is kept in the main checkout's.
	if let Some(main) = main_of(root) {
		files.push(main.join(".claude").join("settings.local.json"));
	}
	let mut seen = Vec::new();
	let all = files.into_iter().enumerate();
	all.filter(|(_, file)| {
		let file = real(file);
		let is_new = !seen.contains(&file);
		seen.push(file);
		is_new
	})
	.map(|(at, file)| (file, at >= everywhere))
	.collect()
}

/// A path with every link in it followed, also where its end is not there yet.
fn followed(path: &Path) -> PathBuf {
	let there = path.ancestors().find(|above| above.exists());
	let rest = there.and_then(|there| path.strip_prefix(there).ok());
	match (there, rest) {
		(Some(there), Some(rest)) if rest.as_os_str().is_empty() => real(there),
		(Some(there), Some(rest)) => real(there).join(rest),
		_ => path.to_owned(),
	}
}

/// Whether an entry starts from wherever the session was started.
fn is_relative(entry: &str) -> bool {
	!entry.starts_with('~') && Path::new(entry).is_relative()
}

/// Whether an entry names a folder or one above it. One that is not whole is
/// taken from the project.
fn covers(entry: &str, folder: &Path, root: &Path, home: &Path) -> bool {
	if entry.trim().is_empty() {
		return false;
	}
	let entry = match entry.strip_prefix('~') {
		Some("") => home.to_owned(),
		Some(rest) if rest.starts_with(['/', '\\']) => {
			home.join(rest.trim_start_matches(['/', '\\']))
		}
		_ => root.join(entry),
	};
	let entry = normal(&entry);
	folder.starts_with(&entry) || followed(folder).starts_with(followed(&entry))
}

impl Access {
	/// Looks in the files that count for the project at `root`. `home` is the
	/// person's own folder.
	pub(crate) fn find(root: &Path, home: &Path) -> Self {
		let folder = copies(home);
		let mut found = Self {
			folder: told(&folder),
			..Self::default()
		};
		for (file, is_of_project) in files(root, home) {
			if !file.is_file() {
				continue;
			}
			let name = told(&file);
			found.looked.push(name.clone());
			let text = fs::read_to_string(&file).ok();
			let read = text.and_then(|text| {
				let text = text.trim_start_matches('\u{feff}').trim();
				// An empty one sets nothing.
				let text = if text.is_empty() { "{}" } else { text };
				serde_json::from_str::<Value>(text).ok()
			});
			let Some(set) = read.filter(Value::is_object) else {
				found.unreadable.push(name);
				continue;
			};
			if set.get(KEY).is_some() {
				found.misplaced.push(name.clone());
			}
			let all = set.get("permissions").and_then(|it| it.get(KEY));
			let all = all.and_then(Value::as_array).into_iter().flatten();
			let mut all = all.filter_map(Value::as_str);
			if found.listed_in.is_none()
				&& let Some(one) =
					all.find(|one| covers(one, &folder, root, home))
			{
				found.listed_in = Some(name);
				found.is_of_project = is_of_project || is_relative(one);
			}
		}
		found
	}

	/// It as an agent is told with the settings.
	pub(crate) fn told(&self) -> Value {
		json!({
			"folder": self.folder,
			"listed_in": self.listed_in,
			"only_for_project": self.is_of_project,
			"misplaced": self.misplaced,
			"unreadable": self.unreadable,
			"looked": self.looked,
		})
	}

	/// What whoever starts a review of an exact state is told.
	pub(crate) fn words(&self) -> String {
		let mut words = String::from(
			"The reviewer reads copy, which is outside of the project. ",
		);
		if let Some(file) = &self.listed_in {
			let whom = if self.is_of_project {
				" That file counts only in a session that was started in that \
				 project: if this one was not, tell the person that they may \
				 be asked."
			} else {
				""
			};
			words.push_str(&format!(
				"Its folder, {}, is listed under permissions.{KEY} in {file}, \
				 so Claude Code lets it be read, unless a rule denies \
				 that.{whom} ",
				self.folder
			));
		} else {
			let looked = if self.looked.is_empty() {
				"none is there".to_owned()
			} else {
				self.looked.join(", ")
			};
			words.push_str(&format!(
				"Its folder, {}, was not found under permissions.{KEY} in \
				 Claude Code's settings files ({looked}). So unless it is \
				 allowed otherwise, Claude Code may ask the person or refuse. \
				 Tell the person: they can allow it once for all, by \
				 ~/.cache/adversarial-review in that list of their own \
				 settings.json. Do not write that yourself. ",
				self.folder
			));
		}
		for file in &self.misplaced {
			words.push_str(&format!(
				"Tell the person too: {file} has {KEY} at its top level, where \
				 it does nothing; it belongs under permissions. "
			));
		}
		for file in &self.unreadable {
			words.push_str(&format!("{file} could not be read. "));
		}
		words.push_str(
			"A reviewer that may not read it stops: finish then with \
			 is_failed, and tell the person. For the next patch of a stack, \
			 give tree as its base.",
		);
		words
	}
}
