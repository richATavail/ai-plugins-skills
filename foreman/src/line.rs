//! Whose turn it is: one line for all jobs of the computer, whatever project
//! they are of, and one for each other computer.
//!
//! Every waiting job asks once a second whether it may start, and decides by
//! the same rule from the same record. Whoever may, marks itself as running in
//! the same transaction, so two never take the same room.

use rusqlite::{Connection, params};

use crate::{
	happened,
	job::{self, EndedBy, Job},
	runner::processes,
	store::Store,
	text::Moment,
	trouble::Result,
};

/// For how long a place in line is kept once nobody waits at it.
const KEPT_SECONDS: u64 = 15 * 60;

/// A job as the rule sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claim {
	/// Its number.
	pub id: i64,
	/// The computer it is on; empty for this one.
	pub host: String,
	/// How much memory it takes: what it expects, or holds where that is more.
	pub needs: u64,
	/// Whether it wants the computer to itself.
	pub is_alone: bool,
	/// The longest it may run, in seconds.
	pub most_seconds: u64,
	/// In how many seconds from now it should end if it runs, by how long it
	/// took the last time; `None` where that is not known.
	pub ends_in: Option<u64>,
}

/// Which of the waiting jobs may start now. `waiting` is in the order they came.
///
/// They start in that order. One may go ahead of another that waits, if its own
/// time limit ends before that one could start anyway, which is known only while
/// it is known when each running job ends.
#[must_use]
pub fn next(waiting: &[Claim], running: &[Claim], share: u64) -> Vec<i64> {
	let mut running: Vec<Claim> = running.to_vec();
	let mut may = Vec::new();
	// For each computer, in how many seconds the first that waits could start.
	let mut held_up: Vec<(&str, Option<u64>)> = Vec::new();
	for claim in waiting {
		let there: Vec<&Claim> =
			running.iter().filter(|it| it.host == claim.host).collect();
		let is_free = there.is_empty();
		let taken: u64 =
			there.iter().map(|it| it.needs).fold(0, u64::saturating_add);
		// Another computer is one job's at a time. More than there is to share
		// is as good as alone.
		let fits = is_free
			|| (claim.host.is_empty()
				&& !claim.is_alone
				&& !there.iter().any(|it| it.is_alone)
				&& taken.saturating_add(claim.needs) <= share);
		let ahead: Vec<Option<u64>> = held_up
			.iter()
			.filter(|(host, _)| *host == claim.host)
			.map(|(_, starts_in)| *starts_in)
			.collect();
		let may_pass = ahead.iter().all(|starts_in| {
			starts_in.is_some_and(|starts_in| claim.most_seconds <= starts_in)
		});
		if fits && may_pass {
			may.push(claim.id);
			running.push(claim.clone());
		} else {
			let starts_in = starts_in(claim, &there, share);
			held_up.push((claim.host.as_str(), starts_in));
		}
	}
	may
}

/// In how many seconds a job could start, as the running ones end one after
/// another; `None` where one that it waits for may take any time.
fn starts_in(claim: &Claim, running: &[&Claim], share: u64) -> Option<u64> {
	let mut ends: Vec<(u64, u64)> = running
		.iter()
		.map(|it| Some((it.ends_in?, it.needs)))
		.collect::<Option<_>>()?;
	ends.sort_unstable();
	let wants_all = claim.is_alone || !claim.host.is_empty();
	let mut taken: u64 = ends
		.iter()
		.map(|(_, needs)| *needs)
		.fold(0, u64::saturating_add);
	for (at, needs) in &ends {
		taken = taken.saturating_sub(*needs);
		if !wants_all && taken.saturating_add(claim.needs) <= share {
			return Some(*at);
		}
	}
	Some(ends.last().map_or(0, |(at, _)| *at))
}

/// How long the last job took that did the same and passed, in seconds, and the
/// most memory it held.
///
/// # Errors
/// That it could not be read.
pub fn usual(
	read: &Connection,
	project: &str,
	command: &str,
	host: &str,
) -> Result<Option<(u64, u64)>> {
	let mut asked = read.prepare_cached(
		"SELECT ran_ms, peak FROM jobs WHERE project = ?1 AND command = ?2
			AND host = ?3 AND ended_at IS NOT NULL AND exit = 0
			AND ended_by IS NULL
		 ORDER BY ended_at DESC, id DESC LIMIT 1",
	)?;
	let mut rows = asked.query_map([project, command, host], |row| {
		Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
	})?;
	let unsigned = |number: i64| u64::try_from(number).unwrap_or(0);
	Ok(rows
		.next()
		.transpose()?
		.map(|(ran, peak)| (unsigned(ran) / 1000, unsigned(peak))))
}

/// What the rule sees of a job.
fn claim_of(read: &Connection, job: &Job, share: u64) -> Result<Claim> {
	let usual = usual(read, &job.project, &job.command, &job.host)?;
	Ok(Claim {
		id: job.id,
		host: job.host.clone(),
		needs: job.expects.min(share).max(job.held),
		is_alone: job.is_alone,
		most_seconds: job.most_seconds,
		ends_in: usual.map(|(took, _)| took.saturating_sub(job.ran_ms / 1000)),
	})
}

/// Starts a job, if it is its turn, and says whether it was.
///
/// # Errors
/// That the record could not be read or written.
pub fn take_turn(
	store: &mut Store,
	id: i64,
	share: u64,
	now: Moment,
) -> Result<bool> {
	let write = store.write()?;
	let open = job::open(&write)?;
	let (running, waiting): (Vec<_>, Vec<_>) =
		open.into_iter().partition(|job| job.began_at.is_some());
	let runners: Vec<&str> = waiting
		.iter()
		.filter(|job| job.id != id)
		.filter_map(|job| job.runner.as_deref())
		.collect();
	let alive = processes::alive(&runners);
	let mut claims = [Vec::new(), Vec::new()];
	for job in &running {
		claims[0].push(claim_of(&write, job, share)?);
	}
	for job in &waiting {
		// At a kept place nobody waits, who could start or hold others up.
		let is_there = job.id == id
			|| job.runner.as_ref().is_some_and(|it| alive.contains(it));
		if is_there {
			claims[1].push(claim_of(&write, job, share)?);
		}
	}
	let is_mine = next(&claims[1], &claims[0], share).contains(&id);
	if is_mine {
		write.execute(
			"UPDATE jobs SET began_at = ?2 WHERE id = ?1",
			params![id, now.0],
		)?;
	}
	write.commit()?;
	Ok(is_mine)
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
			if let Some(process) = &job.process {
				processes::end_left(process);
			}
			close(store, job, EndedBy::CutOff, now)?;
			continue;
		}
		let seen = job.waits_seen_at.unwrap_or(job.asked_at);
		if now.seconds_since(seen) > KEPT_SECONDS {
			close(store, job, EndedBy::GivenUp, now)?;
		}
	}
	Ok(())
}

/// Ends a job in the record that no runner ends.
fn close(store: &mut Store, job: &Job, by: EndedBy, now: Moment) -> Result<()> {
	let write = store.write()?;
	// Several programs may see it at once.
	let count = write.execute(
		"UPDATE jobs SET ended_at = ?2, ended_by = ?3, held = 0
		 WHERE id = ?1 AND ended_at IS NULL AND runner IS ?4",
		params![job.id, now.0, by.name(), job.runner],
	)?;
	if count > 0 && by == EndedBy::CutOff {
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

	/// A job on this computer that needs so much of 100.
	fn claim(id: i64, needs: u64) -> Claim {
		Claim {
			id,
			host: String::new(),
			needs,
			is_alone: false,
			most_seconds: 100,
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
		assert_eq!(next(&waiting, &[], 100), [1, 2]);
		assert_eq!(next(&waiting[2..], &[claim(1, 40)], 100), [3, 4]);
		assert_eq!(next(&[], &[], 100), [0_i64; 0]);
	}

	#[test]
	fn one_that_needs_more_than_there_is_runs_by_itself() {
		assert_eq!(next(&[claim(1, 900), claim(2, 1)], &[], 100), [1]);
		let running = [claim(9, 1)];
		assert_eq!(next(&[claim(1, 900)], &running, 100), [0_i64; 0]);
	}

	#[test]
	fn alone_waits_for_all_and_holds_back_what_comes_after() {
		let waiting = [alone(1), claim(2, 10)];
		assert_eq!(next(&waiting, &[claim(9, 10)], 100), [0_i64; 0]);
		assert_eq!(next(&waiting, &[], 100), [1]);
		assert_eq!(next(&waiting[1..], &[alone(1)], 100), [0_i64; 0]);
	}

	#[test]
	fn one_goes_ahead_only_if_it_is_over_before_the_other_could_start() {
		let waiting = [alone(1), claim(2, 10)];
		// Its own limit is 100 seconds.
		assert_eq!(next(&waiting, &[ending(9, 10, 100)], 100), [2]);
		assert_eq!(next(&waiting, &[ending(9, 10, 99)], 100), [0_i64; 0]);
		// Nobody knows when the running one ends.
		assert_eq!(next(&waiting, &[claim(9, 10)], 100), [0_i64; 0]);
		// The first could start once the shorter of the two is over.
		let running = [ending(8, 50, 60), ending(9, 40, 500)];
		let waiting = [claim(1, 50), claim(2, 10)];
		assert_eq!(next(&waiting, &running, 100), [0_i64; 0]);
	}

	#[test]
	fn another_computer_has_a_line_of_its_own_for_one_at_a_time() {
		let on = |id| Claim {
			host: "winbox".into(),
			..claim(id, 1)
		};
		assert_eq!(next(&[on(1), on(2)], &[alone(9)], 100), [1]);
		assert_eq!(next(&[on(2), claim(3, 1)], &[on(1)], 100), [3]);
	}
}
