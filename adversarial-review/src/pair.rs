//! Two reviews of one state, done blind to each other, and how what they found
//! compares.
//!
//! Each is a whole review of its own, and names the other in its `run.json`.
//! Which of their findings are one defect says whoever read both: two that
//! stand at one place may be two, and one may be found at two places.

use std::{
	fs::{self, File},
	io::{BufRead, BufReader},
	path::{Path, PathBuf},
};

use serde_json::{Value, json};

use crate::{
	cost::{self, Cost},
	json::{self, Object},
	path::told,
	run::{self, Facts, Finding, Run},
	runs,
};

/// How many lines two findings may be apart and still be named as maybe one.
const NEAR: i64 = 10;

/// What a run keeps of its other one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pair {
	/// The name of the other's run.
	pub other: String,
	/// The findings that are one defect, this run's first; `None` until
	/// somebody compared them.
	pub same: Option<Vec<(String, String)>>,
	/// Whether this run's reviewer came across the other; `None` where nobody
	/// looked.
	pub seen: Option<bool>,
}

/// Reads two IDs that are one defect.
fn two(raw: &Value) -> Option<(String, String)> {
	let [one, other] = raw.as_array()?.as_slice() else {
		return None;
	};
	Some((one.as_str()?.to_owned(), other.as_str()?.to_owned()))
}

impl Pair {
	/// Reads it from what `run.json` kept.
	///
	/// # Errors
	/// Which field is wrong.
	pub(crate) fn read(raw: &Object) -> Result<Self, String> {
		let other = raw.get("run").and_then(Value::as_str);
		// It becomes a part of a path.
		let other = other
			.filter(|id| {
				let is_plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
				!id.is_empty() && id.chars().all(is_plain)
			})
			.ok_or("field 'pair' must name a run")?;
		let same = match raw.get("same") {
			None => None,
			Some(all) => {
				let all = all.as_array();
				let all = all.and_then(|all| all.iter().map(two).collect());
				Some(all.ok_or("field 'same' must be a list of pairs")?)
			}
		};
		Ok(Self {
			other: other.to_owned(),
			same,
			seen: raw.get("seen").and_then(Value::as_bool),
		})
	}
}

/// The other review of a pair, as far as it is there.
#[derive(Debug, Clone, PartialEq)]
pub struct Other {
	/// Its facts.
	pub facts: Facts,
	/// What it found.
	pub findings: Vec<Finding>,
	/// What it cost.
	pub cost: Option<Cost>,
}

/// The folder of the other run of a pair.
fn folder_of(run: &Path, pair: &Pair) -> PathBuf {
	run.with_file_name(&pair.other)
}

/// Reads the other review of a pair; `None` for a single one, and where the
/// other cannot be read.
pub(crate) fn other(run: &Path, facts: &Facts) -> Option<Other> {
	let folder = folder_of(run, facts.pair.as_ref()?);
	let (facts, findings) = Run::standing(&folder).ok()?;
	Some(Other {
		cost: cost::of_run(&folder, &facts),
		facts,
		findings,
	})
}

/// What two reviews found, side by side.
#[derive(Debug, Clone, PartialEq)]
pub struct Compared<'a> {
	/// What reviewed each: this run's, then the other's.
	pub with: [String; 2],
	/// The findings that are one defect.
	pub both: Vec<(&'a Finding, &'a Finding)>,
	/// Those that only this one has.
	pub only_this: Vec<&'a Finding>,
	/// Those that only the other has.
	pub only_other: Vec<&'a Finding>,
	/// Whether somebody said which are one.
	pub is_compared: bool,
	/// Whether each came across the other.
	seen: [Option<bool>; 2],
}

/// Whether two findings stand at about one place.
fn is_near(one: &Finding, other: &Finding) -> bool {
	!one.file.is_empty()
		&& one.file == other.file
		&& one.line.abs_diff(other.line) <= NEAR.unsigned_abs()
}

impl<'a> Compared<'a> {
	/// Puts a review beside the other of its pair; `None` where it has none.
	#[must_use]
	pub fn of(
		facts: &Facts,
		findings: &'a [Finding],
		other_facts: &Facts,
		others: &'a [Finding],
	) -> Option<Self> {
		let pair = facts.pair.as_ref()?;
		let same = pair.same.as_deref().unwrap_or_default();
		let named =
			|all: &'a [Finding], id: &str| all.iter().find(|one| one.id == id);
		let both: Vec<_> = same
			.iter()
			.filter_map(|(one, other)| {
				Some((named(findings, one)?, named(others, other)?))
			})
			.collect();
		let this = |one: &&Finding| both.iter().all(|(it, _)| it.id != one.id);
		let that = |one: &&Finding| both.iter().all(|(_, it)| it.id != one.id);
		let mut with = [facts.reviewed_with(), other_facts.reviewed_with()];
		if with[0] == with[1] {
			// Two of a kind are told apart by their runs.
			for (with, facts) in with.iter_mut().zip([facts, other_facts]) {
				*with = format!("{with} in {}", facts.run_id);
			}
		}
		Some(Self {
			with,
			only_this: findings.iter().filter(this).collect(),
			only_other: others.iter().filter(that).collect(),
			is_compared: pair.same.is_some(),
			seen: [
				pair.seen,
				other_facts.pair.as_ref().and_then(|pair| pair.seen),
			],
			both,
		})
	}

	/// How many defects both found: what one review says as two findings may be
	/// one in the other.
	fn defects(&self) -> usize {
		let mut groups: Vec<(Vec<&str>, Vec<&str>)> = Vec::new();
		for (this, other) in &self.both {
			let (this, other) = (&*this.id, &*other.id);
			let (near, mut apart): (Vec<_>, Vec<_>) = groups
				.into_iter()
				.partition(|(a, b)| a.contains(&this) || b.contains(&other));
			let mut group = (vec![this], vec![other]);
			for (a, b) in near {
				group.0.extend(a);
				group.1.extend(b);
			}
			apart.push(group);
			groups = apart;
		}
		groups.len()
	}

	/// How many are whose, in words.
	#[must_use]
	pub fn words(&self) -> String {
		let [this, other] = &self.with;
		if !self.is_compared {
			return format!(
				"not compared yet: {} by {this}, {} by {other}",
				self.only_this.len(),
				self.only_other.len()
			);
		}
		format!(
			"{} found by both, {} only by {this}, {} only by {other}",
			self.defects(),
			self.only_this.len(),
			self.only_other.len()
		)
	}

	/// Whether one saw the other, in words.
	#[must_use]
	pub fn seen(&self) -> String {
		let who = |what: Option<bool>| -> Vec<&str> {
			let all = self.with.iter().zip(self.seen);
			all.filter(|(_, seen)| *seen == what)
				.map(|(with, _)| &**with)
				.collect()
		};
		let mut words = Vec::new();
		let saw = who(Some(true));
		if !saw.is_empty() {
			words.push(format!(
				"{} came across the name of the other review, and may have \
				 read it.",
				saw.join(" and ")
			));
		}
		let unknown = who(None);
		if !unknown.is_empty() {
			words.push(format!(
				"Whether {} came across the other was not looked at.",
				unknown.join(" or ")
			));
		}
		if words.is_empty() {
			return "Neither came across the name of the other.".into();
		}
		words.join(" ")
	}

	/// The pairs that stand at about one place, and that nobody named yet.
	fn maybe(&self) -> Value {
		if self.is_compared {
			return json!([]);
		}
		let near = self.only_this.iter().flat_map(|one| {
			let others = self.only_other.iter();
			let near = others.filter(|other| is_near(one, other));
			near.map(|other| json!([one.id, other.id]))
		});
		near.collect()
	}
}

/// A finding, as whoever compares is told.
fn finding(one: &Finding) -> Value {
	json!({
		"id": one.id, "severity": one.severity, "status": one.status,
		"file": one.file, "line": one.line, "summary": one.summary,
		"failure_scenario": one.failure_scenario, "also_at": one.also_at,
	})
}

/// What to do with a comparison that nobody made yet.
const HOW: &str = "Say which findings are the same defect: read the summaries \
	and scenarios of both, since a place alone does not show it (maybe has \
	those that stand at one). Read also_at too before you hold one to be found \
	by only one: a review may say there, in a line of another finding, what \
	the other has as a finding of its own, and that is a pair as well. Then call this again with same, a list of pairs \
	of IDs, this run's first; an empty list where none is.";

/// Makes the reports of both of a pair anew.
fn render(run: &Path) -> Result<(), String> {
	let held = runs::hold(run)?;
	runs::render(run)?;
	drop(held);
	runs::refresh_other(run);
	Ok(())
}

/// Changes what a run keeps of its pair.
fn change(run: &Path, with: impl Fn(&mut Object)) -> Result<(), String> {
	let _held = runs::hold(run)?;
	let mut meta = json::object(&run::file(run, "run.json")?)
		.map_err(|flaw| format!("run.json: {}", flaw.words()))?;
	if let Some(Value::Object(pair)) = meta.get_mut("pair") {
		with(pair);
		runs::store_meta(run, &meta)?;
	}
	Ok(())
}

/// Has two runs name each other.
///
/// # Errors
/// That it could not be written.
pub(crate) fn join(one: &Path, other: &Path) -> Result<(), String> {
	for (run, other) in [(one, other), (other, one)] {
		let name = other.file_name().unwrap_or_default().to_string_lossy();
		let _held = runs::hold(run)?;
		let mut meta = json::object(&run::file(run, "run.json")?)
			.map_err(|flaw| format!("run.json: {}", flaw.words()))?;
		meta.insert("pair".into(), json!({"run": name}));
		runs::store_meta(run, &meta)?;
	}
	Ok(())
}

/// Compares a run with the other of its pair. `same` has the findings that are
/// one defect, which is kept; without it nothing is changed.
///
/// # Errors
/// Why there is nothing to compare, or what is wrong with `same`.
pub(crate) fn compare(
	run: &Path,
	same: Option<&[Vec<String>]>,
) -> Result<Value, String> {
	let (mut facts, findings) = Run::standing(run)?;
	let Some(pair) = facts.pair.clone() else {
		return Err(
			"this review is not one of two: a start with second makes \
		            those"
				.into(),
		);
	};
	let folder = folder_of(run, &pair);
	if !folder.join("run.json").is_file() {
		return Err(format!(
			"the other review, {}, is not there any more",
			pair.other
		));
	}
	let (mut other_facts, others) = Run::standing(&folder)?;
	for facts in [&facts, &other_facts] {
		if facts.state != "complete" {
			return Err(format!(
				"the review {} is not complete, so there is nothing to \
				 compare yet",
				facts.run_id
			));
		}
	}
	if let Some(same) = same {
		let mut pairs = Vec::new();
		for one in same {
			let [this, other] = one.as_slice() else {
				return Err("each of same is a pair: the ID of this review's \
				            finding, then the other's"
					.into());
			};
			for (id, all, of) in [
				(this, &findings, &facts.run_id),
				(other, &others, &other_facts.run_id),
			] {
				if !all.iter().any(|one| one.id == *id) {
					return Err(format!("there is no finding '{id}' in {of}"));
				}
			}
			let pair = (this.clone(), other.clone());
			if !pairs.contains(&pair) {
				pairs.push(pair);
			}
		}
		let turned = |(this, other): &(String, String)| json!([other, this]);
		let turned: Value = pairs.iter().map(turned).collect();
		let kept = json!(pairs);
		change(run, |pair| {
			pair.insert("same".into(), kept.clone());
		})?;
		change(&folder, |pair| {
			pair.insert("same".into(), turned.clone());
		})?;
		render(run)?;
		facts = Run::standing(run)?.0;
		other_facts = Run::standing(&folder)?.0;
	}
	let compared = Compared::of(&facts, &findings, &other_facts, &others)
		.ok_or("this review is not one of two")?;
	let list = |all: &[&Finding]| -> Value {
		all.iter().map(|one| finding(one)).collect()
	};
	let both: Value = compared
		.both
		.iter()
		.map(
			|(this, other)| json!({"this": finding(this), "other": finding(other)}),
		)
		.collect();
	let cost = |folder: &Path, facts: &Facts| {
		cost::of_run(folder, facts).map(|cost| cost.told())
	};
	let mut told_of = json!({
		"words": compared.words(),
		"is_compared": compared.is_compared,
		"seen": compared.seen(),
		"this": {
			"run": told(run), "with": compared.with[0],
			"cost": cost(run, &facts),
		},
		"other": {
			"run": told(&folder), "with": compared.with[1],
			"cost": cost(&folder, &other_facts),
		},
		"both": both,
		"only_this": list(&compared.only_this),
		"only_other": list(&compared.only_other),
		"maybe": compared.maybe(),
	});
	if !compared.is_compared {
		told_of["how"] = HOW.into();
	}
	Ok(told_of)
}

/// Looks whether an agent of a run came across the other of its pair, by the
/// name of that in all that it was told and did. A run that is none of two is
/// left alone.
///
/// # Errors
/// That the transcript cannot be read, or nothing be written.
pub(crate) fn saw(run: &Path, transcript: &Path) -> Result<(), String> {
	let facts = Run::standing(run)?.0;
	let Some(pair) = facts.pair else {
		return Ok(());
	};
	// What an agent is asked once its review is over colors nothing in it.
	if facts.state != "running" && pair.seen.is_some() {
		return Ok(());
	}
	let failed = |error| format!("the transcript could not be read: {error}");
	let mut lines = BufReader::new(File::open(transcript).map_err(failed)?);
	let name = pair.other.as_bytes();
	let mut line = Vec::new();
	let mut has_seen = false;
	while !has_seen && lines.read_until(b'\n', &mut line).map_err(failed)? > 0 {
		has_seen = line.windows(name.len()).any(|part| part == name);
		line.clear();
	}
	change(run, |pair| {
		let before = pair.get("seen").and_then(Value::as_bool);
		let seen = has_seen || before == Some(true);
		pair.insert("seen".into(), seen.into());
	})?;
	if facts.state == "complete" {
		render(run)?;
	}
	Ok(())
}

/// Takes a run away that was just made, with nobody told of it.
pub(crate) fn undo(run: &Path, home: Option<&Path>) {
	if let Some(home) = home {
		crate::exact::let_go(run, home);
	}
	let _ = fs::remove_dir_all(run);
}
