//! The project's worktrees: whose each is, whether the work in it landed, and
//! how large it is.
//!
//! It is looked at when somebody asks, and never by itself. Where it cannot be
//! told whether work would be lost with one, it is not called free.

pub mod removal;
pub mod size;

use std::{
	fmt::Write as _,
	path::{Path, PathBuf},
	time::{Duration, Instant},
};

use rusqlite::Connection;

use self::size::Size;
use crate::{
	agent, git, job,
	piece::{self, Piece, Which},
	project::written,
	runner::processes,
	running,
	settings::Settings,
	text::{Moment, counted, lasting, line},
	trouble::Result,
};

/// For how long an agent is given a size that was counted before.
const FRESH: Duration = Duration::from_secs(10 * 60);

/// How long is counted for an agent that waits for it. What is left then it
/// gets when it asks again.
const PATIENCE: Duration = Duration::from_secs(40);

/// How many worktrees an agent is told of by name.
const NAMED: usize = 20;

/// How many files that are not committed are named.
const FILES: usize = 200;

/// How a worktree stands, in the order in which they are listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Standing {
	/// Work that is not finished has it, somebody is in it, or a job for another
	/// computer still has to be sent from there.
	InUse,
	/// It holds work that has not landed.
	HasWork,
	/// It cannot be told whether it does.
	Unclear,
	/// All of its work landed, and nothing is uncommitted.
	Free,
	/// Its folder is gone, and git still lists it.
	Gone,
	/// The main checkout.
	Main,
}

impl Standing {
	/// Each, as they are listed.
	pub const ALL: [Self; 6] = [
		Self::InUse,
		Self::HasWork,
		Self::Unclear,
		Self::Free,
		Self::Gone,
		Self::Main,
	];

	/// What a person reads above those that stand so.
	#[must_use]
	pub const fn title(self) -> &'static str {
		match self {
			Self::InUse => "In use",
			Self::HasWork => "Has work that has not landed",
			Self::Unclear => "Not clear",
			Self::Free => "Free: landed, and nothing uncommitted",
			Self::Gone => "The folder is gone, and git still lists it",
			Self::Main => "The main checkout",
		}
	}

	/// The same for an agent.
	const fn word(self) -> &'static str {
		match self {
			Self::InUse => "in use",
			Self::HasWork => "has work",
			Self::Unclear => "unclear",
			Self::Free => "free",
			Self::Gone => "gone",
			Self::Main => "main",
		}
	}
}

/// A worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tree {
	/// Its folder, as the record holds paths.
	pub folder: String,
	/// The branch it has checked out; `None` for a detached commit.
	pub branch: Option<String>,
	/// How it stands.
	pub standing: Standing,
	/// Whose it is: the pieces, waves, jobs and sessions that have it, or the
	/// piece that had it last.
	pub whose: Vec<String>,
	/// Why it is not free.
	pub why: Vec<String>,
	/// The first of its files that are not committed.
	pub files: Vec<String>,
	/// How many there are of them.
	pub loose: usize,
	/// When its last commit was made.
	pub committed_at: Option<Moment>,
	/// How large it is, once that was counted.
	pub size: Option<Size>,
}

impl Tree {
	/// What it is called: its folder without what is above.
	#[must_use]
	pub fn name(&self) -> &str {
		self.folder.rsplit('/').next().unwrap_or(&self.folder)
	}
}

/// Whether a path is a folder, or in it.
fn is_within(folder: &str, path: &str) -> bool {
	path.strip_prefix(folder)
		.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// What the record and the computer say of who is where.
struct Known {
	/// The project's pieces, those that are finished last.
	pieces: Vec<Piece>,
	/// Its waves.
	waves: Vec<piece::Wave>,
	/// The pieces that an agent is at.
	attended: Vec<piece::PieceId>,
	/// The folders in which a job runs or waits, from which the code of one for
	/// another computer still has to be sent, or a session is, with what is there.
	inside: Vec<(String, String)>,
	/// The tips of the main branch.
	tips: Vec<String>,
}

impl Known {
	/// Looks.
	fn look(read: &Connection, home: &Path, project: &str) -> Result<Self> {
		let mut pieces = piece::all(read, project, Which::Open)?;
		pieces.extend(piece::all(read, project, Which::Finished)?);
		let mut inside: Vec<(String, String)> = Vec::new();
		for it in job::open(read)? {
			// The files are read and sent only once it is its turn. After that
			// the other computer has them, and the folder is not needed.
			if it.is_here() || !crate::line::has_token(read, it.id)? {
				let title = format!("job {}", line(&it.title()));
				inside.push((it.folder, title));
			}
		}
		let sessions = running::all(home).into_iter();
		inside.extend(
			sessions
				.filter(|it| processes::name(it.pid).is_some())
				.map(|it| {
					let folder = PathBuf::from(&it.cwd);
					let folder =
						std::fs::canonicalize(&folder).unwrap_or(folder);
					(written(&folder), "a Claude session".to_owned())
				}),
		);
		let agents = agent::open(read, project)?;
		Ok(Self {
			pieces,
			waves: piece::waves(read, project)?,
			attended: agents.iter().filter_map(|it| it.piece).collect(),
			inside,
			tips: git::main_tips(Path::new(project)),
		})
	}

	/// Whether a commit is in the main branch, or in what a piece or a wave
	/// brought there in another form, as by a squash.
	fn has_landed(&self, root: &Path, head: &str) -> bool {
		let landed = self
			.pieces
			.iter()
			.filter(|it| it.landed.is_some())
			.filter_map(|it| it.last_commit.as_ref());
		let waves = self
			.waves
			.iter()
			.filter(|it| it.landed.is_some())
			.filter_map(|it| it.last_commit.as_ref());
		self.tips
			.iter()
			.chain(landed)
			.chain(waves)
			.any(|it| it == head || git::is_in(root, head, it))
	}
}

/// Says of one how it stands. `all` are the folders of every worktree.
fn stand(
	root: &Path,
	one: &git::Listed,
	is_main: bool,
	all: &[String],
	known: &Known,
) -> Tree {
	let folder = &one.folder;
	let mut tree = Tree {
		folder: folder.clone(),
		branch: one.branch.clone(),
		standing: Standing::Free,
		whose: Vec::new(),
		why: Vec::new(),
		files: Vec::new(),
		loose: 0,
		committed_at: one
			.head
			.as_deref()
			.and_then(|head| git::committed_at(root, head)),
		size: None,
	};
	if is_main {
		tree.standing = Standing::Main;
		return tree;
	}
	if one.is_gone {
		tree.standing = Standing::Gone;
		return tree;
	}
	let is_here = |worktree: Option<&String>, branch: &str| {
		worktree.is_some_and(|it| it == folder)
			|| one.branch.as_deref() == Some(branch)
	};
	let pieces: Vec<&Piece> = known
		.pieces
		.iter()
		.filter(|it| is_here(it.worktree.as_ref(), &it.branch))
		.collect();
	let waves: Vec<&piece::Wave> = known
		.waves
		.iter()
		.filter(|it| is_here(it.worktree.as_ref(), &it.branch))
		.collect();
	let called = |it: &Piece| format!("{} {}", it.id, line(&it.name));
	for it in &pieces {
		let is_open = it.landed.is_none() && it.dropped.is_none();
		if is_open || known.attended.contains(&it.id) {
			tree.whose.push(called(it));
		}
	}
	for it in &waves {
		if it.landed.is_none() && it.dropped.is_none() {
			tree.whose.push(format!("wave {}", line(&it.name)));
		}
	}
	// One worktree may be within another: whoever is there is in the inner.
	let is_innermost = |path: &str| {
		let around = all.iter().filter(|it| is_within(it, path));
		around.max_by_key(|it| it.len()) == Some(folder)
	};
	for (path, who) in &known.inside {
		if is_innermost(path) && !tree.whose.contains(who) {
			tree.whose.push(who.clone());
		}
	}
	let is_in_use = !tree.whose.is_empty() || one.is_locked;
	if one.is_locked {
		tree.why.push("git has it locked".into());
	}
	if !is_in_use {
		// The newest that is finished comes first; and before it whatever has
		// the very branch that is checked out, as the folder is used again.
		let is_its = |branch: &str| one.branch.as_deref() == Some(branch);
		let wave = |it: &&piece::Wave| format!("wave {}", line(&it.name));
		let its = pieces.iter().find(|it| is_its(&it.branch));
		let its_wave = waves.iter().find(|it| is_its(&it.branch));
		let last = its
			.map(|it| called(it))
			.or_else(|| its_wave.map(wave))
			.or_else(|| pieces.first().map(|it| called(it)))
			.or_else(|| waves.last().map(wave));
		tree.whose.extend(last);
	}
	let mut is_unclear = false;
	match git::loose(Path::new(folder)) {
		Ok(files) if files.is_empty() => {}
		Ok(files) => {
			tree.loose = files.len();
			let count = counted(files.len(), "file");
			tree.why.push(format!("{count} not committed"));
			let some = files.into_iter().take(FILES);
			tree.files = some.map(|it| it.name).collect();
		}
		Err(why) => {
			is_unclear = true;
			tree.why.push(line(&why.to_string()));
		}
	}
	match git::passed_over(Path::new(folder)) {
		Ok(files) if files.is_empty() => {}
		Ok(files) => {
			let count = counted(files.len(), "changed file");
			tree.why
				.push(format!("{count} that git was told to pass over"));
			tree.loose += files.len();
			let room = FILES.saturating_sub(tree.files.len());
			tree.files.extend(files.into_iter().take(room));
		}
		Err(why) => {
			is_unclear = true;
			tree.why.push(line(&why.to_string()));
		}
	}
	if let Some(what) = git::under_way(Path::new(folder)) {
		tree.why.push(format!("a {what} is under way"));
	}
	match one.head.as_deref() {
		Some(head) if !known.has_landed(root, head) => {
			let count = known.tips.iter().map(|it| git::ahead(root, it, head));
			tree.why.push(match count.min() {
				Some(count) if count > 0 => {
					format!("{} not landed", counted(count, "commit"))
				}
				_ => {
					is_unclear = true;
					"there is no main branch to compare it with".into()
				}
			});
		}
		Some(_) => {}
		None => {
			is_unclear = true;
			tree.why
				.push("git does not say at which commit it is".into());
		}
	}
	tree.standing = match () {
		() if is_in_use => Standing::InUse,
		() if is_unclear => Standing::Unclear,
		() if !tree.why.is_empty() => Standing::HasWork,
		() => Standing::Free,
	};
	tree
}

/// Says how the worktrees of a project stand, or `only` the one in this folder.
/// With them come the folders of all.
fn stands(
	read: &Connection,
	home: &Path,
	project: &str,
	only: Option<&str>,
) -> Result<(Vec<Tree>, Vec<String>)> {
	let root = Path::new(project);
	let listed = git::listed(root)?;
	let known = Known::look(read, home, project)?;
	let folders: Vec<String> =
		listed.iter().map(|it| it.folder.clone()).collect();
	let trees: Vec<Tree> = listed
		.iter()
		.enumerate()
		// A bare repository stands first and has no files.
		.filter(|(_, one)| !one.is_bare)
		.filter(|(_, one)| only.is_none_or(|it| it == one.folder))
		.map(|(at, one)| stand(root, one, at == 0, &folders, &known))
		.collect();
	Ok((trees, folders))
}

/// Looks at every worktree of a project, with the sizes that are kept: how each
/// stands, those that stand alike the largest first.
///
/// # Errors
/// That git or the record could not be read.
pub fn look(
	read: &Connection,
	home: &Path,
	project: &str,
) -> Result<Vec<Tree>> {
	let (mut trees, _) = stands(read, home, project, None)?;
	with_sizes(&mut trees, home);
	Ok(trees)
}

/// Gives each the size that is kept of it, and puts them in order.
pub fn with_sizes(trees: &mut [Tree], home: &Path) {
	let mut kept = size::kept(home);
	for tree in trees.iter_mut() {
		tree.size = kept.remove(&tree.folder);
	}
	trees.sort_by(|one, other| {
		let bytes = |it: &Tree| it.size.as_ref().map_or(0, |it| it.all);
		one.standing
			.cmp(&other.standing)
			.then(bytes(other).cmp(&bytes(one)))
			.then(one.folder.cmp(&other.folder))
	});
}

/// Counts those of the worktrees that `is_due` names, one after the other, and
/// keeps each. It ends once that is not wanted any more.
pub fn count(
	trees: &[Tree],
	(home, project): (&Path, &str),
	is_due: &dyn Fn(&Tree) -> bool,
	is_wanted: &dyn Fn() -> bool,
) {
	let named = Settings::of(home, Path::new(project)).build_folders;
	for tree in trees {
		if tree.standing == Standing::Gone || !is_due(tree) {
			continue;
		}
		let folder = Path::new(&tree.folder);
		let others: Vec<PathBuf> = trees
			.iter()
			.filter(|it| it.folder != tree.folder)
			.map(|it| PathBuf::from(&it.folder))
			.collect();
		let now = Moment::now();
		if let Some(size) = size::count(folder, &others, &named, now, is_wanted)
		{
			size::keep(home, &tree.folder, size);
		}
		if !is_wanted() {
			return;
		}
	}
}

/// How much something takes on a disk, `77 GB`: disks are sold and shown by
/// thousands.
#[must_use]
pub fn on_disk(bytes: u64) -> String {
	const GB: u64 = 1_000_000_000;
	if bytes >= 10 * GB {
		format!("{} GB", (bytes + GB / 2) / GB)
	} else {
		crate::cleanup::size(bytes)
	}
}

/// How much all of them take that were counted, and their build folders.
#[must_use]
pub fn together(trees: &[Tree]) -> (u64, u64) {
	let sizes = trees.iter().filter_map(|it| it.size.as_ref());
	sizes.fold((0, 0), |(all, built), it| {
		(all + it.all, built + it.built())
	})
}

/// The worktrees for an agent that asks, in few lines. With `measures` those are
/// counted first whose size is old or missing, for as long as an agent can wait.
///
/// # Errors
/// That git or the record could not be read.
pub fn page(
	read: &Connection,
	home: &Path,
	project: &str,
	measures: bool,
) -> Result<String> {
	let mut trees = look(read, home, project)?;
	let is_old = |tree: &Tree| {
		let now = Moment::now();
		tree.size
			.as_ref()
			.is_none_or(|it| now.seconds_since(it.at()) > FRESH.as_secs())
	};
	if measures {
		let begun = Instant::now();
		let is_wanted = || begun.elapsed() < PATIENCE;
		count(&trees, (home, project), &is_old, &is_wanted);
		with_sizes(&mut trees, home);
	}
	let now = Moment::now();
	let count = trees.iter().filter(|it| it.standing != Standing::Main);
	let mut text = counted(count.count(), "worktree");
	text.push_str(" beside the main checkout");
	let old = trees
		.iter()
		.filter(|it| it.standing != Standing::Gone && is_old(it))
		.count();
	if old < trees.len() {
		let (all, built) = together(&trees);
		let oldest = trees.iter().filter_map(|it| it.size.as_ref());
		let oldest = oldest.map(|it| now.seconds_since(it.at())).max();
		let _ = write!(
			text,
			" · with it {}, of it {} build folders, counted up to {} ago",
			on_disk(all),
			on_disk(built),
			lasting(oldest.unwrap_or(0))
		);
	}
	if let Some(free) = size::free(Path::new(project)) {
		let _ = write!(text, " · disk {free}");
	}
	let mut left = NAMED;
	for standing in Standing::ALL {
		let its: Vec<&Tree> =
			trees.iter().filter(|it| it.standing == standing).collect();
		for tree in its.iter().take(left) {
			let mut parts =
				vec![format!("{:<9} {}", standing.word(), line(&tree.folder))];
			parts.push(tree.branch.as_deref().map_or_else(
				|| "no branch".to_owned(),
				|it| format!("branch {}", line(it)),
			));
			parts.extend(tree.whose.iter().cloned());
			parts.extend(tree.why.iter().cloned());
			if let Some(size) = &tree.size {
				parts.push(format!(
					"{}, build {}",
					on_disk(size.all),
					on_disk(size.built())
				));
			}
			let _ = write!(text, "\n{}", parts.join(" · "));
		}
		if its.len() > left {
			let more = its.len() - left;
			let _ = write!(text, "\n{:<9} {more} more", standing.word());
		}
		left = left.saturating_sub(its.len());
	}
	if old > 0 {
		let how = if measures {
			"Ask again with measure to go on counting"
		} else {
			"To count, ask with measure true; it takes up to 40 s"
		};
		let _ = write!(
			text,
			"\n{} not counted in the last 10 minutes. {how}.",
			counted(old, "size")
		);
	}
	text.push_str(
		"\nfree: landed and nothing uncommitted. Deleting one is the person's \
		 to decide.",
	);
	Ok(text)
}
