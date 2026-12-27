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
	/// The last commit of its branch.
	pub tip: Option<String>,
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
	/// out, else the one that was said.
	fn worktree(&self, branch: &str, said: Option<&str>) -> Option<PathBuf> {
		let has = self
			.worktrees
			.iter()
			.find(|tree| tree.branch.as_deref() == Some(branch));
		has.map(|tree| PathBuf::from(&tree.folder))
			.or_else(|| said.map(PathBuf::from))
	}

	/// Where work on `branch` stands that began at `base`.
	fn standing(
		&self,
		(branch, base): (&str, &str),
		said_worktree: Option<&str>,
		is_worked_on: bool,
		now: Moment,
	) -> Standing {
		let worktree = self.worktree(branch, said_worktree);
		let tip = git::tip(&self.root, branch);
		let is_there = worktree.as_deref().is_none_or(Path::is_dir);
		let unseen = match (&tip, is_there) {
			(None, _) => Some(Unseen::BranchGone),
			(_, false) => Some(Unseen::WorktreeGone),
			_ => None,
		};
		let commits = tip
			.as_deref()
			.map_or(0, |tip| git::ahead(&self.root, base, tip));
		// What cannot be looked at has no changes that anyone could commit.
		let changes = worktree
			.as_deref()
			.filter(|folder| folder.is_dir())
			.and_then(|folder| git::changes(folder).ok())
			.unwrap_or(0);
		let newest = self.main.first().map(String::as_str);
		let behind = tip
			.as_deref()
			.zip(newest)
			.map_or(0, |(tip, main)| git::ahead(&self.root, tip, main));
		let landing = tip.as_deref().filter(|_| commits > 0).and_then(|tip| {
			self.main
				.iter()
				.find_map(|main| git::brought_by(&self.root, tip, main))
		});
		let stage = match landing {
			// With changes beside it, there is more to come.
			Some(commit) if changes == 0 && !is_worked_on => {
				Stage::Landed(Landing {
					at: now,
					commit,
					is_told: false,
				})
			}
			_ if commits > 0 && changes == 0 && !is_worked_on => {
				Stage::Committed
			}
			_ => Stage::InDevelopment,
		};
		Standing {
			stage,
			unseen,
			worktree: worktree.filter(|_| is_there),
			tip,
			commits,
			changes,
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
		self.known(
			(&piece.landed, &piece.dropped),
			(&piece.branch, &piece.base),
			piece.worktree.as_deref(),
			is_worked_on,
			now,
		)
	}

	/// Where a wave stands.
	#[must_use]
	pub fn wave(&self, wave: &Wave, now: Moment) -> Standing {
		self.known(
			(&wave.landed, &wave.dropped),
			(&wave.branch, &wave.base),
			wave.worktree.as_deref(),
			false,
			now,
		)
	}

	/// Where something stands that may be finished: it stays so, whatever
	/// became of its branch.
	fn known(
		&self,
		(landed, dropped): (&Option<Landing>, &Option<Dropped>),
		branch: (&str, &str),
		said_worktree: Option<&str>,
		is_worked_on: bool,
		now: Moment,
	) -> Standing {
		let mut standing =
			self.standing(branch, said_worktree, is_worked_on, now);
		if let Some(landing) = landed {
			standing.stage = Stage::Landed(landing.clone());
			standing.unseen = None;
		} else if let Some(dropped) = dropped {
			standing.stage = Stage::Dropped(dropped.clone());
			standing.unseen = None;
		}
		standing
	}
}
