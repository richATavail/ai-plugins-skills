//! The runs of a project: listing them, and recording what became of their
//! findings.
//!
//! A run is *pending* while its reviewers are at work or a finding is open,
//! *resolved* when none is, and *closed* once somebody said that every
//! finding was dealt with. Only a closed run is ever deleted.
//!
//! Each change is made whole or not at all: a file is written beside the old
//! one and then takes its place, since the plugin's pane may read it at any
//! moment.

use std::{
	fs::{self, File, OpenOptions},
	io,
	path::{Path, PathBuf},
	process, slice, thread,
	time::{Duration, SystemTime},
};

use serde_json::Value;

use crate::{
	conclusion::Outcome,
	finish::finish_held,
	git,
	json::{self, Object},
	note::mend,
	pair,
	path::{as_stored, real},
	report,
	run::{Finding, Run, SEVERITIES, STATUSES, VERDICTS, conclusions, file},
	time,
};

/// The folder in a project that holds its runs.
pub const FOLDER: &str = ".adversarial-review";

/// Who may be recorded as having closed a run.
const CLOSERS: [&str; 2] = ["agent", "person"];

/// Where a run stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
	/// The name of its folder.
	pub id: String,
	/// How many whole days ago it began.
	pub age_days: u64,
	/// `pending`, `resolved`, `closed`, or `unreadable` when its files are
	/// not. Such a one is listed too, since findings may be in it.
	pub status: &'static str,
	/// `goal-checked` or `blind`; empty when it is unreadable.
	pub review: String,
	/// What was asked: the goal, or else the scope.
	pub asked: String,
	/// How many findings have each of [`STATUSES`].
	pub counts: [usize; 4],
	/// What its reviewers concluded, `None` as for [`Outcome::of`], or why that
	/// cannot be read.
	pub outcome: Result<Option<Outcome>, String>,
}

/// The folder that holds the runs of the project `folder` is in: the
/// repository's, or without one the folder's own.
#[must_use]
pub fn folder_of(folder: &Path) -> PathBuf {
	let root = git::root(folder).ok().flatten();
	root.unwrap_or_else(|| folder.to_owned()).join(FOLDER)
}

/// The folder of the project that `here` is in: the repository's, or without
/// one the nearest that has reviews.
///
/// # Errors
/// That git refuses the repository.
pub(crate) fn project_of(here: &Path) -> Result<PathBuf, String> {
	if let Some(root) = git::root(here)? {
		return Ok(root);
	}
	let here = as_stored(&real(here));
	let has_any = |folder: &&Path| folder.join(FOLDER).is_dir();
	Ok(here.ancestors().find(has_any).unwrap_or(&here).to_owned())
}

/// Says where a run stands.
#[must_use]
pub fn summary(run: &Path, now: SystemTime) -> Summary {
	let id = run.file_name().unwrap_or_default().to_string_lossy();
	let mut summary = Summary {
		age_days: time::age_in_days(&id, now),
		id: id.into_owned(),
		status: "unreadable",
		review: String::new(),
		asked: String::new(),
		counts: [0; 4],
		outcome: Ok(None),
	};
	let Ok((facts, findings)) = Run::standing(run) else {
		return summary;
	};
	summary.counts = STATUSES.map(|status| {
		findings.iter().filter(|one| one.status == status).count()
	});
	summary.status = if facts.is_closed {
		"closed"
	} else if facts.state == "running" || summary.counts[0] > 0 {
		"pending"
	} else {
		"resolved"
	};
	summary.outcome = conclusions(run)
		.map(|said| Outcome::of(&facts, &findings, said.as_deref()));
	summary.asked = if facts.goal.is_empty() {
		facts.scope
	} else {
		facts.goal
	};
	summary.review = facts.review;
	summary
}

/// Says where every run in `out` stands, the oldest first and the closed ones
/// last. There is none where the folder is not there.
#[must_use]
pub fn list(out: &Path, now: SystemTime) -> Vec<Summary> {
	let entries = fs::read_dir(out).into_iter().flatten().flatten();
	let mut folders: Vec<PathBuf> = entries
		.map(|entry| entry.path())
		.filter(|path| path.is_dir())
		.collect();
	folders.sort();
	let mut runs: Vec<Summary> =
		folders.iter().map(|run| summary(run, now)).collect();
	runs.sort_by_key(|run| run.status == "closed");
	runs
}

/// Opens the file that a run is held by. It is one of its own, since on Windows
/// nobody could read one that is locked.
fn lock_of(run: &Path) -> Result<File, String> {
	if !run.join("run.json").is_file() {
		return Err(format!("{} is not a run", run.display()));
	}
	let path = run.join("lock");
	if path.is_symlink() {
		return Err(
			"the run's lock is a link, which could lead anywhere".into()
		);
	}
	let mut options = OpenOptions::new();
	// Not only to append: Windows locks no file that is opened for just that.
	options.read(true).write(true).create(true).truncate(false);
	options.open(path).map_err(|error| unheld(&error))
}

/// Says that a run could not be held.
fn unheld(error: &io::Error) -> String {
	format!("the run could not be held: {error}")
}

/// Holds a run while something in it changes, until the file given is dropped.
///
/// # Errors
/// That this is no run, or it cannot be held.
pub(crate) fn hold(run: &Path) -> Result<File, String> {
	let file = lock_of(run)?;
	match file.lock() {
		// A disk that knows no locks: a review there is worth the small risk.
		Err(error) if error.kind() == io::ErrorKind::Unsupported => Ok(file),
		locked => locked.map(|()| file).map_err(|error| unheld(&error)),
	}
}

/// Holds a run as [`hold`] does, if nobody else does: for what can as well be
/// done another time.
pub(crate) fn hold_if_free(run: &Path) -> Option<File> {
	let file = lock_of(run).ok()?;
	let is_held = file.try_lock().is_ok();
	is_held.then_some(file)
}

/// Finds a run by its folder, a file in it, or its ID. A path starts from
/// `cwd`.
///
/// # Errors
/// That there is no such run.
pub fn find(given: &str, cwd: &Path, out: &Path) -> Result<PathBuf, String> {
	let path = cwd.join(given);
	let above = path.parent().filter(|_| path.is_file());
	[Some(&*path), above, Some(&*out.join(given))]
		.into_iter()
		.flatten()
		.find(|folder| !given.is_empty() && folder.join("run.json").is_file())
		.map(Path::to_owned)
		.ok_or_else(|| format!("no run found for '{given}'"))
}

/// Gives a file the name of another, which is then gone. Windows refuses while
/// some program reads the other, so there it is tried for a second.
fn rename(from: &Path, to: &Path) -> io::Result<()> {
	let mut tries = if cfg!(windows) { 50 } else { 0 };
	loop {
		match fs::rename(from, to) {
			Err(error)
				if tries > 0
					&& error.kind() == io::ErrorKind::PermissionDenied =>
			{
				tries -= 1;
				thread::sleep(Duration::from_millis(20));
			}
			done => return done,
		}
	}
}

/// Writes a file whole and then gives it the name, so that nobody ever reads
/// half of one.
pub(crate) fn replace(path: &Path, text: &str) -> Result<(), String> {
	let mut name = path.file_name().unwrap_or_default().to_owned();
	name.push(format!(".{}.tmp", process::id()));
	let scratch = path.with_file_name(name);
	fs::write(&scratch, text)
		.and_then(|()| rename(&scratch, path))
		.map_err(|error| {
			let _ = fs::remove_file(&scratch);
			format!("{} could not be written: {error}", path.display())
		})
}

/// Makes the report of the other of a pair anew, which shows what became of
/// this run's findings too. Only for one that nobody holds here: the other is
/// held meanwhile, and whoever settles that may wait for this one. Where it
/// cannot be made the one from before stays.
pub(crate) fn refresh_other(run: &Path) {
	let Ok((facts, _)) = Run::standing(run) else {
		return;
	};
	let Some(pair) = facts.pair else {
		return;
	};
	let other = run.with_file_name(&pair.other);
	let Ok(_held) = hold(&other) else {
		return;
	};
	if Run::standing(&other).is_ok_and(|(it, _)| it.state == "complete") {
		let _ = render(&other);
	}
}

/// Makes a run's report anew, and gives its path.
///
/// # Errors
/// Why it cannot be made. The one from before then stays.
pub fn render(run: &Path) -> Result<PathBuf, String> {
	let page = report::page(&Run::read(run)?);
	let path = run.join("report.html");
	replace(&path, &page)?;
	Ok(path)
}

/// The findings as they are written, each with every field it has. No damaged
/// line is passed over here, not even the last: it would be gone afterwards.
pub(crate) fn records(run: &Path) -> Result<Vec<Object>, String> {
	let text = file(run, "findings.jsonl")?;
	let lines = text.split('\n').enumerate();
	lines
		.filter(|(_, line)| !line.trim().is_empty())
		.map(|(at, line)| {
			json::object(line).map_err(|flaw| {
				format!("findings.jsonl line {}: {}", at + 1, flaw.words())
			})
		})
		.collect()
}

/// The one finding with an ID.
fn only<'a>(
	records: &'a mut [Object],
	id: &str,
) -> Result<&'a mut Object, String> {
	let is_it =
		|record: &Object| record.get("id").and_then(Value::as_str) == Some(id);
	let count = records.iter().filter(|record| is_it(record)).count();
	if count != 1 {
		return Err(format!("'{id}' appears {count} times, not once"));
	}
	let found = records.iter_mut().find(|record| is_it(record));
	found.ok_or_else(|| format!("'{id}' is not there"))
}

/// Writes the findings back.
pub(crate) fn write(run: &Path, records: &[Object]) -> Result<(), String> {
	let text: String = records.iter().map(json::line).collect();
	replace(&run.join("findings.jsonl"), &text)
}

/// The fields of `run.json`, every one that is there.
pub(crate) fn meta(run: &Path) -> Result<Object, String> {
	json::object(&file(run, "run.json")?)
		.map_err(|flaw| format!("run.json: {}", flaw.words()))
}

/// Writes `run.json` back.
pub(crate) fn store_meta(run: &Path, meta: &Object) -> Result<(), String> {
	replace(&run.join("run.json"), &json::line(meta))
}

/// Whether somebody closed the run.
pub(crate) fn is_closed(run: &Path) -> Result<bool, String> {
	Ok(meta(run)?.get("closed").is_some_and(Value::is_object))
}

/// What became of findings, as somebody says it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Settlement<'a> {
	/// One of [`STATUSES`].
	pub status: &'a str,
	/// What was done; `None` leaves what is there.
	pub resolution: Option<&'a str>,
	/// How severe they hold it to be, one of [`SEVERITIES`]; `None` leaves
	/// what is there.
	pub severity: Option<&'a str>,
	/// The command they ran, and what it showed.
	pub proof: Option<(&'a str, &'a str)>,
}

/// Refuses a command without what it showed, and the other way round.
pub(crate) fn check_proof(proof: Option<(&str, &str)>) -> Result<(), String> {
	if let Some((command, showed)) = proof
		&& (command.trim().is_empty() || showed.trim().is_empty())
	{
		return Err("command and showed go together: what was run, and what \
		            it showed"
			.into());
	}
	Ok(())
}

/// Records what became of findings, all of them or none.
///
/// # Errors
/// Why nothing was changed. Several at once need a resolution, so that a list
/// is never a way to settle findings nobody looked at.
pub fn set(
	run: &Path,
	ids: &[String],
	given: Settlement<'_>,
) -> Result<(), String> {
	if !STATUSES.contains(&given.status) {
		let known = STATUSES.join(", ");
		return Err(format!("the status must be one of {known}"));
	}
	if given.severity.is_some_and(|one| !SEVERITIES.contains(&one)) {
		let known = SEVERITIES.join(", ");
		return Err(format!("the severity must be one of {known}"));
	}
	check_proof(given.proof)?;
	if ids.is_empty() {
		return Err("no finding is named".into());
	}
	if ids.len() > 1 && given.resolution.unwrap_or_default().trim().is_empty() {
		return Err("several findings at once need a resolution".into());
	}
	let held = hold(run)?;
	record(run, ids, given)?;
	let made = render(run).map(drop);
	drop(held);
	refresh_other(run);
	made
}

/// Takes away what showed the last decision on a finding, since it does not
/// speak for another.
fn unprove(record: &mut Object) {
	record.shift_remove("settled_command");
	record.shift_remove("settled_showed");
}

/// Writes what became of findings into a run that is held.
fn record(
	run: &Path,
	ids: &[String],
	given: Settlement<'_>,
) -> Result<(), String> {
	if is_closed(run)? {
		return Err("the run is closed; reopen it to change a finding".into());
	}
	let mut records = records(run)?;
	for id in ids {
		let record = only(&mut records, id)?;
		record.insert("status".into(), given.status.into());
		if let Some(resolution) = given.resolution {
			record.insert("resolution".into(), resolution.into());
		}
		if given.resolution.is_some() || given.status == "open" {
			unprove(record);
		}
		if let Some(severity) = given.severity {
			record.insert("own_severity".into(), severity.into());
		}
		if let Some((command, showed)) = given.proof {
			record.insert("settled_command".into(), command.into());
			record.insert("settled_showed".into(), showed.into());
		}
	}
	write(run, &records)
}

/// What came of settling a finding as somebody had read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Settling {
	/// It is recorded.
	Done,
	/// It is recorded, but the report could not be made anew, and this is why.
	Unreported(String),
	/// Nothing was: the finding is not what they read any more, or is gone.
	Changed,
}

/// Records what became of one finding, if it still is as `seen`: a person
/// writes about it for a while, and somebody may settle it meanwhile.
///
/// # Errors
/// Why nothing was changed, as for [`set`].
pub fn settle_as_read(
	run: &Path,
	seen: &Finding,
	status: &str,
	resolution: Option<&str>,
) -> Result<Settling, String> {
	let held = hold(run)?;
	let (facts, findings) = Run::standing(run)?;
	if !findings.contains(seen) {
		return Ok(Settling::Changed);
	}
	if facts.state != "running" {
		mend(run, "findings.jsonl")?;
	}
	let given = Settlement {
		status,
		resolution,
		..Settlement::default()
	};
	record(run, slice::from_ref(&seen.id), given)?;
	let made = render(run);
	drop(held);
	refresh_other(run);
	Ok(match made {
		Ok(_) => Settling::Done,
		Err(why) => Settling::Unreported(why),
	})
}

/// When something in a run last changed, by its files.
pub(crate) fn changed_at(run: &Path) -> Option<SystemTime> {
	let entries = fs::read_dir(run).ok()?.flatten();
	entries
		// Whoever looks whether it may change makes this one.
		.filter(|entry| entry.file_name() != "lock")
		.filter_map(|entry| entry.metadata().ok()?.modified().ok())
		.max()
}

/// Ends a run as failed whose reviewers are gone, which shows only by nothing
/// in it having changed for as long as [`Facts::quiet`](crate::run::Facts::quiet)
/// says. Says whether it did: not where something has. What was found stays.
///
/// # Errors
/// That it is over already, or cannot be written.
pub fn end_stopped(run: &Path, now: SystemTime) -> Result<bool, String> {
	let held = hold(run)?;
	let quiet = Run::standing(run)?.0.quiet();
	let since = changed_at(run).and_then(|at| now.duration_since(at).ok());
	if since.is_none_or(|since| since < quiet) {
		return Ok(false);
	}
	finish_held(run, &held, &[], true, None).map(|_| true)
}

/// Records what verifiers made of findings, all of it or nothing. A refuted
/// one becomes `invalid`, with the reason as its resolution; another keeps
/// where it stands and takes the verifier's verdict.
///
/// # Errors
/// Why nothing was changed.
pub fn apply_verdicts(run: &Path, verdicts: &[Object]) -> Result<(), String> {
	let held = hold(run)?;
	let marks_verified = meta(run)?.get("marks_verified") == Some(&true.into());
	let mut records = records(run)?;
	for given in verdicts {
		let text = |key: &str| given.get(key).and_then(Value::as_str);
		let Some(id) = text("id") else {
			return Err("a verdict does not say which finding it is of".into());
		};
		let is_refuted = given.get("refuted").and_then(Value::as_bool);
		let verdict = text("verdict").filter(|one| VERDICTS.contains(one));
		let (Some(is_refuted), Some(verdict), Some(reason)) =
			(is_refuted, verdict, text("reason"))
		else {
			let known = VERDICTS.join(" or ");
			return Err(format!(
				"the verdict on '{id}' needs refuted, true or false; verdict, \
				 {known}; and a reason"
			));
		};
		let record = only(&mut records, id)?;
		record.insert("verdict".into(), verdict.into());
		if marks_verified {
			record.insert("verified".into(), true.into());
		}
		if is_refuted {
			unprove(record);
			let words = format!("Refuted by verifier: {reason}");
			record.insert("status".into(), "invalid".into());
			record.insert("resolution".into(), words.into());
		}
	}
	write(run, &records)?;
	let made = render(run).map(drop);
	drop(held);
	refresh_other(run);
	made
}

/// Closes a run as [`close`] does, for a person. In one that is over, what
/// somebody was cut off writing is taken away first.
pub(crate) fn close_by_person(
	run: &Path,
	now: SystemTime,
) -> Result<(), String> {
	let held = hold(run)?;
	if Run::standing(run)?.0.state != "running" {
		mend(run, "findings.jsonl")?;
	}
	drop(held);
	close(run, "person", "", now)
}

/// Closes a run: every finding was dealt with.
///
/// # Errors
/// Why it is not closed: somebody is at work on it, a finding is open, or one
/// was put off without a word of where it went.
pub fn close(
	run: &Path,
	by: &str,
	note: &str,
	now: SystemTime,
) -> Result<(), String> {
	if !CLOSERS.contains(&by) {
		let known = CLOSERS.join(" or ");
		return Err(format!("it must be closed by {known}"));
	}
	let _held = hold(run)?;
	let (facts, _) = Run::standing(run)?;
	let mut meta = meta(run)?;
	if meta.contains_key("closed") {
		return Err("the run is already closed".into());
	}
	if facts.state == "running" {
		return Err("the reviewer is still running".into());
	}
	let records = records(run)?;
	let text = |record: &Object, key: &str| {
		record
			.get(key)
			.and_then(Value::as_str)
			.unwrap_or_default()
			.to_owned()
	};
	let named = |is_so: &dyn Fn(&Object) -> bool| {
		let ids = records.iter().filter(|record| is_so(record));
		ids.map(|record| text(record, "id"))
			.collect::<Vec<_>>()
			.join(", ")
	};
	let open = named(&|record| {
		record.get("status").is_none_or(|status| status == "open")
	});
	if !open.is_empty() {
		return Err(format!("findings are still open: {open}"));
	}
	let unplaced = named(&|record| {
		text(record, "status") == "deferred"
			&& text(record, "resolution").trim().is_empty()
	});
	if !unplaced.is_empty() {
		return Err(format!(
			"deferred findings need a resolution saying where they went: \
			 {unplaced}"
		));
	}
	let mut closed = Object::new();
	closed.insert("at".into(), time::written(now).into());
	closed.insert("by".into(), by.into());
	closed.insert("note".into(), note.into());
	meta.insert("closed".into(), closed.into());
	store_meta(run, &meta)
}

/// Opens a closed run again, so that its findings can change.
///
/// # Errors
/// That it is not closed, or cannot be written.
pub fn reopen(run: &Path) -> Result<(), String> {
	let _held = hold(run)?;
	let mut meta = meta(run)?;
	if meta.shift_remove("closed").is_none() {
		return Err("the run is not closed".into());
	}
	store_meta(run, &meta)
}

/// Deletes a closed run, and `current` where that names it.
///
/// # Errors
/// Why it stays: it is not closed, or no run that lies directly in `out`.
pub fn delete(run: &Path, out: &Path) -> Result<(), String> {
	let failed =
		|error: io::Error| format!("the run could not be deleted: {error}");
	let is_link = fs::symlink_metadata(run).map_err(failed)?.is_symlink();
	let whole = run.canonicalize().map_err(failed)?;
	let is_within = whole.parent() == out.canonicalize().ok().as_deref();
	if is_link || !is_within {
		let run = run.display();
		return Err(format!("{run} is not a run of this project"));
	}
	if !is_closed(run)? {
		return Err("only a closed run can be deleted".into());
	}
	let current = out.join("current");
	let named = fs::read_to_string(&current).unwrap_or_default();
	if whole.file_name() == Some(named.trim().as_ref()) {
		fs::remove_file(&current).map_err(failed)?;
	}
	fs::remove_dir_all(run).map_err(failed)?;
	pair::clear_aside(run);
	Ok(())
}
