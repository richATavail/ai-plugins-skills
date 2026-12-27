//! Flags: what the person wants to talk about again.

use rusqlite::{Connection, OptionalExtension, params};

use crate::{
	happened,
	piece::{self, PieceId},
	text::{Moment, line},
	trouble::{Result, refused},
};

/// One line of the talk on a flag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagLine {
	/// Whether the person wrote it, and not the orchestrator.
	pub is_persons: bool,
	/// What it says.
	pub text: String,
	/// When.
	pub at: Moment,
}

/// A flag on a finished piece.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flag {
	/// Its number.
	pub id: i64,
	/// The piece.
	pub piece: PieceId,
	/// What was said on it, the oldest first.
	pub lines: Vec<FlagLine>,
}

/// The open flags of a project.
///
/// # Errors
/// That they could not be read.
pub fn open(read: &Connection, project: &str) -> Result<Vec<Flag>> {
	let mut asked = read.prepare_cached(
		"SELECT id, piece FROM flags WHERE project = ?1 AND closed_at IS NULL
		 ORDER BY opened_at, id",
	)?;
	let rows = asked.query_map([project], |row| {
		Ok((row.get::<_, i64>(0)?, PieceId(row.get(1)?)))
	})?;
	let mut lines = read.prepare_cached(
		"SELECT is_persons, text, at FROM flag_lines WHERE flag = ?1 ORDER BY id",
	)?;
	let mut flags = Vec::new();
	for row in rows {
		let (id, piece) = row?;
		let said = lines.query_map([id], |row| {
			Ok(FlagLine {
				is_persons: row.get(0)?,
				text: row.get(1)?,
				at: Moment(row.get(2)?),
			})
		})?;
		flags.push(Flag {
			id,
			piece,
			lines: said.collect::<rusqlite::Result<_>>()?,
		});
	}
	Ok(flags)
}

/// The open flag of a piece.
fn of_piece(
	read: &Connection,
	project: &str,
	piece: PieceId,
) -> Result<Option<i64>> {
	Ok(read
		.query_row(
			"SELECT id FROM flags WHERE project = ?1 AND piece = ?2
			 AND closed_at IS NULL",
			params![project, piece.0],
			|row| row.get(0),
		)
		.optional()?)
}

/// Writes a line on the flag of a piece. The person's first raises it.
///
/// # Errors
/// That nothing was said, that the piece is not finished, or that the
/// orchestrator answers where there is no flag.
pub fn say(
	write: &Connection,
	project: &str,
	piece: PieceId,
	is_persons: bool,
	text: &str,
	now: Moment,
) -> Result<()> {
	let text = line(text);
	if text.is_empty() {
		return refused("say something on the flag");
	}
	let flag = match of_piece(write, project, piece)? {
		Some(flag) => flag,
		None if !is_persons => {
			return refused(format!("{piece} has no open flag to answer on"));
		}
		None => {
			if !piece::find(write, project, piece)?.is_finished() {
				return refused(format!(
					"{piece} is under way: a flag is for finished work"
				));
			}
			write.execute(
				"INSERT INTO flags (project, piece, opened_at)
				 VALUES (?1, ?2, ?3)",
				params![project, piece.0, now.0],
			)?;
			write.last_insert_rowid()
		}
	};
	write.execute(
		"INSERT INTO flag_lines (flag, is_persons, text, at, told_at)
		 VALUES (?1, ?2, ?3, ?4, ?5)",
		// What the orchestrator says it need not be told.
		params![
			flag,
			is_persons,
			text,
			now.0,
			(!is_persons).then_some(now.0)
		],
	)?;
	let what = if is_persons {
		"flagged"
	} else {
		"flag answered"
	};
	happened::note(write, project, (Some(piece), None), now, what, &text)
}

/// Closes the flag of a piece. Only the person does.
///
/// # Errors
/// That it could not be written.
pub fn close(
	write: &Connection,
	project: &str,
	piece: PieceId,
	now: Moment,
) -> Result<()> {
	write.execute(
		"UPDATE flags SET closed_at = ?3
		 WHERE project = ?1 AND piece = ?2 AND closed_at IS NULL",
		params![project, piece.0, now.0],
	)?;
	Ok(())
}

/// The person's lines that the session coordinating their pieces was not told
/// yet. They count as told by this.
///
/// # Errors
/// That they could not be read or written.
pub fn untold(
	write: &Connection,
	(project, session): (&str, &str),
	now: Moment,
) -> Result<Vec<(PieceId, String)>> {
	let mut asked = write.prepare(
		"SELECT flag_lines.id, flags.piece, flag_lines.text
		 FROM flag_lines JOIN flags ON flags.id = flag
			JOIN pieces ON pieces.project = flags.project AND number = piece
		 WHERE flags.project = ?1 AND pieces.session = ?2 AND is_persons
			AND told_at IS NULL AND closed_at IS NULL ORDER BY flag_lines.id",
	)?;
	let rows = asked.query_map([project, session], |row| {
		Ok((row.get::<_, i64>(0)?, PieceId(row.get(1)?), row.get(2)?))
	})?;
	let mut lines = Vec::new();
	for row in rows {
		let (id, piece, text) = row?;
		write.execute(
			"UPDATE flag_lines SET told_at = ?2 WHERE id = ?1",
			params![id, now.0],
		)?;
		lines.push((piece, text));
	}
	Ok(lines)
}
