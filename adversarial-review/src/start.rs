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
	config, git,
	json::{self as lines, Object},
	path::{is_within, relative, shown, text},
	run::{self, LeftOut},
	runs::{FOLDER, replace},
	target::{Measurement, Parts},
	time::compact,
};

/// A person's own settings for a project, which git should not track.
const OWN_SETTINGS: &str = ".claude/adversarial-review.local.toml";

/// What the person decided about a review.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
	/// The goal in their own words; empty for a blind review.
	pub goal: String,
	/// `none`, `argument` or `tracker`.
	pub goal_source: String,
	/// `generic` or `wovenspec`.
	pub variant: String,
	/// `base` or `deep`.
	pub mode: String,
	/// The model that reviews.
	pub reviewer_model: String,
	/// What is reviewed, in words.
	pub described: String,
}

/// Which change is reviewed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
	/// The branch to compare with, from where this one left it; `None` for
	/// what is not committed yet.
	pub base: Option<String>,
	/// The only file or folder whose changes count, from the root.
	pub unit: Option<String>,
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
	let root = git::root(cwd)?
		.ok_or("this is no git repository, so there is no change to review")?;
	let head = commit(&root, "HEAD").map_err(
		|_| "nothing is committed here yet; review files or folders instead",
	)?;
	let from = match &change.base {
		None => head,
		Some(base) => {
			let base = commit(&root, base)?;
			let found = git::output(&root, &["merge-base", &base, &head])?;
			String::from_utf8_lossy(&found).trim().to_owned()
		}
	};
	let unit = change.unit.as_deref();
	let unit = unit.map(|unit| relative(&root.join(unit), &root));
	if let Some(out) = unit
		.as_ref()
		.filter(|unit| *unit == ".." || unit.starts_with("../"))
	{
		return Err(format!("{out} is outside of the project"));
	}
	let specs = pathspecs(unit.as_deref(), &config::ignored(&root, home)?)?;
	let asked = |first: &[&str]| {
		let mut arguments = first.to_vec();
		arguments.push("--");
		arguments.extend(specs.iter().map(String::as_str));
		git::output_by_patterns(&root, &arguments)
	};
	let stat = asked(&["diff", "--no-color", "--stat", &from])?;
	let stat = String::from_utf8_lossy(&stat).into_owned();
	let others = asked(&["ls-files", "--others", "--exclude-standard", "-z"])?;
	let untracked: Vec<String> = others
		.split(|&byte| byte == 0)
		.map(|name| shown(&text(name)))
		.filter(|name| {
			!name.is_empty() && !is_within(name, FOLDER) && name != OWN_SETTINGS
		})
		.collect();
	if stat.trim().is_empty() && untracked.is_empty() {
		return Ok(None);
	}
	let short = git::output(&root, &["rev-parse", "--short", "HEAD"])?;
	let suffix = String::from_utf8_lossy(&short).trim().to_owned();
	let run = begin(&root, &suffix, now, |run| {
		empty(run, &["findings.jsonl", "checks.jsonl"])?;
		facts(run, choices, &from)
	})?;
	let quoted: Vec<String> =
		specs.iter().map(|spec| format!("'{spec}'")).collect();
	Ok(Some(Begun {
		run,
		diff_command: format!("git diff {from} -- {}", quoted.join(" ")),
		root,
		stat,
		untracked,
	}))
}

/// Begins a run on existing code. `parts` is what [`divide`] made of `target`,
/// and `dimensions` how many a deep review has, each of which is a reviewer's
/// for every part.
///
/// [`divide`]: crate::target::divide
///
/// # Errors
/// Why it cannot be begun, with nothing left behind.
pub fn on_code(
	target: &Measurement,
	parts: &Parts,
	dimensions: usize,
	choices: &Choices,
	now: SystemTime,
) -> Result<PathBuf, String> {
	if (choices.mode == "deep") != (dimensions > 0) {
		return Err(
			"a deep review, and no other, has a number of dimensions".into()
		);
	}
	begin(&target.root, &target.run_suffix, now, |run| {
		empty(run, &["findings.jsonl", "checks.jsonl", "coverage.jsonl"])?;
		lists(run, target, parts)?;
		let reviewers = parts.iter().flat_map(|(id, _)| {
			let files = format!("parts/{id}.txt");
			let names = if dimensions == 0 {
				vec![id.clone()]
			} else {
				(1..=dimensions).map(|n| format!("{id}-D{n}")).collect()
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
		more.insert("reviewers".into(), reviewers.collect());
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

/// Writes `run.json` for a change.
fn facts(run: &Path, choices: &Choices, base: &str) -> Result<(), String> {
	facts_with(run, choices, base, Object::new())
}

/// Writes `run.json`, with more fields for existing code.
fn facts_with(
	run: &Path,
	choices: &Choices,
	base: &str,
	more: Object,
) -> Result<(), String> {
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
	add("reviewer_model", &choices.reviewer_model);
	add("goal_source", &choices.goal_source);
	add("goal", if is_blind { "" } else { &choices.goal });
	add("state", "running");
	facts.extend(more);
	let text = lines::line(&facts);
	// Whoever reads it later refuses the same things.
	run::facts(&text)?;
	replace(&run.join("run.json"), &text)
}

/// Makes a run's folder and has it filled, then names it as the current one.
fn begin(
	root: &Path,
	suffix: &str,
	now: SystemTime,
	fill: impl Fn(&Path) -> Result<(), String>,
) -> Result<PathBuf, String> {
	let out = root.join(FOLDER);
	fs::create_dir_all(&out).map_err(|error| failed(&out, &error))?;
	hide(root)?;
	let mut at = now;
	let run = loop {
		let run = out.join(format!("{}-{suffix}", compact(at)));
		match fs::create_dir(&run) {
			Ok(()) => break run,
			// Another was begun within this second.
			Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
				at += Duration::from_secs(1);
			}
			Err(error) => return Err(failed(&run, &error)),
		}
	};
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
