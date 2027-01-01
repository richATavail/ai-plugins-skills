//! Every setting of foreman, and with it those of the ledger and the reviews,
//! for a person to read: what holds, and which file says so.
//!
//! It is for the person. Nothing that a session or an agent gets is made of it.

use std::path::Path;

use toml::Table;
use tool_screen::settings::{
	Given, Goes, Listing, Origin, Setting,
	change::{self, Change, Form, IN_ITS_FILE, difference},
	flat, looks, words,
};

use crate::{
	editor::is_known,
	project::written,
	settings::{LOCAL, Settings, TRACKED},
	switch::Tool,
	text::line,
};

/// Those that nothing is set for to begin with, each with what that means.
const UNSET: [(&str, &str, Form); 9] = [
	(
		"machine.share_gb",
		"three quarters of the memory",
		Form::Number,
	),
	("machine.cores", "all there are", Form::Number),
	("release.how", "no file", Form::Text),
	("background.program", "claude, as it is found", Form::Text),
	("cost.dollars_a_day", "no budget", Form::Number),
	("cost.dollars_a_month", "no budget", Form::Number),
	(
		"open.editor",
		"the reviews' one, else Zed, IntelliJ IDEA or VS Code",
		Form::Text,
	),
	("screens", "none", Form::Elsewhere(IN_ITS_FILE)),
	("open.with", "none", Form::Elsewhere(IN_ITS_FILE)),
];

/// What this program's settings are listed under.
pub const FOREMAN: &str = "foreman";

/// The same of the reviews.
pub const REVIEWS: &str = "Reviews";

/// Whether a setting of the tool that is called so may go to others; one that is
/// not named stays.
#[must_use]
pub fn goes(tool: &str, path: &[&str]) -> Goes {
	if tool == REVIEWS {
		return adversarial_review::listing::goes(path);
	}
	match path {
		["limits", "minutes"]
		| ["limits", "break", "gb" | "minutes"]
		| ["kinds", "code" | "data" | "platform" | "spec" | "chore"]
		| ["steps", _, "done_by" | "agent" | "lasts"]
		| ["context", "tell_at_percent"]
		| [
			"agents",
			"silent_minutes" | "waiting_minutes" | "watch_seconds"
			| "full_percent" | "workers",
		]
		| ["subscription", "tell_at_percent" | "wake"]
		| ["background", "until_percent"]
		| ["links", "ledger" | "reviews"] => Goes::Along,
		["after_landing", "do"]
		| ["release", "how"]
		| ["full", "parts"]
		| ["quick", "parts" | "ignore"]
		| ["agents", "without_notes"]
		| ["kinds", _]
		| ["handoff", "read"] => Goes::Words,
		["worktrees", "build_folders"] => {
			Goes::Stays("what it names can be deleted, so each says it here")
		}
		["machine", _] | ["computers", ..] => Goes::COMPUTER,
		["cost", _] => Goes::COSTS,
		["open", ..] | ["screens"] | ["background", "program"] => Goes::PROGRAM,
		["background", "on"] | ["workflows", ..] => {
			Goes::Stays("it uses up a subscription, so each switches it on")
		}
		["steps", _, "run" | "command" | "if_failed" | "counts_as"] => {
			Goes::Stays("it runs by itself, so each says it here")
		}
		_ => Goes::UNKNOWN,
	}
}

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
		["steps", _, "done_by"] => {
			"How it is seen that this step was done: by a report that the \
			 session names, by an agent, or by a job."
		}
		["steps", _, "agent"] => "The type of agent that does this step.",
		["steps", _, "lasts"] => {
			"Whether this step still counts once the code has changed."
		}
		["steps", _, "run"] => {
			"The type of agent that foreman starts for this step of a workflow."
		}
		["steps", _, "command"] => {
			"The command that foreman runs for this step of a workflow."
		}
		["steps", _, "if_failed"] => {
			"The step that mends what this one finds, before it is done again."
		}
		["steps", _, "counts_as"] => {
			"The checks that this command is: full, or full docs for a part."
		}
		["workflows", _, "steps"] => {
			"The steps that this kind of work goes through by itself."
		}
		["full", "parts"] => "The parts of the full checks.",
		["quick", "parts"] => "The parts of the quick checks.",
		["quick", "ignore"] => {
			"Files whose change leaves the quick checks as they are."
		}
		["handoff", "read"] => {
			"Files that a session is told to read when it goes on."
		}
		["release", "how"] => {
			"The file of the project that says how a release of it is made."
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
			"How full an agent's context is when it is reminded to keep a note, \
			 and shown in another color."
		}
		["agents", "without_notes"] => {
			"The types of agent that get no notes of earlier ones on their \
			 piece, and leave none."
		}
		["agents", "workers"] => {
			"The sizes of worker that are offered, in thousands of tokens."
		}
		["background", "on"] => {
			"Whether sessions may start workers that go on in the background."
		}
		["background", "until_percent"] => {
			"How much of a limit is used when no worker is started any more."
		}
		["background", "program"] => "Claude Code's program.",
		["subscription", "tell_at_percent"] => {
			"How much of a limit is used when a session is told."
		}
		["subscription", "wake"] => {
			"Whether a session that a limit cut off goes on once that starts anew."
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
		["computers", _, "ssh"] => {
			"By what name SSH reaches another computer of yours."
		}
		["computers", _, "program"] => "Where foreman stands there.",
		["computers", _, "free_disk_gb"] => {
			"How much of its disk has to be free for a job to start there, in \
			 GB; 0 for no matter how much."
		}
		["computers", _, "worktree_folders"] => {
			"Whether each worktree has a folder of its own there. Off, all of a \
			 project share one."
		}
		["computers", _, "run_in"] => {
			"What each command of a job there is run with, such as a container."
		}
		["computers", _, "stop_with"] => {
			"What ends there what a job left in that."
		}
		["computers", _, "low_priority"] => {
			"Whether jobs there give way to all else that runs."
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
	let table = |settings: &Settings| {
		let table: Table = settings.to_toml().parse().unwrap_or_default();
		flat(&table)
	};
	let mut settings: Vec<Setting> = Vec::new();
	let mut add = |path: Vec<String>, given: Given, form: Form| {
		let names: Vec<&str> = path.iter().map(String::as_str).collect();
		if let Some(about) = about(&names) {
			settings.push(Setting {
				goes: goes(FOREMAN, &names),
				path,
				value: given.value.clone(),
				given: vec![given],
				about,
				form,
			});
		}
	};
	for (path, value) in table(&Settings::default()) {
		add(path, Given::default(&value), Form::of(&value));
	}
	for (name, means, form) in UNSET {
		let path = name.split('.').map(str::to_owned).collect();
		add(path, Given::unset(means), form);
	}
	for (path, given) in &holds.given {
		if !settings.iter().any(|it| it.path == *path) {
			let names: Vec<&str> = path.iter().map(String::as_str).collect();
			let Some(about) = about(&names) else {
				continue;
			};
			// What the files alone name: a kind or a step of the person's own,
			// or a program for some files.
			let form = match *names {
				["kinds", _] | ["workflows", _, "steps"] => Form::Texts,
				["steps", _, "lasts"] => Form::Flag,
				["steps", _, "done_by"] => Form::OneOf(
					["report", "agent", "job"].map(str::to_owned).into(),
				),
				_ => Form::Text,
			};
			settings.push(Setting {
				path: path.clone(),
				value: given.value.clone(),
				given: Vec::new(),
				about,
				goes: goes(FOREMAN, &names),
				form,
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
			it.value = words(value);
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
	let own = home.join(".claude/foreman.toml");
	let mut files = vec![
		(Origin::Own, own.clone()),
		(Origin::Project, root.join(TRACKED)),
		(Origin::Local, root.join(LOCAL)),
	];
	// Of a person whose home folder is the project it is one file.
	files.retain(|(origin, file)| *origin == Origin::Own || *file != own);
	Listing {
		tool: FOREMAN,
		settings,
		mistakes,
		broken: None,
		files,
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
	// Said where the person would look for why nothing reaches them.
	if Tool::Notifications.is_off(home) {
		ledger.mistakes.push(Tool::Notifications.words().to_owned());
	}
	let mut all = vec![own(home, root), ledger, reviews];
	// The person knows where they are, and their own folder.
	let begins = |folder: &Path| {
		format!("{}{}", folder.display(), std::path::MAIN_SEPARATOR)
	};
	let (project, person) = (begins(root), begins(home));
	let told = all.iter_mut();
	for it in told.flat_map(|it| it.mistakes.iter_mut().chain(&mut it.broken)) {
		*it = it.replace(&project, "").replace(&person, "~/");
	}
	all
}

/// Looks over the change of a setting of the tool that is called so: see
/// [`change::weigh`].
///
/// # Errors
/// Why it is not to be made, in words for the person.
pub fn weigh(
	(home, root): (&Path, &Path),
	tool: &str,
	path: &[String],
	origin: Origin,
	typed: &str,
) -> Result<Change, String> {
	let list = || one(home, root, tool);
	change::weigh(&list, path, origin, typed)
}

/// Lists those of the tool that is called so.
#[must_use]
pub fn one(home: &Path, root: &Path, tool: &str) -> Listing {
	let mut all = all(home, root).into_iter();
	all.find(|it| it.tool == tool).expect("each tool is listed")
}

/// A file as the person knows it: from the project's folder on, else from their
/// own.
#[must_use]
pub fn named(file: &Path, home: &Path, root: &Path) -> String {
	let project = file.strip_prefix(root).ok().filter(|_| root != home);
	if let Some(rest) = project {
		written(rest)
	} else if let Ok(rest) = file.strip_prefix(home) {
		format!("~/{}", written(rest))
	} else {
		written(file)
	}
}

/// The lines that go from a file and those that come, each with its sign.
#[must_use]
pub fn lines_of(change: &Change) -> Vec<String> {
	let before = change.before.as_deref().unwrap_or_default();
	let (went, came) = difference(before, &change.after);
	let signed = |sign: char, all: Vec<&str>| -> Vec<String> {
		all.iter()
			.map(|it| format!("{sign} {}", line(it)))
			.collect()
	};
	[signed('-', went), signed('+', came)].concat()
}

/// Makes the changes, and gives what to say of it.
///
/// # Errors
/// Why one was not made, and which were.
pub fn make(
	changes: &[Change],
	home: &Path,
	root: &Path,
) -> Result<String, String> {
	let mut done: Vec<String> = Vec::new();
	for change in changes {
		if let Err(why) = change.write() {
			return Err(match &*done {
				[] => why,
				all => format!("{why}. Written into {}", all.join(" and ")),
			});
		}
		done.push(named(&change.file, home, root));
	}
	Ok(format!("Written into {}", done.join(" and ")))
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
		for (name, value, _) in UNSET {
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

	/// Changes a setting as from the page, and gives what the page then says of
	/// it.
	fn change(
		(home, root): (&Path, &Path),
		(tool, name): (&str, &[&str]),
		origin: Origin,
		typed: &str,
	) -> Result<(String, Origin), String> {
		let path: Vec<String> = name.iter().map(|&it| it.to_owned()).collect();
		weigh((home, root), tool, &path, origin, typed)?.write()?;
		let all = all(home, root);
		let its = all.iter().find(|it| it.tool == tool).expect("listed");
		let its = its.settings.iter().find(|it| it.path == path);
		let its = its.expect("it is there");
		Ok((its.value.clone(), its.origin()))
	}

	#[test]
	fn a_setting_is_changed_by_the_rules_of_its_tool() {
		let (_held, home, root) = ground(["# mine\n", "", ""]);
		let to = |tool: (&str, &[&str]), origin, typed: &str| {
			change((&home, &root), tool, origin, typed)
		};
		let minutes = ("foreman", &["limits", "minutes"][..]);
		let done = to(minutes, Origin::Own, "240");
		assert_eq!(done, Ok(("240".into(), Origin::Own)));
		let text = fs::read_to_string(home.join(".claude/foreman.toml"));
		let text = text.expect("it reads");
		assert_eq!(text, "# mine\n\n[limits]\nminutes = 240\n");
		// A project's file may only lower it.
		let why = to(minutes, Origin::Project, "300").expect_err("refused");
		assert!(why.contains("may only lower"), "{why}");
		let done = to(minutes, Origin::Project, "100");
		assert_eq!(done, Ok(("100".into(), Origin::Project)));
		let done = to(minutes, Origin::Local, "500");
		assert_eq!(done, Ok(("500".into(), Origin::Local)));
		let done = to(minutes, Origin::Local, "");
		assert_eq!(done, Ok(("100".into(), Origin::Project)));
		assert!(to(minutes, Origin::Local, "").is_err(), "it is out already");

		let cores = ("foreman", &["machine", "cores"][..]);
		for origin in [Origin::Project, Origin::Local] {
			assert!(to(cores, origin, "4").is_err(), "{origin:?}");
		}
		assert_eq!(to(cores, Origin::Own, "4"), Ok(("4".into(), Origin::Own)));
		let editor = ("foreman", &["open", "editor"][..]);
		let why = to(editor, Origin::Project, "./evil").expect_err("refused");
		assert!(why.contains("only you may name"), "{why}");

		let effort = ("Reviews", &["defaults", "reviewer_effort"][..]);
		let done = to(effort, Origin::Own, "max");
		assert_eq!(done, Ok(("max".into(), Origin::Own)));
		assert!(to(effort, Origin::Own, "most").is_err());
		let may = ("Reviews", &["agents", "may_start"][..]);
		let why = to(may, Origin::Project, "true").expect_err("refused");
		assert!(why.contains("your own settings"), "{why}");
		let done = to(may, Origin::Own, "true");
		assert_eq!(done, Ok(("true".into(), Origin::Own)));
		let days = ("Ledger", &["options", "retention_days"][..]);
		let why = to(days, Origin::Own, "9").expect_err("not here");
		assert!(why.contains("/plugin"), "{why}");
		// What another file says over it is told.
		let path = ["limits".to_owned(), "minutes".to_owned()];
		let own = weigh((&home, &root), "foreman", &path, Origin::Own, "90");
		let own = own.expect("it may be");
		// The project may only lower it, so its 100 counts no more.
		assert_eq!(own.instead, None, "{own:?}");
		let path = ["defaults".to_owned(), "scope".to_owned()];
		let places = (&*home, &*root);
		let here = weigh(places, "Reviews", &path, Origin::Local, "unit");
		here.expect("it may be").write().expect("it is written");
		let own = weigh(places, "Reviews", &path, Origin::Own, "branch");
		let instead = own.expect("it may be").instead;
		assert_eq!(instead, Some(("unit".into(), Origin::Local)));
	}

	/// Whatever can be given on a line can be given as it stands, and reads
	/// back as the same.
	#[test]
	fn every_setting_can_be_written_as_it_is() {
		let (_held, home, root) = ground(["", "", ""]);
		let mut count = 0;
		for listing in all(&home, &root) {
			for it in &listing.settings {
				let given = it.given.last().expect("it has a default");
				if matches!(it.form, Form::Elsewhere(_)) {
					continue;
				}
				// Of these nothing is set, or they are lists without any.
				let typed = match (&*given.typed, &it.form) {
					("", Form::Number) => "7",
					("", Form::Flag) => "true",
					("", Form::Texts) => "[]",
					("", _) => "code",
					(typed, _) => typed,
				};
				let name = it.name();
				let places = (&*home, &*root);
				let own = Origin::Own;
				let change = weigh(places, listing.tool, &it.path, own, typed);
				let change = change.unwrap_or_else(|why| {
					panic!("{} {name} = {typed}: {why}", listing.tool)
				});
				change.write().expect("it is written");
				count += 1;
			}
		}
		assert!(count > 60, "{count}");
		for listing in all(&home, &root) {
			assert!(listing.mistakes.is_empty(), "{:?}", listing.mistakes);
			for it in &listing.settings {
				let is_here = !matches!(it.form, Form::Elsewhere(_));
				assert_eq!(it.origin() == Origin::Own, is_here, "{it:?}");
			}
		}
	}
}
