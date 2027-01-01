//! A project in one file: as a copy before something is deleted, or to go on
//! with on another computer.
//!
//! The file is a zip with `foreman.json`, which holds every row of the record
//! that is the project's, and the jobs' logs where they were asked for. It is
//! not meant for git: it holds what agents wrote and ran, and so perhaps a key.

use std::{
	collections::{BTreeMap, HashMap, HashSet},
	fs::{self, File, OpenOptions},
	io::{Read, Seek},
	path::{Path, PathBuf},
};

use rusqlite::{
	Connection, OptionalExtension, params, params_from_iter,
	types::{Value as Cell, ValueRef},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::{
	cleanup::TABLES,
	job::{self, EndedBy},
	project,
	store::{SCHEMA_VERSION, Store},
	text::Moment,
	trouble::{Result, Trouble, refused},
};

/// The file in the zip that holds the record's rows.
const ROWS: &str = "foreman.json";

/// The most that is read of those, in bytes: a small file can unpack to one
/// that fills the memory.
const MOST_ROWS: u64 = 1 << 30;

/// The most that is read of one log. Jobs are ended when they print more.
const MOST_LOG: u64 = 3 << 30;

/// The tables whose rows have a number of their own that is given by the
/// record, and is therefore perhaps another's where they come to.
const NUMBERED: [&str; 14] = [
	"flow_runs",
	"workers",
	"follow_ups",
	"notes",
	"flags",
	"flag_lines",
	"jobs",
	"happened",
	"handoffs",
	"plan_changes",
	"plan_mended",
	"landings",
	"agent_notes",
	"step_reports",
];

/// The columns that hold such a number of a row in another table, or in their
/// own.
const POINTS: [(&str, &str, &str); 6] = [
	("flow_runs", "worker", "workers"),
	("flow_runs", "job", "jobs"),
	("follow_ups", "corrects", "follow_ups"),
	("notes", "corrects", "notes"),
	("flag_lines", "flag", "flags"),
	("handoffs", "job", "jobs"),
];

/// The columns that hold a path, which begins with the project's folder where
/// it is one within that.
const PATHS: [(&str, &str); 4] = [
	("pieces", "worktree"),
	("waves", "worktree"),
	("jobs", "folder"),
	("piece_refs", "value"),
];

/// What is of a moment on one computer, and means nothing on another.
const LEFT_OUT: [&str; 2] = ["told", "session_runs"];

/// The rows of one table.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Rows {
	/// The names of its columns.
	columns: Vec<String>,
	/// What each row has in them.
	rows: Vec<Vec<Value>>,
}

/// What `foreman.json` holds.
#[derive(Debug, Serialize, Deserialize)]
struct Held {
	/// The version of the program that wrote it.
	foreman: String,
	/// The schema of the record that it is from.
	schema: i64,
	/// The project's folder there.
	project: String,
	/// When it was written, in milliseconds since 1970.
	made_at: i64,
	/// The rows, by their table.
	tables: BTreeMap<String, Rows>,
}

/// What an export or an import came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
	/// How many pieces it has.
	pub pieces: usize,
	/// How many logs.
	pub logs: usize,
	/// The file's size, in bytes.
	pub bytes: u64,
}

/// Where a project's file goes when nobody says: into the person's own folder,
/// away from every repository.
#[must_use]
pub fn usual_file(home: &Path, project: &str, now: Moment) -> PathBuf {
	let name: String = project::name(project)
		.chars()
		.map(|it| if it.is_alphanumeric() { it } else { '-' })
		.collect();
	let named = |more: &str| {
		home.join(format!("foreman-{name}-{}{more}.zip", now.day()))
	};
	let mut all = (2..).map(|count| named(&format!("-{count}")));
	let first = named("");
	if first.exists() {
		all.find(|file| !file.exists()).unwrap_or(first)
	} else {
		first
	}
}

/// That the file could not be written or read.
fn of_file(what: &str, file: &Path) -> impl Fn(std::io::Error) -> Trouble {
	let what = format!("{} could not be {what}", file.display());
	move |error| Trouble::File(what.clone(), error)
}

/// The rows of a table that are the project's.
fn rows_of(
	read: &Connection,
	project: &str,
	(table, clause): (&str, &str),
) -> Result<Rows> {
	let mut asked = read.prepare(&format!(
		"SELECT * FROM {table} WHERE {clause} ORDER BY rowid"
	))?;
	let columns: Vec<String> =
		asked.column_names().map(str::to_owned).collect();
	let wide = columns.len();
	let rows = asked.query_map([project], |row| {
		(0..wide)
			.map(|at| {
				Ok(match row.get_ref(at)? {
					ValueRef::Integer(number) => number.into(),
					ValueRef::Real(number) => number.into(),
					ValueRef::Text(text) => {
						String::from_utf8_lossy(text).into()
					}
					ValueRef::Null | ValueRef::Blob(_) => Value::Null,
				})
			})
			.collect()
	})?;
	Ok(Rows {
		columns,
		rows: rows.collect::<rusqlite::Result<_>>()?,
	})
}

/// Where the logs are.
fn logs(home: &Path) -> PathBuf {
	home.join(".claude/foreman/logs")
}

/// Writes a project into one file, which must not be there yet and which only
/// the person can read.
///
/// # Errors
/// That the record has nothing of the project, or that the file could not be
/// written; what there was of it is then gone again.
pub fn export(
	store: &mut Store,
	home: &Path,
	project: &str,
	(file, has_logs): (&Path, bool),
	now: Moment,
) -> Result<Moved> {
	// All of it as it was at one moment.
	let read = store.read().unchecked_transaction()?;
	let mut tables = BTreeMap::new();
	for (table, clause) in TABLES {
		if !LEFT_OUT.contains(&table) {
			tables.insert(
				table.to_owned(),
				rows_of(&read, project, (table, clause))?,
			);
		}
	}
	if tables.values().all(|one| one.rows.is_empty()) {
		return refused("foreman has nothing of this project");
	}
	let mut ids = Vec::new();
	if has_logs {
		let mut asked = read.prepare(
			"SELECT id FROM jobs WHERE project = ?1 AND log IS NOT NULL
				AND ended_at IS NOT NULL ORDER BY id",
		)?;
		let rows = asked.query_map([project], |row| row.get::<_, i64>(0))?;
		ids = rows.collect::<rusqlite::Result<_>>()?;
	}
	drop(read);
	let held = Held {
		foreman: env!("CARGO_PKG_VERSION").to_owned(),
		schema: SCHEMA_VERSION,
		project: project.to_owned(),
		made_at: now.0,
		tables,
	};
	let mut options = OpenOptions::new();
	options.write(true).create_new(true);
	#[cfg(unix)]
	{
		use std::os::unix::fs::OpenOptionsExt;
		options.mode(0o600);
	}
	let made = options.open(file).map_err(of_file("made", file))?;
	let logs = write_all(&made, home, &held, &ids).inspect_err(|_| {
		let _ = fs::remove_file(file);
	});
	let logs = logs.map_err(of_file("written", file))?;
	Ok(Moved {
		pieces: held.tables.get("pieces").map_or(0, |it| it.rows.len()),
		logs,
		bytes: made.metadata().map_or(0, |it| it.len()),
	})
}

/// Writes the zip, and says how many logs are in it.
fn write_all(
	file: &File,
	home: &Path,
	held: &Held,
	ids: &[i64],
) -> std::io::Result<usize> {
	// A log may have more than 4 GB together with others.
	let options = SimpleFileOptions::default().large_file(true);
	let mut zip = ZipWriter::new(file);
	zip.start_file(ROWS, options)?;
	serde_json::to_writer(&mut zip, held)?;
	let mut count = 0;
	for id in ids {
		// One that somebody deleted is no reason to have no copy at all.
		let Ok(mut log) = File::open(logs(home).join(format!("{id}.log")))
		else {
			continue;
		};
		zip.start_file(format!("logs/{id}.log"), options)?;
		std::io::copy(&mut log, &mut zip)?;
		count += 1;
	}
	zip.finish()?;
	file.sync_all()?;
	Ok(count)
}

/// What is wrong with a file that is no export, or not a whole one.
fn is_none<E>(_: E) -> Trouble {
	Trouble::Refused(
		"that is no file that foreman export wrote, or not all of it".into(),
	)
}

/// The rows in a file.
fn held_in(zip: &mut ZipArchive<impl Read + Seek>) -> Result<Held> {
	let rows = zip.by_name(ROWS).map_err(is_none)?;
	let mut text = String::new();
	let read = rows.take(MOST_ROWS).read_to_string(&mut text);
	if read.map_err(is_none)? as u64 == MOST_ROWS {
		return Err(is_none(()));
	}
	// Its schema is read first: what a newer one holds may read otherwise.
	let all: Value = serde_json::from_str(&text).map_err(is_none)?;
	let schema = all.get("schema").and_then(Value::as_i64);
	if schema.ok_or_else(|| is_none(()))? > SCHEMA_VERSION {
		return refused(
			"that file is of a newer foreman: update foreman here first",
		);
	}
	serde_json::from_value(all).map_err(is_none)
}

/// A path within the project's old folder as it is in its new one.
fn moved(path: &str, from: &str, to: &str) -> Option<String> {
	let rest = path.strip_prefix(from)?;
	(rest.is_empty() || rest.starts_with(['/', '\\']))
		.then(|| format!("{to}{rest}"))
}

/// By how much the numbers of a table's rows are raised, so that none is one
/// that is there already. On a computer with nothing they stay as they were,
/// and what texts say of them stays true.
fn raise(write: &Connection, table: &str, rows: &Rows) -> Result<i64> {
	let Some(at) = rows.columns.iter().position(|it| it == "id") else {
		return Ok(0);
	};
	let ids = rows.rows.iter().filter_map(|row| row.get(at)?.as_i64());
	let ids: Vec<i64> = ids.collect();
	let mut is_there = write.prepare(&format!(
		"SELECT EXISTS (SELECT 1 FROM {table} WHERE id = ?1)"
	))?;
	for id in &ids {
		if *id < 1 || *id > i64::from(u32::MAX) {
			return Err(is_none(()));
		}
		if is_there.query_row([id], |row| row.get(0))? {
			let most = format!("SELECT MAX(id) FROM {table}");
			return Ok(write.query_row(&most, [], |row| row.get(0))?);
		}
	}
	Ok(0)
}

/// Puts the rows of one table into the record.
fn put(
	write: &Connection,
	(table, rows): (&str, &Rows),
	(from, to): (&str, &str),
	raised: &HashMap<&str, i64>,
) -> Result<()> {
	let mut asked = write.prepare("SELECT name FROM pragma_table_info(?1)")?;
	let known: HashSet<String> = asked
		.query_map([table], |row| row.get(0))?
		.collect::<rusqlite::Result<_>>()?;
	// Their names become a part of the command.
	if rows.columns.iter().any(|name| !known.contains(name)) {
		return Err(is_none(()));
	}
	if rows.rows.is_empty() {
		return Ok(());
	}
	let marks = vec!["?"; rows.columns.len()].join(", ");
	// What a chat cost may have been noted here again since.
	let or = if table.starts_with("cost") {
		"OR REPLACE "
	} else {
		""
	};
	let mut insert = write.prepare(&format!(
		"INSERT {or}INTO {table} ({}) VALUES ({marks})",
		rows.columns.join(", ")
	))?;
	for row in &rows.rows {
		if row.len() != rows.columns.len() {
			return Err(is_none(()));
		}
		let cells = rows.columns.iter().zip(row).map(|(column, cell)| {
			let points = POINTS
				.iter()
				.find(|it| it.0 == table && it.1 == column)
				.map(|it| it.2)
				.or_else(|| (column == "id").then_some(table));
			let raise = points.and_then(|it| raised.get(it)).copied();
			Ok(match cell {
				Value::Null => Cell::Null,
				Value::Number(number) => match number.as_i64() {
					Some(number) => Cell::Integer(number + raise.unwrap_or(0)),
					None => Cell::Real(number.as_f64().unwrap_or(0.0)),
				},
				Value::String(text) if column == "project" => {
					if text != from {
						return Err(is_none(()));
					}
					Cell::Text(to.to_owned())
				}
				Value::String(text) => {
					let is_path = PATHS.contains(&(table, column.as_str()));
					let path = is_path.then(|| moved(text, from, to));
					Cell::Text(path.flatten().unwrap_or_else(|| text.clone()))
				}
				_ => return Err(is_none(())),
			})
		});
		let cells: Vec<Cell> = cells.collect::<Result<_>>()?;
		insert.execute(params_from_iter(cells))?;
	}
	Ok(())
}

/// Whether the record has work of a project. A chat is noted as soon as it
/// opens, and what it costs too, though nothing was coordinated in it.
fn has_any(read: &Connection, project: &str) -> Result<bool> {
	for (table, clause) in TABLES {
		if matches!(
			table,
			"looks"
				| "sessions"
				| "costs"
				| "cost_seen"
				| "told"
				| "session_runs"
		) {
			continue;
		}
		let script =
			format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE {clause})");
		if read.query_row(&script, [project], |row| row.get(0))? {
			return Ok(true);
		}
	}
	Ok(false)
}

/// Takes a project in from a file, for the folder `project`.
///
/// # Errors
/// That there is something of the project already, that the file is none of
/// foreman's or a newer one's, or that it could not be read. Nothing is taken
/// in then.
pub fn import(
	store: &mut Store,
	home: &Path,
	project: &str,
	file: &Path,
) -> Result<Moved> {
	let given = File::open(file).map_err(of_file("read", file))?;
	let bytes = given.metadata().map_or(0, |it| it.len());
	let mut zip = ZipArchive::new(given).map_err(is_none)?;
	let held = held_in(&mut zip)?;
	let write = store.write()?;
	if has_any(&write, project)? {
		return refused(
			"foreman has work of this project already, and two histories are \
			 not put together. Delete the project here first, in the view: h, \
			 then D",
		);
	}
	let none = Rows::default();
	let of = |table: &str| held.tables.get(table).unwrap_or(&none);
	for (table, kind) in [("sessions", "chat"), ("agents", "agent")] {
		let at = of(table).columns.iter().position(|it| it == "id");
		for row in &of(table).rows {
			let id = at.and_then(|at| row.get(at)?.as_str());
			let is_there = write
				.query_row(
					&format!("SELECT project FROM {table} WHERE id = ?1"),
					[id],
					|row| row.get::<_, String>(0),
				)
				.optional()?
				.is_some_and(|its| its != project);
			if is_there {
				return refused(format!(
					"a {kind} of it is of another project here: that is where \
					 its work went on"
				));
			}
		}
	}
	// What chats left that only opened here gives way.
	write.execute("DELETE FROM looks WHERE project = ?1", [project])?;
	// One that the person has coordinate work stays: its chat may be open.
	let mut came = write.prepare(
		"DELETE FROM sessions WHERE project = ?1 AND (NOT is_on OR id = ?2)",
	)?;
	came.execute([project, ""])?;
	let ids = of("sessions").columns.iter().position(|it| it == "id");
	for row in &of("sessions").rows {
		let id = ids.and_then(|at| row.get(at)?.as_str()).unwrap_or("");
		came.execute([project, id])?;
	}
	drop(came);
	let mut raised = HashMap::new();
	for table in NUMBERED {
		raised.insert(table, raise(&write, table, of(table))?);
	}
	let ways = (&*held.project, project);
	for (table, _) in TABLES {
		if table != "flag_lines" && !LEFT_OUT.contains(&table) {
			put(&write, (table, of(table)), ways, &raised)?;
		}
	}
	// A line is of a flag that has to be there.
	put(&write, ("flag_lines", of("flag_lines")), ways, &raised)?;
	settle(&write, project, Moment(held.made_at))?;
	let folder = logs(home);
	let is_of_a_job = |id: i64| {
		let log = folder.join(format!("{id}.log")).display().to_string();
		let done = write.execute(
			"UPDATE jobs SET log = ?3 WHERE id = ?1 AND project = ?2",
			params![id, project, log],
		)?;
		Ok(done == 1)
	};
	let raise = raised.get("jobs").copied().unwrap_or(0);
	let mut made = Vec::new();
	let done = take_logs(&mut zip, home, raise, is_of_a_job, &mut made)
		.and_then(|()| Ok(write.commit()?));
	if let Err(why) = done {
		for file in made {
			let _ = fs::remove_file(file);
		}
		return Err(why);
	}
	Ok(Moved {
		pieces: of("pieces").rows.len(),
		logs: made.len(),
		bytes,
	})
}

/// Ends what was at work where the file was written: none of it is here.
fn settle(write: &Connection, project: &str, at: Moment) -> Result<()> {
	for script in [
		"UPDATE sessions SET ended_at = COALESCE(ended_at, ?2), is_working = 0
		 WHERE project = ?1",
		"UPDATE agents SET ended_at = COALESCE(ended_at, ?2), left_since = NULL
		 WHERE project = ?1",
		"UPDATE workers SET ended_at = COALESCE(ended_at, ?2),
			told_at = COALESCE(told_at, ?2), job = NULL, is_there = 0
		 WHERE project = ?1",
		"UPDATE flows SET state = 'stopped', busy_at = NULL,
			told_at = COALESCE(told_at, ?2), why = 'it came from another \
			 computer' WHERE project = ?1 AND state = 'goes'",
		// What a check found there is not told of by itself here.
		"UPDATE flow_runs SET told_at = ?2
		 WHERE project = ?1 AND told_at IS NULL AND job IS NOT NULL",
		"UPDATE flow_runs SET ended_at = COALESCE(ended_at, ?2),
			result = COALESCE(result, 'unknown') WHERE project = ?1",
		"UPDATE handoffs SET told_at = COALESCE(told_at, ?2)
		 WHERE project = ?1",
	] {
		write.execute(script, params![project, at.0])?;
	}
	write.execute(
		&format!(
			"UPDATE jobs SET ended_at = ?2, ended_by = {}, runner = NULL,
				process = NULL, held = 0
			 WHERE project = ?1 AND ended_at IS NULL",
			job::KEPT_REASON
		),
		params![project, at.0, EndedBy::CutOff.name()],
	)?;
	write
		.execute("UPDATE jobs SET log = NULL WHERE project = ?1", [project])?;
	Ok(())
}

/// Unpacks the logs, each under its job's number here. What the zip calls a
/// file is never taken for a path. Notes every file it makes in `made`.
fn take_logs(
	zip: &mut ZipArchive<File>,
	home: &Path,
	raise: i64,
	is_of_a_job: impl Fn(i64) -> Result<bool>,
	made: &mut Vec<PathBuf>,
) -> Result<()> {
	let folder = logs(home);
	fs::create_dir_all(&folder).map_err(of_file("made", &folder))?;
	for at in 0..zip.len() {
		let log = zip.by_index(at).map_err(is_none)?;
		let id = log
			.name()
			.map_err(is_none)?
			.strip_prefix("logs/")
			.and_then(|it| it.strip_suffix(".log"))
			.and_then(|it| it.parse::<u32>().ok());
		let Some(id) = id.map(|id| i64::from(id) + raise) else {
			continue;
		};
		if !is_of_a_job(id)? {
			continue;
		}
		let file = folder.join(format!("{id}.log"));
		// One of that name that is there is of no job any more.
		let mut to = File::create(&file).map_err(of_file("made", &file))?;
		made.push(file.clone());
		std::io::copy(&mut log.take(MOST_LOG), &mut to)
			.map_err(of_file("written", &file))?;
	}
	Ok(())
}
