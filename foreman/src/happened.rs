//! What happened in a project, for the person to look back on.

use rusqlite::{Connection, params};

use crate::{piece::PieceId, text::Moment, trouble::Result};

/// Something that happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
	/// Its number, which stays as others come.
	pub id: i64,
	/// The piece it was about.
	pub piece: Option<PieceId>,
	/// The wave it was about.
	pub wave: Option<String>,
	/// When.
	pub at: Moment,
	/// What sort of thing, one word such as `landed`.
	pub what: String,
	/// The rest, in words.
	pub detail: String,
}

/// Records that something happened.
///
/// # Errors
/// That it could not be written.
pub fn note(
	write: &Connection,
	project: &str,
	about: (Option<PieceId>, Option<&str>),
	at: Moment,
	what: &str,
	detail: &str,
) -> Result<()> {
	write.execute(
		"INSERT INTO happened (project, piece, wave, at, what, detail)
		 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
		params![project, about.0.map(|it| it.0), about.1, at.0, what, detail],
	)?;
	Ok(())
}

/// The last events of a project, or of one piece of it, the newest first.
///
/// # Errors
/// That they could not be read.
pub fn last(
	read: &Connection,
	project: &str,
	piece: Option<PieceId>,
	most: usize,
) -> Result<Vec<Event>> {
	let mut asked = read.prepare_cached(
		"SELECT piece, wave, at, what, detail, id FROM happened
		 WHERE project = ?1 AND (?2 IS NULL OR piece = ?2)
		 ORDER BY at DESC, id DESC LIMIT ?3",
	)?;
	let most = i64::try_from(most).unwrap_or(i64::MAX);
	let rows = asked.query_map(
		params![project, piece.map(|it| it.0), most],
		|row| {
			Ok(Event {
				piece: row.get::<_, Option<u32>>(0)?.map(PieceId),
				wave: row.get(1)?,
				at: Moment(row.get(2)?),
				what: row.get(3)?,
				detail: row.get(4)?,
				id: row.get(5)?,
			})
		},
	)?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}
