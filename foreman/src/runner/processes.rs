//! All that a job started: how much memory it holds, and ending it.
//!
//! A job's process begins a session of its own. Whatever it starts belongs to
//! that session, or descends from one that does. One that left both, as a
//! server does that puts itself in the background, is known by a mark in its
//! surroundings, where the system shows them. On Windows a job object holds
//! them all.
//!
//! A process is known by its number and when it started, since a number is
//! given anew.

use std::{
	collections::{BTreeMap, BTreeSet, HashSet, VecDeque},
	path::Path,
	process::{Command, Stdio},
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

/// The most of a job's processes that are named in the record.
const NAMED: usize = 200;

/// The computer's processes; none can be told where the system does not say.
fn system() -> Option<System> {
	System::new().ok()
}

/// When a process started. Linux counts from the start of the computer; the
/// time of day made of that shifts as the clock is set right.
#[cfg(target_os = "linux")]
pub(crate) fn start_of(process: &Process) -> u64 {
	let path = format!("/proc/{}/stat", process.pid().as_u32());
	let told = std::fs::read_to_string(path).unwrap_or_default();
	// The name before may have spaces and parentheses in it.
	let after = told.rsplit_once(')').map_or("", |(_, after)| after);
	let ticks = after.split_whitespace().nth(19);
	ticks.and_then(|it| it.parse().ok()).unwrap_or(0)
}

/// When a process started, in seconds since 1970.
#[cfg(not(target_os = "linux"))]
pub(crate) fn start_of(process: &Process) -> u64 {
	process.start_time()
}

/// How much memory a process holds: on Linux with what was written out to disk.
#[cfg(target_os = "linux")]
pub(crate) fn held_by(process: &Process) -> u64 {
	let path = format!("/proc/{}/status", process.pid().as_u32());
	let told = std::fs::read_to_string(path).unwrap_or_default();
	let swapped = told.lines().find_map(|line| {
		let kilobytes = line.strip_prefix("VmSwap:")?.split_whitespace();
		kilobytes.into_iter().next()?.parse::<u64>().ok()
	});
	process.memory() + swapped.unwrap_or(0) * 1024
}

/// How much memory a process holds: on a Mac with what was compressed or
/// written out to disk, as the Activity Monitor counts it. Of a process that
/// the system does not tell this of, what it has in RAM.
#[cfg(target_os = "macos")]
pub(crate) fn held_by(process: &Process) -> u64 {
	use libproc::pid_rusage::{RUsageInfoV2, pidrusage};

	i32::try_from(process.pid().as_u32())
		.ok()
		.and_then(|pid| pidrusage::<RUsageInfoV2>(pid).ok())
		.map_or_else(|| process.memory(), |used| used.ri_phys_footprint)
}

/// How much memory a process holds: on Windows all that it claimed for itself,
/// in RAM or not, which is what sysinfo calls virtual there.
#[cfg(windows)]
pub(crate) fn held_by(process: &Process) -> u64 {
	process.memory().max(process.virtual_memory())
}

/// How much memory a process holds.
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub(crate) fn held_by(process: &Process) -> u64 {
	process.memory()
}

/// What tells this start of the computer from every other.
#[must_use]
pub fn boot() -> String {
	#[cfg(target_os = "linux")]
	if let Ok(id) = std::fs::read_to_string("/proc/sys/kernel/random/boot_id") {
		return id.trim().to_owned();
	}
	System::boot_time().map_or_else(|_| "?".into(), |at| at.to_string())
}

/// Whether it is still the same start of the computer. Where it is told by the
/// clock, that may have been set right a little since.
fn is_same_boot(name: &str) -> bool {
	let now = boot();
	let near = || {
		let (one, other) = (name.parse::<u64>(), now.parse::<u64>());
		matches!((one, other), (Ok(one), Ok(other)) if one.abs_diff(other) < 60)
	};
	name == now || near()
}

/// A process as the record names it: `4711:1798000000`.
fn name_of(process: &Process) -> String {
	format!("{}:{}", process.pid().as_u32(), start_of(process))
}

/// Whether a process still does anything. One that ended may still be listed
/// until whoever started it takes note.
pub(crate) fn is_live(process: &Process) -> bool {
	!matches!(
		process.status(),
		ProcessStatus::Zombie | ProcessStatus::Dead
	)
}

/// How often a system is asked again that does not tell of a process, though it
/// is there.
const ASKED: usize = 10;

/// How long to wait before that.
const ASKED_AFTER: Duration = Duration::from_millis(50);

/// Whether there is a process of this number, by whether it could be sent a
/// signal. A busy macOS says so when it tells no more of it at first; and of
/// one that ended, until whoever started it takes note.
#[cfg(unix)]
fn exists(pid: u32) -> bool {
	let pid = i32::try_from(pid)
		.ok()
		.and_then(rustix::process::Pid::from_raw);
	pid.is_some_and(|pid| {
		!matches!(
			rustix::process::test_kill_process(pid),
			Err(rustix::io::Errno::SRCH)
		)
	})
}

/// The same on Windows, which tells of all that are there.
#[cfg(windows)]
const fn exists(_: u32) -> bool {
	false
}

/// Looks at these processes, for a while again where the system does not tell of
/// one that is there. What it does not tell of then has ended.
fn look_at(system: &mut System, pids: &[Pid]) {
	for turn in 0..ASKED {
		if turn > 0 {
			std::thread::sleep(ASKED_AFTER);
		}
		system.refresh_processes_specifics(
			ProcessesToUpdate::Some(pids),
			true,
			ProcessRefreshKind::nothing().without_tasks(),
		);
		let is_untold = |pid: &&Pid| {
			system.process(**pid).is_none() && exists(pid.as_u32())
		};
		if !pids.iter().any(|pid| is_untold(&pid)) {
			break;
		}
	}
}

/// The name of a process that is there.
#[must_use]
pub fn name(pid: u32) -> Option<String> {
	let pid = Pid::from_u32(pid);
	let mut system = system()?;
	look_at(&mut system, &[pid]);
	system.process(pid).map(name_of)
}

/// When a process that is there started, in seconds since 1970.
#[must_use]
pub fn started(pid: u32) -> Option<u64> {
	let pid = Pid::from_u32(pid);
	let mut system = system()?;
	look_at(&mut system, &[pid]);
	let process = system.process(pid).filter(|it| is_live(it))?;
	Some(process.start_time())
}

/// The programs that work in a folder or beneath it, `zsh (812)`: as far as the
/// system tells, which it does of the person's own.
#[must_use]
pub fn within(folder: &Path) -> Vec<String> {
	let Some(mut system) = system() else {
		return Vec::new();
	};
	system.refresh_processes_specifics(
		ProcessesToUpdate::All,
		true,
		ProcessRefreshKind::nothing()
			.without_tasks()
			.with_cwd(UpdateKind::Always),
	);
	let mut found: Vec<(u32, String)> = system
		.processes()
		.values()
		.filter(|it| is_live(it))
		.filter(|it| it.cwd().is_some_and(|at| at.starts_with(folder)))
		.map(|it| {
			let name = crate::text::line(&it.name().to_string_lossy());
			(it.pid().as_u32(), name)
		})
		.collect();
	found.sort_unstable();
	let named = found.into_iter();
	named.map(|(pid, name)| format!("{name} ({pid})")).collect()
}

/// The name of this very process, with the start of the computer it is of.
#[must_use]
pub fn own() -> Option<String> {
	Some(format!("{} {}", name(std::process::id())?, boot()))
}

/// Which of these runners are still there, each as [`own`] named itself.
#[must_use]
pub fn alive(names: &[&str]) -> HashSet<String> {
	let of_now: Vec<(&str, &str)> = names
		.iter()
		.filter_map(|&whole| {
			let (name, boot) = whole.split_once(' ')?;
			is_same_boot(boot).then_some((whole, name))
		})
		.collect();
	let pids: Vec<Pid> = of_now
		.iter()
		.filter_map(|(_, name)| read_name(name))
		.map(|(pid, _)| Pid::from_u32(pid))
		.collect();
	if pids.is_empty() {
		return HashSet::new();
	}
	let Some(mut system) = system() else {
		// Taken for gone, a job at work would be ended.
		return names.iter().map(|&name| name.to_owned()).collect();
	};
	// Taken for gone, one that is there would have its job ended.
	look_at(&mut system, &pids);
	let there: HashSet<String> = system
		.processes()
		.values()
		.filter(|process| is_live(process))
		.map(name_of)
		.collect();
	of_now
		.into_iter()
		.filter(|(_, name)| there.contains(*name))
		.map(|(whole, _)| whole.to_owned())
		.collect()
}

/// How many cores this computer has.
#[must_use]
pub fn cores() -> u64 {
	let count = std::thread::available_parallelism();
	count.map_or(1, |it| u64::try_from(it.get()).unwrap_or(1))
}

/// The memory that this computer has, in bytes.
#[must_use]
pub fn memory() -> Option<u64> {
	let mut system = system()?;
	system.refresh_memory();
	Some(system.total_memory()).filter(|&total| total > 0)
}

/// How much memory no program holds, in bytes: with what only keeps files at
/// hand, which the system gives up for a program. sysinfo's own number has on a
/// Mac also what programs use at this moment.
#[cfg(target_os = "macos")]
fn free(system: &System) -> u64 {
	system.total_memory().saturating_sub(system.used_memory())
}

/// How much memory no program holds, in bytes: with what only keeps files at
/// hand, which the system gives up for a program.
#[cfg(not(target_os = "macos"))]
fn free(system: &System) -> u64 {
	system.available_memory()
}

/// How much of so much memory is to stay free, or all of the computer suffers.
#[must_use]
pub const fn reserve(total: u64) -> u64 {
	total / 12
}

/// How long macOS has to warn that memory is short before a job is ended for
/// it: a small Mac warns now and then for a moment, and copes. As long nobody
/// else is ended after one was, since every runner waits for itself and the
/// system needs a while to see what became free.
pub const WARNED: Duration = Duration::from_secs(10);

/// Since when macOS warns that memory is short.
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Default)]
struct Warning(Option<Instant>);

#[cfg(any(target_os = "macos", test))]
impl Warning {
	/// Whether memory is so short now that a job has to end, by what macOS
	/// calls it: 1 is as usual, 2 a warning, and 4 that it is critical, which
	/// is not waited out.
	fn is_low(&mut self, level: i32, now: Instant) -> bool {
		if level < 2 {
			self.0 = None;
			return false;
		}
		let since = *self.0.get_or_insert(now);
		level >= 4 || now.duration_since(since) >= WARNED
	}
}

/// What macOS says of how short memory is; `None` where it does not.
#[cfg(target_os = "macos")]
fn level() -> Option<i32> {
	use sysctl::{Ctl, CtlValue, Sysctl};

	let told = Ctl::new("kern.memorystatus_vm_pressure_level").ok()?;
	match told.value().ok()? {
		CtlValue::Int(level) => Some(level),
		CtlValue::U32(level) => i32::try_from(level).ok(),
		_ => None,
	}
}

/// Over how long the use of the cores is averaged, so that a short peak holds
/// nobody up.
const AVERAGED: Duration = Duration::from_secs(15);

/// How much of the computer is in use, by whatever.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Used {
	/// All the memory there is, in bytes.
	pub total: u64,
	/// How much of it is free, in bytes.
	pub free: u64,
	/// How many thousandths of a core are in use; `None` until that was measured
	/// over some time.
	pub cores: Option<u64>,
}

/// Measures how much of the computer is in use.
#[derive(Debug)]
pub struct Gauge {
	/// The system, as last looked at.
	system: System,
	/// When that was.
	at: Instant,
	/// Over how long the use of the cores is averaged.
	averaged: Duration,
	/// For how long how many thousandths of a core were in use, the last first.
	seen: VecDeque<(Duration, u64)>,
}

impl Gauge {
	/// One that begins to measure, for a job that may have to wait.
	#[must_use]
	pub fn new() -> Option<Self> {
		Self::over(AVERAGED)
	}

	/// One that averages the use of the cores over so long, and at least over the
	/// time between two looks; `None` where the system does not tell.
	#[must_use]
	pub fn over(averaged: Duration) -> Option<Self> {
		let mut system = system()?;
		system.refresh_cpu_usage();
		Some(Self {
			system,
			at: Instant::now(),
			averaged,
			seen: VecDeque::new(),
		})
	}

	/// Looks how much is in use now.
	pub fn look(&mut self) -> Used {
		self.system.refresh_memory();
		let span = self.at.elapsed();
		if span >= sysinfo::MINIMUM_CPU_UPDATE_INTERVAL {
			self.system.refresh_cpu_usage();
			self.at = Instant::now();
			let all = self.system.cpus().iter();
			let percent: f32 = all.map(sysinfo::Cpu::usage).sum();
			// Never below 0, nor near what a number of 64 bits holds.
			#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
			self.seen.push_front((span, (percent * 10.0) as u64));
			let mut whole = Duration::ZERO;
			self.seen.retain(|(span, _)| {
				let is_wanted = whole.is_zero() || whole < self.averaged;
				whole += *span;
				is_wanted
			});
		}
		Used {
			total: self.system.total_memory(),
			free: free(&self.system),
			cores: average(&self.seen),
		}
	}
}

/// The average of what was seen, each for how long it was so.
fn average(seen: &VecDeque<(Duration, u64)>) -> Option<u64> {
	let millis = |span: &Duration| u64::try_from(span.as_millis()).unwrap_or(0);
	let whole: u64 = seen.iter().map(|(span, _)| millis(span)).sum();
	let sum: u64 = seen.iter().map(|(span, it)| millis(span) * it).sum();
	sum.checked_div(whole)
}

/// One of a job's processes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
	/// When it started.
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
	/// The process that the job is; `None` once its number may be another's.
	pub root: Option<u32>,
	/// The start from which on its processes may have started.
	since: u64,
	/// The mark of this job.
	mark: String,
	/// Its processes that are there, by number.
	pub members: BTreeMap<u32, Member>,
	/// Those of others, by number and start, whose surroundings were looked at.
	others: BTreeSet<(u32, u64)>,
	/// Whether the computer has almost no memory left.
	pub is_low: bool,
	/// Since when the system itself says so.
	#[cfg(target_os = "macos")]
	warning: Warning,
	/// How long each of its processes had a core as last seen, in
	/// milliseconds, also of those that are over; by number and start.
	had_core: BTreeMap<(u32, u64), u64>,
}

impl Family {
	/// Those that come of a process that is there. `known` are the names of
	/// more that belong to them.
	#[must_use]
	pub fn of(root: u32, mark: &str, known: &[(u32, u64)]) -> Option<Self> {
		let own = name(root).and_then(|name| read_name(&name));
		let earliest = known.iter().chain(&own).map(|(_, start)| *start).min();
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
			root: Some(root),
			// Of none that is known, nothing is.
			since: earliest.unwrap_or(u64::MAX),
			mark: format!("{MARK}={mark}"),
			others: BTreeSet::new(),
			is_low: false,
			#[cfg(target_os = "macos")]
			warning: Warning::default(),
			had_core: BTreeMap::new(),
		})
	}

	/// Whether memory is short, by the system's own word: how much is free says
	/// little on a Mac, which copes for long by compressing what is held.
	#[cfg(target_os = "macos")]
	fn is_short(&mut self) -> bool {
		level().map_or_else(
			|| free(&self.system) < reserve(self.system.total_memory()),
			|level| self.warning.is_low(level, Instant::now()),
		)
	}

	/// Whether less of the memory is left than what keeps all of the computer
	/// from suffering.
	#[cfg(not(target_os = "macos"))]
	fn is_short(&self) -> bool {
		free(&self.system) < reserve(self.system.total_memory())
	}

	/// Looks which are there now, and gives how much memory they hold, in
	/// bytes.
	pub fn look(&mut self) -> u64 {
		self.system.refresh_processes_specifics(
			ProcessesToUpdate::All,
			true,
			ProcessRefreshKind::nothing()
				.with_memory()
				.with_cpu()
				.without_tasks(),
		);
		self.system.refresh_memory();
		self.is_low = self.is_short();
		self.ask_strays();
		let all = self.system.processes();
		let mut members: BTreeMap<u32, Member> = BTreeMap::new();
		let is_job_s = |process: &Process, members: &BTreeMap<u32, Member>| {
			let pid = process.pid().as_u32();
			if let Some(member) = self.members.get(&pid)
				&& member.start == start_of(process)
			{
				return true;
			}
			let session = process.session_id().map(Pid::as_u32);
			let parent = process.parent().map(Pid::as_u32);
			let is_related = self.root == Some(pid)
				|| (cfg!(unix) && self.root.is_some() && session == self.root)
				|| parent.is_some_and(|it| members.contains_key(&it))
				|| process
					.environ()
					.iter()
					.any(|it| it.to_str() == Some(&self.mark));
			is_related && start_of(process) >= self.since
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
					start: start_of(process),
					is_apart: session.is_some() && session != self.root,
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
			.map(held_by)
			.fold(0, u64::saturating_add);
		for (pid, member) in &members {
			if let Some(process) = all.get(&Pid::from_u32(*pid)) {
				let time = process.accumulated_cpu_time();
				let had =
					self.had_core.entry((*pid, member.start)).or_default();
				*had = time.max(*had);
			}
		}
		self.members = members;
		held
	}

	/// How long its processes had a core so far, all together, in
	/// milliseconds. One that comes and goes between two looks is not in it.
	#[must_use]
	pub fn cpu_ms(&self) -> u64 {
		self.had_core
			.values()
			.fold(0, |all, it| all.saturating_add(*it))
	}

	/// Looks once into the surroundings of each new process that nobody known
	/// started, for the job's mark.
	fn ask_strays(&mut self) {
		let new: Vec<(Pid, u64)> = self
			.system
			.processes()
			.values()
			// On Linux an orphan may go to another than the first process.
			.filter(|it| {
				cfg!(target_os = "linux")
					|| it.parent().is_none_or(|it| it.as_u32() <= 1)
			})
			.filter(|it| !self.members.contains_key(&it.pid().as_u32()))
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

	/// All that is needed to find them again, for the record and the guard.
	#[must_use]
	pub fn names(&self) -> String {
		let names = self.members.iter().take(NAMED);
		let names: Vec<String> = names
			.map(|(pid, member)| format!("{pid}:{}", member.start))
			.collect();
		names.join(" ")
	}

	/// Whether the session of the job is still its own: its number is not given
	/// anew as long as one of its processes is there.
	fn has_session(&self) -> bool {
		self.root.is_some_and(|root| {
			self.members.iter().any(|(pid, member)| {
				let process = self.system.process(Pid::from_u32(*pid));
				process.is_some_and(|it| {
					start_of(it) == member.start
						&& it.session_id().map(Pid::as_u32) == Some(root)
				})
			})
		})
	}

	/// Sends all of them a signal, but those in a session of their own that are
	/// named in `spared`.
	fn signal(&self, signal: Signal, spared: &[String]) {
		// The whole group at once, before one of it can start another.
		if cfg!(unix)
			&& signal == Signal::Kill
			&& let Some(root) = self.root.filter(|_| self.has_session())
		{
			let _ = Command::new("kill")
				.args(["-KILL", "--", &format!("-{root}")])
				.stdin(Stdio::null())
				.stdout(Stdio::null())
				.stderr(Stdio::null())
				.status();
		}
		for (pid, member) in &self.members {
			if is_spared(member, spared) {
				continue;
			}
			let process = self.system.process(Pid::from_u32(*pid));
			let Some(process) =
				process.filter(|it| start_of(it) == member.start)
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
	/// seconds. Those in a session of their own that are named in `spared` are
	/// left. Says whether no other is.
	pub fn end(&mut self, is_polite: bool, spared: &[String]) -> bool {
		let is_over = |family: &Self| {
			family.members.values().all(|it| is_spared(it, spared))
		};
		if is_polite {
			self.look();
			self.signal(Signal::Term, spared);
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
			self.signal(Signal::Kill, spared);
			thread::sleep(Duration::from_millis(20));
		}
	}
}

/// Whether a process may go on after its job: one that put itself in the
/// background, and is of those that the person lets.
fn is_spared(member: &Member, spared: &[String]) -> bool {
	member.is_apart && spared.contains(&member.name)
}

/// Reads a process's number and start.
#[must_use]
pub fn read_name(name: &str) -> Option<(u32, u64)> {
	let (pid, start) = name.split_once(':')?;
	Some((pid.parse().ok()?, start.parse().ok()?))
}

/// Ends what is left of a job whose runner is gone, by what the record has of
/// it: `<start of the computer> <mark> <root> <name> <name> …`.
pub fn end_left(told: &str) {
	let mut words = told.split(' ');
	let (Some(boot), Some(mark), Some(root)) =
		(words.next(), words.next(), words.next())
	else {
		return;
	};
	let Ok(root) = root.parse::<u32>() else {
		return;
	};
	// Nothing outlives a restart, and its numbers are others' since.
	if !is_same_boot(boot) {
		return;
	}
	let known: Vec<(u32, u64)> = words.filter_map(read_name).collect();
	let Some(mut family) = Family::of(root, mark, &known) else {
		return;
	};
	// Those that are known are looked for first. Only while one of them is in
	// the job's session are the others in it the job's as well.
	let earliest = known.iter().map(|(_, start)| *start).min();
	family.since = earliest.unwrap_or(u64::MAX);
	family.root = None;
	family.look();
	family.root = Some(root);
	if !family.has_session() {
		family.root = None;
	}
	family.end(false, &[]);
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_short_warning_ends_no_job() {
		let begun = Instant::now();
		let at = |seconds| begun + Duration::from_secs(seconds);
		let mut warning = Warning::default();
		assert!(!warning.is_low(1, at(0)));
		assert!(!warning.is_low(2, at(1)));
		assert!(!warning.is_low(2, at(10)));
		// It is over, and the next one counts from its own beginning.
		assert!(!warning.is_low(1, at(11)));
		assert!(!warning.is_low(2, at(12)));
		assert!(!warning.is_low(2, at(21)));
		assert!(warning.is_low(2, at(22)));
		assert!(!warning.is_low(1, at(23)));
		assert!(warning.is_low(4, at(24)), "that is not waited out");
	}

	/// The name and the kind of the number are macOS's, and may change.
	#[cfg(target_os = "macos")]
	#[test]
	fn macos_says_how_short_memory_is() {
		assert!(matches!(level(), Some(1 | 2 | 4)), "{:?}", level());
	}

	#[test]
	fn a_short_peak_is_averaged_away() {
		let seconds = Duration::from_secs;
		let seen = [(seconds(1), 12_000), (seconds(11), 0)].into();
		assert_eq!(average(&seen), Some(1000));
		assert_eq!(average(&VecDeque::new()), None);
	}

	/// What this very test holds cannot be free. Others give memory back
	/// meanwhile, and as much as this takes, so one look in some has to show it.
	#[test]
	fn memory_that_a_program_uses_is_not_free() {
		const MUCH: usize = 1 << 29;
		let mut gauge = Gauge::new().expect("it tells");
		let mut number = 1_u64;
		let mut is_seen = || {
			let before = gauge.look();
			assert!(before.free < before.total, "{before:?}");
			let mut held = vec![1_u8; MUCH];
			// In use, and of a kind that cannot be compressed.
			for some in held.as_chunks_mut::<8>().0 {
				number = number
					.wrapping_mul(6_364_136_223_846_793_005)
					.wrapping_add(1_442_695_040_888_963_407);
				*some = number.to_be_bytes();
			}
			let after = gauge.look();
			assert!(std::hint::black_box(&held).len() == MUCH);
			before.free.saturating_sub(after.free) > 1 << 27
		};
		assert!((0..5).any(|_| is_seen()));
	}
}
