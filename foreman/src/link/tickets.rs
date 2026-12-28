//! Tickets' titles, from beads.

use std::{path::Path, process::Command};

use serde_json::Value;

use super::{Link, PATIENCE, said};
use crate::text::Moment;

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

/// Reads all the text of a bead: its title, and the rest with a heading for
/// each part.
///
/// # Errors
/// Why there is none, in a few words.
pub fn text(root: &Path, id: &str) -> Result<(String, String), String> {
	if !root.join(".beads").is_dir() || id.starts_with('-') {
		return Err("this project has no beads".into());
	}
	let mut command = Command::new("bd");
	command.current_dir(root).args(["show", "--json", id]);
	let said = said(command, PATIENCE)?;
	let all: Value = serde_json::from_slice(&said)
		.map_err(|_| "bd gave an answer that is not understood".to_owned())?;
	let one = all.get(0).ok_or("bd does not know it")?;
	let of = |name: &str| {
		let text = one.get(name).and_then(Value::as_str).unwrap_or_default();
		text.trim()
	};
	let mut parts = vec![
		[of("status"), of("issue_type"), of("assignee")]
			.into_iter()
			.filter(|it| !it.is_empty())
			.collect::<Vec<_>>()
			.join(" · "),
	];
	for (name, heading) in [
		("description", ""),
		("design", "DESIGN"),
		("acceptance_criteria", "ACCEPTANCE CRITERIA"),
		("notes", "NOTES"),
		("close_reason", "WHY IT WAS CLOSED"),
	] {
		let text = of(name);
		if !text.is_empty() {
			let heading = if heading.is_empty() {
				String::new()
			} else {
				format!("{heading}\n")
			};
			parts.push(format!("{heading}{text}"));
		}
	}
	Ok((of("title").to_owned(), parts.join("\n\n")))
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
	/// Of another tracker's ticket: what else it goes by, and when somebody last
	/// told how it stands. `bd` tells of its own as they are.
	pub outside: Option<Outside>,
}

/// What is known of a ticket that is not of `bd`, by way of the ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outside {
	/// All that it goes by: the ledger's name, its link, and what it was asked
	/// for by.
	pub names: Vec<String>,
	/// When its tracker was asked, or somebody said how it stands.
	pub seen_at: Moment,
}

impl Bead {
	/// Whether it is closed for all that is known, though nobody looked for a
	/// day: a row is not done by itself on that. `None` where it is not so.
	#[must_use]
	pub fn closed_long_ago(&self, now: Moment) -> Option<Moment> {
		/// For how long a look at another tracker is gone by, in seconds.
		const FRESH: u64 = 24 * 3600;
		let at = self.outside.as_ref()?.seen_at;
		(!self.is_open() && now.seconds_since(at) > FRESH).then_some(at)
	}

	/// Whether somebody works on it, in whatever way its tracker writes that.
	#[must_use]
	pub fn is_in_progress(&self) -> bool {
		let status = self.status.to_lowercase().replace(['_', '-'], " ");
		status == "in progress"
	}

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
					outside: None,
				})
			})
			.collect(),
	)
}
