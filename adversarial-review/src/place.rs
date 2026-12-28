//! Where the runs of a repository are kept: with each worktree, or, where that
//! is set, all of them in the main checkout. There they outlive the worktree
//! they are of.
//!
//! Every worktree has to come to the same answer. So the setting is read from
//! the person's own file and the main checkout's, and never from what another
//! worktree has checked out.

use std::{
	collections::{BTreeMap, HashSet},
	fs,
	path::{Path, PathBuf},
	sync::{Mutex, PoisonError},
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
pub(crate) fn worktrees(root: &Path) -> Vec<PathBuf> {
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

/// The main checkouts that were found, by the root they are of, each with what
/// that root's `.git` file said then.
type Known = Mutex<BTreeMap<PathBuf, (String, PathBuf)>>;

/// Looks for the main checkout of a linked worktree unless that was found
/// already: several parts of one call ask. The terminal view runs for hours, and
/// meanwhile either may be moved. Git then writes the worktree's `.git` file
/// anew, so what was found counts only as long as that says the same.
fn once(
	known: &Known,
	root: &Path,
	find: impl Fn(&Path) -> Option<PathBuf>,
) -> Option<PathBuf> {
	// In any other checkout that is a folder, and there is little to look for.
	let Ok(says) = fs::read_to_string(root.join(".git")) else {
		return find(root);
	};
	let lock = || known.lock().unwrap_or_else(PoisonError::into_inner);
	if let Some((said, main)) = lock().get(root)
		&& *said == says
		&& main.join(".git").exists()
	{
		return Some(main.clone());
	}
	let main = find(root)?;
	lock().insert(root.to_owned(), (says, main.clone()));
	Some(main)
}

/// What is most likely the main checkout of the repository that has a worktree
/// at `root`. Every call of the program asks, and to start git takes a while on
/// some systems, so that it is one is not looked into.
fn likely_main(root: &Path) -> Option<PathBuf> {
	static KNOWN: Known = Mutex::new(BTreeMap::new());
	once(&KNOWN, root, find_likely_main)
}

/// Does what [`likely_main`] does, each time.
fn find_likely_main(root: &Path) -> Option<PathBuf> {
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
	static KNOWN: Known = Mutex::new(BTreeMap::new());
	once(&KNOWN, root, find_main)
}

/// Does what [`main_of`] does, each time.
fn find_main(root: &Path) -> Option<PathBuf> {
	let likely = likely_main(root)?;
	// A bare repository may be kept in a folder named `.git` too.
	let is_it = likely == stored(root)
		|| git::root(&likely).ok().flatten().as_ref() == Some(&likely);
	is_it.then_some(likely)
}

/// What is set for the repository with this main checkout, and the file that
/// says so; `None` for the default.
///
/// # Errors
/// That it is none of [`WORDS`].
pub(crate) fn word(
	main: &Path,
	home: Option<&Path>,
) -> Result<(&'static str, Option<PathBuf>), String> {
	let set = config::text(main, home, "runs", "place");
	let file = set.file;
	let set = set.by_project.or(set.by_person);
	let Some(set) = set else {
		return Ok((WORDS[0], None));
	};
	let known = WORDS.into_iter().find(|word| **word == *set);
	known.map(|word| (word, file)).ok_or_else(|| {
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
		let set = word(likely.as_deref().unwrap_or(&root), home)?.0;
		// Where the worktree's own files say otherwise they count only if there
		// is no main checkout, and else it need not be looked into.
		let is_as_shipped = set == WORDS[0];
		if is_as_shipped && word(&root, home).is_ok_and(|own| own.0 == set) {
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

	/// Adds the folders of all worktrees, also where each keeps its own.
	pub(crate) fn span(&mut self) {
		for tree in self.every() {
			let folder = tree.join(FOLDER);
			// One that is a link would be another project's.
			if !folder.is_symlink() && !self.folders.contains(&folder) {
				self.folders.push(folder);
			}
		}
	}

	/// Every worktree of the repository, also where each keeps its own.
	pub(crate) fn every(&self) -> Vec<PathBuf> {
		if self.worktrees.is_empty() {
			worktrees(&self.root)
		} else {
			self.worktrees.clone()
		}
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

#[cfg(test)]
mod tests {
	use super::*;

	/// The terminal view runs on while a person moves the main checkout.
	#[test]
	fn a_main_checkout_that_moved_is_found_again() {
		let held = tempfile::tempdir().expect("a folder can be made");
		let held = stored(held.path());
		let git = |folder: &Path, asked: &[&str]| {
			let who =
				["-c", "user.name=t", "-c", "user.email=t@example.invalid"];
			let ran = git::run(folder, &[&who, asked].concat());
			assert!(ran.expect("git runs").status.success(), "{asked:?}");
		};
		let (main, linked) = (held.join("m"), held.join("w"));
		fs::create_dir(&main).expect("it is made");
		git(&main, &["init", "-q", "--template="]);
		git(&main, &["commit", "-q", "--allow-empty", "-m", "x"]);
		let name = linked.to_str().expect("a text");
		git(&main, &["worktree", "add", "-q", name, "-b", "w"]);
		assert_eq!(main_of(&linked), Some(main.clone()));
		let moved = held.join("m2");
		fs::rename(&main, &moved).expect("it moves");
		git(&moved, &["worktree", "repair", name]);
		assert_eq!(main_of(&linked), Some(moved));
	}
}
