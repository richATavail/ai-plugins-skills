//! The pieces of work, and the waves in which several land together.
//!
//! Recorded is only what the orchestrator alone knows: what a piece is called,
//! where its code is, and what belongs to it. Where it stands is worked out;
//! see [`crate::stage`].

use std::{fmt, path::Path};

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::{
	git, happened,
	kind::{Kind, Step, any_of},
	text::{Moment, line},
	trouble::{Result, refused},
};

/// A piece's number in its project, written `W-12`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PieceId(pub u32);

impl fmt::Display for PieceId {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "W-{:02}", self.0)
	}
}

impl PieceId {
	/// Reads an ID as it is written, `W-12`; `None` for anything else.
	#[must_use]
	pub fn read(text: &str) -> Option<Self> {
		let number = text.trim();
		let number = number
			.strip_prefix("W-")
			.or_else(|| number.strip_prefix("w-"))?;
		let is_plain = number.bytes().all(|byte| byte.is_ascii_digit());
		number.parse().ok().filter(|_| is_plain).map(Self)
	}

	/// The IDs named anywhere in a text, each standing by itself.
	pub fn all_in(text: &str) -> impl Iterator<Item = Self> {
		text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
			.filter_map(|word| {
				Self::read(word).filter(|_| word.starts_with('W'))
			})
	}
}

/// How something landed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Landing {
	/// When that was seen.
	pub at: Moment,
	/// The commit on the main branch that brought it.
	pub commit: String,
	/// Whether it was told, and not seen in git.
	pub is_told: bool,
}

/// That work was given up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dropped {
	/// When.
	pub at: Moment,
	/// Why.
	pub why: String,
}

/// A piece of work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
	/// Its number.
	pub id: PieceId,
	/// The session that coordinates it.
	pub session: String,
	/// What it is called.
	pub name: String,
	/// What sort of work it is.
	pub kind: Kind,
	/// Its branch.
	pub branch: String,
	/// The folder it is worked on in, where that was said.
	pub worktree: Option<String>,
	/// The commit it began at.
	pub base: String,
	/// The wave it lands with.
	pub wave: Option<String>,
	/// Its place in the order of work.
	pub rank: i64,
	/// When it was started.
	pub created_at: Moment,
	/// That it was given up.
	pub dropped: Option<Dropped>,
	/// The last commit of its branch that was seen, once it had any of its own.
	pub last_commit: Option<String>,
	/// That it landed.
	pub landed: Option<Landing>,
	/// When the person retired it.
	pub retired_at: Option<Moment>,
	/// When its results, reviews and events were deleted, as the person wanted.
	pub cleaned_at: Option<Moment>,
	/// Its tickets, by their trackers' IDs.
	pub tickets: Vec<String>,
	/// The sections of specifications it implements.
	pub sections: Vec<String>,
	/// Files to read about it.
	pub read: Vec<String>,
	/// The decisions that hold it up, by their IDs in the ledger.
	pub waits_for: Vec<String>,
	/// The rows of the plan that it works on, as they were named.
	pub rows: Vec<String>,
	/// The steps it does without, each with the reason.
	pub left_out: Vec<(Step, String)>,
}

impl Piece {
	/// Whether there is nothing left to do on it.
	#[must_use]
	pub const fn is_finished(&self) -> bool {
		self.landed.is_some() || self.dropped.is_some()
	}
}

/// Pieces that land together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wave {
	/// Its name, which no other of the project has.
	pub name: String,
	/// The session that coordinates it.
	pub session: String,
	/// Its branch.
	pub branch: String,
	/// The folder it is put together in, where that was said.
	pub worktree: Option<String>,
	/// The commit it began at.
	pub base: String,
	/// The last commit of its branch that was seen, once it had any of its own.
	pub last_commit: Option<String>,
	/// That it was given up.
	pub dropped: Option<Dropped>,
	/// That it landed.
	pub landed: Option<Landing>,
	/// When the person retired it.
	pub retired_at: Option<Moment>,
	/// When its results and events were deleted, as the person wanted.
	pub cleaned_at: Option<Moment>,
}

/// What a piece is started or changed with. In a change, what is `None` stays.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Given {
	/// Its name.
	pub name: Option<String>,
	/// The kind's name.
	pub kind: Option<String>,
	/// Its branch.
	pub branch: Option<String>,
	/// Its folder.
	pub worktree: Option<String>,
	/// Its wave; an empty name takes it out of one.
	pub wave: Option<String>,
	/// The piece that it is to come before in the order of work.
	pub before: Option<PieceId>,
	/// Its tickets.
	pub tickets: Option<Vec<String>>,
	/// Its sections.
	pub sections: Option<Vec<String>>,
	/// Files to read.
	pub read: Option<Vec<String>>,
	/// Decisions that hold it up.
	pub waits_for: Option<Vec<String>>,
	/// The rows of the plan that it works on.
	pub rows: Option<Vec<String>>,
	/// Steps left out, by name, with the reasons.
	pub left_out: Option<Vec<(String, String)>>,
}

/// The columns that [`piece_of`] reads.
const PIECE: &str = "number, session, name, kind, branch, worktree, base, wave,
	rank, created_at, dropped_at, dropped_why, last_commit, landed_at,
	landed_commit, is_told, retired_at, cleaned_at";

/// A landing from three columns that are set together.
fn landing_of(row: &Row<'_>, from: usize) -> rusqlite::Result<Option<Landing>> {
	let at: Option<i64> = row.get(from)?;
	let commit: Option<String> = row.get(from + 1)?;
	let is_told = row.get(from + 2)?;
	Ok(at.zip(commit).map(|(at, commit)| Landing {
		at: Moment(at),
		commit,
		is_told,
	}))
}

/// That something was dropped, from two columns that are set together.
fn dropped_of(row: &Row<'_>, from: usize) -> rusqlite::Result<Option<Dropped>> {
	let at: Option<i64> = row.get(from)?;
	let why: Option<String> = row.get(from + 1)?;
	Ok(at.map(|at| Dropped {
		at: Moment(at),
		why: why.unwrap_or_default(),
	}))
}

/// A piece from a row of [`PIECE`], without what belongs to it.
fn piece_of(row: &Row<'_>) -> rusqlite::Result<Piece> {
	let kind: String = row.get(3)?;
	Ok(Piece {
		id: PieceId(row.get(0)?),
		session: row.get(1)?,
		name: row.get(2)?,
		kind: Kind::named(&kind).unwrap_or(Kind::Code),
		branch: row.get(4)?,
		worktree: row.get(5)?,
		base: row.get(6)?,
		wave: row.get(7)?,
		rank: row.get(8)?,
		created_at: Moment(row.get(9)?),
		dropped: dropped_of(row, 10)?,
		last_commit: row.get(12)?,
		landed: landing_of(row, 13)?,
		retired_at: row.get::<_, Option<i64>>(16)?.map(Moment),
		cleaned_at: row.get::<_, Option<i64>>(17)?.map(Moment),
		tickets: Vec::new(),
		sections: Vec::new(),
		read: Vec::new(),
		waits_for: Vec::new(),
		rows: Vec::new(),
		left_out: Vec::new(),
	})
}

/// Gives a piece what belongs to it.
fn with_refs(
	read: &Connection,
	project: &str,
	mut piece: Piece,
) -> Result<Piece> {
	let mut asked = read.prepare_cached(
		"SELECT what, value, note FROM piece_refs
		 WHERE project = ?1 AND piece = ?2 ORDER BY rowid",
	)?;
	let rows = asked.query_map(params![project, piece.id.0], |row| {
		Ok((
			row.get::<_, String>(0)?,
			row.get::<_, String>(1)?,
			row.get::<_, Option<String>>(2)?,
		))
	})?;
	for row in rows {
		let (what, value, note) = row?;
		match what.as_str() {
			"ticket" => piece.tickets.push(value),
			"section" => piece.sections.push(value),
			"read" => piece.read.push(value),
			"waits_for" => piece.waits_for.push(value),
			"row" => piece.rows.push(value),
			_ => {
				if let Some(step) = Step::named(&value) {
					piece.left_out.push((step, note.unwrap_or_default()));
				}
			}
		}
	}
	Ok(piece)
}

/// Which pieces to give.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
	/// Those with something left to do on them.
	Open,
	/// Those that landed or were dropped.
	Finished,
	/// All.
	All,
}

/// The project's pieces, in the order of work; finished ones the newest first.
///
/// # Errors
/// That they could not be read.
pub fn all(
	read: &Connection,
	project: &str,
	which: Which,
) -> Result<Vec<Piece>> {
	let (clause, order) = match which {
		Which::Open => {
			("landed_at IS NULL AND dropped_at IS NULL", "rank, number")
		}
		Which::Finished => (
			"(landed_at IS NOT NULL OR dropped_at IS NOT NULL)",
			"COALESCE(landed_at, dropped_at) DESC, number DESC",
		),
		Which::All => ("1", "rank, number"),
	};
	let mut asked = read.prepare_cached(&format!(
		"SELECT {PIECE} FROM pieces WHERE project = ?1 AND {clause}
		 ORDER BY {order}"
	))?;
	let rows = asked.query_map([project], piece_of)?;
	rows.map(|row| with_refs(read, project, row?)).collect()
}

/// One piece.
///
/// # Errors
/// That the project has none with this ID.
pub fn find(read: &Connection, project: &str, id: PieceId) -> Result<Piece> {
	let found = read
		.query_row(
			&format!(
				"SELECT {PIECE} FROM pieces WHERE project = ?1 AND number = ?2"
			),
			params![project, id.0],
			piece_of,
		)
		.optional()?;
	match found {
		Some(piece) => with_refs(read, project, piece),
		// Asked from elsewhere, it is another project's that is meant.
		None => refused(format!(
			"the project of this folder, {project}, has no piece {id}. If it \
			 is another project's, do this in that one's folder, or in the \
			 piece's worktree"
		)),
	}
}

/// The columns that [`wave_of`] reads.
const WAVE: &str = "name, session, branch, worktree, base, dropped_at,
	dropped_why, landed_at, landed_commit, is_told, retired_at, last_commit,
	cleaned_at";

/// A wave from a row of [`WAVE`].
fn wave_of(row: &Row<'_>) -> rusqlite::Result<Wave> {
	Ok(Wave {
		name: row.get(0)?,
		session: row.get(1)?,
		branch: row.get(2)?,
		worktree: row.get(3)?,
		base: row.get(4)?,
		dropped: dropped_of(row, 5)?,
		landed: landing_of(row, 7)?,
		retired_at: row.get::<_, Option<i64>>(10)?.map(Moment),
		last_commit: row.get(11)?,
		cleaned_at: row.get::<_, Option<i64>>(12)?.map(Moment),
	})
}

/// The project's waves, the oldest first.
///
/// # Errors
/// That they could not be read.
pub fn waves(read: &Connection, project: &str) -> Result<Vec<Wave>> {
	let mut asked = read.prepare_cached(&format!(
		"SELECT {WAVE} FROM waves WHERE project = ?1 ORDER BY created_at, name"
	))?;
	let rows = asked.query_map([project], wave_of)?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// One wave.
///
/// # Errors
/// That the project has none of this name.
pub fn find_wave(read: &Connection, project: &str, name: &str) -> Result<Wave> {
	let found = read
		.query_row(
			&format!(
				"SELECT {WAVE} FROM waves WHERE project = ?1 AND name = ?2"
			),
			[project, name],
			wave_of,
		)
		.optional()?;
	match found {
		Some(wave) => Ok(wave),
		None => refused(format!(
			"this project has no wave {}: start it first, with start_wave",
			line(name)
		)),
	}
}

/// Where work on a branch began: where it left the main branch, or that of a
/// piece that it goes on from. One that is all in either began at its tip.
fn base_of(
	write: &Connection,
	project: &str,
	branch: &str,
	own: Option<PieceId>,
) -> Result<String> {
	let root = Path::new(project);
	if branch == git::main_branch(root) {
		return refused(format!(
			"{branch} is the main branch: a piece needs a branch of its own, \
			 which can then land"
		));
	}
	let Some(tip) = git::tip(root, branch) else {
		return refused(format!(
			"there is no branch {}: make it first, with its worktree, and then \
			 start the piece",
			line(branch)
		));
	};
	let left_main = git::main_tips(root)
		.into_iter()
		.filter_map(|main| git::parting(root, &tip, &main));
	// A wave, or a piece that others go on from, has theirs after its own.
	let goes_on_from = all(write, project, Which::Open)?
		.into_iter()
		.filter(|piece| own.is_some_and(|own| own != piece.id))
		.filter(|piece| piece.branch != branch)
		.map(|piece| piece.branch)
		.chain(
			waves(write, project)?
				.into_iter()
				.filter(|wave| own.is_some() && wave.landed.is_none())
				.map(|wave| wave.branch),
		)
		.filter_map(|branch| git::tip(root, &branch))
		.filter(|other| git::is_in(root, other, &tip));
	let best = left_main
		.chain(goes_on_from)
		.min_by_key(|base| git::ahead(root, base, &tip));
	Ok(best.unwrap_or(tip))
}

/// A folder as the record holds it, which has to be there.
fn folder_of(given: &str) -> Result<String> {
	crate::project::real(Path::new(given))
}

/// Replaces what belongs to a piece, of one sort.
fn set_refs(
	write: &Connection,
	project: &str,
	id: PieceId,
	what: &str,
	values: &[(String, Option<String>)],
) -> Result<()> {
	write.execute(
		"DELETE FROM piece_refs WHERE project = ?1 AND piece = ?2 AND what = ?3",
		params![project, id.0, what],
	)?;
	for (value, note) in values {
		write.execute(
			"INSERT OR REPLACE INTO piece_refs (project, piece, what, value, note)
			 VALUES (?1, ?2, ?3, ?4, ?5)",
			params![project, id.0, what, line(value), note],
		)?;
	}
	Ok(())
}

/// Writes what belongs to a piece, as far as it is given.
fn write_refs(
	write: &Connection,
	project: &str,
	id: PieceId,
	given: &Given,
) -> Result<()> {
	let lists = [
		("ticket", &given.tickets),
		("section", &given.sections),
		("read", &given.read),
		("waits_for", &given.waits_for),
		("row", &given.rows),
	];
	for (what, values) in lists {
		if let Some(values) = values {
			let values: Vec<_> =
				values.iter().map(|value| (value.clone(), None)).collect();
			set_refs(write, project, id, what, &values)?;
		}
	}
	if let Some(left_out) = &given.left_out {
		let mut values = Vec::new();
		for (step, why) in left_out {
			if Step::named(step).is_none() {
				return refused(format!(
					"there is no step {}: leave out {}",
					line(step),
					any_of(Step::ALL.iter().map(|step| step.name()))
				));
			}
			let why = line(why);
			if why.is_empty() {
				return refused(format!(
					"say why {step} is left out: the person sees the reason"
				));
			}
			values.push((step.clone(), Some(why)));
		}
		set_refs(write, project, id, "left_out", &values)?;
	}
	Ok(())
}

/// The kind with a name that was given.
fn kind_of(name: &str) -> Result<Kind> {
	Kind::named(name).map_or_else(
		|| {
			refused(format!(
				"there is no kind {}: give {}",
				line(name),
				any_of(Kind::ALL.iter().map(|kind| kind.name()))
			))
		},
		Ok,
	)
}

/// Puts a piece before another in the order of work.
fn put_before(
	write: &Connection,
	project: &str,
	id: PieceId,
	other: PieceId,
) -> Result<()> {
	let rank = find(write, project, other)?.rank;
	write.execute(
		"UPDATE pieces SET rank = rank + 1 WHERE project = ?1 AND rank >= ?2",
		params![project, rank],
	)?;
	write.execute(
		"UPDATE pieces SET rank = ?3 WHERE project = ?1 AND number = ?2",
		params![project, id.0, rank],
	)?;
	Ok(())
}

/// Refuses a branch that another open piece is on.
fn assert_free(write: &Connection, project: &str, branch: &str) -> Result<()> {
	let other = write
		.query_row(
			"SELECT number FROM pieces WHERE project = ?1 AND branch = ?2
			 AND landed_at IS NULL AND dropped_at IS NULL",
			[project, branch],
			|row| row.get(0).map(PieceId),
		)
		.optional()?;
	match other {
		Some(other) => refused(format!(
			"{other} is on the branch {branch} already: change that one, or \
			 drop it first"
		)),
		None => Ok(()),
	}
}

/// Starts a piece.
///
/// # Errors
/// What is missing or wrong in what was given, and what to give instead.
pub fn start(
	write: &Connection,
	(project, session): (&str, &str),
	given: &Given,
	now: Moment,
) -> Result<PieceId> {
	let root = Path::new(project);
	let name = line(given.name.as_deref().unwrap_or_default());
	if name.is_empty() {
		return refused("give the piece a name, of a few words");
	}
	let kind = kind_of(given.kind.as_deref().unwrap_or("code"))?;
	let worktree = given.worktree.as_deref().map(folder_of).transpose()?;
	let branch = match (&given.branch, &worktree) {
		(Some(branch), _) => branch.clone(),
		(None, Some(folder)) => {
			let found = git::worktrees(root)
				.into_iter()
				.find(|tree| tree.folder == *folder)
				.and_then(|tree| tree.branch);
			match found {
				Some(branch) => branch,
				None => {
					return refused(
						"that worktree has no branch checked out: give the \
						 piece's branch",
					);
				}
			}
		}
		(None, None) => return refused("give the piece's branch or worktree"),
	};
	assert_free(write, project, &branch)?;
	let base = base_of(write, project, &branch, Some(PieceId(0)))?;
	let wave = given.wave.as_deref().filter(|wave| !wave.is_empty());
	if let Some(wave) = wave {
		find_wave(write, project, wave)?;
	}
	let id = write.query_row(
		"INSERT INTO pieces (project, number, session, name, kind, branch,
			worktree, base, wave, rank, created_at)
		 SELECT ?1, COALESCE(MAX(number), 0) + 1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
			COALESCE(MAX(rank), 0) + 1, ?9
		 FROM pieces WHERE project = ?1 RETURNING number",
		params![
			project,
			session,
			name,
			kind.name(),
			branch,
			worktree,
			base,
			wave,
			now.0
		],
		|row| row.get(0).map(PieceId),
	)?;
	write_refs(write, project, id, given)?;
	if let Some(other) = given.before {
		put_before(write, project, id, other)?;
	}
	happened::note(write, project, (Some(id), wave), now, "started", &name)?;
	Ok(id)
}

/// Changes what is known of a piece.
///
/// # Errors
/// That there is no such piece, or what is wrong in what was given.
pub fn change(
	write: &Connection,
	project: &str,
	id: PieceId,
	given: &Given,
	now: Moment,
) -> Result<()> {
	let piece = find(write, project, id)?;
	let name = given.name.as_deref().map(line);
	if name.as_deref() == Some("") {
		return refused("a piece needs a name");
	}
	let kind = given.kind.as_deref().map(kind_of).transpose()?;
	let worktree = given.worktree.as_deref().map(folder_of).transpose()?;
	let base = match &given.branch {
		Some(branch) if *branch != piece.branch => {
			assert_free(write, project, branch)?;
			// What was seen of a branch that was renamed is seen anew.
			Some(base_of(write, project, branch, Some(id))?)
		}
		_ => None,
	};
	if let Some(wave) = given.wave.as_deref().filter(|it| !it.is_empty()) {
		find_wave(write, project, wave)?;
	}
	write.execute(
		"UPDATE pieces SET name = COALESCE(?3, name), kind = COALESCE(?4, kind),
			branch = COALESCE(?5, branch), worktree = COALESCE(?6, worktree),
			base = COALESCE(?7, base),
			last_commit = CASE WHEN ?7 IS NULL THEN last_commit END,
			wave = CASE WHEN ?8 IS NULL THEN wave ELSE NULLIF(?8, '') END
		 WHERE project = ?1 AND number = ?2",
		params![
			project,
			id.0,
			name,
			kind.map(Kind::name),
			given.branch,
			worktree,
			base,
			given.wave
		],
	)?;
	write_refs(write, project, id, given)?;
	if let Some(other) = given.before.filter(|&other| other != id) {
		put_before(write, project, id, other)?;
	}
	happened::note(write, project, (Some(id), None), now, "changed", "")
}

/// Starts a wave.
///
/// # Errors
/// That there is one of this name, or no such branch.
pub fn start_wave(
	write: &Connection,
	(project, session): (&str, &str),
	(name, branch): (&str, &str),
	worktree: Option<&str>,
	now: Moment,
) -> Result<()> {
	let name = line(name);
	if name.is_empty() {
		return refused("give the wave a name");
	}
	if name
		.split(' ')
		.next()
		.is_some_and(|it| it.starts_with("W-") && PieceId::read(it).is_some())
	{
		return refused(format!(
			"{name} reads like a piece: give the wave another name"
		));
	}
	if find_wave(write, project, &name).is_ok() {
		return refused(format!("there is a wave {name} already"));
	}
	let base = base_of(write, project, branch, None)?;
	let worktree = worktree.map(folder_of).transpose()?;
	write.execute(
		"INSERT INTO waves (project, name, session, branch, worktree, base,
			created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
		params![project, name, session, branch, worktree, base, now.0],
	)?;
	happened::note(write, project, (None, Some(&name)), now, "started", "")
}

/// What is finished: a piece or a wave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
	/// A piece.
	Piece(PieceId),
	/// A wave, by its name.
	Wave(String),
}

impl fmt::Display for Subject {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::Piece(id) => write!(f, "{id}"),
			Self::Wave(name) => f.write_str(name),
		}
	}
}

impl Subject {
	/// The piece and the wave, one of which is there.
	#[must_use]
	pub fn parts(&self) -> (Option<PieceId>, Option<&str>) {
		match self {
			Self::Piece(id) => (Some(*id), None),
			Self::Wave(name) => (None, Some(name)),
		}
	}
}

/// Gives up a piece or a wave.
///
/// # Errors
/// That there is none, that it is finished, or that no reason was given.
pub fn drop(
	write: &Connection,
	project: &str,
	subject: &Subject,
	why: &str,
	now: Moment,
) -> Result<()> {
	let why = line(why);
	if why.is_empty() {
		return refused("say why it is dropped: the person sees the reason");
	}
	let (is_finished, name) = match subject {
		Subject::Piece(id) => {
			let piece = find(write, project, *id)?;
			let tip = git::tip(Path::new(project), &piece.branch);
			write.execute(
				"UPDATE pieces SET last_commit = COALESCE(?3, last_commit)
				 WHERE project = ?1 AND number = ?2",
				params![project, id.0, tip],
			)?;
			(piece.is_finished(), id.to_string())
		}
		Subject::Wave(name) => {
			let wave = find_wave(write, project, name)?;
			(
				wave.landed.is_some() || wave.dropped.is_some(),
				name.clone(),
			)
		}
	};
	if is_finished {
		return refused(format!("{name} is finished already"));
	}
	match subject {
		Subject::Piece(id) => write.execute(
			"UPDATE pieces SET dropped_at = ?3, dropped_why = ?4
			 WHERE project = ?1 AND number = ?2",
			params![project, id.0, now.0, why],
		)?,
		Subject::Wave(name) => write.execute(
			"UPDATE waves SET dropped_at = ?3, dropped_why = ?4
			 WHERE project = ?1 AND name = ?2",
			params![project, name, now.0, why],
		)?,
	};
	happened::note(write, project, subject.parts(), now, "dropped", &why)
}

/// Retires finished work, or with `None` brings it back. A wave goes with all
/// its pieces. Only the person does this, in the view.
///
/// # Errors
/// That it is not finished.
pub fn retire(
	write: &Connection,
	project: &str,
	subject: &Subject,
	at: Option<Moment>,
) -> Result<()> {
	let is_finished = match subject {
		Subject::Piece(id) => find(write, project, *id)?.is_finished(),
		Subject::Wave(name) => {
			let wave = find_wave(write, project, name)?;
			wave.landed.is_some() || wave.dropped.is_some()
		}
	};
	if !is_finished {
		return refused(format!("{subject} is not finished yet"));
	}
	let at = at.map(|at| at.0);
	match subject {
		Subject::Piece(id) => {
			write.execute(
				"UPDATE pieces SET retired_at = ?3
				 WHERE project = ?1 AND number = ?2",
				params![project, id.0, at],
			)?;
		}
		Subject::Wave(name) => {
			write.execute(
				"UPDATE waves SET retired_at = ?3
				 WHERE project = ?1 AND name = ?2",
				params![project, name, at],
			)?;
			write.execute(
				"UPDATE pieces SET retired_at = ?3
				 WHERE project = ?1 AND wave = ?2
					AND (landed_at IS NOT NULL OR dropped_at IS NOT NULL)",
				params![project, name, at],
			)?;
		}
	}
	Ok(())
}

/// Keeps the last commit that was seen of a branch with work of its own.
///
/// # Errors
/// That it could not be written.
pub fn saw(
	write: &Connection,
	project: &str,
	subject: &Subject,
	commit: &str,
) -> Result<()> {
	match subject {
		Subject::Piece(id) => write.execute(
			"UPDATE pieces SET last_commit = ?3
			 WHERE project = ?1 AND number = ?2",
			params![project, id.0, commit],
		)?,
		Subject::Wave(name) => write.execute(
			"UPDATE waves SET last_commit = ?3 WHERE project = ?1 AND name = ?2",
			params![project, name, commit],
		)?,
	};
	Ok(())
}

/// Records that something landed.
///
/// # Errors
/// That it could not be written.
pub fn land(
	write: &Connection,
	project: &str,
	subject: &Subject,
	landing: &Landing,
	last_commit: Option<&str>,
) -> Result<bool> {
	let Landing {
		at,
		commit,
		is_told,
	} = landing;
	// Several may see it at once, and it lands once.
	let count = match subject {
		Subject::Piece(id) => write.execute(
			"UPDATE pieces SET landed_at = ?3, landed_commit = ?4, is_told = ?5,
				last_commit = COALESCE(?6, last_commit)
			 WHERE project = ?1 AND number = ?2 AND landed_at IS NULL
				AND dropped_at IS NULL",
			params![project, id.0, at.0, commit, is_told, last_commit],
		)?,
		Subject::Wave(name) => write.execute(
			"UPDATE waves SET landed_at = ?3, landed_commit = ?4, is_told = ?5,
				last_commit = COALESCE(?6, last_commit)
			 WHERE project = ?1 AND name = ?2 AND landed_at IS NULL
				AND dropped_at IS NULL",
			params![project, name, at.0, commit, is_told, last_commit],
		)?,
	};
	if count > 0 {
		let short = commit.get(..7).unwrap_or(commit);
		let detail = if *is_told {
			format!("{short} (told)")
		} else {
			short.to_owned()
		};
		happened::note(
			write,
			project,
			subject.parts(),
			*at,
			"landed",
			&detail,
		)?;
		crate::landing::note(write, project, subject, *at)?;
	}
	Ok(count > 0)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn an_id_is_read_as_it_is_written_and_nothing_else() {
		assert_eq!(PieceId(7).to_string(), "W-07");
		for text in ["W-07", "W-7", " w-7 "] {
			assert_eq!(PieceId::read(text), Some(PieceId(7)), "{text}");
		}
		for text in ["W-", "7", "W-+7", "W-7a", "AW-7", ""] {
			assert_eq!(PieceId::read(text), None, "{text}");
		}
	}

	#[test]
	fn an_id_is_found_in_a_text_where_it_stands_by_itself() {
		let found = |text| PieceId::all_in(text).collect::<Vec<_>>();
		let two = [PieceId(12), PieceId(3)];
		assert_eq!(found("You work on W-12 (after W-3)."), two);
		assert_eq!(found("SAW-12, RW-1, W-x, 'w-3'"), []);
	}
}
