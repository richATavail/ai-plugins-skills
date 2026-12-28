//! A plan that is worked through over many waves: its rows, what ties them, and
//! where each stands.
//!
//! What git, the tracker and the ledger show is worked out anew each time and
//! never written down: which pieces of a row are open or landed, how many of
//! its tickets are closed, and whether it can begin. The record has only what
//! somebody decided, such as that a row is done or held.

use std::{
	collections::{BTreeMap, BTreeSet, HashMap},
	fmt,
	path::Path,
};

use rusqlite::{Connection, OptionalExtension, Row as Line, params};
use serde::{Deserialize, Serialize};

use crate::{
	git,
	link::tickets::Bead,
	piece::{self, Piece, PieceId, Which},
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
	/// `decision`, `design`, `report`, `review` or `pr`.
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
	/// When it was done.
	pub done_at: Option<Moment>,
	/// What was left open on purpose when it was.
	pub left_open: Option<String>,
	/// Why it was dropped.
	pub dropped: Option<String>,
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
	/// Its rows, in the order of work.
	pub rows: Vec<Row>,
}

impl Plan {
	/// The row of this number.
	#[must_use]
	pub fn row(&self, number: u32) -> Option<&Row> {
		self.rows.iter().find(|row| row.number == number)
	}

	/// The row that somebody means by `P-1.7`, `7` or the person's name for it.
	///
	/// # Errors
	/// That there is none.
	pub fn meant(&self, name: &str) -> Result<&Row> {
		let name = name.trim();
		let own = format!("{}.", self.id);
		let number = name.strip_prefix(&own).unwrap_or(name).parse().ok();
		self.rows
			.iter()
			.find(|row| {
				row.label
					.as_ref()
					.is_some_and(|it| it.eq_ignore_ascii_case(name))
			})
			.or_else(|| self.row(number?))
			.map_or_else(
				|| refused(format!("{} has no row {}", self.id, line(name))),
				Ok,
			)
	}

	/// The parts of a row.
	pub fn parts(&self, number: u32) -> impl Iterator<Item = &Row> {
		self.rows
			.iter()
			.filter(move |row| row.group == Some(number))
	}

	/// Whether a row was added or dropped since the person approved the plan.
	#[must_use]
	pub fn is_since_approval(&self, row: &Row) -> bool {
		self.approved
			.as_ref()
			.is_some_and(|(_, at)| row.added_at > *at)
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
	Held,
	/// It can begin.
	Ready,
	/// Somebody works on it, or a part of it is done.
	InProgress,
	/// It is done.
	Done,
	/// It was given up.
	Dropped,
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
	/// How many tickets it has.
	pub tickets: usize,
	/// How many of its parts are over, and how many there are.
	pub parts: (usize, usize),
}

impl RowLook {
	/// Whether all that it is tagged with has landed, so that it may be done.
	#[must_use]
	pub fn may_be_done(&self) -> bool {
		!self.row.is_over()
			&& self.parts.1 == 0
			&& self.open.is_empty()
			&& !self.landed.is_empty()
	}
}

/// A plan with all that is known of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
	/// The plan.
	pub plan: Plan,
	/// Its rows, in the order of work.
	pub rows: Vec<RowLook>,
	/// Open tickets beside its own, under the same epics, that no row has.
	pub loose: Vec<String>,
	/// Open pieces that no row has.
	pub untagged: Vec<PieceId>,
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
		after: Vec::new(),
		beside: Vec::new(),
		waits_for: Vec::new(),
		tickets: Vec::new(),
		pointers: Vec::new(),
	})
}

/// The plan of a session, or of one whose work it has: the latest that is not
/// closed.
///
/// # Errors
/// That it could not be read.
pub fn of(
	read: &Connection,
	project: &str,
	sessions: &[String],
) -> Result<Option<Plan>> {
	let found = read
		.query_row(
			"SELECT number, name, about, decision, approved_at FROM plans
			 WHERE project = ?1 AND closed_at IS NULL
				AND session IN (SELECT value FROM json_each(?2))
			 ORDER BY number DESC LIMIT 1",
			params![project, serde_json::json!(sessions).to_string()],
			|row| {
				let decision: Option<String> = row.get(3)?;
				let at: Option<i64> = row.get(4)?;
				Ok(Plan {
					id: PlanId(row.get(0)?),
					name: row.get(1)?,
					about: row.get(2)?,
					approved: decision.zip(at.map(Moment)),
					rows: Vec::new(),
				})
			},
		)
		.optional()?;
	let Some(mut plan) = found else {
		return Ok(None);
	};
	let mut asked = read.prepare_cached(
		"SELECT number, label, title, part_of, note, target, held_why,
			held_until, is_complete, done_at, left_open, dropped_why, added_at
		 FROM plan_rows WHERE project = ?1 AND plan = ?2 ORDER BY rank, number",
	)?;
	plan.rows = asked
		.query_map(params![project, plan.id.0], row_of)?
		.collect::<rusqlite::Result<_>>()?;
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
	Ok(Some(plan))
}

/// Which row each ticket belongs to: that which names it, or the nearest epic
/// above it.
fn owners(plan: &Plan, beads: &[Bead]) -> HashMap<String, u32> {
	let named: HashMap<&str, u32> = plan
		.rows
		.iter()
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

/// The open tickets that no row has, though they lie under an epic that others
/// of the plan's lie under too.
fn loose(owners: &HashMap<String, u32>, beads: &[Bead]) -> Vec<String> {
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
	let tops: BTreeSet<String> = owners.keys().map(|id| top(id)).collect();
	let holds: BTreeSet<&str> = above.values().copied().collect();
	beads
		.iter()
		.filter(|bead| {
			bead.is_open()
				&& !owners.contains_key(&bead.id)
				&& !holds.contains(&*bead.id)
				&& tops.contains(&top(&bead.id))
		})
		.map(|bead| bead.id.clone())
		.collect()
}

/// Looks where every row stands. `is_open` says of a decision whether it still
/// waits for the person.
#[must_use]
pub fn look(
	plan: Plan,
	pieces: &[Piece],
	beads: &[Bead],
	is_open: &dyn Fn(&str) -> bool,
) -> Look {
	let owners = owners(&plan, beads);
	let holds: BTreeSet<&str> = beads
		.iter()
		.filter_map(|bead| bead.parent.as_deref())
		.collect();
	let rows_of = |piece: &Piece| -> BTreeSet<u32> {
		let mut rows: BTreeSet<u32> = piece
			.rows
			.iter()
			.filter_map(|name| plan.meant(name).ok())
			.map(|row| row.number)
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
	for piece in pieces.iter().filter(|piece| piece.dropped.is_none()) {
		let rows = rows_of(piece);
		if rows.is_empty() && piece.landed.is_none() {
			untagged.push(piece.id);
		}
		let to = if piece.landed.is_some() {
			&mut landed
		} else {
			&mut open
		};
		for row in rows {
			to.entry(row).or_default().push(piece.id);
		}
	}
	let is_over: HashMap<u32, bool> = plan
		.rows
		.iter()
		.map(|row| {
			let mut parts = plan.parts(row.number).peekable();
			let by_parts = parts.peek().is_some() && parts.all(Row::is_over);
			(row.number, row.is_over() || by_parts)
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
			let parts = plan.parts(number).count();
			let over = plan.parts(number).filter(|it| it.is_over()).count();
			let before: Vec<u32> = row
				.after
				.iter()
				.copied()
				.filter(|it| !is_over.get(it).copied().unwrap_or(true))
				.collect();
			let waits: Vec<String> = row
				.waits_for
				.iter()
				.filter(|id| is_open(id))
				.cloned()
				.collect();
			let open = open.remove(&number).unwrap_or_default();
			let standing = if row.dropped.is_some() {
				Standing::Dropped
			} else if is_over[&number] {
				Standing::Done
			} else if !open.is_empty() {
				Standing::InProgress
			} else if row.held.is_some() {
				Standing::Held
			} else if !waits.is_empty() {
				Standing::Waits(waits)
			} else if !before.is_empty() {
				Standing::Planned(before)
			} else if over > 0 || landed.contains_key(&number) {
				Standing::InProgress
			} else {
				Standing::Ready
			};
			RowLook {
				row: row.clone(),
				standing,
				open,
				landed: landed.remove(&number).unwrap_or_default(),
				open_tickets: its
					.iter()
					.filter(|bead| bead.is_open())
					.map(|bead| bead.id.clone())
					.collect(),
				tickets: its.len(),
				parts: (over, parts),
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
	Look {
		loose: if owners.is_empty() {
			Vec::new()
		} else {
			loose(&owners, beads)
		},
		plan,
		rows,
		untagged,
	}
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
}

/// The kinds of [`Pointer`].
const KINDS: [&str; 5] = ["decision", "design", "report", "review", "pr"];

/// The most rows that a plan has.
const ROWS_MOST: usize = 400;

/// Notes a change of a plan, which nothing deletes.
fn note(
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
			told_at)
		 SELECT ?1, COALESCE(MAX(number), 0) + 1, ?2, ?3, ?4, ?5, ?5
		 FROM plans WHERE project = ?1 RETURNING number",
		params![project, session, name, about.trim(), now.0],
		|row| row.get(0).map(PlanId),
	)?;
	note(write, (project, id), None, ("created", &name), now)?;
	Ok(id)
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
	if let Some(label) = empty(&given.label).filter(|it| !it.is_empty())
		&& let Some(other) = plan.rows.iter().find(|row| {
			row.number != number
				&& row
					.label
					.as_ref()
					.is_some_and(|it| it.eq_ignore_ascii_case(&label))
		}) {
		return refused(format!(
			"row {} is called {label} already",
			other.number
		));
	}
	let group = match given.group.as_deref().map(str::trim) {
		None => None,
		Some("") => Some(None),
		Some(name) => {
			let group = plan.meant(name)?;
			let is_deep = group.group.is_some()
				|| group.number == number
				|| plan.parts(number).next().is_some();
			if is_deep {
				return refused("a part has no parts of its own");
			}
			Some(Some(group.number))
		}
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
			let other = plan.meant(name)?.number;
			if other == number {
				return refused("a row cannot be tied to itself");
			}
			rows.push(other.to_string());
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
		tie(write, whole, kind, values)?;
	}
	Ok(())
}

/// Refuses an order that comes back to itself.
fn assert_no_circle(plan: &Plan) -> Result<()> {
	for start in &plan.rows {
		let mut seen = BTreeSet::new();
		let mut next = start.after.clone();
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
				next.extend(&row.after);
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
				return refused(format!(
					"{} is in {} already: move it with action tickets",
					line(ticket),
					other.called()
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
	let plan = current(write, project, sessions)?;
	for (number, given) in added.iter().zip(rows) {
		write_row(write, project, &plan, *number, given)?;
		if let Some(before) = &given.before {
			put_before(write, project, &plan, (*number, before))?;
		}
	}
	let plan = current(write, project, sessions)?;
	assert_no_circle(&plan)?;
	assert_one_owner(&plan)?;
	Ok(added)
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
		write_row(write, project, &plan, number, given)?;
		if let Some(before) = &given.before {
			put_before(write, project, &plan, (number, before))?;
		}
		// What was asked of it is asked anew.
		write.execute(
			"UPDATE plan_rows SET asked_at = NULL
			 WHERE project = ?1 AND plan = ?2 AND number = ?3",
			params![project, plan.id.0, number],
		)?;
		let whole = (project, plan.id);
		note(write, whole, Some(number), ("changed", why), now)?;
		changed.push(number);
	}
	let plan = current(write, project, sessions)?;
	assert_no_circle(&plan)?;
	assert_one_owner(&plan)?;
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
	for ticket in tickets.iter().map(|it| line(it)) {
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
	/// It is done; with what stays open on purpose, by their IDs.
	Done(Vec<String>),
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
	look: &Look,
	(name, verdict, why): (&str, &Verdict, &str),
	now: Moment,
) -> Result<String> {
	let plan = &look.plan;
	let row = plan.meant(name)?;
	let its = look.rows.iter().find(|it| it.row.number == row.number);
	let called = row.called();
	let at = (project, plan.id.0, row.number);
	let (what, said) = match verdict {
		Verdict::Done(left) => {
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
				"UPDATE plan_rows SET held_why = ?4, held_until = ?5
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
					asked_at = NULL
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
				"UPDATE plan_rows SET dropped_why = ?4
				 WHERE project = ?1 AND plan = ?2 AND number = ?3",
				params![at.0, at.1, at.2, line(why)],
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
	Ok(said)
}

/// The pull request that brought a commit into the main branch, by what its
/// merge or squash says.
#[must_use]
pub fn pull_request(root: &Path, commit: &str) -> Option<String> {
	let asked = ["log", "-1", "--format=%s", commit];
	let subject = git::text(root, &asked).ok()?;
	let (_, after) = subject.rsplit_once('#')?;
	let number: String =
		after.chars().take_while(char::is_ascii_digit).collect();
	(!number.is_empty()).then_some(number)
}

/// Notes where the main branch is, and says whether it was elsewhere when this
/// was last asked.
///
/// # Errors
/// That it could not be written.
pub fn saw_main(
	write: &Connection,
	project: &str,
	plan: PlanId,
	main: &str,
) -> Result<bool> {
	let count = write.execute(
		"UPDATE plans SET seen_main = ?3
		 WHERE project = ?1 AND number = ?2 AND seen_main IS NOT ?3",
		params![project, plan.0, main],
	)?;
	Ok(count > 0)
}

/// Whether anything landed since a plan's session was last told of it. Looking
/// at a whole plan asks the tracker, which is not done at every turn.
///
/// # Errors
/// That it could not be read.
pub fn has_news(
	read: &Connection,
	project: &str,
	plan: PlanId,
) -> Result<bool> {
	Ok(read.query_row(
		"SELECT EXISTS (SELECT 1 FROM pieces JOIN plans
			ON plans.project = pieces.project AND plans.number = ?2
			WHERE pieces.project = ?1 AND landed_at > told_at)",
		params![project, plan.0],
		|row| row.get(0),
	)?)
}

/// Brings a plan up to date with what landed since its session was told: a row
/// whose scope is complete is done by itself; of another it is asked, once,
/// whether it is. Returns what to tell the session, in one message.
///
/// # Errors
/// That the record could not be read or written.
pub fn landed(
	write: &Connection,
	project: &str,
	look: &Look,
	is_open: &dyn Fn(&str) -> bool,
	now: Moment,
) -> Result<Option<String>> {
	let plan = &look.plan;
	let told: i64 = write.query_row(
		"SELECT told_at FROM plans WHERE project = ?1 AND number = ?2",
		params![project, plan.id.0],
		|row| row.get(0),
	)?;
	let pieces = piece::all(write, project, Which::Finished)?;
	let new: Vec<(&Piece, &str)> = pieces
		.iter()
		.filter_map(|piece| {
			let landing = piece.landed.as_ref()?;
			(landing.at.0 > told).then_some((piece, landing.commit.as_str()))
		})
		.collect();
	write.execute(
		"UPDATE plans SET told_at = ?3 WHERE project = ?1 AND number = ?2",
		params![project, plan.id.0, now.0],
	)?;
	if new.is_empty() {
		return Ok(None);
	}
	let mut said = Vec::new();
	let mut done = Vec::new();
	for look_at in &look.rows {
		let its: Vec<&(&Piece, &str)> = new
			.iter()
			.filter(|(piece, _)| look_at.landed.contains(&piece.id))
			.collect();
		if its.is_empty() || look_at.row.is_over() {
			continue;
		}
		let row = &look_at.row;
		let at = (project, plan.id.0, row.number);
		for (_, commit) in &its {
			if let Some(number) = pull_request(Path::new(project), commit) {
				write.execute(
					"INSERT OR IGNORE INTO plan_ties
						(project, plan, row, kind, value)
					 VALUES (?1, ?2, ?3, 'pr', ?4)",
					params![at.0, at.1, at.2, number],
				)?;
			}
		}
		let tickets = look_at.open_tickets.len();
		if look_at.may_be_done() && row.is_complete && tickets == 0 {
			write.execute(
				"UPDATE plan_rows SET done_at = ?4
				 WHERE project = ?1 AND plan = ?2 AND number = ?3",
				params![at.0, at.1, at.2, now.0],
			)?;
			let whole = (project, plan.id);
			let why = "all of it landed";
			note(write, whole, Some(row.number), ("done", why), now)?;
			done.push(row.number);
			said.push(format!("{} is done", row.called()));
			continue;
		}
		let left = match tickets {
			0 => "no ticket open".to_owned(),
			_ => format!("{} open", counted(tickets, "ticket")),
		};
		if look_at.may_be_done() {
			let is_new = write.execute(
				"UPDATE plan_rows SET asked_at = ?4 WHERE project = ?1
					AND plan = ?2 AND number = ?3 AND asked_at IS NULL",
				params![at.0, at.1, at.2, now.0],
			)?;
			if is_new > 0 {
				said.push(format!(
					"{}: all of it landed, {left}: done? Say so with action \
					 done, or leave it if more is to come",
					row.called()
				));
				continue;
			}
		}
		said.push(format!("{}: {left}", row.called()));
	}
	if !done.is_empty() {
		// What only waited for these can begin now.
		let after = self_look(write, project, look, is_open)?;
		for (then, now) in look.rows.iter().zip(&after.rows) {
			if now.standing == Standing::Ready
				&& matches!(then.standing, Standing::Planned(_))
			{
				said.push(format!("{} is ready", now.row.called()));
			}
		}
	}
	let ids: BTreeSet<PieceId> =
		new.iter().map(|(piece, _)| piece.id).collect();
	let names: Vec<String> = ids.iter().map(ToString::to_string).collect();
	if said.is_empty() {
		said.push("no row of the plan has it".into());
	}
	Ok(Some(format!(
		"{} landed. In the plan {}: {}.",
		names.join(", "),
		plan.id,
		said.join("; ")
	)))
}

/// The same plan once more, after rows were done: of the tickets nothing is
/// asked again.
fn self_look(
	read: &Connection,
	project: &str,
	before: &Look,
	is_open: &dyn Fn(&str) -> bool,
) -> Result<Look> {
	let mut plan = before.plan.clone();
	let mut asked = read.prepare_cached(
		"SELECT number, done_at FROM plan_rows
		 WHERE project = ?1 AND plan = ?2",
	)?;
	let rows = asked.query_map(params![project, plan.id.0], |row| {
		Ok((row.get::<_, u32>(0)?, row.get::<_, Option<i64>>(1)?))
	})?;
	for row in rows {
		let (number, done_at) = row?;
		if let Some(row) = plan.rows.iter_mut().find(|it| it.number == number) {
			row.done_at = done_at.map(Moment);
		}
	}
	let pieces = piece::all(read, project, Which::All)?;
	Ok(look(plan, &pieces, &[], is_open))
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
	/// See [`Row::done_at`], in milliseconds since 1970.
	#[serde(skip_serializing_if = "Option::is_none")]
	done_at: Option<i64>,
	/// See [`Row::left_open`].
	#[serde(skip_serializing_if = "Option::is_none")]
	left_open: Option<String>,
	/// See [`Row::dropped`].
	#[serde(skip_serializing_if = "Option::is_none")]
	dropped: Option<String>,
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
}

/// A plan as a text from which [`import`] makes it again.
#[must_use]
pub fn export(plan: &Plan) -> String {
	let mut rows: Vec<&Row> = plan.rows.iter().collect();
	rows.sort_by_key(|row| row.number);
	let written = WrittenPlan {
		format: 1,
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
					done_at: row.done_at.map(|at| at.0),
					left_open: row.left_open.clone(),
					dropped: row.dropped.clone(),
					added_at: row.added_at.0,
					after: row.after.clone(),
					beside: row.beside.clone(),
					waits_for: row.waits_for.clone(),
					tickets: row.tickets.clone(),
					links,
				}
			})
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
				done_at, left_open, dropped_why, added_at)
			 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13,
				?14, ?15, ?16)",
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
				row.left_open,
				row.dropped.as_deref().map(line),
				row.added_at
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
			if KINDS.contains(&kind.as_str()) {
				tie(write, whole, kind, values)?;
			}
		}
	}
	if let Some((decision, at)) = &written.approved {
		approve(write, project, id, decision, Moment(*at))?;
	}
	let plan = current(write, project, sessions)?;
	assert_no_circle(&plan)?;
	assert_one_owner(&plan)?;
	Ok(id)
}

/// The sessions that have an open plan in a project, the latest first.
///
/// # Errors
/// That they could not be read.
pub fn keepers(read: &Connection, project: &str) -> Result<Vec<String>> {
	let mut asked = read.prepare_cached(
		"SELECT session FROM plans WHERE project = ?1 AND closed_at IS NULL
		 ORDER BY number DESC",
	)?;
	let rows = asked.query_map([project], |row| row.get(0))?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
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
		let beads = [
			bead("p", "", "open"),
			bead("p.g", "p", "open"),
			bead("p.g.1", "p.g", "closed"),
			bead("p.g.2", "p.g", "open"),
			bead("p.g.2.1", "p.g.2", "in_progress"),
			bead("p.7", "p", "open"),
			bead("p.8", "p", "open"),
			bead("p.9", "p", "closed"),
			bead("else", "", "open"),
		];
		let plan = Plan {
			id: PlanId(1),
			name: "It".into(),
			about: String::new(),
			approved: None,
			rows: vec![row(1, &["p.g"]), row(2, &["p.g.2", "p.7"])],
		};
		let look = look(plan, &[], &beads, &|_| false);
		let its = |at: usize| {
			let it = &look.rows[at];
			(it.tickets, it.open_tickets.join(" "))
		};
		// An epic is not counted beside what lies below it.
		assert_eq!(its(0), (1, String::new()));
		assert_eq!(its(1), (2, "p.g.2.1 p.7".into()));
		// What lies elsewhere in the tracker is none of the plan's business.
		assert_eq!(look.loose, ["p.8"]);
	}
}
