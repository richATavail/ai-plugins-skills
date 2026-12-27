//! All that a job started: how much memory it holds, and ending it.
//!
//! A job's process begins a session of its own. Whatever it starts belongs to
//! that session, or descends from one that does. One that left both, as a
//! server does that puts itself in the background, is known by a mark in its
//! surroundings, where the system shows them. On Windows a job object holds
//! them all.
//!
//! A process is known by its number and the second it started in, since a
//! number is given anew.

use std::{
	collections::{BTreeMap, BTreeSet, HashSet},
	thread,
	time::{Duration, Instant},
};

use sysinfo::{
	Pid, Process, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, Signal,
	System, UpdateKind,
};

/// The variable that marks what belongs to a job.
pub const MARK: &str = "FOREMAN_JOB";

/// How long what is asked politely to end has for it.
const GRACE: Duration = Duration::from_secs(3);

/// How long ending the rest is tried.
const PERSISTENCE: Duration = Duration::from_secs(10);

/// The computer's processes; none can be told where the system does not say.
fn system() -> Option<System> {
	System::new().ok()
}

/// A process as the record names it: `4711:1798000000`.
fn name_of(process: &Process) -> String {
	format!("{}:{}", process.pid().as_u32(), process.start_time())
}

/// Whether a process still does anything. One that ended may still be listed
/// until whoever started it takes note.
fn is_live(process: &Process) -> bool {
	!matches!(
		process.status(),
		ProcessStatus::Zombie | ProcessStatus::Dead
	)
}

/// The name of this very process.
#[must_use]
pub fn own() -> Option<String> {
	let pid = Pid::from_u32(std::process::id());
	let mut system = system()?;
	system.refresh_processes_specifics(
		ProcessesToUpdate::Some(&[pid]),
		true,
		ProcessRefreshKind::nothing().without_tasks(),
	);
	system.process(pid).map(name_of)
}

/// Which of these processes are still there.
#[must_use]
pub fn alive(names: &[&str]) -> HashSet<String> {
	let pids: Vec<Pid> = names
		.iter()
		.filter_map(|name| name.split(':').next()?.parse().ok())
		.map(Pid::from_u32)
		.collect();
	if pids.is_empty() {
		return HashSet::new();
	}
	let Some(mut system) = system() else {
		// Taken for gone, a job at work would be ended.
		return names.iter().map(|&name| name.to_owned()).collect();
	};
	system.refresh_processes_specifics(
		ProcessesToUpdate::Some(&pids),
		true,
		ProcessRefreshKind::nothing().without_tasks(),
	);
	system
		.processes()
		.values()
		.filter(|process| is_live(process))
		.map(name_of)
		.filter(|name| names.contains(&name.as_str()))
		.collect()
}

/// The memory that this computer has, in bytes.
#[must_use]
pub fn memory() -> Option<u64> {
	let mut system = system()?;
	system.refresh_memory();
	Some(system.total_memory()).filter(|&total| total > 0)
}

/// One of a job's processes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
	/// The second it started in.
	start: u64,
	/// Whether it is in a session of its own, away from the job's.
	pub is_apart: bool,
	/// What it is called.
	pub name: String,
}

/// All that a job started.
#[derive(Debug)]
pub struct Family {
	/// The computer's processes, as last looked at.
	system: System,
	/// The process that the job is.
	root: u32,
	/// The second from which on its processes may have started.
	since: u64,
	/// The mark of this job.
	mark: String,
	/// Its processes that are there, by number.
	pub members: BTreeMap<u32, Member>,
	/// Those of others, by number and start, whose surroundings were looked at.
	others: BTreeSet<(u32, u64)>,
}

impl Family {
	/// Those that come of a process just started, or, where only the names of
	/// some are known, of these.
	#[must_use]
	pub fn of(root: u32, mark: &str, known: &[(u32, u64)]) -> Option<Self> {
		let now = std::time::SystemTime::now()
			.duration_since(std::time::UNIX_EPOCH)
			.map_or(0, |since| since.as_secs());
		let earliest = known.iter().map(|(_, start)| *start).min();
		let members = known.iter().map(|&(pid, start)| {
			let member = Member {
				start,
				is_apart: false,
				name: String::new(),
			};
			(pid, member)
		});
		Some(Self {
			members: members.collect(),
			system: system()?,
			root,
			since: earliest.unwrap_or_else(|| now.saturating_sub(2)),
			mark: format!("{MARK}={mark}"),
			others: BTreeSet::new(),
		})
	}

	/// Looks which are there now, and gives how much memory they hold, in
	/// bytes.
	pub fn look(&mut self) -> u64 {
		self.system.refresh_processes_specifics(
			ProcessesToUpdate::All,
			true,
			ProcessRefreshKind::nothing().with_memory().without_tasks(),
		);
		self.ask_strays();
		let all = self.system.processes();
		let mut members: BTreeMap<u32, Member> = BTreeMap::new();
		let is_job_s = |process: &Process, members: &BTreeMap<u32, Member>| {
			let (pid, start) = (process.pid().as_u32(), process.start_time());
			let was_known = self
				.members
				.get(&pid)
				.is_some_and(|member| member.start == start);
			let session = process.session_id().map(Pid::as_u32);
			let parent = process.parent().map(Pid::as_u32);
			was_known
				|| (start >= self.since
					&& (pid == self.root
						|| (cfg!(unix) && session == Some(self.root))
						|| parent.is_some_and(|it| members.contains_key(&it))
						|| process
							.environ()
							.iter()
							.any(|it| it.to_str() == Some(&self.mark))))
		};
		// A child may be listed before its parent.
		loop {
			let before = members.len();
			for process in all.values().filter(|it| is_live(it)) {
				let pid = process.pid().as_u32();
				if members.contains_key(&pid) || !is_job_s(process, &members) {
					continue;
				}
				let session = process.session_id().map(Pid::as_u32);
				let member = Member {
					start: process.start_time(),
					is_apart: session.is_some_and(|it| it != self.root),
					name: process.name().to_string_lossy().into_owned(),
				};
				members.insert(pid, member);
			}
			if members.len() == before {
				break;
			}
		}
		let held = members
			.keys()
			.filter_map(|pid| all.get(&Pid::from_u32(*pid)))
			.map(Process::memory)
			.fold(0, u64::saturating_add);
		self.members = members;
		held
	}

	/// Looks once into the surroundings of each new process that nobody known
	/// started, for the job's mark.
	fn ask_strays(&mut self) {
		let new: Vec<(Pid, u64)> = self
			.system
			.processes()
			.values()
			.filter(|it| it.start_time() >= self.since)
			.filter(|it| it.parent().is_none_or(|it| it.as_u32() <= 1))
			.map(|it| (it.pid(), it.start_time()))
			.filter(|(pid, start)| {
				!self.others.contains(&(pid.as_u32(), *start))
			})
			.collect();
		if new.is_empty() {
			return;
		}
		let pids: Vec<Pid> = new.iter().map(|(pid, _)| *pid).collect();
		self.system.refresh_processes_specifics(
			ProcessesToUpdate::Some(&pids),
			false,
			ProcessRefreshKind::nothing()
				.with_environ(UpdateKind::Always)
				.without_tasks(),
		);
		self.others
			.extend(new.into_iter().map(|(pid, start)| (pid.as_u32(), start)));
	}

	/// The name of the job's own process, while that is there.
	#[must_use]
	pub fn root_name(&self) -> Option<String> {
		let member = self.members.get(&self.root)?;
		Some(format!("{}:{}", self.root, member.start))
	}

	/// The names of those that are there, for the record.
	pub fn names(&self) -> impl Iterator<Item = (u32, u64)> {
		self.members
			.iter()
			.map(|(pid, member)| (*pid, member.start))
	}

	/// Sends all of them a signal, or those of the job's own session alone.
	fn signal(&self, signal: Signal, spares_apart: bool) {
		for (pid, member) in &self.members {
			if spares_apart && member.is_apart {
				continue;
			}
			let process = self.system.process(Pid::from_u32(*pid));
			let Some(process) =
				process.filter(|it| it.start_time() == member.start)
			else {
				continue;
			};
			// Windows knows only the one way.
			if process.kill_with(signal).is_none() {
				process.kill();
			}
		}
	}

	/// Ends all of them: with `is_polite` they are asked first, and have some
	/// seconds. Those in a session of their own are left with `spares_apart`.
	/// Says whether none is left.
	pub fn end(&mut self, is_polite: bool, spares_apart: bool) -> bool {
		let is_over = |family: &Self| {
			family
				.members
				.values()
				.all(|member| spares_apart && member.is_apart)
		};
		if is_polite {
			self.look();
			self.signal(Signal::Term, spares_apart);
			let until = Instant::now() + GRACE;
			while Instant::now() < until {
				self.look();
				if is_over(self) {
					return true;
				}
				thread::sleep(Duration::from_millis(50));
			}
		}
		let until = Instant::now() + PERSISTENCE;
		loop {
			// One may start another while it is ended, so it is done until
			// none is left.
			self.look();
			if is_over(self) {
				return true;
			}
			if Instant::now() >= until {
				return false;
			}
			self.signal(Signal::Kill, spares_apart);
			thread::sleep(Duration::from_millis(20));
		}
	}
}

/// Reads a process's name.
#[must_use]
pub fn read_name(name: &str) -> Option<(u32, u64)> {
	let (pid, start) = name.split_once(':')?;
	Some((pid.parse().ok()?, start.parse().ok()?))
}

/// Ends what is left of a job whose runner is gone, by its process and mark:
/// `4711:1798000000 <mark>`.
pub fn end_left(process: &str) {
	let mut words = process.split(' ');
	let name = words.next().and_then(read_name);
	let mark = words.next().unwrap_or_default();
	let Some((root, start)) = name else {
		return;
	};
	if let Some(mut family) = Family::of(root, mark, &[(root, start)]) {
		// As long as a session has processes its number is not given anew. So
		// where it now is another's, none is left in the job's.
		if family.is_anothers(start) {
			family.root = 0;
			family.members.clear();
		}
		family.end(false, false);
	}
}

impl Family {
	/// Whether the number of the job's own process is another's by now.
	fn is_anothers(&mut self, start: u64) -> bool {
		let root = Pid::from_u32(self.root);
		self.system.refresh_processes_specifics(
			ProcessesToUpdate::Some(&[root]),
			true,
			ProcessRefreshKind::nothing().without_tasks(),
		);
		let there = self.system.process(root);
		there.is_some_and(|process| process.start_time() != start)
	}
}
