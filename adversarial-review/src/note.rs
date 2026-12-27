//! Adds to a run what a reviewer has to say, at the moment it says it.
//!
//! Several reviewers may do so at once. A note that is wrong is refused with
//! what is wrong, while its reviewer can still mend it.

use std::{
	fs::{self, OpenOptions},
	io::Write,
	path::Path,
};

use serde_json::{Value, json};

use crate::{
	cost, gaps,
	json::{self, Object},
	look,
	run::{self, Facts, Run, SEVERITIES, file},
	runs::{self, hold, records},
	second,
};

/// The fields a finding may have. One by any other name would be lost.
const FIELDS: [&str; 14] = [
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
	"older",
	"replaces",
];

/// What a reviewer has to say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
	/// It found a defect.
	Finding(Object),
	/// It checked something.
	Check(Object),
	/// It left something unchecked.
	Gap(Object),
	/// It says what became of something an earlier review found.
	Rechecked(Object),
	/// It says whether what it reviewed can go in.
	Conclusion(Object),
	/// It read files in full.
	Read {
		/// Its ID.
		reviewer: String,
		/// The files, as its list has them.
		files: Vec<String>,
	},
}

/// Adds a note to a run, and gives what its reviewer is answered besides that.
///
/// # Errors
/// What is wrong with the note, or that the run takes none.
pub fn add(run: &Path, note: &Note) -> Result<Object, String> {
	let _held = hold(run)?;
	let facts = run::facts(&file(run, "run.json")?)?;
	if facts.state != "running" || facts.is_closed {
		return Err("the review is over; nothing can be added to it".into());
	}
	let (name, line) = match note {
		Note::Finding(given) => {
			return finding(run, &facts, given);
		}
		Note::Check(given) => ("checks.jsonl", check(given)?),
		Note::Gap(given) => ("not_checked.jsonl", gap(given)?),
		Note::Rechecked(given) => {
			(second::ANSWERS, second::answer(run, given)?)
		}
		Note::Conclusion(given) => {
			("conclusions.jsonl", conclusion(run, &facts, given)?)
		}
		Note::Read { reviewer, files } => {
			("coverage.jsonl", read(run, &facts, reviewer, files)?)
		}
	};
	let reviewer = line.get("reviewer").and_then(Value::as_str);
	let reviewer = reviewer.unwrap_or_default();
	let is_last = matches!(note, Note::Conclusion(_));
	// Before it is recorded, since this may fail, and a note that is refused is
	// none.
	let mut answer = if is_last {
		counts(run, &facts, reviewer)?
	} else {
		Object::new()
	};
	append(run, name, &json::line(&line))?;
	if !is_last {
		return Ok(answer);
	}
	if let Some(asked) = look::ask(run, reviewer) {
		answer.insert(look::FIELD.into(), asked.into());
	}
	Ok(answer)
}

/// How many findings a reviewer has of each severity, those apart that are
/// older than the change, and the line it ends its reply with.
fn counts(run: &Path, facts: &Facts, reviewer: &str) -> Result<Object, String> {
	let findings = Run::standing(run)?.1;
	let own: Vec<_> = findings
		.iter()
		.filter(|one| one.status != "invalid" && facts.is_by(&one.id, reviewer))
		.collect();
	let count = |severity: &str| {
		let of_it = own
			.iter()
			.filter(|one| !one.is_older && one.severity == severity);
		of_it.count()
	};
	let mut all: Vec<(&str, usize)> =
		SEVERITIES.iter().map(|one| (*one, count(one))).collect();
	let older = own.iter().filter(|one| one.is_older).count();
	if older > 0 {
		all.push(("older", older));
	}
	let line: Vec<String> = all
		.iter()
		.map(|(name, count)| format!("{count} {name}"))
		.collect();
	let counts: Object = all
		.into_iter()
		.map(|(name, count)| (name.to_owned(), count.into()))
		.collect();
	let mut answer = Object::new();
	answer.insert("counts".into(), counts.into());
	answer.insert("line".into(), line.join(", ").into());
	Ok(answer)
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

/// Reads a field that is true or false, and false where it is not there.
fn flag(given: &Object, key: &str) -> Result<bool, String> {
	match given.get(key) {
		None => Ok(false),
		Some(value) => value
			.as_bool()
			.ok_or_else(|| format!("field '{key}' must be true or false")),
	}
}

/// Checks a finding and records it, in the place of the one that it corrects.
/// Gives what its reviewer is answered.
fn finding(
	run: &Path,
	facts: &Facts,
	given: &Object,
) -> Result<Object, String> {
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
	if second::is_reserved(&read.id) {
		let id = read.id;
		return Err(format!(
			"the ID '{id}' begins as those of earlier reviews do; name yours \
			 F1, F2 and so on, or as you were told"
		));
	}
	let is_older = flag(given, "older")?;
	if is_older && facts.is_path {
		return Err("this is a review of existing code, where nothing is \
		            older than a change: leave out older"
			.into());
	}
	if is_older && read.severity == SEVERITIES[2] {
		return Err("a defect that is older than the change is recorded only \
		            where it is serious, high or medium: leave it out"
			.into());
	}
	let id = read.id;
	let mut line = given.clone();
	line.insert("status".into(), "open".into());
	line.shift_remove("replaces");
	if !is_older {
		line.shift_remove("older");
	}
	let speakers = facts.speakers();
	// With several, an ID without a name may be anybody's.
	let owner = speakers.iter().find(|(who, _)| facts.is_by(&id, who));
	if let (None, Some((first, _))) = (owner, speakers.first()) {
		return Err(format!(
			"'{id}' does not say whose finding it is, and there are several \
			 reviewers: begin it with what you were told, as in {}-F1",
			facts.mark_of(first)
		));
	}
	let mut answer = Object::new();
	let mut all = whole(run)?;
	let is_it = |one: &&mut Object| {
		one.get("id").and_then(Value::as_str) == Some(id.as_str())
	};
	let before = all.iter_mut().find(is_it);
	match (before, flag(given, "replaces")?) {
		(None, false) => {
			append(run, "findings.jsonl", &json::line(&line))?;
			look::found(run, facts, &id)?;
		}
		(None, true) => {
			return Err(format!(
				"there is no finding '{id}' to replace: leave out replaces"
			));
		}
		(Some(_), false) if speakers.len() == 1 => {
			return Err(format!(
				"the ID '{id}' is taken; use the next one, or give replaces \
				 with true to correct that finding"
			));
		}
		(Some(_), false) => {
			return Err(format!(
				"the ID '{id}' is taken, perhaps by another reviewer; use the \
				 next one of yours, as you were told to number them"
			));
		}
		(Some(before), true) => {
			// Before anything changes, since it may fail.
			let given = run::conclusions(run)?.unwrap_or_default();
			correct(before, line)?;
			runs::write(run, &all)?;
			look::found(run, facts, &id)?;
			let is_its = |one: &run::Conclusion| {
				owner.is_some_and(|(who, _)| one.reviewer == *who)
			};
			if given.iter().any(is_its) {
				let then = "You had concluded before this correction: if it \
				            changes that, conclude again.";
				answer.insert("then".into(), then.into());
			}
		}
	}
	Ok(answer)
}

/// Puts a finding in the place of the one that it corrects, and keeps that.
/// What a verifier said of the old one does not speak for the new.
fn correct(before: &mut Object, mut line: Object) -> Result<(), String> {
	let status = before.get("status").and_then(Value::as_str);
	if let Some(status) = status.filter(|status| *status != "open") {
		return Err(format!(
			"somebody settled that finding meanwhile, as {status}: record what \
			 there is to say as a finding of its own"
		));
	}
	// Those are by whoever acts on it.
	for key in [
		"own_severity",
		"resolution",
		"settled_command",
		"settled_showed",
	] {
		if let Some(value) = before.get(key) {
			line.insert(key.into(), value.clone());
		}
	}
	let was = before.shift_remove("was");
	let mut was = match was {
		Some(Value::Array(was)) => was,
		_ => Vec::new(),
	};
	was.push(std::mem::replace(before, line).into());
	before.insert("was".into(), was.into());
	Ok(())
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

/// Checks what a reviewer says it did not check.
fn gap(given: &Object) -> Result<Object, String> {
	only(given, &["what", "kind", "why"])?;
	let read = run::gap(given)?;
	says("what", &read.what)?;
	says("why", &read.why)?;
	Ok(given.clone())
}

/// Checks a conclusion, and gives it with its reviewer's name.
fn conclusion(
	run: &Path,
	facts: &Facts,
	given: &Object,
) -> Result<Object, String> {
	only(given, &["reviewer", "says", "after", "why"])?;
	let read = run::conclusion(given)?;
	says("why", &read.why)?;
	let speakers = facts.speakers();
	if speakers.is_empty() {
		return Err(
			"this review began before its reviewers were named, so it \
		            takes no conclusion"
				.into(),
		);
	}
	let known = || {
		let ids: Vec<&str> = speakers.iter().map(|(id, _)| *id).collect();
		ids.join(", ")
	};
	let reviewer = match (&*read.reviewer, &*speakers) {
		("", [(only, _)]) => *only,
		("", _) => {
			let known = known();
			return Err(format!("field 'reviewer' must be one of {known}"));
		}
		(name, [("", _)]) => {
			return Err(format!(
				"there is no reviewer '{name}'; this review has one, which \
				 needs no name"
			));
		}
		(name, all) if all.iter().any(|(id, _)| *id == name) => name,
		(name, _) => {
			let known = known();
			return Err(format!(
				"there is no reviewer '{name}'; there are {known}"
			));
		}
	};
	let is_after = read.says == "ready_after";
	if is_after && read.after.is_empty() {
		return Err(
			"field 'after' must name the findings to be dealt with first"
				.into(),
		);
	}
	if !is_after && !read.after.is_empty() {
		return Err("only ready_after has a field 'after'".into());
	}
	let found = whole(run)?;
	let is = |one: &Object, key: &str, value: &str| {
		one.get(key).and_then(Value::as_str) == Some(value)
	};
	let is_there = |id: &&String| found.iter().any(|one| is(one, "id", id));
	if let Some(strange) = read.after.iter().find(|id| !is_there(id)) {
		return Err(format!("there is no finding '{strange}' in this run"));
	}
	let is_older =
		|one: &&Object| one.get("older").and_then(Value::as_bool) == Some(true);
	let older = found.iter().filter(is_older);
	if let Some(id) = read
		.after
		.iter()
		.find(|id| older.clone().any(|one| is(one, "id", id)))
	{
		return Err(format!(
			"{id} is older than the change, which does not wait for it: leave \
			 it out of after"
		));
	}
	// With several, one cannot know what the others found.
	if read.says == "ready" && speakers.len() == 1 {
		let mut own = found.iter().filter(|one| !is_older(one));
		let high = own.find(|one| is(one, "severity", "high"));
		if let Some(id) = high.and_then(|one| one.get("id")?.as_str()) {
			return Err(format!(
				"{id} is high, so this is not ready; say ready_after or \
				 not_yet"
			));
		}
	}
	if read.says == "ready" {
		let all = second::earlier(run)?.unwrap_or_default();
		let open = all
			.iter()
			.find(|one| one.says != "gone" && one.severity == SEVERITIES[0]);
		if let Some(one) = open {
			return Err(format!(
				"the earlier finding {} is high and {}, so this is not \
				 ready: record with rechecked what became of it. If it is \
				 still there it is a finding of this review too; say \
				 ready_after, or not_yet",
				one.id,
				one.words()
			));
		}
	}
	let mut line = given.clone();
	if !reviewer.is_empty() {
		line.insert("reviewer".into(), reviewer.into());
	}
	Ok(line)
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
pub(crate) fn mend(run: &Path, name: &str) -> Result<(), String> {
	let path = run.join(name);
	let failed = |error| format!("{name} could not be written: {error}");
	let bytes = run::bytes(run, name)?;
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
pub(crate) fn append(run: &Path, name: &str, line: &str) -> Result<(), String> {
	let is_new = [
		"not_checked.jsonl",
		"conclusions.jsonl",
		cost::FILE,
		gaps::FILE,
	]
	.contains(&name)
		&& fs::symlink_metadata(run.join(name)).is_err();
	if !is_new {
		mend(run, name)?;
	}
	let failed = |error| format!("{name} could not be written: {error}");
	let file = OpenOptions::new()
		.append(true)
		// A run may have begun with a program that did not make this one.
		.create_new(is_new)
		.open(run.join(name));
	let mut file = file.map_err(failed)?;
	file.write_all(line.as_bytes()).map_err(failed)
}
