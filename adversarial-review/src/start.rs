//! Begins a run: its folder, with everything the reviewers and the report
//! need.
//!
//! `run.json` is written after the files it speaks of, and `current`, which
//! has the plugin's pane show the run, after that. When anything fails, the
//! folder is taken away again.

use std::{
	fs::{self, OpenOptions},
	io::{self, Write},
	path::{Path, PathBuf},
	time::{Duration, SystemTime},
};

use serde_json::{Value, json};

use crate::{
	between,
	brief::{Brief, Target},
	building::Building,
	config,
	exact::{State, Wanted},
	git,
	json::{self as lines, Object},
	pair,
	path::{is_within, relative, shown, text, told},
	place::Place,
	program::Program,
	run::{self, LeftOut},
	runs::{FOLDER, replace},
	second::Since,
	settings::Chosen,
	target::{Measurement, Parts},
	time::compact,
	writer::{self, Checked},
};

/// A person's own settings for a project, which git should not track.
const OWN_SETTINGS: &str = ".claude/adversarial-review.local.toml";

/// The files that any reviewer adds to.
const NOTES: [&str; 4] = [
	"findings.jsonl",
	"checks.jsonl",
	"not_checked.jsonl",
	"conclusions.jsonl",
];

/// What the person decided about a review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choices {
	/// The goal in their own words; empty for a blind review.
	pub goal: String,
	/// `none`, `argument` or `tracker`.
	pub goal_source: String,
	/// `generic` or `wovenspec`.
	pub variant: String,
	/// `base` or `deep`.
	pub mode: String,
	/// What it is done with.
	pub chosen: Chosen,
	/// Whether a session started it by itself, and not a person.
	pub is_by_session: bool,
	/// What is reviewed, in words.
	pub described: String,
	/// Where the run is kept.
	pub place: Place,
	/// What there is to run, for an exact state.
	pub program: Option<Program>,
	/// What holds for building.
	pub building: Building,
	/// The folders that a build may write to besides, each as a whole path.
	pub folders: Vec<String>,
	/// The earlier review, for a second look.
	pub since: Option<Since>,
	/// What the writer states of their own checks.
	pub checks: Vec<Checked>,
}

/// Which change is reviewed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
	/// The branch to compare with, from where this one left it; `None` for
	/// what is not committed yet.
	pub base: Option<String>,
	/// The only file or folder whose changes count, from the root.
	pub unit: Option<String>,
	/// The dimensions of a deep review, each with a reviewer of its own; empty
	/// for a base review.
	pub dimensions: Vec<String>,
}

/// A run that was begun on a change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Begun {
	/// Its folder.
	pub run: PathBuf,
	/// The project's root.
	pub root: PathBuf,
	/// The command that shows the change, for a shell at the root. It reads
	/// the same in a Unix shell and in PowerShell.
	pub diff_command: String,
	/// What git says of the change's size.
	pub stat: String,
	/// Files in it that git does not track, which the command does not show.
	pub untracked: Vec<String>,
}

/// Whether a character cannot stand between single quotes in every shell: it
/// would end them, which curly ones do in PowerShell, or be lost on the way.
fn is_odd(c: char) -> bool {
	matches!(c, '\'' | '"' | '‘'..='‛') || c.is_control()
}

/// Writes one path of a git command, from the root, so that it is the same
/// between single quotes in every shell. An odd character becomes a `?` for
/// each of its bytes, which is what matches them. `is_pattern` says whether
/// git's own pattern characters mean anything in the path.
fn pathspec(magic: &str, path: &str, is_pattern: bool) -> Vec<String> {
	let path = path.trim_end_matches(['/', '\\']);
	if !path.contains(is_odd) {
		let literal = if is_pattern { "" } else { ",literal" };
		return vec![format!(":(top{magic}{literal}){path}")];
	}
	let mut pattern = String::new();
	for c in path.chars() {
		match c {
			c if is_odd(c) => pattern.push_str(&"?".repeat(c.len_utf8())),
			'*' | '?' | '[' if !is_pattern => {
				pattern.extend(['[', c, ']']);
			}
			c => pattern.push(c),
		}
	}
	// A plain path covers what is beneath it, and a pattern does not.
	["", "/*"]
		.map(|beneath| format!(":(top{magic}){pattern}{beneath}"))
		.into()
}

/// The paths that git is to look at: the unit, less what is ignored. All start
/// from the root, wherever the command is run.
fn pathspecs(
	unit: Option<&str>,
	ignored: &[String],
) -> Result<Vec<String>, String> {
	let mut specs = match unit {
		Some(unit) if !unit.is_empty() => pathspec("", unit, false),
		_ => vec![":(top)".to_owned()],
	};
	for entry in ignored.iter().filter(|entry| !entry.trim().is_empty()) {
		let (magic, path) = entry
			.strip_prefix(":(")
			.and_then(|rest| rest.split_once(')'))
			.unwrap_or(("", entry));
		// It would be the root, and leave out everything.
		if path.trim_end_matches('/').is_empty() {
			return Err(format!("[ignore].paths: '{entry}' names no path"));
		}
		let words = || magic.split(',').map(str::trim);
		let is_pattern = !words().any(|word| word == "literal");
		let more: String = words()
			.filter(|word| !matches!(*word, "" | "literal" | "top"))
			.map(|word| format!(",{word}"))
			.collect();
		specs.extend(pathspec(&format!(",exclude{more}"), path, is_pattern));
	}
	Ok(specs)
}

/// The commit that a name stands for.
fn commit(root: &Path, name: &str) -> Result<String, String> {
	let name = format!("{name}^{{commit}}");
	let asked = ["rev-parse", "--verify", "-q", "--end-of-options", &name];
	let ran = git::run(root, &asked);
	let found = ran.ok().filter(|ran| ran.status.success());
	found
		.map(|ran| String::from_utf8_lossy(&ran.stdout).trim().to_owned())
		.ok_or_else(|| {
			let name = name.trim_end_matches("^{commit}");
			format!("there is no commit {name}")
		})
}

/// A file that a change touches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Touched {
	/// Its path from the root.
	pub(crate) path: String,
	/// How many lines came and went; `None` for a new file that git does not
	/// know yet, and for one that is no text.
	pub(crate) lines: Option<(usize, usize)>,
}

/// The commit a change is measured from: where the branch left `base`, or
/// without one the last.
fn beginning(root: &Path, base: Option<&str>) -> Result<String, String> {
	let head = commit(root, "HEAD").map_err(
		|_| "nothing is committed here yet; review files or folders instead",
	)?;
	let Some(base) = base else {
		return Ok(head);
	};
	let base = commit(root, base)?;
	let found = git::output(root, &["merge-base", &base, &head])?;
	Ok(String::from_utf8_lossy(&found).trim().to_owned())
}

/// The new files among what `git ls-files --others` lists, less those of the
/// review itself.
pub(crate) fn others(listed: &[u8]) -> Vec<String> {
	let names = listed.split(|&byte| byte == 0);
	names
		.map(|name| shown(&text(name)))
		.filter(|name| {
			!name.is_empty() && !is_within(name, FOLDER) && name != OWN_SETTINGS
		})
		.collect()
}

/// Asks git about the change since a commit, with the configured paths left
/// out.
pub(crate) fn about(
	root: &Path,
	specs: &[String],
	first: &[&str],
) -> Result<Vec<u8>, String> {
	let mut arguments = first.to_vec();
	arguments.push("--");
	arguments.extend(specs.iter().map(String::as_str));
	git::output_by_patterns(root, &arguments)
}

/// The files that a review of a change would be about, and how many commits
/// there are in it.
///
/// # Errors
/// As for [`on_change`].
pub(crate) fn touched(
	root: &Path,
	base: Option<&str>,
	home: Option<&Path>,
) -> Result<(Vec<Touched>, usize), String> {
	let from = beginning(root, base)?;
	let specs = pathspecs(None, &config::ignored(root, home)?)?;
	let asked = ["diff", "--numstat", "--no-renames", "-z", &from];
	let listed = about(root, &specs, &asked)?;
	let mut all = Vec::new();
	for entry in listed.split(|&byte| byte == 0) {
		let mut parts = entry.splitn(3, |&byte| byte == b'\t');
		let mut number = || -> Option<usize> {
			std::str::from_utf8(parts.next()?).ok()?.parse().ok()
		};
		let (came, went) = (number(), number());
		if let Some(name) = parts.next() {
			all.push(Touched {
				path: shown(&text(name)),
				lines: came.zip(went),
			});
		}
	}
	let asked = ["ls-files", "--others", "--exclude-standard", "-z"];
	let new = others(&about(root, &specs, &asked)?);
	all.extend(new.into_iter().map(|path| Touched { path, lines: None }));
	let range = format!("{from}..HEAD");
	let count = git::output(root, &["rev-list", "--count", &range])?;
	let count = String::from_utf8_lossy(&count).trim().parse();
	Ok((all, count.unwrap_or(0)))
}

/// The branch checked out, and the one it is compared with, as the skill
/// finds that: the remote's own, else `main`, else `master`.
pub(crate) fn branches(root: &Path) -> (Option<String>, Option<String>) {
	let named = |arguments: &[&str]| -> Option<String> {
		let ran = git::run(root, arguments).ok()?;
		let name = String::from_utf8(ran.stdout).ok()?.trim().to_owned();
		(ran.status.success() && !name.is_empty()).then_some(name)
	};
	let own = named(&["symbolic-ref", "--short", "-q", "HEAD"]);
	let remote = "refs/remotes/origin/HEAD";
	let remote = named(&["symbolic-ref", "--short", "-q", remote]);
	let short = remote
		.as_deref()
		.and_then(|one| one.strip_prefix("origin/"));
	let short = short.map(str::to_owned);
	let base = [short, remote, Some("main".into()), Some("master".into())]
		.into_iter()
		.flatten()
		.find(|name| commit(root, name).is_ok());
	(own, base)
}

/// Paths as a list, each a line.
fn listed(paths: &[String]) -> String {
	let lines = paths.iter().map(|path| format!("- `{path}`"));
	lines.collect::<Vec<_>>().join("\n")
}

/// Which change is reviewed and how large it is, as its reviewer is told.
fn change_in_words(
	root: &Path,
	base: Option<&str>,
	unit: Option<&str>,
	stat: &str,
	untracked: &[String],
) -> String {
	let mut words = match base {
		None => "What is not committed yet".to_owned(),
		Some(base) => {
			let own = branches(root).0;
			let own = own.map_or_else(String::new, |own| format!(" (`{own}`)"));
			format!(
				"All that changed since this branch{own} left `{base}`, \
				 committed or not"
			)
		}
	};
	if let Some(unit) = unit.filter(|unit| !unit.is_empty()) {
		words.push_str(&format!(", within `{unit}`"));
	}
	words.push('.');
	if !stat.trim().is_empty() {
		words.push_str(&format!("\n\n```\n{}\n```", stat.trim_end()));
	}
	if !untracked.is_empty() {
		words.push_str(&format!(
			"\n\nNew files that git does not track yet. The command below does \
			 not show them, so read them whole:\n\n{}",
			listed(untracked)
		));
	}
	words
}

/// Which code is reviewed and how much, as its reviewers are told.
fn code_in_words(target: &Measurement) -> String {
	let count = |count: usize, one: &str| {
		let ending = if count == 1 { "" } else { "s" };
		format!("{count} {one}{ending}")
	};
	let lines = target.files.iter().map(|file| file.lines).sum();
	let mut words = format!(
		"{}, {}, picked as:\n\n{}",
		count(target.files.len(), "file"),
		count(lines, "line"),
		listed(&target.paths)
	);
	if !target.excluded.is_empty() {
		let out = target.excluded.iter();
		let out = out.map(|one| format!("- `{}`: {}", one.path, one.reason));
		let out: Vec<String> = out.collect();
		words.push_str(&format!(
			"\n\nLeft out on purpose:\n\n{}",
			out.join("\n")
		));
	}
	words
}

/// The unit of a change as git has it, from the root.
fn unit_of(root: &Path, unit: Option<&str>) -> Result<Option<String>, String> {
	let unit = unit.map(|unit| relative(&root.join(unit), root));
	let out = unit
		.as_ref()
		.filter(|unit| *unit == ".." || unit.starts_with("../"));
	match out {
		Some(out) => Err(format!("{out} is outside of the project")),
		None => Ok(unit),
	}
}

/// The options that show git which paths count, for a shell.
fn quoted(specs: &[String]) -> String {
	let quoted: Vec<String> =
		specs.iter().map(|spec| format!("'{spec}'")).collect();
	quoted.join(" ")
}

/// A folder for a shell. A quote in its name ends the text in a Unix shell; on
/// Windows, where a name holds no double quote, both shells take those.
fn folder_quoted(folder: &Path) -> String {
	let folder = told(folder);
	if !folder.contains('\'') {
		format!("'{folder}'")
	} else if cfg!(windows) {
		format!("\"{folder}\"")
	} else {
		format!("'{}'", folder.replace('\'', r"'\''"))
	}
}

/// What came of beginning a run on an exact state.
pub(crate) enum Exactly {
	/// A run.
	Begun(Copied),
	/// Nothing was made, since the state is no other than its base. For a second
	/// look what is to be known of that, as in [`Copied::notes`].
	Nothing(Vec<String>),
}

/// A run that was begun on an exact state.
pub(crate) struct Copied {
	/// Its folder.
	pub(crate) run: PathBuf,
	/// The copy that its reviewer reads.
	pub(crate) copy: PathBuf,
	/// The command that shows the change, wherever it is run.
	pub(crate) diff_command: String,
	/// What git says of the change's size.
	pub(crate) stat: String,
	/// What the disk could not hold; empty for nothing.
	pub(crate) lacks: String,
	/// For a second look, what came since that nobody looks at, or that others
	/// did.
	pub(crate) notes: Vec<String>,
}

/// Begins a run on an exact state, unless that is no other than its base.
///
/// # Errors
/// Why it cannot be begun, with nothing left behind.
pub(crate) fn on_exact(
	state: State,
	wanted: &Wanted,
	choices: &Choices,
	home: Option<&Path>,
	now: SystemTime,
) -> Result<Exactly, String> {
	check_dimensions(&wanted.dimensions, choices)?;
	let root = state.root.clone();
	let unit = unit_of(&root, wanted.unit.as_deref())?;
	let ignored = config::ignored(&root, home)?;
	let specs = pathspecs(unit.as_deref(), &ignored)?;
	let (base, tree) = (state.base.clone(), state.tree.clone());
	let asked = [
		"diff",
		"--no-color",
		"--no-ext-diff",
		"--stat",
		&base,
		&tree,
	];
	let stat = about(&root, &specs, &asked)?;
	let stat = String::from_utf8_lossy(&stat).into_owned();
	let (mut notes, mut gap) = (Vec::new(), String::new());
	let mut since = choices.since.clone();
	if let Some(since) = &mut since {
		if wanted.since.is_some() {
			notes = between::merges(since, &state, &specs);
		} else {
			// A base was given.
			gap = between::gap(since, &state, &specs);
			notes.extend((!gap.is_empty()).then(|| gap.clone()));
			since.is_apart = state.tree_of(&base)? != since.tree;
		}
		notes.extend(between::merging(&state, &specs));
	}
	if stat.trim().is_empty() {
		return Ok(Exactly::Nothing(notes));
	}
	let diff_command = format!(
		"git -C {} diff {base} {tree} -- {}",
		folder_quoted(&root),
		quoted(&specs)
	);
	let mut scope = state.words();
	if let Some(unit) = unit.filter(|unit| !unit.is_empty()) {
		scope.push_str(&format!(", within `{unit}`"));
	}
	scope.push_str(&format!(".\n\n```\n{}\n```", stat.trim_end()));
	let (copy, clashes) = state.copy()?;
	let lacks = if clashes.is_empty() {
		String::new()
	} else {
		format!(
			"The copy has only one file for names that are the same to this \
			 disk: {}.",
			clashes.join("; ")
		)
	};
	if !lacks.is_empty() {
		scope.push_str(&format!("\n\n{lacks} Ask git for the others."));
	}
	let kept = state.kept(&copy, &specs);
	let patch = state.patch(&specs)?;
	let suffix = tree.get(..7).unwrap_or(&tree);
	let run = begin(&choices.place, suffix, now, |run| {
		empty(run, &NOTES)?;
		let brief = Brief {
			run,
			root: &copy,
			target: Target::Exact {
				command: &diff_command,
				repository: &root,
			},
			scope: &scope,
			goal: &choices.goal,
			is_wovenspec: choices.variant == "wovenspec",
			chosen: &choices.chosen,
			program: choices.program.as_ref(),
			building: &choices.building,
			folders: &choices.folders,
			since: since.as_ref(),
			checks: &choices.checks,
			ignored: &ignored,
		};
		replace(&run.join("brief.md"), &brief.text())?;
		let path = run.join("change.patch");
		fs::write(&path, &patch).map_err(|error| failed(&path, &error))?;
		let mut more = Object::new();
		more.insert("exact".into(), kept.clone().into());
		if let Some(since) = &choices.since {
			more.insert("since".into(), since.run_id.clone().into());
			if !since.other.is_empty() {
				more.insert("since_other".into(), since.other.clone().into());
			}
			if !gap.is_empty() {
				more.insert("since_gap".into(), gap.clone().into());
			}
			for (name, text) in since.files() {
				replace(&run.join(name), &text)?;
			}
		}
		if let Some(program) = &choices.program {
			more.insert("program".into(), program.kept());
		}
		facts(run, choices, &base, &wanted.dimensions, more)
	})?;
	state.keep(&run).inspect_err(|_| {
		// It was made here a moment ago, and nobody was told of it.
		let _ = fs::remove_dir_all(&run);
	})?;
	Ok(Exactly::Begun(Copied {
		run,
		copy,
		diff_command,
		stat,
		lacks,
		notes,
	}))
}

/// Begins a run on a change; `None`, with nothing made, where there is
/// nothing to review.
///
/// # Errors
/// Why it cannot be begun, with nothing left behind.
pub fn on_change(
	cwd: &Path,
	change: &Change,
	choices: &Choices,
	home: Option<&Path>,
	now: SystemTime,
) -> Result<Option<Begun>, String> {
	check_dimensions(&change.dimensions, choices)?;
	let root = git::root(cwd)?
		.ok_or("this is no git repository, so there is no change to review")?;
	let from = beginning(&root, change.base.as_deref())?;
	let unit = unit_of(&root, change.unit.as_deref())?;
	let ignored = config::ignored(&root, home)?;
	let specs = pathspecs(unit.as_deref(), &ignored)?;
	let asked = |first: &[&str]| about(&root, &specs, first);
	let stat = asked(&["diff", "--no-color", "--stat", &from])?;
	let stat = String::from_utf8_lossy(&stat).into_owned();
	let new = asked(&["ls-files", "--others", "--exclude-standard", "-z"])?;
	let untracked = others(&new);
	if stat.trim().is_empty() && untracked.is_empty() {
		return Ok(None);
	}
	let short = git::output(&root, &["rev-parse", "--short", "HEAD"])?;
	let suffix = String::from_utf8_lossy(&short).trim().to_owned();
	let diff_command = format!("git diff {from} -- {}", quoted(&specs));
	let scope = change_in_words(
		&root,
		change.base.as_deref(),
		unit.as_deref(),
		&stat,
		&untracked,
	);
	let run = begin(&choices.place, &suffix, now, |run| {
		empty(run, &NOTES)?;
		let brief = Brief {
			run,
			root: &root,
			target: Target::Change(&diff_command),
			scope: &scope,
			goal: &choices.goal,
			is_wovenspec: choices.variant == "wovenspec",
			chosen: &choices.chosen,
			program: choices.program.as_ref(),
			building: &choices.building,
			folders: &choices.folders,
			since: choices.since.as_ref(),
			checks: &choices.checks,
			ignored: &ignored,
		};
		replace(&run.join("brief.md"), &brief.text())?;
		facts(run, choices, &from, &change.dimensions, Object::new())
	})?;
	Ok(Some(Begun {
		run,
		diff_command,
		root,
		stat,
		untracked,
	}))
}

/// Refuses dimensions where there are to be none, and the other way around.
fn check_dimensions(names: &[String], choices: &Choices) -> Result<(), String> {
	if names.is_empty() == (choices.mode == "deep") {
		return Err("a deep review, and no other, names its dimensions".into());
	}
	if names.iter().any(|name| name.trim().is_empty()) {
		return Err("a dimension has no name".into());
	}
	Ok(())
}

/// Begins a run on existing code. `parts` is what [`divide`] made of `target`,
/// and `dimensions` names those of a deep review, each of which is a
/// reviewer's for every part. `ignored` is what the settings leave out.
///
/// [`divide`]: crate::target::divide
///
/// # Errors
/// Why it cannot be begun, with nothing left behind.
pub fn on_code(
	target: &Measurement,
	parts: &Parts,
	dimensions: &[String],
	choices: &Choices,
	ignored: &[String],
	now: SystemTime,
) -> Result<PathBuf, String> {
	check_dimensions(dimensions, choices)?;
	let scope = code_in_words(target);
	begin(&choices.place, &target.run_suffix, now, |run| {
		empty(run, &NOTES)?;
		empty(run, &["coverage.jsonl"])?;
		lists(run, target, parts)?;
		let brief = Brief {
			run,
			root: &target.root,
			target: Target::Path {
				is_git: target.is_git,
			},
			scope: &scope,
			goal: &choices.goal,
			is_wovenspec: choices.variant == "wovenspec",
			chosen: &choices.chosen,
			program: choices.program.as_ref(),
			building: &choices.building,
			folders: &choices.folders,
			since: choices.since.as_ref(),
			checks: &choices.checks,
			ignored,
		};
		replace(&run.join("brief.md"), &brief.text())?;
		let reviewers = parts.iter().flat_map(|(id, _)| {
			let files = format!("parts/{id}.txt");
			let names = if dimensions.is_empty() {
				vec![id.clone()]
			} else {
				(1..=dimensions.len())
					.map(|n| format!("{id}-D{n}"))
					.collect()
			};
			names
				.into_iter()
				.map(move |name| json!({"id": name, "files": files}))
		});
		let excluded: Value = target
			.excluded
			.iter()
			.map(
				|one| json!({"path": one.path, "by": one.by, "reason": one.reason}),
			)
			.collect();
		let mut more = Object::new();
		more.insert("target".into(), "path".into());
		more.insert("paths".into(), json!(target.paths));
		more.insert("excluded".into(), excluded);
		let reviewers: Vec<Value> = reviewers.collect();
		more.insert("agents".into(), reviewers.len().into());
		more.insert("reviewers".into(), reviewers.into());
		facts_with(run, choices, &target.head, more)
	})
}

/// Writes the lists of what is reviewed, by whom, and of what is not.
fn lists(
	run: &Path,
	target: &Measurement,
	parts: &Parts,
) -> Result<(), String> {
	let folder = run.join("parts");
	fs::create_dir(&folder).map_err(|error| failed(&folder, &error))?;
	let listed = |paths: &[String]| -> String {
		paths.iter().flat_map(|path| [path, "\n"]).collect()
	};
	for (id, paths) in parts {
		replace(&folder.join(format!("{id}.txt")), &listed(paths))?;
	}
	let all: Vec<String> =
		target.files.iter().map(|file| file.path.clone()).collect();
	replace(&run.join("scope.txt"), &listed(&all))?;
	let noted = |notes: &[LeftOut]| -> String {
		let line = |one: &LeftOut| {
			let mut object = Object::new();
			object.insert("path".into(), one.path.clone().into());
			object.insert("reason".into(), one.reason.clone().into());
			lines::line(&object)
		};
		notes.iter().map(line).collect()
	};
	replace(&run.join("left_out.jsonl"), &noted(&target.left_out))?;
	replace(&run.join("git_ignored.jsonl"), &noted(&target.git_ignored))
}

/// Says that something could not be made.
fn failed(path: &Path, error: &io::Error) -> String {
	format!("{} could not be made: {error}", path.display())
}

/// Makes files with nothing in them. One that is missing is an error to the
/// report, and an empty one a review that found nothing.
fn empty(run: &Path, names: &[&str]) -> Result<(), String> {
	names
		.iter()
		.try_for_each(|name| replace(&run.join(name), ""))
}

/// Writes `run.json` for a change, with more fields.
fn facts(
	run: &Path,
	choices: &Choices,
	base: &str,
	dimensions: &[String],
	mut more: Object,
) -> Result<(), String> {
	more.insert("agents".into(), dimensions.len().max(1).into());
	if !dimensions.is_empty() {
		let named = dimensions.iter().zip(1..);
		// Not among `reviewers`: each of those has a list of files, and an
		// older copy of this program refuses one without.
		let reviewers = named
			.map(|(name, n)| json!({"id": format!("D{n}"), "dimension": name}));
		more.insert("dimension_reviewers".into(), reviewers.collect());
	}
	facts_with(run, choices, base, more)
}

/// Writes `run.json`, with more fields.
fn facts_with(
	run: &Path,
	choices: &Choices,
	base: &str,
	more: Object,
) -> Result<(), String> {
	if !choices.checks.is_empty() {
		let checks = writer::lines(&choices.checks);
		replace(&run.join(writer::FILE), &checks)?;
	}
	let is_blind = choices.goal.trim().is_empty();
	if is_blind != (choices.goal_source == "none") {
		return Err("a goal needs a source, and no goal the source none".into());
	}
	let id = run.file_name().unwrap_or_default().to_string_lossy();
	let mut facts = Object::new();
	let mut add = |key: &str, value: &str| {
		facts.insert(key.to_owned(), value.into());
	};
	add("run_id", &id);
	add("variant", &choices.variant);
	add("review", if is_blind { "blind" } else { "goal-checked" });
	add("mode", &choices.mode);
	add("scope", &choices.described);
	add("base_commit", base);
	add("reviewer_model", &choices.chosen.model);
	add("reviewer_effort", &choices.chosen.effort);
	if !choices.chosen.profile.is_empty() {
		add("profile", &choices.chosen.profile);
	}
	let by = if choices.is_by_session {
		"session"
	} else {
		"person"
	};
	add("started_by", by);
	add("goal_source", &choices.goal_source);
	add("goal", if is_blind { "" } else { &choices.goal });
	add("state", "running");
	if choices.place.is_shared() {
		if let Some(worktree) = choices.place.elsewhere() {
			add("worktree", &worktree);
		}
		if let Some(branch) = branches(&choices.place.root).0 {
			add("branch", &branch);
		}
	}
	if choices.mode == "deep" {
		facts.insert("marks_verified".into(), true.into());
	}
	if let Some(kept) = choices.building.kept() {
		facts.insert("building".into(), kept);
	}
	facts.extend(more);
	let text = lines::line(&facts);
	// Whoever reads it later refuses the same things.
	run::facts(&text)?;
	replace(&run.join("run.json"), &text)
}

/// Makes a run's folder and has it filled, then names it as the current one.
fn begin(
	place: &Place,
	suffix: &str,
	now: SystemTime,
	fill: impl Fn(&Path) -> Result<(), String>,
) -> Result<PathBuf, String> {
	let out = &place.out;
	fs::create_dir_all(out).map_err(|error| failed(out, &error))?;
	hide(out.parent().unwrap_or(out))?;
	let mut at = now;
	let run = loop {
		let name = format!("{}-{suffix}", compact(at));
		// Nor is its name to be that of one in another worktree.
		let mut others = place.folders.iter().filter(|other| *other != out);
		if others.any(|other| other.join(&name).exists()) {
			at += Duration::from_secs(1);
			continue;
		}
		let run = out.join(name);
		match fs::create_dir(&run) {
			Ok(()) => break run,
			// Another was begun within this second.
			Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
				at += Duration::from_secs(1);
			}
			Err(error) => return Err(failed(&run, &error)),
		}
	};
	// One of this name that was deleted by hand may have left it.
	pair::clear_aside(&run);
	let id = run.file_name().unwrap_or_default().to_string_lossy();
	fill(&run)
		.and_then(|()| replace(&out.join("current"), &format!("{id}\n")))
		.inspect_err(|_| {
			// It was made here a moment ago, and nobody was told of it.
			let _ = fs::remove_dir_all(&run);
		})?;
	Ok(run)
}

/// Has git pass over the runs and the person's own settings, in this copy of
/// the repository alone.
fn hide(root: &Path) -> Result<(), String> {
	let asked = ["rev-parse", "--git-path", "info/exclude"];
	let Some(found) =
		git::root(root)?.and_then(|_| git::output(root, &asked).ok())
	else {
		return Ok(());
	};
	let path = root.join(String::from_utf8_lossy(&found).trim_end());
	let before = match fs::read(&path) {
		Err(error) if error.kind() != io::ErrorKind::NotFound => {
			return Err(format!(
				"{} could not be read: {error}",
				path.display()
			));
		}
		before => before.unwrap_or_default(),
	};
	let known: Vec<&[u8]> = before
		.split(|&byte| byte == b'\n')
		.map(|line| line.strip_suffix(b"\r").unwrap_or(line))
		.collect();
	let runs = format!("{FOLDER}/");
	let missing: String = [&*runs, OWN_SETTINGS]
		.into_iter()
		.filter(|line| !known.contains(&line.as_bytes()))
		.flat_map(|line| [line, "\n"])
		.collect();
	if missing.is_empty() {
		return Ok(());
	}
	let is_cut = before.last().is_some_and(|&byte| byte != b'\n');
	let missing = if is_cut {
		format!("\n{missing}")
	} else {
		missing
	};
	// Only ever added to: the other lines are the person's.
	path.parent()
		.map_or(Ok(()), fs::create_dir_all)
		.and_then(|()| OpenOptions::new().create(true).append(true).open(&path))
		.and_then(|mut file| file.write_all(missing.as_bytes()))
		.map_err(|error| failed(&path, &error))
}
