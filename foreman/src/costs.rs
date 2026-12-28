//! What work costs where Claude is billed by use, and the budget for it.
//!
//! Claude Code gives each session an estimate of what it has cost so far, its
//! agents' part included. Here what each reading adds is kept by session,
//! project and day. It is never the bill.

use std::{collections::BTreeMap, fmt};

use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;

use crate::{
	piece::PieceId, project::name as project_name, settings::Settings,
	text::Moment, trouble::Result,
};

/// The most that one reading may say, in dollars: more is a mistake, and would
/// spoil every sum.
const MOST: f64 = 1e9;

/// An amount of money, in millionths of a dollar, so that sums are exact.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Cost(pub i64);

impl Cost {
	/// So many dollars; none where that is no amount.
	#[must_use]
	pub fn of(dollars: f64) -> Self {
		if !dollars.is_finite() || !(0.0..=MOST).contains(&dollars) {
			return Self(0);
		}
		// Through its digits, for a cast would hide what does not fit.
		Self(format!("{:.0}", dollars * 1e6).parse().unwrap_or(0))
	}

	/// So many whole dollars.
	fn whole(dollars: u64) -> Self {
		let dollars = i64::try_from(dollars).unwrap_or(i64::MAX);
		Self(dollars.saturating_mul(1_000_000))
	}
}

impl std::iter::Sum for Cost {
	fn sum<I: Iterator<Item = Self>>(all: I) -> Self {
		Self(all.fold(0, |sum, it| sum.saturating_add(it.0)))
	}
}

/// In dollars and cents: `$3.07`, `$1,204.50`.
impl fmt::Display for Cost {
	fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
		if (1..5_000).contains(&self.0) {
			return write!(to, "under $0.01");
		}
		let cents = (self.0.max(0) + 5_000) / 10_000;
		let digits = (cents / 100).to_string();
		let mut whole = String::new();
		for (at, digit) in digits.chars().enumerate() {
			if at > 0 && (digits.len() - at).is_multiple_of(3) {
				whole.push(',');
			}
			whole.push(digit);
		}
		write!(to, "${whole}.{:02}", cents % 100)
	}
}

/// What a session tells of its cost.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Told {
	/// What it has cost so far, in dollars.
	pub usd: f64,
	/// What it had cost when the plugin first asked.
	pub since: f64,
	/// When that was, by which one run of the plugin is told from another.
	pub run: i64,
	/// Whether a model without a known price is in it.
	#[serde(default)]
	pub is_unsure: bool,
}

/// What a reading adds to what is known: the last one, with its run, if there
/// is one. `since` is what there was before the run.
const fn added(last: Option<(Cost, i64)>, now: Cost, told: (Cost, i64)) -> i64 {
	let (since, run) = told;
	let more = match last {
		// An older reading may arrive late.
		Some((last, of)) if of >= run => now.0 - last.0,
		// Another run goes on from the total, or that began anew.
		Some((last, _)) if since.0 >= last.0 => now.0 - last.0,
		Some(_) => now.0,
		None => now.0 - since.0,
	};
	if more > 0 { more } else { 0 }
}

/// Takes what a session told of its cost.
///
/// # Errors
/// That it could not be read or written.
pub fn take(
	write: &Connection,
	(project, session): (&str, &str),
	told: Told,
	now: Moment,
) -> Result<()> {
	let (usd, since) = (Cost::of(told.usd), Cost::of(told.since));
	let last: Option<(Cost, i64)> = write
		.query_row(
			"SELECT total, run FROM cost_seen WHERE session = ?1",
			[session],
			|row| Ok((Cost(row.get(0)?), row.get(1)?)),
		)
		.optional()?;
	let more = added(last, usd, (since, told.run));
	let is_new_run = last.is_none_or(|(_, run)| told.run > run);
	if more == 0 && !is_new_run {
		return Ok(());
	}
	write.execute(
		"INSERT OR REPLACE INTO cost_seen (session, total, run)
		 VALUES (?1, ?2, ?3)",
		params![session, usd.0, told.run],
	)?;
	write.execute(
		"INSERT INTO costs (session, project, day, amount, is_unsure)
		 VALUES (?1, ?2, ?3, ?4, ?5)
		 ON CONFLICT (session, project, day) DO UPDATE SET
			amount = amount + ?4, is_unsure = is_unsure OR ?5",
		params![session, project, now.day(), more, told.is_unsure],
	)?;
	Ok(())
}

/// Takes what an agent has cost so far, as a run of the plugin read it.
///
/// # Errors
/// That it could not be read or written.
pub fn take_agent(
	write: &Connection,
	id: &str,
	usd: f64,
	run: i64,
) -> Result<()> {
	let usd = Cost::of(usd);
	let last: Option<Option<(Cost, i64)>> = write
		.query_row(
			"SELECT cost_total, cost_run FROM agents WHERE id = ?1",
			[id],
			|row| {
				let total: Option<i64> = row.get(0)?;
				Ok(total.map(Cost).zip(row.get(1)?))
			},
		)
		.optional()?;
	let Some(last) = last else {
		return Ok(());
	};
	// Its own total says whether that went on or began anew.
	let since = if last.is_some() { usd } else { Cost(0) };
	let more = added(last, usd, (since, run));
	if more == 0 && last.is_some_and(|(_, of)| of >= run) {
		return Ok(());
	}
	write.execute(
		"UPDATE agents SET cost = COALESCE(cost, 0) + ?2, cost_total = ?3,
			cost_run = ?4 WHERE id = ?1",
		params![id, more, usd.0, run],
	)?;
	Ok(())
}

/// Whether anything was counted of a session.
///
/// # Errors
/// That it could not be read.
pub fn has_any(read: &Connection, session: &str) -> Result<bool> {
	Ok(read.query_row(
		"SELECT EXISTS (SELECT 1 FROM costs WHERE session = ?1)",
		[session],
		|row| row.get(0),
	)?)
}

/// Takes out what was counted of a session that a subscription pays for after
/// all.
///
/// # Errors
/// That it could not be written.
pub fn forget(write: &Connection, session: &str) -> Result<()> {
	write.execute("DELETE FROM costs WHERE session = ?1", [session])?;
	write.execute("DELETE FROM cost_seen WHERE session = ?1", [session])?;
	write.execute(
		"UPDATE agents SET cost = NULL, cost_total = NULL, cost_run = NULL
		 WHERE session = ?1",
		[session],
	)?;
	Ok(())
}

/// What is known of the cost of work.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Costs {
	/// Of today, in all projects.
	pub day: Cost,
	/// Of this month, likewise.
	pub month: Cost,
	/// Of this month, by project.
	pub projects: BTreeMap<String, Cost>,
	/// Of each session so far.
	pub sessions: BTreeMap<String, Cost>,
	/// Of each piece of the project so far, by the agents on it.
	pub pieces: BTreeMap<PieceId, Cost>,
	/// Whether a model without a known price is in this month's.
	pub is_unsure: bool,
}

/// Sums by a text.
fn sums(
	read: &Connection,
	asked: &str,
	of: &str,
) -> Result<BTreeMap<String, Cost>> {
	let mut asked = read.prepare_cached(asked)?;
	let rows =
		asked.query_map([of], |row| Ok((row.get(0)?, Cost(row.get(1)?))))?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// What is known for somebody who looks at a project; `None` where nothing was
/// billed by use this month.
///
/// # Errors
/// That it could not be read.
pub fn known(
	read: &Connection,
	project: &str,
	now: Moment,
) -> Result<Option<Costs>> {
	let month = now.month();
	let projects = sums(
		read,
		"SELECT project, SUM(amount) FROM costs
		 WHERE substr(day, 1, 7) = ?1 GROUP BY project",
		&month,
	)?;
	if projects.is_empty() {
		return Ok(None);
	}
	let day = sums(
		read,
		"SELECT day, SUM(amount) FROM costs WHERE day = ?1 GROUP BY day",
		&now.day(),
	)?;
	let sessions = sums(
		read,
		"SELECT session, SUM(amount) FROM costs WHERE project = ?1
		 GROUP BY session",
		project,
	)?;
	let mut asked = read.prepare_cached(
		"SELECT piece, SUM(cost) FROM agents WHERE project = ?1
			AND piece IS NOT NULL AND cost IS NOT NULL GROUP BY piece",
	)?;
	let pieces = asked
		.query_map([project], |row| {
			Ok((PieceId(row.get(0)?), Cost(row.get(1)?)))
		})?
		.collect::<rusqlite::Result<_>>()?;
	let is_unsure = read.query_row(
		"SELECT COALESCE(MAX(is_unsure), 0) FROM costs
		 WHERE substr(day, 1, 7) = ?1",
		[&month],
		|row| row.get(0),
	)?;
	Ok(Some(Costs {
		day: day.into_values().sum(),
		month: projects.values().copied().sum(),
		projects,
		sessions,
		pieces,
		is_unsure,
	}))
}

/// An amount in words, with the budget for it: `today $31.20 of $50.00`, and
/// whether that is reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spent {
	/// It in words.
	pub words: String,
	/// Whether there is a budget, and it is reached.
	pub is_reached: bool,
}

impl Costs {
	/// Today's and this month's, with their budgets.
	#[must_use]
	pub fn spent(&self, settings: &Settings, now: Moment) -> [Spent; 2] {
		let one = |name: &str, cost: Cost, budget: Option<u64>| {
			let budget = budget.map(Cost::whole);
			let of =
				budget.map_or_else(String::new, |most| format!(" of {most}"));
			Spent {
				words: format!("{name} {cost}{of}"),
				is_reached: budget.is_some_and(|most| cost >= most),
			}
		};
		[
			one("today", self.day, settings.day_dollars),
			one(&now.month_name(), self.month, settings.month_dollars),
		]
	}

	/// What kind of a number this is.
	#[must_use]
	pub const fn kind(&self) -> &'static str {
		if self.is_unsure {
			"estimated, a model without a known price in it"
		} else {
			"estimated"
		}
	}
}

/// The budgets that are reached and that this session did not say yet to
/// `whom`, which counts as said from then on. One that is raised and reached
/// again is said again.
///
/// # Errors
/// That it could not be read or written.
pub fn reached(
	write: &Connection,
	(project, session): (&str, &str),
	whom: &str,
	settings: &Settings,
	now: Moment,
) -> Result<Vec<String>> {
	let mut news = Vec::new();
	if settings.day_dollars.is_none() && settings.month_dollars.is_none() {
		return Ok(news);
	}
	let Some(costs) = known(write, project, now)? else {
		return Ok(news);
	};
	let periods = [
		(now.day(), settings.day_dollars),
		(now.month(), settings.month_dollars),
	];
	for (spent, (period, most)) in
		costs.spent(settings, now).iter().zip(periods)
	{
		let most = most.unwrap_or(0);
		let what = format!("budget {whom} {period} {most}");
		if spent.is_reached
			&& write.execute(
				"INSERT OR IGNORE INTO told (session, what) VALUES (?1, ?2)",
				[session, &what],
			)? > 0
		{
			news.push(spent.words.clone());
		}
	}
	Ok(news)
}

/// What was spent on the last days and by project this month, for the person.
///
/// # Errors
/// That it could not be read.
pub fn page(
	read: &Connection,
	settings: &Settings,
	now: Moment,
) -> Result<String> {
	let Some(costs) = known(read, "", now)? else {
		return Ok("Nothing was billed by use this month, as far as foreman \
		           knows. With a subscription there is nothing to show."
			.into());
	};
	let unsure = if costs.is_unsure {
		"; a model without a known price is in it"
	} else {
		""
	};
	let mut lines = vec![format!(
		"What Claude Code cost by its own estimate, not the bill{unsure}:"
	)];
	lines.extend(
		costs
			.spent(settings, now)
			.map(|it| format!("  {}", it.words)),
	);
	let table = |title: String, rows: Vec<(String, Cost)>| {
		let wide = rows.iter().map(|(name, _)| crate::text::width(name));
		let wide = wide.max().unwrap_or(0);
		let mut lines = vec![String::new(), title];
		for (name, cost) in rows {
			let gap = " ".repeat(wide - crate::text::width(&name));
			let cost = cost.to_string();
			lines.push(format!("  {name}{gap}  {cost:>11}"));
		}
		lines
	};
	let mut projects: Vec<(String, Cost)> = costs
		.projects
		.iter()
		.map(|(root, cost)| (project_name(root), *cost))
		.collect();
	projects.sort_by_key(|(_, cost)| std::cmp::Reverse(*cost));
	lines.extend(table(format!("By project, {}", now.month_name()), projects));
	let mut asked = read.prepare(
		"SELECT day, SUM(amount) FROM costs GROUP BY day
		 ORDER BY day DESC LIMIT 14",
	)?;
	let days = asked
		.query_map([], |row| Ok((row.get(0)?, Cost(row.get(1)?))))?
		.collect::<rusqlite::Result<_>>()?;
	lines.extend(table("By day, the last 14 with any".into(), days));
	Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn an_amount_is_written_in_dollars_and_cents() {
		let words = |dollars| Cost::of(dollars).to_string();
		assert_eq!(words(0.0), "$0.00");
		assert_eq!(words(0.004), "under $0.01");
		assert_eq!(words(3.066), "$3.07");
		assert_eq!(words(999.999), "$1,000.00");
		assert_eq!(words(1_234_567.5), "$1,234,567.50");
		for none in [-3.0, f64::NAN, f64::INFINITY, 1e12] {
			assert_eq!(Cost::of(none), Cost(0));
		}
	}

	#[test]
	fn a_reading_adds_what_is_new_and_never_twice() {
		let reads = |last: Option<(i64, i64)>, now, since, run| {
			let last = last.map(|(total, run)| (Cost(total), run));
			added(last, Cost(now), (Cost(since), run))
		};
		// The first: not what the session cost before.
		assert_eq!(reads(None, 12, 10, 1), 2);
		assert_eq!(reads(Some((12, 1)), 15, 10, 1), 3);
		// One that arrives late, of this run or the one before.
		assert_eq!(reads(Some((15, 1)), 12, 10, 1), 0);
		assert_eq!(reads(Some((20, 2)), 16, 10, 1), 0);
		// Another run goes on from the total, or that began anew.
		assert_eq!(reads(Some((15, 1)), 18, 16, 2), 3);
		assert_eq!(reads(Some((15, 1)), 4, 0, 2), 4);
	}
}
