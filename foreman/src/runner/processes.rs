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

use super::each::size;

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
	told_by(process).unwrap_or_else(|| process.memory())
}

/// The same; `None` of a process that the system does not tell this of, as
/// it is with the programs of other users.
#[cfg(target_os = "macos")]
fn told_by(process: &Process) -> Option<u64> {
	use libproc::pid_rusage::{RUsageInfoV2, pidrusage};

	let pid = i32::try_from(process.pid().as_u32()).ok()?;
	let used = pidrusage::<RUsageInfoV2>(pid).ok()?;
	Some(used.ri_phys_footprint)
}

/// The same: every other system tells it of each that holds any.
#[cfg(not(target_os = "macos"))]
fn told_by(process: &Process) -> Option<u64> {
	Some(held_by(process)).filter(|it| *it > 0)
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

/// How long it is asked in all for the names of what is to be ended, where the
/// system does not tell them at once. It grows on meanwhile.
const CALLED_WITHIN: Duration = Duration::from_millis(50);

/// How long to wait before each time.
const CALLED_AFTER: Duration = Duration::from_millis(10);

/// The start and the name of processes, by number.
type Names = BTreeMap<u32, (u64, String)>;

/// What these processes are called now, as far as the system tells at once.
fn names_of(pids: &[Pid]) -> Names {
	// One that was used before would give the names that it knows.
	let Some(mut system) = system() else {
		return Names::new();
	};
	system.refresh_processes_specifics(
		ProcessesToUpdate::Some(pids),
		true,
		ProcessRefreshKind::nothing().without_tasks(),
	);
	let told = system.processes().iter().map(|(pid, process)| {
		let name = process.name().to_string_lossy().into_owned();
		(pid.as_u32(), (start_of(process), name))
	});
	told.filter(|(_, (_, name))| !name.is_empty()).collect()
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

/// How much is to stay free while macOS warns that memory is short. It is more
/// than [`reserve`], since macOS keeps files at hand in some of the memory even
/// then, a seventh of it or so, and rather compresses what programs hold: what
/// counts as free hardly falls to a twelfth, however short memory is.
const fn reserve_warned(total: u64) -> u64 {
	total / 6
}

/// How long macOS has to warn that memory is short, and little be free, before
/// a job is ended for it: a small Mac warns now and then for a moment, and
/// copes. As long nobody else is ended after one was, since every runner waits
/// for itself and the system needs a while to see what became free.
pub const WARNED: Duration = Duration::from_secs(10);

/// Since when macOS warns that memory is short, and little is free.
#[derive(Debug, Default)]
struct Warning(Option<Instant>);

impl Warning {
	/// Whether memory is so short now that a job has to end. Where the system
	/// has no word for it, only what is free counts.
	fn is_low(&mut self, used: Used, now: Instant) -> bool {
		let Some(level) = used.level else {
			return used.free < used.spared();
		};
		if !used.is_low() {
			self.0 = None;
			return false;
		}
		let since = *self.0.get_or_insert(now);
		level >= CRITICAL || now.duration_since(since) >= WARNED
	}
}

/// From which level on macOS warns that memory is short; 1 is as usual.
const WARNS: i32 = 2;

/// From which level on macOS calls that critical, which is not waited out.
const CRITICAL: i32 = 4;

/// What macOS says of how short memory is; `None` where it does not. The tests
/// have a file say it, since no computer is to be filled for them.
#[cfg(target_os = "macos")]
fn level() -> Option<i32> {
	use sysctl::{Ctl, CtlValue, Sysctl};

	if cfg!(debug_assertions)
		&& let Some(file) = std::env::var_os("FOREMAN_TEST_LEVEL")
	{
		return std::fs::read_to_string(file).ok()?.trim().parse().ok();
	}

	let told = Ctl::new("kern.memorystatus_vm_pressure_level").ok()?;
	match told.value().ok()? {
		CtlValue::Int(level) => Some(level),
		CtlValue::U32(level) => i32::try_from(level).ok(),
		_ => None,
	}
}

/// Whether the system has a word for how short memory is.
pub const HAS_LEVEL: bool = cfg!(target_os = "macos");

/// No other system has such a word.
#[cfg(not(target_os = "macos"))]
const fn level() -> Option<i32> {
	None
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
	/// What macOS says of how short memory is; `None` where the system does not
	/// say.
	pub level: Option<i32>,
}

impl Used {
	/// What the system tells of its memory, as last looked at, beside so much
	/// use of the cores.
	fn of(system: &System, cores: Option<u64>) -> Self {
		Self {
			total: system.total_memory(),
			free: free(system),
			cores,
			level: level(),
		}
	}

	/// How much memory has to stay free as things are; more than there is where
	/// macOS calls it critical. This one number says
	/// both whether a job may start and whether one has to end: with two, a job
	/// would be started only to be ended.
	#[must_use]
	pub const fn spared(self) -> u64 {
		match self.level {
			Some(CRITICAL..) => u64::MAX,
			Some(WARNS..) => reserve_warned(self.total),
			_ => reserve(self.total),
		}
	}

	/// Whether macOS warns and little is free, or memory is critical to it. A
	/// job is ended for that once it lasts, so none is started while it is so.
	#[must_use]
	pub const fn is_low(self) -> bool {
		matches!(self.level, Some(WARNS..)) && self.free < self.spared()
	}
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
		Used::of(&self.system, average(&self.seen))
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
	/// What it was called when it was first seen: one that became another
	/// program since keeps that name here.
	pub name: String,
	/// How much memory it held at the last look, in bytes; 0 before the first.
	held: u64,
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
	/// How much memory was in use at the last look.
	used: Option<Used>,
	/// Since when the system itself says so.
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
				held: 0,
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
			used: None,
			warning: Warning::default(),
			had_core: BTreeMap::new(),
		})
	}

	/// Looks which are there now, and gives how much memory they hold, in
	/// bytes. What each of them holds is kept for [`Self::most_held`].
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
		let used = Used::of(&self.system, None);
		self.is_low = self.warning.is_low(used, Instant::now());
		self.used = Some(used);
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
					held: held_by(process),
				};
				members.insert(pid, member);
			}
			if members.len() == before {
				break;
			}
		}
		let held = members
			.values()
			.map(|member| member.held)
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

	/// What held the most memory at the last look, in words. It is to be asked
	/// before anything is ended, which looks again. `None` where nothing did;
	/// `is_build` as in the function of the same name.
	#[must_use]
	pub fn most_held(&self, is_build: bool) -> Option<String> {
		let all = self.called(names_of);
		most_held(&all, is_build, cfg!(windows))
	}

	/// How short memory was at the last look, in words, and which programs of
	/// the whole computer held the most: what filled it is seldom the job that
	/// is ended. `None` where the system has no word for it.
	///
	/// macOS tells what a program holds only to the user who runs it, so the
	/// words claim it of the person's own programs alone.
	#[must_use]
	pub fn shortage(&self) -> Option<String> {
		let used = self.used.filter(|it| it.level.is_some())?;
		let all = self.system.processes();
		let told: Vec<(Pid, u64, u64)> = all
			.values()
			.filter(|it| is_live(it))
			.filter_map(|it| Some((it.pid(), start_of(it), told_by(it)?)))
			.collect();
		let pids: Vec<Pid> = told.iter().map(|(pid, ..)| *pid).collect();
		let mut names = names_of(&pids);
		let held: Vec<(String, u64)> = told
			.into_iter()
			.filter_map(|(pid, start, held)| {
				let (now, name) = names.remove(&pid.as_u32())?;
				(now == start).then_some((name, held))
			})
			.collect();
		Some(shortage(used, &held))
	}

	/// What each process is called now, and what it held at the last look.
	///
	/// The names are asked for anew, by `tell`: what a job starts is first seen
	/// as the gate before it, and a shell may become what it runs, but the
	/// system's list keeps the name that each had at first. Of a process that
	/// is not told of though it is there, it is asked again, but only for a
	/// moment: what grows is to be ended. Its name is empty then, since the
	/// first one may be that of a program which never held anything.
	fn called(&self, tell: impl Fn(&[Pid]) -> Names) -> Vec<(String, u64)> {
		let mut untold: Vec<Pid> =
			self.members.keys().map(|pid| Pid::from_u32(*pid)).collect();
		let mut names = Names::new();
		let begun = Instant::now();
		loop {
			names.extend(tell(&untold));
			untold.retain(|pid| {
				let pid = pid.as_u32();
				!names.contains_key(&pid) && exists(pid)
			});
			let is_late = begun.elapsed() + CALLED_AFTER > CALLED_WITHIN;
			if untold.is_empty() || is_late {
				break;
			}
			thread::sleep(CALLED_AFTER);
		}
		let mut now_called = |pid: &u32, member: &Member| {
			let now = names.remove(pid);
			now.filter(|(start, _)| *start == member.start)
				.map(|(_, name)| name)
				.unwrap_or_default()
		};
		self.members
			.iter()
			.map(|(pid, member)| (now_called(pid, member), member.held))
			.collect()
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

/// The compilers and linkers whose memory says that a job was still building.
/// Not `cargo`, `java` or `node`, nor a build script: those may as well run the
/// project's own code, which is not to be excused. Nor `swift-frontend`, which
/// runs a Swift script within itself, nor `rustdoc`, which runs the tests in
/// the documentation and keeps what they print.
const COMPILERS: [&str; 20] = [
	"rustc",
	"clippy-driver",
	"cc1",
	"cc1plus",
	"lto1",
	"lto-wrapper",
	"clang",
	"clang++",
	"collect2",
	"ld",
	"ld.bfd",
	"ld.gold",
	"ld.lld",
	"ld64.lld",
	"lld",
	"rust-lld",
	"mold",
	"ld.mold",
	"wasm-ld",
	"dsymutil",
];

/// More of them on Windows. Elsewhere `link` is another program.
const COMPILERS_OF_WINDOWS: [&str; 3] = ["cl", "link", "lld-link"];

/// How many names are told of what held the most memory.
const TOLD: usize = 3;

/// Whether a program is a known compiler or linker, by its whole name: a
/// project's own tests may be called `rustc-1a2b`. Windows ends a name with
/// `.exe` and takes capitals for the same.
fn is_compiler(name: &str, is_windows: bool) -> bool {
	let lower = name.to_ascii_lowercase();
	let name = if is_windows {
		lower.strip_suffix(".exe").unwrap_or(&lower)
	} else {
		name
	};
	let is_version = |it: &str| {
		(1..=3).contains(&it.len()) && it.bytes().all(|it| it.is_ascii_digit())
	};
	COMPILERS.contains(&name)
		|| (is_windows && COMPILERS_OF_WINDOWS.contains(&name))
		|| name.strip_prefix("clang-").is_some_and(is_version)
}

/// How many processes there are of each name, and how many bytes they hold.
type ByName = BTreeMap<String, (usize, u64)>;

/// Counts processes of one name together.
fn by_name(all: &[(String, u64)]) -> ByName {
	let mut by_name = ByName::new();
	for (name, held) in all {
		let (count, sum) = by_name.entry(crate::text::line(name)).or_default();
		*count += 1;
		*sum = sum.saturating_add(*held);
	}
	by_name
}

/// The few that hold the most, in words: `rustc (5 processes) held 5.9 GB,
/// cargo held 120 MB`. `None` where nothing worth a word is held.
fn largest(by_name: &ByName) -> Option<String> {
	let mut largest: Vec<_> = by_name
		.iter()
		// What would read as 0 MB says nothing.
		.filter(|(_, (_, held))| *held >= 1 << 20)
		.collect();
	if largest.is_empty() {
		return None;
	}
	largest.sort_by_key(|(_, (_, held))| std::cmp::Reverse(*held));
	let told: Vec<String> = largest
		.into_iter()
		.take(TOLD)
		.map(|(name, (count, held))| {
			let name = match name.as_str() {
				"" => "a program whose name is not known",
				name => name,
			};
			let several = if *count > 1 {
				format!(" ({count} processes)")
			} else {
				String::new()
			};
			format!("{name}{several} held {}", size(*held))
		})
		.collect();
	Some(told.join(", "))
}

/// What was short as a job had to end for it, by what macOS said and by what
/// each of the person's own programs held: `7.0 GB of 96.0 GB was free, and
/// macOS warned; of your own programs qemu held 16.0 GB`.
fn shortage(used: Used, all: &[(String, u64)]) -> String {
	let said = match used.level {
		Some(CRITICAL..) => "called that critical",
		_ => "warned",
	};
	let (free, total) = (size(used.free), size(used.total));
	let mut told = format!("{free} of {total} was free, and macOS {said}");
	if let Some(largest) = largest(&by_name(all)) {
		told.push_str("; of your own programs ");
		told.push_str(&largest);
	}
	told
}

/// What held the most of a job's memory, by the name of each process and how
/// many bytes it held; `None` where nothing worth a word did. For example
/// `rustc (5 processes) held 5.9 GB, cargo held 120 MB`.
///
/// Where compilers and linkers held three quarters of it or more, it says also
/// that it was the build and no test: a test that holds a good part of it
/// itself is never excused so. It only seems so, since what is compiled can
/// make a compiler grow. What may help is always the same, and no promise:
/// whether it does depends on more than can be seen here. Only a job that
/// `is_build` itself is not told to have an ordinary build before it.
fn most_held(
	all: &[(String, u64)],
	is_build: bool,
	is_windows: bool,
) -> Option<String> {
	let by_name = by_name(all);
	let sum_of = |are_all: bool| -> u128 {
		let some = by_name
			.iter()
			.filter(|(name, _)| are_all || is_compiler(name, is_windows));
		some.map(|(_, (_, held))| u128::from(*held)).sum()
	};
	let is_of_build = sum_of(false) * 4 >= sum_of(true) * 3;
	let mut told = largest(&by_name)?;
	if is_of_build {
		told.push_str(
			"; mostly compilers and linkers, so the build and no test, as it \
			 seems: fewer build jobs may help",
		);
		if !is_build {
			told.push_str(", or an ordinary build before it");
		}
	}
	Some(told)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// So much of 120 is free, and macOS says this of it.
	fn used(free: u64, level: Option<i32>) -> Used {
		Used {
			total: 120,
			free,
			cores: None,
			level,
		}
	}

	#[test]
	fn a_short_warning_ends_no_job() {
		let begun = Instant::now();
		let at = |seconds| begun + Duration::from_secs(seconds);
		let mut warning = Warning::default();
		let mut is_low =
			|level, seconds| warning.is_low(used(5, Some(level)), at(seconds));
		assert!(!is_low(1, 0));
		assert!(!is_low(2, 1));
		assert!(!is_low(2, 10));
		// It is over, and the next one counts from its own beginning.
		assert!(!is_low(1, 11));
		assert!(!is_low(2, 12));
		assert!(!is_low(2, 21));
		assert!(is_low(2, 22));
		assert!(!is_low(1, 23));
		assert!(is_low(4, 24), "that is not waited out");
	}

	/// macOS goes on warning for minutes after a large program is over, since
	/// what it compressed comes back only as it is used.
	#[test]
	fn a_warning_with_much_free_ends_no_job() {
		let begun = Instant::now();
		let at = |seconds| begun + Duration::from_secs(seconds);
		let mut warning = Warning::default();
		for seconds in 0..600 {
			assert!(!warning.is_low(used(20, Some(2)), at(seconds)));
		}
		// The ten seconds count from when little was free, and anew each time.
		assert!(!warning.is_low(used(19, Some(2)), at(600)));
		assert!(!warning.is_low(used(19, Some(2)), at(609)));
		assert!(!warning.is_low(used(20, Some(2)), at(610)));
		assert!(!warning.is_low(used(19, Some(2)), at(611)));
		assert!(warning.is_low(used(19, Some(2)), at(621)));
		assert!(warning.is_low(used(120, Some(4)), at(622)));
	}

	/// As on Linux and Windows, where less than a twelfth ends one at once.
	#[test]
	fn without_a_word_of_the_system_what_is_free_decides() {
		let mut warning = Warning::default();
		let now = Instant::now();
		assert!(!warning.is_low(used(10, None), now));
		assert!(warning.is_low(used(9, None), now));
		assert!(!used(0, None).is_low(), "and starts go as they did");
	}

	/// With two measures, a job is started only to be ended.
	#[test]
	fn what_ends_a_job_keeps_the_next_from_starting() {
		let now = Instant::now();
		for level in [1, 2, 4] {
			for free in 0..=120 {
				let used = used(free, Some(level));
				let mut warning = Warning::default();
				let _ = warning.is_low(used, now);
				let ends = warning.is_low(used, now + WARNED);
				assert_eq!(ends, used.is_low(), "{used:?}");
			}
		}
	}

	#[test]
	fn a_shortage_says_what_was_short_and_who_held_the_most() {
		let all = [
			("vm", 16),
			("disk", 10),
			("disk", 6),
			("chat", 12),
			("a", 1),
		];
		let all = all.map(|(name, gb)| (name.to_owned(), gb << 30));
		let used = |level| Used {
			total: 96 << 30,
			free: 7 << 30,
			cores: None,
			level: Some(level),
		};
		assert_eq!(
			shortage(used(2), &all),
			"7.0 GB of 96.0 GB was free, and macOS warned; of your own \
			 programs disk (2 processes) held 16.0 GB, vm held 16.0 GB, chat \
			 held 12.0 GB"
		);
		assert_eq!(
			shortage(used(4), &[]),
			"7.0 GB of 96.0 GB was free, and macOS called that critical"
		);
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

	/// So many processes of these names, each with so many MB.
	fn held(all: &[(&str, u64, usize)]) -> Vec<(String, u64)> {
		let each = all.iter().flat_map(|&(name, mb, count)| {
			std::iter::repeat_n((name.to_owned(), mb << 20), count)
		});
		each.collect()
	}

	/// Five compilers hold more than one test that is larger than each.
	#[test]
	fn processes_of_one_name_count_together() {
		let all = held(&[
			("tests", 1434, 1),
			("rustc", 1229, 5),
			("cargo", 120, 1),
			("sh", 2, 1),
			("cat", 0, 1),
		]);
		assert_eq!(
			most_held(&all, false, false).as_deref(),
			Some(
				"rustc (5 processes) held 6.0 GB, tests held 1.4 GB, \
				 cargo held 120 MB; mostly compilers and linkers, so the \
				 build and no test, as it seems: fewer build jobs may help, \
				 or an ordinary build before it"
			)
		);
		assert_eq!(most_held(&held(&[("cat", 0, 2)]), false, false), None);
		assert_eq!(most_held(&[], false, false), None);
	}

	/// A test that holds a good part is not excused by the compilers beside it.
	#[test]
	fn a_build_is_named_from_three_quarters_on() {
		let said = |build, test| {
			let all = held(&[("rustc", build, 3), ("tests", test, 1)]);
			most_held(&all, false, false).expect("something was held")
		};
		let (at, below) = (said(1000, 1000), said(1000, 1001));
		assert!(at.contains("no test, as it seems"), "{at}");
		assert_eq!(
			below,
			"rustc (3 processes) held 2.9 GB, tests held 1001 MB"
		);
		assert!(!said(100, 1000).contains("build"));
	}

	/// What is an ordinary build itself is not told to have one before it.
	#[test]
	fn a_build_is_not_told_to_build_before() {
		let all = held(&[("ld", 5300, 1), ("rustc", 800, 1)]);
		let said = |is_build| {
			most_held(&all, is_build, false).expect("something was held")
		};
		let end = "as it seems: fewer build jobs may help";
		assert!(said(true).ends_with(end), "{}", said(true));
		let both = format!("{end}, or an ordinary build before it");
		assert!(said(false).ends_with(&both), "{}", said(false));
	}

	/// The project's own programs may be called much like a compiler.
	#[test]
	fn only_whole_names_are_those_of_compilers() {
		for name in [
			"rustc", "clang", "clang-17", "clang++", "ld64.lld", "ld.mold",
			"wasm-ld",
		] {
			assert!(is_compiler(name, false), "{name}");
			assert!(is_compiler(name, true), "{name}");
		}
		for name in [
			"rustc-1a2b",
			"clang-format",
			"clang-",
			"clang-1234",
			"linker-tests",
			"cargo",
			"swift-frontend",
			"rustdoc",
			"link",
			"cl",
			"rustc.exe",
			"",
		] {
			assert!(!is_compiler(name, false), "{name}");
		}
		for name in ["rustc.exe", "link.EXE", "CL.exe", "lld-link.exe"] {
			assert!(is_compiler(name, true), "{name}");
		}
		assert!(!is_compiler("rustc-1a2b.exe", true));
		assert!(!is_compiler(".exe", true));
	}

	/// A name is another program's own text, and may be missing.
	#[test]
	fn a_name_is_told_so_that_it_does_nothing() {
		let all = held(&[("a\nb\x1b[31m", 3000, 1), ("", 2000, 2)]);
		assert_eq!(
			most_held(&all, false, false).as_deref(),
			Some(
				"a program whose name is not known (2 processes) held \
				 3.9 GB, a b held 2.9 GB"
			)
		);
	}

	/// What this very process is called as a job's that was a shell at first, by
	/// what the system tells later, with how often it was asked.
	fn called(tell: impl Fn(u32, u64) -> Names) -> (String, u32) {
		let pid = std::process::id();
		let mut family = Family::of(pid, "none", &[]).expect("it is told");
		let start = 7;
		let member = Member {
			start,
			is_apart: false,
			name: "sh".into(),
			held: 2 << 30,
		};
		family.members.insert(pid, member);
		let asked = std::cell::Cell::new(0);
		let all = family.called(|pids| {
			assert_eq!(pids, [Pid::from_u32(pid)]);
			asked.set(asked.get() + 1);
			tell(asked.get(), start)
		});
		assert_eq!(all.len(), 1);
		assert_eq!(all[0].1, 2 << 30);
		(all[0].0.clone(), asked.get())
	}

	/// A shell may have become the test since it was first seen, so its first
	/// name is never said where the system does not tell the present one.
	#[test]
	fn a_name_from_before_is_never_said() {
		assert_eq!(called(|_, _| Names::new()).0, "");
		let now = |start, name: &str| {
			Names::from([(std::process::id(), (start, name.to_owned()))])
		};
		assert_eq!(called(|_, start| now(start, "tests")).0, "tests");
		let other = called(|_, start| now(start + 1, "other"));
		assert_eq!(other.0, "", "its number is another's since");
	}

	/// What Windows does not tell of has ended.
	#[cfg(unix)]
	#[test]
	fn a_name_is_asked_for_again_but_holds_nothing_up() {
		let later = |asked, start| {
			let name = (asked > 1).then(|| (start, "tests".to_owned()));
			name.map(|it| (std::process::id(), it))
				.into_iter()
				.collect()
		};
		assert_eq!(called(later), ("tests".to_owned(), 2));
		// However long an answer takes, the time in all is what counts.
		let slow = |_, _| {
			thread::sleep(CALLED_WITHIN);
			Names::new()
		};
		assert_eq!(called(slow), (String::new(), 1));
		let (_, asked) = called(|_, _| Names::new());
		assert!((2..=5).contains(&asked), "{asked}");
		assert!(CALLED_WITHIN <= Duration::from_millis(50));
	}
}
