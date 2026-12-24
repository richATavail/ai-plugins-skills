//! The command that starts a review, for the person to paste or for Claude
//! Code to be started with.

use std::{
	io::{self, Write, stdout},
	path::{Path, PathBuf},
	process::{Command, Stdio},
};

use crate::{
	editor::Places,
	handoff::{Mark, What},
	path::{normal, relative},
};

/// The skill's whole name, the only one Claude Code lists it under.
const REVIEW: &str = "/adversarial-review:adversarial-review";

/// A word of the arguments. All but plain names are quoted, which includes
/// `@`: at the start of a word it mentions a file.
fn quoted(word: &str) -> String {
	let word = if word.starts_with('-') {
		format!("./{word}")
	} else {
		word.to_owned()
	};
	let is_plain = word
		.chars()
		.all(|c| c.is_ascii_alphanumeric() || "._/+=:,-".contains(c));
	if is_plain && !word.is_empty() {
		word
	} else {
		format!("'{}'", word.replace('\'', r"'\''"))
	}
}

/// The arguments for a review of the project at `root`, given in the folder
/// `cwd`.
///
/// # Errors
/// That nothing is picked, or a name cannot be passed on: the text of a skill
/// can run a command written in backticks, and the arguments become part of
/// that text. A line break would end it.
pub(crate) fn arguments(
	what: &What,
	is_deep: bool,
	root: &Path,
	cwd: &Path,
) -> Result<String, String> {
	let fit = |name: &str| {
		let is_unfit = |c: char| {
			c == '`' || c.is_control() || "\u{2028}\u{2029}".contains(c)
		};
		if name.contains(is_unfit) {
			let name: String = name
				.chars()
				.map(|c| if is_unfit(c) { '�' } else { c })
				.collect();
			return Err(format!(
				"The name {name} cannot be passed on: it holds a backtick or a \
				 control character."
			));
		}
		Ok(())
	};
	let mut words = Vec::new();
	match what {
		What::Branch { base } => {
			fit(base)?;
			words.push(format!("--branch {}", quoted(base)));
		}
		What::Uncommitted {} => words.push("--uncommitted".to_owned()),
		What::Code { marks } => {
			let root = normal(root);
			for (flag, wanted) in
				[("--path", Mark::Picked), ("--exclude", Mark::Excluded)]
			{
				let marks = marks.iter().filter(|(_, mark)| **mark == wanted);
				for (path, _) in marks {
					fit(path)?;
					let way = relative(&root.join(path), cwd);
					let way = if way.is_empty() { "." } else { &way };
					words.push(format!("{flag} {}", quoted(way)));
				}
			}
			if !marks.values().any(|mark| *mark == Mark::Picked) {
				return Err("Pick at least one file or folder first.".into());
			}
		}
	}
	if is_deep {
		words.push("deep".to_owned());
	}
	Ok(words.join(" "))
}

/// The whole command.
///
/// # Errors
/// As for [`arguments`].
pub(crate) fn line(
	what: &What,
	is_deep: bool,
	root: &Path,
) -> Result<String, String> {
	let arguments = arguments(what, is_deep, root, root)?;
	Ok(format!("{REVIEW} {arguments}"))
}

/// Finds Claude Code. On Windows only a program is taken: a `.cmd` file is
/// read by a shell, which could run part of a file's name. One that lies in
/// the project is somebody else's.
pub(crate) fn claude(places: &Places, root: &Path) -> Option<PathBuf> {
	let name = if places.is_windows {
		"claude.exe"
	} else {
		"claude"
	};
	let own = places.home.as_ref().map(|home| home.join(".local/bin"));
	let folders = places.path.iter().cloned().chain(own);
	let real = |path: &Path| crate::path::real(path);
	folders
		.filter(|folder| folder.is_absolute())
		.map(|folder| folder.join(name))
		.find(|path| path.is_file() && !real(path).starts_with(real(root)))
}

/// Has Claude Code run in this terminal, begun with a command, until the
/// person leaves it.
///
/// # Errors
/// That it could not be started, or ended with an error.
pub(crate) fn start(
	claude: &Path,
	root: &Path,
	line: &str,
) -> Result<(), String> {
	let ran = Command::new(claude).arg(line).current_dir(root).status();
	match ran {
		Ok(status) if status.success() => Ok(()),
		// What it said went with the screen it said it on.
		Ok(status) => Err(format!(
			"Claude Code ended with an error ({status}). Start it by itself \
			 to see what it says."
		)),
		Err(error) => {
			Err(format!("Claude Code could not be started: {error}."))
		}
	}
}

/// Puts text on the clipboard: by the system's own program, and where there
/// is none by asking the terminal, which works over a network too but is not
/// known by every one. Gives whether it is sure to be there.
pub(crate) fn copy(text: &str) -> bool {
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
/// itself from the Latin letters that every command begins with. A mark at the
/// start would say so too, but is copied with the rest. `None` for text with a
/// character that has it take all of this for something else.
fn for_clip(text: &str) -> Option<Vec<u8>> {
	let is_odd = |one| matches!(one, '\u{a00}' | '\u{a0d}' | '\u{d0a}');
	let units = text.encode_utf16().flat_map(u16::to_le_bytes);
	(!text.contains(is_odd)).then(|| units.collect())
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

#[cfg(test)]
mod tests {
	use serde_json::Value;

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
	}

	/// The pane of the plugin and this view write one command. The cases are
	/// run by the plugin's tests too.
	#[test]
	fn the_command_is_the_one_the_pane_writes() {
		let cases =
			include_str!("../../../contract/adversarial-review/commands.json");
		let cases: Vec<Value> = serde_json::from_str(cases).expect("JSON");
		for case in &cases {
			let text = |key: &str| case[key].as_str().expect("a text");
			let what: What = serde_json::from_value(case["what"].clone())
				.expect("it is one");
			let deep = case["deep"] == true;
			let (root, cwd) = (Path::new(text("root")), Path::new(text("cwd")));
			let given = arguments(&what, deep, root, cwd);
			match case["arguments"].as_str() {
				Some(expected) => assert_eq!(given.as_deref(), Ok(expected)),
				None => assert!(given.is_err(), "{case}"),
			}
		}
		assert!(cases.len() > 9);
	}

	/// A project may hold a file by that name, and a folder of it be on
	/// `PATH`.
	#[test]
	fn claude_code_is_not_taken_from_the_project() {
		let held = tempfile::tempdir().expect("a folder can be made");
		let at = |name: &str| held.path().join(name);
		for name in ["app/bin/claude", "bin/claude", "win/claude.cmd"] {
			let path = at(name);
			std::fs::create_dir_all(path.parent().expect("a folder"))
				.expect("it is made");
			std::fs::write(path, "").expect("it is written");
		}
		let mut places = Places {
			path: vec!["bin".into(), at("app/bin")],
			..Places::default()
		};
		assert_eq!(claude(&places, &at("app")), None);
		places.path.push(at("bin"));
		assert_eq!(claude(&places, &at("app")), Some(at("bin/claude")));
		places.is_windows = true;
		places.path = vec![at("win"), at("bin")];
		assert_eq!(claude(&places, &at("app")), None);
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
