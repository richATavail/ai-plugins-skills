//! Copies of the plugins that keep to a home folder of their own.
//!
//! A plugin asks Claude Code for the person's home folder, and Claude Code
//! needs the real one for its login. So the copy has the one place changed
//! where the plugin takes the answer, and without that place nothing is
//! started: a session would otherwise write into the person's own records. The
//! plugin's program goes by its environment. In its place stands a copy of this
//! program, which starts the real one with another home folder.

use std::{
	env, fs,
	path::{Path, PathBuf},
	process::{Command, ExitCode},
};

use serde_json::{Value, json};

use crate::{Outcome, PLUGINS, WITH_PROGRAM, command, top};

/// The file beside a stand-in that says for what it stands.
const STANDS_FOR: &str = "stands-for.json";

/// The home folder that the copies in this folder are told of.
pub(crate) fn home_in(work: &Path) -> PathBuf {
	work.join("home")
}

/// This computer's build, by the name of its folder in a plugin.
fn build() -> String {
	let arch = if env::consts::ARCH == "aarch64" {
		"arm64"
	} else {
		env::consts::ARCH
	};
	format!("{}-{arch}", env::consts::OS)
}

/// A plugin's `hooks/program.ts` that takes this for the person's home folder.
/// `None` if the place is not as it is known here.
fn told_of(text: &str, home: &Path) -> Option<String> {
	const BEGINS: &str = "export const homeFrom = (";
	let mut parts = text.match_indices(BEGINS);
	let (at, _) = parts.next()?;
	if parts.next().is_some() {
		return None;
	}
	let line = at + text[at..].find('\n')?;
	if !text[at..line].trim_end().ends_with("=> {") {
		return None;
	}
	let home = Value::from(home.to_string_lossy());
	let (before, after) = text.split_at(line + 1);
	Some(format!("{before}  if (true) return {home}\n{after}"))
}

/// Copies what git has of each plugin, and gives the folder that they are in.
pub(crate) fn make(work: &Path) -> Outcome<PathBuf> {
	let home = home_in(work);
	fs::create_dir(&home)?;
	let all = work.join("plugins");
	for name in PLUGINS {
		let (from, to) =
			(top().join("plugins/claude-code").join(name), all.join(name));
		let listed = command::output("git", &["ls-files", "-z"], &from)?;
		for file in listed.split('\0').filter(|it| !it.is_empty()) {
			let copy = to.join(file);
			fs::create_dir_all(copy.parent().unwrap_or(&to))?;
			fs::copy(from.join(file), copy)?;
		}
		if WITH_PROGRAM.contains(&name) {
			let file = to.join("hooks/program.ts");
			let text = told_of(&fs::read_to_string(&file)?, &home).ok_or_else(
				|| {
					format!(
						"{name}: homeFrom in hooks/program.ts is not as this check \
					 knows it, so nothing was started"
					)
				},
			)?;
			fs::write(file, text)?;
			let programs = to.join("programs").join(build());
			fs::create_dir_all(&programs)?;
			let file = format!("{name}{}", env::consts::EXE_SUFFIX);
			fs::copy(env::current_exe()?, programs.join(&file))?;
			let real = top().join(name).join("target/debug").join(file);
			let stands_for = json!({"program": real, "home": home});
			fs::write(programs.join(STANDS_FOR), stands_for.to_string())?;
		}
	}
	Ok(all)
}

/// Runs the program that this one stands for, with its other home folder, and
/// gives its exit code. `None` where this one stands for none.
pub(crate) fn stand_in() -> Option<ExitCode> {
	let own = env::current_exe().ok()?;
	let text = fs::read_to_string(own.with_file_name(STANDS_FOR)).ok()?;
	let told: Value = serde_json::from_str(&text).ok()?;
	let home = told["home"].as_str()?;
	let ran = Command::new(told["program"].as_str()?)
		.args(env::args_os().skip(1))
		.env("HOME", home)
		.env("USERPROFILE", home)
		.status();
	Some(match ran {
		Ok(status) => status
			.code()
			.and_then(|it| u8::try_from(it).ok())
			.map_or(ExitCode::FAILURE, ExitCode::from),
		Err(error) => {
			eprintln!("the stand-in could not start the program: {error}");
			ExitCode::FAILURE
		}
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Each plugin as it is now has the place that the copy needs changed.
	#[test]
	fn every_plugin_can_be_told_of_another_home() {
		for name in WITH_PROGRAM {
			let file = top()
				.join("plugins/claude-code")
				.join(name)
				.join("hooks/program.ts");
			let text = fs::read_to_string(file).expect("it is read");
			let told = told_of(&text, Path::new("/other/home")).expect(name);
			assert!(
				told.contains("=> {\n  if (true) return \"/other/home\"\n")
			);
		}
	}

	#[test]
	fn a_place_that_is_not_known_is_not_changed() {
		let home = Path::new("/h");
		let one = "export const homeFrom = (a: string) => {\n  return a\n}\n";
		assert!(told_of(one, home).is_some());
		assert_eq!(told_of("const home = 1\n", home), None);
		assert_eq!(told_of(&one.repeat(2), home), None);
		let short = "export const homeFrom = (a: string) => a\n";
		assert_eq!(told_of(short, home), None);
	}
}
