//! The reviews of a project as the view has them, read again only where a file
//! of one changed: there may be many, and the view looks every second.

use std::{
	collections::HashMap,
	fs,
	path::{Path, PathBuf},
	rc::Rc,
	time::{Duration, SystemTime},
};

use crate::{
	cost::{self, Cost},
	gaps,
	run::{self, Check, Conclusion, Facts, Finding, FollowUp, Gap, Run},
	runs,
	second::{self, Earlier},
	time,
};
/// The files of a review that are watched.
const FILES: [&str; 9] = [
	"run.json",
	"findings.jsonl",
	"checks.jsonl",
	"not_checked.jsonl",
	gaps::FILE,
	"conclusions.jsonl",
	cost::FILE,
	second::ANSWERS,
	// Not shown, but it tells that somebody is at work.
	"coverage.jsonl",
];

/// Where a review stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Standing {
	/// Its reviewers are at work.
	Running,
	/// Findings wait to be decided on.
	Open,
	/// None does.
	Settled,
	/// It ended with nobody having looked.
	Failed,
	/// Somebody said that it is dealt with.
	Closed,
	/// Its files cannot be read.
	Unreadable,
}

/// What a review's files hold.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Written {
	/// Its facts.
	pub(crate) facts: Facts,
	/// What was found.
	pub(crate) findings: Vec<Finding>,
	/// What was checked, or why that cannot be read.
	pub(crate) checks: Result<Vec<Check>, String>,
	/// What was not checked, as in [`Run::gaps`], or why that cannot be read.
	pub(crate) gaps: Result<Option<Vec<Gap>>, String>,
	/// What became of those, as far as it can be read.
	pub(crate) followed: Vec<FollowUp>,
	/// What the reviewers concluded, likewise.
	pub(crate) conclusions: Result<Option<Vec<Conclusion>>, String>,
	/// What an earlier review found, as in [`Run::earlier`].
	pub(crate) earlier: Option<Vec<Earlier>>,
	/// What it cost; `None` where that is not known.
	pub(crate) cost: Option<Cost>,
}

/// One review.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Review {
	/// The name of its folder.
	pub(crate) id: String,
	/// Its folder.
	pub(crate) folder: PathBuf,
	/// When it began, if its name says so.
	pub(crate) began: Option<SystemTime>,
	/// When something in it last changed.
	pub(crate) changed: Option<SystemTime>,
	/// What it holds, or why it cannot be read.
	pub(crate) written: Result<Written, String>,
}

impl Review {
	/// Reads one from its folder.
	fn read(folder: PathBuf, id: String) -> Self {
		let written = Run::standing(&folder).map(|(facts, findings)| {
			let checks = run::checks(&folder);
			Written {
				cost: cost::of_run(&folder, &facts),
				earlier: second::earlier(&folder).ok().flatten(),
				facts,
				findings,
				checks,
				gaps: run::gaps(&folder),
				followed: run::followed(&folder).unwrap_or_default(),
				conclusions: run::conclusions(&folder),
			}
		});
		Self {
			began: time::began(&id),
			changed: runs::changed_at(&folder),
			id,
			folder,
			written,
		}
	}

	/// The worktree it is of, by what was checked out there or else its folder's
	/// name, where `known` are those there are.
	pub(crate) fn worktree(&self, known: &[String]) -> String {
		let facts = self.written.as_ref().ok().map(|one| &one.facts);
		let of = facts.map_or("", |facts| &facts.worktree);
		let branch = facts.map_or("", |facts| &facts.branch);
		let above = self.folder.ancestors().nth(2).unwrap_or(&self.folder);
		let folder = if of.is_empty() { above } else { Path::new(of) };
		let name = folder.file_name().unwrap_or(folder.as_os_str());
		let mut name = if branch.is_empty() {
			name.to_string_lossy().into_owned()
		} else {
			branch.to_owned()
		};
		if !of.is_empty() && !known.iter().any(|one| one == of) {
			name.push_str(" (removed)");
		}
		name
	}

	/// What was found, less nothing; none where it cannot be read.
	pub(crate) fn findings(&self) -> &[Finding] {
		self.written.as_ref().map_or(&[], |one| &one.findings)
	}

	/// How many findings wait.
	pub(crate) fn open(&self) -> usize {
		let findings = self.findings().iter();
		findings.filter(|one| one.status == "open").count()
	}

	/// Where it stands.
	pub(crate) fn standing(&self) -> Standing {
		let Ok(Written { facts, .. }) = &self.written else {
			return Standing::Unreadable;
		};
		if facts.is_closed {
			Standing::Closed
		} else if facts.state == "running" {
			Standing::Running
		} else if facts.state == "failed" {
			Standing::Failed
		} else if self.open() > 0 {
			Standing::Open
		} else {
			Standing::Settled
		}
	}

	/// What was asked: the goal, or else the scope.
	pub(crate) fn asked(&self) -> &str {
		let Ok(Written { facts, .. }) = &self.written else {
			return &self.id;
		};
		let asked = [&facts.goal, &facts.scope];
		let asked = asked.into_iter().find(|one| !one.trim().is_empty());
		asked.map_or(&self.id, |asked| asked)
	}

	/// For how long it is running with nothing in it changing, once that is so
	/// long that nobody can be at work on it.
	pub(crate) fn stopped_for(&self, now: SystemTime) -> Option<Duration> {
		let since = now.duration_since(self.changed?).ok()?;
		let quiet = self.written.as_ref().ok()?.facts.quiet();
		(self.standing() == Standing::Running && since >= quiet)
			.then_some(since)
	}
}

/// What a file is like, which every write changes.
type Stamp = Option<(u64, Option<SystemTime>)>;

/// What a review's files are like now; `None` for a folder that is none, or
/// not yet: one is made before its files are.
fn stamps(folder: &Path) -> Option<[Stamp; FILES.len()]> {
	let stamps = FILES.map(|name| {
		let found = fs::symlink_metadata(folder.join(name)).ok()?;
		Some((found.len(), found.modified().ok()))
	});
	(stamps[0].is_some() || stamps[1].is_some()).then_some(stamps)
}

/// Reads the reviews of a project, and keeps them.
#[derive(Debug, Default)]
pub(crate) struct Reader {
	/// Each by its name, with what its files were like just before it was read.
	known: HashMap<String, ([Stamp; FILES.len()], Rc<Review>)>,
	/// Whether they were ever read.
	is_read: bool,
}

impl Reader {
	/// The reviews in these folders, the newest first, if anything changed since
	/// they were last asked for. Of two with one name it is that in the first.
	pub(crate) fn look(&mut self, outs: &[PathBuf]) -> Option<Vec<Rc<Review>>> {
		// One that is a link could be of another project.
		let outs = outs.iter().filter(|out| !out.is_symlink());
		let entries = outs.filter_map(|out| fs::read_dir(out).ok());
		let entries = entries.flatten().flatten();
		let mut known: HashMap<String, _> = HashMap::new();
		let mut is_new = !self.is_read;
		for entry in entries {
			let (id, folder) = (entry.file_name(), entry.path());
			let id = id.to_string_lossy().into_owned();
			// A link could have a review of another project's be changed here.
			if !entry.file_type().is_ok_and(|kind| kind.is_dir())
				|| known.contains_key(&id)
			{
				continue;
			}
			let Some(now) = stamps(&folder) else {
				continue;
			};
			let kept = self.known.remove(&id).filter(|(then, review)| {
				*then == now && review.folder == folder
			});
			let review = kept.map_or_else(
				|| {
					is_new = true;
					Rc::new(Review::read(folder, id.clone()))
				},
				|(_, review)| review,
			);
			known.insert(id, (now, review));
		}
		// What is left there has gone.
		is_new |= !self.known.is_empty();
		(self.known, self.is_read) = (known, true);
		is_new.then(|| {
			let all = self.known.values().map(|(_, review)| Rc::clone(review));
			let mut all: Vec<Rc<Review>> = all.collect();
			// Their names begin with when they were made.
			all.sort_by(|a, b| b.id.cmp(&a.id));
			all
		})
	}
}

/// A review for the tests of the view, made without files.
#[cfg(test)]
pub(crate) mod made {
	use super::*;

	/// A finding that is open.
	pub(crate) fn finding(id: &str, severity: &str, summary: &str) -> Finding {
		Finding {
			id: id.to_owned(),
			severity: severity.to_owned(),
			dimension: "edge-cases-and-errors".to_owned(),
			file: "src/checkout/charge.ts".to_owned(),
			line: 42,
			summary: summary.to_owned(),
			failure_scenario: "The answer is lost on the way.".to_owned(),
			verdict: "confirmed".to_owned(),
			status: "open".to_owned(),
			resolution: String::new(),
			evidence: "A made-up bank: two charges.".to_owned(),
			also_at: Vec::new(),
			own_severity: String::new(),
			settled_command: String::new(),
			settled_showed: String::new(),
			is_verified: false,
			is_older: false,
			was: Vec::new(),
		}
	}

	/// The same, dealt with.
	pub(crate) fn dealt(finding: Finding, status: &str, why: &str) -> Finding {
		Finding {
			status: status.to_owned(),
			resolution: why.to_owned(),
			..finding
		}
	}

	/// A review that is over, with these findings.
	pub(crate) fn review(id: &str, findings: Vec<Finding>) -> Review {
		let facts = Facts {
			run_id: id.to_owned(),
			variant: "generic".to_owned(),
			review: "goal-checked".to_owned(),
			mode: "deep".to_owned(),
			scope: "the branch checkout-retry against main".to_owned(),
			base_commit: String::new(),
			reviewer_model: "model".to_owned(),
			reviewer_effort: String::new(),
			profile: String::new(),
			asked_as: None,
			is_by_session: false,
			goal_source: "argument".to_owned(),
			goal: "An order is charged exactly once".to_owned(),
			state: "complete".to_owned(),
			is_path: false,
			paths: Vec::new(),
			excluded: Vec::new(),
			reviewers: Vec::new(),
			dimension_reviewers: Vec::new(),
			marks_verified: false,
			is_closed: false,
			exact: None,
			worktree: String::new(),
			branch: String::new(),
			agents: 1,
			since: String::new(),
			since_other: String::new(),
			since_gap: String::new(),
			pair: None,
			look_at: None,
			program: None,
			left: None,
			holds: None,
			building: crate::building::Building::Free,
		};
		let check = Check {
			name: "test gaps".to_owned(),
			covered: "each branch of refund.ts".to_owned(),
		};
		Review {
			id: id.to_owned(),
			folder: PathBuf::from("/work/harbor-app/.adversarial-review")
				.join(id),
			began: time::began(id),
			changed: time::began(id),
			written: Ok(Written {
				facts,
				findings,
				followed: Vec::new(),
				checks: Ok(vec![check]),
				gaps: Ok(None),
				conclusions: Ok(None),
				cost: None,
				earlier: None,
			}),
		}
	}

	/// The same review with what its reviewer left unchecked and concluded.
	pub(crate) fn saying(
		mut review: Review,
		says: &str,
		after: &[&str],
	) -> Review {
		if let Ok(written) = &mut review.written {
			// One reviewer that has no name.
			written.facts.mode = "base".to_owned();
			written.gaps = Ok(Some(vec![Gap {
				what: "a reinstall while it runs".to_owned(),
				kind: "could_not_run".to_owned(),
				why: "there is no Windows here".to_owned(),
			}]));
			written.conclusions = Ok(Some(vec![Conclusion {
				reviewer: String::new(),
				says: says.to_owned(),
				after: after.iter().map(|id| (*id).to_owned()).collect(),
				why: "Money can be taken twice.".to_owned(),
			}]));
		}
		review
	}

	/// The same review with its facts changed.
	pub(crate) fn with(
		mut review: Review,
		change: impl FnOnce(&mut Facts),
	) -> Review {
		if let Ok(written) = &mut review.written {
			change(&mut written.facts);
		}
		review
	}
}

#[cfg(test)]
mod tests {
	use std::slice::from_ref;

	use serde_json::json;

	use super::*;

	/// How long most reviews may be silent.
	const QUIET: Duration = Duration::from_secs(10 * 60);

	/// Writes a review's files.
	fn put(out: &Path, id: &str, findings: &str) {
		let run = out.join(id);
		fs::create_dir_all(&run).expect("the folder can be made");
		let facts = format!(
			r#"{{"run_id": "{id}", "variant": "generic", "review": "blind",
			"mode": "base", "scope": "the branch", "base_commit": "",
			"reviewer_model": "m", "goal_source": "none", "goal": "",
			"state": "complete"}}"#
		);
		for (name, text) in [
			("run.json", &*facts),
			("findings.jsonl", findings),
			("checks.jsonl", ""),
		] {
			fs::write(run.join(name), text).expect("it is written");
		}
	}

	/// One that changes is seen at the next look, one that did not costs no
	/// reading, and one cannot be missed for being damaged.
	#[test]
	fn only_what_changed_is_read_again() {
		let folder = tempfile::tempdir().expect("a folder can be made");
		let out = folder.path().join(".adversarial-review");
		let mut reader = Reader::default();
		assert_eq!(reader.look(from_ref(&out)), Some(Vec::new()));
		assert_eq!(reader.look(from_ref(&out)), None);
		put(&out, "20260101T000000Z-aaa", "");
		put(&out, "20260102T000000Z-bbb", "");
		// It is being made, and has no file yet.
		fs::create_dir(out.join("20260103T000000Z-ccc")).expect("it is made");
		fs::write(out.join("current"), "x").expect("it is written");
		let first = reader.look(from_ref(&out)).expect("there are some");
		let ids: Vec<&str> = first.iter().map(|one| &*one.id).collect();
		assert_eq!(ids, ["20260102T000000Z-bbb", "20260101T000000Z-aaa"]);
		assert_eq!(first[0].asked(), "the branch");
		assert_eq!(first[0].standing(), Standing::Settled);
		assert_eq!(reader.look(from_ref(&out)), None);

		put(&out, "20260101T000000Z-aaa", "{\"broken\": 1}\n");
		let second = reader.look(from_ref(&out)).expect("one changed");
		assert!(Rc::ptr_eq(&first[0], &second[0]));
		assert_eq!(second[1].standing(), Standing::Unreadable);
		assert_eq!(second[1].asked(), "20260101T000000Z-aaa");

		fs::remove_dir_all(out.join("20260102T000000Z-bbb")).expect("it goes");
		assert_eq!(reader.look(from_ref(&out)).expect("one has gone").len(), 1);
	}

	/// A project may come from anybody, with whatever where its reviews are.
	#[cfg(unix)]
	#[test]
	fn links_and_pipes_are_not_followed() {
		use std::os::unix::fs::symlink;
		let folder = tempfile::tempdir().expect("a folder can be made");
		let out = folder.path().join("out");
		put(&out, "20260101T000000Z-aaa", "");
		put(folder.path(), "elsewhere", "");
		symlink(folder.path().join("elsewhere"), out.join("link"))
			.expect("it is made");
		let findings = out.join("20260101T000000Z-aaa/findings.jsonl");
		fs::remove_file(&findings).expect("it goes");
		let pipe = folder.path().join("pipe");
		let ran = std::process::Command::new("mkfifo").arg(&pipe).status();
		assert!(ran.expect("it runs").success());
		for to in [&*pipe, Path::new("/dev/zero")] {
			let _ = fs::remove_file(&findings);
			symlink(to, &findings).expect("it is made");
			let all = Reader::default()
				.look(from_ref(&out))
				.expect("there is one");
			assert_eq!(all.len(), 1);
			let why = all[0].written.as_ref().expect_err("it is none");
			assert_eq!(why, "findings.jsonl is not a plain file");
		}
	}

	/// What a reviewer says last is shown at the next look, and a damaged word
	/// of it does not hide what was found.
	#[test]
	fn word_of_the_whole_is_a_change() {
		let folder = tempfile::tempdir().expect("a folder can be made");
		put(folder.path(), "20260101T000000Z-aaa", "");
		let mut reader = Reader::default();
		reader
			.look(&[folder.path().to_owned()])
			.expect("there is one");
		let run = folder.path().join("20260101T000000Z-aaa");
		for name in ["not_checked.jsonl", "conclusions.jsonl"] {
			fs::write(run.join(name), "{}\n").expect("written");
			let all = reader
				.look(&[folder.path().to_owned()])
				.expect("it changed");
			let written = all[0].written.as_ref().expect("the rest reads");
			let is_told = match name {
				"not_checked.jsonl" => written.gaps.is_err(),
				_ => written.conclusions.is_err(),
			};
			assert!(is_told, "{name}");
		}
	}

	/// Reviewers of code may read for long and only say what they read.
	#[test]
	fn word_of_what_was_read_is_a_change() {
		let folder = tempfile::tempdir().expect("a folder can be made");
		put(folder.path(), "20260101T000000Z-aaa", "");
		let mut reader = Reader::default();
		reader
			.look(&[folder.path().to_owned()])
			.expect("there is one");
		let run = folder.path().join("20260101T000000Z-aaa");
		// So does what is said of an earlier finding.
		fs::write(run.join("rechecks.jsonl"), "{}\n").expect("written");
		assert!(reader.look(&[folder.path().to_owned()]).is_some());
		fs::write(run.join("coverage.jsonl"), "{}\n").expect("written");
		assert!(reader.look(&[folder.path().to_owned()]).is_some());
	}

	/// Only one that nobody can be at work on is offered to be ended.
	#[test]
	fn a_review_has_stopped_when_nothing_changes_for_long() {
		let id = "20260101T000000Z-aaa";
		let running = made::with(made::review(id, Vec::new()), |facts| {
			facts.state = "running".to_owned();
		});
		let at = running.changed.expect("it says when");
		assert_eq!(running.stopped_for(at + QUIET / 2), None);
		assert_eq!(running.stopped_for(at + QUIET), Some(QUIET));
		let over = made::review(id, Vec::new());
		assert_eq!(over.stopped_for(at + QUIET * 9), None);
		// Of a build in a copy and of trials nothing shows in the run's folder.
		let building = made::with(running, |facts| {
			let exact = json!({
				"run_id": "r", "variant": "generic", "review": "blind",
				"mode": "base", "scope": "s", "base_commit": "",
				"reviewer_model": "opus", "goal_source": "none",
				"state": "running",
				"exact": {"kind": "staged", "base": "a", "tree": "b"},
			});
			let read = crate::run::facts(&exact.to_string());
			facts.exact = read.expect("it is read").exact;
		});
		assert_eq!(building.stopped_for(at + QUIET * 4), None);
		assert!(building.stopped_for(at + QUIET * 5).is_some());
	}
}
