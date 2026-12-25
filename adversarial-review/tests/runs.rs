//! Runs, held to what the Python script did with the same ones.

mod common;

use std::{
	collections::BTreeMap,
	fs,
	path::{Path, PathBuf},
	time::{Duration, SystemTime, UNIX_EPOCH},
};

use adversarial_review::{
	run::{Finding, Run, STATUSES},
	runs::{self, FOLDER, Settlement, Settling},
};
use common::{bytes, cases, must_name, put};
use serde_json::{Value, json};

/// The time the cases were made at: 2026-01-11, midnight in UTC.
fn now() -> SystemTime {
	UNIX_EPOCH + Duration::from_secs(1_768_089_600)
}

/// What an agent says became of a finding.
fn by_agent() -> Settlement<'static> {
	Settlement {
		status: "fixed",
		resolution: Some("by an agent"),
		..Settlement::default()
	}
}

/// Does one step of a case, and gives what it gave.
fn act(out: &Path, step: &[Value]) -> Result<Value, String> {
	let text = |at: usize| step[at].as_str().expect("a text");
	if text(0) == "list" {
		let row = |run: runs::Summary| {
			let counts: serde_json::Map<String, Value> = STATUSES
				.iter()
				.zip(run.counts)
				.filter(|(_, count)| *count > 0)
				.map(|(status, count)| ((*status).to_owned(), count.into()))
				.collect();
			json!([run.id, run.status, run.review, counts])
		};
		return Ok(runs::list(out, now()).into_iter().map(row).collect());
	}
	let run = out.join(text(1));
	match text(0) {
		"set" => {
			let ids: Vec<String> =
				serde_json::from_value(step[2].clone()).expect("IDs");
			let given = Settlement {
				status: text(3),
				resolution: step[4].as_str(),
				..Settlement::default()
			};
			runs::set(&run, &ids, given)
		}
		"verdicts" => {
			let given = step[2].as_array().expect("a list");
			let given: Vec<_> = given
				.iter()
				.map(|one| one.as_object().expect("an object").clone())
				.collect();
			runs::apply_verdicts(&run, &given)
		}
		"close" => runs::close(&run, text(2), text(3), now()),
		"reopen" => runs::reopen(&run),
		"delete" => runs::delete(&run, out),
		other => panic!("no step does {other}"),
	}
	.map(|()| Value::Null)
}

/// Every file beneath a folder by its path, but the reports, and what a run is
/// held by, which Python had no need of.
fn files(out: &Path) -> BTreeMap<String, Vec<u8>> {
	let mut found = BTreeMap::new();
	let mut waiting = vec![out.to_owned()];
	while let Some(folder) = waiting.pop() {
		for entry in fs::read_dir(folder).expect("it reads") {
			let path = entry.expect("it reads").path();
			if path.is_dir() {
				waiting.push(path);
			} else if !path.ends_with("report.html") && !path.ends_with("lock")
			{
				let name = path.strip_prefix(out).expect("it is within");
				let name = name.to_string_lossy().replace('\\', "/");
				found.insert(name, fs::read(&path).expect("it reads"));
			}
		}
	}
	found
}

/// What each step gives or refuses, and what the files hold at the end, to
/// the byte: the older plugin reads them too.
#[test]
fn runs_go_as_they_did_with_python() {
	for case in cases("runs.json") {
		let name = &case["case"];
		let folder = tempfile::tempdir().expect("a folder can be made");
		let out = folder.path().join(FOLDER);
		put(&out, case["start"].as_object().expect("files"));
		for step in case["steps"].as_array().expect("steps") {
			let before = files(&out);
			let done = act(&out, step["do"].as_array().expect("a step"));
			let step_of = format!("{name}: {}", step["do"]);
			match (done, step["refused"].as_str()) {
				(Ok(given), None) => {
					// Python's own order of counts is by name.
					assert_eq!(given, step["gives"], "{step_of}");
				}
				(Err(why), Some(refused)) => {
					for word in must_name(refused) {
						assert!(why.contains(&word), "{step_of}: {why}");
					}
					assert_eq!(files(&out), before, "{step_of}");
				}
				(done, refused) => {
					panic!("{step_of}: {done:?} for {refused:?}")
				}
			}
		}
		let end: BTreeMap<String, Vec<u8>> = case["end"]
			.as_object()
			.expect("files")
			.iter()
			.map(|(name, held)| (name.clone(), bytes(held)))
			.collect();
		let found = files(&out);
		let text = |files: &BTreeMap<String, Vec<u8>>| {
			files
				.iter()
				.map(|(name, held)| {
					(name.clone(), String::from_utf8_lossy(held).into_owned())
				})
				.collect::<Vec<_>>()
		};
		assert_eq!(text(&found), text(&end), "{name}");
	}
}

/// A person has the report in hand, or a path from the conversation.
#[test]
fn a_run_is_found_by_whatever_names_it() {
	let folder = tempfile::tempdir().expect("a folder can be made");
	let out = folder.path().join(FOLDER);
	let run = out.join("20260101T000000Z-aaa");
	fs::create_dir_all(&run).expect("the folder can be made");
	for name in ["run.json", "report.html", "findings.jsonl"] {
		fs::write(run.join(name), "{}").expect("it is written");
	}
	let whole = |path: PathBuf| path.to_string_lossy().into_owned();
	for given in [
		whole(run.clone()),
		whole(run.join("report.html")),
		whole(run.join("findings.jsonl")),
		"20260101T000000Z-aaa".to_owned(),
		format!("{FOLDER}/20260101T000000Z-aaa"),
	] {
		let found = runs::find(&given, folder.path(), &out);
		assert_eq!(found, Ok(run.clone()), "{given}");
	}
	for given in ["", "20260102T000000Z-bbb", ".."] {
		assert!(runs::find(given, folder.path(), &out).is_err(), "{given}");
	}
}

/// Nothing outside the project's own runs is ever deleted.
#[test]
fn only_a_run_of_the_project_is_deleted() {
	let folder = tempfile::tempdir().expect("a folder can be made");
	let out = folder.path().join(FOLDER);
	let closed = r#"{"closed": {}}"#;
	for name in ["elsewhere", ".adversarial-review/one/within"] {
		let path = folder.path().join(name);
		fs::create_dir_all(&path).expect("the folder can be made");
		fs::write(path.join("run.json"), closed).expect("it is written");
		assert!(runs::delete(&path, &out).is_err(), "{name}");
		assert!(path.join("run.json").is_file(), "{name}");
	}
	let round_about = out.join("one/../../elsewhere");
	assert!(runs::delete(&round_about, &out).is_err());
	#[cfg(unix)]
	{
		let link = out.join("link");
		std::os::unix::fs::symlink(folder.path().join("elsewhere"), &link)
			.expect("a link can be made");
		assert!(runs::delete(&link, &out).is_err());
	}
	assert!(folder.path().join("elsewhere/run.json").is_file());
}

/// Makes a run with one finding, and gives its folder.
fn one_finding(folder: &Path, state: &str) -> PathBuf {
	let run = folder.join(FOLDER).join("20260101T000000Z-aaa");
	fs::create_dir_all(&run).expect("the folder can be made");
	let facts = json!({
		"run_id": "20260101T000000Z-aaa", "variant": "generic",
		"review": "blind", "mode": "base", "scope": "the branch",
		"base_commit": "", "reviewer_model": "m", "goal_source": "none",
		"goal": "", "state": state,
	});
	let finding = json!({
		"id": "F1", "severity": "high", "dimension": "tests",
		"file": "a.rs", "line": 1, "summary": "It breaks",
		"failure_scenario": "x", "verdict": "confirmed", "status": "open",
	});
	for (name, text) in [
		("run.json", format!("{facts}\n")),
		("findings.jsonl", format!("{finding}\n")),
		("checks.jsonl", String::new()),
	] {
		fs::write(run.join(name), text).expect("it is written");
	}
	run
}

/// The finding of such a run as it is now.
fn finding_of(run: &Path) -> Finding {
	let (_, mut findings) = Run::standing(run).expect("it reads");
	findings.remove(0)
}

/// Somebody may settle it while the person still writes about it, and what
/// they were told then is not what they answer.
#[test]
fn a_finding_is_settled_only_as_it_was_read() {
	let folder = tempfile::tempdir().expect("a folder can be made");
	let run = one_finding(folder.path(), "complete");
	let seen = finding_of(&run);
	runs::set(&run, &["F1".into()], by_agent()).expect("it is set");
	let done = runs::settle_as_read(&run, &seen, "invalid", Some("no"));
	assert_eq!(done, Ok(Settling::Changed));
	assert_eq!(finding_of(&run).resolution, "by an agent");

	let seen = finding_of(&run);
	let done = runs::settle_as_read(&run, &seen, "deferred", Some("#218"));
	assert_eq!(done, Ok(Settling::Done));
	let now = finding_of(&run);
	assert_eq!((&*now.status, &*now.resolution), ("deferred", "#218"));
	let page = fs::read_to_string(run.join("report.html")).expect("it reads");
	assert!(page.contains("#218"));

	let mut gone = finding_of(&run);
	gone.id = "F9".into();
	let done = runs::settle_as_read(&run, &gone, "fixed", None);
	assert_eq!(done, Ok(Settling::Changed));
}

/// Its chat was closed, and nobody else would ever say that it is over. One
/// that still writes must not be ended under its reviewers.
#[test]
fn a_run_that_stopped_can_be_ended() {
	let folder = tempfile::tempdir().expect("a folder can be made");
	let run = one_finding(folder.path(), "running");
	let quiet = Duration::from_secs(600);
	let later = |seconds| SystemTime::now() + Duration::from_secs(seconds);
	assert_eq!(runs::end_stopped(&run, quiet, later(500)), Ok(false));
	let state = || Run::standing(&run).expect("it reads").0.state;
	assert_eq!(state(), "running");
	assert_eq!(runs::end_stopped(&run, quiet, later(700)), Ok(true));
	assert_eq!(state(), "failed");
	assert_eq!(finding_of(&run).status, "open");
	assert!(runs::end_stopped(&run, quiet, later(700)).is_err());
}

/// What a report cannot be made of is no reason to tell the person that their
/// decision was not saved.
#[test]
fn a_decision_counts_without_a_report() {
	let folder = tempfile::tempdir().expect("a folder can be made");
	let run = one_finding(folder.path(), "complete");
	fs::write(run.join("checks.jsonl"), "{}\n").expect("it is written");
	let done = runs::settle_as_read(&run, &finding_of(&run), "fixed", None);
	assert!(matches!(done, Ok(Settling::Unreported(_))), "{done:?}");
	assert_eq!(finding_of(&run).status, "fixed");
}

/// A reviewer was killed in the middle of a line. What it had found before can
/// still be decided on.
#[test]
fn a_line_cut_off_does_not_stand_in_the_way_once_a_run_is_over() {
	for state in ["running", "failed"] {
		let folder = tempfile::tempdir().expect("a folder can be made");
		let run = one_finding(folder.path(), state);
		let path = run.join("findings.jsonl");
		let whole = fs::read_to_string(&path).expect("it reads");
		fs::write(&path, format!("{whole}{{\"id\": \"F2")).expect("written");
		if state == "running" {
			let later = SystemTime::now() + Duration::from_secs(700);
			let quiet = Duration::from_secs(600);
			assert_eq!(runs::end_stopped(&run, quiet, later), Ok(true));
		}
		let seen = finding_of(&run);
		let done = runs::settle_as_read(&run, &seen, "fixed", None);
		assert_eq!(done, Ok(Settling::Done), "{state}");
	}
}
