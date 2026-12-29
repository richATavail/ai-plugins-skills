//! The Claude sessions that run on this computer, as Claude Code says it.
//!
//! It keeps a file of each, which is not documented: one that is not
//! understood is passed over.

use std::{fs, path::Path};

use serde::Deserialize;

use crate::runner::processes;

/// How many seconds a session may take from its start until it says so.
pub const SAID_WITHIN: u64 = 60;

/// A session that runs.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Running {
	/// The number of its process.
	pub pid: u32,
	/// Claude's own ID of the session.
	#[serde(default)]
	pub session_id: String,
	/// The folder that it was started in.
	#[serde(default)]
	pub cwd: String,
	/// When it said so, in milliseconds since 1970.
	#[serde(default)]
	pub started_at: u64,
	/// What it is called.
	#[serde(default)]
	pub name: String,
	/// `busy` or `idle`.
	#[serde(default)]
	pub status: String,
}

impl Running {
	/// Until when its process has to have started, in seconds since 1970. A
	/// number is given anew: one that began after the session said that it runs
	/// is another's.
	#[must_use]
	pub const fn started_until(&self) -> u64 {
		(self.started_at / 1000).saturating_add(SAID_WITHIN)
	}

	/// What it is called; `None` where Claude Code does not say.
	#[must_use]
	pub fn named(&self) -> Option<&str> {
		Some(self.name.trim()).filter(|name| !name.is_empty())
	}

	/// Whether its process is still there.
	#[must_use]
	pub fn is_there(&self) -> bool {
		processes::started(self.pid)
			.is_some_and(|start| start <= self.started_until())
	}
}

/// Those that Claude Code says run. One that ended without a word is still
/// among them.
#[must_use]
pub fn all(home: &Path) -> Vec<Running> {
	let folder = home.join(".claude/sessions");
	let files = fs::read_dir(folder).into_iter().flatten().flatten();
	files
		.map(|it| it.path())
		// Beside each is a key, which is never read.
		.filter(|it| it.extension().is_some_and(|it| it == "json"))
		.filter_map(|it| fs::read_to_string(it).ok())
		.filter_map(|text| serde_json::from_str(&text).ok())
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn files_of_another_form_are_passed_over_and_keys_not_read() {
		let home = tempfile::tempdir().expect("it is made");
		let folder = home.path().join(".claude/sessions");
		assert_eq!(all(home.path()), []);
		fs::create_dir_all(&folder).expect("it is made");
		for (name, text) in [
			("1.json", r#"{"pid": 1, "cwd": "/a", "new": [1]}"#),
			("2.json", r#"{"pid": "two"}"#),
			("3.json", "no JSON"),
			("4.key", r#"{"pid": 4}"#),
		] {
			fs::write(folder.join(name), text).expect("it is written");
		}
		let found = all(home.path());
		assert_eq!(found.len(), 1);
		assert_eq!((found[0].pid, &*found[0].cwd), (1, "/a"));
	}
}
