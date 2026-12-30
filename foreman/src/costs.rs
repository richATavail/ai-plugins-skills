//! What work costs where Claude is billed by use, and the budget for it.
//!
//! Claude Code gives each session an estimate of what it has cost so far, its
//! agents' part included. Here what each reading adds is kept by session,
//! project and day. It is never the bill.
//!
//! What was spent before foreman was there, and in chats that it does not watch,
//! comes from the files of Claude Code: see [`crate::spent`].

use std::{collections::BTreeMap, fmt, path::Path};

use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;

use crate::{
	piece::PieceId,
	project::name as project_name,
	settings::Settings,
	spent::sums::{self, Part},
	text::Moment,
	trouble::Result,
};

/// The most that one reading may say, in dollars: more is a mistake, and would
/// spoil every sum.
const MOST: f64 = 1e9;

/// For how long after the last amount costs are still shown: 31 days, in
/// milliseconds.
const LATELY: i64 = 31 * 24 * 60 * 60 * 1000;

/// How many months `foreman cost` lists.
const MONTHS: usize = 12;

/// How many days it lists.
const DAYS: usize = 14;

/// The months by name.
const NAMES: [&str; 12] = [
	"January",
	"February",
	"March",
	"April",
	"May",
	"June",
	"July",
	"August",
	"September",
	"October",
	"November",
	"December",
];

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
	pub(crate) fn whole(dollars: u64) -> Self {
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
	let usd = Cost::of(told.usd);
	// Each run by itself: a session may be open in two processes, of which each
	// goes on from the total that it began with.
	let last: Option<i64> = write
		.query_row(
			"SELECT total FROM cost_seen WHERE session = ?1 AND run = ?2",
			params![session, told.run],
			|row| row.get(0),
		)
		.optional()?;
	let more = usd.0 - last.unwrap_or(Cost::of(told.since).0);
	// An older reading may arrive late.
	if more < 0 || (more == 0 && last.is_some()) {
		return Ok(());
	}
	write.execute(
		"INSERT INTO cost_seen (session, run, total, since)
		 VALUES (?1, ?2, ?3, ?4)
		 ON CONFLICT (session, run) DO UPDATE SET total = ?3",
		params![session, told.run, usd.0, Cost::of(told.since).0],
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
	let more = match last {
		None => usd.0,
		// Another run goes on from the total, or that began anew.
		Some((last, of)) if run > of && usd < last => usd.0,
		// An older reading may arrive late.
		Some((last, _)) => (usd.0 - last.0).max(0),
	};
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
	/// Of the last month before this one that anything was billed in, with its
	/// name.
	pub earlier: Option<(String, Cost)>,
	/// Of this month, by project.
	pub projects: BTreeMap<String, Cost>,
	/// Of each session so far.
	pub sessions: BTreeMap<String, Cost>,
	/// Of each piece of the project so far, by the agents on it.
	pub pieces: BTreeMap<PieceId, Cost>,
	/// Whether a model without a known price is in this month's.
	pub is_unsure: bool,
}

/// A month such as `2026-11` by its name, with the year where that is another
/// than now.
pub(crate) fn name_of(month: &str, now: Moment) -> String {
	let (year, number) = month.split_once('-').unwrap_or((month, ""));
	let at = number
		.parse::<usize>()
		.ok()
		.and_then(|it| it.checked_sub(1));
	let Some(name) = at.and_then(|at| NAMES.get(at)) else {
		return month.to_owned();
	};
	if now.month().starts_with(year) {
		(*name).to_owned()
	} else {
		format!("{name} {year}")
	}
}

/// The last months in which anything was billed, the newest first, by their
/// names.
fn months(parts: &[Part], now: Moment) -> Vec<(String, Cost)> {
	let mut all: BTreeMap<&str, Vec<&Part>> = BTreeMap::new();
	for part in parts {
		all.entry(part.day.get(..7).unwrap_or(&part.day))
			.or_default()
			.push(part);
	}
	all.into_iter()
		.rev()
		.take(MONTHS)
		.map(|(month, parts)| (name_of(month, now), sums::sum(parts)))
		.collect()
}

/// Whether Claude is billed by use here: a session said lately what it cost.
/// Of one that a subscription pays for nothing is kept.
///
/// # Errors
/// That it could not be read.
pub fn is_billed(read: &Connection, now: Moment) -> Result<bool> {
	let lately = Moment(now.0 - LATELY).day();
	Ok(read.query_row(
		"SELECT EXISTS (SELECT 1 FROM costs WHERE day >= ?1)",
		[lately],
		|row| row.get(0),
	)?)
}

/// What is known for somebody who looks at a project; `None` where nothing was
/// billed by use for so long that it is no longer how Claude is paid.
///
/// # Errors
/// That it could not be read.
pub fn known(
	read: &Connection,
	home: &Path,
	project: &str,
	now: Moment,
) -> Result<Option<Costs>> {
	// On the first of a month there is nothing of it yet.
	if !is_billed(read, now)? {
		return Ok(None);
	}
	let parts = sums::billed(read, home, now)?;
	let (day, month) = (now.day(), now.month());
	let of_month: Vec<&Part> = parts
		.iter()
		.filter(|it| it.day.starts_with(&month))
		.collect();
	let mut projects: BTreeMap<String, Vec<&Part>> = BTreeMap::new();
	for part in &of_month {
		projects.entry(part.project.clone()).or_default().push(part);
	}
	let mut sessions: BTreeMap<String, Vec<&Part>> = BTreeMap::new();
	for part in parts.iter().filter(|it| it.project == project) {
		sessions.entry(part.chat.clone()).or_default().push(part);
	}
	let added = |all: BTreeMap<String, Vec<&Part>>| {
		let each = all.into_iter();
		each.map(|(of, parts)| (of, sums::sum(parts))).collect()
	};
	let mut asked = read.prepare_cached(
		"SELECT piece, SUM(cost) FROM agents WHERE project = ?1
			AND piece IS NOT NULL AND cost IS NOT NULL GROUP BY piece",
	)?;
	let pieces = asked
		.query_map([project], |row| {
			Ok((PieceId(row.get(0)?), Cost(row.get(1)?)))
		})?
		.collect::<rusqlite::Result<_>>()?;
	let this = now.month_name();
	let mut all = months(&parts, now).into_iter();
	Ok(Some(Costs {
		earlier: all.find(|(name, _)| *name != this),
		day: sums::sum(parts.iter().filter(|it| it.day == day)),
		month: sums::sum(of_month.iter().copied()),
		is_unsure: of_month.iter().any(|it| it.is_unsure),
		projects: added(projects),
		sessions: added(sessions),
		pieces,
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
	home: &Path,
	(project, session): (&str, &str),
	whom: &str,
	settings: &Settings,
	now: Moment,
) -> Result<Vec<String>> {
	let mut news = Vec::new();
	if settings.day_dollars.is_none() && settings.month_dollars.is_none() {
		return Ok(news);
	}
	let Some(costs) = known(write, home, project, now)? else {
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

/// A table of amounts under its title, with an empty line before it.
fn table(title: &str, rows: Vec<(String, Cost)>) -> Vec<String> {
	let wide = rows.iter().map(|(name, _)| crate::text::width(name));
	let wide = wide.max().unwrap_or(0);
	let mut lines = vec![String::new(), title.to_owned()];
	for (name, cost) in rows {
		let gap = " ".repeat(wide - crate::text::width(&name));
		let cost = cost.to_string();
		lines.push(format!("  {name}{gap}  {cost:>11}"));
	}
	lines
}

/// What was spent in the last months, on the last days and by project this
/// month, for the person.
///
/// # Errors
/// That it could not be read.
pub fn page(
	read: &Connection,
	home: &Path,
	settings: &Settings,
	now: Moment,
) -> Result<String> {
	let parts = sums::billed(read, home, now)?;
	let months = months(&parts, now);
	let by_month = "By month, the last 12 with any";
	let Some(costs) = known(read, home, "", now)? else {
		let mut lines = vec![
			"Nothing was billed by use lately, as far as foreman knows. With \
			 a subscription there are no dollars: foreman view shows with $ \
			 what took how much of it."
				.to_owned(),
		];
		if !months.is_empty() {
			lines.extend(table(by_month, months));
		}
		return Ok(lines.join("\n"));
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
	lines.extend(table(by_month, months));
	let mut projects: Vec<(String, Cost)> = costs
		.projects
		.iter()
		.map(|(root, cost)| (project_name(root), *cost))
		.collect();
	projects.sort_by_key(|(_, cost)| std::cmp::Reverse(*cost));
	lines.extend(table(
		&format!("By project, {}", now.month_name()),
		projects,
	));
	let mut days: BTreeMap<&str, Vec<&Part>> = BTreeMap::new();
	for part in &parts {
		days.entry(&part.day).or_default().push(part);
	}
	let days = days.into_iter().rev().take(DAYS);
	let days = days
		.map(|(day, parts)| (day.to_owned(), sums::sum(parts)))
		.collect();
	lines.extend(table("By day, the last 14 with any", days));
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
}
