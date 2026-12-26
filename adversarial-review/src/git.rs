//! What git says. It is never needed: without it, a project is a folder.

use std::{
	collections::HashSet,
	io::{self, Write},
	path::{Path, PathBuf},
	process::{Command, Output, Stdio},
	thread,
};

use crate::path;

/// Runs git in a folder. Paths it is given are names, never patterns.
///
/// # Errors
/// That it cannot be started, as where there is none.
pub(crate) fn run(folder: &Path, arguments: &[&str]) -> io::Result<Output> {
	command(folder, arguments).output()
}

/// What git prints for paths that are patterns, as `:(exclude)` begins one. It
/// must succeed.
pub(crate) fn output_by_patterns(
	folder: &Path,
	arguments: &[&str],
) -> Result<Vec<u8>, String> {
	let mut command = command(folder, arguments);
	command.env("GIT_LITERAL_PATHSPECS", "0");
	printed(arguments, command.output())
}

/// What git prints when it is given this index in place of the folder's own. It
/// must succeed.
pub(crate) fn output_with_index(
	folder: &Path,
	index: &Path,
	arguments: &[&str],
) -> Result<Vec<u8>, String> {
	let mut command = command(folder, arguments);
	command.env("GIT_INDEX_FILE", index);
	let what = arguments.iter().find(|word| !is_setting(word));
	printed(what.map_or(&[], std::slice::from_ref), command.output())
}

/// Whether a word gives git a setting, and is not what it is to do.
fn is_setting(word: &str) -> bool {
	word == "-c" || word.contains('=')
}

/// The command that runs git in a folder.
fn command(folder: &Path, arguments: &[&str]) -> Command {
	let mut command = Command::new("git");
	command
		.arg("-C")
		.arg(folder)
		.args(arguments)
		// Its words are looked at, so they must be the ones known here.
		.env("LC_ALL", "C")
		.env("GIT_LITERAL_PATHSPECS", "1")
		// Only to look is not to write: git would else bring the person's
		// index up to date on the way.
		.env("GIT_OPTIONAL_LOCKS", "0")
		.stdin(Stdio::null());
	command
}

/// What git printed for a command that must succeed.
pub(crate) fn output(
	folder: &Path,
	arguments: &[&str],
) -> Result<Vec<u8>, String> {
	printed(arguments, run(folder, arguments))
}

/// What git printed, or why it could not do what these arguments ask.
fn printed(
	arguments: &[&str],
	ran: io::Result<Output>,
) -> Result<Vec<u8>, String> {
	let what = arguments.first().copied().unwrap_or_default();
	let ran =
		ran.map_err(|error| format!("git {what} could not be run: {error}"))?;
	if ran.status.success() {
		return Ok(ran.stdout);
	}
	// A refusal is told in one line.
	let why = String::from_utf8_lossy(&ran.stderr);
	let why: Vec<&str> = why.trim().lines().map(str::trim).collect();
	Err(format!("git {what}: {}", why.join("; ")))
}

/// The root of the repository a folder is in, as git writes it; `None` where
/// there is none, or no git.
///
/// # Errors
/// That git cannot be started where there is one, or that it refuses the
/// repository, as one that is another person's. To read
/// it as a plain folder would bring in every file it ignores.
pub fn root(folder: &Path) -> Result<Option<PathBuf>, String> {
	let ran = match run(folder, &["rev-parse", "--show-toplevel"]) {
		Err(error) if error.kind() == io::ErrorKind::NotFound => {
			return Ok(None);
		}
		ran => ran.map_err(|error| format!("git could not be run: {error}"))?,
	};
	let why = String::from_utf8_lossy(&ran.stderr);
	if why.contains("not a git repository") {
		return Ok(None);
	}
	if !ran.status.success() {
		return Err(format!("git: {}", why.trim()));
	}
	let line = ran.stdout.strip_suffix(b"\n").unwrap_or(&ran.stdout);
	Ok(Some(path::as_stored(&path::real(&path_of(line)))))
}

/// A path as git printed it, whose bytes on Unix need not be text.
#[cfg(unix)]
pub(crate) fn path_of(bytes: &[u8]) -> PathBuf {
	use std::os::unix::ffi::OsStrExt;
	std::ffi::OsStr::from_bytes(bytes).into()
}

/// A path as git printed it. On Windows that is always text.
#[cfg(not(unix))]
pub(crate) fn path_of(bytes: &[u8]) -> PathBuf {
	String::from_utf8_lossy(bytes).into_owned().into()
}

/// Whether git ignores a path by its rules, though something in it be tracked.
pub(crate) fn is_ignored(root: &Path, path: &str) -> bool {
	// This command refuses to be told that paths are names.
	command(root, &["check-ignore", "-q", "--no-index", "--", path])
		.env("GIT_LITERAL_PATHSPECS", "0")
		.output()
		.is_ok_and(|ran| ran.status.success())
}

/// Which of these paths, from the root of a repository, git ignores. None
/// where git does not say.
pub(crate) fn ignored(root: &Path, paths: &[String]) -> HashSet<String> {
	let asked = || -> io::Result<Vec<u8>> {
		let mut command = command(root, &["check-ignore", "-z", "--stdin"]);
		let mut child = command
			// As for [`is_ignored`].
			.env("GIT_LITERAL_PATHSPECS", "0")
			.stdin(Stdio::piped())
			.stdout(Stdio::piped())
			.stderr(Stdio::null())
			.spawn()?;
		let given = paths.join("\0");
		let stdin = child.stdin.take();
		// It may print before it has read it all.
		thread::scope(|scope| {
			scope.spawn(move || {
				stdin.map(|mut stdin| stdin.write_all(given.as_bytes()))
			});
			Ok(child.wait_with_output()?.stdout)
		})
	};
	let said = asked().unwrap_or_default();
	let names = said.split(|&byte| byte == 0).map(path::text);
	names.filter(|name| !name.is_empty()).collect()
}
