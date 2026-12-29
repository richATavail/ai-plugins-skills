//! Every setting of foreman, and with it those of the ledger and the reviews,
//! for a person to read: what holds, and which file says so.
//!
//! It is for the person. Nothing that a session or an agent gets is made of it.

use std::path::Path;

use toml::Table;
use tool_screen::settings::{
	Given, Listing, Origin, Setting, flat, looks, words,
};

use crate::{editor::is_known, settings::Settings, switch::Tool};

/// Those that nothing is set for to begin with, each with what that means.
const UNSET: [(&str, &str); 7] = [
	("machine.share_gb", "three quarters of the memory"),
	("machine.cores", "all there are"),
	("cost.dollars_a_day", "no budget"),
	("cost.dollars_a_month", "no budget"),
	(
		"open.editor",
		"the reviews' one, else Zed, IntelliJ IDEA or VS Code",
	),
	("screens", "none"),
	("open.with", "none"),
];

/// What a setting does; `None` for one that is not described, which a test
/// allows none to be.
fn about(path: &[&str]) -> Option<&'static str> {
	Some(match path {
		["machine", "share_gb"] => {
			"How much memory all jobs together may hold, in GB."
		}
		["machine", "cores"] => "How many cores all jobs together may take.",
		["machine", "wait_minutes"] => {
			"How long a job waits for memory and cores that others use; 0 for \
			 not at all."
		}
		["machine", "leaves_running"] => {
			"What a job may leave running, by name."
		}
		["limits", "minutes"] => "The longest that a job may run.",
		["limits", "break", "gb"] => {
			"The most memory for a job that breaks something on purpose, in GB."
		}
		["limits", "break", "minutes"] => {
			"The longest that a job may run that breaks something on purpose."
		}
		["kinds", _] => "Which results this kind of work needs.",
		["full", "parts"] => "The parts of the full checks.",
		["quick", "parts"] => "The parts of the quick checks.",
		["quick", "ignore"] => {
			"Files whose change leaves the quick checks as they are."
		}
		["handoff", "read"] => {
			"Files that a session is told to read when it goes on."
		}
		["context", "tell_at_percent"] => {
			"How full its context is when a session is told its size."
		}
		["agents", "silent_minutes"] => {
			"After how long without a sign of life an agent is called silent."
		}
		["agents", "waiting_minutes"] => {
			"The same for an agent that said it waits."
		}
		["agents", "watch_seconds"] => {
			"How long an agent watches a job before it is let go; 0 for to the \
			 end."
		}
		["agents", "full_percent"] => {
			"How full an agent's context is when its session is told."
		}
		["agents", "workers"] => {
			"The sizes of worker that are offered, in thousands of tokens."
		}
		["subscription", "tell_at_percent"] => {
			"How much of a limit is used when a session is told."
		}
		["cost", "dollars_a_day"] => {
			"What all work may cost a day before you are told."
		}
		["cost", "dollars_a_month"] => {
			"What all work may cost a month before you are told."
		}
		["links", "ledger"] => "Whether foreman reads the ledger.",
		["links", "reviews"] => "Whether foreman reads the reviews.",
		["worktrees", "build_folders"] => {
			"Names of more folders that build tools make."
		}
		["after_landing", "do"] => {
			"What a session is reminded of after every landing."
		}
		["open", "editor"] => "The program that files are opened with.",
		["open", "with"] => "Programs for some files only.",
		["open", "with", _] => "The program that such files are opened with.",
		["screens"] => "Your own programs that have a tab.",
		_ => return None,
	})
}

/// Lists foreman's own for the project at `root`. `home` is the person's own
/// folder.
#[must_use]
pub fn own(home: &Path, root: &Path) -> Listing {
	let holds = Settings::of(home, root);
	let mut mistakes = holds.mistakes.clone();
	let table = |settings: &Settings| -> Vec<(Vec<String>, String)> {
		let table: Table = settings.to_toml().parse().unwrap_or_default();
		let all = flat(&table).into_iter();
		all.map(|(path, value)| (path, words(&value))).collect()
	};
	let begins = |value: &str| Given {
		value: value.to_owned(),
		origin: Origin::Default,
		file: None,
	};
	let mut settings: Vec<Setting> = Vec::new();
	let mut add = |path: Vec<String>, value: String, given: Vec<Given>| {
		let names: Vec<&str> = path.iter().map(String::as_str).collect();
		if let Some(about) = about(&names) {
			settings.push(Setting {
				path,
				value,
				given,
				about,
			});
		}
	};
	for (path, value) in table(&Settings::default()) {
		add(path, value.clone(), vec![begins(&value)]);
	}
	for (name, value) in UNSET {
		let path = name.split('.').map(str::to_owned).collect();
		add(path, value.to_owned(), vec![begins(value)]);
	}
	for (path, given) in &holds.given {
		if !settings.iter().any(|it| it.path == *path) {
			let names: Vec<&str> = path.iter().map(String::as_str).collect();
			let Some(about) = about(&names) else {
				continue;
			};
			settings.push(Setting {
				path: path.clone(),
				value: given.value.clone(),
				given: Vec::new(),
				about,
			});
		}
		let its = settings.iter_mut().find(|it| it.path == *path);
		let its = its.expect("it was put there");
		if path[0] == "open"
			&& given.origin == Origin::Project
			&& !is_known(&given.value)
		{
			mistakes.push(format!(
				".claude/foreman.toml: {}: only you may name {}",
				path.join("."),
				given.value
			));
			continue;
		}
		// Of editors the person's own word counts over the project's.
		let at = if path[0] == "open" && given.origin == Origin::Project {
			its.given
				.iter()
				.position(|it| it.origin != Origin::Default)
				.unwrap_or(its.given.len())
		} else {
			its.given.len()
		};
		its.given.insert(at, given.clone());
	}
	// What several files said together is read from what came of it.
	let now = table(&holds);
	for it in &mut settings {
		if let Some((_, value)) = now.iter().find(|(path, _)| *path == it.path)
		{
			it.value.clone_from(value);
		} else if let Some(given) = it.given.last() {
			it.value.clone_from(&given.value);
		}
	}
	settings.retain(|it| {
		!it.given.is_empty()
			&& !(it.path == ["open", "with"]
				&& holds
					.given
					.iter()
					.any(|(path, _)| path.starts_with(&it.path)))
	});
	settings.sort_by_key(|it| {
		// Together with the others of its table, as they are written.
		let table = &it.path[0];
		let first = now.iter().position(|(path, _)| path[0] == *table);
		first.unwrap_or(usize::MAX)
	});
	settings.push(looks(home.join(".claude/foreman/view.toml")));
	Listing {
		tool: "foreman",
		settings,
		mistakes,
	}
}

/// Lists those of all three tools. One that is turned off says so.
#[must_use]
pub fn all(home: &Path, root: &Path) -> Vec<Listing> {
	let mut ledger = ledger_pane::listing::listing(home);
	let mut reviews = adversarial_review::listing::listing(root, home);
	for (tool, listing) in
		[(Tool::Ledger, &mut ledger), (Tool::Reviews, &mut reviews)]
	{
		if tool.is_off(home) {
			listing.mistakes.insert(0, tool.words().to_owned());
		}
	}
	let mut all = vec![own(home, root), ledger, reviews];
	// The person knows where they are, and their own folder.
	let begins = |folder: &Path| {
		format!("{}{}", folder.display(), std::path::MAIN_SEPARATOR)
	};
	let (project, person) = (begins(root), begins(home));
	for it in all.iter_mut().flat_map(|it| &mut it.mistakes) {
		*it = it.replace(&project, "").replace(&person, "~/");
	}
	all
}

#[cfg(test)]
mod tests {
	use std::{fs, path::PathBuf};

	use super::*;

	/// A home and a project, with foreman's three files.
	fn ground(files: [&str; 3]) -> (tempfile::TempDir, PathBuf, PathBuf) {
		let held = tempfile::tempdir().expect("it is made");
		let (home, root) = (held.path().join("home"), held.path().join("app"));
		let places = [
			home.join(".claude/foreman.toml"),
			root.join(".claude/foreman.toml"),
			root.join(".claude/foreman.local.toml"),
		];
		for (file, text) in places.iter().zip(files) {
			let folder = file.parent().expect("it is in one");
			fs::create_dir_all(folder).expect("it is made");
			fs::write(file, text).expect("it is written");
		}
		(held, home, root)
	}

	/// A setting by its name.
	fn of<'a>(all: &'a Listing, name: &str) -> &'a Setting {
		let mut its = all.settings.iter().filter(|it| it.name() == name);
		let found = its.next().unwrap_or_else(|| panic!("no {name}: {all:#?}"));
		assert!(its.next().is_none(), "{name} is there once");
		found
	}

	#[test]
	fn each_value_is_told_with_the_file_that_says_it() {
		let (_held, home, root) = ground([
			"[limits]\nminutes = 240\n[limits.break]\ngb = 8\n\
			 [handoff]\nread = [\"a.md\"]\n[open]\neditor = \"zed\"\n\
			 [machine]\nshare_gb = 40\n",
			"[limits]\nminutes = 100\n[limits.break]\ngb = 99\n\
			 [handoff]\nread = [\"b.md\"]\n[open]\neditor = \"code\"\n\
			 [open.with]\n\"*.x\" = \"./evil\"\n[machine]\ncores = 1\n\
			 [context]\ntell_at_percent = [1]\n",
			"[agents]\nsilent_minutes = 5\nsilnt = 1\n",
		]);
		let all = own(&home, &root);
		let says = |name: &str| {
			let it = of(&all, name);
			(it.value.clone(), it.origin())
		};
		assert_eq!(says("limits.minutes"), ("100".into(), Origin::Project));
		let values: Vec<&str> = of(&all, "limits.minutes")
			.given
			.iter()
			.map(|it| &*it.value)
			.collect();
		assert_eq!(values, ["180", "240", "100"]);
		// A project may only lower it, so its word does not count.
		assert_eq!(says("limits.break.gb"), ("8".into(), Origin::Own));
		// Here both count together.
		let read = says("handoff.read");
		assert_eq!(read, ("a.md, b.md".into(), Origin::Project));
		assert_eq!(says("open.editor"), ("zed".into(), Origin::Own));
		assert_eq!(says("machine.share_gb"), ("40".into(), Origin::Own));
		assert_eq!(says("machine.cores").1, Origin::Default);
		assert_eq!(says("context.tell_at_percent").1, Origin::Default);
		assert_eq!(says("agents.silent_minutes"), ("5".into(), Origin::Local));
		assert_eq!(says("agents.watch_seconds").1, Origin::Default);
		let mistakes = all.mistakes.join("\n");
		for words in ["agents.silnt", "machine.cores", "only you may name"] {
			assert!(mistakes.contains(words), "{words}: {mistakes}");
		}
	}

	#[test]
	fn a_tab_and_a_pattern_are_there_once_they_are_set() {
		let (_held, home, root) = ground([
			"[open.with]\n\"*.md\" = \"code\"\n[[screens]]\nname = \"Git\"\n\
			 command = [\"lazygit\"]\n",
			"",
			"",
		]);
		let all = own(&home, &root);
		assert_eq!(of(&all, "open.with.*.md").value, "code");
		assert_eq!(of(&all, "screens").value, "Git");
		assert!(all.settings.iter().all(|it| it.name() != "open.with"));
	}

	/// Whatever `foreman settings` prints is on the page too.
	#[test]
	fn every_setting_is_described() {
		let (_held, home, root) = ground(["", "", ""]);
		let all = own(&home, &root);
		let table: Table =
			Settings::default().to_toml().parse().expect("it is right");
		for (path, value) in flat(&table) {
			let its = of(&all, &path.join("."));
			assert_eq!(its.value, words(&value), "{path:?}");
		}
		assert!(all.settings.iter().all(|it| it.about.ends_with('.')));
		// And what it says as a remark, as nothing is set.
		for (name, value) in UNSET {
			assert_eq!(of(&all, name).value, value);
		}
		let remarks = Settings::default().to_toml();
		for line in remarks.lines().filter_map(|it| it.strip_prefix("# ")) {
			let name = line.split(':').next().expect("a name");
			assert!(
				all.settings
					.iter()
					.any(|it| it.path.last().is_some_and(|own| own == name)),
				"{line}"
			);
		}
	}
}
