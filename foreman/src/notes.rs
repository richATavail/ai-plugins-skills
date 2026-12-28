//! Notes that outlast a compaction, and what they are on: points for a pull
//! request, and what is still owed.
//!
//! They are kept as they were written. A correction is a new one that names the
//! old, which is then not shown any more. A point is over once its piece or
//! wave has landed; what is owed outlives it, and ends only by a word on why.

use std::{collections::HashMap, fmt::Write as _};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::{
	follow::End,
	happened,
	piece::{self, PieceId, Subject, Which, find, find_wave},
	text::{Moment, line, plain},
	trouble::{Result, refused},
};

/// Whose notes that came from a file are: no session of this record wrote them.
const IMPORTED: &str = "imported";

/// Something that is owed, or a point for a pull request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
	/// Its number, by which it is corrected or ended. Points have their own.
	pub id: i64,
	/// The piece it is on.
	pub piece: Option<PieceId>,
	/// The wave it is on; of one from another record, what it says it is on.
	pub wave: Option<String>,
	/// What it says, as it was written.
	pub text: String,
	/// When.
	pub at: Moment,
}

impl Kept {
	/// What it is on, in a few words; nothing where it is on nothing.
	#[must_use]
	pub fn on(&self) -> Option<String> {
		self.piece.map(|id| id.to_string()).or_else(|| {
			let wave = line(self.wave.as_ref()?);
			Some(if is_foreign(&wave) {
				wave
			} else {
				format!("wave {wave}")
			})
		})
	}
}

/// Whether this names a piece of another record, as `W-04 Refund window` does,
/// and no wave.
fn is_foreign(wave: &str) -> bool {
	wave.split_once(' ').is_some_and(|(id, _)| {
		id.starts_with("W-") && PieceId::read(id).is_some()
	})
}

/// The piece and the wave to write for what a note is on. It has to be there.
fn tied(
	read: &Connection,
	project: &str,
	on: Option<&Subject>,
) -> Result<(Option<PieceId>, Option<String>)> {
	Ok(match on {
		None => (None, None),
		Some(Subject::Piece(id)) => {
			find(read, project, *id)?;
			(Some(*id), None)
		}
		Some(Subject::Wave(name)) => {
			find_wave(read, project, name)?;
			(None, Some(name.clone()))
		}
	})
}

/// A text as it is kept: as it was written, without what a terminal acts on.
fn text_of(text: &str, what: &str) -> Result<String> {
	let text = plain(text).trim().to_owned();
	if text.is_empty() {
		return refused(format!("say what {what}"));
	}
	Ok(text)
}

/// Keeps a point for the pull request of a piece or a wave, and gives its
/// number. With `corrects` it takes the place of another, and is on the same
/// where nothing else is said.
///
/// # Errors
/// That it says nothing, is on nothing, or that what it names is not there or
/// was corrected already.
pub fn point(
	write: &Connection,
	(project, session): (&str, &str),
	on: Option<&Subject>,
	text: &str,
	corrects: Option<i64>,
	now: Moment,
) -> Result<i64> {
	let text = text_of(text, "the pull request is to say")?;
	let (mut piece, mut wave) = tied(write, project, on)?;
	if let Some(old) = corrects {
		let found = write
			.query_row(
				"SELECT piece, wave, (SELECT id FROM notes AS new
					WHERE new.project = it.project AND new.kind = 'pr'
					AND new.corrects = it.id)
				 FROM notes AS it
				 WHERE id = ?1 AND project = ?2 AND kind = 'pr'",
				params![old, project],
				|row| {
					Ok((
						row.get::<_, Option<u32>>(0)?.map(PieceId),
						row.get::<_, Option<String>>(1)?,
						row.get::<_, Option<i64>>(2)?,
					))
				},
			)
			.optional()?;
		match found {
			None => return refused(format!("there is no PR point {old}")),
			Some((.., Some(by))) => {
				return refused(format!(
					"PR point {old} was corrected by {by}: correct that one"
				));
			}
			Some((its, of, None)) if on.is_none() => (piece, wave) = (its, of),
			Some(_) => {}
		}
	} else if on.is_none() {
		return refused("name the piece or the wave whose pull request it is");
	}
	write.execute(
		"INSERT INTO notes (project, session, piece, wave, kind, corrects,
			text, at) VALUES (?1, ?2, ?3, ?4, 'pr', ?5, ?6, ?7)",
		params![
			project,
			session,
			piece.map(|it| it.0),
			wave,
			corrects,
			text,
			now.0
		],
	)?;
	let id = write.last_insert_rowid();
	let of = (piece, wave.as_deref());
	happened::note(write, project, of, now, "PR point", &line(&text))?;
	Ok(id)
}

/// The points for pull requests that were not corrected, in the order they were
/// written.
///
/// # Errors
/// That they could not be read.
pub fn points(read: &Connection, project: &str) -> Result<Vec<Kept>> {
	kept(
		read,
		project,
		"SELECT id, piece, wave, text, at FROM notes AS it
		 WHERE project = ?1 AND kind = 'pr' AND NOT EXISTS (
			SELECT 1 FROM notes AS new WHERE new.project = it.project
				AND new.kind = 'pr' AND new.corrects = it.id)
		 ORDER BY id",
	)
}

/// The notes that a query gives: number, piece, wave, text and time.
fn kept(read: &Connection, project: &str, query: &str) -> Result<Vec<Kept>> {
	let mut asked = read.prepare_cached(query)?;
	let rows = asked.query_map([project], |row| {
		Ok(Kept {
			id: row.get(0)?,
			piece: row.get::<_, Option<u32>>(1)?.map(PieceId),
			wave: row.get(2)?,
			text: row.get(3)?,
			at: Moment(row.get(4)?),
		})
	})?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Among what a number is looked for: points have their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Of {
	/// The points for pull requests.
	Points,
	/// What is owed, and all other follow-ups.
	Owed,
}

/// The session that has a point or a follow-up; `None` where there is none.
///
/// # Errors
/// That it could not be read.
pub fn session_of(
	read: &Connection,
	project: &str,
	id: i64,
	of: Of,
) -> Result<Option<String>> {
	let table = match of {
		Of::Points => "notes",
		Of::Owed => "follow_ups",
	};
	Ok(read
		.query_row(
			&format!("SELECT session FROM {table} WHERE id=?1 AND project=?2"),
			params![id, project],
			|row| row.get(0),
		)
		.optional()?)
}

/// Keeps something that is owed, and gives its number, which is one of the
/// follow-ups'. With `corrects` it takes the place of another.
///
/// # Errors
/// That it says nothing, or that what it names is not there.
pub fn owe(
	write: &Connection,
	(project, session): (&str, &str),
	on: Option<&Subject>,
	what: &str,
	corrects: Option<i64>,
	now: Moment,
) -> Result<i64> {
	let what = text_of(what, "is owed")?;
	let (mut piece, mut wave) = tied(write, project, on)?;
	if let Some(old) = corrects {
		let Some(it) =
			owed(write, project)?.into_iter().find(|it| it.id == old)
		else {
			return refused(format!("nothing that is owed has number {old}"));
		};
		if on.is_none() {
			(piece, wave) = (it.piece, it.wave);
		}
	}
	write.execute(
		"INSERT INTO follow_ups (project, session, piece, wave, what, due,
			corrects, created_at) VALUES (?1, ?2, ?3, ?4, ?5, 'owed', ?6, ?7)",
		params![
			project,
			session,
			piece.map(|it| it.0),
			wave,
			what,
			corrects,
			now.0
		],
	)?;
	let id = write.last_insert_rowid();
	if let Some(old) = corrects {
		write.execute(
			"UPDATE follow_ups SET dropped_at = ?2, ended_why = ?3
			 WHERE id = ?1",
			params![old, now.0, "corrected"],
		)?;
	}
	let of = (piece, wave.as_deref());
	happened::note(write, project, of, now, "owed", &line(&what))?;
	Ok(id)
}

/// What is still owed in a project, the longest first.
///
/// # Errors
/// That it could not be read.
pub fn owed(read: &Connection, project: &str) -> Result<Vec<Kept>> {
	kept(
		read,
		project,
		"SELECT id, piece, wave, what, created_at FROM follow_ups
		 WHERE project = ?1 AND due = 'owed' AND done_at IS NULL
			AND dropped_at IS NULL ORDER BY id",
	)
}

/// Ends something that is owed, with why it is not any more.
///
/// # Errors
/// That no reason was given, or that nothing owed has this number.
pub fn settle(
	write: &Connection,
	project: &str,
	id: i64,
	(how, why): (End, &str),
	now: Moment,
) -> Result<()> {
	let Some(it) = owed(write, project)?.into_iter().find(|it| it.id == id)
	else {
		return refused(format!("nothing that is owed has number {id}"));
	};
	let why = line(why);
	if why.is_empty() {
		return refused(format!(
			"{id} is owed, and ends only by a word: say with why how it was \
			 settled, or why it is not owed any more"
		));
	}
	let (column, word) = match how {
		End::Done => ("done_at", "done"),
		End::Dropped => ("dropped_at", "called off"),
	};
	write.execute(
		&format!(
			"UPDATE follow_ups SET {column} = ?2, ended_why = ?3 WHERE id = ?1"
		),
		params![id, now.0, why],
	)?;
	let detail = format!("{}: {why}", line(&it.text));
	let of = (it.piece, it.wave.as_deref());
	happened::note(write, project, of, now, word, &detail)
}

/// A text as an entry of a list, its further lines set in.
fn entry(text: &str, id: i64) -> String {
	let text = text.replace('\n', "\n  ");
	format!("- {text} [{id}]")
}

/// The points for the pull request of a piece or a wave as text: a wave's own
/// first, and then those of each of its pieces under its name.
///
/// # Errors
/// That there is no such piece or wave, or that they could not be read.
pub fn pr_text(
	read: &Connection,
	project: &str,
	of: &Subject,
) -> Result<String> {
	let all = points(read, project)?;
	let of_piece = |id: PieceId| -> Vec<String> {
		let its = all.iter().filter(|it| it.piece == Some(id));
		its.map(|it| entry(&it.text, it.id)).collect()
	};
	let mut parts: Vec<String> = Vec::new();
	let mut without = Vec::new();
	match of {
		Subject::Piece(id) => {
			let piece = find(read, project, *id)?;
			let its = of_piece(*id);
			if !its.is_empty() {
				let name = line(&piece.name);
				parts.push(format!("{id} {name}\n{}", its.join("\n")));
			}
		}
		Subject::Wave(name) => {
			find_wave(read, project, name)?;
			let own = all.iter().filter(|it| it.wave.as_ref() == Some(name));
			let own: Vec<String> =
				own.map(|it| entry(&it.text, it.id)).collect();
			if !own.is_empty() {
				parts.push(format!("wave {}\n{}", line(name), own.join("\n")));
			}
			let mut pieces = piece::all(read, project, Which::All)?;
			pieces.retain(|it| it.wave.as_ref() == Some(name));
			pieces.sort_by_key(|it| it.id.0);
			for piece in pieces {
				let its = of_piece(piece.id);
				if its.is_empty() {
					without.push(piece.id.to_string());
				} else {
					let name = line(&piece.name);
					parts.push(format!(
						"{} {name}\n{}",
						piece.id,
						its.join("\n")
					));
				}
			}
		}
	}
	if parts.is_empty() {
		return Ok(format!("no PR points were kept on {of}"));
	}
	if !without.is_empty() {
		parts.push(format!("none on {}", without.join(", ")));
	}
	Ok(parts.join("\n\n"))
}

/// All that a person may want to read of a project's notes: what is owed, the
/// points for pull requests of what has not landed, and the lines for them.
///
/// # Errors
/// That they could not be read.
pub fn page(read: &Connection, project: &str, now: Moment) -> Result<String> {
	let mut text = String::new();
	let mut add = |title: &str, lines: Vec<String>| {
		if !lines.is_empty() {
			let gap = if text.is_empty() { "" } else { "\n" };
			let _ = writeln!(text, "{gap}{title}");
			for one in lines {
				let _ = writeln!(text, "{one}");
			}
		}
	};
	let said = |it: &Kept| {
		let on = it.on().map(|on| format!("{on}, ")).unwrap_or_default();
		format!("{} ({on}{})", entry(&it.text, it.id), it.at.label(now))
	};
	add("Owed", owed(read, project)?.iter().map(said).collect());
	let open = open_points(read, project)?;
	add(
		"For pull requests still to come",
		open.iter().map(said).collect(),
	);
	add(
		"For pull requests of another record's work",
		foreign_points(read, project)?.iter().map(said).collect(),
	);
	let told = crate::follow::notes(read, project)?;
	add(
		"For the person",
		told.iter()
			.map(|it| format!("- {} ({})", it.text, it.at.label(now)))
			.collect(),
	);
	if text.is_empty() {
		return Ok("no notes are kept in this project".into());
	}
	Ok(text.trim_end().to_owned())
}

/// The points of pieces and waves that have not landed yet.
///
/// # Errors
/// That they could not be read.
pub fn open_points(read: &Connection, project: &str) -> Result<Vec<Kept>> {
	let mut all = points(read, project)?;
	if all.is_empty() {
		return Ok(all);
	}
	let pieces = piece::all(read, project, Which::Open)?;
	let waves = piece::waves(read, project)?;
	let is_open = |name: &String| {
		waves.iter().any(|it| {
			it.name == *name && it.landed.is_none() && it.dropped.is_none()
		})
	};
	all.retain(|it| {
		it.piece
			.is_some_and(|id| pieces.iter().any(|one| one.id == id))
			|| it.wave.as_ref().is_some_and(is_open)
	});
	Ok(all)
}

/// The points that came from another record and are on what this one does not
/// have.
///
/// # Errors
/// That they could not be read.
fn foreign_points(read: &Connection, project: &str) -> Result<Vec<Kept>> {
	let mut all = points(read, project)?;
	all.retain(|it| it.piece.is_none());
	if !all.is_empty() {
		let waves = piece::waves(read, project)?;
		all.retain(|it| {
			!waves.iter().any(|one| it.wave.as_ref() == Some(&one.name))
		});
	}
	Ok(all)
}

/// A note as it is written into a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
	/// `person`, `pr` or `owed`.
	kind: String,
	/// What it is on, with its name, since numbers differ between records.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	on: Option<String>,
	/// Its text.
	text: String,
	/// When it was written, in milliseconds since 1970.
	at: i64,
	/// Which of the file's notes it corrects, counted from 1.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	corrects: Option<usize>,
	/// When what was owed was done.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	done_at: Option<i64>,
	/// When it was called off or corrected.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	dropped_at: Option<i64>,
	/// Why.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	why: Option<String>,
}

/// All notes of a project as they are written into a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenNotes {
	/// The version of this form.
	format: u32,
	/// They, the oldest first.
	notes: Vec<Written>,
}

/// All notes, each with its number, and whether it is among the follow-ups,
/// whose numbers are others'.
fn all_written(
	read: &Connection,
	project: &str,
) -> Result<Vec<((bool, i64), Written)>> {
	let names: HashMap<u32, String> = piece::all(read, project, Which::All)?
		.into_iter()
		.map(|it| (it.id.0, line(&it.name)))
		.collect();
	let mut asked = read.prepare(
		"SELECT 0, id, kind, piece, wave, text, at, corrects, NULL, NULL, NULL
			FROM notes WHERE project = ?1
		 UNION ALL
		 SELECT 1, id, 'owed', piece, wave, what, created_at, corrects, done_at,
			dropped_at, ended_why
			FROM follow_ups WHERE project = ?1 AND due = 'owed'",
	)?;
	let rows = asked.query_map([project], |row| {
		let is_owed: bool = row.get(0)?;
		let piece: Option<u32> = row.get(3)?;
		let wave: Option<String> = row.get(4)?;
		let on = match (piece, wave) {
			(Some(number), _) => {
				let id = PieceId(number);
				let name = names.get(&number);
				Some(name.map_or_else(
					|| id.to_string(),
					|name| format!("{id} {name}"),
				))
			}
			(None, Some(wave)) if is_foreign(&wave) => Some(wave),
			(None, wave) => wave.map(|wave| format!("wave {wave}")),
		};
		let corrects: Option<i64> = row.get(7)?;
		Ok((
			(is_owed, row.get(1)?),
			corrects.map(|id| (is_owed, id)),
			Written {
				kind: row.get(2)?,
				on,
				text: row.get(5)?,
				at: row.get(6)?,
				corrects: None,
				done_at: row.get(8)?,
				dropped_at: row.get(9)?,
				why: row.get(10)?,
			},
		))
	})?;
	let mut all = rows.collect::<rusqlite::Result<Vec<_>>>()?;
	// By what they say and not by their numbers, which another record has
	// otherwise; what corrects another was written after it.
	all.sort_by(|(a, _, one), (b, _, other)| {
		(one.at, &one.kind, a.1).cmp(&(other.at, &other.kind, b.1))
	});
	let places: HashMap<(bool, i64), usize> = all
		.iter()
		.zip(1..)
		.map(|((id, ..), at)| (*id, at))
		.collect();
	Ok(all
		.into_iter()
		.map(|(id, corrects, mut written)| {
			written.corrects = corrects.and_then(|it| places.get(&it).copied());
			(id, written)
		})
		.collect())
}

/// All notes of a project as a text that [`import`] takes. The same notes give
/// the same text.
///
/// # Errors
/// That they could not be read.
pub fn export(read: &Connection, project: &str) -> Result<String> {
	let notes = all_written(read, project)?;
	let written = WrittenNotes {
		format: 1,
		notes: notes.into_iter().map(|(_, it)| it).collect(),
	};
	Ok(serde_json::to_string_pretty(&written).unwrap_or_default())
}

/// What came of an [`import`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Taken {
	/// How many notes were new.
	pub new: usize,
	/// How many were there.
	pub there: usize,
	/// Of these, how many were still owed here, and are not any more.
	pub ended: usize,
}

/// Takes in what [`export`] wrote. What is owed here and was ended or corrected
/// there ends here too; else what is there stays as it is. A note on a piece that this record has under the same number and
/// name is on that; on any other it only says what it was on.
///
/// # Errors
/// That it is no such text; then nothing is taken in.
pub fn import(write: &Connection, project: &str, text: &str) -> Result<Taken> {
	let written: WrittenNotes = match serde_json::from_str(text) {
		Ok(written) => written,
		Err(error) => {
			return refused(format!("these are no exported notes: {error}"));
		}
	};
	if written.format != 1 {
		return refused("these notes were exported by a newer foreman");
	}
	let there = all_written(write, project)?;
	let pieces = piece::all(write, project, Which::All)?;
	let (mut ids, mut added, mut ended) = (Vec::new(), 0, 0);
	let mut taken = vec![false; there.len()];
	for (at, note) in written.notes.iter().enumerate() {
		let is_owed = note.kind == "owed";
		if !is_owed && !matches!(note.kind.as_str(), "person" | "pr") {
			return refused(format!(
				"there is no kind of note {}",
				line(&note.kind)
			));
		}
		if let Some(old) = note.corrects {
			let is_there = written.notes.get(old.wrapping_sub(1));
			if old == at + 1 || is_there.is_none_or(|it| it.kind != note.kind) {
				return refused(format!(
					"note {} corrects {old}, which is none of its kind",
					at + 1
				));
			}
		}
		let text = plain(&note.text);
		// Not by what it is on, whose name may have changed since.
		let same = there.iter().enumerate().find(|(place, (_, it))| {
			!taken[*place]
				&& (&it.kind, &it.text, it.at) == (&note.kind, &text, note.at)
		});
		if let Some((place, ((_, id), it))) = same {
			taken[place] = true;
			let is_open = |it: &Written| {
				it.kind == "owed"
					&& it.done_at.is_none()
					&& it.dropped_at.is_none()
			};
			if is_open(it) && !is_open(note) {
				ended += write.execute(
					"UPDATE follow_ups SET done_at = ?2, dropped_at = ?3,
						ended_why = ?4 WHERE id = ?1",
					params![id, note.done_at, note.dropped_at, note.why],
				)?;
			}
			ids.push((*id, false));
			continue;
		}
		let (mut piece, mut wave) = (None, None);
		if let Some(on) = note.on.as_ref().map(|it| line(it)) {
			let (id, name) = on.split_once(' ').unwrap_or((&on, ""));
			let known = PieceId::read(id).filter(|id| {
				let mut all = pieces.iter();
				all.any(|it| it.id == *id && line(&it.name) == name)
			});
			match (known, on.strip_prefix("wave ")) {
				(Some(id), _) => piece = Some(id.0),
				(None, Some(name)) => wave = Some(name.to_owned()),
				(None, None) => wave = Some(on.clone()),
			}
		}
		if is_owed {
			write.execute(
				"INSERT INTO follow_ups (project, session, piece, wave, what,
					due, created_at, done_at, dropped_at, ended_why)
				 VALUES (?1, ?2, ?3, ?4, ?5, 'owed', ?6, ?7, ?8, ?9)",
				params![
					project,
					IMPORTED,
					piece,
					wave,
					text,
					note.at,
					note.done_at,
					note.dropped_at,
					note.why
				],
			)?;
		} else {
			write.execute(
				"INSERT INTO notes (project, session, piece, wave, kind,
					text, at)
				 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
				params![
					project, IMPORTED, piece, wave, note.kind, text, note.at
				],
			)?;
		}
		ids.push((write.last_insert_rowid(), true));
		added += 1;
	}
	for (note, &(id, is_new)) in written.notes.iter().zip(&ids) {
		if let Some(old) = note.corrects
			&& is_new
		{
			let table = if note.kind == "owed" {
				"follow_ups"
			} else {
				"notes"
			};
			write.execute(
				&format!("UPDATE {table} SET corrects = ?2 WHERE id = ?1"),
				[id, ids[old - 1].0],
			)?;
		}
	}
	Ok(Taken {
		new: added,
		there: written.notes.len() - added,
		ended,
	})
}
