//! Running a command for a piece of work: in turn, measured, and held to its
//! limits, with a result that names the code it ran on.
//!
//! Whoever orders a job only puts it in line and watches it, as [`watcher`]
//! says. The runner is a process of its own, which stays with its job until that
//! is over. A second, small process
//! guards the job meanwhile: should the runner be ended with no chance to do
//! anything, the guard ends the job with all it started.

pub mod afar;
mod each;
pub mod processes;
pub mod wrap;

use std::{
	env,
	fs::{self, File, OpenOptions},
	io::{self, BufRead, Read, Seek, SeekFrom, Write},
	path::{Path, PathBuf},
	process::{Child, ChildStdin, Command, Stdio},
	sync::{
		Arc, Mutex, PoisonError,
		atomic::{AtomicBool, Ordering},
		mpsc::RecvTimeoutError,
	},
	thread,
	time::{Duration, Instant},
};

use process_wrap::std::{ChildWrapper, CommandWrap};
use rusqlite::params;

use crate::{
	ask, code,
	computer::Computer,
	git, handover, happened,
	job::{self, EndedBy, JobKind, RanOn},
	kind::{DoneBy, any_of},
	line,
	outcome::{self, Evidence},
	piece::{self, PieceId, Subject},
	project,
	settings::{GB, Settings},
	stage::Grounds,
	store::Store,
	text::{Moment, counted, lasting},
	there,
	trouble::{Result, Trouble, refused},
	watcher::{self, Watching},
};
use processes::{Family, Gauge, MARK, Used};
use wrap::Wrap;

/// How much a job is reckoned with that says nothing and never ran before.
pub(crate) const USUAL_BYTES: u64 = 8 * GB;

/// How often a job's processes are looked at.
const LOOK: Duration = Duration::from_millis(250);

/// The same of one that only sleeps, for [`CALM_AFTER`] by now.
const CALM: Duration = Duration::from_secs(1);

/// For how long a job must have done nothing to be looked at less often.
const CALM_AFTER: Duration = Duration::from_secs(30);

/// How long the guard waits for a sign of the runner, and how often in a row it
/// does so in vain before it ends the job.
const BEAT: Duration = Duration::from_secs(2);

/// See [`BEAT`].
const MISSED: u32 = 4;

/// How often the runner gives a sign.
const SIGN: Duration = Duration::from_millis(500);

/// How long the runner may be at one thing and still gives signs. On a busy
/// computer with Windows it took over 10 seconds to list the processes.
const STUCK: Duration = Duration::from_secs(60);

/// How long a runner tries to take the job that it was started for.
const TAKEN_WITHIN: Duration = Duration::from_secs(45);

/// How long it is tried to make a job known, and to write what came of it,
/// while the record is out of reach.
const KNOWN_WITHIN: Duration = Duration::from_secs(60);

/// See [`KNOWN_WITHIN`].
const KEPT_WITHIN: Duration = Duration::from_secs(15 * 60);

/// The most that a job may print, in bytes.
const MOST_PRINTED: u64 = 2 * GB;

/// How often the record is told of it, and asked whether it is to stop.
const TELL: Duration = Duration::from_secs(1);

/// How long the use of the cores is measured before a job may start.
const MEASURED: Duration = Duration::from_millis(300);

/// The most that one look counts as time that the job ran. More has passed only
/// where the computer slept.
const MOST_PASSED: Duration = Duration::from_secs(5);

/// How many lines of the log are printed of a job that failed.
const LAST_LINES: usize = 40;

/// What the runner is asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Order {
	/// The piece it is for.
	pub piece: Option<String>,
	/// The wave it is for.
	pub wave: Option<String>,
	/// The kind's name.
	pub kind: String,
	/// The part of the full checks.
	pub part: Option<String>,
	/// How much memory it expects to hold, in GB.
	pub gb: Option<u64>,
	/// How many cores it takes.
	pub cores: Option<u64>,
	/// Whether it wants the computer to itself.
	pub is_alone: bool,
	/// The longest it may take, in minutes.
	pub minutes: Option<u64>,
	/// What it breaks.
	pub why: Option<String>,
	/// Whether it does so only in a copy, and not in this folder.
	pub is_in_copy: bool,
	/// Whether it is to run though this folder does not have the code of what
	/// it is for.
	pub is_anyway: bool,
	/// The other computer that it uses.
	pub host: Option<String>,
	/// A file with a command on each line.
	pub each: Option<PathBuf>,
	/// The command.
	pub command: Vec<String>,
	/// The notes with which it is handed over.
	pub then: Option<PathBuf>,
	/// The same, where a fresh agent is wanted only if it fails.
	pub if_failed: Option<PathBuf>,
	/// What it is to bring back of what it leaves on another computer, by paths
	/// from the project's folder on.
	pub bring: Vec<String>,
	/// What it is for, by the word of the foreman on another computer, which
	/// asks for it: nothing is looked up here then.
	pub there: Option<String>,
	/// The word by which that one knows it.
	pub token: Option<String>,
	/// The job in line that this runner does, where one was ordered before.
	pub job: Option<i64>,
	/// What its commands are run with, by the word of the foreman that asks for
	/// it from another computer.
	pub wrap: Wrap,
	/// Whether it only tries another computer, and is for nothing.
	pub is_try: bool,
	/// All words of it as they were given.
	pub words: Vec<String>,
}

/// What a job is for that only tries another computer, as the person reads it.
const TRY: &str = "a try, for no piece";

/// One command of a job.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
	/// A program with its arguments, just as they were given.
	Program(Vec<String>),
	/// A line for the system's shell.
	Line(String),
}

impl Step {
	/// The command that runs it, with these words before it.
	fn command(&self, run_in: &[String]) -> Command {
		if let Some((program, rest)) = run_in.split_first() {
			let mut command = Command::new(program);
			command.args(rest);
			match self {
				Self::Program(words) => command.args(words),
				// The shell of what it runs in, which may be another system.
				Self::Line(line) => command.args(["sh", "-c", line]),
			};
			return command;
		}
		match self {
			Self::Program(words) => {
				let mut command = Command::new(&words[0]);
				command.args(&words[1..]);
				command
			}
			Self::Line(line) => each::shell(line),
		}
	}

	/// It as one text, as a shell would take it.
	fn text(&self) -> String {
		match self {
			Self::Program(words) => {
				let words: Vec<String> =
					words.iter().map(|word| each::quoted(word)).collect();
				words.join(" ")
			}
			Self::Line(line) => line.clone(),
		}
	}
}

/// How a command ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Ended {
	/// Its exit code.
	exit: i32,
	/// Why it ended, where not by itself.
	by: Option<EndedBy>,
}

/// A job as the runner has it.
struct Running {
	/// The record.
	store: Store,
	/// The person's folder.
	home: PathBuf,
	/// Its number.
	id: i64,
	/// What marks its processes.
	mark: String,
	/// Which kind of job.
	kind: JobKind,
	/// Whether it uses another computer.
	is_elsewhere: bool,
	/// Whether the foreman on another computer has begun it.
	is_begun_there: bool,
	/// Since when nobody watches a job on another computer that was watched.
	gone_since: Option<Instant>,
	/// The computer that it ran on by foreman's own doing.
	elsewhere: Option<String>,
	/// What was brought back from there, in words for the result.
	brought: Vec<String>,
	/// How much it expects to hold.
	expects: u64,
	/// The most it may hold, where it is held to that.
	most_bytes: Option<u64>,
	/// The longest each command may run.
	most: Duration,
	/// How much all jobs together may hold.
	share: u64,
	/// In a shortage of memory: which jobs it leaves it to, to be the one that
	/// ends, each with since when.
	left_to: Vec<(i64, Instant)>,
	/// Whether the last look in a shortage could not use the record to settle
	/// who ends.
	is_unsettled: bool,
	/// The most it held.
	peak: u64,
	/// How long the processes of its commands that are over had a core.
	cpu_before: u64,
	/// The same of all of them, in milliseconds.
	cpu_ms: u64,
	/// How long it ran.
	ran: Duration,
	/// Those that may go on in the background, by what they are called.
	spared: Vec<String>,
	/// Which of its processes it left running, by what they are called.
	left: Vec<String>,
	/// Why the command that runs now, or ran last, was ended at a limit of
	/// memory, with what held the most then: `ended at its memory limit: rustc
	/// held 5.9 GB`. `None` where it was not, or nothing is known to have.
	most_held: Option<String>,
	/// The process that ends the job if this one is ended.
	guard: Option<Guard>,
	/// What its commands are run with, as it was ordered.
	ordered: Wrap,
	/// The same for the command that runs now.
	wrap: Wrap,
	/// How much memory it is reckoned with, in whole GB, and how many cores.
	reckoned: (u64, u64),
}

/// What a job was asked for, checked.
struct Plan {
	/// The project.
	project: String,
	/// What it is for; `None` where nobody named a piece or a wave, and it runs in
	/// the worktree of none.
	subject: Option<Subject>,
	/// Which kind of job.
	kind: JobKind,
	/// Which part of the checks it is, or the own step that it is.
	part: Option<String>,
	/// Its commands.
	steps: Vec<Step>,
	/// Its command as one text.
	command: String,
	/// The top of the folder that it runs in.
	folder: String,
	/// What is in force.
	settings: Settings,
	/// The longest each command may take, in seconds.
	seconds: u64,
}

impl Plan {
	/// The computer of the person's by this name, where they set it up.
	fn computer(&self, name: &str) -> Option<Computer> {
		let mut all = self.settings.computers.iter();
		all.find(|it| it.name == name).cloned()
	}
}

/// The piece or the wave that a review is of, for a job in its reviewer's copy:
/// the record of the review names its branch. `None` where that is not known, or
/// is that of no open work.
fn by_review(
	home: &Path,
	store: &Store,
	project: &str,
	run: &str,
) -> Result<Option<Subject>> {
	if !Settings::of(home, Path::new(project)).reads_reviews {
		return Ok(None);
	}
	let read = crate::link::reviews::read(home, project);
	let Some(review) = read
		.read()
		.and_then(|all| all.iter().find(|review| review.id == run))
	else {
		return Ok(None);
	};
	let open = piece::all(store.read(), project, piece::Which::Open)?;
	let folder = |it: &&piece::Piece| {
		let own = it.worktree.as_deref().map(Path::new);
		own.map(project::written)
			== Some(project::written(Path::new(&review.worktree)))
	};
	// The branch says more than the folder, as on the state page.
	let found = match &review.branch {
		Some(branch) => open.iter().find(|it| it.branch == *branch),
		None => open.iter().find(folder),
	};
	if let Some(it) = found {
		return Ok(Some(Subject::Piece(it.id)));
	}
	let waves = piece::waves(store.read(), project)?;
	let wave = waves.into_iter().find(|it| {
		it.landed.is_none()
			&& it.dropped.is_none()
			&& Some(&it.branch) == review.branch.as_ref()
	});
	Ok(wave.map(|it| Subject::Wave(it.name)))
}

/// The open piece whose worktree a folder is, as the state page finds it, for a
/// job that names none. That other folders have the same code says nothing: a
/// piece without a commit has that of the main branch. Several can have a folder
/// only while no branch is checked out there, and then it is that of none.
fn by_worktree(
	store: &Store,
	project: &str,
	here: &Path,
) -> Result<Option<Subject>> {
	let Ok(top) = git::text(here, &["rev-parse", "--show-toplevel"]) else {
		return Ok(None);
	};
	let top = project::real(Path::new(&top))?;
	let mut its = piece::all(store.read(), project, piece::Which::Open)?;
	if its.is_empty() {
		return Ok(None);
	}
	let grounds = Grounds::of(project);
	its.retain(|it| {
		grounds.worktree(&it.branch, it.worktree.as_deref())
			== Some(PathBuf::from(&top))
	});
	Ok(match its.as_slice() {
		[it] => Some(Subject::Piece(it.id)),
		_ => None,
	})
}

/// The piece or wave that an order names, where it is written as one.
fn named(order: &Order) -> Option<Subject> {
	match (&order.piece, &order.wave) {
		(Some(id), None) => PieceId::read(id).map(Subject::Piece),
		(None, Some(name)) => Some(Subject::Wave(name.clone())),
		_ => None,
	}
}

/// That the projects have no such piece or wave. A repository may lie within
/// that of the project whose work it is, which is then named.
fn not_there(store: &Store, projects: &[String], named: &Subject) -> String {
	let what = match named {
		Subject::Piece(id) => format!("piece {id}"),
		Subject::Wave(name) => format!("wave {}", crate::text::line(name)),
	};
	let has = |project: &String| {
		let read = store.read();
		match named {
			Subject::Piece(id) => piece::find(read, project, *id).is_ok(),
			Subject::Wave(name) => {
				piece::find_wave(read, project, name).is_ok()
			}
		}
	};
	let mut above = Path::new(&projects[0])
		.ancestors()
		.skip(1)
		.filter_map(|folder| project::of(folder).ok());
	let text = format!("{} has no {what}", projects.join(" and "));
	match above.find(has) {
		Some(above) => format!(
			"{text}. This folder is a repository of its own within {above}, \
			 which has it: run foreman there, with a command that changes into \
			 this folder"
		),
		None => text,
	}
}

/// The projects whose work a folder may be of: its own, that whose copy it is
/// for a reviewer, and that which it was cloned from.
fn projects_of(
	here: &Path,
	copy: Option<&(String, String)>,
) -> Result<Vec<String>> {
	let own = match copy {
		Some((of, _)) => of.clone(),
		None => project::of(here)?,
	};
	let mut projects = vec![own];
	let asked = ["config", "--get", "remote.origin.url"];
	if let Ok(from) = git::text(here, &asked)
		&& let Ok(from) = project::of(Path::new(&from))
	{
		projects.push(from);
	}
	Ok(projects)
}

/// Refuses a job that is of another project than this folder: a number that was
/// mistaken would else show what is not for whoever asks, or tell the wrong
/// session.
///
/// # Errors
/// That it is of another, without a word on what it is.
pub fn assert_of_here(home: &Path, here: &Path, job: &job::Job) -> Result<()> {
	let copy = crate::link::reviews::copy_of(home, here);
	if projects_of(here, copy.as_ref())?.contains(&job.project) {
		return Ok(());
	}
	refused(format!(
		"job {} is of another project than this folder. See that the number is \
		 right, and run this in a folder of its project",
		job.id
	))
}

/// The project that has the piece or wave: that of the folder, or, in a clone,
/// that of the folder it was cloned from. Where nobody named one and the folder
/// is that of none, it is the folder's own project, and no piece: whatever were
/// taken then would be a guess.
fn find_subject(
	home: &Path,
	store: &Store,
	here: &Path,
	order: &Order,
) -> Result<(String, Option<Subject>)> {
	let copy = crate::link::reviews::copy_of(home, here);
	let projects = projects_of(here, copy.as_ref())?;
	if order.piece.is_none() && order.wave.is_none() {
		for project in &projects {
			let found = match &copy {
				Some((_, run)) => by_review(home, store, project, run),
				None => by_worktree(store, project, here),
			}?;
			if found.is_some() {
				return Ok((project.clone(), found));
			}
		}
		return Ok((projects[0].clone(), None));
	}
	let mut why = None;
	for project in projects.clone() {
		let found = match (&order.piece, &order.wave) {
			(Some(id), None) => match PieceId::read(id) {
				Some(id) => piece::find(store.read(), &project, id)
					.map(|it| (Subject::Piece(it.id), it.wave)),
				None => refused(format!(
					"{} is no piece: its ID is written W-12",
					crate::text::line(id)
				)),
			},
			(None, Some(name)) => {
				piece::find_wave(store.read(), &project, name)
					.map(|it| (Subject::Wave(it.name), None))
			}
			_ => refused("give --piece or --wave, not both"),
		};
		match found {
			Ok((_, Some(wave))) if order.kind == "full" => {
				return refused(format!(
					"the full checks are the wave's: give --wave {}",
					each::quoted(&wave)
				));
			}
			Ok((subject, _)) => return Ok((project, Some(subject))),
			Err(error) => why = why.or(Some(error)),
		}
	}
	if let Some(Trouble::Refused(_)) = why
		&& let Some(named) = named(order)
	{
		return refused(not_there(store, &projects, &named));
	}
	Err(why.unwrap_or_else(|| Trouble::Refused("nothing was given".into())))
}

/// The project and the piece or wave that a note is on, found as for a job: the
/// one that is named, or whose worktree this folder is.
///
/// # Errors
/// That there is none: a note on nothing would be read by nobody.
pub fn subject_here(
	home: &Path,
	store: &Store,
	here: &Path,
	(piece, wave): (Option<&str>, Option<&str>),
) -> Result<(String, Subject)> {
	let order = Order {
		piece: piece.map(str::to_owned),
		wave: wave.map(str::to_owned),
		..Order::default()
	};
	let (project, subject) = find_subject(home, store, here, &order)?;
	match subject {
		Some(subject) => Ok((project, subject)),
		None => refused(format!(
			"{} is the worktree of no open piece, or of several: give \
			 --piece, such as W-12, or --wave",
			project::real(here)?
		)),
	}
}

/// Refuses a job in a folder that does not have the code of the piece or wave it
/// is for, before it takes its minutes: its result would count for other code.
/// To measure or to break something, other code may be just what is wanted.
fn assert_has_code(
	home: &Path,
	store: &Store,
	here: &Path,
	(project, subject): (&str, &Subject),
	folder: &str,
) -> Result<()> {
	// A reviewer's copy, or a clone, is of the project and no worktree of it.
	if crate::link::reviews::copy_of(home, here).is_some()
		|| project::of(here).is_ok_and(|own| own != project)
	{
		return Ok(());
	}
	let read = store.read();
	let (branch, worktree) = match subject {
		Subject::Piece(id) => {
			let it = piece::find(read, project, *id)?;
			(it.branch, it.worktree)
		}
		Subject::Wave(name) => {
			let it = piece::find_wave(read, project, name)?;
			(it.branch, it.worktree)
		}
	};
	let own = worktree.filter(|it| Path::new(it).is_dir());
	let on = git::text(here, &["rev-parse", "--abbrev-ref", "HEAD"]);
	if own.as_deref() == Some(folder) || on.is_ok_and(|on| on == branch) {
		return Ok(());
	}
	let root = Path::new(project);
	let main = git::main_tips(root);
	let is_in_main =
		|id: &str| main.iter().any(|tip| git::is_in(root, id, tip));
	// One that is in the main branch as well tells nothing: a piece without a
	// commit is where that is, and its changes are not.
	if let Some(head) = git::commit(here, "HEAD")
		&& let Some(tip) = git::tip(root, &branch)
		&& ((!is_in_main(&tip) && git::is_in(root, &tip, &head))
			|| (!is_in_main(&head) && git::is_in(root, &head, &tip)))
	{
		return Ok(());
	}
	// A folder that git knows nothing of has nothing to compare.
	let Ok(now) = code::tree(here) else {
		return Ok(());
	};
	if let Some(own) = &own
		&& let Ok(its) = code::tree(Path::new(own))
		&& its.tree == now.tree
		// New files that git does not know yet are of the piece as well.
		&& its.untracked.iter().all(|it| now.untracked.get(it.0) == Some(it.1))
	{
		return Ok(());
	}
	let to = own.map_or_else(
		|| {
			format!(
				"where its branch {} is checked out",
				crate::text::line(&branch)
			)
		},
		|own| format!("in {own}"),
	);
	refused(format!(
		"this folder, {folder}, does not have the code of {subject}, and the \
		 result would not count for it. Run foreman {to}: that its command goes \
		 there by itself is not enough. If other code is what you mean, add \
		 --anyway"
	))
}

/// Says that the settings do not name a part.
fn no_part(part: &str, checks: &str, parts: &[String]) -> String {
	format!(
		"the settings name no part {part} of the {checks} checks: they have {}",
		if parts.is_empty() {
			"no parts".to_owned()
		} else {
			parts.join(", ")
		}
	)
}

/// What the quick checks of the code in this folder lack, in words, for who is
/// about to have the full ones run: those take long to find what a quick one
/// finds at once. `None` where nothing is lacking, or cannot be told.
fn lacks_quick(store: &Store, plan: &Plan) -> Option<String> {
	let read = store.read();
	let folder = Path::new(&plan.folder);
	let code = code::tree(folder).ok()?;
	let subject = plan.subject.as_ref()?;
	let open: Vec<_> = job::open(read)
		.ok()?
		.into_iter()
		.filter(|it| {
			it.project == plan.project && it.subject.as_ref() == Some(subject)
		})
		.collect();
	let line = Evidence {
		root: Path::new(&plan.project),
		code: Some(&code),
		base: "",
		main: &[],
		ended: &job::ended(read, &plan.project, subject).ok()?,
		open: &open,
		reviews: &[],
		holds: &outcome::holds(read, &plan.project, subject).ok()?,
		folder: Some(folder),
		quick_ignore: &plan.settings.quick_ignore,
		quick_parts: &plan.settings.quick_parts,
		own_steps: &plan.settings.own_steps,
		reports: &[],
		agents: &[],
	}
	.step(&crate::kind::Step::Quick, &[]);
	crate::page::step_words(&line)
}

/// What an order is for: that of the job it is to do, or what it names; `None`
/// where that is no piece and no wave.
fn subject_of(
	home: &Path,
	store: &Store,
	here: &Path,
	order: &Order,
) -> Result<(String, Option<Subject>)> {
	let Some(id) = order.job else {
		if order.is_try {
			let subject = Subject::Wave(TRY.to_owned());
			return Ok((project::of(here)?, Some(subject)));
		}
		if let Some(name) = &order.there {
			let subject = Subject::Wave(name.clone());
			return Ok((project::of(here)?, Some(subject)));
		}
		return find_subject(home, store, here, order);
	};
	let job = job::find(store.read(), id)?;
	Ok((job.project, job.subject))
}

/// The commands in the list of an order. A runner has a list of its own, which it
/// reads once.
fn commands_of(home: &Path, file: &Path, order: &Order) -> Result<Vec<String>> {
	let Some(id) = order.job else {
		return each::read(file);
	};
	let list = watcher::list_of(home, id);
	let commands = each::read(&list);
	let _ = fs::remove_file(list);
	commands
}

/// Leaves the runner of a job the commands of its list, if it has one.
fn leave_list(home: &Path, id: i64, plan: &Plan, order: &Order) -> Result<()> {
	if order.each.is_none() {
		return Ok(());
	}
	let list = watcher::list_of(home, id);
	let lines: Vec<String> = plan.steps.iter().map(Step::text).collect();
	fs::create_dir_all(list.parent().unwrap_or(home))
		.and_then(|()| fs::write(&list, lines.join("\n")))
		.map_err(|error| {
			Trouble::File(
				format!("{} cannot be written", list.display()),
				error,
			)
		})
}

/// The top of the folder that an order is given in; that of the job it is to do
/// is known.
fn folder_of(store: &Store, here: &Path, order: &Order) -> Result<String> {
	if let Some(id) = order.job {
		return Ok(job::find(store.read(), id)?.folder);
	}
	match git::text(here, &["rev-parse", "--show-toplevel"]) {
		Ok(top) if !top.is_empty() => project::real(Path::new(&top)),
		_ => project::real(here),
	}
}

/// The refusal of a kind of job that there is not, with those that there are.
fn no_kind(settings: &Settings) -> String {
	let own = settings.own_steps.iter();
	let own = own.filter(|(_, it)| it.done_by == DoneBy::Job);
	let known = JobKind::ALL.iter().map(|it| it.name());
	let known = known.filter(|it| *it != JobKind::Step.name());
	let all = known.chain(own.map(|(name, _)| name.as_str()));
	format!("give --as {}", any_of(all))
}

/// The step of the settings that a job is to be run as.
fn own_step(
	settings: &Settings,
	subject: Option<&Subject>,
	order: &Order,
) -> Result<(JobKind, Option<String>)> {
	let name = order.kind.clone();
	let how = settings.own_steps.get(&name).map(|it| &it.done_by);
	if how.is_some_and(|it| *it != DoneBy::Job) {
		return refused(format!(
			"{name} is no step that a job is run as: the settings say how it is \
			 done"
		));
	}
	if how.is_none() {
		return refused(no_kind(settings));
	}
	if matches!(subject, Some(Subject::Wave(_))) {
		return refused(format!(
			"{name} is a step of a piece, and would count for none in a wave: \
			 give --piece"
		));
	}
	if order.part.is_some() {
		return refused("only the quick and the full checks have parts");
	}
	Ok((JobKind::Step, Some(name)))
}

/// Checks what was asked for.
fn plan(
	home: &Path,
	store: &Store,
	here: &Path,
	order: &Order,
) -> Result<Plan> {
	if env::var_os(MARK).is_some() {
		return refused(
			"this runs within a job of foreman's already, and would wait for \
			 itself: run the command without foreman",
		);
	}
	if order.is_try {
		let is_for_one = order.piece.is_some() || order.wave.is_some();
		let is_handed = order.then.is_some() || order.if_failed.is_some();
		if is_for_one || is_handed || order.host.is_none() {
			return refused(
				"--try is for another computer, given with --on, and for no \
				 piece and no wave; it is not handed over",
			);
		}
	}
	let kind = if order.is_try && order.kind.is_empty() {
		JobKind::Measure.name()
	} else {
		&order.kind
	};
	// What was asked for there is known already.
	let known = JobKind::named(kind).filter(|it| *it != JobKind::Step);
	if known.is_none() && !crate::kind::is_name(kind) {
		return refused(no_kind(&Settings::default()));
	}
	let (project, mut subject) = subject_of(home, store, here, order)?;
	// A reviewer's copy may be of a wave, for which a step of pieces is refused.
	// Who named none is not refused for it: the job is for none.
	if known.is_none()
		&& order.piece.is_none()
		&& order.wave.is_none()
		&& order.there.is_none()
		&& !order.is_try
	{
		subject = subject.filter(|it| matches!(it, Subject::Piece(_)));
	}
	// Before anything runs: nobody would be given these notes.
	if subject.is_none() && (order.then.is_some() || order.if_failed.is_some())
	{
		return refused(format!(
			"notes go to who coordinates a piece or a wave, and this job is for \
			 none: {} is the worktree of no open piece, or of several. Give \
			 {}, or run it without --then and --if-failed",
			project::real(here)?,
			how_to_name(known.is_none())
		));
	}
	let settings = Settings::of(home, Path::new(&project));
	let (kind, part) = match known {
		Some(kind) => (kind, order.part.clone()),
		None => own_step(&settings, subject.as_ref(), order)?,
	};
	match (&order.part, kind) {
		// Whoever asks for it looked.
		_ if order.there.is_some() => {}
		(Some(part), JobKind::Quick) => {
			if !settings.quick_parts.contains(part) {
				return refused(no_part(part, "quick", &settings.quick_parts));
			}
		}
		(Some(_), kind) if kind != JobKind::Full => {
			return refused("only the quick and the full checks have parts");
		}
		(Some(part), _) if !settings.full_parts.contains(part) => {
			return refused(no_part(part, "full", &settings.full_parts));
		}
		(None, JobKind::Full) if !settings.full_parts.is_empty() => {
			return refused(format!(
				"the full checks have parts here: give --part, one of {}",
				settings.full_parts.join(", ")
			));
		}
		_ => {}
	}
	let has_why = order.why.as_ref().is_some_and(|it| !it.trim().is_empty());
	if kind == JobKind::Break && !has_why {
		return refused(
			"say with --why what is broken, and to see what: the person sees \
			 it while it runs",
		);
	}
	if order.is_in_copy && kind != JobKind::Break {
		return refused(
			"--in-copy is for break: it says that the fault is put into a copy \
			 of the folder, and never into the folder itself",
		);
	}
	let steps = match &order.each {
		Some(_) if !order.command.is_empty() => {
			return refused("give --each or a command, not both");
		}
		Some(file) => commands_of(home, &here.join(file), order)?
			.into_iter()
			.map(Step::Line)
			.collect(),
		None if order.command.is_empty() => {
			return refused("give the command, after --");
		}
		None => vec![Step::Program(order.command.clone())],
	};
	let command = order.each.as_ref().map_or_else(
		|| steps[0].text(),
		|file| format!("--each {}", each::quoted(&file.to_string_lossy())),
	);
	let minutes = order.minutes.unwrap_or(if kind == JobKind::Break {
		settings.break_minutes
	} else {
		settings.other_minutes
	});
	let folder = folder_of(store, here, order)?;
	let counts = matches!(
		kind,
		JobKind::Build
			| JobKind::Quick
			| JobKind::Full
			| JobKind::System
			| JobKind::Step
	);
	let mut computers = settings.computers.iter();
	let computer = order
		.host
		.as_ref()
		.and_then(|name| computers.find(|it| it.name == *name));
	if let Some(name) = &order.host
		&& computer.is_none()
		&& !settings.unsure.is_empty()
	{
		// The job would run here instead of there.
		return refused(format!(
			"foreman knows no computer {}, and the person's settings are not \
			 right where they may name it: {}. The person mends that",
			crate::text::line(name),
			crate::text::line(&settings.unsure.join("; "))
		));
	}
	if order.is_try && computer.is_none() {
		return refused(
			"--try is for a computer that foreman computer lists: give that \
			 with --on",
		);
	}
	if !order.bring.is_empty() {
		if computer.is_none() {
			return refused(
				"--bring is for a job on another computer that foreman computer \
				 lists: give --on",
			);
		}
		afar::assert_within(&order.bring)?;
	}
	if let Some(it) = computer {
		it.assert_understood()?;
	}
	if let Some(it) = computer
		&& !it.is_whole()
	{
		return refused(format!(
			"{} is not set up whole: foreman computer add {0} does that, in \
			 the person's terminal",
			it.name
		));
	}
	// The runner that does what was ordered need not look again, and code that
	// is there already is not known here.
	if counts
		&& !order.is_anyway
		&& !order.is_try
		&& (order.host.is_none() || computer.is_some())
		&& order.job.is_none()
		&& order.there.is_none()
		&& let Some(subject) = &subject
	{
		assert_has_code(home, store, here, (&project, subject), &folder)?;
	}
	Ok(Plan {
		project,
		subject,
		kind,
		part,
		steps,
		command,
		folder,
		settings,
		seconds: minutes.saturating_mul(60),
	})
}

/// A signed number for the record.
fn signed(number: u64) -> i64 {
	i64::try_from(number).unwrap_or(i64::MAX)
}

/// Says too that the command was not run where the record is too new for this
/// program: the record is opened before anything else is done, and who reads only
/// of a record would not know.
fn not_run(why: Trouble) -> Trouble {
	match why {
		Trouble::Newer(_) => {
			Trouble::Refused(format!("the command was not run: {why}"))
		}
		other => other,
	}
}

/// Has what was ordered done by a runner of its own, and gives the exit code for
/// whoever ordered it; or, as that runner, does it.
///
/// # Errors
/// That it was not started, and why.
pub fn run(home: &Path, here: &Path, order: &Order) -> Result<i32> {
	let Some(id) = order.job else {
		return give_order(home, here, order).map_err(not_run);
	};
	let done = do_job(home, here, order, id).map_err(not_run);
	if let Err(why) = &done {
		watcher::refuse(home, id, &why.to_string());
	}
	done
}

/// How to say what a job is for. A step of the settings is one of pieces, and
/// refused for a wave.
const fn how_to_name(is_own_step: bool) -> &'static str {
	if is_own_step {
		"--piece, such as W-12"
	} else {
		"--piece, such as W-12, or --wave"
	}
}

/// Says that a job is for no piece, where nobody named one: it counts for no
/// step, which whoever meant a piece would else find out late.
fn say_for_none(here: &Path, plan: &Plan) {
	if plan.subject.is_none() {
		let here = project::real(here).unwrap_or_else(|_| plan.folder.clone());
		eprintln!(
			"foreman: this job is for no piece, and counts for no step: none was \
			 named, and {here} is the worktree of no open piece, or of several. \
			 If it is for one, give {}.",
			how_to_name(plan.kind == JobKind::Step)
		);
	}
}

/// Says what whoever orders a job may want to know before it takes its minutes.
fn advise(store: &Store, plan: &Plan, order: &Order) {
	if matches!(plan.kind, JobKind::Full | JobKind::System)
		&& let Some(subject) = &plan.subject
		&& let Some(lacks) = lacks_quick(store, plan)
	{
		eprintln!(
			"foreman: before {} of {}: {lacks}. A quick check \
			 finds in a minute what these may find late. They go on all the \
			 same.",
			if plan.kind == JobKind::Full {
				"these full checks"
			} else {
				"these checks on another system"
			},
			subject
		);
	}
	let parts = &plan.settings.quick_parts;
	if plan.kind == JobKind::Quick && order.part.is_none() && !parts.is_empty()
	{
		eprintln!(
			"foreman: this names no part, and so does for none of the quick \
			 checks: {}. Give --part where it is one of them.",
			parts.join(", ")
		);
	}
}

/// Puts a job in line, starts its runner, and watches it unless it is handed
/// over.
fn give_order(home: &Path, here: &Path, order: &Order) -> Result<i32> {
	let mut store = Store::open(&ask::record(home))?;
	line::tidy(&mut store, Moment::now())?;
	let plan = plan(home, &store, here, order)?;
	say_for_none(here, &plan);
	if order.host.is_none() || plan.kind == JobKind::System {
		advise(&store, &plan, order);
	}
	if let Some(name) = &order.host
		&& plan.computer(name).is_some()
		&& let Ok(code) = code::tree(here)
		&& let Some(words) = there::not_sent(&code.untracked)
	{
		eprintln!("foreman: {words}");
	}
	let (then, if_failed) = (order.then.as_deref(), order.if_failed.as_deref());
	let given = handover::Given::read(here, then, if_failed)?;
	let most = watcher::may_watch(&plan.settings);
	watcher::heed();
	let host = order.host.clone().unwrap_or_default();
	let usual = line::usual(store.read(), &plan.project, &plan.command, &host)?;
	if let Some(it) = usual.filter(|it| it.seconds > handover::COLD_AFTER)
		&& let Some(most) = most
		&& given.is_none()
	{
		eprintln!(
			"foreman: this took {} the last time. An agent watches a job for \
			 {} at a time, since after 5 minutes all it knows is loaded again: \
			 {}have other checks run in this same job.",
			lasting(it.seconds),
			lasting(most.as_secs()),
			// Of one for no piece nobody would get the notes.
			if plan.subject.is_some() {
				"hand it over with --then <notes>, or "
			} else {
				""
			}
		);
	}
	let session = env::var("CLAUDE_CODE_SESSION_ID").ok();
	let session = session.as_deref();
	let id = place(&mut store, &plan, order, usual, session)?;
	if let Some(given) = &given {
		let write = store.write()?;
		let job = job::find(&write, id)?;
		handover::keep(&write, &job, Some(given), Moment::now())?;
		write.commit()?;
	}
	leave_list(home, id, &plan, order)?;
	watcher::start((home, here), &mut store, id, &order.words)?;
	if let Some(given) = &given {
		let job = job::find(store.read(), id)?;
		println!("{}", given.words(&job));
		return Ok(0);
	}
	watcher::watch(
		&mut store,
		&Watching {
			home,
			id,
			is_own: true,
			most,
			settings: &plan.settings,
		},
	)
}

/// How the record writes a command.
#[must_use]
pub fn written(command: &[String]) -> String {
	Step::Program(command.to_vec()).text()
}

/// Has a job done that nobody watches: it takes its place in line, and its runner
/// is started. The foreman on another computer asks for one so, and a piece that
/// goes through its steps by itself.
///
/// # Errors
/// That it was refused, and why.
pub fn enlist(
	home: &Path,
	here: &Path,
	store: &mut Store,
	order: &Order,
) -> Result<i64> {
	let plan = plan(home, store, here, order)?;
	let usual = line::usual(store.read(), &plan.project, &plan.command, "")?;
	// By nobody: whichever session's look came by is not the one that wants it.
	let id = place(store, &plan, order, usual, None)?;
	// It is not to end with this process, which only ordered it.
	let write = store.write()?;
	write.execute("UPDATE jobs SET watcher = NULL WHERE id = ?1", [id])?;
	write.commit()?;
	leave_list(home, id, &plan, order)?;
	watcher::start((home, here), store, id, &order.words)?;
	Ok(id)
}

/// Gives a job its place in line, with what it may take by what was asked for
/// and by what the same took the last time. `session` is the one that orders it.
fn place(
	store: &mut Store,
	plan: &Plan,
	order: &Order,
	usual: Option<line::Usual>,
	session: Option<&str>,
) -> Result<i64> {
	let host = order.host.clone().unwrap_or_default();
	// Of what runs in a container only its own command was measured.
	let usual = usual.filter(|_| order.wrap.run_in.is_empty());
	let last = usual.map(|it| it.peak).filter(|&peak| peak > 0);
	let cores = order.cores.or(usual.map(|it| it.cores)).unwrap_or(0);
	let most_bytes = (plan.kind == JobKind::Break).then(|| {
		order
			.gb
			.map_or(plan.settings.break_bytes, |gb| gb.saturating_mul(GB))
	});
	let expects = most_bytes
		.or_else(|| order.gb.map(|gb| gb.saturating_mul(GB)))
		.or(last)
		.unwrap_or(USUAL_BYTES);
	let count = u64::try_from(plan.steps.len()).unwrap_or(1);
	join(
		store,
		plan,
		order,
		(&host, session),
		[
			signed(expects),
			most_bytes.map_or(-1, signed),
			signed(plan.seconds.saturating_mul(count)),
			signed(cores),
		],
	)
}

/// Notes in the record which process does a job. Says whether it still may.
fn take(store: &mut Store, id: i64, runner: &str) -> Result<bool> {
	let write = store.write()?;
	let count = write.execute(
		"UPDATE jobs SET runner = ?2, waits_seen_at = ?3
		 WHERE id = ?1 AND began_at IS NULL AND ended_at IS NULL",
		params![id, runner, Moment::now().0],
	)?;
	write.commit()?;
	Ok(count > 0)
}

/// Does a job that is in line, as its runner.
fn do_job(home: &Path, here: &Path, order: &Order, id: i64) -> Result<i32> {
	let mut store = Store::open(&ask::record(home))?;
	let plan = plan(home, &store, here, order)?;
	watcher::heed();
	let Some(runner) = processes::own() else {
		return refused("this system does not tell of its processes");
	};
	let begun = Instant::now();
	let is_taken = loop {
		match take(&mut store, id, &runner) {
			// Whoever ordered it waits a little longer than this.
			Err(Trouble::Record(_)) if begun.elapsed() < TAKEN_WITHIN => {
				thread::sleep(LOOK);
			}
			done => break done?,
		}
	};
	if !is_taken {
		return refused("whoever ordered this no longer waits for it");
	}
	let job = job::find(store.read(), id)?;
	let (expects, most_bytes) = (job.expects, job.most_bytes);
	let room = line::room(&plan.settings);
	let share = room.memory;
	// One that wants no cores need not wait until their use is measured.
	let mut patience = Patience::new(
		job.is_here().then_some(plan.settings.wait_minutes),
		job.cores > 0,
	);
	if !wait(&mut store, (id, &runner), room, &mut patience)? {
		return Ok(143);
	}
	let logs = home.join(".claude/foreman/logs");
	let log = logs.join(format!("{id}.log"));
	// Now, for one that is cut off: it could not say it any more.
	let _ = store.wait(false);
	if let Ok(write) = store.write() {
		let set = "UPDATE jobs SET log = ?2 WHERE id = ?1";
		let _ = write.execute(set, params![id, project::written(&log)]);
		let _ = write.commit();
	}
	let _ = store.wait(true);
	// With the number of this process: two records may each start their job 1 in
	// one moment, and a job is ended by its mark.
	let mark = format!("{id}-{:x}-{:x}", Moment::now().0, std::process::id());
	let guard = Guard::start();
	let has_guard = guard.is_some();
	let mut running = Running {
		store,
		home: home.to_owned(),
		id,
		kind: plan.kind,
		is_elsewhere: !job.host.is_empty(),
		is_begun_there: false,
		gone_since: None,
		elsewhere: None,
		brought: Vec::new(),
		expects,
		most_bytes,
		most: Duration::from_secs(plan.seconds),
		share,
		left_to: Vec::new(),
		is_unsettled: false,
		peak: 0,
		cpu_before: 0,
		cpu_ms: 0,
		ran: Duration::ZERO,
		spared: plan.settings.leaves_running.clone(),
		left: Vec::new(),
		most_held: None,
		guard,
		ordered: order.wrap.clone(),
		wrap: Wrap::default(),
		reckoned: (
			expects.div_ceil(GB).max(1),
			if job.cores > 0 {
				job.cores
			} else {
				processes::cores()
			},
		),
		mark,
	};
	let done = has_guard
		.then_some(())
		.ok_or_else(|| io::Error::other("its guard could not be started"))
		.and_then(|()| fs::create_dir_all(&logs))
		.and_then(|()| new_log(&log))
		.map_err(|error| {
			Trouble::File(format!("{} cannot be written", log.display()), error)
		})
		// It runs where it has counted since it joined the line, or not at all:
		// the settings may have got a computer of its name meanwhile, or lost it.
		.and_then(|file| {
			if job.is_here() {
				return running.go(&plan, here, file, &log);
			}
			let computer = plan.computer(&job.host);
			let it = computer.ok_or_else(|| afar::not_named(&job.host))?;
			running.go_afar(&it, (&plan, order), here, file, &log)
		});
	if let Err(why) = &done {
		// It must not stay in the record as one that runs.
		let what = if running.is_begun_there {
			"what came of the job is not known"
		} else {
			"the job did not run"
		};
		let said = format!("foreman: {what}: {why}");
		running.close(
			Ended {
				exit: 1,
				by: Some(EndedBy::CutOff),
			},
			&RanOn::None,
			(&[], &said),
			&log,
		)?;
		return refused(said);
	}
	done
}

/// Takes a place in line: the one that was kept for the same command of the
/// same work in the same worktree, or a new one at the end. Whatever it is for,
/// what is in another worktree is other work, since that has other code. In
/// which folder of a worktree a command runs is not in the record, so two of
/// one worktree are not told apart. This process stands for its runner until
/// that is started. From now on the job counts where it will run, which for one
/// under a name that is no other computer's is here: nothing else tells that
/// while it waits.
fn join(
	store: &mut Store,
	plan: &Plan,
	order: &Order,
	(host, session): (&str, Option<&str>),
	[expects, most_bytes, most_seconds, cores]: [i64; 4],
) -> Result<i64> {
	let Some(runner) = processes::own() else {
		return refused("this system does not tell of its processes");
	};
	let now = Moment::now();
	let parts = plan.subject.as_ref().map(Subject::parts);
	let (piece, wave) = parts.unwrap_or((None, None));
	let piece = piece.map(|it| it.0);
	let write = store.write()?;
	let mut asked = write.prepare(
		"SELECT id FROM jobs WHERE project = ?1 AND piece IS ?2
			AND wave IS ?3 AND kind = ?4 AND part IS ?5 AND command = ?6
			AND host = ?7 AND folder = ?8
			AND began_at IS NULL AND ended_at IS NULL
		 ORDER BY asked_at, id",
	)?;
	let same: Vec<i64> = asked
		.query_map(
			params![
				plan.project,
				piece,
				wave,
				plan.kind.name(),
				plan.part,
				plan.command,
				host,
				plan.folder
			],
			|row| row.get(0),
		)?
		.collect::<rusqlite::Result<_>>()?;
	drop(asked);
	let same: Vec<job::Job> = same
		.into_iter()
		.map(|id| job::find(&write, id))
		.collect::<Result<_>>()?;
	let kept = line::left(&same).first().copied();
	// Of those that this session cannot stop it is told nothing.
	let mut others = Vec::new();
	if let Some(session) = session {
		for it in same.iter().filter(|it| Some(it.id) != kept) {
			if crate::stop::is_its(&write, it, session)? {
				others.push(it.id.to_string());
			}
		}
	}
	let id = if let Some(id) = kept {
		write.execute(
			"UPDATE jobs SET runner = ?2, folder = ?3, expects = ?4,
				is_alone = ?5, most_bytes = NULLIF(?6, -1), most_seconds = ?7,
				why = ?8, waits_seen_at = ?9, cores = ?10, session = ?11
			 WHERE id = ?1",
			params![
				id,
				runner,
				plan.folder,
				expects,
				order.is_alone,
				most_bytes,
				most_seconds,
				order.why.as_deref().map(crate::text::line),
				now.0,
				cores,
				session
			],
		)?;
		id
	} else {
		write.execute(
			"INSERT INTO jobs (project, piece, wave, kind, part, why, command,
				folder, host, expects, is_alone, most_bytes, most_seconds,
				asked_at, waits_seen_at, runner, cores, session)
			 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11,
				NULLIF(?12, -1), ?13, ?14, ?14, ?15, ?16, ?17)",
			params![
				plan.project,
				piece,
				wave,
				plan.kind.name(),
				plan.part,
				order.why.as_deref().map(crate::text::line),
				plan.command,
				plan.folder,
				host,
				expects,
				order.is_alone,
				most_bytes,
				most_seconds,
				now.0,
				runner,
				cores,
				session
			],
		)?;
		write.last_insert_rowid()
	};
	let is_named_here = !host.is_empty() && plan.computer(host).is_none();
	// One that is handed over has nobody to end with.
	let is_watched = order.then.is_none()
		&& order.if_failed.is_none()
		&& order.there.is_none();
	let bring = (!order.bring.is_empty())
		.then(|| serde_json::to_string(&order.bring).unwrap_or_default());
	write.execute(
		"UPDATE jobs SET is_in_copy = ?2, watcher = ?3, token = ?4,
			bring = ?5, process = ?6
		 WHERE id = ?1",
		params![
			id,
			order.is_in_copy,
			is_watched.then_some(&runner),
			order.token,
			bring,
			is_named_here.then_some("")
		],
	)?;
	write.commit()?;
	if !others.is_empty() {
		// It may be meant so, as with a measurement that is made three times.
		eprintln!(
			"foreman: job {id} is the same command for the same work as {} in \
			 line already: {}. Take back what is not wanted any more: foreman \
			 stop {}",
			counted(others.len(), "job"),
			others.join(", "),
			others.join(" ")
		);
	}
	Ok(id)
}

/// How long a job still waits for what others than foreman's jobs use.
struct Patience {
	/// Measures that use; `None` where it never counts.
	gauge: Option<Gauge>,
	/// How long it waits for that at most.
	most: Duration,
	/// How long it has.
	waited: Duration,
	/// Since when it does now, as far as `waited` does not have it.
	since: Option<Instant>,
}

impl Patience {
	/// That of a job that waits so many minutes at most; `None` for one that
	/// needs nothing of this computer. Where it `wants_cores`, their use is
	/// measured for a moment, or it would not be known at first.
	fn new(minutes: Option<u64>, wants_cores: bool) -> Self {
		let gauge = minutes
			.filter(|&it| it > 0 || processes::HAS_LEVEL)
			.and_then(|_| Gauge::new());
		let minutes = minutes.unwrap_or(0);
		if gauge.is_some() && minutes > 0 && wants_cores {
			thread::sleep(MEASURED);
		}
		Self {
			gauge,
			most: Duration::from_secs(minutes.saturating_mul(60)),
			waited: Duration::ZERO,
			since: None,
		}
	}

	/// How much of the computer is in use; `None` where that does not count, or
	/// no longer.
	fn used(&mut self) -> Option<Used> {
		if self.is_over() && !processes::HAS_LEVEL {
			return None;
		}
		let used = self.gauge.as_mut()?.look();
		self.counts(used)
	}

	/// Whether it has waited as long as it does.
	fn is_over(&self) -> bool {
		self.waited >= self.most
	}

	/// What of the use counts for it: once it has waited long enough, only that
	/// it would be ended for want of memory, which no patience changes.
	fn counts(&self, used: Used) -> Option<Used> {
		if !self.is_over() {
			return Some(used);
		}
		used.is_low().then_some(Used {
			cores: None,
			..used
		})
	}

	/// Counts the time that it waits for others, and no other. A shortage of
	/// memory is waited out anyway, and what it waited for before is then looked
	/// at once more: a job that begins without it has to say so.
	fn count(&mut self, turn: line::Turn) {
		let now = Instant::now();
		if let Some(since) = self.since.take() {
			// Not while the computer sleeps.
			self.waited += (now - since).min(MOST_PASSED);
		}
		if turn == line::Turn::Low {
			self.waited = self.waited.min(self.most.saturating_sub(TELL));
		}
		self.since = (turn == line::Turn::Busy).then_some(now);
	}
}

/// Waits until it is the job's turn; `false` where that never comes. A record
/// that is out of reach for a while costs nobody the place in line: of a job
/// that was handed over nobody would hear it.
fn wait(
	store: &mut Store,
	of: (i64, &str),
	room: line::Room,
	patience: &mut Patience,
) -> Result<bool> {
	/// For how long it is tried again.
	const TRIED: Duration = Duration::from_secs(15 * 60);
	let mut told = Instant::now();
	let mut failing: Option<Instant> = None;
	loop {
		match wait_on(store, of, room, patience, (&mut told, &mut failing)) {
			Err(Trouble::Record(_))
				if failing.get_or_insert_with(Instant::now).elapsed()
					< TRIED =>
			{
				thread::sleep(TELL);
			}
			done => return done,
		}
	}
}

/// What [`wait`] does while the record can be read and written. `failing` is
/// cleared once that is so again.
fn wait_on(
	store: &mut Store,
	(id, runner): (i64, &str),
	room: line::Room,
	patience: &mut Patience,
	(told, failing): (&mut Instant, &mut Option<Instant>),
) -> Result<bool> {
	loop {
		let now = Moment::now();
		let job = job::find(store.read(), id)?;
		if job.runner.as_deref() != Some(runner) {
			// Whoever ordered it came back, and has another runner do it.
			return Ok(false);
		}
		if job.stop_asked_at.is_some() || job.ended_at.is_some() {
			let write = store.write()?;
			write.execute(
				"UPDATE jobs SET ended_at = ?2,
					ended_by = COALESCE(ended_by, 'person')
				 WHERE id = ?1 AND ended_at IS NULL",
				params![id, now.0],
			)?;
			write.commit()?;
			return Ok(false);
		}
		if watcher::is_told() || watcher::is_gone(job.watcher.as_deref()) {
			// Its place is kept for whoever asks for the same again.
			touch(store, id, now)?;
			return Ok(false);
		}
		let used = patience.used();
		let turn = line::take_turn(store, (id, runner), room, used, now)?;
		if turn == line::Turn::Its {
			return Ok(true);
		}
		patience.count(turn);
		*failing = None;
		if told.elapsed() > Duration::from_secs(30) {
			*told = Instant::now();
			touch(store, id, now)?;
			line::tidy(store, now)?;
		}
		thread::sleep(TELL);
	}
}

/// Says that a job still waits.
fn touch(store: &mut Store, id: i64, now: Moment) -> Result<()> {
	let write = store.write()?;
	write.execute(
		"UPDATE jobs SET waits_seen_at = ?2 WHERE id = ?1",
		params![id, now.0],
	)?;
	write.commit()?;
	Ok(())
}

/// Has a command wait until it is let go on; see [`begin`]. On Windows the job
/// object ends it with the runner from the start.
#[cfg(unix)]
fn gated(command: Command, is_low: bool) -> Command {
	let Ok(own) = env::current_exe() else {
		return command;
	};
	let mut gated = Command::new(own);
	gated
		.arg(if is_low { "begin-low" } else { "begin" })
		.arg(command.get_program())
		.args(command.get_args());
	gated
}

/// On Windows a command needs no gate, and [`start`] sees to its priority.
#[cfg(windows)]
fn gated(command: Command, _: bool) -> Command {
	command
}

/// Starts a process away from this one's session, so that a signal to this one's
/// group does not reach it.
#[cfg(unix)]
fn start(command: Command, _: bool) -> io::Result<Box<dyn ChildWrapper>> {
	CommandWrap::from(command)
		.wrap(process_wrap::std::ProcessSession)
		.spawn()
}

/// Starts a process in a job object, which ends all in it once nobody holds it.
#[cfg(windows)]
fn start(command: Command, is_low: bool) -> io::Result<Box<dyn ChildWrapper>> {
	use process_wrap::std::{CreationFlags, JobObject, KillOnDrop};
	/// `CREATE_NO_WINDOW`: a console of its own, which is not shown.
	const OWN_CONSOLE: u32 = 0x0800_0000;
	/// `BELOW_NORMAL_PRIORITY_CLASS`, which all that it starts has too.
	const LOW: u32 = 0x4000;
	let low = if is_low { LOW } else { 0 };
	CommandWrap::from(command)
		.wrap(CreationFlags(OWN_CONSOLE | low))
		.wrap(KillOnDrop)
		.wrap(JobObject)
		.spawn()
}

/// How the process itself ended, if it has, whatever it left running.
fn ended(child: &mut dyn ChildWrapper) -> io::Result<Option<i32>> {
	let status = child.inner_mut().try_wait()?;
	Ok(status.map(|status| {
		#[cfg(unix)]
		if let Some(signal) =
			std::os::unix::process::ExitStatusExt::signal(&status)
		{
			return 128 + signal;
		}
		status.code().unwrap_or(1)
	}))
}

/// The process that ends a job if its runner is gone or stands still, as the
/// runner has it.
struct Guard {
	/// The process.
	child: Child,
	/// What it reads.
	told: Arc<Mutex<ChildStdin>>,
	/// When the runner last did something.
	seen: Arc<Mutex<Instant>>,
	/// Whether it ended the job.
	has_ended: Arc<AtomicBool>,
}

impl Guard {
	/// Starts it. Without one the job runs all the same: whatever uses the
	/// program next would end it.
	fn start() -> Option<Self> {
		let mut command = Command::new(env::current_exe().ok()?);
		command
			.arg("guard")
			.stdin(Stdio::piped())
			.stdout(Stdio::piped())
			.stderr(Stdio::null());
		#[cfg(unix)]
		std::os::unix::process::CommandExt::process_group(&mut command, 0);
		#[cfg(windows)]
		std::os::windows::process::CommandExt::creation_flags(
			&mut command,
			0x0800_0000,
		);
		let mut child = command.spawn().ok()?;
		let told = Arc::new(Mutex::new(child.stdin.take()?));
		let says = child.stdout.take()?;
		let seen = Arc::new(Mutex::new(Instant::now()));
		let has_ended = Arc::new(AtomicBool::new(false));
		let ended = Arc::clone(&has_ended);
		thread::spawn(move || {
			if io::BufReader::new(says).lines().next().is_some() {
				ended.store(true, Ordering::Release);
			}
		});
		// By itself, since the runner may take long for one thing. If this
		// process is stopped, so is this.
		let (line, last) = (Arc::downgrade(&told), Arc::clone(&seen));
		thread::spawn(move || {
			loop {
				thread::sleep(SIGN);
				let Some(line) = line.upgrade() else {
					return;
				};
				let last = *last.lock().unwrap_or_else(PoisonError::into_inner);
				if last.elapsed() < STUCK && say(&line, "beat").is_err() {
					return;
				}
			}
		});
		Some(Self {
			child,
			told,
			seen,
			has_ended,
		})
	}

	/// Tells it something, which shows that the runner goes on.
	fn tell(&self, line: &str) {
		*self.seen.lock().unwrap_or_else(PoisonError::into_inner) =
			Instant::now();
		let _ = say(&self.told, line);
	}
}

/// Writes the guard a line.
fn say(told: &Mutex<ChildStdin>, line: &str) -> io::Result<()> {
	let mut told = told.lock().unwrap_or_else(PoisonError::into_inner);
	writeln!(told, "{line}")?;
	told.flush()
}

/// Begins a job on behalf of its runner: waits until the runner says that the
/// job is known to the guard and the record, and then becomes the command. So
/// nothing of a job ever runs that nobody would end. One that `is_low` gives way
/// to all else that runs, and so does all that it starts.
#[cfg(unix)]
pub fn begin(words: &[std::ffi::OsString], is_low: bool) -> i32 {
	use std::os::unix::process::CommandExt;
	let mut told = [0; 1];
	if io::stdin().lock().read_exact(&mut told).is_err() {
		return 143;
	}
	let Some((program, rest)) = words.split_first() else {
		return 126;
	};
	if is_low {
		// It is no reason not to run where the system does not let it.
		let _ = rustix::process::nice(10);
	}
	let error = Command::new(program).args(rest).stdin(Stdio::null()).exec();
	eprintln!("{} did not start: {error}", program.to_string_lossy());
	match error.kind() {
		io::ErrorKind::NotFound => 127,
		_ => 126,
	}
}

/// Guards a job: reads which processes it has, and ends them when the runner is
/// gone without having said that the job is over, or stands still. It says so
/// before, for a runner that goes on after all.
pub fn stand_guard(told: impl Read + Send + 'static, mut says: impl Write) {
	let (mut mark, mut root) = (String::new(), 0);
	let mut known = Vec::new();
	let mut stop_with: Vec<String> = Vec::new();
	let (tell, heard) = std::sync::mpsc::channel();
	thread::spawn(move || {
		let lines = io::BufReader::new(told).lines();
		for line in lines.map_while(io::Result::ok) {
			if tell.send(line).is_err() {
				return;
			}
		}
	});
	let mut silent = 0;
	loop {
		let line = match heard.recv_timeout(BEAT) {
			Ok(line) => line,
			Err(RecvTimeoutError::Disconnected) => break,
			// A runner that was stopped, and not ended, measures nothing. One
			// miss is no sign: the computer may just have slept.
			Err(RecvTimeoutError::Timeout) => {
				silent += 1;
				if root != 0 && silent >= MISSED {
					break;
				}
				continue;
			}
		};
		silent = 0;
		if let Some(words) = line.strip_prefix("stop ") {
			stop_with = serde_json::from_str(words).unwrap_or_default();
			continue;
		}
		let mut words = line.split(' ');
		match words.next() {
			Some("over") => {
				known.clear();
				root = 0;
			}
			Some("job") => {
				mark = words.next().unwrap_or_default().to_owned();
				root = words
					.next()
					.and_then(|it| it.parse().ok())
					.unwrap_or_default();
				known.clear();
			}
			Some("has") => {
				known = words.filter_map(processes::read_name).collect()
			}
			_ => {}
		}
	}
	if root != 0 {
		let _ = writeln!(says, "ended").and_then(|()| says.flush());
		if let Some(mut family) = Family::of(root, &mark, &known) {
			family.end(false, &[]);
		}
		wrap::end_with(&stop_with, || ());
	}
}

/// A log, empty. What the commands print and what is said here are written
/// through this one open file, so that each goes on where the last one ended
/// and none is written over another.
fn new_log(log: &Path) -> io::Result<File> {
	let made = File::create(log)?;
	if cfg!(windows) {
		// The shell that comes with git takes one that may only be appended to
		// for one that cannot be written, and what it prints is lost.
		return Ok(made);
	}
	OpenOptions::new().append(true).open(log)
}

impl Running {
	/// Runs the commands, one after another, and records what came of it.
	fn go(
		&mut self,
		plan: &Plan,
		here: &Path,
		mut file: File,
		log: &Path,
	) -> Result<i32> {
		// A folder in no repository has no code that a result could name.
		let before = code::tree(here).ok();
		let mut all = Ended { exit: 0, by: None };
		let mut failed = Vec::new();
		let count = signed(u64::try_from(plan.steps.len()).unwrap_or(1));
		for (over, step) in (0_i64..).zip(&plan.steps) {
			self.count_steps(over, count);
			let is_one = plan.steps.len() == 1;
			if !is_one {
				let _ = writeln!(file, "\n== {}", step.text());
			}
			// Each has a name of its own: the box of the one before may take a
			// moment to go.
			self.wrap = self.ordered.filled(wrap::Of {
				mark: &format!("{}-{}", self.mark, over + 1),
				folder: &plan.folder,
				here,
				gb: self.reckoned.0,
				cores: self.reckoned.1,
			});
			let ended = self.step(step, here, &file, log)?;
			if ended.exit != 0 || ended.by.is_some() {
				let how = self.how(ended);
				failed.push(format!("{} ({how})", step.text()));
				all.exit = if is_one { ended.exit } else { 1 };
			}
			// A limit of its own ends one command, and these end the job.
			let is_over = matches!(
				ended.by,
				Some(
					EndedBy::Share
						| EndedBy::Person
						| EndedBy::Session
						| EndedBy::CutOff
						| EndedBy::Low
						| EndedBy::Log
				)
			);
			if is_one || is_over {
				all.by = ended.by;
				all.exit = ended.exit;
			}
			if is_over {
				break;
			}
		}
		if !plan.steps.is_empty() && all.by.is_none() {
			let count = signed(u64::try_from(plan.steps.len()).unwrap_or(1));
			self.count_steps(count, count);
		}
		let ran_on = self.ran_on(plan, here, before, log);
		let several = plan.steps.len() > 1;
		let named = if several { failed.as_slice() } else { &[] };
		let said = self.words((all, &ran_on), plan, named, log);
		self.close(all, &ran_on, (named, &said), log)?;
		Ok(all.exit)
	}

	/// How one of several commands ended, where it did not pass.
	fn how(&self, ended: Ended) -> String {
		match (&self.most_held, ended.by) {
			(Some(most_held), _) => most_held.clone(),
			(None, Some(by)) => self.known(by).words().to_owned(),
			(None, None) => format!("exit {}", ended.exit),
		}
	}

	/// Has the record say how many of the commands are over. It is no loss where
	/// that cannot be written.
	fn count_steps(&mut self, over: i64, all: i64) {
		if all < 2 {
			return;
		}
		let id = self.id;
		if let Ok(write) = self.store.write() {
			let _ = write.execute(
				"UPDATE jobs SET steps = ?2, steps_done = ?3 WHERE id = ?1",
				params![id, all, over],
			);
			let _ = write.commit();
		}
	}

	/// The code that the job ran on.
	fn ran_on(
		&self,
		plan: &Plan,
		here: &Path,
		before: Option<code::Code>,
		log: &Path,
	) -> RanOn {
		if self.is_elsewhere {
			let root = Path::new(&plan.project);
			let found = each::code_named(log)
				.and_then(|name| code::of_commit(root, &name));
			return found.map_or(RanOn::Unconfirmed, RanOn::Known);
		}
		match (before, code::tree(here).ok()) {
			(Some(before), Some(after)) if before.tree == after.tree => {
				RanOn::Known(before)
			}
			(Some(_), _) => RanOn::Changed,
			(None, _) => RanOn::None,
		}
	}

	/// Tells the guard something.
	fn tell_guard(&self, line: &str) {
		if let Some(guard) = &self.guard {
			guard.tell(line);
		}
	}

	/// Ends what a command that is given up before it is watched may have left
	/// in its box. On Unix it waits for a word before it begins, and so left
	/// nothing.
	fn give_up(&mut self) {
		if cfg!(windows) {
			let stop_with = self.wrap.stop_with.clone();
			wrap::end_with(&stop_with, || self.tell_guard("beat"));
		}
	}

	/// Runs one command to its end.
	fn step(
		&mut self,
		step: &Step,
		here: &Path,
		file: &File,
		log: &Path,
	) -> Result<Ended> {
		// Nothing of the command before is to be said of this one.
		self.most_held = None;
		let failed = |error| Trouble::File(log.display().to_string(), error);
		let output = || file.try_clone().map(Stdio::from).map_err(failed);
		let is_low = self.wrap.is_low;
		let mut command = gated(step.command(&self.wrap.run_in), is_low);
		command
			.current_dir(here)
			.env(MARK, &self.mark)
			.stdin(if cfg!(unix) {
				Stdio::piped()
			} else {
				Stdio::null()
			})
			.stdout(output()?)
			.stderr(output()?);
		let ended_before = processes::cpu_ms_of_ended();
		let mut child = match start(command, is_low) {
			Ok(child) => child,
			Err(error) => {
				let mut file = file;
				let _ =
					writeln!(file, "{} did not start: {error}", step.text());
				let exit = match error.kind() {
					io::ErrorKind::NotFound => 127,
					_ => 126,
				};
				return Ok(Ended { exit, by: None });
			}
		};
		let root = child.id();
		let mark = self.mark.clone();
		if !self.wrap.stop_with.is_empty() {
			let words = serde_json::to_string(&self.wrap.stop_with);
			self.tell_guard(&format!("stop {}", words.unwrap_or_default()));
		}
		self.tell_guard(&format!("job {mark} {root}"));
		let Some(mut family) = Family::of(root, &mark, &[]) else {
			let _ = child.start_kill();
			self.give_up();
			return refused("this system does not tell of its processes");
		};
		// Before it does anything it is known to all who might have to end it.
		family.look();
		let begun = Instant::now();
		while !self.name(&family) {
			let is_told = watcher::is_told();
			if is_told || begun.elapsed() > KNOWN_WITHIN {
				family.end(false, &[]);
				let _ = child.start_kill();
				let _ = child.inner_mut().try_wait();
				self.give_up();
				self.tell_guard("over");
				return refused(
					"the record is out of reach, and no job runs that nobody \
					 could end",
				);
			}
			thread::sleep(LOOK);
		}
		if let Some(mut gate) = child.stdin().take() {
			let _ = gate.write_all(b"1");
		}
		let ended = self.watch(&mut family, child.as_mut(), log);
		let stop_with = self.wrap.stop_with.clone();
		// The guard would else take this runner for gone.
		wrap::end_with(&stop_with, || self.tell_guard("beat"));
		// Last in the log, where all who are told how it ended read it. It is
		// no loss where that cannot be written.
		if let Some(most_held) = &self.most_held {
			let mut file = file;
			let _ =
				file.write_all(format!("\nforeman: {most_held}\n").as_bytes());
		}
		self.tell_guard("over");
		// What had to be ended is not waited for by anyone else.
		let _ = child.inner_mut().try_wait();
		self.count_ended(ended_before);
		ended
	}

	/// Settles how long a command that is over had a core, given what the
	/// system had added up of ended programs before it began. The larger of two
	/// counts, since neither has all: only the looks have what was let go of
	/// and never waited for, and only the system has what came and went between
	/// two looks. They are never added, since most is in both.
	fn count_ended(&mut self, before: Option<u64>) {
		let now = processes::cpu_ms_of_ended();
		if let (Some(before), Some(now)) = (before, now) {
			let of_command = now.saturating_sub(before);
			let summed = self.cpu_before.saturating_add(of_command);
			self.cpu_ms = self.cpu_ms.max(summed);
		}
		self.cpu_before = self.cpu_ms;
	}

	/// Tells the guard and the record which processes there are. Says whether
	/// the record has it.
	fn name(&mut self, family: &Family) -> bool {
		let names = family.names();
		self.tell_guard(&format!("has {names}"));
		let process = format!(
			"{} {} {} {names}",
			processes::boot(),
			self.mark,
			family.root.unwrap_or_default()
		);
		let _ = self.store.wait(false);
		let is_kept = self.store.write().is_ok_and(|write| {
			let set = "UPDATE jobs SET process = ?2 WHERE id = ?1";
			write.execute(set, params![self.id, process]).is_ok()
				&& write.commit().is_ok()
		});
		let _ = self.store.wait(true);
		is_kept
	}

	/// Follows a command until it is over, or has to be ended.
	fn watch(
		&mut self,
		family: &mut Family,
		child: &mut dyn ChildWrapper,
		log: &Path,
	) -> Result<Ended> {
		let mut looked = Instant::now();
		let mut told: Option<Instant> = None;
		let mut took = Duration::ZERO;
		let mut pause = Duration::from_millis(5);
		let mut names = String::new();
		let mut worked = (Instant::now(), 0);
		// The tests have one look take as long as on a busy computer.
		let mut slow = cfg!(debug_assertions)
			.then(|| env::var("FOREMAN_TEST_SLOW").ok()?.parse().ok())
			.flatten()
			.map(Duration::from_millis);
		loop {
			let exit = ended(child).map_err(|error| {
				Trouble::File("the job cannot be followed".into(), error)
			})?;
			if let Some(slow) = slow.take() {
				thread::sleep(slow);
			}
			let held = family.look();
			let passed = looked.elapsed().min(MOST_PASSED);
			looked = Instant::now();
			took += passed;
			self.ran += passed;
			self.peak = self.peak.max(held);
			self.cpu_ms = self.cpu_before.saturating_add(family.cpu_ms());
			if let Some(exit) = exit {
				self.end_rest(family);
				self.progress(0);
				let is_guard_s = self
					.guard
					.as_ref()
					.is_some_and(|it| it.has_ended.load(Ordering::Acquire));
				return Ok(if is_guard_s {
					Ended {
						exit: 143,
						by: Some(EndedBy::CutOff),
					}
				} else {
					Ended { exit, by: None }
				});
			}
			let now = family.names();
			if now == names {
				self.tell_guard("beat");
			} else if self.name(family) {
				names = now;
			}
			let mut by = None;
			if told.is_none_or(|at| at.elapsed() >= TELL) {
				told = Some(Instant::now());
				by = self.progress(held);
				let printed = fs::metadata(log).map_or(0, |it| it.len());
				if printed > MOST_PRINTED {
					by = by.or(Some(EndedBy::Log));
				}
			}
			// These need no record, which may be out of reach.
			if held > self.share {
				by = by.or(Some(EndedBy::Share));
			}
			if self.most_bytes.is_some_and(|most| held > most) {
				by = Some(EndedBy::Memory);
			} else if took >= self.most {
				by = by.or(Some(EndedBy::Time));
			}
			if watcher::is_told() {
				by = by.or(Some(EndedBy::CutOff));
			}
			// Last: one that ends anyway must make no claim, which would hold the
			// others up.
			if by.is_none() && self.gives_way(family.is_low, held) {
				by = Some(EndedBy::Low);
			}
			if let Some(by) = by {
				// Once they are ended nobody can tell any more.
				if matches!(by, EndedBy::Memory | EndedBy::Share) {
					let is_build = self.kind == JobKind::Build;
					let most_held = family.most_held(is_build);
					self.most_held =
						most_held.map(|it| format!("{}: {it}", by.words()));
				}
				// What grows is not given time to grow on.
				let is_polite = matches!(
					by,
					EndedBy::Time
						| EndedBy::Person
						| EndedBy::Session
						| EndedBy::CutOff
				);
				if cfg!(windows) {
					let _ = child.start_kill();
				}
				let is_over = family.end(is_polite, &[]);
				if !is_over {
					let names = family.members.values();
					self.left.extend(names.map(|it| it.name.clone()));
				}
				let exit = match by {
					EndedBy::Time => 124,
					EndedBy::Memory
					| EndedBy::Share
					| EndedBy::Low
					| EndedBy::Log => 137,
					_ => 143,
				};
				return Ok(Ended { exit, by: Some(by) });
			}
			// Any work at all is some of a processor's time.
			if self.cpu_ms.saturating_sub(worked.1) > 20 {
				worked = (Instant::now(), self.cpu_ms);
			}
			let is_calm = self.is_calm(held) && worked.0.elapsed() > CALM_AFTER;
			let most = if is_calm { CALM } else { LOOK };
			// A short command is over sooner than the first look.
			let until = Instant::now() + pause;
			loop {
				let left = until.saturating_duration_since(Instant::now());
				thread::sleep(left.min(LOOK));
				// That it is over is seen in time, for how long it took.
				if left <= LOOK || matches!(ended(child), Ok(Some(_))) {
					break;
				}
			}
			pause = (pause * 2).min(most);
		}
	}

	/// Whether a job that does nothing may be looked at less often: every look
	/// goes through all processes there are, and of one that comes and goes
	/// between two the memory is not measured. Not one that breaks something,
	/// nor one that holds much.
	const fn is_calm(&self, held: u64) -> bool {
		!matches!(self.kind, JobKind::Break) && held < self.share / 2
	}

	/// Ends what a command that is over left running. Only what put itself in
	/// the background and is one of those that the person lets, such as a
	/// compiler's cache, goes on, and is named; but nothing of a job that breaks
	/// something. All else would hold memory that nobody measures.
	fn end_rest(&mut self, family: &mut Family) {
		if family.members.is_empty() {
			return;
		}
		let spared = if self.kind == JobKind::Break {
			Vec::new()
		} else {
			self.spared.clone()
		};
		family.end(true, &spared);
		for member in family.members.values() {
			if !self.left.contains(&member.name) {
				self.left.push(member.name.clone());
			}
		}
	}

	/// Whether this job is the one to end for want of memory, as it is where
	/// [`Self::claim`] says so. None is that holds next to nothing, and none
	/// right after another was.
	///
	/// Where the record cannot be used, every job is that breaks something, or
	/// that is over what it expected: better several than none. But only once two
	/// looks in a row could not, since one may have failed for no more than
	/// another's claim that took long.
	fn gives_way(&mut self, is_low: bool, held: u64) -> bool {
		let was_unsettled = std::mem::take(&mut self.is_unsettled);
		if !is_low {
			self.left_to.clear();
			return false;
		}
		if held < WORTH {
			return false;
		}
		// Most looks in a shortage end here, and take no lock.
		if has_just_given_way(self.store.read(), Moment::now()) {
			// Nobody may claim now, so none lets its time pass.
			self.left_to
				.retain(|(_, since)| since.elapsed() >= processes::WARNED);
			return false;
		}
		// Whatever has the record, the job is looked at in time.
		let _ = self.store.wait(false);
		let claimed = self.claim(held);
		let _ = self.store.wait(true);
		claimed.unwrap_or_else(|_| {
			self.is_unsettled = true;
			// What one that breaks something expects is its limit, which it is
			// never over here.
			was_unsettled
				&& (self.kind == JobKind::Break || held > self.expects)
		})
	}

	/// Claims for this job that it is the one to end for want of memory, and
	/// says whether it is. The others see that at once, before any of its
	/// processes is ended.
	///
	/// A claim is what a session's stop leaves too: the job's own row, still
	/// open, says why it ends and since when. So an older foreman on the same
	/// record can read it. None claims for another job, whose older runner would
	/// take that for the person's stop.
	///
	/// Of all that hold enough, one that breaks something goes first, and else
	/// the one furthest over what it expected. One that does not claim within
	/// [`processes::WARNED`], though it is first, is passed over: it may hang, or
	/// be an older foreman's.
	///
	/// What this job holds now is written first, also where another is to end:
	/// one that cannot write must find that out, since the other could not claim
	/// either, and it would wait for nothing.
	/// It may stand there already, and SQLite writes nothing that does not change.
	/// So something else is written before it, which nobody else ever sees.
	///
	/// # Errors
	/// That the record could not be read or written.
	fn claim(&mut self, held: u64) -> Result<bool> {
		let id = self.id;
		// The system is asked before the lock is taken, since that takes a while.
		let jobs = crate::job::open(self.store.read())?;
		let runners: Vec<&str> =
			jobs.iter().filter_map(|it| it.runner.as_deref()).collect();
		let alive = processes::alive(&runners);
		let write = self.store.write()?;
		// Only now: a claim made while this one waited for the lock would be
		// later than a time taken before, and not count.
		let now = Moment::now();
		if has_just_given_way(&write, now) {
			return Ok(false);
		}
		for held in [-1, signed(held)] {
			let set = "UPDATE jobs SET held = ?2 WHERE id = ?1";
			write.execute(set, params![id, held])?;
		}
		let is_passed_over = |other: i64| {
			self.left_to.iter().any(|(it, since)| {
				*it == other && since.elapsed() >= processes::WARNED
			})
		};
		let may_end = |job: &job::Job| {
			// What another computer has is not taken from this one.
			job.is_here()
				&& job.held >= WORTH
				// It has claimed before, and is as good as over.
				&& job.ended_by != Some(EndedBy::Low)
				&& job.runner.as_ref().is_some_and(|it| alive.contains(it))
				&& !is_passed_over(job.id)
		};
		let first = crate::job::open(&write)?
			.into_iter()
			.filter(|job| job.began_at.is_some())
			.filter(|job| job.id == id || may_end(job))
			.max_by_key(|job| {
				let over = i128::from(job.held) - i128::from(job.expects);
				// Of two alike the one that came last.
				(job.kind == JobKind::Break, over, job.id)
			})
			.map(|job| job.id);
		if let Some(other) = first.filter(|it| *it != id) {
			write.commit()?;
			if !self.left_to.iter().any(|(it, _)| *it == other) {
				self.left_to.push((other, Instant::now()));
			}
			return Ok(false);
		}
		// One that the person or a session stopped ends for that.
		let count = write.execute(
			"UPDATE jobs SET stop_asked_at = ?2, ended_by = ?3
			 WHERE id = ?1 AND ended_at IS NULL AND stop_asked_at IS NULL",
			params![id, now.0, EndedBy::Low.name()],
		)?;
		write.commit()?;
		Ok(count > 0)
	}

	/// Which job of those at work is furthest over what it expected, and how
	/// much all of them hold. One whose runner is gone holds nothing any more.
	fn furthest(&self) -> Option<(i64, u64)> {
		let jobs = crate::job::open(self.store.read()).ok()?;
		let running: Vec<_> = jobs.iter()
				.filter(|job| job.began_at.is_some())
				// What another computer has is not taken from this one.
				.filter(|job| job.is_here())
				.collect();
		let runners: Vec<&str> = running
			.iter()
			.filter_map(|job| job.runner.as_deref())
			.collect();
		let alive = processes::alive(&runners);
		let there = || {
			running.iter().filter(|job| {
				job.id == self.id
					|| job.runner.as_ref().is_some_and(|it| alive.contains(it))
			})
		};
		let together = there().map(|job| job.held).sum();
		// Of two alike the one that came last.
		let over = |job: &crate::job::Job| {
			i128::from(job.held) - i128::from(job.expects)
		};
		let furthest = there()
			.filter(|job| job.held > 0)
			.max_by_key(|job| (over(job), job.id))?;
		Some((furthest.id, together))
	}

	/// Writes how far the job is, and gives why it has to end, if it has.
	fn progress(&mut self, held: u64) -> Option<EndedBy> {
		// Whatever has the record, the job is looked at in time.
		let _ = self.store.wait(false);
		let by = self.report(held);
		let _ = self.store.wait(true);
		by
	}

	/// What [`Self::progress`] does; `None` too where the record is out of
	/// reach.
	fn report(&mut self, held: u64) -> Option<EndedBy> {
		let (id, share) = (self.id, self.share);
		let peak = signed(self.peak);
		let ran = i64::try_from(self.ran.as_millis()).unwrap_or(i64::MAX);
		let write = self.store.write().ok()?;
		write
			.execute(
				"UPDATE jobs SET held = ?2, peak = ?3, ran_ms = ?4
				 WHERE id = ?1",
				params![id, signed(held), peak, ran],
			)
			.ok()?;
		type Asked = (bool, Option<String>, i64, Option<String>);
		let (is_stopped, by, together, who): Asked = write
			.query_row(
				&format!(
					"SELECT stop_asked_at IS NOT NULL, ended_by, (SELECT
					COALESCE(SUM(held), 0) FROM jobs
					WHERE began_at IS NOT NULL AND ended_at IS NULL
						AND {}),
					watcher
				 FROM jobs WHERE id = ?1",
					job::IS_HERE
				),
				[id],
				|row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
			)
			.ok()?;
		write.commit().ok()?;
		if is_stopped {
			let is_sessions = by.as_deref() == Some(EndedBy::Session.name());
			return Some(if is_sessions {
				EndedBy::Session
			} else {
				EndedBy::Person
			});
		}
		if watcher::is_gone(who.as_deref()) {
			return Some(EndedBy::CutOff);
		}
		if u64::try_from(together).unwrap_or(0) <= share {
			return None;
		}
		let (furthest, together) = self.furthest()?;
		(together > share && furthest == id).then_some(EndedBy::Share)
	}

	/// Records that the job is over, with which of its commands failed and what
	/// whoever ordered it is told, however long the record is out of reach: it
	/// may have run for hours.
	fn close(
		&mut self,
		ended: Ended,
		ran_on: &RanOn,
		words: (&[String], &str),
		log: &Path,
	) -> Result<()> {
		let begun = Instant::now();
		loop {
			let kept = self.keep(ended, ran_on, words, log);
			if kept.is_ok()
				|| begun.elapsed() > KEPT_WITHIN
				|| watcher::is_told()
			{
				return kept;
			}
			thread::sleep(TELL);
		}
	}

	/// What [`reason`] says now; where the record cannot be read, what the runner
	/// says by itself.
	fn known(&self, by: EndedBy) -> EndedBy {
		reason(self.store.read(), self.id, by).unwrap_or(by)
	}

	/// Writes what [`Self::close`] keeps.
	fn keep(
		&mut self,
		ended: Ended,
		ran_on: &RanOn,
		(failed, said): (&[String], &str),
		log: &Path,
	) -> Result<()> {
		let (code, word) = match ran_on {
			RanOn::Known(code) => (Some(code), None),
			RanOn::Changed => (None, Some("changed")),
			RanOn::Unconfirmed => (None, Some("unconfirmed")),
			RanOn::None => (None, None),
		};
		let now = Moment::now();
		let write = self.store.write()?;
		let by = ended.by.map(|by| reason(&write, self.id, by)).transpose()?;
		write.execute(
			"UPDATE jobs SET ended_at = ?2, ended_by = ?3, exit = ?4,
					tree = ?5, commit_id = ?6, untracked = ?7, code = ?8,
					failed = ?9, log = ?10, held = 0, peak = ?11, ran_ms = ?12,
					cpu_ms = ?13, said = ?14
				 WHERE id = ?1 AND ended_at IS NULL",
			params![
				self.id,
				now.0,
				by.map(EndedBy::name),
				ended.exit,
				code.map(|it| &it.tree),
				code.and_then(|it| it.commit.as_ref()),
				code.map(|it| {
					serde_json::to_string(&it.untracked).unwrap_or_default()
				}),
				word,
				serde_json::to_string(failed).unwrap_or_default(),
				project::written(log),
				signed(self.peak),
				i64::try_from(self.ran.as_millis()).unwrap_or(i64::MAX),
				signed(self.cpu_ms),
				said
			],
		)?;
		let job = crate::job::find(&write, self.id)?;
		let parts = job.subject.as_ref().map(Subject::parts);
		let parts = parts.unwrap_or((None, None));
		// These are what the person looks back on.
		if let Some(by) = ended.by.and(job.ended_by) {
			let what = format!("{}: {}", job.title(), by.words());
			happened::note(
				&write,
				&job.project,
				parts,
				now,
				"job ended",
				&what,
			)?;
		}
		// A reason may be given with any job, and is no fault by that.
		if let Some(why) = &job.why
			&& job.kind == JobKind::Break
		{
			happened::note(&write, &job.project, parts, now, "broke", why)?;
		}
		write.commit()?;
		Ok(())
	}

	/// The result for whoever ordered it: one line, after those of the commands
	/// that failed.
	fn words(
		&self,
		(ended, ran_on): (Ended, &RanOn),
		plan: &Plan,
		failed: &[String],
		log: &Path,
	) -> String {
		let has_passed = ended.exit == 0 && ended.by.is_none();
		let failures: String = failed
			.iter()
			.map(|one| format!("failed: {one}\n"))
			.collect();
		let caught = (plan.kind == JobKind::Break)
			.then(|| each::caught(log))
			.flatten();
		let by = ended.by.map(|by| self.known(by));
		let how = match (by, has_passed) {
			(Some(by), _) => by.words().to_owned(),
			_ if caught == Some(true) => {
				"ended: the fault was caught, as its log says".into()
			}
			_ if caught == Some(false) => {
				"ended: the fault was not caught, as its log says".into()
			}
			// Whether what it broke was noticed, only its own words say.
			(None, true) if plan.kind == JobKind::Break => {
				"ended, and nothing failed: the fault was not caught, unless \
				 its log says so"
					.into()
			}
			(None, false)
				if plan.kind == JobKind::Break && plan.steps.len() == 1 =>
			{
				format!(
					"ended with exit code {}: something failed; see whether \
					 by what was broken",
					ended.exit
				)
			}
			(None, _) if plan.kind == JobKind::Measure => {
				format!("is done with exit code {}", ended.exit)
			}
			(None, true)
				if plan.kind == JobKind::Build && self.ran.as_secs() == 0 =>
			{
				"passed at once, perhaps with nothing to build".into()
			}
			(None, true) => "passed".into(),
			(None, false) if plan.steps.len() > 1 => {
				let all = plan.steps.len();
				format!("{} of {all} passed", all - failed.len())
			}
			(None, false) => format!("failed with exit code {}", ended.exit),
		};
		let left = if self.left.is_empty() {
			String::new()
		} else {
			format!(
				" · {} it started still {}: {}",
				counted(self.left.len(), "process"),
				if self.left.len() == 1 { "runs" } else { "run" },
				self.left.join(", ")
			)
		};
		let code = if *ran_on == RanOn::Unconfirmed {
			format!(
				" · on which code is not known: it counts for that which {}",
				handover::SAYS_CODE
			)
		} else {
			String::new()
		};
		let brought: String =
			self.brought.iter().map(|it| format!(" · {it}")).collect();
		let of = plan.subject.as_ref();
		let of = of.map_or_else(String::new, |it| format!(" of {it}"));
		let on = self.elsewhere.as_ref();
		let on = on.map_or_else(String::new, |it| format!(" on {it}"));
		let ran = u64::try_from(self.ran.as_millis()).unwrap_or(u64::MAX);
		let cores = match line::cores_of(self.cpu_ms, ran) {
			0 | 1 => String::new(),
			cores => format!(" · used {cores} cores on average"),
		};
		format!(
			"{failures}foreman: {}{of}{on} {how} · {} · at most {}{cores} · log {}{left}{brought}{code}",
			plan.kind.title_with(plan.part.as_deref(), &plan.folder),
			lasting(self.ran.as_secs()),
			each::size(self.peak),
			log.display()
		)
	}
}

impl Drop for Running {
	fn drop(&mut self) {
		if let Some(Guard {
			mut child, told, ..
		}) = self.guard.take()
		{
			// Without anything to end, it ends itself.
			drop(told);
			let _ = child.wait();
		}
	}
}

/// The last lines of a log.
pub(crate) fn last_lines(log: &Path) -> String {
	/// How much of its end is read, in bytes.
	const MOST: u64 = 64 * 1024;
	let read = || -> io::Result<String> {
		let mut file = File::open(log)?;
		let length = file.metadata()?.len();
		file.seek(SeekFrom::Start(length.saturating_sub(MOST)))?;
		let mut end = Vec::new();
		file.take(MOST).read_to_end(&mut end)?;
		Ok(String::from_utf8_lossy(&end).into_owned())
	};
	let end = read().unwrap_or_default();
	let lines: Vec<&str> = end.trim_end().lines().collect();
	lines[lines.len().saturating_sub(LAST_LINES)..].join("\n")
}

/// Why a job ended, for the record and for whoever ordered it, where its runner
/// gives this reason. That it was cut off says only that nobody knows why, so a
/// reason that stands in the record goes before it.
fn reason(
	read: &rusqlite::Connection,
	id: i64,
	by: EndedBy,
) -> Result<EndedBy> {
	if by != EndedBy::CutOff {
		return Ok(by);
	}
	let asked = format!("SELECT {} FROM jobs WHERE id = ?1", job::KEPT_REASON);
	let none = rusqlite::types::Null;
	let kept: String =
		read.query_row(&asked, params![id, none, by.name()], |row| row.get(0))?;
	Ok(EndedBy::named(&kept).unwrap_or(by))
}

/// How much a job has to hold for its end to help a computer without memory.
const WORTH: u64 = GB / 4;

/// Whether a job was ended just now since the computer had almost no memory
/// left, or has claimed to be the one: whether that is enough shows only after
/// a while. One that ended on another computer freed nothing here. One without
/// an exit code was ended by no runner, and only found to be over: when it
/// really was nobody knows, so for that one the time of its claim counts.
fn has_just_given_way(read: &rusqlite::Connection, now: Moment) -> bool {
	let since =
		now.0 - i64::try_from(processes::WARNED.as_millis()).unwrap_or(0);
	let asked = format!(
		"SELECT EXISTS (SELECT 1 FROM jobs WHERE ended_by = ?1 AND {}
		AND COALESCE(CASE WHEN exit IS NOT NULL THEN ended_at END,
			stop_asked_at) BETWEEN ?2 AND ?3)",
		job::IS_HERE
	);
	let low = EndedBy::Low.name();
	read.query_row(&asked, params![low, since, now.0], |row| row.get(0))
		.unwrap_or(false)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Every runner sees the same warning, and only one job is to end for it.
	#[test]
	fn after_one_gave_way_the_others_have_time() {
		let held = tempfile::tempdir().expect("a folder is made");
		let mut store = Store::open(&held.path().join("x.db")).expect("opens");
		let write = store.write().expect("it is written");
		let insert =
			"INSERT INTO jobs (project, kind, command, folder, expects,
			is_alone, most_seconds, asked_at, ended_at, ended_by, exit)
			VALUES ('p', 'build', 'x', '/', 1, 0, 1, 1, ?1, ?2, 143)";
		for (at, by) in [(50_000, "low"), (90_000, "time")] {
			write.execute(insert, params![at, by]).expect("it is there");
		}
		write.commit().expect("it is kept");
		let has = |now| has_just_given_way(store.read(), Moment(now));
		assert!(!has(49_000));
		assert!(has(50_500) && has(59_900));
		assert!(!has(60_100) && !has(90_500));
		// One that is only asked for counts from then on.
		sql(
			&mut store,
			"UPDATE jobs SET ended_at = NULL, exit = NULL,
				stop_asked_at = 70000",
		);
		let has = |now| has_just_given_way(store.read(), Moment(now));
		assert!(!has(69_900) && has(70_100) && !has(80_100));
	}

	/// A program that is always there must not hold up a job for good.
	#[test]
	fn a_job_waits_for_others_only_so_long() {
		let mut patience = Patience::new(Some(1), false);
		assert!(patience.used().is_some());
		patience.count(line::Turn::Busy);
		thread::sleep(Duration::from_millis(20));
		// Waiting for foreman's own jobs is not counted.
		patience.count(line::Turn::Waits);
		let waited = patience.waited;
		assert!(waited >= Duration::from_millis(20), "{waited:?}");
		thread::sleep(Duration::from_millis(20));
		patience.count(line::Turn::Busy);
		assert_eq!(patience.waited, waited);
		patience.waited = patience.most;
		// A Mac without memory is another matter.
		let counts = |used: Option<Used>| used.is_some_and(|it| !it.is_low());
		assert!(!counts(patience.used()));
		assert!(!counts(Patience::new(Some(0), true).used()));
		assert_eq!(Patience::new(None, true).used(), None);
	}

	/// Begun anyway, a job would only be ended; and the use of the cores keeps
	/// none waiting for longer than it says.
	#[test]
	fn no_patience_is_enough_while_a_job_would_be_ended() {
		let used = |free, level| Used {
			total: 120,
			free,
			cores: Some(9000),
			level,
		};
		let still_counts = |used| Patience::new(None, false).counts(used);
		let low = used(19, Some(2));
		let still = Used { cores: None, ..low };
		assert_eq!(still_counts(low), Some(still));
		assert!(still_counts(used(19, Some(4))).is_some());
		assert_eq!(still_counts(used(20, Some(4))), None);
		assert_eq!(still_counts(used(20, Some(2))), None);
		assert_eq!(still_counts(used(0, Some(1))), None);
		assert_eq!(still_counts(used(0, None)), None);
	}

	/// What a job waited for is told as it begins without it, by what the record
	/// says then. A shortage has another word there, so it must not be what a
	/// job's patience ends in.
	#[test]
	fn a_shortage_in_between_uses_up_no_patience() {
		let held = tempfile::tempdir().expect("a folder is made");
		let mut store = Store::open(&held.path().join("x.db")).expect("opens");
		let write = store.write().expect("it is written");
		write
			.execute(
				"INSERT INTO jobs (id, project, kind, command, folder, expects,
				is_alone, most_seconds, asked_at, runner)
				VALUES (1, 'p', 'build', 'x', '/', 40, 0, 1, 1, 'r')",
				[],
			)
			.expect("it is there");
		write.commit().expect("it is kept");
		let room = line::Room {
			memory: 100,
			cores: 8,
		};
		let mut look = |patience: &mut Patience, free| {
			let used = patience.counts(Used {
				total: 120,
				free,
				cores: None,
				level: Some(2),
			});
			let turn =
				line::take_turn(&mut store, (1, "r"), room, used, Moment(1))
					.expect("it is told");
			patience.count(turn);
			let job = job::find(store.read(), 1).expect("it is there");
			(turn, job.busy.unwrap_or_default())
		};
		let most = Duration::from_secs(60);
		let mut patience = Patience {
			gauge: None,
			most,
			waited: Duration::ZERO,
			since: None,
		};
		let busy = (line::Turn::Busy, "memory".to_owned());
		let low = (line::Turn::Low, "memory to come free".to_owned());
		assert_eq!(look(&mut patience, 45), busy);
		assert_eq!(look(&mut patience, 19), low);
		assert!(patience.since.is_none(), "this time does not count");
		// It had waited long enough just as the shortage began.
		patience.waited = most;
		assert_eq!(look(&mut patience, 19), low);
		assert_eq!(look(&mut patience, 45), busy);
		patience.waited = most;
		let begun = (line::Turn::Its, "memory".to_owned());
		assert_eq!(
			look(&mut patience, 45),
			begun,
			"it says for what it waited"
		);
	}

	/// A record with these jobs at work, each with its number, its kind, and how
	/// many MB it held when it last said so and expected to. This process stands
	/// for the runner of each.
	pub(super) fn at_work(
		path: &Path,
		jobs: &[(i64, &str, u64, u64)],
	) -> Store {
		let runner = processes::own().expect("it has a name");
		let mut store = Store::open(path).expect("opens");
		let write = store.write().expect("it is written");
		for &(id, kind, held, expects) in jobs {
			let bytes = |mb: u64| signed(mb << 20);
			write
				.execute(
					"INSERT INTO jobs (id, project, kind, command, folder,
						expects, is_alone, most_seconds, asked_at, began_at,
						runner, held)
					 VALUES (?1, 'p', ?2, 'x', '/', ?3, 0, 1, 1, 1, ?4, ?5)",
					params![id, kind, bytes(expects), runner, bytes(held)],
				)
				.expect("it is there");
		}
		write.commit().expect("it is kept");
		store
	}

	/// The runner of one of these jobs, with a connection of its own.
	pub(super) fn runner(path: &Path, id: i64) -> Running {
		let store = Store::open(path).expect("opens");
		let job = job::find(store.read(), id).expect("it is there");
		Running::afar(Path::new("/"), store, &job, String::new())
	}

	/// Whether a look in a shortage ends a job that holds so many MB now.
	fn looks(running: &mut Running, mb: u64) -> bool {
		running.gives_way(true, mb << 20)
	}

	/// Changes the record past the runners.
	pub(super) fn sql(store: &mut Store, script: &str) {
		let write = store.write().expect("it is written");
		write.execute_batch(script).expect("it is done");
		write.commit().expect("it is kept");
	}

	/// What a job's row says of its end: when it was asked for, and why.
	fn claim_of(path: &Path, id: i64) -> (Option<i64>, Option<String>) {
		let store = Store::open(path).expect("opens");
		let asked = "SELECT stop_asked_at, ended_by FROM jobs WHERE id = ?1";
		store
			.read()
			.query_row(asked, [id], |row| Ok((row.get(0)?, row.get(1)?)))
			.expect("it is there")
	}

	/// The tiny one is furthest over what it expected, and its end would help
	/// nobody. Left to it, none would end.
	#[test]
	fn a_large_job_ends_though_a_tiny_one_is_further_over() {
		let held = tempfile::tempdir().expect("a folder is made");
		let path = held.path().join("x.db");
		at_work(&path, &[(1, "build", 610, 3000), (2, "build", 1, 1)]);
		assert!(!looks(&mut runner(&path, 2), 1));
		assert!(looks(&mut runner(&path, 1), 610));
		let (at, by) = claim_of(&path, 1);
		assert!(at.is_some() && by.as_deref() == Some("low"), "{by:?}");
		assert_eq!(claim_of(&path, 2), (None, None));
	}

	/// Whichever looks first, and though the other is further over.
	#[test]
	fn one_that_breaks_something_ends_first_and_alone() {
		for order in [[1, 2], [2, 1]] {
			let held = tempfile::tempdir().expect("a folder is made");
			let path = held.path().join("x.db");
			at_work(&path, &[(1, "break", 600, 6000), (2, "build", 900, 1)]);
			let mut ended = Vec::new();
			for id in order.into_iter().chain(order) {
				let mb = if id == 1 { 600 } else { 900 };
				if looks(&mut runner(&path, id), mb) {
					ended.push(id);
				}
			}
			assert_eq!(ended, [1], "asked in the order {order:?}");
		}
	}

	/// Of two alike the one that came last goes, as it does for the share.
	#[test]
	fn the_one_furthest_over_ends_and_of_two_alike_the_last() {
		for (first, ended) in [(900, 1), (600, 2)] {
			let held = tempfile::tempdir().expect("a folder is made");
			let path = held.path().join("x.db");
			at_work(&path, &[(1, "build", first, 500), (2, "build", 600, 500)]);
			let is_first = looks(&mut runner(&path, 1), first);
			let is_second = looks(&mut runner(&path, 2), 600);
			assert_eq!((is_first, is_second), (ended == 1, ended == 2));
		}
	}

	/// What a job holds now is known to its own runner alone: the record has
	/// what it held up to a second ago.
	#[test]
	fn what_a_job_holds_now_counts_and_only_one_ends() {
		let held = tempfile::tempdir().expect("a folder is made");
		let path = held.path().join("x.db");
		at_work(&path, &[(1, "build", 10, 100), (2, "build", 10, 100)]);
		assert!(looks(&mut runner(&path, 1), 900));
		assert!(!looks(&mut runner(&path, 2), 900));
	}

	/// However many look at the same moment, and however long each waits for the
	/// others. One that could not use the record twice in a row ends by itself,
	/// as is meant, and a slow disk is enough for that here: these looks follow
	/// each other at once. So it is counted apart.
	#[test]
	fn of_many_that_look_at_once_one_ends() {
		const JOBS: usize = 6;
		for round in 0..40 {
			let held = tempfile::tempdir().expect("a folder is made");
			let path = held.path().join("x.db");
			let jobs: Vec<_> =
				(1..).take(JOBS).map(|id| (id, "build", 10, 1)).collect();
			at_work(&path, &jobs);
			let gate = std::sync::Barrier::new(JOBS);
			let ended: Vec<bool> = thread::scope(|scope| {
				let (gate, path) = (&gate, &path);
				let all: Vec<_> = jobs
					.iter()
					.map(|&(id, ..)| {
						scope.spawn(move || {
							let mut running = runner(path, id);
							gate.wait();
							(0..3)
								.any(|_| looks(&mut running, 1000))
								.then_some(running.is_unsettled)
						})
					})
					.collect();
				all.into_iter()
					.filter_map(|it| it.join().expect("it looks"))
					.collect()
			});
			let alone = ended.iter().filter(|&&is_alone| is_alone).count();
			let claimed = ended.len() - alone;
			assert!(
				claimed == 1 || (claimed == 0 && alone == JOBS),
				"in round {round} {claimed} claimed it, and {alone} could not \
				 use the record"
			);
		}
	}

	/// The claim is later than the moment in which the other began to wait for
	/// the lock, and counts for that one all the same.
	#[test]
	fn a_claim_made_while_another_waits_for_the_lock_counts() {
		let held = tempfile::tempdir().expect("a folder is made");
		let path = held.path().join("x.db");
		let jobs = [(1, "build", 600, 500), (2, "build", 900, 500)];
		let mut store = at_work(&path, &jobs);
		let mut running = runner(&path, 2);
		let write = store.write().expect("it is held");
		let is_ended = thread::scope(|scope| {
			let looks = scope.spawn(|| looks(&mut running, 900));
			// Less than a look waits for the lock.
			thread::sleep(Duration::from_millis(40));
			let set = "UPDATE jobs SET ended_by = 'low', stop_asked_at = ?1
				WHERE id = 1";
			write.execute(set, [Moment::now().0]).expect("it is there");
			write.commit().expect("it is kept");
			looks.join().expect("it looks")
		});
		assert!(!is_ended);
	}

	/// A claim holds the others up while it may still help. One whose runner
	/// hangs must not do so for good, nor be waited for once more.
	#[test]
	fn a_claim_holds_the_others_up_for_ten_seconds() {
		let named = "host = 'ci', process = 'x', ";
		for (age, is_over, more) in [
			(5_000, false, ""),
			(5_000, false, named),
			(11_000, true, ""),
			(11_000, true, named),
		] {
			let held = tempfile::tempdir().expect("a folder is made");
			let path = held.path().join("x.db");
			let jobs = [(1, "break", 900, 1), (2, "build", 600, 500)];
			let mut store = at_work(&path, &jobs);
			let at = Moment::now().0 - age;
			let set = format!(
				"UPDATE jobs SET {more}ended_by = 'low', stop_asked_at = {at}
				 WHERE id = 1"
			);
			sql(&mut store, &set);
			let is_ended = looks(&mut runner(&path, 2), 600);
			assert_eq!(is_ended, is_over, "{age} {more}");
		}
	}

	/// Sets back since when a job leaves it to others.
	fn set_back(running: &mut Running, by: Duration) {
		for (_, since) in &mut running.left_to {
			*since = since.checked_sub(by).expect("the computer ran so long");
		}
	}

	/// It may be an older foreman's, or hang: then the next one goes, and not
	/// before.
	#[test]
	fn one_that_should_end_and_does_not_is_passed_over() {
		let held = tempfile::tempdir().expect("a folder is made");
		let path = held.path().join("x.db");
		at_work(&path, &[(1, "break", 900, 1), (2, "build", 600, 500)]);
		let mut running = runner(&path, 2);
		assert!(!looks(&mut running, 600));
		let most = processes::WARNED - Duration::from_secs(2);
		set_back(&mut running, most);
		assert!(!looks(&mut running, 600));
		// Once memory was free in between, the time begins anew.
		assert!(!running.gives_way(false, 600 << 20));
		assert!(!looks(&mut running, 600));
		set_back(&mut running, most);
		assert!(!looks(&mut running, 600));
		set_back(&mut running, Duration::from_secs(2));
		assert!(looks(&mut running, 600));
	}

	/// While a third one ends, the one that is next may not claim: that is no
	/// time it let pass.
	#[test]
	fn one_that_waits_for_another_to_end_is_not_passed_over() {
		let held = tempfile::tempdir().expect("a folder is made");
		let path = held.path().join("x.db");
		let jobs = [
			(1, "break", 900, 1),
			(2, "build", 600, 500),
			(3, "break", 300, 290),
		];
		let mut store = at_work(&path, &jobs);
		let mut running = runner(&path, 2);
		assert!(!looks(&mut running, 600));
		// It has grown since it last said so.
		assert!(looks(&mut runner(&path, 3), 2000));
		assert!(!looks(&mut running, 600));
		set_back(&mut running, processes::WARNED);
		sql(
			&mut store,
			"UPDATE jobs SET ended_at = 1, exit = 143 WHERE id = 3",
		);
		assert!(!looks(&mut running, 600));
		assert!(looks(&mut runner(&path, 1), 900));
	}

	/// One look in vain may be another's claim that takes long. After the second
	/// each goes by itself, and none waits for the record.
	#[test]
	fn without_the_record_each_job_over_what_it_expected_ends() {
		let held = tempfile::tempdir().expect("a folder is made");
		let path = held.path().join("x.db");
		let jobs = [(1, "build", 900, 500), (2, "build", 600, 700)];
		let mut store = at_work(&path, &jobs);
		let (mut over, mut within) = (runner(&path, 1), runner(&path, 2));
		let mut blind = runner(&path, 1);
		let quick = |running: &mut Running, mb| {
			let begun = Instant::now();
			let is_ended = looks(running, mb);
			let took = begun.elapsed();
			assert!(took < Duration::from_secs(1), "it took {took:?}");
			is_ended
		};
		let locked = store.write().expect("it is held");
		assert!(!quick(&mut over, 900));
		assert!(quick(&mut over, 900));
		assert!(!quick(&mut within, 600) && !quick(&mut within, 600));
		drop(locked);
		// Only two in a row count.
		assert!(!quick(&mut within, 600));
		let locked = store.write().expect("it is held");
		assert!(!quick(&mut within, 800));
		assert!(quick(&mut within, 800));
		drop(locked);
		// It can be written here, and not be read.
		sql(&mut store, "ALTER TABLE jobs RENAME TO gone");
		assert!(!quick(&mut blind, 900));
		assert!(quick(&mut blind, 900));
	}

	/// Has every write that changes what a job holds fail, though the lock is had
	/// and all can be read: at once, or only as it is committed. One that changes
	/// nothing passes, as on a full disk.
	const FAILING: [&str; 2] = [
		"CREATE TRIGGER full BEFORE UPDATE ON jobs WHEN OLD.held <> NEW.held
			BEGIN SELECT RAISE(ABORT, 'full'); END;",
		"CREATE TABLE there (id INTEGER PRIMARY KEY);
		 CREATE TABLE full (id INTEGER REFERENCES there (id)
			DEFERRABLE INITIALLY DEFERRED);
		 CREATE TRIGGER full AFTER UPDATE ON jobs WHEN OLD.held <> NEW.held
			BEGIN INSERT INTO full VALUES (1); END;",
	];

	/// The one that is first could not claim either, so waiting for it would let
	/// the computer run full.
	#[test]
	fn where_writes_fail_nobody_leaves_it_to_another() {
		for failing in FAILING {
			let held = tempfile::tempdir().expect("a folder is made");
			let path = held.path().join("x.db");
			let jobs = [
				(1, "break", 600, 6000),
				(2, "build", 900, 500),
				(3, "build", 600, 700),
			];
			let mut store = at_work(&path, &jobs);
			sql(&mut store, failing);
			for (id, _, mb, _) in jobs {
				let mut running = runner(&path, id);
				assert!(!looks(&mut running, mb), "job {id}: {failing}");
				assert_eq!(looks(&mut running, mb), id != 3, "job {id}");
				assert!(running.left_to.is_empty(), "job {id}: {failing}");
			}
		}
	}

	/// The others choose by what the record has, so it is kept also by one that
	/// leaves it to another.
	#[test]
	fn a_look_in_a_shortage_records_what_the_job_holds_now() {
		let held = tempfile::tempdir().expect("a folder is made");
		let path = held.path().join("x.db");
		let jobs = [(1, "break", 600, 6000), (2, "build", 10, 500)];
		let store = at_work(&path, &jobs);
		assert!(!looks(&mut runner(&path, 2), 900));
		let job = job::find(store.read(), 2).expect("it is there");
		assert_eq!(job.held, 900 << 20);
	}

	/// What it expects is its limit, which it never is over here. Asked for that,
	/// it would never end, though it is the one to go first.
	#[test]
	fn without_the_record_one_that_breaks_something_ends_too() {
		let held = tempfile::tempdir().expect("a folder is made");
		let path = held.path().join("x.db");
		let mut store = at_work(&path, &[(1, "break", 600, 6000)]);
		let mut running = runner(&path, 1);
		let locked = store.write().expect("it is held");
		assert!(!looks(&mut running, 600));
		assert!(looks(&mut running, 600));
		drop(locked);
	}

	/// What ended on another computer freed nothing on this one.
	#[test]
	fn one_that_gave_way_on_another_computer_holds_nobody_up() {
		let held = tempfile::tempdir().expect("a folder is made");
		let path = held.path().join("x.db");
		let jobs = [(1, "build", 900, 500), (2, "build", 600, 500)];
		let mut store = at_work(&path, &jobs);
		let now = Moment::now().0;
		let set = format!(
			"UPDATE jobs SET host = 'there', ended_by = 'low', ended_at = {now},
				exit = 143 WHERE id = 1"
		);
		sql(&mut store, &set);
		assert!(looks(&mut runner(&path, 2), 600));
	}

	/// Neither one on another computer nor one whose runner is gone would ever
	/// claim here, and ten seconds would pass over each.
	#[test]
	fn it_is_left_to_none_that_cannot_claim_here() {
		// The same number as this process, which began at another time.
		let own = processes::own().expect("it has a name");
		let (pid, rest) = own.split_once(':').expect("it has a number");
		let (_, boot) = rest.split_once(' ').expect("it has a start");
		let gone = format!("UPDATE jobs SET runner = '{pid}:1 {boot}'");
		for set in ["UPDATE jobs SET host = 'there'", &gone] {
			let held = tempfile::tempdir().expect("a folder is made");
			let path = held.path().join("x.db");
			let jobs = [(1, "break", 900, 1), (2, "build", 600, 500)];
			let mut store = at_work(&path, &jobs);
			sql(&mut store, &format!("{set} WHERE id = 1"));
			assert!(looks(&mut runner(&path, 2), 600), "{set}");
		}
	}

	/// Told as a shortage, the person would not see that it was their own doing.
	#[test]
	fn a_job_that_the_person_stopped_makes_no_claim() {
		let held = tempfile::tempdir().expect("a folder is made");
		let path = held.path().join("x.db");
		let mut store = at_work(&path, &[(1, "build", 900, 500)]);
		sql(&mut store, "UPDATE jobs SET stop_asked_at = 7");
		assert!(!looks(&mut runner(&path, 1), 900));
		assert_eq!(claim_of(&path, 1), (Some(7), None));
	}

	/// The share has a rule of its own, by which small jobs count too, and no
	/// kind goes first.
	#[test]
	fn who_ends_for_the_share_is_chosen_as_ever() {
		let held = tempfile::tempdir().expect("a folder is made");
		let path = held.path().join("x.db");
		let mut jobs = vec![(1, "break", 7168, 7168)];
		jobs.extend((2..=6).map(|id| (id, "build", 240, 50)));
		at_work(&path, &jobs);
		for (id, _, mb, _) in jobs {
			let mut running = runner(&path, id);
			running.share = 8 * GB;
			let by = running.report(mb << 20);
			assert_eq!(by, (id == 6).then_some(EndedBy::Share), "job {id}");
		}
	}

	/// Puts a job of such a record under a name that is no computer's: it runs
	/// here all the same.
	fn named(store: &mut Store, id: i64) {
		let set = "UPDATE jobs SET host = 'ci', process = 'x' WHERE id = ";
		sql(store, &format!("{set}{id}"));
	}

	/// It holds memory of this computer, so it is left to as to any other.
	#[test]
	fn a_job_here_under_another_name_gives_way_as_any_other() {
		let held = tempfile::tempdir().expect("a folder is made");
		let path = held.path().join("x.db");
		let jobs = [(1, "break", 900, 1), (2, "build", 600, 500)];
		named(&mut at_work(&path, &jobs), 1);
		assert!(!looks(&mut runner(&path, 2), 600));
		assert!(looks(&mut runner(&path, 1), 900));
		assert!(!looks(&mut runner(&path, 2), 600), "one is enough");
	}

	/// Neither its memory nor how far it is over may be left out: then another
	/// would end for it, or none.
	#[test]
	fn a_job_here_under_another_name_counts_for_the_share() {
		let held = tempfile::tempdir().expect("a folder is made");
		let path = held.path().join("x.db");
		let jobs = [
			(1, "build", 700, 100),
			(2, "build", 600, 500),
			(3, "build", 600, 500),
		];
		let ends = |path: &Path, jobs: &[(i64, &str, u64, u64)]| {
			let mut ended = Vec::new();
			for &(id, _, mb, _) in jobs {
				let mut running = runner(path, id);
				running.share = GB;
				if running.report(mb << 20) == Some(EndedBy::Share) {
					ended.push(id);
				}
			}
			ended
		};
		named(&mut at_work(&path, &jobs), 1);
		assert_eq!(ends(&path, &jobs), [1], "it is furthest over");
		let path = held.path().join("y.db");
		named(&mut at_work(&path, &jobs[..2]), 1);
		assert_eq!(ends(&path, &jobs[..2]), [1], "its memory counts");
	}

	/// A disk that is really full lets a write pass that changes nothing, as
	/// SQLite leaves such a one out. A folder that may not be written does the
	/// same, for the log beside the record.
	#[cfg(unix)]
	#[test]
	fn a_record_that_cannot_be_written_is_found_out_though_nothing_changed() {
		use std::os::unix::fs::PermissionsExt;
		let held = tempfile::tempdir().expect("a folder is made");
		let path = held.path().join("x.db");
		let jobs = [
			(1, "break", 600, 6000),
			(2, "build", 900, 500),
			(3, "build", 600, 700),
		];
		let store = at_work(&path, &jobs);
		let set = "PRAGMA journal_mode = DELETE";
		let mode: String = store
			.read()
			.query_row(set, [], |row| row.get(0))
			.expect("it is set");
		assert_eq!(mode, "delete", "no log is there already");
		drop(store);
		let may = |mode| {
			let may = fs::Permissions::from_mode(mode);
			fs::set_permissions(held.path(), may).expect("it is set");
		};
		may(0o555);
		let looked = jobs.map(|(id, _, mb, _)| {
			let mut running = runner(&path, id);
			let first = looks(&mut running, mb);
			(id, first, looks(&mut running, mb), running.left_to.len())
		});
		// First, or the folder could not be taken away.
		may(0o755);
		let expected = [(1, false, true, 0), (2, false, true, 0)];
		assert_eq!(looked[..2], expected);
		assert_eq!(looked[2], (3, false, false, 0));
	}

	/// Its runner may be gone right after the claim, and that is found out up to
	/// half a minute later. The job ended long before, as far as anybody knows.
	#[test]
	fn a_claim_whose_runner_is_gone_holds_nobody_up_once_more() {
		for (age, is_over) in [(60_000, true), (5_000, false)] {
			let held = tempfile::tempdir().expect("a folder is made");
			let path = held.path().join("x.db");
			let jobs = [(1, "break", 900, 1), (2, "build", 600, 500)];
			let mut store = at_work(&path, &jobs);
			let at = Moment::now().0 - age;
			let set = format!(
				"UPDATE jobs SET ended_by = 'low', stop_asked_at = {at},
					runner = '999999999:1 x' WHERE id = 1"
			);
			sql(&mut store, &set);
			line::tidy(&mut store, Moment::now()).expect("it is tidied");
			let job = job::find(store.read(), 1).expect("it is there");
			assert!(job.ended_at.is_some(), "it is tidied");
			assert_eq!(job.ended_by, Some(EndedBy::Low));
			assert_eq!(job.exit, None, "no runner ended it");
			let is_ended = looks(&mut runner(&path, 2), 600);
			assert_eq!(is_ended, is_over, "claimed {age} ms ago");
		}
	}

	/// "Cut off" says only that nobody knows why, so it takes the place of no
	/// reason. Any other the runner knows, and it says how the job really ended.
	#[test]
	fn a_runner_that_knows_no_reason_leaves_the_one_that_stands_there() {
		use EndedBy::{CutOff, Low, Person, Session, Time};
		for (set, by, kept) in [
			("held = 1", Some(CutOff), Some(CutOff)),
			("stop_asked_at = 7", Some(CutOff), Some(Person)),
			("ended_by = 'session'", Some(CutOff), Some(Session)),
			(
				"stop_asked_at = 7, ended_by = 'low'",
				Some(CutOff),
				Some(Low),
			),
			(
				"stop_asked_at = 7, ended_by = 'low'",
				Some(Time),
				Some(Time),
			),
			("stop_asked_at = 7", None, None),
		] {
			let held = tempfile::tempdir().expect("a folder is made");
			let path = held.path().join("x.db");
			let mut store = at_work(&path, &[(1, "build", 1, 1)]);
			sql(&mut store, &format!("UPDATE jobs SET {set}"));
			let ended = Ended { exit: 1, by };
			let log = held.path().join("1.log");
			runner(&path, 1)
				.close(ended, &RanOn::None, (&[], "said"), &log)
				.expect("it is kept");
			let job = job::find(store.read(), 1).expect("it is there");
			assert_eq!((job.ended_by, job.exit), (kept, Some(1)), "{set}");
			let told =
				happened::last(store.read(), "p", None, 9).expect("it is told");
			let told: Vec<_> = told.into_iter().map(|it| it.detail).collect();
			let kept = kept.map(|by| format!("build: {}", by.words()));
			assert_eq!(told, Vec::from_iter(kept), "{set}");
		}
	}

	/// The person's stop says whose it is where nobody knew why the job ends, and
	/// leaves every other reason, and the time of an earlier wish, as they are.
	#[test]
	fn the_person_s_stop_says_whose_it_is() {
		use EndedBy::{CutOff, Low, Person, Session};
		for (set, asked, by, kept) in [
			("held = 1", 9, Some(Person), Some(Person)),
			("stop_asked_at = 7", 7, Some(Person), Some(Person)),
			(
				"stop_asked_at = 7, ended_by = 'cut off'",
				7,
				Some(Person),
				Some(Person),
			),
			(
				"stop_asked_at = 7, ended_by = 'session'",
				7,
				Some(Session),
				Some(Session),
			),
			(
				"stop_asked_at = 7, ended_by = 'low'",
				7,
				Some(Low),
				Some(Low),
			),
			("ended_at = 8, ended_by = 'cut off'", 0, Some(CutOff), None),
		] {
			let held = tempfile::tempdir().expect("a folder is made");
			let path = held.path().join("x.db");
			let mut store = at_work(&path, &[(1, "build", 1, 1)]);
			sql(&mut store, &format!("UPDATE jobs SET {set}"));
			let write = store.write().expect("it is written");
			crate::stop::by_person(&write, 1, Moment(9)).expect("it is asked");
			write.commit().expect("it is kept");
			let job = job::find(store.read(), 1).expect("it is there");
			let asked = (asked > 0).then_some(Moment(asked));
			assert_eq!((job.stop_asked_at, job.ended_by), (asked, by), "{set}");
			let Some(kept) = kept else {
				continue;
			};
			let ended = Ended {
				exit: 1,
				by: Some(CutOff),
			};
			let log = held.path().join("1.log");
			runner(&path, 1)
				.close(ended, &RanOn::None, (&[], "said"), &log)
				.expect("it is kept");
			let job = job::find(store.read(), 1).expect("it is there");
			assert_eq!(job.ended_by, Some(kept), "{set}");
		}
	}

	/// A job may end by itself just before the stop reaches it.
	#[test]
	fn a_job_that_ends_well_before_the_person_s_stop_has_passed() {
		let held = tempfile::tempdir().expect("a folder is made");
		let path = held.path().join("x.db");
		let mut store = at_work(&path, &[(1, "build", 1, 1)]);
		let write = store.write().expect("it is written");
		crate::stop::by_person(&write, 1, Moment(9)).expect("it is asked");
		write.commit().expect("it is kept");
		let ended = Ended { exit: 0, by: None };
		let log = held.path().join("1.log");
		runner(&path, 1)
			.close(ended, &RanOn::None, (&[], "said"), &log)
			.expect("it is kept");
		let job = job::find(store.read(), 1).expect("it is there");
		assert!(job.has_passed(), "{job:#?}");
	}

	/// The runner that claimed to end may hang. What the person does about it is
	/// no new claim, for which the others would wait once more.
	#[test]
	fn the_person_s_stop_makes_an_old_claim_no_newer() {
		let held = tempfile::tempdir().expect("a folder is made");
		let path = held.path().join("x.db");
		let jobs = [(1, "break", 900, 1), (2, "build", 600, 500)];
		let mut store = at_work(&path, &jobs);
		let now = Moment::now();
		let set = format!(
			"UPDATE jobs SET ended_by = 'low', stop_asked_at = {}
			 WHERE id = 1",
			now.0 - 60_000
		);
		sql(&mut store, &set);
		let write = store.write().expect("it is written");
		crate::stop::by_person(&write, 1, now).expect("it is asked");
		write.commit().expect("it is kept");
		assert!(looks(&mut runner(&path, 2), 600), "it need not wait");
	}

	/// Until its runner has started, which may take a minute, nothing but this
	/// says where a job will run.
	#[test]
	fn a_job_under_another_name_counts_here_from_when_it_joins() {
		let own = processes::own().expect("it has a name");
		let room = line::Room {
			memory: 100,
			cores: 8,
		};
		// A place that was kept says what held when it was taken.
		let places = [None, Some("NULL"), Some("''")];
		for (name, is_here) in [("ci", true), ("pc", false)] {
			for place in places {
				let held = tempfile::tempdir().expect("a folder is made");
				let path = held.path().join("x.db");
				let mut store = Store::open(&path).expect("opens");
				if let Some(process) = place {
					let insert = format!(
						"INSERT INTO jobs (project, piece, kind, command,
							folder, host, expects, is_alone, most_seconds,
							asked_at, runner, process)
						 VALUES ('p', 1, 'build', 'x', '/', '{name}', 60, 0,
							6000, 1, '999999999:1 x', {process})"
					);
					sql(&mut store, &insert);
				}
				let plan = Plan {
					project: "p".into(),
					subject: Some(Subject::Piece(PieceId(1))),
					kind: JobKind::Build,
					part: None,
					steps: Vec::new(),
					command: "x".into(),
					folder: "/".into(),
					settings: Settings {
						computers: vec![Computer {
							name: "pc".into(),
							..Computer::default()
						}],
						..Settings::default()
					},
					seconds: 6000,
				};
				let ordered = [60, -1, 6000, 0];
				let order = Order::default();
				let id = join(&mut store, &plan, &order, (name, None), ordered)
					.expect("it joins");
				assert_eq!(id, 1, "a place that was kept is its own");
				let job = job::find(store.read(), id).expect("it is there");
				assert_eq!(job.is_here(), is_here, "{name}, {place:?}");
				sql(
					&mut store,
					"INSERT INTO jobs (project, kind, command, folder, expects,
						is_alone, most_seconds, asked_at, began_at, runner)
					 VALUES ('p', 'build', 'x', '/', 50, 0, 6000, 1, 1, 'r')",
				);
				let insert = "INSERT INTO jobs (project, kind, command, folder,
						expects, is_alone, most_seconds, asked_at, runner)
					VALUES ('p', 'build', 'y', '/', 50, 0, 6000, ?1, ?2)";
				let write = store.write().expect("it is written");
				let later = Moment::now().0 + 1000;
				write.execute(insert, params![later, own]).expect("put");
				write.commit().expect("it is kept");
				let turn = line::take_turn(
					&mut store,
					(3, &own),
					room,
					None,
					Moment(1),
				);
				let expected = if is_here {
					line::Turn::Waits
				} else {
					line::Turn::Its
				};
				let turn = turn.expect("it is told");
				assert_eq!(turn, expected, "{name}, {place:?}");
			}
		}
	}
}
