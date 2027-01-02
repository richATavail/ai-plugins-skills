//! Releases in a plan: which rows go into one, whether that list is still open,
//! and how far it has come.
//!
//! A row says what it is for by its target, and that name is the release. What
//! is known of a release beside its rows is kept apart, so that a name which
//! nobody ever settled anything about is a release with an open list.
//!
//! Once a list is closed, only the person changes it: by a key in the view, or
//! by a decision in the ledger that the session names. What they say of a
//! release, "build and release 1.0", then approves exactly that list.

use std::{cmp::Ordering, collections::BTreeSet};

use rusqlite::{Connection, OptionalExtension, params};

use crate::{
	approval,
	link::ledger::Decision,
	plan::{self, Look, Plan, PlanId, Row, RowLook, Standing},
	text::{Moment, line},
	trouble::{Result, refused},
};

/// The longest name of a release.
const NAME_MOST: usize = 40;

/// Something small that was mended on the way, though it is in no row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mended {
	/// What it was.
	pub what: String,
	/// When that was said.
	pub at: Moment,
}

/// A release, as the record has it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Release {
	/// Its name, `0.13.0`.
	pub name: String,
	/// When its list was closed; `None` while it is open.
	pub closed_at: Option<Moment>,
	/// The decision by which the person had it closed; `None` where they did it
	/// in the view.
	pub closed_by: Option<String>,
	/// When a session began to build and release it.
	pub begun_at: Option<Moment>,
	/// When it was out.
	pub released_at: Option<Moment>,
	/// What was mended on the way.
	pub mended: Vec<Mended>,
}

impl Release {
	/// Whether a session may not change what goes into it.
	#[must_use]
	pub const fn is_settled(&self) -> bool {
		self.closed_at.is_some() || self.released_at.is_some()
	}

	/// Whether it is being built and released.
	#[must_use]
	pub const fn is_under_way(&self) -> bool {
		self.begun_at.is_some() && self.released_at.is_none()
	}
}

/// The order of two names: by the numbers in them, so that 0.9 comes before
/// 0.10.
#[must_use]
pub fn by_version(one: &str, other: &str) -> Ordering {
	let parts = |name: &str| -> Vec<(u64, String)> {
		name.split(['.', '-', ' '])
			.map(|part| {
				let part = part.trim_start_matches(['v', 'V']);
				let number = part.parse().unwrap_or(u64::MAX);
				(number, part.to_lowercase())
			})
			.collect()
	};
	parts(one).cmp(&parts(other)).then_with(|| one.cmp(other))
}

/// The releases of a plan: those that something is kept of, and those that a
/// row names.
///
/// # Errors
/// That they could not be read.
pub(crate) fn of(
	read: &Connection,
	project: &str,
	plan: &Plan,
) -> Result<Vec<Release>> {
	let mut asked = read.prepare_cached(
		"SELECT name, closed_at, closed_by, begun_at, released_at
		 FROM plan_releases WHERE project = ?1 AND plan = ?2",
	)?;
	let moment = |it: Option<i64>| it.map(Moment);
	let mut all: Vec<Release> = asked
		.query_map(params![project, plan.id.0], |row| {
			Ok(Release {
				name: row.get(0)?,
				closed_at: moment(row.get(1)?),
				closed_by: row.get(2)?,
				begun_at: moment(row.get(3)?),
				released_at: moment(row.get(4)?),
				mended: Vec::new(),
			})
		})?
		.collect::<rusqlite::Result<_>>()?;
	for target in plan.rows.iter().filter_map(|row| row.target.as_ref()) {
		if !all.iter().any(|it| it.name.eq_ignore_ascii_case(target)) {
			all.push(Release {
				name: target.clone(),
				..Release::default()
			});
		}
	}
	let mut asked = read.prepare_cached(
		"SELECT release, what, at FROM plan_mended
		 WHERE project = ?1 AND plan = ?2 ORDER BY id",
	)?;
	let mended = asked.query_map(params![project, plan.id.0], |row| {
		let (what, at) = (row.get(1)?, Moment(row.get(2)?));
		Ok((row.get::<_, String>(0)?, Mended { what, at }))
	})?;
	for one in mended {
		let (name, one) = one?;
		let its = all
			.iter_mut()
			.find(|it| it.name.eq_ignore_ascii_case(&name));
		if let Some(its) = its {
			its.mended.push(one);
		}
	}
	all.sort_by(|one, other| by_version(&one.name, &other.name));
	Ok(all)
}

/// A release with its rows, as they stand.
#[derive(Debug, Clone)]
pub struct ReleaseLook<'a> {
	/// What the record has of it.
	pub release: &'a Release,
	/// The rows in it that are not dropped, in the order of work. A part whose
	/// whole is in it too is not named again.
	pub rows: Vec<&'a RowLook>,
	/// Those of it that were dropped.
	pub dropped: Vec<&'a RowLook>,
	/// What is not in it, still to be done, and comes before a row that is;
	/// each with that row.
	pub needed: Vec<(&'a RowLook, &'a RowLook)>,
}

impl ReleaseLook<'_> {
	/// How many of its rows are built, landed or not.
	#[must_use]
	pub fn built(&self) -> usize {
		let is = |it: &&&RowLook| {
			matches!(it.standing, Standing::Built | Standing::Done)
		};
		self.rows.iter().filter(is).count()
	}

	/// Whether nothing is left to do for it: it is out, or all in it was done
	/// and nobody ever closed its list, as with those from before there were
	/// lists.
	#[must_use]
	pub fn is_over(&self) -> bool {
		let is_done = |it: &&RowLook| it.standing == Standing::Done;
		self.release.released_at.is_some()
			|| (self.release.closed_at.is_none()
				&& !(self.rows.is_empty() && self.dropped.is_empty())
				&& self.rows.iter().all(is_done))
	}

	/// How its list is, in words for whoever is told `you` or `the person`.
	#[must_use]
	pub fn list_words(&self, person: &str, now: Moment) -> String {
		let it = self.release;
		if let Some(at) = it.released_at {
			return format!("released {}", at.label(now));
		}
		it.closed_at.map_or_else(
			|| "list open".to_owned(),
			|at| {
				let by = it.closed_by.as_ref();
				let by = by.map_or_else(String::new, |id| {
					format!(" with {}", line(id))
				});
				format!("list closed by {person}{by}, {}", at.label(now))
			},
		)
	}

	/// How far it has come, in words.
	#[must_use]
	pub fn progress_words(&self) -> String {
		let (built, all) = (self.built(), self.rows.len());
		if all == 0 {
			return "nothing in it yet".into();
		}
		let mut words = format!("{built} of {all} built");
		if built < all {
			words += &format!(" · {} to do", all - built);
		}
		if !self.needed.is_empty() {
			let names: BTreeSet<String> =
				self.needed.iter().map(|(it, _)| it.row.called()).collect();
			let names: Vec<String> = names.iter().map(|it| line(it)).collect();
			words += &format!(" · needs {}, not in it", names.join(", "));
		}
		if !self.dropped.is_empty() {
			words += &format!(" · {} dropped", self.dropped.len());
		}
		words
	}
}

/// A release of the plan by its name, with its rows.
#[must_use]
pub fn look<'a>(look: &'a Look, name: &str) -> Option<ReleaseLook<'a>> {
	let release = look
		.plan
		.releases
		.iter()
		.find(|it| it.name.eq_ignore_ascii_case(name.trim()))?;
	let is_for = |number: u32| {
		look.plan.row(number).is_some_and(|row| {
			let target = row.target.as_ref();
			target.is_some_and(|it| it.eq_ignore_ascii_case(&release.name))
		})
	};
	// A part goes along with its whole.
	let is_in = |it: &RowLook| {
		is_for(it.row.number) || it.row.group.is_some_and(is_for)
	};
	let is_named = |it: &&RowLook| {
		is_for(it.row.number) && !it.row.group.is_some_and(is_for)
	};
	let (dropped, rows): (Vec<_>, Vec<_>) = look
		.rows
		.iter()
		.filter(is_named)
		.partition(|it| matches!(it.standing, Standing::Dropped(_)));
	let mut needed: Vec<(&RowLook, &RowLook)> = Vec::new();
	let is_over = |it: &RowLook| {
		matches!(it.standing, Standing::Done | Standing::Dropped(_))
	};
	let mut to_see: Vec<(&RowLook, &RowLook)> = look
		.rows
		.iter()
		.filter(|it| is_in(it) && !is_over(it))
		.map(|it| (it, it))
		.collect();
	let mut seen: BTreeSet<u32> = BTreeSet::new();
	while let Some((one, by)) = to_see.pop() {
		if !seen.insert(one.row.number) {
			continue;
		}
		// What its whole comes after, it does too.
		let whole = one.row.group.and_then(|number| look.plan.row(number));
		let whole = whole.iter().flat_map(|it| &it.after);
		for number in one.row.after.iter().chain(whole) {
			let mut all = look.rows.iter();
			let Some(before) = all.find(|it| it.row.number == *number) else {
				continue;
			};
			if is_over(before) || is_in(before) {
				continue;
			}
			if !needed.iter().any(|(it, _)| it.row.number == *number) {
				needed.push((before, by));
			}
			to_see.push((before, by));
		}
	}
	needed.sort_by_key(|(it, _)| {
		look.rows
			.iter()
			.position(|row| row.row.number == it.row.number)
	});
	Some(ReleaseLook {
		release,
		rows,
		dropped,
		needed,
	})
}

/// All releases of a plan that are not over, each with its rows.
#[must_use]
pub fn open(of: &Look) -> Vec<ReleaseLook<'_>> {
	let all = of.plan.releases.iter();
	all.filter_map(|it| look(of, &it.name))
		.filter(|it| !it.is_over())
		.collect()
}

/// The one that is being released, where there is one.
#[must_use]
pub fn under_way(of: &Look) -> Option<ReleaseLook<'_>> {
	let mut all = of.plan.releases.iter().filter(|it| it.is_under_way());
	look(of, &all.next()?.name)
}

/// The rows that go into a release: those that name it, and the parts of such.
fn rows_of(plan: &Plan, name: &str) -> BTreeSet<u32> {
	let is_for = |row: &Row| {
		let target = row.target.as_ref();
		target.is_some_and(|it| it.eq_ignore_ascii_case(name))
	};
	let is_in = |row: &&Row| {
		let whole = row.group.and_then(|number| plan.row(number));
		is_for(row) || whole.is_some_and(is_for)
	};
	let all = plan.rows.iter().filter(is_in);
	all.map(|row| row.number).collect()
}

/// The releases whose list is closed and that a session changed, as they were
/// before, each with the rows that went in or out.
fn changed<'a>(before: &'a Plan, after: &Plan) -> Vec<(&'a Release, Vec<u32>)> {
	let all = before.releases.iter().filter(|it| it.is_settled());
	all.filter_map(|it| {
		let was = rows_of(before, &it.name);
		let is = rows_of(after, &it.name);
		let changed: Vec<u32> =
			was.symmetric_difference(&is).copied().collect();
		(!changed.is_empty()).then_some((it, changed))
	})
	.collect()
}

/// Why a session may not change these rows of a release by itself.
fn is_closed(plan: &Plan, release: &Release, rows: &[u32]) -> String {
	let rows = rows.iter().filter_map(|number| plan.row(*number));
	let rows: Vec<String> = rows.map(|row| line(&row.called())).collect();
	format!(
		"the list of {} is closed, and {} would change it: put that to the \
		 person as a decision in the ledger that names the release and each of \
		 these, and give the decision here once they said yes. A small fault that is mended on \
		 the way needs no row: action release, with mended",
		line(&release.name),
		rows.join(", ")
	)
}

/// Whether a text has a name in it: not as a part of another, as 1.0 is of 11.0
/// and of 1.0.1.
fn is_named_in(text: &str, name: &str) -> bool {
	let name = name.trim();
	!name.is_empty()
		&& text.match_indices(name).any(|(at, _)| {
			let mut before = text[..at].chars().rev();
			let mut after = text[at + name.len()..].chars();
			let goes_on = |next: Option<char>, more: Option<char>| match next {
				Some('.') => more.is_some_and(char::is_numeric),
				// As in v1.0, where nothing stands before that.
				Some('v') if name.starts_with(char::is_numeric) => {
					more.is_some_and(char::is_alphanumeric)
				}
				Some(next) => next.is_alphanumeric(),
				None => false,
			};
			!goes_on(before.next(), before.next())
				&& !after
					.next()
					.is_some_and(|it| goes_on(Some(it), after.next()))
		})
}

/// What the person answered to a decision by which they had the list of a release
/// closed, opened or changed. Only a yes counts: foreman cannot read what other
/// words mean, and says so in place of guessing.
///
/// # Errors
/// That it is not settled or somebody else answered it, that it is of something
/// else, or that the answer does not begin with yes.
pub fn yes_of(decision: &Decision, release: &str) -> Result<String> {
	let (answer, _) = approval::answered(decision)?;
	let id = line(&decision.id);
	let name = release.to_lowercase();
	let asked = [&*decision.title, answer];
	if !asked
		.iter()
		.any(|it| is_named_in(&it.to_lowercase(), &name))
	{
		return refused(format!(
			"{id} does not name {}, neither in its question nor in the \
			 answer: ask the person about that release",
			line(release)
		));
	}
	let mut words = answer.split(|it: char| !it.is_alphanumeric());
	let first = words.find(|it| !it.is_empty()).unwrap_or_default();
	let is_yes = matches!(
		&*first.to_lowercase(),
		"yes" | "yeah" | "yep" | "ok" | "okay" | "sure"
	);
	if !is_yes {
		return refused(format!(
			"{id} was answered with \"{}\", which does not begin with yes, so \
			 it is not taken for one: give the question choices, of which the \
			 one for it begins with Yes. The person can also do it themselves, \
			 in the plan of foreman's view",
			line(answer)
		));
	}
	Ok(line(answer))
}

/// Refuses a decision that does not name a row which it is to put into a closed
/// list, or take out: by its title, its label or its number. Where the answer
/// names rows, only those are meant, and not all that the question names.
fn assert_names(decision: &Decision, plan: &Plan, row: &Row) -> Result<()> {
	let is_in = |text: &str, row: &Row| {
		let title = row.title.to_lowercase();
		let number = format!("{}.{}", plan.id, row.number);
		let label = row.label.as_deref().unwrap_or_default();
		is_named_in(&text.to_lowercase(), &title)
			|| is_named_in(text, &number)
			|| is_named_in(text, label)
	};
	let (answer, _) = approval::answered(decision)?;
	let is_choice = plan.rows.iter().any(|it| is_in(answer, it));
	let asked = if is_choice { answer } else { &decision.title };
	if is_in(asked, row) {
		return Ok(());
	}
	refused(format!(
		"{} does not name {}: ask the person about each row by its title, its \
		 label or its number",
		line(&decision.id),
		line(&row.called())
	))
}

/// Refuses a decision for a change of a closed list that the person settled
/// before they closed it: what they closed is what they want since.
///
/// # Errors
/// That it is such a one.
fn assert_since(release: &Release, decision: &Decision) -> Result<()> {
	let id = line(&decision.id);
	if release.closed_by.as_ref() == Some(&id) {
		return refused(format!(
			"the list was closed with it: {id} approves it as it is"
		));
	}
	let settled = decision.settled.as_ref().map(|it| it.at);
	if settled
		.zip(release.closed_at)
		.is_some_and(|(at, closed)| at < closed)
	{
		return refused(format!(
			"{id} was settled before the list of {} was closed: ask the person \
			 anew",
			line(&release.name)
		));
	}
	Ok(())
}

/// Has a change of rows go through only where it leaves the closed lists as they
/// are, or the person said yes to it. Their word is kept with each row.
///
/// # Errors
/// That they did not.
pub fn assert_kept(
	write: &Connection,
	project: &str,
	(before, after): (&Plan, &Plan),
	decision: Option<&Decision>,
	now: Moment,
) -> Result<()> {
	for (release, rows) in changed(before, after) {
		let Some(decision) = decision else {
			return refused(is_closed(after, release, &rows));
		};
		assert_since(release, decision)?;
		let answer = yes_of(decision, &release.name)?;
		let what = format!("list of {} changed", line(&release.name));
		let why = format!("{}: {answer}", line(&decision.id));
		for row in rows {
			if let Some(it) = after.row(row) {
				assert_names(decision, after, it)?;
			}
			let whose = (project, after.id);
			plan::note(write, whose, Some(row), (&what, &why), now)?;
		}
	}
	Ok(())
}

/// A name as it is kept: that of a release that is there, however it is
/// written.
///
/// # Errors
/// That it is no name.
fn named(plan: &Plan, name: &str) -> Result<String> {
	let name = line(name);
	let name = name.trim();
	if name.is_empty() {
		return refused("give the release, as target");
	}
	if name.chars().count() > NAME_MOST {
		return refused(format!(
			"the name of a release has at most {NAME_MOST} letters"
		));
	}
	let mut all = plan.releases.iter();
	let known = all.find(|it| it.name.eq_ignore_ascii_case(name));
	Ok(known.map_or_else(|| name.to_owned(), |it| it.name.clone()))
}

/// Keeps something of a release, which is then there also without a row.
fn keep(
	write: &Connection,
	(project, plan): (&str, PlanId),
	name: &str,
	now: Moment,
) -> Result<()> {
	write.execute(
		"INSERT OR IGNORE INTO plan_releases (project, plan, name, made_at)
		 VALUES (?1, ?2, ?3, ?4)",
		params![project, plan.0, name, now.0],
	)?;
	Ok(())
}

/// Whether a list is to be closed or opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
	/// Closed: only the person changes it.
	Closed,
	/// Open: a session does too.
	Open,
}

/// Refuses to close a list by a decision that the person settled before it was
/// opened again, or before a row of it was added or changed: they did not see it
/// as it is.
fn assert_as_answered(
	read: &Connection,
	(project, plan): (&str, &Plan),
	name: &str,
	decision: &Decision,
) -> Result<()> {
	let Some(at) = decision.settled.as_ref().map(|it| it.at) else {
		return Ok(());
	};
	let rows = rows_of(plan, name);
	let mut asked = read.prepare(
		"SELECT row, what FROM plan_changes
		 WHERE project = ?1 AND plan = ?2 AND at > ?3",
	)?;
	let since = asked.query_map(params![project, plan.id.0, at.0], |row| {
		Ok((row.get::<_, Option<u32>>(0)?, row.get::<_, String>(1)?))
	})?;
	let opened = format!("list opened: {name}");
	for change in since {
		let (row, what) = change?;
		let is_of_list = row.is_some_and(|it| rows.contains(&it))
			&& matches!(&*what, "added" | "changed");
		if is_of_list || what == opened {
			return refused(format!(
				"the list of {} was changed or opened since the person settled \
				 {}: show it to them as it is, and ask anew",
				line(name),
				line(&decision.id)
			));
		}
	}
	Ok(())
}

/// Closes the list of a release, or opens it again. `by` is the decision with
/// which the person said so; `None` where they did it themselves in the view.
/// Gives the name as it is kept.
///
/// # Errors
/// That it is out, has no row, or could not be written.
pub fn set_list(
	write: &Connection,
	(project, plan): (&str, &Plan),
	name: &str,
	(list, by): (List, Option<&Decision>),
	now: Moment,
) -> Result<String> {
	let name = named(plan, name)?;
	let known = plan.releases.iter().find(|it| it.name == name);
	if known.is_some_and(|it| it.released_at.is_some()) {
		return refused(format!("{name} is released: its list stays"));
	}
	if let (List::Closed, Some(by)) = (list, by) {
		assert_as_answered(write, (project, plan), &name, by)?;
	}
	let by = by.map(|it| &*it.id);
	let has_rows = plan.rows.iter().any(|row| {
		row.dropped.is_none()
			&& row
				.target
				.as_ref()
				.is_some_and(|it| it.eq_ignore_ascii_case(&name))
	});
	if list == List::Closed && !has_rows {
		return refused(format!("no row is for {name} yet"));
	}
	keep(write, (project, plan.id), &name, now)?;
	let at = (list == List::Closed).then_some(now.0);
	write.execute(
		"UPDATE plan_releases SET closed_at = ?4, closed_by = ?5
		 WHERE project = ?1 AND plan = ?2 AND name = ?3",
		params![project, plan.id.0, name, at, at.and(by.map(line))],
	)?;
	let word = match list {
		List::Closed => "list closed",
		List::Open => "list opened",
	};
	let what = format!("{word}: {name}");
	plan::note(
		write,
		(project, plan.id),
		None,
		(&what, by.unwrap_or("in the view")),
		now,
	)?;
	if by.is_none() {
		tell(write, (project, plan.id), &name, &what)?;
	}
	Ok(name)
}

/// Puts a row into a release as the person said in the view, or takes it out of
/// all. Gives the name as it is kept.
///
/// # Errors
/// That there is no such row, the release is out, or it could not be written.
pub fn put(
	write: &Connection,
	(project, plan): (&str, &Plan),
	number: u32,
	name: Option<&str>,
	now: Moment,
) -> Result<Option<String>> {
	let Some(row) = plan.row(number) else {
		return refused("the plan has no such row any more");
	};
	let name = name.map(|it| named(plan, it)).transpose()?;
	let is_out = |name: &str| {
		let mut all = plan.releases.iter();
		all.any(|it| {
			it.name.eq_ignore_ascii_case(name) && it.released_at.is_some()
		})
	};
	let before = row.target.clone();
	for name in before.iter().chain(&name) {
		if is_out(name) {
			return refused(format!("{name} is released: its list stays"));
		}
	}
	if before == name {
		return Ok(name);
	}
	// The list that it leaves may have no other row.
	for name in before.iter().chain(&name) {
		keep(write, (project, plan.id), name, now)?;
	}
	write.execute(
		"UPDATE plan_rows SET target = ?4
		 WHERE project = ?1 AND plan = ?2 AND number = ?3",
		params![project, plan.id.0, number, name],
	)?;
	let what = name.as_ref().map_or_else(
		|| "taken out of its release".to_owned(),
		|name| format!("put into {name}"),
	);
	let whole = (project, plan.id);
	plan::note(write, whole, Some(number), (&what, "in the view"), now)?;
	let called = line(&row.called());
	for (one, word) in [(&before, "without"), (&name, "with")] {
		if let Some(one) = one {
			tell(write, whole, one, &format!("{one} {word} {called}"))?;
		}
	}
	Ok(name)
}

/// Keeps for the session what the person changed of a release that it is
/// building; of another it learns once it looks.
fn tell(
	write: &Connection,
	(project, plan): (&str, PlanId),
	name: &str,
	what: &str,
) -> Result<()> {
	write.execute(
		"UPDATE plan_releases SET news = COALESCE(news || '; ', '') || ?4
		 WHERE project = ?1 AND plan = ?2 AND name = ?3 COLLATE NOCASE
			AND begun_at IS NOT NULL AND released_at IS NULL",
		params![project, plan.0, name, what],
	)?;
	Ok(())
}

/// Whether the person changed a release under way, and its session is still to
/// hear of it.
///
/// # Errors
/// That it could not be read.
pub fn has_news(
	read: &Connection,
	(project, plan): (&str, PlanId),
) -> Result<bool> {
	Ok(read.query_row(
		"SELECT EXISTS (SELECT 1 FROM plan_releases
			WHERE project = ?1 AND plan = ?2 AND news IS NOT NULL)",
		params![project, plan.0],
		|row| row.get(0),
	)?)
}

/// Takes what the person changed of a release under way, in words for its
/// session.
///
/// # Errors
/// That it could not be read or written.
pub fn take_news(
	write: &Connection,
	(project, plan): (&str, PlanId),
) -> Result<Option<String>> {
	let found: Option<(String, String)> = write
		.query_row(
			"SELECT name, news FROM plan_releases
			 WHERE project = ?1 AND plan = ?2 AND news IS NOT NULL",
			params![project, plan.0],
			|row| Ok((row.get(0)?, row.get(1)?)),
		)
		.optional()?;
	let Some((name, news)) = found else {
		return Ok(None);
	};
	write.execute(
		"UPDATE plan_releases SET news = NULL
		 WHERE project = ?1 AND plan = ?2 AND name = ?3",
		params![project, plan.0, name],
	)?;
	Ok(Some(format!(
		"The person changed the release {} in the view: {}. Look at it again \
		 with plan, action release",
		line(&name),
		line(&news)
	)))
}

/// Notes that the session begins to build and release this.
///
/// # Errors
/// That its list is open, it is out, or another is under way.
pub fn begin(
	write: &Connection,
	(project, plan): (&str, &Plan),
	name: &str,
	now: Moment,
) -> Result<String> {
	let name = named(plan, name)?;
	let Some(release) = plan.releases.iter().find(|it| it.name == name) else {
		return refused(format!("the plan has no release {name}"));
	};
	if release.released_at.is_some() {
		return refused(format!("{name} is released already"));
	}
	if release.closed_at.is_none() {
		return refused(format!(
			"the list of {name} is open. Show it to the person and ask once, by \
			 a decision in the ledger, whether it is to be built and released \
			 as it is; then close it with that decision"
		));
	}
	let mut others = plan.releases.iter().filter(|it| it.is_under_way());
	if let Some(other) = others.find(|it| it.name != name) {
		return refused(format!(
			"{} is under way: end that first, with step out",
			line(&other.name)
		));
	}
	write.execute(
		"UPDATE plan_releases SET begun_at = COALESCE(begun_at, ?4)
		 WHERE project = ?1 AND plan = ?2 AND name = ?3",
		params![project, plan.id.0, name, now.0],
	)?;
	let what = format!("release begun: {name}");
	plan::note(write, (project, plan.id), None, (&what, ""), now)?;
	Ok(name)
}

/// Notes something small that was mended on the way.
///
/// # Errors
/// That nothing was said, there is no such release, or it is out.
pub fn mend(
	write: &Connection,
	(project, plan): (&str, &Plan),
	(name, what): (&str, &str),
	now: Moment,
) -> Result<String> {
	let name = named(plan, name)?;
	let what = line(what);
	if what.trim().is_empty() {
		return refused("say in a line what was mended, as mended");
	}
	match plan.releases.iter().find(|it| it.name == name) {
		None => return refused(format!("the plan has no release {name}")),
		Some(it) if it.released_at.is_some() => {
			return refused(format!("{name} is released already"));
		}
		Some(_) => {}
	}
	keep(write, (project, plan.id), &name, now)?;
	write.execute(
		"INSERT INTO plan_mended (project, plan, release, what, at)
		 VALUES (?1, ?2, ?3, ?4, ?5)",
		params![project, plan.id.0, name, what, now.0],
	)?;
	Ok(name)
}

/// Notes that a release is out.
///
/// # Errors
/// That something in it is still to be built, or it was never begun.
pub fn out(
	write: &Connection,
	project: &str,
	of: &Look,
	name: &str,
	now: Moment,
) -> Result<String> {
	let plan = &of.plan;
	let name = named(plan, name)?;
	let Some(look) = look(of, &name) else {
		return refused(format!("the plan has no release {name}"));
	};
	if look.release.released_at.is_some() {
		return refused(format!("{name} is released already"));
	}
	if look.release.begun_at.is_none() {
		return refused(format!(
			"{name} was not begun: step begin comes first"
		));
	}
	let left: Vec<String> = look
		.rows
		.iter()
		.filter(|it| !matches!(it.standing, Standing::Built | Standing::Done))
		.map(|it| line(&it.row.called()))
		.collect();
	if !left.is_empty() {
		return refused(format!(
			"still to be built in {name}: {}",
			left.join(", ")
		));
	}
	write.execute(
		"UPDATE plan_releases SET released_at = ?4, news = NULL
		 WHERE project = ?1 AND plan = ?2 AND name = ?3",
		params![project, plan.id.0, name, now.0],
	)?;
	let what = format!("released: {name}");
	plan::note(write, (project, plan.id), None, (&what, ""), now)?;
	Ok(name)
}

/// Writes a release as a plan's file has it.
///
/// # Errors
/// That it could not be written.
pub(crate) fn restore(
	write: &Connection,
	(project, plan): (&str, PlanId),
	it: &Release,
	now: Moment,
) -> Result<()> {
	let at = |moment: Option<Moment>| moment.map(|it| it.0);
	write.execute(
		"INSERT INTO plan_releases (project, plan, name, made_at, closed_at,
			closed_by, begun_at, released_at)
		 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
		params![
			project,
			plan.0,
			line(&it.name),
			now.0,
			at(it.closed_at),
			it.closed_by.as_deref().map(line),
			at(it.begun_at),
			at(it.released_at)
		],
	)?;
	for one in &it.mended {
		write.execute(
			"INSERT INTO plan_mended (project, plan, release, what, at)
			 VALUES (?1, ?2, ?3, ?4, ?5)",
			params![project, plan.0, line(&it.name), line(&one.what), one.at.0],
		)?;
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Letters alone would put 0.10 before 0.9.
	#[test]
	fn releases_stand_in_the_order_of_their_numbers() {
		let mut names = ["0.10.0", "later", "0.9.1", "v0.9.0", "0.9"];
		names.sort_by(|one, other| by_version(one, other));
		assert_eq!(names, ["0.9", "v0.9.0", "0.9.1", "0.10.0", "later"]);
	}
}
