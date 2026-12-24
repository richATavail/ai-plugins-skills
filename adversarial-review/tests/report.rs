//! The report, held to what the Python script made of the same files.

mod common;

use std::fs;

use adversarial_review::{report, run::Run};
use common::{cases, must_name, put, repository};

/// To the byte: a person may keep a report, and the plugin makes it again.
#[test]
fn every_report_is_the_one_python_made() {
	let template = include_str!("../src/report-template.html");
	let (head, _) = template.split_once("<main>").expect("it has a main part");
	let title = "Adversarial review 20260101T000000Z-abc1234";
	let head = head.replace("{{TITLE}}", title);
	for case in cases("reports.json") {
		let name = &case["case"];
		let folder = tempfile::tempdir().expect("a folder can be made");
		put(folder.path(), case["files"].as_object().expect("files"));
		let made = Run::read(folder.path()).map(|run| report::page(&run));
		match (made, case["refused"].as_str()) {
			(Ok(page), None) => {
				let body = page.strip_prefix(&head).expect("the head is as is");
				assert_eq!(body, case["gives"], "{name}");
			}
			(Err(why), Some(refused)) => {
				for word in must_name(refused) {
					assert!(why.contains(&word), "{name}: {why} | {refused}");
				}
			}
			(made, refused) => panic!("{name}: {made:?} for {refused:?}"),
		}
	}
}

/// The program carries copies of what the skill has, and neither may change
/// without the other.
#[test]
fn what_is_built_in_is_the_skills() {
	let skill = repository().join(
		"plugins/claude-code/adversarial-review/skills/adversarial-review",
	);
	for (name, built_in) in [
		(
			"report-template.html",
			include_str!("../src/report-template.html"),
		),
		("config.toml", include_str!("../src/config.toml")),
	] {
		let skills = fs::read_to_string(skill.join(name)).expect(name);
		// Git may write them otherwise on Windows, but not those here.
		assert!(skills.replace("\r\n", "\n") == built_in, "{name}");
	}
}
