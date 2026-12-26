//! Times as run IDs and `run.json` have them, in UTC to the second.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use jiff::{Timestamp, tz::TimeZone};

/// The seconds of a day.
const DAY: u64 = 24 * 60 * 60;

/// The date of a day counted from 1970, as year, month and day. By Howard
/// Hinnant's `civil_from_days`, for days since then.
const fn date(days: u64) -> (u64, u64, u64) {
	let shifted = days + 719_468;
	let (era, of_era) = (shifted / 146_097, shifted % 146_097);
	let year =
		(of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
	let of_year = of_era - (365 * year + year / 4 - year / 100);
	let from_march = (5 * of_year + 2) / 153;
	let day = of_year - (153 * from_march + 2) / 5 + 1;
	let month = if from_march < 10 {
		from_march + 3
	} else {
		from_march - 9
	};
	let year = year + era * 400 + if month <= 2 { 1 } else { 0 };
	(year, month, day)
}

/// A time as six numbers: year, month, day, hour, minute, second.
fn parts(time: SystemTime) -> [u64; 6] {
	let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
	let seconds = since.as_secs();
	let (year, month, day) = date(seconds / DAY);
	let of_day = seconds % DAY;
	[
		year,
		month,
		day,
		of_day / 3600,
		of_day / 60 % 60,
		of_day % 60,
	]
}

/// A time as `run.json` has it: `2026-01-11T00:00:00Z`.
pub(crate) fn written(time: SystemTime) -> String {
	let [year, month, day, hour, minute, second] = parts(time);
	format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// A time as a run's ID begins: `20260111T000000Z`.
pub(crate) fn compact(time: SystemTime) -> String {
	written(time).replace(['-', ':'], "")
}

/// How many whole days ago a run with this ID began; 0 where the ID does not
/// say, or says that it is yet to come.
pub(crate) fn age_in_days(run_id: &str, now: SystemTime) -> u64 {
	let given = run_id.split('-').next().unwrap_or_default();
	// Of times written alike the later is the greater, so it is sought by
	// halves: there is then one rule for dates here, and not two.
	if given.len() != 16 || !given.is_ascii() {
		return 0;
	}
	let (mut low, mut high) = (0, now);
	let now = high
		.duration_since(UNIX_EPOCH)
		.unwrap_or_default()
		.as_secs();
	let mut above = now + 1;
	while low < above {
		let middle = low + (above - low) / 2;
		high = UNIX_EPOCH + Duration::from_secs(middle);
		if compact(high).as_str() < given {
			low = middle + 1;
		} else {
			above = middle;
		}
	}
	let is_exact = compact(UNIX_EPOCH + Duration::from_secs(low)) == given;
	if is_exact {
		(now.saturating_sub(low)) / DAY
	} else {
		0
	}
}

/// Reads a time as `run.json` has it.
pub(crate) fn read(written: &str) -> Option<SystemTime> {
	written.parse::<Timestamp>().ok().map(Into::into)
}

/// When a run began, as its ID says.
pub(crate) fn began(run_id: &str) -> Option<SystemTime> {
	let given = run_id.split('-').next()?;
	let at: Timestamp = Some(given)
		.filter(|whole| whole.len() == 16 && whole.is_ascii())
		.and_then(|whole| {
			let [day, time] = [&whole[..8], &whole[8..]];
			let written = format!(
				"{}-{}-{}{}:{}:{}",
				&day[..4],
				&day[4..6],
				&day[6..],
				&time[..3],
				&time[3..5],
				&time[5..]
			);
			written.parse().ok()
		})?;
	Some(at.into())
}

/// A time as the person reads it, in their own zone: `Dec 23, 10:48 PM`, and
/// with the year when it is not this one.
pub(crate) fn label(
	time: SystemTime,
	now: SystemTime,
	zone: &TimeZone,
) -> String {
	let in_zone = |time| {
		let time = Timestamp::try_from(time).ok()?;
		Some(time.to_zoned(zone.clone()))
	};
	let (Some(at), Some(now)) = (in_zone(time), in_zone(now)) else {
		return String::new();
	};
	let form = if at.year() == now.year() {
		"%b %-d, %-I:%M %p"
	} else {
		"%b %-d, %Y, %-I:%M %p"
	};
	at.strftime(form).to_string()
}

#[cfg(test)]
mod tests {
	use super::*;

	/// By what `date -u -r <seconds>` prints.
	#[test]
	fn a_time_is_written_in_utc() {
		for (seconds, expected) in [
			(0, "1970-01-01T00:00:00Z"),
			(951_782_399, "2000-02-28T23:59:59Z"),
			(951_782_400, "2000-02-29T00:00:00Z"),
			(1_709_251_199, "2024-02-29T23:59:59Z"),
			(1_798_761_599, "2026-12-31T23:59:59Z"),
			(4_107_542_400, "2100-03-01T00:00:00Z"),
		] {
			let time = UNIX_EPOCH + Duration::from_secs(seconds);
			assert_eq!(written(time), expected);
		}
	}

	/// A run is as old as its ID says, and one without a date is not old.
	#[test]
	fn a_runs_age_is_in_its_id() {
		let now = UNIX_EPOCH + Duration::from_secs(1_768_089_600);
		assert_eq!(compact(now), "20260111T000000Z");
		for (id, age) in [
			("20260101T000000Z-aaa", 10),
			("20260110T000001Z-aaa", 0),
			("20260110T000000Z", 1),
			("20270101T000000Z-aaa", 0),
			("20261301T000000Z-aaa", 0),
			("20250230T000000Z-aaa", 0),
			("notes", 0),
			("", 0),
		] {
			assert_eq!(age_in_days(id, now), age, "{id}");
		}
	}

	/// The list tells reviews of one goal apart by when they were made.
	#[test]
	fn a_person_reads_when_a_run_began_in_their_own_time() {
		let zone = TimeZone::get("America/New_York").expect("it is known");
		let now = UNIX_EPOCH + Duration::from_secs(1_798_100_000);
		for (id, expected) in [
			("20261224T034800Z-aaa", "Dec 23, 10:48 PM"),
			("20250701T040500Z-aaa", "Jul 1, 2025, 12:05 AM"),
		] {
			let began = began(id).expect("it says when");
			assert_eq!(label(began, now, &zone), expected);
		}
		for id in [
			"",
			"notes",
			"20261301T000000Z-a",
			"2026122éT034800Z",
			"2026122éT03480Z",
		] {
			assert_eq!(began(id), None, "{id}");
		}
	}
}
