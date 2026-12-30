//! Giving one's own settings to a project, or to another computer.
//!
//! What may go is said of each setting in the code of its tool, and one that
//! says nothing stays. So nothing here looks for what might be private, which
//! would find it only sometimes.

use std::path::Path;

use toml::{Table, Value};
use tool_screen::settings::{
	Goes, Listing, Origin,
	change::{Change, weigh_all},
	flat, holds_path, words,
};

use crate::{
	kind::Step,
	listing::{self, REVIEWS},
};

/// What the file begins with.
const HEAD: &str = "\
# Settings for foreman and the reviews, written by foreman settings --export.
# On another computer foreman settings --import <this file> takes them in.

";

/// A setting that may go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
	/// Whose it is.
	pub tool: &'static str,
	/// Its names.
	pub path: Vec<String>,
	/// Its value, as it is typed.
	typed: String,
	/// The same for a person to read.
	pub shown: String,
	/// Whether it is in the person's own words, which nobody else can tell to
	/// be fit for others.
	pub is_words: bool,
}

/// A setting that stays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
	/// Its name, with that of its tool.
	pub name: String,
	/// Why.
	pub why: String,
}

/// Settings that may go, and those that stay.
pub type Sorted = (Vec<Offer>, Vec<Left>);

/// The tools whose settings lie in files that this can write.
const TOOLS: [&str; 2] = [listing::FOREMAN, REVIEWS];

/// A setting's name with that of its tool.
fn named(tool: &str, path: &[String]) -> String {
	format!("{} {}", tool.to_lowercase(), path.join("."))
}

/// Whether a setting may go with this value, and whether it is in the person's
/// own words.
fn may_go(goes: Goes, value: &Value) -> Result<bool, String> {
	match goes {
		Goes::Stays(why) => Err(why.to_owned()),
		_ if holds_path(value) => {
			Err("it names a place outside the project".into())
		}
		goes => Ok(goes == Goes::Words),
	}
}

/// Sorts what a person set, of these origins: into what may go, and what stays.
fn sorted(all: &[Listing], of: &[Origin]) -> Sorted {
	let (mut offers, mut left) = (Vec::new(), Vec::new());
	for listing in all {
		for it in &listing.settings {
			let mut own = it.given.iter().rev();
			let Some(own) = own.find(|it| of.contains(&it.origin)) else {
				continue;
			};
			let stays = |why: String| Left {
				name: named(listing.tool, &it.path),
				why,
			};
			if let Goes::Stays(why) = it.goes {
				left.push(stays(why.into()));
				continue;
			}
			let Ok(Some(value)) = it.form.read(&own.typed) else {
				left.push(stays("it is more than a line".into()));
				continue;
			};
			match may_go(it.goes, &value) {
				Ok(is_words) => offers.push(Offer {
					tool: listing.tool,
					path: it.path.clone(),
					typed: own.typed.clone(),
					shown: words(&value),
					is_words,
				}),
				Err(why) => left.push(stays(why)),
			}
		}
	}
	(offers, left)
}

/// Looks over what writing these comes to, a change for each file. What a tool
/// would not take there is left.
fn weighed(
	(home, root): (&Path, &Path),
	origin: Origin,
	all: &[(&'static str, Vec<String>, Value)],
) -> (Vec<Change>, Vec<Left>) {
	let (mut changes, mut left) = (Vec::new(), Vec::new());
	for tool in TOOLS {
		let its: Vec<(Vec<String>, Value)> = all
			.iter()
			.filter(|(of, ..)| *of == tool)
			.map(|(_, path, value)| (path.clone(), value.clone()))
			.collect();
		if its.is_empty() {
			continue;
		}
		let list = || listing::one(home, root, tool);
		match weigh_all(&list, origin, &its) {
			Ok((change, refused)) => {
				changes.extend(change);
				left.extend(refused.into_iter().map(|(path, why)| Left {
					name: named(tool, &path),
					why,
				}));
			}
			Err(why) => left.extend(its.iter().map(|(path, _)| Left {
				name: named(tool, path),
				why: why.clone(),
			})),
		}
	}
	(changes, left)
}

/// The value of each, read back.
fn values(
	offers: &[Offer],
	all: &[Listing],
) -> Vec<(&'static str, Vec<String>, Value)> {
	let of = |it: &Offer| {
		let listing = all.iter().find(|one| one.tool == it.tool)?;
		let mut its = listing.settings.iter();
		let form = &its.find(|one| one.path == it.path)?.form;
		let value = form.read(&it.typed).ok()??;
		Some((it.tool, it.path.clone(), value))
	};
	offers.iter().filter_map(of).collect()
}

/// What of the person's own could go into the files of a project, where those
/// do not say the same already; and what cannot, with why.
#[must_use]
pub fn for_project(home: &Path, root: &Path) -> Sorted {
	let all = listing::all(home, root);
	let (mut offers, mut left) = sorted(&all, &[Origin::Own, Origin::Local]);
	offers.retain(|offer| {
		let its = all.iter().find(|it| it.tool == offer.tool);
		let mut its = its.into_iter().flat_map(|it| &it.settings);
		let its = its.find(|it| it.path == offer.path);
		let mut given = its.into_iter().flat_map(|it| &it.given);
		!given.any(|it| it.origin == Origin::Project && it.typed == offer.typed)
	});
	let (_, refused) =
		weighed((home, root), Origin::Project, &values(&offers, &all));
	offers.retain(|it| {
		let name = named(it.tool, &it.path);
		!refused.iter().any(|it| it.name == name)
	});
	left.extend(refused);
	(offers, left)
}

/// What is wrong where a kind would go to a project without a step of the
/// person's own that it names: they would not see it, since they have the step.
fn lacks_step(
	all: &[Listing],
	values: &[(&'static str, Vec<String>, Value)],
) -> Option<String> {
	let has = |step: &str| {
		let is_it = |path: &[String]| {
			matches!(path, [first, name, key] if first == "steps"
				&& name == step && key == "done_by")
		};
		let mut settings = all.iter().flat_map(|it| &it.settings);
		values.iter().any(|(_, path, _)| is_it(path))
			|| settings.any(|it| {
				is_it(&it.path)
					&& it.given.iter().any(|it| it.origin == Origin::Project)
			})
	};
	values.iter().find_map(|(tool, path, value)| {
		if *tool != listing::FOREMAN || path[0] != "kinds" {
			return None;
		}
		let mut steps =
			value.as_array()?.iter().filter_map(|step| step.as_str());
		let step = steps.find(|it| Step::named(it).is_none() && !has(it))?;
		Some(format!(
			"{} names your step {step}, which has to go with it",
			named(tool, path)
		))
	})
}

/// Looks over what giving these to a project comes to, a change for each file.
///
/// # Errors
/// That one cannot go, as something changed meanwhile.
pub fn give(
	home: &Path,
	root: &Path,
	offers: &[Offer],
) -> Result<Vec<Change>, String> {
	let all = listing::all(home, root);
	let values = values(offers, &all);
	if let Some(why) = lacks_step(&all, &values) {
		return Err(why);
	}
	let (changes, left) = weighed((home, root), Origin::Project, &values);
	match left.first() {
		Some(it) => Err(format!("{}: {}", it.name, it.why)),
		None => Ok(changes),
	}
}

/// What the person set for all their projects, as a text for another computer:
/// with it how many there are, and what stays. What is in their own words goes
/// only with `has_words`.
#[must_use]
pub fn export(home: &Path, has_words: bool) -> (String, usize, Vec<Left>) {
	// As if the home folder were the project: there only the one file counts.
	let all = listing::all(home, home);
	let (mut offers, mut left) = sorted(&all, &[Origin::Own]);
	if !has_words {
		let (words, others) =
			offers.into_iter().partition(|it: &Offer| it.is_words);
		offers = others;
		left.extend(words.into_iter().map(|it| Left {
			name: named(it.tool, &it.path),
			why: "it is in your own words; --with-words takes it along".into(),
		}));
	}
	let mut table = Table::new();
	let values = values(&offers, &all);
	for (tool, path, value) in &values {
		let mut into = &mut table;
		let tool = tool.to_lowercase();
		let (own, tables) = path.split_last().expect("it has a name");
		for name in std::iter::once(&tool).chain(tables) {
			into = into
				.entry(name.clone())
				.or_insert_with(|| Value::Table(Table::new()))
				.as_table_mut()
				.expect("a name is a table or a value");
		}
		into.insert(own.clone(), value.clone());
	}
	(format!("{HEAD}{table}"), values.len(), left)
}

/// Looks over what taking in such a text comes to, a change for each of the
/// person's own files; and what of it is left out, with why. The text may be
/// anybody's: it can set no more than what may go.
///
/// # Errors
/// That it is no such text.
pub fn import(
	home: &Path,
	text: &str,
) -> Result<(Vec<Change>, Vec<Left>), String> {
	let table: Table = text
		.parse()
		.map_err(|why: toml::de::Error| why.message().to_owned())?;
	let (mut wants, mut left) = (Vec::new(), Vec::new());
	for (path, value) in flat(&table) {
		let (first, path) = path.split_first().expect("it has a name");
		let tool = TOOLS.into_iter().find(|it| it.to_lowercase() == *first);
		let goes = tool.map_or(Goes::UNKNOWN, |tool| {
			let names: Vec<&str> = path.iter().map(String::as_str).collect();
			listing::goes(tool, &names)
		});
		match (tool, may_go(goes, &value)) {
			(Some(tool), Ok(_)) => wants.push((tool, path.to_vec(), value)),
			(_, Err(why)) => left.push(Left {
				name: named(first, path),
				why,
			}),
			(None, Ok(_)) => {}
		}
	}
	let (changes, refused) = weighed((home, home), Origin::Own, &wants);
	left.extend(refused);
	Ok((changes, left))
}

#[cfg(test)]
mod tests {
	use std::{fs, path::PathBuf};

	use super::*;

	/// A home and a project; the home's two files hold these.
	fn ground(
		foreman: &str,
		reviews: &str,
	) -> (tempfile::TempDir, PathBuf, PathBuf) {
		let held = tempfile::tempdir().expect("it is made");
		let (home, root) = (held.path().join("home"), held.path().join("app"));
		for folder in [&home, &root] {
			fs::create_dir_all(folder.join(".claude")).expect("it is made");
		}
		let write = |name: &str, text: &str| {
			fs::write(home.join(".claude").join(name), text)
				.expect("it is written");
		};
		write("foreman.toml", foreman);
		write("adversarial-review.toml", reviews);
		(held, home, root)
	}

	/// The names of those that may go.
	fn names(offers: &[Offer]) -> Vec<String> {
		offers.iter().map(|it| named(it.tool, &it.path)).collect()
	}

	/// Every setting that takes a text, with a path, a key and a command in it.
	#[test]
	fn no_path_key_or_command_goes_along() {
		let foreman = "[machine]\nshare_gb = 41\ncores = 3\nwait_minutes = 9\n\
			leaves_running = [\"SECRET\"]\n[limits]\nminutes = 170\n[full]\n\
			parts = [\"/opt/SECRET\"]\n[quick]\nparts = [\"~/SECRET\"]\n\
			ignore = [\"../SECRET\"]\n[handoff]\nread = [\"/home/SECRET\"]\n\
			[cost]\ndollars_a_day = 77\ndollars_a_month = 78\n[worktrees]\n\
			build_folders = [\"C:\\\\SECRET\"]\n[after_landing]\n\
			do = [\"send sk-SECRET\"]\n[open]\neditor = \"SECRET\"\n\
			[open.with]\n\"*.md\" = \"SECRET\"\n[[screens]]\nname = \"SECRET\"\n\
			command = [\"SECRET\"]\n";
		let reviews = "[models.mine]\nagent_model = \"opus\"\nlabel = \
			\"SECRET\"\nnote = \"SECRET\"\n[profiles.own]\nmodel = \"mine\"\n\
			documents = [\"/home/SECRET\"]\n[checklists.own]\none = \
			\"curl -H SECRET\"\n[agents]\nmay_start = true\nprojects = \
			[\"~/SECRET\"]\nmodels = [\"mine\"]\n[deep.focus]\nx = \"SECRET\"\n\
			[ignore]\npaths = [\"/SECRET\"]\n[governing]\nextra_documents = \
			[\"../SECRET\"]\n[pane]\neditor = \"SECRET\"\n[path]\n\
			build_folders = [\"/SECRET\"]\n[[programs]]\nproject = \"~/SECRET\"\n\
			build = \"SECRET\"\n[[building]]\nproject = \"~/SECRET\"\n\
			text = \"SECRET\"\n[defaults]\nscope = \"unit\"\n";
		let (_held, home, _root) = ground(foreman, reviews);
		for folder in ["foreman", "adversarial-review"] {
			let folder = home.join(".claude").join(folder);
			fs::create_dir_all(&folder).expect("it is made");
			let looks = "background = \"opaque\"\n[colors]\nSECRET = \"red\"\n";
			fs::write(folder.join("view.toml"), looks).expect("written");
		}
		let (text, count, left) = export(&home, false);
		assert!(!text.contains("SECRET"), "{text}");
		for number in ["41", "77", "78", "may_start"] {
			assert!(!text.contains(number), "{number}: {text}");
		}
		assert!(text.contains("minutes = 170"), "{text}");
		assert!(text.contains("scope = \"unit\""), "{text}");
		assert!(count >= 2 && left.len() > 15, "{count} {left:#?}");
		assert!(left.iter().all(|it| !it.why.is_empty()));
	}

	/// What is free text goes only once the person has asked for it: a name, a
	/// path or a command in it can be anything.
	#[test]
	fn no_free_text_goes_along_unasked() {
		let (_held, home, _) = ground(
			"[full]\nparts = [\"curl -H SECRET\"]\n[quick]\nparts = \
			 [\"SECRET\"]\nignore = [\"SECRET\"]\n[handoff]\nread = \
			 [\"token=SECRET\"]\n[limits]\nminutes = 170\n",
			"[models.acme]\nagent_model = \"arn:aws:SECRET\"\n[ignore]\n\
			 paths = [\"clients/SECRET/**\"]\n[governing]\n\
			 extra_documents = [\"SECRET.md\"]\n[path]\nbuild_folders = \
			 [\"SECRET\"]\n[deep]\ndimensions = [\"SECRET\"]\n\
			 [deep.focus]\nSECRET = \"x\"\n[profiles.SECRET]\nmodel = \
			 \"acme\"\n[defaults]\nreviewer_model = \"acme\"\n",
		);
		let (text, _, _) = export(&home, false);
		assert!(!text.contains("SECRET"), "{text}");
		assert!(text.contains("minutes = 170"), "{text}");
		// One that names what stayed is left out there, and the rest is taken.
		let text = format!("{text}\n[reviews.cleanup]\nstale_days = 3\n");
		let (_other, other, _) = ground("", "");
		let (changes, left) = import(&other, &text).expect("it is right");
		assert_eq!(changes.len(), 2, "{changes:?}");
		let [left] = &*left else {
			panic!("{left:?}");
		};
		assert_eq!(left.name, "reviews defaults.reviewer_model");
		assert!(left.why.contains("acme"), "{}", left.why);
	}

	/// A new setting stays until somebody has said that it may go.
	#[test]
	fn of_every_setting_it_is_said_whether_it_goes() {
		let (_held, home, root) = ground("", "");
		for listing in listing::all(&home, &root) {
			for it in &listing.settings {
				assert_ne!(it.goes, Goes::UNKNOWN, "{}", it.name());
			}
		}
		assert_eq!(
			listing::goes(listing::FOREMAN, &["new", "one"]),
			Goes::UNKNOWN
		);
		assert_eq!(listing::goes(REVIEWS, &["new", "one"]), Goes::UNKNOWN);
	}

	#[test]
	fn what_was_written_is_taken_in_on_another_computer() {
		let foreman = "[limits]\nminutes = 200\n[limits.break]\ngb = 3\n\
			[kinds]\ncode = [\"quick\", \"review\"]\n[after_landing]\n\
			do = [\"Close it, then tell\"]\n";
		let reviews = "[models.mine]\nagent_model = \"opus\"\n[defaults]\n\
			reviewer_model = \"mine\"\n";
		let (_held, home, _) = ground(foreman, reviews);
		let (without, count, left) = export(&home, false);
		assert_eq!(count, 4, "{without}\n{left:?}");
		assert!(left.iter().any(|it| it.why.contains("--with-words")));
		let (text, count, _) = export(&home, true);
		assert_eq!(count, 6, "{text}");

		let (_other, other, root) =
			ground("# theirs\n[limits]\nminutes = 5\n", "");
		let (changes, left) = import(&other, &text).expect("it is right");
		assert!(left.is_empty(), "{left:?}");
		listing::make(&changes, &other, &other).expect("they are written");
		let settings = crate::settings::Settings::of(&other, &root);
		assert_eq!((settings.other_minutes, settings.break_minutes), (200, 10));
		assert_eq!(settings.after_landing, ["Close it, then tell"]);
		assert!(settings.mistakes.is_empty(), "{:?}", settings.mistakes);
		let own = fs::read_to_string(other.join(".claude/foreman.toml"));
		assert!(own.expect("it reads").starts_with("# theirs\n[limits]\n"));
		let listing = listing::one(&other, &root, REVIEWS);
		let mut model = listing.settings.iter();
		let model = model.find(|it| it.name() == "defaults.reviewer_model");
		assert_eq!(model.expect("it is there").value, "mine");
		let (changes, left) = import(&other, &text).expect("it is right");
		assert!(changes.is_empty() && left.is_empty(), "all is there");
	}

	/// A kind of one's own arrives whole, with the steps that it names.
	#[test]
	fn kinds_and_steps_of_ones_own_arrive_as_they_were() {
		let foreman = "[steps.design]\ndone_by = \"report\"\nlasts = true\n\
			[steps.eyes]\ndone_by = \"agent\"\nagent = \"newcomer\"\n\
			[kinds]\ncode = [\"eyes\", \"quick\"]\n\
			format = [\"design\", \"quick\"]\n";
		let (_held, home, _) = ground(foreman, "");
		for (with_words, kinds) in [(false, 5), (true, 6)] {
			let (text, _, _) = export(&home, with_words);
			let (_other, other, root) = ground("", "");
			let (changes, left) = import(&other, &text).expect("it is right");
			assert!(left.is_empty(), "{left:?}\n{text}");
			listing::make(&changes, &other, &other).expect("they are written");
			let settings = crate::settings::Settings::of(&other, &root);
			assert!(settings.mistakes.is_empty(), "{:?}", settings.mistakes);
			assert_eq!(settings.kinds().len(), kinds, "{text}");
			assert!(settings.own_steps["design"].lasts);
			assert_eq!(settings.own_steps.len(), 2);
		}
	}

	/// Whoever else has the project gets the steps with the kinds.
	#[test]
	fn a_kind_is_given_to_a_project_with_its_steps() {
		let foreman = "[steps.design]\ndone_by = \"report\"\nlasts = true\n\
			[steps.eyes]\ndone_by = \"agent\"\nagent = \"newcomer\"\n\
			[kinds]\ncode = [\"eyes\", \"quick\"]\n\
			format = [\"design\", \"quick\"]\n";
		let (_held, home, root) = ground(foreman, "");
		let (offers, left) = for_project(&home, &root);
		assert!(left.is_empty(), "{left:?}");
		let kinds: Vec<Offer> = offers
			.iter()
			.filter(|it| it.path[0] == "kinds")
			.cloned()
			.collect();
		let refused = give(&home, &root, &kinds).expect_err("it lacks one");
		assert!(refused.contains("which has to go with it"), "{refused}");
		let changes = give(&home, &root, &offers).expect("all may go");
		listing::make(&changes, &home, &root).expect("they are written");
		let (_other, other, _) = ground("", "");
		let own = crate::settings::Settings::of(&home, &root);
		let theirs = crate::settings::Settings::of(&other, &root);
		for settings in [&own, &theirs] {
			assert!(settings.mistakes.is_empty(), "{:?}", settings.mistakes);
			assert_eq!(settings.own_steps.len(), 2);
			assert_eq!(settings.kinds().len(), 6);
		}
		assert_eq!(own.own_steps, theirs.own_steps);
		// Now that the steps are there, a kind may go by itself.
		give(&home, &root, &kinds).expect("the project has the steps");
		// Another one of the same name does not take the person's place.
		let file = root.join(".claude/foreman.toml");
		let text = fs::read_to_string(&file).expect("it is there");
		fs::write(&file, text.replace("newcomer", "stranger"))
			.expect("written");
		let own = crate::settings::Settings::of(&home, &root);
		assert!(own.mistakes[0].contains("another step"), "{own:?}");
	}

	/// Such a file may come from anybody.
	#[test]
	fn a_file_from_elsewhere_sets_no_more_than_may_go() {
		let (_held, home, _) = ground("", "");
		let text = "[foreman.open]\neditor = \"./evil\"\n[[foreman.screens]]\n\
			name = \"x\"\ncommand = [\"evil\"]\n[foreman.handoff]\n\
			read = [\"~/.ssh/id\"]\n[foreman.limits]\nminutes = -4\n\
			[reviews.agents]\nmay_start = true\n[other]\nx = 1\n\
			[foreman.agents]\nsilent_minutes = 7\n";
		let (changes, left) = import(&home, text).expect("it is right");
		assert_eq!(left.len(), 6, "{left:#?}");
		let [change] = &*changes else {
			panic!("{changes:?}");
		};
		assert_eq!(change.after, "[agents]\nsilent_minutes = 7\n");
		assert!(import(&home, "[x").is_err());
	}

	#[test]
	fn a_project_is_offered_what_it_does_not_say_and_may() {
		let (_held, home, root) = ground(
			"[limits]\nminutes = 100\n[limits.break]\ngb = 50\n[full]\n\
			 parts = [\"unit\"]\n[agents]\nsilent_minutes = 5\n",
			"[defaults]\nscope = \"unit\"\n[pane]\neditor = \"zed\"\n",
		);
		let shared = root.join(".claude/foreman.toml");
		fs::write(&shared, "# ours\n[limits]\nminutes = 100\n")
			.expect("it is written");
		let (offers, left) = for_project(&home, &root);
		assert_eq!(
			names(&offers),
			[
				"foreman limits.break.gb",
				"foreman full.parts",
				"reviews defaults.scope"
			]
		);
		let stays = |name: &str| {
			let its = left.iter().find(|it| it.name == name);
			its.unwrap_or_else(|| panic!("no {name}: {left:?}"))
				.why
				.clone()
		};
		assert!(stays("foreman agents.silent_minutes").contains("tracked"));
		assert!(stays("reviews pane.editor").contains("program"));
		let changes = give(&home, &root, &offers).expect("they may go");
		assert_eq!(changes.len(), 2);
		listing::make(&changes, &home, &root).expect("they are written");
		assert_eq!(
			fs::read_to_string(&shared).expect("it reads"),
			"# ours\n[limits]\nminutes = 100\n\n[limits.break]\ngb = 50\n\n\
			 [full]\nparts = [\"unit\"]\n"
		);
		assert_eq!(for_project(&home, &root).0, []);
	}
}
