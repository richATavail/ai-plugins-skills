//! Adds to a run what a reviewer has to say, at the moment it says it.
//!
//! Several reviewers may do so at once. A note that is wrong is refused with
//! what is wrong, while its reviewer can still mend it.

use std::{fs::OpenOptions, io::Write, path::Path};

use serde_json::{Value, json};

use crate::{
	json::{self, Object},
	run::{self, Facts, file},
	runs::{hold, records},
};

/// The fields a finding may have. One by any other name would be lost.
const FIELDS: [&str; 12] = [
	"id",
	"severity",
	"dimension",
	"file",
	"line",
	"summary",
	"failure_scenario",
	"evidence",
	"also_at",
	"verdict",
	"status",
	"resolution",
];

/// What a reviewer has to say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
	/// It found a defect.
	Finding(Object),
	/// It checked something.
	Check(Object),
	/// It read files in full.
	Read {
		/// Its ID.
		reviewer: String,
		/// The files, as its list has them.
		files: Vec<String>,
	},
}

/// Adds a note to a run.
///
/// # Errors
/// What is wrong with the note, or that the run takes none.
pub fn add(run: &Path, note: &Note) -> Result<(), String> {
	let _held = hold(run)?;
	let facts = run::facts(&file(run, "run.json")?)?;
	if facts.state != "running" || facts.is_closed {
		return Err("the review is over; nothing can be added to it".into());
	}
	let (name, line) = match note {
		Note::Finding(given) => ("findings.jsonl", finding(run, given)?),
		Note::Check(given) => ("checks.jsonl", check(given)?),
		Note::Read { reviewer, files } => {
			("coverage.jsonl", read(run, &facts, reviewer, files)?)
		}
	};
	append(run, name, &json::line(&line))
}

/// Refuses a field by a name that is not known.
fn only(given: &Object, known: &[&str]) -> Result<(), String> {
	match given.keys().find(|key| !known.contains(&key.as_str())) {
		None => Ok(()),
		Some(key) => {
			let known = known.join(", ");
			Err(format!("there is no field '{key}'; there are {known}"))
		}
	}
}

/// Refuses a text that must say something and does not.
fn says(key: &str, text: &str) -> Result<(), String> {
	if text.trim().is_empty() {
		return Err(format!("field '{key}' is empty"));
	}
	Ok(())
}

/// Checks a finding, and gives it as it is written.
fn finding(run: &Path, given: &Object) -> Result<Object, String> {
	only(given, &FIELDS)?;
	let read = run::finding(given)?;
	for (key, text) in [
		("id", &read.id),
		("dimension", &read.dimension),
		("summary", &read.summary),
		("failure_scenario", &read.failure_scenario),
	] {
		says(key, text)?;
	}
	if read.line < 0 {
		return Err("field 'line' must be 1 or more".into());
	}
	if read.status != "open" || !read.resolution.is_empty() {
		return Err("a new finding is open, and has no resolution".into());
	}
	let id = Some(read.id.as_str());
	let is_it = |one: &Object| one.get("id").and_then(Value::as_str) == id;
	if whole(run)?.iter().any(is_it) {
		let id = read.id;
		return Err(format!("the ID '{id}' is taken; use the next one"));
	}
	let mut line = given.clone();
	line.insert("status".into(), "open".into());
	Ok(line)
}

/// The findings that are whole.
fn whole(run: &Path) -> Result<Vec<Object>, String> {
	mend(run, "findings.jsonl")?;
	records(run)
}

/// Checks a check.
fn check(given: &Object) -> Result<Object, String> {
	only(given, &["name", "covered"])?;
	let read = run::check(given)?;
	says("name", &read.name)?;
	says("covered", &read.covered)?;
	Ok(given.clone())
}

/// Checks which files a reviewer says it read.
fn read(
	run: &Path,
	facts: &Facts,
	reviewer: &str,
	files: &[String],
) -> Result<Object, String> {
	if !facts.is_path {
		return Err("only a review of existing code records files".into());
	}
	let mut reviewers = facts.reviewers.iter();
	let Some(who) = reviewers.find(|one| one.id == reviewer) else {
		let known: Vec<&str> =
			facts.reviewers.iter().map(|one| &*one.id).collect();
		let known = known.join(", ");
		return Err(format!(
			"there is no reviewer '{reviewer}'; there are {known}"
		));
	};
	if files.is_empty() {
		return Err("no file is named".into());
	}
	let list = file(run, &who.files)?;
	let strange: Vec<&str> = files
		.iter()
		.map(String::as_str)
		.filter(|path| !list.lines().any(|known| known == *path))
		.collect();
	if !strange.is_empty() {
		let strange = strange.join(", ");
		return Err(format!(
			"not on the list of {reviewer}, {}, as it is written there: \
			 {strange}",
			who.files
		));
	}
	let mut line = Object::new();
	line.insert("reviewer".into(), reviewer.into());
	line.insert("read".into(), json!(files));
	Ok(line)
}

/// Ends a last line that has no end, or takes away one that was cut off. Every
/// reader passes that one over, but no longer once another line follows it.
fn mend(run: &Path, name: &str) -> Result<(), String> {
	let path = run.join(name);
	let failed = |error| format!("{name} could not be written: {error}");
	let bytes = std::fs::read(&path).map_err(failed)?;
	let end = bytes.iter().rposition(|&byte| byte == b'\n');
	let last = &bytes[end.map_or(0, |at| at + 1)..];
	if last.is_empty() {
		return Ok(());
	}
	let is_whole =
		std::str::from_utf8(last).is_ok_and(|text| json::object(text).is_ok());
	let mut options = OpenOptions::new();
	if is_whole {
		let mut file = options.append(true).open(&path).map_err(failed)?;
		return file.write_all(b"\n").map_err(failed);
	}
	let file = options.write(true).open(&path).map_err(failed)?;
	let kept = bytes.len() - last.len();
	file.set_len(kept as u64).map_err(failed)
}

/// Adds a line to a file, in one write.
fn append(run: &Path, name: &str, line: &str) -> Result<(), String> {
	mend(run, name)?;
	let failed = |error| format!("{name} could not be written: {error}");
	let file = OpenOptions::new().append(true).open(run.join(name));
	let mut file = file.map_err(failed)?;
	file.write_all(line.as_bytes()).map_err(failed)
}
