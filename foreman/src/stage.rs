//! Where a piece or a wave stands, worked out from git each time.

use std::path::{Path, PathBuf};

use crate::{
	git::{self, Worktree},
	piece::{Dropped, Landing, Piece, Wave},
	text::Moment,
};

/// Where something stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stage {
	/// Somebody works on it, or it has changes that are not committed, or no
	/// commits yet.
	InDevelopment,
	/// Its commits wait to land.
	Committed,
	/// It is in the main branch.
	Landed(Landing),
	/// It was given up.
	Dropped(Dropped),
}

/// Why git could not tell all of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unseen {
	/// The branch is gone, or has another name by now.
	BranchGone,
	/// The folder it is worked on in is gone.
	WorktreeGone,
}

/// Where something stands, and what git told on the way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
	/// Where it stands.
	pub stage: Stage,
	/// What could not be seen.
	pub unseen: Option<Unseen>,
	/// The folder it is worked on in.
	pub worktree: Option<PathBuf>,
	/// The last commit of its branch, or the last that was seen of one that is
	/// gone.
	pub tip: Option<String>,
	/// The same, where it is work that the main branch has not: once one was
	/// seen, the branch has had work of its own.
	pub own_tip: Option<String>,
	/// Whether what is committed is in the main branch.
	pub is_merged: bool,
	/// How many commits it has of its own.
	pub commits: usize,
	/// How many files in its folder are not committed.
	pub changes: usize,
	/// How many commits the main branch has that it has not.
	pub behind: usize,
}

/// The project as it is now, asked of git once for all its pieces.
#[derive(Debug, Clone)]
pub struct Grounds {
	/// The main checkout.
	pub root: PathBuf,
	/// Its worktrees.
	pub worktrees: Vec<Worktree>,
	/// The tips of its main branch.
	pub main: Vec<String>,
}

/// What the record knows of a branch that is worked on.
struct Work<'a> {
	/// Its name.
	branch: &'a str,
	/// The commit it began at.
	base: &'a str,
	/// The folder it was said to be worked on in.
	worktree: Option<&'a str>,
	/// The last commit of its own that was seen.
	last_commit: Option<&'a str>,
	/// Whether it is a wave's, whose work are merges.
	is_wave: bool,
}

impl Standing {
	/// Where something stands that is finished, by the record alone.
	#[must_use]
	pub fn finished(
		(landed, dropped, last_commit): (
			&Option<Landing>,
			&Option<Dropped>,
			&Option<String>,
		),
	) -> Self {
		let standing = Self {
			stage: Stage::Committed,
			unseen: None,
			worktree: None,
			tip: last_commit.clone(),
			own_tip: None,
			is_merged: landed.is_some(),
			commits: 0,
			changes: 0,
			behind: 0,
		};
		known_as(standing, (landed, dropped))
	}
}

impl Grounds {
	/// Asks git about a project.
	#[must_use]
	pub fn of(project: &str) -> Self {
		let root = PathBuf::from(project);
		Self {
			worktrees: git::worktrees(&root),
			main: git::main_tips(&root),
			root,
		}
	}

	/// The folder in which a branch is worked on: the one that has it checked
	/// out, else the one that was said, unless that has another by now. A job
	/// that names no piece goes by it too, so that it counts where the page says
	/// that the piece is.
	pub(crate) fn worktree(
		&self,
		branch: &str,
		said: Option<&str>,
	) -> Option<PathBuf> {
		let has = self
			.worktrees
			.iter()
			.find(|tree| tree.branch.as_deref() == Some(branch));
		let has_other = |folder: &str| {
			self.worktrees
				.iter()
				.any(|tree| tree.folder == folder && tree.branch.is_some())
		};
		has.map(|tree| PathBuf::from(&tree.folder)).or_else(|| {
			said.filter(|folder| !has_other(folder)).map(PathBuf::from)
		})
	}

	/// Where some work stands.
	fn standing(
		&self,
		work: &Work<'_>,
		is_worked_on: bool,
		now: Moment,
	) -> Standing {
		let worktree = self.worktree(work.branch, work.worktree);
		let branch_tip = git::tip(&self.root, work.branch);
		let is_there = worktree.as_deref().is_none_or(Path::is_dir);
		let unseen = match (&branch_tip, is_there) {
			(None, _) => Some(Unseen::BranchGone),
			(_, false) => Some(Unseen::WorktreeGone),
			_ => None,
		};
		// Once merged, a branch is mostly deleted.
		let tip = branch_tip
			.clone()
			.or_else(|| work.last_commit.map(str::to_owned));
		let commits = tip
			.as_deref()
			.map_or(0, |tip| git::ahead(&self.root, work.base, tip));
		// What cannot be looked at has no changes that anyone could commit.
		let changes = worktree
			.as_deref()
			.filter(|folder| folder.is_dir())
			.and_then(|folder| git::changes(folder).ok())
			.unwrap_or_default();
		let newest = self.main.first().map(String::as_str);
		let behind = tip
			.as_deref()
			.zip(newest)
			.map_or(0, |(tip, main)| git::ahead(&self.root, tip, main));
		let brought = tip.as_deref().filter(|_| commits > 0).and_then(|tip| {
			self.main
				.iter()
				.find_map(|main| git::brought_by(&self.root, tip, main))
		});
		// A branch without work of its own is in the main one from the start,
		// and stays so as it is brought up to date.
		let is_in_main = brought.is_some();
		let merged = brought.filter(|_| {
			work.last_commit.is_some()
				|| tip.as_deref().is_some_and(|tip| {
					let branch = (work.branch, tip);
					git::has_own_work(
						&self.root,
						branch,
						work.base,
						work.is_wave,
					)
				})
		});
		let stage = match &merged {
			// With changes beside it, there is more to come. A file that git
			// does not know may lie there for ever.
			Some(commit) if changes.known == 0 && !is_worked_on => {
				Stage::Landed(Landing {
					at: now,
					commit: commit.clone(),
					is_told: false,
				})
			}
			None if commits > 0
				&& !is_in_main
				&& changes.all() == 0
				&& !is_worked_on =>
			{
				Stage::Committed
			}
			_ => Stage::InDevelopment,
		};
		let own_tip = branch_tip.filter(|tip| {
			commits > 0
				&& !self
					.main
					.iter()
					.any(|main| git::is_in(&self.root, tip, main))
		});
		Standing {
			stage,
			unseen,
			worktree: worktree.filter(|_| is_there),
			tip,
			own_tip,
			is_merged: merged.is_some(),
			commits,
			changes: changes.all(),
			behind,
		}
	}

	/// Where a piece stands. `is_worked_on` says that an agent is at work on
	/// it.
	#[must_use]
	pub fn piece(
		&self,
		piece: &Piece,
		is_worked_on: bool,
		now: Moment,
	) -> Standing {
		let work = Work {
			branch: &piece.branch,
			base: &piece.base,
			worktree: piece.worktree.as_deref(),
			last_commit: piece.last_commit.as_deref(),
			is_wave: false,
		};
		let known = (&piece.landed, &piece.dropped);
		known_as(self.standing(&work, is_worked_on, now), known)
	}

	/// Where a wave stands.
	#[must_use]
	pub fn wave(&self, wave: &Wave, now: Moment) -> Standing {
		let work = Work {
			branch: &wave.branch,
			base: &wave.base,
			worktree: wave.worktree.as_deref(),
			last_commit: wave.last_commit.as_deref(),
			is_wave: true,
		};
		let known = (&wave.landed, &wave.dropped);
		known_as(self.standing(&work, false, now), known)
	}
}

/// Where something stands that may be finished: it stays so, whatever became
/// of its branch.
fn known_as(
	mut standing: Standing,
	(landed, dropped): (&Option<Landing>, &Option<Dropped>),
) -> Standing {
	if let Some(landing) = landed {
		standing.stage = Stage::Landed(landing.clone());
		standing.unseen = None;
	} else if let Some(dropped) = dropped {
		standing.stage = Stage::Dropped(dropped.clone());
		standing.unseen = None;
	}
	standing
}
