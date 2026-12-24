//! What git says. It is never needed: without it, a project is a folder.

use std::{
	io,
	path::{Path, PathBuf},
	process::{Command, Output, Stdio},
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
	let why = String::from_utf8_lossy(&ran.stderr);
	Err(format!("git {what}: {}", why.trim()))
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
fn path_of(bytes: &[u8]) -> PathBuf {
	use std::os::unix::ffi::OsStrExt;
	std::ffi::OsStr::from_bytes(bytes).into()
}

/// A path as git printed it. On Windows that is always text.
#[cfg(not(unix))]
fn path_of(bytes: &[u8]) -> PathBuf {
	String::from_utf8_lossy(bytes).into_owned().into()
}
