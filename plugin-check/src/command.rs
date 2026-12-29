//! Runs other programs, for a limited time and without what a chat of Claude
//! Code gives to the commands that it starts.

use std::{
	env, fs,
	path::Path,
	process::{Command, Stdio},
	thread,
	time::{Duration, Instant},
};

use crate::Outcome;

/// The longest that one may take.
const PATIENCE: Duration = Duration::from_secs(240);
/// How much is told of what one said last, in characters.
const MOST: usize = 1500;

/// The program `name`, which knows nothing of a chat that this one was started
/// from: that would have it load that chat's plugins, for one.
pub(crate) fn command(name: &str) -> Command {
	let mut command = Command::new(name);
	for (variable, _) in env::vars_os() {
		if variable.to_string_lossy().starts_with("CLAUDE") {
			command.env_remove(variable);
		}
	}
	command
}

/// The end of a text.
pub(crate) fn end_of(text: &str) -> &str {
	let text = text.trim();
	let from = text.char_indices().rev().nth(MOST - 1);
	&text[from.map_or(0, |(at, _)| at)..]
}

/// Runs a program to its end, and gives what it said: `Err` with the end of
/// that where it failed.
pub(crate) fn output(name: &str, words: &[&str], at: &Path) -> Outcome<String> {
	// Into files, since a pipe that nobody empties would stop it.
	let folder = tempfile::tempdir()?;
	let (said, told) = (folder.path().join("out"), folder.path().join("err"));
	let mut child = command(name)
		.args(words)
		.current_dir(at)
		.stdin(Stdio::null())
		.stdout(fs::File::create(&said)?)
		.stderr(fs::File::create(&told)?)
		.spawn()
		.map_err(|error| format!("{name} could not be started: {error}"))?;
	let begun = Instant::now();
	let status = loop {
		if let Some(status) = child.try_wait()? {
			break status;
		}
		if begun.elapsed() > PATIENCE {
			child.kill()?;
			child.wait()?;
			let seconds = PATIENCE.as_secs();
			return Err(format!("not over after {seconds} seconds").into());
		}
		thread::sleep(Duration::from_millis(50));
	};
	let read = |file: &Path| {
		fs::read(file).map(|it| String::from_utf8_lossy(&it).into_owned())
	};
	let said = read(&said)?;
	if status.success() {
		return Ok(said);
	}
	let all = format!("{said}\n{}", read(&told)?);
	Err(match end_of(&all) {
		"" => format!("{name} ended with {status}").into(),
		end => end.into(),
	})
}

/// Runs a program to its end, and says what is wrong if it failed.
pub(crate) fn wrong(name: &str, words: &[&str], at: &Path) -> Option<String> {
	output(name, words, at).err().map(|it| it.to_string())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_long_text_is_told_by_its_end() {
		assert_eq!(end_of(" short\n"), "short");
		let long = "é".repeat(MOST) + "end";
		assert_eq!(end_of(&long).chars().count(), MOST);
		assert!(end_of(&long).ends_with("end"));
	}

	#[test]
	fn what_failed_says_why() {
		let here = Path::new(env!("CARGO_MANIFEST_DIR"));
		assert_eq!(wrong("cargo", &["--version"], here), None);
		let why = wrong("cargo", &["no-such-word"], here);
		assert!(why.is_some_and(|it| it.contains("no-such-word")));
		let why = wrong("no-such-program-at-all", &[], here);
		assert!(why.is_some_and(|it| it.contains("could not be started")));
	}
}
