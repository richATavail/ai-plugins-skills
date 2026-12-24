//! Runs, held to what the Python script did with the same ones.

mod common;

use std::{
	collections::BTreeMap,
	fs,
	path::{Path, PathBuf},
	time::{Duration, SystemTime, UNIX_EPOCH},
};

use adversarial_review::{
	run::STATUSES,
	runs::{self, FOLDER},
};
use common::{bytes, cases, must_name, put};
use serde_json::{Value, json};

/// The time the cases were made at: 2026-01-11, midnight in UTC.
fn now() -> SystemTime {
	UNIX_EPOCH + Duration::from_secs(1_768_089_600)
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
			runs::set(&run, &ids, text(3), step[4].as_str())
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
