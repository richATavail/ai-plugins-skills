//! A plan that is worked through over many waves: its rows, what ties them, and
//! where each stands.
//!
//! What git, the tracker and the ledger show is worked out anew each time and
//! never written down: which pieces of a row are open or landed, how many of
//! its tickets are closed, and whether it can begin. The record has only what
//! somebody decided, such as that a row is done or held.

use std::{
	collections::{BTreeMap, BTreeSet, HashMap, hash_map::DefaultHasher},
	fmt,
	hash::{Hash, Hasher},
	path::Path,
	sync::Arc,
};

use rusqlite::{Connection, OptionalExtension, Row as Line, params};
use serde::{Deserialize, Serialize};

use crate::{
	git,
	link::tickets::Bead,
	piece::{self, Piece, PieceId, Which},
	release::{self, Mended, Release},
	text::{Moment, counted, line},
	trouble::{Result, refused},
};

/// The number of a plan within its project, written `P-1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlanId(pub u32);

impl fmt::Display for PlanId {
	fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(to, "P-{}", self.0)
	}
}

/// What a row points to besides its tickets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pointer {
	/// `decision`, `design`, `report`, `review`, `pr` or `commit`.
	pub kind: String,
	/// What it names.
	pub to: String,
}

/// That a row could begin, and is not to yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
	/// Why.
	pub why: String,
	/// Until what.
	pub until: Option<String>,
}

/// A row, as the record has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
	/// Its number in the plan, which stays.
	pub number: u32,
	/// What the person calls it, `G2`.
	pub label: Option<String>,
	/// What it is about.
	pub title: String,
	/// The row that it is a part of.
	pub group: Option<u32>,
	/// One line on it.
	pub note: Option<String>,
	/// What it is needed for, such as a release.
	pub target: Option<String>,
	/// That it is held.
	pub held: Option<Held>,
	/// Whether no more is to come than it is tagged with.
	pub is_complete: bool,
	/// When its session said that it works on it.
	pub begun_at: Option<Moment>,
	/// When its session said that it is built, and has only to land.
	pub built_at: Option<Moment>,
	/// When it was done.
	pub done_at: Option<Moment>,
	/// What was left open on purpose when it was.
	pub left_open: Option<String>,
	/// Why it was dropped.
	pub dropped: Option<String>,
	/// When it was dropped.
	pub dropped_at: Option<Moment>,
	/// When it was added.
	pub added_at: Moment,
	/// The rows that come before it.
	pub after: Vec<u32>,
	/// Those that it may not be worked on beside.
	pub beside: Vec<u32>,
	/// The decisions that hold it up.
	pub waits_for: Vec<String>,
	/// Its tickets; of an epic all below it are its too.
	pub tickets: Vec<String>,
	/// What else it points to.
	pub pointers: Vec<Pointer>,
}

impl Row {
	/// What it is called in a line: the person's name for it, or its number.
	#[must_use]
	pub fn called(&self) -> String {
		self.label
			.clone()
			.unwrap_or_else(|| format!(".{}", self.number))
	}

	/// Whether nothing is left to do on it.
	#[must_use]
	pub const fn is_over(&self) -> bool {
		self.done_at.is_some() || self.dropped.is_some()
	}
}

/// A plan, as the record has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
	/// Its number.
	pub id: PlanId,
	/// Its name.
	pub name: String,
	/// What it is about, in a few sentences.
	pub about: String,
	/// The decision with which the person approved it, and when that was said.
	pub approved: Option<(String, Moment)>,
	/// The rows that were dropped at that time, by their numbers.
	pub dropped_then: Vec<u32>,
	/// When it was begun, in milliseconds since 1970. One that was made again
	/// from a file has that of the first.
	pub began: i64,
	/// Its rows, in the order of work.
	pub rows: Vec<Row>,
	/// Its releases, in the order of their numbers.
	pub releases: Vec<Release>,
}

impl Plan {
	/// The row of this number.
	#[must_use]
	pub fn row(&self, number: u32) -> Option<&Row> {
		self.rows.iter().find(|row| row.number == number)
	}

	/// The row that somebody means by `P-1.7`, `.7`, `7` or the person's name
	/// for it. No name reads as a number: a label that does is refused.
	///
	/// # Errors
	/// That there is none.
	pub fn meant(&self, name: &str) -> Result<&Row> {
		let name = name.trim();
		let found = if reads_as_number(name) {
			self.numbered(name).and_then(|number| self.row(number))
		} else {
			self.rows.iter().find(|row| {
				row.label
					.as_ref()
					.is_some_and(|it| it.eq_ignore_ascii_case(name))
			})
		};
		found.map_or_else(
			|| refused(format!("{} has no row {}", self.id, line(name))),
			Ok,
		)
	}

	/// The number in `P-1.7`, `.7` or `7`; `None` where it is another plan's.
	fn numbered(&self, name: &str) -> Option<u32> {
		let own = format!("{}.", self.id);
		let name = &*name.to_ascii_uppercase();
		let number = name
			.strip_prefix(&own)
			.or_else(|| name.strip_prefix('.'))
			.unwrap_or(name);
		number.parse().ok()
	}

	/// How a row is named where the person may call it otherwise tomorrow.
	#[must_use]
	pub fn fixed(&self, row: &Row) -> String {
		format!("{}.{}", self.id, row.number)
	}

	/// How a row is named outside its plan: by the plan and the person's name for
	/// it, `P-2 D`, or as [`fixed`](Self::fixed) where it has none.
	#[must_use]
	pub fn named(&self, row: &Row) -> String {
		row.label.as_ref().map_or_else(
			|| self.fixed(row),
			|label| format!("{} {label}", self.id),
		)
	}

	/// Whether two rows are not to be worked on at the same time, by themselves
	/// or by the groups they are parts of.
	#[must_use]
	pub fn are_apart(&self, one: u32, other: u32) -> bool {
		let whole = |number: u32| {
			let group = self.row(number).and_then(|row| row.group);
			[Some(number), group].into_iter().flatten()
		};
		whole(one).any(|one| {
			self.row(one).is_some_and(|row| {
				whole(other).any(|other| row.beside.contains(&other))
			})
		})
	}

	/// Whether any row names a ticket.
	#[must_use]
	pub fn has_tickets(&self) -> bool {
		self.rows.iter().any(|row| !row.tickets.is_empty())
	}

	/// The parts of a row.
	pub fn parts(&self, number: u32) -> impl Iterator<Item = &Row> {
		self.rows
			.iter()
			.filter(move |row| row.group == Some(number))
	}

	/// How many rows that are still open were added since the person approved
	/// the plan. It is told once for all of them: nothing waits for it.
	#[must_use]
	pub fn added_since(&self) -> usize {
		let open = self.rows.iter().filter(|it| !it.is_over());
		open.filter(|it| self.since_approval(it) == Some(ADDED))
			.count()
	}

	/// What became of a row since the person approved the plan: whether it is
	/// new, was dropped, or was taken up again.
	#[must_use]
	pub fn since_approval(&self, row: &Row) -> Option<&'static str> {
		let (_, at) = self.approved.as_ref()?;
		if row.dropped_at.is_some_and(|it| it > *at) {
			Some("dropped since the approval")
		} else if row.added_at > *at {
			Some(ADDED)
		} else if row.dropped_at.is_none()
			&& self.dropped_then.contains(&row.number)
		{
			Some("taken up again since the approval")
		} else {
			None
		}
	}
}

/// The word at a row that was added since the approval: not more, or a plan
/// that grew would look as if every row waited for the person.
const ADDED: &str = "new";

/// Whether a name could be taken for a row's number, `7`, `.7` or `P-1.7`.
fn reads_as_number(name: &str) -> bool {
	let is_number =
		|it: &str| !it.is_empty() && it.chars().all(|it| it.is_ascii_digit());
	match name.rsplit_once('.') {
		None => is_number(name),
		Some((plan, row)) => {
			let plan = plan.to_ascii_uppercase();
			is_number(row)
				&& (plan.is_empty()
					|| plan.strip_prefix("P-").is_some_and(is_number))
		}
	}
}

/// Where a row stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
	/// Others come before it.
	Planned(Vec<u32>),
	/// A decision of the person's holds it up.
	Waits(Vec<String>),
	/// It could begin, and is not to yet.
	Held(Held),
	/// It could begin by all that is known, which does not include its tickets:
	/// somebody may be at work on them.
	Unseen,
	/// It can begin.
	Ready,
	/// Somebody works on it, or a part of it is done.
	InProgress,
	/// It is built and has yet to land.
	Built,
	/// It is done.
	Done,
	/// It was given up, for this reason, or with the row it is a part of.
	Dropped(String),
}

/// A row with all that is known of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowLook {
	/// The row.
	pub row: Row,
	/// Where it stands.
	pub standing: Standing,
	/// Its pieces that are not in the main branch yet.
	pub open: Vec<PieceId>,
	/// Those that are.
	pub landed: Vec<PieceId>,
	/// Its tickets that are open, by ID.
	pub open_tickets: Vec<String>,
	/// Those that somebody works on, epics left out.
	pub busy_tickets: Vec<String>,
	/// Those that nobody could tell of: another tracker's, or all where `bd`
	/// did not answer.
	pub unseen_tickets: Vec<String>,
	/// Those that it names itself, an epic too, and that the tracker still has
	/// open.
	pub named_open: Vec<String>,
	/// Those of other trackers that were closed when somebody last looked, more
	/// than a day ago, each with that day.
	pub unsure: Vec<(String, Moment)>,
	/// When that one of its other trackers' open tickets was looked at which was
	/// looked at longest ago.
	pub as_of: Option<Moment>,
	/// How many tickets it has that are known.
	pub tickets: usize,
	/// How many of its parts are over, and how many there are.
	pub parts: (usize, usize),
}

impl RowLook {
	/// Whether all that it is tagged with has landed, or all its parts are done,
	/// so that it may be done.
	#[must_use]
	pub fn may_be_done(&self) -> bool {
		let has_come_far = if self.parts.1 > 0 {
			self.parts.0 == self.parts.1
		} else {
			!self.landed.is_empty()
		};
		!matches!(self.standing, Standing::Done | Standing::Dropped(_))
			&& self.open.is_empty()
			&& has_come_far
	}

	/// Whether nothing is left to do on it, by itself or with its group or parts.
	fn is_over(&self) -> bool {
		self.row.is_over()
			|| matches!(self.standing, Standing::Done | Standing::Dropped(_))
	}

	/// Whether something keeps it from being done though all of it landed.
	const fn is_held_up(&self) -> bool {
		matches!(self.standing, Standing::Held(_) | Standing::Waits(_))
	}

	/// Whether somebody has to say that it is done: nothing holds it up, and it
	/// is not one that will be done by itself. Tickets may still be open, which
	/// the asking names.
	#[must_use]
	pub fn asks_for_a_word(&self) -> bool {
		self.may_be_done()
			&& (!self.row.is_complete || !self.unsure.is_empty())
			&& !self.is_held_up()
	}
}

/// A plan with all that is known of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
	/// The plan.
	pub plan: Plan,
	/// Its rows, in the order of work.
	pub rows: Vec<RowLook>,
	/// Open tickets that no row has, under the same topmost epics as others of
	/// the plan.
	pub loose: Vec<String>,
	/// How many more there are elsewhere in the tracker.
	pub elsewhere: usize,
	/// The session's open pieces that no row has.
	pub untagged: Vec<PieceId>,
	/// The tickets that this was made from; `None` where they are not known.
	pub beads: Option<Arc<Vec<Bead>>>,
	/// The decisions that the person has made, of those that were asked for.
	pub decided: Vec<String>,
	/// Whether the ledger was asked for tickets of these rows and did not answer.
	pub is_deaf: bool,
	/// When this was looked at.
	pub now: Moment,
}

impl Look {
	/// Whether the plan has tickets and nobody could tell of them: then a piece
	/// may be of a row without this showing it.
	#[must_use]
	pub fn is_blind(&self) -> bool {
		self.is_deaf || self.beads.is_none() && self.plan.has_tickets()
	}
}

/// Reads one row.
fn row_of(row: &Line<'_>) -> rusqlite::Result<Row> {
	let why: Option<String> = row.get(6)?;
	let until: Option<String> = row.get(7)?;
	Ok(Row {
		number: row.get(0)?,
		label: row.get(1)?,
		title: row.get(2)?,
		group: row.get(3)?,
		note: row.get(4)?,
		target: row.get(5)?,
		held: why.map(|why| Held { why, until }),
		is_complete: row.get(8)?,
		done_at: row.get::<_, Option<i64>>(9)?.map(Moment),
		left_open: row.get(10)?,
		dropped: row.get(11)?,
		added_at: Moment(row.get(12)?),
		dropped_at: row.get::<_, Option<i64>>(13)?.map(Moment),
		begun_at: row.get::<_, Option<i64>>(14)?.map(Moment),
		built_at: row.get::<_, Option<i64>>(15)?.map(Moment),
		after: Vec::new(),
		beside: Vec::new(),
		waits_for: Vec::new(),
		tickets: Vec::new(),
		pointers: Vec::new(),
	})
}

/// An open plan and who has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
	/// Its project.
	pub project: String,
	/// Its number.
	pub id: PlanId,
	/// Its name.
	pub name: String,
	/// The session that coordinates its work.
	pub owner: String,
}

/// Every open plan, the latest first, with the session that has it now. A plan
/// goes with the work of its project: also where an older foreman gave that to
/// another session and knew of no plans. One that a session began after that is
/// its own.
///
/// # Errors
/// That the record could not be read.
pub fn all_open(read: &Connection) -> Result<Vec<Kept>> {
	let mut asked = read.prepare_cached(
		"SELECT project, number, name, session, created_at FROM plans
		 WHERE closed_at IS NULL ORDER BY number DESC",
	)?;
	let rows = asked.query_map([], |row| {
		let it = Kept {
			project: row.get(0)?,
			id: PlanId(row.get(1)?),
			name: row.get(2)?,
			owner: row.get(3)?,
		};
		Ok((it, row.get::<_, i64>(4)?))
	})?;
	let mut given = read.prepare_cached(
		"SELECT giver.given_to FROM sessions AS giver
		 JOIN sessions AS taker ON taker.id = giver.given_to
		 WHERE giver.id = ?1 AND giver.given_at >= ?2 AND taker.project = ?3",
	)?;
	let mut all = Vec::new();
	for row in rows {
		let (mut it, created_at) = row?;
		// Work goes from hand to hand no more often than this.
		for _ in 0..64 {
			let to: Option<String> = given
				.query_row(params![it.owner, created_at, it.project], |row| {
					row.get(0)
				})
				.optional()?;
			let Some(to) = to else {
				break;
			};
			it.owner = to;
		}
		all.push(it);
	}
	Ok(all)
}

/// A plan of a project, open or closed, as a list has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
	/// Its number.
	pub id: PlanId,
	/// Its name.
	pub name: String,
	/// The session that coordinates its work, or did when it was closed.
	pub owner: String,
	/// When it was made.
	pub made_at: Moment,
	/// When it was closed; `None` for an open one.
	pub closed_at: Option<Moment>,
}

/// Every plan of a project: the open ones first, and of both the latest first.
///
/// # Errors
/// That the record could not be read.
pub fn all_of(read: &Connection, project: &str) -> Result<Vec<Listed>> {
	let open = all_open(read)?;
	let mut asked = read.prepare_cached(
		"SELECT number, name, session, created_at, closed_at FROM plans
		 WHERE project = ?1 ORDER BY closed_at IS NOT NULL, number DESC",
	)?;
	let rows = asked.query_map([project], |row| {
		let id = PlanId(row.get(0)?);
		// Its work may have gone to another session since.
		let now = open.iter().find(|it| it.project == project && it.id == id);
		Ok(Listed {
			id,
			name: row.get(1)?,
			owner: now.map_or_else(|| row.get(2), |it| Ok(it.owner.clone()))?,
			made_at: Moment(row.get(3)?),
			closed_at: row.get::<_, Option<i64>>(4)?.map(Moment),
		})
	})?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Whether a session has an open plan in any project.
///
/// # Errors
/// That the record could not be read.
pub fn is_open_in(read: &Connection, session: &str) -> Result<bool> {
	Ok(all_open(read)?.iter().any(|it| it.owner == session))
}

/// The open plans of sessions in a project: those of the first session first,
/// and of each the latest first.
fn open_of(
	read: &Connection,
	project: &str,
	sessions: &[String],
) -> Result<Vec<Kept>> {
	let all = all_open(read)?;
	Ok(sessions
		.iter()
		.flat_map(|session| {
			all.iter()
				.filter(move |it| it.project == project && it.owner == *session)
		})
		.cloned()
		.collect())
}

/// The plan of the first of these sessions that has one: the latest that is not
/// closed.
///
/// # Errors
/// That it could not be read.
pub fn of(
	read: &Connection,
	project: &str,
	sessions: &[String],
) -> Result<Option<Plan>> {
	open_of(read, project, sessions)?
		.first()
		.map(|it| load(read, project, it.id))
		.transpose()
		.map(Option::flatten)
}

/// A plan by its number, closed ones too.
///
/// # Errors
/// That it could not be read.
pub fn load(
	read: &Connection,
	project: &str,
	id: PlanId,
) -> Result<Option<Plan>> {
	let found = read
		.query_row(
			"SELECT number, name, about, decision, approved_at, began
			 FROM plans WHERE project = ?1 AND number = ?2",
			params![project, id.0],
			|row| {
				let decision: Option<String> = row.get(3)?;
				let at: Option<i64> = row.get(4)?;
				Ok(Plan {
					id: PlanId(row.get(0)?),
					name: row.get(1)?,
					about: row.get(2)?,
					approved: decision.zip(at.map(Moment)),
					dropped_then: Vec::new(),
					began: row.get(5)?,
					rows: Vec::new(),
					releases: Vec::new(),
				})
			},
		)
		.optional()?;
	let Some(mut plan) = found else {
		return Ok(None);
	};
	let mut asked = read.prepare_cached(
		"SELECT number, label, title, part_of, note, target, held_why,
			held_until, is_complete, done_at, left_open, dropped_why, added_at,
			dropped_at, begun_at, built_at
		 FROM plan_rows WHERE project = ?1 AND plan = ?2 ORDER BY rank, number",
	)?;
	plan.rows = asked
		.query_map(params![project, plan.id.0], row_of)?
		.collect::<rusqlite::Result<_>>()?;
	if let Some((_, at)) = &plan.approved {
		let mut asked = read.prepare_cached(
			"SELECT DISTINCT row FROM plan_changes AS it WHERE project = ?1
				AND plan = ?2 AND at <= ?3 AND what = 'dropped'
				AND row IS NOT NULL
				AND NOT EXISTS (SELECT 1 FROM plan_changes AS later
					WHERE later.project = it.project AND later.plan = it.plan
					AND later.row = it.row AND later.id > it.id
					AND later.at <= ?3 AND later.what = 'opened')",
		)?;
		plan.dropped_then = asked
			.query_map(params![project, plan.id.0, at.0], |row| row.get(0))?
			.collect::<rusqlite::Result<_>>()?;
	}
	let mut asked = read.prepare_cached(
		"SELECT row, kind, value FROM plan_ties
		 WHERE project = ?1 AND plan = ?2 ORDER BY rowid",
	)?;
	let ties = asked.query_map(params![project, plan.id.0], |row| {
		Ok((
			row.get::<_, u32>(0)?,
			row.get::<_, String>(1)?,
			row.get::<_, String>(2)?,
		))
	})?;
	for tie in ties {
		let (number, kind, value) = tie?;
		let Some(row) = plan.rows.iter_mut().find(|it| it.number == number)
		else {
			continue;
		};
		match kind.as_str() {
			"after" => row.after.extend(value.parse::<u32>()),
			"beside" => row.beside.extend(value.parse::<u32>()),
			"waits" => row.waits_for.push(value),
			"ticket" => row.tickets.push(value),
			_ => row.pointers.push(Pointer { kind, to: value }),
		}
	}
	// Said of one, it is so of both.
	let pairs: Vec<(u32, u32)> = plan
		.rows
		.iter()
		.flat_map(|row| row.beside.iter().map(|other| (*other, row.number)))
		.collect();
	for (number, other) in pairs {
		if let Some(row) = plan.rows.iter_mut().find(|it| it.number == number)
			&& !row.beside.contains(&other)
		{
			row.beside.push(other);
		}
	}
	plan.releases = release::of(read, project, &plan)?;
	Ok(Some(plan))
}

/// The other open plans of the session that has this one: one that took over the
/// work of another may have had one itself.
///
/// # Errors
/// That they could not be read.
pub fn others(
	read: &Connection,
	project: &str,
	plan: PlanId,
) -> Result<Vec<Kept>> {
	let all = all_open(read)?;
	let owner = all
		.iter()
		.find(|it| it.project == project && it.id == plan)
		.map(|it| it.owner.clone());
	Ok(all
		.into_iter()
		.filter(|it| {
			it.project == project
				&& it.id != plan
				&& Some(&it.owner) == owner.as_ref()
		})
		.collect())
}

/// Whether a row was dropped, by itself or with the row that it is a part of.
fn is_dropped(plan: &Plan, row: &Row) -> bool {
	row.dropped.is_some()
		|| row
			.group
			.and_then(|number| plan.row(number))
			.is_some_and(|group| group.dropped.is_some())
}

/// Which row each ticket belongs to: that which names it, or the nearest epic
/// above it. A dropped row has none.
fn owners(plan: &Plan, beads: &[Bead]) -> HashMap<String, u32> {
	let named: HashMap<&str, u32> = plan
		.rows
		.iter()
		.filter(|row| !is_dropped(plan, row))
		.flat_map(|row| {
			row.tickets.iter().map(|ticket| (&**ticket, row.number))
		})
		.collect();
	let above: HashMap<&str, &str> = beads
		.iter()
		.filter_map(|bead| Some((&*bead.id, bead.parent.as_deref()?)))
		.collect();
	let mut owners: HashMap<String, u32> = named
		.iter()
		.map(|(ticket, row)| ((*ticket).to_owned(), *row))
		.collect();
	for bead in beads {
		if let Some(outside) = &bead.outside {
			let row = outside.names.iter().find_map(|it| named.get(&**it));
			for name in row.iter().flat_map(|_| &outside.names) {
				owners.extend(row.map(|row| (name.clone(), *row)));
			}
			owners.extend(row.map(|row| (bead.id.clone(), *row)));
			continue;
		}
		let mut at = &*bead.id;
		// A tracker's epics are no deeper than this, and might have a circle.
		for _ in 0..16 {
			if let Some(row) = named.get(at) {
				owners.insert(bead.id.clone(), *row);
				break;
			}
			let Some(next) = above.get(at) else {
				break;
			};
			at = next;
		}
	}
	owners
}

/// The rows, by their numbers, that these beads belong to, each with its bead.
#[must_use]
pub fn rows_of(
	plan: &Plan,
	beads: &[Bead],
	wanted: &[String],
) -> Vec<(String, u32)> {
	let owners = owners(plan, beads);
	let mut rows: Vec<(String, u32)> = wanted
		.iter()
		.filter_map(|bead| Some((bead.clone(), *owners.get(bead)?)))
		.collect();
	rows.sort();
	rows
}

/// The row that has a ticket by an epic above it, whatever names the ticket
/// itself.
#[must_use]
pub fn by_epic<'a>(look: &'a Look, ticket: &str) -> Option<&'a Row> {
	let beads = look.beads.as_ref()?;
	let bead = beads.iter().find(|bead| bead.id == ticket)?;
	let number = *owners(&look.plan, beads).get(bead.parent.as_ref()?)?;
	look.plan.row(number)
}

/// The epics that have something below them: what is left to do there is that.
fn epics(beads: &[Bead]) -> BTreeSet<&str> {
	let above: BTreeSet<&str> = beads
		.iter()
		.filter_map(|bead| bead.parent.as_deref())
		.collect();
	beads
		.iter()
		.filter(|bead| bead.is_epic && above.contains(&*bead.id))
		.map(|bead| &*bead.id)
		.collect()
}

/// The open tickets that no row has: those that lie under a topmost epic which
/// an epic of the plan lies under too, and how many there are elsewhere. A row
/// that names a single ticket of an epic does not mean the rest of that, unless
/// the plan names no epic at all. An epic is not one beside what lies below it.
fn loose(
	plan: &Plan,
	owners: &HashMap<String, u32>,
	beads: &[Bead],
) -> (Vec<String>, usize) {
	let above: HashMap<&str, &str> = beads
		.iter()
		.filter_map(|bead| Some((&*bead.id, bead.parent.as_deref()?)))
		.collect();
	let top = |id: &str| {
		let mut at = id.to_owned();
		for _ in 0..16 {
			let Some(next) = above.get(&*at) else {
				break;
			};
			at = (*next).to_owned();
		}
		at
	};
	let holds = epics(beads);
	let named: BTreeSet<String> = plan
		.rows
		.iter()
		.filter(|row| !is_dropped(plan, row))
		.flat_map(|row| &row.tickets)
		.filter(|id| holds.contains(&***id))
		.map(|id| top(id))
		.collect();
	let tops = if named.is_empty() {
		owners.keys().map(|id| top(id)).collect()
	} else {
		named
	};
	let (near, far): (Vec<&Bead>, Vec<&Bead>) = beads
		.iter()
		.filter(|bead| {
			bead.is_open()
				&& bead.outside.is_none()
				&& !owners.contains_key(&bead.id)
				&& !holds.contains(&*bead.id)
		})
		.partition(|bead| tops.contains(&top(&bead.id)));
	(near.iter().map(|bead| bead.id.clone()).collect(), far.len())
}

/// What a plan is looked at with.
#[derive(Debug, Clone, Copy)]
pub struct Known<'a> {
	/// Now.
	pub now: Moment,
	/// See [`Look::is_deaf`].
	pub is_deaf: bool,
	/// The project's pieces.
	pub pieces: &'a [Piece],
	/// Its tickets; `None` where nobody could tell, or nobody asked.
	pub beads: Option<&'a Arc<Vec<Bead>>>,
	/// The decisions that the person has made. What is not among them waits.
	pub decided: &'a [String],
	/// The sessions whose work this is.
	pub sessions: &'a [String],
	/// The pieces that landed and are not in the main branch any more.
	pub gone: &'a BTreeSet<PieceId>,
}

/// Looks where every row stands.
#[must_use]
pub fn look(plan: Plan, known: Known<'_>) -> Look {
	let Known {
		now,
		is_deaf,
		pieces,
		beads: tickets,
		decided,
		sessions,
		gone,
	} = known;
	let beads: &[Bead] = tickets.map_or(&[], |it| it.as_slice());
	let is_blind = tickets.is_none() && plan.has_tickets();
	let owners = owners(&plan, beads);
	let holds = epics(beads);
	let seen: BTreeSet<&str> = beads
		.iter()
		.flat_map(|bead| {
			let names = bead.outside.iter().flat_map(|it| &it.names);
			names.map(|it| &**it).chain([&*bead.id])
		})
		.collect();
	let rows_of = |piece: &Piece| -> BTreeSet<u32> {
		// Written with the plan's number: another plan may call its rows alike.
		let mut rows: BTreeSet<u32> = piece
			.rows
			.iter()
			.filter(|name| name.starts_with("P-"))
			.filter_map(|name| plan.numbered(name))
			.filter(|number| plan.row(*number).is_some())
			.collect();
		// What was said of a piece counts for more than its tickets.
		if rows.is_empty() {
			rows.extend(piece.tickets.iter().filter_map(|it| owners.get(it)));
		}
		rows
	};
	let mut open: BTreeMap<u32, Vec<PieceId>> = BTreeMap::new();
	let mut landed: BTreeMap<u32, Vec<PieceId>> = BTreeMap::new();
	let mut untagged = Vec::new();
	let is_there =
		|piece: &&Piece| piece.dropped.is_none() && !gone.contains(&piece.id);
	for piece in pieces.iter().filter(is_there) {
		let rows = rows_of(piece);
		let to = if piece.landed.is_some() {
			&mut landed
		} else {
			if rows.is_empty() && sessions.contains(&piece.session) {
				untagged.push(piece.id);
			}
			&mut open
		};
		for row in rows {
			to.entry(row).or_default().push(piece.id);
		}
	}
	let group_of = |row: &Row| row.group.and_then(|number| plan.row(number));
	let dropped = |row: &Row| -> Option<String> {
		row.dropped.clone().or_else(|| {
			let group = group_of(row)?;
			let why = group.dropped.as_ref()?;
			Some(format!("with {}: {why}", group.called()))
		})
	};
	let is_over_itself = |row: &Row| row.is_over() || dropped(row).is_some();
	// A group is over with its parts: one that is added later opens it again.
	// Nor while something of its own is left.
	let has_own_left = |row: &Row| {
		open.contains_key(&row.number)
			|| row.tickets.iter().any(|it| !seen.contains(&**it))
			|| beads.iter().any(|bead| {
				bead.is_open()
					&& owners.get(&bead.id) == Some(&row.number)
					&& !holds.contains(&*bead.id)
			})
	};
	let is_over: HashMap<u32, bool> = plan
		.rows
		.iter()
		.map(|row| {
			let mut parts = plan.parts(row.number).peekable();
			let is = if parts.peek().is_none() || row.dropped.is_some() {
				is_over_itself(row)
			} else {
				parts.all(is_over_itself)
					&& (row.done_at.is_some() || !has_own_left(row))
			};
			(row.number, is)
		})
		.collect();
	let mut rows: Vec<RowLook> = plan
		.rows
		.iter()
		.map(|row| {
			let number = row.number;
			// An epic is no work of its own beside what lies below it.
			let its: Vec<&Bead> = beads
				.iter()
				.filter(|bead| {
					owners.get(&bead.id) == Some(&number)
						&& !holds.contains(&*bead.id)
				})
				.collect();
			let parts: Vec<&Row> = plan.parts(number).collect();
			let over = parts.iter().filter(|it| is_over_itself(it)).count();
			// What holds up a group holds up its parts.
			let above = [Some(row), group_of(row)];
			let all = || above.iter().flatten();
			let mut before: Vec<u32> = all()
				.flat_map(|it| it.after.iter().copied())
				.filter(|it| !is_over.get(it).copied().unwrap_or(true))
				.collect();
			before.dedup();
			let mut waits: Vec<String> = all()
				.flat_map(|it| &it.waits_for)
				.filter(|id| !decided.contains(id))
				.cloned()
				.collect();
			waits.dedup();
			let held = all().find_map(|it| it.held.clone());
			let open = open.remove(&number).unwrap_or_default();
			// Once all of it landed it is asked whether it is done.
			let is_built = row.built_at.is_some()
				&& (!open.is_empty() || !landed.contains_key(&number));
			let busy_tickets: Vec<String> = its
				.iter()
				.filter(|bead| bead.is_in_progress())
				.filter(|bead| !holds.contains(&*bead.id))
				.map(|bead| bead.id.clone())
				.collect();
			let is_empty = !parts.is_empty()
				&& parts.iter().all(|it| dropped(it).is_some());
			let standing = if let Some(why) = dropped(row) {
				Standing::Dropped(why)
			} else if is_over[&number] && is_empty && row.done_at.is_none() {
				Standing::Dropped("all its parts were".into())
			} else if is_over[&number] {
				Standing::Done
			} else if is_built {
				Standing::Built
			} else if !open.is_empty() || row.begun_at.is_some() {
				Standing::InProgress
			} else if let Some(held) = held {
				Standing::Held(held)
			} else if !waits.is_empty() {
				Standing::Waits(waits)
			} else if !before.is_empty() {
				Standing::Planned(before)
			} else if over > 0 || landed.contains_key(&number) {
				Standing::InProgress
			} else if is_blind && !row.tickets.is_empty()
				|| is_deaf && row.tickets.iter().any(|it| !seen.contains(&**it))
			{
				// A piece that is open may be of it.
				Standing::Unseen
			} else if !busy_tickets.is_empty() {
				Standing::InProgress
			} else {
				Standing::Ready
			};
			RowLook {
				row: row.clone(),
				standing,
				open,
				landed: landed.remove(&number).unwrap_or_default(),
				busy_tickets,
				open_tickets: its
					.iter()
					.filter(|bead| bead.is_open())
					.map(|bead| bead.id.clone())
					.collect(),
				unseen_tickets: row
					.tickets
					.iter()
					.filter(|it| !seen.contains(&***it))
					.cloned()
					.collect(),
				named_open: beads
					.iter()
					.filter(|bead| bead.is_open())
					.filter(|bead| row.tickets.contains(&bead.id))
					.map(|bead| bead.id.clone())
					.collect(),
				unsure: its
					.iter()
					.filter_map(|bead| {
						Some((bead.id.clone(), bead.closed_long_ago(now)?))
					})
					.collect(),
				as_of: its
					.iter()
					.filter(|bead| bead.is_open())
					.filter_map(|bead| Some(bead.outside.as_ref()?.seen_at))
					.min(),
				tickets: its.len(),
				parts: (over, parts.len()),
			}
		})
		.collect();
	// A group is as far as what lies in it.
	let busy: BTreeSet<u32> = rows
		.iter()
		.filter(|it| it.standing == Standing::InProgress)
		.filter_map(|it| it.row.group)
		.collect();
	for look in &mut rows {
		if busy.contains(&look.row.number) && !is_over[&look.row.number] {
			look.standing = Standing::InProgress;
		}
	}
	// And can begin only where one of its parts can.
	let begins: HashMap<u32, Standing> = plan
		.rows
		.iter()
		.filter_map(|row| {
			let mut its = rows
				.iter()
				.filter(|it| it.row.group == Some(row.number))
				.map(|it| &it.standing)
				.filter(|it| {
					!matches!(it, Standing::Done | Standing::Dropped(_))
				})
				.peekable();
			let first = (*its.peek()?).clone();
			let has_ready = its.any(|it| *it == Standing::Ready);
			(!has_ready).then_some((row.number, first))
		})
		.collect();
	for look in &mut rows {
		if look.standing == Standing::Ready
			&& let Some(first) = begins.get(&look.row.number)
		{
			look.standing = first.clone();
		}
	}
	let (loose, elsewhere) = loose(&plan, &owners, beads);
	Look {
		loose,
		elsewhere,
		plan,
		rows,
		untagged,
		beads: tickets.cloned(),
		decided: decided.to_vec(),
		is_deaf,
		now,
	}
}

/// The same plan as the record has it by now, with what the tracker and the
/// ledger said then: asking them takes seconds, in which somebody may have
/// changed it. `None` where it was closed.
fn anew(
	read: &Connection,
	project: &str,
	before: &Look,
	sessions: &[String],
) -> Result<Option<Look>> {
	let is_open = all_open(read)?
		.iter()
		.any(|it| it.project == project && it.id == before.plan.id);
	let Some(plan) = load(read, project, before.plan.id)?.filter(|_| is_open)
	else {
		return Ok(None);
	};
	let pieces = piece::all(read, project, Which::All)?;
	let known = Known {
		now: before.now,
		is_deaf: before.is_deaf,
		pieces: &pieces,
		beads: before.beads.as_ref(),
		decided: &before.decided,
		sessions,
		gone: &gone(read, project, before.plan.id)?,
	};
	Ok(Some(look(plan, known)))
}

/// What is given of a row, to add or to change it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Given {
	/// Which row is changed.
	pub row: Option<String>,
	/// The person's name for it.
	pub label: Option<String>,
	/// What it is about.
	pub title: Option<String>,
	/// The row that it is a part of; empty for none.
	pub group: Option<String>,
	/// The row that it is to come before in the order of work.
	pub before: Option<String>,
	/// The rows that come before it can begin.
	pub after: Option<Vec<String>>,
	/// Those that it may not be worked on beside.
	pub beside: Option<Vec<String>>,
	/// The decisions that hold it up.
	pub waits_for: Option<Vec<String>>,
	/// Its tickets or epics.
	pub tickets: Option<Vec<String>>,
	/// What else it points to, by kind.
	pub links: Option<BTreeMap<String, Vec<String>>>,
	/// What it is needed for; empty for nothing.
	pub target: Option<String>,
	/// One line on it; empty for none.
	pub note: Option<String>,
	/// Whether no more is to come than it is tagged with.
	pub complete: Option<bool>,
	/// add: the day on which it was done, before this plan was begun.
	pub done_on: Option<String>,
}

/// The kinds of [`Pointer`].
const KINDS: [&str; 6] =
	["decision", "design", "report", "review", "pr", "commit"];

/// The most rows that a plan has.
const ROWS_MOST: usize = 400;

/// Notes a change of a plan, which nothing deletes.
pub(crate) fn note(
	write: &Connection,
	(project, plan): (&str, PlanId),
	row: Option<u32>,
	(what, why): (&str, &str),
	now: Moment,
) -> Result<()> {
	write.execute(
		"INSERT INTO plan_changes (project, plan, row, at, what, why)
		 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
		params![project, plan.0, row, now.0, what, line(why)],
	)?;
	Ok(())
}

/// A text of several lines, each without what would move a terminal's cursor.
fn paragraphs(text: &str) -> String {
	let lines: Vec<String> = text.trim().lines().map(line).collect();
	lines.join("\n")
}

/// Begins a plan for a session. Its rows are added with [`add`].
///
/// # Errors
/// That the session has one, or gives no name.
pub fn create(
	write: &Connection,
	(project, session): (&str, &str),
	sessions: &[String],
	(name, about): (&str, &str),
	now: Moment,
) -> Result<PlanId> {
	if let Some(plan) = of(write, project, sessions)? {
		return refused(format!(
			"there is a plan already, {} {}: change that, or close it first",
			plan.id,
			line(&plan.name)
		));
	}
	let name = line(name);
	if name.is_empty() {
		return refused("give the plan a name");
	}
	let id = write.query_row(
		"INSERT INTO plans (project, number, session, name, about, created_at,
			began)
		 SELECT ?1, COALESCE(MAX(number), 0) + 1, ?2, ?3, ?4, ?5, ?5
		 FROM plans WHERE project = ?1 RETURNING number",
		params![project, session, name, paragraphs(about), now.0],
		|row| row.get(0).map(PlanId),
	)?;
	// What landed before is no news of it.
	write.execute(
		"INSERT INTO plan_told (project, plan, piece)
		 SELECT project, ?2, number FROM pieces
		 WHERE project = ?1 AND landed_at IS NOT NULL",
		params![project, id.0],
	)?;
	note(write, (project, id), None, ("created", &name), now)?;
	Ok(id)
}

/// Gives a plan another name, another text on what it is about, or both, and
/// gives the name that it has then. Its history says what it was called.
///
/// # Errors
/// That neither is given or the name is empty, or that it could not be written.
pub fn rename(
	write: &Connection,
	project: &str,
	plan: &Plan,
	(name, about): (Option<&str>, Option<&str>),
	now: Moment,
) -> Result<String> {
	if name.is_none() && about.is_none() {
		return refused("give its new name, or a new about");
	}
	let name = name.map_or_else(|| plan.name.clone(), line);
	if name.is_empty() {
		return refused("give the plan a name");
	}
	write.execute(
		"UPDATE plans SET name = ?3, about = COALESCE(?4, about)
		 WHERE project = ?1 AND number = ?2",
		params![project, plan.id.0, name, about.map(paragraphs)],
	)?;
	if name != plan.name {
		let words = format!("it was called {}", plan.name);
		note(write, (project, plan.id), None, ("renamed", &words), now)?;
	}
	Ok(name)
}

/// Writes a list of ties of one kind in place of those there were.
fn tie(
	write: &Connection,
	(project, plan, row): (&str, PlanId, u32),
	kind: &str,
	values: &[String],
) -> Result<()> {
	write.execute(
		"DELETE FROM plan_ties WHERE project = ?1 AND plan = ?2 AND row = ?3
			AND kind = ?4",
		params![project, plan.0, row, kind],
	)?;
	for value in values.iter().map(|it| line(it)).filter(|it| !it.is_empty()) {
		write.execute(
			"INSERT OR IGNORE INTO plan_ties (project, plan, row, kind, value)
			 VALUES (?1, ?2, ?3, ?4, ?5)",
			params![project, plan.0, row, kind, value],
		)?;
	}
	Ok(())
}

/// Writes what is given of a row that is there. `plan` is as it is by now.
fn write_row(
	write: &Connection,
	project: &str,
	plan: &Plan,
	number: u32,
	given: &Given,
) -> Result<()> {
	let whole = (project, plan.id, number);
	let empty = |text: &Option<String>| text.as_deref().map(line);
	let group = match given.group.as_deref().map(str::trim) {
		None => None,
		Some("") => Some(None),
		Some(name) => Some(Some(plan.meant(name)?.number)),
	};
	if let Some(group) = group {
		write.execute(
			"UPDATE plan_rows SET part_of = ?4
			 WHERE project = ?1 AND plan = ?2 AND number = ?3",
			params![project, plan.id.0, number, group],
		)?;
	}
	write.execute(
		"UPDATE plan_rows SET
			label = CASE WHEN ?4 IS NULL THEN label ELSE NULLIF(?4, '') END,
			title = COALESCE(NULLIF(?5, ''), title),
			note = CASE WHEN ?6 IS NULL THEN note ELSE NULLIF(?6, '') END,
			target = CASE WHEN ?7 IS NULL THEN target ELSE NULLIF(?7, '') END,
			is_complete = COALESCE(?8, is_complete)
		 WHERE project = ?1 AND plan = ?2 AND number = ?3",
		params![
			project,
			plan.id.0,
			number,
			empty(&given.label),
			empty(&given.title),
			empty(&given.note),
			empty(&given.target),
			given.complete
		],
	)?;
	for (kind, names) in [("after", &given.after), ("beside", &given.beside)] {
		let Some(names) = names else {
			continue;
		};
		let mut rows = Vec::new();
		for name in names {
			rows.push(plan.meant(name)?.number.to_string());
		}
		tie(write, whole, kind, &rows)?;
	}
	for (kind, values) in
		[("waits", &given.waits_for), ("ticket", &given.tickets)]
	{
		if let Some(values) = values {
			tie(write, whole, kind, values)?;
		}
	}
	for (kind, values) in given.links.iter().flatten() {
		if !KINDS.contains(&kind.as_str()) {
			return refused(format!(
				"links are of the kinds {}, not {}",
				KINDS.join(", "),
				line(kind)
			));
		}
		// People write a pull request's number with its sign.
		let values: Vec<String> = values
			.iter()
			.map(|it| match kind.as_str() {
				"pr" => it.trim().trim_start_matches('#').to_owned(),
				_ => it.clone(),
			})
			.collect();
		tie(write, whole, kind, &values)?;
	}
	Ok(())
}

/// Refuses a plan that nobody could follow: names that mean two rows, groups in
/// groups, ties to nothing, an order that comes back to itself, and tickets
/// that two rows have.
fn assert_sound(plan: &Plan) -> Result<()> {
	let mut names = BTreeSet::new();
	for row in &plan.rows {
		if row.title.is_empty() {
			return refused("each row needs a title");
		}
		if let Some(label) = &row.label {
			if reads_as_number(label) {
				return refused(format!(
					"{label} reads as a row's number: give it another label"
				));
			}
			if !names.insert(label.to_ascii_lowercase()) {
				return refused(format!("two rows would be called {label}"));
			}
		}
		if let Some(number) = row.group {
			let is_top = plan.row(number).is_some_and(|it| {
				it.group.is_none() && it.number != row.number
			});
			if !is_top {
				return refused(format!(
					"{} cannot be a part of .{number}: a group is a row of the \
					 plan that is no part itself",
					row.called()
				));
			}
		}
		for other in row.after.iter().chain(&row.beside) {
			if *other == row.number {
				return refused("a row cannot be tied to itself");
			}
			if plan.row(*other).is_none() {
				return refused(format!("the plan has no row .{other}"));
			}
		}
	}
	assert_no_circle(plan)?;
	assert_one_owner(plan)
}

/// Refuses an order that comes back to itself, also by way of a group: that
/// waits for its parts, and they for whatever comes before it.
fn assert_no_circle(plan: &Plan) -> Result<()> {
	let before = |row: &Row| {
		let group = row.group.and_then(|number| plan.row(number));
		let mut all = row.after.clone();
		all.extend(group.into_iter().flat_map(|it| &it.after));
		all.extend(plan.parts(row.number).map(|part| part.number));
		all
	};
	for start in &plan.rows {
		let mut seen = BTreeSet::new();
		let mut next = before(start);
		while let Some(number) = next.pop() {
			if number == start.number {
				return refused(format!(
					"{} would come after itself",
					start.called()
				));
			}
			if seen.insert(number)
				&& let Some(row) = plan.row(number)
			{
				next.extend(before(row));
			}
		}
	}
	Ok(())
}

/// Two rows cannot both have one ticket.
fn assert_one_owner(plan: &Plan) -> Result<()> {
	let mut owners: HashMap<&str, &Row> = HashMap::new();
	for row in plan.rows.iter().filter(|row| row.dropped.is_none()) {
		for ticket in &row.tickets {
			if let Some(other) = owners.insert(ticket, row) {
				// The one that was there first has it.
				let (had, wants) = if other.number < row.number {
					(other, row)
				} else {
					(row, other)
				};
				return refused(format!(
					"{} is in {} already, and {} cannot have it too: leave it \
					 out there, and move it with action tickets",
					line(ticket),
					had.called(),
					wants.called()
				));
			}
		}
	}
	Ok(())
}

/// Adds rows at the end of a plan, or where they say. They may name each other
/// by label, whichever comes first.
///
/// # Errors
/// That one is wrong; none is added then.
pub fn add(
	write: &Connection,
	project: &str,
	sessions: &[String],
	rows: &[Given],
	now: Moment,
) -> Result<Vec<u32>> {
	let plan = current(write, project, sessions)?;
	if plan.rows.len() + rows.len() > ROWS_MOST {
		return refused("a plan has at most 400 rows: tickets hold the rest");
	}
	let mut added = Vec::new();
	for given in rows {
		let title = given.title.as_deref().map(line).unwrap_or_default();
		if title.is_empty() {
			return refused("each row needs a title");
		}
		let number: u32 = write.query_row(
			"INSERT INTO plan_rows (project, plan, number, title, label, rank,
				added_at)
			 SELECT ?1, ?2, COALESCE(MAX(number), 0) + 1, ?3, NULLIF(?4, ''),
				COALESCE(MAX(rank), 0) + 1, ?5
			 FROM plan_rows WHERE project = ?1 AND plan = ?2 RETURNING number",
			params![
				project,
				plan.id.0,
				title,
				given.label.as_deref().map(line),
				now.0
			],
			|row| row.get(0),
		)?;
		added.push(number);
		let whole = (project, plan.id);
		note(write, whole, Some(number), ("added", &title), now)?;
	}
	for (number, given) in added.iter().zip(rows) {
		// Anew each time: the last one may have changed the order.
		let plan = current(write, project, sessions)?;
		write_row(write, project, &plan, *number, given)?;
		if let Some(before) = &given.before {
			put_before(write, project, &plan, (*number, before))?;
		}
		if let Some(day) = &given.done_on {
			enter_as_done(write, (project, plan.id, *number), day, now)?;
		}
	}
	assert_sound(&current(write, project, sessions)?)?;
	Ok(added)
}

/// Has a row that is added count as done since a day before the plan was begun.
/// Its history says that this was entered, and not seen.
fn enter_as_done(
	write: &Connection,
	(project, plan, number): (&str, PlanId, u32),
	day: &str,
	now: Moment,
) -> Result<()> {
	let Some(at) = Moment::noon_of(day).filter(|at| at.day() <= now.day())
	else {
		return refused(format!(
			"done_on is a day that has been, such as 2026-12-02, not {}",
			line(day)
		));
	};
	write.execute(
		"UPDATE plan_rows SET done_at = ?4
		 WHERE project = ?1 AND plan = ?2 AND number = ?3",
		params![project, plan.0, number, at.0],
	)?;
	let what = "entered as done";
	let why = format!("on {}, before foreman kept this plan", at.day());
	note(write, (project, plan), Some(number), (what, &why), now)
}

/// Puts a row before another in the order of work.
fn put_before(
	write: &Connection,
	project: &str,
	plan: &Plan,
	(number, before): (u32, &str),
) -> Result<()> {
	let before = plan.meant(before)?.number;
	let mut order: Vec<u32> = plan
		.rows
		.iter()
		.map(|row| row.number)
		.filter(|it| *it != number)
		.collect();
	let at = order
		.iter()
		.position(|it| *it == before)
		.unwrap_or(order.len());
	order.insert(at, number);
	for (rank, number) in (1_i64..).zip(order) {
		write.execute(
			"UPDATE plan_rows SET rank = ?4
			 WHERE project = ?1 AND plan = ?2 AND number = ?3",
			params![project, plan.id.0, number, rank],
		)?;
	}
	Ok(())
}

/// The session's plan.
///
/// # Errors
/// That it has none.
pub fn current(
	read: &Connection,
	project: &str,
	sessions: &[String],
) -> Result<Plan> {
	of(read, project, sessions)?.map_or_else(
		|| refused("this session has no plan: begin one with action create"),
		Ok,
	)
}

/// Changes rows that are there.
///
/// # Errors
/// That one is wrong; none is changed then.
pub fn change(
	write: &Connection,
	project: &str,
	sessions: &[String],
	(rows, why): (&[Given], &str),
	now: Moment,
) -> Result<Vec<u32>> {
	let mut changed = Vec::new();
	for given in rows {
		let plan = current(write, project, sessions)?;
		let Some(name) = &given.row else {
			return refused("say of each which row it is, as row");
		};
		let number = plan.meant(name)?.number;
		if given.done_on.is_some() {
			return refused(
				"done_on is for rows that are added; one that is there is done \
				 by action done",
			);
		}
		write_row(write, project, &plan, number, given)?;
		if let Some(before) = &given.before {
			put_before(write, project, &plan, (number, before))?;
		}
		let whole = (project, plan.id);
		note(write, whole, Some(number), ("changed", why), now)?;
		changed.push(number);
	}
	let plan = current(write, project, sessions)?;
	assert_sound(&plan)?;
	Ok(changed)
}

/// Moves tickets into a row, from wherever they are; or out of all, where none
/// is given.
///
/// # Errors
/// That there is no such row.
pub fn move_tickets(
	write: &Connection,
	project: &str,
	sessions: &[String],
	(tickets, to, why): (&[String], Option<&str>, &str),
	now: Moment,
) -> Result<()> {
	let plan = current(write, project, sessions)?;
	let to = to.map(|name| plan.meant(name)).transpose()?;
	if let Some(row) = to.filter(|row| is_dropped(&plan, row)) {
		return refused(format!("{} was dropped", row.called()));
	}
	for ticket in tickets.iter().map(|it| line(it)) {
		if ticket.is_empty() {
			return refused("a ticket needs a name");
		}
		write.execute(
			"DELETE FROM plan_ties WHERE project = ?1 AND plan = ?2
				AND kind = 'ticket' AND value = ?3",
			params![project, plan.id.0, ticket],
		)?;
		if let Some(row) = to {
			write.execute(
				"INSERT INTO plan_ties (project, plan, row, kind, value)
				 VALUES (?1, ?2, ?3, 'ticket', ?4)",
				params![project, plan.id.0, row.number, ticket],
			)?;
		}
		let words = format!("{ticket}: {why}");
		let what = if to.is_some() {
			"ticket in"
		} else {
			"ticket out"
		};
		let row = to.map(|row| row.number);
		note(write, (project, plan.id), row, (what, &words), now)?;
	}
	Ok(())
}

/// What somebody decides of a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
	/// Its session works on it now.
	Begin,
	/// It is built and has yet to land.
	Built,
	/// It is done; what is still open of it stays so on purpose.
	Done,
	/// It is held.
	Hold(Held),
	/// It is held no more, or not done after all.
	Free,
	/// It is given up.
	Drop,
}

/// Records what was decided of a row.
///
/// # Errors
/// That it has an open piece, or no reason is given where one is needed.
pub fn decide(
	write: &Connection,
	project: &str,
	(before, sessions): (&Look, &[String]),
	(name, verdict, why): (&str, &Verdict, &str),
	now: Moment,
) -> Result<String> {
	let Some(look) = anew(write, project, before, sessions)? else {
		return refused("the plan was closed meanwhile");
	};
	let look = &look;
	let plan = &look.plan;
	let row = plan.meant(name)?;
	let its = look.rows.iter().find(|it| it.row.number == row.number);
	let called = row.called();
	let at = (project, plan.id.0, row.number);
	let is_dropped =
		matches!(its.map(|it| &it.standing), Some(Standing::Dropped(_)));
	let is_done = matches!(its.map(|it| &it.standing), Some(Standing::Done));
	if is_dropped && *verdict != Verdict::Free {
		return refused(format!("{called} was dropped: free it first"));
	}
	if is_done
		&& matches!(verdict, Verdict::Hold(_) | Verdict::Begin | Verdict::Built)
	{
		return refused(format!("{called} is done: free it first"));
	}
	if matches!(verdict, Verdict::Begin | Verdict::Built) {
		if row.held.is_some() {
			return refused(format!("{called} is held: free it first"));
		}
		if plan.parts(row.number).next().is_some() {
			return refused(format!(
				"{called} is as far as its parts are: name the part"
			));
		}
	}
	if look.is_blind() && matches!(verdict, Verdict::Done | Verdict::Drop) {
		return refused(
			"bd did not tell of the plan's tickets, so nobody knows which \
			 pieces are still open on it: try again once it answers",
		);
	}
	if *verdict == Verdict::Free {
		let group = row.group.and_then(|number| plan.row(number));
		if let Some(group) = group.filter(|it| it.dropped.is_some())
			&& row.dropped.is_none()
		{
			return refused(format!(
				"{called} was dropped with {}: free that",
				group.called()
			));
		}
		let is_by_parts = plan.parts(row.number).next().is_some();
		if is_done && is_by_parts && row.done_at.is_none() {
			return refused(format!(
				"{called} is done since its parts are: free the part"
			));
		}
	}
	if *verdict == Verdict::Drop {
		let open = look
			.rows
			.iter()
			.filter(|it| {
				it.row.number == row.number || it.row.group == Some(row.number)
			})
			.find_map(|it| it.open.first());
		if let Some(piece) = open {
			return refused(format!(
				"{piece} is open on {called}: drop or land that first"
			));
		}
	}
	let (what, said) = match verdict {
		Verdict::Begin => {
			write.execute(
				"UPDATE plan_rows SET begun_at = ?4, built_at = NULL
				 WHERE project = ?1 AND plan = ?2 AND number = ?3",
				params![at.0, at.1, at.2, now.0],
			)?;
			("begun", format!("{called} is begun"))
		}
		Verdict::Built => {
			write.execute(
				"UPDATE plan_rows SET built_at = ?4
				 WHERE project = ?1 AND plan = ?2 AND number = ?3",
				params![at.0, at.1, at.2, now.0],
			)?;
			("built", format!("{called} is built"))
		}
		Verdict::Done => {
			if let Some(piece) = its.and_then(|it| it.open.first()) {
				return refused(format!(
					"{called} is not done: {piece} is not in the main branch"
				));
			}
			if plan.parts(row.number).any(|part| !part.is_over()) {
				return refused(format!(
					"{called} is done by itself once its parts are"
				));
			}
			let mut left = Vec::new();
			if let Some(it) = its {
				left.extend(it.open_tickets.iter().cloned());
				let unseen = it.unseen_tickets.iter();
				left.extend(unseen.map(|it| format!("{it} (not seen)")));
			}
			let left = (!left.is_empty()).then(|| left.join(", "));
			write.execute(
				"UPDATE plan_rows SET done_at = ?4, left_open = ?5,
					held_why = NULL, held_until = NULL
				 WHERE project = ?1 AND plan = ?2 AND number = ?3",
				params![at.0, at.1, at.2, now.0, left],
			)?;
			let left = left.map_or_else(String::new, |it| {
				format!(", with {it} left open")
			});
			("done", format!("{called} is done{left}"))
		}
		Verdict::Hold(held) => {
			if held.why.trim().is_empty() {
				return refused("say why it is held");
			}
			write.execute(
				"UPDATE plan_rows SET held_why = ?4, held_until = ?5,
					begun_at = NULL
				 WHERE project = ?1 AND plan = ?2 AND number = ?3",
				params![
					at.0,
					at.1,
					at.2,
					line(&held.why),
					held.until.as_deref().map(line)
				],
			)?;
			("held", format!("{called} is held"))
		}
		Verdict::Free => {
			write.execute(
				"UPDATE plan_rows SET held_why = NULL, held_until = NULL,
					done_at = NULL, left_open = NULL, dropped_why = NULL,
					dropped_at = NULL, is_complete = 0, begun_at = NULL,
					built_at = NULL
				 WHERE project = ?1 AND plan = ?2 AND number = ?3",
				params![at.0, at.1, at.2],
			)?;
			("opened", format!("{called} is open again"))
		}
		Verdict::Drop => {
			if why.trim().is_empty() {
				return refused("say why it is dropped");
			}
			write.execute(
				"UPDATE plan_rows SET dropped_why = ?4, dropped_at = ?5
				 WHERE project = ?1 AND plan = ?2 AND number = ?3",
				params![at.0, at.1, at.2, line(why), now.0],
			)?;
			("dropped", format!("{called} is dropped"))
		}
	};
	let words = match verdict {
		Verdict::Hold(held) => &held.why,
		_ => why,
	};
	let whole = (project, plan.id);
	note(write, whole, Some(row.number), (what, words), now)?;
	// One that was dropped may have had what another has by now.
	if let Some(plan) = load(write, project, plan.id)? {
		assert_sound(&plan)?;
	}
	Ok(said)
}

/// The pull request that brought a commit into the main branch, by what a merge
/// or a squash of GitHub's says: other numbers may be of issues.
#[must_use]
pub fn pull_request(root: &Path, commit: &str) -> Option<String> {
	let asked = ["log", "-1", "--format=%s", commit];
	let subject = git::text(root, &asked).ok()?;
	request_in(&subject)
}

/// The number of the pull request in the first line of a commit's message.
fn request_in(subject: &str) -> Option<String> {
	let subject = subject.trim();
	let number = subject
		.strip_prefix("Merge pull request #")
		.and_then(|rest| rest.split(' ').next())
		.or_else(|| {
			let (_, last) = subject.strip_suffix(')')?.rsplit_once("(#")?;
			Some(last)
		})?;
	let is_number =
		!number.is_empty() && number.chars().all(|it| it.is_ascii_digit());
	is_number.then(|| number.to_owned())
}

/// What a plan knows of the main branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Main {
	/// Its tips when all that is in it was last known.
	pub seen: Option<String>,
	/// Its tips when it was last looked at.
	pub tried: Option<String>,
	/// When that was.
	pub tried_at: Moment,
	/// Whether something in it did not count as landed yet, or could not be told.
	pub is_held_back: bool,
}

impl Main {
	/// Whether to look at it, now that it is at these tips: once it moved, and
	/// each minute while something is held back, which takes all of git.
	#[must_use]
	pub fn is_to_be_looked_at(&self, tips: &str, now: Moment) -> bool {
		!tips.is_empty()
			&& (self.tried.as_deref() != Some(tips)
				|| (self.is_held_back
					&& now.seconds_since(self.tried_at) >= 60))
	}
}

/// What a plan knows of the main branch.
///
/// # Errors
/// That it could not be read.
pub fn main_of(read: &Connection, project: &str, plan: PlanId) -> Result<Main> {
	Ok(read.query_row(
		"SELECT seen_main, tried_main, tried_at, is_held_back FROM plans
		 WHERE project = ?1 AND number = ?2",
		params![project, plan.0],
		|row| {
			Ok(Main {
				seen: row.get(0)?,
				tried: row.get(1)?,
				tried_at: Moment(row.get(2)?),
				is_held_back: row.get(3)?,
			})
		},
	)?)
}

/// Notes what [`main_of`] gives.
///
/// # Errors
/// That it could not be written.
pub fn keep_main(
	write: &Connection,
	project: &str,
	plan: PlanId,
	main: &Main,
) -> Result<()> {
	write.execute(
		"UPDATE plans SET seen_main = ?3, tried_main = ?4, tried_at = ?5,
			is_held_back = ?6
		 WHERE project = ?1 AND number = ?2",
		params![
			project,
			plan.0,
			main.seen,
			main.tried,
			main.tried_at.0,
			main.is_held_back
		],
	)?;
	Ok(())
}

/// The pieces that landed and were found not to be in the main branch any more.
///
/// # Errors
/// That they could not be read.
pub fn gone(
	read: &Connection,
	project: &str,
	plan: PlanId,
) -> Result<BTreeSet<PieceId>> {
	let mut asked = read.prepare_cached(
		"SELECT piece FROM plan_told WHERE project = ?1 AND plan = ?2
			AND gone_at IS NOT NULL",
	)?;
	let rows = asked
		.query_map(params![project, plan.0], |row| row.get(0).map(PieceId))?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// All in the record that a plan's rows are judged by, as one number: whatever
/// changes it, the plan is looked at again.
fn print_of(read: &Connection, project: &str, plan: PlanId) -> Result<i64> {
	let mut hasher = DefaultHasher::new();
	for script in [
		"SELECT number || ' ' || (landed_at IS NOT NULL) || ' '
			|| (dropped_at IS NOT NULL)
		 FROM pieces WHERE project = ?1 AND ?2 > 0 ORDER BY number",
		"SELECT piece || ' ' || what || ' ' || value FROM piece_refs
		 WHERE project = ?1 AND ?2 > 0 AND what IN ('row', 'ticket')
		 ORDER BY piece, what, value",
		"SELECT number || ' ' || COALESCE(part_of, '') || ' ' || is_complete
			|| ' ' || (done_at IS NOT NULL) || ' ' || (dropped_at IS NOT NULL)
			|| ' ' || (held_why IS NOT NULL)
		 FROM plan_rows WHERE project = ?1 AND plan = ?2 ORDER BY number",
		"SELECT piece || ' gone' FROM plan_told
		 WHERE project = ?1 AND plan = ?2 AND gone_at IS NOT NULL
		 ORDER BY piece",
		"SELECT row || ' ' || kind || ' ' || value FROM plan_ties
		 WHERE project = ?1 AND plan = ?2 AND kind <> 'pr'
		 ORDER BY row, kind, value",
	] {
		let mut asked = read.prepare_cached(script)?;
		let rows = asked.query_map(params![project, plan.0], |row| {
			row.get::<_, String>(0)
		})?;
		for row in rows {
			row?.hash(&mut hasher);
		}
		0_u8.hash(&mut hasher);
	}
	Ok(i64::from_ne_bytes(hasher.finish().to_ne_bytes()))
}

/// Whether a plan has to be looked at whole, which asks the tracker and is not
/// done at every turn: something that its rows are judged by has changed; or,
/// once a minute, where only the tracker or the ledger is waited for.
///
/// # Errors
/// That it could not be read.
pub fn has_news(
	read: &Connection,
	project: &str,
	plan: PlanId,
	now: Moment,
) -> Result<bool> {
	/// How often these are asked again.
	const EVERY: i64 = 60_000;
	let (seen, is_due, looked_at): (Option<i64>, bool, i64) = read.query_row(
		"SELECT seen, is_due, looked_at FROM plans
		 WHERE project = ?1 AND number = ?2",
		params![project, plan.0],
		|row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
	)?;
	Ok((is_due && now.0 - looked_at >= EVERY)
		|| seen != Some(print_of(read, project, plan)?))
}

/// Brings a plan up to date: a row whose scope is complete is done by itself
/// once all of it landed, every ticket is known to be closed and nothing holds
/// it up; of another it is asked, when the last of it lands, whether it is.
/// What the session is to hear of it is kept for [`words`]. Where the tickets are
/// not known, nothing is kept or changed until they are.
///
/// # Errors
/// That the record could not be read or written.
pub fn landed(
	write: &Connection,
	project: &str,
	(before, sessions): (&Look, &[String]),
	now: Moment,
) -> Result<()> {
	let Some(look) = anew(write, project, before, sessions)? else {
		return Ok(());
	};
	let look = &look;
	let id = look.plan.id;
	let mut is_due = look.is_blind();
	if !is_due {
		is_due = settle(write, project, look, sessions, now)?;
		// Which piece is of such a row may not be known either.
		is_due |= look.rows.iter().any(|it| {
			it.row.is_complete
				&& !it.row.is_over()
				&& !it.unseen_tickets.is_empty()
		});
	}
	write.execute(
		"UPDATE plans SET is_due = ?3, looked_at = ?4, seen = ?5
		 WHERE project = ?1 AND number = ?2",
		params![project, id.0, is_due, now.0, print_of(write, project, id)?],
	)?;
	Ok(())
}

/// What [`landed`] does where everything is known. Says whether a row waits only
/// for what the tracker or the ledger will tell.
fn settle(
	write: &Connection,
	project: &str,
	look: &Look,
	sessions: &[String],
	now: Moment,
) -> Result<bool> {
	let plan = &look.plan;
	let whole = (project, plan.id);
	let mut new: BTreeMap<PieceId, String> = BTreeMap::new();
	for piece in piece::all(write, project, Which::Finished)? {
		let Some(landing) = &piece.landed else {
			continue;
		};
		let is_new = write.execute(
			"INSERT OR IGNORE INTO plan_told (project, plan, piece)
			 VALUES (?1, ?2, ?3)",
			params![project, plan.id.0, piece.id.0],
		)?;
		let is_ours = sessions.contains(&piece.session)
			|| look.rows.iter().any(|it| it.landed.contains(&piece.id));
		if is_new > 0 && is_ours {
			new.insert(piece.id, landing.commit.clone());
		}
	}
	// Before any of them is done by itself: whether the session did it, and has
	// nothing to hear of it, shows only against how they stand now.
	for piece in new.keys() {
		let rows = open_rows_of(look, *piece);
		keep(write, sessions, plan.id, &Waiting::Landed(*piece, rows))?;
	}
	let mut is_due = false;
	let mut is_any_done = false;
	for it in &look.rows {
		let row = &it.row;
		let its: Vec<&String> =
			it.landed.iter().filter_map(|id| new.get(id)).collect();
		if it.is_over() {
			continue;
		}
		let at = (project, plan.id.0, row.number);
		for commit in &its {
			if let Some(number) = pull_request(Path::new(project), commit) {
				write.execute(
					"INSERT OR IGNORE INTO plan_ties
						(project, plan, row, kind, value)
					 VALUES (?1, ?2, ?3, 'pr', ?4)",
					params![at.0, at.1, at.2, number],
				)?;
			}
		}
		let is_settled = it.open_tickets.is_empty()
			&& it.unsure.is_empty()
			&& it.unseen_tickets.is_empty()
			&& !it.is_held_up();
		let waits = it.may_be_done() && row.is_complete;
		if waits && is_settled {
			write.execute(
				"UPDATE plan_rows SET done_at = ?4
				 WHERE project = ?1 AND plan = ?2 AND number = ?3",
				params![at.0, at.1, at.2, now.0],
			)?;
			let why = "all of it landed, and no ticket is open";
			note(write, whole, Some(row.number), ("done", why), now)?;
			is_any_done = true;
			let its = Waiting::Done(row.number);
			keep(write, sessions, plan.id, &its)?;
			// Such as an epic: all below it is closed, and it is not.
			for ticket in &it.named_open {
				let its = Waiting::Open(ticket.clone());
				keep(write, sessions, plan.id, &its)?;
			}
			continue;
		}
		is_due |= waits;
	}
	if is_any_done && let Some(after) = anew(write, project, look, sessions)? {
		// What only waited for these can begin now.
		for (then, now) in look.rows.iter().zip(&after.rows) {
			if now.standing == Standing::Ready
				&& then.standing != Standing::Ready
			{
				let its = Waiting::Ready(now.row.number);
				keep(write, sessions, plan.id, &its)?;
			}
		}
	}
	Ok(is_due)
}

/// The rows, by their numbers, that a piece which landed is of and that are not
/// over.
fn open_rows_of(look: &Look, piece: PieceId) -> Vec<u32> {
	look.rows
		.iter()
		.filter(|it| !it.is_over() && it.landed.contains(&piece))
		.map(|it| it.row.number)
		.collect()
}

/// What a session is still to hear of its plan. It is kept as a fact in the
/// record, in the table of what each session was told, and worded only when it
/// is told: until then the session may have settled it itself.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Waiting {
	/// That a piece landed, and the rows that it was of and that were not over
	/// then.
	Landed(PieceId, Vec<u32>),
	/// That it is in the main branch no more, and the same of its rows, done
	/// ones too.
	Gone(PieceId, Vec<u32>),
	/// That a piece is in the main branch again. Where the session heard last
	/// that it was gone, it is told as a landing.
	Back(PieceId),
	/// That a row was done by itself.
	Done(u32),
	/// That one can begin, as another was done by itself.
	Ready(u32),
	/// That a ticket of a row which was done by itself is still open.
	Open(String),
}

/// What everything that a session is still to hear of begins with in the table,
/// where it lies beside what each session was told.
const TO_TELL: &str = "to tell ";

impl Waiting {
	/// How it is kept, such as `to tell P-1 landed W-12 4,7`.
	fn name(&self, plan: PlanId) -> String {
		let listed = |rows: &[u32]| {
			let rows: Vec<String> = rows.iter().map(u32::to_string).collect();
			rows.join(",")
		};
		let what = match self {
			Self::Landed(piece, rows) => {
				format!("landed {piece} {}", listed(rows))
			}
			Self::Gone(piece, rows) => format!("gone {piece} {}", listed(rows)),
			Self::Back(piece) => format!("back {piece}"),
			Self::Done(row) => format!("done {row}"),
			Self::Ready(row) => format!("ready {row}"),
			Self::Open(ticket) => format!("open {ticket}"),
		};
		format!("{TO_TELL}{plan} {what}")
	}

	/// Reads what [`name`](Self::name) wrote; `None` for anything else.
	fn read(name: &str, plan: PlanId) -> Option<Self> {
		let name = name.strip_prefix(TO_TELL)?;
		let rest = name.strip_prefix(&format!("{plan} "))?;
		let (what, of) = rest.split_once(' ')?;
		let piece = || -> Option<(PieceId, Vec<u32>)> {
			let (piece, rows) = of.split_once(' ')?;
			let rows = rows.split(',').filter_map(|it| it.parse().ok());
			Some((PieceId::read(piece)?, rows.collect()))
		};
		Some(match what {
			"landed" => piece().map(|(piece, its)| Self::Landed(piece, its))?,
			"gone" => piece().map(|(piece, its)| Self::Gone(piece, its))?,
			"back" => Self::Back(PieceId::read(of)?),
			"done" => Self::Done(of.parse().ok()?),
			"ready" => Self::Ready(of.parse().ok()?),
			"open" => Self::Open(of.to_owned()),
			_ => return None,
		})
	}
}

/// Keeps for these sessions that a piece `has_moved`: that it left the main
/// branch, or is there again.
///
/// Either is kept beside the other, and together they say nothing, as in
/// [`is_as_heard`]. Neither may be left out at once: the session may have been
/// told of the first a moment ago, and only the second is left then. The third
/// in a row takes out the second, as the first says it all again.
fn keep_move(
	write: &Connection,
	sessions: &[String],
	plan: PlanId,
	(piece, has_moved): (PieceId, &Waiting),
) -> Result<()> {
	let is_back = matches!(has_moved, Waiting::Back(_));
	for session in sessions {
		let all = waiting(write, session, plan)?;
		let (mut gone, mut back) = (None, None);
		let mut has_landing = false;
		for (name, what) in all {
			match what {
				Waiting::Gone(it, _) if it == piece => gone = Some(name),
				Waiting::Back(it) if it == piece => back = Some(name),
				Waiting::Landed(it, _) => has_landing |= it == piece,
				_ => {}
			}
		}
		let is_gone = gone.is_some();
		if let (Some(gone), Some(back)) = (gone, back) {
			has_heard(write, session, &[if is_back { gone } else { back }])?;
		} else if !(is_back && has_landing && !is_gone) {
			// Else the session hears that it landed anyway.
			keep(write, std::slice::from_ref(session), plan, has_moved)?;
		}
	}
	Ok(())
}

/// Whether a piece left the main branch and is there again, or the other way
/// round, since the session heard of it: to it, nothing happened.
fn is_as_heard(all: &[(String, Waiting)], piece: PieceId) -> bool {
	all.iter().any(|(_, what)| *what == Waiting::Back(piece))
		&& has_left(all, piece)
}

/// Whether it is still to be told of a piece that it left the main branch.
fn has_left(all: &[(String, Waiting)], piece: PieceId) -> bool {
	all.iter()
		.any(|(_, what)| matches!(what, Waiting::Gone(it, _) if *it == piece))
}

/// Keeps something for these sessions to hear.
fn keep(
	write: &Connection,
	sessions: &[String],
	plan: PlanId,
	what: &Waiting,
) -> Result<()> {
	for session in sessions {
		write.execute(
			"INSERT OR IGNORE INTO told (session, what) VALUES (?1, ?2)",
			params![session, what.name(plan)],
		)?;
	}
	Ok(())
}

/// All that a session is still to hear of a plan, in the order in which it was
/// found, each with the name it is kept by.
fn waiting(
	read: &Connection,
	session: &str,
	plan: PlanId,
) -> Result<Vec<(String, Waiting)>> {
	let mut asked = read.prepare_cached(
		"SELECT what FROM told WHERE session = ?1
			AND substr(what, 1, length(?2)) = ?2 ORDER BY rowid",
	)?;
	let names = asked
		.query_map(params![session, format!("{TO_TELL}{plan} ")], |row| {
			row.get::<_, String>(0)
		})?;
	let mut all = Vec::new();
	for name in names {
		let name = name?;
		if let Some(what) = Waiting::read(&name, plan) {
			all.push((name, what));
		}
	}
	Ok(all)
}

/// Whether a session is still to hear something of a plan, besides what has just
/// been `told`, by the names that [`words`] gave.
///
/// # Errors
/// That it could not be read.
pub fn has_waiting(
	read: &Connection,
	session: &str,
	plan: PlanId,
	told: &[String],
) -> Result<bool> {
	let all = waiting(read, session, plan)?;
	Ok(all.iter().any(|(name, _)| !told.contains(name)))
}

/// Forgets what a session has heard, by the names that [`words`] gave.
///
/// # Errors
/// That it could not be written.
pub fn has_heard(
	write: &Connection,
	session: &str,
	names: &[String],
) -> Result<()> {
	// The table has more, which nobody is to take out by this.
	for name in names.iter().filter(|it| it.starts_with(TO_TELL)) {
		write.execute(
			"DELETE FROM told WHERE session = ?1 AND what = ?2",
			[session, name],
		)?;
	}
	Ok(())
}

/// What a session is told of its plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct News {
	/// The words.
	pub text: String,
	/// What they tell, by the names that [`has_heard`] takes once the session
	/// has them. Until then it is told again.
	pub told: Vec<String>,
	/// Whether a landing or a row is among it, at which the work pauses.
	pub has_landed: bool,
}

/// Words what a session is still to hear of its plan, as it stands at this
/// moment: nothing is asked of a row that is over, and a row is called done or
/// ready only while it is. What holds no more is forgotten. Where the tickets are
/// not known, nothing is said and nothing forgotten.
///
/// # Errors
/// That the record could not be read or written.
pub fn words(
	write: &Connection,
	project: &str,
	before: &Look,
	session: &str,
) -> Result<Option<News>> {
	let sessions = [session.to_owned()];
	let Some(look) = anew(write, project, before, &sessions)? else {
		return Ok(None);
	};
	if look.is_blind() {
		return Ok(None);
	}
	let id = look.plan.id;
	let all = waiting(write, session, id)?;
	let gone = gone(write, project, id)?;
	let row = |number: u32| look.rows.iter().find(|it| it.row.number == number);
	let is_done =
		|number: u32| row(number).is_some_and(|it| it.row.done_at.is_some());
	// A group is also over by a part that was done by itself.
	let is_done_by_itself = |number: u32| {
		let parts = look.plan.parts(number).map(|it| it.number);
		parts.chain([number]).any(|it| {
			is_done(it) && all.iter().any(|(_, its)| *its == Waiting::Done(it))
		})
	};
	let holds = |what: &Waiting| match what {
		// The session has heard of neither, and hears only that it is gone; of
		// a piece without a row not even that.
		Waiting::Landed(piece, _) if gone.contains(piece) => {
			has_left(&all, *piece)
		}
		// Of one whose rows the session settled itself it knows.
		Waiting::Landed(piece, rows) => {
			rows.is_empty()
				|| !open_rows_of(&look, *piece).is_empty()
				|| rows.iter().any(|it| {
					row(*it).is_some_and(|it| !it.is_over())
						|| is_done_by_itself(*it)
				})
		}
		Waiting::Gone(piece, _) => {
			gone.contains(piece) && !is_as_heard(&all, *piece)
		}
		Waiting::Back(piece) => {
			!gone.contains(piece) && !is_as_heard(&all, *piece)
		}
		Waiting::Done(number) => is_done(*number),
		Waiting::Ready(number) => {
			row(*number).is_some_and(|it| it.standing == Standing::Ready)
		}
		Waiting::Open(ticket) => look.rows.iter().any(|it| {
			it.row.done_at.is_some() && it.named_open.contains(ticket)
		}),
	};
	let (held, over): (Vec<_>, Vec<_>) =
		all.iter().partition(|(_, what)| holds(what));
	let names = |all: &[&(String, Waiting)]| -> Vec<String> {
		all.iter().map(|(name, _)| name.clone()).collect()
	};
	has_heard(write, session, &names(&over))?;
	let whats: Vec<&Waiting> = held.iter().map(|(_, what)| what).collect();
	let back = gone_words(&look, &whats);
	let landed = landed_words(&look, &whats, &gone);
	let has_landed = landed.is_some();
	let text: Vec<String> = back.into_iter().chain(landed).collect();
	Ok((!text.is_empty()).then(|| News {
		text: text.join("\n"),
		told: names(&held),
		has_landed,
	}))
}

/// That pieces are in the main branch no more; `None` where none is.
fn gone_words(look: &Look, whats: &[&Waiting]) -> Option<String> {
	let found: Vec<String> = whats
		.iter()
		.filter_map(|what| {
			let Waiting::Gone(piece, rows) = what else {
				return None;
			};
			let rows = rows.iter().filter_map(|it| look.plan.row(*it));
			let rows: Vec<String> = rows.map(Row::called).collect();
			Some(format!("{piece} (row {})", rows.join(", ")))
		})
		.collect();
	(!found.is_empty()).then(|| {
		format!(
			"The main branch was moved back, and no longer has {}. That counts \
			 for no row any more. A row that is done stays so: free it if it \
			 has to be done again, and start a new piece for it.",
			found.join(", ")
		)
	})
}

/// What landed, and what comes of it in the rows; `None` where nothing did and
/// no row moved.
fn landed_words(
	look: &Look,
	whats: &[&Waiting],
	gone: &BTreeSet<PieceId>,
) -> Option<String> {
	let pieces: BTreeSet<PieceId> = whats
		.iter()
		.filter_map(|what| match what {
			Waiting::Landed(piece, _) if !gone.contains(piece) => Some(*piece),
			Waiting::Back(piece) => Some(*piece),
			_ => None,
		})
		.collect();
	let mut said = Vec::new();
	for it in &look.rows {
		let number = it.row.number;
		if whats.contains(&&Waiting::Done(number)) {
			said.push(format!("{} is done", it.row.called()));
		} else if !it.is_over()
			&& it.landed.iter().any(|piece| pieces.contains(piece))
		{
			said.push(left_words(it));
		}
	}
	for it in &look.rows {
		if whats.contains(&&Waiting::Ready(it.row.number)) {
			said.push(format!("{} is ready", it.row.called()));
		}
	}
	let to_close: Vec<&str> = whats
		.iter()
		.filter_map(|what| match what {
			Waiting::Open(ticket) => Some(&**ticket),
			_ => None,
		})
		.collect();
	if said.is_empty() && pieces.is_empty() && to_close.is_empty() {
		return None;
	}
	if said.is_empty() && !pieces.is_empty() {
		said.push("nothing changes in a row".into());
	}
	let mut sentences = Vec::new();
	if !pieces.is_empty() {
		let names: Vec<String> =
			pieces.iter().map(ToString::to_string).collect();
		sentences.push(format!("{} landed.", names.join(", ")));
	}
	if !said.is_empty() {
		let plan = look.plan.id;
		sentences.push(format!("In the plan {plan}: {}.", said.join("; ")));
	}
	if !to_close.is_empty() {
		sentences.push(format!(
			"Still open in the tracker, with nothing left below: {}.",
			to_close.join(", ")
		));
	}
	Some(sentences.join(" "))
}

/// What is left of a row of which something landed, and whose word it waits for.
fn left_words(it: &RowLook) -> String {
	let called = it.row.called();
	let mut left = tickets_left(it);
	if it.is_held_up() {
		left += ", and it is held or waits for an answer";
	}
	let by_itself = it.row.is_complete && it.unsure.is_empty();
	match (it.may_be_done(), by_itself) {
		(true, true) => format!(
			"{called}: all of it landed, {left}: it is done by itself once that \
			 is over"
		),
		(true, false) => format!(
			"{called}: all of it landed, {left}: done? Say so with action done, \
			 or leave it if more is to come"
		),
		_ => format!("{called}: {left}"),
	}
}

/// Which tickets of a row are open or not known, in words.
fn tickets_left(it: &RowLook) -> String {
	let mut parts = Vec::new();
	if !it.open_tickets.is_empty() {
		parts
			.push(format!("{} open", counted(it.open_tickets.len(), "ticket")));
	}
	if !it.unseen_tickets.is_empty() {
		parts.push(format!(
			"foreman cannot see how {} is",
			it.unseen_tickets.join(", ")
		));
	}
	for (id, at) in &it.unsure {
		parts.push(format!("{id} closed when last seen, {}", at.day()));
	}
	if parts.is_empty() {
		"no ticket open".into()
	} else {
		parts.join(", ")
	}
}

/// Finds the pieces of a plan that were in the main branch and are not any
/// more, where that was moved back, and those that are there again, and keeps
/// that once for [`words`]. Until they are back they count for no row.
///
/// # Errors
/// That the record could not be read or written.
pub fn gone_from_main(
	write: &Connection,
	project: &str,
	(look, sessions): (&Look, &[String]),
	main: &[String],
	now: Moment,
) -> Result<()> {
	let root = Path::new(project);
	let id = look.plan.id;
	let mut untold = BTreeSet::new();
	for session in sessions {
		for (_, what) in waiting(write, session, id)? {
			if let Waiting::Landed(piece, _) | Waiting::Back(piece) = what {
				untold.insert(piece);
			}
		}
	}
	let known = gone(write, project, id)?;
	let is_in =
		|commit: &str| main.iter().any(|tip| git::is_in(root, commit, tip));
	for piece in piece::all(write, project, Which::Finished)? {
		let Some(landing) = &piece.landed else {
			continue;
		};
		let its: Vec<u32> = look
			.rows
			.iter()
			.filter(|it| it.landed.contains(&piece.id))
			.map(|it| it.row.number)
			.collect();
		let was_gone = known.contains(&piece.id);
		// One of no row matters only while its landing is still to be told.
		if its.is_empty() && !was_gone && !untold.contains(&piece.id) {
			continue;
		}
		// The merge may have been made anew. A commit that git does not have
		// says nothing: what was there stays there, and what was gone stays
		// gone.
		let is_there = is_in(&landing.commit)
			|| piece.last_commit.as_deref().is_some_and(is_in)
			|| (!was_gone && git::commit(root, &landing.commit).is_none());
		if is_there == was_gone {
			write.execute(
				"INSERT INTO plan_told (project, plan, piece, gone_at)
				 VALUES (?1, ?2, ?3, ?4)
				 ON CONFLICT DO UPDATE SET gone_at = excluded.gone_at",
				params![
					project,
					id.0,
					piece.id.0,
					(!is_there).then_some(now.0)
				],
			)?;
		}
		let has_moved = match (was_gone, is_there) {
			(true, true) => Waiting::Back(piece.id),
			(false, false) if !its.is_empty() => Waiting::Gone(piece.id, its),
			_ => continue,
		};
		keep_move(write, sessions, id, (piece.id, &has_moved))?;
	}
	Ok(())
}

/// Notes with which decision the person approved a plan.
///
/// # Errors
/// That it could not be written.
pub fn approve(
	write: &Connection,
	project: &str,
	plan: PlanId,
	decision: &str,
	now: Moment,
) -> Result<()> {
	write.execute(
		"UPDATE plans SET decision = ?3, approved_at = ?4
		 WHERE project = ?1 AND number = ?2",
		params![project, plan.0, line(decision), now.0],
	)?;
	note(write, (project, plan), None, ("approved", decision), now)
}

/// Closes a plan: the session may then begin another.
///
/// # Errors
/// That it could not be written.
pub fn close(
	write: &Connection,
	project: &str,
	plan: PlanId,
	why: &str,
	now: Moment,
) -> Result<()> {
	write.execute(
		"UPDATE plans SET closed_at = ?3 WHERE project = ?1 AND number = ?2",
		params![project, plan.0, now.0],
	)?;
	note(write, (project, plan), None, ("closed", why), now)
}

/// What happened to a row, the latest first: when, what, and why.
///
/// # Errors
/// That it could not be read.
pub fn changes(
	read: &Connection,
	project: &str,
	plan: PlanId,
	row: u32,
) -> Result<Vec<(Moment, String, String)>> {
	let mut asked = read.prepare_cached(
		"SELECT at, what, why FROM plan_changes WHERE project = ?1
			AND plan = ?2 AND row = ?3 ORDER BY at DESC, id DESC LIMIT 20",
	)?;
	let rows = asked.query_map(params![project, plan.0, row], |row| {
		Ok((Moment(row.get(0)?), row.get(1)?, row.get(2)?))
	})?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// A row as it is written into a file.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Written {
	/// See [`Row::label`].
	#[serde(skip_serializing_if = "Option::is_none")]
	label: Option<String>,
	/// See [`Row::title`].
	title: String,
	/// See [`Row::group`].
	#[serde(skip_serializing_if = "Option::is_none")]
	group: Option<u32>,
	/// See [`Row::note`].
	#[serde(skip_serializing_if = "Option::is_none")]
	note: Option<String>,
	/// See [`Row::target`].
	#[serde(skip_serializing_if = "Option::is_none")]
	target: Option<String>,
	/// See [`Held::why`].
	#[serde(skip_serializing_if = "Option::is_none")]
	held: Option<String>,
	/// See [`Held::until`].
	#[serde(skip_serializing_if = "Option::is_none")]
	held_until: Option<String>,
	/// See [`Row::is_complete`].
	#[serde(skip_serializing_if = "std::ops::Not::not")]
	complete: bool,
	/// See [`Row::begun_at`], in milliseconds since 1970.
	#[serde(skip_serializing_if = "Option::is_none")]
	begun_at: Option<i64>,
	/// See [`Row::built_at`].
	#[serde(skip_serializing_if = "Option::is_none")]
	built_at: Option<i64>,
	/// See [`Row::done_at`].
	#[serde(skip_serializing_if = "Option::is_none")]
	done_at: Option<i64>,
	/// See [`Row::left_open`].
	#[serde(skip_serializing_if = "Option::is_none")]
	left_open: Option<String>,
	/// See [`Row::dropped`].
	#[serde(skip_serializing_if = "Option::is_none")]
	dropped: Option<String>,
	/// See [`Row::dropped_at`].
	#[serde(skip_serializing_if = "Option::is_none")]
	dropped_at: Option<i64>,
	/// See [`Row::added_at`].
	added_at: i64,
	/// See [`Row::after`].
	#[serde(skip_serializing_if = "Vec::is_empty")]
	after: Vec<u32>,
	/// See [`Row::beside`].
	#[serde(skip_serializing_if = "Vec::is_empty")]
	beside: Vec<u32>,
	/// See [`Row::waits_for`].
	#[serde(skip_serializing_if = "Vec::is_empty")]
	waits_for: Vec<String>,
	/// See [`Row::tickets`].
	#[serde(skip_serializing_if = "Vec::is_empty")]
	tickets: Vec<String>,
	/// See [`Row::pointers`], by kind.
	#[serde(skip_serializing_if = "BTreeMap::is_empty")]
	links: BTreeMap<String, Vec<String>>,
}

/// A plan as it is written into a file, from which it can be made again.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenPlan {
	/// The form of the file.
	format: u32,
	/// See [`Plan::began`]: by it a plan made again is known for the same.
	began: i64,
	/// See [`Plan::name`].
	name: String,
	/// See [`Plan::about`].
	about: String,
	/// See [`Plan::approved`].
	#[serde(default, skip_serializing_if = "Option::is_none")]
	approved: Option<(String, i64)>,
	/// The numbers of the rows in the order of work.
	order: Vec<u32>,
	/// The rows, by their numbers from 1 on.
	rows: Vec<Written>,
	/// What is settled of its releases.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	releases: Vec<WrittenRelease>,
}

/// A release as it is written into a file, its times in milliseconds since
/// 1970.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct WrittenRelease {
	/// See [`Release::name`].
	name: String,
	/// See [`Release::closed_at`].
	#[serde(skip_serializing_if = "Option::is_none")]
	closed_at: Option<i64>,
	/// See [`Release::closed_by`].
	#[serde(skip_serializing_if = "Option::is_none")]
	closed_by: Option<String>,
	/// See [`Release::begun_at`].
	#[serde(skip_serializing_if = "Option::is_none")]
	begun_at: Option<i64>,
	/// See [`Release::released_at`].
	#[serde(skip_serializing_if = "Option::is_none")]
	released_at: Option<i64>,
	/// See [`Release::mended`].
	#[serde(skip_serializing_if = "Vec::is_empty")]
	mended: Vec<(String, i64)>,
}

impl From<&Release> for WrittenRelease {
	fn from(it: &Release) -> Self {
		Self {
			name: it.name.clone(),
			closed_at: it.closed_at.map(|at| at.0),
			closed_by: it.closed_by.clone(),
			begun_at: it.begun_at.map(|at| at.0),
			released_at: it.released_at.map(|at| at.0),
			mended: it
				.mended
				.iter()
				.map(|one| (one.what.clone(), one.at.0))
				.collect(),
		}
	}
}

impl From<&WrittenRelease> for Release {
	fn from(it: &WrittenRelease) -> Self {
		Self {
			name: it.name.clone(),
			closed_at: it.closed_at.map(Moment),
			closed_by: it.closed_by.clone(),
			begun_at: it.begun_at.map(Moment),
			released_at: it.released_at.map(Moment),
			mended: it
				.mended
				.iter()
				.map(|(what, at)| Mended {
					what: what.clone(),
					at: Moment(*at),
				})
				.collect(),
		}
	}
}

/// A plan as a text from which [`import`] makes it again.
#[must_use]
pub fn export(plan: &Plan) -> String {
	let mut rows: Vec<&Row> = plan.rows.iter().collect();
	rows.sort_by_key(|row| row.number);
	let written = WrittenPlan {
		format: 1,
		began: plan.began,
		name: plan.name.clone(),
		about: plan.about.clone(),
		approved: plan.approved.clone().map(|(id, at)| (id, at.0)),
		order: plan.rows.iter().map(|row| row.number).collect(),
		rows: rows
			.into_iter()
			.map(|row| {
				let mut links: BTreeMap<String, Vec<String>> = BTreeMap::new();
				for it in &row.pointers {
					links
						.entry(it.kind.clone())
						.or_default()
						.push(it.to.clone());
				}
				Written {
					label: row.label.clone(),
					title: row.title.clone(),
					group: row.group,
					note: row.note.clone(),
					target: row.target.clone(),
					held: row.held.as_ref().map(|it| it.why.clone()),
					held_until: row
						.held
						.as_ref()
						.and_then(|it| it.until.clone()),
					complete: row.is_complete,
					begun_at: row.begun_at.map(|at| at.0),
					built_at: row.built_at.map(|at| at.0),
					done_at: row.done_at.map(|at| at.0),
					left_open: row.left_open.clone(),
					dropped: row.dropped.clone(),
					dropped_at: row.dropped_at.map(|at| at.0),
					added_at: row.added_at.0,
					after: row.after.clone(),
					beside: row.beside.clone(),
					waits_for: row.waits_for.clone(),
					tickets: row.tickets.clone(),
					links,
				}
			})
			.collect(),
		// One that nothing is settled of is there by its rows.
		releases: plan
			.releases
			.iter()
			.filter(|it| {
				it.is_settled()
					|| it.begun_at.is_some()
					|| !it.mended.is_empty()
			})
			.map(WrittenRelease::from)
			.collect(),
	};
	serde_json::to_string_pretty(&written).unwrap_or_default()
}

/// Makes a plan from what [`export`] wrote.
///
/// # Errors
/// That it is no such text, or the session has a plan.
pub fn import(
	write: &Connection,
	whose: (&str, &str),
	sessions: &[String],
	text: &str,
	now: Moment,
) -> Result<PlanId> {
	let written: WrittenPlan = match serde_json::from_str(text) {
		Ok(written) => written,
		Err(error) => {
			return refused(format!("that is no exported plan: {error}"));
		}
	};
	if written.format != 1 {
		return refused("that plan was exported by a newer foreman");
	}
	let project = whose.0;
	let about = (&*written.name, &*written.about);
	let id = create(write, whose, sessions, about, now)?;
	for (number, row) in (1_u32..).zip(&written.rows) {
		let rank = written.order.iter().position(|it| *it == number);
		write.execute(
			"INSERT INTO plan_rows (project, plan, number, label, title,
				part_of, rank, note, target, held_why, held_until, is_complete,
				done_at, left_open, dropped_why, added_at, dropped_at, begun_at,
				built_at)
			 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13,
				?14, ?15, ?16, ?17, ?18, ?19)",
			params![
				project,
				id.0,
				number,
				row.label.as_deref().map(line),
				line(&row.title),
				row.group,
				i64::try_from(rank.unwrap_or(usize::MAX)).unwrap_or(i64::MAX),
				row.note.as_deref().map(line),
				row.target.as_deref().map(line),
				row.held.as_deref().map(line),
				row.held_until.as_deref().map(line),
				row.complete,
				row.done_at,
				row.left_open.as_deref().map(line),
				row.dropped.as_deref().map(line),
				row.added_at,
				row.dropped_at,
				row.begun_at,
				row.built_at
			],
		)?;
		let whole = (project, id, number);
		let numbers = |all: &[u32]| -> Vec<String> {
			all.iter().map(ToString::to_string).collect()
		};
		tie(write, whole, "after", &numbers(&row.after))?;
		tie(write, whole, "beside", &numbers(&row.beside))?;
		tie(write, whole, "waits", &row.waits_for)?;
		tie(write, whole, "ticket", &row.tickets)?;
		for (kind, values) in &row.links {
			if !KINDS.contains(&kind.as_str()) {
				return refused(format!("{} is no kind of link", line(kind)));
			}
			tie(write, whole, kind, values)?;
		}
	}
	for it in &written.releases {
		release::restore(write, (project, id), &Release::from(it), now)?;
	}
	if let Some((decision, at)) = &written.approved {
		approve(write, project, id, decision, Moment(*at))?;
	}
	assert_sound(&current(write, project, sessions)?)?;
	write.execute(
		"UPDATE plans SET began = ?3 WHERE project = ?1 AND number = ?2",
		params![project, id.0, written.began],
	)?;
	take_pieces(write, project, (id, written.began), written.rows.len())?;
	Ok(id)
}

/// Has the pieces that worked on the same plan, closed since, work on the one
/// that was made again from its file. A row that came after the file was written
/// is not in it, and its number is another's by now.
fn take_pieces(
	write: &Connection,
	project: &str,
	(id, began): (PlanId, i64),
	rows: usize,
) -> Result<()> {
	let same: Vec<u32> = {
		let mut asked = write.prepare(
			"SELECT number FROM plans WHERE project = ?1 AND began = ?2
				AND closed_at IS NOT NULL",
		)?;
		let same =
			asked.query_map(params![project, began], |row| row.get(0))?;
		same.collect::<rusqlite::Result<_>>()?
	};
	for plan in same {
		for number in 1..=rows {
			write.execute(
				"UPDATE piece_refs SET value = ?3
				 WHERE project = ?1 AND what = 'row' AND value = ?2",
				params![
					project,
					format!("{}.{number}", PlanId(plan)),
					format!("{id}.{number}")
				],
			)?;
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A bead below another.
	fn bead(id: &str, parent: &str, status: &str) -> Bead {
		Bead {
			id: id.into(),
			parent: (!parent.is_empty()).then(|| parent.into()),
			status: status.into(),
			is_epic: true,
			outside: None,
		}
	}

	/// A row with these tickets.
	fn row(number: u32, tickets: &[&str]) -> Row {
		Row {
			number,
			label: None,
			title: "It".into(),
			group: None,
			note: None,
			target: None,
			held: None,
			is_complete: false,
			done_at: None,
			left_open: None,
			dropped: None,
			dropped_at: None,
			begun_at: None,
			built_at: None,
			added_at: Moment(0),
			after: Vec::new(),
			beside: Vec::new(),
			waits_for: Vec::new(),
			tickets: tickets.iter().map(|&it| it.to_owned()).collect(),
			pointers: Vec::new(),
		}
	}

	#[test]
	fn a_ticket_is_of_the_row_that_names_it_or_the_nearest_epic() {
		let beads = Arc::new(vec![
			bead("p", "", "open"),
			bead("p.g", "p", "open"),
			bead("p.g.1", "p.g", "closed"),
			bead("p.g.2", "p.g", "open"),
			bead("p.g.2.1", "p.g.2", "in_progress"),
			bead("p.7", "p", "open"),
			bead("p.8", "p", "open"),
			bead("p.9", "p", "closed"),
			bead("else", "", "open"),
		]);
		let plan = Plan {
			id: PlanId(1),
			name: "It".into(),
			about: String::new(),
			approved: None,
			dropped_then: Vec::new(),
			began: 0,
			rows: vec![row(1, &["p.g"]), row(2, &["p.g.2", "p.7"])],
			releases: Vec::new(),
		};
		let known = Known {
			now: Moment(0),
			is_deaf: false,
			pieces: &[],
			beads: Some(&beads),
			decided: &[],
			sessions: &[],
			gone: &BTreeSet::new(),
		};
		let look = look(plan, known);
		let its = |at: usize| {
			let it = &look.rows[at];
			(it.tickets, it.open_tickets.join(" "))
		};
		// An epic is not counted beside what lies below it.
		assert_eq!(its(0), (1, String::new()));
		assert_eq!(its(1), (2, "p.g.2.1 p.7".into()));
		// Nothing that is open gets lost.
		assert_eq!((look.loose, look.elsewhere), (vec!["p.8".into()], 1));
	}

	#[test]
	fn only_what_a_merge_says_is_a_pull_request() {
		for (subject, number) in [
			("Merge pull request #633 from x/fix-#7-names", Some("633")),
			("Keep the names (#12)", Some("12")),
			("Mend the crash of issue #12 in the parser", None),
			("Mend it (see #12)", None),
			("Merge branch 'a'", None),
		] {
			assert_eq!(request_in(subject).as_deref(), number, "{subject}");
		}
	}
}
