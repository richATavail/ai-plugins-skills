//! Which code a result was about.
//!
//! A result counts for the exact files it ran on. Those are named by a git
//! tree: the tracked files of a folder as they are on disk, committed or not.
//! Any folder with the same files gives the same tree, a clone elsewhere too.

use std::{
	collections::BTreeMap,
	fs,
	io::Write,
	path::{Path, PathBuf},
	process::Stdio,
	sync::atomic::{AtomicU32, Ordering},
	thread,
};

use serde::{Deserialize, Serialize};

use crate::{
	git,
	trouble::{Result, Trouble},
};

/// The most files that git does not know which are looked into. A folder with
/// more holds something that was never meant for git.
const MOST_UNTRACKED: usize = 500;

/// The code in a folder at some moment.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Code {
	/// The tree of its tracked files.
	pub tree: String,
	/// The commit it has checked out.
	pub commit: Option<String>,
	/// The files that git neither tracks nor ignores, each with a hash of what
	/// is in it.
	pub untracked: BTreeMap<String, String>,
}

/// A file that is gone when this is.
struct Passing(PathBuf);

impl Drop for Passing {
	fn drop(&mut self) {
		let _ = fs::remove_file(&self.0);
		let _ = fs::remove_file(self.0.with_extension("lock"));
	}
}

/// A path of this program's own among the computer's temporary files.
fn passing() -> Passing {
	static COUNT: AtomicU32 = AtomicU32::new(0);
	let count = COUNT.fetch_add(1, Ordering::Relaxed);
	let name = format!("foreman-{}-{count}.index", std::process::id());
	Passing(std::env::temp_dir().join(name))
}

/// The hashes of files, by their paths in the folder.
fn hashes(folder: &Path, paths: &[String]) -> Result<BTreeMap<String, String>> {
	if paths.is_empty() {
		return Ok(BTreeMap::new());
	}
	let failed = |error| Trouble::File("git hash-object".into(), error);
	let mut child = git::command(folder, &["hash-object", "--stdin-paths"])
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.map_err(failed)?;
	let given = paths.join("\n") + "\n";
	let stdin = child.stdin.take();
	let ran = std::thread::scope(|scope| {
		scope.spawn(move || {
			stdin.map(|mut stdin| stdin.write_all(given.as_bytes()))
		});
		child.wait_with_output()
	});
	let said = git::printed("hash-object", ran)?;
	let said = String::from_utf8_lossy(&said);
	Ok(paths
		.iter()
		.cloned()
		.zip(said.lines().map(str::to_owned))
		.collect())
}

/// The code that is in a folder now.
///
/// The folder's own index is copied and only the copy is brought up to date,
/// so what somebody has staged is untouched.
///
/// # Errors
/// That git could not tell, as where the folder is in no repository or has a
/// merge that is not settled.
pub fn tree(folder: &Path) -> Result<Code> {
	// At once, for on Windows every call of git takes its time.
	let asked = ["rev-parse", "--show-toplevel", "--git-path", "index"];
	let said = git::text(folder, &asked)?;
	let Some((top, own)) = said.split_once('\n') else {
		return Err(Trouble::Git("git did not name its index".into()));
	};
	let top = PathBuf::from(top.trim_end());
	let index = passing();
	let own = folder.join(own);
	if own.exists() {
		fs::copy(&own, &index.0).map_err(|error| {
			Trouble::File("git's index could not be copied".into(), error)
		})?;
		// By this time git tells which files it has to look into: one that was
		// changed in the same second would else be taken for unchanged.
		let at = fs::metadata(&own).and_then(|it| it.modified());
		if let (Ok(at), Ok(copy)) =
			(at, fs::File::options().write(true).open(&index.0))
		{
			let _ = copy.set_modified(at);
		}
	}
	let with_index = |arguments: &[&str]| {
		let ran = git::command(&top, arguments)
			.env("GIT_INDEX_FILE", &index.0)
			.output();
		git::printed(arguments.first().copied().unwrap_or_default(), ran)
	};
	let (added, commit) = thread::scope(|scope| {
		let commit = scope.spawn(|| git::commit(&top, "HEAD"));
		let added = with_index(&["add", "--update", "--", "."]);
		(added, commit.join().ok().flatten())
	});
	added?;
	let tree = String::from_utf8_lossy(&with_index(&["write-tree"])?)
		.trim()
		.to_owned();
	let asked = ["ls-files", "--others", "--exclude-standard", "-z"];
	let unknown = with_index(&asked)?;
	let unknown: Vec<String> = unknown
		.split(|&byte| byte == 0)
		.filter(|path| !path.is_empty() && !path.contains(&b'\n'))
		.map(|path| String::from_utf8_lossy(path).into_owned())
		// An editor changes its own all the time, and no result by it.
		.filter(|path| !git::is_for_tools(&top, path))
		.take(MOST_UNTRACKED)
		// A repository within this one is listed as a folder.
		.filter(|path| !path.ends_with('/'))
		// Nor has a link a content of its own; one that leads nowhere would
		// cost all the others theirs.
		.filter(|path| {
			fs::symlink_metadata(top.join(path)).is_ok_and(|it| it.is_file())
		})
		.collect();
	Ok(Code {
		tree,
		commit,
		untracked: hashes(&top, &unknown).unwrap_or_default(),
	})
}

/// The code of a commit.
#[must_use]
pub fn of_commit(root: &Path, commit: &str) -> Option<Code> {
	let name = format!("{commit}^{{tree}}");
	let tree = git::text(root, &["rev-parse", "--verify", "--quiet", &name]);
	Some(Code {
		tree: tree.ok().filter(|tree| !tree.is_empty())?,
		commit: Some(commit.to_owned()),
		untracked: BTreeMap::new(),
	})
}

/// How the code of a result compares with the code there is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Compared {
	/// It is the same.
	Same,
	/// These files differ.
	Older(Vec<String>),
	/// It cannot be told, since git no longer has the earlier tree.
	Unknown,
}

/// Compares the code of a result with that of now.
#[must_use]
pub fn compare(root: &Path, then: &Code, now: &Code) -> Compared {
	let mut differing = Vec::new();
	if then.tree != now.tree {
		let asked = [
			"diff-tree",
			"-r",
			"-z",
			"--no-renames",
			"--no-commit-id",
			&then.tree,
			&now.tree,
		];
		let Ok(said) =
			git::printed("diff-tree", git::command(root, &asked).output())
		else {
			return Compared::Unknown;
		};
		let said = String::from_utf8_lossy(&said).into_owned();
		let mut parts = said.split('\0').filter(|part| !part.is_empty());
		// `:<mode> <mode> <blob> <blob> <letter>`, and then the path.
		while let (Some(about), Some(path)) = (parts.next(), parts.next()) {
			let blob = about.split(' ').nth(3);
			// It was there before git knew it, just as it is now.
			let was_there =
				then.untracked.get(path).map(String::as_str) == blob;
			if !(was_there && blob.is_some()) {
				differing.push(path.to_owned());
			}
		}
	}
	for (path, hash) in &then.untracked {
		if now.untracked.get(path).is_some_and(|now| now != hash) {
			differing.push(path.clone());
		}
	}
	differing.sort();
	if differing.is_empty() {
		Compared::Same
	} else {
		Compared::Older(differing)
	}
}
