//! Tickets' titles, from beads.

use std::{path::Path, process::Command};

use serde_json::Value;

use super::{Link, PATIENCE, said};

/// A ticket, as its tracker has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ticket {
	/// Its ID.
	pub id: String,
	/// Its title.
	pub title: String,
	/// Where it stands, in the tracker's word.
	pub status: String,
}

/// Reads tickets by their IDs. Beads are asked in the main checkout, since a
/// worktree may lead `bd` to another, older database.
#[must_use]
pub fn read(root: &Path, ids: &[String]) -> Link<Vec<Ticket>> {
	// Without beads in the project, `bd` could come upon another's above it.
	if ids.is_empty() || !root.join(".beads").is_dir() {
		return Link::Off;
	}
	let mut command = Command::new("bd");
	command.current_dir(root).arg("show").arg("--json");
	// What begins with a dash would be taken for an option.
	command.args(ids.iter().filter(|id| !id.starts_with('-')));
	let said = match said(command, PATIENCE) {
		Ok(said) => said,
		Err(why) => return Link::Failed(why),
	};
	let Ok(Value::Array(list)) = serde_json::from_slice(&said) else {
		return Link::NeedsUpdate;
	};
	let text = |one: &Value, name: &str| {
		one.get(name)
			.and_then(Value::as_str)
			.unwrap_or_default()
			.to_owned()
	};
	Link::Read(
		list.iter()
			.map(|one| Ticket {
				id: text(one, "id"),
				title: text(one, "title"),
				status: text(one, "status"),
			})
			.collect(),
	)
}

/// A bead, as far as a plan goes by it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bead {
	/// Its ID.
	pub id: String,
	/// The epic above it.
	pub parent: Option<String>,
	/// Where it stands, in the tracker's word.
	pub status: String,
	/// Whether it is an epic, which is no work of its own beside what lies below
	/// it. A task with others below it is.
	pub is_epic: bool,
}

impl Bead {
	/// Whether something is left to do on it.
	#[must_use]
	pub fn is_open(&self) -> bool {
		self.status != "closed"
	}
}

/// Reads all beads of a project, those that are closed too, without their text.
#[must_use]
pub fn all(root: &Path) -> Link<Vec<Bead>> {
	if !root.join(".beads").is_dir() {
		return Link::Off;
	}
	let mut command = Command::new("bd");
	command
		.current_dir(root)
		.args(["list", "--all", "--limit", "0", "--brief", "--json"]);
	let said = match said(command, PATIENCE) {
		Ok(said) => said,
		Err(why) => return Link::Failed(why),
	};
	let Ok(Value::Array(list)) = serde_json::from_slice(&said) else {
		return Link::NeedsUpdate;
	};
	let text = |one: &Value, name: &str| {
		one.get(name).and_then(Value::as_str).map(str::to_owned)
	};
	Link::Read(
		list.iter()
			.filter_map(|one| {
				Some(Bead {
					id: text(one, "id")?,
					parent: text(one, "parent"),
					status: text(one, "status")?,
					// From one that does not tell, whatever has others below.
					is_epic: text(one, "issue_type")
						.is_none_or(|kind| kind == "epic"),
				})
			})
			.collect(),
	)
}
