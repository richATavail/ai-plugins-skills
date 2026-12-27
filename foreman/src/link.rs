//! What the ledger, the reviews and the tracker hold.
//!
//! Each is read by its own program, so that its rules stay in one place, and
//! none knows who reads it. A link can be turned off, and one that is off or
//! missing hides only its own part.

pub mod ledger;
pub mod reviews;
pub mod tickets;

use std::{
	env::consts::EXE_SUFFIX,
	io::Read,
	path::{Path, PathBuf},
	process::{Command, Stdio},
	thread,
	time::{Duration, Instant},
};

use serde::de::DeserializeOwned;
use serde_json::Value;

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
fn has_plugin(home: &Path, name: &str) -> bool {
	home.join(format!(".claude/{name}")).is_dir()
		|| home
			.join(format!(".claude/plugins/cache/plugins-skills/{name}"))
			.is_dir()
}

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
					"it took longer than {} seconds",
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

/// Asks a sibling's program, and reads its answer.
fn ask<T: DeserializeOwned>(
	home: &Path,
	name: &str,
	arguments: &[&str],
) -> Link<T> {
	let program = program(home, name);
	if !program.is_file() {
		return if has_plugin(home, name) {
			Link::Missing
		} else {
			Link::Absent
		};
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
	let Ok(answer) = serde_json::from_slice::<Value>(&said) else {
		return Link::NeedsUpdate;
	};
	if answer.get("format").and_then(Value::as_u64) != Some(FORMAT) {
		return Link::NeedsUpdate;
	}
	serde_json::from_value(answer).map_or(Link::NeedsUpdate, Link::Read)
}
