//! What something landed without, and why: a check that failed or was not run
//! holds up no landing, but whoever looks back should not have to guess.
//!
//! What is lacking is judged once, when the landing is first looked at. The
//! session is asked for a reason one time, and may leave it.

use rusqlite::{Connection, OptionalExtension, params};

use crate::{
	happened,
	kind::Step,
	outcome::{StepLine, StepState},
	piece::{PieceId, Subject},
	text::{Moment, line},
	trouble::{Result, refused},
};

/// What a landing lacked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lacking {
	/// The checks, in words.
	pub what: String,
	/// Why it landed so, as its session said.
	pub why: Option<String>,
}

/// Which checks a landing lacked, in words. Quick checks are not missed where
/// the full ones passed, and a review of a little earlier code is not either:
/// what it finds is mended after it. Full checks have to be of what landed; of a
/// piece in a wave they are asked of the wave.
#[must_use]
pub fn lacking(steps: &[StepLine], is_in_wave: bool) -> String {
	let is_full_passed = steps
		.iter()
		.any(|it| it.step == Step::Full && it.state == StepState::Passed);
	let lacks = |it: &&StepLine| match &it.state {
		StepState::Passed
		| StepState::LeftOut(_)
		| StepState::Older { holds: Some(_), .. } => false,
		StepState::Older { holds: None, .. } => it.step == Step::Full,
		_ => !(it.step == Step::Quick && is_full_passed),
	};
	steps
		.iter()
		.filter(|it| !(is_in_wave && it.step == Step::Full))
		.filter(lacks)
		.filter_map(crate::page::step_words)
		.map(|it| it.strip_suffix(" yet").map_or(it.clone(), str::to_owned))
		.collect::<Vec<_>>()
		.join(", ")
}

/// Notes that something landed, for [`unjudged`].
///
/// # Errors
/// That it could not be written.
pub(crate) fn note(
	write: &Connection,
	project: &str,
	subject: &Subject,
	at: Moment,
) -> Result<()> {
	let (piece, wave) = subject.parts();
	write.execute(
		"INSERT INTO landings (project, piece, wave, at) VALUES (?1, ?2, ?3, ?4)",
		params![project, piece.map(|it| it.0), wave, at.0],
	)?;
	Ok(())
}

/// The landings that nobody has judged yet, by their numbers.
///
/// # Errors
/// That they could not be read.
pub fn unjudged(
	read: &Connection,
	project: &str,
) -> Result<Vec<(i64, Subject)>> {
	let mut asked = read.prepare_cached(
		"SELECT id, piece, wave FROM landings
		 WHERE project = ?1 AND lacks IS NULL ORDER BY id",
	)?;
	let rows = asked.query_map([project], |row| {
		let wave: Option<String> = row.get(2)?;
		let piece: Option<u32> = row.get(1)?;
		let subject = piece.map_or_else(
			|| Subject::Wave(wave.unwrap_or_default()),
			|id| Subject::Piece(PieceId(id)),
		);
		Ok((row.get(0)?, subject))
	})?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Keeps what a landing lacked; nothing where all was there.
///
/// # Errors
/// That it could not be written.
pub fn judged(write: &Connection, id: i64, lacks: &str) -> Result<()> {
	write.execute(
		"UPDATE landings SET lacks = ?2 WHERE id = ?1 AND lacks IS NULL",
		params![id, lacks],
	)?;
	Ok(())
}

/// What a piece or a wave landed without; `None` where nothing was lacking, or
/// nobody has looked yet.
///
/// # Errors
/// That it could not be read.
pub fn of(
	read: &Connection,
	project: &str,
	subject: &Subject,
) -> Result<Option<Lacking>> {
	let (piece, wave) = subject.parts();
	let found = read
		.prepare_cached(
			"SELECT lacks, why FROM landings WHERE project = ?1
				AND (piece = ?2 OR (?2 IS NULL AND wave = ?3 AND piece IS NULL))
			 ORDER BY id DESC LIMIT 1",
		)?
		.query_row(params![project, piece.map(|it| it.0), wave], |row| {
			let what: Option<String> = row.get(0)?;
			Ok((what, row.get(1)?))
		})
		.optional()?;
	Ok(found.and_then(|(what, why)| {
		let what = what.filter(|it| !it.is_empty())?;
		Some(Lacking { what, why })
	}))
}

/// The question for a session on what its work landed without, once.
///
/// # Errors
/// That the record could not be read or written.
pub fn question(
	write: &Connection,
	(project, session): (&str, &str),
	now: Moment,
) -> Result<Option<String>> {
	let mut asked = write.prepare_cached(
		"UPDATE landings SET asked_at = ?3
		 WHERE project = ?1 AND asked_at IS NULL AND lacks != ''
			AND why IS NULL
			AND (EXISTS (SELECT 1 FROM pieces
					WHERE pieces.project = landings.project
					AND pieces.number = landings.piece AND session = ?2)
				OR (piece IS NULL AND EXISTS (SELECT 1 FROM waves
					WHERE waves.project = landings.project
					AND waves.name = landings.wave AND session = ?2)))
		 RETURNING id, piece, wave, lacks",
	)?;
	let rows = asked.query_map(params![project, session, now.0], |row| {
		let piece: Option<u32> = row.get(1)?;
		let wave: Option<String> = row.get(2)?;
		let name = piece.map_or_else(
			|| wave.unwrap_or_default(),
			|id| PieceId(id).to_string(),
		);
		let lacks: String = row.get(3)?;
		let id: i64 = row.get(0)?;
		Ok((id, format!("{} with {lacks}", line(&name))))
	})?;
	let mut all = rows.collect::<rusqlite::Result<Vec<_>>>()?;
	if all.is_empty() {
		return Ok(None);
	}
	all.sort_unstable();
	let all: Vec<String> = all.into_iter().map(|(_, it)| it).collect();
	Ok(Some(format!(
		"Landed: {}. That is no fault, and holds nothing up. Say of each in one \
		 line why, for whoever looks back: piece, action explain, with piece or \
		 wave, and why. You are asked this once.",
		all.join("; ")
	)))
}

/// Keeps why something landed as it did.
///
/// # Errors
/// That nothing was said, or it did not land without anything.
pub fn explain(
	write: &Connection,
	project: &str,
	subject: &Subject,
	why: &str,
	now: Moment,
) -> Result<()> {
	let why = line(why);
	if why.is_empty() {
		return refused("say why it landed so, as why");
	}
	if of(write, project, subject)?.is_none() {
		return refused(format!(
			"foreman does not know of a check that {subject} landed without"
		));
	}
	let (piece, wave) = subject.parts();
	write.execute(
		"UPDATE landings SET why = ?4 WHERE id = (SELECT MAX(id) FROM landings
			WHERE project = ?1 AND (piece = ?2
				OR (?2 IS NULL AND wave = ?3 AND piece IS NULL)))",
		params![project, piece.map(|it| it.0), wave, why],
	)?;
	happened::note(write, project, subject.parts(), now, "explained", &why)
}
