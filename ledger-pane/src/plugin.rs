//! What the Claude Code plugin has this program do for it.
//!
//! A plugin's code has no database and few commands it can count on: Windows
//! has neither `sqlite3` nor `grep`. So the plugin carries this program and
//! runs it for one job at a time, as `ledger-pane plugin <job>`, with a JSON
//! object on standard input and a JSON value on standard output. The rules
//! for what is written stay in the plugin, which sends its own SQL.
//!
//! Only the plugin runs these. The two are delivered together, so a job may
//! change whenever its use there does.

mod chats;
pub(crate) mod copy;
mod install;

use std::{
	fs,
	io::{Read, Write},
	path::{Path, PathBuf},
	process,
	time::{Duration, SystemTime, UNIX_EPOCH},
};

use rusqlite::{
	Batch, Connection, Row, fallible_iterator::FallibleIterator,
	types::ValueRef,
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};

use crate::{
	links,
	project::{Project, project_of},
};

/// How long a script waits for another program's write to end.
const PATIENCE: Duration = Duration::from_secs(5);

/// What the `sql` job is given.
#[derive(Deserialize)]
struct Script {
	/// The database's file, made with its folder where there is none.
	database: PathBuf,
	/// Any number of statements.
	sql: String,
}

/// What the `copy` job is given.
#[derive(Deserialize)]
struct ToCopy {
	/// The ledger's file, beside which the copy goes.
	database: PathBuf,
	/// The schema the ledger is to be upgraded from.
	version: i64,
	/// The person's own day, as `2026-12-21`.
	day: String,
}

/// What the `chats` job is given.
#[derive(Deserialize)]
struct ToFind {
	/// Claude Code's `projects` folder.
	folder: PathBuf,
	/// The type of the lines sought, as they give it.
	#[serde(rename = "type")]
	kind: String,
	/// The IDs of the chats whose transcripts are read.
	chats: Vec<String>,
	/// Whether the first such line of a transcript is enough.
	is_first_only: bool,
}

/// What the `project` job is given.
#[derive(Deserialize)]
struct ToPlace {
	/// Any folder, by its whole path.
	folder: String,
}

/// What the `install` job is given.
#[derive(Deserialize)]
struct ToInstall {
	/// The folder a copy of this program goes in, made where there is none.
	folder: PathBuf,
	/// Whether only a copy that is there already is brought up to date.
	is_update: bool,
}

/// What the `open` job is given.
#[derive(Deserialize)]
struct ToOpen {
	/// The project's folder.
	root: PathBuf,
	/// Where a link leads: an address, or a file's name.
	target: String,
}

/// Does the job named, reading what it needs from `input` and writing what it
/// gives to `output` once it is whole.
///
/// # Errors
/// Why the job was not done, in words that the plugin's pane shows after a
/// colon.
pub fn run(
	job: &str,
	input: impl Read,
	mut output: impl Write,
) -> Result<(), String> {
	let given = match job {
		"sql" => {
			let Script { database, sql } = read(input)?;
			rows_of(&database, &sql)?
		}
		"copy" => {
			let ToCopy {
				database,
				version,
				day,
			} = read(input)?;
			json!({"name": copy::keep(&database, version, &day)?})
		}
		"chats" => {
			let ToFind {
				folder,
				kind,
				chats,
				is_first_only,
			} = read(input)?;
			chats::lines(&folder, &kind, &chats, is_first_only).into()
		}
		"project" => {
			let ToPlace { folder } = read(input)?;
			let Project { root, remote } =
				project_of(&folder).map_err(|why| why.0)?;
			json!({"root": root, "remote": remote})
		}
		"install" => {
			let ToInstall { folder, is_update } = read(input)?;
			install::keep(&folder, is_update)?.map_or(
				Value::Null,
				|copy| json!({"path": copy.path, "version": copy.version}),
			)
		}
		"open" => {
			let ToOpen { root, target } = read(input)?;
			json!({"said": links::open(&root, &target)?})
		}
		_ => return Err(format!("there is no job {job}")),
	};
	writeln!(output, "{given}")
		.and_then(|()| output.flush())
		.map_err(|error| format!("the answer could not be written: {error}"))
}

/// Letters and digits for the name of a file that no other run of the program
/// makes, now or later. The random part is not enough: it begins with the
/// clock, and two sessions that start together may read the same time.
fn token() -> String {
	let since = SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.unwrap_or_default();
	let nth = fastrand::u32(..);
	format!("{:x}{nth:x}z{:x}", since.as_micros(), process::id())
}

/// Reads what a job is given.
fn read<T: DeserializeOwned>(input: impl Read) -> Result<T, String> {
	serde_json::from_reader(input)
		.map_err(|error| format!("the job was given in no known form: {error}"))
}

/// Runs a script on a database until a statement fails, and gives the rows of
/// the last statement that had any, each an object by column.
fn rows_of(database: &Path, sql: &str) -> Result<Value, String> {
	if let Some(folder) = database.parent() {
		fs::create_dir_all(folder).map_err(|error| {
			format!("{} could not be made: {error}", folder.display())
		})?;
	}
	let connection = open(database).map_err(|error| reason(&error))?;
	let mut batch = Batch::new(&connection, sql);
	let mut last = Vec::new();
	while let Some(mut statement) =
		batch.next().map_err(|error| reason(&error))?
	{
		let names: Vec<String> =
			statement.column_names().map(Into::into).collect();
		let mut found = statement.query([]).map_err(|error| reason(&error))?;
		let mut rows = Vec::new();
		while let Some(row) = found.next().map_err(|error| reason(&error))? {
			rows.push(object(row, &names)?);
		}
		if !rows.is_empty() {
			last = rows;
		}
	}
	Ok(Value::Array(last))
}

/// Opens a database as every script needs it.
fn open(database: &Path) -> rusqlite::Result<Connection> {
	let connection = Connection::open(database)?;
	connection.busy_timeout(PATIENCE)?;
	connection.pragma_update(None, "foreign_keys", true)?;
	Ok(connection)
}

/// A row as JSON, by the names of its columns.
fn object(row: &Row<'_>, names: &[String]) -> Result<Value, String> {
	let mut fields = Map::new();
	for (at, name) in names.iter().enumerate() {
		let value = match row.get_ref(at).map_err(|error| reason(&error))? {
			ValueRef::Null => Value::Null,
			ValueRef::Integer(number) => number.into(),
			ValueRef::Real(number) => number.into(),
			ValueRef::Text(text) => String::from_utf8_lossy(text).into(),
			ValueRef::Blob(_) => {
				return Err(format!("the column {name} holds bytes"));
			}
		};
		fields.insert(name.clone(), value);
	}
	Ok(Value::Object(fields))
}

/// Why `SQLite` failed, in its own words, some of which the plugin knows a
/// failure by. The script is left out: it holds what the person wrote.
fn reason(error: &rusqlite::Error) -> String {
	match error {
		rusqlite::Error::SqlInputError { msg, .. } => msg.clone(),
		other => other.to_string(),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Two processes on Windows once drew one name, at one moment.
	#[test]
	fn a_token_is_no_other_process_s() {
		let token = token();
		let own = format!("{:x}", std::process::id());
		assert!(token.ends_with(&format!("z{own}")), "{token} without {own}");
		assert!(token.bytes().all(|byte| byte.is_ascii_alphanumeric()));
	}
}
