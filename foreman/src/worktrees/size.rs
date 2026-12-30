//! How large a worktree is, and how much of that build tools made.
//!
//! Counting goes through every file, so it is done only when somebody asks. What
//! came of it is kept beside the record, with when it was, for whoever asks
//! next.

use std::{
	collections::{BTreeMap, HashSet},
	fs,
	path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sysinfo::Disks;

use super::on_disk;
use crate::{git, text::Moment};

/// The file with the sizes, from the person's folder on.
const FILE: &str = ".claude/foreman/sizes.json";

/// A build folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Build {
	/// It, from the worktree's folder on.
	pub name: String,
	/// How large it is, in bytes.
	pub bytes: u64,
}

/// How large a worktree is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
	/// When it was counted, in milliseconds since 1970.
	at: i64,
	/// All of it, in bytes, as the disk counts.
	pub all: u64,
	/// The build folders in it, the largest first.
	pub builds: Vec<Build>,
	/// What else git leaves out of everything, from the worktree's folder on: of
	/// that it has no copy.
	#[serde(default)]
	pub left_out: Vec<String>,
}

impl Size {
	/// When it was counted.
	#[must_use]
	pub const fn at(&self) -> Moment {
		Moment(self.at)
	}

	/// How much of it is build folders, in bytes.
	#[must_use]
	pub fn built(&self) -> u64 {
		self.builds.iter().map(|it| it.bytes).sum()
	}
}

/// The sizes that were counted, by the worktree's folder.
#[must_use]
pub fn kept(home: &Path) -> BTreeMap<String, Size> {
	fs::read_to_string(home.join(FILE))
		.ok()
		.and_then(|text| serde_json::from_str(&text).ok())
		.unwrap_or_default()
}

/// Keeps one, and lets go of those whose folder is gone. It is no loss where
/// that fails: it is counted again.
pub fn keep(home: &Path, folder: &str, size: Size) {
	let mut all = kept(home);
	all.retain(|folder, _| Path::new(folder).is_dir());
	all.insert(folder.to_owned(), size);
	let path = home.join(FILE);
	let passing = path.with_extension(format!("{}", std::process::id()));
	let text = serde_json::to_string(&all).unwrap_or_default();
	if fs::write(&passing, text).is_err()
		|| fs::rename(&passing, &path).is_err()
	{
		let _ = fs::remove_file(&passing);
	}
}

/// How much is free on the disk that a folder is on, in words.
#[must_use]
pub fn free(folder: &Path) -> Option<String> {
	let told = available(folder);
	Some(free_words(unused(folder).or(told)?, told))
}

/// How much of the disk that a folder is on nothing uses, in bytes; `None`
/// where the system does not tell.
#[must_use]
pub fn left(folder: &Path) -> Option<u64> {
	unused(folder).or_else(|| available(folder))
}

/// What the system tells of the room on the disk that a folder is on, in bytes.
fn available(folder: &Path) -> Option<u64> {
	let disks = Disks::new_with_refreshed_list().ok()?;
	let on = disks
		.iter()
		.filter(|it| folder.starts_with(it.mount_point()))
		.max_by_key(|it| it.mount_point().components().count());
	on.map(sysinfo::Disk::available_space)
}

/// Says how much is unused, and how much the system tells of where that is much
/// more: macOS counts what it would clear for whoever needs the room.
fn free_words(unused: u64, told: Option<u64>) -> String {
	let words = format!("{} free", on_disk(unused));
	match told {
		Some(told) if told / 10 * 9 > unused => {
			format!("{words}, {} with what the system can clear", on_disk(told))
		}
		_ => words,
	}
}

/// How much of a disk nothing uses, in bytes.
#[cfg(unix)]
fn unused(folder: &Path) -> Option<u64> {
	let disk = rustix::fs::statvfs(folder).ok()?;
	Some(disk.f_bavail * disk.f_frsize)
}

/// How much of a disk nothing uses, in bytes: what sysinfo tells is just that.
#[cfg(not(unix))]
const fn unused(_: &Path) -> Option<u64> {
	None
}

/// What a file takes on the disk, once for all the names it has; `None` where
/// it was counted by another of them.
#[cfg(unix)]
fn taken(file: &fs::Metadata, seen: &mut HashSet<(u64, u64)>) -> Option<u64> {
	use std::os::unix::fs::MetadataExt;
	let is_first = file.nlink() < 2 || seen.insert((file.dev(), file.ino()));
	is_first.then(|| file.blocks() * 512)
}

/// What a file holds: Windows does not tell in few words what it takes.
#[cfg(not(unix))]
#[expect(clippy::unnecessary_wraps, reason = "the other can have seen it")]
fn taken(file: &fs::Metadata, _: &mut HashSet<(u64, u64)>) -> Option<u64> {
	Some(file.len())
}

/// The files by which a folder is known for one that a build tool made: Cargo
/// and others mark theirs so, and Python its environments.
pub(super) const MARKS: [&str; 2] = ["CACHEDIR.TAG", "pyvenv.cfg"];

/// What Python puts into an environment, on every system, and pip after it.
const OF_PYTHON: [&str; 12] = [
	"pyvenv.cfg",
	".gitignore",
	"bin",
	"include",
	"Include",
	"lib",
	"Lib",
	"lib64",
	"Scripts",
	"share",
	"etc",
	"src",
];

/// Whether a build tool made a folder, by what it holds. An environment that
/// was made in a folder with other things in it leaves that folder a person's.
fn is_marked(entries: &[fs::DirEntry]) -> bool {
	let has = |name: &str| entries.iter().any(|it| it.file_name() == name);
	let [by_any, by_python] = MARKS;
	has(by_any)
		|| (has(by_python)
			&& entries
				.iter()
				.all(|it| OF_PYTHON.iter().any(|name| it.file_name() == *name)))
}

/// Whether a build tool made this folder, or the settings name it as one.
pub(super) fn is_build(folder: &Path, named: &[String]) -> bool {
	let name = folder.file_name().unwrap_or_default().to_string_lossy();
	named.iter().any(|it| *it == name) || is_by_a_tool(folder)
}

/// Whether a build tool made this folder.
pub(super) fn is_by_a_tool(folder: &Path) -> bool {
	let entries = |folder: &Path| -> Vec<fs::DirEntry> {
		let entries = fs::read_dir(folder).into_iter().flatten().flatten();
		entries.collect()
	};
	let (Some(name), Some(above)) = (folder.file_name(), folder.parent())
	else {
		return false;
	};
	let name = name.to_string_lossy();
	is_marked(&entries(folder)) || is_beside_its_tool(&name, &entries(above))
}

/// Those of some files and folders that are no build folder, nor in one.
pub(super) fn beside_builds(all: &[String], builds: &[Build]) -> Vec<String> {
	let is_built =
		|name: &str| builds.iter().any(|it| super::is_within(&it.name, name));
	all.iter().filter(|it| !is_built(it)).cloned().collect()
}

/// Whether a build tool made the folder of this name, by what lies beside it.
fn is_beside_its_tool(name: &str, beside: &[fs::DirEntry]) -> bool {
	let has = |file: &str| beside.iter().any(|it| it.file_name() == file);
	match name {
		"node_modules" => has("package.json"),
		"build" | ".gradle" | ".kotlin" => {
			git::GRADLE.iter().any(|file| has(file))
		}
		".build" => has("Package.swift"),
		_ => false,
	}
}

/// How much a folder takes on the disk, in bytes. What cannot be read counts
/// for nothing.
#[must_use]
pub fn sum(folder: &Path) -> u64 {
	let mut seen = HashSet::new();
	let mut sum = 0;
	let mut left = vec![folder.to_owned()];
	while let Some(here) = left.pop() {
		for entry in fs::read_dir(&here).into_iter().flatten().flatten() {
			let Ok(kind) = entry.file_type() else {
				continue;
			};
			if kind.is_dir() {
				left.push(entry.path());
			} else if let Ok(file) = entry.metadata() {
				sum += taken(&file, &mut seen).unwrap_or(0);
			}
		}
	}
	sum
}

/// Counts a worktree. `others` are folders in it that are worktrees of their
/// own, and `named` the names of more build folders. `None` once it is not
/// wanted any more, and where the folder cannot be read.
#[must_use]
pub fn count(
	folder: &Path,
	others: &[PathBuf],
	named: &[String],
	now: Moment,
	is_wanted: &dyn Fn() -> bool,
) -> Option<Size> {
	let mut seen = HashSet::new();
	let mut rest = 0;
	let mut builds: Vec<(PathBuf, u64)> = Vec::new();
	// Each folder that is left, and the build folder it is in.
	let mut left: Vec<(PathBuf, Option<usize>)> =
		vec![(folder.to_owned(), None)];
	fs::read_dir(folder).ok()?;
	while let Some((here, mut within)) = left.pop() {
		if !is_wanted() {
			return None;
		}
		// What cannot be read, or went meanwhile, counts for nothing.
		let entries = fs::read_dir(&here).into_iter().flatten().flatten();
		let entries: Vec<fs::DirEntry> = entries.collect();
		if within.is_none() && here != folder && is_marked(&entries) {
			within = Some(builds.len());
			builds.push((here, 0));
		}
		for entry in &entries {
			let Ok(kind) = entry.file_type() else {
				continue;
			};
			if kind.is_dir() {
				let path = entry.path();
				if others.contains(&path) {
					continue;
				}
				let name = entry.file_name();
				let name = name.to_string_lossy();
				let is_build = within.is_none()
					&& (is_beside_its_tool(&name, &entries)
						|| named.iter().any(|it| *it == name));
				let its = if is_build {
					builds.push((path.clone(), 0));
					Some(builds.len() - 1)
				} else {
					within
				};
				left.push((path, its));
			} else if let Ok(file) = entry.metadata() {
				let bytes = taken(&file, &mut seen).unwrap_or(0);
				match within {
					Some(at) => builds[at].1 += bytes,
					None => rest += bytes,
				}
			}
		}
	}
	let all = rest + builds.iter().map(|it| it.1).sum::<u64>();
	let paths: Vec<&Path> = builds.iter().map(|it| it.0.as_path()).collect();
	// One that git keeps, or would keep, may be somebody's work.
	let ignored = git::ignored(folder, &paths);
	let mut builds: Vec<Build> = builds
		.iter()
		.filter(|(path, _)| ignored.contains(path))
		.map(|(path, bytes)| Build {
			name: path
				.strip_prefix(folder)
				.unwrap_or(path)
				.to_string_lossy()
				.replace('\\', "/"),
			bytes: *bytes,
		})
		.collect();
	builds.sort_by(|one, other| {
		other.bytes.cmp(&one.bytes).then(one.name.cmp(&other.name))
	});
	let aside = git::aside(folder).map(|it| it.ignored).unwrap_or_default();
	let left_out = beside_builds(&aside, &builds);
	Some(Size {
		at: now.0,
		all,
		builds,
		left_out,
	})
}
