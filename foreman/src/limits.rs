//! How much of the limits of the person's subscription is used.
//!
//! Claude Code tells each session what the last answer it got said of them.
//! They are the account's, and not a session's or a project's, so what is known
//! lies in one file beside the record.

use std::{collections::BTreeMap, fs, path::Path};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::{
	text::{Moment, line},
	trouble::{Result, refused},
};

/// The file, in the person's folder.
const FILE: &str = ".claude/foreman/limits.json";

/// By how much the time of a reset may be told differently for one window, in
/// milliseconds.
const SAME_MS: i64 = 5 * 60 * 1000;

/// One limit: how much may be used until it starts anew.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all(deserialize = "camelCase"))]
pub struct Limit {
	/// Which: `five_hour`, `seven_day`, or another that Claude Code names.
	pub kind: String,
	/// How much of it is used, in percent; over 100 where it is exceeded.
	#[serde(alias = "percent_used")]
	pub percent_used: f64,
	/// When it starts anew, as ISO 8601.
	#[serde(default, alias = "resets_at")]
	pub resets_at: Option<String>,
	/// When Claude last answered with this, in milliseconds since 1970, as far
	/// as that is known.
	#[serde(default, alias = "heard_at")]
	pub heard_at: Option<i64>,
}

impl Limit {
	/// Whether it is what a company's gateway lets a person spend, and no part
	/// of a subscription.
	#[must_use]
	pub fn is_spending(&self) -> bool {
		self.kind == "spend_limit"
	}

	/// When it starts anew.
	pub(crate) fn resets(&self) -> Option<Moment> {
		let at: Timestamp = self.resets_at.as_ref()?.parse().ok()?;
		Some(Moment(at.as_millisecond()))
	}

	/// The part used, in whole percent.
	#[must_use]
	pub fn percent(&self) -> u64 {
		// It is between 0 and a few hundred.
		format!("{:.0}", self.percent_used.max(0.0))
			.parse()
			.unwrap_or(0)
	}

	/// How much of its time is over, in percent; `None` where it is not known
	/// how long it runs.
	#[must_use]
	pub fn time_gone(&self, now: Moment) -> Option<u64> {
		let hours: u64 = match &*self.kind {
			"five_hour" => 5,
			kind if kind.starts_with("seven_day") => 7 * 24,
			_ => return None,
		};
		let left = self.resets()?.seconds_since(now);
		let all = hours * 3600;
		Some(all.saturating_sub(left) * 100 / all)
	}

	/// It in words: `5 h 62%, starts anew 18:40`.
	#[must_use]
	pub fn words(&self, now: Moment) -> String {
		let name = match &*self.kind {
			"five_hour" => "5 h".to_owned(),
			"seven_day" => "week".to_owned(),
			other => line(&other.replace('_', " ")),
		};
		let resets = self.resets().map_or_else(String::new, |at| {
			let today = at.day() == now.day();
			let at = if today { at.label(now) } else { at.full() };
			format!(", starts anew {at}")
		});
		format!("{name} {}%{resets}", self.percent())
	}
}

/// For how long a limit runs, in words, by which a session names it too.
#[must_use]
pub fn span(kind: &str) -> String {
	match kind {
		"five_hour" => "5 hours".into(),
		"seven_day" => "the week".into(),
		other => line(&other.replace('_', " ")),
	}
}

/// The limit that a session means, of those that are known and say when they
/// start anew.
///
/// # Errors
/// That there is none, and which there are.
pub fn meant(known: &[Limit], word: &str) -> Result<(String, Moment)> {
	let plain = |it: &str| it.trim().trim_start_matches("the ").to_lowercase();
	let word = plain(word);
	let mut names = Vec::new();
	for limit in known {
		let Some(at) = limit.resets() else { continue };
		let name = plain(&span(&limit.kind));
		if word == name || word == limit.kind {
			return Ok((limit.kind.clone(), at));
		}
		names.push(name);
	}
	refused(if names.is_empty() {
		"foreman does not know yet when a limit starts anew: give the time, as \
		 when {at: \"2026-12-31T13:00\"}"
			.to_owned()
	} else {
		format!("reset is one of these now: {}", names.join(", "))
	})
}

/// From how much of a limit on, in percent, it may be the one that cut a
/// session off, where none is said to be used up.
const NEARLY: f64 = 80.0;

/// The limit that has cut a session off, with when it starts anew: of those
/// that are used up the last to do so, for all of them hold it up. The last
/// answer may have come just before; then the fullest are taken, and of these
/// the first, since a try too early is only one more that is cut off. `None`
/// where nothing is near its end: then it was something that passes.
#[must_use]
pub fn that_cut(known: &[Limit]) -> Option<(String, Moment)> {
	let from = |least: f64| {
		known
			.iter()
			.filter(move |it| it.percent_used >= least)
			.filter_map(|it| Some((it.kind.clone(), it.resets()?)))
	};
	from(100.0)
		.max_by_key(|(_, at)| *at)
		.or_else(|| from(NEARLY).min_by_key(|(_, at)| *at))
}

/// Whether one of these is used up still, so that whoever is told something
/// now is only cut off again.
#[must_use]
pub fn is_any_full(known: &[Limit]) -> bool {
	known
		.iter()
		.any(|it| it.percent_used >= 100.0 && it.resets().is_some())
}

/// What the file holds.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Kept {
	/// The limits as last known.
	limits: Vec<Limit>,
	/// Which of them each session was told are nearly used up, and until when
	/// that holds, by session and kind.
	#[serde(default)]
	told: BTreeMap<String, BTreeMap<String, i64>>,
}

impl Kept {
	/// Reads it; nothing where there is none, or it cannot be read.
	fn read(home: &Path) -> Self {
		fs::read_to_string(home.join(FILE))
			.ok()
			.and_then(|text| serde_json::from_str(&text).ok())
			.unwrap_or_default()
	}

	/// Writes it. It is no loss where that fails: the next session tells it
	/// again.
	fn write(&self, home: &Path) {
		let path = home.join(FILE);
		let passing = path.with_extension(format!("{}", std::process::id()));
		let text = serde_json::to_string(self).unwrap_or_default();
		if fs::write(&passing, text).is_err()
			|| fs::rename(&passing, &path).is_err()
		{
			let _ = fs::remove_file(&passing);
		}
	}

	/// The limits that still run.
	fn running(&self, now: Moment) -> Vec<Limit> {
		let runs = |it: &&Limit| it.resets().is_none_or(|at| at > now);
		let mut limits: Vec<Limit> =
			self.limits.iter().filter(runs).cloned().collect();
		limits.sort_by_key(|it| it.resets().map_or(i64::MAX, |at| at.0));
		limits
	}
}

/// Since when these may be out of date, in words: when the one was last heard
/// that was not heard of for longest. Without it the time of a reset was taken
/// for that of the reading.
#[must_use]
pub fn heard(limits: &[Limit], now: Moment) -> Option<String> {
	let at = limits.iter().map(|it| it.heard_at).min()??;
	Some(format!("as of {}", Moment(at).label(now)))
}

/// The newer of two readings of one limit, heard `now` where it is new, or where
/// `is_fresh` says that Claude answered just before. A session that has been still for
/// long tells an old one, so the time does not say it: of one window more is
/// used later, and a later window counts for more than an earlier.
fn newer(old: &Limit, new: &Limit, is_fresh: bool, now: Moment) -> Limit {
	let is_new = match (old.resets(), new.resets()) {
		(Some(old_at), Some(new_at)) => {
			let later = new_at.0 - old_at.0;
			later > SAME_MS
				|| (later >= -SAME_MS && new.percent_used > old.percent_used)
		}
		(Some(_), None) => false,
		(None, Some(_)) => true,
		(None, None) => new.percent() != old.percent(),
	};
	let is_same = new.percent() == old.percent()
		&& match (old.resets(), new.resets()) {
			(Some(old_at), Some(new_at)) => {
				old_at.0.abs_diff(new_at.0) <= SAME_MS.unsigned_abs()
			}
			(None, None) => true,
			_ => false,
		};
	// To the minute, or each answer would write the file anew.
	let is_later = old.heard_at.is_none_or(|at| now.0 - at >= 60_000);
	let mut limit = if is_new { new.clone() } else { old.clone() };
	limit.heard_at = if is_new || (is_same && is_fresh && is_later) {
		Some(now.0)
	} else {
		old.heard_at
	};
	limit
}

/// The limits that are known and still run, the one that ends first before.
#[must_use]
pub fn known(home: &Path, now: Moment) -> Vec<Limit> {
	Kept::read(home).running(now)
}

/// Takes what a session tells of them; `is_fresh` is whether Claude answered it
/// since it last told. Those of a window that is over are forgotten.
pub fn take(home: &Path, told: &[Limit], is_fresh: bool, now: Moment) {
	let mut kept = Kept::read(home);
	let before = kept.running(now);
	let mut limits = before.clone();
	for new in told {
		match limits.iter_mut().find(|it| it.kind == new.kind) {
			Some(old) => *old = newer(old, new, is_fresh, now),
			None => limits.push(Limit {
				heard_at: Some(now.0),
				..new.clone()
			}),
		}
	}
	kept.limits = limits;
	kept.limits = kept.running(now);
	if kept.limits != before {
		kept.write(home);
	}
}

/// The limits that are used by this many percent or more and that a session was
/// not told of yet, which counts as told from then on, until the limit starts
/// anew.
#[must_use]
pub fn untold(
	home: &Path,
	session: &str,
	percent: u64,
	now: Moment,
) -> Vec<Limit> {
	let mut kept = Kept::read(home);
	let mut new = kept.running(now);
	let told = kept.told.get(session);
	new.retain(|it| {
		it.percent() >= percent
			&& told
				.and_then(|all| all.get(&it.kind))
				.is_none_or(|until| *until <= now.0)
	});
	if !new.is_empty() {
		kept.told
			.retain(|_, all| all.values().any(|it| *it > now.0));
		let told = kept.told.entry(session.to_owned()).or_default();
		for it in &new {
			// One that does not say when is told of again the next day.
			let until = it.resets().map_or(now.0 + 86_400_000, |at| at.0);
			told.insert(it.kind.clone(), until);
		}
		kept.write(home);
	}
	new
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A limit that resets so many minutes after 1970.
	fn limit(kind: &str, percent_used: f64, minutes: i64) -> Limit {
		let at = Timestamp::from_second(minutes * 60).expect("a time");
		Limit {
			kind: kind.into(),
			percent_used,
			resets_at: Some(at.to_string()),
			heard_at: None,
		}
	}

	#[test]
	fn an_old_reading_never_replaces_a_newer_one() {
		let home = tempfile::TempDir::new().expect("a folder");
		let home = home.path();
		fs::create_dir_all(home.join(".claude/foreman")).expect("it is made");
		let now = Moment(0);
		let used = |now| -> Vec<u64> {
			known(home, now).iter().map(Limit::percent).collect()
		};
		assert!(used(now).is_empty());
		take(
			home,
			&[
				limit("seven_day", 30.6, 9000),
				limit("five_hour", 60.0, 200),
			],
			true,
			now,
		);
		assert_eq!(used(now), [60, 31]);
		// A session that was still tells what was so an hour ago.
		take(home, &[limit("five_hour", 20.0, 200)], true, now);
		assert_eq!(used(now), [60, 31]);
		take(home, &[limit("five_hour", 5.0, 500)], true, now);
		take(home, &[limit("five_hour", 90.0, 200)], true, now);
		assert_eq!(used(now), [5, 31]);
		// Over, it says nothing any more.
		assert_eq!(used(Moment(600 * 60_000)), [31]);
	}

	/// The person took the time of the reset for that of the reading.
	#[test]
	fn it_is_known_when_a_limit_was_last_heard() {
		let home = tempfile::TempDir::new().expect("a folder");
		let home = home.path();
		fs::create_dir_all(home.join(".claude/foreman")).expect("it is made");
		let at = |minutes: i64| Moment(minutes * 60_000);
		let heard = |now| known(home, now)[0].heard_at;
		take(home, &[limit("seven_day", 30.0, 9000)], true, at(1));
		assert_eq!(heard(at(1)), Some(at(1).0));
		// The same said again by a session that got no answer since is old.
		take(home, &[limit("seven_day", 30.0, 9000)], false, at(5));
		assert_eq!(heard(at(5)), Some(at(1).0));
		take(home, &[limit("seven_day", 30.0, 9000)], true, at(7));
		assert_eq!(heard(at(7)), Some(at(7).0));
		// And so is less than is known.
		take(home, &[limit("seven_day", 20.0, 9000)], true, at(9));
		assert_eq!(heard(at(9)), Some(at(7).0));
		let all = known(home, at(9));
		let words = format!("as of {}", at(7).label(at(9)));
		assert_eq!(super::heard(&all, at(9)), Some(words));
	}

	#[test]
	fn each_session_is_told_once_until_it_starts_anew() {
		let home = tempfile::TempDir::new().expect("a folder");
		let home = home.path();
		fs::create_dir_all(home.join(".claude/foreman")).expect("it is made");
		let now = Moment(0);
		take(home, &[limit("five_hour", 84.0, 200)], true, now);
		assert!(untold(home, "a", 85, now).is_empty());
		take(home, &[limit("five_hour", 86.0, 200)], true, now);
		assert_eq!(untold(home, "a", 85, now).len(), 1);
		assert!(untold(home, "a", 85, now).is_empty());
		assert_eq!(untold(home, "b", 85, now).len(), 1);
		let later = Moment(201 * 60_000);
		take(home, &[limit("five_hour", 99.0, 500)], true, later);
		assert_eq!(untold(home, "a", 85, later).len(), 1);
	}
}
