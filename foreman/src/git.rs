//! What git says of a project. Nothing here fetches, makes a ref, or touches
//! the index or the files of a worktree.

use std::{
	collections::HashSet,
	fs,
	path::{Path, PathBuf},
	process::{Command, Output, Stdio},
};

use crate::{
	project::written,
	text::Moment,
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
		// A clone made without its files would fetch what is asked about.
		.env("GIT_NO_LAZY_FETCH", "1")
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

/// Whether a change that starts from `from`, a commit or a tree, holds all that
/// a branch has of its own since `base`: no commit of the branch's is in what it
/// starts from. What the main branch has is nobody's own.
#[must_use]
pub fn is_whole_since(
	folder: &Path,
	from: &str,
	base: &str,
	main: &[String],
) -> bool {
	let Some(from) = commit(folder, from) else {
		let tree = text(folder, &["rev-parse", &format!("{base}^{{tree}}")]);
		return tree.is_ok_and(|tree| tree == from);
	};
	let mut asked = vec!["rev-list", "--count", &from, "--not", base];
	asked.extend(main.iter().map(String::as_str));
	text(folder, &asked).is_ok_and(|count| count == "0")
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

/// Whether work was done on a branch itself since `base`, by what git noted of
/// its moves: a commit was made on it, or, for a wave's, another branch than the
/// main one was merged into it. One that was only moved on to commits of others
/// has none. Nor has one of which git noted nothing.
#[must_use]
pub fn has_own_work(
	root: &Path,
	(branch, tip): (&str, &str),
	base: &str,
	is_wave: bool,
) -> bool {
	let name = format!("refs/heads/{branch}");
	let asked = ["log", "-g", "--format=%H %gs", &name, "--"];
	let Ok(moves) = text(root, &asked) else {
		return false;
	};
	let range = format!("{base}..{tip}");
	let Ok(since) = text(root, &["rev-list", &range]) else {
		return false;
	};
	let since: HashSet<&str> = since.lines().collect();
	let main = main_branch(root);
	moves.lines().any(|line| {
		let Some((commit, how)) = line.split_once(' ') else {
			return false;
		};
		let is_made = ["commit", "cherry-pick", "am", "revert"]
			.iter()
			.any(|made| how.starts_with(made));
		let merged = how
			.strip_prefix("merge ")
			.and_then(|rest| rest.split(':').next())
			.is_some_and(|it| it != main && !it.ends_with(&format!("/{main}")));
		since.contains(commit) && (is_made || (is_wave && merged))
	})
}

/// Whether git knows a file as one of the repository it lies in, however its
/// name is written: a disk may take one letter case for the other. Links are
/// followed, as whoever reads the file does.
#[must_use]
pub fn is_tracked(file: &Path) -> bool {
	let knows = |file: &Path| {
		let (Some(folder), Some(name)) = (file.parent(), file.file_name())
		else {
			return false;
		};
		let name = format!(":(icase){}", name.to_string_lossy());
		let ran = command(folder, &["ls-files", "-z", "--", &name])
			.env("GIT_LITERAL_PATHSPECS", "0")
			.output();
		ran.is_ok_and(|ran| ran.status.success() && !ran.stdout.is_empty())
	};
	knows(file) || std::fs::canonicalize(file).is_ok_and(|real| knows(&real))
}

/// The files of a worktree that differ from its commit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Changes {
	/// Those that git keeps.
	pub known: usize,
	/// Those it does not know.
	pub unknown: usize,
}

impl Changes {
	/// How many there are.
	#[must_use]
	pub const fn all(self) -> usize {
		self.known + self.unknown
	}
}

/// Whether a file that git does not know was left by an editor or a build tool
/// for itself: opening a project in one makes them, and nobody commits them. A
/// configuration to run something is made by hand, and may be work.
#[must_use]
pub fn is_for_tools(worktree: &Path, name: &str) -> bool {
	let mut folders: Vec<&str> = name.split('/').collect();
	let file = folders.pop().unwrap_or_default();
	// What is Gradle's lies beside a build of it. Elsewhere it only has the name.
	let is_built = |above: &[&str]| {
		let above = worktree.join(above.join("/"));
		GRADLE.iter().any(|build| above.join(build).is_file())
	};
	(file == "local.properties" && is_built(&folders))
		|| folders.iter().enumerate().any(|(at, folder)| match *folder {
			".idea" => folders.get(at + 1) != Some(&"runConfigurations"),
			".gradle" | ".kotlin" => is_built(&folders[..at]),
			_ => false,
		})
		// Another's folder of that name may be work: Cargo marks its own.
		|| folders.iter().enumerate().any(|(at, folder)| {
			*folder == "target"
				&& worktree
					.join(folders[..=at].join("/"))
					.join("CACHEDIR.TAG")
					.is_file()
		})
}

/// Whether a file that git does not know is one that a build tool makes beside
/// a build that git does know: Cargo's lock, and Gradle's wrapper.
fn is_beside_build(worktree: &Path, name: &str, unknown: &[String]) -> bool {
	let (folder, file) = name.rsplit_once('/').unwrap_or(("", name));
	let (above, builds): (&str, &[&str]) = match file {
		"Cargo.lock" => (folder, &["Cargo.toml"]),
		"gradlew" | "gradlew.bat" => (folder, &GRADLE),
		"gradle-wrapper.jar"
		| "gradle-wrapper.properties"
		| "gradle-daemon-jvm.properties" => {
			let above = folder.strip_suffix("/wrapper").unwrap_or(folder);
			let Some(above) = above.strip_suffix("gradle") else {
				return false;
			};
			(above.trim_end_matches('/'), &GRADLE)
		}
		_ => return false,
	};
	builds.iter().any(|build| {
		let build = if above.is_empty() {
			(*build).to_owned()
		} else {
			format!("{above}/{build}")
		};
		worktree.join(&build).is_file() && !unknown.contains(&build)
	})
}

/// The files that a Gradle build is known by.
pub(crate) const GRADLE: [&str; 4] = [
	"settings.gradle.kts",
	"settings.gradle",
	"build.gradle.kts",
	"build.gradle",
];

/// A file of a worktree that differs from its commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loose {
	/// Its path from the worktree's folder on.
	pub name: String,
	/// Whether git keeps it.
	pub is_known: bool,
}

/// The files of a worktree that differ from its commit, without what editors
/// and build tools made for themselves.
///
/// # Errors
/// That git could not look, as where the folder is gone.
pub fn loose(worktree: &Path) -> Result<Vec<Loose>> {
	let asked = ["status", "--porcelain", "-z", "--untracked-files=all"];
	let said = printed("status", command(worktree, &asked).output())?;
	let mut found = Vec::new();
	let mut entries = said.split(|&byte| byte == 0);
	while let Some(entry) = entries.next().filter(|one| one.len() > 3) {
		// A renamed file's earlier name follows as an entry of its own.
		if matches!(entry.first(), Some(b'R' | b'C')) {
			entries.next();
		}
		let is_known = !entry.starts_with(b"??");
		// A repository or worktree within this one, such as an agent's own, is
		// named as a folder. It is work of its own, and no file of this.
		if !is_known && entry.ends_with(b"/") {
			continue;
		}
		let name = String::from_utf8_lossy(&entry[3..]).into_owned();
		found.push(Loose { name, is_known });
	}
	let unknown: Vec<String> = found
		.iter()
		.filter(|it| !it.is_known)
		.map(|it| it.name.clone())
		.collect();
	found.retain(|it| {
		it.is_known
			|| !(is_for_tools(worktree, &it.name)
				|| is_beside_build(worktree, &it.name, &unknown))
	});
	Ok(found)
}

/// How many files a worktree has that differ from its commit, as [`loose`]
/// gives them.
///
/// # Errors
/// That git could not look, as where the folder is gone.
pub fn changes(worktree: &Path) -> Result<Changes> {
	let all = loose(worktree)?;
	let known = all.iter().filter(|it| it.is_known).count();
	Ok(Changes {
		known,
		unknown: all.len() - known,
	})
}

/// The files that differ between two states, a commit or a tree each, among
/// those that some patterns name. Everywhere else a path is taken as written.
///
/// # Errors
/// That git could not tell, as where it does not have one of them any more.
pub fn differing(
	folder: &Path,
	(from, to): (&str, &str),
	patterns: &[String],
) -> Result<Vec<String>> {
	let mut asked =
		vec!["diff", "--name-only", "--no-renames", "-z", from, to, "--"];
	asked.extend(patterns.iter().map(String::as_str));
	let said = command(folder, &asked)
		.env("GIT_LITERAL_PATHSPECS", "0")
		.output();
	let said = printed("diff", said)?;
	let names = said.split(|&byte| byte == 0).filter(|it| !it.is_empty());
	Ok(names
		.map(|it| String::from_utf8_lossy(it).into_owned())
		.collect())
}

/// How many files that are not committed were changed in a worktree since a
/// moment; one that was deleted counts, as nobody can tell when.
#[must_use]
pub fn changed_since(worktree: &Path, since: Moment) -> usize {
	let is_since = |file: &Loose| {
		let at = std::fs::metadata(worktree.join(&file.name))
			.and_then(|it| it.modified())
			.ok()
			.and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
			.and_then(|at| i64::try_from(at.as_millis()).ok());
		at.is_none_or(|at| at >= since.0)
	};
	let all = loose(worktree).unwrap_or_default();
	all.iter().filter(|file| is_since(file)).count()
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

/// A worktree as git lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
	/// Its folder, as the record holds paths.
	pub folder: String,
	/// The commit it is at.
	pub head: Option<String>,
	/// The branch it has checked out; `None` for a detached commit.
	pub branch: Option<String>,
	/// Whether it has no files, being the repository alone.
	pub is_bare: bool,
	/// Whether somebody had git keep it.
	pub is_locked: bool,
	/// Whether its folder is not there.
	pub is_gone: bool,
}

/// All worktrees that git knows of, the main checkout first.
///
/// # Errors
/// That git could not tell.
pub fn listed(root: &Path) -> Result<Vec<Listed>> {
	let said = text(root, &["worktree", "list", "--porcelain"])?;
	let read = |entry: &str| {
		let folder = entry.lines().next()?.strip_prefix("worktree ")?;
		let folder = PathBuf::from(folder);
		let after = |start: &str| {
			let found = entry.lines().find_map(|it| it.strip_prefix(start));
			found.map(str::to_owned)
		};
		Some(Listed {
			folder: std::fs::canonicalize(&folder)
				.map_or_else(|_| written(&folder), |it| written(&it)),
			head: after("HEAD ").filter(|it| it.contains(|it| it != '0')),
			branch: after("branch refs/heads/"),
			is_bare: entry.lines().any(|it| it == "bare"),
			is_locked: after("locked").is_some(),
			is_gone: !folder.is_dir(),
		})
	};
	Ok(said.split("\n\n").filter_map(read).collect())
}

/// When a commit was made.
#[must_use]
pub fn committed_at(folder: &Path, commit: &str) -> Option<Moment> {
	let asked = ["log", "-1", "--format=%ct", "--end-of-options", commit];
	let seconds: i64 = text(folder, &asked).ok()?.parse().ok()?;
	Some(Moment(seconds * 1000))
}

/// What git is in the middle of in a worktree, `rebase`.
#[must_use]
pub fn under_way(worktree: &Path) -> Option<&'static str> {
	let own = text(worktree, &["rev-parse", "--absolute-git-dir"]).ok()?;
	let own = Path::new(&own);
	[
		("rebase-merge", "rebase"),
		("rebase-apply", "rebase"),
		("MERGE_HEAD", "merge"),
		("CHERRY_PICK_HEAD", "cherry-pick"),
		("REVERT_HEAD", "revert"),
		("BISECT_LOG", "bisect"),
	]
	.into_iter()
	.find_map(|(file, what)| own.join(file).exists().then_some(what))
}

/// Those of some folders of a worktree that git leaves out of everything.
#[must_use]
pub fn ignored(worktree: &Path, folders: &[&Path]) -> Vec<PathBuf> {
	// One command each time, whose answer is no more than what it was asked.
	let is_ignored = |folder: &&&Path| {
		command(worktree, &["check-ignore", "--quiet", "--"])
			.arg(folder)
			// This one command refuses it, and takes paths as names anyway.
			.env_remove("GIT_LITERAL_PATHSPECS")
			.stdout(Stdio::null())
			.stderr(Stdio::null())
			.status()
			.is_ok_and(|it| it.success())
	};
	let found = folders.iter().filter(is_ignored);
	found.map(|it| it.to_path_buf()).collect()
}

/// What lies in a worktree beside what git keeps.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Aside {
	/// What it is told to leave out: files, and folders as a whole.
	pub ignored: Vec<String>,
	/// What it does not know.
	pub unknown: Vec<String>,
}

/// Looks for what lies in a worktree that git has no copy of, from its folder
/// on.
///
/// # Errors
/// That git could not look.
pub fn aside(worktree: &Path) -> Result<Aside> {
	let asked = [
		"status",
		"--porcelain",
		"-z",
		"--ignored=matching",
		"--untracked-files=normal",
	];
	let said = printed("status", command(worktree, &asked).output())?;
	let mut aside = Aside::default();
	let mut entries = said.split(|&byte| byte == 0);
	while let Some(entry) = entries.next().filter(|one| one.len() > 3) {
		// A renamed file's earlier name follows as an entry of its own.
		if matches!(entry.first(), Some(b'R' | b'C')) {
			entries.next();
		}
		let name = String::from_utf8_lossy(&entry[3..]);
		let name = name.trim_end_matches('/').to_owned();
		match &entry[..2] {
			b"!!" => aside.ignored.push(name),
			b"??" => aside.unknown.push(name),
			_ => {}
		}
	}
	Ok(aside)
}

/// The files that differ from their commit though git was told to pass over
/// them, as people do with a configuration of their own: it says nothing of
/// them, and would not keep them either.
///
/// # Errors
/// That git could not look.
pub fn passed_over(worktree: &Path) -> Result<Vec<String>> {
	let asked = ["ls-files", "-v", "-z"];
	let said = printed("ls-files", command(worktree, &asked).output())?;
	let entries = said.split(|&byte| byte == 0).filter(|it| it.len() > 2);
	let passed = entries
		.filter(|it| it[0] == b'S' || it[0].is_ascii_lowercase())
		.map(|it| String::from_utf8_lossy(&it[2..]).into_owned());
	let differs = |name: &String| {
		// One that is not there is so in a checkout of some folders only.
		let path = worktree.join(name);
		if fs::symlink_metadata(&path).is_err() {
			return false;
		}
		let kept = text(worktree, &["rev-parse", &format!(":{name}")]);
		let there = text(worktree, &["hash-object", "--", name]);
		// Where that cannot be told, it is taken for somebody's work.
		!matches!((kept, there), (Ok(kept), Ok(there)) if kept == there)
	};
	Ok(passed.filter(differs).collect())
}

/// Whether a repository has something that is nowhere else, as far as it knows
/// itself: files that differ, or commits that no server and no tag has. One of
/// which that cannot be told has.
#[must_use]
pub fn has_work(repository: &Path) -> bool {
	// Its own settings are not to start a program here.
	let quiet = ["-c", "core.fsmonitor=false"];
	let is_empty = |asked: &[&str]| {
		let asked = [&quiet[..], asked].concat();
		text(repository, &asked).is_ok_and(|it| it.is_empty())
	};
	let own = [
		"rev-list",
		"-n1",
		"HEAD",
		"--all",
		"--not",
		"--remotes",
		"--tags",
	];
	!(is_empty(&["status", "--porcelain"])
		&& is_empty(&own)
		&& passed_over(repository).is_ok_and(|it| it.is_empty()))
}

/// Whether a branch has a commit, here or on a server.
#[must_use]
pub fn is_in_a_branch(root: &Path, commit: &str) -> bool {
	let asked = [
		"for-each-ref",
		"--count=1",
		"--contains",
		commit,
		"refs/heads",
		"refs/remotes",
	];
	text(root, &asked).is_ok_and(|it| !it.is_empty())
}
