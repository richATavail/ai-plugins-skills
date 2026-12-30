//! What the chats on this computer used, added up for the person: by month, by
//! day, by whom, by project, by piece and by chat.
//!
//! Two sources meet here. The files of Claude Code have all chats, with their
//! agents and models, and the record has what each chat that is watched said of
//! its cost while it was at work. The second knows of compactions before a chat
//! ends, and of chats whose files are gone; so where it has more, that counts as
//! the rest.

use std::{
	collections::{BTreeMap, BTreeSet, HashMap, HashSet},
	path::Path,
};

use rusqlite::Connection;

use crate::{
	costs::{self, Cost},
	limits,
	piece::PieceId,
	running, session,
	text::{Moment, clip, line},
	trouble::Result,
};

use super::Progress;

/// How long the name of a chat may be here.
const LONGEST_NAME: usize = 60;

/// Who used something.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Who {
	/// The chat itself.
	Own,
	/// An agent of its, by ID.
	Agent(String),
	/// Not told apart: compactions, small requests on the side, and chats whose
	/// files are gone.
	Rest,
}

/// What one of them used on a day of one model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Part {
	/// The chat, by Claude Code's ID.
	pub(crate) chat: String,
	/// Its project.
	pub(crate) project: String,
	/// The day, `2026-12-30`.
	pub(crate) day: String,
	/// Who.
	who: Who,
	/// The model, `opus-5-6`; empty for the rest.
	model: String,
	/// What it cost, in billionths of a dollar.
	amount: i64,
	/// How many tokens it was.
	tokens: u64,
	/// Whether the price is a guess.
	pub(crate) is_unsure: bool,
}

/// An amount in billionths, as it is shown.
const fn cost(amount: i64) -> Cost {
	Cost(amount.saturating_add(500) / 1000)
}

/// What parts cost together.
pub(crate) fn sum<'a>(parts: impl IntoIterator<Item = &'a Part>) -> Cost {
	let amounts = parts.into_iter().map(|it| it.amount);
	cost(amounts.fold(0, i64::saturating_add))
}

/// A share of an amount. It is an estimate, and exact to far less than a cent.
fn share(amount: i64, part: i64, all: i64) -> i64 {
	if all <= 0 {
		return 0;
	}
	let share = i128::from(amount) * i128::from(part) / i128::from(all);
	i64::try_from(share).unwrap_or(0)
}

/// What the files say, at the prices that are paid, and the rest of each chat
/// spread over its days. With it comes, by chat, what of it counts for another
/// chat, of which it has a copy.
fn from_files(home: &Path) -> Result<(Vec<Part>, HashMap<String, i64>)> {
	let Some(file) = super::open(home, false)? else {
		return Ok((Vec::new(), HashMap::new()));
	};
	let mut asked = file.prepare(
		"SELECT chat, chats.project, day, agent, spent.model,
			amount * COALESCE(ratio, 1.0), tokens,
			is_guess AND ratio IS NULL
		 FROM spent JOIN chats ON chats.id = chat
		 LEFT JOIN ratios ON ratios.model = spent.model",
	)?;
	let rows = asked.query_map([], |row| {
		let agent: String = row.get(3)?;
		let amount: f64 = row.get(5)?;
		Ok(Part {
			chat: row.get(0)?,
			project: row.get(1)?,
			day: row.get(2)?,
			who: if agent.is_empty() {
				Who::Own
			} else {
				Who::Agent(agent)
			},
			model: row.get(4)?,
			amount: format!("{amount:.0}").parse().unwrap_or(0),
			tokens: row.get::<_, i64>(6)?.unsigned_abs(),
			is_unsure: row.get(7)?,
		})
	})?;
	let mut parts = rows.collect::<rusqlite::Result<Vec<Part>>>()?;
	let mut asked =
		file.prepare("SELECT id, rest FROM chats WHERE rest > 0")?;
	let rests = asked
		.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
		.collect::<rusqlite::Result<HashMap<String, i64>>>()?;
	let mut days: BTreeMap<(String, String, String), i64> = BTreeMap::new();
	let mut wholes: HashMap<String, i64> = HashMap::new();
	for part in parts.iter().filter(|it| rests.contains_key(&it.chat)) {
		let of = (part.chat.clone(), part.project.clone(), part.day.clone());
		*days.entry(of).or_default() += part.amount;
		*wholes.entry(part.chat.clone()).or_default() += part.amount;
	}
	for ((chat, project, day), amount) in days {
		let of_day = share(rests[&chat], amount, wholes[&chat]);
		parts.push(rest(chat, project, day, of_day));
	}
	let mut asked =
		file.prepare("SELECT id, elsewhere FROM chats WHERE elsewhere > 0")?;
	let elsewhere = asked
		.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
		.collect::<rusqlite::Result<_>>()?;
	Ok((parts, elsewhere))
}

/// A part that is not told apart.
const fn rest(chat: String, project: String, day: String, amount: i64) -> Part {
	Part {
		chat,
		project,
		day,
		who: Who::Rest,
		model: String::new(),
		amount,
		tokens: 0,
		is_unsure: false,
	}
}

/// Every part that is known, of all time.
///
/// # Errors
/// That it could not be read.
fn all_parts(read: &Connection, home: &Path) -> Result<Vec<Part>> {
	// Without them what the chats said of themselves counts, and nothing that
	// asks for costs may fail by it: reading on says what is wrong with them.
	let (mut parts, elsewhere) = from_files(home).unwrap_or_default();
	// The record says which project a chat is of, as all else here has it.
	let mut asked = read.prepare_cached("SELECT id, project FROM sessions")?;
	let projects = asked
		.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
		.collect::<rusqlite::Result<HashMap<String, String>>>()?;
	let mut wholes: HashMap<String, i64> = HashMap::new();
	for part in &mut parts {
		if let Some(project) = projects.get(&part.chat) {
			part.project.clone_from(project);
		}
		*wholes.entry(part.chat.clone()).or_default() += part.amount;
	}
	let mut asked = read.prepare_cached(
		"SELECT session, MIN(COALESCE(since, 0)) * 1000 FROM cost_seen
		 GROUP BY session",
	)?;
	let begun = asked
		.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
		.collect::<rusqlite::Result<HashMap<String, i64>>>()?;
	let told = told(read)?;
	let mut sums: HashMap<&str, i64> = HashMap::new();
	for it in &told {
		*sums.entry(&it.chat).or_default() += it.amount;
	}
	for it in &told {
		let whole = sums[&*it.chat];
		// What it took over from another chat is in what it said only where it
		// was counted from before that on.
		let before = begun.get(&it.chat).copied().unwrap_or(0);
		let taken_over = elsewhere.get(&it.chat).copied().unwrap_or(0);
		let known = wholes.get(&it.chat).copied().unwrap_or(0)
			+ (taken_over - before).max(0);
		let more = share(whole - known, it.amount, whole);
		if more > 0 {
			let (chat, project) = (it.chat.clone(), it.project.clone());
			parts.push(Part {
				is_unsure: it.is_unsure,
				..rest(chat, project, it.day.clone(), more)
			});
		}
	}
	Ok(parts)
}

/// What the chats that are watched said of their cost.
fn told(read: &Connection) -> Result<Vec<Part>> {
	let mut asked = read.prepare_cached(
		"SELECT session, project, day, amount * 1000, is_unsure FROM costs",
	)?;
	let rows = asked.query_map([], |row| {
		Ok(Part {
			is_unsure: row.get(4)?,
			..rest(row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)
		})
	})?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// What is billed by use of all that is known. Where the person has a
/// subscription too, only a chat counts that said itself that it is billed.
///
/// # Errors
/// That it could not be read.
pub(crate) fn billed(
	read: &Connection,
	home: &Path,
	now: Moment,
) -> Result<Vec<Part>> {
	let mut parts = all_parts(read, home)?;
	if limits::known(home, now).iter().any(|it| !it.is_spending()) {
		let told = told(read)?;
		let told: HashSet<&str> = told.iter().map(|it| &*it.chat).collect();
		parts.retain(|it| told.contains(&*it.chat));
	}
	Ok(parts)
}

/// How much somebody or something used.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Amount {
	/// What it cost, in billionths of a dollar.
	amount: i64,
	/// How many tokens it was.
	pub(crate) tokens: u64,
}

impl Amount {
	/// Counts a part in.
	const fn add(&mut self, part: &Part) {
		self.amount = self.amount.saturating_add(part.amount);
		self.tokens = self.tokens.saturating_add(part.tokens);
	}

	/// Several together.
	pub(crate) fn of(all: impl IntoIterator<Item = Self>) -> Self {
		all.into_iter().fold(Self::default(), |sum, it| Self {
			amount: sum.amount.saturating_add(it.amount),
			tokens: sum.tokens.saturating_add(it.tokens),
		})
	}

	/// What it cost.
	pub(crate) const fn cost(self) -> Cost {
		cost(self.amount)
	}

	/// Which part it is of another, in percent, by what it cost: a token that
	/// was read from the cache counts for far less than one that was written.
	pub(crate) fn percent(self, of: Self) -> u64 {
		let all = of.amount.max(1);
		let share = i128::from(self.amount.max(0)) * 100 + i128::from(all) / 2;
		u64::try_from(share / i128::from(all)).unwrap_or(0)
	}
}

/// One of several: a project, a type of agent, a day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct One<T> {
	/// Which.
	pub(crate) what: T,
	/// How many there are of it, where that says something.
	pub(crate) count: usize,
	/// How much.
	pub(crate) amount: Amount,
}

/// A chat, with what it used itself and what its agents did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Chat {
	/// Claude Code's ID of it.
	pub(crate) id: String,
	/// What a person knows it by.
	pub(crate) name: String,
	/// Its project.
	pub(crate) project: String,
	/// All of it.
	pub(crate) all: Amount,
	/// Its agents' part.
	pub(crate) agents: Amount,
}

/// What was used in a month.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Spending {
	/// The month, `2026-12`.
	pub(crate) month: String,
	/// Whether Claude is billed by use, and not by a subscription.
	pub(crate) is_billed: bool,
	/// Whether anything was used before this month.
	pub(crate) has_earlier: bool,
	/// All of it.
	pub(crate) all: Amount,
	/// What was used today.
	pub(crate) today: Amount,
	/// The chats' own part.
	pub(crate) own: Amount,
	/// Their agents'.
	pub(crate) agents: Amount,
	/// What is not told apart.
	pub(crate) rest: Amount,
	/// The agents by what they were, the most first.
	pub(crate) kinds: Vec<One<String>>,
	/// By model.
	pub(crate) models: Vec<One<String>>,
	/// By project, by its folder.
	pub(crate) projects: Vec<One<String>>,
	/// The pieces of the project at hand, by their agents, with their names.
	pub(crate) pieces: Vec<One<(PieceId, String)>>,
	/// The chats.
	pub(crate) chats: Vec<Chat>,
	/// The days, the last first.
	pub(crate) days: Vec<One<String>>,
	/// Whether the price of a model is a guess.
	pub(crate) is_unsure: bool,
	/// How far the files are read.
	pub(crate) progress: Progress,
}

/// Amounts by something, the most first.
fn by<'a, T: Ord>(
	parts: impl IntoIterator<Item = (T, &'a Part)>,
) -> Vec<One<T>> {
	let mut all: BTreeMap<T, Amount> = BTreeMap::new();
	for (what, part) in parts {
		all.entry(what).or_default().add(part);
	}
	let all = all.into_iter().map(|(what, amount)| One {
		what,
		count: 0,
		amount,
	});
	let mut all: Vec<One<T>> = all.collect();
	all.sort_by_key(|it| std::cmp::Reverse(it.amount.amount));
	all
}

/// The sum of parts.
fn amount<'a>(parts: impl IntoIterator<Item = &'a Part>) -> Amount {
	let mut all = Amount::default();
	parts.into_iter().for_each(|it| all.add(it));
	all
}

/// What the files say of each agent: its type, who started it, and whether its
/// task is that of a reviewer.
type Agents = HashMap<String, (Option<String>, Option<String>, bool)>;

/// What is known of the agents.
fn agents(home: &Path) -> Result<Agents> {
	let Some(file) = super::open(home, false)? else {
		return Ok(HashMap::new());
	};
	let mut asked =
		file.prepare("SELECT id, kind, parent, is_review FROM agents")?;
	let rows = asked.query_map([], |row| {
		Ok((row.get(0)?, (row.get(1)?, row.get(2)?, row.get(3)?)))
	})?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Whether an agent is a reviewer, or was started by one.
fn is_reviewer(agents: &Agents, id: &str) -> bool {
	let mut at = Some(id);
	// One could name itself as its own parent.
	for _ in 0..8 {
		let Some((_, parent, is_review)) = at.and_then(|it| agents.get(it))
		else {
			return false;
		};
		if *is_review {
			return true;
		}
		at = parent.as_deref();
	}
	false
}

/// What an agent was, in words for a list of several.
fn kind_of(agents: &Agents, on: &HashMap<String, Worked>, id: &str) -> String {
	if is_reviewer(agents, id) {
		return "reviewers".to_owned();
	}
	let kind = agents.get(id).and_then(|(kind, ..)| kind.as_deref());
	if on.contains_key(id)
		|| kind.is_some_and(|it| it.starts_with("foreman:worker-"))
	{
		return "workers on pieces".to_owned();
	}
	kind.map_or_else(|| "type not known".to_owned(), line)
}

/// The piece that an agent worked on.
struct Worked {
	/// Which.
	piece: PieceId,
	/// What it is called; empty where that is gone.
	name: String,
	/// Whether it is of the project at hand.
	is_here: bool,
}

/// The pieces that agents worked on, by the agent.
fn worked(read: &Connection, project: &str) -> Result<HashMap<String, Worked>> {
	let mut asked = read.prepare_cached(
		"SELECT agents.id, agents.piece, pieces.name, agents.project = ?1
		 FROM agents LEFT JOIN pieces ON pieces.project = agents.project
			AND pieces.number = agents.piece
		 WHERE agents.piece IS NOT NULL",
	)?;
	let rows = asked.query_map([project], |row| {
		let name: Option<String> = row.get(2)?;
		let worked = Worked {
			piece: PieceId(row.get(1)?),
			name: name.unwrap_or_default(),
			is_here: row.get(3)?,
		};
		Ok((row.get(0)?, worked))
	})?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// What a chat is called: as Claude Code says it, or by when it began.
fn names(read: &Connection, home: &Path, chats: &mut [Chat]) -> Result<()> {
	let running = running::all(home);
	let mut began: HashMap<String, i64> = HashMap::new();
	if let Some(file) = super::open(home, false)? {
		let mut asked = file.prepare("SELECT id, began_at FROM chats")?;
		let rows = asked.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
		began = rows.collect::<rusqlite::Result<_>>()?;
	}
	for chat in chats {
		let runs = running.iter().find(|it| it.session_id == chat.id);
		let name = match runs.and_then(running::Running::named) {
			Some(name) => Some(name.to_owned()),
			None => session::find(read, &chat.id)?.and_then(|it| {
				let is_named =
					it.name.is_some() || !began.contains_key(&chat.id);
				is_named.then(|| it.called())
			}),
		};
		chat.name = match (name, began.get(&chat.id)) {
			(Some(name), _) => clip(&line(&name), LONGEST_NAME),
			(None, Some(at)) => format!("chat of {}", Moment(*at).full()),
			(None, None) => {
				format!("chat {}", chat.id.get(..8).unwrap_or(&chat.id))
			}
		};
	}
	Ok(())
}

/// What was used in the month that lies so many before this one.
///
/// # Errors
/// That it could not be read.
pub(crate) fn spending(
	read: &Connection,
	home: &Path,
	project: &str,
	(back, now): (u32, Moment),
	progress: Progress,
) -> Result<Spending> {
	let is_billed = costs::is_billed(read, now)?;
	let mut parts = if is_billed {
		billed(read, home, now)?
	} else {
		all_parts(read, home)?
	};
	let month = now.months_before(back);
	let has_earlier = parts.iter().any(|it| *it.day < *month);
	parts.retain(|it| it.day.starts_with(&month));
	let agents = agents(home)?;
	let on = worked(read, project)?;
	let of_agents = || {
		parts.iter().filter_map(|it| match &it.who {
			Who::Agent(id) => Some((id, it)),
			_ => None,
		})
	};
	let mut kinds =
		by(of_agents().map(|(id, it)| (kind_of(&agents, &on, id), it)));
	let each: BTreeSet<&String> = of_agents().map(|(id, _)| id).collect();
	for id in each {
		let kind = kind_of(&agents, &on, id);
		if let Some(one) = kinds.iter_mut().find(|it| it.what == kind) {
			one.count += 1;
		}
	}
	let mut chats: Vec<Chat> = by(parts.iter().map(|it| (it.chat.clone(), it)))
		.into_iter()
		.map(|it| Chat {
			agents: amount(
				of_agents()
					.map(|(_, part)| part)
					.filter(|part| part.chat == it.what),
			),
			// The first says it: the rest of it may name another.
			project: parts
				.iter()
				.find(|part| part.chat == it.what)
				.map(|part| part.project.clone())
				.unwrap_or_default(),
			id: it.what,
			name: String::new(),
			all: it.amount,
		})
		.collect();
	names(read, home, &mut chats)?;
	let mut days = by(parts.iter().map(|it| (it.day.clone(), it)));
	days.sort_by(|a, b| b.what.cmp(&a.what));
	let whose = |who: &Who| amount(parts.iter().filter(|it| it.who == *who));
	let models = parts.iter().filter(|it| !it.model.is_empty());
	Ok(Spending {
		is_billed,
		has_earlier,
		all: amount(&parts),
		today: amount(parts.iter().filter(|it| it.day == now.day())),
		own: whose(&Who::Own),
		rest: whose(&Who::Rest),
		agents: amount(of_agents().map(|(_, it)| it)),
		kinds,
		models: by(models.map(|it| (it.model.clone(), it))),
		projects: by(parts.iter().map(|it| (it.project.clone(), it))),
		pieces: by(of_agents().filter_map(|(id, it)| {
			let on = on.get(id).filter(|it| it.is_here)?;
			Some(((on.piece, on.name.clone()), it))
		})),
		chats,
		days,
		is_unsure: parts.iter().any(|it| it.is_unsure),
		month,
		progress,
	})
}
