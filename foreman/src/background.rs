//! What a session has running in the background while its turn is still open.
//!
//! Claude Code gives a list of it only once a turn ends. Before that it stands in
//! the file that it keeps of the chat: each command as it is started, and its end.

use std::{
	collections::HashMap,
	fs::{self, File},
	io::{Read, Seek, SeekFrom},
	path::{Path, PathBuf},
};

use serde_json::Value;

use crate::text::{Moment, line};

/// How much of the end of a chat's file is read: a long turn, and no more than
/// is read in a moment.
const LAST_BYTES: u64 = 8 << 20;

/// Something that was started and has not ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
	/// Claude Code's ID of it.
	pub id: String,
	/// What it is, in the words it was started with.
	pub what: String,
	/// When, where that could be read.
	pub at: Option<Moment>,
}

/// What the end of a chat's file has of what runs in the background.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seen {
	/// What still runs, the oldest first.
	pub runs: Vec<Started>,
	/// The IDs of what has ended.
	pub ended: Vec<String>,
}

/// The file that Claude Code keeps of a session.
fn chat_of(home: &Path, session: &str) -> Option<PathBuf> {
	// It becomes a part of a path.
	let is_plain = |it: char| it.is_ascii_alphanumeric() || it == '-';
	if session.is_empty() || !session.chars().all(is_plain) {
		return None;
	}
	fs::read_dir(home.join(".claude/projects"))
		.ok()?
		.flatten()
		.map(|project| project.path().join(format!("{session}.jsonl")))
		.find(|file| file.is_file())
}

/// Looks up what a session has running; nothing where its file cannot be read.
#[must_use]
pub fn look(home: &Path, session: &str) -> Seen {
	let read = || {
		let mut file = File::open(chat_of(home, session)?).ok()?;
		let size = file.metadata().ok()?.len();
		file.seek(SeekFrom::Start(size.saturating_sub(LAST_BYTES)))
			.ok()?;
		let mut bytes = Vec::new();
		file.take(LAST_BYTES).read_to_end(&mut bytes).ok()?;
		Some(seen_in(&String::from_utf8_lossy(&bytes)))
	};
	read().unwrap_or_default()
}

/// The text between two marks.
fn between<'a>(text: &'a str, from: &str, to: &str) -> Option<&'a str> {
	let (_, rest) = text.split_once(from)?;
	Some(rest.split_once(to)?.0)
}

/// What the lines of a chat's file have of it. The first may be cut off.
fn seen_in(text: &str) -> Seen {
	// What each call was started as, by the ID of the call.
	let mut calls: HashMap<String, String> = HashMap::new();
	let mut seen = Seen::default();
	for row in text.lines() {
		// The rest is most of it, and is not worth being understood.
		let may_count = [
			"\"run_in_background\"",
			"\"Monitor\"",
			"\"backgroundTaskId\"",
			"\"timeoutMs\"",
			"<task-notification>",
		];
		if !may_count.iter().any(|it| row.contains(it)) {
			continue;
		}
		let Ok(row) = serde_json::from_str::<Value>(row) else {
			continue;
		};
		// An agent's are its own.
		if row["isSidechain"] == true {
			continue;
		}
		let parts = row["message"]["content"].as_array();
		let parts = || parts.into_iter().flatten();
		match row["type"].as_str() {
			Some("assistant") => {
				for part in parts().filter(|it| it["type"] == "tool_use") {
					let given = &part["input"];
					let words = ["description", "command"].iter();
					let words = words
						.filter_map(|name| given[name].as_str())
						.map(line)
						.find(|it| !it.is_empty());
					if let Some((id, words)) = part["id"].as_str().zip(words) {
						calls.insert(id.to_owned(), words);
					}
				}
			}
			Some("user") => {
				let result = &row["toolUseResult"];
				// A monitor has its ID under another name than a command.
				let id = result["backgroundTaskId"].as_str().or_else(|| {
					result["timeoutMs"].as_u64()?;
					result["taskId"].as_str()
				});
				let call =
					parts().find_map(|part| part["tool_use_id"].as_str());
				let Some((id, what)) =
					id.zip(call.and_then(|it| calls.get(it)))
				else {
					continue;
				};
				let at = row["timestamp"].as_str();
				let at = at.and_then(|it| it.parse::<jiff::Timestamp>().ok());
				seen.runs.push(Started {
					id: id.to_owned(),
					what: what.clone(),
					at: at.map(|it| Moment(it.as_millisecond())),
				});
			}
			// Only Claude Code itself writes these: a text that quotes one is no
			// end of anything.
			Some("queue-operation") => {
				let text = row["content"].as_str().unwrap_or_default();
				// A monitor also tells of what it saw, without a status.
				if text.starts_with("<task-notification>")
					&& text.contains("<status>")
					&& let Some(id) = between(text, "<task-id>", "</task-id>")
				{
					seen.ended.push(id.to_owned());
				}
			}
			_ => {}
		}
	}
	let ended = &seen.ended;
	seen.runs.retain(|it| !ended.contains(&it.id));
	seen
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;

	/// The rows of a command that is started in the background.
	fn started(id: &str, what: &str) -> [Value; 2] {
		let call = format!("call-{id}");
		[
			json!({"type": "assistant", "message": {"content": [
				{"type": "text", "text": "I start it."},
				{"type": "tool_use", "id": call, "name": "Bash", "input":
					{"command": "x", "description": what,
					"run_in_background": true}}]}}),
			json!({"type": "user", "timestamp": "2026-12-30T23:40:00.500Z",
				"message": {"content": [
					{"type": "tool_result", "tool_use_id": call}]},
				"toolUseResult": {"stdout": "", "backgroundTaskId": id}}),
		]
	}

	/// The words that Claude Code writes at its end.
	fn over(id: &str) -> String {
		format!(
			"<task-notification>\n<task-id>{id}</task-id>\n\
			 <status>completed</status>\n</task-notification>"
		)
	}

	#[test]
	fn what_was_started_and_has_not_ended_runs() {
		let mut rows = vec![];
		rows.extend(started("b1", "Build it"));
		rows.extend(started("b2", "GitHub's tests\nof both"));
		rows.extend(started("b3", "Try it"));
		rows.push(json!({"type": "queue-operation", "operation": "enqueue",
			"content": over("b1")}));
		// Somebody reads such words in a file: that ends nothing.
		rows.push(json!({"type": "user", "message": {"content": over("b2")},
			"toolUseResult": {"stdout": over("b3")}}));
		// What an agent started is not the session's.
		for mut row in started("b4", "Of an agent") {
			row["isSidechain"] = true.into();
			rows.push(row);
		}
		let rows: Vec<String> = rows.iter().map(Value::to_string).collect();
		let text = format!("cut off\"}}\n{}\n", rows.join("\n"));
		let seen = seen_in(&text);
		let names: Vec<&str> =
			seen.runs.iter().map(|it| it.what.as_str()).collect();
		assert_eq!(names, ["GitHub's tests of both", "Try it"]);
		assert_eq!(seen.ended, ["b1"]);
		assert_eq!(seen.runs[0].at, Some(Moment(1_798_674_000_500)));
	}

	#[test]
	fn a_monitor_runs_until_it_is_said_to_be_over() {
		let mut rows = vec![
			json!({"type": "assistant", "message": {"content": [
				{"type": "tool_use", "id": "c1", "name": "Monitor",
				"input": {"command": "tail", "description": "Watch the log"}}]}}),
			json!({"type": "user", "message": {"content": [
				{"type": "tool_result", "tool_use_id": "c1"}]},
				"toolUseResult": {"taskId": "m1", "timeoutMs": 0}}),
			json!({"type": "queue-operation", "content":
				"<task-notification>\n<task-id>m1</task-id>\nA line came"}),
		];
		let seen = |rows: &[Value]| {
			let rows: Vec<String> = rows.iter().map(Value::to_string).collect();
			seen_in(&rows.join("\n")).runs.len()
		};
		assert_eq!(seen(&rows), 1);
		rows.push(json!({"type": "queue-operation", "content": over("m1")}));
		assert_eq!(seen(&rows), 0);
	}

	#[test]
	fn no_name_of_a_session_leads_elsewhere() {
		let home = tempfile::tempdir().expect("it is made");
		assert_eq!(look(home.path(), "../../etc"), Seen::default());
		assert_eq!(look(home.path(), "none"), Seen::default());
	}
}
