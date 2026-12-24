//! Every choice about what is reviewed, and what follows from them.

use std::collections::HashSet;

use super::Selection;
use crate::{
	path::{above, is_within, name, or_dot, upwards},
	run::Exclusion,
};

/// The choices, by path from the root.
pub(super) struct Marks {
	/// Each path decided on and whether it is reviewed, the person's first
	/// and in the order they were given.
	included: Vec<(String, bool)>,
	/// How many of these are the person's.
	persons: usize,
	/// What was decided against, for the record.
	excluded: Vec<Exclusion>,
	/// The names of folders to ask about.
	build_folders: HashSet<String>,
}

impl Marks {
	/// Gathers the person's choices and then the agent's. `locate` finds the
	/// path from the root of what the agent names.
	///
	/// # Errors
	/// What goes against another choice: a path that is both picked and
	/// excluded, one decided on twice, or an agent's outside what was picked.
	pub(super) fn new(
		picks: Vec<String>,
		excludes: Vec<String>,
		selection: &Selection,
		locate: impl Fn(&str) -> Result<String, String>,
		build_folders: HashSet<String>,
	) -> Result<Self, String> {
		let mut marks = Self {
			included: Vec::new(),
			persons: 0,
			excluded: Vec::new(),
			build_folders,
		};
		for path in picks {
			if marks.find(&path).is_none() {
				marks.included.push((path, true));
			}
		}
		for path in excludes {
			match marks.find(&path) {
				Some(true) => {
					let path = or_dot(&path);
					return Err(format!("both picked and excluded: {path}"));
				}
				Some(false) => {}
				None => {
					marks.exclude(&path, "person", "excluded by the person");
					marks.included.push((path, false));
				}
			}
		}
		marks.persons = marks.included.len();
		for (path, reason) in &selection.leave_outs {
			if reason.trim().is_empty() {
				return Err(format!("a reason is needed to leave out {path}"));
			}
		}
		let keeps = selection.keeps.iter().map(|path| (path, None));
		let leaves = selection.leave_outs.iter();
		let leaves = leaves.map(|(path, reason)| (path, Some(reason.trim())));
		for (given, reason) in keeps.chain(leaves) {
			let path = locate(given)?;
			if marks.find(&path).is_some() {
				return Err(format!("decided twice: {}", or_dot(&path)));
			}
			let persons = &marks.included[..marks.persons];
			let nearest = upwards(&path).find_map(|step| {
				persons.iter().find(|(marked, _)| marked == step)
			});
			if !nearest.is_some_and(|(_, is_in)| *is_in) {
				let path = or_dot(&path);
				return Err(format!("not in what was picked: {path}"));
			}
			if let Some(reason) = reason {
				marks.exclude(&path, "agent", reason);
			}
			marks.included.push((path, reason.is_none()));
		}
		Ok(marks)
	}

	/// Notes a choice against a path.
	fn exclude(&mut self, path: &str, by: &str, reason: &str) {
		self.excluded.push(Exclusion {
			path: or_dot(path).to_owned(),
			by: by.to_owned(),
			reason: reason.to_owned(),
		});
	}

	/// What was decided on just this path.
	fn find(&self, path: &str) -> Option<bool> {
		let found = self.included.iter().find(|(marked, _)| marked == path);
		found.map(|(_, is_in)| *is_in)
	}

	/// The nearest path at or above this one that was decided on.
	fn nearest<'a>(&self, path: &'a str) -> Option<&'a str> {
		upwards(path).find(|step| self.find(step).is_some())
	}

	/// What the person picked.
	pub(super) fn picks(&self) -> impl Iterator<Item = &str> {
		let persons = self.included[..self.persons].iter();
		persons
			.filter(|(_, is_in)| *is_in)
			.map(|(path, _)| path.as_str())
	}

	/// The person's choices, for and against.
	pub(super) fn persons(&self) -> &[(String, bool)] {
		&self.included[..self.persons]
	}

	/// Whether the person picked just this path.
	pub(super) fn is_picked(&self, path: &str) -> bool {
		self.picks().any(|pick| pick == path)
	}

	/// Whether somebody decided to review just this path.
	pub(super) fn is_included(&self, path: &str) -> bool {
		self.find(path) == Some(true)
	}

	/// What was decided against.
	pub(super) fn excluded(&self) -> &[Exclusion] {
		&self.excluded
	}

	/// Whether the nearest choice puts a path in the review.
	pub(super) fn covers(&self, path: &str) -> bool {
		upwards(path).find_map(|step| self.find(step)) == Some(true)
	}

	/// Whether some choice lies within a folder.
	pub(super) fn has_beneath(&self, folder: &str) -> bool {
		self.included
			.iter()
			.any(|(path, _)| path != folder && is_within(path, folder))
	}

	/// The outermost folder above a file that looks like build output and
	/// that nobody decided on. Only folders within the nearest choice count:
	/// to decide on a folder, or to pick a file in it, settles those above.
	pub(super) fn flagged_folder<'a>(&self, path: &'a str) -> Option<&'a str> {
		let nearest = self.nearest(path);
		upwards(above(path))
			.take_while(|step| {
				Some(*step) != nearest
					&& is_within(step, nearest.unwrap_or_default())
			})
			.filter(|step| self.build_folders.contains(name(step)))
			.last()
	}

	/// The outermost hidden folder between a path and the choice that covers
	/// it. A choice within a hidden folder reaches only what it names, and
	/// the rest of the folder stays out.
	pub(super) fn hidden_folder<'a>(&self, path: &'a str) -> Option<&'a str> {
		let nearest = self.nearest(path);
		upwards(path)
			.take_while(|step| Some(*step) != nearest && !step.is_empty())
			.filter(|step| name(step).starts_with('.'))
			.last()
	}
}
