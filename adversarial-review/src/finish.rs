//! Ends a run once its reviewers are done.

use std::{
	fs::File,
	path::{Path, PathBuf},
};

use serde_json::Value;

use crate::{
	conclusion::Outcome,
	cost::{self, Cost},
	disk::Holds,
	exact::{self, MovedOn},
	json::{Object, line},
	left::Left,
	look,
	note::mend,
	pair,
	path::told,
	place::reviewed,
	program::Program,
	report::{order, page, rank},
	run::{FollowUp, Gap, Run, SEVERITIES, conclusions, facts},
	runs::{self, hold, meta, replace, store_meta},
	second::Earlier,
};

/// How a run ended.
#[derive(Debug, Clone, PartialEq)]
pub struct Ended {
	/// `complete`, or `failed` where nothing shows that anybody looked.
	pub state: &'static str,
	/// The report; `None` for a run that failed.
	pub report: Option<PathBuf>,
	/// How many findings have each of [`SEVERITIES`], less the refuted ones.
	pub counts: [usize; 3],
	/// For existing code, how many files were read in full, and of how many.
	pub coverage: Option<(usize, usize)>,
	/// The ID and summary of each finding that is `high`.
	pub high: Vec<(String, String)>,
	/// Those that are older than the change, which are in neither of the
	/// above: the ID, severity and summary of each.
	pub older: Vec<(String, String, String)>,
	/// What the reviewers concluded; `None` as for [`Outcome::of`].
	pub outcome: Option<Outcome>,
	/// What they did not check; `None` for a run that failed, and for one from
	/// before that was asked.
	pub gaps: Option<Vec<Gap>>,
	/// What became of those already.
	pub followed: Vec<FollowUp>,
	/// The places that were asked about, and what came of it, as an agent is
	/// told; `None` without any.
	pub look_at: Option<Value>,
	/// How the worktree differs by now from the exact state that was reviewed
	/// in it; `None` where it does not, and for a run on anything else.
	pub moved_on: Option<MovedOn>,
	/// Whether the program that there was to run is another by now.
	pub is_replaced: bool,
	/// What the reviewers left in the folder.
	pub left: Option<Left>,
	/// What it holds on disk, and what was removed of that; `None` where
	/// nobody looked.
	pub holds: Option<Holds>,
	/// What became of what an earlier review found.
	pub earlier: Option<Vec<Earlier>>,
	/// What came since that review and nobody looked at, in words; empty for
	/// nothing.
	pub since_gap: String,
	/// What it cost, as far as that is known by then.
	pub cost: Option<Cost>,
}

/// Ends a run. `failed` names the reviewers that did not finish, and
/// `is_failed` says that none did. `home` is the person's own folder, where the
/// copy of an exact state lies; what was built there is removed.
///
/// # Errors
/// Why it goes on: it is over already, there is no such reviewer, or a file
/// of it is damaged.
pub fn finish(
	run: &Path,
	failed: &[String],
	is_failed: bool,
	home: Option<&Path>,
) -> Result<Ended, String> {
	let held = hold(run)?;
	let ended = finish_held(run, &held, failed, is_failed, home)?;
	drop(held);
	runs::refresh_other(run);
	Ok(ended)
}

/// Does what [`finish`] does to a run that is held. Without `home` nobody looks
/// at what it holds, and the next start of an exact state clears its copy.
pub(crate) fn finish_held(
	run: &Path,
	_held: &File,
	failed: &[String],
	is_failed: bool,
	home: Option<&Path>,
) -> Result<Ended, String> {
	let mut meta = meta(run)?;
	// Its reviewer is done, so it may name the other of two by now.
	pair::take_in(run, &mut meta);
	let state = meta.get("state").and_then(Value::as_str);
	if state != Some("running") {
		let state = state.unwrap_or("not running");
		return Err(format!("the review is over already: it is {state}"));
	}
	let mut reviewers: Vec<&mut Value> = meta
		.iter_mut()
		.filter(|(key, _)| {
			["reviewers", "dimension_reviewers"].contains(&key.as_str())
		})
		.filter_map(|(_, all)| all.as_array_mut())
		.flatten()
		.collect();
	for id in failed {
		let found = reviewers
			.iter_mut()
			.map(|one| &mut **one)
			.find(|one| one["id"] == **id);
		let Some(Value::Object(found)) = found else {
			return Err(format!("there is no reviewer '{id}'"));
		};
		found.insert("failed".into(), true.into());
	}
	let all_failed = !reviewers.is_empty()
		&& reviewers.iter().all(|one| one["failed"] == true);
	let mut ended = Ended {
		state: "failed",
		report: None,
		counts: [0; 3],
		coverage: None,
		high: Vec::new(),
		older: Vec::new(),
		followed: Vec::new(),
		look_at: None,
		outcome: None,
		gaps: None,
		moved_on: None,
		cost: None,
		earlier: None,
		since_gap: String::new(),
		is_replaced: false,
		left: Left::of(run),
		holds: None,
	};
	// Nobody writes to it any more, so what somebody was cut off writing would
	// stand in the way of every decision. One that is not there is told below.
	let _ = mend(run, "findings.jsonl");
	if let Some(left) = &ended.left {
		meta.insert("left".into(), left.kept());
	}
	if let Some(Value::Object(kept)) = meta.get_mut("program")
		&& Program::read(kept)?.has_changed()
	{
		kept.insert("is_replaced".into(), true.into());
		ended.is_replaced = true;
	}
	let complete = if is_failed || all_failed {
		None
	} else {
		meta.insert("state".into(), "complete".into());
		ended.moved_on = moved_on(run, &mut meta)?;
		let read = Run::with(run, facts(&line(&meta))?)?;
		let has_any = !read.findings.is_empty() || !read.checks.is_empty();
		has_any.then_some(read)
	};
	// After all that is wrong with the call or the run's files is refused. If
	// the report cannot be written, or this is cut off, the same call can be
	// made again, and then tells only what it removed itself.
	ended.holds = home.map(|home| cleared(run, &meta, home));
	if let Some(holds) = &ended.holds {
		meta.insert("holds".into(), holds.kept());
	}
	let Some(mut read) = complete else {
		meta.insert("state".into(), ended.state.into());
		store_meta(run, &meta)?;
		pair::clear_aside(run);
		// It was spent all the same.
		let of_it = facts(&line(&meta)).ok();
		ended.cost = of_it.as_ref().and_then(|facts| cost::of_run(run, facts));
		ended.look_at = of_it.and_then(|facts| {
			let look = facts.look_at.as_ref()?;
			let given = conclusions(run);
			let read = given.as_ref().ok().and_then(Option::as_deref);
			let mut told_of = look.told(&facts, read.unwrap_or_default());
			if let Err(why) = &given {
				told_of["reviewers"] = Value::Null;
				told_of["unreadable"] = why.clone().into();
			}
			Some(told_of)
		});
		return Ok(ended);
	};
	ended.state = "complete";
	read.facts.holds.clone_from(&ended.holds);
	// The run is over only once its report is there, so that this can be tried
	// again when the report cannot be written.
	let report = run.join("report.html");
	replace(&report, &page(&read))?;
	store_meta(run, &meta)?;
	pair::clear_aside(run);
	ended.report = Some(report);
	let mut live: Vec<_> = read
		.findings
		.iter()
		.filter(|one| one.status != "invalid")
		.collect();
	live.sort_by(|a, b| order(&a.id).cmp(&order(&b.id)));
	let (older, live): (Vec<_>, Vec<_>) =
		live.into_iter().partition(|one| one.is_older);
	ended.older = older
		.into_iter()
		.map(|one| (one.id.clone(), one.severity.clone(), one.summary.clone()))
		.collect();
	ended.look_at = look::told_of(&read);
	for one in &live {
		if let Some(count) = ended.counts.get_mut(rank(&one.severity)) {
			*count += 1;
		}
	}
	ended.high = live
		.iter()
		.filter(|one| one.severity == SEVERITIES[0])
		.map(|one| (one.id.clone(), one.summary.clone()))
		.collect();
	ended.outcome =
		Outcome::of(&read.facts, &read.findings, read.conclusions.as_deref());
	ended.gaps = read.gaps;
	ended.followed = read.followed;
	ended.cost = read.cost;
	ended.earlier = read.earlier;
	ended.since_gap = read.facts.since_gap;
	ended.coverage = read
		.scope
		.map(|scope| (scope.read_count(), scope.files.len()));
	Ok(ended)
}

/// Removes what was built in a run's copy, and says what the run holds then.
fn cleared(run: &Path, meta: &Object, home: &Path) -> Holds {
	let removed = facts(&line(meta)).ok().and_then(|facts| {
		let root = reviewed(run, &facts).root;
		exact::clear(run, home, &root, &facts.exact?.tree)
	});
	Holds {
		removed,
		..Holds::now(run, Some(home))
	}
}

/// Compares the worktree with the exact state that a run reviewed, and writes
/// into the run's facts how it differs.
fn moved_on(run: &Path, meta: &mut Object) -> Result<Option<MovedOn>, String> {
	let mut facts = facts(&line(meta))?;
	let Some(exact) = facts.exact.take() else {
		return Ok(None);
	};
	let reviewed = reviewed(run, &facts);
	let found = if reviewed.is_gone && exact.is_held {
		Some(MovedOn::unknown("the worktree is gone"))
	} else {
		MovedOn::of(&reviewed.root, &exact)
	};
	if let (Some(found), Some(Value::Object(kept))) =
		(&found, meta.get_mut("exact"))
	{
		kept.insert("moved_on".into(), found.words().into());
	}
	Ok(found)
}

/// A file's address for a browser.
#[must_use]
pub fn address(path: &Path) -> String {
	let mut address = String::from("file://");
	let path = told(path);
	// `//server/share` has its host already, and `C:/` no `/` before it.
	let path = path.strip_prefix("//").unwrap_or_else(|| {
		if !path.starts_with('/') {
			address.push('/');
		}
		&path
	});
	for byte in path.bytes() {
		match byte {
			b'A'..=b'Z'
			| b'a'..=b'z'
			| b'0'..=b'9'
			| b'/'
			| b':'
			| b'-'
			| b'.'
			| b'_'
			| b'~' => {
				address.push(byte.into());
			}
			byte => address.push_str(&format!("%{byte:02X}")),
		}
	}
	address
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A terminal makes a link of it, which must reach the end.
	#[test]
	fn a_report_has_an_address() {
		for (path, expected) in [
			("/a b/é#1.html", "file:///a%20b/%C3%A9%231.html"),
			("C:/a/r.html", "file:///C:/a/r.html"),
			("//host/share/r", "file://host/share/r"),
		] {
			assert_eq!(address(Path::new(path)), expected);
		}
	}
}
