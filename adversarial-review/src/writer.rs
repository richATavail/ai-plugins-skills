//! What the writer of a change states of their own checks.
//!
//! That one passed is a claim that the change works, and those never reach a
//! reviewer: it is told which commands were run, and what the failed ones
//! showed. The report has all of it.

use std::{fs, path::Path};

use serde::Deserialize;
use serde_json::Value;

use crate::{
	json::{self, Object},
	run,
};

/// The file of a run that holds them.
pub(crate) const FILE: &str = "writer_checks.jsonl";

/// How much of what a failed check showed its reviewer is given: the end,
/// where most tools say what went wrong.
const MOST: usize = 4000;

/// One check of the writer's.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checked {
	/// The command.
	pub command: String,
	/// Whether it passed, as they state.
	pub passed: bool,
	/// What it showed.
	#[serde(default)]
	pub output: String,
}

/// Refuses checks that say nothing.
///
/// # Errors
/// Which one.
pub(crate) fn check(all: &[Checked]) -> Result<(), String> {
	match all.iter().position(|one| one.command.trim().is_empty()) {
		Some(at) => Err(format!("checks, number {}: command is empty", at + 1)),
		None => Ok(()),
	}
}

/// What the run's folder keeps of them.
pub(crate) fn lines(all: &[Checked]) -> String {
	let line = |one: &Checked| {
		let mut line = Object::new();
		line.insert("command".into(), one.command.clone().into());
		line.insert("passed".into(), one.passed.into());
		line.insert("output".into(), one.output.clone().into());
		json::line(&line)
	};
	all.iter().map(line).collect()
}

/// The end of a text that is long, with word that it was cut.
pub(crate) fn end_of(output: &str) -> String {
	let count = output.chars().count();
	if count <= MOST {
		return output.to_owned();
	}
	let end: String = output.chars().skip(count - MOST).collect();
	format!("[{} characters before this are cut]\n{end}", count - MOST)
}

/// Reads those of a run; empty where it has none.
///
/// # Errors
/// That they cannot be read.
pub fn of_run(run: &Path) -> Result<Vec<Checked>, String> {
	if fs::symlink_metadata(run.join(FILE)).is_err() {
		return Ok(Vec::new());
	}
	run::lines(&run::file(run, FILE)?, FILE, |raw| {
		serde_json::from_value(Value::Object(raw.clone()))
			.map_err(|error| error.to_string())
	})
}
