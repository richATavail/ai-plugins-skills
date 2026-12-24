//! The job by which the plugin of a chat takes a review, run as the plugin
//! does.

mod common;

use std::{fs, path::Path};

use common::{git, job};
use serde_json::json;

/// A chat asks from a folder within the project, and gets only what is its own.
#[test]
fn a_chat_takes_its_review_by_the_job() {
	let held = tempfile::tempdir().expect("a folder can be made");
	let home = held.path().join("home");
	let whole = held.path().canonicalize().expect("it is there");
	// As the program writes it, on Windows too.
	let whole = whole
		.to_string_lossy()
		.replace(r"\\?\", "")
		.replace('\\', "/");
	let root = Path::new(&whole).join("app");
	fs::create_dir_all(root.join("src")).expect("it is made");
	git(&root, &["init", "-q"]);
	let folder = home.join(".claude/adversarial-review/handoff");
	let meet = |id: &str| {
		let chat = json!({
			"id": id, "app": "Zed", "name": "Hello", "is_busy": true,
		});
		let given = json!({"cwd": root.join("src"), "chat": chat});
		job(&home, ["plugin", "meet"], &given)
	};
	assert_eq!(meet("one"), Ok(json!({"review": null})));
	fs::create_dir_all(&folder).expect("it is made");
	let call = || {
		let call = json!({"root": format!("{whole}/app")}).to_string();
		fs::write(folder.join("call-1.json"), call).expect("it is written");
	};
	call();
	let what = json!({"scope": "branch", "base": "main"});
	let asked =
		json!({"root": format!("{whole}/app"), "what": what, "deep": false});
	fs::write(folder.join("give-one-1.json"), asked.to_string())
		.expect("it is written");
	assert_eq!(meet("two"), Ok(json!({"review": null})));
	assert_eq!(meet("one"), Ok(json!({"review": asked})));
	// A busy computer may have taken longer than a call counts.
	call();
	assert_eq!(meet("one"), Ok(json!({"review": null})));
	let answer = fs::read_to_string(folder.join("chat-one.json"));
	let answer: serde_json::Value =
		serde_json::from_str(&answer.expect("it answered")).expect("JSON");
	assert_eq!(answer["chat"]["is_busy"], true);
	assert!(meet("../x").is_err());
}
