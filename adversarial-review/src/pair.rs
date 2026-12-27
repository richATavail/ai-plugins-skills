//! Two reviews of one state, done blind to each other, and how what they found
//! compares. Any two of one state can be compared, also where they were not
//! started together.
//!
//! Each is a whole review of its own, and names the other in its `run.json`.
//! While its reviewer is at work a run's folder does not name the other: that
//! stands in a file beside the runs until the end, since whoever reviews reads
//! in their own run's folder.
//!
//! Which of their findings are one defect says whoever read both: two that
//! stand at one place may be two, and one may be found at two places.

use std::{
	collections::HashSet,
	fs::{self, File},
	io::{BufRead, BufReader},
	path::{Path, PathBuf},
};

use serde_json::{Value, json};

use crate::{
	cost::{self, Cost},
	git,
	json::{self, Object},
	look,
	path::{as_stored, real, told},
	place::reviewed,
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
	/// Whether they were not started together, and somebody compared them all
	/// the same.
	pub is_joined: bool,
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
			is_joined: raw.get("joined") == Some(&true.into()),
		})
	}
}

/// The fields of `run.json` that no reviewer is to know of while it is at work:
/// of the other of two, and of the places it is asked about.
const FIELDS: [&str; 3] = ["pair", "asked_as", look::FIELD];

/// The file beside the runs that has those while a reviewer is at work.
fn aside(run: &Path) -> PathBuf {
	let id = run.file_name().unwrap_or_default().to_string_lossy();
	run.with_file_name(format!("aside-{id}.json"))
}

/// What that file has; `None` where there is none that can be read.
pub(crate) fn read_aside(run: &Path) -> Option<Object> {
	let path = aside(run);
	// One that is a link could lead anywhere.
	let is_file = fs::symlink_metadata(&path).is_ok_and(|it| it.is_file());
	json::object(&fs::read_to_string(path).ok().filter(|_| is_file)?).ok()
}

/// Writes that file.
pub(crate) fn write_aside(run: &Path, kept: &Object) -> Result<(), String> {
	runs::replace(&aside(run), &json::line(kept))
}

/// Takes what is kept beside a run into the fields of its `run.json`, where
/// those have nothing of it themselves.
pub(crate) fn take_in(run: &Path, meta: &mut Object) {
	let Some(kept) = read_aside(run) else { return };
	for key in FIELDS {
		if let Some(value) = kept.get(key)
			&& !meta.contains_key(key)
		{
			meta.insert(key.into(), value.clone());
		}
	}
}

/// Takes the file beside a run away, once `run.json` has what it holds or the
/// run is gone.
pub(crate) fn clear_aside(run: &Path) {
	let _ = fs::remove_file(aside(run));
}

/// The facts of a run with what is kept beside it while it is at work.
///
/// # Errors
/// As for [`run::facts`].
pub(crate) fn facts_of(run: &Path) -> Result<Facts, String> {
	let text = run::file(run, "run.json")?;
	// An older program ends a run without a look at it.
	if !aside(run).exists() {
		return run::facts(&text);
	}
	let mut meta = json::object(&text)
		.map_err(|flaw| format!("run.json: {}", flaw.words()))?;
	take_in(run, &mut meta);
	run::facts(&json::line(&meta))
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
	/// What each was to be held to, where that is not the same; an empty one is
	/// of a blind review.
	pub goals: Option<[String; 2]>,
	/// Whether each came across the other.
	seen: [Option<bool>; 2],
	/// Whether they were not started together.
	is_joined: bool,
}

/// What a review was asked, in words.
#[must_use]
pub fn asked(goal: &str) -> String {
	if goal.trim().is_empty() {
		"was asked nothing in particular".into()
	} else {
		format!("was asked: {goal}")
	}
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
			goals: (facts.goal != other_facts.goal)
				.then(|| [facts.goal.clone(), other_facts.goal.clone()]),
			is_joined: pair.is_joined,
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
		if self.is_joined {
			return "They were not started together, so nobody looked whether \
			        one saw the other."
				.into();
		}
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
		"older": one.is_older,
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

/// Changes what a run keeps of its pair, wherever that is by now.
fn change(run: &Path, with: impl Fn(&mut Object)) -> Result<(), String> {
	let _held = runs::hold(run)?;
	let mut meta = runs::meta(run)?;
	if let Some(Value::Object(pair)) = meta.get_mut("pair") {
		with(pair);
		return runs::store_meta(run, &meta);
	}
	let mut kept = read_aside(run).unwrap_or_default();
	if let Some(Value::Object(pair)) = kept.get_mut("pair") {
		with(pair);
		write_aside(run, &kept)?;
	}
	Ok(())
}

/// The name of a run.
fn name(run: &Path) -> String {
	let name = run.file_name().unwrap_or_default();
	name.to_string_lossy().into_owned()
}

/// Has two runs that begin name each other, where neither reviewer reads.
/// `asked_as` is what the second keeps of the first one's profile.
///
/// # Errors
/// That it could not be written.
pub(crate) fn join(
	one: &Path,
	other: &Path,
	asked_as: Option<Value>,
) -> Result<(), String> {
	for (run, other, asked_as) in [(one, other, None), (other, one, asked_as)] {
		let mut kept = read_aside(run).unwrap_or_default();
		kept.insert("pair".into(), json!({"run": name(other)}));
		kept.extend(asked_as.map(|asked_as| ("asked_as".into(), asked_as)));
		write_aside(run, &kept)?;
	}
	Ok(())
}

/// The folder of a run beside another, by its ID; `None` for what is no ID,
/// which could lead elsewhere.
fn beside(run: &Path, id: &str) -> Option<PathBuf> {
	let is_plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
	(!id.is_empty() && id.chars().all(is_plain)).then(|| run.with_file_name(id))
}

/// Whether the partner that a run names is of no use: it is gone, or failed
/// and nobody ever compared the two, or it has another by now. One that cannot
/// be read may be mended.
fn is_void(run: &Path, pair: &Object) -> bool {
	let other = pair.get("run").and_then(Value::as_str);
	let Some(other) = other.and_then(|other| beside(run, other)) else {
		return true;
	};
	let is_new = !pair.contains_key("same");
	if !other.join("run.json").exists() {
		return is_new;
	}
	facts_of(&other).is_ok_and(|facts| {
		let its = facts.pair.map(|pair| pair.other);
		(is_new && facts.state == "failed")
			|| its.is_some_and(|its| its != name(run))
	})
}

/// The runs whose findings a reviewer was given to check off, also by way of
/// others.
fn given_to(run: &Path, facts: &Facts) -> HashSet<String> {
	let mut all = HashSet::new();
	let mut open = vec![facts.since.clone(), facts.since_other.clone()];
	while let Some(id) = open.pop() {
		let Some(folder) = beside(run, &id) else {
			continue;
		};
		if all.insert(id)
			&& let Ok(facts) = facts_of(&folder)
		{
			open.extend([facts.since, facts.since_other]);
		}
	}
	all
}

/// Keeps which findings of two runs are one defect, in both, and has them be
/// partners where they are not. Both are held meanwhile, so that no other can
/// take either.
///
/// # Errors
/// That one has another partner, or that it could not be written. Then neither
/// is changed.
fn keep(
	run: &Path,
	other: &Path,
	same: &[(String, String)],
) -> Result<(), String> {
	// Always in one order, so that no two wait for each other. All others hold
	// one run at a time.
	let (first, last) = if run < other {
		(run, other)
	} else {
		(other, run)
	};
	let _held = (runs::hold(first)?, runs::hold(last)?);
	let mut both = Vec::new();
	for (of, partner) in [(run, other), (other, run)] {
		let mut meta = runs::meta(of)?;
		let before = meta.clone();
		take_in(of, &mut meta);
		if let Some(Value::Object(pair)) = meta.get("pair") {
			let its = pair.get("run").and_then(Value::as_str);
			if its != Some(&*name(partner)) {
				if !is_void(of, pair) {
					return Err(format!(
						"{} has {} as its partner already, and keeps that: \
						 leave out same, and tell the person what you found",
						name(of),
						its.unwrap_or_default()
					));
				}
				meta.shift_remove("pair");
			}
		}
		both.push((of, partner, before, meta));
	}
	// Where one names the other they were partners before, and of its kind.
	let known = both.iter().find_map(|(.., meta)| meta.get("pair"));
	let is_joined = known.is_none_or(|pair| pair["joined"] == true);
	for (at, (_, partner, _, meta)) in both.iter_mut().enumerate() {
		let mut pair = match meta.shift_remove("pair") {
			Some(Value::Object(pair)) => pair,
			_ => Object::new(),
		};
		pair.insert("run".into(), name(partner).into());
		if is_joined {
			pair.insert("joined".into(), true.into());
		}
		let turned = |(this, that): &(String, String)| {
			if at == 0 {
				json!([this, that])
			} else {
				json!([that, this])
			}
		};
		pair.insert("same".into(), same.iter().map(turned).collect());
		meta.insert("pair".into(), pair.into());
	}
	let (of, _, before, meta) = &both[0];
	runs::store_meta(of, meta)?;
	if let Err(why) = runs::store_meta(both[1].0, &both[1].3) {
		let _ = runs::store_meta(of, before);
		return Err(why);
	}
	clear_aside(run);
	clear_aside(other);
	Ok(())
}

/// Why two reviews are not of one state; `None` where they are.
fn apart(run: &Path, one: &Facts, other: &Facts) -> Option<String> {
	let (Some(this), Some(that)) = (&one.exact, &other.exact) else {
		let live = if one.exact.is_none() { one } else { other };
		return Some(format!(
			"the review {} was not of an exact state, so nothing says what it \
			 saw",
			live.run_id
		));
	};
	for (late, early) in [(one, other), (other, one)] {
		if given_to(run, late).contains(&early.run_id) {
			return Some(format!(
				"the reviewer of {} was given what {} found, to check it off, \
				 so the two are not blind to each other",
				late.run_id, early.run_id
			));
		}
	}
	let id = &other.run_id;
	if this.tree != that.tree {
		return Some(format!("the review {id} is of another state"));
	}
	let root = reviewed(run, one).root;
	let tree = |base: &str| {
		let name = format!("{base}^{{tree}}");
		let ran = git::run(&root, &["rev-parse", "--verify", "-q", &name]);
		let ran = ran.ok().filter(|ran| ran.status.success())?;
		Some(String::from_utf8_lossy(&ran.stdout).trim().to_owned())
	};
	if this.base != that.base {
		let (base, other) = (tree(&this.base), tree(&that.base));
		if base.is_none() || base != other {
			return Some(format!(
				"the review {id} was compared with another state: {} there, \
				 and {} here",
				that.base, this.base
			));
		}
	}
	(this.paths != that.paths).then(|| {
		format!(
			"the review {id} was of other paths: {} there, and {} here",
			that.paths.join(" "),
			this.paths.join(" ")
		)
	})
}

/// Compares a run with the other of its pair, or with one that is named, which
/// has to be of the same state. `same` has the findings that are
/// one defect, which is kept; without it nothing is changed.
///
/// # Errors
/// Why there is nothing to compare, or what is wrong with `same`.
pub(crate) fn compare(
	run: &Path,
	with: Option<&Path>,
	same: Option<&[Vec<String>]>,
) -> Result<Value, String> {
	// However they were spelled.
	let run = &as_stored(&real(run));
	let with = with.map(|with| as_stored(&real(with)));
	let with = with.as_deref();
	let (mut facts, findings) = Run::standing(run)?;
	let own = facts.pair.as_ref().map(|pair| folder_of(run, pair));
	// The one it has may be named as well.
	let with = with.filter(|with| own.as_deref() != Some(*with));
	let Some(folder) = with.map(Path::to_owned).or(own) else {
		return Err(
			"this review is not one of two: a start with second makes \
		            those. To compare it with another review of the same \
		            state, name that in with"
				.into(),
		);
	};
	// A disk may take several names for one, and what is held twice hangs.
	let folder = as_stored(&real(&folder));
	if folder == *run {
		return Err("a review is not compared with itself".into());
	}
	if !folder.join("run.json").is_file() {
		return Err(format!(
			"the other review, {}, is not there any more",
			name(&folder)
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
	if with.is_some() {
		if let Some(why) = apart(run, &facts, &other_facts) {
			return Err(why);
		}
		if same.is_some() && folder.parent() != run.parent() {
			return Err(
				"the two are kept in different folders, so neither can \
			            name the other: leave out same, and tell the person \
			            what you found"
					.into(),
			);
		}
		for (facts, other) in [(&mut facts, &folder), (&mut other_facts, run)] {
			facts.pair = Some(Pair {
				other: name(other),
				same: None,
				seen: None,
				is_joined: true,
			});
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
		keep(run, &folder, &pairs)?;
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
	let goal = |at: usize| compared.goals.as_ref().map(|goals| &goals[at]);
	let mut told_of = json!({
		"words": compared.words(),
		"is_compared": compared.is_compared,
		"seen": compared.seen(),
		"this": {
			"run": told(run), "with": compared.with[0],
			"cost": cost(run, &facts), "goal": goal(0),
		},
		"other": {
			"run": told(&folder), "with": compared.with[1],
			"cost": cost(&folder, &other_facts), "goal": goal(1),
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
	clear_aside(run);
}
