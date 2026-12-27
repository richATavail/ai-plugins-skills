//! Places that whoever starts a review asks about.
//!
//! In a brief they would steer the reviewer, so each gets them only with the
//! answer to its first conclusion, and may then conclude again. Until the
//! review is over nothing of them is in the run's folder, where reviewers read;
//! they are kept in the file beside the runs that [`pair`](mod@crate::pair) has.

use std::path::Path;

use serde_json::{Value, json};

use crate::{
	conclusion::said,
	json::Object,
	pair,
	run::{self, Conclusion, Facts, Run},
};

/// The field of `run.json`, and of that file.
pub(crate) const FIELD: &str = "look_at";

/// How many places there may be. More would be a second brief.
const MOST: usize = 10;

/// What a run keeps of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LookAt {
	/// The places and questions, as they were given.
	pub places: Vec<String>,
	/// The reviewers that were asked, each with how many conclusions it had
	/// given by then.
	pub asked: Vec<(String, usize)>,
	/// The findings that a reviewer recorded or corrected after it was asked,
	/// by ID.
	pub found: Vec<String>,
}

/// Refuses places that say nothing, and too many.
///
/// # Errors
/// What is wrong with them.
pub(crate) fn check(places: &[String]) -> Result<(), String> {
	if places.iter().any(|one| one.trim().is_empty()) {
		return Err("a place in look_at is empty".into());
	}
	if places.len() > MOST {
		return Err(format!(
			"look_at has {} places, and may have {MOST}: name those that \
			 matter most",
			places.len()
		));
	}
	Ok(())
}

/// Texts of a list; what is none is passed over.
fn texts(raw: &Object, key: &str) -> Vec<String> {
	let all = raw.get(key).and_then(Value::as_array);
	let all = all.into_iter().flatten().filter_map(Value::as_str);
	all.map(str::to_owned).collect()
}

impl LookAt {
	/// Reads it from what is kept; `None` where there is nothing.
	pub(crate) fn read(raw: &Object) -> Option<Self> {
		let raw = raw.get(FIELD)?.as_object()?;
		let asked = raw.get("asked").and_then(Value::as_array);
		let asked = asked.into_iter().flatten().filter_map(|one| {
			let after = one.get("after")?.as_u64()?;
			let reviewer = one.get("reviewer")?.as_str()?;
			Some((reviewer.to_owned(), usize::try_from(after).ok()?))
		});
		Some(Self {
			places: texts(raw, "places"),
			asked: asked.collect(),
			found: texts(raw, "found"),
		})
	}

	/// It as it is kept.
	fn kept(&self) -> Value {
		let asked: Value = self
			.asked
			.iter()
			.map(|(id, after)| json!({"reviewer": id, "after": after}))
			.collect();
		json!({"places": self.places, "asked": asked, "found": self.found})
	}

	/// What each reviewer concluded before it was asked and after; `None` for
	/// one that gave no conclusion then.
	#[must_use]
	pub fn outcomes<'a>(
		&self,
		facts: &'a Facts,
		given: &[Conclusion],
	) -> Vec<(&'a str, Option<String>, Option<String>)> {
		let outcome = |(id, _): (&'a str, bool)| {
			let own: Vec<_> =
				given.iter().filter(|one| one.reviewer == id).collect();
			let after = self.asked.iter().find(|(asked, _)| asked == id);
			let Some(after) = after.map(|(_, after)| *after) else {
				return (id, None, None);
			};
			let before = after.checked_sub(1).and_then(|at| own.get(at));
			let last = own.last().filter(|_| own.len() > after);
			(id, before.map(|one| said(one)), last.map(|one| said(one)))
		};
		facts.speakers().into_iter().map(outcome).collect()
	}

	/// It as an agent is told once the review is over.
	#[must_use]
	pub fn told(&self, facts: &Facts, given: &[Conclusion]) -> Value {
		let reviewers: Value = self
			.outcomes(facts, given)
			.into_iter()
			.map(|(id, before, after)| {
				json!({"reviewer": id, "before": before, "after": after})
			})
			.collect();
		json!({
			"places": self.places, "reviewers": reviewers, "found": self.found,
		})
	}
}

/// What a run that is complete tells of the places; `None` without any.
#[must_use]
pub fn told_of(run: &Run) -> Option<Value> {
	let look = run.facts.look_at.as_ref()?;
	let given = run.conclusions.as_deref().unwrap_or_default();
	Some(look.told(&run.facts, given))
}

/// Keeps the places for a run that begins.
///
/// # Errors
/// That they could not be written.
pub(crate) fn keep(run: &Path, places: &[String]) -> Result<(), String> {
	let look = LookAt {
		places: places.to_vec(),
		..LookAt::default()
	};
	store(run, &look)
}

/// Writes it beside the run.
fn store(run: &Path, look: &LookAt) -> Result<(), String> {
	let mut kept = pair::read_aside(run).unwrap_or_default();
	kept.insert(FIELD.into(), look.kept());
	pair::write_aside(run, &kept)
}

/// What a reviewer that just concluded is asked; `None` where there is nothing
/// to ask, and where it was asked before. The run is held.
pub(crate) fn ask(run: &Path, reviewer: &str) -> Option<String> {
	let mut look = LookAt::read(&pair::read_aside(run)?)?;
	if look.places.is_empty()
		|| look.asked.iter().any(|(asked, _)| asked == reviewer)
	{
		return None;
	}
	let given = run::conclusions(run).ok().flatten().unwrap_or_default();
	let own = given.iter().filter(|one| one.reviewer == reviewer).count();
	look.asked.push((reviewer.to_owned(), own.max(1)));
	// If that cannot be kept it would be told that nobody was asked, so then
	// nobody is.
	store(run, &look).ok()?;
	let place = |one: &String| {
		let one: Vec<&str> = one.split_whitespace().collect();
		format!("- {}\n", one.join(" "))
	};
	let places: String = look.places.iter().map(place).collect();
	Some(format!(
		"Now that you have concluded by yourself: whoever started this review \
		 asks about these places.\n\n{places}\nThat is no hint that something \
		 is wrong there, nor that all else is right. Look at each, record what \
		 you find and check as before, and then conclude again. Your last \
		 conclusion counts, and may be the same as the first."
	))
}

/// Notes a new or corrected finding of a reviewer that was asked already. The run is held.
pub(crate) fn found(run: &Path, facts: &Facts, id: &str) -> Result<(), String> {
	let kept = pair::read_aside(run);
	let Some(mut look) = kept.and_then(|kept| LookAt::read(&kept)) else {
		return Ok(());
	};
	if look.asked.iter().any(|(who, _)| facts.is_by(id, who))
		&& !look.found.iter().any(|known| known == id)
	{
		look.found.push(id.to_owned());
		store(run, &look)?;
	}
	Ok(())
}
