//! An exact state to review: what is staged, a commit, a tree or a patch,
//! against a base, and the copy of it that its reviewer reads.
//!
//! The person's index, files, branches and hooks are left alone: git's own
//! index commands work on an index of this program's. New objects, such as the
//! tree of what is staged, do go to the repository's store, as with a stash.
//!
//! The copies lie in one folder of the person's, each beside a mark that names
//! its run. A copy is found by its mark and never by what the run says, since a
//! run's files may come from anybody, and only what has a mark is removed.

use std::{
	collections::{BTreeMap, HashSet},
	fs, io,
	path::{Component, Path, PathBuf},
	process,
	sync::atomic::{AtomicU64, Ordering},
	time::{Duration, SystemTime},
};

use serde_json::Value;

use crate::{
	disk::{Removed, Sum, sum_of},
	git,
	json::{self, Object},
	path::{real, shown, text, told},
	place::reviewed,
	run::{Exact, facts},
	runs::hold_if_free,
	time::compact,
};

/// Where the copies go, from the person's own folder.
const COPIES: [&str; 2] = [".cache", "adversarial-review"];

/// The file beside a copy that names its run; empty until there is one.
const MARK: &str = "run.txt";

/// The index that git is given in place of the person's.
const INDEX: &str = "index";

/// How long a start may take. A mark that names no run after that is of one
/// that was cut off.
const START_MOST: Duration = Duration::from_secs(24 * 60 * 60);

/// How many files that differ are named.
const NAMED: usize = 20;

/// What somebody wants reviewed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Named {
	/// What is staged in the worktree.
	Staged,
	/// A commit.
	Commit(String),
	/// A tree.
	Tree(String),
	/// The base with this file applied.
	Patch(PathBuf),
}

impl Named {
	/// What kind it is, and the name that was given.
	fn told(&self) -> (&'static str, String) {
		match self {
			Self::Staged => ("staged", String::new()),
			Self::Commit(name) => ("commit", name.clone()),
			Self::Tree(name) => ("tree", name.clone()),
			Self::Patch(path) => ("patch", told(path)),
		}
	}
}

/// A state, and what it is compared with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
	/// The state.
	pub named: Named,
	/// A commit or a tree; `None` for what is usual for the kind.
	pub base: Option<String>,
	/// The only file or folder whose changes count, from the root.
	pub unit: Option<String>,
	/// The dimensions of a deep review; empty for a base review.
	pub dimensions: Vec<String>,
	/// The tree to compare with whatever the base is, for a second look.
	pub since: Option<String>,
}

/// The id of what a name stands for, taken as a `kind`; `None` where it
/// stands for nothing of it.
fn id(root: &Path, name: &str, kind: &str) -> Option<String> {
	let name = format!("{name}^{{{kind}}}");
	let asked = ["rev-parse", "--verify", "-q", "--end-of-options", &name];
	let ran = git::run(root, &asked).ok()?;
	let id = String::from_utf8_lossy(&ran.stdout).trim().to_owned();
	(ran.status.success() && !id.is_empty()).then_some(id)
}

/// The commit that a name stands for, or else the tree.
fn base_id(root: &Path, name: &str) -> Result<String, String> {
	id(root, name, "commit")
		.or_else(|| id(root, name, "tree"))
		.ok_or_else(|| format!("there is no commit or tree {name}"))
}

/// What a commit is compared with when nothing is named: its first parent, or
/// for a first commit the tree of nothing.
fn parent(root: &Path, commit: &str) -> Result<String, String> {
	// Read from the commit itself: in a shallow clone git says that one at the
	// edge has no parent, and all there is would seem to be new.
	let written = git::output(root, &["cat-file", "commit", commit])?;
	let written = String::from_utf8_lossy(&written);
	let head = written.lines().take_while(|line| !line.is_empty());
	let parent = head.filter_map(|line| line.strip_prefix("parent ")).next();
	let Some(parent) = parent else {
		return line(root, &["hash-object", "-t", "tree", "--stdin"]);
	};
	id(root, parent, "commit").ok_or_else(|| {
		format!(
			"the parent of {commit} is not in this clone, which has only \
			 part of the history: name a base"
		)
	})
}

/// The line that git prints.
fn line(root: &Path, arguments: &[&str]) -> Result<String, String> {
	let printed = git::output(root, arguments)?;
	Ok(String::from_utf8_lossy(&printed).trim().to_owned())
}

/// The names that git printed, each ended by a zero.
fn names(printed: &[u8]) -> Vec<String> {
	let names = printed.split(|&byte| byte == 0);
	names
		.filter(|name| !name.is_empty())
		.map(|name| shown(&text(name)))
		.collect()
}

/// The folder that holds the copies.
pub(crate) fn copies(home: &Path) -> PathBuf {
	home.join(COPIES[0]).join(COPIES[1])
}

/// Every folder among the copies that has a mark, with what that says.
fn marked(home: &Path) -> impl Iterator<Item = (PathBuf, String)> {
	let entries = fs::read_dir(copies(home)).into_iter().flatten().flatten();
	entries.filter_map(|entry| {
		// Neither may be a link, which could lead anywhere.
		let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
		let folder = entry.path();
		let mark = folder.join(MARK);
		let is_file =
			fs::symlink_metadata(&mark).is_ok_and(|mark| mark.is_file());
		if !is_folder || !is_file {
			return None;
		}
		Some((folder, fs::read_to_string(&mark).ok()?))
	})
}

/// A run as a mark names it, however it was reached, and also once it is gone.
fn called(run: &Path) -> String {
	let (Some(above), Some(name)) = (run.parent(), run.file_name()) else {
		return told(run);
	};
	told(&real(above).join(name))
}

/// The copy that a run's reviewer reads, with every link in its path followed;
/// `None` once there is none.
#[must_use]
pub fn copy_of(run: &Path, home: &Path) -> Option<PathBuf> {
	let run = called(run);
	let (folder, _) = marked(home).find(|(_, named)| *named == run)?;
	let entries = fs::read_dir(folder).ok()?.flatten();
	let mut entries = entries
		.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()));
	entries.next().map(|entry| real(&entry.path()))
}

/// The copy of each run in these folders that has one.
pub(crate) fn copies_in(
	folders: &[PathBuf],
	home: &Path,
) -> Vec<(PathBuf, PathBuf)> {
	let runs = marked(home).map(|(_, run)| PathBuf::from(run));
	runs.filter(|run| {
		run.parent()
			.is_some_and(|out| folders.iter().any(|one| told(one) == told(out)))
	})
	.filter_map(|run| copy_of(&run, home).map(|copy| (run, copy)))
	.collect()
}

/// Removes the copy of a run that is done. One that cannot be removed now, as
/// when a program is at work in it, goes at the next start.
pub fn let_go(run: &Path, home: &Path) {
	let run = called(run);
	for (folder, _) in marked(home).filter(|(_, named)| *named == run) {
		let _ = fs::remove_dir_all(folder);
	}
}

/// Whether a path in a copy can be reached without following a link, which
/// could lead to what is the person's.
fn is_in(copy: &Path, path: &Path) -> bool {
	let is_plain = |part: Component<'_>| matches!(part, Component::Normal(_));
	let is_folder = |above: &Path| {
		fs::symlink_metadata(copy.join(above)).is_ok_and(|it| it.is_dir())
	};
	path.components().next().is_some()
		&& path.components().all(is_plain)
		&& path.ancestors().skip(1).all(is_folder)
}

/// Removes from a run's copy what git ignores there: build output, which
/// nobody reads once the review is over. What git tracks stays, and so does all
/// else that a reviewer wrote. `None` where there is no copy.
pub(crate) fn clear(
	run: &Path,
	home: &Path,
	root: &Path,
	tree: &str,
) -> Option<Removed> {
	let copy = copy_of(run, home)?;
	let mut removed = Removed::default();
	let paths = match ignored_in(&copy, root, tree) {
		Ok(paths) => paths,
		Err(why) => {
			removed.trouble = why;
			return Some(removed);
		}
	};
	let mut failed = Vec::new();
	for path in paths.iter().filter(|path| is_in(&copy, path)) {
		let whole = copy.join(path);
		let sum = sum_of(&whole);
		// A folder's name ends with a slash, by which a link would be followed.
		let whole: PathBuf = whole.components().collect();
		let is_folder =
			fs::symlink_metadata(&whole).is_ok_and(|it| it.is_dir());
		let gone = if is_folder {
			fs::remove_dir_all(&whole)
		} else {
			fs::remove_file(&whole)
		};
		let name = shown(&path.to_string_lossy());
		if let Err(error) = gone
			&& error.kind() != io::ErrorKind::NotFound
		{
			failed.push(format!("{name}: {error}"));
			// Much of a folder may be gone before one file in it refuses.
			let rest = sum_of(&whole);
			if rest.files < sum.files {
				let files = sum.files - rest.files;
				let bytes = sum.bytes.saturating_sub(rest.bytes);
				removed.add(name, Sum { files, bytes });
			}
			continue;
		}
		removed.add(name, sum);
	}
	if let Some(first) = failed.first() {
		removed.trouble.clone_from(first);
		if failed.len() > 1 {
			let more = format!(", and {} more", failed.len() - 1);
			removed.trouble.push_str(&more);
		}
	}
	Some(removed)
}

/// How often this program asked what is ignored, for a name that nobody else
/// has.
static ASKED: AtomicU64 = AtomicU64::new(0);

/// What git ignores in a copy of a tree, from its top. A whole folder is one
/// entry, unless something in it is tracked.
fn ignored_in(
	copy: &Path,
	root: &Path,
	tree: &str,
) -> Result<Vec<PathBuf>, String> {
	let beside = copy.parent().ok_or("the copy lies nowhere")?;
	let kept = line(root, &["rev-parse", "--absolute-git-dir"])?;
	let hooks = format!("core.hooksPath={}", told(&beside.join("none")));
	let (kept, files) = (
		format!("--git-dir={kept}"),
		format!("--work-tree={}", told(copy)),
	);
	// Of its own for each time: without an index git takes nothing for tracked,
	// and says so without an error, so nobody else may remove this one.
	let number = ASKED.fetch_add(1, Ordering::Relaxed);
	let index = beside.join(format!("{INDEX}-{}-{number}.tmp", process::id()));
	let asked = |form: &str, what: &[&str]| {
		let mut all = vec![
			"-c",
			&*hooks,
			// Else a program of the person's settings would watch the copy.
			"-c",
			"core.fsmonitor=false",
			"-c",
			"core.longpaths=true",
			"-c",
			form,
			&kept,
			&files,
		];
		all.extend(what);
		git::output_with_index(copy, &index, &all)
	};
	let listed = |form: &str| {
		let listed = asked(
			form,
			&[
				"ls-files",
				"--others",
				"--ignored",
				"--exclude-standard",
				"--directory",
				"-z",
			],
		)?;
		let names = listed.split(|&byte| byte == 0);
		let names = names.filter(|name| !name.is_empty());
		Ok::<_, String>(names.map(git::path_of).collect::<Vec<_>>())
	};
	// A Mac's disk may spell a name otherwise than it is tracked, and a disk
	// that minds no letter case may have two tracked folders as one. Git then
	// takes a tracked file for another, unless it is set for that disk. Only
	// what is ignored whichever way it is set counts.
	let as_written = "core.precomposeunicode=false";
	let mut others = vec!["core.ignorecase=true"];
	if cfg!(target_os = "macos") {
		others.push("core.precomposeunicode=true");
	}
	let found = asked(as_written, &["read-tree", tree]).and_then(|_| {
		let mut found = listed(as_written)?;
		for form in others {
			let also: HashSet<PathBuf> = listed(form)?.into_iter().collect();
			found.retain(|path| also.contains(path));
		}
		Ok(found)
	});
	let _ = fs::remove_file(index);
	found
}

/// Clears the copy of a run that is over, where its end did not. The run is
/// held meanwhile, and one that somebody else holds is left for another time:
/// a start is not to wait for the reviews of every project.
fn clear_later(run: &Path, home: &Path) {
	let Some(_held) = hold_if_free(run) else {
		return;
	};
	let Ok(text) = fs::read_to_string(run.join("run.json")) else {
		return;
	};
	let Ok(facts) = facts(&text) else { return };
	if facts.state == "running" {
		return;
	}
	if let Some(exact) = &facts.exact {
		clear(run, home, &reviewed(run, &facts).root, &exact.tree);
	}
}

/// Whether the run of a copy will not need it again.
fn is_over(run: &Path) -> bool {
	let Ok(text) = fs::read_to_string(run.join("run.json")) else {
		// One that is there and cannot be read may be at work.
		return !run.join("run.json").exists();
	};
	json::object(&text).is_ok_and(|meta| meta.contains_key("closed"))
}

/// Removes the copies that nobody needs any more, and build output from those
/// that somebody still may read.
fn sweep(home: &Path, now: SystemTime) {
	for (folder, run) in marked(home) {
		let is_stale = || {
			let made = fs::metadata(folder.join(MARK));
			let made = made.and_then(|made| made.modified()).ok();
			made.and_then(|made| now.duration_since(made).ok())
				.is_some_and(|age| age > START_MOST)
		};
		let is_done = if run.is_empty() {
			is_stale()
		} else {
			is_over(Path::new(&run))
		};
		if is_done {
			let _ = fs::remove_dir_all(folder);
		} else if !run.is_empty() {
			clear_later(Path::new(&run), home);
		}
	}
}

/// The place of a copy that is being made. It is removed again unless its run
/// comes to be.
struct Place {
	/// The folder, which has the mark, the index and the copy.
	folder: PathBuf,
	/// Whether a run has it now.
	is_kept: bool,
}

impl Drop for Place {
	fn drop(&mut self) {
		if !self.is_kept {
			// It was made here a moment ago, and nobody was told of it.
			let _ = fs::remove_dir_all(&self.folder);
		}
	}
}

impl Place {
	/// Makes one, which nobody else can look into.
	fn new(home: &Path, now: SystemTime) -> Result<Self, String> {
		let out = copies(home);
		let failed = |path: &Path, error: &io::Error| {
			format!("{} could not be made: {error}", path.display())
		};
		fs::create_dir_all(&out).map_err(|error| failed(&out, &error))?;
		let mut number = 1;
		let folder = loop {
			let folder = out.join(format!("{}-{number}", compact(now)));
			match make_private(&folder) {
				Ok(()) => break folder,
				Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
					number += 1;
				}
				Err(error) => return Err(failed(&folder, &error)),
			}
		};
		let place = Self {
			folder,
			is_kept: false,
		};
		place.mark("")?;
		Ok(place)
	}

	/// Writes whose it is.
	fn mark(&self, run: &str) -> Result<(), String> {
		let path = self.folder.join(MARK);
		fs::write(&path, run).map_err(|error| {
			format!("{} could not be written: {error}", path.display())
		})
	}

	/// Has git do something with the index of this place.
	fn git(&self, root: &Path, asked: &[&str]) -> Result<Vec<u8>, String> {
		// A hook would act on a change of the index that the person never
		// made. There is no such folder.
		let hooks = self.folder.join("none");
		let hooks = format!("core.hooksPath={}", told(&hooks));
		let mut all = vec!["-c", &*hooks];
		all.extend(asked);
		git::output_with_index(root, &self.folder.join(INDEX), &all)
	}

	/// The tree of the index of this place.
	fn tree(&self, root: &Path) -> Result<String, String> {
		let tree = self.git(root, &["write-tree"])?;
		Ok(String::from_utf8_lossy(&tree).trim().to_owned())
	}
}

/// Makes a folder that only the person can look into.
#[cfg(unix)]
fn make_private(folder: &Path) -> io::Result<()> {
	use std::os::unix::fs::DirBuilderExt;
	fs::DirBuilder::new().mode(0o700).create(folder)
}

/// Makes a folder. In the person's own, Windows lets nobody else look.
#[cfg(not(unix))]
fn make_private(folder: &Path) -> io::Result<()> {
	fs::create_dir(folder)
}

/// A state that was found, and the place its copy goes.
pub(crate) struct State {
	/// The repository's root.
	pub(crate) root: PathBuf,
	/// What kind it is.
	pub(crate) kind: &'static str,
	/// The name it was given by.
	name: String,
	/// The commit or the tree it is compared with.
	pub(crate) base: String,
	/// What was asked for as the base; empty for the usual one.
	base_name: String,
	/// The commit, for one.
	commit: String,
	/// Its tree.
	pub(crate) tree: String,
	/// The commit that it was made on: its own, for a patch the base, and else
	/// what is checked out where the worktree holds it; empty where nothing
	/// says so.
	pub(crate) head: String,
	/// Whether the worktree's index is that tree.
	pub(crate) is_held: bool,
	/// Whether the tracked files are as the index has them too.
	pub(crate) is_live: bool,
	/// Where the copy goes.
	place: Place,
}

/// The files that differ between the worktree's index and a tree.
fn apart(root: &Path, tree: &str) -> Result<Vec<String>, String> {
	let asked = [
		"diff-index",
		"--cached",
		// A file that is only announced, by `git add -N`, is in no tree.
		"--ita-invisible-in-index",
		"--name-only",
		"--no-renames",
		"-z",
		tree,
	];
	Ok(names(&git::output(root, &asked)?))
}

impl State {
	/// Finds a state, and makes the place for its copy.
	///
	/// # Errors
	/// Why there is none, with nothing left behind.
	pub(crate) fn find(
		root: &Path,
		wanted: &Wanted,
		home: Option<&Path>,
		now: SystemTime,
	) -> Result<Self, String> {
		let home = home.ok_or("the home folder is not known")?;
		sweep(home, now);
		let place = Place::new(home, now)?;
		let (kind, name) = wanted.named.told();
		let mut commit = String::new();
		let given = wanted.base.as_deref();
		let or_head = || {
			given.map_or_else(
				|| {
					id(root, "HEAD", "commit")
						.ok_or_else(|| "nothing is committed here yet".into())
				},
				|name| base_id(root, name),
			)
		};
		let (base, tree) = match &wanted.named {
			Named::Staged => {
				let base = or_head()?;
				(base, staged(root, &place)?)
			}
			Named::Commit(name) => {
				commit = id(root, name, "commit")
					.ok_or_else(|| format!("there is no commit {name}"))?;
				let base = match given {
					None if wanted.since.is_some() => String::new(),
					None => parent(root, &commit)?,
					Some(name) => left(root, &base_id(root, name)?, &commit)?,
				};
				(base, id(root, &commit, "tree").unwrap_or_default())
			}
			Named::Tree(name) => {
				let given = given
					.or(wanted.since.as_deref())
					.ok_or("a tree needs a base to compare")?;
				let tree = id(root, name, "tree")
					.ok_or_else(|| format!("there is no tree {name}"))?;
				(base_id(root, given)?, tree)
			}
			Named::Patch(path) => {
				let base = or_head()?;
				(base.clone(), patched(root, &place, &base, path)?)
			}
		};
		let on_patched = match &wanted.named {
			Named::Patch(_) => id(root, &base, "commit"),
			_ => None,
		};
		// A patch goes on its base, whatever it is compared with.
		let (base, given) = match &wanted.since {
			Some(since) => (since.clone(), None),
			None => (base, given),
		};
		let is_held = apart(root, &tree)?.is_empty();
		let is_live = is_held && unstaged(root)?.is_empty();
		let checked_out = || {
			let head = is_held.then(|| id(root, "HEAD", "commit"));
			head.flatten().unwrap_or_default()
		};
		let head = if commit.is_empty() {
			on_patched.unwrap_or_else(checked_out)
		} else {
			commit.clone()
		};
		Ok(Self {
			root: root.to_owned(),
			kind,
			name,
			base,
			base_name: given.unwrap_or_default().to_owned(),
			commit,
			tree,
			head,
			is_held,
			is_live,
			place,
		})
	}

	/// The tree of a commit or a tree that somebody names.
	///
	/// # Errors
	/// That there is none.
	pub(crate) fn tree_of(&self, name: &str) -> Result<String, String> {
		let found = base_id(&self.root, name)?;
		id(&self.root, &found, "tree")
			.ok_or_else(|| format!("there is no commit or tree {name}"))
	}

	/// The state and its base in words, for the reviewer. What a patch's file
	/// is called is left out, since it may say what somebody thinks of it.
	pub(crate) fn words(&self) -> String {
		let base = if self.base_name.is_empty() {
			format!("`{}`", self.base)
		} else {
			format!("`{}` (`{}`)", self.base_name, self.base)
		};
		match self.kind {
			"staged" => format!("What is staged, against {base}"),
			"commit" => format!("The commit `{}`, against {base}", self.commit),
			"tree" => format!("The tree `{}`, against {base}", self.tree),
			_ => format!("A patch, applied to {base}"),
		}
	}

	/// The change as a patch that git can apply again, whatever the person's
	/// settings say of how one looks.
	pub(crate) fn patch(&self, specs: &[String]) -> Result<Vec<u8>, String> {
		let asked = [
			"diff",
			"--no-color",
			"--no-ext-diff",
			"--no-textconv",
			"--no-renames",
			// Git applies no patch without lines around a change.
			"--unified=3",
			"--ignore-submodules=none",
			"--binary",
			"--full-index",
			"--submodule=short",
			"--src-prefix=a/",
			"--dst-prefix=b/",
			&self.base,
			&self.tree,
			"--",
		];
		let mut asked = asked.to_vec();
		asked.extend(specs.iter().map(String::as_str));
		git::output_by_patterns(&self.root, &asked)
	}

	/// Writes the copy, and gives its folder.
	///
	/// It is called as the project is, since some tools name what they build
	/// by the folder. Beside it are the names of which the disk could hold
	/// only one, in words.
	pub(crate) fn copy(&self) -> Result<(PathBuf, Vec<String>), String> {
		let name = self.root.file_name().and_then(|name| name.to_str());
		// Many disks take `Index` for the same name.
		let is_own = |name: &&str| {
			[MARK, INDEX]
				.iter()
				.any(|own| own.eq_ignore_ascii_case(name))
		};
		let name = name.filter(|name| !is_own(name));
		let copy = self.place.folder.join(name.unwrap_or("project"));
		fs::create_dir(&copy).map_err(|error| {
			format!("{} could not be made: {error}", copy.display())
		})?;
		self.place.git(&self.root, &["read-tree", &self.tree])?;
		// As the files of a worktree of its own: git would else write them by
		// the `.gitattributes` that lie in the person's.
		let tree = format!("--work-tree={}", told(&copy));
		// Without the first, Windows refuses a long path. By force, since two
		// names may be one to the disk; which those are is told.
		let long = "core.longpaths=true";
		let asked = ["-c", long, &tree, "checkout-index", "-a", "-f"];
		self.place.git(&self.root, &asked)?;
		let listed = self.place.git(&self.root, &["ls-files", "-z"])?;
		let _ = fs::remove_file(self.place.folder.join(INDEX));
		let clashes = clashes(&copy, &names(&listed));
		Ok((copy, clashes))
	}

	/// What of the worktree is not reviewed, for whoever asked.
	pub(crate) fn notes(&self) -> Result<Vec<String>, String> {
		let mut notes = Vec::new();
		if !self.is_held {
			notes.push(
				"This worktree does not hold that state, so finishing will not \
				 compare them."
					.to_owned(),
			);
			return Ok(notes);
		}
		let live = unstaged(&self.root)?.len();
		let asked = ["ls-files", "--others", "--exclude-standard", "-z"];
		let new = crate::start::others(&git::output(&self.root, &asked)?).len();
		if live + new > 0 {
			let files = if live == 1 { "file" } else { "files" };
			notes.push(format!(
				"Not reviewed, since it is not in that state: {live} {files} \
				 with changes that are not staged, and {new} that git does \
				 not track."
			));
		}
		Ok(notes)
	}

	/// What the run keeps of it.
	pub(crate) fn kept(&self, copy: &Path, specs: &[String]) -> Object {
		let mut kept = Object::new();
		let mut add = |key: &str, value: Value| {
			kept.insert(key.to_owned(), value);
		};
		add("kind", self.kind.into());
		if !self.name.is_empty() {
			add("name", self.name.clone().into());
		}
		add("base", self.base.clone().into());
		if !self.commit.is_empty() {
			add("commit", self.commit.clone().into());
		}
		add("tree", self.tree.clone().into());
		if !self.head.is_empty() {
			add("head", self.head.clone().into());
		}
		add("copy", told(copy).into());
		add("is_held", self.is_held.into());
		add("paths", specs.into());
		kept
	}

	/// Gives the copy to a run.
	pub(crate) fn keep(mut self, run: &Path) -> Result<(), String> {
		self.place.mark(&called(run))?;
		self.place.is_kept = true;
		Ok(())
	}
}

/// The names that are one and the same file in a copy, as where a disk minds no
/// letter case. Only one of each has its own text there.
fn clashes(copy: &Path, names: &[String]) -> Vec<String> {
	let mut alike: BTreeMap<String, Vec<&str>> = BTreeMap::new();
	for name in names {
		alike.entry(name.to_lowercase()).or_default().push(name);
	}
	let is_one = |names: &&Vec<&str>| {
		names
			.windows(2)
			.any(|two| real(&copy.join(two[0])) == real(&copy.join(two[1])))
	};
	let alike = alike.values().filter(is_one);
	alike.map(|names| names.join(" and ")).collect()
}

/// The tracked files that are not as the index has them.
fn unstaged(root: &Path) -> Result<Vec<String>, String> {
	let asked = ["diff", "--name-only", "--no-ext-diff", "--no-renames", "-z"];
	Ok(names(&git::output(root, &asked)?))
}

/// The tree of what is staged.
fn staged(root: &Path, place: &Place) -> Result<String, String> {
	let open = ["diff", "--name-only", "--diff-filter=U", "-z"];
	let open = names(&git::output(root, &open)?);
	if !open.is_empty() {
		return Err(format!(
			"a merge has conflicts that are not resolved: {}",
			open.join(", ")
		));
	}
	let index = line(root, &["rev-parse", "--git-path", INDEX])?;
	// A copy, since even asking for the tree can write to it.
	let copied = fs::copy(root.join(index), place.folder.join(INDEX));
	match copied {
		// Nothing was ever staged.
		Err(error) if error.kind() == io::ErrorKind::NotFound => {}
		copied => {
			copied.map_err(|error| {
				format!("git's index could not be read: {error}")
			})?;
		}
	}
	place.tree(root)
}

/// The tree of a base with a patch applied.
fn patched(
	root: &Path,
	place: &Place,
	base: &str,
	path: &Path,
) -> Result<String, String> {
	if !path.is_file() {
		return Err(format!("there is no file {}", path.display()));
	}
	place.git(root, &["read-tree", base])?;
	let path = told(path);
	let asked = ["apply", "--cached", "--whitespace=nowarn", &path];
	place.git(root, &asked)?;
	place.tree(root)
}

/// The base of a commit: as it is given, but for a commit that the other does
/// not descend from. Then it is where the two parted.
fn left(root: &Path, base: &str, commit: &str) -> Result<String, String> {
	if id(root, base, "commit").is_none() {
		return Ok(base.to_owned());
	}
	line(root, &["merge-base", base, commit])
		.ok()
		.filter(|found| !found.is_empty())
		.ok_or_else(|| {
			format!(
				"{commit} and {base} have no commit in common; give both as \
				 trees to compare them as they are"
			)
		})
}

/// How a worktree differs from what was reviewed in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovedOn {
	/// The files, those of the change first.
	pub files: Vec<String>,
	/// How many of them are in the change.
	pub in_change: usize,
	/// Why it is not known, if it is not.
	pub trouble: String,
}

impl MovedOn {
	/// That this cannot be known, and why.
	pub(crate) fn unknown(trouble: impl Into<String>) -> Self {
		Self {
			files: Vec::new(),
			in_change: 0,
			trouble: trouble.into(),
		}
	}

	/// Compares a worktree with what was reviewed; `None` where it still has
	/// that, and where it never had.
	pub(crate) fn of(root: &Path, exact: &Exact) -> Option<Self> {
		if !exact.is_held {
			return None;
		}
		let found = apart(root, &exact.tree).and_then(|files| {
			if files.is_empty() {
				return Ok((files, Vec::new()));
			}
			let asked = ["diff", "--name-only", "--no-renames", "-z"];
			let mut asked = asked.to_vec();
			asked.extend([&*exact.base, &exact.tree, "--"]);
			asked.extend(exact.paths.iter().map(String::as_str));
			let change = names(&git::output_by_patterns(root, &asked)?);
			Ok((files, change))
		});
		match found {
			Err(trouble) => Some(Self::unknown(trouble)),
			Ok((files, _)) if files.is_empty() => None,
			Ok((files, change)) => {
				let (mut first, rest): (Vec<_>, Vec<_>) =
					files.into_iter().partition(|file| change.contains(file));
				let in_change = first.len();
				first.extend(rest);
				Some(Self {
					files: first,
					in_change,
					trouble: String::new(),
				})
			}
		}
	}

	/// The same in a sentence or two, as it is shown everywhere.
	#[must_use]
	pub fn words(&self) -> String {
		if !self.trouble.is_empty() {
			return format!(
				"Whether the worktree has moved on since is not known: {}",
				self.trouble
			);
		}
		let count = self.files.len();
		let (files, differ) = if count == 1 {
			("file", "differs")
		} else {
			("files", "differ")
		};
		let named: Vec<&str> =
			self.files.iter().take(3).map(String::as_str).collect();
		let more = if count > named.len() {
			format!(" and {} more", count - named.len())
		} else {
			String::new()
		};
		let within = match (count, self.in_change) {
			(1, 1) => "and it is in the change".to_owned(),
			(1, _) => "and it is not in the change".to_owned(),
			(_, 0) => "none of them in the change".to_owned(),
			(_, some) => format!("{some} of them in the change"),
		};
		format!(
			"The worktree has moved on since: {count} {files} {differ} from \
			 what was reviewed, {within} ({}{more}).",
			named.join(", ")
		)
	}

	/// The same for an agent.
	pub(crate) fn told(&self) -> Value {
		let files: Vec<&String> = self.files.iter().take(NAMED).collect();
		serde_json::json!({
			"words": self.words(),
			"count": self.files.len(),
			"in_change": self.in_change,
			"files": files,
		})
	}
}

// Only Unix lets anybody make a link, and so there alone is there a test.
#[cfg(all(test, unix))]
mod tests {
	use super::*;

	/// Git names nothing beyond a link, but a program that a reviewer left at
	/// work may put one there after git was asked.
	#[test]
	fn nothing_beyond_a_link_is_in_the_copy() {
		let held = tempfile::tempdir().expect("a folder can be made");
		let (copy, mine) = (held.path().join("copy"), held.path().join("mine"));
		fs::create_dir_all(copy.join("out/deep")).expect("made");
		fs::create_dir_all(mine.join("deep")).expect("made");
		std::os::unix::fs::symlink(&mine, copy.join("led")).expect("linked");
		let is_in = |path: &str| is_in(&copy, Path::new(path));
		assert!(is_in("out/deep/") && is_in("out") && is_in("led"));
		for path in ["led/deep/", "led/deep/x", "../mine", "", "/", "none/x"] {
			assert!(!is_in(path), "{path}");
		}
	}
}
