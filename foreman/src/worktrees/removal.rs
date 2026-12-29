//! Deleting what a free worktree takes, for the person alone: its build
//! folders, or all of it.
//!
//! It goes in two steps. First it is looked at and counted, for a question that
//! names what would go. After the yes it is looked at once more, and nothing is
//! deleted where it is not as the question had it: an agent may have begun to
//! work there meanwhile.

use std::{
	fmt::Write as _,
	fs,
	path::{Path, PathBuf},
};

use rusqlite::Connection;

use super::{
	Standing, Tree, is_within, on_disk,
	size::{self, Build},
};
use crate::{
	git, happened,
	project::written,
	runner::processes,
	settings::Settings,
	store::Store,
	text::{Moment, line},
	trouble::{Result, Trouble, refused},
};

/// How many files and folders the question names.
const NAMED: usize = 8;

/// What is to go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
	/// The build folders. The worktree stays.
	Builds,
	/// The whole worktree. Its branch stays.
	Whole,
}

/// What a worktree was like when it was looked at.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Sight {
	/// The branch it has checked out.
	branch: Option<String>,
	/// The commit it is at.
	head: Option<String>,
	/// What git leaves out of everything, build folders among it.
	ignored: Vec<String>,
	/// The programs that work in it.
	programs: Vec<String>,
}

/// Something that can be deleted, as the person is asked about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removal {
	/// What is to go.
	pub what: What,
	/// The project.
	project: String,
	/// The worktree's folder.
	pub folder: String,
	/// What it was like.
	sight: Sight,
	/// Its build folders.
	builds: Vec<Build>,
	/// Those of them that only the settings call so.
	only_named: Vec<String>,
	/// What else would go that git has no copy of.
	left_out: Vec<String>,
	/// How much goes, in bytes.
	pub bytes: u64,
}

/// The last part of a folder's path.
fn name_of(folder: &str) -> String {
	line(folder.rsplit('/').next().unwrap_or(folder))
}

/// Looks at a worktree, and refuses unless it is free. With it come the folders
/// of all the others.
fn sight(
	read: &Connection,
	home: &Path,
	project: &str,
	(folder, what): (&str, What),
) -> Result<(Sight, Vec<PathBuf>)> {
	let (trees, all) = super::stands(read, home, project, Some(folder))?;
	let name = name_of(folder);
	let Some(tree) = trees.into_iter().next() else {
		return refused(format!("{name} is no worktree of the project"));
	};
	if tree.standing != Standing::Free {
		return refused(why_not(&tree));
	}
	let path = Path::new(folder);
	let others: Vec<PathBuf> = all
		.iter()
		.filter(|it| *it != folder)
		.map(PathBuf::from)
		.collect();
	let head = git::commit(path, "HEAD");
	let aside = git::aside(path)?;
	if what == What::Whole {
		if let Some(inner) =
			all.iter().find(|it| *it != folder && is_within(folder, it))
		{
			return refused(format!(
				"{name} holds another worktree, {}: remove that first",
				line(inner)
			));
		}
		if let Some(first) = aside.unknown.first() {
			return refused(format!(
				"git keeps no copy of {} in {name}, and would not remove it: \
				 commit or delete that first",
				line(first)
			));
		}
		if tree.branch.is_none()
			&& !head
				.as_deref()
				.is_some_and(|it| git::is_in_a_branch(Path::new(project), it))
		{
			return refused(format!(
				"no branch has the commit that {name} is at: make one first"
			));
		}
	}
	let sight = Sight {
		branch: tree.branch,
		head,
		ignored: aside.ignored,
		programs: processes::within(path),
	};
	Ok((sight, others))
}

/// Says why one is not to be touched.
fn why_not(tree: &Tree) -> String {
	let name = name_of(&tree.folder);
	match tree.standing {
		Standing::Main => {
			"That is the main checkout: only worktrees beside it are \
			 deleted here"
				.into()
		}
		Standing::Gone => format!(
			"The folder of {name} is gone already; git worktree prune has git \
			 forget it"
		),
		standing => {
			let mut why = tree.why.clone();
			if standing == Standing::InUse {
				why.splice(0..0, tree.whose.iter().cloned());
			}
			let title = standing.title().to_lowercase();
			format!("{name} is left as it is, {title}: {}", why.join(", "))
		}
	}
}

/// Whether a folder is a repository: one with files, or one without.
fn is_repository(folder: &Path) -> bool {
	folder.join(".git").exists()
		|| ["HEAD", "objects", "refs"]
			.iter()
			.all(|it| folder.join(it).exists())
}

/// The folders of a worktree, among these and in them, that are repositories of
/// their own.
fn repositories(folder: &Path, within: &[String]) -> Vec<PathBuf> {
	let mut left: Vec<PathBuf> =
		within.iter().map(|it| folder.join(it)).collect();
	let mut found = Vec::new();
	while let Some(here) = left.pop() {
		// A link is no folder here, and is not followed.
		if !fs::symlink_metadata(&here).is_ok_and(|it| it.is_dir()) {
			continue;
		}
		if is_repository(&here) {
			found.push(here);
			continue;
		}
		let entries = fs::read_dir(&here).into_iter().flatten().flatten();
		let folders =
			entries.filter(|it| it.file_type().is_ok_and(|kind| kind.is_dir()));
		left.extend(folders.map(|it| it.path()));
	}
	found
}

/// Whether Swift's build put a repository there: it keeps what it fetched.
fn is_swifts(repository: &Path) -> bool {
	let mut above = repository.ancestors().skip(1);
	above
		.next()
		.is_some_and(|it| it.ends_with(".build/repositories"))
}

/// Refuses where a repository of its own would go too, of which git says
/// nothing. In a build folder one may go that has nothing of its own: a build
/// fetches it again.
fn without_repositories(
	folder: &str,
	builds: &[Build],
	left_out: &[String],
) -> Result<()> {
	let path = Path::new(folder);
	let names: Vec<String> = builds.iter().map(|it| it.name.clone()).collect();
	let mut in_builds = repositories(path, &names).into_iter();
	let in_build = in_builds.find(|it| !is_swifts(it) && git::has_work(it));
	let first =
		in_build.or_else(|| repositories(path, left_out).into_iter().next());
	match first {
		Some(one) => refused(format!(
			"{} holds a repository of its own, {}: move that first",
			name_of(folder),
			line(&written(&one))
		)),
		None => Ok(()),
	}
}

/// Looks at a worktree and counts it, for the question whether this is to go.
///
/// # Errors
/// That it is not free, or holds something that must not go, or could not be
/// looked at.
pub fn prepare(
	read: &Connection,
	home: &Path,
	project: &str,
	(folder, what): (&str, What),
) -> Result<Removal> {
	let (sight, others) = sight(read, home, project, (folder, what))?;
	let named = Settings::of(home, Path::new(project)).build_folders;
	let path = Path::new(folder);
	let size = size::count(path, &others, &named, Moment::now(), &|| true);
	let Some(size) = size else {
		return refused(format!("{} cannot be read", name_of(folder)));
	};
	let bytes = match what {
		What::Builds => size.built(),
		What::Whole => size.all,
	};
	let mut left_out = size::beside_builds(&sight.ignored, &size.builds);
	// That a folder is a build's is only said by the settings: its files may be
	// anybody's, and are named.
	let only_named: Vec<String> = size
		.builds
		.iter()
		.filter(|it| !size::is_by_a_tool(&path.join(&it.name)))
		.map(|it| it.name.clone())
		.collect();
	if what == What::Whole {
		left_out.splice(0..0, only_named.iter().cloned());
	}
	size::keep(home, folder, size.clone());
	let names: Vec<String> =
		size.builds.iter().map(|it| it.name.clone()).collect();
	match what {
		What::Builds if names.is_empty() => {
			return refused(format!("{} has no build folder", name_of(folder)));
		}
		What::Builds => {
			for name in &names {
				may_go(path, name, &others, &named)?;
			}
			without_repositories(folder, &size.builds, &[])?;
		}
		What::Whole => without_repositories(folder, &size.builds, &left_out)?,
	}
	Ok(Removal {
		what,
		project: project.to_owned(),
		folder: folder.to_owned(),
		sight,
		builds: size.builds,
		only_named,
		left_out,
		bytes,
	})
}

/// Refuses unless a folder of a worktree is a build folder still, and nothing
/// in it is anybody's work.
fn may_go(
	folder: &Path,
	name: &str,
	others: &[PathBuf],
	named: &[String],
) -> Result<()> {
	let path = folder.join(name);
	// Not by way of a link, which could lead anywhere.
	let real = fs::canonicalize(&path).ok();
	// By its parts: Windows takes no `/` in a path that was resolved.
	let as_named = fs::canonicalize(folder)
		.ok()
		.map(|it| name.split('/').fold(it, |path, part| path.join(part)));
	let is_there = fs::symlink_metadata(&path).is_ok_and(|it| it.is_dir())
		&& real.is_some()
		&& real == as_named;
	let is_build = is_there
		&& size::is_build(&path, named)
		// Where git keeps a file in it, it does not call it left out.
		&& git::ignored(folder, &[&path]) == [path.clone()];
	if !is_build {
		return refused(format!("{} is no build folder any more", line(name)));
	}
	let inner = written(&path);
	if others.iter().any(|it| is_within(&inner, &written(it))) {
		return refused(format!("another worktree is in {}", line(name)));
	}
	Ok(())
}

/// Some names in a line, `a, b and 3 more`.
fn some(names: &[String]) -> String {
	let mut text = names
		.iter()
		.take(NAMED)
		.map(|it| line(it))
		.collect::<Vec<_>>()
		.join(", ");
	if names.len() > NAMED {
		let more = names.len() - NAMED;
		let _ = write!(text, " and {more} more, which Enter on it shows");
	}
	text
}

/// Deletes a build folder. What marks it as one goes last, so that it is known
/// for one still where this ends before it is done.
fn delete(folder: &Path) -> Result<()> {
	let failed = |path: &Path, why| {
		let what = format!("{} could not be deleted", written(path));
		Trouble::File(what, why)
	};
	let entries = fs::read_dir(folder).map_err(|why| failed(folder, why))?;
	for entry in entries.flatten() {
		let name = entry.file_name();
		if size::MARKS.iter().any(|it| name == *it) {
			continue;
		}
		let path = entry.path();
		// What a link leads to stays.
		let is_folder = entry.file_type().is_ok_and(|it| it.is_dir());
		let done = if is_folder {
			fs::remove_dir_all(&path)
		} else {
			fs::remove_file(&path)
		};
		done.map_err(|why| failed(&path, why))?;
	}
	fs::remove_dir_all(folder).map_err(|why| failed(folder, why))
}

impl Removal {
	/// What the person is asked.
	#[must_use]
	pub fn question(&self) -> String {
		let name = name_of(&self.folder);
		let size = on_disk(self.bytes);
		let mut text = match self.what {
			What::Builds => {
				let builds: Vec<String> = self
					.builds
					.iter()
					.map(|it| format!("{} ({})", it.name, on_disk(it.bytes)))
					.collect();
				let mut text = format!(
					"Delete the build folders of {name}, {size}: {}? The \
					 worktree and its branch stay, and the next build makes \
					 them anew.",
					some(&builds)
				);
				if !self.only_named.is_empty() {
					let _ = write!(
						text,
						" Only by your settings, and by no mark of a tool, are \
						 these build folders: {}.",
						some(&self.only_named)
					);
				}
				text
			}
			What::Whole => {
				let branch =
					self.sight.branch.as_ref().map_or_else(String::new, |it| {
						format!(" Its branch {} stays.", line(it))
					});
				let lost = if self.left_out.is_empty() {
					" Git has all else that is in it.".to_owned()
				} else {
					format!(
						" Git has NO copy of these, which go for good: {}.",
						some(&self.left_out)
					)
				};
				format!(
					"Remove the worktree {name}, {size} with its build \
					 folders?{branch}{lost}"
				)
			}
		};
		if !self.sight.programs.is_empty() {
			let _ = write!(
				text,
				" At work in it now: {}.",
				some(&self.sight.programs)
			);
		}
		text
	}

	/// Refuses where the worktree is not as it was when the person was asked.
	/// Gives the folders of the others.
	fn look_again(
		&self,
		read: &Connection,
		home: &Path,
	) -> Result<Vec<PathBuf>> {
		let of = (&*self.folder, self.what);
		let (now, others) = sight(read, home, &self.project, of)?;
		let is_new = |now: &[String], before: &[String]| {
			now.iter().find(|it| !before.contains(it)).cloned()
		};
		let name = name_of(&self.folder);
		let changed =
			if now.branch != self.sight.branch || now.head != self.sight.head {
				Some("it is at another commit".to_owned())
			} else if let Some(program) =
				is_new(&now.programs, &self.sight.programs)
			{
				Some(format!("{program} works in it"))
			} else if self.what == What::Whole {
				is_new(&now.ignored, &self.sight.ignored)
					.map(|file| format!("{} is there", line(&file)))
			} else {
				None
			};
		match changed {
			Some(what) => refused(format!(
				"Nothing was deleted, as {name} has changed since you were \
				 asked: {what}"
			)),
			None => Ok(others),
		}
	}

	/// Does it, after the person's yes, and gives what to say of it.
	///
	/// # Errors
	/// That it is not any more as the question had it, or that something could
	/// not be deleted.
	pub fn run(&self, home: &Path, record: &Path) -> Result<String> {
		let mut store = Store::open(record)?;
		let others = self.look_again(store.read(), home)?;
		let folder = Path::new(&self.folder);
		let name = name_of(&self.folder);
		let size = on_disk(self.bytes);
		let said = match self.what {
			What::Builds => {
				let root = Path::new(&self.project);
				let named = Settings::of(home, root).build_folders;
				without_repositories(&self.folder, &self.builds, &[])?;
				// All are looked at before the first one goes.
				for it in &self.builds {
					may_go(folder, &it.name, &others, &named)?;
				}
				let mut gone = Ok(());
				for it in &self.builds {
					gone = gone.and_then(|()| delete(&folder.join(&it.name)));
				}
				let now = Moment::now();
				let left = size::count(folder, &others, &named, now, &|| true);
				if let Some(left) = left {
					size::keep(home, &self.folder, left);
				}
				gone?;
				format!("the build folders of {name}, {size}")
			}
			What::Whole => {
				without_repositories(
					&self.folder,
					&self.builds,
					&self.left_out,
				)?;
				let root = Path::new(&self.project);
				// Without force: git looks for itself whether work would go.
				let ran = git::command(root, &["worktree", "remove", "--"])
					.arg(folder)
					.output();
				git::printed("worktree remove", ran)?;
				format!("the worktree {name}, {size}")
			}
		};
		let write = store.write()?;
		let now = Moment::now();
		let detail = format!("by the person: {said}");
		let nothing = (None, None);
		happened::note(
			&write,
			&self.project,
			nothing,
			now,
			"deleted",
			&detail,
		)?;
		write.commit()?;
		Ok(format!("Deleted: {said}"))
	}
}
