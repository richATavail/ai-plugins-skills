//! The project's files and folders, to pick from for a new review. Each row
//! says what the review will do with it, by the rules of
//! [`target::measure`](crate::target::measure).

use std::{
	cmp::Reverse,
	collections::{BTreeMap, HashMap, HashSet},
	fs,
	path::Path,
};

use crate::{
	config::Settings,
	git,
	handoff::Mark,
	path::{above, name, real, text_of},
	runs::FOLDER,
	target,
};

/// Folders no one would review, which a review passes over too.
const NEVER_SHOWN: [&str; 2] = [".git", FOLDER];

/// How many of a folder's entries are shown.
const MOST: usize = 500;

/// A file or folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
	/// Its path from the root; empty for the root itself.
	pub(crate) path: String,
	/// Whether it is a folder.
	pub(crate) is_folder: bool,
	/// Why it may not go along, for the person; empty for most.
	pub(crate) note: String,
	/// Whether it is likely build output, or a repository of its own, and is
	/// picked only by itself.
	is_aside: bool,
	/// Whether git ignores it.
	is_ignored: bool,
	/// Whether it cannot be reviewed.
	is_fixed: bool,
}

impl Entry {
	/// The root.
	const fn root() -> Self {
		Self {
			path: String::new(),
			is_folder: true,
			note: String::new(),
			is_aside: false,
			is_ignored: false,
			is_fixed: false,
		}
	}

	/// Whether a pick of a folder above leaves this out. `is_by_git` says
	/// whether git tells what is in that pick: it passes over what it ignores,
	/// and knows which hidden folders belong to a project. Else the disk does,
	/// where everything counts but hidden folders.
	fn stops_pick(&self, is_by_git: bool) -> bool {
		let is_hidden = self.is_folder && name(&self.path).starts_with('.');
		self.is_aside
			|| self.is_fixed
			|| if is_by_git {
				self.is_ignored
			} else {
				is_hidden
			}
	}
}

/// A row of the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Branch {
	/// What it is of.
	pub(crate) entry: Entry,
	/// How deep it lies; 0 for the root.
	pub(crate) depth: usize,
	/// Whether what is in it is shown.
	pub(crate) is_open: bool,
	/// What the person said of it.
	pub(crate) own: Option<Mark>,
	/// What holds for it.
	pub(crate) mark: Option<Mark>,
}

/// What a folder holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Listing {
	/// Its entries, folders first.
	entries: Vec<Entry>,
	/// The names of all of them.
	names: HashSet<String>,
	/// What is wrong with it, or that there is more; empty for most.
	trouble: String,
}

/// The tree, as far as it was opened, and what the person said of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Tree {
	/// Whether the root is a repository.
	pub(crate) is_git: bool,
	/// What was picked and left out, by path.
	pub(crate) marks: BTreeMap<String, Mark>,
	/// The folders that are open.
	open: HashSet<String>,
	/// What they hold, once it was read.
	listed: HashMap<String, Listing>,
	/// For each path that was picked, whether git tells what is in it. It does
	/// not for one that it ignores, nor where all it knows of is ignored.
	by_git: HashMap<String, bool>,
}

impl Tree {
	/// The next folder that is open and yet to be read.
	pub(crate) fn wanted(&self) -> Option<String> {
		let is_new = |folder: &&str| !self.listed.contains_key(*folder);
		let open = self.open.iter().map(String::as_str);
		std::iter::once("").chain(open).find(is_new).map(Into::into)
	}

	/// Takes what a folder holds. What was said of names that are not there
	/// any more is forgotten.
	pub(crate) fn take(&mut self, folder: String, listing: Listing) {
		if listing.trouble.is_empty() {
			self.marks.retain(|path, _| {
				let rest = if folder.is_empty() {
					Some(&**path).filter(|path| !path.is_empty())
				} else {
					path.strip_prefix(&*folder)
						.and_then(|rest| rest.strip_prefix('/'))
				};
				rest.is_none_or(|rest| {
					let first = rest.split('/').next().unwrap_or_default();
					listing.names.contains(first)
				})
			});
		}
		self.listed.insert(folder, listing);
	}

	/// Has all of it be read again.
	pub(crate) fn forget_files(&mut self) {
		self.listed.clear();
		self.by_git.clear();
	}

	/// Asks git about what was picked and is not known yet. Returns whether
	/// there was any.
	pub(crate) fn ask_git(&mut self, root: &Path) -> bool {
		let picks = self.marks.iter();
		let picks = picks.filter(|(_, mark)| **mark == Mark::Picked);
		let new: Vec<String> = picks
			.map(|(path, _)| path.clone())
			.filter(|path| !self.by_git.contains_key(path))
			.collect();
		for path in &new {
			let is_known = self.is_git && target::is_by_git(root, path);
			self.by_git.insert(path.clone(), is_known);
		}
		!new.is_empty()
	}

	/// Moves the mark on a path on: none, picked, left out, none. Refuses what
	/// cannot be reviewed.
	pub(crate) fn mark(&mut self, entry: &Entry) -> Result<(), String> {
		if entry.is_fixed {
			return Err(format!("It cannot be reviewed: {}.", entry.note));
		}
		match self.marks.remove(&entry.path) {
			None => self.marks.insert(entry.path.clone(), Mark::Picked),
			Some(Mark::Picked) => {
				self.marks.insert(entry.path.clone(), Mark::Excluded)
			}
			Some(Mark::Excluded) => None,
		};
		Ok(())
	}

	/// Opens a folder, or closes it.
	pub(crate) fn open(&mut self, folder: &str, is_open: bool) {
		if is_open {
			self.open.insert(folder.to_owned());
		} else {
			self.open.remove(folder);
		}
	}

	/// The mark in force on a path: its own, else that of the nearest folder
	/// above it.
	fn nearest(&self, path: &str) -> Option<Mark> {
		crate::path::upwards(path)
			.find_map(|step| self.marks.get(step).copied())
	}

	/// What the person picked, and what they left out of that. What was left
	/// out of nothing is not named.
	pub(crate) fn chosen(&self) -> BTreeMap<String, Mark> {
		let is_said = |(path, mark): &(&String, &Mark)| {
			**mark == Mark::Picked
				|| (!path.is_empty()
					&& self.nearest(above(path)) == Some(Mark::Picked))
		};
		let marks = self.marks.iter().filter(is_said);
		marks.map(|(path, mark)| (path.clone(), *mark)).collect()
	}

	/// The rows from top to bottom, the root first, which is always open.
	pub(crate) fn rows(&self) -> Vec<Branch> {
		let mut rows = Vec::new();
		self.add(Entry::root(), 0, None, self.is_git, &mut rows);
		rows
	}

	/// Adds an entry's row, and those of what is in it when it is open.
	fn add(
		&self,
		entry: Entry,
		depth: usize,
		inherited: Option<Mark>,
		is_by_git: bool,
		rows: &mut Vec<Branch>,
	) {
		let is_open =
			depth == 0 || (entry.is_folder && self.open.contains(&entry.path));
		let own = self.marks.get(&entry.path).copied();
		let is_stopped =
			inherited == Some(Mark::Picked) && entry.stops_pick(is_by_git);
		let mark = own.or(inherited.filter(|_| !is_stopped));
		let is_by_git = if own == Some(Mark::Picked) {
			self.by_git.get(&entry.path).copied().unwrap_or(self.is_git)
		} else {
			is_by_git
		};
		let listing = self.listed.get(&entry.path).filter(|_| is_open);
		let mut shown = entry.clone();
		if let Some(trouble) = listing.map(|one| &one.trouble)
			&& !trouble.is_empty()
		{
			if !shown.note.is_empty() {
				shown.note.push_str("; ");
			}
			shown.note.push_str(trouble);
		}
		rows.push(Branch {
			entry: shown,
			depth,
			is_open,
			own,
			mark,
		});
		for child in listing.map_or(&[][..], |one| &one.entries) {
			self.add(child.clone(), depth + 1, mark, is_by_git, rows);
		}
	}
}

/// What a link leads to, as far as a review goes.
fn link(root: &Path, link: &Path) -> &'static str {
	// One that leads nowhere has nothing in the project to review.
	let Ok(to) = link.canonicalize() else {
		return "link outside the project";
	};
	if !real(&to).starts_with(real(root)) {
		"link outside the project"
	} else if to.is_dir() {
		"link to a folder"
	} else {
		"link"
	}
}

/// Reads one folder of a project. One that cannot be read says so in its row,
/// and the rest of the tree still works.
pub(crate) fn list(
	root: &Path,
	folder: &str,
	is_git: bool,
	settings: &Settings,
) -> Listing {
	let at = root.join(folder);
	let Ok(entries) = fs::read_dir(&at) else {
		return Listing {
			trouble: "cannot be read".to_owned(),
			..Listing::default()
		};
	};
	let within = |name: &str| {
		if folder.is_empty() {
			name.to_owned()
		} else {
			format!("{folder}/{name}")
		}
	};
	let entries = entries.flatten();
	let mut found: Vec<(String, bool, bool)> = entries
		.map(|entry| {
			let kind = entry.file_type();
			let is_folder = kind.as_ref().is_ok_and(|kind| kind.is_dir());
			let is_link = kind.is_ok_and(|kind| kind.is_symlink());
			(text_of(&entry.file_name()), is_folder, is_link)
		})
		.filter(|(name, ..)| !NEVER_SHOWN.contains(&&**name))
		.collect();
	let names = found.iter().map(|(name, ..)| name.clone()).collect();
	found.sort_by_cached_key(|(name, is_folder, _)| {
		(Reverse(*is_folder), name.to_lowercase(), name.clone())
	});
	let more = found.len().saturating_sub(MOST);
	found.truncate(MOST);
	let paths: Vec<String> =
		found.iter().map(|(name, ..)| within(name)).collect();
	let ignored = if is_git {
		git::ignored(root, &paths)
	} else {
		HashSet::new()
	};
	let entry = |((name, is_folder, is_link), path): (_, String)| {
		let name: String = name;
		let mut notes = Vec::new();
		let is_build = is_folder && settings.build_folders.contains(&name);
		if is_build {
			notes.push("build output or dependencies?");
		}
		let is_ignored = ignored.contains(&path);
		if is_ignored {
			notes.push("git ignores it");
		}
		let is_other =
			is_git && is_folder && at.join(&name).join(".git").exists();
		if is_other {
			notes.push("a repository of its own");
		}
		let link = if is_link {
			link(root, &at.join(&name))
		} else {
			""
		};
		if is_link {
			notes.push(link);
		}
		let is_left_out = target::is_ignored(settings, &path);
		if is_left_out {
			notes.push("left out by your settings");
		}
		Entry {
			path,
			is_folder,
			note: notes.join("; "),
			is_aside: is_build || is_other,
			is_ignored,
			is_fixed: is_left_out || (is_link && link != "link"),
		}
	};
	Listing {
		entries: found.into_iter().zip(paths).map(entry).collect(),
		names,
		trouble: if more == 0 {
			String::new()
		} else {
			format!("{more} more not shown")
		},
	}
}

#[cfg(test)]
mod tests {
	use std::process::Command;

	use super::*;
	use crate::target::{Selection, measure};

	/// Writes files, and makes the folder a repository if it is to be one.
	fn project(is_git: bool) -> tempfile::TempDir {
		let held = tempfile::tempdir().expect("a folder can be made");
		let root = held.path();
		for path in [
			"README.md",
			"src/a.rs",
			"src/b/c.rs",
			"src/build/out.js",
			"src/secret.env",
			".github/ci.yml",
			"src/.hidden/x",
			"cache/one",
			"cache/.deep/two",
			"cache/node_modules/three",
			"node_modules/x/index.js",
			"docs/left/out.md",
			"docs/in.md",
			"other/d.rs",
			"other/.github/ci.yml",
			"secrets/a.env",
			"secrets/b.env",
			"gen/keep.txt",
			"gen/out.js",
		] {
			let path = root.join(path);
			fs::create_dir_all(path.parent().expect("it is in a folder"))
				.expect("a folder can be made");
			fs::write(path, "text\n").expect("it is written");
		}
		fs::create_dir_all(root.join(".claude")).expect("it is made");
		fs::write(
			root.join(".claude/adversarial-review.toml"),
			"[ignore]\npaths = [\"docs/left\"]\n",
		)
		.expect("it is written");
		if is_git {
			fs::write(
				root.join(".gitignore"),
				"cache\nnode_modules\ngen\n*.env\n",
			)
			.expect("it is written");
			for at in [root.to_owned(), root.join("other")] {
				let ran = Command::new("git")
					.args(["init", "-q"])
					.current_dir(at)
					.status();
				assert!(ran.expect("git runs").success());
			}
			let ran = Command::new("git")
				.args(["add", "-f", "gen/keep.txt"])
				.current_dir(root)
				.status();
			assert!(ran.expect("git runs").success());
		}
		held
	}

	/// The tree of a project with every folder open.
	fn whole(root: &Path, is_git: bool, marks: &[(&str, Mark)]) -> Tree {
		let settings = Settings::read(root, None).expect("they are good");
		let mut tree = Tree {
			is_git,
			..Tree::default()
		};
		while let Some(folder) = tree.wanted() {
			let listing = list(root, &folder, is_git, &settings);
			tree.take(folder, listing);
			for row in tree.rows() {
				if row.entry.is_folder && row.depth > 0 {
					tree.open(&row.entry.path, true);
				}
			}
		}
		let marks = marks.iter().map(|(path, mark)| ((*path).into(), *mark));
		tree.marks = marks.collect();
		tree.ask_git(root);
		tree
	}

	/// A row that says it is picked and is then not read would leave a gap
	/// that nobody is told of.
	#[test]
	fn a_row_says_what_will_be_read() {
		use Mark::{Excluded, Picked};
		for is_git in [true, false] {
			let held = project(is_git);
			let root = &crate::path::real(held.path());
			let sets: [&[(&str, Mark)]; 18] = [
				&[("", Picked)],
				&[("src", Picked)],
				&[("src", Picked), ("src/b", Excluded)],
				&[("src", Picked), ("src/b", Excluded), ("src/b/c.rs", Picked)],
				&[("src", Picked), ("src/build", Picked)],
				&[("", Picked), ("node_modules", Picked)],
				&[("cache", Picked)],
				&[("", Picked), ("cache", Picked), ("cache/.deep", Picked)],
				&[("src/secret.env", Picked)],
				&[("", Picked), ("other", Picked), ("docs", Excluded)],
				&[("src/.hidden", Picked), ("src", Picked)],
				&[("secrets", Picked)],
				&[("secrets", Picked), ("src", Picked)],
				&[("node_modules", Picked)],
				&[("gen", Picked)],
				&[("", Picked), ("gen", Picked)],
				&[("src", Picked), ("other", Picked)],
				&[("cache", Picked), ("cache/node_modules", Picked)],
			];
			for marks in sets {
				let tree = whole(root, is_git, marks);
				let said: Vec<String> = tree
					.rows()
					.into_iter()
					.filter(|row| !row.entry.is_folder)
					.filter(|row| row.mark == Some(Picked))
					.map(|row| row.entry.path)
					.collect();
				let of = |wanted| {
					let chosen = tree.chosen().into_iter();
					let chosen = chosen.filter(|(_, mark)| *mark == wanted);
					chosen
						.map(|(path, _)| crate::path::or_dot(&path).to_owned())
						.collect()
				};
				let selection = Selection {
					cwd: root.clone(),
					paths: of(Picked),
					excludes: of(Excluded),
					..Selection::default()
				};
				let read = measure(&selection, None).map_or_else(
					|_| Vec::new(),
					|found| {
						found.files.into_iter().map(|one| one.path).collect()
					},
				);
				let sorted = |mut all: Vec<String>| {
					all.sort();
					all
				};
				assert_eq!(sorted(said), sorted(read), "{is_git} {marks:?}");
			}
		}
	}

	/// The person goes through picked, left out and neither.
	#[test]
	fn a_mark_goes_round() {
		let held = project(false);
		let mut tree = whole(held.path(), false, &[]);
		let rows = tree.rows();
		let entry = |path: &str| {
			let row = rows.iter().find(|row| row.entry.path == path);
			row.expect("it is there").entry.clone()
		};
		let src = entry("src");
		for mark in [Some(Mark::Picked), Some(Mark::Excluded), None] {
			tree.mark(&src).expect("it can be picked");
			assert_eq!(tree.marks.get("src").copied(), mark);
		}
		tree.mark(&entry("docs/in.md")).expect("it can be picked");
		tree.mark(&entry("docs/in.md")).expect("it can be left out");
		assert_eq!(tree.chosen(), BTreeMap::new());
		let why = tree.mark(&entry("docs/left")).expect_err("it is left out");
		assert!(why.contains("your settings"), "{why}");
	}

	/// A link may lead anywhere.
	#[cfg(unix)]
	#[test]
	fn a_link_says_where_it_leads() {
		use std::os::unix::fs::symlink;
		let held = project(false);
		let root = held.path();
		for (to, name) in [
			("src/a.rs", "l1"),
			("src", "l2"),
			("/usr", "l3"),
			("nowhere", "l4"),
		] {
			symlink(root.join(to), root.join(name)).expect("it is made");
		}
		let tree = whole(root, false, &[("", Mark::Picked)]);
		let row = |path: &str| {
			let mut rows = tree.rows().into_iter();
			rows.find(|row| row.entry.path == path)
				.expect("it is there")
		};
		assert_eq!(row("l1").mark, Some(Mark::Picked));
		for (path, note) in [
			("l2", "link to a folder"),
			("l3", "link outside the project"),
			("l4", "link outside the project"),
		] {
			assert_eq!((row(path).mark, &*row(path).entry.note), (None, note));
		}
	}

	/// What is gone cannot be reviewed; a folder that cannot be read may only
	/// be so for a moment.
	#[test]
	fn marks_on_what_is_gone_are_forgotten() {
		let held = project(false);
		let root = held.path();
		let marks = [("src/b", Mark::Picked), ("other", Mark::Picked)];
		let mut tree = whole(root, false, &marks);
		fs::remove_dir_all(root.join("src/b")).expect("it goes");
		tree.forget_files();
		let settings = Settings::read(root, None).expect("they are good");
		while let Some(folder) = tree.wanted() {
			let listing = list(root, &folder, false, &settings);
			tree.take(folder, listing);
		}
		let left: Vec<&String> = tree.marks.keys().collect();
		assert_eq!(left, ["other"]);
		let rows = tree.rows();
		let gone = rows.iter().find(|row| row.entry.path == "src/b");
		assert_eq!(gone, None);
	}

	/// A folder of thousands would hide all the others.
	#[test]
	fn a_large_folder_is_cut() {
		let held = tempfile::tempdir().expect("a folder can be made");
		for at in 0..MOST + 3 {
			fs::write(held.path().join(format!("f{at}")), "").expect("written");
		}
		let tree = whole(held.path(), false, &[]);
		let rows = tree.rows();
		assert_eq!(rows.len(), MOST + 1);
		assert_eq!(rows[0].entry.note, "3 more not shown");
	}
}
