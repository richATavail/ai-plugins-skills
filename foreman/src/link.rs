//! What the ledger, the reviews and the tracker hold.
//!
//! The rules of each stay in one place, its own code, which is a part of this
//! program too. That code never changes the form of a record: one of another form
//! is read by the tool's own program, which is the version that the person has.
//! None knows who reads it. A link can be turned off, and one that is off or
//! missing hides only its own part.

pub mod ledger;
pub mod reviews;
pub mod tickets;

use std::{
	env::consts::EXE_SUFFIX,
	fs,
	io::Read,
	path::{Path, PathBuf},
	process::{Command, Stdio},
	thread,
	time::{Duration, Instant},
};

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::fault;

/// The format of the siblings' answers that this program knows.
const FORMAT: u64 = 1;

/// How long another program may take.
const PATIENCE: Duration = Duration::from_secs(10);

/// What came of reading from another tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link<T> {
	/// This.
	Read(T),
	/// The person turned it off.
	Off,
	/// Its plugin is not installed.
	Absent,
	/// Its plugin is there, and its program not where it is looked for.
	Missing,
	/// It is there, and too old to be read or too new to be understood.
	NeedsUpdate,
	/// It did not answer, for this reason.
	Failed(String),
}

impl<T> Link<T> {
	/// What was read, or nothing.
	pub const fn read(&self) -> Option<&T> {
		match self {
			Self::Read(it) => Some(it),
			_ => None,
		}
	}

	/// The same with something else made of what was read.
	fn map<U>(self, make: impl FnOnce(T) -> U) -> Link<U> {
		match self {
			Self::Read(it) => Link::Read(make(it)),
			Self::Off => Link::Off,
			Self::Absent => Link::Absent,
			Self::Missing => Link::Missing,
			Self::NeedsUpdate => Link::NeedsUpdate,
			Self::Failed(why) => Link::Failed(why),
		}
	}

	/// One line that says why a part is missing; `None` where it was read or
	/// turned off, or the person has no such tool. `tool` is its name with
	/// its verb, as in `the ledger is`, and `command` what puts its program where
	/// it is looked for.
	#[must_use]
	pub fn trouble(&self, tool: &str, command: &str) -> Option<String> {
		match self {
			Self::Read(_) | Self::Off | Self::Absent => None,
			Self::Missing => Some(format!(
				"{tool} not read: run {command} once in Claude Code"
			)),
			Self::NeedsUpdate => {
				Some(format!("{tool} not read: update its plugin or foreman's"))
			}
			Self::Failed(why) => Some(format!("{tool} not read: {why}")),
		}
	}
}

/// Where a sibling's program is put by its own command.
#[must_use]
pub fn program(home: &Path, name: &str) -> PathBuf {
	home.join(format!(".claude/{name}/bin/{name}{EXE_SUFFIX}"))
}

/// Whether the person has a sibling's plugin, by the folders that it or its
/// installing leaves.
pub(crate) fn has_plugin(home: &Path, name: &str) -> bool {
	// By any marketplace: a person's computer keeps the name under which the
	// marketplace was added, and that has changed since.
	let of_any = || {
		let marketplaces = fs::read_dir(home.join(".claude/plugins/cache"));
		let mut folders = marketplaces.into_iter().flatten().flatten();
		folders.any(|it| it.path().join(name).is_dir())
	};
	home.join(format!(".claude/{name}")).is_dir() || of_any()
}

/// How it is said that a program was ended since it took too long. What it was
/// asked for may have been done all the same.
pub(crate) const TOO_LONG: &str = "it took longer than";

/// What a command prints, given `patience` to do it.
///
/// # Errors
/// Why it gave none, in a few words.
pub(crate) fn said(
	mut command: Command,
	patience: Duration,
) -> Result<Vec<u8>, String> {
	let mut child = command
		.stdin(Stdio::null())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.map_err(|error| error.to_string())?;
	let begun = Instant::now();
	let take = |pipe: Option<Box<dyn Read + Send>>| {
		thread::spawn(move || {
			let mut all = Vec::new();
			if let Some(mut pipe) = pipe {
				let _ = pipe.read_to_end(&mut all);
			}
			all
		})
	};
	let out = take(child.stdout.take().map(|it| Box::new(it) as _));
	let err = take(child.stderr.take().map(|it| Box::new(it) as _));
	let status = loop {
		match child.try_wait() {
			Ok(Some(status)) => break status,
			Ok(None) if begun.elapsed() < patience => {
				thread::sleep(Duration::from_millis(5));
			}
			_ => {
				let _ = child.kill();
				let _ = child.wait();
				return Err(format!(
					"{TOO_LONG} {} seconds",
					patience.as_secs()
				));
			}
		}
	};
	if status.success() {
		return Ok(out.join().unwrap_or_default());
	}
	let why = err.join().unwrap_or_default();
	let why = String::from_utf8_lossy(&why);
	let why = why.lines().next().unwrap_or("it failed").trim();
	Err(why.trim_end_matches('.').to_owned())
}

/// What the built-in code of a sibling can do with its record.
enum Own {
	/// It gives this.
	Answer(Value),
	/// It gives this, but there may be more that only the sibling's own program
	/// knows of.
	Perhaps(Value),
	/// That program has to be asked.
	Other,
}

/// Reads a sibling's record by its built-in code, and where that cannot, by its
/// own program with these arguments.
fn read_or_ask<T: DeserializeOwned>(
	home: &Path,
	name: &str,
	own: impl FnOnce() -> Result<Own, String>,
	arguments: &[&str],
) -> Link<T> {
	if !has_plugin(home, name) {
		return Link::Absent;
	}
	match fault::guarded(own) {
		Ok(Ok(Own::Answer(answer))) => understood(answer),
		Ok(Ok(Own::Perhaps(answer))) => {
			if program(home, name).is_file() {
				ask(home, name, arguments)
			} else {
				understood(answer)
			}
		}
		Ok(Ok(Own::Other)) => ask(home, name, arguments),
		Ok(Err(why)) => Link::Failed(why),
		Err(said) => Link::Failed(format!("a fault in it, {said}")),
	}
}

/// Asks a sibling's program, and reads its answer.
fn ask<T: DeserializeOwned>(
	home: &Path,
	name: &str,
	arguments: &[&str],
) -> Link<T> {
	let program = program(home, name);
	if !program.is_file() {
		return Link::Missing;
	}
	let mut command = Command::new(program);
	command.args(arguments);
	let said = match said(command, PATIENCE) {
		Ok(said) => said,
		// One from before it could be read says how it is used.
		Err(why) if why.contains("help") || why.contains("Say what to do") => {
			return Link::NeedsUpdate;
		}
		Err(why) => return Link::Failed(why),
	};
	serde_json::from_slice::<Value>(&said).map_or(Link::NeedsUpdate, understood)
}

/// Reads an answer, if it is in the form that this program knows.
fn understood<T: DeserializeOwned>(answer: Value) -> Link<T> {
	if answer.get("format").and_then(Value::as_u64) != Some(FORMAT) {
		return Link::NeedsUpdate;
	}
	serde_json::from_value(answer).map_or(Link::NeedsUpdate, Link::Read)
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;

	/// A home where a tool's plugin was, but not its program.
	fn home() -> tempfile::TempDir {
		let home = tempfile::tempdir().expect("a folder can be made");
		std::fs::create_dir_all(home.path().join(".claude/a-tool"))
			.expect("it is made");
		home
	}

	/// Reads a tool in that home by this.
	fn read(own: impl FnOnce() -> Result<Own, String>) -> Link<Value> {
		read_or_ask(home().path(), "a-tool", own, &["read"])
	}

	/// Each was a program of its own, whose fault ended only itself.
	#[test]
	fn a_panic_in_a_reader_is_a_failed_link() {
		fault::watch();
		let Link::Failed(why) = read(|| panic!("no such row")) else {
			panic!("it is not said to have failed");
		};
		assert!(why.starts_with("a fault in it, no such row (link.rs:"));
		let failed = Link::Failed("it is locked".to_owned());
		assert_eq!(read(|| Err("it is locked".to_owned())), failed);
	}

	#[test]
	fn its_own_program_is_asked_only_where_that_is_needed() {
		let good = json!({"format": 1});
		let answer = || Ok(Own::Answer(json!({"format": 1})));
		assert_eq!(read(answer), Link::Read(good.clone()));
		// It may know better, and is not there.
		let perhaps = || Ok(Own::Perhaps(json!({"format": 1})));
		assert_eq!(read(perhaps), Link::Read(good));
		assert_eq!(read(|| Ok(Own::Other)), Link::Missing);
		let later = || Ok(Own::Answer(json!({"format": 2})));
		assert_eq!(read(later), Link::NeedsUpdate);
		// Nothing is looked at for somebody without the plugin.
		let bare = tempfile::tempdir().expect("a folder can be made");
		let own = || -> Result<Own, String> { panic!("it was looked at") };
		let read = read_or_ask::<Value>(bare.path(), "a-tool", own, &[]);
		assert_eq!(read, Link::Absent);
	}
}
