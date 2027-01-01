//! The foreman on another computer, as the one here uses it over SSH.
//!
//! It is started by the connection, reads what is asked on lines of JSON, and
//! answers each on a line. It has one folder for all that it does, the one its
//! program stands in: its record, its logs, and a copy of the code of each
//! project. Nothing of the person's own on that computer is read or written,
//! but by the commands that it is asked to run.
//!
//! Such a job belongs to a runner of its own, as every job does, so it goes on
//! when the connection is cut. A job is known by a word that the asker made up
//! before it asked, so that asking twice starts it once.

use std::{
	collections::BTreeMap,
	env, fs,
	fs::File,
	io::{self, BufRead, Read, Seek, SeekFrom, Write},
	path::{Path, PathBuf},
	process::Stdio,
	sync::OnceLock,
	time::Duration,
};

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
	ask, code, git,
	job::{self, EndedBy, Job, RanOn},
	line,
	runner::{self, Order, processes, wrap::Wrap},
	store::Store,
	text::Moment,
	trouble::{Result, Trouble, refused},
	worktrees::size,
};

/// The form of what is asked and answered. Two programs that differ in it do
/// not understand each other.
pub const FORM: u32 = 1;

/// What an answer begins with. All else that comes over the connection is a
/// shell's greeting, and no answer.
pub const MARK: &str = "foreman-says:";

/// What the words of a program begin with that has all it does in the folder it
/// stands in.
pub const WORD: &str = "there";

/// Where the code lies there that was sent last.
pub const REF: &str = "refs/foreman/code";

/// The most of a log or a file that goes into one answer, in bytes.
const CHUNK: usize = 256 * 1024;

/// What is asked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum Ask {
	/// Which program and computer it is.
	Hello,
	/// To put the code that was sent into the project's folder.
	Code {
		/// The project, by [`key`].
		project: String,
		/// The commit that was sent.
		commit: String,
	},
	/// To have a job run there.
	Start(Box<Start>),
	/// How a job stands, and what it printed from a place in its log on.
	Look {
		/// Its word.
		token: String,
		/// The place, in bytes.
		from: u64,
	},
	/// To stop one.
	Stop {
		/// Its word.
		token: String,
	},
	/// Which folders it holds code in, and how large each is.
	Folders,
	/// To delete one of them, with all that was built in it.
	Drop {
		/// It, by [`key`] or [`key_of`].
		folder: String,
	},
	/// To delete all that it made there but its program, where no job runs.
	Clear,
	/// What is in a folder, or a part of a file, of a project's code there.
	File {
		/// The project.
		project: String,
		/// The path from the project's folder on.
		path: String,
		/// The place in the file, in bytes.
		from: u64,
	},
}

/// A job to be run there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Start {
	/// The word by which it is known.
	pub token: String,
	/// The project.
	pub project: String,
	/// The commit whose files it is to run with.
	pub commit: String,
	/// The folder that it runs in, from the project's on; empty for that.
	pub folder: String,
	/// What it is for, as a person reads it.
	pub subject: String,
	/// The kind's name.
	pub kind: String,
	/// What it breaks.
	pub why: Option<String>,
	/// How much memory it expects to hold, in GB, where that was said.
	pub gb: Option<u64>,
	/// How many cores it takes, where that was said.
	pub cores: Option<u64>,
	/// The longest that each command may take, in minutes.
	pub minutes: u64,
	/// Its command.
	pub command: Vec<String>,
	/// In place of that, commands for that computer's shell.
	pub each: Vec<String>,
	/// What they are run with; see [`Hello::has_wraps`].
	#[serde(default)]
	pub wrap: Wrap,
}

/// Which program and computer it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
	/// See [`FORM`].
	pub form: u32,
	/// The program's version.
	pub version: String,
	/// The SHA-256 of the program's file.
	pub sum: String,
	/// Its system and processor, `windows-x86_64`.
	pub system: String,
	/// Whether it heeds [`Start::wrap`], and knows all else that the person may
	/// set for a computer: a foreman before 0.10.0 would run the job without
	/// what is to contain it, and not say so.
	#[serde(default)]
	pub has_wraps: bool,
	/// What there is of the computer.
	pub room: Room,
}

/// What there is of a computer, and what of it is free.
#[derive(
	Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize,
)]
pub struct Room {
	/// Its memory, in bytes.
	pub memory: u64,
	/// How much of that is free.
	pub free: u64,
	/// Its cores.
	pub cores: u64,
	/// How much is free on the disk that the code goes to, in bytes. It is told
	/// only with [`Hello`], and by no foreman before 0.10.0.
	#[serde(default)]
	pub disk: Option<u64>,
}

/// A folder with code there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
	/// Its name.
	pub name: String,
	/// How much it takes on the disk, in bytes.
	pub bytes: u64,
}

/// How a job stands.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stands {
	/// Whether there is a job by this word.
	pub is_known: bool,
	/// Whether it began.
	pub has_begun: bool,
	/// Whether it is over.
	pub is_over: bool,
	/// How much memory it holds.
	pub held: u64,
	/// The most it held.
	pub peak: u64,
	/// How long it ran, in milliseconds.
	pub ran_ms: u64,
	/// How long its processes had a core, in milliseconds.
	pub cpu_ms: u64,
	/// How many commands it has.
	pub steps: u64,
	/// How many of them are over.
	pub steps_done: u64,
	/// Its exit code.
	pub exit: Option<i32>,
	/// Why it ended, by [`EndedBy::name`].
	pub ended_by: Option<String>,
	/// Which of several commands failed.
	pub failed: Vec<String>,
	/// Whether files that git knows changed while it ran.
	pub has_changed: bool,
	/// What it printed from the place asked about on.
	pub printed: String,
	/// The place in its log after that.
	pub at: u64,
	/// Whether there is more of it already.
	pub has_more: bool,
	/// What there is of the computer.
	pub room: Room,
	/// The folder with its code, by its name; empty from a foreman before
	/// 0.10.0.
	#[serde(default)]
	pub code: String,
}

/// What is at a path of a project's code there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Piece {
	/// A folder, with the names in it.
	Folder(Vec<String>),
	/// Bytes of a file, in base 64, and whether more follow.
	Bytes(String, bool),
}

/// An answer: what was asked for, or why it is not given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Said<T> {
	/// It.
	Ok(T),
	/// Why not.
	No(String),
	/// Why not now, where the same may be done in a moment.
	Later(String),
}

/// Whether a path stays in the folder it is taken from, on every system.
#[must_use]
pub fn is_within(path: &str) -> bool {
	!path.contains(['\\', ':'])
		&& !path.is_empty()
		&& path.split('/').all(|it| !["", ".", ".."].contains(&it))
}

/// The name of a path's last folder, so many letters of it at the most, made of
/// nothing that any shell or file system reads as more than a letter.
fn plain_name(path: &str, most: usize) -> String {
	let name = Path::new(path).file_name().unwrap_or_default();
	let name = name.to_string_lossy().to_lowercase();
	let own: String = name
		.chars()
		.filter(|it| it.is_ascii_alphanumeric() || *it == '-')
		.take(most)
		.collect();
	let own = own.trim_matches('-');
	if own.is_empty() { "p" } else { own }.to_owned()
}

/// How many digits a sum of a path has.
const SUM: usize = 8;

/// A few digits that tell a path from others whose last folder has its name.
fn sum_of_path(path: &str) -> String {
	hex(&Sha256::digest(path.as_bytes()))[..SUM].to_owned()
}

/// A project's name on another computer: that of its folder, and a sum of the
/// whole path, since two may have one name.
#[must_use]
pub fn key(project: &str) -> String {
	format!("{}-{}", plain_name(project, 40), sum_of_path(project))
}

/// The same for a worktree that has a folder of its own there: it begins with
/// the project's name, by which the person finds it.
#[must_use]
pub fn key_of(project: &str, worktree: &str) -> String {
	if project == worktree {
		return key(project);
	}
	format!(
		"{}-{}-{}",
		plain_name(project, 20),
		plain_name(worktree, 24),
		sum_of_path(worktree)
	)
}

/// Whether this is a name as [`key`] makes them.
fn is_key(name: &str) -> bool {
	!name.is_empty()
		&& !name.starts_with('-')
		&& name.len() <= 64
		&& name.chars().all(|it| {
			it.is_ascii_lowercase() || it.is_ascii_digit() || it == '-'
		})
}

/// Whether this is a word for a job.
fn is_token(word: &str) -> bool {
	is_key(word)
}

/// Bytes as digits.
fn hex(bytes: &[u8]) -> String {
	bytes.iter().map(|it| format!("{it:02x}")).collect()
}

/// The SHA-256 of a file.
///
/// # Errors
/// That it cannot be read.
pub fn sum_of(file: &Path) -> io::Result<String> {
	let mut file = File::open(file)?;
	let mut sum = Sha256::new();
	io::copy(&mut file, &mut sum)?;
	Ok(hex(&sum.finalize()))
}

/// The folder of the program, where this one works for another computer.
static SERVED: OnceLock<PathBuf> = OnceLock::new();

/// The folder for all that this program does, where it works for another
/// computer; `None` for one that does it for the person here.
#[must_use]
pub fn served() -> Option<&'static Path> {
	SERVED.get().map(PathBuf::as_path)
}

/// Has this program do all in the folder that it stands in, and gives that.
///
/// # Errors
/// That it is not known where it stands.
pub fn settle() -> Result<PathBuf> {
	let failed = |error| Trouble::File("this program".into(), error);
	let program = env::current_exe().map_err(failed)?;
	let Some(folder) = program.parent() else {
		return refused("it stands in no folder");
	};
	Ok(SERVED.get_or_init(|| folder.to_owned()).clone())
}

/// The folder with the code of a project.
fn folder_of(own: &Path, project: &str) -> Result<PathBuf> {
	if !is_key(project) {
		return refused("that is no name of a project");
	}
	Ok(own.join("code").join(project))
}

/// What foreman sets in a repository that it made. It is set last, so that it
/// says that all else is.
const MADE: (&str, &str) = ("foreman.made", "1");

/// Whether a folder is a repository that foreman made to the end.
fn is_marked(folder: &Path) -> bool {
	// Else git would look in the folders above it.
	folder.join(".git").exists()
		&& git::text(folder, &["config", "--local", "--get", MADE.0])
			.is_ok_and(|it| it == MADE.1)
}

/// Sees to it that a project has a folder for its code, and gives that. One that
/// was not made to the end is, and so is one of a foreman that set less.
fn made(own: &Path, project: &str) -> Result<PathBuf> {
	let folder = folder_of(own, project)?;
	let is_there = folder.join(".git").exists();
	if is_marked(&folder) {
		return Ok(folder);
	}
	fs::create_dir_all(&folder).map_err(|error| {
		Trouble::File(format!("{} cannot be made", folder.display()), error)
	})?;
	git::text(&folder, &["init", "--quiet", "--template="])?;
	for (name, value) in [
		// The files are to be those that were sent, to the byte.
		("core.autocrlf", "false"),
		// Else what a project calls text gets the line ends of this system.
		("core.eol", "lf"),
		("core.longpaths", "true"),
		("core.hooksPath", ".git/none"),
		("gc.auto", "0"),
	] {
		git::text(&folder, &["config", name, value])?;
	}
	if is_there {
		// Without it git writes every file anew, by these settings.
		match fs::remove_file(folder.join(".git/index")) {
			Err(error) if error.kind() != io::ErrorKind::NotFound => {
				return Err(Trouble::File("git's index".into(), error));
			}
			_ => {}
		}
	}
	git::text(&folder, &["config", MADE.0, MADE.1])?;
	Ok(folder)
}

/// Takes in what git sends of a project's code. `asked` is the project as the
/// asker's git wrote it, in quotes that not every shell takes away.
///
/// # Errors
/// That git could not be started, or that it is no project.
pub fn receive(asked: &str) -> Result<i32> {
	let project = asked.trim_matches(['\'', '"', '/']);
	let folder = made(&settle()?, project)?;
	let done = git::command(&folder, &["receive-pack", "."])
		.env_remove("GIT_OPTIONAL_LOCKS")
		.stdin(Stdio::inherit())
		.status()
		.map_err(|error| Trouble::File("git could not be run".into(), error))?;
	Ok(done.code().unwrap_or(1))
}

/// Puts the code that was sent into the project's folder: exactly that, but
/// for what git is told to leave out, such as a build's folder, which stays.
/// Gives its tree.
fn put_code(own: &Path, project: &str, commit: &str) -> Result<String> {
	let is_id = (40..=64).contains(&commit.len())
		&& commit.bytes().all(|it| it.is_ascii_hexdigit());
	if !is_id {
		return refused("that is no commit");
	}
	let folder = folder_of(own, project)?;
	let mut store = Store::open(&ask::record(own))?;
	// What is left of a runner that is gone keeps nobody out.
	line::tidy(&mut store, Moment::now())?;
	let root = crate::project::of(&folder)?;
	let open = job::open(store.read())?;
	let has_job = open.iter().any(|it| {
		it.project == root && (it.began_at.is_some() || has_runner(it))
	});
	if has_job {
		return refused("a job runs in that folder still, or is about to");
	}
	let steps: [&[&str]; 2] = [
		&["checkout", "--quiet", "--force", "--detach", commit],
		// Not what it leaves out: that is a build's, and keeps it warm.
		&["clean", "--quiet", "-ffd"],
	];
	for step in steps {
		let ran = git::command(&folder, step)
			// Else those files stay as they are sent, which says so.
			.env("GIT_LFS_SKIP_SMUDGE", "1")
			.env_remove("GIT_OPTIONAL_LOCKS")
			.output();
		git::printed(step[0], ran)?;
	}
	Ok(code::tree(&folder)?.tree)
}

/// Whether the process that is to do a job is there.
fn has_runner(job: &Job) -> bool {
	let runner = job.runner.as_deref();
	runner.is_some_and(|it| processes::alive(&[it]).contains(it))
}

/// The number of the job that is known by a word.
fn numbered(store: &Store, token: &str) -> Result<Option<i64>> {
	Ok(store
		.read()
		.query_row("SELECT id FROM jobs WHERE token = ?1", [token], |row| {
			row.get(0)
		})
		.optional()?)
}

/// Whether a job that was asked for before is to be left as it is: it runs, is
/// about to, or is over. One that nothing came of, since the connection was cut
/// between its place in line and its runner, is given up here, and its word is
/// free again.
fn is_seen_to(store: &mut Store, id: i64) -> Result<bool> {
	let job = job::find(store.read(), id)?;
	// Until its runner has it, whoever put it in line stands for that. Where it
	// is this very process, it was asked once more after it failed.
	let is_own = job.runner.is_some() && job.runner == processes::own();
	let has_runner = has_runner(&job) && !is_own;
	if job.began_at.is_some() || job.ended_at.is_some() || has_runner {
		return Ok(true);
	}
	let write = store.write()?;
	// A runner that came just now has it.
	let count = write.execute(
		&format!(
			"UPDATE jobs SET ended_at = ?2, ended_by = {}, token = NULL
			 WHERE id = ?1 AND began_at IS NULL AND ended_at IS NULL
				AND runner IS ?4",
			job::KEPT_REASON
		),
		params![id, Moment::now().0, EndedBy::GivenUp.name(), job.runner],
	)?;
	write.commit()?;
	Ok(count == 0)
}

/// The folder of a project's code that a job runs in.
fn folder_in(root: &Path, folder: &str) -> Result<PathBuf> {
	if folder.is_empty() {
		return Ok(root.to_owned());
	}
	let name = crate::text::line(folder);
	let own = fs::canonicalize(root)
		.map_err(|error| Trouble::File(root.display().to_string(), error))?;
	let at = is_within(folder)
		.then(|| fs::canonicalize(own.join(folder)).ok())
		.flatten()
		.filter(|it| it.is_dir());
	match at {
		// Not the whole path as it is known now: on Windows that has a form
		// which not every program takes.
		Some(at)
			if at.starts_with(&own) && !at.starts_with(own.join(".git")) =>
		{
			Ok(root.join(folder))
		}
		Some(_) => refused("that leads out of the project's folder"),
		None => refused(format!(
			"the folder {name} is not there: git sends no folder without files \
			 that it knows"
		)),
	}
}

/// Has a job run, unless it was asked for before.
fn start(own: &Path, given: &Start) -> Result<()> {
	if !is_token(&given.token) {
		return refused("that is no word for a job");
	}
	let folder = folder_of(own, &given.project)?;
	let mut store = Store::open(&ask::record(own))?;
	if let Some(id) = numbered(&store, &given.token)?
		&& is_seen_to(&mut store, id)?
	{
		return Ok(());
	}
	if git::text(&folder, &["rev-parse", "HEAD"])? != given.commit {
		return refused(
			"what is there is no longer the code that was sent for this job: \
			 other code came meanwhile. Run it again",
		);
	}
	let folder = folder_in(&folder, &given.folder)?;
	let mut words: Vec<String> = Vec::new();
	let mut say = |name: &str, value: &str| {
		words.extend([name.to_owned(), value.to_owned()]);
	};
	let subject = crate::text::line(&given.subject);
	say("--there", &subject);
	say("--as", &given.kind);
	say("--minutes", &given.minutes.max(1).to_string());
	if let Some(why) = &given.why {
		say("--why", why);
	}
	if let Some(gb) = given.gb {
		say("--gb", &gb.to_string());
	}
	if let Some(cores) = given.cores {
		say("--cores", &cores.to_string());
	}
	if !given.wrap.is_none() {
		let wrap = serde_json::to_string(&given.wrap).unwrap_or_default();
		say("--wrap", &wrap);
	}
	let mut each = None;
	if given.each.is_empty() {
		words.push("--".into());
		words.extend(given.command.iter().cloned());
	} else {
		let file = own.join(format!("{}.txt", given.token));
		fs::write(&file, given.each.join("\n")).map_err(|error| {
			Trouble::File(
				format!("{} cannot be written", file.display()),
				error,
			)
		})?;
		say("--each", &file.to_string_lossy());
		each = Some(file);
	}
	let order = Order {
		there: Some(subject),
		token: Some(given.token.clone()),
		kind: given.kind.clone(),
		minutes: Some(given.minutes.max(1)),
		why: given.why.clone(),
		gb: given.gb,
		cores: given.cores,
		each: each.clone(),
		command: given.command.clone(),
		wrap: given.wrap.clone(),
		words,
		..Order::default()
	};
	let done = runner::enlist(own, &folder, &mut store, &order);
	if let Some(file) = each {
		let _ = fs::remove_file(file);
	}
	done.map(|_| ())
}

/// What a file holds from a place on, up to so much of it.
fn bytes_of(file: &Path, from: u64) -> io::Result<(Vec<u8>, bool)> {
	let mut file = File::open(file)?;
	let size = file.metadata()?.len();
	file.seek(SeekFrom::Start(from))?;
	let mut bytes = Vec::new();
	file.take(CHUNK as u64).read_to_end(&mut bytes)?;
	let has_more = from.saturating_add(bytes.len() as u64) < size;
	Ok((bytes, has_more))
}

/// How a job stands.
fn look(own: &Path, token: &str, from: u64, room: Room) -> Result<Stands> {
	let mut store = Store::open(&ask::record(own))?;
	line::tidy(&mut store, Moment::now())?;
	let Some(id) = numbered(&store, token)? else {
		return Ok(Stands {
			room,
			..Stands::default()
		});
	};
	// First, so that of one that is over all is there that it printed.
	let job = job::find(store.read(), id)?;
	let is_over = job.ended_at.is_some();
	let log = job.log.as_ref().map(PathBuf::from);
	let read = log.and_then(|log| bytes_of(&log, from).ok());
	let (mut bytes, has_more) = read.unwrap_or_default();
	// A line is not cut in two while the rest of it is to come.
	if (has_more || !is_over)
		&& let Some(end) = bytes.iter().rposition(|&it| it == b'\n')
	{
		bytes.truncate(end + 1);
	} else if !has_more && !is_over && bytes.len() < CHUNK {
		bytes.clear();
	}
	Ok(Stands {
		is_known: true,
		has_begun: job.began_at.is_some(),
		is_over,
		held: job.held,
		peak: job.peak,
		ran_ms: job.ran_ms,
		cpu_ms: job.cpu_ms,
		steps: job.steps,
		steps_done: job.steps_done,
		exit: job.exit,
		ended_by: job.ended_by.map(|it| it.name().to_owned()),
		failed: job.failed,
		has_changed: job.code == RanOn::Changed,
		at: from + bytes.len() as u64,
		printed: String::from_utf8_lossy(&bytes).into_owned(),
		has_more,
		room,
		code: crate::project::name(&job.project),
	})
}

/// Has a job stopped, whether it waits or runs. One that is not known never
/// began.
fn stop(own: &Path, token: &str) -> Result<()> {
	let mut store = Store::open(&ask::record(own))?;
	let write = store.write()?;
	let now = Moment::now().0;
	write.execute(
		"UPDATE jobs SET stop_asked_at = ?2, ended_by = ?3
		 WHERE token = ?1 AND ended_at IS NULL AND stop_asked_at IS NULL",
		params![token, now, EndedBy::Session.name()],
	)?;
	write.execute(
		"UPDATE jobs SET ended_at = ?2
		 WHERE token = ?1 AND ended_at IS NULL AND began_at IS NULL",
		params![token, now],
	)?;
	write.commit()?;
	Ok(())
}

/// What is at a path of a project's code. It does not lead out of that, by a
/// link neither.
fn file(own: &Path, project: &str, path: &str, from: u64) -> Result<Piece> {
	use base64::Engine;
	let root = folder_of(own, project)?;
	let failed = |error| Trouble::File(crate::text::line(path), error);
	let root = fs::canonicalize(root).map_err(failed)?;
	let file = fs::canonicalize(root.join(path)).map_err(failed)?;
	if !file.starts_with(&root) || file.starts_with(root.join(".git")) {
		return refused("that leads out of the project's folder");
	}
	if file.is_dir() {
		let entries = fs::read_dir(file).map_err(failed)?.flatten();
		let names = entries.filter_map(|it| it.file_name().into_string().ok());
		let mut names: Vec<String> = names.collect();
		names.sort();
		return Ok(Piece::Folder(names));
	}
	let (bytes, has_more) = bytes_of(&file, from).map_err(failed)?;
	let bytes = base64::engine::general_purpose::STANDARD.encode(bytes);
	Ok(Piece::Bytes(bytes, has_more))
}

/// What the name of a folder ends with that is being deleted. What is left of
/// one is no code any more, and goes with the next try.
const GONE: &str = ".gone";

/// Whether foreman made a folder among those with code: its name ends as
/// [`key`] has it end, and it has the mark, or is what is left of one.
fn is_own(folder: &Path) -> bool {
	let name = folder.file_name().unwrap_or_default().to_string_lossy();
	let (name, is_gone) = name
		.strip_suffix(GONE)
		.map_or((&*name, false), |it| (it, true));
	let sum = name.rsplit('-').next().unwrap_or_default();
	is_key(name)
		&& sum.len() == SUM
		&& sum.bytes().all(|it| it.is_ascii_hexdigit())
		&& (is_gone || is_marked(folder))
}

/// The folders with code, each with its size.
fn folders(own: &Path) -> Vec<Held> {
	let entries = fs::read_dir(own.join("code")).into_iter().flatten();
	let mut all: BTreeMap<String, u64> = BTreeMap::new();
	for entry in entries.flatten() {
		let name = entry.file_name().to_string_lossy().into_owned();
		let name = name.strip_suffix(GONE).unwrap_or(&name);
		if is_own(&entry.path()) {
			*all.entry(name.to_owned()).or_default() +=
				size::sum(&entry.path());
		}
	}
	let all = all.into_iter();
	all.map(|(name, bytes)| Held { name, bytes }).collect()
}

/// Deletes one of them, where no job is to run in it.
fn drop_folder(own: &Path, name: &str) -> Result<()> {
	let folder = folder_of(own, name)?;
	let gone = own.join("code").join(format!("{name}{GONE}"));
	let failed =
		|error| Trouble::File(format!("{name} cannot be deleted"), error);
	if gone.exists() {
		fs::remove_dir_all(&gone).map_err(failed)?;
	}
	if !folder.exists() {
		return Ok(());
	}
	let mut store = Store::open(&ask::record(own))?;
	line::tidy(&mut store, Moment::now())?;
	let root = crate::project::of(&folder)?;
	if job::open(store.read())?.iter().any(|it| it.project == root) {
		return refused(format!("a job runs in {name} still, or waits"));
	}
	// Away at once, or not at all: git would take one that is half there for
	// whole.
	fs::rename(&folder, &gone).map_err(failed)?;
	fs::remove_dir_all(&gone).map_err(failed)
}

/// Deletes a folder if nothing is in it.
fn drop_empty(folder: &Path) -> Result<()> {
	let is_empty = fs::read_dir(folder).is_ok_and(|mut it| it.next().is_none());
	if is_empty {
		fs::remove_dir(folder).map_err(|error| {
			Trouble::File(folder.display().to_string(), error)
		})?;
	}
	Ok(())
}

/// Deletes all that foreman put into the folder but the program itself, which
/// runs. The person may have chosen a folder that they had already, so what
/// foreman did not make is left alone, even in a folder of the same name.
fn clear(own: &Path) -> Result<()> {
	let home = env::home_dir().and_then(|it| fs::canonicalize(it).ok());
	if home.is_some() && home == fs::canonicalize(own).ok() {
		return refused(
			"foreman stands in your own folder there, beside what is yours, so \
			 nothing is deleted: take the computer out of the settings, and \
			 delete the program by hand",
		);
	}
	let record = ask::record(own);
	if record.exists() {
		let mut store = Store::open(&record)?;
		line::tidy(&mut store, Moment::now())?;
		if !job::open(store.read())?.is_empty() {
			return refused("a job runs there still, or waits: stop it first");
		}
	}
	let code = own.join("code");
	let mut its: Vec<PathBuf> = fs::read_dir(&code)
		.into_iter()
		.flatten()
		.flatten()
		.map(|it| it.path())
		.filter(|it| is_own(it))
		.collect();
	its.push(own.join(".claude/foreman"));
	for folder in its {
		if folder.exists() {
			fs::remove_dir_all(&folder).map_err(|error| {
				Trouble::File(folder.display().to_string(), error)
			})?;
		}
	}
	drop_empty(&code)?;
	drop_empty(&own.join(".claude"))
}

/// Answers one line.
fn answer(own: &Path, asked: &str, room: Room) -> Result<serde_json::Value> {
	fn told(it: impl Serialize) -> serde_json::Value {
		serde_json::to_value(it).unwrap_or_default()
	}
	let asked: Ask = serde_json::from_str(asked)
		.map_err(|why| Trouble::Refused(format!("not understood: {why}")))?;
	Ok(match asked {
		Ask::Hello => {
			let program = env::current_exe().and_then(|it| sum_of(&it));
			told(Hello {
				form: FORM,
				version: env!("CARGO_PKG_VERSION").to_owned(),
				sum: program.unwrap_or_default(),
				system: format!("{}-{}", env::consts::OS, env::consts::ARCH),
				has_wraps: true,
				room: Room {
					disk: size::left(own),
					..room
				},
			})
		}
		Ask::Code { project, commit } => {
			told(put_code(own, &project, &commit)?)
		}
		Ask::Start(given) => told(start(own, &given)?),
		Ask::Look { token, from } => told(look(own, &token, from, room)?),
		Ask::Stop { token } => told(stop(own, &token)?),
		Ask::Folders => told(folders(own)),
		Ask::Drop { folder } => told(drop_folder(own, &folder)?),
		Ask::Clear => told(clear(own)?),
		Ask::File {
			project,
			path,
			from,
		} => told(file(own, &project, &path, from)?),
	})
}

/// Answers what comes over the connection, until that ends.
///
/// # Errors
/// That this program stands in no folder.
pub fn serve() -> Result<()> {
	let own = settle()?;
	let mut gauge = processes::Gauge::over(Duration::ZERO);
	for asked in io::stdin().lock().lines() {
		let Ok(asked) = asked else {
			break;
		};
		if asked.trim().is_empty() {
			continue;
		}
		let used = gauge.as_mut().map(processes::Gauge::look);
		let room = Room {
			memory: used.map_or(0, |it| it.total),
			free: used.map_or(0, |it| it.free),
			cores: processes::cores(),
			disk: None,
		};
		let said = match answer(&own, &asked, room) {
			Ok(it) => Said::Ok(it),
			// Another program held it for too long.
			Err(why @ Trouble::Record(_)) => Said::Later(why.to_string()),
			Err(why) => Said::No(why.to_string()),
		};
		let said = serde_json::to_string(&said).unwrap_or_default();
		let mut out = io::stdout().lock();
		if writeln!(out, "{MARK}{said}")
			.and_then(|()| out.flush())
			.is_err()
		{
			break;
		}
	}
	Ok(())
}

/// What a key may ask for that allows nothing but this: to be asked, or to take
/// in a project's code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Allowed {
	/// See [`serve`].
	Serve,
	/// See [`receive`], of this project.
	Receive(String),
}

/// Reads what SSH was asked to run, for a key that is held to this program.
///
/// # Errors
/// That it is anything else.
pub fn allowed(asked: &str) -> Result<Allowed> {
	let words: Vec<&str> = asked.split_whitespace().collect();
	match *words {
		// Whichever program was named, it is this one that runs.
		[_, WORD] => Ok(Allowed::Serve),
		[_, WORD, "receive", project]
			if is_key(project.trim_matches(['\'', '"', '/'])) =>
		{
			Ok(Allowed::Receive(project.to_owned()))
		}
		_ => refused("this key allows nothing but foreman"),
	}
}

/// Reads an answer from a line; `None` for one that is none.
#[must_use]
pub fn read_answer(line: &str) -> Option<Said<serde_json::Value>> {
	serde_json::from_str(line.trim().strip_prefix(MARK)?).ok()
}

/// The files that git does not know in some code, in a line; `None` for none.
#[must_use]
pub fn not_sent(untracked: &BTreeMap<String, String>) -> Option<String> {
	/// How many are named.
	const NAMED: usize = 5;
	if untracked.is_empty() {
		return None;
	}
	let names: Vec<String> = untracked
		.keys()
		.take(NAMED)
		.map(|it| crate::text::line(it))
		.collect();
	let more = match untracked.len().saturating_sub(NAMED) {
		0 => String::new(),
		more => format!(" and {more} more"),
	};
	Some(format!(
		"not sent, since git does not know {}: {}{more}",
		if untracked.len() == 1 { "it" } else { "them" },
		names.join(", ")
	))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_projects_name_there_is_plain_and_its_own() {
		let one = key("/Users/x/My App é");
		assert!(is_key(&one) && one.starts_with("myapp-"), "{one}");
		assert_ne!(one, key("/Users/y/My App é"));
		let of = |tree: &str| key_of("/x/app", tree);
		assert_eq!(of("/x/app"), key("/x/app"));
		let long = of(&format!("/trees/{}", "Fix-".repeat(30)));
		assert!(is_key(&long) && long.starts_with("app-fix-fix-"), "{long}");
		assert_ne!(of("/one/side"), of("/other/side"));
		assert!(is_key(&key("/")) && is_key(&key("/a/---")));
		for wrong in ["", "..", "a/b", "a b", "-x", "A", "a;b", "a\\b"] {
			assert!(!is_key(wrong), "{wrong}");
		}
	}

	#[test]
	fn a_key_that_allows_only_foreman_allows_nothing_else() {
		let serve = allowed(r"foreman\foreman.exe there");
		assert_eq!(serve.ok(), Some(Allowed::Serve));
		let receive = allowed("foreman there receive 'app-1'");
		assert_eq!(receive.ok(), Some(Allowed::Receive("'app-1'".into())));
		for wrong in [
			"",
			"sh",
			"foreman",
			"foreman there; sh",
			"foreman there run -- sh",
			"foreman there receive '../x'",
			"foreman there receive 'app-1' x",
		] {
			assert!(allowed(wrong).is_err(), "{wrong}");
		}
	}

	#[test]
	fn what_a_shell_says_first_is_no_answer() {
		assert_eq!(read_answer("Welcome to Windows"), None);
		let said = read_answer("foreman-says:{\"no\":\"why\"}\r\n");
		assert_eq!(said, Some(Said::No("why".into())));
	}

	/// A job that nothing came of is given up, for whoever asks for it again;
	/// but one that the person here stopped says so.
	#[test]
	fn a_job_without_a_runner_leaves_the_persons_stop() {
		for (asked, by) in [("7", EndedBy::Person), ("NULL", EndedBy::GivenUp)]
		{
			let folder = tempfile::tempdir().expect("a folder is made");
			let path = folder.path().join("x.db");
			let mut store = Store::open(&path).expect("it opens");
			let write = store.write().expect("it is written");
			write
				.execute_batch(&format!(
					"INSERT INTO jobs (id, project, kind, command, folder,
						expects, is_alone, most_seconds, asked_at, runner,
						token, stop_asked_at)
					 VALUES (1, 'p', 'build', 'x', '/', 1, 0, 1, 1, '1:1 x',
						't', {asked})"
				))
				.expect("it is there");
			write.commit().expect("it is kept");
			assert!(!is_seen_to(&mut store, 1).expect("it is looked at"));
			let job = job::find(store.read(), 1).expect("it is there");
			assert_eq!(job.ended_by, Some(by));
		}
	}
}
