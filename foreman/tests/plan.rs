//! The plan: what the orchestrator writes of it, and what it shows by itself.

mod common;

use std::{fs, path::PathBuf};

use common::{Ground, commit, git};
use foreman::ask;
use serde_json::{Value, json};

/// A project whose session keeps a plan.
struct Planned {
	/// Its repository and record.
	ground: Ground,
}

impl Planned {
	/// One with a plan of these rows.
	fn new(rows: &Value) -> Self {
		let it = Self {
			ground: Ground::new(),
		};
		fs::create_dir_all(it.home().join(".claude")).expect("it is made");
		it.plan(&json!({"action": "create", "name": "Code follow-up",
			"about": "Epic by epic.", "rows": rows}));
		it
	}

	/// The person's folder.
	fn home(&self) -> PathBuf {
		self.ground.folder.join("home")
	}

	/// Asks as the session.
	fn ask(&self, what: &str, more: &Value) -> Result<Value, String> {
		self.ask_as("one", what, more)
	}

	/// Asks as some session.
	fn ask_as(
		&self,
		session: &str,
		what: &str,
		more: &Value,
	) -> Result<Value, String> {
		let mut given = json!({"session": session, "folder": self.ground.root});
		for (key, value) in more.as_object().expect("an object") {
			given[key] = value.clone();
		}
		ask::answer(&self.home(), what, &given).map_err(|it| it.to_string())
	}

	/// Calls a tool.
	fn call(&self, tool: &str, input: &Value) -> Result<String, String> {
		let said = self.ask("tool", &json!({"tool": tool, "input": input}))?;
		Ok(said["text"].as_str().expect("it is text").to_owned())
	}

	/// Calls the plan's tool, which does it.
	fn plan(&self, input: &Value) -> String {
		self.call("plan", input).expect("it is done")
	}

	/// The plan as the session reads it.
	fn show(&self) -> String {
		self.plan(&json!({"action": "show"}))
	}

	/// The line of a row.
	fn row(&self, title: &str) -> String {
		let all = self.plan(&json!({"action": "show", "all": true}));
		let mut lines = all.lines().filter(|it| it.contains(title));
		lines.next().unwrap_or_default().to_owned()
	}

	/// Starts a piece with a commit of its own.
	fn piece(&self, branch: &str, more: &Value) -> PathBuf {
		let tree = self.ground.worktree(branch);
		let mut given =
			json!({"action": "start", "name": branch, "worktree": tree});
		for (key, value) in more.as_object().expect("an object") {
			given[key] = value.clone();
		}
		self.call("piece", &given).expect("it starts");
		commit(&tree, &format!("{branch}.txt"), "x");
		tree
	}

	/// Puts a program in the place of `bd` that knows these: an ID, the epic
	/// above it, and where it stands. With none it fails. `ask::answer` runs in
	/// this process, so what needs it goes through the built program.
	#[cfg(unix)]
	fn beads(&self, beads: Option<&[(&str, &str, &str)]>) {
		use std::os::unix::fs::PermissionsExt;
		let folder = self.ground.folder.join("bin");
		fs::create_dir_all(&folder).expect("it is made");
		fs::create_dir_all(self.ground.root.join(".beads")).expect("so");
		let script = beads.map_or_else(
			|| "#!/bin/sh\nexit 1\n".to_owned(),
			|beads| {
				let all: Vec<Value> = beads
					.iter()
					.map(|(id, parent, status)| {
						let mut one = json!({"id": id, "status": status});
						if !parent.is_empty() {
							one["parent"] = json!(parent);
						}
						one
					})
					.collect();
				format!("#!/bin/sh\ncat <<'E'\n{}\nE\n", json!(all))
			},
		);
		let program = folder.join("bd");
		fs::write(&program, script).expect("it is written");
		let mode = fs::Permissions::from_mode(0o755);
		fs::set_permissions(&program, mode).expect("it is set");
	}

	/// Asks the built program, which finds the `bd` of [`Self::beads`].
	#[cfg(unix)]
	fn built(&self, what: &str, more: &Value) -> Value {
		use std::io::Write as _;
		let mut given = json!({"session": "one", "folder": self.ground.root});
		for (key, value) in more.as_object().expect("an object") {
			given[key] = value.clone();
		}
		let path = std::env::var("PATH").expect("there is one");
		let bin = self.ground.folder.join("bin");
		let mut child =
			std::process::Command::new(env!("CARGO_BIN_EXE_foreman"))
				.env_remove("FOREMAN_JOB")
				.args(["plugin", what])
				.current_dir(&self.ground.root)
				.env("HOME", self.home())
				.env("PATH", format!("{}:{path}", bin.display()))
				.stdin(std::process::Stdio::piped())
				.stdout(std::process::Stdio::piped())
				.spawn()
				.expect("it runs");
		let mut input = child.stdin.take().expect("it has one");
		input.write_all(given.to_string().as_bytes()).expect("so");
		drop(input);
		let ran = child.wait_with_output().expect("it ends");
		serde_json::from_slice(&ran.stdout).expect("it answers")
	}

	/// What the built program prints for these words.
	fn run(&self, words: &[&str]) -> String {
		let before = std::env::var_os("PATH").unwrap_or_default();
		let path = std::iter::once(self.ground.folder.join("bin"))
			.chain(std::env::split_paths(&before));
		let path = std::env::join_paths(path).expect("they are paths");
		let ran = std::process::Command::new(env!("CARGO_BIN_EXE_foreman"))
			.env_remove("FOREMAN_JOB")
			.args(words)
			.current_dir(&self.ground.root)
			.env("HOME", self.home())
			.env("USERPROFILE", self.home())
			.env("PATH", path)
			.output()
			.expect("it runs");
		String::from_utf8(ran.stdout).expect("it is text")
	}

	/// Changes the record by itself.
	fn sql(&self, script: &str) {
		let mut store = self.ground.store();
		let write = store.write().expect("it writes");
		write.execute_batch(script).expect("it is done");
		write.commit().expect("it is kept");
	}

	/// Brings a branch into another that is checked out in a folder.
	fn merge(&self, folder: &std::path::Path, branch: &str, words: &str) {
		git(folder, &["merge", "-q", "--no-ff", "-m", words, branch]);
	}

	/// Puts a program in the place of another plugin's.
	#[cfg(unix)]
	fn puts(&self, name: &str, script: &str) {
		use std::os::unix::fs::PermissionsExt;
		let folder = self.home().join(format!(".claude/{name}/bin"));
		fs::create_dir_all(&folder).expect("it is made");
		let program = folder.join(name);
		fs::write(&program, script).expect("it is written");
		fs::set_permissions(&program, fs::Permissions::from_mode(0o755))
			.expect("it may run");
	}

	/// Has the ledger tell of these tickets: asked for as, its name, its ID, and
	/// whether it is open.
	#[cfg(unix)]
	fn ledger(&self, all: &[(&str, &str, &str, bool)]) {
		let now = jiff::Timestamp::now().to_string();
		let all: Vec<Value> = all
			.iter()
			.map(|(asked, name, id, is_open)| {
				json!({"asked": asked, "name": name, "id": id, "url": null,
					"is_bead": false, "is_open": is_open, "seen_at": now})
			})
			.collect();
		let all = json!({"format": 1, "decisions": [], "named_tickets": all});
		self.puts("ledger-pane", &format!("#!/bin/sh\ncat <<'E'\n{all}\nE\n"));
	}

	/// The plan, by the built program.
	#[cfg(unix)]
	fn shown(&self) -> String {
		let given = json!({"tool": "plan", "input": {"action": "show"}});
		let said = self.built("tool", &given);
		said["text"].as_str().expect("it is text").to_owned()
	}

	/// What the session is told by itself.
	fn news(&self) -> String {
		self.news_of("one")
	}

	/// All that an answer on landed work tells a session, which has it then.
	fn heard(&self, session: &str, landed: &Value) -> Option<String> {
		let plan = &landed["plan"];
		if !plan.is_null() {
			let told = json!({"ids": [], "plan": plan["told"]});
			self.ask_as(session, "told", &told).expect("it is noted");
		}
		let all: Vec<&str> = [&landed["news"], &plan["text"]]
			.into_iter()
			.filter_map(Value::as_str)
			.collect();
		(!all.is_empty()).then(|| all.join("\n"))
	}

	/// What the built program tells the session of landed work, as if the last
	/// look were long ago.
	#[cfg(unix)]
	fn built_news(&self) -> Option<String> {
		self.sql("UPDATE plans SET looked_at = 0, tried_at = 0");
		self.heard("one", &self.built("landed", &json!({})))
	}

	/// The same of some session. What is asked for once a minute is due.
	fn news_of(&self, session: &str) -> String {
		self.sql("UPDATE plans SET tried_at = 0, looked_at = 0");
		let ask = |what| self.ask_as(session, what, &json!({}));
		let said = ask("tick").expect("it is told");
		let mut news = said["news"].as_array().cloned().unwrap_or_default();
		if said["has_plan"] == true {
			let landed = ask("landed").expect("it is told");
			news.extend(self.heard(session, &landed).map(Value::from));
		}
		json!(news).to_string()
	}
}

#[test]
fn a_row_can_begin_once_what_comes_before_is_done() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage"},
		{"label": "B", "title": "Names", "after": ["A"], "beside": ["C"]},
		{"label": "C", "title": "Report", "target": "first release"},
	]));
	assert!(it.row("Storage").contains("P-1.1 A Storage  ready"));
	assert!(it.row("Names").contains("after A · not beside C"));
	assert!(
		it.row("Report")
			.contains("for first release · not beside B")
	);
	let line = it.call("state", &json!({})).expect("the page");
	assert!(line.contains("P-1 Code follow-up: 0 of 3 done · next A, C"));
	let said = it.plan(&json!({"action": "hold", "row": "C",
		"why": "the design is not read", "until": "Tuesday"}));
	assert_eq!(said, "C is held");
	assert!(it.row("Report").contains("held, until Tuesday: the design"));
	it.plan(&json!({"action": "free", "row": "c"}));
	it.plan(&json!({"action": "done", "row": "P-1.1"}));
	assert!(it.row("Names").contains("ready"));
	assert!(!it.show().contains("Storage"), "{}", it.show());
	assert!(it.show().contains("not shown: 1 finished row"));
	let only = it.plan(&json!({"action": "show", "target": "First Release"}));
	assert!(only.contains("Report") && !only.contains("Names"), "{only}");
}

/// The main point: a merge into a wave is no landing, and one into the main
/// branch updates the plan by itself.
#[test]
fn landed_work_updates_its_rows_by_itself() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "complete": true},
		{"label": "B", "title": "Names", "after": ["A"]},
		{"label": "C", "title": "Report"},
	]));
	let wave = it.ground.worktree("wave");
	it.call(
		"piece",
		&json!({"action": "start_wave", "name": "1227", "worktree": wave,
			"branch": "wave"}),
	)
	.expect("it starts");
	it.piece("one", &json!({"rows": ["A"], "wave": "1227"}));
	it.piece("two", &json!({"rows": ["P-1.3"], "wave": "1227"}));
	assert!(it.row("Storage").contains("in progress · W-01 open"));
	it.merge(&wave, "one", "Bring one");
	it.merge(&wave, "two", "Bring two");
	assert!(!it.news().contains("landed"));
	assert!(it.row("Storage").contains("in progress · W-01 open"));
	it.merge(
		&it.ground.root,
		"wave",
		"Merge pull request #633 from x/wave",
	);
	let news = it.news();
	assert!(
		news.contains("W-01, W-02 landed. In the plan P-1: "),
		"{news}"
	);
	assert!(news.contains("A is done"), "{news}");
	assert!(news.contains("B is ready"), "{news}");
	assert!(news.contains("C: all of it landed, no ticket open: done?"));
	assert!(!it.news().contains("landed"), "it is told once");
	assert!(it.row("Storage").contains("A Storage  done"));
	assert!(it.row("Report").contains("all of it landed: done?"));
	let whole = it.plan(&json!({"action": "show", "row": "A"}));
	assert!(whole.contains("landed: W-01"), "{whole}");
	assert!(whole.contains("pr: #633"), "{whole}");
	assert!(whole.contains("done: all of it landed"), "{whole}");
	// A follow-up on what is done takes nothing back.
	it.piece("three", &json!({"rows": ["A"]}));
	assert!(it.row("Storage").contains("A Storage  done"));
	assert!(it.row("Names").contains("ready"));
}

#[test]
fn a_group_is_as_far_as_its_parts() {
	let it = Planned::new(&json!([
		{"label": "G", "title": "Modules"},
		{"label": "G1", "title": "Scope", "group": "G"},
		{"label": "G2", "title": "Rules", "group": "G"},
		{"label": "H", "title": "Audit", "after": ["G1"]},
		{"label": "J", "title": "Commands", "after": ["G"]},
	]));
	assert!(it.show().contains("P-1 Code follow-up: 0 of 4 done"));
	it.plan(&json!({"action": "done", "row": "G1"}));
	assert!(
		it.row("Modules")
			.contains("in progress · 1 of 2 parts done")
	);
	assert!(it.row("Audit").contains("ready"));
	assert!(it.row("Commands").contains("after G"));
	let done = |row| it.call("plan", &json!({"action": "done", "row": row}));
	assert!(
		done("G")
			.expect_err("refused")
			.contains("once its parts are")
	);
	done("G2").expect("it is");
	assert!(it.row("Modules").contains("done"));
	assert!(it.row("Commands").contains("ready"));
}

#[test]
fn what_cannot_be_is_refused_and_changes_nothing() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "tickets": ["x-1"]},
		{"label": "B", "title": "Names", "after": ["A"]},
	]));
	let refused = |input: &Value| it.call("plan", input).expect_err("refused");
	let before = it.plan(&json!({"action": "show", "all": true}));
	for (input, why) in [
		(
			json!({"action": "create", "name": "Two"}),
			"a plan already, P-1",
		),
		(
			json!({"action": "change", "rows": [{"row": "A", "after": ["B"]}]}),
			"would come after itself",
		),
		(
			json!({"action": "add", "rows": [{"title": "C"},
				{"title": "D", "tickets": ["x-1"]}]}),
			"x-1 is in A already",
		),
		(
			json!({"action": "add", "rows": [{"title": "C", "label": "a"}]}),
			"two rows would be called a",
		),
		(
			json!({"action": "add", "rows": [{"label": "C"}]}),
			"needs a title",
		),
		(json!({"action": "done", "row": "Z"}), "has no row Z"),
		(json!({"action": "hold", "row": "A"}), "say why"),
		(json!({"action": "drop", "row": "A"}), "say why"),
		(
			json!({"action": "change", "rows": [{"row": "A", "colour": "red"}]}),
			"unknown field",
		),
	] {
		let said = refused(&input);
		assert!(said.contains(why), "{input}: {said}");
	}
	let cut = |text: &str| text.split(" · as of").next().map(str::to_owned);
	let after = it.plan(&json!({"action": "show", "all": true}));
	assert_eq!(cut(&before), cut(&after));
	// An open piece says that a row is not done.
	it.piece("one", &json!({"rows": ["A"]}));
	let said = refused(&json!({"action": "done", "row": "A"}));
	assert!(said.contains("W-01 is not in the main branch"), "{said}");
}

/// A plan that outgrew its name gets another; its rows stay as they are.
#[test]
fn a_plan_is_renamed() {
	let it = Planned::new(&json!([{"title": "Storage"}]));
	let said = it.plan(&json!({"action": "rename", "name": " The\nshop "}));
	assert!(said.contains("P-1 is called The shop"), "{said}");
	assert!(it.show().contains("P-1 The shop: "), "{}", it.show());
	it.plan(&json!({"action": "rename", "about": "Till by till."}));
	let all = it.plan(&json!({"action": "show", "all": true}));
	assert!(all.contains("P-1 The shop: ") && all.contains("Till by till."));
	assert!(all.contains("Storage"), "{all}");
	for (input, why) in [
		(json!({"action": "rename"}), "give its new name"),
		(
			json!({"action": "rename", "name": " "}),
			"give the plan a name",
		),
	] {
		let said = it.call("plan", &input).expect_err("it is refused");
		assert!(said.to_string().contains(why), "{said}");
	}
}

#[test]
fn a_closed_plan_makes_room_for_another() {
	let it = Planned::new(&json!([{"title": "Storage"}]));
	it.plan(&json!({"action": "approve", "decision": "D-7KQ2"}));
	assert!(it.show().contains("approved by D-7KQ2"));
	it.plan(&json!({"action": "add", "rows": [{"title": "Later"}]}));
	assert!(it.row("Later").ends_with(" · new"), "{}", it.row("Later"));
	assert!(!it.row("Storage").contains("new"), "{}", it.row("Storage"));
	let once = "1 open row came after that and are marked new";
	assert!(it.show().contains(once), "{}", it.show());
	assert!(it.show().contains("nothing waits for the person for it"));
	it.plan(&json!({"action": "approve", "decision": "D-9XY4"}));
	assert!(!it.show().contains("nothing waits"), "{}", it.show());
	it.plan(&json!({"action": "close", "why": "done"}));
	assert!(it.call("plan", &json!({"action": "show"})).is_err());
	let said = it.plan(&json!({"action": "create", "name": "Next",
		"rows": [{"title": "First"}]}));
	assert!(said.contains("P-2 is begun with 1 row: P-2.1"), "{said}");
}

/// A plan is not lost with the record: it is made again as it was. Its table is
/// the same each time, or every wave would change the document for nothing.
#[test]
fn a_plan_goes_into_a_file_and_comes_back() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage | keys", "complete": true},
		{"label": "G", "title": "Modules", "target": "first release"},
		{"title": "Scope", "group": "G", "before": "A",
			"links": {"decision": ["D-1WY4"], "pr": ["516"]}},
		{"label": "H", "title": "Audit", "after": ["A"], "beside": ["G"],
			"waits_for": ["D-9"], "tickets": ["x-1"], "note": "one line"},
	]));
	it.plan(&json!({"action": "done", "row": "3"}));
	it.plan(&json!({"action": "hold", "row": "A", "why": "wait"}));
	it.plan(&json!({"action": "approve", "decision": "D-7KQ2"}));
	let run = |form: &str| {
		let ran = std::process::Command::new(env!("CARGO_BIN_EXE_foreman"))
			.env_remove("FOREMAN_JOB")
			.args(["plan", form])
			.current_dir(&it.ground.root)
			.env("HOME", it.home())
			.env("USERPROFILE", it.home())
			.output()
			.expect("it runs");
		String::from_utf8(ran.stdout).expect("it is text")
	};
	let table = run("--markdown");
	assert!(
		table.contains("| A | Storage \\| keys | held: wait |"),
		"{table}"
	);
	assert!(
		table.contains("| &nbsp;&nbsp;.3 | Scope | done "),
		"{table}"
	);
	assert!(table.contains("(#516)"), "{table}");
	assert_eq!(table, run("--markdown"));
	let kept = run("--export");
	fs::write(it.ground.root.join("plan.json"), &kept).expect("it is written");
	let cut = |text: String| {
		text.lines()
			.filter(|line| !line.contains("added since"))
			.map(|line| line.replace("P-2", "P-1"))
			.collect::<Vec<_>>()
			.join("\n")
	};
	let before = cut(it.plan(&json!({"action": "show", "all": true})));
	it.plan(&json!({"action": "close"}));
	it.plan(&json!({"action": "import", "file": "plan.json"}));
	let after = cut(it.plan(&json!({"action": "show", "all": true})));
	assert_eq!(before, after);
	let again = run("--export");
	assert_eq!(kept, again);
}

/// What is not known of a ticket is no reason to call a row done; and once the
/// last one is closed, long after the landing, it is.
#[cfg(unix)]
#[test]
fn a_row_is_done_only_when_its_tickets_are_known_to_be_closed() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "complete": true, "tickets": ["e"]},
		{"label": "B", "title": "Names", "after": ["A"]},
	]));
	let news = || it.built_news().unwrap_or_else(|| "[]".into());
	it.piece("one", &json!({"rows": ["A"]}));
	it.beads(None);
	it.merge(&it.ground.root, "one", "Bring one");
	assert_eq!(news(), "[]");
	it.beads(Some(&[("e", "", "open"), ("e.1", "e", "open")]));
	let said = news();
	assert!(said.contains("W-01 landed"), "{said}");
	assert!(
		said.contains("1 ticket open: it is done by itself"),
		"{said}"
	);
	assert_eq!(news(), "[]");
	it.beads(Some(&[("e", "", "open"), ("e.1", "e", "closed")]));
	let said = news();
	assert!(said.contains("A is done; B is ready"), "{said}");
	assert_eq!(news(), "[]");
	// Out of an epic it goes only into another row.
	it.beads(Some(&[("e", "", "open"), ("e.1", "e", "open")]));
	it.plan(&json!({"action": "free", "row": "A"}));
	let moved = json!({"tool": "plan", "input": {"action": "tickets",
		"tickets": ["e.1"], "row": "B"}});
	assert_eq!(it.built("tool", &moved)["text"], "e.1 in B now");
}

/// Somebody else may see a landing first, as a view does, also of the last work
/// there is.
#[test]
fn a_landing_that_another_saw_is_told_all_the_same() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "complete": true},
		{"label": "B", "title": "Names", "after": ["A"]},
	]));
	it.piece("one", &json!({"rows": ["A"]}));
	it.merge(&it.ground.root, "one", "Bring one");
	it.ask_as("view", "tool", &json!({"tool": "state", "input": {}}))
		.expect("it looks");
	let news = it.news();
	assert!(news.contains("A is done; B is ready"), "{news}");
	assert_eq!(it.news(), "[]");
}

/// A change in the folder holds a landing back; it is told once that is gone.
#[test]
fn a_landing_that_was_held_back_is_not_missed() {
	let it = Planned::new(&json!([{"label": "A", "title": "Storage"}]));
	let tree = it.piece("one", &json!({"rows": ["A"]}));
	fs::write(tree.join("one.txt"), "more").expect("it is written");
	it.merge(&it.ground.root, "one", "Bring one");
	assert_eq!(it.news(), "[]");
	fs::write(tree.join("one.txt"), "x").expect("it is written");
	let news = it.news();
	assert!(news.contains("W-01 landed"), "{news}");
}

/// Pieces are tied to the row and not to what it is called, in this plan alone.
#[test]
fn a_row_keeps_its_pieces_whatever_it_is_called() {
	let it = Planned::new(&json!([{"label": "A", "title": "Storage"}]));
	it.piece("one", &json!({"rows": ["a"]}));
	let unknown = json!({"action": "change", "piece": "W-01",
		"rows": ["Zzz"]});
	let said = it.call("piece", &unknown).expect_err("refused");
	assert!(said.contains("P-1 has no row Zzz"), "{said}");
	it.plan(&json!({"action": "change",
		"rows": [{"row": "A", "label": "A1"}]}));
	assert!(it.row("Storage").contains("in progress · W-01 open"));
	// Of another session, with a row of the same name.
	let other = json!({"tool": "plan", "input": {"action": "create",
		"name": "Else", "rows": [{"label": "A1", "title": "Other"}]}});
	it.ask_as("two", "tool", &other).expect("it is begun");
	let show = json!({"tool": "plan", "input": {"action": "show"}});
	let said = it.ask_as("two", "tool", &show).expect("it is shown");
	let said = said["text"].to_string();
	assert!(said.contains("P-2.1 A1 Other  ready"), "{said}");
	// Made again from its file, it has another number and the same work.
	let ran = std::process::Command::new(env!("CARGO_BIN_EXE_foreman"))
		.env_remove("FOREMAN_JOB")
		.args(["plan", "--export"])
		.current_dir(&it.ground.root)
		.env("HOME", it.home())
		.env("USERPROFILE", it.home())
		.output()
		.expect("it runs");
	let kept = String::from_utf8(ran.stdout).expect("it is text");
	assert!(kept.contains("Else"), "the latest is written: {kept}");
	let out = json!({"tool": "plan", "input": {"action": "close"}});
	it.ask_as("two", "tool", &out).expect("it is closed");
	let ran = std::process::Command::new(env!("CARGO_BIN_EXE_foreman"))
		.env_remove("FOREMAN_JOB")
		.args(["plan", "--export"])
		.current_dir(&it.ground.root)
		.env("HOME", it.home())
		.env("USERPROFILE", it.home())
		.output()
		.expect("it runs");
	fs::write(it.ground.root.join("plan.json"), ran.stdout).expect("so");
	it.plan(&json!({"action": "close"}));
	it.plan(&json!({"action": "import", "file": "plan.json"}));
	assert!(it.row("Storage").contains("in progress · W-01 open"));
}

/// A second chat in the project was told that there was no plan, and would have
/// begun one for the same work.
#[test]
fn a_session_without_a_plan_hears_of_the_projects() {
	let it = Planned::new(&json!([{"label": "A", "title": "Storage"}]));
	let folder = it.home().join(".claude/sessions");
	fs::create_dir_all(&folder).expect("it is made");
	let text = r#"{"pid": 1, "sessionId": "one", "name": "Checkout"}"#;
	fs::write(folder.join("1.json"), text).expect("it is written");
	it.show();
	let show = json!({"tool": "plan", "input": {"action": "show"}});
	let said = it.ask_as("two", "tool", &show).expect_err("it has none");
	let whose = "P-1 Code follow-up, kept by the session \"Checkout\"";
	assert!(said.contains(whose), "{said}");
	assert!(said.contains("foreman plan"), "{said}");
	let create = json!({"tool": "plan", "input": {"action": "create",
		"name": "Else", "rows": [{"label": "A", "title": "Other"}]}});
	let said = it.ask_as("two", "tool", &create).expect("it is begun");
	let said = said["text"].as_str().expect("it is text");
	assert!(
		said.contains("P-2 is begun") && said.contains(whose),
		"{said}"
	);
	// The command says it beside the plan, and not in it.
	let ran = std::process::Command::new(env!("CARGO_BIN_EXE_foreman"))
		.env_remove("FOREMAN_JOB")
		.args(["plan", "P-1"])
		.current_dir(&it.ground.root)
		.env("HOME", it.home())
		.env("USERPROFILE", it.home())
		.output()
		.expect("it runs");
	let (plan, beside) = (
		String::from_utf8_lossy(&ran.stdout),
		String::from_utf8_lossy(&ran.stderr),
	);
	let words = "P-1 is kept by the session \"Checkout\"";
	assert!(beside.contains(words) && !plan.contains(words), "{beside}");
}

/// What holds up or ends a group does so for its parts, and a part that is added
/// later opens it again.
#[test]
fn a_part_goes_by_its_group() {
	let it = Planned::new(&json!([
		{"label": "J", "title": "Before"},
		{"label": "G", "title": "Modules", "after": ["J"],
			"waits_for": ["D-1"]},
		{"label": "G1", "title": "Scope", "group": "G"},
		{"label": "H", "title": "Held"},
		{"label": "H1", "title": "Inner", "group": "H"},
		{"label": "K", "title": "Behind", "after": ["H"]},
	]));
	assert!(
		it.row("Scope")
			.contains("waits for the person's answer, D-1")
	);
	it.plan(&json!({"action": "change",
		"rows": [{"row": "G", "waits_for": []}]}));
	assert!(it.row("Scope").contains("after J"), "{}", it.row("Scope"));
	it.plan(&json!({"action": "hold", "row": "H", "why": "no design"}));
	assert!(it.row("Inner").contains("held: no design"));
	it.plan(&json!({"action": "free", "row": "H"}));
	it.plan(&json!({"action": "done", "row": "H1"}));
	assert!(it.row("Behind").contains("ready"));
	it.plan(&json!({"action": "add",
		"rows": [{"label": "H2", "title": "More", "group": "H"}]}));
	assert!(it.row("Behind").contains("after H"), "{}", it.row("Behind"));
	it.plan(&json!({"action": "drop", "row": "G", "why": "not wanted"}));
	assert!(it.row("Scope").contains("dropped: with G: not wanted"));
}

#[test]
fn a_plan_that_nobody_could_follow_is_refused() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "One"},
		{"title": "Two"},
	]));
	let refused = |input: &Value| it.call("plan", input).expect_err("refused");
	for (rows, why) in [
		(
			json!([{"title": "X", "label": "2"}]),
			"reads as a row's number",
		),
		(
			json!([{"title": "X", "label": "P-1.2"}]),
			"reads as a row's number",
		),
		(
			json!([{"title": "G", "label": "G"},
				{"title": "G1", "label": "G1", "group": "G"},
				{"title": "G1a", "group": "G1"}]),
			"that is no part itself",
		),
		(
			json!([{"title": "P", "label": "P", "group": "Q"},
				{"title": "Q", "label": "Q", "group": "P"}]),
			"that is no part itself",
		),
		(
			json!([{"title": "G", "label": "G"},
				{"title": "J", "label": "J", "after": ["G"]},
				{"title": "G1", "group": "G", "after": ["J"]}]),
			"would come after itself",
		),
	] {
		let said = refused(&json!({"action": "add", "rows": rows}));
		assert!(said.contains(why), "{rows}: {said}");
	}
	// A row without a label is named so that it can be meant.
	it.plan(&json!({"action": "done", "row": ".2"}));
	assert!(it.row("Two").contains("done"));
	let said = refused(&json!({"action": "hold", "row": ".2", "why": "x"}));
	assert!(said.contains("is done: free it first"), "{said}");
	it.plan(&json!({"action": "drop", "row": "A", "why": "no"}));
	let said = refused(&json!({"action": "done", "row": "A"}));
	assert!(said.contains("was dropped: free it first"), "{said}");
	// Each before its own, in one call.
	it.plan(&json!({"action": "add", "rows": [
		{"title": "Xx", "before": "A"}, {"title": "Yy", "before": ".2"}]}));
	let all = it.plan(&json!({"action": "show", "all": true}));
	let at = |title: &str| all.find(title).expect("it is there");
	assert!(at("Xx") < at("One") && at("One") < at("Yy"), "{all}");
	assert!(at("Yy") < at("Two"), "{all}");
}

/// A landing that is taken back is told of, and the plan goes with the work.
#[test]
fn a_main_branch_that_was_moved_back_is_told_of() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "complete": true}]));
	it.piece("one", &json!({"rows": ["A"]}));
	it.merge(&it.ground.root, "one", "Bring one");
	assert!(it.news().contains("A is done"));
	git(&it.ground.root, &["reset", "-q", "--hard", "HEAD~1"]);
	let news = it.news();
	assert!(news.contains("no longer has W-01 (row A)"), "{news}");
	assert_eq!(it.news(), "[]");
	// Nothing is open but the plan, and it can be taken over.
	it.ask_as("two", "tick", &json!({"is_start": true}))
		.expect("so");
	it.ask_as("two", "turn", &json!({"is_on": true}))
		.expect("so");
	it.ask_as("two", "take", &json!({"which": "one yes"}))
		.expect("it is taken");
	let said = it.call("plan", &json!({"action": "close"}));
	let said = said.expect_err("refused");
	assert!(said.contains("gave the work of this session"), "{said}");
	let show = json!({"tool": "plan", "input": {"action": "show"}});
	let said = it.ask_as("two", "tool", &show).expect("it is shown");
	assert!(said["text"].to_string().contains("Code follow-up"));
}

/// A piece may be of a row by its ticket's epic alone. While `bd` tells nothing,
/// that is not known: the row is not called ready, nor done by a word, and a
/// landing waits to be told.
#[cfg(unix)]
#[test]
fn nothing_is_decided_while_the_tickets_are_not_known() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "complete": true, "tickets": ["e"]},
		{"label": "B", "title": "Names", "after": ["A"]},
	]));
	it.piece("one", &json!({"tickets": ["e.1"]}));
	it.beads(None);
	let call = |input: Value| {
		let said = it.built("tool", &json!({"tool": "plan", "input": input}));
		said["text"].as_str().unwrap_or_default().to_owned()
	};
	let shown = call(json!({"action": "show"}));
	assert!(shown.contains("Storage  not known"), "{shown}");
	assert!(!shown.contains("next A"), "{shown}");
	it.merge(&it.ground.root, "one", "Bring one");
	let news = || it.built_news().unwrap_or_else(|| "[]".into());
	assert_eq!(news(), "[]");
	it.beads(Some(&[("e", "", "open"), ("e.1", "e", "closed")]));
	let said = news();
	assert!(said.contains("W-01 landed"), "{said}");
	assert!(said.contains("A is done; B is ready"), "{said}");
}

/// Whatever takes the last obstacle away, the row is done.
#[test]
fn a_change_of_a_piece_can_finish_a_row() {
	let rows = json!([
		{"label": "A", "title": "Storage", "complete": true},
		{"label": "B", "title": "Names", "after": ["A"]},
	]);
	let it = Planned::new(&rows);
	it.piece("one", &json!({"rows": ["A"]}));
	it.piece("two", &json!({"rows": ["A"]}));
	it.merge(&it.ground.root, "one", "Bring one");
	assert!(!it.news().contains("A is done"));
	it.call(
		"piece",
		&json!({"action": "drop", "piece": "W-02", "why": "no"}),
	)
	.expect("it is dropped");
	assert!(it.news().contains("A is done; B is ready"));
	// Tagged only after it landed.
	let it = Planned::new(&rows);
	it.piece("one", &json!({}));
	it.merge(&it.ground.root, "one", "Bring one");
	assert!(it.news().contains("nothing changes in a row"));
	it.call(
		"piece",
		&json!({"action": "change", "piece": "W-01", "rows": ["A"]}),
	)
	.expect("it is tagged");
	assert!(it.news().contains("A is done; B is ready"));
}

/// Who took the work over has its plan, whatever the former session begins, and
/// though an older foreman gave the work and knew of no plan.
#[test]
fn a_plan_stays_with_who_took_the_work() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "complete": true}]));
	it.piece("one", &json!({"rows": ["A"]}));
	it.ask_as("two", "tick", &json!({"is_start": true}))
		.expect("so");
	it.ask_as("two", "turn", &json!({"is_on": true}))
		.expect("so");
	it.ask_as("two", "take", &json!({"which": "one yes"}))
		.expect("it is taken");
	it.sql("UPDATE plans SET session = 'one'");
	it.plan(&json!({"action": "create", "name": "Mine",
		"rows": [{"label": "A", "title": "Else"}]}));
	let as_two = |input: Value| {
		let call = json!({"tool": "plan", "input": input});
		let said = it.ask_as("two", "tool", &call).expect("it is done");
		said["text"].as_str().expect("it is text").to_owned()
	};
	let shown = as_two(json!({"action": "show"}));
	assert!(shown.contains("P-1 Code follow-up"), "{shown}");
	assert!(!shown.contains("P-2"), "{shown}");
	assert!(it.show().contains("P-2 Mine"), "{}", it.show());
	it.merge(&it.ground.root, "one", "Bring one");
	assert!(!it.news().contains("landed"));
	let news = it.news_of("two");
	assert!(news.contains("A is done"), "{news}");
	// Both can be printed and kept.
	assert!(it.run(&["plan"]).contains("P-2 Mine"));
	assert!(it.run(&["plan", "P-1", "--markdown"]).contains("Storage"));
	assert!(
		it.run(&["plan", "p-1", "--export"])
			.contains("Code follow-up")
	);
}

/// A row that came after the file was written has its number to itself.
#[test]
fn an_import_takes_only_the_pieces_of_its_own_rows() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "complete": true}]));
	it.piece("old", &json!({"rows": ["A"]}));
	let kept = it.run(&["plan", "--export"]);
	fs::write(it.ground.root.join("plan.json"), kept).expect("it is written");
	it.plan(&json!({"action": "add",
		"rows": [{"label": "C", "title": "Later"}]}));
	it.piece("late", &json!({"rows": ["C"]}));
	let again = || {
		it.plan(&json!({"action": "close"}));
		it.plan(&json!({"action": "import", "file": "plan.json"}));
	};
	again();
	it.plan(&json!({"action": "add", "rows": [
		{"label": "U", "title": "Unrelated", "complete": true}]}));
	assert!(
		it.row("Unrelated").contains("ready"),
		"{}",
		it.row("Unrelated")
	);
	assert!(it.row("Storage").contains("W-01 open"));
	// Also where that is done once more, and it landed in between.
	it.merge(&it.ground.root, "old", "Bring old");
	it.call("state", &json!({})).expect("it looks");
	again();
	assert!(it.news().contains("A is done"), "{}", it.row("Storage"));
}

/// A group owns its epic: what is open there itself holds it back, and it can
/// begin only where a part can.
#[cfg(unix)]
#[test]
fn a_group_is_no_further_than_its_own_tickets_and_parts() {
	let it = Planned::new(&json!([
		{"label": "G", "title": "Modules", "tickets": ["e"]},
		{"label": "G1", "title": "Scope", "group": "G", "tickets": ["e.1"]},
		{"label": "J", "title": "Commands", "after": ["G"]},
		{"label": "H", "title": "Outer"},
		{"label": "H1", "title": "Inner", "group": "H", "after": ["J"]},
	]));
	it.beads(Some(&[
		("e", "", "open"),
		("e.1", "e", "closed"),
		("e.2", "e", "open"),
	]));
	let call = |input: Value| {
		let said = it.built("tool", &json!({"tool": "plan", "input": input}));
		said["text"].as_str().unwrap_or_default().to_owned()
	};
	assert_eq!(call(json!({"action": "done", "row": "G1"})), "G1 is done");
	let shown = call(json!({"action": "show"}));
	assert!(
		shown.contains("all parts are done, e.2 still open: done?"),
		"{shown}"
	);
	assert!(shown.contains("J Commands  after G"), "{shown}");
	assert!(shown.contains("H Outer  after J"), "{shown}");
	let said = call(json!({"action": "done", "row": "G"}));
	assert_eq!(said, "G is done, with e.2 left open");
	assert!(call(json!({"action": "show"})).contains("J Commands  ready"));
}

/// What is held or waits for the person is not done behind their back; and what
/// was held back by one piece does not hide that another was taken out again.
#[test]
fn a_held_row_waits_and_a_reset_is_seen() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "complete": true},
		{"label": "B", "title": "Names", "complete": true}]));
	it.plan(&json!({"action": "hold", "row": "B", "why": "design unread"}));
	let tree = it.piece("two", &json!({}));
	fs::write(tree.join("two.txt"), "more").expect("it is written");
	it.merge(&it.ground.root, "two", "Bring two");
	assert_eq!(it.news(), "[]");
	it.piece("one", &json!({"rows": ["A", "B"]}));
	it.merge(&it.ground.root, "one", "Bring one");
	let news = it.news();
	assert!(news.contains("A is done"), "{news}");
	assert!(news.contains("it is held or waits"), "{news}");
	assert!(!news.contains("B is done"), "{news}");
	git(&it.ground.root, &["reset", "-q", "--hard", "HEAD~1"]);
	let news = it.news();
	assert!(news.contains("no longer has W-02"), "{news}");
	it.plan(&json!({"action": "free", "row": "B"}));
	let row = it.row("Names");
	assert!(row.contains("ready") && !row.contains("held"), "{row}");
}

/// The worktrees of agents may lie in the project's folder: they are no files of
/// it that somebody forgot to commit.
#[test]
fn a_worktree_within_the_folder_is_no_change_of_it() {
	let ground = Ground::new();
	let inner = ground.root.join(".claude/worktrees/agent");
	fs::create_dir_all(inner.parent().expect("so")).expect("it is made");
	let inner = inner.to_str().expect("it is text");
	git(&ground.root, &["worktree", "add", "-q", "--detach", inner]);
	fs::write(ground.root.join("own.txt"), "x").expect("it is written");
	let found = foreman::git::changes(&ground.root).expect("it is read");
	assert_eq!((found.known, found.unknown), (0, 1));
}

/// What the giver begins after its work went on is its own alone.
#[test]
fn a_plan_that_is_begun_after_a_handover_has_one_owner() {
	let it = Planned::new(&json!([{"label": "Z", "title": "Old"}]));
	it.piece("one", &json!({}));
	it.ask_as("two", "tick", &json!({"is_start": true}))
		.expect("so");
	it.ask_as("two", "turn", &json!({"is_on": true}))
		.expect("so");
	it.ask_as("two", "take", &json!({"which": "one yes"}))
		.expect("it is taken");
	let as_two = |input: Value| {
		it.ask_as("two", "tool", &json!({"tool": "plan", "input": input}))
	};
	as_two(json!({"action": "close"})).expect("it is closed");
	it.plan(&json!({"action": "create", "name": "Mine", "rows": [
		{"label": "A", "title": "Storage", "complete": true}]}));
	assert!(as_two(json!({"action": "show"})).is_err());
	assert!(as_two(json!({"action": "close"})).is_err());
	// Told once that the rest went to another.
	assert!(it.news().contains("to another session"));
	it.piece("later", &json!({"rows": ["A"]}));
	it.merge(&it.ground.root, "later", "Bring later");
	assert!(!it.news_of("two").contains("A is done"));
	assert!(it.news().contains("A is done"));
	as_two(json!({"action": "create", "name": "Theirs",
		"rows": [{"title": "Else"}]}))
	.expect("it is begun");
}

/// What was taken out of the main branch counts for no row, until it is there
/// again; a merge that was only made anew was never gone.
#[test]
fn what_is_gone_from_main_finishes_no_row() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "complete": true},
		{"label": "B", "title": "Names", "after": ["A"]}]));
	it.piece("one", &json!({"rows": ["A"]}));
	it.merge(&it.ground.root, "one", "Bring one");
	assert!(it.news().contains("A is done"));
	// What it landed without is asked once, and is no news of the plan.
	assert!(it.news().contains("Landed: W-01 with"));
	git(&it.ground.root, &["commit", "-q", "--amend", "-m", "Again"]);
	assert_eq!(it.news(), "[]");
	git(&it.ground.root, &["reset", "-q", "--hard", "HEAD~1"]);
	assert!(it.news().contains("no longer has W-01"));
	it.plan(&json!({"action": "free", "row": "A"}));
	it.plan(&json!({"action": "change",
		"rows": [{"row": "A", "complete": true}]}));
	assert_eq!(it.news(), "[]");
	assert!(it.row("Storage").contains("ready"), "{}", it.row("Storage"));
	it.merge(&it.ground.root, "one", "Bring it once more");
	let news = it.news();
	assert!(news.contains("A is done; B is ready"), "{news}");
}

/// A reset while `bd` tells nothing is told of once it does; and a task is not
/// closed because all below it is, as an epic would be.
#[cfg(unix)]
#[test]
fn a_reset_is_not_missed_and_a_task_is_no_epic() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "complete": true, "tickets": ["e"]},
		{"label": "T", "title": "Task", "complete": true, "tickets": ["t"]}]));
	let beads: &[(&str, &str, &str)] = &[
		("e", "", "open"),
		("e.1", "e", "closed"),
		("t", "", "open"),
		("t.1", "t", "closed"),
	];
	it.beads(Some(beads));
	let program = it.ground.folder.join("bin/bd");
	let script = fs::read_to_string(&program).expect("it is read");
	let kinds =
		script.replace("\"id\":\"t\"", "\"issue_type\":\"task\",\"id\":\"t\"");
	assert_ne!(script, kinds);
	fs::write(&program, &kinds).expect("it is written");
	it.piece("one", &json!({"tickets": ["e.1"]}));
	it.piece("two", &json!({"tickets": ["t.1"]}));
	it.merge(&it.ground.root, "two", "Bring two");
	it.merge(&it.ground.root, "one", "Bring one");
	let news = || it.built_news().unwrap_or_else(|| "null".into());
	let said = news();
	assert!(said.contains("A is done"), "{said}");
	assert!(!said.contains("T is done"), "{said}");
	git(&it.ground.root, &["reset", "-q", "--hard", "HEAD~1"]);
	it.beads(None);
	assert_eq!(news(), "null");
	it.beads(Some(beads));
	let said = news();
	assert!(said.contains("no longer has W-01 (row A)"), "{said}");
	assert_eq!(news(), "null");
}

/// Rows that are not to be worked on side by side are not offered so, also where
/// that was said of their groups.
#[test]
fn what_is_apart_by_its_group_is_not_offered() {
	let it = Planned::new(&json!([
		{"label": "H", "title": "One"},
		{"label": "H1", "title": "Inner", "group": "H"},
		{"label": "G", "title": "Two", "beside": ["H"]},
		{"label": "G1", "title": "Part", "group": "G"},
		{"label": "C", "title": "Three", "beside": ["H"]},
		{"label": "D", "title": "Free"}]));
	it.piece("one", &json!({"rows": ["H1"]}));
	let line = it.show().lines().next().unwrap_or_default().to_owned();
	assert!(line.contains("now H1 · next D"), "{line}");
}

/// A plan that is half done moves in: what was finished is entered so, with its
/// day and pull request, and is not said to have been seen.
#[test]
fn work_that_was_done_before_is_entered_as_done() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "done_on": "2026-12-02",
			"links": {"pr": ["#471"], "commit": ["1a2b3c4"]}},
		{"label": "B", "title": "Names", "after": ["A"],
			"note": "now, since C reads these"}]));
	assert!(it.show().contains("1 of 2 done · next B"), "{}", it.show());
	assert_eq!(it.news(), "[]");
	let whole = it.plan(&json!({"action": "show", "row": "A"}));
	assert!(whole.contains("entered as done: on 2026-12-02"), "{whole}");
	assert!(whole.contains("pr: #471"), "{whole}");
	let table = it.run(&["plan", "--markdown"]);
	assert!(table.contains("| done 2026-12-02 (#471) |"), "{table}");
	assert!(table.contains("now, since C reads these"), "{table}");
	for day in ["2999-01-01", "yesterday"] {
		let said = it.call(
			"plan",
			&json!({"action": "add",
				"rows": [{"title": "X", "done_on": day}]}),
		);
		let said = said.expect_err("refused");
		assert!(said.contains("a day that has been"), "{said}");
	}
}

/// A row that was dropped when the person approved the plan, and is taken up
/// after that, was not approved with it; one taken up before was.
#[test]
fn a_row_taken_up_after_the_approval_is_marked() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage"},
		{"label": "B", "title": "Names"},
		{"label": "C", "title": "Pages"}]));
	let act = |action: &str, row: &str| {
		it.plan(&json!({"action": action, "row": row, "why": "so"}));
		std::thread::sleep(std::time::Duration::from_millis(2));
	};
	act("drop", "A");
	act("free", "A");
	act("drop", "B");
	it.plan(&json!({"action": "approve", "decision": "D-AAAA"}));
	std::thread::sleep(std::time::Duration::from_millis(2));
	let word = "taken up again since the approval";
	assert!(!it.show().contains("since the approval"));
	act("free", "B");
	act("hold", "C");
	act("free", "C");
	assert!(it.row("Names").contains(word), "{}", it.row("Names"));
	for title in ["Storage", "Pages"] {
		assert!(!it.row(title).contains("since the"), "{}", it.row(title));
	}
}

/// What the first plan of a real program showed: which row has a ticket, that
/// the rest of an epic is not meant with one ticket of it, that rows which are
/// apart are no list to begin all of, and that an epic may be left to close.
#[cfg(unix)]
#[test]
fn a_real_plan_reads_right() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "complete": true, "tickets": ["e"],
			"links": {"decision": ["D-AAAA"], "design": ["docs/a.md"]}},
		{"label": "S", "title": "Single", "tickets": ["o.1"],
			"beside": ["T"]},
		{"label": "T", "title": "Third"},
		{"label": "U", "title": "Fourth"}]));
	let beads: &[(&str, &str, &str)] = &[
		("e", "", "open"),
		("e.1", "e", "closed"),
		("o", "", "open"),
		("o.1", "o", "open"),
		("o.2", "o", "open"),
	];
	it.beads(Some(beads));
	let show = |more: Value| {
		let mut input = json!({"action": "show"});
		for (key, value) in more.as_object().expect("an object") {
			input[key] = value.clone();
		}
		let given = json!({"tool": "plan", "input": input});
		it.built("tool", &given)["text"]
			.as_str()
			.expect("so")
			.to_owned()
	};
	let shown = show(json!({}));
	let first = shown.lines().next().unwrap_or_default();
	assert!(first.contains("next A, U · next one of S, T"), "{shown}");
	assert!(!first.contains("in no row"), "{shown}");
	assert!(
		shown.contains("elsewhere in the tracker: 1 open"),
		"{shown}"
	);
	it.piece("one", &json!({"tickets": ["e.1"]}));
	it.merge(&it.ground.root, "one", "Bring one");
	let news = it.built_news().unwrap_or_default();
	assert!(news.contains("nothing left below: e."), "{news}");
	let whole = show(json!({"all": true}));
	assert!(whole.contains("e still open in the tracker"), "{whole}");
	let day = foreman::text::Moment::now().day();
	assert!(whole.contains(&format!("done {day}")), "{whole}");
	assert!(show(json!({})).contains("still open in the tracker: e"));
	let table = it.run(&["plan", "--markdown"]);
	assert!(
		table.contains("decision: D-AAAA, design: docs/a.md"),
		"{table}"
	);
	assert!(
		table.ends_with("\n\nOpen tickets:\n\n- S: o.1\n"),
		"{table}"
	);
	// The row that had it, and not the one that is being added.
	let said = it.call(
		"plan",
		&json!({"action": "add",
			"rows": [{"label": "N", "title": "New", "tickets": ["o.1"]}]}),
	);
	let said = said.expect_err("refused");
	assert!(said.contains("o.1 is in S already, and N"), "{said}");
}

/// Tickets of other trackers count in a row by what the ledger tells of them:
/// by any of their names, and closed for good only where somebody looked of
/// late.
#[cfg(unix)]
#[test]
fn tickets_of_other_trackers_count_too() {
	use std::os::unix::fs::PermissionsExt;
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "complete": true,
			"tickets": ["e", "jira P-1", "o/r#7"]},
		{"label": "B", "title": "Names", "after": ["A"]}]));
	it.beads(Some(&[("e", "", "closed")]));
	let folder = it.home().join(".claude/ledger-pane/bin");
	fs::create_dir_all(&folder).expect("it is made");
	let program = folder.join("ledger-pane");
	// Each as open or closed, and the day it was looked at.
	let ledger = |script: &str| {
		fs::write(&program, script).expect("it is written");
		fs::set_permissions(&program, fs::Permissions::from_mode(0o755))
			.expect("it may run");
	};
	let tells = |jira: (bool, &str), github: (bool, &str)| {
		let one = |name: &str, id: &str, (is_open, at): (bool, &str)| {
			json!({"asked": id, "name": name, "id": id, "title": "It",
				"url": format!("https://x.org/{id}"), "status": "?",
				"is_bead": false, "is_open": is_open, "seen_at": at})
		};
		let all = json!({"format": 1, "decisions": [], "named_tickets": [
			one("jira P-1", "P-1", jira), one("github o/r#7", "o/r#7", github)]});
		ledger(&format!("#!/bin/sh\ncat <<'E'\n{all}\nE\n"));
	};
	let now = jiff::Timestamp::now().to_string();
	let old = "2026-01-05T12:00:00.000Z";
	let show = || {
		let given = json!({"tool": "plan", "input": {"action": "show"}});
		it.built("tool", &given)["text"]
			.as_str()
			.expect("so")
			.to_owned()
	};
	let news = || it.built_news().unwrap_or_else(|| "null".into());
	tells((true, old), (false, &now));
	let shown = show();
	assert!(shown.contains("2 of 3 tickets closed"), "{shown}");
	assert!(shown.contains("other trackers as of 2026-01-05"), "{shown}");
	// How to have them looked at again is said of the row alone.
	assert!(!shown.contains("query_ledger"), "{shown}");
	let given = json!({"tool": "plan",
		"input": {"action": "show", "row": "A"}});
	let row = it.built("tool", &given)["text"].to_string();
	assert!(row.contains("query_ledger has the ledger look"), "{row}");
	// A piece may name one otherwise than the row does.
	it.piece("one", &json!({"tickets": ["P-1"]}));
	assert!(show().contains("now A"), "{}", show());
	it.merge(&it.ground.root, "one", "Bring one");
	let said = news();
	assert!(said.contains("1 ticket open"), "{said}");
	// Closed, but nobody looked for long: that is asked, and not decided.
	tells((false, old), (false, &now));
	assert_eq!(news(), "null");
	assert!(show().contains("done? A"), "{}", show());
	// A ledger that cannot tell of them, and one that does not answer.
	for script in [
		"#!/bin/sh\ncase \"$*\" in *--ticket*) echo 'There is no option \
		 --ticket.' >&2; exit 1;; esac\necho '{\"format\":1,\"decisions\":[]}'\n",
		"#!/bin/sh\nexit 1\n",
	] {
		ledger(script);
		assert_eq!(news(), "null");
		assert!(show().contains("not seen by foreman"), "{}", show());
	}
	tells((false, &now), (false, &now));
	assert!(show().contains("3 of 3"), "{}", show());
	let said = news();
	assert!(said.contains("A is done; B is ready"), "{said}");
}

/// Two trackers may have a ticket with the same ID: what is known of one says
/// nothing of a row that names the bare ID.
#[cfg(unix)]
#[test]
fn a_ticket_of_another_tracker_finishes_no_row() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "complete": true,
			"tickets": ["P-1"]},
		{"label": "B", "title": "Names", "after": ["A"]},
		{"label": "C", "title": "Theirs", "tickets": ["jira P-1"]}]));
	// The ledger tells nothing of a name that two go by.
	it.ledger(&[("jira P-1", "jira P-1", "P-1", false)]);
	it.piece("one", &json!({"rows": ["A"]}));
	it.merge(&it.ground.root, "one", "Bring one");
	let said = it.built_news().unwrap_or_default();
	assert!(said.contains("cannot see how P-1 is"), "{said}");
	assert!(it.shown().contains("P-1 not seen"), "{}", it.shown());
}

/// A piece that names a row's ticket otherwise is not known to be of it while
/// the ledger fails: the row must not be offered then.
#[cfg(unix)]
#[test]
fn a_row_is_not_ready_while_the_ledger_fails() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "tickets": ["jira P-1"]},
		{"label": "B", "title": "Names"}]));
	it.piece("one", &json!({"tickets": ["P-1"]}));
	it.ledger(&[
		("P-1", "jira P-1", "P-1", true),
		("jira P-1", "jira P-1", "P-1", true),
	]);
	assert!(it.shown().contains("W-01 open"), "{}", it.shown());
	it.puts("ledger-pane", "#!/bin/sh\nexit 1\n");
	let shown = it.shown();
	assert!(shown.contains("not known A"), "{shown}");
	assert!(shown.contains("next B"), "{shown}");
}

/// There is a limit to how many tickets are asked for: a row's own come before
/// those of what landed long ago.
#[cfg(unix)]
#[test]
fn a_rows_own_ticket_is_asked_for_first() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "tickets": ["jira Z-1"]}]));
	it.piece("one", &json!({"rows": ["A"]}));
	for number in 10..220 {
		it.sql(&format!(
			"INSERT INTO pieces (project, number, session, name, kind, branch,
				base, rank, created_at, landed_at, landed_commit)
			 SELECT project, {number}, session, 'old', kind, 'b{number}', base,
				{number}, 1, 2, base FROM pieces WHERE number = 1;
			 INSERT INTO piece_refs (project, piece, what, value)
			 SELECT project, {number}, 'ticket', 'jira A-{number}'
				FROM pieces WHERE number = 1;"
		));
	}
	let asked = it.home().join("asked");
	it.puts(
		"ledger-pane",
		"#!/bin/sh\necho \"$@\" > \"$HOME/asked\"\n\
		 echo '{\"format\":1,\"decisions\":[],\"named_tickets\":[]}'\n",
	);
	it.shown();
	let asked = fs::read_to_string(asked).expect("it was asked");
	assert!(asked.contains("jira Z-1"), "{asked}");
	assert!(!asked.contains("jira A-10 "), "the limit holds: {asked}");
}

/// Quick checks of a piece are not missed where its wave's checks passed, and
/// its page shows those once all of it landed too.
#[cfg(unix)]
#[test]
fn what_its_wave_passed_a_piece_did_not_land_without() {
	for steps in [vec!["full"], vec!["quick", "full"]] {
		let it = Planned::new(&json!([{"label": "A", "title": "S"}]));
		let wave = it.ground.worktree("wv");
		it.call(
			"piece",
			&json!({"action": "start_wave", "name": "auth", "branch": "wv",
				"worktree": wave}),
		)
		.expect("it begins");
		it.piece(
			"one",
			&json!({"rows": ["A"], "wave": "auth",
				"leave_out": {"review": "small"}}),
		);
		it.merge(&wave, "one", "Into the wave");
		for step in steps {
			let ran = std::process::Command::new(env!("CARGO_BIN_EXE_foreman"))
				.env_remove("FOREMAN_JOB")
				.args(["run", "--wave", "auth", "--as", step, "--", "true"])
				.current_dir(&wave)
				.env("HOME", it.home())
				.output()
				.expect("it runs");
			assert!(ran.status.success(), "{ran:?}");
		}
		it.merge(&it.ground.root, "wv", "Bring the wave");
		let news = [it.news(), it.news(), it.news()].concat();
		assert!(!news.contains("Landed:"), "{news}");
		let page = it.call("state", &json!({"piece": "W-01"})).expect("so");
		assert!(page.contains("full checks: passed"), "{page}");
	}
}

/// A landing is judged once, and so only when the reviews can be read.
#[cfg(unix)]
#[test]
fn a_review_that_could_not_be_read_is_not_missing() {
	for has_review in [true, false] {
		let it = Planned::new(&json!([{"label": "A", "title": "S"}]));
		let left = json!({"quick": "x", "full": "x"});
		let tree = it.piece("one", &json!({"rows": ["A"], "leave_out": left}));
		let of = |at: &std::path::Path, what| git(at, &["rev-parse", what]);
		let review = json!({"id": "r1", "worktree": tree, "branch": "one",
			"tree": of(&tree, "HEAD^{tree}"), "base": of(&it.ground.root, "HEAD"),
			"paths": [], "since": null, "pair": null, "state": "complete",
			"conclusion": "ready", "findings": {"open": 0, "fixed": 0,
				"deferred": 0, "invalid": 0},
			"model": null, "cost_usd": null, "began_at": 5});
		let all = if has_review { vec![review] } else { vec![] };
		let all = json!({"format": 1, "reviews": all});
		it.puts("adversarial-review", "#!/bin/sh\nexit 1\n");
		it.merge(&it.ground.root, "one", "Bring one");
		let news = [it.news(), it.news()].concat();
		assert!(!news.contains("Landed:"), "{news}");
		it.puts(
			"adversarial-review",
			&format!("#!/bin/sh\ncat <<'E'\n{all}\nE\n"),
		);
		let news = [it.news(), it.news()].concat();
		let is_asked = news.contains("Landed: W-01 with no review");
		assert_eq!(is_asked, !has_review, "{news}");
		// It is kept with the piece, whatever becomes of its folder.
		it.puts("adversarial-review", "#!/bin/sh\nexit 1\n");
		let page = it.call("state", &json!({"piece": "W-01"})).expect("so");
		assert_eq!(page.contains("r1 complete"), has_review, "{page}");
	}
}

/// The state page names the open tickets that no row has, where they are few.
#[cfg(unix)]
#[test]
fn a_few_tickets_in_no_row_are_named() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "tickets": ["e.1"]}]));
	let page = |count: usize| {
		let ids: Vec<String> = (1..=count).map(|n| format!("e.{n}")).collect();
		let mut all = vec![("e", "", "open")];
		all.extend(ids.iter().map(|id| (id.as_str(), "e", "open")));
		it.beads(Some(&all));
		let said = it.built("tool", &json!({"tool": "state", "input": {}}));
		said["text"].as_str().unwrap_or_default().to_owned()
	};
	let few = page(3);
	assert!(few.contains("2 open tickets in no row: e.2, e.3"), "{few}");
	let many = page(9);
	assert!(
		many.contains("8 open tickets in no row (plan, action"),
		"{many}"
	);
}

/// The person's questions for the agent wait for a pause in its work: what
/// landed is one, and brings them along, once.
#[test]
fn a_landing_brings_the_persons_questions_along() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "complete": true},
		{"label": "B", "title": "Names", "complete": true}]));
	let home = it.ground.folder.join("home");
	let of = it.ground.project();
	let project = ledger_pane::project::project_of(&of).expect("a project");
	let path = foreman::link::ledger::database(&home);
	let ask = |words: &str| {
		let ledger = ledger_pane::store::Ledger::open(&path);
		let mut ledger = ledger.expect("the ledger opens");
		ledger
			.put_question(&project, None, words, false)
			.expect("it is written")
	};
	let first = ask("Why two copies of the reader?");
	it.piece("one", &json!({"rows": ["A"]}));
	assert!(!it.news().contains(&first), "nothing has landed");
	let page = it.ask_as("one", "tool", &json!({"tool": "state", "input": {}}));
	let page = page.expect("it is shown").to_string();
	assert!(
		page.contains(
			"1 question of the person's waits in the ledger for the session \
			 that they use"
		),
		"{page}"
	);
	// A worker reads the same page, and none is its own to answer.
	assert!(!page.contains("for you in the ledger"), "{page}");
	assert!(page.contains(&first), "{page}");
	it.merge(&it.ground.root, "one", "Bring one");
	let news = it.news();
	assert!(news.contains("A is done"), "{news}");
	assert_eq!(news.matches(&first).count(), 1, "{news}");
	assert!(news.contains("Why two copies"), "{news}");
	assert!(!it.news().contains(&first));
	// With the link off they are left to the ledger's own plugin.
	let settings = home.join(".claude/foreman.toml");
	fs::write(settings, "[links]\nledger = false\n").expect("it is written");
	let second = ask("And who reads it?");
	it.piece("two", &json!({"rows": ["B"]}));
	it.merge(&it.ground.root, "two", "Bring two");
	let news = it.news();
	assert!(
		news.contains("B is done") && !news.contains(&second),
		"{news}"
	);
}

/// The ledger's questions show the row of the plan that has their bead, by an
/// epic too, as long as it has: it comes, changes and goes with the plan.
#[cfg(unix)]
#[test]
fn a_question_shows_the_row_that_has_its_bead() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "tickets": ["e"]},
		{"title": "Names", "tickets": ["n"]}]));
	it.beads(Some(&[
		("e", "", "open"),
		("e.1", "e", "open"),
		("n", "", "open"),
		("z", "", "open"),
	]));
	let of = it.ground.project();
	let project = ledger_pane::project::project_of(&of).expect("a project");
	let path = foreman::link::ledger::database(&it.home());
	let open =
		|| ledger_pane::store::Ledger::open(&path).expect("the ledger opens");
	for bead in ["e.1", "n", "z"] {
		let mut ledger = open();
		let id = ledger.put_question(&project, None, bead, false);
		let id = id.expect("it is written");
		let is_given = ledger.give_question_bead(&project.root, &id, bead);
		assert!(is_given.expect("it is written"));
	}
	let rows = || {
		let mut ledger = open();
		let all = ledger.contents(&project.root).expect("it reads").questions;
		let mut all: Vec<(String, Option<String>)> = all
			.into_iter()
			.map(|one| (one.bead.expect("it has one"), one.plan_row))
			.collect();
		all.sort();
		all.into_iter().map(|(_, row)| row).collect::<Vec<_>>()
	};
	let plan = |input: Value| {
		it.built("tool", &json!({"tool": "plan", "input": input}));
	};
	assert_eq!(rows(), [None, None, None]);
	plan(json!({"action": "show"}));
	let of = |name: &str| Some(name.to_owned());
	assert_eq!(rows(), [of("P-1 A"), of("P-1.2"), None]);
	plan(json!({"action": "change", "rows": [{"row": "A", "label": "S"}]}));
	assert_eq!(rows()[0], of("P-1 S"));
	// While bd tells nothing, what is there stays.
	it.beads(None);
	plan(json!({"action": "show"}));
	assert_eq!(rows(), [of("P-1 S"), of("P-1.2"), None]);
	it.beads(Some(&[("e", "", "open"), ("e.1", "e", "open")]));
	plan(json!({"action": "drop", "row": "S", "why": "not now"}));
	assert_eq!(rows(), [None, of("P-1.2"), None]);
}

/// Rows that the session said it began and built: the last begun is what it is
/// at, and one that is built says so until all of it landed.
#[test]
fn a_built_row_is_told_from_one_that_is_worked_on() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage"},
		{"label": "B", "title": "Names"},
		{"label": "C", "title": "Search"},
		{"label": "G", "title": "Group"},
		{"label": "P", "title": "Part", "group": "G"},
	]));
	let refused = |input: Value| it.call("plan", &input).unwrap_err();
	let tree = it.piece("side", &json!({"rows": ["A", "B"]}));
	assert_eq!(
		it.plan(&json!({"action": "begin", "several": ["A", "B"]})),
		"A is begun, B is begun"
	);
	assert!(it.row("Storage").contains("in progress"));
	it.plan(&json!({"action": "built", "several": ["A", "B"]}));
	it.plan(&json!({"action": "begin", "row": "C"}));
	assert!(it.row("Storage").contains("built, not landed · W-01 open"));
	let page = it.call("state", &json!({})).expect("it is told");
	assert!(page.contains("0 of 4 done, 2 built · now C"), "{page}");
	assert!(page.contains("now      C Search"), "{page}");

	// What is said of several is said of all or of none.
	let why = refused(json!({"action": "built", "several": ["C", "G"]}));
	assert!(why.contains("name the part"), "{why}");
	assert!(it.row("Search").contains("in progress"));
	let why = refused(json!({"action": "drop", "several": ["C"], "why": "x"}));
	assert!(why.contains("one row at a time"), "{why}");
	it.plan(&json!({"action": "hold", "row": "C", "why": "later"}));
	assert!(it.row("Search").contains("held"));
	let why = refused(json!({"action": "begin", "row": "C"}));
	assert!(why.contains("free it first"), "{why}");

	// Work on it goes on after all.
	it.plan(&json!({"action": "begin", "row": "B"}));
	assert!(it.row("Names").contains("in progress"));
	it.plan(&json!({"action": "built", "row": "B"}));

	// A copy keeps it.
	let kept = it.run(&["plan", "--export"]);
	assert!(kept.contains("built_at"), "{kept}");

	it.merge(&it.ground.root, "side", "Merge side");
	it.news();
	let row = it.row("Storage");
	assert!(row.contains("all of it landed: done?"), "{row}");
	assert!(!row.contains("built"), "{row}");
	it.plan(&json!({"action": "done", "several": ["A", "B"]}));
	assert!(it.row("Names").contains("done"));
	drop(tree);
}

/// Where the session said nothing, a ticket in progress says what it is at.
#[cfg(unix)]
#[test]
fn a_ticket_in_progress_says_what_is_worked_on() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "tickets": ["t-1"]},
		{"label": "B", "title": "Names", "tickets": ["t-2"]},
	]));
	it.beads(Some(&[("t-1", "", "open"), ("t-2", "", "in_progress")]));
	let page = it.built("tool", &json!({"tool": "state", "input": {}}));
	let page = page["text"].as_str().expect("it is text");
	assert!(page.contains("now      B Names"), "{page}");
	assert!(page.contains("now B · next A"), "{page}");
}

/// A ledger with decisions that the person answered with yes, by their IDs, and
/// one that Claude settled for them, `D-5555`.
#[cfg(unix)]
fn answered(it: &Planned, ids: &[&str]) {
	let all: Vec<_> = ids
		.iter()
		.map(|&id| (id, "Do these go into 1.0: Index?", "Yes, go"))
		.collect();
	decided(it, &all);
}

/// The same, each with its question and its answer.
#[cfg(unix)]
fn decided(it: &Planned, decisions: &[(&str, &str, &str)]) {
	let now = jiff::Timestamp::now().to_string();
	let decision = |id: &str, title: &str, answer: Value| {
		json!({"id": id, "title": title, "options": [],
			"raised_at": now,
			"raised_by_session": "one", "answer": answer,
			"settled": {"at": now, "outcome": "resolved", "words": "Yes"}})
	};
	let mut all: Vec<Value> = decisions
		.iter()
		.map(|(id, title, words)| {
			let answer = json!({"words": words, "at": now, "by": "ledger"});
			decision(id, title, answer)
		})
		.collect();
	all.push(decision("D-5555", "What goes into 1.0?", Value::Null));
	let all = json!({"format": 1, "decisions": all, "named_tickets": []});
	it.puts("ledger-pane", &format!("#!/bin/sh\ncat <<'E'\n{all}\nE\n"));
}

/// Once its list is closed, a release is what the person said it is: whatever a
/// session does to its rows, it needs their word for it.
#[cfg(unix)]
#[test]
fn a_closed_list_is_changed_only_with_the_persons_word() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Refunds", "target": "1.0"},
		{"label": "B", "title": "Search", "target": "1.0", "after": ["C"]},
		{"label": "C", "title": "Index"},
		{"label": "D", "title": "Later", "target": "1.1"}]));
	answered(&it, &["D-7KQ2", "D-8888"]);
	let release = |more: Value| {
		let mut input = json!({"action": "release", "target": "1.0"});
		for (key, value) in more.as_object().expect("an object") {
			input[key] = value.clone();
		}
		it.call("plan", &input)
	};
	let shown = release(json!({})).expect("it is shown");
	assert!(shown.contains("1.0 · list open · 0 of 2 built"), "{shown}");
	assert!(
		shown.contains(
			"needed, and not in it: C Index, in no release, ready; B comes \
			 after it"
		),
		"{shown}"
	);
	assert!(!shown.contains("Later"), "{shown}");
	assert!(shown.contains("no file says it"), "{shown}");
	// Nobody begins what the person did not see.
	let no = release(json!({"step": "begin"})).expect_err("it is open");
	assert!(no.contains("ask once"), "{no}");
	let no = release(json!({"step": "close"})).expect_err("nobody said so");
	assert!(no.contains("the decision by which"), "{no}");
	for id in ["D-0000", "D-5555"] {
		release(json!({"step": "close", "decision": id}))
			.expect_err("the person did not say so");
	}
	let said = release(json!({"step": "close", "decision": "D-7KQ2"}));
	let said = said.expect("they did");
	assert!(
		said.contains("list closed by the person with D-7KQ2"),
		"{said}"
	);
	// In and out, by a change, by a new row, and by another name.
	let change = |row: Value| {
		it.call("plan", &json!({"action": "change", "rows": [row]}))
	};
	for row in [
		json!({"row": "C", "target": "1.0"}),
		json!({"row": "A", "target": ""}),
		json!({"row": "A", "target": "1.1"}),
	] {
		let no = change(row).expect_err("it is closed");
		assert!(no.contains("the list of 1.0 is closed"), "{no}");
	}
	let new = json!({"title": "New", "target": "1.0"});
	it.call("plan", &json!({"action": "add", "rows": [new]}))
		.expect_err("it is closed");
	assert_eq!(it.row("New"), "");
	// What stays in it is worked on as ever, and other releases are free.
	change(json!({"row": "A", "note": "soon", "target": "1.0"})).expect("so");
	change(json!({"row": "C", "target": "1.1"})).expect("that one is open");
	// Asked once it was closed.
	answered(&it, &["D-7KQ2", "D-8888"]);
	let yes = json!({"action": "change", "decision": "D-8888",
		"rows": [{"row": "C", "target": "1.0"}]});
	it.call("plan", &yes).expect("the person said yes");
	// It is kept by what the list changed.
	let shown = it.call("plan", &json!({"action": "show", "row": "C"}));
	let shown = shown.expect("it is shown");
	assert!(shown.contains("D-8888: Yes, go"), "{shown}");
	let shown = release(json!({})).expect("it is shown");
	assert!(shown.contains("0 of 3 built"), "{shown}");
	assert!(!shown.contains("not in it: "), "{shown}");
}

/// Only a yes to a question about that list changes it, and none of a time before
/// it was closed as it is.
#[cfg(unix)]
#[test]
fn a_closed_list_takes_no_other_answer() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Refunds", "target": "1.0"},
		{"label": "C", "title": "Index"}]));
	let old = ("D-1111", "Does Index go into 1.0?", "Yes");
	let closing = ("D-7KQ2", "Close the list of 1.0?", "Yes, as it is");
	decided(&it, &[old, closing]);
	let step = |step: &str, decision: &str| {
		it.call(
			"plan",
			&json!({"action": "release", "target": "1.0", "step": step,
				"decision": decision}),
		)
	};
	step("close", "D-7KQ2").expect("they said so");
	std::thread::sleep(std::time::Duration::from_millis(5));
	let mut all = vec![
		("D-2222", "Does Index go into 1.0?", "No, leave it out"),
		("D-3333", "Which color has the button?", "Yes, blue"),
		("D-6666", "Does Index go into 1.0?", "Leave it for 1.1"),
		("D-9999", "Does Search go into 1.0?", "Yes"),
		("D-4444", "Does Index go into 11.0?", "Yes"),
	];
	decided(&it, &all);
	let puts = |decision: &str| {
		it.call(
			"plan",
			&json!({"action": "change", "decision": decision,
				"rows": [{"row": "C", "target": "1.0"}]}),
		)
	};
	for (id, why) in [
		("D-2222", "answered with"),
		("D-3333", "does not name 1.0"),
		("D-4444", "does not name 1.0"),
	] {
		let no = puts(id).expect_err("that is no yes to it");
		assert!(no.contains(why), "{id}: {no}");
		step("open", id).expect_err("nor does it open the list");
	}
	let no = puts("D-6666").expect_err("that is no yes to it");
	assert!(no.contains("does not begin with yes"), "{no}");
	let no = puts("D-9999").expect_err("that is of another row");
	assert!(no.contains("does not name"), "{no}");
	// These were answered before.
	it.call(
		"plan",
		&json!({"action": "change", "rows": [{"row": "C", "note": "x"}]}),
	)
	.expect("that changes no list");
	all = vec![("D-7KQ2", "Close the list of 1.0?", "Yes, as it is")];
	decided(&it, &all);
	let no = puts("D-7KQ2").expect_err("it closed the list");
	assert!(no.contains("the list was closed with it"), "{no}");
	step("open", "D-7KQ2").expect_err("only the person opens it");
	decided(&it, &[("D-1212", "Does Index go into v1.0?", "Yes")]);
	puts("D-1212").expect("that is a yes");
}

/// What the person picked counts, and not what else they could have picked; and
/// they close a list as they saw it.
#[cfg(unix)]
#[test]
fn a_yes_is_of_what_was_picked_and_seen() {
	let it = Planned::new(&json!([
		{"label": "A1", "title": "Refunds", "target": "1.0"},
		{"label": "C1", "title": "Index"},
		{"label": "S1", "title": "Search"}]));
	let close = json!({"action": "release", "target": "1.0", "step": "close",
		"decision": "D-7KQ2"});
	let put = |row: &str, decision: Option<&str>| {
		let mut input = json!({"action": "change",
			"rows": [{"row": row, "target": "1.0"}]});
		if let Some(id) = decision {
			input["decision"] = id.into();
		}
		it.call("plan", &input)
	};
	std::thread::sleep(std::time::Duration::from_millis(5));
	answered(&it, &["D-7KQ2"]);
	std::thread::sleep(std::time::Duration::from_millis(5));
	put("C1", None).expect("the list is open");
	let no = it.call("plan", &close).expect_err("they did not see that");
	assert!(no.contains("ask anew"), "{no}");
	std::thread::sleep(std::time::Duration::from_millis(5));
	answered(&it, &["D-7KQ2"]);
	it.call("plan", &close).expect("they said so");
	std::thread::sleep(std::time::Duration::from_millis(5));
	decided(
		&it,
		&[("D-1212", "Out of 1.0: Index or Refunds?", "Yes, Index")],
	);
	let out = |row: &str| {
		it.call(
			"plan",
			&json!({"action": "change", "decision": "D-1212",
				"rows": [{"row": row, "target": ""}]}),
		)
	};
	let no = out("A1").expect_err("they picked the other");
	assert!(no.contains("does not name"), "{no}");
	out("C1").expect("that is what they picked");
	put("S1", None).expect_err("it is closed");
}

/// A part of what is in a closed list is in it too.
#[cfg(unix)]
#[test]
fn nothing_goes_into_a_closed_list_as_a_part() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Refunds", "target": "1.0"},
		{"label": "C", "title": "Index"}]));
	answered(&it, &["D-7KQ2"]);
	it.call(
		"plan",
		&json!({"action": "release", "target": "1.0", "step": "close",
			"decision": "D-7KQ2"}),
	)
	.expect("they said so");
	for input in [
		json!({"action": "add",
			"rows": [{"title": "Whole new feature", "group": "A"}]}),
		json!({"action": "change", "rows": [{"row": "C", "group": "A"}]}),
	] {
		let no = it.call("plan", &input).expect_err("it is closed");
		assert!(no.contains("the list of 1.0 is closed"), "{no}");
	}
}

/// From its beginning until it is out: what is next, what was mended on the
/// way, and what stands on the state page meanwhile.
#[cfg(unix)]
#[test]
fn a_release_is_built_and_goes_out() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Refunds", "target": "1.0"},
		{"label": "B", "title": "Search", "target": "1.0"},
		{"label": "D", "title": "Later", "target": "1.1"}]));
	answered(&it, &["D-7KQ2"]);
	let settings = it.ground.root.join(".claude");
	fs::create_dir_all(&settings).expect("it is made");
	let file = settings.join("foreman.toml");
	fs::write(&file, "[release]\nhow = \"docs/release.md\"\n").expect("so");
	let page = || {
		let page = it.call("state", &json!({})).expect("it is made");
		page.lines()
			.find(|line| line.starts_with("release"))
			.map(str::to_owned)
	};
	let release = |more: Value| {
		let mut input = json!({"action": "release", "target": "1.0"});
		for (key, value) in more.as_object().expect("an object") {
			input[key] = value.clone();
		}
		it.call("plan", &input)
	};
	assert_eq!(page(), None);
	release(json!({"step": "close", "decision": "D-7KQ2"})).expect("so");
	let said = release(json!({"step": "begin"})).expect("it is closed");
	assert!(said.contains("which is not there"), "{said}");
	fs::create_dir_all(it.ground.root.join("docs")).expect("it is made");
	fs::write(it.ground.root.join("docs/release.md"), "Tag it.").expect("so");
	let said = release(json!({})).expect("it is shown");
	assert!(said.contains("docs/release.md. Read it first"), "{said}");
	assert!(said.contains("next: build what is left"), "{said}");
	let line = page().expect("it is under way");
	assert!(line.contains("1.0 under way, list closed"), "{line}");
	assert!(line.contains("0 of 2 built · 2 to do"), "{line}");
	release(json!({"mended": "The total of an empty cart"})).expect("so");
	let no = release(json!({"step": "out"})).expect_err("nothing is built");
	assert!(no.contains("A, B"), "{no}");
	it.plan(&json!({"action": "built", "several": ["A", "B"]}));
	let said = release(json!({})).expect("it is shown");
	assert!(
		said.contains("also mended: The total of an empty"),
		"{said}"
	);
	assert!(said.contains("next: all of it is built"), "{said}");
	// It is kept with the plan, whoever takes it along.
	let before = it.run(&["plan", "--export"]);
	fs::write(it.ground.root.join("p.json"), &before).expect("it is written");
	it.plan(&json!({"action": "close"}));
	it.plan(&json!({"action": "import", "file": "p.json"}));
	assert_eq!(it.run(&["plan", "--export"]), before);
	release(json!({"step": "out"})).expect("all is built");
	assert_eq!(page(), None);
	let no = it.call(
		"plan",
		&json!({"action": "change",
			"rows": [{"row": "D", "target": "1.0"}]}),
	);
	no.expect_err("what is out stays as it was");
}

/// The session that builds a release hears what the person changed of it, once;
/// of others it learns when it looks.
#[cfg(unix)]
#[test]
fn what_the_person_changes_of_a_release_is_told() {
	use foreman::{
		plan::{self, PlanId},
		release::{self, List},
		text::Moment,
	};
	let it = Planned::new(&json!([
		{"label": "A", "title": "Refunds", "target": "1.0"},
		{"label": "B", "title": "Search"},
		{"label": "D", "title": "Later"}]));
	let project = it.ground.project();
	let by_person = |act: &dyn Fn(&rusqlite::Connection, &plan::Plan)| {
		let mut store = it.ground.store();
		let write = store.write().expect("it writes");
		let plan = plan::load(&write, &project, PlanId(1)).expect("it reads");
		act(&write, &plan.expect("it is there"));
		write.commit().expect("it is kept");
	};
	let puts = |row: u32, name: Option<&'static str>| {
		by_person(&|write, plan| {
			let whose = (&*project, plan);
			release::put(write, whose, row, name, Moment::now()).expect("so");
		});
	};
	by_person(&|write, plan| {
		let (whose, how) = ((&*project, plan), (List::Closed, None));
		release::set_list(write, whose, "1.0", how, Moment::now()).expect("so");
	});
	puts(3, Some("2.0"));
	assert!(!it.news().contains("release"), "{}", it.news());
	it.plan(&json!({"action": "release", "target": "1.0", "step": "begin"}));
	puts(2, Some("1.0"));
	puts(1, None);
	puts(3, None);
	let news = it.news();
	assert!(news.contains("1.0 with B; 1.0 without A"), "{news}");
	assert!(!news.contains('D'), "{news}");
	assert!(!it.news().contains("release"), "{}", it.news());
}

/// A question may name a ticket that is on no row, and the tracker knows it.
/// What may still be open keeps the mark away, also an epic that the work seems
/// to be no part of: that the words do not tell.
#[cfg(unix)]
#[test]
fn an_approval_is_marked_though_it_names_a_closed_ticket_of_no_row() {
	let it = Planned::new(&json!([
		{"label": "W0", "title": "Fixtures", "tickets": ["u-1.1"]},
		{"label": "W1", "title": "Stack", "tickets": ["e-9.1"]},
	]));
	let beads = |last: &str| {
		it.beads(Some(&[
			("u-1", "", "open"),
			("u-1.1", "u-1", "closed"),
			("u-1.2", "u-1", last),
			("u-1.2.1", "u-1.2", last),
			("e-9", "", last),
			("e-9.1", "e-9", last),
			("x-3", "", last),
		]));
	};
	beads("open");
	// Its ticket is the epic above the one that is asked for.
	it.piece("one", &json!({"tickets": ["u-1"], "waits_for": ["D-1"]}));
	// One that waits has its ticket elsewhere, and one has none.
	it.piece("two", &json!({"tickets": ["u-1.1"], "waits_for": ["D-2"]}));
	it.piece("three", &json!({"rows": ["W1"], "waits_for": ["D-2"]}));
	it.piece("four", &json!({"tickets": ["u-1.1"], "waits_for": ["D-3"]}));
	let project = it.ground.project();
	for (id, question) in [
		("D-1", "Build u-1.2 as designed?"),
		("D-2", "Build e-9 and mend u-1.1?"),
		("D-3", "Start u-1.1 (outside e-9)?"),
		("D-4", "Mend u-1.1 and x-3?"),
		("D-5", "Mend u-1.1 and x-4?"),
	] {
		it.sql(&format!(
			"INSERT INTO approvals (project, decision, session, question,
				answer, given_at, marked_at)
			 VALUES ('{project}', '{id}', 'one', '{question}', 'Yes', 1, 1)"
		));
	}
	let marked = || -> Vec<&str> {
		let given = json!({"tool": "state", "input": {}});
		let page = it.built("tool", &given);
		let page = page["text"].as_str().expect("it is text");
		let is_marked = |id: &&str| {
			let line = page.lines().find(|it| it.contains(&format!(": {id} ")));
			line.expect("it stands").contains("only the person can say")
		};
		["D-1", "D-2", "D-3", "D-4", "D-5"]
			.into_iter()
			.filter(is_marked)
			.collect()
	};
	for piece in ["W-01", "W-02", "W-03", "W-04"] {
		let input =
			json!({"action": "drop", "piece": piece, "why": "not needed"});
		it.built("tool", &json!({"tool": "piece", "input": input}));
	}
	for row in ["W0", "W1"] {
		let input = json!({"action": "drop", "row": row, "why": "not needed"});
		it.built("tool", &json!({"tool": "plan", "input": input}));
	}
	assert_eq!(marked(), [""; 0]);
	beads("closed");
	assert_eq!(marked(), ["D-1", "D-2", "D-3", "D-4"]);
	// Without the tracker nobody knows.
	it.beads(None);
	assert_eq!(marked(), [""; 0]);
}

/// What a session reads after a turn holds at that moment: the plan is looked
/// at during the turn, and told of later, in words of then.
#[cfg(unix)]
#[test]
fn news_of_the_plan_is_worded_when_it_is_told() {
	let rows = json!([
		{"label": "A", "title": "Storage"},
		{"label": "B", "title": "Names", "after": ["A"]},
	]);
	let looks = |it: &Planned| {
		it.sql("UPDATE plans SET looked_at = 0, tried_at = 0");
		it.built("landed", &json!({"gives": false}))
	};
	let words = |it: &Planned| {
		let said = it.built("landed", &json!({"gives": true}));
		(said["plan"].clone(), said["waits"] == true)
	};
	let landed = |rows: &Value| {
		let it = Planned::new(rows);
		it.piece("one", &json!({"rows": ["A"]}));
		it.merge(&it.ground.root, "one", "Bring one");
		let said = looks(&it);
		assert_eq!(said["waits"], true, "{said}");
		assert!(said["news"].is_null() && said["plan"].is_null(), "{said}");
		it
	};

	// The session said itself that the row is done.
	let it = landed(&rows);
	it.plan(&json!({"action": "done", "row": "A"}));
	assert_eq!(words(&it), (Value::Null, false));
	assert_eq!(looks(&it)["waits"], false, "nothing is left of it");

	// Until the session has it, it is told each time, and then never again.
	let it = landed(&rows);
	let (first, _) = words(&it);
	let text = first["text"].as_str().expect("it is told");
	assert_eq!(
		text,
		"W-01 landed. In the plan P-1: A: all of it landed, no ticket open: \
		 done? Say so with action done, or leave it if more is to come."
	);
	assert_eq!(words(&it).0, first);
	// Something landed since it was worded, which this does not confirm.
	it.piece("two", &json!({}));
	it.merge(&it.ground.root, "two", "Bring two");
	looks(&it);
	let told = json!({"ids": [], "plan": first["told"]});
	it.ask("told", &told).expect("it is noted");
	let (second, _) = words(&it);
	let text = second["text"].as_str().expect("it is told");
	assert_eq!(
		text,
		"W-02 landed. In the plan P-1: nothing changes in a row."
	);
	let told = json!({"ids": [], "plan": second["told"]});
	it.ask("told", &told).expect("it is noted");
	assert_eq!(words(&it), (Value::Null, false));

	// Done by itself during the turn: the plan shows it, and it is told. What
	// was begun since is ready no more.
	let mut whole = rows.clone();
	whole[0]["complete"] = json!(true);
	let it = landed(&whole);
	assert!(it.row("Storage").contains("done"), "{}", it.show());
	let said = words(&it).0["text"].to_string();
	assert!(said.contains("A is done; B is ready"), "{said}");
	it.plan(&json!({"action": "begin", "row": "B"}));
	let said = words(&it).0["text"].to_string();
	assert!(said.contains("W-01 landed"), "{said}");
	assert!(said.contains("A is done.\""), "{said}");
	// Taken up again, it is not done.
	it.plan(&json!({"action": "free", "row": "A"}));
	it.plan(&json!({"action": "hold", "row": "A", "why": "more"}));
	let said = words(&it).0["text"].to_string();
	assert!(!said.contains("A is done"), "{said}");
	assert!(said.contains("A: no ticket open") || said.contains("A: all"));

	// What was taken out of the main branch did not land.
	let it = landed(&rows);
	git(&it.ground.root, &["reset", "-q", "--hard", "HEAD~1"]);
	looks(&it);
	let said = words(&it).0["text"].to_string();
	assert!(said.contains("no longer has W-01 (row A)"), "{said}");
	assert!(!said.contains("landed."), "{said}");
	// Back before the session heard of either: then it did land.
	it.merge(&it.ground.root, "one", "Bring one again");
	looks(&it);
	let said = words(&it).0["text"].to_string();
	assert!(said.contains("W-01 landed."), "{said}");
	assert!(!said.contains("no longer has"), "{said}");
}

/// The tickets of a row are those of the moment in which the session is told of
/// it. Where nobody can tell of them, nothing is said and nothing forgotten.
#[cfg(unix)]
#[test]
fn news_of_the_plan_has_the_tickets_of_then() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "tickets": ["e"]}]));
	let all = |one: &'static str, two: &'static str| {
		it.beads(Some(&[
			("e", "", "open"),
			("e.1", "e", one),
			("e.2", "e", two),
		]));
	};
	all("open", "open");
	it.piece("one", &json!({"rows": ["A"]}));
	it.merge(&it.ground.root, "one", "Bring one");
	let looks = |gives: bool| {
		it.sql("UPDATE plans SET looked_at = 0, tried_at = 0");
		it.built("landed", &json!({"gives": gives}))
	};
	assert_eq!(looks(false)["waits"], true);
	all("closed", "open");
	let said = looks(true)["plan"]["text"].to_string();
	assert!(said.contains("1 ticket open"), "{said}");
	it.beads(None);
	let said = looks(true);
	assert!(said["plan"].is_null(), "{said}");
	assert_eq!(said["waits"], true, "{said}");
	all("closed", "closed");
	let said = looks(true);
	assert!(said["plan"].to_string().contains("no ticket open"));
	assert_eq!(said["waits"], false, "{said}");
}

/// A look during a turn takes nothing that is told only once: what the person
/// changed of a release, and what they asked.
#[test]
fn a_look_that_gives_nothing_takes_nothing() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "complete": true}]));
	let home = it.home();
	let of = it.ground.project();
	let project = ledger_pane::project::project_of(&of).expect("a project");
	let path = foreman::link::ledger::database(&home);
	let mut ledger =
		ledger_pane::store::Ledger::open(&path).expect("the ledger opens");
	let asked = ledger
		.put_question(&project, None, "Why two readers?", false)
		.expect("it is written");
	let looks =
		|gives: bool| it.ask("landed", &json!({"gives": gives})).expect("so");
	assert_eq!(looks(false)["waits"], false);
	it.sql(
		"INSERT INTO plan_releases (project, plan, name, made_at, news)
			SELECT project, number, '1.0', 0, '1.0 with A' FROM plans",
	);
	assert_eq!(looks(false)["waits"], true, "the release alone");
	it.piece("one", &json!({"rows": ["A"]}));
	it.merge(&it.ground.root, "one", "Bring one");
	for _ in 0..2 {
		it.sql("UPDATE plans SET looked_at = 0, tried_at = 0");
		assert_eq!(looks(false)["waits"], true);
	}
	let said = looks(true);
	let news = said["news"].as_str().expect("it is told");
	assert!(news.contains("1.0 with A"), "{news}");
	assert!(news.contains(&asked), "{news}");
	assert!(said["plan"]["text"].to_string().contains("A is done"));
	assert!(looks(true)["news"].is_null(), "these are told once");
}

/// Of a piece that is of several rows only those are named that are open yet;
/// and one is not taken for settled by the session where its group was over by a
/// part that was done by itself.
#[test]
fn a_landing_names_the_rows_that_are_still_open() {
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage"},
		{"label": "B", "title": "Names"},
		{"label": "G", "title": "Modules"},
		{"label": "G1", "title": "Scope", "group": "G", "complete": true},
	]));
	let text = |gives: bool| {
		it.sql("UPDATE plans SET looked_at = 0, tried_at = 0");
		let said = it.ask("landed", &json!({"gives": gives}));
		said.expect("it is answered")["plan"]["text"].to_string()
	};
	it.piece("one", &json!({"rows": ["A", "B"]}));
	it.merge(&it.ground.root, "one", "Bring one");
	text(false);
	it.plan(&json!({"action": "done", "row": "A"}));
	let said = text(true);
	assert!(said.contains("P-1: B: all of it landed"), "{said}");
	it.plan(&json!({"action": "done", "row": "B"}));
	assert_eq!(text(true), "null");
	it.piece("two", &json!({"rows": ["G"]}));
	it.piece("three", &json!({"rows": ["G1"]}));
	it.merge(&it.ground.root, "two", "Bring two");
	it.merge(&it.ground.root, "three", "Bring three");
	let said = text(true);
	assert!(
		said.contains("W-02, W-03 landed. In the plan P-1: G1 is done"),
		"{said}"
	);
}

impl Planned {
	/// What a look gives that is made now, as if the last one were long ago:
	/// the words if it `gives` them, and whether something waits after it.
	fn looked(&self, session: &str, gives: bool) -> (Value, bool) {
		self.sql("UPDATE plans SET looked_at = 0, tried_at = 0");
		let said = self
			.ask_as(session, "landed", &json!({"gives": gives}))
			.expect("it is answered");
		assert!(said["failed"].is_null(), "{said}");
		(said["plan"].clone(), said["waits"] == true)
	}

	/// What the session hears of its plan now, and has from then on; empty for
	/// nothing. In no case is anything left that waits.
	fn hears(&self, session: &str) -> String {
		self.looked(session, false);
		let (plan, waits) = self.looked(session, true);
		assert!(!waits, "something still waits after {plan}");
		self.heard(session, &json!({"plan": plan}));
		assert!(!self.looked(session, false).1, "it waits after {plan}");
		plan["text"].as_str().unwrap_or_default().to_owned()
	}

	/// Takes the last merge out of the main branch again.
	fn moves_back(&self) {
		git(&self.ground.root, &["reset", "-q", "--hard", "HEAD~1"]);
	}
}

/// Whoever takes the work over during a turn hears what the one before had yet
/// to hear, once, and that one does not any more.
#[test]
fn who_takes_the_work_over_hears_what_was_still_to_be_told() {
	for is_gone in [false, true] {
		let it = Planned::new(&json!([
			{"label": "A", "title": "Storage"},
			{"label": "B", "title": "Names"},
		]));
		it.piece("one", &json!({"rows": ["A"]}));
		// So that there is work to take, whatever landed.
		it.piece("two", &json!({"rows": ["B"]}));
		it.merge(&it.ground.root, "one", "Bring one");
		if is_gone {
			assert!(it.hears("one").contains("W-01 landed."));
			it.moves_back();
		}
		assert!(it.looked("one", false).1, "it waits");
		it.ask_as("two", "tick", &json!({"is_start": true}))
			.expect("so");
		it.ask_as("two", "take", &json!({"which": "one yes"}))
			.expect("it is taken");
		let left: i64 = it
			.ground
			.store()
			.read()
			.query_row(
				"SELECT count(*) FROM told WHERE session = 'one'
				AND what LIKE 'to tell %'",
				[],
				|row| row.get(0),
			)
			.expect("it is read");
		assert_eq!(left, 0, "nothing is left for who gave it");
		assert!(it.looked("two", false).1, "it waits for who took it");
		let said = it.hears("two");
		let what = if is_gone {
			"no longer has W-01 (row A)"
		} else {
			"W-01 landed. In the plan P-1: A: all of it landed"
		};
		assert!(said.contains(what), "{said}");
		assert_eq!(it.hears("two"), "");
		assert_eq!(it.hears("one"), "");
	}
}

/// What a session hears of a piece that leaves the main branch or comes back
/// follows from what it heard of it last, and from how it is now.
#[test]
fn a_piece_that_leaves_and_comes_back_is_told_by_what_was_heard_last() {
	let gone = "no longer has W-01 (row A)";
	let with = |piece: &Value| {
		let it = Planned::new(&json!([{"label": "A", "title": "Storage"}]));
		it.piece("one", piece);
		it.merge(&it.ground.root, "one", "Bring one");
		it
	};
	let of_a = json!({"rows": ["A"]});
	let again = |it: &Planned| {
		it.merge(&it.ground.root, "one", "Bring one again");
	};
	let asks = "W-01 landed. In the plan P-1: A: all of it landed, no ticket \
	            open: done?";

	// It heard nothing of it, and it is gone: of a row, and of none.
	let it = with(&of_a);
	it.looked("one", false);
	it.moves_back();
	let said = it.hears("one");
	assert!(said.contains(gone) && !said.contains("landed."), "{said}");
	// It heard that it is gone, and it is back: as if it landed now.
	again(&it);
	let said = it.hears("one");
	assert!(said.contains(asks), "{said}");
	assert!(!said.contains("no longer has"), "{said}");
	assert_eq!(it.hears("one"), "");
	// It heard that it landed, and it is gone.
	it.moves_back();
	assert!(it.hears("one").contains(gone));
	// Back and gone again before it heard of that: nothing is new to it.
	again(&it);
	assert!(it.looked("one", false).1);
	it.moves_back();
	assert_eq!(it.hears("one"), "");
	// And back once more.
	again(&it);
	assert!(it.hears("one").contains(asks));
	// Gone and back before it heard of that, and then gone after all.
	it.moves_back();
	assert!(it.looked("one", false).1);
	again(&it);
	assert_eq!(it.hears("one"), "");
	it.moves_back();
	it.looked("one", false);
	again(&it);
	it.looked("one", false);
	it.moves_back();
	assert!(it.hears("one").contains(gone));

	let it = with(&json!({}));
	it.looked("one", false);
	it.moves_back();
	assert_eq!(it.hears("one"), "", "it never heard of it");
	again(&it);
	let said = it.hears("one");
	assert!(said.contains("W-01 landed."), "{said}");
	// It heard that it landed: of no row, that is all.
	it.moves_back();
	assert_eq!(it.hears("one"), "");
	again(&it);
	assert_eq!(it.hears("one"), "");

	// It heard nothing while that piece moved, which then is given a row.
	let it = with(&json!({}));
	it.looked("one", false);
	it.moves_back();
	it.looked("one", false);
	again(&it);
	it.looked("one", false);
	it.ask(
		"tool",
		&json!({"tool": "piece", "input":
			{"action": "change", "piece": "W-01", "rows": ["A"]}}),
	)
	.expect("it is changed");
	it.moves_back();
	assert!(it.hears("one").contains(gone));
}

/// What moves between the words and the word that the session has them is not
/// lost: it has heard what was true a moment ago.
#[test]
fn a_piece_that_moves_while_the_session_is_told_is_told_again() {
	let it = Planned::new(&json!([{"label": "A", "title": "Storage"}]));
	it.piece("one", &json!({"rows": ["A"]}));
	it.merge(&it.ground.root, "one", "Bring one");
	assert!(it.hears("one").contains("W-01 landed."));
	it.moves_back();
	let (gone, _) = it.looked("one", true);
	assert!(gone["text"].to_string().contains("no longer has W-01"));
	it.merge(&it.ground.root, "one", "Bring one again");
	it.looked("one", false);
	it.heard("one", &json!({"plan": gone}));
	let (back, _) = it.looked("one", true);
	assert!(back["text"].to_string().contains("W-01 landed."), "{back}");
	it.moves_back();
	it.looked("one", false);
	it.heard("one", &json!({"plan": back}));
	assert!(it.hears("one").contains("no longer has W-01 (row A)"));
}

/// Asking the tracker takes a while, and the work may be taken over meanwhile.
/// What the look then finds is for whoever has the plan, and it may note
/// nothing: noted for the one before, nobody would hear it.
#[cfg(unix)]
#[test]
fn a_look_that_the_work_was_taken_over_during_notes_nothing() {
	use std::os::unix::fs::PermissionsExt;
	let it = Planned::new(&json!([
		{"label": "A", "title": "Storage", "tickets": ["x-1"]},
		{"label": "B", "title": "Names"},
	]));
	it.beads(Some(&[("x-1", "", "open")]));
	it.piece("one", &json!({"rows": ["A"]}));
	// So that there is work to take, whatever landed.
	it.piece("two", &json!({"rows": ["B"]}));
	it.ask_as("two", "tick", &json!({"is_start": true}))
		.expect("so");
	it.built("landed", &json!({"gives": false}));
	it.merge(&it.ground.root, "one", "Bring one");
	// The first that asks hangs until it is let go, at most for 10 seconds.
	let folder = it.ground.folder.clone();
	let script = format!(
		"#!/bin/sh\nn=0\nif mkdir '{0}/in' 2>/dev/null; then\n\
		 while [ ! -e '{0}/go' ] && [ $n -lt 100 ]; do\n\
		 sleep 0.1; n=$((n+1)); done; fi\n\
		 echo '[{{\"id\":\"x-1\",\"status\":\"open\"}}]'\n",
		folder.display()
	);
	let bd = folder.join("bin/bd");
	fs::write(&bd, script).expect("it is written");
	fs::set_permissions(&bd, fs::Permissions::from_mode(0o755))
		.expect("it may run");
	it.sql("UPDATE plans SET looked_at = 0, tried_at = 0");
	std::thread::scope(|scope| {
		let look = scope.spawn(|| it.built("landed", &json!({})));
		let begun = std::time::Instant::now();
		while !folder.join("in").exists() {
			assert!(begun.elapsed().as_secs() < 8, "the look does not ask");
			std::thread::sleep(std::time::Duration::from_millis(20));
		}
		it.built("take", &json!({"session": "two", "which": "one yes"}));
		fs::write(folder.join("go"), "").expect("it is let go");
		let said = look.join().expect("it answers");
		assert!(said["plan"].is_null() && said["news"].is_null(), "{said}");
	});
	let hears = |session: &str| {
		it.sql("UPDATE plans SET looked_at = 0, tried_at = 0");
		it.built("landed", &json!({"session": session, "gives": false}));
		let said = it.built("landed", &json!({"session": session}));
		it.heard(session, &said).unwrap_or_default()
	};
	let said = hears("two");
	assert!(said.contains("W-01 landed."), "{said}");
	assert_eq!(hears("two"), "");
	assert_eq!(hears("one"), "");
}

impl Planned {
	/// Has git forget what no branch holds, and the main branch go on.
	fn forgets(&self, more: &str) {
		let root = &self.ground.root;
		let all = "--expire-unreachable=now";
		git(root, &["reflog", "expire", "--expire=now", all, "--all"]);
		git(root, &["update-ref", "-d", "ORIG_HEAD"]);
		git(root, &["gc", "-q", "--prune=now"]);
		commit(root, "other.txt", more);
	}
}

/// Git forgets a commit that nothing holds any more. That does not bring back
/// what was gone from the main branch, nor take out what was not seen to go.
#[test]
fn what_was_gone_does_not_come_back_by_git_forgetting_it() {
	let it = Planned::new(&json!([{"label": "A", "title": "Storage"}]));
	it.piece("one", &json!({"rows": ["A"]}));
	it.merge(&it.ground.root, "one", "Bring one");
	assert!(it.hears("one").contains("W-01 landed."));
	it.moves_back();
	assert!(it.hears("one").contains("no longer has W-01 (row A)"));
	let row = it.row("Storage");
	let root = &it.ground.root;
	it.forgets("y");
	assert_eq!(it.hears("one"), "");
	assert_eq!(it.row("Storage"), row, "it counts for no row");
	it.merge(root, "one", "Bring one again");
	let said = it.hears("one");
	assert!(said.contains("W-01 landed."), "{said}");
	assert_ne!(it.row("Storage"), row);

	// Forgotten before anybody looked: a commit that git does not have says
	// nothing, and the piece stays.
	let row = it.row("Storage");
	it.moves_back();
	it.forgets("z");
	assert_eq!(it.hears("one"), "");
	assert_eq!(it.row("Storage"), row);
}
