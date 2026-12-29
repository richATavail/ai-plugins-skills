//! Every setting of the reviews for a person to read: what holds in a project,
//! and which file says so.

use std::path::{Path, PathBuf};

use tool_screen::settings::{
	Given, Goes, Listing, Origin, Setting,
	change::{Form, IN_ITS_FILE},
	flat, looks,
};

use crate::{
	config::{self, Layer},
	settings::{Settings, form, is_known},
};

/// Those that nothing is set for to begin with, each with what that means.
const UNSET: [(&str, &str); 8] = [
	("agents.may_start", "false"),
	("agents.projects", "any"),
	("agents.models", "only the default"),
	("agents.efforts", "only the default"),
	("agents.may_give_checks", "false"),
	("pane.editor", "Zed, else IntelliJ IDEA, else VS Code"),
	("programs", "none"),
	("building", "none"),
];

/// What a setting does; `None` for one that is not described, which a test
/// allows none to be.
fn about(path: &[&str]) -> Option<&'static str> {
	Some(match path {
		["models", _, "agent_model"] => {
			"The model that this name stands for, as Claude Code knows it."
		}
		["models", _, "label"] => "What the model is called where you choose.",
		["models", _, "note"] => "What is said of the model where you choose.",
		["defaults", "ask"] => {
			"Whether you are asked how to review, or the defaults are taken."
		}
		["defaults", "scope"] => {
			"What is reviewed: the branch, what is uncommitted, or a unit."
		}
		["defaults", "reviewer_model"] => "The model that reviews.",
		["defaults", "reviewer_effort"] => "How hard the reviewer thinks.",
		["defaults", "verifier_model"] => {
			"The model that checks the findings of a deep review."
		}
		["defaults", "verifier_effort"] => {
			"How hard the one thinks that checks those findings."
		}
		["profiles", _, "model"] => "The model of this profile.",
		["profiles", _, "effort"] => "How hard its reviewer thinks.",
		["profiles", _, "checklist"] => "What its reviewer checks.",
		["profiles", _, "documents"] => "What its reviewer reads besides.",
		["checklists", _, _] => "A thing to check, of a checklist of yours.",
		["runs", "place"] => {
			"Where reviews are kept: in each worktree, or all in the main \
			 checkout."
		}
		["agents", "may_start"] => {
			"Whether a session may start a review by itself."
		}
		["agents", "projects"] => "In which projects it may.",
		["agents", "models"] => "Which models it may ask for.",
		["agents", "efforts"] => "Which efforts it may ask for.",
		["agents", "may_give_checks"] => {
			"Whether it may pass on what the writer checked already."
		}
		["deep", "max_dimensions"] => {
			"How many reviewers a deep review has at most."
		}
		["deep", "verifier_batch"] => {
			"How many findings each one gets that checks them."
		}
		["deep", "dimensions"] => "What each reviewer of a deep review is at.",
		["deep", "focus", _] => "What a dimension of yours is about.",
		["cleanup", "stale_days"] => {
			"After how many days an unfinished review is named again."
		}
		["ignore", "paths"] => "What is left out of every review.",
		["governing", "extra_documents"] => {
			"What the reviewer reads besides what it finds."
		}
		["wovenspec", "no_wovenspec"] => {
			"Whether a wovenspec project is reviewed as any other."
		}
		["pane", "editor"] => "The editor that findings are opened in.",
		["path", "build_folders"] => {
			"Folders that a review of existing code asks about first."
		}
		["prices"] => "What models cost, for the sums of a review.",
		["programs"] => "What a reviewer may run in a project.",
		["building"] => "How a reviewer may build in a project.",
		_ => return None,
	})
}

/// Whether a setting may go to others; one that is not named here stays.
#[must_use]
pub fn goes(path: &[&str]) -> Goes {
	match path {
		[
			"defaults",
			"ask" | "scope" | "reviewer_model" | "reviewer_effort"
			| "verifier_model" | "verifier_effort",
		]
		| ["runs", "place"]
		| ["deep", "max_dimensions" | "verifier_batch"]
		| ["cleanup", "stale_days"]
		| ["wovenspec", "no_wovenspec"] => Goes::Along,
		// Names and paths are words too: of a client, or of an account.
		["models", _, "agent_model" | "label" | "note"]
		| [
			"profiles",
			_,
			"model" | "effort" | "checklist" | "documents",
		]
		| ["deep", "dimensions"]
		| ["ignore", "paths"]
		| ["governing", "extra_documents"]
		| ["path", "build_folders"]
		| ["checklists", _, _]
		| ["deep", "focus", _] => Goes::Words,
		["agents", _] => Goes::PERMISSION,
		["pane", "editor"] | ["programs" | "building"] => Goes::PROGRAM,
		["prices"] => Goes::COSTS,
		_ => Goes::UNKNOWN,
	}
}

/// Who a file is by.
fn origin_of(layer: &Layer) -> Origin {
	match () {
		() if !layer.is_project => Origin::Own,
		() if layer.name.ends_with(".local.toml") => Origin::Local,
		() => Origin::Project,
	}
}

/// Lists them for the project at `root`. `home` is the person's own folder.
#[must_use]
pub fn listing(root: &Path, home: &Path) -> Listing {
	let mut mistakes = Vec::new();
	let read = Settings::read(root, Some(home));
	match &read {
		Ok(settings) => mistakes.extend(settings.unknown().iter().cloned()),
		Err(why) => mistakes.push(format!(
			"no review can be started until this is right: {why}"
		)),
	}
	let layers = config::layers(root, Some(home)).unwrap_or_else(|_| {
		// Of a file that cannot be read nothing is known.
		config::shipped()
	});
	let mut settings: Vec<Setting> = Vec::new();
	let mut add = |path: Vec<String>, given: Given| {
		if let Some(it) = settings.iter_mut().find(|it| it.path == path) {
			it.value.clone_from(&given.value);
			it.given.push(given);
			return;
		}
		let names: Vec<&str> = path.iter().map(String::as_str).collect();
		let Some(about) = about(&names) else {
			return;
		};
		settings.push(Setting {
			value: given.value.clone(),
			given: vec![given],
			about,
			form: form(&names).unwrap_or(Form::Elsewhere(IN_ITS_FILE)),
			goes: goes(&names),
			path,
		});
	};
	for (at, layer) in layers.iter().enumerate() {
		for (path, value) in flat(&layer.table) {
			let names: Vec<&str> = path.iter().map(String::as_str).collect();
			let is_own = matches!(
				names[0],
				"agents" | "prices" | "programs" | "building"
			);
			let counts = !(layer.is_project && is_own)
				&& (is_known(&names) || (is_own && names.len() == 1));
			if !counts {
				continue;
			}
			let given = if at == 0 {
				Given::default(&value)
			} else {
				let file = PathBuf::from(&layer.name);
				Given::by(&value, origin_of(layer), file)
			};
			add(path, given);
		}
		if at == 0 {
			for (name, value) in UNSET {
				let path = name.split('.').map(str::to_owned).collect();
				add(path, Given::unset(value));
			}
		}
	}
	settings.push(looks(home.join(".claude/adversarial-review/view.toml")));
	let own = config::own_file(home);
	let mut files = vec![
		(Origin::Own, own.clone()),
		(Origin::Project, config::file_in(root, ".toml")),
		(Origin::Local, config::file_in(root, ".local.toml")),
	];
	// Of a person whose home folder is the project it is one file.
	files.retain(|(origin, file)| *origin == Origin::Own || *file != own);
	Listing {
		tool: "Reviews",
		settings,
		mistakes,
		broken: read.err(),
		files,
	}
}

#[cfg(test)]
mod tests {
	use std::fs;

	use tool_screen::settings::words;

	use super::*;

	/// Writes a file in a folder's `.claude`.
	fn write(folder: &Path, name: &str, text: &str) {
		let folder = folder.join(".claude");
		fs::create_dir_all(&folder).expect("it is made");
		fs::write(folder.join(name), text).expect("it is written");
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
		let held = tempfile::tempdir().expect("it is made");
		let (home, root) = (held.path().join("home"), held.path().join("app"));
		fs::create_dir_all(&root).expect("it is made");
		write(
			&home,
			"adversarial-review.toml",
			"[defaults]\nreviewer_effort = \"max\"\nscope = \"unit\"\n\
			 [agents]\nmay_start = true\n",
		);
		write(
			&root,
			"adversarial-review.toml",
			"[defaults]\nreviewer_effort = \"low\"\n[agents]\nmay_start = \
			 false\n[pane]\neditro = \"x\"\n",
		);
		write(
			&root,
			"adversarial-review.local.toml",
			"[defaults]\nreviewer_effort = \"medium\"\n",
		);
		let all = listing(&root, &home);
		let effort = of(&all, "defaults.reviewer_effort");
		assert_eq!(effort.value, "medium");
		let given: Vec<(&str, Origin)> = effort
			.given
			.iter()
			.map(|it| (&*it.value, it.origin))
			.collect();
		let expected = [
			("high", Origin::Default),
			("max", Origin::Own),
			("low", Origin::Project),
			("medium", Origin::Local),
		];
		assert_eq!(given, expected);
		assert_eq!(of(&all, "defaults.scope").origin(), Origin::Own);
		assert_eq!(of(&all, "defaults.ask").origin(), Origin::Default);
		// A project has no say in this.
		let may = of(&all, "agents.may_start");
		assert_eq!((&*may.value, may.origin()), ("true", Origin::Own));
		let mistakes = all.mistakes.join("\n");
		assert!(mistakes.contains("agents, which only counts"), "{mistakes}");
		assert!(mistakes.contains("pane.editro"), "{mistakes}");
	}

	#[test]
	fn a_file_that_cannot_be_read_leaves_the_defaults_and_says_so() {
		let held = tempfile::tempdir().expect("it is made");
		write(held.path(), "adversarial-review.toml", "[defaults\n");
		let all = listing(&held.path().join("app"), held.path());
		assert_eq!(of(&all, "defaults.scope").value, "branch");
		assert!(all.mistakes[0].contains("no review can be started"));
	}

	/// The page and what a review goes by must not differ.
	#[test]
	fn every_setting_is_described_and_agrees_with_what_counts() {
		let held = tempfile::tempdir().expect("it is made");
		let root = held.path().join("app");
		let all = listing(&root, held.path());
		let told = Settings::read(&root, Some(held.path()))
			.expect("the defaults are right")
			.told();
		let counts: toml::Table =
			serde_json::from_value(told["settings"].clone()).expect("a table");
		for (path, value) in flat(&counts) {
			let its = of(&all, &path.join("."));
			assert_eq!(its.value, words(&value), "{path:?}");
			assert!(its.about.ends_with('.'), "{path:?}");
		}
	}
}
