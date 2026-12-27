//! Running a command for a piece of work: in turn, measured, and held to its
//! limits, with a result that names the code it ran on.
//!
//! The runner stays with its job until that is over. A second, small process
//! guards the job meanwhile: should the runner be ended with no chance to do
//! anything, the guard ends the job with all it started.

mod each;
pub mod processes;

use std::{
	env,
	fs::{self, File, OpenOptions},
	io::{self, BufRead, Read, Seek, SeekFrom, Write},
	path::{Path, PathBuf},
	process::{Child, ChildStdin, Command, Stdio},
	sync::atomic::{AtomicBool, Ordering},
	thread,
	time::{Duration, Instant},
};

use process_wrap::std::{ChildWrapper, CommandWrap};
use rusqlite::{OptionalExtension, params};

use crate::{
	ask, code, git, happened,
	job::{EndedBy, JobKind, RanOn},
	line,
	piece::{self, PieceId, Subject},
	project,
	settings::{GB, Settings},
	store::Store,
	text::{Moment, counted, lasting},
	trouble::{Result, Trouble, refused},
};
use processes::{Family, MARK};

/// How much a job is reckoned with that says nothing and never ran before.
const USUAL_BYTES: u64 = 8 * GB;

/// How often a job's processes are looked at.
const LOOK: Duration = Duration::from_millis(250);

/// How often the record is told of it, and asked whether it is to stop.
const TELL: Duration = Duration::from_secs(1);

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
	/// Whether it wants the computer to itself.
	pub is_alone: bool,
	/// The longest it may take, in minutes.
	pub minutes: Option<u64>,
	/// What it breaks.
	pub why: Option<String>,
	/// The other computer that it uses.
	pub host: Option<String>,
	/// A file with a command on each line.
	pub each: Option<PathBuf>,
	/// The command.
	pub command: Vec<String>,
}

/// One command of a job.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
	/// A program with its arguments, just as they were given.
	Program(Vec<String>),
	/// A line for the system's shell.
	Line(String),
}

impl Step {
	/// The command that runs it.
	fn command(&self) -> Command {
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
	/// Its number.
	id: i64,
	/// What marks its processes.
	mark: String,
	/// Which kind of job.
	kind: JobKind,
	/// Whether it uses another computer.
	is_elsewhere: bool,
	/// How much it expects to hold.
	expects: u64,
	/// The most it may hold, where it is held to that.
	most_bytes: Option<u64>,
	/// The longest each command may run.
	most: Duration,
	/// How much all jobs together may hold.
	share: u64,
	/// The most it held.
	peak: u64,
	/// How long it ran.
	ran: Duration,
	/// Which of its processes it left running, by what they are called.
	left: Vec<String>,
	/// The process that ends the job if this one is ended.
	guard: Option<(Child, ChildStdin)>,
}

/// Set once somebody told the runner to end.
static IS_TOLD: AtomicBool = AtomicBool::new(false);

/// What a job was asked for, checked.
struct Plan {
	/// The project.
	project: String,
	/// What it is for.
	subject: Subject,
	/// Which kind of job.
	kind: JobKind,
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

/// The project that has the piece or wave: that of the folder, or, in a clone,
/// that of the folder it was cloned from.
fn find_subject(
	store: &Store,
	here: &Path,
	order: &Order,
) -> Result<(String, Subject)> {
	let own = project::of(here)?;
	let mut projects = vec![own.clone()];
	let asked = ["config", "--get", "remote.origin.url"];
	if let Ok(from) = git::text(here, &asked)
		&& let Ok(from) = project::of(Path::new(&from))
	{
		projects.push(from);
	}
	let mut why = None;
	for project in projects {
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
			_ => refused("give --piece or --wave, one of them"),
		};
		match found {
			Ok((_, Some(wave))) if order.kind == "full" => {
				return refused(format!(
					"the full checks are the wave's: give --wave {}",
					each::quoted(&wave)
				));
			}
			Ok((subject, _)) => return Ok((project, subject)),
			Err(error) => why = why.or(Some(error)),
		}
	}
	Err(why.unwrap_or_else(|| Trouble::Refused("nothing was given".into())))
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
	let Some(kind) = JobKind::named(&order.kind) else {
		return refused("give --as build, quick, full, system or break");
	};
	let (project, subject) = find_subject(store, here, order)?;
	let settings = Settings::of(home, Path::new(&project));
	match (&order.part, kind) {
		(Some(_), kind) if kind != JobKind::Full => {
			return refused("only the full checks have parts");
		}
		(Some(part), _) if !settings.full_parts.contains(part) => {
			return refused(format!(
				"the settings name no part {part} of the full checks: they \
				 have {}",
				if settings.full_parts.is_empty() {
					"no parts".to_owned()
				} else {
					settings.full_parts.join(", ")
				}
			));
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
	let steps = match &order.each {
		Some(_) if !order.command.is_empty() => {
			return refused("give --each or a command, not both");
		}
		Some(file) => each::read(&here.join(file))?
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
	let top = git::text(here, &["rev-parse", "--show-toplevel"]);
	let folder = match top {
		Ok(top) if !top.is_empty() => project::real(Path::new(&top))?,
		_ => project::real(here)?,
	};
	Ok(Plan {
		project,
		subject,
		kind,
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

/// Runs what was ordered, and gives the exit code for whoever ordered it.
///
/// # Errors
/// That it was not started, and why.
pub fn run(home: &Path, here: &Path, order: &Order) -> Result<i32> {
	let mut store = Store::open(&ask::record(home))?;
	line::tidy(&mut store, Moment::now())?;
	let plan = plan(home, &store, here, order)?;
	// Without it, being told to end ends the runner, and the guard the job.
	let _ = ctrlc::set_handler(|| IS_TOLD.store(true, Ordering::Relaxed));
	let share = plan.settings.share.unwrap_or_else(|| {
		processes::memory().map_or(16 * GB, |total| total / 4 * 3)
	});
	let host = order.host.clone().unwrap_or_default();
	let last = line::usual(store.read(), &plan.project, &plan.command, &host)?
		.map(|(_, peak)| peak)
		.filter(|&peak| peak > 0);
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
	let id = join(
		&mut store,
		&plan,
		order,
		&host,
		[
			signed(expects),
			most_bytes.map_or(-1, signed),
			signed(plan.seconds.saturating_mul(count)),
		],
	)?;
	if let Some(code) = wait(&mut store, id, share)? {
		return Ok(code);
	}
	let logs = home.join(".claude/foreman/logs");
	let log = logs.join(format!("{id}.log"));
	let mark = format!("{id}-{:x}", Moment::now().0);
	let mut running = Running {
		store,
		id,
		mark,
		kind: plan.kind,
		is_elsewhere: !host.is_empty(),
		expects,
		most_bytes,
		most: Duration::from_secs(plan.seconds),
		share,
		peak: 0,
		ran: Duration::ZERO,
		left: Vec::new(),
		guard: guard(),
	};
	let done = fs::create_dir_all(&logs)
		.and_then(|()| File::create(&log))
		.map_err(|error| {
			Trouble::File(format!("{} cannot be written", log.display()), error)
		})
		.and_then(|file| running.go(&plan, here, file, &log));
	if let Err(why) = &done {
		// It must not stay in the record as one that runs.
		running.close(
			Ended {
				exit: 1,
				by: Some(EndedBy::CutOff),
			},
			&RanOn::None,
			&[],
			&log,
		)?;
		return refused(format!("the job did not run: {why}"));
	}
	done
}

/// Takes a place in line: the one that was kept for the same command of the
/// same piece, or a new one at the end.
fn join(
	store: &mut Store,
	plan: &Plan,
	order: &Order,
	host: &str,
	[expects, most_bytes, most_seconds]: [i64; 3],
) -> Result<i64> {
	let Some(runner) = processes::own() else {
		return refused("this system does not tell of its processes");
	};
	let now = Moment::now();
	let (piece, wave) = plan.subject.parts();
	let piece = piece.map(|it| it.0);
	let write = store.write()?;
	let mut asked = write.prepare(
		"SELECT id, runner FROM jobs WHERE project = ?1 AND piece IS ?2
			AND wave IS ?3 AND kind = ?4 AND part IS ?5 AND command = ?6
			AND host = ?7 AND began_at IS NULL AND ended_at IS NULL
		 ORDER BY asked_at, id",
	)?;
	let same: Vec<(i64, Option<String>)> = asked
		.query_map(
			params![
				plan.project,
				piece,
				wave,
				plan.kind.name(),
				order.part,
				plan.command,
				host
			],
			|row| Ok((row.get(0)?, row.get(1)?)),
		)?
		.collect::<rusqlite::Result<_>>()?;
	drop(asked);
	let runners: Vec<&str> = same
		.iter()
		.filter_map(|(_, runner)| runner.as_deref())
		.collect();
	let alive = processes::alive(&runners);
	let kept = same
		.iter()
		.find(|(_, it)| !it.as_ref().is_some_and(|it| alive.contains(it)))
		.map(|(id, _)| *id);
	let id = if let Some(id) = kept {
		write.execute(
			"UPDATE jobs SET runner = ?2, folder = ?3, expects = ?4,
				is_alone = ?5, most_bytes = NULLIF(?6, -1), most_seconds = ?7,
				why = ?8, waits_seen_at = ?9 WHERE id = ?1",
			params![
				id,
				runner,
				plan.folder,
				expects,
				order.is_alone,
				most_bytes,
				most_seconds,
				order.why.as_deref().map(crate::text::line),
				now.0
			],
		)?;
		id
	} else {
		write.execute(
			"INSERT INTO jobs (project, piece, wave, kind, part, why, command,
				folder, host, expects, is_alone, most_bytes, most_seconds,
				asked_at, waits_seen_at, runner)
			 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11,
				NULLIF(?12, -1), ?13, ?14, ?14, ?15)",
			params![
				plan.project,
				piece,
				wave,
				plan.kind.name(),
				order.part,
				order.why.as_deref().map(crate::text::line),
				plan.command,
				plan.folder,
				host,
				expects,
				order.is_alone,
				most_bytes,
				most_seconds,
				now.0,
				runner
			],
		)?;
		write.last_insert_rowid()
	};
	write.commit()?;
	Ok(id)
}

/// Waits until it is the job's turn. Gives an exit code where that never comes.
fn wait(store: &mut Store, id: i64, share: u64) -> Result<Option<i32>> {
	let mut told = Instant::now();
	loop {
		let now = Moment::now();
		if IS_TOLD.load(Ordering::Relaxed) {
			// Its place is kept for whoever asks for the same again.
			touch(store, id, now)?;
			println!("told to end while it waited; its place in line is kept");
			return Ok(Some(143));
		}
		let is_stopped: bool = store.read().query_row(
			"SELECT stop_asked_at IS NOT NULL OR ended_at IS NOT NULL
			 FROM jobs WHERE id = ?1",
			[id],
			|row| row.get(0),
		)?;
		if is_stopped {
			let write = store.write()?;
			write.execute(
				"UPDATE jobs SET ended_at = ?2, ended_by = 'person'
				 WHERE id = ?1 AND ended_at IS NULL",
				params![id, now.0],
			)?;
			write.commit()?;
			println!("stopped by the person while it waited");
			return Ok(Some(143));
		}
		if line::take_turn(store, id, share, now)? {
			return Ok(None);
		}
		if told.elapsed() > Duration::from_secs(30) {
			told = Instant::now();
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

/// Starts a process away from this one's session, so that a signal to this one's
/// group does not reach it.
#[cfg(unix)]
fn start(command: Command) -> io::Result<Box<dyn ChildWrapper>> {
	CommandWrap::from(command)
		.wrap(process_wrap::std::ProcessSession)
		.spawn()
}

/// Starts a process in a job object, which ends all in it once nobody holds it.
#[cfg(windows)]
fn start(command: Command) -> io::Result<Box<dyn ChildWrapper>> {
	use process_wrap::std::{CreationFlags, JobObject, KillOnDrop};
	/// `CREATE_NO_WINDOW`: a console of its own, which is not shown.
	const OWN_CONSOLE: u32 = 0x0800_0000;
	CommandWrap::from(command)
		.wrap(CreationFlags(OWN_CONSOLE))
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

/// Starts the guard. Without one the job runs all the same: whatever uses the
/// program next would end it.
fn guard() -> Option<(Child, ChildStdin)> {
	let mut command = Command::new(env::current_exe().ok()?);
	command
		.arg("guard")
		.stdin(Stdio::piped())
		.stdout(Stdio::null())
		.stderr(Stdio::null());
	#[cfg(unix)]
	std::os::unix::process::CommandExt::process_group(&mut command, 0);
	#[cfg(windows)]
	std::os::windows::process::CommandExt::creation_flags(
		&mut command,
		0x0800_0000,
	);
	let mut child = command.spawn().ok()?;
	let stdin = child.stdin.take()?;
	Some((child, stdin))
}

/// Guards a job: reads which processes it has, and ends them when the runner is
/// gone without having said that the job is over.
pub fn stand_guard(told: impl Read) {
	let (mut mark, mut root) = (String::new(), 0);
	let mut known = Vec::new();
	for line in io::BufReader::new(told).lines().map_while(io::Result::ok) {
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
	if root != 0
		&& let Some(mut family) = Family::of(root, &mark, &known)
	{
		family.end(false, false);
	}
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
		for step in &plan.steps {
			let is_one = plan.steps.len() == 1;
			if !is_one {
				let _ = writeln!(file, "\n== {}", step.text());
			}
			let ended = self.step(step, here, &file, log)?;
			if ended.exit != 0 || ended.by.is_some() {
				let how = ended.by.map_or_else(
					|| format!("exit {}", ended.exit),
					|by| by.words().to_owned(),
				);
				failed.push(format!("{} ({how})", step.text()));
				all.exit = if is_one { ended.exit } else { 1 };
			}
			// A limit of its own ends one command, and these end the job.
			let is_over = matches!(
				ended.by,
				Some(EndedBy::Share | EndedBy::Person | EndedBy::CutOff)
			);
			if is_one || is_over {
				all.by = ended.by;
				all.exit = ended.exit;
			}
			if is_over {
				break;
			}
		}
		let ran_on = self.ran_on(plan, here, before, log);
		let several = plan.steps.len() > 1;
		let named = if several { failed.as_slice() } else { &[] };
		self.close(all, &ran_on, named, log)?;
		self.tell(all, plan, named, log);
		Ok(all.exit)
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
	fn tell_guard(&mut self, line: &str) {
		if let Some((_, stdin)) = &mut self.guard {
			let _ = writeln!(stdin, "{line}").and_then(|()| stdin.flush());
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
		let failed = |error| Trouble::File(log.display().to_string(), error);
		let output = || {
			OpenOptions::new()
				.append(true)
				.open(log)
				.map(Stdio::from)
				.map_err(failed)
		};
		let mut command = step.command();
		command
			.current_dir(here)
			.env(MARK, &self.mark)
			.stdin(Stdio::null())
			.stdout(output()?)
			.stderr(output()?);
		let mut child = match start(command) {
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
		self.tell_guard(&format!("job {mark} {root}"));
		let Some(mut family) = Family::of(root, &mark, &[]) else {
			let _ = child.start_kill();
			return refused("this system does not tell of its processes");
		};
		let ended = self.watch(&mut family, child.as_mut());
		self.tell_guard("over");
		// What had to be ended is not waited for by anyone else.
		let _ = child.inner_mut().try_wait();
		ended
	}

	/// Follows a command until it is over, or has to be ended.
	fn watch(
		&mut self,
		family: &mut Family,
		child: &mut dyn ChildWrapper,
	) -> Result<Ended> {
		let mut looked = Instant::now();
		let mut told: Option<Instant> = None;
		let mut took = Duration::ZERO;
		let mut pause = Duration::from_millis(5);
		let mut names = String::new();
		loop {
			let exit = ended(child).map_err(|error| {
				Trouble::File("the job cannot be followed".into(), error)
			})?;
			let held = family.look();
			let passed = looked.elapsed().min(MOST_PASSED);
			looked = Instant::now();
			took += passed;
			self.ran += passed;
			self.peak = self.peak.max(held);
			if let Some(exit) = exit {
				self.end_rest(family);
				self.progress(0, None);
				return Ok(Ended { exit, by: None });
			}
			let now: Vec<String> = family
				.names()
				.map(|(pid, start)| format!("{pid}:{start}"))
				.collect();
			let now = now.join(" ");
			if now != names {
				self.tell_guard(&format!("has {now}"));
				names = now;
			}
			let mut by = None;
			if told.is_none_or(|at| at.elapsed() >= TELL) {
				told = Some(Instant::now());
				let root = family.root_name();
				by = self.progress(held, root.as_deref());
			}
			if self.most_bytes.is_some_and(|most| held > most) {
				by = Some(EndedBy::Memory);
			} else if took >= self.most {
				by = by.or(Some(EndedBy::Time));
			}
			if IS_TOLD.load(Ordering::Relaxed) {
				by = by.or(Some(EndedBy::CutOff));
			}
			if let Some(by) = by {
				// What grows is not given time to grow on.
				let is_polite = !matches!(by, EndedBy::Memory | EndedBy::Share);
				let is_over = family.end(is_polite, false);
				if cfg!(windows) {
					let _ = child.start_kill();
				}
				if !is_over {
					let names = family.members.values();
					self.left.extend(names.map(|it| it.name.clone()));
				}
				let exit = match by {
					EndedBy::Time => 124,
					EndedBy::Memory | EndedBy::Share => 137,
					_ => 143,
				};
				return Ok(Ended { exit, by: Some(by) });
			}
			// A short command is over sooner than the first look.
			thread::sleep(pause);
			pause = (pause * 2).min(LOOK);
		}
	}

	/// Ends what a command that is over left running. Only what put itself in
	/// the background, such as a compiler's cache, goes on, and is named; but
	/// nothing of a job that breaks something.
	fn end_rest(&mut self, family: &mut Family) {
		if family.members.is_empty() {
			return;
		}
		let spares = self.kind != JobKind::Break;
		family.end(true, spares);
		for member in family.members.values() {
			if !self.left.contains(&member.name) {
				self.left.push(member.name.clone());
			}
		}
	}

	/// Writes how far the job is, and gives why it has to end, if it has. A
	/// record that cannot be written ends no job.
	fn progress(
		&mut self,
		held: u64,
		process: Option<&str>,
	) -> Option<EndedBy> {
		let (id, share, expects) = (self.id, self.share, self.expects);
		let peak = signed(self.peak);
		let ran = i64::try_from(self.ran.as_millis()).unwrap_or(i64::MAX);
		// By these what is left of it is found, should the runner be gone.
		let process = process.map(|it| format!("{it} {}", self.mark));
		let write = self.store.write().ok()?;
		write
			.execute(
				"UPDATE jobs SET held = ?2, peak = ?3, ran_ms = ?4,
					process = COALESCE(process, ?5) WHERE id = ?1",
				params![id, signed(held), peak, ran, process],
			)
			.ok()?;
		let is_stopped: bool = write
			.query_row(
				"SELECT stop_asked_at IS NOT NULL FROM jobs WHERE id = ?1",
				[id],
				|row| row.get(0),
			)
			.ok()?;
		let together: i64 = write
			.query_row(
				"SELECT COALESCE(SUM(held), 0) FROM jobs
				 WHERE began_at IS NOT NULL AND ended_at IS NULL",
				[],
				|row| row.get(0),
			)
			.ok()?;
		// Whichever is furthest over what it expected; of two alike the one
		// that came last.
		let furthest: Option<i64> = write
			.query_row(
				"SELECT id FROM jobs
				 WHERE began_at IS NOT NULL AND ended_at IS NULL AND held > 0
				 ORDER BY held - expects DESC, id DESC LIMIT 1",
				[],
				|row| row.get(0),
			)
			.optional()
			.ok()?;
		write.commit().ok()?;
		if is_stopped {
			return Some(EndedBy::Person);
		}
		let is_over = u64::try_from(together).unwrap_or(0) > share;
		(is_over
			&& furthest == Some(id)
			&& (held > expects || held > share / 2))
			.then_some(EndedBy::Share)
	}

	/// Records that the job is over.
	fn close(
		&mut self,
		ended: Ended,
		ran_on: &RanOn,
		failed: &[String],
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
		write.execute(
			"UPDATE jobs SET ended_at = ?2, exit = ?3, ended_by = ?4, tree = ?5,
				commit_id = ?6, untracked = ?7, code = ?8, failed = ?9,
				log = ?10, held = 0, peak = ?11, ran_ms = ?12
			 WHERE id = ?1 AND ended_at IS NULL",
			params![
				self.id,
				now.0,
				ended.exit,
				ended.by.map(EndedBy::name),
				code.map(|it| &it.tree),
				code.and_then(|it| it.commit.as_ref()),
				code.map(|it| {
					serde_json::to_string(&it.untracked).unwrap_or_default()
				}),
				word,
				serde_json::to_string(failed).unwrap_or_default(),
				project::written(log),
				signed(self.peak),
				i64::try_from(self.ran.as_millis()).unwrap_or(i64::MAX)
			],
		)?;
		let job = crate::job::find(&write, self.id)?;
		let parts = job.subject.as_ref().map(Subject::parts);
		let parts = parts.unwrap_or((None, None));
		// These are what the person looks back on.
		if let Some(by) = ended.by {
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
		if let Some(why) = &job.why {
			let what = format!("{}: {why}", job.title());
			happened::note(&write, &job.project, parts, now, "broke", &what)?;
		}
		write.commit()?;
		Ok(())
	}

	/// Prints the result: one line, and the end of the log where it failed.
	fn tell(&self, ended: Ended, plan: &Plan, failed: &[String], log: &Path) {
		let has_passed = ended.exit == 0 && ended.by.is_none();
		// Whoever reads it may be gone.
		let mut out = io::stdout().lock();
		if !has_passed {
			let _ = writeln!(out, "{}", last_lines(log));
			for one in failed {
				let _ = writeln!(out, "failed: {one}");
			}
		}
		let how = match (ended.by, has_passed) {
			(Some(by), _) => by.words().to_owned(),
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
		let _ = writeln!(
			out,
			"foreman: {} of {} {how} · {} · at most {} · log {}{left}",
			plan.kind.title(),
			plan.subject,
			lasting(self.ran.as_secs()),
			each::size(self.peak),
			log.display()
		);
	}
}

impl Drop for Running {
	fn drop(&mut self) {
		if let Some((mut child, stdin)) = self.guard.take() {
			// Without anything to end, it ends itself.
			drop(stdin);
			let _ = child.wait();
		}
	}
}

/// The last lines of a log.
fn last_lines(log: &Path) -> String {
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
