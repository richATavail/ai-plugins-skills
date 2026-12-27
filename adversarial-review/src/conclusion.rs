//! What reviewers say of the whole: whether what they reviewed can go in.
//!
//! Each speaks for what it had to review, and its last word counts. For the
//! run the strictest of them does. It is said of the code as it was reviewed
//! and never changes afterwards; what changes is where each finding it names
//! stands. The plugin's pane has the same rule in `hooks/summary.ts`.

use serde_json::{Value, json};

use crate::{
	gaps,
	report::order,
	run::{Conclusion, Facts, Finding, FollowUp, Gap, SEVERITIES},
};

/// What the reviewers of a run say of it together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
	/// One of [`SAYS`](crate::run::SAYS); `None` where a reviewer is missing,
	/// since what nobody judged is not ready.
	pub says: Option<String>,
	/// For `ready_after`, the ID of each finding that is to be dealt with, and
	/// where it stands now: one of [`STATUSES`](crate::run::STATUSES), or
	/// `missing` where it is not in the run any more.
	pub after: Vec<(String, String)>,
	/// The reviewers that gave no conclusion or did not finish; an empty name
	/// is that of an only one.
	pub missing: Vec<String>,
	/// Those of the missing that did not finish.
	pub failed: Vec<String>,
	/// The last word of each reviewer, in the order they are named.
	pub given: Vec<Conclusion>,
}

impl Outcome {
	/// Puts together what the reviewers of a run said; `None` for a run from
	/// before they were asked or named, and for one that is not complete. What they
	/// said is in the order they said it.
	#[must_use]
	pub fn of(
		facts: &Facts,
		findings: &[Finding],
		said: Option<&[Conclusion]>,
	) -> Option<Self> {
		let said = said.filter(|_| facts.state == "complete")?;
		let speakers = facts.speakers();
		if speakers.is_empty() {
			return None;
		}
		let (mut given, mut missing) = (Vec::new(), Vec::new());
		let mut failed = Vec::new();
		for (id, is_failed) in speakers {
			let last = said.iter().rev().find(|one| one.reviewer == id);
			if is_failed {
				failed.push(id.to_owned());
			}
			match last {
				Some(last) if !is_failed => given.push(last.clone()),
				_ => missing.push(id.to_owned()),
			}
		}
		let has = |says: &str| given.iter().any(|one| one.says == says);
		// One that turns out to be older stays, until whoever named it
		// concludes again.
		let named: Vec<&String> =
			given.iter().flat_map(|one| &one.after).collect();
		// One that was found late, or by somebody else.
		let is_unnamed_high = |one: &Finding| {
			one.severity == SEVERITIES[0]
				&& one.status != "invalid"
				&& !one.is_older
		};
		let mut after: Vec<(String, String)> = findings
			.iter()
			.filter(|one| named.contains(&&one.id) || is_unnamed_high(one))
			.map(|one| (one.id.clone(), one.status.clone()))
			.collect();
		for id in named {
			// Somebody took its line away. To pass over it would say ready.
			if !after.iter().any(|(known, _)| known == id) {
				after.push((id.clone(), "missing".to_owned()));
			}
		}
		after.sort_by(|a, b| order(&a.0).cmp(&order(&b.0)));
		let says = if !missing.is_empty() {
			None
		} else if has("not_yet") {
			Some("not_yet")
		} else if after.is_empty() {
			Some("ready")
		} else {
			Some("ready_after")
		};
		if says != Some("ready_after") {
			after.clear();
		}
		Some(Self {
			says: says.map(str::to_owned),
			after,
			missing,
			failed,
			given,
		})
	}

	/// It in a few words, such as `ready after F1 (fixed), F3 (open)`.
	#[must_use]
	pub fn words(&self) -> String {
		match self.says.as_deref() {
			Some("ready_after") => {
				let after = self.after.iter();
				let after: Vec<String> = after
					.map(|(id, status)| format!("{id} ({status})"))
					.collect();
				format!("ready after {}", after.join(", "))
			}
			Some(says) => plainly(says).to_owned(),
			None if self.missing.iter().all(String::is_empty) => {
				"no conclusion: the reviewer gave none".to_owned()
			}
			None => {
				let missing = self.missing.iter().map(|id| {
					let is_failed = self.failed.contains(id);
					let why = if is_failed {
						"did not finish"
					} else {
						"gave none"
					};
					format!("{id} {why}")
				});
				let missing: Vec<String> = missing.collect();
				format!("no conclusion for the whole: {}", missing.join(", "))
			}
		}
	}

	/// The same as a line of its own begins.
	#[must_use]
	pub fn title(&self) -> String {
		let words = self.words();
		let mut rest = words.chars();
		let first = rest.next().map(|c| c.to_ascii_uppercase());
		first.into_iter().chain(rest).collect()
	}

	/// It as an agent is told.
	#[must_use]
	pub fn told(&self) -> Value {
		let after: Value = self
			.after
			.iter()
			.map(|(id, status)| json!({"id": id, "status": status}))
			.collect();
		let given: Value = self
			.given
			.iter()
			.map(|one| {
				json!({
					"reviewer": one.reviewer, "says": one.says,
					"after": one.after, "why": one.why,
				})
			})
			.collect();
		json!({
			"says": self.says,
			"words": self.words(),
			"after": after,
			"missing": self.missing,
			"given": given,
		})
	}
}

/// Something that nobody checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unchecked {
	/// The gap's ID; empty for a dimension whose reviewer did not finish.
	pub id: String,
	/// What was not checked.
	pub what: String,
	/// Why, in words.
	pub why: String,
	/// What became of it; `None` where nobody followed it up.
	pub followed: Option<FollowUp>,
}

/// What nobody checked, each with why: the dimensions whose reviewer did not
/// finish, and what the others say of themselves.
#[must_use]
pub fn unchecked(
	facts: &Facts,
	given: &[Gap],
	followed: &[FollowUp],
) -> Vec<Unchecked> {
	let reviewers = facts.dimension_reviewers.iter();
	let failed = reviewers.filter(|one| one.is_failed).map(|one| {
		let why = format!("its reviewer ({}) did not finish", one.id);
		Unchecked {
			id: String::new(),
			what: one.dimension.clone(),
			why,
			followed: None,
		}
	});
	let given = given.iter().enumerate().map(|(at, one)| {
		let kind = match &*one.kind {
			"left_out" => "left out",
			"could_not_run" => "could not be run",
			"taken_on_trust" => "taken on trust",
			other => other,
		};
		let id = gaps::id_at(at);
		Unchecked {
			what: one.what.clone(),
			why: format!("{kind}: {}", one.why),
			followed: gaps::of(followed, &id).cloned(),
			id,
		}
	});
	failed.chain(given).collect()
}

/// What one reviewer said, in words.
#[must_use]
pub fn said(one: &Conclusion) -> String {
	let says = plainly(&one.says);
	if one.after.is_empty() {
		return says.to_owned();
	}
	format!("{says} {}", one.after.join(", "))
}

/// A word of [`SAYS`](crate::run::SAYS) as people write it.
fn plainly(says: &str) -> &str {
	match says {
		"ready_after" => "ready after",
		"not_yet" => "not yet",
		other => other,
	}
}
