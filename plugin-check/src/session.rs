//! A short real session that uses the plugins, and what came of it.

use std::{collections::HashMap, fs, path::Path};

use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

use crate::{Finding, Outcome, PLUGINS, command, copies::home_in, home};

/// The question that the session puts into the ledger.
const QUESTION: &str = "Does the check of the plugins reach the ledger?";
/// What the session's agent answers.
const REPORT: &str = "The probe was here.";
/// The tools of the plugins that the session calls.
const TOOLS: [&str; 4] = [
	"mcp__ledger-pane__record_decision",
	"mcp__foreman__piece",
	"mcp__foreman__state",
	"mcp__adversarial-review__review_run",
];
/// Words with which Claude Code says that it did not take something of a
/// plugin.
const LEFT_OUT: [&str; 5] = [
	"hook skipped",
	"wrong shape",
	"did not load",
	"failed to load",
	"refused",
];
/// The ledger's record in a home folder.
const LEDGER: &str = ".claude/ledger-pane/ledger.db";
/// Foreman's record in a home folder.
const FOREMAN: &str = ".claude/foreman/foreman.db";

/// What the session is asked to do. Each step is one that a plugin has a part
/// in.
fn prompt(project: &Path) -> String {
	format!(
		"This checks plugins of Claude Code. Load the tools {} with \
		 ToolSearch, then do exactly this, one step after the other, and \
		 nothing else, whatever an answer suggests:\n\
		 1. Call record_decision with action \"open\", title \"{QUESTION}\" \
		 and options [\"Yes\", \"No\"].\n\
		 2. Call piece with action \"start\", name \"Probe\", kind \"chore\" \
		 and worktree \"{}\".\n\
		 3. Call review_run with action \"list\".\n\
		 4. Start one agent with the Agent tool: subagent_type \
		 \"general-purpose\", description \"Probe W-01\", in the foreground, \
		 with the prompt \"You work on W-01. Use no tool. Answer only: \
		 {REPORT}\"\n\
		 5. Call state without any argument.\n\
		 Then answer: done",
		TOOLS.join(", "),
		project.display()
	)
}

/// Makes a project for the session, with a branch that a piece can be of.
fn project(at: &Path) -> Outcome<()> {
	fs::create_dir(at)?;
	fs::write(at.join("README.md"), "# harbor-app\n")?;
	let commit =
		"-c user.name=Pat -c user.email=pat@example.invalid commit -qm Begin";
	for words in ["init -q -b main", "add -A", commit, "switch -qc probe"] {
		let words: Vec<&str> = words.split(' ').collect();
		command::output("git", &words, at)?;
	}
	Ok(())
}

/// Has a session use the plugins, and looks at what came of it. Whether the
/// person's own records were touched is the last.
pub(crate) fn check(work: &Path, plugins: &Path) -> Outcome<Vec<Finding>> {
	let at = work.join("harbor-app");
	project(&at)?;
	let log = work.join("debug.txt");
	let folders = PLUGINS.map(|it| plugins.join(it).display().to_string());
	let (log_name, prompt) = (log.display().to_string(), prompt(&at));
	let mut words = vec![
		"-p",
		"--model",
		"haiku",
		"--no-session-persistence",
		"--strict-mcp-config",
		// Without the person's settings, the plugins that they installed stay
		// out of it.
		"--setting-sources",
		"project",
		"--output-format",
		"stream-json",
		"--verbose",
		"--debug-file",
		&log_name,
	];
	for folder in &folders {
		words.extend(["--plugin-dir", folder]);
	}
	words.extend(["--allowedTools", "ToolSearch", "Agent"]);
	words.extend(TOOLS);
	words.extend(["--", &prompt]);
	let ran = command::output("claude", &words, &at);
	let mut found = Vec::new();
	// First, since it is the reason of most that fails after it.
	let told = fs::read(&log).unwrap_or_default();
	let told = left_out(&String::from_utf8_lossy(&told));
	found.push(Finding::new(
		"a session: all of every plugin is taken",
		told,
	));
	match ran {
		Ok(said) => {
			fs::write(work.join("session.jsonl"), &said)?;
			found.extend(tools(&said));
			found.extend(records(&home_in(work)));
		}
		Err(error) => {
			found.push(Finding::new("a session", Some(error.to_string())));
		}
	}
	let own = own_records(&home()?, &at);
	found.push(Finding::new("your own records were not touched", own));
	Ok(found)
}

/// The lines of Claude Code's log that say that it did not take something of a
/// plugin.
fn left_out(log: &str) -> Option<String> {
	let lines: Vec<&str> = log
		.lines()
		.filter(|line| PLUGINS.iter().any(|it| line.contains(it)))
		.filter(|line| LEFT_OUT.iter().any(|it| line.contains(it)))
		.take(6)
		.collect();
	(!lines.is_empty()).then(|| lines.join("\n"))
}

/// What came of each tool, by what the session printed.
fn tools(said: &str) -> Vec<Finding> {
	let mut called: HashMap<String, String> = HashMap::new();
	let mut answers: HashMap<String, Result<(), String>> = HashMap::new();
	for line in said.lines() {
		let Ok(line) = serde_json::from_str::<Value>(line) else {
			continue;
		};
		let parts = line["message"]["content"].as_array();
		for part in parts.into_iter().flatten() {
			let text = |name: &str| part[name].as_str().unwrap_or_default();
			match text("type") {
				"tool_use" => {
					called.insert(text("id").into(), text("name").into());
				}
				"tool_result" => {
					let Some(name) = called.get(text("tool_use_id")) else {
						continue;
					};
					let answer = if part["is_error"] == true {
						Err(part["content"].to_string())
					} else {
						Ok(())
					};
					// One that went well at last is well.
					let known = answers
						.entry(name.clone())
						.or_insert(Err(String::new()));
					if known.is_err() {
						*known = answer;
					}
				}
				_ => {}
			}
		}
	}
	let wrong = |name: &str| match answers.remove(name) {
		Some(answer) => answer.err(),
		None => Some("not called, or there is no such tool".into()),
	};
	TOOLS.map(wrong_of(wrong)).into_iter().collect()
}

/// Makes a finding of a tool by what is wrong with it.
fn wrong_of(
	mut wrong: impl FnMut(&str) -> Option<String>,
) -> impl FnMut(&str) -> Finding {
	move |name| Finding::new(format!("a session: {name}"), wrong(name))
}

/// Whether a record has something, by a question that has a line for it. It is
/// only read.
fn has(record: &Path, question: &str, value: &str) -> rusqlite::Result<bool> {
	Connection::open_with_flags(record, OpenFlags::SQLITE_OPEN_READ_ONLY)?
		.prepare(question)?
		.exists([value])
}

/// Whether the plugins recorded what the session did.
fn records(home: &Path) -> [Finding; 4] {
	[
		(
			"the ledger keeps a decision",
			LEDGER,
			"SELECT 1 FROM items WHERE title = ?1",
			QUESTION,
		),
		(
			"foreman keeps a piece",
			FOREMAN,
			"SELECT 1 FROM pieces WHERE name = ?1",
			"Probe",
		),
		(
			"foreman follows an agent to its end",
			FOREMAN,
			"SELECT 1 FROM agents WHERE title = ?1 AND piece = 1
				AND ended_at IS NOT NULL",
			"Probe W-01",
		),
		(
			"foreman keeps an agent's report",
			FOREMAN,
			"SELECT 1 FROM agent_notes WHERE instr(text, ?1) > 0",
			REPORT,
		),
	]
	.map(|(what, record, question, value)| {
		let wrong = match has(&home.join(record), question, value) {
			Ok(true) => None,
			Ok(false) => Some(format!("it is not in {record}")),
			Err(error) => Some(format!("{record}: {error}")),
		};
		Finding::new(format!("a session: {what}"), wrong)
	})
}

/// Says so if a record of the person's own knows the session's project.
fn own_records(home: &Path, project: &Path) -> Option<String> {
	let project = project.to_string_lossy();
	[LEDGER, FOREMAN]
		.into_iter()
		.filter(|it| home.join(it).exists())
		.find_map(|record| {
			let question = "SELECT 1 FROM sessions WHERE project = ?1";
			match has(&home.join(record), question, &project) {
				Ok(false) => None,
				Ok(true) => Some(format!(
					"{record} in your home folder has the project {project}, \
					 which is this check's and not yours"
				)),
				Err(error) => Some(format!("{record}: {error}")),
			}
		})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_tool_is_known_by_its_answers() {
		let said = r#"
{"message":{"content":[{"type":"tool_use","id":"1","name":"mcp__foreman__piece"}]}}
{"message":{"content":[{"type":"tool_result","tool_use_id":"1","is_error":true,"content":"no"}]}}
{"message":{"content":[{"type":"tool_use","id":"2","name":"mcp__foreman__state"}]}}
{"message":{"content":[{"type":"tool_result","tool_use_id":"2","is_error":true,"content":"no"}]}}
{"message":{"content":[{"type":"tool_use","id":"3","name":"mcp__foreman__state"}]}}
{"message":{"content":[{"type":"tool_result","tool_use_id":"3","content":"a page"}]}}
{"message":{"content":"text alone"}}"#;
		let wrong: Vec<_> =
			tools(said).into_iter().map(|it| it.wrong).collect();
		let none = Some("not called, or there is no such tool".to_owned());
		assert_eq!(wrong, [none.clone(), Some("\"no\"".into()), None, none]);
	}

	#[test]
	fn what_claude_code_did_not_take_is_seen() {
		let log = "ok\n[ERROR] foreman: hooks module did not load: x\n\
			other: failed to load\nforeman loaded";
		let told = left_out(log).expect("it is seen");
		assert_eq!(told, "[ERROR] foreman: hooks module did not load: x");
		assert_eq!(left_out("foreman loaded"), None);
	}

	#[test]
	fn a_project_in_an_own_record_is_told() {
		let home = tempfile::tempdir().expect("a folder");
		let project = Path::new("/t/harbor-app");
		assert_eq!(own_records(home.path(), project), None);
		let record = home.path().join(LEDGER);
		fs::create_dir_all(record.parent().expect("one")).expect("made");
		let write = Connection::open(record).expect("it opens");
		write
			.execute_batch(
				"CREATE TABLE sessions (project TEXT);
				 INSERT INTO sessions VALUES ('/other');",
			)
			.expect("it is made");
		assert_eq!(own_records(home.path(), project), None);
		write
			.execute("INSERT INTO sessions VALUES ('/t/harbor-app')", [])
			.expect("it is written");
		assert!(own_records(home.path(), project).is_some());
	}
}
