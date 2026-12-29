//! Putting text on the clipboard.

use std::{
	io::{self, Write, stdout},
	path::{Path, PathBuf},
	process::{Command, Stdio},
};

/// Puts text on the clipboard: by the system's own program, and where there
/// is none by asking the terminal, which works over a network too but is not
/// known by every one. Gives whether it is sure to be there.
#[must_use]
pub fn copy(text: &str) -> bool {
	let windows = std::env::var_os("SystemRoot")
		.map(|root| Path::new(&root).join("System32").join("clip.exe"));
	let is_remote = std::env::var_os("SSH_CONNECTION").is_some();
	let programs: Vec<(PathBuf, &[&str])> = if is_remote {
		// Its clipboard would be the other computer's.
		Vec::new()
	} else if cfg!(windows) {
		windows.into_iter().map(|path| (path, &[][..])).collect()
	} else if cfg!(target_os = "macos") {
		vec![("/usr/bin/pbcopy".into(), &[])]
	} else {
		vec![
			("wl-copy".into(), &[]),
			("xclip".into(), &["-selection", "clipboard"]),
		]
	};
	for (program, arguments) in programs {
		if give(&program, arguments, text).is_ok_and(|is_good| is_good) {
			return true;
		}
	}
	let mut out = stdout();
	let _ = write!(out, "\x1b]52;c;{}\x07", base64(text.as_bytes()));
	let _ = out.flush();
	false
}

/// Text as `clip.exe` takes it in any language: as UTF-16, which it tells by
/// itself where most of it is Latin letters. A mark at the start would say so
/// too, but is copied with the rest. `None` for other text, and for some with a
/// character that has it take all of this for something else.
fn for_clip(text: &str) -> Option<Vec<u8>> {
	let is_odd = |one| matches!(one, '\u{a00}' | '\u{a0d}' | '\u{d0a}');
	let units = text.encode_utf16().flat_map(u16::to_le_bytes);
	let latin = text.chars().filter(char::is_ascii).count();
	let is_known = latin * 2 > text.chars().count();
	(is_known && !text.contains(is_odd)).then(|| units.collect())
}

/// Runs a program with text as its input. Gives whether it did well.
fn give(program: &Path, arguments: &[&str], text: &str) -> io::Result<bool> {
	let bytes = if cfg!(windows) {
		for_clip(text)
	} else {
		Some(text.as_bytes().to_vec())
	};
	let Some(bytes) = bytes else {
		return Ok(false);
	};
	let mut child = Command::new(program)
		.args(arguments)
		.env("LC_CTYPE", "UTF-8")
		.stdin(Stdio::piped())
		.stdout(Stdio::null())
		.stderr(Stdio::null())
		.spawn()?;
	let given = child.stdin.take().map(|mut stdin| stdin.write_all(&bytes));
	Ok(child.wait()?.success() && given.is_some_and(|given| given.is_ok()))
}

/// Bytes as text of 64 characters, which a terminal takes them in.
fn base64(bytes: &[u8]) -> String {
	/// The characters.
	const DIGITS: &[u8; 64] =
		b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
	let mut text = String::new();
	for three in bytes.chunks(3) {
		let at = |n: usize| u32::from(three.get(n).copied().unwrap_or(0));
		let bits = at(0) << 16 | at(1) << 8 | at(2);
		for n in 0..4 {
			let digit = bits >> (18 - 6 * n) & 63;
			text.push(if n <= three.len() {
				char::from(DIGITS[digit as usize])
			} else {
				'='
			});
		}
	}
	text
}

/// What to say of text that was copied; `is_sure` is what [`copy`] gave.
#[must_use]
pub const fn said(is_sure: bool) -> &'static str {
	if is_sure {
		"Copied."
	} else {
		"Given to your terminal to copy. If nothing arrives, it does not take that."
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A mark at the start would be pasted with it, and the command be none.
	#[test]
	fn the_command_is_all_that_windows_copies() {
		let text = "/a 'ï上'";
		let bytes = for_clip(text).expect("it can be given");
		let units = bytes.chunks(2).map(|two| [two[0], two[1]]);
		let units: Vec<_> = units.map(u16::from_le_bytes).collect();
		assert_eq!(String::from_utf16_lossy(&units), text);
		for one in ['\u{a00}', '\u{a0d}', '\u{d0a}'] {
			assert_eq!(for_clip(&format!("/a '{one}'")), None);
		}
		assert_eq!(for_clip("支払い a"), None);
	}

	/// The terminal reads it as it was written.
	#[test]
	fn text_is_written_in_64_characters() {
		for (given, expected) in
			[("", ""), ("a", "YQ=="), ("ab", "YWI="), ("abc", "YWJj")]
		{
			assert_eq!(base64(given.as_bytes()), expected);
		}
		assert_eq!(base64("é~ÿ".as_bytes()), "w6l+w78=");
	}
}
