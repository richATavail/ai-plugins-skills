//! What the commands of a job are run with on another computer, where the person
//! set that: a container's command before each, and one that ends what is left
//! in it. A container is no child of the command that starts it, so nothing else
//! would.

use std::{
	path::Path,
	process::{Command, Stdio},
	thread,
	time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

/// How long the command may take that ends what is left.
const ENDS_WITHIN: Duration = Duration::from_secs(60);

/// What the commands of a job are run with.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wrap {
	/// The words before those of each command; none for as it is.
	#[serde(default)]
	pub run_in: Vec<String>,
	/// The command that ends what is left in that, run after each command,
	/// however that ended.
	#[serde(default)]
	pub stop_with: Vec<String>,
	/// Whether the job gives way to all else that runs.
	#[serde(default)]
	pub is_low: bool,
}

/// What stands for something of the job in the words of a [`Wrap`].
#[derive(Debug, Clone, Copy)]
pub(super) struct Of<'a> {
	/// What marks this command of the job, and no other: `{id}`.
	pub(super) mark: &'a str,
	/// The top of the folder with its code: `{folder}`.
	pub(super) folder: &'a str,
	/// The folder it runs in: `{here}`.
	pub(super) here: &'a Path,
	/// How much memory it is reckoned with, in whole GB: `{gb}`.
	pub(super) gb: u64,
	/// How many cores: `{cores}`.
	pub(super) cores: u64,
}

impl Wrap {
	/// Whether it does nothing.
	#[must_use]
	pub fn is_none(&self) -> bool {
		*self == Self::default()
	}

	/// It for one job.
	pub(super) fn filled(&self, of: Of<'_>) -> Self {
		let here = of.here.to_string_lossy();
		let fill = |words: &[String]| {
			let one = |word: &String| {
				word.replace("{id}", &format!("foreman-{}", of.mark))
					.replace("{gb}", &of.gb.to_string())
					.replace("{cores}", &of.cores.to_string())
					// Last, for a folder may be called anything.
					.replace("{here}", &here)
					.replace("{folder}", of.folder)
			};
			words.iter().map(one).collect()
		};
		Self {
			run_in: fill(&self.run_in),
			stop_with: fill(&self.stop_with),
			is_low: self.is_low,
		}
	}
}

/// Runs the command that ends what is left of a job. That nothing was left is
/// what most say, so nobody is told how it went. `meanwhile` is done now and
/// then until it is over.
pub(super) fn end_with(words: &[String], mut meanwhile: impl FnMut()) {
	let Some((program, rest)) = words.split_first() else {
		return;
	};
	let mut command = Command::new(program);
	command
		.args(rest)
		.stdin(Stdio::null())
		.stdout(Stdio::null())
		.stderr(Stdio::null());
	#[cfg(windows)]
	std::os::windows::process::CommandExt::creation_flags(
		&mut command,
		0x0800_0000,
	);
	let Ok(mut child) = command.spawn() else {
		return;
	};
	let begun = Instant::now();
	let mut pause = Duration::from_millis(10);
	while matches!(child.try_wait(), Ok(None)) {
		if begun.elapsed() > ENDS_WITHIN {
			let _ = child.kill();
			let _ = child.wait();
			return;
		}
		thread::sleep(pause);
		pause = (pause * 2).min(Duration::from_millis(500));
		meanwhile();
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn what_stands_for_something_of_the_job_is_put_in() {
		let words = |all: &[&str]| -> Vec<String> {
			all.iter().map(|&it| it.to_owned()).collect()
		};
		let wrap = Wrap {
			run_in: words(&["box", "--name={id}", "-v={folder}:{folder}"]),
			stop_with: words(&["box", "kill", "{id}", "{gb}", "{cores}"]),
			is_low: true,
		};
		let filled = wrap.filled(Of {
			mark: "7-a",
			folder: "/x/{id}",
			here: Path::new("/x/{id}/sub"),
			gb: 8,
			cores: 4,
		});
		let run_in = ["box", "--name=foreman-7-a", "-v=/x/{id}:/x/{id}"];
		assert_eq!(filled.run_in, words(&run_in));
		let stop_with = ["box", "kill", "foreman-7-a", "8", "4"];
		assert_eq!(filled.stop_with, words(&stop_with));
		assert!(filled.is_low);
	}
}
