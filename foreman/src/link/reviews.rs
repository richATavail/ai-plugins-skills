//! Reviews, from adversarial-review.

use std::{path::Path, time::SystemTime};

use serde::{Deserialize, Serialize};

use super::{Link, Own, read_or_ask};
use crate::{project, text::Moment};

/// How many findings of a review stand where.
#[derive(
	Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize,
)]
pub struct Findings {
	/// Not dealt with yet.
	pub open: usize,
	/// Mended.
	pub fixed: usize,
	/// Put off.
	pub deferred: usize,
	/// No defect after all.
	pub invalid: usize,
}

impl Findings {
	/// How many there were in all.
	#[must_use]
	pub const fn all(self) -> usize {
		self.open + self.fixed + self.deferred + self.invalid
	}
}

/// An independent review.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Review {
	/// Its run's ID.
	pub id: String,
	/// The worktree it is of.
	pub worktree: String,
	/// The branch that was checked out there.
	pub branch: Option<String>,
	/// The tree that was reviewed; `None` for the live files.
	pub tree: Option<String>,
	/// What it compared that with, a commit or a tree.
	#[serde(default)]
	pub base: Option<String>,
	/// The only paths it looked at; none where it looked at the whole change.
	#[serde(default)]
	pub paths: Vec<String>,
	/// The review it follows on, whose findings it checked off.
	pub since: Option<String>,
	/// The review that looked at the same, neither knowing of the other.
	pub pair: Option<String>,
	/// `running`, `complete` or `failed`.
	pub state: String,
	/// Whether the person closed it, so that nothing in it waits any more.
	#[serde(default)]
	pub is_closed: bool,
	/// What the reviewer concluded, in the words of adversarial-review: `ready`,
	/// `ready after` with the findings to be dealt with first, `not yet`, or `no
	/// conclusion` with why.
	pub conclusion: Option<String>,
	/// Its findings.
	pub findings: Findings,
	/// The reviewer's model.
	pub model: Option<String>,
	/// What it cost, in dollars, where that is known.
	pub cost_usd: Option<f64>,
	/// When it began, in milliseconds since 1970.
	pub began_at: i64,
}

impl Review {
	/// Whether it is at work.
	#[must_use]
	pub fn is_running(&self) -> bool {
		self.state == "running"
	}

	/// Whether it ended as it should.
	#[must_use]
	pub fn is_complete(&self) -> bool {
		self.state == "complete"
	}

	/// Whether something in it goes on or waits: it is at work, or has findings
	/// that nobody dealt with.
	#[must_use]
	pub fn is_open(&self) -> bool {
		let has_findings = self.is_complete() && self.findings.open > 0;
		!self.is_closed && (self.is_running() || has_findings)
	}

	/// When it began.
	#[must_use]
	pub const fn began(&self) -> Moment {
		Moment(self.began_at)
	}
}

/// Whether a folder is in a copy that a reviewer builds in, by its path alone,
/// for the copy is removed once the review is old.
#[must_use]
pub fn is_in_copy(folder: &Path) -> bool {
	let names: Vec<_> = folder.iter().collect();
	names
		.windows(2)
		.any(|two| two[0] == ".cache" && two[1] == "adversarial-review")
}

/// Of which project and which review the copy is that a folder is in; `None`
/// where it is in none.
///
/// A reviewer reads and builds in a copy of the code outside the project, which
/// is in no repository. Beside it, `run.txt` names the folder of its run.
#[must_use]
pub fn copy_of(home: &Path, folder: &Path) -> Option<(String, String)> {
	let copies = home.join(".cache").join("adversarial-review");
	let copies = project::real(&copies).ok()?;
	let folder = project::real(folder).ok()?;
	let folder = Path::new(&folder);
	let own = folder
		.ancestors()
		.find(|it| it.parent() == Some(Path::new(&copies)))?;
	if own == folder {
		return None;
	}
	let run = std::fs::read_to_string(own.join("run.txt")).ok()?;
	let run = Path::new(run.trim());
	let id = run.file_name()?.to_str()?.to_owned();
	// The run may be gone, but not what it lies in.
	let of = project::of(run.parent()?).ok()?;
	Some((of, id))
}

/// Reads the reviews of all worktrees of a project, the newest first.
#[must_use]
pub fn read(home: &Path, project: &str) -> Link<Vec<Review>> {
	/// The answer.
	#[derive(Deserialize)]
	struct Found {
		/// The reviews.
		reviews: Vec<Review>,
	}
	let own = || {
		let now = SystemTime::now();
		let found = adversarial_review::read::reviews(
			project.as_ref(),
			Some(home),
			now,
		)?;
		// A later version may keep them elsewhere, or in another form.
		Ok(if found.count == 0 || found.unread > 0 {
			Own::Perhaps(found.answer)
		} else {
			Own::Answer(found.answer)
		})
	};
	let arguments = ["read", "--project", project];
	read_or_ask::<Found>(home, "adversarial-review", own, &arguments).map(
		|found| {
			let mut reviews = found.reviews;
			for review in &mut reviews {
				// As the record has folders: on Windows they are told otherwise.
				review.worktree = project::written(Path::new(&review.worktree));
			}
			reviews
		},
	)
}
