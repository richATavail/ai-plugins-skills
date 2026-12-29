//! The project's worktrees: looked at while the person has their page open, and
//! drawn.

use std::{
	path::PathBuf,
	sync::{
		Arc, Mutex, MutexGuard, PoisonError,
		atomic::{AtomicBool, Ordering},
	},
	thread,
};

use super::{
	control::Round,
	looks::Tag,
	paint::{Band, Key, Panel, Part, Row, part},
	screens::{bare, muted, panel},
};
use crate::{
	store::Store,
	text::{Moment, clip, counted, lasting, line, width},
	worktrees::{self, Standing, Tree, on_disk, size},
};

/// How many columns the last commit and the sizes take.
const COLUMNS: usize = 36;

/// With how many columns there is room for more than the names.
const NARROW: usize = 90;

/// The most columns that whose a worktree is takes.
const WHOSE: usize = 40;

/// What the page shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Seen {
	/// The worktrees; `None` until git was asked.
	pub(crate) trees: Option<Vec<Tree>>,
	/// Why there are none.
	trouble: Option<String>,
	/// How much is free on the disk.
	free: Option<String>,
	/// The folder that is counted now.
	counting: Option<String>,
}

impl Seen {
	/// The worktree of this folder.
	pub(crate) fn tree(&self, folder: &str) -> Option<&Tree> {
		self.trees.iter().flatten().find(|it| it.folder == folder)
	}
}

/// Looks once, beside the view, and counts what was not counted before. It ends
/// with this.
#[derive(Debug)]
pub(crate) struct Looking {
	/// The project, and which look at it this is.
	of: (String, Round),
	/// What it found so far.
	seen: Arc<Mutex<Seen>>,
	/// What the look before this one had, shown until git has answered: without
	/// a list the person would lose the row they are on.
	before: Seen,
	/// Whether nobody wants it any more.
	is_over: Arc<AtomicBool>,
}

impl Drop for Looking {
	fn drop(&mut self) {
		self.is_over.store(true, Ordering::Relaxed);
	}
}

/// What was seen, for one who writes or reads it.
fn held(seen: &Mutex<Seen>) -> MutexGuard<'_, Seen> {
	seen.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Looking {
	/// Begins, `before` being what is shown now.
	pub(crate) fn new(
		home: PathBuf,
		record: PathBuf,
		project: String,
		round: Round,
		before: Seen,
	) -> Self {
		let seen = Arc::new(Mutex::new(Seen::default()));
		let is_over = Arc::new(AtomicBool::new(false));
		let of = (project.clone(), round);
		let (into, ends) = (Arc::clone(&seen), Arc::clone(&is_over));
		thread::spawn(move || {
			let looked = Store::open(&record).and_then(|store| {
				worktrees::look(store.read(), &home, &project)
			});
			let trees = match looked {
				Ok(trees) => trees,
				Err(why) => {
					held(&into).trouble = Some(why.to_string());
					return;
				}
			};
			{
				let mut seen = held(&into);
				seen.free = size::free(project.as_ref());
				seen.trees = Some(trees.clone());
			}
			let show = |counting: Option<&Tree>| {
				let mut seen = held(&into);
				seen.counting = counting.map(|it| it.folder.clone());
				if let Some(trees) = &mut seen.trees {
					worktrees::with_sizes(trees, &home);
				}
			};
			// It is asked of each when its turn has come.
			let is_due = |tree: &Tree| {
				let is_due = round.counts_all || tree.size.is_none();
				if is_due {
					show(Some(tree));
				}
				is_due
			};
			let is_wanted = || !ends.load(Ordering::Relaxed);
			worktrees::count(&trees, (&home, &project), &is_due, &is_wanted);
			show(None);
		});
		Self {
			of,
			seen,
			before,
			is_over,
		}
	}

	/// Whether this is the look that is wanted.
	pub(crate) fn is_of(&self, project: &str, round: Round) -> bool {
		self.of.0 == project && self.of.1 == round
	}

	/// Whether git has yet to answer.
	pub(crate) fn is_asking(&self) -> bool {
		let seen = held(&self.seen);
		seen.trees.is_none() && seen.trouble.is_none()
	}

	/// Whether it looks at this project.
	fn is_at(&self, project: &str) -> bool {
		self.of.0 == project
	}

	/// What it found so far, and before that what was found last.
	pub(crate) fn seen(&self) -> Seen {
		if self.is_asking() {
			self.before.clone()
		} else {
			held(&self.seen).clone()
		}
	}

	/// What another look at this project can begin with.
	pub(crate) fn shown_at(&self, project: &str) -> Option<Seen> {
		self.is_at(project).then(|| self.seen())
	}
}

/// How long ago something was, `2 min ago`.
fn ago(at: Moment, now: Moment) -> String {
	match now.seconds_since(at) {
		0..60 => "just now".into(),
		// To the minute nobody asks.
		seconds @ 3600.. => format!("{} ago", lasting(seconds / 3600 * 3600)),
		seconds => format!("{} ago", lasting(seconds)),
	}
}

/// The columns at the right of a worktree: its last commit, and its sizes.
fn columns(
	tree: &Tree,
	seen: &Seen,
	deleting: Option<&str>,
	now: Moment,
) -> Vec<Part> {
	let at = tree
		.committed_at
		.map_or_else(String::new, |at| ago(at, now));
	let mut parts = vec![muted(format!("{at:>16}"))];
	if deleting == Some(&*tree.folder) {
		parts.push(part(format!("{:>20}", "deleting …"), &[Tag::Running]));
	} else if seen.counting.as_ref() == Some(&tree.folder) {
		parts.push(part(format!("{:>20}", "counting …"), &[Tag::Running]));
	} else if let Some(size) = &tree.size {
		parts.push(bare(format!("{:>10}", on_disk(size.all))));
		parts.push(muted(format!("{:>10}", on_disk(size.built()))));
	} else {
		parts.push(muted(format!("{:>20}", "not counted")));
	}
	parts
}

/// The look of a group's title.
const fn tag_of(standing: Standing) -> Tag {
	match standing {
		Standing::InUse => Tag::Running,
		Standing::HasWork | Standing::Unclear => Tag::Waiting,
		Standing::Free => Tag::Passed,
		Standing::Gone | Standing::Main => Tag::Heading,
	}
}

/// What is said where there is no list of them.
fn none(seen: &Seen) -> Vec<Band> {
	let words = match &seen.trouble {
		Some(why) => part(format!("  {}", line(why)), &[Tag::Failed]),
		None => muted("  Asking git …"),
	};
	vec![Band::Bare(Row::plain(vec![words]))]
}

/// The page with all of them; `deleting` is the folder of the one of which
/// something is being deleted.
pub(crate) fn all(
	seen: &Seen,
	deleting: Option<&str>,
	now: Moment,
	wide: u16,
) -> Vec<Band> {
	let Some(trees) = &seen.trees else {
		return none(seen);
	};
	let (all, built) = worktrees::together(trees);
	let mut words = vec![bare(format!(
		"  {} on this disk, of it {} build folders",
		on_disk(all),
		on_disk(built)
	))];
	words.extend(seen.free.iter().map(|it| muted(format!(" · {it}"))));
	let sizes = trees.iter().filter_map(|it| it.size.as_ref());
	let oldest = sizes.map(size::Size::at).min();
	let when = match (&seen.counting, oldest) {
		(Some(_), _) => "counting …".to_owned(),
		(None, Some(at)) => format!("counted {}", ago(at, now)),
		(None, None) => String::new(),
	};
	let mut bands = vec![Band::Bare(Row {
		right: vec![muted(when)],
		..Row::plain(words)
	})];
	let room = usize::from(wide);
	let longest = |of: fn(&Tree) -> &str, most: usize| {
		let all = trees.iter().map(|it| width(of(it)));
		all.max().unwrap_or(0).min(most)
	};
	// Where there is little room, the names have what there is.
	let has_all = room >= NARROW;
	let names = if has_all {
		room / 4
	} else {
		room.saturating_sub(COLUMNS + 6)
	};
	let names = longest(Tree::name, names);
	let branches =
		longest(|it| it.branch.as_deref().unwrap_or("no branch"), room / 5);
	for standing in Standing::ALL {
		let its: Vec<&Tree> =
			trees.iter().filter(|it| it.standing == standing).collect();
		if its.is_empty() {
			continue;
		}
		let mut rows = Vec::new();
		for tree in its {
			let branch = tree.branch.as_deref().unwrap_or("no branch");
			let name = clip(&line(tree.name()), names);
			let branch = clip(&line(branch), branches);
			let whose = clip(&tree.whose.join(", "), WHOSE);
			let mut left =
				vec![part(format!("{name:<names$}  "), &[Tag::Heading])];
			if has_all {
				left.push(muted(format!("{branch:<branches$}  ")));
				left.push(bare(whose));
			}
			let key = Key::Tree(tree.folder.clone());
			rows.push(Row::of(&key, left, columns(tree, seen, deleting, now)));
			if !tree.why.is_empty() {
				let why = format!("  {}", tree.why.join(" · "));
				rows.push(Row::plain(vec![part(why, &[Tag::Waiting])]));
			}
		}
		let hint = "last commit       all     build";
		let one = panel(standing.title(), tag_of(standing), hint, rows);
		bands.push(Band::Boxes(vec![one]));
	}
	if cfg!(target_os = "macos") {
		let words = "  Copies on a Mac can share their room: deleting one may \
		             free less than it says here.";
		bands.push(Band::Bare(Row::plain(vec![muted(words)])));
	}
	bands
}

/// The page with one of them.
pub(crate) fn one(seen: &Seen, folder: &str, now: Moment) -> Vec<Band> {
	let Some(tree) = seen.tree(folder) else {
		if seen.trees.is_none() {
			return none(seen);
		}
		let words = vec![muted("  It is no worktree of the project any more.")];
		return vec![Band::Bare(Row::plain(words))];
	};
	let about = |what: &str, words: String| {
		Row::plain(vec![muted(format!("{what:<13}")), bare(words)])
	};
	let mut rows = vec![Row::of(
		&Key::Tree(tree.folder.clone()),
		vec![muted(format!("{:<13}", "folder")), bare(line(&tree.folder))],
		Vec::new(),
	)];
	let branch = tree.branch.as_deref().unwrap_or("none, at a commit alone");
	rows.push(about("branch", line(branch)));
	if let Some(at) = tree.committed_at {
		rows.push(about("last commit", ago(at, now)));
	}
	let whose = if matches!(tree.standing, Standing::InUse) {
		"in use by"
	} else {
		"was for"
	};
	rows.extend(tree.whose.iter().map(|it| about(whose, it.clone())));
	rows.extend(tree.why.iter().map(|it| about("note", it.clone())));
	let title = tree.standing.title();
	let tag = tag_of(tree.standing);
	let mut bands = vec![Band::Boxes(vec![panel(title, tag, "", rows)])];
	if !tree.files.is_empty() {
		let mut rows: Vec<Row> = tree
			.files
			.iter()
			.enumerate()
			.map(|(at, name)| {
				Row::of(&Key::Line(at), vec![bare(line(name))], Vec::new())
			})
			.collect();
		let more = tree.loose - tree.files.len();
		if more > 0 {
			rows.push(Row::plain(vec![muted(format!("and {more} more"))]));
		}
		bands.push(Band::Boxes(vec![Panel {
			most: Some(12),
			..panel("Not committed", Tag::Waiting, "o opens one", rows)
		}]));
	}
	let Some(size) = &tree.size else {
		let words = vec![muted("  Not counted yet.")];
		bands.push(Band::Bare(Row::plain(words)));
		return bands;
	};
	if !size.left_out.is_empty() {
		let row = |(at, name): (usize, &String)| {
			let key = Key::Line(tree.files.len() + at);
			Row::of(&key, vec![bare(line(name))], Vec::new())
		};
		let rows = size.left_out.iter().enumerate().map(row).collect();
		let title = "Git leaves these out, and has no copy";
		bands.push(Band::Boxes(vec![Panel {
			most: Some(12),
			..panel(title, Tag::Heading, "D would delete them too", rows)
		}]));
	}
	let row = |at: usize, name: &str, bytes: u64| {
		let key = Key::Line(tree.files.len() + size.left_out.len() + at);
		Row::of(&key, vec![bare(line(name))], vec![bare(on_disk(bytes))])
	};
	let builds = size.builds.iter().enumerate();
	let mut rows: Vec<Row> =
		builds.map(|(at, it)| row(at, &it.name, it.bytes)).collect();
	let rest = size.all.saturating_sub(size.built());
	rows.push(row(rows.len(), "everything else", rest));
	let count = counted(size.builds.len(), "build folder");
	let title = format!("{}, with {count}", on_disk(size.all));
	bands.push(Band::Boxes(vec![Panel {
		grows: true,
		..panel(&title, Tag::Heading, ago(size.at(), now), rows)
	}]));
	bands
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The list stays while git is asked anew: a row that goes for a moment
	/// would take the selection, and a key pressed then, with it.
	#[test]
	fn the_list_stays_until_there_is_another() {
		let known = |folder: &str| Seen {
			counting: Some(folder.into()),
			trees: Some(Vec::new()),
			..Seen::default()
		};
		let looking = Looking {
			of: ("app".into(), Round::default()),
			seen: Arc::default(),
			before: known("last"),
			is_over: Arc::default(),
		};
		assert!(looking.is_asking());
		assert_eq!(looking.seen(), known("last"));
		assert_eq!(looking.shown_at("app"), Some(known("last")));
		assert_eq!(looking.shown_at("other"), None);
		*held(&looking.seen) = known("new");
		assert_eq!(looking.seen(), known("new"));
	}
}
