//! What the computer is busy with, and whose it is: Claude's sessions, foreman's
//! jobs, and everything else.
//!
//! It goes over all projects, and so it is for the person alone: it is measured
//! while they look at it, is kept nowhere, and nothing that a session or an
//! agent gets is made of it.

use std::{
	cmp::Reverse,
	collections::{BTreeMap, HashMap},
	fs,
	path::Path,
	time::{Duration, Instant},
};

use serde::Deserialize;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::{
	job::Job,
	project,
	runner::processes::{self, Gauge, Used},
	text::line,
};

/// How many other programs are named.
const NAMED: usize = 5;

/// How many parents of a program are looked at.
const DEEP: usize = 64;

/// How many seconds a session may take from its start until it says so.
const SAID_WITHIN: u64 = 60;

/// Whose a program is.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Whose {
	/// A session of Claude Code, by the number of its process.
	Session(u32),
	/// A job of foreman's.
	Job(i64),
	/// Neither, by what it is called.
	Other(String),
	/// All that are not named.
	Rest,
}

/// A program that runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Program {
	/// The number of its process.
	pub(crate) pid: u32,
	/// When it started, in seconds since 1970.
	start: u64,
	/// The number and the start by which a job's record names it.
	mark: (u32, u64),
	/// Which started it.
	parent: Option<u32>,
	/// What it is called: the application's name, where it is a part of one.
	pub(crate) name: String,
	/// How much memory it holds, in bytes.
	pub(crate) memory: u64,
	/// How many thousandths of a core it uses.
	pub(crate) cores: u64,
	/// Whether the system tells of it: not always of another user's.
	is_told: bool,
}

/// A session that runs, as Claude Code says it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Running {
	/// The number of its process.
	pid: u32,
	/// The folder that it was started in.
	#[serde(default)]
	cwd: String,
	/// When it said so, in milliseconds since 1970.
	#[serde(default)]
	started_at: u64,
	/// What it is called.
	#[serde(default)]
	name: String,
	/// `busy` or `idle`.
	#[serde(default)]
	status: String,
}

/// What somebody's programs use together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Share {
	/// Whose they are.
	pub(crate) whose: Whose,
	/// The project; empty where there is none.
	pub(crate) project: String,
	/// What it is called.
	pub(crate) name: String,
	/// What it is at, `working`.
	pub(crate) state: String,
	/// How much memory they hold, in bytes.
	pub(crate) memory: u64,
	/// How many thousandths of a core they use.
	pub(crate) cores: u64,
	/// They, the largest first.
	pub(crate) programs: Vec<Program>,
}

/// What the computer is busy with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Load {
	/// How much of it is in use.
	pub(crate) used: Used,
	/// How many cores it has.
	pub(crate) cores: u64,
	/// Claude's sessions, foreman's jobs that run, and the other programs, each
	/// kind with the largest first.
	pub(crate) shares: Vec<Share>,
	/// Of how many programs the system does not tell.
	pub(crate) untold: usize,
	/// Whether the sessions were found by the name of the program alone, since
	/// Claude Code says nothing of them that is understood.
	pub(crate) lacks_names: bool,
}

impl Load {
	/// The shares of one kind.
	pub(crate) fn of(
		&self,
		is_it: impl Fn(&Whose) -> bool,
	) -> impl Iterator<Item = &Share> {
		self.shares.iter().filter(move |it| is_it(&it.whose))
	}
}

/// How long each program has had a core, in milliseconds, by its number and
/// start.
type Had = HashMap<(u32, u64), u64>;

/// Measures all programs again and again.
pub(crate) struct Scale {
	/// The system, as last looked at.
	system: System,
	/// How much of it is in use.
	gauge: Gauge,
	/// When that was, and how long each program had had a core by then.
	before: Option<(Instant, Had)>,
}

impl Scale {
	/// A new one; `None` where the system does not tell.
	pub(crate) fn new() -> Option<Self> {
		Some(Self {
			system: System::new().ok()?,
			gauge: Gauge::over(Duration::ZERO)?,
			before: None,
		})
	}

	/// Looks what is there now. How many cores a program uses is known from the
	/// second time on.
	pub(crate) fn look(&mut self, home: &Path, jobs: &[Job]) -> Load {
		self.system.refresh_processes_specifics(
			ProcessesToUpdate::All,
			true,
			ProcessRefreshKind::nothing()
				.with_memory()
				.with_cpu()
				.with_exe(UpdateKind::OnlyIfNotSet)
				.without_tasks(),
		);
		let used = self.gauge.look();
		let at = Instant::now();
		let mut had = Had::new();
		let before = self.before.take();
		let mut programs = Vec::new();
		for process in self.system.processes().values() {
			if !processes::is_live(process) {
				continue;
			}
			let mark = (process.pid().as_u32(), processes::start_of(process));
			let time = process.accumulated_cpu_time();
			had.insert(mark, time);
			let cores = before.as_ref().map_or(0, |(then, had)| {
				// One that is new had all its time since.
				let since = time.saturating_sub(*had.get(&mark).unwrap_or(&0));
				let span = (at - *then).as_millis();
				let span = u64::try_from(span).unwrap_or(u64::MAX).max(1);
				since.saturating_mul(1000) / span
			});
			let memory = processes::held_by(process);
			let name = process.name().to_string_lossy();
			programs.push(Program {
				pid: mark.0,
				start: process.start_time(),
				mark,
				parent: process.parent().map(Pid::as_u32),
				name: called(process.exe(), &name),
				memory,
				cores,
				is_told: memory > 0,
			});
		}
		self.before = Some((at, had));
		let mut sessions = sessions(home);
		let lacks_names = sessions.is_empty() && {
			sessions = self.by_name(&programs);
			!sessions.is_empty()
		};
		Load {
			used,
			cores: processes::cores(),
			untold: programs.iter().filter(|it| !it.is_told).count(),
			shares: shares(programs, &sessions, jobs),
			lacks_names,
		}
	}

	/// The sessions by the name of their program alone.
	fn by_name(&mut self, programs: &[Program]) -> Vec<Running> {
		let is_it =
			|it: &&Program| matches!(&*it.name, "claude" | "claude.exe");
		let pids: Vec<Pid> = programs
			.iter()
			.filter(is_it)
			.map(|it| Pid::from_u32(it.pid))
			.collect();
		if pids.is_empty() {
			return Vec::new();
		}
		self.system.refresh_processes_specifics(
			ProcessesToUpdate::Some(&pids),
			false,
			ProcessRefreshKind::nothing()
				.with_cwd(UpdateKind::OnlyIfNotSet)
				.without_tasks(),
		);
		let found = pids.iter().map(|&pid| {
			let folder = self.system.process(pid).and_then(|it| it.cwd());
			Running {
				pid: pid.as_u32(),
				cwd: folder
					.map(|it| it.to_string_lossy().into_owned())
					.unwrap_or_default(),
				started_at: u64::MAX,
				name: String::new(),
				status: String::new(),
			}
		});
		found.collect()
	}
}

/// What a program is called: on a Mac by the application that it is a part of,
/// as people know it.
fn called(file: Option<&Path>, name: &str) -> String {
	let app = file.and_then(|file| {
		file.components()
			.find_map(|part| part.as_os_str().to_str()?.strip_suffix(".app"))
	});
	line(app.unwrap_or(name))
}

/// The sessions that Claude Code says run. It keeps a file of each, which is not
/// documented: one that is not understood is passed over.
fn sessions(home: &Path) -> Vec<Running> {
	let folder = home.join(".claude/sessions");
	let files = fs::read_dir(folder).into_iter().flatten().flatten();
	files
		.map(|it| it.path())
		// Beside each is a key, which is never read.
		.filter(|it| it.extension().is_some_and(|it| it == "json"))
		.filter_map(|it| fs::read_to_string(it).ok())
		.filter_map(|text| serde_json::from_str(&text).ok())
		.collect()
}

/// The programs of a job, by the number and the start of each, as its record
/// has them: `<start of the computer> <mark> <root> <name> …`.
fn marks(job: &Job) -> impl Iterator<Item = (u32, u64)> {
	let told = job.process.as_deref().unwrap_or_default();
	told.split(' ').skip(3).filter_map(processes::read_name)
}

/// Whose each program is: that of the nearest session or job among those that
/// started it.
fn owners(
	programs: &[Program],
	sessions: &[Running],
	jobs: &[Job],
) -> HashMap<u32, Whose> {
	let mut own: HashMap<u32, Whose> = HashMap::new();
	let by_pid: HashMap<u32, &Program> =
		programs.iter().map(|it| (it.pid, it)).collect();
	for session in sessions {
		// A number is given anew; one that began after the session said that it
		// runs is another's.
		let until = (session.started_at / 1000).saturating_add(SAID_WITHIN);
		if by_pid.get(&session.pid).is_some_and(|it| it.start <= until) {
			own.insert(session.pid, Whose::Session(session.pid));
		}
	}
	for job in jobs {
		for mark in marks(job) {
			if by_pid.get(&mark.0).is_some_and(|it| it.mark == mark) {
				own.insert(mark.0, Whose::Job(job.id));
			}
		}
	}
	let find = |program: &Program| {
		let mut here = program;
		for _ in 0..DEEP {
			if let Some(whose) = own.get(&here.pid) {
				return Some(whose.clone());
			}
			let parent = by_pid.get(&here.parent?)?;
			// No program is older than the one that started it.
			if parent.start > here.start {
				return None;
			}
			here = parent;
		}
		None
	};
	programs
		.iter()
		.filter_map(|it| Some((it.pid, find(it)?)))
		.collect()
}

/// What each session, each job and each other program uses.
fn shares(
	programs: Vec<Program>,
	sessions: &[Running],
	jobs: &[Job],
) -> Vec<Share> {
	let owners = owners(&programs, sessions, jobs);
	let mut all: BTreeMap<Whose, Vec<Program>> = BTreeMap::new();
	for program in programs {
		let whose = owners
			.get(&program.pid)
			.cloned()
			.unwrap_or_else(|| Whose::Other(program.name.clone()));
		all.entry(whose).or_default().push(program);
	}
	// One that has just begun has no programs in the record yet.
	for job in jobs.iter().filter(|it| it.began_at.is_some()) {
		all.entry(Whose::Job(job.id)).or_default();
	}
	let share = |(whose, mut programs): (Whose, Vec<Program>)| {
		programs.sort_by_key(|it| Reverse(it.memory));
		let mut share = Share {
			project: String::new(),
			name: String::new(),
			state: String::new(),
			memory: programs.iter().map(|it| it.memory).sum(),
			cores: programs.iter().map(|it| it.cores).sum(),
			programs,
			whose,
		};
		match &share.whose {
			Whose::Session(pid) => {
				if let Some(of) = sessions.iter().find(|it| it.pid == *pid) {
					share.project = line(&project::name(&of.cwd));
					share.name = line(&of.name);
					share.state = match &*of.status {
						"busy" => "working".to_owned(),
						other => line(other),
					};
				}
			}
			Whose::Job(id) => {
				if let Some(of) = jobs.iter().find(|it| it.id == *id) {
					share.project = line(&project::name(&of.project));
					share.name = line(&of.title());
				}
			}
			Whose::Other(name) => share.name.clone_from(name),
			Whose::Rest => {}
		}
		share
	};
	let mut all: Vec<Share> = all.into_iter().map(share).collect();
	all.sort_by_key(|it| {
		let kind = match it.whose {
			Whose::Session(_) => 0,
			Whose::Job(_) => 1,
			Whose::Other(_) | Whose::Rest => 2,
		};
		(kind, Reverse(it.memory))
	});
	let others = all
		.iter()
		.position(|it| matches!(it.whose, Whose::Other(_)));
	let from = others.map_or(all.len(), |it| it + NAMED);
	if from + 1 < all.len() {
		let rest: Vec<Program> =
			all.drain(from..).flat_map(|it| it.programs).collect();
		all.push(share((Whose::Rest, rest)));
	}
	all
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A program that holds so much memory.
	fn program(
		(pid, start): (u32, u64),
		parent: u32,
		name: &str,
		memory: u64,
	) -> Program {
		Program {
			pid,
			start,
			mark: (pid, start),
			parent: Some(parent),
			name: name.into(),
			memory,
			cores: memory * 10,
			is_told: true,
		}
	}

	/// A session that said at that second that it runs.
	fn session(pid: u32, at: u64, cwd: &str) -> Running {
		Running {
			pid,
			cwd: cwd.into(),
			started_at: at * 1000,
			name: format!("chat {pid}"),
			status: "busy".into(),
		}
	}

	/// Each share as whose it is, its memory and how many programs it has.
	fn told(
		programs: Vec<Program>,
		sessions: &[Running],
	) -> Vec<(Whose, u64, usize)> {
		let shares = shares(programs, sessions, &[]);
		let told = shares.into_iter();
		told.map(|it| (it.whose, it.memory, it.programs.len()))
			.collect()
	}

	#[test]
	fn a_program_is_of_the_nearest_session_that_started_it() {
		let programs = vec![
			program((1, 0), 0, "launchd", 1),
			program((10, 100), 1, "claude", 5),
			program((11, 110), 10, "zsh", 2),
			program((12, 120), 11, "cargo", 3),
			// A session within the session.
			program((20, 130), 11, "claude", 7),
			program((21, 140), 20, "node", 1),
		];
		let sessions = [session(10, 101, "/a/one"), session(20, 131, "/a/two")];
		let all = shares(programs.clone(), &sessions, &[]);
		assert_eq!((&*all[0].project, all[0].memory), ("one", 10));
		assert_eq!(all[0].state, "working");
		assert_eq!((&*all[1].project, all[1].memory), ("two", 8));
		assert_eq!(all[0].programs.len(), 3);
		assert_eq!(
			told(programs, &sessions)[2..],
			[(Whose::Other("launchd".into()), 1, 1)]
		);
	}

	/// A number that was given anew leads to nobody's programs.
	#[test]
	fn a_number_given_anew_is_no_session() {
		let other = |name: &str| Whose::Other(name.into());
		let sessions = [session(10, 100, "/a/one")];
		// It began long after the session said that it runs.
		let programs = vec![program((10, 900), 1, "vim", 5)];
		assert_eq!(told(programs, &sessions), [(other("vim"), 5, 1)]);
		// The parent's number is that of a session now, which is younger.
		let programs = vec![
			program((10, 100), 1, "claude", 5),
			program((11, 50), 10, "server", 2),
		];
		assert_eq!(
			told(programs, &sessions),
			[(Whose::Session(10), 5, 1), (other("server"), 2, 1)]
		);
		// Two that started each other end the search.
		let programs =
			vec![program((30, 50), 31, "a", 2), program((31, 50), 30, "b", 1)];
		assert_eq!(told(programs, &[]).len(), 2);
	}

	#[test]
	fn what_is_not_named_is_summed_up() {
		let programs = |count: u32| -> Vec<Program> {
			let all = 1..=count;
			all.map(|it| program((it, 1), 0, &format!("p{it}"), it.into()))
				.collect()
		};
		let all = told(programs(8), &[]);
		assert_eq!(all.len(), 6);
		assert_eq!(all[0], (Whose::Other("p8".into()), 8, 1));
		assert_eq!(all[5], (Whose::Rest, 1 + 2 + 3, 3));
		// A single one is named as well.
		assert_eq!(told(programs(6), &[]).len(), 6);
		assert_eq!(told(programs(6), &[])[5].0, Whose::Other("p1".into()));
	}

	#[test]
	fn a_part_of_an_application_goes_by_its_name() {
		let file = "/Applications/My Tool.app/Contents/Helper.app/MacOS/Helper";
		assert_eq!(called(Some(Path::new(file)), "Helper"), "My Tool");
		assert_eq!(called(Some(Path::new("/bin/zsh")), "zsh"), "zsh");
		assert_eq!(called(None, "kernel\u{7}"), line("kernel\u{7}"));
	}

	#[test]
	fn files_of_another_form_are_passed_over_and_keys_not_read() {
		let home = tempfile::tempdir().expect("it is made");
		let folder = home.path().join(".claude/sessions");
		assert_eq!(sessions(home.path()), []);
		fs::create_dir_all(&folder).expect("it is made");
		for (name, text) in [
			("1.json", r#"{"pid": 1, "cwd": "/a", "new": [1]}"#),
			("2.json", r#"{"pid": "two"}"#),
			("3.json", "no JSON"),
			("4.key", r#"{"pid": 4}"#),
		] {
			fs::write(folder.join(name), text).expect("it is written");
		}
		let found = sessions(home.path());
		assert_eq!(found.len(), 1);
		assert_eq!((found[0].pid, &*found[0].cwd), (1, "/a"));
	}
}
