//! Whose turn it is: one line for all jobs of the computer, whatever project
//! they are of, and one for each other computer.
//!
//! Every waiting job asks once a second whether it may start, and decides by
//! the same rule from the same record. Whoever may, marks itself as running in
//! the same transaction, so two never take the same room.

use std::{collections::HashSet, fmt::Write as _};

use rusqlite::{Connection, params};

use crate::{
	happened,
	job::{self, EndedBy, Job},
	runner::{
		self,
		processes::{self, Used},
	},
	settings::Settings,
	store::Store,
	text::{Moment, line},
	trouble::Result,
	watcher,
};

/// For how long a place in line is kept once nobody waits at it.
const KEPT_SECONDS: u64 = 15 * 60;

/// How long a job may take, in seconds, that goes ahead of another though nobody
/// knows when that one could start.
const SHORT: u64 = 10 * 60;

/// A job as the rule sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claim {
	/// Its number.
	pub id: i64,
	/// The name it was given with `--on`; empty without one.
	pub name: String,
	/// Whether it runs on this computer, and so takes of what there is here.
	pub is_here: bool,
	/// How much memory it takes: what it expects, or holds where that is more.
	pub needs: u64,
	/// How much it needs of memory that is really free, which is less where its
	/// need is only guessed.
	pub sure: u64,
	/// How much memory it holds now.
	pub held: u64,
	/// How many cores it takes; 0 where nobody knows, and then none is kept
	/// free for it.
	pub cores: u64,
	/// How many cores it has had on average, where it runs.
	pub had: u64,
	/// Whether it wants the computer to itself.
	pub is_alone: bool,
	/// How long it should take, in seconds: its limit, or what it took the last
	/// time with some to spare, where that is less.
	pub takes: u64,
	/// In how many seconds from now it is over by its limit, if it runs.
	pub over_in: u64,
	/// In how many seconds from now it should end if it runs, by how long it
	/// took the last time; `None` where that is not known.
	pub ends_in: Option<u64>,
}

/// What the jobs of this computer share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Room {
	/// Memory, in bytes.
	pub memory: u64,
	/// Cores.
	pub cores: u64,
}

impl Room {
	/// How much memory has to be really free for a job. A guess counts for less:
	/// on a small computer it would hold up every new command. The rule and the
	/// words for whoever waits both go by this and by [`Self::cores_for`].
	fn free_for(self, job: &Job) -> u64 {
		let needs = job.expects.min(self.memory);
		let needs = if job.is_guess {
			needs.min(self.memory / 6)
		} else {
			needs
		};
		needs.max(job.held)
	}

	/// How many cores others have to leave to a job that takes so many. One
	/// that takes all would always wait, as something always runs.
	fn cores_for(self, takes: u64) -> u64 {
		takes.min(self.cores - self.cores / 4)
	}

	/// Whether there is room for one more beside what these take.
	fn has(self, taken: (u64, u64), claim: &Claim) -> bool {
		taken.0.saturating_add(claim.needs) <= self.memory
			// One that nobody knows the cores of is not held up for them.
			&& (claim.cores == 0
				|| taken.1.saturating_add(claim.cores) <= self.cores)
	}
}

/// How much of the memory and of the cores some jobs take.
fn taken_by<'a>(jobs: impl Iterator<Item = &'a Claim>) -> (u64, u64) {
	jobs.fold((0, 0), |(memory, cores), it| {
		(
			memory.saturating_add(it.needs),
			cores.saturating_add(it.cores),
		)
	})
}

/// What foreman's jobs may take of the computer as it really is: what is free,
/// and what they have of it already.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Real {
	/// Memory, in bytes.
	memory: u64,
	/// Cores; all where their use is not known.
	cores: u64,
	/// What foreman's jobs share of all there is.
	room: Room,
	/// Whether a job would be ended now for want of memory.
	is_low: bool,
}

impl Real {
	/// What it is while so much is in use and these jobs run.
	fn of(used: Used, room: Room, running: &[Claim]) -> Self {
		let here = || running.iter().filter(|it| it.is_here);
		let held = here().fold(0, |all: u64, it| all.saturating_add(it.held));
		let own = here().map(|it| it.cores.max(it.had)).sum::<u64>();
		let others = used.cores.unwrap_or(0) / 1000;
		Self {
			// Whole cores: something always runs, and is no reason to wait.
			cores: room.cores.saturating_sub(others.saturating_sub(own)),
			memory: used
				.free
				.saturating_add(held)
				.saturating_sub(used.spared()),
			room,
			is_low: used.is_low(),
		}
	}

	/// What a job lacks beside what these take.
	fn lacks(self, taken: (u64, u64), claim: &Claim) -> Option<Lack> {
		let wants = self.room.cores_for(claim.cores);
		let lack = Lack {
			memory: self.is_low
				|| taken.0.saturating_add(claim.sure) > self.memory,
			cores: wants > 0 && taken.1.saturating_add(wants) > self.cores,
			is_low: self.is_low,
		};
		(lack.memory || lack.cores).then_some(lack)
	}
}

/// What a job cannot have because something else than foreman's jobs uses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lack {
	/// Whether it is memory.
	pub memory: bool,
	/// Whether it is cores.
	pub cores: bool,
	/// Whether there is so little memory that a job would be ended for it,
	/// whatever this one needs.
	pub is_low: bool,
}

/// What a job waits for while one would be ended for want of memory, as the
/// record has it. It is not put down to something else, since foreman's own
/// jobs may hold it.
const LOW: &str = "memory to come free";

impl Lack {
	/// In words, as the record has it.
	#[must_use]
	pub const fn words(self) -> &'static str {
		match (self.memory, self.cores) {
			_ if self.is_low => LOW,
			(true, true) => "memory and cores",
			(false, true) => "cores",
			_ => "memory",
		}
	}
}

/// What the rule says of the jobs that wait.
#[derive(Debug, Default, PartialEq, Eq)]
struct Turns {
	/// Those that may start now.
	may: Vec<i64>,
	/// Those that could, were it not for something that is not foreman's.
	lack: Vec<(i64, Lack)>,
}

/// Which of the waiting jobs may start now. `waiting` is in the order they came.
///
/// They start in that order. One may go ahead of another that waits, if it should
/// be over before that one could start anyway. Where nobody knows when a running
/// job ends, its limit stands for that, and only a short one goes ahead: what
/// runs may be over sooner, and the other then waits no longer than that.
///
/// One that waits only for what others than these jobs use holds nobody up:
/// nobody knows when that ends. Nor does one that waits for another of its name:
/// those take turns, wherever they run, and what is free here is no use to it.
fn turns(
	waiting: &[Claim],
	running: &[Claim],
	room: Room,
	used: Option<Used>,
) -> Turns {
	let real = used.map(|used| Real::of(used, room, running));
	let mut running: Vec<Claim> = running.to_vec();
	let mut turns = Turns::default();
	// In how many seconds those that wait for room here could start.
	let mut held_up: Vec<(u64, bool)> = Vec::new();
	for claim in waiting {
		let is_its = |it: &Claim| it.name == claim.name;
		if !claim.name.is_empty() && running.iter().any(is_its) {
			continue;
		}
		if !claim.is_here {
			// It takes nothing of what there is to share.
			turns.may.push(claim.id);
			running.push(claim.clone());
			continue;
		}
		let there: Vec<&Claim> =
			running.iter().filter(|it| it.is_here).collect();
		let is_free = there.is_empty();
		let taken = taken_by(there.iter().copied());
		// More than there is to share is as good as alone.
		let fits = is_free
			|| (!claim.is_alone
				&& !there.iter().any(|it| it.is_alone)
				&& room.has(taken, claim));
		let may_pass = held_up.iter().all(|&(starts_in, is_known)| {
			claim.takes <= starts_in && (is_known || claim.takes <= SHORT)
		});
		let lack = real.and_then(|real| real.lacks(taken, claim));
		if fits && let Some(lack) = lack {
			if may_pass {
				turns.lack.push((claim.id, lack));
			}
		} else if fits && may_pass {
			turns.may.push(claim.id);
			running.push(claim.clone());
		} else {
			held_up.push(starts_in(claim, &there, room));
		}
	}
	turns
}

/// In how many seconds a job could start, as the running ones end one after
/// another; and whether it is known when they do, or only by their limits.
fn starts_in(claim: &Claim, running: &[&Claim], room: Room) -> (u64, bool) {
	let is_known = running.iter().all(|it| it.ends_in.is_some());
	let mut ends: Vec<(u64, &Claim)> = running
		.iter()
		.map(|it| (it.ends_in.unwrap_or(it.over_in), *it))
		.collect();
	ends.sort_unstable_by_key(|(at, _)| *at);
	for (over, (at, _)) in ends.iter().enumerate() {
		let left = ends[over + 1..].iter().map(|(_, it)| *it);
		if !claim.is_alone && room.has(taken_by(left), claim) {
			return (*at, is_known);
		}
	}
	(ends.last().map_or(0, |(at, _)| *at), is_known)
}

/// What the last job took that did the same and passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Usual {
	/// How long it ran, in seconds.
	pub seconds: u64,
	/// The most memory it held, in bytes.
	pub peak: u64,
	/// How many cores it had on average.
	pub cores: u64,
}

/// How many cores a job had on average, of so much time on all of them.
#[must_use]
pub fn cores_of(cpu_ms: u64, ran_ms: u64) -> u64 {
	(cpu_ms + ran_ms / 2).checked_div(ran_ms).unwrap_or(0)
}

/// What the last job took that did the same and passed.
///
/// # Errors
/// That it could not be read.
pub fn usual(
	read: &Connection,
	project: &str,
	command: &str,
	host: &str,
) -> Result<Option<Usual>> {
	let mut asked = read.prepare_cached(
		"SELECT ran_ms, peak, cpu_ms FROM jobs WHERE project = ?1
			AND command = ?2 AND host = ?3 AND ended_at IS NOT NULL
			AND exit = 0 AND ended_by IS NULL
		 ORDER BY ended_at DESC, id DESC LIMIT 1",
	)?;
	let mut rows = asked.query_map([project, command, host], |row| {
		let count = |at| {
			Ok::<_, rusqlite::Error>(row.get::<_, i64>(at)?.unsigned_abs())
		};
		let (ran, cpu) = (count(0)?, count(2)?);
		Ok(Usual {
			seconds: ran / 1000,
			peak: count(1)?,
			cores: cores_of(cpu, ran),
		})
	})?;
	Ok(rows.next().transpose()?)
}

/// Whether the need of a job that waits is only foreman's guess: that of a
/// command which nobody gave a need, and which never passed. The record cannot
/// tell a `--gb` of just as much from it.
///
/// # Errors
/// That the record could not be read.
pub(crate) fn is_guess(read: &Connection, job: &Job) -> Result<bool> {
	Ok(job.began_at.is_none()
		&& job.ended_at.is_none()
		&& job.expects == runner::USUAL_BYTES
		&& usual(read, &job.project, &job.command, &job.host)?.is_none())
}

/// What the rule sees of a job.
fn claim_of(read: &Connection, job: &Job, room: Room) -> Result<Claim> {
	let usual = usual(read, &job.project, &job.command, &job.host)?;
	Ok(Claim {
		id: job.id,
		name: job.host.clone(),
		is_here: job.is_here(),
		needs: job.expects.min(room.memory).max(job.held),
		sure: room.free_for(job),
		held: job.held,
		had: cores_of(job.cpu_ms, job.ran_ms),
		cores: job.cores.min(room.cores),
		is_alone: job.is_alone,
		takes: usual.map_or(job.most_seconds, |it| {
			job.most_seconds.min(it.seconds + it.seconds / 4 + 30)
		}),
		over_in: job.most_seconds.saturating_sub(job.ran_ms / 1000),
		ends_in: usual.map(|it| it.seconds.saturating_sub(job.ran_ms / 1000)),
	})
}

/// What there is to share on this computer, by the person's settings.
#[must_use]
pub fn room(settings: &Settings) -> Room {
	Room {
		memory: settings.share.unwrap_or_else(|| {
			processes::memory().map_or(16 << 30, |total| total / 4 * 3)
		}),
		cores: settings.cores.unwrap_or_else(processes::cores),
	}
}

/// Whether a job may keep another waiting: both run here, or they have one name.
fn is_in_way(it: &Job, waits: &Job) -> bool {
	(it.is_here() && waits.is_here()) || it.host == waits.host
}

/// Those in line for whom nobody waits any more, by their numbers.
#[must_use]
pub fn left(jobs: &[Job]) -> Vec<i64> {
	let waiting: Vec<&Job> =
		jobs.iter().filter(|it| it.began_at.is_none()).collect();
	let alive = processes::alive(&its_processes(waiting.iter().copied()));
	waiting
		.iter()
		.filter(|it| !is_waited_at(it, &alive))
		.map(|it| it.id)
		.collect()
}

/// The runners of jobs, and the processes that watch them.
pub(crate) fn its_processes<'a>(
	jobs: impl Iterator<Item = &'a Job>,
) -> Vec<&'a str> {
	jobs.flat_map(|it| [it.runner.as_deref(), it.watcher.as_deref()])
		.flatten()
		.collect()
}

/// Whether anybody waits at a place in line, by which of its processes are
/// there: its runner, and whoever watches it, unless it goes on by itself.
pub(crate) fn is_waited_at(job: &Job, alive: &HashSet<String>) -> bool {
	job.runner.as_ref().is_some_and(|it| alive.contains(it))
		&& job.watcher.as_ref().is_none_or(|it| alive.contains(it))
}

/// What a job lacks because of others than foreman's jobs, as a session reads
/// it, from the word that the record has: that they use it, and never who or how
/// much, which is the person's to see.
pub(crate) fn used_by_others(lack: &str) -> &str {
	match lack {
		"memory" => "memory that other programs hold",
		"cores" => "cores that other programs use",
		"memory and cores" => "memory and cores that other programs use",
		_ => lack,
	}
}

/// What a waiting job waits for, in words: `for 2 cores, 1 free`.
///
/// Where others than foreman's jobs use it, the line has how much the rule
/// wants to be free, which may be less than what the job takes, and no second
/// figure. What is kept for foreman's jobs at work is left out on purpose: the
/// job waits while the others hold more than all there is without the reserve,
/// the need and what is kept, so the sum of these tells how much they hold.
#[must_use]
pub fn waits_for(job: &Job, all: &[Job], settings: &Settings) -> String {
	let room = room(settings);
	let there: Vec<&Job> = all
		.iter()
		.filter(|it| it.began_at.is_some() && is_in_way(it, job))
		.collect();
	if let Some(lack) = &job.busy {
		if lack == LOW {
			return format!("for {lack}: macOS says that it is short");
		}
		let mut need = Vec::new();
		if lack.starts_with("memory") {
			let free = room.free_for(job).div_ceil(1 << 30);
			let mut words = format!("{free} GB");
			// A limit is no guess. Of a `--gb` of just this much the record does
			// not tell, so the words are true of that as well.
			if job.expects == runner::USUAL_BYTES && job.most_bytes.is_none() {
				let guess = job.expects >> 30;
				// As they are read: both may be the same once rounded.
				if free < guess {
					let _ = write!(words, " of {guess} GB");
				}
				words += " (foreman's guess unless --gb said so; --gb tells \
				          better)";
			}
			need.push(words);
		}
		if lack.ends_with("cores") {
			let wants = usize::try_from(room.cores_for(job.cores)).unwrap_or(0);
			need.push(crate::text::counted(wants, "core"));
		}
		return format!(
			"for {}: needs {}",
			used_by_others(lack),
			need.join(" and ")
		);
	}
	if there.is_empty() {
		return "for its turn".into();
	}
	if !job.host.is_empty() && there.iter().any(|it| it.host == job.host) {
		return "for the job that is there".into();
	}
	if let Some(alone) = there.iter().find(|it| it.is_alone) {
		// A piece of another project may have the name of one here.
		return if alone.project == job.project {
			format!("for {}, which runs alone", line(&alone.title()))
		} else {
			"for a job of another project, which runs alone".into()
		};
	}
	if job.is_alone {
		let count = crate::text::counted(there.len(), "job");
		return format!("to be alone, for {count} to end");
	}
	let held: u64 = there
		.iter()
		.map(|it| it.expects.min(room.memory).max(it.held))
		.fold(0, u64::saturating_add);
	let cores: u64 = there
		.iter()
		.map(|it| it.cores.min(room.cores))
		.fold(0, u64::saturating_add);
	let (needs, wants) =
		(job.expects.min(room.memory), job.cores.min(room.cores));
	let mut short = Vec::new();
	if held.saturating_add(needs) > room.memory {
		short.push(format!(
			"{} GB, {} free",
			needs.div_ceil(1 << 30),
			room.memory.saturating_sub(held) >> 30
		));
	}
	if wants > 0 && cores.saturating_add(wants) > room.cores {
		let count = usize::try_from(wants).unwrap_or(0);
		short.push(format!(
			"{}, {} free",
			crate::text::counted(count, "core"),
			room.cores.saturating_sub(cores)
		));
	}
	if short.is_empty() {
		// There is room, but another came before it.
		"for its turn, behind a job that waits".into()
	} else {
		format!("for {}", short.join(" and "))
	}
}

/// Whether a job may start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
	/// It is marked as running.
	Its,
	/// It is not its turn yet.
	Waits,
	/// It would be, but something that is not foreman's uses what it needs.
	Busy,
	/// It would be, but a job would be ended now for want of memory. This is
	/// waited out, however long it takes.
	Low,
}

/// Starts a job for its runner, if it is its turn, and says whether it was.
/// `used` is how much of the computer is in use, by whatever; `None` where that
/// is not to count, or no longer.
///
/// # Errors
/// That the record could not be read or written.
pub fn take_turn(
	store: &mut Store,
	(id, runner): (i64, &str),
	room: Room,
	used: Option<Used>,
	now: Moment,
) -> Result<Turn> {
	let write = store.write()?;
	let open = job::open(&write)?;
	let (running, waiting): (Vec<_>, Vec<_>) =
		open.into_iter().partition(|job| job.began_at.is_some());
	let others = waiting.iter().filter(|job| job.id != id);
	let alive = processes::alive(&its_processes(others));
	let mut claims = [Vec::new(), Vec::new()];
	for job in &running {
		claims[0].push(claim_of(&write, job, room)?);
	}
	for job in &waiting {
		// At a kept place nobody waits, who could start or hold others up.
		let is_there = job.id == id || is_waited_at(job, &alive);
		if is_there {
			claims[1].push(claim_of(&write, job, room)?);
		}
	}
	let turns = turns(&claims[1], &claims[0], room, used);
	let lack = turns.lack.iter().find(|it| it.0 == id).map(|it| it.1);
	let mut is_mine = turns.may.contains(&id);
	// One that starts though the computer is busy still says for what it waited,
	// but none starts while memory is so short.
	let was = waiting.iter().find(|it| it.id == id);
	let was = was.and_then(|it| it.busy.as_deref());
	let is_anyway = is_mine && used.is_none() && was != Some(LOW);
	let is = lack.map(Lack::words);
	if was != is && !is_anyway {
		write.execute(
			"UPDATE jobs SET busy = ?2 WHERE id = ?1 AND runner IS ?3",
			params![id, is, runner],
		)?;
	}
	if is_mine {
		// Whoever came back for the place has another runner do it.
		is_mine = write.execute(
			"UPDATE jobs SET began_at = ?2 WHERE id = ?1 AND runner IS ?3",
			params![id, now.0, runner],
		)? > 0;
	}
	write.commit()?;
	Ok(match lack {
		_ if is_mine => Turn::Its,
		Some(lack) if lack.is_low => Turn::Low,
		Some(_) => Turn::Busy,
		None => Turn::Waits,
	})
}

/// Ends what is left of jobs whose runner is gone, and gives up places in line
/// that nobody came back to. Every use of the program does this.
///
/// # Errors
/// That the record could not be read or written.
pub fn tidy(store: &mut Store, now: Moment) -> Result<()> {
	let open = job::open(store.read())?;
	if open.is_empty() {
		return Ok(());
	}
	let runners: Vec<&str> = open
		.iter()
		.filter_map(|job| job.runner.as_deref())
		.collect();
	let alive = processes::alive(&runners);
	for job in &open {
		if job.runner.as_ref().is_some_and(|it| alive.contains(it)) {
			continue;
		}
		if job.began_at.is_some() {
			if !job.is_here() && has_token(store.read(), job.id)? {
				// It goes on there: another runner asks after it, of those
				// that are started now the first.
				let words = ["take-up".to_owned(), job.id.to_string()];
				let _ = watcher::detached(&std::env::temp_dir(), &words);
				continue;
			}
			if let Some(process) = &job.process {
				processes::end_left(process);
			}
			close(store, job, EndedBy::CutOff, now)?;
			continue;
		}
		let seen = job.waits_seen_at.unwrap_or(job.asked_at);
		// Nobody asks again for one that was handed over.
		let is_handed: bool = store.read().query_row(
			"SELECT EXISTS (SELECT 1 FROM handoffs WHERE job = ?1)",
			[job.id],
			|row| row.get(0),
		)?;
		if is_handed || now.seconds_since(seen) > KEPT_SECONDS {
			close(store, job, EndedBy::GivenUp, now)?;
		}
	}
	Ok(())
}

/// Whether the foreman on another computer has a job, or is about to: it is
/// noted right after the code was sent there.
pub(crate) fn has_token(read: &Connection, id: i64) -> Result<bool> {
	let asked = "SELECT token IS NOT NULL FROM jobs WHERE id = ?1";
	Ok(read.query_row(asked, [id], |row| row.get(0))?)
}

/// Ends a job in the record that no runner ends: for this reason, unless there is
/// one already.
fn close(store: &mut Store, job: &Job, by: EndedBy, now: Moment) -> Result<()> {
	let write = store.write()?;
	// Several programs may see it at once.
	let count = write.execute(
		&format!(
			"UPDATE jobs SET ended_at = ?2, ended_by = {}, held = 0
			 WHERE id = ?1 AND ended_at IS NULL AND runner IS ?4",
			job::KEPT_REASON
		),
		params![job.id, now.0, by.name(), job.runner],
	)?;
	if count > 0 && by == EndedBy::CutOff {
		let by = job::find(&write, job.id)?.ended_by.unwrap_or(by);
		let parts = job.subject.as_ref().map(crate::piece::Subject::parts);
		happened::note(
			&write,
			&job.project,
			parts.unwrap_or((None, None)),
			now,
			"job ended",
			&format!("{}: {}", job.title(), by.words()),
		)?;
	}
	write.commit()?;
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	/// What there is to share in these tests.
	const ROOM: Room = Room {
		memory: 100,
		cores: 8,
	};

	/// Which may start, where nothing else uses the computer.
	fn next(waiting: &[Claim], running: &[Claim], room: Room) -> Vec<i64> {
		turns(waiting, running, room, None).may
	}

	/// A job on this computer that needs so much of 100.
	fn claim(id: i64, needs: u64) -> Claim {
		Claim {
			id,
			name: String::new(),
			is_here: true,
			needs,
			sure: needs,
			held: 0,
			had: 0,
			cores: 0,
			is_alone: false,
			takes: 100,
			over_in: 50,
			ends_in: None,
		}
	}

	/// The same, which wants the computer to itself.
	fn alone(id: i64) -> Claim {
		Claim {
			is_alone: true,
			..claim(id, 10)
		}
	}

	/// The same, running, which ends in so many seconds.
	fn ending(id: i64, needs: u64, ends_in: u64) -> Claim {
		Claim {
			ends_in: Some(ends_in),
			..claim(id, needs)
		}
	}

	#[test]
	fn they_start_in_the_order_they_came_as_far_as_there_is_room() {
		let waiting = [claim(1, 40), claim(2, 40), claim(3, 40), claim(4, 5)];
		assert_eq!(next(&waiting, &[], ROOM), [1, 2]);
		assert_eq!(next(&waiting[2..], &[claim(1, 40)], ROOM), [3, 4]);
		assert_eq!(next(&[], &[], ROOM), [0_i64; 0]);
	}

	#[test]
	fn cores_are_shared_as_memory_is() {
		let cores = |id, cores| Claim {
			cores,
			..claim(id, 10)
		};
		let waiting = [cores(1, 4), cores(2, 3), cores(3, 2)];
		assert_eq!(next(&waiting, &[], ROOM), [1, 2]);
		assert_eq!(next(&waiting[2..], &[cores(1, 7)], ROOM), [0_i64; 0]);
		// One that nobody knows the cores of is held up by none.
		assert_eq!(next(&[claim(4, 10)], &[cores(1, 8)], ROOM), [4]);
		// It could start once the one with the most is over, and what is over
		// before that goes ahead.
		let running = [
			Claim {
				cores: 7,
				..ending(8, 10, 100)
			},
			Claim {
				cores: 1,
				..ending(9, 10, 5)
			},
		];
		let waiting = [cores(1, 4), claim(2, 10)];
		assert_eq!(next(&waiting, &running, ROOM), [2]);
	}

	#[test]
	fn one_that_needs_more_than_there_is_runs_by_itself() {
		assert_eq!(next(&[claim(1, 900), claim(2, 1)], &[], ROOM), [1]);
		let running = [claim(9, 1)];
		assert_eq!(next(&[claim(1, 900)], &running, ROOM), [0_i64; 0]);
	}

	#[test]
	fn alone_waits_for_all_and_holds_back_what_comes_after() {
		let waiting = [alone(1), claim(2, 10)];
		assert_eq!(next(&waiting, &[claim(9, 10)], ROOM), [0_i64; 0]);
		assert_eq!(next(&waiting, &[], ROOM), [1]);
		assert_eq!(next(&waiting[1..], &[alone(1)], ROOM), [0_i64; 0]);
	}

	#[test]
	fn one_goes_ahead_only_if_it_is_over_before_the_other_could_start() {
		let waiting = [alone(1), claim(2, 10)];
		// Its own limit is 100 seconds.
		assert_eq!(next(&waiting, &[ending(9, 10, 100)], ROOM), [2]);
		assert_eq!(next(&waiting, &[ending(9, 10, 99)], ROOM), [0_i64; 0]);
		// Nobody knows when the running one ends.
		let unknown = |over_in| Claim {
			over_in,
			..claim(9, 10)
		};
		assert_eq!(next(&waiting, &[unknown(99)], ROOM), [0_i64; 0]);
		// Only a short one goes by the limit of what runs.
		assert_eq!(next(&waiting, &[unknown(9000)], ROOM), [2]);
		let long = Claim {
			takes: SHORT + 1,
			..claim(3, 10)
		};
		let after = [alone(1), long];
		assert_eq!(next(&after, &[unknown(9000)], ROOM), [0_i64; 0]);
		assert_eq!(next(&after, &[ending(9, 10, 9000)], ROOM), [3]);
		// The first could start once the shorter of the two is over.
		let running = [ending(8, 50, 60), ending(9, 40, 500)];
		let waiting = [claim(1, 50), claim(2, 10)];
		assert_eq!(next(&waiting, &running, ROOM), [0_i64; 0]);
	}

	/// So much of 120 is free, and so many cores are in use.
	fn used(free: u64, cores: u64) -> Option<Used> {
		Some(Used {
			total: 120,
			free,
			cores: Some(cores * 1000 + 900),
			level: None,
		})
	}

	/// Which may start, and which would but for others.
	fn with(
		waiting: &[Claim],
		running: &[Claim],
		used: Option<Used>,
	) -> (Vec<i64>, Vec<(i64, &'static str)>) {
		let turns = turns(waiting, running, ROOM, used);
		let lack = turns.lack.iter().map(|it| (it.0, it.1.words()));
		(turns.may, lack.collect())
	}

	#[test]
	fn a_job_waits_for_memory_that_is_really_free() {
		// 10 of it stay free.
		assert_eq!(with(&[claim(1, 40)], &[], used(50, 0)), (vec![1], vec![]));
		let lacks = (vec![], vec![(1, "memory")]);
		assert_eq!(with(&[claim(1, 40)], &[], used(49, 0)), lacks);
		// What a running one still grows by is not free either, and what it has
		// is not counted twice.
		let running = |held| Claim {
			held,
			..claim(9, 30)
		};
		assert_eq!(with(&[claim(1, 40)], &[running(0)], used(79, 0)), lacks);
		let may = (vec![1], vec![]);
		assert_eq!(with(&[claim(1, 40)], &[running(0)], used(80, 0)), may);
		assert_eq!(with(&[claim(1, 40)], &[running(30)], used(50, 0)), may);
		// Two that start at once share what there is.
		let two = [claim(1, 20), claim(2, 25)];
		let first = (vec![1], vec![(2, "memory")]);
		assert_eq!(with(&two, &[], used(50, 0)), first);
	}

	#[test]
	fn none_starts_that_would_be_ended_for_want_of_memory() {
		let warned = |free, level| {
			used(free, 0).map(|it| Used {
				level: Some(level),
				..it
			})
		};
		let may = (vec![1], vec![]);
		let low = (vec![], vec![(1, LOW)]);
		// While macOS warns, 20 of it stay free, and not 10.
		let one = [claim(1, 40)];
		assert_eq!(with(&one, &[], warned(50, 1)), may);
		assert_eq!(with(&one, &[], warned(60, 2)), may);
		let lacks = (vec![], vec![(1, "memory")]);
		assert_eq!(with(&one, &[], warned(59, 2)), lacks);
		// With less free, whatever it needs; critical alone is no reason.
		let small = [claim(1, 0)];
		assert_eq!(with(&small, &[], warned(20, 2)), may);
		assert_eq!(with(&small, &[], warned(19, 2)), low);
		assert_eq!(with(&small, &[], warned(20, 4)), may);
		assert_eq!(with(&small, &[], warned(19, 4)), low);
		assert_eq!(with(&one, &[], warned(60, 4)), may);
		// Another computer has memory of its own.
		let there = Claim {
			name: "winbox".into(),
			is_here: false,
			..claim(1, 60)
		};
		assert_eq!(with(&[there], &[], warned(0, 4)), may);
	}

	#[test]
	fn a_job_waits_for_cores_that_others_leave() {
		let cores = |id, cores| Claim {
			cores,
			..claim(id, 1)
		};
		let may = (vec![1], vec![]);
		let lacks = (vec![], vec![(1, "cores")]);
		assert_eq!(with(&[cores(1, 4)], &[], used(100, 4)), may);
		assert_eq!(with(&[cores(1, 4)], &[], used(100, 5)), lacks);
		// One that wants all does not wait until nothing at all runs.
		assert_eq!(with(&[cores(1, 8)], &[], used(100, 2)), may);
		assert_eq!(with(&[cores(1, 8)], &[], used(100, 3)), lacks);
		// What foreman's jobs use is no use by others.
		assert_eq!(with(&[cores(1, 4)], &[cores(9, 4)], used(100, 4)), may);
		let busy = Claim {
			had: 7,
			..claim(9, 1)
		};
		assert_eq!(with(&[cores(1, 4)], &[busy], used(100, 7)), may);
		// Nobody knows what it wants, or what is in use.
		assert_eq!(with(&[cores(1, 0)], &[], used(100, 8)), may);
		let unknown = used(100, 8).map(|it| Used { cores: None, ..it });
		assert_eq!(with(&[cores(1, 8)], &[], unknown), may);
	}

	/// The line names just the figure by which the rule waits: a job begins with
	/// so much free, and not with a little less.
	#[test]
	fn a_job_begins_once_as_much_is_free_as_its_line_says() {
		let gb = 1_u64 << 30;
		let settings = Settings {
			share: Some(24 * gb),
			cores: Some(12),
			..Settings::default()
		};
		let room = room(&settings);
		let held = tempfile::tempdir().expect("a folder is made");
		// What is free in GB, and how many cores others use.
		let used = |free: u64, cores: u64| Used {
			total: 24 * gb,
			free: free * gb,
			cores: Some(cores * 1000),
			level: None,
		};
		let spared = used(0, 0).spared() / gb;
		let guess = "(foreman's guess unless --gb said so; --gb tells better)";
		let (capped, whole) =
			(format!("4 GB of 8 GB {guess}"), format!("8 GB {guess}"));
		// What it expects and is held to, its cores, whether the same passed
		// before, the memory or the cores that it waits for, and the words.
		let cases = [
			(8, None, 0, false, (4, 0), capped.as_str()),
			(8, Some(8), 0, false, (4, 0), "4 GB"),
			(8, None, 0, true, (8, 0), whole.as_str()),
			(6, None, 0, false, (6, 0), "6 GB"),
			(1, None, 5, false, (0, 5), "5 cores"),
			(1, None, 12, false, (0, 9), "9 cores"),
		];
		for (at, (expects, most, cores, is_known, wants, need)) in
			cases.into_iter().enumerate()
		{
			let file = held.path().join(format!("{at}.db"));
			let mut store = Store::open(&file).expect("opens");
			let write = store.write().expect("it is written");
			let insert = "INSERT INTO jobs (project, kind, command, folder,
				expects, most_bytes, cores, is_alone, most_seconds, asked_at,
				runner, ended_at, exit)
				VALUES ('p', 'build', 'x', '/', ?1, ?2, ?3, 0, 1, 1, 'r', ?4,
				?5)";
			let bytes = |count: u64| i64::try_from(count * gb).expect("fits");
			let cores = i64::from(cores);
			let (expects, most) = (bytes(expects), most.map(bytes));
			let row = params![expects, most, cores, None::<i64>, None::<i64>];
			write.execute(insert, row).expect("it is there");
			if is_known {
				let row = params![expects, most, cores, 1, 0];
				write.execute(insert, row).expect("it is there");
			}
			write.commit().expect("it is kept");
			let mut look = |free, others| {
				let used = Some(used(free, others));
				let turn =
					take_turn(&mut store, (1, "r"), room, used, Moment(1))
						.expect("it is told");
				let job = job::find(store.read(), 1).expect("it is there");
				(turn, job)
			};
			// As much as does, and a little less.
			let (just, short) = if wants.1 == 0 {
				((spared + wants.0, 0), (spared + wants.0 - 1, 0))
			} else {
				((24, 12 - wants.1), (24, 13 - wants.1))
			};
			let (turn, job) = look(short.0, short.1);
			assert_eq!(turn, Turn::Busy, "{need}");
			let said = waits_for(&job, &[], &settings);
			assert!(said.ends_with(&format!(": needs {need}")), "{said}");
			assert_eq!(look(just.0, just.1).0, Turn::Its, "{need}");
		}
	}

	#[test]
	fn one_that_waits_for_others_use_holds_nobody_up() {
		let waiting = [claim(1, 60), claim(2, 10)];
		let some = (vec![2], vec![(1, "memory")]);
		assert_eq!(with(&waiting, &[], used(30, 0)), some);
		// It is told of only where there is room among foreman's own.
		let running = [ending(9, 50, 500)];
		assert_eq!(
			with(&waiting[..1], &running, used(30, 0)),
			(vec![], vec![])
		);
		// On another computer none of it matters.
		let there = Claim {
			name: "winbox".into(),
			is_here: false,
			..claim(1, 60)
		};
		assert_eq!(with(&[there], &[], used(0, 8)), (vec![1], vec![]));
	}

	#[test]
	fn another_computer_has_a_line_of_its_own_for_one_at_a_time() {
		let on = |id| Claim {
			name: "winbox".into(),
			is_here: false,
			..claim(id, 1)
		};
		assert_eq!(next(&[on(1), on(2)], &[alone(9)], ROOM), [1]);
		assert_eq!(next(&[on(2), claim(3, 1)], &[on(1)], ROOM), [3]);
	}

	/// A record with these jobs, numbered from 1 on and in line in that order,
	/// each as its own part of an `UPDATE` sets it. This process stands for the
	/// runner of each.
	fn record(folder: &tempfile::TempDir, jobs: &[&str]) -> Store {
		let path = folder.path().join("x.db");
		let mut store = Store::open(&path).expect("it opens");
		let runner = processes::own().expect("it has a name");
		let write = store.write().expect("it is written");
		for (id, set) in (1_i64..).zip(jobs) {
			let insert = "INSERT INTO jobs (id, project, kind, command, folder,
					expects, is_alone, most_seconds, asked_at, waits_seen_at,
					runner)
				VALUES (?1, 'p', 'build', 'x', '/', 10, 0, 6000, ?1, 1, ?2)";
			write.execute(insert, params![id, runner]).expect("put");
			let set = format!("UPDATE jobs SET {set} WHERE id = ?1");
			write.execute(&set, [id]).expect("it is set");
		}
		write.commit().expect("it is kept");
		store
	}

	/// Whether a job of such a record begins, when it asks.
	fn begins(store: &mut Store, id: i64) -> bool {
		let runner = processes::own().expect("it has a name");
		let turn = take_turn(store, (id, &runner), ROOM, None, Moment(1));
		turn.expect("it is told") == Turn::Its
	}

	/// The memory that it holds is this computer's, whatever it is called.
	#[test]
	fn a_job_here_under_another_name_takes_room_here() {
		let folder = tempfile::tempdir().expect("a folder is made");
		let runs = "host = 'ci', process = 'x', began_at = 1, expects = 60";
		let jobs = [runs, "expects = 60", "is_alone = 1", "expects = 40"];
		let mut store = record(&folder, &jobs);
		assert!(!begins(&mut store, 2) && !begins(&mut store, 3));
		// Nor does it begin beside one that leaves it no room.
		let folder = tempfile::tempdir().expect("a folder is made");
		let waits = "host = 'ci', process = '', expects = 60";
		let jobs = ["began_at = 1, expects = 60", waits, "expects = 10"];
		let mut store = record(&folder, &jobs);
		assert!(!begins(&mut store, 2), "there is no room for it");
		assert!(!begins(&mut store, 3), "it came after one that waits");
	}

	/// What waits only for its name could not use the room that is free.
	#[test]
	fn jobs_of_one_name_take_turns_and_hold_up_no_other() {
		let folder = tempfile::tempdir().expect("a folder is made");
		let jobs = [
			"host = 'ci', process = 'x', began_at = 1",
			"host = 'ci', process = '', is_alone = 1",
			"host = 'cd', process = ''",
			"expects = 60",
		];
		let mut store = record(&folder, &jobs);
		assert!(!begins(&mut store, 2), "one of its name runs");
		assert!(begins(&mut store, 4), "nobody else waits for a name");
		assert!(begins(&mut store, 3), "nobody has its name");
	}

	/// By what it is known there is in the record only once it was sent, which
	/// may take minutes.
	#[test]
	fn a_job_that_is_being_sent_away_takes_nothing_here() {
		let folder = tempfile::tempdir().expect("a folder is made");
		let sent = "host = 'pc', began_at = 1, is_alone = 1, held = 90";
		let jobs = [sent, "host = 'pc', is_alone = 1", "expects = 60"];
		let mut store = record(&folder, &jobs);
		assert!(begins(&mut store, 3), "both are another computer's");
		assert!(!begins(&mut store, 2), "one of its name runs");
	}

	/// Whoever finds that a runner is gone knows no more of why than what stands
	/// there. The person's stop in a view of an older version gives no reason.
	#[test]
	fn a_runner_that_is_gone_leaves_the_reason_that_was_given() {
		let folder = tempfile::tempdir().expect("a folder is made");
		let runs = "began_at = 1, runner = '999999999:1 x'";
		let waits = "runner = '999999999:1 x'";
		let asked = "stop_asked_at = 1";
		let jobs = [
			format!("{runs}, {asked}, ended_by = 'low'"),
			format!("{runs}, {asked}, ended_by = 'session'"),
			format!("{runs}, {asked}"),
			runs.to_owned(),
			format!("{waits}, {asked}"),
			waits.to_owned(),
		];
		let jobs: Vec<&str> = jobs.iter().map(String::as_str).collect();
		let mut store = record(&folder, &jobs);
		tidy(&mut store, Moment::now()).expect("it is tidied");
		let by: Vec<_> = (1..=6)
			.map(|id| job::find(store.read(), id).expect("a job").ended_by)
			.collect();
		let expected = [
			EndedBy::Low,
			EndedBy::Session,
			EndedBy::Person,
			EndedBy::CutOff,
			EndedBy::Person,
			EndedBy::GivenUp,
		];
		assert_eq!(by, expected.map(Some));
		let told = happened::last(store.read(), "p", None, 9).expect("told");
		let mut told: Vec<_> = told.into_iter().map(|it| it.detail).collect();
		told.sort();
		let mut expected: Vec<_> = expected[..4]
			.iter()
			.map(|by| format!("build: {}", by.words()))
			.collect();
		expected.sort();
		assert_eq!(told, expected);
	}
}
