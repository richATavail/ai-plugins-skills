//! Which project a folder belongs to.
//!
//! The plugin names a project by the top of its repository, a linked working
//! tree counting as the one it is linked to, and outside a repository by the
//! folder itself. Both programs must come to the same name, or a person would
//! see one project twice.

use std::{
	fs,
	path::{Path, PathBuf},
	process::Command,
};

use crate::{input::Refusal, text::plain_line};

/// A project, as the ledger names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
	/// Its folder's absolute path, links resolved.
	pub root: String,
	/// The address its repository pushes to.
	pub remote: Option<String>,
}

/// What asking git came to.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Said {
	/// What it printed.
	Answer(String),
	/// Why it had no answer, as it gives it.
	Failure(String),
}

/// Asks git about a folder.
///
/// # Errors
/// When `git` itself cannot be run.
fn git(folder: &str, arguments: &[&str]) -> std::io::Result<Said> {
	let output = Command::new("git")
		.args(["-C", folder])
		.args(arguments)
		// Set in the process's own surroundings, these would name another
		// repository than the folder's.
		.env_remove("GIT_DIR")
		.env_remove("GIT_WORK_TREE")
		.env_remove("GIT_COMMON_DIR")
		// Its reasons are told apart by their words.
		.env("LC_ALL", "C")
		.output()?;
	let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
	Ok(if output.status.success() {
		Said::Answer(text(&output.stdout))
	} else {
		Said::Failure(text(&output.stderr))
	})
}

/// Whether git's reason is that the folder is in no working tree, rather than
/// that it could not tell.
fn is_outside(why: &str) -> bool {
	why.contains("not a git repository")
		|| why.contains("must be run in a work tree")
}

/// The working tree a linked one's git folder is inside of, from
/// `<tree>/.git/worktrees/<name>`.
fn main_tree(git_folder: &str) -> Option<&str> {
	let (tree, name) = git_folder.rsplit_once("/.git/worktrees/")?;
	(!tree.is_empty() && !name.is_empty() && !name.contains('/'))
		.then_some(tree)
}

/// Whether the folder or one above it is a repository's top.
fn is_in_repository(folder: &Path) -> bool {
	folder.ancestors().any(|above| above.join(".git").exists())
}

/// A path as the ledger writes it: on Windows as git prints one, which is what
/// is compared, and elsewhere as it is.
pub(crate) fn written(path: &str) -> String {
	if cfg!(windows) {
		windows_path(path)
	} else {
		path.to_owned()
	}
}

/// A path of Windows' own as git prints it: `C:/work`, for the `\\?\C:\work`
/// that resolving links gives, and `//server/share` for a shared folder's.
fn windows_path(path: &str) -> String {
	let plain = path.strip_prefix(r"\\?\UNC\").map_or_else(
		|| path.strip_prefix(r"\\?\").unwrap_or(path).to_owned(),
		|share| format!(r"\\{share}"),
	);
	let mut plain = plain.replace('\\', "/");
	// A drive's top ends in a slash and nothing else does, however it is given.
	while plain.len() > 1 && plain.ends_with('/') {
		plain.pop();
	}
	if plain.len() == 2 && plain.ends_with(':') {
		plain.push('/');
	}
	// The same drive is given in either case, and a project has one name.
	if plain.as_bytes().get(1) == Some(&b':')
		&& let Some(drive) = plain.get_mut(..1)
	{
		drive.make_ascii_uppercase();
	}
	plain
}

/// The folder as given, absolute and there, with its links resolved.
fn real_folder(folder: &str) -> Result<PathBuf, Refusal> {
	if !Path::new(folder).is_absolute() {
		return Err(Refusal(format!(
			"folder must be an absolute path, not {}.",
			plain_line(folder)
		)));
	}
	fs::canonicalize(folder)
		.ok()
		.filter(|path| path.is_dir())
		.ok_or_else(|| {
			Refusal(format!("There is no folder {}.", plain_line(folder)))
		})
}

/// The project that `folder` is in.
///
/// # Errors
/// A folder that is not an absolute path or is not there, and one in a
/// repository on a machine where `git` cannot be run: its subfolders would
/// each become a project of their own. The same goes for one that `git` will
/// not tell of, as where another user owns it.
pub fn project_of(folder: &str) -> Result<Project, Refusal> {
	project_with(folder, git)
}

/// [`project_of`], asking `git` through `ask`, which tests replace.
fn project_with(
	folder: &str,
	ask: impl Fn(&str, &[&str]) -> std::io::Result<Said>,
) -> Result<Project, Refusal> {
	let path = real_folder(folder)?;
	let Some(real) = path.to_str().map(written) else {
		return Err(Refusal(format!(
			"The path of {} is not text the ledger can hold.",
			plain_line(folder)
		)));
	};
	let outside = || Project {
		root: real.clone(),
		remote: None,
	};
	let places = ["rev-parse", "--show-toplevel", "--absolute-git-dir"];
	let untold = |why: &str| {
		Refusal(format!(
			"{} is in a git repository, and git did not say which: {}. The \
			 person can put that right; until then the ledger cannot tell \
			 which project this is.",
			plain_line(folder),
			plain_line(why).trim_end_matches('.')
		))
	};
	let said = match ask(&real, &places) {
		Ok(Said::Answer(said)) => said,
		Ok(Said::Failure(why)) => {
			if is_outside(&why) || !is_in_repository(&path) {
				return Ok(outside());
			}
			return Err(untold(why.lines().next().unwrap_or_default()));
		}
		Err(why) if is_in_repository(&path) => {
			return Err(untold(&format!("it could not be run ({why})")));
		}
		Err(_) => return Ok(outside()),
	};
	let mut lines = said.lines();
	// An option some version of git does not know is printed back as if it
	// were the answer, so only a whole path is taken.
	let Some(tree) = lines.next().filter(|tree| Path::new(tree).is_absolute())
	else {
		return Ok(outside());
	};
	let root = written(lines.next().and_then(main_tree).unwrap_or(tree));
	let remote = match ask(&real, &["remote", "get-url", "--push", "origin"]) {
		Ok(Said::Answer(address)) => Some(address.trim().to_owned())
			.filter(|address| !address.is_empty()),
		_ => None,
	};
	Ok(Project { root, remote })
}

#[cfg(test)]
mod tests {
	use std::io;

	use tempfile::TempDir;

	use super::*;

	/// A folder of the test's own, by its real path: the system's temporary
	/// folder is itself reached through a link on macOS.
	fn folder() -> (TempDir, PathBuf) {
		let held = TempDir::new().expect("a folder can be made");
		let path = held.path().canonicalize().expect("it is there");
		(held, path)
	}

	/// A path as the ledger writes it.
	fn text(path: &Path) -> String {
		written(path.to_str().expect("the test's paths are text"))
	}

	/// Runs git in a folder, for a test to set up a repository.
	fn run(folder: &Path, arguments: &[&str]) {
		let said = git(&text(folder), arguments).expect("git can be run");
		assert!(matches!(said, Said::Answer(_)), "{arguments:?}: {said:?}");
	}

	/// A repository with one commit, which a linked tree needs.
	fn repository(at: &Path) {
		fs::create_dir_all(at).expect("a folder can be made");
		run(at, &["init", "-q"]);
		run(
			at,
			&[
				"-c",
				"user.name=t",
				"-c",
				"user.email=t@example.test",
				"-c",
				"commit.gpgsign=false",
				"commit",
				"-q",
				"--allow-empty",
				"-m",
				"first",
			],
		);
	}

	/// An agent may work anywhere in a repository, and all of it is one
	/// project, with where it pushes to.
	#[test]
	fn a_subfolder_belongs_to_its_repository() {
		let (_held, top) = folder();
		repository(&top);
		let address = "https://example.test/o/r.git";
		run(&top, &["remote", "add", "origin", address]);
		let below = top.join("a/b");
		fs::create_dir_all(&below).expect("a folder can be made");
		let expected = Project {
			root: text(&top),
			remote: Some(address.to_owned()),
		};
		assert_eq!(project_of(&text(&below)), Ok(expected));
	}

	/// Agents are often given a working tree of their own; the person sees
	/// the one project.
	#[test]
	fn a_linked_tree_belongs_to_the_main_one() {
		let (_held, top) = folder();
		let (main, linked) = (top.join("main"), top.join("linked"));
		repository(&main);
		run(&main, &["worktree", "add", "-q", &text(&linked)]);
		let project = project_of(&text(&linked)).expect("it is a project");
		assert_eq!(project.root, text(&main));
	}

	/// Every spelling of a folder's path must come to the one that git
	/// gives it, or one project would be shown as several.
	#[test]
	fn a_windows_path_is_written_as_git_prints_it() {
		#[derive(serde::Deserialize)]
		struct Case {
			given: String,
			written: String,
		}
		let cases = Path::new(env!("CARGO_MANIFEST_DIR"))
			.join("../contract/ledger-pane/paths/windows.json");
		let cases = fs::read_to_string(cases).expect("the cases are there");
		let cases: Vec<Case> =
			serde_json::from_str(&cases).expect("the cases read");
		assert!(!cases.is_empty());
		for Case { given, written } in cases {
			assert_eq!(windows_path(&given), written, "{given}");
		}
	}

	/// Work outside any repository is filed by the folder it is done in.
	#[test]
	fn outside_a_repository_it_is_the_folder_itself() {
		let (_held, top) = folder();
		let below = top.join("a b");
		fs::create_dir(&below).expect("a folder can be made");
		let expected = Project {
			root: text(&below),
			remote: None,
		};
		assert_eq!(project_of(&text(&below)), Ok(expected));
	}

	/// Claude Code gives a session's folder with its links resolved, so one
	/// reached through a link must not become a project of its own. Windows
	/// lets only some users make a link.
	#[cfg(unix)]
	#[test]
	fn a_folder_reached_through_a_link_is_the_real_one() {
		let (_held, top) = folder();
		let (real, link) = (top.join("real"), top.join("link"));
		fs::create_dir(&real).expect("a folder can be made");
		std::os::unix::fs::symlink(&real, &link).expect("a link can be made");
		let expected = Project {
			root: text(&real),
			remote: None,
		};
		assert_eq!(project_of(&text(&link)), Ok(expected));
	}

	/// A folder that names nothing would file work where no one looks.
	#[test]
	fn a_folder_that_is_none_is_refused() {
		let (_held, top) = folder();
		let file = top.join("file");
		fs::write(&file, "").expect("a file can be written");
		let words = |folder: &str| {
			project_of(folder).expect_err("it names no folder").0
		};
		assert!(words("work/here").contains("absolute"));
		assert!(words("~/work").contains("absolute"));
		assert!(words(&text(&top.join("gone"))).contains("no folder"));
		assert!(words(&text(&file)).contains("no folder"));
	}

	/// Without git, a subfolder would pass for a project; outside a
	/// repository nothing needs git.
	#[test]
	fn without_git_a_repository_is_refused_and_no_other_folder() {
		let absent =
			|_: &str, _: &[&str]| Err(io::Error::from(io::ErrorKind::NotFound));
		let (_held, top) = folder();
		assert!(project_with(&text(&top), absent).is_ok());
		fs::create_dir(top.join(".git")).expect("a folder can be made");
		let below = top.join("a");
		fs::create_dir(&below).expect("a folder can be made");
		let refused = project_with(&text(&below), absent);
		assert!(refused.is_err_and(|no| no.0.contains("git")));
	}

	/// Git may be there and still not tell, as before the person has accepted
	/// a license or where another user owns the repository. A subfolder must
	/// not become a project for that.
	#[test]
	fn a_repository_git_will_not_tell_of_is_refused() {
		let failing = |why: &'static str| {
			move |_: &str, _: &[&str]| Ok(Said::Failure(why.to_owned()))
		};
		let (_held, top) = folder();
		fs::create_dir(top.join(".git")).expect("a folder can be made");
		let below = top.join("a");
		fs::create_dir(&below).expect("a folder can be made");
		let license = "You have not agreed to the license.\nRun this.";
		let refused = project_with(&text(&below), failing(license))
			.expect_err("it cannot be told");
		assert!(refused.0.contains("agreed to the license. The person"));
		// Something else is named `.git` there, or the folder is git's own.
		for why in [
			"fatal: not a git repository (or any of the parent directories)",
			"fatal: this operation must be run in a work tree",
		] {
			let project = project_with(&text(&below), failing(why));
			assert_eq!(project.map(|one| one.root), Ok(text(&below)));
		}
	}
}
