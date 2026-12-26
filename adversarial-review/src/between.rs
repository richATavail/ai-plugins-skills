//! What lies between the state that an earlier review saw and a second look:
//! what nobody looks at, and what others' work a merge brought into the change.
//!
//! What nobody looks at is found by the states alone, file by file, since a
//! base may lie anywhere. That a merge came in only the history can say. None
//! of it stands in the way of a start: it is told, so that whoever starts one
//! knows what is reviewed before it costs anything.

use std::{collections::HashMap, fs, path::Path};

use crate::{exact::State, git, second::Since, start::about};

/// How many merges are named.
const NAMED: usize = 5;

/// How many characters of a commit's id name it.
const SHORT: usize = 12;

/// What git prints; `None` where it prints nothing or refuses.
fn asked(root: &Path, asked: &[&str]) -> Option<String> {
	let ran = git::run(root, asked).ok()?;
	let text = String::from_utf8_lossy(&ran.stdout).trim().to_owned();
	(ran.status.success() && !text.is_empty()).then_some(text)
}

/// Whether one commit is in the history of another, or is that one; `None`
/// where git cannot say.
fn is_before(root: &Path, one: &str, other: &str) -> Option<bool> {
	let words = ["merge-base", "--is-ancestor", one, other];
	match git::run(root, &words).ok()?.status.code() {
		Some(0) => Some(true),
		Some(1) => {
			// Where a part of the history is missing, the one may be in that.
			let is_cut = asked(root, &["rev-parse", "--is-shallow-repository"]);
			(is_cut.as_deref() == Some("false")).then_some(false)
		}
		_ => None,
	}
}

/// The oldest of some commits whose files are those of a tree.
fn holding(root: &Path, commits: &str, tree: &str) -> Option<String> {
	let words = ["log", "--format=%H %T", commits, "--"];
	let listed = asked(root, &words)?;
	let mut all = listed.lines().filter_map(|line| line.split_once(' '));
	all.rfind(|(_, its)| *its == tree)
		.map(|(id, _)| id.to_owned())
}

/// How many lines of each file differ between two states, by its name as git
/// has it.
fn differing(
	root: &Path,
	specs: &[String],
	from: &str,
	to: &str,
) -> Result<HashMap<Vec<u8>, usize>, String> {
	let words = [
		"diff",
		"--numstat",
		"--no-renames",
		"--no-ext-diff",
		"-z",
		from,
		to,
	];
	let listed = about(root, specs, &words)?;
	let one = |entry: &[u8]| {
		let mut parts = entry.splitn(3, |&byte| byte == b'\t');
		// Of what is no text git gives no number.
		let mut number = || -> Option<usize> {
			let number = std::str::from_utf8(parts.next()?).ok()?;
			Some(number.parse().unwrap_or(0))
		};
		let lines = number()? + number()?;
		Some((parts.next()?.to_owned(), lines))
	};
	Ok(listed.split(|&byte| byte == 0).filter_map(one).collect())
}

/// How much that is, such as `2 files and 30 changed lines`; `None` for no
/// file.
fn size(lines: impl IntoIterator<Item = usize>) -> Option<String> {
	let (mut files, mut sum) = (0_usize, 0_usize);
	for lines in lines {
		files += 1;
		sum += lines;
	}
	let many = |count: usize| if count == 1 { "" } else { "s" };
	(files > 0).then(|| {
		format!(
			"{files} file{} and {sum} changed line{}",
			many(files),
			many(sum)
		)
	})
}

/// How much differs between two states, in words.
fn between(root: &Path, specs: &[String], from: &str, to: &str) -> String {
	match differing(root, specs, from, to) {
		Ok(all) => size(all.into_values()).unwrap_or_else(|| "nothing".into()),
		Err(_) => "an unknown part".into(),
	}
}

/// How much came in between the state that the earlier review saw and a base,
/// and is in neither review; `None` for nothing.
///
/// The earlier one saw what changed from its base to its state, and the new one
/// sees what changed from the given base. A file is in question if it is
/// another now than the earlier one saw it. The new one sees all of that if the
/// file changed since the given base, and that base is older, or has the file as
/// it was before both. Else what is unseen is no more than the given base
/// differs from either.
fn unseen(
	since: &Since,
	state: &State,
	specs: &[String],
) -> Result<Option<String>, String> {
	let of = |from: &str, to: &str| differing(&state.root, specs, from, to);
	let changed = of(&since.tree, &state.tree)?;
	let from_state = of(&since.tree, &state.base)?;
	let from_base = of(&since.base, &state.base)?;
	let now = of(&state.base, &state.tree)?;
	let is_older = is_older(since, state);
	let lines = from_state.iter().filter_map(|(name, lines)| {
		if !changed.contains_key(name) {
			return None;
		}
		match from_base.get(name) {
			_ if is_older && now.contains_key(name) => None,
			Some(other) => Some(*lines.min(other)),
			None if now.contains_key(name) => None,
			// What was reviewed is gone.
			None => Some(*lines),
		}
	});
	Ok(size(lines))
}

/// Whether a base that was given is older than what the earlier review was
/// made on, so that all that came after it counts for the change.
fn is_older(since: &Since, state: &State) -> bool {
	let root = &state.root;
	let on = [&since.head, &since.base];
	let mut on = on.into_iter().filter(|one| !one.is_empty());
	on.any(|on| {
		is_before(root, &state.base, on)
			.unwrap_or_else(|| holding(root, on, &state.base).is_some())
	})
}

/// What lies between the state that the earlier review saw and a base that was
/// given, which nobody looks at; empty for nothing.
pub(crate) fn gap(since: &Since, state: &State, specs: &[String]) -> String {
	let id = &since.run_id;
	match unseen(since, state, specs) {
		Ok(None) => String::new(),
		Ok(Some(size)) => format!(
			"Between the state that {id} saw and this base are {size}, which \
			 this review does not look at."
		),
		Err(_) => format!(
			"What lies between the state that {id} saw and this base is not \
			 looked at, and how much that is is not known."
		),
	}
}

/// Where the work that the earlier review saw is in the history.
enum Seen {
	/// In this commit, and all after it came since.
	At(String),
	/// The branch does not hold it as it was, in this many commits since.
	Rewritten(String),
	/// Nobody can say.
	Unknown,
}

/// Finds it in the history of the commit that the new state was made on.
fn seen_at(since: &Since, state: &State) -> Seen {
	let (root, before, now) = (&state.root, &since.head, &state.head);
	if now.is_empty() {
		return Seen::Unknown;
	}
	if before.is_empty() {
		// Before that was kept only a commit that holds the state tells.
		let found = holding(root, now, &since.tree);
		return found.map_or(Seen::Unknown, Seen::At);
	}
	let range = format!("{before}..{now}");
	let count = || asked(root, &["rev-list", "--count", &range]);
	match is_before(root, before, now) {
		None => return Seen::Unknown,
		Some(false) => {
			return Seen::Rewritten(count().unwrap_or_else(|| "some".into()));
		}
		Some(true) => {}
	}
	let its = asked(root, &["rev-parse", &format!("{before}^{{tree}}")]);
	if before == now || its.as_ref() == Some(&since.tree) {
		return Seen::At(before.clone());
	}
	// It was not committed yet, and may be by now.
	if let Some(found) = holding(root, &range, &since.tree) {
		return Seen::At(found);
	}
	Seen::Rewritten(count().unwrap_or_else(|| "some".into()))
}

/// The merges on the way from a commit back to an earlier one, the last first,
/// each with the parent by which the way goes on. What a merge brought is what
/// it has more than that. The way is by first parents where it can be.
fn merges_after(root: &Path, seen: &str, now: &str) -> Vec<(String, String)> {
	let range = format!("{seen}..{now}");
	let words = ["log", "--ancestry-path", "--format=%H %P", &range, "--"];
	let listed = asked(root, &words).unwrap_or_default();
	let parents: HashMap<&str, Vec<&str>> = listed
		.lines()
		.filter_map(|line| {
			let mut ids = line.split(' ');
			Some((ids.next()?, ids.collect()))
		})
		.collect();
	let mut merges = Vec::new();
	let mut at = now;
	while let Some(all) = parents.get(at) {
		let leads = |one: &&&str| **one == seen || parents.contains_key(**one);
		let Some(next) = all.iter().find(leads) else {
			break;
		};
		if all.len() > 1 {
			merges.push((at.to_owned(), (*next).to_owned()));
		}
		at = next;
	}
	merges
}

/// Some merges with what each brought, in words; empty for none.
fn named(root: &Path, specs: &[String], merges: &[(String, String)]) -> String {
	if merges.is_empty() {
		return String::new();
	}
	let all: Vec<String> = merges
		.iter()
		.take(NAMED)
		.map(|(merge, own)| {
			let size = between(root, specs, own, merge);
			format!("{} brought {size}", short(merge))
		})
		.collect();
	let more = if merges.len() > NAMED {
		format!("; and {} more", merges.len() - NAMED)
	} else {
		String::new()
	};
	let s = if merges.len() == 1 { "" } else { "s" };
	let (count, all) = (merges.len(), all.join("; "));
	format!(" It holds {count} merge{s} made since: {all}{more}.")
}

/// What may be more than a mend in a change that is all since an earlier review:
/// the merges, since nothing tells one of the mend from one of others' work.
pub(crate) fn merges(
	since: &Since,
	state: &State,
	specs: &[String],
) -> Vec<String> {
	let (root, id) = (&state.root, &since.run_id);
	let is_patch = state.kind == "patch";
	let total = between(root, specs, &since.tree, &state.tree);
	let seen = match seen_at(since, state) {
		Seen::Unknown => {
			return vec![format!(
				"Whether a merge since {id} is in this change is not known: \
				 nothing says on which commit the one or the other was made, \
				 or the history is not all there. Look at its size."
			)];
		}
		Seen::Rewritten(count) => {
			let (s, are) = if count == "1" {
				("", "is")
			} else {
				("s", "are")
			};
			let how = if is_patch {
				"have the mend staged or committed, and give"
			} else {
				"give"
			};
			// The way back leads to where the two parted.
			let from = asked(root, &["merge-base", &since.head, &state.head]);
			let merges = from.map_or_else(Vec::new, |from| {
				merges_after(root, &from, &state.head)
			});
			let merges = named(root, specs, &merges);
			return vec![format!(
				"No commit here holds what {id} saw as it was, as after a \
				 rebase, an amended commit, or a mend that was committed with \
				 it. {count} commit{s} {are} new since, and the change may hold \
				 what others did as well. If it is larger than the mend, {how} \
				 as base the commit that holds the reviewed work now, if there \
				 is one: it may hold the mend as well, which is then not looked \
				 at. The change is {total} in all.{merges}"
			)];
		}
		Seen::At(seen) => seen,
	};
	let all = merges_after(root, &seen, &state.head);
	let Some((last, own)) = all.first() else {
		return Vec::new();
	};
	let tree = asked(root, &["rev-parse", &format!("{last}^{{tree}}")]);
	let again = "end this run with finish and is_failed, close it, and start \
	             again with since";
	let how = if is_patch {
		format!(
			"A patch cannot leave that out. To have only the mend looked at, \
			 have it staged or committed, {again}, and give {last} as its base."
		)
	} else if tree.as_ref() == Some(&state.tree) {
		format!(
			"Nothing came after the last, so no base leaves it out. To have \
			 what came before it looked at alone, {again} and commit {own}."
		)
	} else {
		format!(
			"To have only what came after looked at, {again} and with base \
			 {last}. A mend that was made before that is then not looked at."
		)
	};
	let merges = named(root, specs, &all);
	vec![format!(
		"Since {id} the change is {total} in all.{merges} {how}"
	)]
}

/// What is being merged into a state that is staged, whatever it is compared
/// with; `None` where nothing is.
pub(crate) fn merging(state: &State, specs: &[String]) -> Option<String> {
	if !state.is_held || !["staged", "tree"].contains(&state.kind) {
		return None;
	}
	let root = &state.root;
	let path = asked(root, &["rev-parse", "--git-path", "MERGE_HEAD"])?;
	// Asked by name, git tells only the first of several.
	let listed = fs::read_to_string(root.join(path)).ok()?;
	let theirs = listed.lines().filter(|line| !line.is_empty());
	let named: Vec<String> = theirs
		.map(|theirs| {
			let size = asked(root, &["merge-base", "HEAD", theirs])
				.map_or_else(
					|| "an unknown part".into(),
					|from| between(root, specs, &from, theirs),
				);
			format!("{}, which brings {size}", short(theirs))
		})
		.collect();
	(!named.is_empty()).then(|| {
		format!(
			"This change holds a merge that is not committed yet, of {}. Once \
			 it is committed, that commit as base leaves it out, and with it a mend \
			 made in the merge itself.",
			named.join("; ")
		)
	})
}

/// The beginning of a commit's id.
fn short(id: &str) -> &str {
	id.get(..SHORT).unwrap_or(id)
}
