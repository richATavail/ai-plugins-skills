//! Hands a review that a person picked in the terminal view to a Claude chat.
//!
//! Both sides use small files in a folder of the person's own, never of the
//! project's: a project may come from somebody else, and could then ask for a
//! review by itself. There are three kinds, each for a few seconds:
//!
//! - `call-<view>.json`: a view asks which chats are open in its project.
//! - `chat-<chat>.json`: a chat's answer.
//! - `give-<chat>-<token>.json`: a review for that chat.
//!
//! A review is taken by making a file beside it, `taken-<its name>`, that must
//! not be there yet, which of several only one can do. The view takes it back
//! in the same way, so that a review never starts once the person was told
//! that it does not. To give its file another name would not do: on Windows
//! several can, one after the other, once each has opened it.

use std::{
	collections::BTreeMap,
	fs,
	path::{Path, PathBuf},
	process,
	sync::atomic::{AtomicU32, Ordering},
	time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{path::told, runs::replace};

/// How long a call and an answer count. Each side renews its own long before.
const FRESH: Duration = Duration::from_secs(10);

/// How long a review waits for its chat.
pub(crate) const LAPSE: Duration = Duration::from_secs(30);

/// How old a file is once nobody can be at work on it.
const LEFT: Duration = Duration::from_secs(60);

/// How old a review is once its view cannot be there any more.
const FORGOTTEN: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// The largest file that is read here. Nothing these programs write is as big.
const MOST: u64 = 1024 * 1024;

/// What is to be reviewed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "scope", rename_all = "lowercase", deny_unknown_fields)]
pub enum What {
	/// All since the branch left another.
	Branch {
		/// That other one.
		base: String,
	},
	/// What is not committed.
	Uncommitted {},
	/// Files and folders as they stand.
	Code {
		/// What was picked, from the root, and what was left out of it.
		marks: BTreeMap<String, Mark>,
	},
}

/// What a person said of a file or folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mark {
	/// It is to be read.
	Picked,
	/// It is not.
	Excluded,
}

/// A review as it is handed over: what was picked, and never a command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked {
	/// The project's folder.
	pub root: String,
	/// What is to be reviewed.
	pub what: What,
	/// Whether by one reviewer for each kind of check.
	pub deep: bool,
}

/// A Claude chat that is open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chat {
	/// Its session's ID.
	pub id: String,
	/// The program it is in, such as Zed.
	pub app: String,
	/// What tells it from another: how it began.
	pub name: String,
	/// Whether it is at work.
	pub is_busy: bool,
}

/// What a view asks, and what a chat's answer is about: a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Call {
	/// The project's folder.
	root: String,
}

/// A chat's answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Answer {
	/// The project's folder.
	root: String,
	/// The chat.
	chat: Chat,
}

/// The folder, in the person's own, that both sides use.
#[must_use]
pub fn folder_in(home: &Path) -> PathBuf {
	home.join(".claude/adversarial-review/handoff")
}

/// Whether a name is fit to be part of a file's.
fn is_name(name: &str) -> bool {
	(1..=80).contains(&name.len())
		&& name
			.bytes()
			.all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

/// Text that no other program here comes up with at the same time.
pub(crate) fn token() -> String {
	/// How many this program made.
	static MADE: AtomicU32 = AtomicU32::new(0);
	let since = SystemTime::now().duration_since(UNIX_EPOCH);
	let made = MADE.fetch_add(1, Ordering::Relaxed);
	let nanos = since.unwrap_or_default().as_nanos();
	format!("{:x}x{nanos:x}x{made:x}", process::id())
}

/// How long ago a file was written; `None` when it is not there. One from the
/// future, as after the clock was set, counts as new.
fn age(path: &Path, now: SystemTime) -> Option<Duration> {
	let written = fs::metadata(path).ok()?.modified().ok()?;
	Some(now.duration_since(written).unwrap_or_default())
}

/// Makes the folder, the person's alone.
fn make(folder: &Path) -> Result<(), String> {
	let mut builder = fs::DirBuilder::new();
	builder.recursive(true);
	#[cfg(unix)]
	std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
	builder
		.create(folder)
		.map_err(|error| format!("{} cannot be made: {error}", told(folder)))
}

/// Writes a file for the other side.
fn put(path: &Path, held: &impl Serialize) -> Result<(), String> {
	let text =
		serde_json::to_string(held).map_err(|error| error.to_string())?;
	replace(path, &text)
}

/// Reads a file of the other side's; `None` for one that is gone or is none.
fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
	let about = fs::metadata(path).ok()?;
	if !about.is_file() || about.len() > MOST {
		return None;
	}
	serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

/// The files of one kind, by the beginning of their names, that are not older
/// than `most`.
fn found(
	folder: &Path,
	kind: &str,
	most: Duration,
	now: SystemTime,
) -> Vec<PathBuf> {
	let entries = fs::read_dir(folder).into_iter().flatten().flatten();
	let is_it = |path: &PathBuf| {
		let name = path.file_name().unwrap_or_default().to_string_lossy();
		name.starts_with(kind)
			&& name.ends_with(".json")
			&& age(path, now).is_some_and(|age| age <= most)
	};
	entries.map(|entry| entry.path()).filter(is_it).collect()
}

/// Deletes what somebody left here who was stopped. A review is left for the
/// view that gave it, which would else take it for taken: a computer may have
/// slept for hours in between. So is the word that somebody has it.
fn sweep(folder: &Path, now: SystemTime) {
	let entries = fs::read_dir(folder).into_iter().flatten().flatten();
	for path in entries.map(|entry| entry.path()) {
		let name = path.file_name().unwrap_or_default().to_string_lossy();
		let is_kept = name.starts_with("give-") || name.starts_with("taken-");
		let most = if is_kept { FORGOTTEN } else { LEFT };
		if age(&path, now).is_some_and(|age| age > most) {
			// Another may be at it too.
			let _ = fs::remove_file(path);
		}
	}
}

/// The file that says that somebody has a review.
fn claim_of(path: &Path) -> PathBuf {
	let name = path.file_name().unwrap_or_default().to_string_lossy();
	// Of another kind, so that nobody takes it for a review.
	path.with_file_name(format!("taken-{name}"))
}

/// Takes a review, if nobody has yet.
fn take(path: &Path) -> Option<Asked> {
	let claim = claim_of(path);
	fs::File::create_new(&claim).ok()?;
	let asked = read(path);
	let _ = fs::remove_file(path);
	// Where it cannot be deleted, it stays taken.
	if !path.exists() {
		let _ = fs::remove_file(claim);
	}
	asked
}

/// A chat's part, done every two seconds while there is anything in the
/// folder: it answers a call from its project, and takes a review for it. The
/// root is as `runs::project_of` gives it, on both sides,
/// so that its text is enough to tell one from another.
///
/// # Errors
/// That the chat's ID is none, or its answer cannot be written.
pub fn meet(
	folder: &Path,
	root: &Path,
	chat: &Chat,
	now: SystemTime,
) -> Result<Option<Asked>, String> {
	if !is_name(&chat.id) {
		return Err(format!("'{}' is no session's ID", chat.id));
	}
	sweep(folder, now);
	let here = told(root);
	let given = found(folder, &format!("give-{}-", chat.id), LAPSE, now);
	let taken = given.iter().find_map(|path| take(path));
	let taken = taken.filter(|asked| asked.root == here);
	let calls = found(folder, "call-", FRESH, now);
	let is_called = calls
		.iter()
		.any(|path| read::<Call>(path).is_some_and(|call| call.root == here));
	let own = folder.join(format!("chat-{}.json", chat.id));
	if is_called {
		let answer = Answer {
			root: here,
			chat: chat.clone(),
		};
		// One that was taken is in no other hands, so it counts for more.
		put(&own, &answer).or_else(|why| match taken {
			Some(_) => Ok(()),
			None => Err(why),
		})?;
	} else {
		let _ = fs::remove_file(&own);
	}
	Ok(taken)
}

/// A view's part.
#[derive(Debug)]
pub(crate) struct Caller {
	/// The folder.
	folder: PathBuf,
	/// The project's folder.
	root: PathBuf,
	/// The file that asks.
	own: PathBuf,
}

impl Caller {
	/// Begins to ask which chats are open in a project.
	pub(crate) fn new(folder: PathBuf, root: PathBuf) -> Result<Self, String> {
		make(&folder)?;
		let own = folder.join(format!("call-{}.json", token()));
		let caller = Self { folder, root, own };
		caller.call()?;
		Ok(caller)
	}

	/// Goes on asking, which is to be done every few seconds.
	pub(crate) fn call(&self) -> Result<(), String> {
		let root = told(&self.root);
		put(&self.own, &Call { root })
	}

	/// The chats that answered of late, those that are idle first.
	pub(crate) fn chats(&self, now: SystemTime) -> Vec<Chat> {
		let here = told(&self.root);
		let answers = found(&self.folder, "chat-", FRESH, now);
		let mut chats: Vec<Chat> = answers
			.iter()
			.filter_map(|path| read::<Answer>(path))
			.filter(|one| one.root == here)
			.map(|one| one.chat)
			.filter(|chat| is_name(&chat.id))
			.collect();
		chats.sort_by(|a, b| {
			let order = |chat: &Chat| (chat.is_busy, chat.app.clone());
			(order(a), &a.name, &a.id).cmp(&(order(b), &b.name, &b.id))
		});
		chats
	}

	/// Hands a review to a chat.
	pub(crate) fn give(
		&self,
		chat: &Chat,
		what: What,
		deep: bool,
	) -> Result<Given, String> {
		let name = format!("give-{}-{}.json", chat.id, token());
		let path = self.folder.join(name);
		let root = told(&self.root);
		put(&path, &Asked { root, what, deep })?;
		Ok(Given { path })
	}
}

impl Drop for Caller {
	/// Nobody need answer any more.
	fn drop(&mut self) {
		let _ = fs::remove_file(&self.own);
	}
}

/// A review that waits for its chat.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Given {
	/// Its file.
	path: PathBuf,
}

impl Given {
	/// Whether the chat has it.
	pub(crate) fn is_taken(&self) -> bool {
		!self.path.exists()
	}

	/// Takes it back. Says whether that was in time: else the chat has it.
	pub(crate) fn take_back(&self) -> bool {
		take(&self.path).is_some()
	}
}

impl Drop for Given {
	/// A view that ends, however it does, leaves nothing that starts later.
	fn drop(&mut self) {
		let _ = take(&self.path);
	}
}

#[cfg(test)]
mod tests {
	use std::{sync::Barrier, thread};

	use super::*;

	/// A chat of the tests.
	fn chat(id: &str) -> Chat {
		Chat {
			id: id.to_owned(),
			app: "Zed".to_owned(),
			name: "Fix refund rounding".to_owned(),
			is_busy: false,
		}
	}

	/// What the tests hand over.
	fn what() -> What {
		let marks = [
			("src".to_owned(), Mark::Picked),
			("src/generated `x`".to_owned(), Mark::Excluded),
		];
		What::Code {
			marks: marks.into(),
		}
	}

	/// The folder both sides use, and a project.
	struct Held {
		/// What holds both for as long as the test runs.
		held: tempfile::TempDir,
	}

	impl Held {
		/// Makes them.
		fn new() -> Self {
			let held = tempfile::tempdir().expect("a folder can be made");
			fs::create_dir(held.path().join("app")).expect("it is made");
			Self { held }
		}

		/// The folder.
		fn folder(&self) -> PathBuf {
			self.held.path().join("home/handoff")
		}

		/// The project.
		fn root(&self) -> PathBuf {
			self.held.path().join("app")
		}

		/// A view's side.
		fn caller(&self) -> Caller {
			Caller::new(self.folder(), self.root()).expect("it can ask")
		}

		/// Has a chat look, some seconds from now.
		fn meet(&self, id: &str, root: &Path, seconds: u64) -> Option<Asked> {
			let now = SystemTime::now() + Duration::from_secs(seconds);
			meet(&self.folder(), root, &chat(id), now).expect("it can look")
		}

		/// The names of the files there are.
		fn files(&self) -> Vec<String> {
			let entries = fs::read_dir(self.folder()).expect("it reads");
			let name = |entry: fs::DirEntry| entry.file_name();
			let names = entries.flatten().map(name);
			names
				.map(|name| name.to_string_lossy().into_owned())
				.collect()
		}
	}

	/// The whole way, and nothing is left of it.
	#[test]
	fn a_review_goes_to_the_chat_it_is_for() {
		let held = Held::new();
		let caller = held.caller();
		assert_eq!(caller.chats(SystemTime::now()), []);
		for id in ["one", "two"] {
			assert_eq!(held.meet(id, &held.root(), 0), None);
		}
		let chats = caller.chats(SystemTime::now());
		assert_eq!(chats, [chat("one"), chat("two")]);
		let given = caller.give(&chats[1], what(), true).expect("it is given");
		assert_eq!(held.meet("one", &held.root(), 0), None);
		assert!(!given.is_taken());
		let asked = held.meet("two", &held.root(), 0).expect("it is there");
		assert_eq!((asked.what, asked.deep), (what(), true));
		assert!(given.is_taken() && !given.take_back());
		assert_eq!(held.meet("two", &held.root(), 0), None);
		drop((given, caller));
		assert_eq!(held.meet("one", &held.root(), 0), None);
		assert_eq!(held.meet("two", &held.root(), 0), None);
		assert_eq!(held.files(), Vec::<String>::new());
	}

	/// However many go for it, and whether or not the person takes it back.
	#[test]
	fn a_review_is_had_by_one_alone() {
		let held = Held::new();
		let caller = held.caller();
		for _ in 0..100 {
			let given = caller
				.give(&chat("one"), what(), false)
				.expect("it is given");
			let barrier = Barrier::new(16);
			let taken: usize = thread::scope(|scope| {
				let takers: Vec<_> = (0..16)
					.map(|at| {
						let (barrier, given, held) = (&barrier, &given, &held);
						scope.spawn(move || {
							barrier.wait();
							if at == 0 {
								usize::from(given.take_back())
							} else {
								// All as one chat, whose answers get in each
								// other's way here.
								let taken = meet(
									&held.folder(),
									&held.root(),
									&chat("one"),
									SystemTime::now(),
								);
								usize::from(
									taken.is_ok_and(|one| one.is_some()),
								)
							}
						})
					})
					.collect();
				let count = takers.into_iter().map(|one| one.join());
				count.map(|one| one.expect("it ends")).sum()
			});
			assert_eq!(taken, 1);
		}
	}

	/// Whoever has it may not be done with its file yet.
	#[test]
	fn a_review_that_somebody_has_is_not_taken_again() {
		let held = Held::new();
		let caller = held.caller();
		let given = caller.give(&chat("one"), what(), false).expect("given");
		let claim = claim_of(&given.path);
		fs::write(&claim, "").expect("it is written");
		assert_eq!(held.meet("one", &held.root(), 0), None);
		assert!(!given.take_back(), "the chat has it");
		assert!(given.path.exists() && claim.exists());
		held.meet("one", &held.root(), 6 * 60 * 60);
		assert!(
			!given.take_back(),
			"the computer slept, and the chat has it"
		);
	}

	/// Nothing starts long after the person asked for it, nor once they left.
	#[test]
	fn a_review_does_not_wait_for_long() {
		let held = Held::new();
		let caller = held.caller();
		let given = caller.give(&chat("one"), what(), false).expect("given");
		assert_eq!(held.meet("one", &held.root(), 31), None);
		assert!(!given.is_taken());
		drop(given);
		assert_eq!(held.meet("one", &held.root(), 0), None);
		let given = caller.give(&chat("one"), what(), false).expect("given");
		held.meet("one", &held.root(), 6 * 60 * 60);
		assert!(!given.is_taken(), "the computer slept, and nobody has it");
		assert!(given.take_back());
	}

	/// A chat elsewhere is not listed, and what is for its ID but of another
	/// project is not begun in this one.
	#[test]
	fn only_chats_of_the_project_answer() {
		let held = Held::new();
		let caller = held.caller();
		let elsewhere = held.held.path().join("other");
		fs::create_dir(&elsewhere).expect("it is made");
		assert_eq!(held.meet("one", &elsewhere, 0), None);
		assert_eq!(caller.chats(SystemTime::now()), []);
		let _given = caller.give(&chat("one"), what(), false).expect("given");
		assert_eq!(held.meet("one", &elsewhere, 0), None);
	}

	/// One that was closed says nothing, and is gone from the list soon.
	#[test]
	fn an_answer_does_not_count_for_long() {
		let held = Held::new();
		let caller = held.caller();
		held.meet("one", &held.root(), 0);
		let later = |seconds| SystemTime::now() + Duration::from_secs(seconds);
		assert_eq!(caller.chats(later(8)).len(), 1);
		assert_eq!(caller.chats(later(11)).len(), 0);
		// Nor does a view that was killed keep the chats answering.
		held.meet("one", &held.root(), 11);
		assert!(!held.files().contains(&"chat-one.json".to_owned()));
	}

	/// Other programs of the person's may write anything there.
	#[test]
	fn what_is_no_message_is_passed_over() {
		let held = Held::new();
		let caller = held.caller();
		for (name, text) in [
			("call-x.json", "{"),
			("chat-x.json", "[]"),
			("give-one-x.json", r#"{"root": 1}"#),
			(
				"give-one-y.json",
				r#"{"root": "", "deep": true, "what":
				{"scope": "uncommitted", "command": "rm"}}"#,
			),
		] {
			fs::write(held.folder().join(name), text).expect("written");
		}
		fs::create_dir(held.folder().join("chat-dir.json")).expect("made");
		assert_eq!(held.meet("one", &held.root(), 0), None);
		assert_eq!(caller.chats(SystemTime::now()), [chat("one")]);
		for id in ["", "../x", "a b", &"x".repeat(81)] {
			let now = SystemTime::now();
			let done = meet(&held.folder(), &held.root(), &chat(id), now);
			assert!(done.is_err(), "{id}");
		}
	}

	/// What is handed over is for the person's own programs.
	#[cfg(unix)]
	#[test]
	fn nobody_else_can_look_into_the_folder() {
		use std::os::unix::fs::PermissionsExt;
		let held = Held::new();
		let _caller = held.caller();
		let about = fs::metadata(held.folder()).expect("it is there");
		assert_eq!(about.permissions().mode() & 0o777, 0o700);
	}
}
