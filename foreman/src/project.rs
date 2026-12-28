//! Which project a folder belongs to.
//!
//! A project is a repository with all its worktrees, known by the path of its
//! main checkout, or outside a repository the folder itself. The ledger names
//! projects the same way, so that both speak of the same one.

use std::{
	fs,
	path::{Path, PathBuf},
};

use crate::{
	git,
	trouble::{Result, Trouble, refused},
};

/// A path as git prints it on Windows, `C:/work` for the `\\?\C:\work` that
/// resolving links gives, and `//server/share` for a shared folder's.
fn windows_path(path: &str) -> String {
	let plain = path.strip_prefix(r"\\?\UNC\").map_or_else(
		|| path.strip_prefix(r"\\?\").unwrap_or(path).to_owned(),
		|share| format!(r"\\{share}"),
	);
	let mut plain = plain.replace('\\', "/");
	while plain.len() > 1 && plain.ends_with('/') {
		plain.pop();
	}
	if plain.len() == 2 && plain.ends_with(':') {
		plain.push('/');
	}
	if plain.as_bytes().get(1) == Some(&b':')
		&& let Some(drive) = plain.get_mut(..1)
	{
		drive.make_ascii_uppercase();
	}
	plain
}

/// The last folder of a project's path.
#[must_use]
pub fn name(root: &str) -> String {
	let name = Path::new(root).file_name();
	name.map_or_else(|| root.to_owned(), |it| it.to_string_lossy().into_owned())
}

/// A path as the record holds it, so that one folder is written one way.
#[must_use]
pub fn written(path: &Path) -> String {
	let path = path.to_string_lossy();
	if cfg!(windows) {
		windows_path(&path)
	} else {
		path.into_owned()
	}
}

/// A folder that is there, with its links resolved, as the record holds it.
///
/// # Errors
/// That there is no such folder.
pub fn real(folder: &Path) -> Result<String> {
	match fs::canonicalize(folder) {
		Ok(path) if path.is_dir() => Ok(written(&path)),
		Ok(_) => refused(format!("{} is no folder", folder.display())),
		Err(error) => Err(Trouble::File(
			format!("there is no folder {}", folder.display()),
			error,
		)),
	}
}

/// The project that a folder is in.
///
/// # Errors
/// That the folder is not there, or that git would not say which repository it
/// is in: each of its folders would else be a project of its own.
pub fn of(folder: &Path) -> Result<String> {
	let real_folder = real(folder)?;
	let asked = ["rev-parse", "--show-toplevel", "--absolute-git-dir"];
	let said = match git::text(Path::new(&real_folder), &asked) {
		Ok(said) => said,
		Err(why) => {
			let is_inside = Path::new(&real_folder)
				.ancestors()
				.any(|above| above.join(".git").exists());
			return if is_inside { Err(why) } else { Ok(real_folder) };
		}
	};
	let mut lines = said.lines();
	let Some(top) = lines.next().filter(|top| Path::new(top).is_absolute())
	else {
		return Ok(real_folder);
	};
	// A linked worktree's own folder is `<main>/.git/worktrees/<name>`.
	let main = lines.next().and_then(|own| {
		let (main, name) = own.rsplit_once("/.git/worktrees/")?;
		(!main.is_empty() && !name.contains('/')).then_some(main)
	});
	let root = PathBuf::from(main.unwrap_or(top));
	Ok(fs::canonicalize(&root)
		.map_or_else(|_| written(&root), |it| written(&it)))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_windows_path_is_written_as_git_prints_it() {
		let cases = [
			(r"\\?\C:\work\app", "C:/work/app"),
			(r"c:\work\app\", "C:/work/app"),
			(r"\\?\UNC\server\share\app", "//server/share/app"),
			(r"C:\", "C:/"),
		];
		for (given, expected) in cases {
			assert_eq!(windows_path(given), expected);
		}
	}
}
