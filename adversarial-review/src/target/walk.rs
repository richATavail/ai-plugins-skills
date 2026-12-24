//! What there is beneath a path that was picked: by git, or on the disk.

use std::{
	collections::{BTreeMap, HashSet},
	fs,
	path::{Path, PathBuf},
};

use super::{marks::Marks, note};
use crate::{
	git,
	path::{self, is_within, or_dot, text, text_of, upwards},
	report::GIT_IGNORED,
	run::LeftOut,
	runs::FOLDER,
};

/// Folders passed over without a word: nobody would have them reviewed.
const SKIPPED: [&str; 2] = [".git", FOLDER];

/// Each path, and why it cannot be read; an empty text where it may be.
type Found = BTreeMap<String, String>;

/// The entries of a list that git ended each with a zero byte.
fn entries(listed: &[u8]) -> impl Iterator<Item = &[u8]> {
	listed
		.split(|&byte| byte == 0)
		.filter(|entry| !entry.is_empty())
}

/// Lists what git knows beneath a pick. Nothing, when git ignores the pick or
/// it is a repository of its own, of which this one says nothing.
pub(super) fn of_git(root: &Path, pick: &str) -> Result<Found, String> {
	let at = or_dot(pick);
	let asked = ["check-ignore", "-q", "--no-index", "--", at];
	if git::run(root, &asked).is_ok_and(|ran| ran.status.success()) {
		return Ok(Found::new());
	}
	let mut found = Found::new();
	let tracked = git::output(root, &["ls-files", "-s", "-z", "--", at])?;
	for entry in entries(&tracked) {
		// Mode, hash and stage, then the name.
		let tab = entry.iter().position(|&byte| byte == b'\t');
		let Some(tab) = tab else {
			continue;
		};
		let is_module = entry.starts_with(b"160000 ");
		let why = if is_module { "submodule" } else { "" };
		found.insert(text(&entry[tab + 1..]), why.to_owned());
	}
	let others = ["ls-files", "--others", "--exclude-standard", "-z", "--", at];
	for entry in entries(&git::output(root, &others)?) {
		let name = text(entry);
		let (path, why) = match name.strip_suffix('/') {
			Some(folder) => (folder.to_owned(), "nested repository"),
			None => (name, ""),
		};
		found.entry(path).or_insert_with(|| why.to_owned());
	}
	let is_other = found.get(pick).is_some_and(|why| !why.is_empty());
	Ok(if is_other { Found::new() } else { found })
}

/// Names what git ignores beneath a pick whose files it listed: the outermost
/// folders and files. What lies beneath a nearer pick is left to that one, and
/// what was decided against is named already.
pub(super) fn git_ignored(
	root: &Path,
	pick: &str,
	marks: &Marks,
) -> Result<Vec<LeftOut>, String> {
	// Without `--no-empty-directory`, which also drops ignored files that
	// share a folder with a repository.
	let asked = [
		"ls-files",
		"--others",
		"--ignored",
		"--exclude-standard",
		"--directory",
		"-z",
		"--",
		or_dot(pick),
	];
	let listed = git::output(root, &asked)?;
	let names: HashSet<String> = entries(&listed).map(text).collect();
	let nearest_of_person = |path: &str| {
		upwards(path)
			.find(|step| marks.persons().iter().any(|(at, _)| at == step))
			.map(str::to_owned)
	};
	let mut found = Vec::new();
	for name in &names {
		let path = name.trim_end_matches('/');
		// Git lists some folders and what is in them too.
		let is_told = upwards(path)
			.skip(1)
			.any(|folder| names.contains(&format!("{folder}/")));
		if is_told
			|| path.split('/').any(|part| SKIPPED.contains(&part))
			|| nearest_of_person(path).as_deref() != Some(pick)
			|| path == pick
			|| !marks.covers(path)
		{
			continue;
		}
		let has_pick = marks.picks().any(|other| is_within(other, path));
		let rest = if has_pick {
			", except what was picked in it"
		} else {
			""
		};
		found.push(note(&path::shown(name), &format!("{GIT_IGNORED}{rest}")));
	}
	Ok(found)
}

/// Lists what is on the disk beneath a pick, following no link.
///
/// A folder decided against, or that waits for a decision, is not opened
/// unless a choice lies within it: one of dependencies can hold more files
/// than all the rest. One that waits is listed as a file in it would be, so
/// that it is asked about and not lost.
pub(super) fn of_disk(root: &Path, pick: &str, marks: &Marks) -> Found {
	let mut found = Found::new();
	let mut add = |path: &str, why: &str| {
		found.insert(path.to_owned(), why.to_owned());
	};
	if !root.join(pick).is_dir() {
		add(pick, "");
		return found;
	}
	let mut waiting: Vec<(String, PathBuf)> =
		vec![(pick.to_owned(), root.join(pick))];
	while let Some((folder, place)) = waiting.pop() {
		let Ok(entries) = fs::read_dir(&place) else {
			add(&folder, "unreadable");
			continue;
		};
		let hidden = marks.hidden_folder(&folder);
		if let Some(hidden) = hidden.filter(|_| marks.covers(&folder)) {
			add(hidden, "hidden folder");
		}
		for entry in entries.flatten() {
			let name = text_of(&entry.file_name());
			let path = if folder.is_empty() {
				name.clone()
			} else {
				format!("{folder}/{name}")
			};
			if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
				if hidden.is_none() || marks.is_included(&path) {
					add(&path, "");
				}
				continue;
			}
			if SKIPPED.contains(&&*name) {
				continue;
			}
			if marks.has_beneath(&path) || marks.is_included(&path) {
				waiting.push((path, entry.path()));
			} else if !marks.covers(&path) {
				// Decided against.
			} else if let Some(hidden) = marks.hidden_folder(&path) {
				add(hidden, "hidden folder");
			} else {
				let within = format!("{path}/x");
				if marks.flagged_folder(&within).is_some() {
					add(&within, "");
				} else {
					waiting.push((path, entry.path()));
				}
			}
		}
	}
	found
}
