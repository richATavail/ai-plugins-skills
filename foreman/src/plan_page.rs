//! What a session reads of its plan: few words, and only what is open unless it
//! asks for more.

use std::{
	collections::{BTreeMap, BTreeSet},
	path::Path,
	sync::Arc,
};

use rusqlite::Connection;

use crate::{
	link::{
		Link, ledger,
		tickets::{self, Bead, Outside},
	},
	piece::{self, Which},
	plan::{self, Look, Plan, PlanId, RowLook, Standing},
	release::{self, ReleaseLook},
	session,
	settings::Settings,
	text::{Moment, clip, counted, line},
	trouble::Result,
};

/// The most rows that the line on the state page names of one sort.
const NAMED: usize = 5;

/// The most tickets that the ledger is asked for at once: a command's line has
/// an end.
const ASKED: usize = 200;

/// The beads as they were last asked for, for whoever looks again and again:
/// `bd` goes through all of a project's. That it did not answer is kept too.
#[derive(Debug, Default)]
pub struct Kept {
	/// Of which project, and when that was; `None` before the first time.
	asked: Option<(String, Moment)>,
	/// What came of it.
	beads: Option<Link<Arc<Vec<Bead>>>>,
}

impl Kept {
	/// For how many seconds they are gone by.
	const SECONDS: u64 = 15;

	/// The beads of a project.
	fn beads(&mut self, project: &str, now: Moment) -> Link<Arc<Vec<Bead>>> {
		if let (Some((of, at)), Some(beads)) = (&self.asked, &self.beads)
			&& of == project
			&& now.seconds_since(*at) < Self::SECONDS
		{
			return beads.clone();
		}
		let beads = match tickets::all(Path::new(project)) {
			Link::Read(beads) => Link::Read(Arc::new(beads)),
			Link::Failed(why) => Link::Failed(why),
			Link::NeedsUpdate => Link::NeedsUpdate,
			_ => Link::Off,
		};
		self.asked = Some((project.to_owned(), now));
		self.beads = Some(beads.clone());
		beads
	}
}

/// A session's plan with all that git, the tracker and the ledger show of it.
/// What could not be asked is told as it.
///
/// # Errors
/// That the record could not be read.
pub fn look(
	read: &Connection,
	(home, project): (&Path, &str),
	sessions: &[String],
	now: Moment,
	kept: &mut Kept,
) -> Result<Option<(Look, Vec<String>)>> {
	let Some(plan) = plan::of(read, project, sessions)? else {
		return Ok(None);
	};
	look_at(read, (home, project), (plan, sessions), now, kept).map(Some)
}

/// One plan, as [`look`] gives that of a session.
///
/// # Errors
/// That the record could not be read.
pub fn look_at(
	read: &Connection,
	(home, project): (&Path, &str),
	(plan, sessions): (Plan, &[String]),
	now: Moment,
	kept: &mut Kept,
) -> Result<(Look, Vec<String>)> {
	let mut troubles = Vec::new();
	let beads = if plan.has_tickets() {
		match kept.beads(project, now) {
			Link::Read(beads) => Some(beads),
			Link::Failed(why) => {
				troubles.push(format!(
					"bd did not answer, so the plan's tickets, and the pieces \
					 on them, are not known: {}",
					line(&why)
				));
				None
			}
			Link::NeedsUpdate => {
				troubles.push(
					"bd's answer was not understood, so the plan's tickets, and \
					 the pieces on them, are not known"
						.into(),
				);
				None
			}
			// A project may track its tickets elsewhere, or not at all.
			_ => Some(Arc::default()),
		}
	} else {
		None
	};
	let pieces = piece::all(read, project, Which::All)?;
	let outside = outside(&plan, &pieces, beads.as_deref());
	let (decided, tickets) =
		from_ledger(&plan, (home, project), &outside, now, &mut troubles);
	let beads = beads.map(|beads| match &tickets {
		Some(tickets) if !tickets.is_empty() => {
			Arc::new(beads.iter().chain(tickets).cloned().collect())
		}
		_ => beads,
	});
	let known = plan::Known {
		now,
		is_deaf: tickets.is_none(),
		pieces: &pieces,
		beads: beads.as_ref(),
		decided: &decided,
		sessions,
		gone: &plan::gone(read, project, plan.id)?,
	};
	Ok((plan::look(plan, known), troubles))
}

/// The open plans of a project that other sessions keep than this one, each
/// with whose it is, in words; `None` where there are none. One that has no
/// plan itself may otherwise begin a second for the same work.
///
/// # Errors
/// That the record could not be read.
pub fn of_others(
	read: &Connection,
	project: &str,
	session: &str,
) -> Result<Option<String>> {
	let mut all = Vec::new();
	for it in plan::all_open(read)? {
		if it.project == project && it.owner != session {
			let name = line(&it.name);
			let whose = kept_by(read, &it.owner)?;
			all.push(format!("{} {name}, kept by {whose}", it.id));
		}
	}
	Ok((!all.is_empty()).then(|| all.join("; ")))
}

/// The session that keeps a plan, in words.
///
/// # Errors
/// That the record could not be read.
pub fn kept_by(read: &Connection, owner: &str) -> Result<String> {
	Ok(session::find(read, owner)?.map_or_else(
		|| "a session that is not known any more".into(),
		|it| format!("the {}", it.in_words()),
	))
}

/// Has the ledger show on each of the person's questions that became a bead
/// which row of a plan has it: of every open plan of the project, whichever
/// session's, the latest first. Nothing is asked where no question became one.
pub fn show_on_questions(
	read: &Connection,
	(home, project): (&Path, &str),
	now: Moment,
	kept: &mut Kept,
) {
	ledger::show_plan_rows(home, project, |wanted| {
		let mut rows: BTreeMap<String, String> = BTreeMap::new();
		for one in plan::all_open(read).ok()? {
			if one.project != project {
				continue;
			}
			let plan = plan::load(read, project, one.id).ok()??;
			if !plan.has_tickets() {
				continue;
			}
			let beads = match kept.beads(project, now) {
				Link::Read(beads) => beads,
				// Which bead is below which epic cannot be told now.
				Link::Failed(_) | Link::NeedsUpdate => return None,
				_ => Arc::default(),
			};
			for (bead, number) in plan::rows_of(&plan, &beads, wanted) {
				let name = plan.named(plan.row(number)?);
				rows.entry(bead).or_insert(name);
			}
		}
		Some(rows.into_iter().collect())
	});
}

/// Says of the session's other open plans that they are not shown.
///
/// # Errors
/// That the record could not be read.
pub fn not_shown(
	read: &Connection,
	project: &str,
	shown: PlanId,
) -> Result<Vec<String>> {
	let others = plan::others(read, project, shown)?;
	Ok(others
		.into_iter()
		.map(|it| {
			format!(
				"this session has another open plan, {} {}: it is shown once \
				 {shown} is closed",
				it.id,
				line(&it.name)
			)
		})
		.collect())
}

/// The tickets of a plan and of open pieces that are none of `bd`'s: what the
/// ledger is asked for.
fn outside(
	plan: &Plan,
	pieces: &[piece::Piece],
	beads: Option<&Vec<Bead>>,
) -> Vec<String> {
	let Some(beads) = beads.filter(|_| plan.has_tickets()) else {
		return Vec::new();
	};
	let known: BTreeSet<&str> = beads.iter().map(|it| &*it.id).collect();
	let of_rows = plan.rows.iter().flat_map(|row| &row.tickets);
	let of_pieces = |is_landed: bool| {
		pieces
			.iter()
			.rev()
			.filter(move |it| {
				it.dropped.is_none() && it.landed.is_some() == is_landed
			})
			.flat_map(|piece| &piece.tickets)
	};
	// There is a limit, and the rows go by their own first. What landed is
	// asked for last: it may call a row's ticket by another of its names.
	let mut there = BTreeSet::new();
	of_rows
		.chain(of_pieces(false))
		.chain(of_pieces(true))
		.filter(|id| !known.contains(&***id) && !id.starts_with('-'))
		.filter(|id| there.insert(*id))
		.take(ASKED)
		.cloned()
		.collect()
}

/// The decisions that a plan's rows wait for and that the person has made, and
/// the tickets of other trackers that are asked for; `None` in place of these
/// where the ledger failed to answer and rows go by them. A decision that the ledger
/// does not tell of, that closed by itself or that was dropped is not among
/// them: a row that waits for the person must not begin by mistake.
fn from_ledger(
	plan: &Plan,
	(home, project): (&Path, &str),
	outside: &[String],
	now: Moment,
	troubles: &mut Vec<String>,
) -> (Vec<String>, Option<Vec<Bead>>) {
	let ids: Vec<String> = plan
		.rows
		.iter()
		.flat_map(|row| row.waits_for.iter().cloned())
		.collect();
	if ids.is_empty() && outside.is_empty()
		|| !Settings::of(home, Path::new(project)).reads_ledger
	{
		return (Vec::new(), Some(Vec::new()));
	}
	let of_rows = || plan.rows.iter().flat_map(|row| &row.tickets);
	let asks_for_rows = || of_rows().any(|it| outside.contains(it));
	let read = ledger::read_with(home, project, now, &ids, outside);
	let Some(found) = read.read() else {
		// Without a ledger nobody can tell, and that is no trouble.
		if !matches!(read, Link::Off | Link::Absent) {
			troubles.push(
				"the ledger did not answer, so every row that waits for a \
				 decision still does, and tickets of other trackers are not \
				 known"
					.into(),
			);
		}
		// Of one that is not there nothing more will come.
		let is_failing = matches!(read, Link::Failed(_)) && asks_for_rows();
		return (Vec::new(), (!is_failing).then(Vec::new));
	};
	if found.named_tickets.is_none() && asks_for_rows() {
		troubles.push(
			"the ledger is too old to tell of other trackers' tickets: update \
			 its plugin"
				.into(),
		);
	}
	let decided = ids
		.into_iter()
		.filter(|id| {
			let mut all = found.decisions.iter();
			all.any(|it| it.id == *id && it.is_decided())
		})
		.collect();
	let named = found.named_tickets.iter().flatten();
	(decided, Some(outside_tickets(plan, named)))
}

/// The tickets of other trackers that the ledger told of, each once, however
/// many names it was asked for by.
fn outside_tickets<'a>(
	plan: &Plan,
	named: impl Iterator<Item = &'a ledger::Named>,
) -> Vec<Bead> {
	let mut all: BTreeMap<&str, (&ledger::Named, Vec<String>)> =
		BTreeMap::new();
	for it in named.filter(|it| !it.is_bead) {
		let (_, names) = all.entry(&it.name).or_insert_with(|| {
			(
				it,
				[Some(&it.name), it.url.as_ref()]
					.into_iter()
					.flatten()
					.cloned()
					.collect(),
			)
		});
		// Its ID alone only where the ledger took that for this one: another
		// tracker may have one with the same.
		if !names.contains(&it.asked) {
			names.push(it.asked.clone());
		}
	}
	all.into_values()
		.map(|(it, names)| {
			// Called as the plan calls it, where it does.
			let mut of_rows = plan.rows.iter().flat_map(|row| &row.tickets);
			let id = of_rows.find(|id| names.contains(id));
			Bead {
				id: id.unwrap_or(&it.name).clone(),
				parent: None,
				status: if it.is_open { "open" } else { "closed" }.into(),
				is_epic: false,
				outside: Some(Outside {
					names,
					seen_at: it.seen_at,
				}),
			}
		})
		.collect()
}

/// How many rows that hold work are over, and how many there are: a group is
/// counted by its parts.
#[must_use]
pub fn progress(look: &Look) -> (usize, usize) {
	let works = look.rows.iter().filter(|it| {
		it.parts.1 == 0 && !matches!(it.standing, Standing::Dropped(_))
	});
	let done = works.clone().filter(|it| it.standing == Standing::Done);
	(done.count(), works.count())
}

/// How far the plan is, in words: `19 of 24 done, 3 built`.
#[must_use]
pub fn progress_in_words(look: &Look) -> String {
	let (done, all) = progress(look);
	let is_built =
		|it: &&RowLook| it.parts.1 == 0 && it.standing == Standing::Built;
	match look.rows.iter().filter(is_built).count() {
		0 => format!("{done} of {all} done"),
		built => format!("{done} of {all} done, {built} built"),
	}
}

/// How many tickets of the plan are open, those of finished rows left out.
#[must_use]
pub fn open_tickets(look: &Look) -> usize {
	look.rows
		.iter()
		.filter(|it| !it.row.is_over())
		.map(|it| it.open_tickets.len())
		.sum()
}

/// Rows by what they are called, not too many.
fn names<'a>(rows: impl Iterator<Item = &'a RowLook>) -> String {
	let all: Vec<String> = rows.map(|it| line(&it.row.called())).collect();
	let mut text = all
		.iter()
		.take(NAMED)
		.cloned()
		.collect::<Vec<_>>()
		.join(", ");
	if all.len() > NAMED {
		text += &format!(" and {} more", all.len() - NAMED);
	}
	text
}

/// Which tickets of a row are open, in words; `None` where none is.
fn still_open(it: &RowLook) -> Option<String> {
	let all = &it.open_tickets;
	(!all.is_empty())
		.then(|| format!("{} still open", clip(&line(&all.join(", ")), 60)))
}

/// Rows of which it is asked whether they are done, each with its tickets that
/// are open, or it would look as if that had not been seen.
fn asked<'a>(rows: impl Iterator<Item = &'a RowLook>) -> String {
	let all: Vec<&RowLook> = rows.collect();
	if all.iter().all(|it| it.open_tickets.is_empty()) || all.len() > NAMED {
		return names(all.into_iter());
	}
	let named = all.iter().map(|it| {
		let open = still_open(it).map(|it| format!(" ({it})"));
		line(&it.row.called()) + &open.unwrap_or_default()
	});
	named.collect::<Vec<_>>().join(", ")
}

/// What can begin, in words: of rows that are not to be worked on side by side
/// it says so, for each knot of them.
fn next_words(look: &Look, ready: &[&RowLook]) -> Vec<String> {
	let are_apart = |one: &RowLook, other: &RowLook| {
		look.plan.are_apart(one.row.number, other.row.number)
	};
	let mut left: Vec<&RowLook> = ready.to_vec();
	let mut free = Vec::new();
	let mut parts = Vec::new();
	while !left.is_empty() {
		let mut knot = vec![left.remove(0)];
		let mut at = 0;
		while at < knot.len() {
			let (its, others) =
				left.into_iter().partition(|it| are_apart(knot[at], it));
			knot.extend::<Vec<_>>(its);
			left = others;
			at += 1;
		}
		if knot.len() == 1 {
			free.extend(knot);
			continue;
		}
		let is_each = knot.iter().enumerate().all(|(at, one)| {
			knot[at + 1..].iter().all(|it| are_apart(one, it))
		});
		let named = names(knot.into_iter());
		parts.push(if is_each {
			format!("next one of {named}")
		} else {
			format!("next of {named}, but not all side by side")
		});
	}
	if !free.is_empty() {
		parts.insert(0, format!("next {}", names(free.into_iter())));
	}
	parts
}

/// The plan in one line, for the state page.
#[must_use]
pub fn in_line(look: &Look) -> String {
	let mut parts = vec![format!(
		"{} {}: {}",
		look.plan.id,
		clip(&line(&look.plan.name), 60),
		progress_in_words(look)
	)];
	let tickets = open_tickets(look);
	if tickets > 0 {
		parts[0] += &format!(", {} open", counted(tickets, "ticket"));
	}
	let works = |standing: Standing| {
		look.rows
			.iter()
			.filter(move |it| it.parts.1 == 0 && it.standing == standing)
	};
	let busy: Vec<u32> = works(Standing::InProgress)
		.map(|it| it.row.number)
		.collect();
	let is_free = |it: &&RowLook| {
		!busy
			.iter()
			.any(|other| look.plan.are_apart(it.row.number, *other))
	};
	let now = names(works(Standing::InProgress));
	if !now.is_empty() {
		parts.push(format!("now {now}"));
	}
	let ready: Vec<&RowLook> = works(Standing::Ready).filter(is_free).collect();
	parts.extend(next_words(look, &ready));
	for (word, named) in [
		(
			"done?",
			asked(look.rows.iter().filter(|it| it.asks_for_a_word())),
		),
		("not known", names(works(Standing::Unseen))),
	] {
		if !named.is_empty() {
			parts.push(format!("{word} {named}"));
		}
	}
	let waits = look
		.rows
		.iter()
		.filter(|it| matches!(it.standing, Standing::Waits(_)));
	let waits = names(waits);
	if !waits.is_empty() {
		parts.push(format!("waits for the person: {waits}"));
	}
	if !look.untagged.is_empty() {
		let ids: Vec<String> =
			look.untagged.iter().map(ToString::to_string).collect();
		parts.push(format!("not in the plan: {}", ids.join(", ")));
	}
	if !look.loose.is_empty() {
		/// The most that are named here.
		const FEW: usize = 5;
		let which = if look.loose.len() > FEW {
			" (plan, action show, names them)".to_owned()
		} else {
			format!(": {}", line(&look.loose.join(", ")))
		};
		parts.push(format!(
			"{} in no row{which}",
			counted(look.loose.len(), "open ticket")
		));
	}
	parts.join(" · ")
}

/// Where a row stands, in words.
#[must_use]
pub fn standing_words(look: &Look, it: &RowLook) -> String {
	let called = |numbers: &[u32]| {
		let names: Vec<String> = numbers
			.iter()
			.filter_map(|number| look.plan.row(*number))
			.map(|row| line(&row.called()))
			.collect();
		names.join(", ")
	};
	match &it.standing {
		Standing::Planned(before) => format!("after {}", called(before)),
		Standing::Waits(ids) => {
			format!("waits for the person's answer, {}", line(&ids.join(", ")))
		}
		Standing::Held(held) => {
			let until = held.until.as_deref().map(line);
			let until =
				until.map_or_else(String::new, |it| format!(", until {it}"));
			format!("held{until}: {}", line(&held.why))
		}
		Standing::Unseen => {
			"not known, since how its tickets are cannot be seen now".into()
		}
		Standing::Ready => "ready".into(),
		Standing::InProgress => "in progress".into(),
		Standing::Built => "built, not landed".into(),
		Standing::Done => {
			let day = it.row.done_at.map(|at| format!(" {}", at.day()));
			let day = day.unwrap_or_default();
			let left = it.row.left_open.as_deref().map(line);
			let left = left
				.map_or_else(String::new, |it| format!(", left open: {it}"));
			format!("done{day}{left}")
		}
		Standing::Dropped(why) => format!("dropped: {}", line(why)),
	}
}

/// How much of a row is over, in words: its parts, or its pieces and tickets.
#[must_use]
pub fn progress_words(it: &RowLook) -> Vec<String> {
	let mut parts = Vec::new();
	if it.parts.1 > 0 {
		parts.push(format!("{} of {} parts done", it.parts.0, it.parts.1));
	}
	if !it.open.is_empty() {
		let ids: Vec<String> =
			it.open.iter().map(ToString::to_string).collect();
		parts.push(format!("{} open", ids.join(", ")));
	}
	if it.tickets > 0 && !it.row.is_over() {
		parts.push(format!(
			"{} of {} tickets closed",
			it.tickets - it.open_tickets.len(),
			it.tickets
		));
	}
	if let Some(at) = it.as_of.filter(|_| !it.row.is_over()) {
		parts.push(format!("other trackers as of {}", at.day()));
	}
	let left = it.row.left_open.as_deref().unwrap_or_default();
	let still: Vec<&str> = it
		.named_open
		.iter()
		.map(String::as_str)
		.filter(|id| !left.split([',', ' ']).any(|it| it == *id))
		.collect();
	if it.standing == Standing::Done && !still.is_empty() {
		parts.push(format!(
			"{} still open in the tracker",
			clip(&line(&still.join(", ")), 60)
		));
	}
	if !it.unseen_tickets.is_empty() && !it.row.is_over() {
		parts.push(format!(
			"{} not seen by foreman",
			clip(&line(&it.unseen_tickets.join(", ")), 60)
		));
	}
	parts
}

/// One row in a line.
fn row_line(look: &Look, it: &RowLook) -> String {
	let row = &it.row;
	let mut parts = vec![standing_words(look, it)];
	parts.extend(progress_words(it));
	if it.asks_for_a_word() {
		let what = if it.parts.1 > 0 {
			"all parts are done"
		} else {
			"all of it landed"
		};
		parts.push(match still_open(it) {
			Some(open) => format!("{what}, {open}: done?"),
			None => format!("{what}: done?"),
		});
	}
	if let Some(target) = &row.target {
		parts.push(format!("for {}", line(target)));
	}
	let beside: Vec<String> = row
		.beside
		.iter()
		.filter_map(|number| look.plan.row(*number))
		.filter(|other| !other.is_over())
		.map(|other| line(&other.called()))
		.collect();
	if !beside.is_empty() && !row.is_over() {
		parts.push(format!("not beside {}", beside.join(", ")));
	}
	if let Some(word) = look.plan.since_approval(row) {
		parts.push(word.into());
	}
	if let Some(note) = &row.note {
		parts.push(line(note));
	}
	let inner = if row.group.is_some() { "  " } else { "" };
	format!(
		"{inner}{}.{} {}{}  {}",
		look.plan.id,
		row.number,
		row.label
			.as_ref()
			.map_or_else(String::new, |it| format!("{} ", line(it))),
		line(&row.title),
		parts.join(" · ")
	)
}

/// Which rows are asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wanted {
	/// Finished ones too.
	pub all: bool,
	/// Only those needed for this.
	pub target: Option<String>,
}

/// The plan with a line for each row.
#[must_use]
pub fn rows(look: &Look, wanted: &Wanted) -> String {
	let mut lines = vec![in_line(look)];
	let approved = look.plan.approved.as_ref().map(|(decision, _)| {
		let new = match look.plan.added_since() {
			0 => String::new(),
			new => format!(
				" · {} came after that and are marked new: nothing waits \
					 for the person for it",
				counted(new, "open row")
			),
		};
		format!("approved by {}{new}", line(decision))
	});
	lines.extend(approved);
	if wanted.all && !look.plan.about.is_empty() {
		// Set in, so that none of it reads as a row.
		lines.extend(look.plan.about.lines().map(|it| format!("    {it}")));
	}
	let is_wanted = |it: &RowLook| {
		(wanted.all
			|| !matches!(it.standing, Standing::Done | Standing::Dropped(_)))
			&& wanted.target.as_ref().is_none_or(|target| {
				it.row
					.target
					.as_ref()
					.is_some_and(|own| own.eq_ignore_ascii_case(target))
			})
	};
	// A part stands below its group, wherever it is in the order.
	for top in look.rows.iter().filter(|it| it.row.group.is_none()) {
		let parts: Vec<&RowLook> = look
			.rows
			.iter()
			.filter(|it| it.row.group == Some(top.row.number))
			.filter(|it| is_wanted(it))
			.collect();
		if is_wanted(top) || !parts.is_empty() {
			lines.push(row_line(look, top));
			lines.extend(parts.into_iter().map(|it| row_line(look, it)));
		}
	}
	let left = look
		.rows
		.iter()
		.filter(|it| {
			matches!(it.standing, Standing::Done | Standing::Dropped(_))
		})
		.count();
	if !wanted.all && left > 0 {
		lines.push(format!("not shown: {}", counted(left, "finished row")));
		let still: Vec<String> = look
			.rows
			.iter()
			.filter(|it| it.standing == Standing::Done)
			.filter(|it| it.row.left_open.is_none())
			.flat_map(|it| &it.named_open)
			.map(|id| line(id))
			.collect();
		if !still.is_empty() {
			lines.push(format!(
				"of finished rows, still open in the tracker: {}",
				still.join(", ")
			));
		}
	}
	if !look.loose.is_empty() {
		let ids: Vec<&str> =
			look.loose.iter().take(20).map(String::as_str).collect();
		let more = look.loose.len().saturating_sub(20);
		let more = if more > 0 {
			format!(" and {more} more")
		} else {
			String::new()
		};
		lines.push(format!("in no row: {}{more}", line(&ids.join(", "))));
	}
	if look.elsewhere > 0 {
		lines.push(format!(
			"elsewhere in the tracker: {} in no row",
			counted(look.elsewhere, "open ticket")
		));
	}
	lines.join("\n")
}

/// Everything on one row.
///
/// # Errors
/// That the record could not be read, or has no such row.
pub fn row(
	read: &Connection,
	(project, id): (&str, PlanId),
	look: &Look,
	name: &str,
	now: Moment,
) -> Result<String> {
	let number = look.plan.meant(name)?.number;
	let mut lines = Vec::new();
	for it in look
		.rows
		.iter()
		.filter(|it| it.row.number == number || it.row.group == Some(number))
	{
		lines.push(row_line(look, it));
	}
	let Some(it) = look.rows.iter().find(|it| it.row.number == number) else {
		return Ok(lines.join("\n"));
	};
	let mut add = |label: &str, text: String| {
		if !text.is_empty() {
			lines.push(format!("{label}: {text}"));
		}
	};
	let ids = |all: &[piece::PieceId]| {
		all.iter()
			.map(ToString::to_string)
			.collect::<Vec<_>>()
			.join(", ")
	};
	add("landed", ids(&it.landed));
	add("tickets", line(&it.row.tickets.join(", ")));
	add("open tickets", line(&it.open_tickets.join(", ")));
	for pointer in &it.row.pointers {
		let sign = if pointer.kind == "pr" { "#" } else { "" };
		add(&pointer.kind, format!("{sign}{}", line(&pointer.to)));
	}
	if it.row.is_complete {
		add("scope", "complete: it is done once all has landed".into());
	}
	for (at, what, why) in plan::changes(read, project, id, number)? {
		let why = if why.is_empty() {
			why
		} else {
			format!(": {}", line(&why))
		};
		add(&at.label(now), format!("{what}{why}"));
	}
	Ok(lines.join("\n"))
}

/// A release for the session that builds it: how its list is, its rows, what it
/// lacks, how this project makes a release, and what to do next. `how` is the
/// file that says so, and whether it is there.
#[must_use]
pub fn release(
	look: &Look,
	it: &ReleaseLook<'_>,
	(how, is_there): (Option<&str>, bool),
	now: Moment,
) -> String {
	let name = line(&it.release.name);
	let mut lines = vec![format!(
		"{name} · {} · {}",
		it.list_words("the person", now),
		it.progress_words()
	)];
	lines.extend(it.rows.iter().map(|one| row_line(look, one)));
	for (one, by) in &it.needed {
		let row = &one.row;
		let within = row.target.as_ref();
		let within = within
			.map_or_else(|| "in no release".into(), |it| format!("in {it}"));
		lines.push(format!(
			"needed, and not in it: {} {}, {}, {}; {} comes after it",
			line(&row.called()),
			line(&row.title),
			line(&within),
			standing_words(look, one),
			line(&by.row.called())
		));
	}
	for one in &it.dropped {
		lines.push(format!(
			"dropped since: {} {}",
			line(&one.row.called()),
			line(&one.row.title)
		));
	}
	let mended = it.release.mended.iter();
	lines.extend(mended.map(|it| format!("also mended: {}", line(&it.what))));
	if it.release.released_at.is_some() {
		return lines.join("\n");
	}
	lines.push(match how {
		Some(file) if is_there => {
			format!("how this project releases: {}. Read it first", line(file))
		}
		Some(file) => format!(
			"how this project releases: the settings name {}, which is not \
			 there: ask the person",
			line(file)
		),
		None => "how this project releases: no file says it (release.how in \
		         .claude/foreman.toml names one). Look in the project's \
		         documents, and ask the person where they leave it open"
			.into(),
	});
	let next = if it.release.closed_at.is_none() {
		"next: the list is open. If the person told you to build and release \
		 it, show it to them and ask once, by a decision in the ledger, whether \
		 it is to go as it is; then step close with that decision, and step \
		 begin"
	} else if it.release.begun_at.is_none() {
		"next: if the person told you to build and release it, that is their \
		 yes for this list and this one release, and for nothing after it: say \
		 step begin. Until they do, change nothing"
	} else if it.built() < it.rows.len() {
		"next: build what is left, in the order above. What is needed and not \
		 in it, and every new feature, you ask the person about; a small fault \
		 that you mend on the way you keep with mended"
	} else {
		"next: all of it is built. Release it as the project does, then say \
		 step out"
	};
	lines.push(next.into());
	lines.join("\n")
}

/// The releases whose lists are closed and that are not out, a line each, for
/// the state page.
#[must_use]
pub fn releases_in_lines(look: &Look, now: Moment) -> Vec<String> {
	release::open(look)
		.iter()
		.filter(|it| it.release.is_settled())
		.map(|it| {
			let begun = if it.release.is_under_way() {
				"under way, "
			} else {
				""
			};
			format!(
				"{} {begun}{} · {}",
				line(&it.release.name),
				it.list_words("the person", now),
				it.progress_words()
			)
		})
		.collect()
}

/// A cell of a table in Markdown.
fn cell(text: &str) -> String {
	line(text).replace('|', "\\|")
}

/// A row's note with what else it points to, such as the decision that it comes
/// of; its pull requests stand with its state.
fn noted(row: &plan::Row) -> String {
	let links: Vec<String> = row
		.pointers
		.iter()
		.filter(|it| it.kind != "pr")
		.map(|it| format!("{}: {}", it.kind, it.to))
		.collect();
	let note = row.note.clone().unwrap_or_default();
	match (note.is_empty(), links.is_empty()) {
		(_, true) => note,
		(true, false) => links.join(", "),
		(false, false) => format!("{note} ({})", links.join(", ")),
	}
}

/// The plan as a table in Markdown, for a document of the project. The same
/// plan gives the same text: it says nothing of when it was made.
#[must_use]
pub fn markdown(look: &Look) -> String {
	let mut lines = vec![format!(
		"**{}:** {}, {} open",
		cell(&look.plan.name),
		progress_in_words(look),
		counted(open_tickets(look), "ticket")
	)];
	if !look.plan.about.is_empty() {
		lines.extend([String::new(), look.plan.about.clone()]);
	}
	lines.extend([
		String::new(),
		"| Row | Subject | State | Tickets closed | For | Note |".into(),
		"|---|---|---|---|---|---|".into(),
	]);
	let mut add = |it: &RowLook| {
		let row = &it.row;
		let mut state = match (&it.standing, row.done_at) {
			(Standing::Done, Some(at)) => format!("done {}", at.day()),
			_ => standing_words(look, it),
		};
		let brought: Vec<String> = row
			.pointers
			.iter()
			.filter(|it| it.kind == "pr")
			.map(|it| format!("#{}", it.to))
			.collect();
		if !brought.is_empty() {
			state += &format!(" ({})", brought.join(", "));
		}
		if it.parts.1 > 0 && it.standing != Standing::Done {
			state += &format!(", {} of {} parts", it.parts.0, it.parts.1);
		}
		if let (Some(left), Standing::Done) = (&row.left_open, &it.standing) {
			state += &format!(", left open: {left}");
		}
		let tickets = if it.tickets > 0 {
			format!("{} of {}", it.tickets - it.open_tickets.len(), it.tickets)
		} else {
			String::new()
		};
		let inner = if row.group.is_some() {
			"&nbsp;&nbsp;"
		} else {
			""
		};
		lines.push(format!(
			"| {inner}{} | {} | {} | {tickets} | {} | {} |",
			cell(&row.called()),
			cell(&row.title),
			cell(&state),
			cell(row.target.as_deref().unwrap_or_default()),
			cell(&noted(row))
		));
	};
	for top in look.rows.iter().filter(|it| it.row.group.is_none()) {
		add(top);
		let number = Some(top.row.number);
		look.rows
			.iter()
			.filter(|it| it.row.group == number)
			.for_each(&mut add);
	}
	let mut open = look
		.rows
		.iter()
		.filter(|it| !it.row.is_over() && !it.open_tickets.is_empty())
		.map(|it| {
			format!(
				"- {}: {}",
				cell(&it.row.called()),
				cell(&it.open_tickets.join(", "))
			)
		})
		.peekable();
	if open.peek().is_some() {
		lines.extend([String::new(), "Open tickets:".into(), String::new()]);
		lines.extend(open);
	}
	lines.join("\n")
}
