//! What became of what nobody checked: each gap is known by its place among
//! those of its run, `N1` and so on, since lines are only ever added there.

use std::path::Path;

use serde_json::{Value, json};

use crate::{
	json::{self, Object},
	note::append,
	run::{self, FollowUp, Gap},
	runs,
};

/// The file with what somebody did about gaps.
pub(crate) const FILE: &str = "followed_up.jsonl";

/// The ID of the gap at a place, from 0.
#[must_use]
pub fn id_at(at: usize) -> String {
	format!("N{}", at + 1)
}

/// What became of a gap: the last word on it.
#[must_use]
pub fn of<'a>(followed: &'a [FollowUp], id: &str) -> Option<&'a FollowUp> {
	followed.iter().rev().find(|one| one.gap == id)
}

/// The gaps as an agent is told, with what became of each.
#[must_use]
pub fn told(gaps: &[Gap], followed: &[FollowUp]) -> Value {
	let one = |(at, gap): (usize, &Gap)| {
		let id = id_at(at);
		let mut told_of = json!({
			"id": id, "what": gap.what, "kind": gap.kind, "why": gap.why,
		});
		if let Some(one) = of(followed, &id) {
			told_of["resolution"] = one.resolution.clone().into();
			if !one.command.is_empty() {
				told_of["command"] = one.command.clone().into();
				told_of["showed"] = one.showed.clone().into();
			}
		}
		told_of
	};
	gaps.iter().enumerate().map(one).collect()
}

/// Those that nobody followed up; `None` where there is none.
///
/// # Errors
/// That they cannot be read.
pub fn left(run: &Path) -> Result<Option<Value>, String> {
	let gaps = run::gaps(run)?.unwrap_or_default();
	let followed = run::followed(run)?;
	let left: Vec<Value> = gaps
		.iter()
		.enumerate()
		.map(|(at, gap)| (id_at(at), gap))
		.filter(|(id, _)| of(&followed, id).is_none())
		.map(|(id, gap)| json!({"id": id, "what": gap.what}))
		.collect();
	Ok((!left.is_empty()).then(|| left.into()))
}

/// Records what became of gaps, all of them or none.
///
/// # Errors
/// Why nothing was recorded.
pub fn follow_up(
	run: &Path,
	ids: &[String],
	resolution: Option<&str>,
	proof: Option<(&str, &str)>,
) -> Result<(), String> {
	if ids.is_empty() {
		return Err("gaps names nothing".into());
	}
	let resolution = resolution.unwrap_or_default();
	if resolution.trim().is_empty() {
		return Err("a gap needs a resolution: what was done about it, or \
		            where it went"
			.into());
	}
	runs::check_proof(proof)?;
	let _held = runs::hold(run)?;
	if runs::is_closed(run)? {
		return Err("the run is closed; reopen it to change what became of \
		            a gap"
			.into());
	}
	let gaps = run::gaps(run)?.unwrap_or_default();
	let known: Vec<String> = (0..gaps.len()).map(id_at).collect();
	if let Some(strange) = ids.iter().find(|id| !known.contains(id)) {
		return Err(if known.is_empty() {
			format!("there is no gap '{strange}': none is recorded")
		} else {
			format!(
				"there is no gap '{strange}'; there are {}",
				known.join(", ")
			)
		});
	}
	let (command, showed) = proof.unwrap_or_default();
	let line = |id: &String| {
		let mut line = Object::new();
		for (key, value) in [
			("gap", &**id),
			("resolution", resolution),
			("command", command),
			("showed", showed),
		] {
			if !value.is_empty() {
				line.insert(key.into(), value.into());
			}
		}
		json::line(&line)
	};
	let lines: String = ids.iter().map(line).collect();
	append(run, FILE, &lines)?;
	runs::render(run).map(drop)
}
