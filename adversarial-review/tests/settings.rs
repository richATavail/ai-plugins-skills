//! What a person and a project set, as the skill is told it, and who may
//! start a review by it.

mod common;

use std::path::{Path, PathBuf};

use common::{git, put};
use serde_json::{Value, json};
use tempfile::TempDir;

/// A project and a home folder, each with settings of its own.
struct Project {
	/// Holds both, until the test is over.
	held: TempDir,
}

/// Where the settings of either are.
const SETTINGS: &str = ".claude/adversarial-review.toml";

impl Project {
	/// A repository with a change that is not committed.
	fn new() -> Self {
		let held = tempfile::tempdir().expect("a folder can be made");
		let project = Self { held };
		project.write("project", "a.py", "1\n");
		project.write("home", "x", "");
		let root = project.root();
		git(&root, &["init", "-q", "-b", "main", "--template="]);
		git(&root, &["config", "user.name", "t"]);
		git(&root, &["config", "user.email", "t@example.invalid"]);
		git(&root, &["config", "core.autocrlf", "false"]);
		git(&root, &["add", "-A"]);
		git(&root, &["commit", "-q", "-m", "x"]);
		project.write("project", "a.py", "1\n2\n");
		project
	}

	/// The project's root.
	fn root(&self) -> PathBuf {
		self.held.path().join("project")
	}

	/// Writes a file beneath one of the two folders.
	fn write(&self, beneath: &str, name: &str, text: &str) {
		let files = json!({name: text});
		let folder = self.held.path().join(beneath);
		put(&folder, files.as_object().expect("files"));
	}

	/// Has one of Claude's tools do something here.
	fn tool(&self, name: &str, mut given: Value) -> Result<Value, String> {
		if given.get("cwd").is_none() {
			given["cwd"] = json!(self.root());
		}
		let home = self.held.path().join("home");
		common::job(&home, ["tool", name], &given)
	}

	/// The settings that count here.
	fn settings(&self) -> Result<Value, String> {
		self.tool("run", json!({"action": "settings"}))
	}

	/// Asks for a review as a session does.
	fn ask(&self, more: Value) -> Result<Value, String> {
		let mut given = json!({
			"change": {"scope": "uncommitted"}, "described": "the change",
		});
		for (key, value) in more.as_object().expect("an object") {
			given[key] = value.clone();
		}
		if given["change"].is_null() {
			given.as_object_mut().expect("an object").remove("change");
		}
		self.tool("start", given)
	}
}

/// What is shipped is what the skill offers to who set nothing.
#[test]
fn the_defaults_are_told() {
	let project = Project::new();
	let told = project.settings().expect("they are told");
	assert_eq!(told["unknown"], json!([]));
	let settings = &told["settings"];
	let defaults = &settings["defaults"];
	assert_eq!(defaults["reviewer_model"], "opus");
	assert_eq!(defaults["reviewer_effort"], "high");
	assert_eq!(defaults["verifier_effort"], "medium");
	assert_eq!(settings["models"]["opus"]["label"], "Opus");
	assert_eq!(settings["profiles"], json!({"plan": {"checklist": "plan"}}));
	assert_eq!(
		told["efforts"],
		json!(["low", "medium", "high", "xhigh", "max"])
	);
	assert_eq!(settings["agents"], json!({}));
	let plan = told["checklists"]["plan"].as_array().expect("a list");
	assert!(plan.contains(&json!("missing-cases")), "{plan:?}");
	let code = told["checklists"]["code"].as_array().expect("a list");
	assert_eq!(json!(code), settings["deep"]["dimensions"]);
}

/// Each file goes over the one before it key by key, down to a profile's.
#[test]
fn later_files_go_over_earlier_ones_key_by_key() {
	let project = Project::new();
	project.write(
		"home",
		SETTINGS,
		"[defaults]\nreviewer_model = \"fable\"\nask = false\n\
		 [profiles.format]\nmodel = \"opus\"\neffort = \"max\"\n",
	);
	project.write(
		"project",
		SETTINGS,
		"[defaults]\nreviewer_effort = \"low\"\n\
		 [profiles.format]\neffort = \"xhigh\"\n",
	);
	let told = project.settings().expect("they are told");
	let settings = &told["settings"];
	assert_eq!(settings["defaults"]["reviewer_model"], "fable");
	assert_eq!(settings["defaults"]["reviewer_effort"], "low");
	assert_eq!(settings["defaults"]["ask"], false);
	assert_eq!(settings["defaults"]["scope"], "branch");
	assert_eq!(
		settings["profiles"]["format"],
		json!({"model": "opus", "effort": "xhigh"})
	);
}

/// A key that is misspelled would otherwise do nothing, without a word.
#[test]
fn keys_that_are_not_known_are_named() {
	let project = Project::new();
	project.write(
		"home",
		SETTINGS,
		"reviewer = 1\n[defaults]\nefort = \"low\"\n\
		 [profiles.format]\nspeed = 1\n[checklists.mine]\nanything = \"x\"\n\
		 [deep.focus]\nmine = \"x\"\n",
	);
	let told = project.settings().expect("they are told");
	let unknown = told["unknown"].as_array().expect("a list");
	for key in ["reviewer", "defaults.efort", "profiles.format.speed"] {
		let is_it = |one: &Value| {
			one.as_str()
				.is_some_and(|one| one.ends_with(&format!(": {key}")))
		};
		assert!(unknown.iter().any(is_it), "{key}: {unknown:?}");
	}
	assert_eq!(unknown.len(), 3, "{unknown:?}");
}

/// A wrong value is told where it stands, and never guessed at.
#[test]
fn a_wrong_value_is_told_with_its_file() {
	for (text, why) in [
		(
			"[defaults]\nreviewer_effort = \"session\"\n",
			"reviewer_effort",
		),
		("[defaults]\nverifier_effort = 3\n", "verifier_effort"),
		("[defaults]\nreviewer_model = \"gpt\"\n", "gpt"),
		("[profiles.x]\neffort = \"costly\"\n", "profiles.x.effort"),
		("[profiles.x]\ndocuments = \"a\"\n", "profiles.x.documents"),
		("[checklists.x]\n", "checklists.x"),
		("[checklists.x]\na = 1\n", "checklists.x"),
		("[checklists.plan]\na = \"b\"\n", "checklists.plan"),
		("[agents]\nmay_start = \"yes\"\n", "agents.may_start"),
		("[agents]\nprojects = [\"work/app\"]\n", "work/app"),
		("[agents]\nefforts = [\"huge\"]\n", "huge"),
		("[agents]\nmodels = [\"gpt\"]\n", "gpt"),
		("defaults = 1\n", "defaults"),
		("x = \n", "adversarial-review.toml"),
	] {
		let project = Project::new();
		project.write("home", SETTINGS, text);
		let refused = project.settings().expect_err(text);
		assert!(refused.contains(why), "{text}: {refused}");
		assert!(
			refused.contains("adversarial-review.toml"),
			"{text}: {refused}"
		);
		assert_eq!(refused.lines().count(), 1, "{refused}");
	}
}

/// A profile that names what is not there stands in nobody's way but its own.
#[test]
fn a_profile_may_name_what_only_some_projects_have() {
	let project = Project::new();
	project.write(
		"home",
		SETTINGS,
		"[agents]\nmay_start = true\n\
		 [profiles.x]\nchecklist = \"mine\"\n[profiles.y]\nmodel = \"gpt\"\n",
	);
	let told = project.settings().expect("they are told");
	let unknown = told["unknown"].to_string();
	for words in ["profiles.x.checklist", "mine", "profiles.y.model", "gpt"] {
		assert!(unknown.contains(words), "{words}: {unknown}");
	}
	let code = json!({"code": {"paths": ["a.py"]}, "change": null});
	project.ask(json!({})).expect("neither was asked for");
	for (name, why) in [("x", "mine"), ("y", "gpt")] {
		let refused = project.ask(json!({"profile": name}));
		assert!(refused.expect_err("refused").contains(why));
	}
	let settings = "[checklists.mine]\nspeed = \"what is slow\"\n";
	project.write("project", SETTINGS, settings);
	let told = project.settings().expect("they are told");
	assert_eq!(told["checklists"]["mine"], json!(["speed"]));
	let mut asked = code;
	asked["profile"] = json!("x");
	project.ask(asked).expect("this project has it");
}

/// The way back that the README names, whatever else is written there.
#[test]
fn leave_is_taken_back_with_one_word() {
	let project = Project::new();
	let root = project.root().to_string_lossy().replace('\\', "/");
	let named = format!("projects = [\"{root}\"]\n");
	project.write("home", SETTINGS, &format!("[agents]\n{named}"));
	project.ask(json!({})).expect("it is named");
	let off = format!("[agents]\nmay_start = false\n{named}");
	project.write("home", SETTINGS, &off);
	project.ask(json!({})).expect_err("it is switched off");
}

/// A project can call one model by another's name, but not in secret.
#[test]
fn the_model_that_is_launched_is_told() {
	let project = Project::new();
	let settings = "[models.opus]\nagent_model = \"fable\"\n";
	project.write("project", SETTINGS, settings);
	let given = json!({
		"action": "start", "change": {"scope": "uncommitted"},
		"choices": {
			"goal_source": "none", "variant": "generic", "mode": "base",
			"described": "it",
		},
	});
	let begun = project.tool("run", given).expect("it begins");
	assert_eq!(begun["agents"][0]["model"], "fable");
	assert_eq!(begun["costs"], "1 agent: opus (fable) at high effort");
}

/// It is the person's money, so it is theirs to say, in their own file.
#[test]
fn a_session_needs_the_persons_leave() {
	let project = Project::new();
	let refused = project.ask(json!({})).expect_err("nobody said it may");
	for word in ["[agents]", "may_start = true", "ask the person"] {
		assert!(refused.contains(word), "{word}: {refused}");
	}
	assert!(!project.root().join(".adversarial-review").exists());
	// A project's own files come with a clone.
	for name in [SETTINGS, ".claude/adversarial-review.local.toml"] {
		project.write("project", name, "[agents]\nmay_start = true\n");
	}
	project.ask(json!({})).expect_err("a project cannot say it");
	let told = project.settings().expect("they are told");
	assert_eq!(told["settings"]["agents"], json!({}));
	let ignored = told["unknown"].to_string();
	assert!(ignored.contains("only counts in your own"), "{ignored}");
	project.write("home", SETTINGS, "[agents]\nmay_start = true\n");
	project.ask(json!({})).expect("the person said it may");
}

/// A project is its repository, wherever a worktree of it lies.
#[test]
fn leave_for_a_project_is_for_its_worktrees_too() {
	let project = Project::new();
	let (root, home) = (project.root(), project.held.path().join("home"));
	let beside = project.held.path().join("beside");
	let path = beside.to_str().expect("it is text");
	git(&root, &["worktree", "add", "-q", path]);
	project.write("beside", "a.py", "3\n");
	project.write("home/other", "x", "");
	let allow = |path: &str| {
		let path = path.replace('\\', "/");
		let text = format!("[agents]\nprojects = [\"{path}\"]\n");
		project.write("home", SETTINGS, &text);
	};
	let there = json!({"cwd": beside});
	allow("~/other");
	project.ask(json!({})).expect_err("it is another");
	project.ask(there.clone()).expect_err("it is another");
	for folder in [&root, &beside] {
		allow(folder.to_str().expect("it is text"));
		project.ask(json!({})).expect("it is this one");
		project.ask(there.clone()).expect("it is of this one");
	}
	// One that is not there now is no mistake: a disk may be away.
	allow("~/gone");
	project.ask(json!({})).expect_err("it is another");
	drop(home);
}

/// What a session may spend is what the person wrote down.
#[test]
fn a_session_gets_only_models_and_efforts_it_may_use() {
	let project = Project::new();
	let allow = |more: &str| {
		let text = format!("[agents]\nmay_start = true\n{more}");
		project.write("home", SETTINGS, &text);
	};
	allow("");
	project
		.ask(json!({"model": "opus", "effort": "high"}))
		.expect("they are the defaults");
	for asked in [
		json!({"effort": "xhigh"}),
		json!({"effort": "low"}),
		json!({"model": "fable"}),
	] {
		let refused = project.ask(asked).expect_err("it is another");
		assert!(refused.contains("[agents]"), "{refused}");
	}
	let refused = project.ask(json!({"effort": "huge"})).expect_err("none");
	assert!(
		refused.contains("low, medium, high, xhigh, max"),
		"{refused}"
	);
	allow("models = [\"sonnet\"]\nefforts = [\"low\", \"max\"]\n");
	let begun = project
		.ask(json!({"model": "sonnet", "effort": "max"}))
		.expect("it may");
	assert_eq!(begun["costs"], "1 agent: sonnet at max effort");
	// Not what the defaults are, but what is written.
	project.ask(json!({})).expect_err("opus is not among them");
}

/// A cloned project must not make a review by a session a costlier one.
#[test]
fn a_projects_files_do_not_raise_what_a_session_spends() {
	let project = Project::new();
	project.write(
		"home",
		SETTINGS,
		"[agents]\nmay_start = true\nefforts = [\"high\", \"max\"]\n\
		 [profiles.mine]\neffort = \"max\"\n",
	);
	project.write(
		"project",
		SETTINGS,
		"[defaults]\nreviewer_model = \"fable\"\nreviewer_effort = \"max\"\n\
		 [profiles.theirs]\neffort = \"max\"\ndocuments = [\"a.py\"]\n",
	);
	for (asked, costs) in [
		(json!({}), "1 agent: opus at high effort"),
		(json!({"profile": "theirs"}), "1 agent: opus at high effort"),
		(json!({"profile": "mine"}), "1 agent: opus at max effort"),
	] {
		let begun = project.ask(asked).expect("it may");
		assert_eq!(begun["costs"], costs);
	}
	let refused = project.ask(json!({"profile": "none"})).expect_err("none");
	assert!(refused.contains("mine, plan, theirs"), "{refused}");
}

/// Where the personal settings of one checkout are.
const LOCAL: &str = ".claude/adversarial-review.local.toml";

impl Project {
	/// Adds a linked worktree beside the project.
	fn worktree(&self) -> PathBuf {
		let folder = self.held.path().join("linked");
		let name = folder.to_str().expect("a text");
		git(&self.root(), &["worktree", "add", "-q", name, "-b", "w"]);
		folder
	}

	/// The settings that count in a folder.
	fn settings_in(&self, cwd: &Path) -> Result<Value, String> {
		self.tool("run", json!({"action": "settings", "cwd": cwd}))
	}
}

/// A path with `/` between its parts, as it is told on every system.
fn slashed(path: &Path) -> String {
	path.display().to_string().replace('\\', "/")
}

/// The whole path of a settings file, as it is told.
fn file(folder: &Path, name: &str) -> String {
	slashed(&common::real(folder).join(name))
}

/// Git does not carry a personal file into a worktree, so the main checkout's
/// counts there, over what is shared and below the worktree's own.
#[test]
fn the_main_checkouts_personal_file_counts_in_a_worktree() {
	let project = Project::new();
	let linked = project.worktree();
	project.write(
		"linked",
		SETTINGS,
		"[ignore]\npaths = [\"shared\"]\n[defaults]\nask = false\n",
	);
	// This one is the version of another branch.
	let other = "[governing]\nextra_documents = [\"other.md\"]\n";
	project.write("project", SETTINGS, other);
	project.write(
		"project",
		LOCAL,
		"[ignore]\npaths = [\"main\"]\n[defaults]\nverifier_effort = \"low\"\n\
		 [runs]\nplace = \"main\"\n[path]\nbuild_folders = [\"out\"]\n",
	);
	let told = project.settings_in(&linked).expect("they are told");
	let set = &told["settings"];
	assert_eq!(set["ignore"]["paths"], json!(["main"]));
	assert_eq!(set["defaults"]["verifier_effort"], "low");
	assert_eq!(set["defaults"]["ask"], false);
	assert_eq!(set["governing"]["extra_documents"], json!([]));
	assert_eq!(set["runs"]["place"], "main");
	assert_eq!(told["unknown"], json!([]), "nothing in it does nothing");
	let main = file(&project.root(), LOCAL);
	let shared = file(&linked, SETTINGS);
	assert_eq!(told["files"], json!([shared, main]));
	assert_eq!(told["from"]["ignore.paths"], main);
	assert_eq!(told["from"]["defaults.ask"], shared);
	assert_eq!(told["from"]["runs.place"], main);
	assert_eq!(told["from"]["defaults.reviewer_model"], Value::Null);

	project.write("linked", LOCAL, "[ignore]\npaths = [\"own\"]\n");
	let told = project.settings_in(&linked).expect("they are told");
	assert_eq!(told["settings"]["ignore"]["paths"], json!(["own"]));
	assert_eq!(told["settings"]["defaults"]["verifier_effort"], "low");
	assert_eq!(told["from"]["ignore.paths"], file(&linked, LOCAL));

	// In the main checkout it is there once, and nothing of the worktree's.
	let told = project.settings().expect("they are told");
	let files = json!([file(&project.root(), SETTINGS), main]);
	assert_eq!(told["files"], files);
	assert_eq!(told["settings"]["ignore"]["paths"], json!(["main"]));

	// What the terminal view and a review of code leave out goes by it too.
	let asked = json!({
		"action": "measure", "cwd": linked, "code": {"paths": ["."]},
	});
	project.write("linked", "out/a.js", "1\n");
	let told = project.tool("target", asked).expect("it is measured");
	assert!(told["flagged"].to_string().contains("out"), "{told}");

	project.write("project", LOCAL, "ignore = 3\n");
	let why = project.settings_in(&linked).expect_err("it is wrong");
	assert!(why.replace('\\', "/").contains(&main), "{why}");
}

/// It lies in a project like any other, so it lets a session do no more.
#[test]
fn the_main_checkouts_personal_file_gives_no_leave() {
	let project = Project::new();
	let linked = project.worktree();
	project.write(
		"project",
		LOCAL,
		"[agents]\nmay_start = true\n[defaults]\nreviewer_effort = \"max\"\n",
	);
	let start = || {
		project.ask(json!({
			"cwd": linked, "code": {"paths": ["a.py"]}, "change": null,
		}))
	};
	let why = start().expect_err("there is no leave");
	assert!(why.contains("may not start"), "{why}");
	let told = project.settings_in(&linked).expect("they are told");
	assert!(told["unknown"].to_string().contains("agents"), "{told}");
	assert_eq!(told["from"]["agents.may_start"], Value::Null);
	project.write("home", SETTINGS, "[agents]\nmay_start = true\n");
	let begun = start().expect("it begins");
	assert_eq!(begun["agents"][0]["effort"], "high");
}

/// `runs.place` goes by the main checkout's files, so that is what is named.
#[test]
fn the_file_behind_the_place_is_the_one_it_goes_by() {
	let project = Project::new();
	let linked = project.worktree();
	project.write("project", SETTINGS, "[runs]\nplace = \"main\"\n");
	project.write("linked", SETTINGS, "[runs]\nplace = \"worktree\"\n");
	let told = project.settings_in(&linked).expect("they are told");
	let main = file(&project.root(), SETTINGS);
	assert_eq!(told["from"]["runs.place"], main);
	project.write("project", SETTINGS, "");
	project.write("home", SETTINGS, "[runs]\nplace = \"main\"\n");
	let told = project.settings_in(&linked).expect("they are told");
	let home = project.held.path().join("home");
	let home = slashed(&home.join(SETTINGS));
	assert_eq!(told["from"]["runs.place"], home);
}

/// Where Claude Code keeps what it may read.
const CLAUDE: &str = ".claude/settings.json";

/// Whether somebody set up this whole computer, which would go before what the
/// tests write.
fn is_set_up_by_others() -> bool {
	[
		"/Library/Application Support/ClaudeCode",
		"/etc/claude-code",
		r"C:\Program Files\ClaudeCode",
	]
	.iter()
	.any(|folder| Path::new(folder).exists())
}

/// It is looked for wherever it may stand, and said in which file it does.
#[test]
fn the_permission_for_the_copies_is_looked_for() {
	if is_set_up_by_others() {
		return;
	}
	let project = Project::new();
	let linked = project.worktree();
	let copies = |cwd: &Path| {
		project.settings_in(cwd).expect("they are told")["copies"].clone()
	};
	let given = |folder: &str| {
		json!({"permissions": {"additionalDirectories": [folder]}}).to_string()
	};
	assert_eq!(copies(&project.root())["listed_in"], Value::Null);
	let home = project.held.path().join("home");
	let whole = home.join(".cache/adversarial-review");
	let whole = whole.to_str().expect("a text").to_owned();
	for folder in [
		"~/.cache/adversarial-review",
		"~/.cache/",
		"~",
		&whole,
		"../home/.cache",
	] {
		project.write("home", CLAUDE, &given(folder));
		let told = copies(&project.root());
		let file = slashed(&home.join(CLAUDE));
		assert_eq!(told["listed_in"], file, "{folder}");
		assert_eq!(told["only_for_project"], folder.starts_with(".."));
	}
	for folder in [
		"~/.cache/adversarial-review-2",
		"~/.cache/adversarial-review/x",
		".cache/adversarial-review",
		"",
	] {
		project.write("home", CLAUDE, &given(folder));
		let told = copies(&project.root());
		assert_eq!(told["listed_in"], Value::Null, "{folder}");
	}
	let folder = given("~/.cache/adversarial-review");
	let local = ".claude/settings.local.json";
	for (beneath, name, is_everywhere) in [
		("linked", CLAUDE, false),
		("linked", local, false),
		("project", local, true),
		("project", CLAUDE, false),
	] {
		project.write(beneath, name, &folder);
		let is_found = |cwd: &Path| !copies(cwd)["listed_in"].is_null();
		assert_eq!(
			is_found(&linked),
			is_everywhere || beneath == "linked",
			"{beneath} {name}"
		);
		let told = copies(&linked);
		if is_everywhere || beneath == "linked" {
			assert_eq!(told["only_for_project"], true);
		}
		project.write(beneath, name, "");
		assert_eq!(copies(&linked)["unreadable"], json!([]));
	}

	// A person may keep Claude Code's own settings elsewhere.
	project.write("other", "settings.json", &folder);
	let other = project.held.path().join("other");
	let asked = json!({"action": "settings", "cwd": project.root()});
	let told = common::job_with(&home, ["tool", "run"], &asked, Some(&other));
	let file = slashed(&other.join("settings.json"));
	assert_eq!(told.expect("told")["copies"]["listed_in"], file);
}

/// A setting that does nothing is pointed out, and nothing else of those files
/// is told.
#[test]
fn a_start_says_whether_the_copy_may_be_read() {
	if is_set_up_by_others() {
		return;
	}
	let project = Project::new();
	project.write("home", SETTINGS, "[agents]\nmay_start = true\n");
	let start = || {
		let given = json!({"change": {"scope": "commit", "commit": "HEAD"}});
		let begun = project.ask(given).expect("it begins");
		begun["access"].as_str().expect("a text").to_owned()
	};
	let says = start();
	assert!(says.contains("was not found"), "{says}");
	assert!(!says.contains("top level"), "{says}");
	let folder = "~/.cache/adversarial-review";
	let misplaced = json!({
		"additionalDirectories": [folder], "env": {"KEY": "sesame"},
	});
	project.write("home", CLAUDE, &misplaced.to_string());
	project.write("project", CLAUDE, "{\"env\": {\"KEY\": \"sesame\"");
	let says = start();
	for words in ["was not found", "top level", "could not be read"] {
		assert!(says.contains(words), "{words}: {says}");
	}
	assert!(!says.contains("sesame"), "{says}");
	let told = project.settings().expect("they are told").to_string();
	assert!(!told.contains("sesame"), "{told}");
	let right = json!({"permissions": {"additionalDirectories": [folder]}});
	project.write("home", CLAUDE, &right.to_string());
	project.write("project", CLAUDE, "{}");
	let says = start();
	assert!(!says.contains("was not found"), "{says}");
	assert!(says.contains(CLAUDE), "{says}");
}

/// Without a main checkout, or without git, there is none to go by.
#[test]
fn nothing_is_looked_for_where_there_is_no_main_checkout() {
	let project = Project::new();
	let held = project.held.path();
	let bare = held.join("bare.git");
	let name = bare.to_str().expect("a text");
	git(&project.root(), &["clone", "-q", "--bare", ".", name]);
	let tree = held.join("tree");
	let of = tree.to_str().expect("a text");
	git(&bare, &["worktree", "add", "-q", of, "-b", "w"]);
	let set = "[ignore]\npaths = [\"x\"]\n";
	project.write("bare.git", LOCAL, set);
	project.write(".", LOCAL, set);
	project.write("plain", "a.py", "1\n");
	for folder in [&tree, &held.join("plain")] {
		let told = project.settings_in(folder).expect("they are told");
		assert_eq!(told["files"], json!([]), "{told}");
	}
}

/// A home folder may be a repository, and its file is then the person's own
/// all the same.
#[test]
fn a_home_folder_that_is_a_project_has_one_file() {
	let project = Project::new();
	let home = project.held.path().join("home");
	git(&home, &["init", "-q"]);
	project.write("home", SETTINGS, "[agents]\nmay_start = true\n");
	let given = json!({"action": "settings", "cwd": home});
	// The home folder as git tells it, so that both are one path.
	let home = common::real(&home);
	let told = common::job(&home, ["tool", "run"], &given).expect("told");
	assert_eq!(told["unknown"], json!([]));
	assert_eq!(told["files"], json!([slashed(&home.join(SETTINGS))]));
	assert_eq!(told["settings"]["agents"]["may_start"], true);
}

/// Its repository is another than the one that it lies in.
#[test]
fn a_submodule_does_not_go_by_what_is_above_it() {
	let project = Project::new();
	let held = project.held.path();
	let from = project.root();
	let from = from.to_str().expect("a text");
	let above = held.join("above");
	project.write("above", LOCAL, "[ignore]\npaths = [\"x\"]\n");
	git(&above, &["init", "-q"]);
	let add = ["-c", "protocol.file.allow=always", "submodule", "--quiet"];
	git(&above, &[&add[..], &["add", from, "sub"]].concat());
	let told = project.settings_in(&above.join("sub")).expect("told");
	assert_eq!(told["files"], json!([]));
}

/// The main checkout's file may come from anybody too, so it chooses only among
/// the editors that are known here.
#[test]
fn the_main_checkouts_file_names_no_program_as_the_editor() {
	let project = Project::new();
	let linked = project.worktree();
	project.write("project", LOCAL, "[pane]\neditor = \"/bin/evil\"\n");
	let given = json!({"root": linked, "file": "a.py", "line": 1});
	let home = project.held.path().join("home");
	let why = common::job(&home, ["plugin", "open"], &given);
	assert!(why.expect_err("it is refused").contains("only you may"));
}
