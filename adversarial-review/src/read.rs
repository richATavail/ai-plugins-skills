//! What other programs read of the reviews: `adversarial-review read`.
//!
//! It gives every review of a project's worktrees as JSON. The answer names its
//! form in `format`, which changes only when an older reader would misread it;
//! a new field is no such change.

use std::{
	fs,
	path::{Path, PathBuf},
	time::{SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};

use crate::{
	conclusion::Outcome,
	cost,
	place::{Place, reviewed},
	run::{Run, STATUSES, conclusions},
	runs::changed_at,
	time,
};

/// The form of the answer.
const FORMAT: u32 = 1;

/// A time as milliseconds since 1970.
fn milliseconds(at: SystemTime) -> Option<u64> {
	let since = at.duration_since(UNIX_EPOCH).ok()?;
	u64::try_from(since.as_millis()).ok()
}

/// A text, or nothing for an empty one.
fn some(text: &str) -> Option<&str> {
	(!text.is_empty()).then_some(text)
}

/// One review; `None` for a folder that is none, or cannot be read.
fn review(run: &Path, now: SystemTime) -> Option<Value> {
	let (facts, findings) = Run::standing(run).ok()?;
	let count = |status: &str| {
		findings.iter().filter(|one| one.status == status).count()
	};
	let counts: serde_json::Map<String, Value> = STATUSES
		.iter()
		.map(|status| ((*status).to_owned(), count(status).into()))
		.collect();
	// One whose reviewer is gone says for ever that it runs.
	let still = changed_at(run).and_then(|at| now.duration_since(at).ok());
	let is_stopped = still.is_some_and(|still| still >= facts.quiet());
	let state = match &*facts.state {
		"running" if is_stopped => "failed",
		state => state,
	};
	let outcome = conclusions(run)
		.ok()
		.and_then(|said| Outcome::of(&facts, &findings, said.as_deref()));
	// A review of an exact state names its paths as git takes them, and the
	// whole as one of them.
	let paths = facts.exact.as_ref().map_or(&facts.paths, |it| &it.paths);
	let is_whole = paths.len() == 1 && paths[0] == ":(top)";
	let paths = if is_whole { &[][..] } else { paths };
	let id = run.file_name()?.to_str()?;
	Some(json!({
		"id": id,
		"worktree": reviewed(run, &facts).root,
		"branch": some(&facts.branch),
		"tree": facts.exact.as_ref().map(|it| &it.tree),
		"base": facts.exact.as_ref().map(|it| &it.base),
		"paths": paths,
		"since": some(&facts.since),
		"pair": facts.pair.as_ref().map(|it| &it.other),
		"state": state,
		"is_closed": facts.is_closed,
		"conclusion": outcome.map(|it| it.words()),
		"findings": counts,
		"model": some(&facts.reviewer_model),
		"effort": some(&facts.reviewer_effort),
		"cost_usd": cost::of_run(run, &facts).and_then(|it| it.dollars()),
		"began_at": time::began(id).and_then(milliseconds).unwrap_or(0),
	}))
}

/// What there is to give of a project's reviews.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
	/// The answer that is given.
	pub answer: Value,
	/// How many reviews are in it.
	pub count: usize,
	/// How many there are besides that this version cannot read.
	pub unread: usize,
}

/// Gives the reviews of all worktrees of the project that a folder is in, the
/// newest first, wherever they are kept.
///
/// # Errors
/// That the folder is not there, or a setting is wrong.
pub fn reviews(
	project: &Path,
	home: Option<&Path>,
	now: SystemTime,
) -> Result<Found, String> {
	if !project.is_dir() {
		return Err(format!("{} is no folder", project.display()));
	}
	let mut place = Place::of(project, home)?;
	place.span();
	let mut runs: Vec<PathBuf> = place
		.folders
		.iter()
		.filter_map(|folder| fs::read_dir(folder).ok())
		.flatten()
		.flatten()
		.map(|entry| entry.path())
		.filter(|run| run.join("run.json").is_file())
		.collect();
	runs.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
	let reviews: Vec<Value> =
		runs.iter().filter_map(|run| review(run, now)).collect();
	Ok(Found {
		count: reviews.len(),
		unread: runs.len() - reviews.len(),
		answer: json!({"format": FORMAT, "reviews": reviews}),
	})
}
