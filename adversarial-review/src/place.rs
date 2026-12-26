//! Where the runs of a repository are kept: with each worktree, or, where that
//! is set, all of them in the main checkout. There they outlive the worktree
//! they are of.
//!
//! Every worktree has to come to the same answer. So the setting is read from
//! the person's own file and the main checkout's, and never from what another
//! worktree has checked out.

use std::{
	collections::HashSet,
	fs,
	path::{Path, PathBuf},
};

use crate::{
	config, git,
	path::{as_stored, plain, real, told},
	run::{Facts, facts},
	runs::FOLDER,
};

/// The words the setting may have, that which is shipped first.
pub(crate) const WORDS: [&str; 2] = ["worktree", "main"];

/// Why every worktree of some repositories keeps its own whatever is set.
const NO_MAIN: &str = "This repository has no main checkout, so its reviews are \
	kept with each worktree, though [runs].place is main.";

/// Where the runs are of the project that somebody is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
	/// The project's root: the worktree they are in.
	pub root: PathBuf,
	/// The folder that new runs go to.
	pub out: PathBuf,
	/// Every folder that may have some, that one first.
	pub folders: Vec<PathBuf>,
	/// The worktrees there are, the main checkout first; empty where each
	/// keeps its own.
	pub worktrees: Vec<PathBuf>,
	/// What whoever starts a review is to be told of it; mostly nothing.
	pub note: &'static str,
}

/// Where a run's files lie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reviewed {
	/// The folder that its findings' paths start from.
	pub root: PathBuf,
	/// Whether the worktree it is of is there no more, and that is the main
	/// checkout in its place.
	pub is_gone: bool,
}

/// A folder as all others here are spelled.
fn stored(folder: &Path) -> PathBuf {
	as_stored(&real(&plain(folder)))
}

/// The worktrees of the repository that a folder is in, without those that were
/// deleted. The first is the main checkout, if there is one.
fn worktrees(root: &Path) -> Vec<PathBuf> {
	let asked = ["worktree", "list", "--porcelain"];
	let listed = git::output(root, &asked).unwrap_or_default();
	let listed = String::from_utf8_lossy(&listed).replace('\r', "");
	let entries = listed.split("\n\n").filter_map(|entry| {
		let mut lines = entry.trim_start().lines();
		let path = Path::new(lines.next()?.strip_prefix("worktree ")?);
		// Its own folder, which has no files to review.
		let is_bare = lines.any(|line| line == "bare");
		// So is what git names for a submodule, and that has no `.git` in it.
		(!is_bare && path.join(".git").exists()).then(|| stored(path))
	});
	entries.collect()
}

/// The folder that git keeps a repository in, which all its worktrees share.
fn common_of(root: &Path) -> Option<PathBuf> {
	// A worktree has a file there, as has a submodule.
	let own = root.join(".git");
	if own.is_dir() {
		return Some(real(&own));
	}
	let found = git::output(root, &["rev-parse", "--git-common-dir"]).ok()?;
	let found = String::from_utf8_lossy(&found);
	Some(real(&root.join(found.trim_end_matches(['\r', '\n']))))
}

/// Whether a folder is a worktree of the repository that git keeps in
/// `common`, by the file that each has. So one that was moved by hand is known,
/// which git lists where it was.
fn is_of(folder: &Path, common: &Path) -> bool {
	// Only to look at `//server/x` would tell that computer who asks.
	if !folder.is_absolute() || told(folder).starts_with("//") {
		return false;
	}
	let Ok(text) = fs::read_to_string(folder.join(".git")) else {
		return false;
	};
	let kept = text.trim_end().strip_prefix("gitdir: ");
	// `<common>/worktrees/<name>`
	let kept = kept.map(|kept| real(&folder.join(kept)));
	kept.is_some_and(|kept| {
		kept.is_dir()
			&& kept.parent().is_some_and(|all| all.ends_with("worktrees"))
			&& kept.ancestors().nth(2) == Some(common)
	})
}

/// What is most likely the main checkout of the repository that has a worktree
/// at `root`. Every call of the program asks, and to start git takes a while on
/// some systems, so that it is one is not looked into.
fn likely_main(root: &Path) -> Option<PathBuf> {
	if root.join(".git").is_dir() {
		return Some(stored(root));
	}
	let asked = ["rev-parse", "--git-dir", "--git-common-dir"];
	let found = git::output(root, &asked).ok()?;
	let found = String::from_utf8_lossy(&found);
	let mut found = found.lines().map(|line| real(&root.join(line)));
	let (own, common) = (found.next()?, found.next()?);
	if own == common {
		return Some(stored(root));
	}
	let above = common.parent()?;
	(common.ends_with(".git") && above.join(".git").is_dir())
		.then(|| stored(above))
}

/// The main checkout of the repository that has a worktree at `root`; `None`
/// where there is none, and outside of any repository.
pub(crate) fn main_of(root: &Path) -> Option<PathBuf> {
	let likely = likely_main(root)?;
	// A bare repository may be kept in a folder named `.git` too.
	let is_it = likely == stored(root)
		|| git::root(&likely).ok().flatten().as_ref() == Some(&likely);
	is_it.then_some(likely)
}

/// What is set for the repository with this main checkout.
///
/// # Errors
/// That it is none of [`WORDS`].
pub(crate) fn word(
	main: &Path,
	home: Option<&Path>,
) -> Result<&'static str, String> {
	let set = config::text(main, home, "runs", "place");
	let set = set.by_project.or(set.by_person);
	let Some(set) = set else {
		return Ok(WORDS[0]);
	};
	let known = WORDS.into_iter().find(|word| **word == *set);
	known.ok_or_else(|| {
		format!("runs.place must be {}, not '{set}'", WORDS.join(" or "))
	})
}

impl Place {
	/// That of a project that keeps its own.
	#[must_use]
	pub fn own(root: PathBuf) -> Self {
		let out = root.join(FOLDER);
		Self {
			folders: vec![out.clone()],
			out,
			root,
			worktrees: Vec::new(),
			note: "",
		}
	}

	/// Finds it for the project that a folder is in: its repository, or without
	/// one the folder itself.
	///
	/// # Errors
	/// That the setting is wrong.
	pub fn of(folder: &Path, home: Option<&Path>) -> Result<Self, String> {
		let Some(root) = git::root(folder).ok().flatten() else {
			return Ok(Self::own(folder.to_owned()));
		};
		let likely = likely_main(&root);
		let set = word(likely.as_deref().unwrap_or(&root), home)?;
		// Where the worktree's own files say otherwise they count only if there
		// is no main checkout, and else it need not be looked into.
		let is_as_shipped = set == WORDS[0];
		if is_as_shipped && word(&root, home).is_ok_and(|own| own == set) {
			return Ok(Self::own(root));
		}
		let main = main_of(&root);
		if main.is_some() && is_as_shipped {
			return Ok(Self::own(root));
		}
		let Some(main) = main else {
			return Ok(Self {
				note: NO_MAIN,
				..Self::own(root)
			});
		};
		// The main checkout is not listed where its own git folder lies apart,
		// nor is a worktree that was moved without telling git.
		let mut all = vec![main.clone()];
		for one in worktrees(&root).into_iter().chain([root.clone()]) {
			if !all.contains(&one) {
				all.push(one);
			}
		}
		let out = main.join(FOLDER);
		let mut folders = vec![out.clone()];
		// One that is a link would be another project's.
		folders.extend(all.iter().skip(1).filter_map(|one| {
			let folder = one.join(FOLDER);
			(folder.is_dir() && !folder.is_symlink()).then_some(folder)
		}));
		Ok(Self {
			root,
			out,
			folders,
			worktrees: all,
			note: "",
		})
	}

	/// The worktrees there are, with those that were moved without telling git
	/// and that a run names. Where each keeps its own there are none, unless a
	/// run names one, from when that was set otherwise.
	#[must_use]
	pub fn known(&self) -> Vec<PathBuf> {
		let entries =
			self.folders.iter().filter_map(|out| fs::read_dir(out).ok());
		let named = entries.flatten().flatten().filter_map(|entry| {
			let text =
				fs::read_to_string(entry.path().join("run.json")).ok()?;
			let facts = facts(&text).ok()?;
			(!facts.worktree.is_empty()).then(|| facts.worktree.into())
		});
		let named: HashSet<PathBuf> = named.collect();
		let mut all = self.worktrees.clone();
		if named.is_empty() {
			return all;
		}
		if all.is_empty() {
			all = worktrees(&self.root);
		}
		let common = common_of(&self.root);
		for one in named {
			let is_known = all.iter().any(|known| told(known) == told(&one));
			if !is_known && common.as_ref().is_some_and(|it| is_of(&one, it)) {
				all.push(stored(&one));
			}
		}
		all
	}

	/// Whether the worktrees share one.
	#[must_use]
	pub fn is_shared(&self) -> bool {
		!self.worktrees.is_empty()
	}

	/// The worktree that a run beginning here is of, where it lies elsewhere.
	pub(crate) fn elsewhere(&self) -> Option<String> {
		(self.out != self.root.join(FOLDER)).then(|| told(&self.root))
	}
}

/// What was reviewed in a run. Its `run.json` may come from anybody, so the
/// worktree it names counts only if git knows it as one of this repository.
#[must_use]
pub fn reviewed(run: &Path, facts: &Facts) -> Reviewed {
	// `.adversarial-review/<run>` lies at the root.
	let above = run.ancestors().nth(2).unwrap_or(run).to_owned();
	if facts.worktree.is_empty() {
		return Reviewed {
			root: above,
			is_gone: false,
		};
	}
	let named = PathBuf::from(&facts.worktree);
	let mut all = worktrees(&above).into_iter();
	let found = all.find(|one| told(one) == facts.worktree).or_else(|| {
		let common = common_of(&above)?;
		is_of(&named, &common).then(|| stored(&named))
	});
	Reviewed {
		is_gone: found.is_none(),
		root: found.unwrap_or(above),
	}
}
