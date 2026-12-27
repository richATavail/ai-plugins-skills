//! What git says of a project. Nothing here fetches, makes a ref, or touches
//! the index or the files of a worktree.

use std::{
	collections::HashSet,
	path::{Path, PathBuf},
	process::{Command, Output, Stdio},
};

use crate::{
	project::written,
	trouble::{Result, Trouble},
};

/// The command that runs git in a folder. Paths it is given are names, never
/// patterns.
pub(crate) fn command(folder: &Path, arguments: &[&str]) -> Command {
	let mut command = Command::new("git");
	command
		.arg("-C")
		.arg(folder)
		.args(arguments)
		// Set around this program, these would name another repository.
		.env_remove("GIT_DIR")
		.env_remove("GIT_WORK_TREE")
		.env_remove("GIT_COMMON_DIR")
		.env_remove("GIT_INDEX_FILE")
		// Its words are looked at, so they must be the ones known here.
		.env("LC_ALL", "C")
		.env("GIT_LITERAL_PATHSPECS", "1")
		// Only to look is not to write.
		.env("GIT_OPTIONAL_LOCKS", "0")
		.stdin(Stdio::null());
	command
}

/// What git printed, or why it could not do what these arguments ask.
pub(crate) fn printed(
	what: &str,
	ran: std::io::Result<Output>,
) -> Result<Vec<u8>> {
	let ran = ran.map_err(|error| {
		Trouble::File(format!("git {what} could not be run"), error)
	})?;
	if ran.status.success() {
		return Ok(ran.stdout);
	}
	let why = String::from_utf8_lossy(&ran.stderr);
	let why: Vec<&str> = why.trim().lines().map(str::trim).collect();
	Err(Trouble::Git(format!("git {what}: {}", why.join("; "))))
}

/// What git prints as text, without the last line's end.
///
/// # Errors
/// That git could not be run or did not do it.
pub fn text(folder: &Path, arguments: &[&str]) -> Result<String> {
	let what = arguments.first().copied().unwrap_or_default();
	let said = printed(what, command(folder, arguments).output())?;
	Ok(String::from_utf8_lossy(&said).trim_end().to_owned())
}

/// The commit that a name stands for; `None` where there is none.
#[must_use]
pub fn commit(folder: &Path, name: &str) -> Option<String> {
	let name = format!("{name}^{{commit}}");
	let asked = [
		"rev-parse",
		"--verify",
		"--quiet",
		"--end-of-options",
		&name,
	];
	text(folder, &asked).ok().filter(|said| !said.is_empty())
}

/// The commit at the tip of a branch; `None` where there is no such branch.
#[must_use]
pub fn tip(folder: &Path, branch: &str) -> Option<String> {
	commit(folder, &format!("refs/heads/{branch}"))
}

/// The name of the project's main branch: the one its remote names as its
/// default, else `main` or `master`, whichever there is.
#[must_use]
pub fn main_branch(root: &Path) -> String {
	let asked = ["symbolic-ref", "--quiet", "refs/remotes/origin/HEAD"];
	if let Ok(said) = text(root, &asked)
		&& let Some(name) = said.strip_prefix("refs/remotes/origin/")
	{
		return name.to_owned();
	}
	let has_only_master =
		tip(root, "main").is_none() && tip(root, "master").is_some();
	if has_only_master { "master" } else { "main" }.to_owned()
}

/// The tips of the main branch, here and as last fetched. One may be ahead of
/// the other.
#[must_use]
pub fn main_tips(root: &Path) -> Vec<String> {
	let name = main_branch(root);
	let mut tips = Vec::new();
	for name in [
		format!("refs/heads/{name}"),
		format!("refs/remotes/origin/{name}"),
	] {
		if let Some(tip) = commit(root, &name)
			&& !tips.contains(&tip)
		{
			tips.push(tip);
		}
	}
	tips
}

/// Whether one commit is in the history of another.
#[must_use]
pub fn is_in(folder: &Path, earlier: &str, later: &str) -> bool {
	text(folder, &["merge-base", "--is-ancestor", earlier, later]).is_ok()
}

/// Where a branch left another.
#[must_use]
pub fn parting(folder: &Path, one: &str, other: &str) -> Option<String> {
	text(folder, &["merge-base", one, other]).ok()
}

/// How many commits `later` has that `earlier` has not.
#[must_use]
pub fn ahead(folder: &Path, earlier: &str, later: &str) -> usize {
	let range = format!("{earlier}..{later}");
	text(folder, &["rev-list", "--count", &range])
		.ok()
		.and_then(|said| said.parse().ok())
		.unwrap_or(0)
}

/// The commit that brought `commit` into the branch whose tip is `tip`: the
/// oldest on that branch's own line that has it. That is the merge, or the
/// commit itself where the branch was moved on to it.
#[must_use]
pub fn brought_by(folder: &Path, commit: &str, tip: &str) -> Option<String> {
	if !is_in(folder, commit, tip) {
		return None;
	}
	let range = format!("{commit}..{tip}");
	let line = text(folder, &["rev-list", "--first-parent", &range]).ok()?;
	let having = ["rev-list", "--ancestry-path", &range];
	let having = text(folder, &having).ok()?;
	let having: HashSet<&str> = having.lines().collect();
	let first = line.lines().rfind(|one| having.contains(one));
	let Some(first) = first else {
		return Some(commit.to_owned());
	};
	// Moved on to: the commit is itself on the branch's line.
	let parent = format!("{first}^1");
	let is_on_line = self::commit(folder, &parent).as_deref() == Some(commit);
	Some(if is_on_line { commit } else { first }.to_owned())
}

/// How many files a worktree has that differ from its commit, those that git
/// does not know among them.
///
/// # Errors
/// That git could not look, as where the folder is gone.
pub fn changes(worktree: &Path) -> Result<usize> {
	let asked = ["status", "--porcelain", "-z", "--untracked-files=all"];
	let said = printed("status", command(worktree, &asked).output())?;
	let mut count = 0;
	let mut entries = said.split(|&byte| byte == 0);
	while let Some(entry) = entries.next().filter(|one| !one.is_empty()) {
		count += 1;
		// A renamed file's earlier name follows as an entry of its own.
		if matches!(entry.first(), Some(b'R' | b'C')) {
			entries.next();
		}
	}
	Ok(count)
}

/// A worktree of the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worktree {
	/// Its folder, as the record holds paths.
	pub folder: String,
	/// The branch it has checked out; `None` for a detached commit.
	pub branch: Option<String>,
}

/// The project's worktrees that are there, the main checkout among them.
#[must_use]
pub fn worktrees(root: &Path) -> Vec<Worktree> {
	let Ok(said) = text(root, &["worktree", "list", "--porcelain"]) else {
		return Vec::new();
	};
	let read = |entry: &str| {
		let folder = entry.lines().next()?.strip_prefix("worktree ")?;
		let folder = PathBuf::from(folder);
		let branch = entry
			.lines()
			.find_map(|line| line.strip_prefix("branch refs/heads/"));
		folder.is_dir().then(|| Worktree {
			folder: std::fs::canonicalize(&folder)
				.map_or_else(|_| written(&folder), |it| written(&it)),
			branch: branch.map(str::to_owned),
		})
	};
	said.split("\n\n").filter_map(read).collect()
}
