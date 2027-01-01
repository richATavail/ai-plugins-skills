//! A job on another computer. Here it is a job like any other, whose runner
//! starts nothing: it sends the code there, has the foreman there run the
//! command, and follows that until it is over. When the connection is cut, the
//! job there goes on, and is asked after until it answers again.

use std::{
	fs::{self, File},
	io::Write,
	path::{Path, PathBuf},
	process::Stdio,
	thread,
	time::{Duration, Instant},
};

use rusqlite::params;

use super::{Ended, Order, Plan, Running, Step, signed, wrap::Wrap};
use crate::{
	code::{self, Code},
	computer::{Computer, Line, Lost, SOON},
	git, handover,
	job::JobKind,
	job::{self, EndedBy, RanOn},
	moving_in, project,
	settings::Settings,
	store::Store,
	text::{Moment, plain},
	there::{self, Ask, Piece, Room, Stands, Start, is_within},
	trouble::{Result, Trouble, refused},
	watcher,
};

/// How long the code may take to be put into the folder there.
const PUT_WITHIN: Duration = Duration::from_secs(30 * 60);

/// How often it is asked how a job stands, first and later.
const PAUSES: (Duration, Duration) =
	(Duration::from_millis(500), Duration::from_secs(3));

/// The longest pause between two tries to reach it.
const MOST_PAUSE: Duration = Duration::from_secs(60);

/// How long a job that is about to begin tries to reach it.
const REACHED_WITHIN: Duration = Duration::from_secs(90);

/// For how long a job that was begun there is asked after while each answer is
/// that it cannot be told.
const REFUSED_FOR: Duration = Duration::from_secs(10 * 60);

/// For how long a job there goes on after whoever watched it is gone. That may
/// be since this computer shuts down, which ends the runner soon after, and
/// stops no job there.
const LEFT_FOR: Duration = Duration::from_secs(20);

/// The most that is brought back of one job, in bytes.
const MOST_BROUGHT: u64 = 1 << 30;

/// The most files that are.
const MOST_FILES: usize = 5000;

/// Where that goes which is brought back of a job.
#[must_use]
pub fn brought_at(home: &Path, id: i64) -> PathBuf {
	home.join(format!(".claude/foreman/logs/{id}-files"))
}

/// Refuses a path that leads out of the project.
///
/// # Errors
/// That one does.
pub(super) fn assert_within(paths: &[String]) -> Result<()> {
	match paths.iter().find(|it| !is_within(it.trim_end_matches('/'))) {
		Some(it) => refused(format!(
			"--bring takes a path from the project's folder on, such as \
			 target/report: not {}",
			crate::text::line(it)
		)),
		None => Ok(()),
	}
}

/// What came of a job there.
enum Came {
	/// It is over.
	Over(Box<Stands>),
	/// It was stopped before it began there.
	Never,
	/// This runner is to end, and the job there goes on: another runner asks
	/// after it.
	Left,
}

/// Notes what is known of a computer: what there is of it, or that it does not
/// answer, with why.
fn note(store: &mut Store, name: &str, is: std::result::Result<Room, &str>) {
	let now = Moment::now().0;
	let _ = store.wait(false);
	if let Ok(write) = store.write() {
		let _ = match is {
			Ok(room) => write.execute(
				"INSERT INTO computers (name, seen_at, memory, free, cores)
				 VALUES (?1, ?2, ?3, ?4, ?5)
				 ON CONFLICT (name) DO UPDATE SET seen_at = ?2, memory = ?3,
					free = ?4, cores = ?5, silent_since = NULL, why = NULL",
				params![
					name,
					now,
					signed(room.memory),
					signed(room.free),
					signed(room.cores)
				],
			),
			Err(why) => write.execute(
				"INSERT INTO computers (name, silent_since, why)
				 VALUES (?1, ?2, ?3)
				 ON CONFLICT (name) DO UPDATE SET why = ?3,
					silent_since = COALESCE(silent_since, ?2)",
				params![name, now, why],
			),
		};
		let _ = write.commit();
	}
	let _ = store.wait(true);
}

/// The commit without a past that has just this tree. It is the same each time,
/// and tells of nobody.
fn bare(folder: &Path, tree: &str) -> Result<String> {
	let mut command =
		git::command(folder, &["commit-tree", "-m", "foreman", tree]);
	for who in ["AUTHOR", "COMMITTER"] {
		command
			.env(format!("GIT_{who}_NAME"), "foreman")
			.env(format!("GIT_{who}_EMAIL"), "foreman@localhost")
			.env(format!("GIT_{who}_DATE"), "1000000000 +0000");
	}
	let said = git::printed("commit-tree", command.output())?;
	Ok(String::from_utf8_lossy(&said).trim().to_owned())
}

/// The name of the folder there that the code of a repository here goes to: one
/// for the project, or where the person set that, one for each of its
/// worktrees.
///
/// # Errors
/// That git did not say whose worktree it is.
fn folder_there(computer: &Computer, plan: &Plan) -> Result<String> {
	// A copy that a reviewer has is no worktree. It is there for one review, and
	// would leave a folder there each time.
	let is_own = computer.worktree_folders
		&& project::of(Path::new(&plan.folder))? == plan.project;
	Ok(if is_own {
		there::key_of(&plan.project, &plan.folder)
	} else {
		there::key(&plan.project)
	})
}

impl Running {
	/// Whether the job is to be stopped, and by whose word.
	fn is_to_stop(&mut self) -> Option<EndedBy> {
		let asked = |job: &job::Job| {
			job.stop_asked_at?;
			Some(job.ended_by.unwrap_or(EndedBy::Person))
		};
		let job = job::find(self.store.read(), self.id).ok()?;
		if let Some(by) = asked(&job) {
			return Some(by);
		}
		if watcher::is_gone(job.watcher.as_deref()) {
			let since = self.gone_since.get_or_insert_with(Instant::now);
			let is_wish = watcher::is_interrupted(job.watcher.as_deref())
				|| since.elapsed() > LEFT_FOR;
			if watcher::is_told() || !is_wish {
				return None;
			}
			// Kept, for a runner that comes after this one. Somebody may have
			// stopped it since it was read.
			let write = self.store.write().ok()?;
			let set = "UPDATE jobs SET stop_asked_at = ?2, ended_by = ?3
				WHERE id = ?1 AND ended_at IS NULL AND stop_asked_at IS NULL";
			let by = EndedBy::CutOff.name();
			write
				.execute(set, params![self.id, Moment::now().0, by])
				.ok()?;
			let job = job::find(&write, self.id).ok()?;
			write.commit().ok()?;
			return asked(&job).or(Some(EndedBy::CutOff));
		}
		None
	}

	/// Whether to go on with what comes before the job there begins.
	fn goes_on(&mut self) -> bool {
		!watcher::is_told() && self.is_to_stop().is_none()
	}

	/// Connects, trying for a while.
	fn reach(
		&mut self,
		computer: &Computer,
	) -> Result<std::result::Result<Line, EndedBy>> {
		let begun = Instant::now();
		let mut is_kept_up = false;
		loop {
			if let Some(by) = self.is_to_stop() {
				return Ok(Err(by));
			}
			if watcher::is_told() {
				return Ok(Err(EndedBy::CutOff));
			}
			let mut line = Line::open(computer)?;
			match line.hello(|| self.goes_on()) {
				Ok(hello) => {
					note(&mut self.store, &computer.name, Ok(hello.room));
					if !is_kept_up {
						is_kept_up = true;
						if moving_in::keep_up(&self.home, computer, &hello)? {
							continue;
						}
					}
					computer.assert_heeded(&hello)?;
					computer.assert_has_disk(hello.room)?;
					return Ok(Ok(line));
				}
				Err(Lost::No(why)) => {
					return refused(format!("{}: {why}", computer.name));
				}
				Err(Lost::Silent(why) | Lost::Later(why)) => {
					note(&mut self.store, &computer.name, Err(&why));
					if begun.elapsed() > REACHED_WITHIN {
						return refused(format!(
							"{} does not answer: {why}",
							computer.name
						));
					}
				}
			}
			thread::sleep(Duration::from_secs(2));
		}
	}

	/// Sends a commit there. Says whether it was sent, and not stopped.
	fn send(
		&mut self,
		computer: &Computer,
		folder: &Path,
		(project, commit): (&str, &str),
	) -> Result<bool> {
		let failed = |error| Trouble::File("git push".into(), error);
		let mut sending = computer
			.sending(folder, project, commit)
			.stdin(Stdio::null())
			.stdout(Stdio::null())
			.stderr(Stdio::piped())
			.spawn()
			.map_err(failed)?;
		let said = sending.stderr.take();
		let said = thread::spawn(move || {
			let mut text = Vec::new();
			let read = said
				.map(|mut it| std::io::Read::read_to_end(&mut it, &mut text));
			drop(read);
			String::from_utf8_lossy(&text).into_owned()
		});
		loop {
			if let Some(status) = sending.try_wait().map_err(failed)? {
				let said = said.join().unwrap_or_default();
				let said: Vec<&str> =
					said.lines().filter(|it| !it.starts_with("**")).collect();
				return if status.success() {
					Ok(true)
				} else {
					refused(format!(
						"the code could not be sent to {}: {}",
						computer.name,
						crate::text::line(&said.join("; "))
					))
				};
			}
			if !self.goes_on() {
				let _ = sending.kill();
				let _ = sending.wait();
				return Ok(false);
			}
			thread::sleep(Duration::from_millis(200));
		}
	}

	/// Runs the job there, and records what came of it.
	pub(super) fn go_afar(
		&mut self,
		computer: &Computer,
		(plan, order): (&Plan, &Order),
		here: &Path,
		mut file: File,
		log: &Path,
	) -> Result<i32> {
		let Ok(Code {
			tree,
			commit,
			untracked,
		}) = code::tree(here)
		else {
			return refused(format!(
				"this folder is in no repository of git's, by which its files \
				 are sent to {}",
				computer.name
			));
		};
		let code = Code {
			tree,
			commit,
			// They were not there.
			untracked: std::collections::BTreeMap::new(),
		};
		let is_over = |by| Ended {
			exit: 143,
			by: Some(by),
		};
		let mut line = match self.reach(computer)? {
			Ok(line) => line,
			Err(by) => {
				return self.end(is_over(by), &RanOn::None, plan, &[], log);
			}
		};
		let project = folder_there(computer, plan)?;
		let folder = git::text(here, &["rev-parse", "--show-prefix"])?;
		let folder = folder.trim_end_matches('/').to_owned();
		if !folder.is_empty() && !is_within(&folder) {
			return refused(format!(
				"no other computer may have a folder of the name {}: run it \
				 from the project's own",
				crate::text::line(&folder)
			));
		}
		let sent = bare(here, &code.tree)?;
		if !self.send(computer, here, (&project, &sent))? {
			let by = self.is_to_stop().unwrap_or(EndedBy::CutOff);
			return self.end(is_over(by), &RanOn::None, plan, &[], log);
		}
		let asked = Ask::Code {
			project: project.clone(),
			commit: sent.clone(),
		};
		let put: std::result::Result<String, Lost> =
			line.ask(&asked, PUT_WITHIN, || self.goes_on());
		let tree = match put {
			Ok(tree) => tree,
			Err(why) => {
				if let Some(by) = self.is_to_stop() {
					return self.end(is_over(by), &RanOn::None, plan, &[], log);
				}
				return refused(format!(
					"the code could not be put in place on {}: {}",
					computer.name,
					why.words()
				));
			}
		};
		if tree != code.tree {
			return refused(format!(
				"the files on {} are not those that were sent, so the result \
				 would count for no code",
				computer.name
			));
		}
		let head = format!(
			"foreman: on {}, with the files of {}\n",
			computer.name,
			&code.tree[..code.tree.len().min(8)]
		);
		let not_sent = there::not_sent(&untracked);
		let not_sent =
			not_sent.map_or_else(String::new, |it| format!("foreman: {it}\n"));
		let _ = writeln!(file, "{head}{not_sent}");
		let token = self.mark.clone();
		self.keep_token(&token, &code)?;
		let (command, each) = match &*plan.steps {
			[Step::Program(words)] => (words.clone(), Vec::new()),
			steps => (Vec::new(), steps.iter().map(Step::text).collect()),
		};
		let start = Start {
			token: token.clone(),
			project,
			commit: sent,
			folder,
			// An older foreman there needs some words.
			subject: plan
				.subject
				.as_ref()
				.map_or_else(|| "no piece".to_owned(), ToString::to_string),
			// An own step is known only here, and to an older foreman there not
			// even that there are any.
			kind: match plan.kind {
				JobKind::Step => JobKind::Build,
				kind => kind,
			}
			.name()
			.to_owned(),
			why: order.why.clone(),
			gb: self.most_bytes.map(|it| it >> 30).or(order.gb),
			cores: order.cores,
			minutes: plan.seconds.div_ceil(60),
			command,
			each,
			wrap: Wrap {
				run_in: computer.run_in.clone(),
				stop_with: computer.stop_with.clone(),
				is_low: computer.low_priority,
			},
		};
		let came = self.follow(
			computer,
			Some(line),
			(&token, Some(start)),
			&mut file,
		)?;
		self.came(computer, came, plan, code, log)
	}

	/// Brings back what was asked for of what the job left there, beside its
	/// log. What cannot be had is said in the result, which stays what it is.
	fn bring(&mut self, computer: &Computer, project: &str) {
		let asked = "SELECT bring FROM jobs WHERE id = ?1";
		let asked: Option<String> = self
			.store
			.read()
			.query_row(asked, [self.id], |row| row.get(0))
			.unwrap_or_default();
		let paths: Vec<String> = asked
			.and_then(|it| serde_json::from_str(&it).ok())
			.unwrap_or_default();
		let into = brought_at(&self.home, self.id);
		let mut left = (MOST_FILES, MOST_BROUGHT);
		for path in paths {
			let path = path.trim_end_matches('/');
			let name = crate::text::line(path);
			// The connection may be cut in the middle: then once more.
			let mut done = Err(String::new());
			let before = left;
			for _ in 0..3 {
				// What came of it before the cut comes again.
				left = before;
				done = Line::open(computer)
					.map_err(|why| why.to_string())
					.and_then(|mut line| {
						fetch(&mut line, (project, path), &into, &mut left)
					});
				if done.is_ok() || !self.goes_on() {
					break;
				}
				thread::sleep(Duration::from_secs(1));
			}
			self.brought.push(match done {
				Ok(()) => format!("{name} in {}", into.join(path).display()),
				Err(why) => format!("{name} was not brought: {why}"),
			});
		}
	}

	/// Keeps by what the job is known there, and which code it has, before it is
	/// begun: whatever happens here, it is found again.
	fn keep_token(&mut self, token: &str, code: &Code) -> Result<()> {
		let write = self.store.write()?;
		write.execute(
			"UPDATE jobs SET token = ?2, tree = ?3, commit_id = ?4
			 WHERE id = ?1",
			params![self.id, token, code.tree, code.commit],
		)?;
		write.commit()?;
		Ok(())
	}

	/// Asks how the job there stands until it is over, and writes what it prints
	/// into the log here. `start` is what begins it, where that is still to be
	/// done.
	fn follow(
		&mut self,
		computer: &Computer,
		mut line: Option<Line>,
		(token, mut start): (&str, Option<Start>),
		file: &mut File,
	) -> Result<Came> {
		let token = token.to_owned();
		let mut from = 0;
		let mut pause = PAUSES.0;
		let mut silent = Duration::from_secs(1);
		let mut is_told = false;
		let mut refused_since: Option<Instant> = None;
		loop {
			if watcher::is_told() {
				return Ok(Came::Left);
			}
			let stops = self.is_to_stop();
			let asked = self.ask_after(
				computer,
				&mut line,
				(&token, &mut start),
				(stops.is_some() && !is_told, from),
			);
			match asked {
				Ok(None) => return Ok(Came::Never),
				Ok(Some(it)) => {
					refused_since = None;
					is_told = stops.is_some();
					silent = Duration::from_secs(1);
					note(&mut self.store, &computer.name, Ok(it.room));
					if !it.is_known {
						return refused(format!(
							"{} does not know this job any more",
							computer.name
						));
					}
					let text = it.printed.replace("\r\n", "\n");
					let _ = file.write_all(plain(&text).as_bytes());
					let has_news = !it.printed.is_empty();
					from = it.at;
					self.take_in(&it);
					if it.is_over && !it.has_more {
						return Ok(Came::Over(Box::new(it)));
					}
					if it.has_more {
						continue;
					}
					pause = if has_news {
						PAUSES.0
					} else {
						(pause * 2).min(PAUSES.1)
					};
					self.rest(pause);
				}
				// It will not begin it.
				Err(Lost::No(why)) if start.is_some() && stops.is_none() => {
					return refused(format!("{}: {why}", computer.name));
				}
				Err(why) => {
					line = None;
					if matches!(why, Lost::Silent(_)) {
						refused_since = None;
					} else if refused_since
						.get_or_insert_with(Instant::now)
						.elapsed()
						> REFUSED_FOR
					{
						return refused(format!(
							"{} does not say how the job stands, which may \
							 still run there: {}",
							computer.name,
							why.words()
						));
					}
					let why = why.words().to_owned();
					note(&mut self.store, &computer.name, Err(&why));
					// The person may have given it up.
					let name = &computer.name;
					if !self.is_named(name) {
						return refused(format!(
							"{name} does not answer, and is not in your \
							 settings any more"
						));
					}
					self.rest(silent);
					silent = (silent * 2).min(MOST_PAUSE);
				}
			}
		}
	}

	/// Waits, but not when the job is to be stopped or this runner to end.
	fn rest(&mut self, most: Duration) {
		let was = self.is_to_stop().is_some();
		let begun = Instant::now();
		while begun.elapsed() < most
			&& !watcher::is_told()
			&& (was || self.is_to_stop().is_none())
		{
			let left = most.saturating_sub(begun.elapsed());
			thread::sleep(left.min(Duration::from_millis(250)));
		}
	}

	/// Whether the person still names this computer.
	fn is_named(&self, name: &str) -> bool {
		let job = job::find(self.store.read(), self.id);
		job.is_ok_and(|job| {
			let root = Path::new(&job.project).to_owned();
			let settings = Settings::of(&self.home, &root);
			settings.computers.iter().any(|it| it.name == *name)
		})
	}

	/// Says once what is to be said, and asks how the job stands. `None` where
	/// it is to be stopped and was never begun.
	fn ask_after(
		&mut self,
		computer: &Computer,
		line: &mut Option<Line>,
		(token, start): (&str, &mut Option<Start>),
		(is_to_stop, from): (bool, u64),
	) -> std::result::Result<Option<Stands>, Lost> {
		let on = || !watcher::is_told();
		if line.is_none() {
			let new = Line::open(computer)
				.map_err(|why| Lost::Silent(why.to_string()))?;
			line.insert(new).hello(on)?;
		}
		let Some(open) = line else {
			return Err(Lost::Silent("it does not answer".into()));
		};
		let look = Ask::Look {
			token: token.to_owned(),
			from,
		};
		if let Some(given) = start.as_ref() {
			if is_to_stop {
				// It may have been begun by an answer that never came.
				let it: Stands = open.ask(&look, SOON, on)?;
				if !it.is_known {
					return Ok(None);
				}
			} else {
				let asked = Ask::Start(Box::new(given.clone()));
				open.ask::<()>(&asked, SOON * 2, on)?;
			}
			*start = None;
			self.is_begun_there = true;
		}
		if is_to_stop {
			let token = token.to_owned();
			open.ask::<()>(&Ask::Stop { token }, SOON, on)?;
		}
		open.ask(&look, SOON, on).map(Some)
	}

	/// Takes over how much the job there holds and how far it is.
	fn take_in(&mut self, it: &Stands) {
		self.peak = self.peak.max(it.peak);
		self.cpu_ms = it.cpu_ms;
		self.ran = Duration::from_millis(it.ran_ms);
		let _ = self.store.wait(false);
		if let Ok(write) = self.store.write() {
			let _ = write.execute(
				"UPDATE jobs SET held = ?2, peak = ?3, ran_ms = ?4, steps = ?5,
					steps_done = ?6 WHERE id = ?1",
				params![
					self.id,
					signed(it.held),
					signed(self.peak),
					signed(it.ran_ms),
					signed(it.steps.max(1)),
					signed(it.steps_done)
				],
			);
			let _ = write.commit();
		}
		let _ = self.store.wait(true);
	}

	/// Records what came of the job there, and gives its exit code.
	fn came(
		&mut self,
		computer: &Computer,
		came: Came,
		plan: &Plan,
		code: Code,
		log: &Path,
	) -> Result<i32> {
		let stops = self.is_to_stop();
		match came {
			Came::Left => Ok(143),
			Came::Never => {
				let by = Some(stops.unwrap_or(EndedBy::CutOff));
				let ended = Ended { exit: 143, by };
				self.end(ended, &RanOn::None, plan, &[], log)
			}
			Came::Over(it) => {
				let by = it.ended_by.as_deref().and_then(EndedBy::named);
				// Whoever stopped it did so here.
				let by = match by {
					Some(EndedBy::Session | EndedBy::Person) => stops.or(by),
					by => by,
				};
				let ran_on = if it.has_changed {
					RanOn::Changed
				} else {
					RanOn::Known(code)
				};
				self.elsewhere = Some(computer.name.clone());
				// What it says, for the settings may be others by now.
				let project = if it.code.is_empty() {
					there::key(&plan.project)
				} else {
					it.code
				};
				self.bring(computer, &project);
				let failed: Vec<String> =
					it.failed.iter().map(|it| crate::text::line(it)).collect();
				let exit = it.exit.unwrap_or(143);
				self.end(Ended { exit, by }, &ran_on, plan, &failed, log)
			}
		}
	}

	/// Records that the job is over.
	fn end(
		&mut self,
		ended: Ended,
		ran_on: &RanOn,
		plan: &Plan,
		failed: &[String],
		log: &Path,
	) -> Result<i32> {
		let said = self.words((ended, ran_on), plan, failed, log);
		self.close(ended, ran_on, (failed, &said), log)?;
		Ok(ended.exit)
	}
}

/// Writes a file or a folder from there into a folder here. What comes is data:
/// a name that leads elsewhere is refused, and nothing gets the right to run.
fn fetch(
	line: &mut Line,
	(project, path): (&str, &str),
	into: &Path,
	left: &mut (usize, u64),
) -> std::result::Result<(), String> {
	use base64::Engine;
	let failed = |why: std::io::Error| why.to_string();
	let to = into.join(path);
	let mut file: Option<File> = None;
	let mut from = 0;
	loop {
		let asked = Ask::File {
			project: project.to_owned(),
			path: path.to_owned(),
			from,
		};
		let on = || !watcher::is_told();
		let it: Piece = line
			.ask(&asked, SOON, on)
			.map_err(|it| it.words().to_owned())?;
		match it {
			Piece::Folder(names) => {
				for name in names {
					let is_one = is_within(&name) && !name.contains('/');
					if !is_one {
						return Err("a name in it cannot be used here".into());
					}
					let path = format!("{path}/{name}");
					fetch(line, (project, &path), into, left)?;
				}
				return Ok(());
			}
			Piece::Bytes(bytes, has_more) => {
				let bytes = base64::engine::general_purpose::STANDARD
					.decode(bytes)
					.map_err(|_| "its answer is not understood".to_owned())?;
				let count = bytes.len() as u64;
				if file.is_none() {
					left.0 = left.0.saturating_sub(1);
				}
				if left.0 == 0 || count > left.1 {
					return Err("it is more than 1 GB or 5000 files".into());
				}
				left.1 -= count;
				from += count;
				if file.is_none() {
					let folder = to.parent().unwrap_or(into);
					fs::create_dir_all(folder).map_err(failed)?;
					file = Some(File::create(&to).map_err(failed)?);
				}
				if let Some(file) = &mut file {
					file.write_all(&bytes).map_err(failed)?;
				}
				if !has_more {
					return Ok(());
				}
				if count == 0 {
					return Err("it ended too early".into());
				}
			}
		}
	}
}

/// That a job is for a computer which the person names no more, so that nobody
/// knows how to reach it.
pub(super) fn not_named(host: &str) -> Trouble {
	Trouble::Refused(format!(
		"{} is not in your settings any more",
		crate::text::line(host)
	))
}

/// Takes over a job on another computer whose runner here is gone, as after
/// this computer was started again: it went on there. Several may try, and one
/// has it.
///
/// # Errors
/// That it could not be taken over, or was not known there any more.
pub fn take_up(home: &Path, id: i64) -> Result<i32> {
	let mut store = Store::open(&crate::ask::record(home))?;
	watcher::heed();
	let job = job::find(store.read(), id)?;
	// Another one of those that try has it already.
	if let Some(it) = job.runner.as_deref()
		&& super::processes::alive(&[it]).contains(it)
	{
		return Ok(0);
	}
	let Some(runner) = super::processes::own() else {
		return refused("this system does not tell of its processes");
	};
	// Whoever watched it ended with the runner, as when this computer is started
	// again: that stops nothing, and who coordinates is told of the result.
	let is_left = watcher::is_gone(job.watcher.as_deref());
	let write = store.write()?;
	let count = write.execute(
		"UPDATE jobs SET runner = ?2 WHERE id = ?1 AND runner IS ?3
			AND began_at IS NOT NULL AND ended_at IS NULL
			AND token IS NOT NULL",
		params![id, runner, job.runner],
	)?;
	if count > 0 && is_left && job.stop_asked_at.is_none() {
		handover::keep(&write, &job, None, Moment::now())?;
		write.execute("UPDATE jobs SET watcher = NULL WHERE id = ?1", [id])?;
	}
	let token: Option<String> = write.query_row(
		"SELECT token FROM jobs WHERE id = ?1",
		[id],
		|row| row.get(0),
	)?;
	let (tree, commit): (Option<String>, Option<String>) = write.query_row(
		"SELECT tree, commit_id FROM jobs WHERE id = ?1",
		[id],
		|row| Ok((row.get(0)?, row.get(1)?)),
	)?;
	write.commit()?;
	let (Some(token), 1..) = (token, count) else {
		return Ok(0);
	};
	let settings = Settings::of(home, Path::new(&job.project));
	let mut computers = settings.computers.iter();
	let computer = computers.find(|it| it.name == job.host).cloned();
	let log = home.join(format!(".claude/foreman/logs/{id}.log"));
	let count = usize::try_from(job.steps.max(1)).unwrap_or(1);
	let plan = Plan {
		project: job.project.clone(),
		subject: job.subject.clone(),
		kind: job.kind,
		part: job.part.clone(),
		// Only how many they are is of use now.
		steps: vec![Step::Line(job.command.clone()); count],
		command: job.command.clone(),
		folder: job.folder.clone(),
		settings,
		seconds: job.most_seconds,
	};
	let mut running = Running::afar(home, store, &job, token.clone());
	let code = Code {
		tree: tree.unwrap_or_default(),
		commit,
		untracked: std::collections::BTreeMap::new(),
	};
	let computer = computer.ok_or_else(|| not_named(&job.host));
	let done = computer.and_then(|computer| {
		// All that it printed is there still, and comes once more.
		let mut file = File::create(&log)
			.map_err(|error| Trouble::File(log.display().to_string(), error))?;
		let came =
			running.follow(&computer, None, (&token, None), &mut file)?;
		running.came(&computer, came, &plan, code, &log)
	});
	if let Err(why) = &done {
		let said = format!("foreman: what came of the job is not known: {why}");
		running.close(
			Ended {
				exit: 1,
				by: Some(EndedBy::CutOff),
			},
			&RanOn::None,
			(&[], &said),
			&log,
		)?;
	}
	done
}

impl Running {
	/// One that only follows a job on another computer; the tests have it
	/// stand for others too.
	pub(super) fn afar(
		home: &Path,
		store: Store,
		job: &job::Job,
		mark: String,
	) -> Self {
		Self {
			store,
			home: home.to_owned(),
			id: job.id,
			mark,
			kind: job.kind,
			is_elsewhere: true,
			is_begun_there: true,
			gone_since: None,
			elsewhere: None,
			brought: Vec::new(),
			expects: job.expects,
			most_bytes: job.most_bytes,
			most: Duration::from_secs(job.most_seconds),
			share: 0,
			left_to: Vec::new(),
			is_unsettled: false,
			peak: job.peak,
			cpu_before: 0,
			cpu_ms: 0,
			ran: Duration::ZERO,
			spared: Vec::new(),
			left: Vec::new(),
			most_held: None,
			guard: None,
			ordered: Wrap::default(),
			wrap: Wrap::default(),
			reckoned: (0, 0),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::{
		super::tests::{at_work, runner, sql},
		*,
	};

	/// Whoever watched a job is gone just as the person stops it. This runner
	/// saw the one before the other was written, and must not write over it.
	#[test]
	fn a_stop_that_came_just_before_is_kept() {
		for (by, reason) in
			[("NULL", EndedBy::Person), ("'session'", EndedBy::Session)]
		{
			let held = tempfile::tempdir().expect("a folder is made");
			let path = held.path().join("x.db");
			let mut store = at_work(&path, &[(1, "build", 1, 1)]);
			// Told by ctrl-c, so that it need not wait first.
			sql(&mut store, "UPDATE jobs SET watcher = 'interrupted'");
			let mut running = runner(&path, 1);
			let write = store.write().expect("it is held");
			let told = thread::scope(|scope| {
				let asks = scope.spawn(|| running.is_to_stop());
				// Until it has read, and waits for the lock.
				thread::sleep(Duration::from_millis(300));
				let set = format!(
					"UPDATE jobs SET stop_asked_at = 7, ended_by = {by}"
				);
				write.execute(&set, []).expect("it is there");
				write.commit().expect("it is kept");
				asks.join().expect("it asks")
			});
			assert_eq!(told, Some(reason));
			assert_eq!(running.is_to_stop(), Some(reason), "it is kept");
			let job = job::find(store.read(), 1).expect("it is there");
			assert_eq!(job.stop_asked_at, Some(Moment(7)));
		}
	}

	/// Without a stop the job ends since nobody watches it, and it says so.
	#[test]
	fn a_job_that_nobody_watches_any_more_is_cut_off() {
		let held = tempfile::tempdir().expect("a folder is made");
		let path = held.path().join("x.db");
		let mut store = at_work(&path, &[(1, "build", 1, 1)]);
		sql(&mut store, "UPDATE jobs SET watcher = 'interrupted'");
		let mut running = runner(&path, 1);
		assert_eq!(running.is_to_stop(), Some(EndedBy::CutOff));
		let job = job::find(store.read(), 1).expect("it is there");
		assert!(job.stop_asked_at.is_some(), "for a runner after this one");
		assert_eq!(job.ended_by, Some(EndedBy::CutOff));
	}

	/// The person may stop a job whose runner gave it up before, since nobody
	/// watched it. Then it is theirs, whoever finds it over.
	#[test]
	fn the_person_s_stop_goes_before_that_nobody_watched() {
		let held = tempfile::tempdir().expect("a folder is made");
		let path = held.path().join("x.db");
		let mut store = at_work(&path, &[(1, "build", 1, 1)]);
		sql(&mut store, "UPDATE jobs SET watcher = 'interrupted'");
		let mut running = runner(&path, 1);
		assert_eq!(running.is_to_stop(), Some(EndedBy::CutOff));
		let write = store.write().expect("it is written");
		crate::stop::by_person(&write, 1, Moment::now()).expect("it is asked");
		write.commit().expect("it is kept");
		assert_eq!(running.is_to_stop(), Some(EndedBy::Person));
		let ended = Ended {
			exit: 1,
			by: Some(EndedBy::CutOff),
		};
		let log = held.path().join("1.log");
		running
			.close(ended, &RanOn::None, (&[], "said"), &log)
			.expect("it is kept");
		let job = job::find(store.read(), 1).expect("it is there");
		assert_eq!(job.ended_by, Some(EndedBy::Person));
	}

	/// Whoever ordered a job reads the reason that the record has, or an agent
	/// might run again what the person stopped. So does the line on the
	/// one of several commands that was at work. What the runner knows is said as
	/// it is.
	#[test]
	fn the_line_on_a_job_names_the_reason_of_the_record() {
		use EndedBy::{CutOff, Person, Session, Time};
		for (set, by, kept) in [
			("held = 1", CutOff, CutOff),
			("stop_asked_at = 7", CutOff, Person),
			("stop_asked_at = 7, ended_by = 'person'", CutOff, Person),
			("stop_asked_at = 7, ended_by = 'session'", CutOff, Session),
			("stop_asked_at = 7, ended_by = 'person'", Time, Time),
		] {
			let held = tempfile::tempdir().expect("a folder is made");
			let path = held.path().join("x.db");
			let mut store = at_work(&path, &[(1, "build", 1, 1)]);
			sql(&mut store, &format!("UPDATE jobs SET {set}"));
			let plan = Plan {
				project: "p".into(),
				subject: Some(crate::piece::Subject::Wave("w".into())),
				kind: job::JobKind::Build,
				part: None,
				steps: Vec::new(),
				command: "x".into(),
				folder: "/".into(),
				settings: Settings::default(),
				seconds: 1,
			};
			let ended = Ended {
				exit: 143,
				by: Some(by),
			};
			let log = held.path().join("1.log");
			let mut running = runner(&path, 1);
			assert_eq!(running.how(ended), kept.words(), "of several: {set}");
			running
				.end(ended, &RanOn::None, &plan, &[], &log)
				.expect("it is kept");
			let job = job::find(store.read(), 1).expect("it is there");
			assert_eq!(job.ended_by, Some(kept), "{set}");
			let asked = "SELECT said FROM jobs WHERE id = 1";
			let said: String = store
				.read()
				.query_row(asked, [], |row| row.get(0))
				.expect("it is said");
			assert!(said.contains(kept.words()), "{set}: {said}");
		}
	}
}
