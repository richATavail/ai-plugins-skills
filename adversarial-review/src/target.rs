//! Works out which files a review of existing code is to read.
//!
//! A person picks files and folders and excludes others. The agent that runs
//! the review decides on folders that look like dependencies or build output.
//! The choice nearest to a file is the one that counts. Whatever is not read
//! is named with the reason, since a gap nobody is told of looks like a file
//! that was found good.

mod marks;
mod pattern;
mod walk;

use std::{
	collections::{BTreeMap, BTreeSet, HashMap},
	fs, io,
	path::{Path, PathBuf},
};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::{
	config::Settings,
	git,
	path::{self, is_within, or_dot, relative, upwards},
	run::{Exclusion, LeftOut, is_part_id},
	runs::FOLDER,
};
use marks::Marks;

/// Files that make a folder of build output beside them the likelier.
const MANIFESTS: [&str; 8] = [
	"package.json",
	"Cargo.toml",
	"pom.xml",
	"build.gradle",
	"build.gradle.kts",
	"pyproject.toml",
	"go.mod",
	"Podfile",
];

/// How much of a file is searched for a zero byte, which text has none of.
/// Git looks as far.
const PROBE: usize = 8000;

/// How many entries of a list are told. More would flood who reads them.
const LIST_LIMIT: usize = 400;

/// What to review, as it was asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
	/// The session's folder, which `paths` and `excludes` start from.
	pub cwd: PathBuf,
	/// What the person picked.
	pub paths: Vec<String>,
	/// What the person excluded.
	pub excludes: Vec<String>,
	/// Flagged folders the agent decided to review, from the root.
	pub keeps: Vec<String>,
	/// Folders the agent decided to leave out, from the root, and why.
	pub leave_outs: Vec<(String, String)>,
}

/// A file to review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
	/// Its path from the root.
	pub path: String,
	/// How many lines it has.
	pub lines: usize,
}

/// What a selection comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Measurement {
	/// The folder that reviewers may read, and that paths start from.
	pub root: PathBuf,
	/// Whether that is a git repository.
	pub is_git: bool,
	/// The commit checked out; empty without one.
	pub head: String,
	/// What the run's ID ends in: the short commit, `nocommit` or `nogit`.
	pub run_suffix: String,
	/// What the person picked, from the root, which is itself `.`.
	pub paths: Vec<String>,
	/// What was decided against, and by whom.
	pub excluded: Vec<Exclusion>,
	/// The files to review, by path.
	pub files: Vec<SourceFile>,
	/// Likely dependencies and build output that wait for a decision. Their
	/// files are not among `files`.
	pub flagged: Vec<LeftOut>,
	/// What cannot be reviewed.
	pub left_out: Vec<LeftOut>,
	/// What git ignores in the folders picked. A whole folder is one entry,
	/// and ends in `/`. Apart from `left_out`, whose few entries it would
	/// bury.
	pub git_ignored: Vec<LeftOut>,
}

/// A path and why it is named.
fn note(path: &str, reason: &str) -> LeftOut {
	LeftOut {
		path: path.to_owned(),
		reason: reason.to_owned(),
	}
}

/// Whether there is something at a path, be it a link that leads nowhere.
fn is_there(path: &Path) -> bool {
	fs::symlink_metadata(path).is_ok()
}

/// Finds the file or folder that a path names. A link to a folder becomes
/// that folder. A link to a file keeps its name, so that to exclude the link
/// does not exclude what it leads to.
fn locate(
	start: &Path,
	given: &str,
	home: Option<&Path>,
) -> Result<PathBuf, String> {
	let mut found = start.join(given);
	let of_home = given.strip_prefix("~/").or(given.strip_prefix(r"~\"));
	if let (Some(rest), Some(home), false) = (of_home, home, is_there(&found)) {
		found = home.join(rest);
	}
	if given.is_empty() || !is_there(&found) {
		return Err(format!("no such file or folder: {given}"));
	}
	if found.is_dir() {
		return Ok(path::as_stored(&path::real(&found)));
	}
	let (Some(above), Some(name)) = (found.parent(), found.file_name()) else {
		return Err(format!("no such file or folder: {given}"));
	};
	Ok(path::as_stored(&path::real(above).join(name)))
}

/// The folder that holds all of some others; `None` where none does, as on
/// two drives.
fn common(folders: &[PathBuf]) -> Option<PathBuf> {
	let (first, others) = folders.split_first()?;
	let holds_all =
		|folder: &&Path| others.iter().all(|one| one.starts_with(folder));
	first.ancestors().find(holds_all).map(Path::to_owned)
}

/// Chooses the root, and says whether it is a repository. Outside of one it
/// is the session's folder where that holds all that was picked, and else the
/// folder that does, so that reviewers are let into nothing wider.
fn choose_root(
	cwd: &Path,
	picks: &[PathBuf],
) -> Result<(PathBuf, bool), String> {
	let folders: Vec<PathBuf> = picks
		.iter()
		.map(|pick| {
			let above = pick.parent().filter(|_| !pick.is_dir());
			above.unwrap_or(pick).to_owned()
		})
		.collect();
	let common =
		common(&folders).ok_or("what was picked is on more than one drive")?;
	if let Some(root) = git::root(&common)? {
		return Ok((root, true));
	}
	let is_beneath = common.starts_with(cwd);
	Ok((if is_beneath { cwd.to_owned() } else { common }, false))
}

/// The commit checked out, whole and as a run's ID has it.
fn head(root: &Path) -> Result<(String, String), String> {
	let whole = git::run(root, &["rev-parse", "--verify", "-q", "HEAD"]);
	let Some(whole) = whole.ok().filter(|ran| ran.status.success()) else {
		return Ok((String::new(), "nocommit".to_owned()));
	};
	let short = git::output(root, &["rev-parse", "--short", "HEAD"])?;
	let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
	Ok((text(&whole.stdout), text(&short)))
}

/// Whether what a link leads to lies outside of the root.
fn leads_out(link: &Path, root: &Path) -> bool {
	let to = link.canonicalize().map(|_| path::real(link)).or_else(|_| {
		// It leads nowhere: by its words then.
		let above = link.parent().map(path::real).unwrap_or_default();
		fs::read_link(link).map(|to| above.join(to))
	});
	to.is_ok_and(|to| {
		let from_root = relative(&path::as_stored(&to), root);
		from_root == ".." || from_root.starts_with("../")
	})
}

/// Counts a file's lines, or says why it cannot be reviewed.
fn inspect(root: &Path, path: &str) -> Result<SourceFile, LeftOut> {
	let not = |reason: &str| Err(note(&path::shown(path), reason));
	if !path::is_listable(path) {
		return Err(note(&path::shown(path), "unsupported name"));
	}
	let full = root.join(path);
	if full.is_symlink() {
		if leads_out(&full, root) {
			return not("link outside the root");
		}
		if full.is_dir() {
			return not("link to a folder");
		}
	}
	let body = match fs::metadata(&full) {
		Ok(about) if !about.is_file() => return not("not a regular file"),
		Ok(_) => fs::read(&full),
		Err(error) => Err(error),
	};
	let body = match body {
		Ok(body) => body,
		Err(error) => {
			let is_gone = matches!(
				error.kind(),
				io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
			);
			return not(if is_gone {
				"missing from disk"
			} else {
				"unreadable"
			});
		}
	};
	if body[..body.len().min(PROBE)].contains(&0) {
		return not("binary");
	}
	let ends = body.iter().filter(|&&byte| byte == b'\n').count();
	let is_cut = body.last().is_some_and(|&byte| byte != b'\n');
	Ok(SourceFile {
		path: path.to_owned(),
		lines: ends + usize::from(is_cut),
	})
}

/// Says why a folder looks like dependencies or build output.
fn flag(root: &Path, folder: &str) -> LeftOut {
	let above = root.join(path::above(folder));
	let beside: Vec<&str> = MANIFESTS
		.into_iter()
		.filter(|name| above.join(name).is_file())
		.collect();
	let mut reason = format!("named {}", path::name(folder));
	if !beside.is_empty() {
		reason += &format!(", beside {}", beside.join(" and "));
	}
	note(folder, &reason)
}

/// Whether an entry of `[ignore].paths` covers a file.
fn covers(entry: &str, file: &str) -> bool {
	if entry.contains(['*', '?', '[']) {
		pattern::is_match(entry, file)
	} else {
		is_within(file, entry)
	}
}

/// Whether git tells what is in a pick, and not the disk.
pub(crate) fn is_by_git(root: &Path, pick: &str) -> bool {
	walk::of_git(root, pick).is_ok_and(|listed| !listed.is_empty())
}

/// Whether a person's settings leave a path out of every review.
pub(crate) fn is_ignored(settings: &Settings, path: &str) -> bool {
	settings.ignored.iter().any(|entry| covers(entry, path))
}

/// Every path that may be reviewed, with why it cannot be if that is known,
/// and what git ignores.
fn candidates(
	root: &Path,
	is_git: bool,
	marks: &Marks,
) -> Result<(BTreeMap<String, String>, Vec<LeftOut>), String> {
	let (mut found, mut ignored) = (BTreeMap::new(), Vec::new());
	for pick in marks.picks() {
		let mut listed = if is_git {
			walk::of_git(root, pick)?
		} else {
			BTreeMap::new()
		};
		if listed.is_empty() {
			listed = walk::of_disk(root, pick, marks);
		} else {
			ignored.extend(walk::git_ignored(root, pick, marks)?);
		}
		// A repository found within one pick may be a pick of its own.
		let is_own = |path: &str| path != pick && marks.is_picked(path);
		listed.retain(|path, why| why.is_empty() || !is_own(path));
		found.extend(listed);
	}
	// Whole folders first and what is nearest to the root: of a long list only
	// the beginning is read.
	ignored.sort_by_key(|one: &LeftOut| {
		let bare = one.path.trim_end_matches('/');
		let depth = bare.matches('/').count();
		(bare.len() == one.path.len(), depth, one.path.clone())
	});
	Ok((found, ignored))
}

/// Works out what a selection comes to. `home` is the person's own folder,
/// where their settings are.
///
/// # Errors
/// What is wrong with it: a path that is not there, two choices that go
/// against each other, settings that cannot be read, or nothing left to
/// review.
pub fn measure(
	selection: &Selection,
	home: Option<&Path>,
) -> Result<Measurement, String> {
	if selection.paths.is_empty() {
		return Err("at least one path is needed".into());
	}
	let cwd = path::as_stored(&path::real(&selection.cwd));
	let find = |given: &[String]| {
		let found = given.iter().map(|one| locate(&cwd, one, home));
		found.collect::<Result<Vec<_>, _>>()
	};
	let (picks, excludes) =
		(find(&selection.paths)?, find(&selection.excludes)?);
	let (root, is_git) = choose_root(&cwd, &picks)?;
	let settings = Settings::read(&root, home)?;
	let from_root = |path: &PathBuf| relative(path, &root);
	let marks = Marks::new(
		picks.iter().map(from_root).collect(),
		excludes.iter().map(from_root).collect(),
		selection,
		|given| Ok(relative(&locate(&root, given, home)?, &root)),
		settings.build_folders,
	)?;

	let (candidates, git_ignored) = candidates(&root, is_git, &marks)?;
	let (mut files, mut left_out) = (Vec::new(), Vec::new());
	let (mut flagged, mut ignoring) = (BTreeSet::new(), BTreeSet::new());
	for (path, reason) in &candidates {
		if !marks.covers(path) || path.split('/').any(|part| part == FOLDER) {
			continue;
		}
		let entries = settings.ignored.iter();
		let ignored: Vec<&String> =
			entries.filter(|entry| covers(entry, path)).collect();
		if !ignored.is_empty() {
			ignoring.extend(ignored);
			continue;
		}
		if let Some(folder) = marks.flagged_folder(path) {
			flagged.insert(folder.to_owned());
			continue;
		}
		if !reason.is_empty() {
			left_out.push(note(&path::shown(path), reason));
			continue;
		}
		match inspect(&root, path) {
			Ok(file) => files.push(file),
			Err(why) => left_out.push(why),
		}
	}
	if files.is_empty() && flagged.is_empty() {
		let why: String = left_out
			.iter()
			.take(3)
			.map(|one| format!("; {}: {}", one.path, one.reason))
			.collect();
		return Err(format!("nothing to review in what was picked{why}"));
	}
	let by_config = settings
		.ignored
		.iter()
		.filter(|entry| ignoring.contains(entry))
		.map(|entry| Exclusion {
			path: entry.clone(),
			by: "config".into(),
			reason: "ignored by configuration".into(),
		});
	let (head, run_suffix) = if is_git {
		head(&root)?
	} else {
		(String::new(), "nogit".to_owned())
	};
	Ok(Measurement {
		is_git,
		head,
		run_suffix,
		paths: marks.picks().map(|path| or_dot(path).to_owned()).collect(),
		excluded: marks.excluded().iter().cloned().chain(by_config).collect(),
		files,
		flagged: flagged.iter().map(|folder| flag(&root, folder)).collect(),
		left_out,
		git_ignored,
		root,
	})
}

impl Measurement {
	/// Names the set of files, to tell whether it is still the same one.
	#[must_use]
	pub fn scope(&self) -> String {
		let paths: Vec<&str> =
			self.files.iter().map(|file| &*file.path).collect();
		let digest = Sha256::digest(paths.join("\n"));
		let hex = digest.iter().map(|byte| format!("{byte:02x}"));
		hex.take(6).collect()
	}

	/// How many lines the files at these paths have.
	#[must_use]
	pub fn lines_of(&self, paths: &[String]) -> usize {
		let lines: HashMap<&str, usize> = self
			.files
			.iter()
			.map(|file| (&*file.path, file.lines))
			.collect();
		paths.iter().filter_map(|path| lines.get(&**path)).sum()
	}

	/// Files and lines of each folder, with all that lies beneath it.
	fn folders(&self) -> Value {
		let mut counts: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
		for file in &self.files {
			for folder in upwards(path::above(&file.path)) {
				let count = counts.entry(folder).or_default();
				count.0 += 1;
				count.1 += file.lines;
			}
		}
		counts
			.into_iter()
			.map(|(path, (files, lines))| {
				json!({"path": or_dot(path), "files": files, "lines": lines})
			})
			.collect()
	}

	/// What the agent that runs the review is told.
	#[must_use]
	pub fn told(&self) -> Value {
		let named = |notes: &[LeftOut], most: usize| -> Value {
			let some = notes.iter().take(most);
			some.map(|one| json!({"path": one.path, "reason": one.reason}))
				.collect()
		};
		let files = self.files.iter().take(LIST_LIMIT);
		let files: Value = files
			.map(|file| json!({"path": file.path, "lines": file.lines}))
			.collect();
		let excluded: Value = self
			.excluded
			.iter()
			.map(
				|one| json!({"path": one.path, "by": one.by, "reason": one.reason}),
			)
			.collect();
		let lines: usize = self.files.iter().map(|file| file.lines).sum();
		json!({
			"root": path::told(&self.root),
			"is_git": self.is_git,
			"head": self.head,
			"run_suffix": self.run_suffix,
			"paths": self.paths,
			"excluded": excluded,
			"flagged": named(&self.flagged, usize::MAX),
			"total": {"files": self.files.len(), "lines": lines},
			"directories": self.folders(),
			"files_listed": self.files.len().min(LIST_LIMIT),
			"files": files,
			"left_out_total": self.left_out.len(),
			"left_out_listed": self.left_out.len().min(LIST_LIMIT),
			"left_out": named(&self.left_out, LIST_LIMIT),
			"git_ignored_total": self.git_ignored.len(),
			"git_ignored_listed": self.git_ignored.len().min(LIST_LIMIT),
			"git_ignored": named(&self.git_ignored, LIST_LIMIT),
		})
	}
}

/// The files of each part of a target, by the part's ID.
pub type Parts = Vec<(String, Vec<String>)>;

/// Gives every file of a target to exactly one part. `given` has the files
/// and folders of each, from the root. The nearest counts, so that one part
/// can take a folder and another a folder within it.
///
/// # Errors
/// What would drop a file or have it reviewed twice, or a folder that still
/// waits for a decision.
pub fn divide(target: &Measurement, given: &Parts) -> Result<Parts, String> {
	if !target.flagged.is_empty() {
		let waiting: Vec<&str> =
			target.flagged.iter().map(|one| &*one.path).collect();
		let waiting = waiting.join(", ");
		return Err(format!("decide on these first: {waiting}"));
	}
	let mut parts: Parts = Vec::new();
	// In the order given, which is the order mistakes are told in.
	let mut owners: Vec<(String, usize)> = Vec::new();
	for (id, paths) in given {
		if !is_part_id(id) {
			return Err(format!("a part's ID must be P1, P2, ...: '{id}'"));
		}
		if paths.is_empty() {
			return Err(format!("the part {id} has no paths"));
		}
		let known = parts.iter().position(|(known, _)| known == id);
		let part = known.unwrap_or_else(|| {
			parts.push((id.clone(), Vec::new()));
			parts.len() - 1
		});
		for entry in paths {
			let path = relative(&target.root.join(entry), &target.root);
			if owners.iter().any(|(taken, _)| *taken == path) {
				let path = or_dot(&path);
				return Err(format!("in more than one part: {path}"));
			}
			owners.push((path, part));
		}
	}
	let mut used = vec![false; owners.len()];
	let mut missing = Vec::new();
	for file in &target.files {
		let nearest = upwards(&file.path)
			.find_map(|step| owners.iter().position(|(path, _)| path == step));
		if let Some(at) = nearest {
			used[at] = true;
			parts[owners[at].1].1.push(file.path.clone());
		} else {
			missing.push(&file.path);
		}
	}
	if let Some(at) = used.iter().position(|is_used| !is_used) {
		let path = &owners[at].0;
		let has_any =
			target.files.iter().any(|file| is_within(&file.path, path));
		let path = or_dot(path);
		return Err(if has_any {
			format!("other parts take all of: {path}")
		} else {
			format!("matches no file in scope: {path}")
		});
	}
	if let Some(first) = missing.first() {
		let more = match missing.len() - 1 {
			0 => String::new(),
			more => format!(" and {more} more"),
		};
		return Err(format!("not in any part: {first}{more}"));
	}
	Ok(parts)
}
