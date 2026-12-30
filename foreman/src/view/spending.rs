//! The screen on cost and use: how much of the budget or the limits is gone,
//! and where it went.

use super::{
	found::Found,
	looks::Tag,
	paint::{Band, Key, Panel, Part, Row, part},
	screens::{Room, bare, gauge, muted, panel},
	wrap::width,
};
use crate::{
	costs::{self, Cost},
	project::name as project_name,
	spent::sums::{Amount, One, Spending},
	text::{Moment, counted, line},
};

/// How many projects, pieces, types of agent and models are named.
const NAMED: usize = 8;

/// How many chats are.
const CHATS: usize = 15;

/// The columns of the longest day's bar.
const BAR: u64 = 30;

/// From which day of a month on it is said where it would end: the first days
/// say little of it.
const PACE_FROM: u32 = 3;

/// The boxes whose rows lead nowhere, by the number that their first row has:
/// each row can be selected all the same, for only so a small window gets to it.
const WHO: usize = 100;

/// The same of the models.
const MODELS: usize = 200;

/// The same of the projects.
const PROJECTS: usize = 300;

/// The same of the pieces.
const PIECES: usize = 400;

/// The same of the days.
const DAYS: usize = 500;

/// So many tokens, `1.2M`.
fn tokens(count: u64) -> String {
	match count {
		0..1_000 => count.to_string(),
		1_000..1_000_000 => format!("{}k", count / 1_000),
		_ => {
			let tenths = count / 100_000;
			let text = format!("{}.{}M", tenths / 10, tenths % 10);
			if tenths >= 1_000 {
				format!("{}M", tenths / 10)
			} else {
				text
			}
		}
	}
}

/// How amounts are shown on the page: in dollars where Claude is billed by use,
/// and else in tokens.
#[derive(Clone, Copy)]
struct Unit<'a>(&'a Spending);

impl Unit<'_> {
	/// An amount.
	fn words(self, amount: Amount) -> String {
		if self.0.is_billed {
			amount.cost().to_string()
		} else {
			tokens(amount.tokens)
		}
	}

	/// An amount in its column, with its share of all.
	fn column(self, amount: Amount) -> Vec<Part> {
		vec![
			bare(format!("{:>11}", self.words(amount))),
			muted(percent(amount, self.0.all)),
		]
	}
}

/// A share in its column: one that is there is not said to be none.
fn percent(amount: Amount, of: Amount) -> String {
	match amount.percent(of) {
		0 if amount.cost() > Cost(0) => format!("{:>6}", "<1%"),
		share => format!("{share:>5}%"),
	}
}

/// How much of the month's or the day's budget is spent, and where the month
/// would end.
fn of_budget(it: &Spending, found: &Found, room: Room) -> Vec<Band> {
	let (settings, now) = (&found.state.settings, found.state.now);
	let mut rows = Vec::new();
	let spent = it.all.cost();
	let is_now = it.month == now.month();
	if let Some(most) = settings.month_dollars.map(Cost::whole) {
		let count = |it: Cost| it.0.unsigned_abs();
		let percent = count(spent).saturating_mul(100) / count(most).max(1);
		let words = format!("{spent} of {most}  {percent}%");
		let sizes = (count(spent), count(most));
		rows.push(gauge("Month", sizes, &words, room.wide));
	} else {
		rows.push(Row::plain(vec![bare(format!("  {spent}"))]));
	}
	let (day, days, gone) = now.in_month();
	if is_now && day >= PACE_FROM && gone > 0 {
		let end = Cost(spent.0.saturating_mul(1000) / i64::from(gone));
		let most = settings.month_dollars.map(Cost::whole);
		let tag = match most {
			Some(most) if end > most => Tag::Waiting,
			_ => Tag::Muted,
		};
		rows.push(Row::plain(vec![
			muted(format!("  day {day} of {days}: at this pace ")),
			part(format!("{end} by its end"), &[tag]),
		]));
	}
	if is_now {
		let of = settings.day_dollars.map(Cost::whole);
		let of = of.map_or_else(String::new, |most| format!(" of {most}"));
		let words = format!("  today {}{of}", it.today.cost());
		rows.push(Row::plain(vec![muted(words)]));
	}
	if settings.month_dollars.is_none() {
		let words = "  No budget is set: , opens the settings, where [cost] \
		             has one for a month and for a day.";
		rows.push(Row::plain(vec![muted(words)]));
	}
	rows.into_iter().map(Band::Bare).collect()
}

/// How much of each limit of a subscription is used, beside how much of its
/// time is gone.
fn of_limits(found: &Found, room: Room) -> Vec<Band> {
	let (limits, now) = (&found.state.limits, found.state.now);
	let mut rows: Vec<Row> = limits
		.iter()
		.map(|it| {
			let gone = it.time_gone(now).map_or_else(String::new, |gone| {
				format!(" used, {gone}% of its time gone")
			});
			// Its name stands before the bar.
			let words = it.words(now);
			let (name, words) = words.split_once('%').unwrap_or((&words, ""));
			let (name, percent) = name.rsplit_once(' ').unwrap_or((name, ""));
			let words = format!("{percent}%{gone}{words}");
			gauge(name, (it.percent().min(100), 100), &words, room.wide)
		})
		.collect();
	let heard = crate::limits::heard(limits, now);
	rows.extend(
		heard.map(|it| Row::plain(vec![muted(format!("  the limits {it}"))])),
	);
	rows.into_iter().map(Band::Bare).collect()
}

/// A box of several, the most first, with what is left out counted together.
/// `row` makes what stands at the left of one, and what it can be opened by.
fn several<T>(
	unit: Unit<'_>,
	(title, first): (&str, usize),
	all: &[One<T>],
	row: impl Fn(&T) -> (Option<Key>, Vec<Part>),
) -> Panel {
	let mut rows: Vec<Row> = all
		.iter()
		.take(NAMED)
		.enumerate()
		.map(|(at, it)| {
			let (key, left) = row(&it.what);
			let key = key.unwrap_or(Key::Line(first + at));
			Row::of(&key, left, unit.column(it.amount))
		})
		.collect();
	if let Some(more) = all.get(NAMED..).filter(|it| !it.is_empty()) {
		let words = format!("and {} more", more.len());
		let left = Amount::of(more.iter().map(|it| it.amount));
		rows.push(Row::of(
			&Key::Line(first + NAMED),
			vec![muted(words)],
			unit.column(left),
		));
	}
	if rows.is_empty() {
		rows.push(Row::plain(vec![muted("Nothing this month.")]));
	}
	panel(title, Tag::Heading, "", rows)
}

/// Who used it: the chats themselves, or their agents, by what those were.
fn whose(it: &Spending) -> Panel {
	let unit = Unit(it);
	let wide = it.kinds.iter().map(|it| width(&it.what)).max().unwrap_or(0);
	let kinds = it.kinds.iter().take(NAMED).map(|kind| {
		let left = vec![
			muted(format!("  {:<wide$}  ", kind.what)),
			muted(counted(kind.count, "agent")),
		];
		(left, unit.column(kind.amount))
	});
	let mut rows = vec![
		(vec![bare("the chats themselves")], unit.column(it.own)),
		(vec![bare("their agents")], unit.column(it.agents)),
	];
	rows.extend(kinds);
	if it.rest.percent(it.all) > 0 {
		let mut right = unit.column(it.rest);
		if !it.is_billed {
			// Its tokens are not known.
			right.remove(0);
		}
		let words = "compactions, and what is not told apart";
		rows.push((vec![bare(words)], right));
	}
	let rows = rows.into_iter().enumerate();
	let rows = rows
		.map(|(at, (left, right))| Row::of(&Key::Line(WHO + at), left, right))
		.collect();
	panel("Who used it", Tag::Heading, "", rows)
}

/// The chats, each with its own part and its agents'.
fn chats(it: &Spending) -> Panel {
	let unit = Unit(it);
	let shown = || it.chats.iter().take(CHATS);
	let names = shown().map(|it| width(&project_name(&it.project)));
	let column = names.max().unwrap_or(0).min(24);
	let mut rows: Vec<Row> = shown()
		.map(|chat| {
			let project = line(&project_name(&chat.project));
			let left = vec![
				part(format!("{project:<column$}  "), &[Tag::Heading]),
				bare(&chat.name),
			];
			let mut right = unit.column(chat.all);
			let agents = percent(chat.agents, chat.all);
			right.push(muted(format!("{agents:>13}")));
			Row::of(&Key::Session(chat.id.clone()), left, right)
		})
		.collect();
	if it.chats.len() > CHATS {
		let words = format!("and {} more", it.chats.len() - CHATS);
		rows.push(Row::plain(vec![muted(words)]));
	}
	panel("By chat", Tag::Heading, "all  share  agents' part", rows)
}

/// A day such as `2026-12-08` in short, `Dec  8`.
fn short(day: &str) -> String {
	let day: Option<jiff::civil::Date> = day.parse().ok();
	day.map_or_else(String::new, |it| it.strftime("%b %e").to_string())
}

/// The days, each with a bar as long as it was dear.
fn days(it: &Spending) -> Panel {
	let unit = Unit(it);
	let dearest = it.days.iter().map(|day| day.amount);
	let dearest = dearest.max_by_key(|it| it.cost()).unwrap_or_default();
	let rows = it.days.iter().enumerate().map(|(at, day)| {
		let long = day.amount.percent(dearest) * BAR / 100;
		let bar = "━".repeat(usize::try_from(long).unwrap_or(0));
		let left = vec![
			muted(format!("{}  ", short(&day.what))),
			part(bar, &[Tag::Running]),
		];
		Row::of(&Key::Line(DAYS + at), left, unit.column(day.amount))
	});
	panel("By day", Tag::Heading, "", rows.collect())
}

/// What the page is about, how far it is read, and what kind of numbers it has.
fn heading(it: &Spending, now: Moment) -> Vec<Band> {
	let month = costs::name_of(&it.month, now);
	let mut rows = vec![Row {
		left: vec![
			part(format!("  {month}"), &[Tag::Heading]),
			muted(if it.is_billed {
				", estimated, not the bill"
			} else {
				", all chats on this computer"
			}),
		],
		right: Vec::new(),
		key: Some(Key::Line(0)),
	}];
	if !it.progress.is_done {
		let percent =
			it.progress.read.saturating_mul(100) / it.progress.all.max(1);
		let words = format!(
			"  Reading Claude Code's files of your chats: {percent}% so far. \
			 What is not read yet is missing here."
		);
		rows.push(Row::plain(vec![part(words, &[Tag::Waiting])]));
	}
	rows.into_iter().map(Band::Bare).collect()
}

/// Everything on the page.
pub(super) fn all(found: &Found, room: Room) -> Vec<Band> {
	let it = match &found.spending {
		Some(Ok(it)) => it,
		Some(Err(why)) => {
			let words = format!("  This could not be worked out: {why}");
			let row = Row::plain(vec![part(words, &[Tag::Failed])]);
			return vec![Band::Bare(row)];
		}
		None => {
			let words = "  Reading Claude Code's files of your chats …";
			return vec![Band::Bare(Row::plain(vec![muted(words)]))];
		}
	};
	let unit = Unit(it);
	let mut bands = heading(it, found.state.now);
	bands.extend(if it.is_billed {
		of_budget(it, found, room)
	} else {
		of_limits(found, room)
	});
	let project = |root: &String| {
		let is_known = found.projects.iter().any(|it| it.root == *root);
		let key = is_known.then(|| Key::Project(root.clone()));
		(key, vec![bare(line(&project_name(root)))])
	};
	let models = several(unit, ("By model", MODELS), &it.models, |it| {
		(None, vec![bare(line(it))])
	});
	bands.push(Band::Boxes(vec![whose(it), models]));
	let here = project_name(&found.state.project);
	let title = format!("By piece, {}", line(&here));
	let mut pieces =
		several(unit, (&title, PIECES), &it.pieces, |(id, name)| {
			let left = vec![muted(format!("{id}  ")), bare(line(name))];
			(Some(Key::Piece(*id)), left)
		});
	pieces.hint = muted("by the agents on it");
	bands.push(Band::Boxes(vec![
		several(unit, ("By project", PROJECTS), &it.projects, project),
		pieces,
	]));
	bands.push(Band::Boxes(vec![chats(it)]));
	bands.push(Band::Boxes(vec![days(it)]));
	let mut notes = Vec::new();
	if it.is_billed {
		notes.push(
			"Claude Code's files of this computer's chats, at the public \
			 prices or your company's. Other computers and programs are not in \
			 it.",
		);
	} else {
		notes.push(
			"A share goes by what the tokens would cost, not by their number: \
			 one that is read from the cache counts for little. It is not known \
			 how the limits count them.",
		);
	}
	if it.is_unsure {
		notes.push(
			"A model is in it whose price is not known yet: it counts as the \
			 newest known one of its kind.",
		);
	}
	bands.extend(notes.into_iter().flat_map(|note| {
		let wide = usize::from(room.wide).saturating_sub(4);
		super::wrap::wrap(note, wide)
			.into_iter()
			.map(|it| Band::Bare(Row::plain(vec![muted(format!("  {it}"))])))
			.collect::<Vec<_>>()
	}));
	bands
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn tokens_are_said_in_their_largest_unit() {
		let all = [950, 61_400, 1_250_000, 99_990_000, 310_700_000];
		let words = all.map(tokens);
		assert_eq!(words, ["950", "61k", "1.2M", "99.9M", "310M"]);
	}
}
