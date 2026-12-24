//! A new review: what the person picks for it, and the way to a chat.

use std::{
	collections::BTreeSet,
	path::Path,
	time::{Duration, Instant},
};

use super::tree::Tree;
use crate::{
	config::Settings,
	git,
	handoff::{Chat, LAPSE, Mark, What},
	path::or_dot,
	run::Facts,
	start::{self, Touched},
	target::{Selection, measure},
};

/// How many chats have a digit; the one after is for another way.
pub(crate) const NUMBERED: usize = 8;

/// The kinds of review there are.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Kind {
	/// Of all since the branch left another.
	#[default]
	Branch,
	/// Of what is not committed.
	Uncommitted,
	/// Of files and folders as they stand.
	Code,
}

impl Kind {
	/// In the order of their numbers.
	pub(crate) const ALL: [Self; 3] =
		[Self::Branch, Self::Uncommitted, Self::Code];

	/// What it is called.
	pub(crate) const fn name(self) -> &'static str {
		match self {
			Self::Branch => "This branch",
			Self::Uncommitted => "What is not committed",
			Self::Code => "Files and folders as they stand",
		}
	}
}

/// A change that can be reviewed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Change {
	/// The files it touches.
	pub(crate) files: Vec<Touched>,
	/// How many commits are in it.
	pub(crate) commits: usize,
}

/// What git says of the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Changes {
	/// The branch that is checked out, if one is.
	pub(crate) branch: Option<String>,
	/// The one it is compared with, if there is one.
	pub(crate) base: Option<String>,
	/// All since the branch left that.
	pub(crate) since: Result<Change, String>,
	/// What is not committed.
	pub(crate) uncommitted: Result<Change, String>,
}

impl Changes {
	/// Asks git. Gives nothing for a project that is no repository.
	pub(crate) fn look(root: &Path, home: Option<&Path>) -> Option<Self> {
		git::root(root).ok().flatten()?;
		let (branch, base) = start::branches(root);
		let change = |base: Option<&str>| {
			let (files, commits) = start::touched(root, base, home)?;
			Ok(Change { files, commits })
		};
		Some(Self {
			since: base.as_deref().map_or_else(
				|| Err("there is no branch main or master here".to_owned()),
				|base| change(Some(base)),
			),
			uncommitted: change(None),
			branch,
			base,
		})
	}

	/// The change that a kind of review is of; `None` for one of code.
	pub(crate) const fn of(
		&self,
		kind: Kind,
	) -> Option<&Result<Change, String>> {
		match kind {
			Kind::Branch => Some(&self.since),
			Kind::Uncommitted => Some(&self.uncommitted),
			Kind::Code => None,
		}
	}
}

/// How much there is to read in what was picked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Size {
	/// How many files.
	pub(crate) files: usize,
	/// How many lines they have.
	pub(crate) lines: usize,
	/// Folders that are likely dependencies or build output, which Claude
	/// decides on.
	pub(crate) flagged: Vec<String>,
}

impl Size {
	/// Measures what was picked in a project.
	pub(crate) fn of(
		root: &Path,
		picked: &Picked,
		home: Option<&Path>,
	) -> Result<Self, String> {
		let of = |wanted: Mark| -> Vec<String> {
			let marks = picked.iter().filter(|(_, mark)| *mark == wanted);
			marks.map(|(path, _)| or_dot(path).to_owned()).collect()
		};
		let selection = Selection {
			cwd: root.to_owned(),
			paths: of(Mark::Picked),
			excludes: of(Mark::Excluded),
			..Selection::default()
		};
		let found = measure(&selection, home)?;
		// The review would be kept there, and never be seen here.
		if found.root != root {
			return Err("it lies in a repository of its own; start the view \
			            there"
				.to_owned());
		}
		Ok(Self {
			files: found.files.len(),
			lines: found.files.iter().map(|file| file.lines).sum(),
			flagged: found.flagged.into_iter().map(|one| one.path).collect(),
		})
	}
}

/// What was picked and left out, by path.
pub(crate) type Picked = Vec<(String, Mark)>;

/// How far the handing over is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum Hand {
	/// The person chooses a chat.
	#[default]
	Choosing,
	/// They want another way than a chat.
	Other,
	/// The review waits for this chat, since then.
	Waiting(Chat, Instant),
	/// The chat has it.
	Taken(Chat),
}

/// Another way than an open chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Other {
	/// To start Claude Code in this terminal.
	Start,
	/// To copy the command.
	Copy,
}

impl Other {
	/// What it is called.
	pub(crate) const fn name(self) -> &'static str {
		match self {
			Self::Start => "Start Claude Code here, with this review",
			Self::Copy => "Copy the command, to paste in a chat",
		}
	}
}

/// What is picked for a new review. It stays until the review begins, however
/// often the person looks at others meanwhile.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct New {
	/// What kind it is to be.
	pub(crate) kind: Kind,
	/// Whether by one reviewer for each kind of check.
	pub(crate) is_deep: bool,
	/// What git said; `None` until it did, and within for no repository.
	pub(crate) changes: Option<Option<Changes>>,
	/// The project's files.
	pub(crate) tree: Tree,
	/// What the last measuring was of, and what it came to.
	pub(crate) size: Option<(Picked, Result<Size, String>)>,
	/// The chats that are open in the project, each at a place that it keeps.
	pub(crate) chats: Vec<Chat>,
	/// Whether chats may still be about to answer.
	pub(crate) is_looking: bool,
	/// How far the handing over is.
	pub(crate) hand: Hand,
	/// Whether there is a Claude Code to start.
	pub(crate) can_start: bool,
	/// The project's newest review when this one was given away, until the one
	/// it became begins; empty where there was none.
	pub(crate) awaited: Option<String>,
}

impl New {
	/// The kinds that are offered here.
	pub(crate) fn kinds(&self) -> &'static [Kind] {
		match self.changes {
			Some(None) => &[Kind::Code],
			_ => &Kind::ALL,
		}
	}

	/// The change it is of, once that is known.
	pub(crate) fn change(&self, kind: Kind) -> Option<&Result<Change, String>> {
		self.changes.as_ref()?.as_ref()?.of(kind)
	}

	/// What was picked in the tree.
	pub(crate) fn picked(&self) -> Picked {
		self.tree.chosen().into_iter().collect()
	}

	/// Whether a review can be what this one became: of a change like this one,
	/// or of the files that were picked. Others may begin in the project too.
	pub(crate) fn is_of(&self, facts: &Facts) -> bool {
		let picks = self.tree.marks.iter();
		let picks = picks.filter(|(_, mark)| **mark == Mark::Picked);
		let mut picks: Vec<&str> =
			picks.map(|(path, _)| or_dot(path)).collect();
		let mut paths: Vec<&str> =
			facts.paths.iter().map(String::as_str).collect();
		picks.sort_unstable();
		paths.sort_unstable();
		facts.is_path == (self.kind == Kind::Code)
			&& (!facts.is_path || picks == paths)
	}

	/// What is to be reviewed.
	///
	/// # Errors
	/// Why it cannot be, in words for the person.
	pub(crate) fn what(&self) -> Result<What, String> {
		match self.kind {
			Kind::Code => {
				let marks = self.tree.chosen();
				if !marks.values().any(|mark| *mark == Mark::Picked) {
					let words = "Pick at least one file or folder first.";
					return Err(words.to_owned());
				}
				match &self.size {
					Some((picked, size)) if *picked == self.picked() => {
						if let Err(why) = size {
							let words = "This cannot be reviewed";
							return Err(format!("{words}: {why}."));
						}
						Ok(What::Code { marks })
					}
					_ => Err("What you picked is still being counted. Press \
					          it again in a moment."
						.to_owned()),
				}
			}
			kind => {
				let change = self.change(kind).ok_or("Git is still asked.")?;
				let change = change.as_ref().map_err(|why| {
					format!("This cannot be reviewed: {why}.")
				})?;
				if change.files.is_empty() {
					return Err("Nothing changed there.".to_owned());
				}
				let base = self.changes.iter().flatten();
				let base = base.filter_map(|one| one.base.clone()).next();
				Ok(match (kind, base) {
					(Kind::Branch, Some(base)) => What::Branch { base },
					_ => What::Uncommitted {},
				})
			}
		}
	}

	/// Takes the chats that are open now. One keeps its place, since the
	/// person may be about to press its number. Returns whether the list is
	/// another than before.
	pub(crate) fn take_chats(&mut self, now: Vec<Chat>) -> bool {
		let ids = |chats: &[Chat]| -> Vec<String> {
			chats.iter().map(|chat| chat.id.clone()).collect()
		};
		let before = ids(&self.chats);
		let is_there: BTreeSet<&String> =
			now.iter().map(|one| &one.id).collect();
		self.chats.retain(|chat| is_there.contains(&chat.id));
		for chat in now {
			let known = self.chats.iter_mut().find(|one| one.id == chat.id);
			if let Some(known) = known {
				*known = chat;
			} else {
				self.chats.push(chat);
			}
		}
		ids(&self.chats) != before
	}

	/// The other ways than a chat.
	pub(crate) const fn others(&self) -> &'static [Other] {
		if self.can_start {
			&[Other::Start, Other::Copy]
		} else {
			&[Other::Copy]
		}
	}

	/// Whether those are what is offered now.
	pub(crate) fn is_other(&self) -> bool {
		match self.hand {
			Hand::Other => true,
			Hand::Choosing => self.chats.is_empty() && !self.is_looking,
			Hand::Waiting(..) | Hand::Taken(_) => false,
		}
	}

	/// How many numbers do something now.
	pub(crate) fn numbers(&self) -> usize {
		match self.hand {
			_ if self.is_other() => self.others().len(),
			Hand::Choosing => self.chats.len().min(NUMBERED) + 1,
			_ => 0,
		}
	}

	/// How long the chat still has to take it.
	pub(crate) fn left(&self) -> Option<Duration> {
		let Hand::Waiting(_, since) = &self.hand else {
			return None;
		};
		Some(LAPSE.saturating_sub(since.elapsed()))
	}
}

/// What the tree goes by: the person's settings, or none of them where they
/// cannot be read, which measuring then says.
pub(crate) fn settings(root: &Path, home: Option<&Path>) -> Settings {
	Settings::read(root, home)
		.or_else(|_| Settings::read(root, None))
		.unwrap_or(Settings {
			ignored: Vec::new(),
			build_folders: Default::default(),
		})
}

/// The rows of a change: the files it touches.
pub(crate) fn files(new: &New) -> Vec<Touched> {
	let change = new.change(new.kind).and_then(|one| one.as_ref().ok());
	change.map_or_else(Vec::new, |change| change.files.clone())
}

#[cfg(test)]
mod tests {
	use std::{fs, process::Command};

	use super::*;

	/// A chat of the tests.
	fn chat(id: &str, is_busy: bool) -> Chat {
		Chat {
			id: id.to_owned(),
			app: "Zed".to_owned(),
			name: String::new(),
			is_busy,
		}
	}

	/// The person is about to press 2 when the first chat begins to work or
	/// another one opens.
	#[test]
	fn a_chat_keeps_its_number() {
		let mut new = New::default();
		assert!(new.is_other());
		assert!(new.take_chats(vec![chat("a", false), chat("b", false)]));
		assert_eq!((new.is_other(), new.numbers()), (false, 3));
		assert!(!new.take_chats(vec![chat("b", false), chat("a", true)]));
		let shown = |new: &New| -> Vec<(String, bool)> {
			let chats = new.chats.iter();
			chats.map(|one| (one.id.clone(), one.is_busy)).collect()
		};
		assert_eq!(shown(&new), [("a".into(), true), ("b".into(), false)]);
		assert!(new.take_chats(vec![chat("c", false), chat("b", false)]));
		assert_eq!(shown(&new), [("b".into(), false), ("c".into(), false)]);
		let many = (0..20).map(|at| chat(&at.to_string(), false)).collect();
		new.take_chats(many);
		assert_eq!(new.numbers(), 9);
	}

	/// Runs git in a folder, with no settings of the computer's.
	fn git(root: &Path, arguments: &[&str]) {
		let none = if cfg!(windows) { "NUL" } else { "/dev/null" };
		let ran = Command::new("git")
			.args(["-c", "user.name=t", "-c", "user.email=t@t"])
			.args(arguments)
			.current_dir(root)
			.env("GIT_CONFIG_GLOBAL", none)
			.env("GIT_CONFIG_NOSYSTEM", "1")
			.output()
			.expect("git runs");
		let why = String::from_utf8_lossy(&ran.stderr);
		assert!(ran.status.success(), "{arguments:?}: {why}");
	}

	/// What the person is shown is what the review will be of.
	#[test]
	fn git_says_what_changed() {
		let held = tempfile::tempdir().expect("a folder can be made");
		let root = &crate::path::real(held.path());
		assert_eq!(Changes::look(root, None), None);
		git(root, &["init", "-q", "-b", "main"]);
		let changes = Changes::look(root, None).expect("it is a repository");
		assert!(changes.since.is_err() && changes.uncommitted.is_err());
		let write = |name: &str, text: &str| {
			fs::write(root.join(name), text).expect("it is written");
		};
		write("a.rs", "one\ntwo\n");
		git(root, &["add", "."]);
		git(root, &["commit", "-qm", "one"]);
		git(root, &["checkout", "-qb", "retry"]);
		write("a.rs", "one\nthree\nfour\n");
		git(root, &["commit", "-qam", "two"]);
		write("b c.rs", "new\n");
		write("p.png", "\0");
		git(root, &["add", "p.png"]);
		let changes = Changes::look(root, None).expect("it is a repository");
		assert_eq!(changes.branch.as_deref(), Some("retry"));
		assert_eq!(changes.base.as_deref(), Some("main"));
		let told = |change: &Result<Change, String>| {
			let change = change.as_ref().expect("there is one");
			let files = change.files.iter();
			let files: Vec<_> =
				files.map(|one| (one.path.clone(), one.lines)).collect();
			(change.commits, files)
		};
		let [png, new] = [("p.png".into(), None), ("b c.rs".into(), None)];
		assert_eq!(told(&changes.uncommitted), (0, vec![png, new]));
		let (commits, files) = told(&changes.since);
		assert_eq!(commits, 1);
		assert_eq!(files[0], ("a.rs".into(), Some((2, 1))));
		assert_eq!(files.len(), 3);

		let mut new = New {
			changes: Some(Some(changes)),
			..New::default()
		};
		let base = "main".to_owned();
		assert_eq!(new.what(), Ok(What::Branch { base }));
		new.kind = Kind::Uncommitted;
		assert_eq!(new.what(), Ok(What::Uncommitted {}));
		git(root, &["checkout", "-q", "main"]);
		git(root, &["rm", "-qf", "p.png"]);
		fs::remove_file(root.join("b c.rs")).expect("it goes");
		new.changes = Some(Changes::look(root, None));
		assert_eq!(new.what(), Err("Nothing changed there.".to_owned()));
	}

	/// Its reviews are kept in it, and this view shows those of the project
	/// around it.
	#[test]
	fn a_repository_within_is_not_reviewed_from_without() {
		let held = tempfile::tempdir().expect("a folder can be made");
		let root = &crate::path::real(held.path());
		fs::create_dir(root.join("within")).expect("it is made");
		fs::write(root.join("a.rs"), "one\n").expect("it is written");
		fs::write(root.join("within/b.rs"), "one\n").expect("written");
		git(root, &["init", "-q"]);
		git(&root.join("within"), &["init", "-q"]);
		let within = ("within".to_owned(), Mark::Picked);
		let why = Size::of(root, &vec![within.clone()], None);
		assert!(why.expect_err("it is elsewhere").contains("of its own"));
		let both = vec![("a.rs".to_owned(), Mark::Picked), within];
		assert!(Size::of(root, &both, None).is_ok());
	}

	/// What cannot be reviewed is said before it is handed over.
	#[test]
	fn what_is_picked_is_measured() {
		let held = tempfile::tempdir().expect("a folder can be made");
		let root = &crate::path::real(held.path());
		fs::create_dir_all(root.join("target")).expect("it is made");
		fs::write(root.join("a.rs"), "one\ntwo").expect("it is written");
		fs::write(root.join("b.bin"), "\0").expect("it is written");
		fs::write(root.join("target/x"), "x").expect("it is written");
		let whole = vec![(String::new(), Mark::Picked)];
		let size = Size::of(root, &whole, None).expect("there is something");
		assert_eq!((size.files, size.lines), (1, 2));
		assert_eq!(size.flagged, ["target"]);
		let binary = vec![("b.bin".to_owned(), Mark::Picked)];
		let size = Size::of(root, &binary, None);
		assert!(size.is_err());
		let mut new = New {
			kind: Kind::Code,
			..New::default()
		};
		assert!(new.what().is_err());
		new.tree.marks.insert("b.bin".into(), Mark::Picked);
		assert!(new.what().is_err(), "it is not counted yet");
		new.size = Some((binary.clone(), size));
		assert!(new.what().is_err());
		let size = Size {
			files: 1,
			lines: 1,
			flagged: Vec::new(),
		};
		new.size = Some((binary, Ok(size)));
		assert!(new.what().is_ok());
	}
}
