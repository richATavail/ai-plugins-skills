//! Paths: as the disk has them, and as they stand in a run's files.
//!
//! There a path starts from the project's root and has `/` between its parts
//! on every system; the root itself is an empty text. A name that is no text,
//! as Unix allows, cannot stand in those files. It is still named: each byte
//! that is none is held as a character of Unicode's last private range, and
//! [`shown`] writes it as `\xff`.

use std::{
	ffi::OsStr,
	fs,
	path::{Component, Path, PathBuf},
};

/// What is added to a byte that is no text to hold it as a character.
const HELD: u32 = 0x10_f000;

/// A name's text, with what is none held; see above.
#[cfg(unix)]
pub(crate) fn text_of(name: &OsStr) -> String {
	use std::os::unix::ffi::OsStrExt;
	text(name.as_bytes())
}

/// A name's text, with what is none held; see above. On Windows a name may
/// have half of a pair of characters, which is held as one such byte.
#[cfg(not(unix))]
pub(crate) fn text_of(name: &OsStr) -> String {
	name.to_str().map_or_else(
		|| {
			let held = char::from_u32(HELD + 0xff).unwrap_or_default();
			name.to_string_lossy()
				.replace('\u{fffd}', &held.to_string())
		},
		str::to_owned,
	)
}

/// The text of bytes that git printed, with what is none held.
pub(crate) fn text(bytes: &[u8]) -> String {
	let mut text = String::with_capacity(bytes.len());
	for chunk in bytes.utf8_chunks() {
		text.push_str(chunk.valid());
		let held = chunk.invalid().iter();
		text.extend(
			held.filter_map(|&byte| char::from_u32(HELD + u32::from(byte))),
		);
	}
	text
}

/// The byte that a character holds, if it does.
fn held(c: char) -> Option<u32> {
	u32::from(c).checked_sub(HELD).filter(|byte| *byte <= 0xff)
}

/// A path as it can be written, with `\xff` for what is no text.
pub(crate) fn shown(path: &str) -> String {
	let mut shown = String::with_capacity(path.len());
	for c in path.chars() {
		match held(c) {
			Some(byte) => shown.push_str(&format!("\\x{byte:02x}")),
			None => shown.push(c),
		}
	}
	shown
}

/// Whether a path can stand on a line of its own in a list of files: it is
/// text, and holds nothing that any program takes for a line's end.
pub(crate) fn is_listable(path: &str) -> bool {
	!path.chars().any(|c| {
		held(c).is_some()
			|| matches!(
				c,
				'\n'..='\r'
					| '\u{1c}'..='\u{1e}'
					| '\u{85}' | '\u{2028}'
					| '\u{2029}'
			)
	})
}

/// An absolute path with every link in it followed. Where that cannot be
/// done, it is given back.
pub(crate) fn real(path: &Path) -> PathBuf {
	path.canonicalize()
		.map_or_else(|_| path.to_owned(), |real| plain(&real))
}

/// A path without the `\\?\` that Windows puts before one it looked up, which
/// other programs do not take.
pub(crate) fn plain(path: &Path) -> PathBuf {
	let Some(rest) = path.to_str().and_then(|text| text.strip_prefix(r"\\?\"))
	else {
		return path.to_owned();
	};
	rest.strip_prefix(r"UNC\")
		.map_or_else(|| rest.into(), |share| format!(r"\\{share}").into())
}

/// Spells an absolute path as the disk does.
///
/// Where names are matched in any letter case, `SRC` opens `src`. Left as it
/// was typed, it would be neither git's path nor that of another choice.
pub(crate) fn as_stored(path: &Path) -> PathBuf {
	let mut stored = PathBuf::new();
	for part in path.components() {
		let Component::Normal(name) = part else {
			// A drive's letter is the only part of these with a case.
			let text = part.as_os_str().to_string_lossy();
			stored.push(if text.ends_with(':') && text.len() == 2 {
				text.to_uppercase()
			} else {
				text.into_owned()
			});
			continue;
		};
		let names = fs::read_dir(&stored).into_iter().flatten().flatten();
		let names: Vec<_> = names.map(|entry| entry.file_name()).collect();
		let folded = name.to_string_lossy().to_lowercase();
		let actual = if names.iter().any(|one| one == name) {
			None
		} else {
			names
				.iter()
				.find(|one| one.to_string_lossy().to_lowercase() == folded)
		};
		stored.push(actual.map_or(name, |actual| actual));
	}
	stored
}

/// A path without `.` and `..`, by its words alone.
pub(crate) fn normal(path: &Path) -> PathBuf {
	let mut normal = PathBuf::new();
	for part in path.components() {
		match part {
			Component::CurDir => {}
			Component::ParentDir => {
				normal.pop();
			}
			part => normal.push(part),
		}
	}
	normal
}

/// The path from `root`, which may lead out of it; empty for the root itself.
pub(crate) fn relative(path: &Path, root: &Path) -> String {
	let (path, root) = (normal(path), normal(root));
	let mut above = 0;
	let mut from = &*root;
	let rest = loop {
		if let Ok(rest) = path.strip_prefix(from) {
			break rest;
		}
		above += 1;
		// On Windows, on another drive.
		let Some(next) = from.parent() else {
			break &*path;
		};
		from = next;
	};
	let mut parts = vec!["..".to_owned(); above];
	parts.extend(rest.components().map(|part| text_of(part.as_os_str())));
	parts.join("/")
}

/// An absolute path as it is told to an agent: with `/`, which every program
/// on Windows takes too, and no shell reads as anything else.
pub(crate) fn told(path: &Path) -> String {
	let text = path.to_string_lossy();
	if cfg!(windows) {
		text.replace('\\', "/")
	} else {
		text.into_owned()
	}
}

/// A path from the root as people write it: the root is a dot.
pub(crate) fn or_dot(path: &str) -> &str {
	if path.is_empty() { "." } else { path }
}

/// The folder a path is in; empty for one at the root.
pub(crate) fn above(path: &str) -> &str {
	path.rsplit_once('/').map_or("", |(above, _)| above)
}

/// The last part of a path.
pub(crate) fn name(path: &str) -> &str {
	path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// A path, then each folder above it, the root last.
pub(crate) fn upwards(path: &str) -> impl Iterator<Item = &str> {
	std::iter::successors(Some(path), |&path| {
		(!path.is_empty()).then(|| above(path))
	})
}

/// Whether a path is a folder, or lies beneath it.
pub(crate) fn is_within(path: &str, folder: &str) -> bool {
	folder.is_empty()
		|| path
			.strip_prefix(folder)
			.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A choice may be given in any of these ways.
	#[test]
	fn a_path_from_the_root_is_the_same_however_it_is_given() {
		let root = Path::new("/work/app");
		for (given, expected) in [
			("/work/app", ""),
			("/work/app/.", ""),
			("/work/app/src/", "src"),
			("/work/app/src/../lib/./a.rs", "lib/a.rs"),
			("/work/other/x", "../other/x"),
			("/work", ".."),
		] {
			assert_eq!(relative(Path::new(given), root), expected, "{given}");
		}
	}

	/// Neither lies in the other, so a link from one to the other leads out.
	#[cfg(windows)]
	#[test]
	fn another_drive_is_outside_of_a_whole_one() {
		let (path, root) = (Path::new(r"D:\x"), Path::new(r"C:\"));
		assert!(relative(path, root).starts_with("../"));
		assert_eq!(relative(Path::new(r"C:\x\y"), root), "x/y");
	}

	/// `srcs` does not lie in `src`.
	#[test]
	fn a_folder_covers_its_own_and_no_name_that_begins_like_it() {
		assert!(is_within("src/a", "src") && is_within("src", "src"));
		assert!(is_within("src", "") && !is_within("srcs/a", "src"));
		assert_eq!(
			upwards("a/b/c").collect::<Vec<_>>(),
			["a/b/c", "a/b", "a", ""]
		);
		assert_eq!(upwards("").collect::<Vec<_>>(), [""]);
	}

	/// A list of files holds one to a line.
	#[test]
	fn a_name_that_cannot_be_listed_is_still_shown() {
		let name = text(b"a\xffb\xe2");
		assert!(!is_listable(&name));
		assert_eq!(shown(&name), r"a\xffb\xe2");
		assert!(is_listable("é $x 'q'") && !is_listable("a\u{85}b"));
	}

	/// What Windows looks up is given in a form that git does not take.
	#[test]
	fn a_path_that_was_looked_up_is_made_plain() {
		for (given, expected) in [
			(r"\\?\C:\work", r"C:\work"),
			(r"\\?\UNC\server\share\x", r"\\server\share\x"),
			("/work", "/work"),
		] {
			assert_eq!(plain(Path::new(given)), Path::new(expected));
		}
	}
}
