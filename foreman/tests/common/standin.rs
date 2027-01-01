//! A project with a piece, and a script that stands in for Claude Code.

// Each group of tests uses a part of it.
#![allow(dead_code)]

use std::{
	fs,
	io::Write as _,
	os::unix::fs::PermissionsExt as _,
	path::{Path, PathBuf},
	process::{Command, Stdio},
	thread,
	time::{Duration, Instant, SystemTime},
};

use foreman::ask;
use serde_json::{Value, json};

use crate::common::{ALONE, Ground};

/// What stands in for Claude Code. It keeps a file for each session with how it
/// does, and says what the real one says. A file `slow.<word>` has it take that
/// many seconds the next time that it is called so, `late` has a list arrive that
/// many seconds after it was made, `unreadable` has it give no list once and
/// `behind` an empty one, and `nameless` has it not say which session it means.
const CLAUDE: &str = r#"#!/bin/sh
at=$(dirname "$0")
printf '%s\n' "$*" >>"$at/calls"
state() { cat "$at/state.$1"; }
if mv "$at/slow.$1" "$at/slowed" 2>/dev/null; then
	# Whoever started this may be gone when it says something.
	trap '' PIPE
	trap 'rm -f "$at/under-way"' EXIT
	: >"$at/under-way"
	sleep "$(cat "$at/slowed")"
fi
case "$1" in
agents)
	if mv "$at/unreadable" "$at/unread" 2>/dev/null; then echo "?"; exit; fi
	if mv "$at/behind" "$at/caught-up" 2>/dev/null; then echo "[]"; exit; fi
	echo '['
	sep=
	for file in "$at"/state.*; do
		[ -e "$file" ] || continue
		id=${file##*.}
		pid='"pid":1,'
		[ -e "$at/there.$id" ] || pid=
		printf '%s{"id":"%s","sessionId":"%s-0000","name":"%s","cwd":"%s","startedAt":%s,%s"state":"%s","waitingFor":"permission prompt"}' \
			"$sep" "$id" "$id" "$(cat "$at/name.$id")" "$(cat "$at/folder.$id")" \
			"$(cat "$at/began.$id")" "$pid" "$(cat "$file")"
		sep=,
	done
	echo ']'
	if mv "$at/late" "$at/lated" 2>/dev/null; then sleep "$(cat "$at/lated")"; fi
	;;
stop)
	rm -f "$at/there.$2"
	[ "$(state "$2")" = done ] || echo stopped >"$at/state.$2"
	echo "stopped $2"
	;;
attach)
	echo "the worker $2 itself"
	sleep 1
	;;
--resume)
	id=${2%-0000}
	text=$4
	if [ "$4" = -- ]; then text=$5; else case "$4" in -*) id=none ;; esac; fi
	if [ "$id" = none ] || [ -e "$at/there.$id" ]; then
		echo "backgrounded · c0c0"
		exit
	fi
	echo working >"$at/state.$id"
	: >"$at/there.$id"
	printf '%s' "$text" >"$at/told.$id"
	[ ! -e "$at/nameless" ] || { echo "resumed"; exit; }
	echo "backgrounded · $id · it"
	;;
--bg)
	[ ! -e "$at/refuses" ] || { echo "Workspace not trusted." >&2; exit 1; }
	id=a$(ls "$at" | grep -c '^state')
	printf '%s' "$3" >"$at/name.$id"
	echo "$(date +%s)999" >"$at/began.$id"
	cat "$at/first" >"$at/state.$id" 2>/dev/null || echo working >"$at/state.$id"
	: >"$at/there.$id"
	pwd >"$at/folder.$id"
	printf '%s\n' "$@" >"$at/args.$id"
	[ -z "$CLAUDE_CODE_CHILD_SESSION" ] || : >"$at/not-clean"
	[ ! -e "$at/nameless" ] || { echo "started"; exit; }
	echo "backgrounded · $id · it"
	;;
esac
"#;

/// A project with a session that coordinates, and one piece.
pub struct Site {
	/// The project.
	pub ground: Ground,
	/// The piece's worktree.
	pub tree: PathBuf,
}

impl Site {
	/// A project with the piece W-01, where such workers are switched on.
	pub fn new() -> Self {
		let ground = Ground::new();
		let tree = ground.worktree("retry");
		let site = Self { ground, tree };
		fs::create_dir_all(site.claude()).expect("it is made");
		let program = site.claude().join("claude");
		fs::write(&program, CLAUDE).expect("it is written");
		let runs = fs::Permissions::from_mode(0o755);
		fs::set_permissions(&program, runs).expect("it may run");
		fs::create_dir_all(site.home().join(".claude")).expect("it is made");
		site.set("on = true");
		site.tool(
			"one",
			"piece",
			&json!({"action": "start", "name": "Retry it",
				"worktree": site.tree}),
		)
		.expect("it is started");
		site
	}

	/// The person's folder.
	pub fn home(&self) -> PathBuf {
		self.ground.folder.join("home")
	}

	/// Where the stand-in and its files are.
	pub fn claude(&self) -> PathBuf {
		self.ground.folder.join("claude")
	}

	/// Writes the person's own settings. No check waits there for what else the
	/// computer does.
	pub fn set(&self, more: &str) {
		let program = self.claude().join("claude");
		let text = format!(
			"{ALONE}[background]\nprogram = {:?}\n{more}\n",
			program.as_path()
		);
		fs::write(self.home().join(".claude/foreman.toml"), text)
			.expect("it is written");
	}

	/// A file of the stand-in; empty where it is not there.
	pub fn file(&self, name: &str) -> String {
		fs::read_to_string(self.claude().join(name)).unwrap_or_default()
	}

	/// Has a session do so from now on.
	pub fn does(&self, id: &str, state: &str) {
		let file = self.claude().join(format!("state.{id}"));
		fs::write(file, state).expect("it is written");
	}

	/// Has a session say this.
	pub fn says(&self, id: &str, text: &str) {
		self.said(id, text, 0);
	}

	/// Has a session have said this so many seconds ago.
	pub fn said(&self, id: &str, text: &str, seconds: i64) {
		let folder = self.home().join(".claude/projects/it");
		fs::create_dir_all(&folder).expect("it is made");
		let at =
			jiff::Timestamp::now() - jiff::SignedDuration::from_secs(seconds);
		let said = json!({"type": "assistant", "timestamp": at.to_string(),
			"message": {"stop_reason": "end_turn",
				"content": [{"type": "text", "text": text}]}});
		fs::write(folder.join(format!("{id}-0000.jsonl")), said.to_string())
			.expect("it is written");
	}

	/// Has a session go on with these lines in its conversation, each what the
	/// real one writes for a message or a part of one.
	pub fn adds(&self, id: &str, lines: &[Value]) {
		let file = self
			.home()
			.join(format!(".claude/projects/it/{id}-0000.jsonl"));
		let folder = file.parent().expect("it is in one");
		fs::create_dir_all(folder).expect("it is made");
		let mut text = fs::read_to_string(&file).unwrap_or_default();
		for line in lines {
			text += &format!("\n{line}");
		}
		fs::write(file, text).expect("it is written");
	}

	/// Has Claude Code keep of a session that its turn is over and nothing of it
	/// runs, whatever its list calls that.
	pub fn is_idle(&self, id: &str) {
		self.keeps(
			id,
			&json!({"tempo": "idle", "inFlight": {"tasks": 0, "queued": 0}}),
		);
	}

	/// Has that be so for so many seconds, by when Claude Code last wrote it.
	pub fn is_idle_since(&self, id: &str, seconds: u64) {
		self.is_idle(id);
		let file = self.home().join(".claude/jobs").join(id).join("state.json");
		let at = SystemTime::now() - Duration::from_secs(seconds);
		let file = fs::File::options().write(true).open(file);
		file.expect("it opens").set_modified(at).expect("it is set");
	}

	/// Has Claude Code keep this of a session beside its list.
	pub fn keeps(&self, id: &str, state: &Value) {
		let folder = self.home().join(".claude/jobs").join(id);
		fs::create_dir_all(&folder).expect("it is made");
		fs::write(folder.join("state.json"), state.to_string())
			.expect("it is written");
	}

	/// Asks as a session.
	pub fn ask(
		&self,
		session: &str,
		what: &str,
		more: &Value,
	) -> Result<Value, String> {
		let mut given = json!({"session": session, "folder": self.ground.root});
		for (key, value) in more.as_object().expect("it is an object") {
			given[key] = value.clone();
		}
		ask::answer(&self.home(), what, &given).map_err(|why| why.to_string())
	}

	/// Calls a tool as a session, and gives its text.
	pub fn tool(
		&self,
		session: &str,
		tool: &str,
		input: &Value,
	) -> Result<String, String> {
		let answer =
			self.ask(session, "tool", &json!({"tool": tool, "input": input}))?;
		Ok(answer["text"].as_str().expect("it is text").to_owned())
	}

	/// Starts a worker on W-01.
	pub fn start(&self) -> Result<String, String> {
		self.tool(
			"one",
			"worker",
			&json!({"action": "start", "piece": "W-01", "name": "Build it",
				"task": "Build the retry.", "model": "haiku",
				"prompt": "You do one piece."}),
		)
	}

	/// Puts a `claude` into a folder that leads to the stand-in.
	pub fn has_program(&self, folder: &Path) {
		let program = folder.join("claude");
		let real = self.claude().join("claude");
		let script = format!("#!/bin/sh\nexec {real:?} \"$@\"\n");
		fs::write(&program, script).expect("it is written");
		let runs = fs::Permissions::from_mode(0o755);
		fs::set_permissions(&program, runs).expect("it may run");
	}

	/// Has the program itself call the tool `worker` as the session, with this
	/// `PATH` and nothing else around it.
	pub fn with_path(
		&self,
		path: &str,
		input: &Value,
	) -> Result<String, String> {
		let given = json!({"session": "one", "folder": self.ground.root,
			"tool": "worker", "input": input});
		let mut asked = Command::new(env!("CARGO_BIN_EXE_foreman"))
			.args(["plugin", "tool"])
			.env_clear()
			.env("HOME", self.home())
			.env("PATH", path)
			.stdin(Stdio::piped())
			.stdout(Stdio::piped())
			.stderr(Stdio::piped())
			.spawn()
			.expect("it starts");
		let mut input = asked.stdin.take().expect("it is open");
		input
			.write_all(given.to_string().as_bytes())
			.expect("it is written");
		drop(input);
		let said = asked.wait_with_output().expect("it ends");
		let text = String::from_utf8_lossy(&said.stdout).into_owned();
		if said.status.success() {
			Ok(text)
		} else {
			Err(text + &String::from_utf8_lossy(&said.stderr))
		}
	}

	/// Tells the first worker something.
	pub fn tell(&self, text: &str) -> Result<String, String> {
		let input = json!({"action": "tell", "worker": 1, "task": text});
		self.tool("one", "worker", &input)
	}

	/// What a session is told at its next look.
	pub fn news(&self, session: &str) -> String {
		let told = self.ask(session, "tick", &json!({})).expect("it looks");
		let news = told["news"].as_array().expect("there is a list");
		let news = news.iter().filter_map(Value::as_str);
		news.collect::<Vec<_>>().join("\n")
	}

	/// Has the program itself asked as the session, and cut off while the
	/// stand-in takes its time, which goes on to its end.
	pub fn cut_off(&self, what: &str, more: &Value) {
		let mut given = json!({"session": "one", "folder": self.ground.root});
		for (key, value) in more.as_object().expect("it is an object") {
			given[key] = value.clone();
		}
		let mut asked = Command::new(env!("CARGO_BIN_EXE_foreman"))
			.args(["plugin", what])
			.env("HOME", self.home())
			// These tests may run in a job of foreman's themselves.
			.env_remove("FOREMAN_JOB")
			.env_remove("CLAUDECODE")
			.env_remove("CLAUDE_CODE_SESSION_ID")
			.stdin(Stdio::piped())
			.stdout(Stdio::null())
			.stderr(Stdio::null())
			.spawn()
			.expect("it starts");
		let mut input = asked.stdin.take().expect("it is open");
		input
			.write_all(given.to_string().as_bytes())
			.expect("it is written");
		drop(input);
		let under_way = self.claude().join("under-way");
		let waits = |is_there: bool| {
			let begun = Instant::now();
			while under_way.exists() != is_there {
				assert!(begun.elapsed() < Duration::from_secs(20), "{given}");
				thread::sleep(Duration::from_millis(20));
			}
		};
		waits(true);
		asked.kill().expect("it is cut off");
		asked.wait().expect("it is over");
		waits(false);
	}

	/// Waits until the stand-in is at something that takes it a while, by the file
	/// that it makes then: `under-way`, or `lated` for a late list.
	pub fn waits_for(&self, file: &str) {
		let begun = Instant::now();
		while !self.claude().join(file).exists() {
			assert!(begun.elapsed() < Duration::from_secs(20), "{file}");
			thread::sleep(Duration::from_millis(20));
		}
	}

	/// Has it be so long ago that somebody began something that they count as
	/// gone.
	pub fn waits_long_enough(&self) {
		self.sql(
			"UPDATE flows SET busy_at = 1;
			 UPDATE workers SET seen_at = seen_at - 130000",
		);
	}

	/// How many workers have a process, as the stand-in has it.
	pub fn at_work(&self) -> usize {
		let all = fs::read_dir(self.claude()).expect("it is there");
		all.filter_map(Result::ok)
			.filter(|it| it.file_name().to_string_lossy().starts_with("there."))
			.count()
	}

	/// Puts a program of another plugin into the person's folder, that says so.
	pub fn plugin(&self, name: &str, says: &Value) {
		let folder = self.home().join(format!(".claude/{name}/bin"));
		fs::create_dir_all(&folder).expect("it is made");
		let script = if says.is_null() {
			"#!/bin/sh\necho broken >&2\nexit 1\n".to_owned()
		} else {
			format!("#!/bin/sh\ncat <<'E'\n{says}\nE\n")
		};
		// In place of the other at once, since it may be running.
		let new = folder.join("new");
		fs::write(&new, script).expect("it is written");
		let runs = fs::Permissions::from_mode(0o755);
		fs::set_permissions(&new, runs).expect("it may run");
		fs::rename(new, folder.join(name)).expect("it is there");
	}

	/// Changes the record past foreman's back.
	pub fn sql(&self, script: &str) {
		let record = rusqlite::Connection::open(ask::record(&self.home()));
		record
			.expect("it opens")
			.execute_batch(script)
			.expect("it is run");
	}
}
