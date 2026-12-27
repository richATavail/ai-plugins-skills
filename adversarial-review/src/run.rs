//! What a run's files hold.
//!
//! Agents write most of them, and one may be stopped in the middle of a line.
//! That line is passed over. Any other bad line is refused, with where it is,
//! since to drop it could hide a finding.

use std::{
	collections::{HashMap, HashSet},
	fs,
	path::Path,
	time::Duration,
};

use serde_json::Value;

use crate::{
	building::Building,
	cost::{self, Cost},
	disk::Holds,
	json::{self, Flaw, Object},
	left::Left,
	look::LookAt,
	pair::{self, Other, Pair},
	program::Program,
	second::{self, Earlier},
	writer::{self, Checked},
};

/// How severe a finding may be, the most severe first, as they are shown.
pub const SEVERITIES: [&str; 3] = ["high", "medium", "low"];

/// Where a finding may stand.
pub const STATUSES: [&str; 4] = ["open", "fixed", "deferred", "invalid"];

/// How sure a reviewer or a verifier may be of a finding.
pub const VERDICTS: [&str; 2] = ["confirmed", "plausible"];

/// Why something was not checked: it was left out, it could not be run, or a
/// statement of the writer's was believed.
pub const GAPS: [&str; 3] = ["left_out", "could_not_run", "taken_on_trust"];

/// What a reviewer may conclude: that the code can go in, that it can once
/// some findings are dealt with, or that it cannot yet.
pub const SAYS: [&str; 3] = ["ready", "ready_after", "not_yet"];

/// A path kept out of a review of existing code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exclusion {
	/// The path, or the configured pattern.
	pub path: String,
	/// Who kept it out: `person`, `agent` or `config`.
	pub by: String,
	/// Why.
	pub reason: String,
}

/// One reviewer of existing code, and what it was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reviewer {
	/// Such as `P1`, or `P1-D2` for one dimension of a deep review.
	pub id: String,
	/// Its list of files, relative to the run's folder.
	pub files: String,
	/// Whether it did not finish.
	pub is_failed: bool,
}

/// The reviewer of one dimension of a change, in a deep review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DimensionReviewer {
	/// Such as `D1`.
	pub id: String,
	/// The dimension's name.
	pub dimension: String,
	/// Whether it did not finish.
	pub is_failed: bool,
}

/// A path that was not reviewed, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
	/// The file, or a whole folder.
	pub path: String,
	/// Why.
	pub reason: String,
}

/// How much of its list one reviewer read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
	/// The reviewer.
	pub reviewer: Reviewer,
	/// The files on its list that it recorded; none if it failed, since
	/// nothing says what it would have reported on them.
	pub read: Vec<String>,
	/// The rest of its list.
	pub unread: Vec<String>,
}

/// What a review of existing code set out to read, and what it read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
	/// Every file of the target. The total comes from here and not from the
	/// reviewers' lists, so that a reviewer missing from `run.json` shows as a
	/// gap and not as a smaller target.
	pub files: Vec<String>,
	/// What could not be reviewed.
	pub left_out: Vec<LeftOut>,
	/// What git ignores, and was skipped for it.
	pub git_ignored: Vec<LeftOut>,
	/// How far each reviewer got.
	pub readings: Vec<Reading>,
}

impl Scope {
	/// How many of the files at least one reviewer read.
	#[must_use]
	pub fn read_count(&self) -> usize {
		let read: HashSet<&String> =
			self.readings.iter().flat_map(|one| &one.read).collect();
		let files: HashSet<&String> = self.files.iter().collect();
		read.intersection(&files).count()
	}

	/// The files that are on no reviewer's list.
	#[must_use]
	pub fn unassigned(&self) -> Vec<&String> {
		let given: HashSet<&String> = self
			.readings
			.iter()
			.flat_map(|one| one.read.iter().chain(&one.unread))
			.collect();
		let mut files: Vec<&String> = self.files.iter().collect();
		files.retain(|path| !given.contains(path));
		files
	}
}

/// The exact state that a run reviewed, for one that was given one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exact {
	/// `staged`, `commit`, `tree` or `patch`.
	pub kind: String,
	/// The commit; empty for what is none.
	pub commit: String,
	/// Its tree.
	pub tree: String,
	/// The commit it was made on; empty where nothing says so.
	pub head: String,
	/// The commit or the tree it was compared with.
	pub base: String,
	/// The paths that counted, as git takes them.
	pub paths: Vec<String>,
	/// Whether the worktree's index held it at the start.
	pub is_held: bool,
	/// How the worktree differed at the end, in words; empty where it did not.
	pub moved_on: String,
}

/// Reads an exact state from its entry in `run.json`.
fn exact(raw: &Object) -> Result<Exact, String> {
	let id = |key: &str, or: Option<&str>| {
		let id = text(raw, key, or)?;
		// It is given to git, which would take another word for an option.
		if id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
			return Ok(id);
		}
		Err(format!("field '{key}' must be an id of git's"))
	};
	Ok(Exact {
		kind: choice(
			raw,
			"kind",
			&["staged", "commit", "tree", "patch"],
			None,
		)?,
		commit: id("commit", Some(""))?,
		tree: id("tree", None)?,
		head: id("head", Some(""))?,
		base: id("base", None)?,
		paths: texts(raw, "paths")?,
		is_held: raw.get("is_held") == Some(&true.into()),
		moved_on: text(raw, "moved_on", Some(""))?,
	})
}

/// The facts of a run, from `run.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
	/// The name of the run's folder.
	pub run_id: String,
	/// `generic` or `wovenspec`.
	pub variant: String,
	/// `goal-checked` where a goal was given, else `blind`.
	pub review: String,
	/// `base` or `deep`.
	pub mode: String,
	/// What was reviewed, in words.
	pub scope: String,
	/// The commit the scope is measured from.
	pub base_commit: String,
	/// The model that reviewed.
	pub reviewer_model: String,
	/// How hard it thought; empty for a run from before that was chosen.
	pub reviewer_effort: String,
	/// The profile it was done with; empty for none.
	pub profile: String,
	/// For the second of two reviews, the profile whose checklist and
	/// documents it went by, empty for none; `None` where those were its own.
	pub asked_as: Option<String>,
	/// Whether a session started it by itself.
	pub is_by_session: bool,
	/// `none`, `argument` or `tracker`.
	pub goal_source: String,
	/// The goal in the person's own words; empty for a blind review.
	pub goal: String,
	/// `running`, `complete` or `failed`.
	pub state: String,
	/// Whether existing code was reviewed, and not a change.
	pub is_path: bool,
	/// What was picked, for a review of existing code.
	pub paths: Vec<String>,
	/// What was kept out of one.
	pub excluded: Vec<Exclusion>,
	/// Who read what in one.
	pub reviewers: Vec<Reviewer>,
	/// Who reviewed which dimension of a change; empty for a base review, and
	/// for a deep one from before they were named.
	pub dimension_reviewers: Vec<DimensionReviewer>,
	/// Whether a finding that a verifier answered on is marked so: in a deep
	/// review, but for those from before that was done.
	pub marks_verified: bool,
	/// Whether the run is closed: every finding was dealt with.
	pub is_closed: bool,
	/// The exact state that was reviewed; `None` for the live files.
	pub exact: Option<Exact>,
	/// The worktree that was reviewed, for a run that is kept elsewhere; empty
	/// for one that lies in it. To be believed only as
	/// [`reviewed`](crate::place::reviewed) does.
	pub worktree: String,
	/// What was checked out there; empty where that was not kept.
	pub branch: String,
	/// The other review of the same state; `None` for a single one.
	pub pair: Option<Pair>,
	/// The places its reviewers are asked about once they have concluded.
	pub look_at: Option<LookAt>,
	/// The run whose state this one starts from; empty for a first look.
	pub since: String,
	/// Where that was one of two, the other, whose findings were handed over
	/// too; empty for none.
	pub since_other: String,
	/// What came between the two and nobody looked at, in words; empty for
	/// nothing.
	pub since_gap: String,
	/// What held for building.
	pub building: Building,
	/// What there was to run; `None` for nothing.
	pub program: Option<Program>,
	/// What the reviewers left in the folder, as counted at the end.
	pub left: Option<Left>,
	/// What it held on disk when it ended; `None` for one from before that
	/// was looked at.
	pub holds: Option<Holds>,
	/// How many reviewers it was started with.
	pub agents: usize,
}

/// How long nothing in a run may change before nobody can be at work on it.
const QUIET: Duration = Duration::from_secs(10 * 60);

/// The same where the reviewer has a copy, in which it may build and try things
/// of which nothing shows in the run's folder.
const QUIET_BUILDING: Duration = Duration::from_secs(45 * 60);

impl Facts {
	/// How long nothing in the run may change before it is taken for one whose
	/// reviewer is gone. The plugin's pane has the same rule.
	#[must_use]
	pub const fn quiet(&self) -> Duration {
		if self.exact.is_some() && !matches!(self.building, Building::None) {
			QUIET_BUILDING
		} else {
			QUIET
		}
	}

	/// The profile in words: empty for none, and where it was asked by the
	/// checklist and documents of another, such as `quick, asked as data`.
	#[must_use]
	pub fn profile_words(&self) -> String {
		let or_none =
			|name: &str| if name.is_empty() { "none" } else { name }.to_owned();
		self.asked_as.as_deref().map_or_else(
			|| self.profile.clone(),
			|first| {
				format!(
					"{}, asked as {}",
					or_none(&self.profile),
					or_none(first)
				)
			},
		)
	}

	/// What reviewed, such as `opus at high effort`.
	#[must_use]
	pub fn reviewed_with(&self) -> String {
		if self.reviewer_effort.is_empty() {
			return self.reviewer_model.clone();
		}
		format!("{} at {} effort", self.reviewer_model, self.reviewer_effort)
	}

	/// Who is to give a conclusion, by ID, and whether it did not finish. The
	/// only reviewer of a change has no ID, and is given as an empty one. There
	/// is nobody where several reviewed and their names were not kept.
	#[must_use]
	pub fn speakers(&self) -> Vec<(&str, bool)> {
		let on_code = self.reviewers.iter();
		let on_change = self.dimension_reviewers.iter();
		let all: Vec<(&str, bool)> = on_code
			.map(|one| (&*one.id, one.is_failed))
			.chain(on_change.map(|one| (&*one.id, one.is_failed)))
			.collect();
		if all.is_empty() && self.mode != "deep" {
			return vec![("", false)];
		}
		all
	}

	/// What the IDs of a reviewer's findings begin with, where there are
	/// several: its name, less that of the part where all have the same one.
	pub(crate) fn mark_of<'a>(&self, reviewer: &'a str) -> &'a str {
		let part = |id: &str| Some(id.split_once('-')?.0.to_owned());
		let own = part(reviewer);
		let is_same = |(id, _): &(&str, bool)| part(id) == own;
		match reviewer.split_once('-') {
			Some((_, rest)) if self.speakers().iter().all(is_same) => rest,
			_ => reviewer,
		}
	}

	/// Whether a finding is by a reviewer: with several, by its ID.
	pub(crate) fn is_by(&self, finding: &str, reviewer: &str) -> bool {
		let rest = finding.strip_prefix(self.mark_of(reviewer));
		self.speakers().len() == 1
			|| rest.is_some_and(|rest| rest.starts_with('-'))
	}

	/// Whether a finding was recorded or corrected after its reviewer was asked
	/// about places.
	#[must_use]
	pub fn is_asked_for(&self, finding: &Finding) -> bool {
		let look = self.look_at.as_ref();
		look.is_some_and(|look| look.found.contains(&finding.id))
	}

	/// Whether a finding was to be verified and nobody did.
	#[must_use]
	pub fn is_unverified(&self, finding: &Finding) -> bool {
		self.marks_verified && self.state == "complete" && !finding.is_verified
	}
}

/// One defect a reviewer reported, from a line of `findings.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
	/// Its ID, of which the run has no other.
	pub id: String,
	/// One of [`SEVERITIES`].
	pub severity: String,
	/// The check that found it.
	pub dimension: String,
	/// The file, relative to the project; empty when it is about none.
	pub file: String,
	/// The line, from 1; 0 when it is about none.
	pub line: i64,
	/// The defect in a sentence.
	pub summary: String,
	/// The input or state, and the wrong result.
	pub failure_scenario: String,
	/// One of [`VERDICTS`].
	pub verdict: String,
	/// One of [`STATUSES`].
	pub status: String,
	/// What became of it.
	pub resolution: String,
	/// What the reviewer ran or read to confirm it.
	pub evidence: String,
	/// Other places with the same defect.
	pub also_at: Vec<String>,
	/// How severe whoever acted on it holds it to be, one of [`SEVERITIES`];
	/// empty where they did not say.
	pub own_severity: String,
	/// The command that showed what became of it.
	pub settled_command: String,
	/// What that command showed.
	pub settled_showed: String,
	/// Whether a verifier answered on it.
	pub is_verified: bool,
	/// Whether it was there before the change that was reviewed, and has
	/// nothing to do with that.
	pub is_older: bool,
	/// What it was before its reviewer corrected it, the oldest first.
	pub was: Vec<Finding>,
}

impl Finding {
	/// Its severity by its reviewer, and beside it the one by whoever acted on
	/// it where that is another.
	#[must_use]
	pub fn severity_told(&self) -> String {
		if self.own_severity.is_empty() || self.own_severity == self.severity {
			return self.severity.clone();
		}
		format!("{}, rated {} since", self.severity, self.own_severity)
	}
}

/// One check a reviewer made, from a line of `checks.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
	/// What was checked.
	pub name: String,
	/// What it covered, so that nothing found can be told from nothing
	/// looked at.
	pub covered: String,
}

/// Something a reviewer did not check, from a line of `not_checked.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gap {
	/// What was not checked.
	pub what: String,
	/// One of [`GAPS`].
	pub kind: String,
	/// Why.
	pub why: String,
}

/// What became of something nobody checked, from a line of
/// `followed_up.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FollowUp {
	/// The gap, by its ID.
	pub gap: String,
	/// What was done.
	pub resolution: String,
	/// The command that showed it; empty for none.
	pub command: String,
	/// What that showed.
	pub showed: String,
}

/// What one reviewer concluded, from a line of `conclusions.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conclusion {
	/// Its ID; empty for the only reviewer of a change.
	pub reviewer: String,
	/// One of [`SAYS`].
	pub says: String,
	/// For `ready_after`, the IDs of the findings to be dealt with first.
	pub after: Vec<String>,
	/// Why, in a sentence or two.
	pub why: String,
}

/// Everything a run's report is made of.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
	/// Its facts.
	pub facts: Facts,
	/// What was found, in the order it was written.
	pub findings: Vec<Finding>,
	/// What was checked.
	pub checks: Vec<Check>,
	/// What was read, for a review of existing code.
	pub scope: Option<Scope>,
	/// What was not checked; `None` for a run from before that was asked.
	pub gaps: Option<Vec<Gap>>,
	/// What became of those, in the order it was said.
	pub followed: Vec<FollowUp>,
	/// What the reviewers concluded, in the order they did; `None` as well.
	pub conclusions: Option<Vec<Conclusion>>,
	/// What it cost; `None` where that was not recorded.
	pub cost: Option<Cost>,
	/// What an earlier review found; `None` for one that is no second look.
	pub earlier: Option<Vec<Earlier>>,
	/// What the writer states of their own checks.
	pub writer: Vec<Checked>,
	/// The other review of a pair, where it can be read.
	pub other: Option<Other>,
}

/// Reads a text field; `None` for `or` makes it one that must be there.
fn text(raw: &Object, key: &str, or: Option<&str>) -> Result<String, String> {
	match (raw.get(key), or) {
		(Some(Value::String(text)), _) => Ok(text.clone()),
		(None, Some(or)) => Ok(or.to_owned()),
		_ => Err(format!("field '{key}' must be a string")),
	}
}

/// Reads a text field that may hold only some words.
fn choice(
	raw: &Object,
	key: &str,
	allowed: &[&str],
	or: Option<&str>,
) -> Result<String, String> {
	let value = text(raw, key, or)?;
	if allowed.contains(&&*value) {
		return Ok(value);
	}
	let allowed = allowed.join(", ");
	Err(format!(
		"field '{key}' must be one of {allowed}, and is '{value}'"
	))
}

/// Reads a list of texts, empty when it is not there.
fn texts(raw: &Object, key: &str) -> Result<Vec<String>, String> {
	let words = || format!("field '{key}' must be a list of strings");
	let Some(value) = raw.get(key) else {
		return Ok(Vec::new());
	};
	let items = value.as_array().ok_or_else(words)?;
	items
		.iter()
		.map(|item| item.as_str().map(str::to_owned).ok_or_else(words))
		.collect()
}

/// Reads a list of objects, empty when it is not there.
fn objects<'a>(raw: &'a Object, key: &str) -> Result<Vec<&'a Object>, String> {
	let words = || format!("field '{key}' must be a list of objects");
	let Some(value) = raw.get(key) else {
		return Ok(Vec::new());
	};
	let items = value.as_array().ok_or_else(words)?;
	items
		.iter()
		.map(|item| item.as_object().ok_or_else(words))
		.collect()
}

/// Whether a name is that of a reviewer's list, `parts/P1.txt`. `run.json`
/// names it and the report reads it, so nothing else is taken.
fn is_part_file(name: &str) -> bool {
	let id = name
		.strip_prefix("parts/")
		.and_then(|rest| rest.strip_suffix(".txt"));
	id.is_some_and(is_part_id)
}

/// Whether a name is that of a part: `P1`, `P2` and so on.
#[must_use]
pub fn is_part_id(name: &str) -> bool {
	name.strip_prefix('P').is_some_and(|number| {
		!number.is_empty()
			&& !number.starts_with('0')
			&& number.bytes().all(|byte| byte.is_ascii_digit())
	})
}

/// Whether a reviewer's entry in `run.json` says that it did not finish.
fn is_failed(raw: &Object) -> Result<bool, String> {
	match raw.get("failed") {
		None => Ok(false),
		Some(Value::Bool(is_failed)) => Ok(*is_failed),
		Some(_) => Err("field 'failed' must be true or false".into()),
	}
}

/// Reads who reviewed a dimension from its entry in `run.json`.
fn dimension_reviewer(raw: &Object) -> Result<DimensionReviewer, String> {
	Ok(DimensionReviewer {
		id: text(raw, "id", None)?,
		dimension: text(raw, "dimension", None)?,
		is_failed: is_failed(raw)?,
	})
}

/// Reads a reviewer from its entry in `run.json`.
fn reviewer(raw: &Object) -> Result<Reviewer, String> {
	let files = text(raw, "files", None)?;
	if !is_part_file(&files) {
		return Err(format!(
			"field 'files' must be parts/P<n>.txt, not '{files}'"
		));
	}
	let is_failed = is_failed(raw)?;
	let id = text(raw, "id", None)?;
	Ok(Reviewer {
		id,
		files,
		is_failed,
	})
}

/// Reads an exclusion from its entry in `run.json`.
fn exclusion(raw: &Object) -> Result<Exclusion, String> {
	Ok(Exclusion {
		path: text(raw, "path", None)?,
		by: choice(raw, "by", &["person", "agent", "config"], None)?,
		reason: text(raw, "reason", None)?,
	})
}

/// Reads the facts of a run from the text of `run.json`.
///
/// # Errors
/// Which field is wrong, or that it is no JSON object.
pub fn facts(given: &str) -> Result<Facts, String> {
	let raw = &json::object(given)
		.map_err(|flaw| format!("run.json: {}", flaw.words()))?;
	let target = choice(raw, "target", &["change", "path"], Some("change"))?;
	let is_path = target == "path";
	let paths = texts(raw, "paths")?;
	if is_path && paths.is_empty() {
		return Err("field 'paths' must name what was reviewed".into());
	}
	let reviewers: Vec<Reviewer> = objects(raw, "reviewers")?
		.into_iter()
		.map(reviewer)
		.collect::<Result<_, _>>()?;
	if is_path && reviewers.is_empty() {
		return Err("field 'reviewers' must name who reviewed it".into());
	}
	let one_of = |key: &str, allowed: &[&str]| choice(raw, key, allowed, None);
	Ok(Facts {
		run_id: text(raw, "run_id", None)?,
		variant: one_of("variant", &["generic", "wovenspec"])?,
		review: one_of("review", &["goal-checked", "blind"])?,
		mode: one_of("mode", &["base", "deep"])?,
		scope: text(raw, "scope", None)?,
		base_commit: text(raw, "base_commit", None)?,
		reviewer_model: text(raw, "reviewer_model", None)?,
		reviewer_effort: text(raw, "reviewer_effort", Some(""))?,
		profile: text(raw, "profile", Some(""))?,
		asked_as: raw
			.get("asked_as")
			.and_then(Value::as_str)
			.map(str::to_owned),
		is_by_session: raw.get("started_by") == Some(&"session".into()),
		goal_source: one_of("goal_source", &["none", "argument", "tracker"])?,
		goal: text(raw, "goal", Some(""))?,
		state: one_of("state", &["running", "complete", "failed"])?,
		is_path,
		paths,
		excluded: objects(raw, "excluded")?
			.into_iter()
			.map(exclusion)
			.collect::<Result<_, _>>()?,
		reviewers,
		dimension_reviewers: objects(raw, "dimension_reviewers")?
			.into_iter()
			.map(dimension_reviewer)
			.collect::<Result<_, _>>()?,
		marks_verified: raw.get("marks_verified") == Some(&true.into()),
		is_closed: raw.get("closed").is_some_and(Value::is_object),
		worktree: text(raw, "worktree", Some(""))?,
		branch: text(raw, "branch", Some(""))?,
		since: text(raw, "since", Some(""))?,
		since_other: text(raw, "since_other", Some(""))?,
		since_gap: text(raw, "since_gap", Some(""))?,
		look_at: LookAt::read(raw),
		pair: raw
			.get("pair")
			.and_then(Value::as_object)
			.map(Pair::read)
			.transpose()?,
		building: Building::read(raw),
		program: raw
			.get("program")
			.and_then(Value::as_object)
			.map(Program::read)
			.transpose()?,
		left: raw
			.get("left")
			.and_then(Value::as_object)
			.map(Left::read)
			.transpose()?,
		holds: raw
			.get("holds")
			.and_then(Value::as_object)
			// It is only told, and no review is to be lost over it.
			.and_then(|raw| Holds::read(raw).ok()),
		agents: raw
			.get("agents")
			.and_then(Value::as_u64)
			.map_or(1, |count| usize::try_from(count).unwrap_or(1)),
		exact: match raw.get("exact") {
			None => None,
			Some(Value::Object(raw)) => Some(exact(raw)?),
			Some(_) => return Err("field 'exact' must be an object".into()),
		},
	})
}

/// Reads a finding from its fields.
///
/// # Errors
/// Which field is wrong.
pub fn finding(raw: &Object) -> Result<Finding, String> {
	let line = match raw.get("line") {
		None => 0,
		Some(line) => line.as_i64().ok_or("field 'line' must be an integer")?,
	};
	Ok(Finding {
		id: text(raw, "id", None)?,
		severity: choice(raw, "severity", &SEVERITIES, None)?,
		dimension: text(raw, "dimension", None)?,
		file: text(raw, "file", Some(""))?,
		line,
		summary: text(raw, "summary", None)?,
		failure_scenario: text(raw, "failure_scenario", None)?,
		verdict: choice(raw, "verdict", &VERDICTS, None)?,
		status: choice(raw, "status", &STATUSES, Some("open"))?,
		resolution: text(raw, "resolution", Some(""))?,
		evidence: text(raw, "evidence", Some(""))?,
		also_at: texts(raw, "also_at")?,
		own_severity: match raw.get("own_severity") {
			None => String::new(),
			Some(_) => choice(raw, "own_severity", &SEVERITIES, None)?,
		},
		settled_command: text(raw, "settled_command", Some(""))?,
		settled_showed: text(raw, "settled_showed", Some(""))?,
		is_verified: raw.get("verified") == Some(&true.into()),
		is_older: raw.get("older") == Some(&true.into()),
		was: match raw.get("was") {
			None => Vec::new(),
			Some(was) => was
				.as_array()
				.ok_or("field 'was' must be a list")?
				.iter()
				.map(|one| {
					let one = one.as_object();
					finding(one.ok_or("field 'was' must hold findings")?)
				})
				.collect::<Result<_, _>>()?,
		},
	})
}

/// Reads a check from its fields.
///
/// # Errors
/// Which field is wrong.
pub fn check(raw: &Object) -> Result<Check, String> {
	Ok(Check {
		name: text(raw, "name", None)?,
		covered: text(raw, "covered", None)?,
	})
}

/// Reads something that was not checked from its fields.
///
/// # Errors
/// Which field is wrong.
pub fn gap(raw: &Object) -> Result<Gap, String> {
	Ok(Gap {
		what: text(raw, "what", None)?,
		kind: choice(raw, "kind", &GAPS, None)?,
		why: text(raw, "why", None)?,
	})
}

/// Reads a conclusion from its fields.
///
/// # Errors
/// Which field is wrong.
pub fn conclusion(raw: &Object) -> Result<Conclusion, String> {
	Ok(Conclusion {
		reviewer: text(raw, "reviewer", Some(""))?,
		says: choice(raw, "says", &SAYS, None)?,
		after: texts(raw, "after")?,
		why: text(raw, "why", None)?,
	})
}

/// Reads which files a reviewer says it read.
///
/// # Errors
/// Which field is wrong.
pub fn coverage(raw: &Object) -> Result<(String, Vec<String>), String> {
	Ok((text(raw, "reviewer", None)?, texts(raw, "read")?))
}

/// Reads a path that was not reviewed.
fn left_out(raw: &Object) -> Result<LeftOut, String> {
	Ok(LeftOut {
		path: text(raw, "path", None)?,
		reason: text(raw, "reason", None)?,
	})
}

/// Reads each line of a file of lines, `name` being the file's. A last line
/// that is no JSON and has no line end was cut off, and is passed over.
///
/// # Errors
/// Which line is wrong, and how.
pub fn lines<T>(
	given: &str,
	name: &str,
	read: impl Fn(&Object) -> Result<T, String>,
) -> Result<Vec<T>, String> {
	// Only at `\n`: JSON allows other line ends within a text.
	let lines: Vec<&str> = given
		.split('\n')
		.filter(|line| !line.trim().is_empty())
		.collect();
	let mut all = Vec::with_capacity(lines.len());
	for (at, line) in lines.iter().enumerate() {
		let object = match json::object(line) {
			Err(Flaw::NotJson)
				if at + 1 == lines.len() && !given.ends_with('\n') =>
			{
				break;
			}
			Err(flaw) => Err(flaw.words().to_owned()),
			Ok(object) => read(&object),
		};
		all.push(
			object.map_err(|why| format!("{name} line {}: {why}", at + 1))?,
		);
	}
	Ok(all)
}

/// The largest file of a run's that is read. A review's whole report is far
/// smaller.
const MOST: u64 = 64 * 1024 * 1024;

/// Reads a file of a run's. A project may be another person's, and with it
/// what lies where its reviews are: a link could lead anywhere, and to read a
/// pipe would wait for good.
pub(crate) fn bytes(folder: &Path, name: &str) -> Result<Vec<u8>, String> {
	let path = folder.join(name);
	let failed = |error| format!("{name} could not be read: {error}");
	let about = fs::symlink_metadata(&path).map_err(failed)?;
	if !about.is_file() {
		return Err(format!("{name} is not a plain file"));
	}
	if about.len() > MOST {
		return Err(format!("{name} is too large to be a review's"));
	}
	fs::read(path).map_err(failed)
}

/// Reads a file of a run's as text.
pub(crate) fn file(folder: &Path, name: &str) -> Result<String, String> {
	let bytes = bytes(folder, name)?;
	String::from_utf8(bytes).map_err(|_| format!("{name}: not valid UTF-8"))
}

/// Reads a file of lines that an agent may have been cut off writing: what
/// follows the last line end is left out when it ends within a character.
pub(crate) fn written(folder: &Path, name: &str) -> Result<String, String> {
	let bytes = bytes(folder, name)?;
	String::from_utf8(bytes).or_else(|error| {
		let bytes = error.as_bytes();
		let whole = bytes.iter().rposition(|&byte| byte == b'\n');
		let whole = &bytes[..whole.map_or(0, |at| at + 1)];
		String::from_utf8(whole.to_vec())
			.map_err(|_| format!("{name}: not valid UTF-8"))
	})
}

/// The paths in a list of files. A path that holds a line end of any kind is
/// never put in one.
fn paths(given: &str) -> Vec<String> {
	given.lines().map(str::to_owned).collect()
}

/// What each reviewer read of what it was given. A path that is not on its
/// own list counts for nothing.
fn readings(
	facts: &Facts,
	lists: &HashMap<&str, Vec<String>>,
	records: &[(String, Vec<String>)],
) -> Vec<Reading> {
	let read_by = |reviewer: &Reviewer| {
		let claimed: HashSet<&String> = records
			.iter()
			.filter(|(who, _)| *who == reviewer.id && !reviewer.is_failed)
			.flat_map(|(_, read)| read)
			.collect();
		let files = lists[&*reviewer.files].iter().cloned();
		let (read, unread) = files.partition(|path| claimed.contains(path));
		Reading {
			reviewer: reviewer.clone(),
			read,
			unread,
		}
	};
	facts.reviewers.iter().map(read_by).collect()
}

/// Reads what a review of existing code covered.
fn scope(folder: &Path, facts: &Facts) -> Result<Scope, String> {
	let is_there = |name: &str| folder.join(name).is_file();
	let records = if is_there("coverage.jsonl") {
		let given = written(folder, "coverage.jsonl")?;
		lines(&given, "coverage.jsonl", coverage)?
	} else {
		Vec::new()
	};
	let mut lists = HashMap::new();
	for reviewer in &facts.reviewers {
		let name = &*reviewer.files;
		lists.insert(name, paths(&file(folder, name)?));
	}
	let given = file(folder, "left_out.jsonl")?;
	// Runs from before 0.7.1 have no list of what git ignores.
	let ignored = if is_there("git_ignored.jsonl") {
		file(folder, "git_ignored.jsonl")?
	} else {
		String::new()
	};
	Ok(Scope {
		files: paths(&file(folder, "scope.txt")?),
		left_out: lines(&given, "left_out.jsonl", left_out)?,
		git_ignored: lines(&ignored, "git_ignored.jsonl", left_out)?,
		readings: readings(facts, &lists, &records),
	})
}

/// Reads only what a run's reviewers checked.
///
/// # Errors
/// As for [`Run::read`].
pub(crate) fn checks(folder: &Path) -> Result<Vec<Check>, String> {
	lines(&written(folder, "checks.jsonl")?, "checks.jsonl", check)
}

/// Reads a file of lines that runs from before 0.10.0 do not have; `None` for
/// one of those.
fn lines_since<T>(
	folder: &Path,
	name: &str,
	read: impl Fn(&Object) -> Result<T, String>,
) -> Result<Option<Vec<T>>, String> {
	if fs::symlink_metadata(folder.join(name)).is_err() {
		return Ok(None);
	}
	lines(&written(folder, name)?, name, read).map(Some)
}

/// Reads only what a run's reviewers did not check.
///
/// # Errors
/// As for [`Run::read`].
pub(crate) fn gaps(folder: &Path) -> Result<Option<Vec<Gap>>, String> {
	lines_since(folder, "not_checked.jsonl", gap)
}

/// Reads only what became of what a run's reviewers did not check.
///
/// # Errors
/// As for [`Run::read`].
pub(crate) fn followed(folder: &Path) -> Result<Vec<FollowUp>, String> {
	let read = |raw: &Object| {
		Ok(FollowUp {
			gap: text(raw, "gap", None)?,
			resolution: text(raw, "resolution", None)?,
			command: text(raw, "command", Some(""))?,
			showed: text(raw, "showed", Some(""))?,
		})
	};
	let all = lines_since(folder, crate::gaps::FILE, read)?;
	Ok(all.unwrap_or_default())
}

/// Reads only what a run's reviewers concluded.
///
/// # Errors
/// As for [`Run::read`].
pub(crate) fn conclusions(
	folder: &Path,
) -> Result<Option<Vec<Conclusion>>, String> {
	lines_since(folder, "conclusions.jsonl", conclusion)
}

impl Run {
	/// Reads a run from its folder.
	///
	/// # Errors
	/// Which file is not there or is damaged, and where.
	pub fn read(folder: &Path) -> Result<Self, String> {
		let mut facts = pair::facts_of(folder)?;
		if facts.state == "running" {
			// Its reviewer may read the report, and is not to hear of another.
			(facts.pair, facts.asked_as) = (None, None);
			facts.look_at = None;
		}
		Self::with(folder, facts)
	}

	/// Reads a run from its folder but for its facts, which are given.
	///
	/// # Errors
	/// As for [`Run::read`].
	pub(crate) fn with(folder: &Path, facts: Facts) -> Result<Self, String> {
		let given = written(folder, "findings.jsonl")?;
		let findings = lines(&given, "findings.jsonl", finding)?;
		let checks = checks(folder)?;
		let scope = facts.is_path.then(|| scope(folder, &facts)).transpose()?;
		Ok(Self {
			cost: cost::of_run(folder, &facts),
			earlier: second::earlier(folder)?,
			writer: writer::of_run(folder)?,
			other: pair::other(folder, &facts),
			facts,
			findings,
			checks,
			scope,
			gaps: gaps(folder)?,
			followed: followed(folder)?,
			conclusions: conclusions(folder)?,
		})
	}

	/// Reads only a run's facts and findings, which say where it stands.
	///
	/// # Errors
	/// As for [`Run::read`].
	pub fn standing(folder: &Path) -> Result<(Facts, Vec<Finding>), String> {
		let facts = pair::facts_of(folder)?;
		let given = written(folder, "findings.jsonl")?;
		Ok((facts, lines(&given, "findings.jsonl", finding)?))
	}
}
