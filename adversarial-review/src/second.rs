//! A second look: what an earlier review found, as a list that a fresh
//! reviewer checks off.
//!
//! It is given the defects and not what became of them. How somebody says that
//! one was mended is a claim that it works, and those never reach a reviewer.

use std::{collections::HashSet, fs, path::Path};

use serde_json::{Value, json};

use crate::{
	brief::fenced,
	json::{self, Object},
	pair::Pair,
	run::{self, Facts, Finding, Run, SEVERITIES},
};

/// The file with the earlier findings.
pub(crate) const LIST: &str = "earlier.jsonl";

/// The file with what the reviewer says of each.
pub(crate) const ANSWERS: &str = "rechecks.jsonl";

/// What it may say, and each in words.
const SAYS: [(&str, &str); 3] = [
	("gone", "gone"),
	("still_there", "still there"),
	("cannot_tell", "cannot tell"),
];

/// What stands before the ID of a finding that is from before the earlier
/// review, whose own may have the same.
const LEFT_OVER: &str = "E-";

/// What stands before the ID of a finding of the other review, where the
/// earlier one was one of two.
const OTHER: &str = "B-";

/// Whether an ID is one that only a finding of an earlier review has.
pub(crate) fn is_reserved(id: &str) -> bool {
	id.starts_with(LEFT_OVER) || id.starts_with(OTHER)
}

/// Gives each finding an ID of its own. In a run of an older version a
/// reviewer may have taken one that was on its list, and one answer would then
/// count for two.
fn apart(findings: &mut [Listed]) {
	let mut taken = HashSet::new();
	for one in findings {
		let id = one.id.clone();
		let mut number = 2;
		while !taken.insert(one.id.clone()) {
			one.id = format!("{id}-{number}");
			number += 1;
		}
	}
}

/// A finding of an earlier review, without what became of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
	/// Its ID.
	id: String,
	/// How severe it was held to be.
	severity: String,
	/// The file; empty for none.
	file: String,
	/// The line in it; 0 for none.
	line: i64,
	/// The defect in a sentence.
	summary: String,
	/// The input or state, and the wrong result.
	failure_scenario: String,
	/// Other places with the same defect.
	also_at: Vec<String>,
	/// The findings beside it that somebody held to be the same defect.
	same_as: Vec<String>,
}

impl Listed {
	/// Takes it from the review that found it.
	fn of(one: Finding) -> Self {
		Self {
			id: one.id,
			severity: one.severity,
			file: one.file,
			line: one.line,
			summary: one.summary,
			failure_scenario: one.failure_scenario,
			also_at: one.also_at,
			same_as: Vec::new(),
		}
	}

	/// Reads it from a list of a run.
	fn read(raw: &Object) -> Self {
		let also = raw.get("also_at").and_then(Value::as_array);
		let also = also.into_iter().flatten().filter_map(Value::as_str);
		Self {
			id: text(raw, "id"),
			severity: text(raw, "severity"),
			file: text(raw, "file"),
			line: raw.get("line").and_then(Value::as_i64).unwrap_or(0),
			summary: text(raw, "summary"),
			failure_scenario: text(raw, "failure_scenario"),
			also_at: also.map(str::to_owned).collect(),
			same_as: Vec::new(),
		}
	}
}

/// The earlier review, as a new one goes by it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Since {
	/// The name of its run.
	pub(crate) run_id: String,
	/// Where it was one of two, the other, whose findings are among these too;
	/// empty for none.
	pub(crate) other: String,
	/// The tree it reviewed.
	pub(crate) tree: String,
	/// What it compared that with.
	pub(crate) base: String,
	/// The commit it was made on; empty where nothing says so.
	pub(crate) head: String,
	/// What it found, but for what is invalid, and before that what it was
	/// itself to look at again and did not find gone; then the same of the
	/// other.
	pub(crate) findings: Vec<Listed>,
	/// What whoever starts a review is to know of these.
	notes: Vec<String>,
	/// Whether the change to be reviewed starts from another state than that.
	pub(crate) is_apart: bool,
}

/// What one run has to hand over.
struct Open {
	/// Its facts.
	facts: Facts,
	/// What was left from before it.
	before: Vec<Listed>,
	/// What it found.
	own: Vec<Listed>,
	/// How many of its findings are invalid.
	invalid: usize,
	/// How many others are older than the change it was of.
	older: usize,
}

impl Open {
	/// Reads it from a run's folder.
	fn of(run: &Path) -> Result<Self, String> {
		let (facts, findings) = Run::standing(run)?;
		if facts.state != "complete" {
			return Err(format!(
				"the review {} is not complete, so there is nothing yet to \
				 look at again",
				facts.run_id
			));
		}
		let all = findings.len();
		let live: Vec<Finding> = findings
			.into_iter()
			.filter(|one| one.status != "invalid")
			.collect();
		let invalid = all - live.len();
		let older = live.iter().filter(|one| one.is_older).count();
		let own: Vec<Listed> = live
			.into_iter()
			.filter(|one| !one.is_older)
			.map(Listed::of)
			.collect();
		let answers = earlier(run)?.unwrap_or_default();
		let is_open = |one: &Listed| {
			answers
				.iter()
				.any(|it| it.id == one.id && it.says != "gone")
		};
		let before = if answers.is_empty() {
			Vec::new()
		} else {
			let read = |raw: &Object| Ok(Listed::read(raw));
			run::lines(&run::file(run, LIST)?, LIST, read)?
		};
		let before = before.into_iter().filter(is_open).map(|one| Listed {
			id: format!("{LEFT_OVER}{}", one.id),
			..one
		});
		Ok(Self {
			facts,
			before: before.collect(),
			invalid,
			older,
			own,
		})
	}

	/// That some are left out, if any are, and why.
	fn left_out(&self) -> Vec<String> {
		let one = |(count, why): (usize, &str)| {
			let (s, are) = match count {
				0 => return None,
				1 => ("", "is"),
				_ => ("s", "are"),
			};
			Some(format!(
				"{count} finding{s} of {} {are} left out, as {why}.",
				self.facts.run_id
			))
		};
		[
			(self.invalid, "invalid"),
			(self.older, "older than the change"),
		]
		.into_iter()
		.filter_map(one)
		.collect()
	}
}

impl Since {
	/// Reads it from its run's folder.
	///
	/// # Errors
	/// Why no second look can go by it.
	pub(crate) fn read(run: &Path) -> Result<Self, String> {
		let open = Open::of(run)?;
		let id = open.facts.run_id.clone();
		let Some(exact) = open.facts.exact.clone() else {
			return Err(format!(
				"the review {id} was not of an exact state, so nothing says \
				 what it saw: review the change as a whole"
			));
		};
		let mut since = Self {
			// Before that was kept, a commit alone said it.
			head: if exact.head.is_empty() {
				exact.commit
			} else {
				exact.head
			},
			run_id: id,
			tree: exact.tree,
			base: exact.base,
			notes: open.left_out(),
			..Self::default()
		};
		if let Some(pair) = &open.facts.pair {
			let folder = run.with_file_name(&pair.other);
			match since.other_of(&folder, pair, &open) {
				Ok(other) => {
					since.other.clone_from(&pair.other);
					since.notes.push(format!(
						"The findings of {}, the other review of that state, \
						 are handed over too, as {OTHER}F1 and so on.",
						pair.other
					));
					since.findings = other;
				}
				Err(why) => since.notes.push(format!(
					"What the other review of that state, {}, found is not \
					 handed over: {why}.",
					pair.other
				)),
			}
		}
		let others = std::mem::take(&mut since.findings);
		since.findings = open.before;
		since.findings.extend(open.own);
		since.findings.extend(others);
		apart(&mut since.findings);
		Ok(since)
	}

	/// What the other review of a pair has to hand over beside this one's.
	fn other_of(
		&mut self,
		folder: &Path,
		pair: &Pair,
		open: &Open,
	) -> Result<Vec<Listed>, String> {
		if !folder.join("run.json").is_file() {
			return Err("it is not there any more".into());
		}
		let other = Open::of(folder)?;
		let tree = other.facts.exact.as_ref().map(|exact| &exact.tree);
		if tree != Some(&self.tree) {
			return Err("it saw another state".into());
		}
		self.notes.extend(other.left_out());
		// Both may have gone by one list.
		let is_one = other.facts.since == open.facts.since;
		let is_new = |one: &Listed| {
			!is_one || !open.before.iter().any(|own| own.id == one.id)
		};
		let same = pair.same.as_deref().unwrap_or_default();
		let same_as = |id: &str| {
			let of_it = same.iter().filter(|(_, theirs)| theirs == id);
			let own = of_it.map(|(own, _)| own);
			own.filter(|own| open.own.iter().any(|one| one.id == **own))
				.cloned()
				.collect()
		};
		let before = other.before.into_iter().filter(is_new);
		let own = other.own.into_iter().map(|one| Listed {
			same_as: same_as(&one.id),
			..one
		});
		let all = before.chain(own).map(|one| Listed {
			id: format!("{OTHER}{}", one.id),
			..one
		});
		Ok(all.collect())
	}

	/// What whoever starts a review is to know of what is handed over.
	pub(crate) fn notes(&self) -> impl Iterator<Item = String> {
		self.notes.iter().cloned()
	}

	/// Those from before the earlier review, by ID.
	pub(crate) fn left_over(&self) -> impl Iterator<Item = &str> {
		let ids = self.findings.iter().map(|one| &*one.id);
		ids.filter(|id| {
			let id = id.strip_prefix(OTHER).unwrap_or(id);
			id.starts_with(LEFT_OVER)
		})
	}

	/// What the run's folder keeps of it: the list without what became of
	/// anything on it, and no answer yet.
	pub(crate) fn files(&self) -> [(&'static str, String); 2] {
		let line = |one: &Listed| {
			let mut line = Object::new();
			for (key, value) in [
				("id", &one.id),
				("severity", &one.severity),
				("file", &one.file),
				("summary", &one.summary),
				("failure_scenario", &one.failure_scenario),
			] {
				line.insert(key.into(), value.clone().into());
			}
			line.insert("line".into(), one.line.into());
			line.insert("also_at".into(), one.also_at.clone().into());
			json::line(&line)
		};
		let list = self.findings.iter().map(line).collect();
		[(LIST, list), (ANSWERS, String::new())]
	}

	/// The list as its reviewer reads it.
	pub(crate) fn listed(&self) -> String {
		let one = |one: &Listed| {
			let place = match (&*one.file, one.line) {
				("", _) => String::new(),
				(file, 0) => format!(", {file}"),
				(file, line) => format!(", {file}:{line}"),
			};
			let also = if one.also_at.is_empty() {
				String::new()
			} else {
				format!("\n\nAlso at:\n{}", one.also_at.join("\n"))
			};
			// A text of an agent's may look like a part of the brief.
			let what = fenced(&format!(
				"{}\n\n{}{also}",
				one.summary, one.failure_scenario
			));
			let same = if one.same_as.is_empty() {
				String::new()
			} else {
				format!(
					"\n\nHeld to be the same defect as {}. Answer for each.",
					one.same_as.join(" and ")
				)
			};
			format!("### {} ({}{place})\n\n{what}{same}", one.id, one.severity)
		};
		let all: Vec<String> = self.findings.iter().map(one).collect();
		all.join("\n\n")
	}
}

/// A finding of the earlier review, and what was said of it since.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Earlier {
	/// Its ID there.
	pub id: String,
	/// How severe it was held to be.
	pub severity: String,
	/// The defect in a sentence.
	pub summary: String,
	/// `gone`, `still_there` or `cannot_tell`; empty where nobody answered.
	pub says: String,
	/// Why.
	pub why: String,
}

impl Earlier {
	/// What was said of it, in words.
	#[must_use]
	pub fn words(&self) -> &'static str {
		let known = SAYS.iter().find(|(says, _)| *says == self.says);
		known.map_or("unanswered", |(_, words)| words)
	}
}

/// A text of a line; empty where it has none.
fn text(raw: &Object, key: &str) -> String {
	let text = raw.get(key).and_then(Value::as_str);
	text.unwrap_or_default().to_owned()
}

/// The earlier findings of a run with what was last said of each; `None` for
/// one that is no second look.
///
/// # Errors
/// Which file cannot be read.
pub fn earlier(run: &Path) -> Result<Option<Vec<Earlier>>, String> {
	if fs::symlink_metadata(run.join(LIST)).is_err() {
		return Ok(None);
	}
	let whole = |raw: &Object| Ok(raw.clone());
	let list = run::lines(&run::file(run, LIST)?, LIST, whole)?;
	let said = run::lines(&run::written(run, ANSWERS)?, ANSWERS, whole)?;
	let one = |raw: &Object| {
		let id = text(raw, "id");
		let last = said.iter().rev().find(|one| text(one, "finding") == id);
		let of = |key| last.map(|last| text(last, key)).unwrap_or_default();
		Earlier {
			severity: text(raw, "severity"),
			summary: text(raw, "summary"),
			says: of("says"),
			why: of("why"),
			id,
		}
	};
	Ok(Some(list.iter().map(one).collect()))
}

/// Checks what a reviewer says of an earlier finding.
///
/// # Errors
/// What is wrong with it.
pub(crate) fn answer(run: &Path, given: &Object) -> Result<Object, String> {
	let Some(list) = earlier(run)? else {
		return Err("this review is no second look, so it has no earlier \
		            findings"
			.into());
	};
	let known = ["finding", "says", "why"];
	if let Some(other) = given.keys().find(|key| !known.contains(&key.as_str()))
	{
		return Err(format!(
			"there is no field '{other}'; there are {}",
			known.join(", ")
		));
	}
	let id = text(given, "finding");
	if !list.iter().any(|one| one.id == id) {
		let ids: Vec<&str> = list.iter().map(|one| &*one.id).collect();
		return Err(format!(
			"there is no earlier finding '{id}'; there are {}",
			ids.join(", ")
		));
	}
	let says = text(given, "says");
	if !SAYS.iter().any(|(one, _)| *one == says) {
		let all = SAYS.map(|(one, _)| one).join(", ");
		return Err(format!(
			"field 'says' must be one of {all}, and is '{says}'"
		));
	}
	if text(given, "why").trim().is_empty() {
		return Err("field 'why' is empty".into());
	}
	// The other way around it is refused with the conclusion.
	let is_high = |one: &Earlier| one.id == id && one.severity == SEVERITIES[0];
	let said = run::conclusions(run)?.unwrap_or_default();
	let is_ready = said.last().is_some_and(|last| last.says == "ready");
	if says != "gone" && is_ready && list.iter().any(is_high) {
		return Err(format!(
			"your conclusion says ready, and {id} is high: give another \
			 conclusion first, ready_after or not_yet"
		));
	}
	Ok(given.clone())
}

/// How many are gone and how many not, such as `3 gone, 1 unanswered (F2)`.
#[must_use]
pub fn words(all: &[Earlier]) -> String {
	let mut parts = Vec::new();
	let named = SAYS.map(|(_, words)| words).into_iter();
	for words in named.chain(["unanswered"]) {
		let of_it: Vec<&str> = all
			.iter()
			.filter(|one| one.words() == words)
			.map(|one| &*one.id)
			.collect();
		if of_it.is_empty() {
			continue;
		}
		let count = of_it.len();
		parts.push(if words == "gone" {
			format!("{count} {words}")
		} else {
			format!("{count} {words} ({})", of_it.join(", "))
		});
	}
	parts.join(", ")
}

/// All of it, as an agent is told; nothing where there was no finding.
pub(crate) fn told(all: &[Earlier]) -> Value {
	let findings: Value = all
		.iter()
		.map(|one| {
			let of = |text: &str| (!text.is_empty()).then(|| text.to_owned());
			json!({
				"id": one.id, "severity": one.severity,
				"summary": one.summary,
				"says": of(&one.says), "why": of(&one.why),
			})
		})
		.collect();
	json!({"words": words(all), "findings": findings})
}
