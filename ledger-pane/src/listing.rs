//! Every setting of the ledger for a person to read: what holds, and which file
//! says so.
//!
//! Its three options are Claude Code's to keep, for whatever plugin has some.
//! Only those of this one are looked at there.

use std::{
	fs,
	path::{Path, PathBuf},
};

use serde_json::Value;
use tool_screen::settings::{
	Given, Goes, Listing, Origin, Setting,
	change::{Form, IN_ITS_FILE},
	looks,
};

/// Where Claude Code keeps what a person set, from their folder on.
const OPTIONS: &str = ".claude/settings.json";

/// The usual file of the trackers, from the person's folder on.
const TRACKERS: &str = ".claude/ledger-pane/trackers.json";

/// Each option with what holds where nobody set it, and what it does.
const ABOUT: [(&str, &str, &str); 3] = [
	(
		"retention_days",
		"30",
		"How many days a settled item is kept; /plugin changes it.",
	),
	(
		"background",
		"opaque",
		"Whether the pane covers what is behind it; /plugin changes it.",
	),
	(
		"trackers_file",
		"~/.claude/ledger-pane/trackers.json",
		"The file that says how a ticket's tracker is asked; /plugin changes it.",
	),
];

/// Reads a file of JSON; nothing where there is none. One that is not right is
/// told among the mistakes.
fn read(file: &Path, mistakes: &mut Vec<String>) -> Value {
	let Ok(text) = fs::read_to_string(file) else {
		return Value::Null;
	};
	serde_json::from_str(&text).unwrap_or_else(|why| {
		mistakes.push(format!("{}: {why}", file.display()));
		Value::Null
	})
}

/// Lists them. `home` is the person's own folder.
#[must_use]
pub fn listing(home: &Path) -> Listing {
	let mut mistakes = Vec::new();
	let file = home.join(OPTIONS);
	let all = read(&file, &mut mistakes);
	// It is named with where it was installed from.
	let own = all["pluginConfigs"].as_object().and_then(|all| {
		all.iter()
			.find(|(name, _)| name.split('@').next() == Some("ledger-pane"))
			.map(|(_, it)| it["options"].clone())
	});
	let own = own.unwrap_or_default();
	let set = |name: &str| match &own[name] {
		Value::Null => None,
		Value::String(text) if text.is_empty() => None,
		Value::String(text) => Some(text.clone()),
		other => Some(other.to_string()),
	};
	let by_person = |value: String, file: PathBuf| Given {
		typed: value.clone(),
		value,
		origin: Origin::Own,
		file: Some(file),
	};
	let setting = |path: &[&str], given: Vec<Given>, about, how| Setting {
		// The trackers name programs, and the options are Claude Code's.
		goes: if path == ["trackers"] {
			Goes::PROGRAM
		} else {
			Goes::Stays("Claude Code keeps it")
		},
		path: path.iter().map(|&it| it.to_owned()).collect(),
		value: given.last().map(|it| it.value.clone()).unwrap_or_default(),
		given,
		about,
		form: Form::Elsewhere(how),
	};
	let mut settings: Vec<Setting> = ABOUT
		.iter()
		.map(|&(name, value, about)| {
			let mut given = vec![Given::unset(value)];
			given.extend(set(name).map(|it| by_person(it, file.clone())));
			let how = "Claude Code keeps this one: type /plugin there to change \
			           it.";
			setting(&["options", name], given, about, how)
		})
		.collect();
	let trackers =
		set("trackers_file").map_or_else(|| home.join(TRACKERS), PathBuf::from);
	let named = read(&trackers, &mut mistakes);
	let names: Vec<&str> = named
		.as_object()
		.map(|all| all.keys().map(String::as_str).collect())
		.unwrap_or_default();
	let mut given = vec![Given::unset("bd alone")];
	if !names.is_empty() {
		given.push(by_person(names.join(", "), trackers));
	}
	settings.push(setting(
		&["trackers"],
		given,
		"The trackers that are asked how a ticket stands, and what it says.",
		IN_ITS_FILE,
	));
	settings.push(looks(home.join(".claude/ledger-pane/view.toml")));
	Listing {
		tool: "Ledger",
		settings,
		mistakes,
		broken: None,
		files: Vec::new(),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The options here and those that the plugin has must be the same.
	#[test]
	fn the_options_are_those_of_the_plugin() {
		let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join(
			"../plugins/claude-code/ledger-pane/.claude-plugin/plugin.json",
		);
		let text = fs::read_to_string(manifest).expect("it is there");
		let manifest: Value = serde_json::from_str(&text).expect("it is JSON");
		let options = manifest["userConfig"].as_object().expect("it has some");
		assert_eq!(options.len(), ABOUT.len());
		for (name, value, _) in ABOUT {
			let its = &options[name]["default"];
			if !its.is_null() {
				assert_eq!(its.to_string().trim_matches('"'), value, "{name}");
			}
		}
	}

	#[test]
	fn what_the_person_set_is_told_with_its_file() {
		let held = tempfile::tempdir().expect("it is made");
		let folder = held.path().join(".claude/ledger-pane");
		fs::create_dir_all(&folder).expect("it is made");
		let find = |all: &Listing, name: &str| -> Setting {
			let found = all.settings.iter().find(|it| it.name() == name);
			found.unwrap_or_else(|| panic!("no {name}")).clone()
		};
		let all = listing(held.path());
		assert!(all.settings.iter().all(|it| it.origin() == Origin::Default));
		assert!(all.mistakes.is_empty());

		let options = r#"{"env": {"TOKEN": "secret"}, "pluginConfigs": {
			"other@x": {"options": {"background": "wrong"}},
			"ledger-pane@y": {"options": {"retention_days": 90}}}}"#;
		let file = held.path().join(OPTIONS);
		fs::write(&file, options).expect("it is written");
		fs::write(folder.join("trackers.json"), r#"{"github": {}}"#)
			.expect("it is written");
		let all = listing(held.path());
		let days = find(&all, "options.retention_days");
		assert_eq!((&*days.value, days.file()), ("90", Some(&*file)));
		assert_eq!(find(&all, "options.background").value, "opaque");
		assert_eq!(find(&all, "trackers").value, "github");
		// Nothing else of that file is told.
		assert!(!format!("{all:?}").contains("secret"));

		fs::write(folder.join("trackers.json"), "{").expect("it is written");
		assert!(listing(held.path()).mistakes[0].contains("trackers.json"));
	}
}
