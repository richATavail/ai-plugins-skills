//! What a person set, for all their projects and for one.
//!
//! Three files are read, each counting over the one before: the person's own
//! `~/.claude/foreman.toml`, the project's `.claude/foreman.toml`, which is
//! tracked in git, and the person's `.claude/foreman.local.toml` for this
//! project. The second may have come with a clone, so it can only ask for more
//! care, and what else it says is ignored. A linked worktree goes by the files
//! of the main checkout, since git copies no untracked one.

use std::{
	collections::BTreeMap,
	io,
	path::{Path, PathBuf},
};

use toml::{Table, Value};
use tool_screen::settings::{Given, Origin, change, flat};

use crate::{
	computer::{Computer, FREE_DISK_GB},
	editor::{Wish, Wishes, is_known},
	git,
	job::JobKind,
	kind::{Doer, Doing, DoneBy, Kind, OwnStep, Step, any_of, is_name},
	switch::Tool,
	text::line,
	trouble::refused,
};

/// A gigabyte, as memory is counted here.
pub const GB: u64 = 1 << 30;

/// Where a file of settings lies in a project.
pub(crate) const TRACKED: &str = ".claude/foreman.toml";

/// Where the person's own for a project lies.
pub(crate) const LOCAL: &str = ".claude/foreman.local.toml";

/// What a step's table may have on how foreman does it by itself.
const OF_DOING: [&str; 4] = ["run", "command", "if_failed", "counts_as"];

/// The names that the tabs of this program's own have.
const TAKEN: [&str; 3] = ["foreman", "ledger", "reviews"];

/// Another program with a screen of its own, which gets a tab in the view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
	/// What its tab is called.
	pub name: String,
	/// The program, by its bare name or its whole path, and what it is given.
	pub command: Vec<String>,
}

/// What is in force for a project.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
	/// The top folder of the project that these are for.
	pub root: PathBuf,
	/// How much memory all jobs together may hold, in bytes; `None` for three
	/// quarters of the computer's.
	pub share: Option<u64>,
	/// How many cores all jobs together may take; `None` for all there are.
	pub cores: Option<u64>,
	/// How long a job waits for memory and cores that something else than
	/// foreman's jobs uses, in minutes; 0 for not at all.
	pub wait_minutes: u64,
	/// The most a `break` job may hold, in bytes.
	pub break_bytes: u64,
	/// The longest a `break` job may run, in minutes.
	pub break_minutes: u64,
	/// The longest any other may.
	pub other_minutes: u64,
	/// What may go on in the background after its job, by what it is called.
	pub leaves_running: Vec<String>,
	/// The parts of the full checks; none where they are one.
	pub full_parts: Vec<String>,
	/// Files that hold what the record does not, for the state page.
	pub read: Vec<String>,
	/// At which parts of the context window, in percent, the orchestrator is
	/// told its size.
	pub tell_at: Vec<u64>,
	/// After how many minutes without a sign of life an agent is silent.
	pub silent_minutes: u64,
	/// The same for one that said it waits.
	pub waiting_minutes: u64,
	/// For how many seconds an agent may watch a job before it is let go; 0 for
	/// to the end.
	pub watch_seconds: u64,
	/// The file of the project that says how a release of it is made.
	pub release_how: Option<String>,
	/// From which part of its context window on, in percent, an agent is nearly
	/// full: it is reminded to keep a note, and shown in another color.
	pub full_percent: u64,
	/// At how many percent of a limit of the subscription a session is told.
	pub limits_percent: u64,
	/// Whether a session that coordinates may have workers started in the
	/// background. Only the person's own files switch it on.
	pub background: bool,
	/// At how many percent of a limit of the subscription none is started.
	pub background_percent: u64,
	/// Claude Code's program, where it is not found by its name.
	pub background_program: Option<String>,
	/// Whether a session that a limit cut off is woken once that starts anew.
	pub wakes: bool,
	/// What all work may cost a day, in dollars, before the person and the
	/// sessions are told, where Claude is billed by use.
	pub day_dollars: Option<u64>,
	/// The same for a month.
	pub month_dollars: Option<u64>,
	/// Files whose change does not make a result of the quick checks older, by
	/// patterns.
	pub quick_ignore: Vec<String>,
	/// The parts of the quick checks; none where one command does it all.
	pub quick_parts: Vec<String>,
	/// The sizes in thousands of tokens at which the workers compact that a
	/// session is offered; none for no workers.
	pub workers: Vec<u64>,
	/// The types of agent that get nothing of what earlier ones left on their
	/// piece, and leave nothing there.
	pub without_notes: Vec<String>,
	/// Whether the ledger is read.
	pub reads_ledger: bool,
	/// Whether the reviews are read.
	pub reads_reviews: bool,
	/// The tools that the person turned off altogether, by the switch of each:
	/// neither is read then, whatever the files say.
	pub turned_off: Vec<Tool>,
	/// The names of more folders that build tools make.
	pub build_folders: Vec<String>,
	/// What is to be done after every landing.
	pub after_landing: Vec<String>,
	/// The steps of the kinds for which others were set, and of the kinds that
	/// the settings add.
	pub steps: BTreeMap<String, Vec<Step>>,
	/// The steps that the settings add, by name.
	pub own_steps: BTreeMap<String, OwnStep>,
	/// How foreman does steps by itself, by their names. Only the person's own
	/// files say so.
	pub doings: BTreeMap<String, Doing>,
	/// The steps that a piece of a kind goes through by itself, in their order.
	/// Only the person's own files switch that on.
	pub workflows: BTreeMap<String, Vec<String>>,
	/// With which programs files are opened from the view.
	pub open: Wishes,
	/// The other computers that jobs may run on. Only the person's own file
	/// names any, whose key would open them.
	pub computers: Vec<Computer>,
	/// The other programs that have a tab. Only the person's own file names
	/// any: each of a project's could come with a clone.
	pub screens: Vec<Program>,
	/// What was not understood or not allowed, each naming its file.
	pub mistakes: Vec<String>,
	/// What the person's own files have on other computers that was not
	/// understood, or that such a file could not be read at all: one may be
	/// meant that is not among [`Self::computers`].
	pub unsure: Vec<String>,
	/// What each file said that counts, in the order in which they are read.
	pub given: Vec<(Vec<String>, Given)>,
}

impl Default for Settings {
	fn default() -> Self {
		Self {
			root: PathBuf::new(),
			share: None,
			cores: None,
			wait_minutes: 10,
			break_bytes: 6 * GB,
			break_minutes: 10,
			other_minutes: 180,
			leaves_running: ["sccache", "ccache", "watchman"]
				.map(str::to_owned)
				.to_vec(),
			full_parts: Vec::new(),
			read: Vec::new(),
			release_how: None,
			tell_at: vec![40, 50],
			silent_minutes: 20,
			waiting_minutes: 45,
			watch_seconds: 240,
			full_percent: 70,
			limits_percent: 85,
			background: false,
			background_percent: 90,
			background_program: None,
			wakes: true,
			day_dollars: None,
			month_dollars: None,
			quick_ignore: Vec::new(),
			quick_parts: Vec::new(),
			workers: vec![120, 250],
			without_notes: Vec::new(),
			reads_ledger: true,
			reads_reviews: true,
			turned_off: Vec::new(),
			build_folders: Vec::new(),
			after_landing: Vec::new(),
			steps: BTreeMap::new(),
			own_steps: BTreeMap::new(),
			doings: BTreeMap::new(),
			workflows: BTreeMap::new(),
			open: Wishes::default(),
			computers: Vec::new(),
			screens: Vec::new(),
			mistakes: Vec::new(),
			unsure: Vec::new(),
			given: Vec::new(),
		}
	}
}

/// One file as it is read into the settings.
struct Reading<'a> {
	/// The settings so far.
	into: &'a mut Settings,
	/// How the file is named in a mistake.
	file: &'a str,
	/// Whether it may only ask for more care.
	is_tracked: bool,
}

impl Reading<'_> {
	/// Notes that something in the file does not count.
	fn wrong(&mut self, what: &str) {
		self.into.mistakes.push(format!("{}: {what}", self.file));
	}

	/// Reads something, and gives what of it was wrong.
	fn counts(&mut self, read: impl FnOnce(&mut Self)) -> Vec<String> {
		let before = self.into.mistakes.len();
		read(self);
		self.into.mistakes[before..].to_vec()
	}

	/// A whole number from one on.
	fn number(&mut self, name: &str, value: &Value) -> Option<u64> {
		let number = value.as_integer().and_then(|it| u64::try_from(it).ok());
		let number = number.filter(|&it| it > 0);
		if number.is_none() {
			self.wrong(&format!("{name} has to be a whole number above 0"));
		}
		number
	}

	/// A number that a tracked file may only lower.
	fn limit(&mut self, name: &str, value: &Value, now: u64) -> u64 {
		let Some(number) = self.number(name, value) else {
			return now;
		};
		if self.is_tracked && number > now {
			self.wrong(&format!(
				"{name} is ignored, since a tracked file may only lower it"
			));
			return now;
		}
		number
	}

	/// A list of texts.
	fn texts(&mut self, name: &str, value: &Value) -> Option<Vec<String>> {
		let texts = value.as_array().and_then(|list| {
			list.iter()
				// Each is shown on a line of the page, and must stay on it.
				.map(|one| one.as_str().map(line))
				.collect::<Option<Vec<_>>>()
		});
		if texts.is_none() {
			self.wrong(&format!("{name} has to be a list of texts"));
		}
		texts
	}

	/// Whether the file may set this at all.
	fn may(&mut self, name: &str) -> bool {
		if self.is_tracked {
			self.wrong(&format!(
				"{name} is ignored in a tracked file; set it in {LOCAL} or in \
				 your own ~/.claude/foreman.toml"
			));
		}
		!self.is_tracked
	}

	/// The steps of a kind, in their order. A tracked file adds to them.
	fn steps(&mut self, name: &str, kind: &Kind, value: &Value) {
		let Some(given) = self.texts(name, value) else {
			return;
		};
		let mut steps: Vec<Step> = Vec::new();
		for step in given {
			match self.into.step(&step) {
				Some(step) if !steps.contains(&step) => steps.push(step),
				Some(_) => {}
				None => self.wrong(&format!("{name} has no step {step}")),
			}
		}
		if self.is_tracked {
			let is_known = self.into.knows(kind);
			let before = if is_known {
				self.into.steps_of(kind)
			} else {
				&[]
			};
			with_all(&mut steps, before);
		}
		// Of those that foreman knows, one order is as good as another.
		if !steps.iter().any(Step::is_own) {
			steps.sort();
		}
		self.into.steps.insert(kind.name().to_owned(), steps);
	}

	/// What the file says of a step: how foreman does it by itself, how it is
	/// seen that it was done, or both.
	fn a_step(&mut self, step: &str, value: &Value) {
		let name = format!("steps.{step}");
		let Some(table) = value.as_table() else {
			self.wrong(&format!("[{name}] has to be a table"));
			return;
		};
		if !is_name(step) {
			self.wrong(&format!(
				"{name}: its name has to be of at most 24 letters and digits"
			));
			return;
		}
		let of_doing = |key: &String| OF_DOING.contains(&key.as_str());
		let (doing, rest): (Table, Table) = table
			.clone()
			.into_iter()
			.partition(|(key, _)| of_doing(key));
		if !doing.is_empty() && self.may(&format!("how to do {name}")) {
			self.doing(step, &doing);
		}
		if doing.is_empty() || !rest.is_empty() {
			self.own_step(step, &rest);
		}
	}

	/// How foreman does a step by itself.
	fn doing(&mut self, step: &str, table: &Table) {
		let name = format!("steps.{step}");
		let mut texts = BTreeMap::new();
		for (key, value) in table {
			match value.as_str().map(str::trim) {
				Some(it) if !it.is_empty() && !it.contains('\n') => {
					texts.insert(key.as_str(), it.to_owned());
				}
				_ => {
					self.wrong(&format!("{name}.{key} has to be one line"));
					return;
				}
			}
		}
		let doer = match (texts.remove("run"), texts.remove("command")) {
			(Some(kind), None) => Doer::Agent(kind),
			(None, Some(command)) => Doer::Command(command),
			_ => {
				self.wrong(&format!(
					"{name} has to say what does it: either run, a type of \
					 agent, or command"
				));
				return;
			}
		};
		let counts_as = texts.remove("counts_as");
		if counts_as.is_some() && matches!(doer, Doer::Agent(_)) {
			self.wrong(&format!("{name}.counts_as is for a command"));
			return;
		}
		let doing = Doing {
			doer,
			if_failed: texts.remove("if_failed"),
			counts_as,
		};
		self.into.doings.insert(step.to_owned(), doing);
	}

	/// The steps that a piece of a kind goes through by itself.
	fn workflow(&mut self, kind: &str, value: &Value) {
		let name = format!("workflows.{kind}");
		let Some(table) = value.as_table() else {
			self.wrong(&format!("[{name}] has to be a table with steps"));
			return;
		};
		for (key, value) in table {
			if key != "steps" {
				self.wrong(&format!("there is no {name}.{key}"));
				continue;
			}
			let Some(steps) = self.texts(&format!("{name}.steps"), value)
			else {
				continue;
			};
			let twice = (1..).zip(&steps).find(|(at, it)| {
				steps.iter().skip(*at).any(|other| other == *it)
			});
			if let Some((_, step)) = twice {
				self.wrong(&format!("{name}.steps has {step} twice"));
				continue;
			}
			self.into.workflows.insert(kind.to_owned(), steps);
		}
	}

	/// A step that the file adds. One of the person's own stays as it is,
	/// whatever a tracked file has under its name.
	fn own_step(&mut self, step: &str, table: &Table) {
		let name = format!("steps.{step}");
		if Step::named(step).is_some() || JobKind::named(step).is_some() {
			self.wrong(&format!(
				"{name} is ignored, since foreman has a {step} of its own: \
				 give it another name"
			));
			return;
		}
		let known = ["done_by", "agent", "lasts"];
		for key in table.keys().filter(|it| !known.contains(&it.as_str())) {
			self.wrong(&format!("there is no {name}.{key}"));
		}
		let agent = table.get("agent").and_then(Value::as_str).map(line);
		let agent = agent.filter(|it| !it.is_empty());
		let done_by = match table.get("done_by").and_then(Value::as_str) {
			Some("report") => DoneBy::Report,
			Some("job") => DoneBy::Job,
			Some("agent") => {
				let Some(agent) = agent else {
					self.wrong(&format!(
						"{name}.agent has to be the type of the agent that does \
						 it"
					));
					return;
				};
				DoneBy::Agent(agent)
			}
			_ => {
				self.wrong(&format!(
					"{name}.done_by has to be report, agent or job"
				));
				return;
			}
		};
		let lasts = match table.get("lasts").map(Value::as_bool) {
			Some(Some(lasts)) => lasts,
			None => false,
			Some(None) => {
				self.wrong(&format!("{name}.lasts has to be true or false"));
				false
			}
		};
		let new = OwnStep { done_by, lasts };
		// One that is the same is no matter: the person may have given it.
		if self.is_tracked
			&& self.into.own_steps.get(step).is_some_and(|it| *it != new)
		{
			self.wrong(&format!(
				"{name} is ignored, since you have another step of this name \
				 yourself"
			));
			return;
		}
		self.into.own_steps.insert(step.to_owned(), new);
	}

	/// The editors to open files with. Those of a tracked file are kept apart,
	/// since it may only choose among known ones.
	fn open(&mut self, table: &Table) {
		let (wish, mistakes) = Wish::read(table);
		for mistake in mistakes {
			self.wrong(&mistake);
		}
		let open = &mut self.into.open;
		let of = if self.is_tracked {
			&mut open.shared
		} else {
			&mut open.own
		};
		// Of the files that are read, the later ones count first.
		of.insert(0, wish);
	}

	/// The other programs that get a tab.
	fn screens(&mut self, value: &Value) {
		if self.is_tracked || self.file == LOCAL {
			self.wrong(
				"screens is ignored, since a project may not name programs to \
				 run; set it in your own ~/.claude/foreman.toml",
			);
			return;
		}
		let all = value.as_array().and_then(|all| {
			all.iter().map(Value::as_table).collect::<Option<Vec<_>>>()
		});
		let Some(all) = all else {
			self.wrong(
				"each of the screens has to be a [[screens]] of its own, with a \
				 name and a command",
			);
			return;
		};
		for (at, one) in (1..).zip(all) {
			match self.screen(at, one) {
				Ok(program) => self.into.screens.push(program),
				Err(why) => self.wrong(&format!("[[screens]]: {why}")),
			}
		}
	}

	/// One of them, the how manyth it may be; or what is wrong with it.
	fn screen(&self, at: usize, one: &Table) -> Result<Program, String> {
		// It stands on one line, with nothing that a terminal acts on.
		let name = one.get("name").and_then(Value::as_str).map(line);
		let Some(name) = name.filter(|it| !it.is_empty()) else {
			let which = if at == 1 {
				"the first".to_owned()
			} else {
				format!("number {at}")
			};
			return Err(format!("{which} has no name, which has to be a text"));
		};
		let known = ["name", "command"];
		if let Some(key) = one.keys().find(|key| !known.contains(&key.as_str()))
		{
			return Err(format!("{name}: there is no key {key}"));
		}
		let is_same = |other: &str| other.to_lowercase() == name.to_lowercase();
		let mut others = self.into.screens.iter().map(|it| it.name.as_str());
		if TAKEN.into_iter().any(is_same) || others.any(is_same) {
			return Err(format!("the name {name} is taken by another tab"));
		}
		// As it is written: what a program is given may hold anything.
		let command = one.get("command").and_then(Value::as_array);
		let command = command.and_then(|all| {
			all.iter()
				.map(|it| it.as_str().map(str::to_owned))
				.collect::<Option<Vec<_>>>()
		});
		let command = command
			.filter(|all| all.first().is_some_and(|it| !it.trim().is_empty()))
			.ok_or_else(|| {
				format!(
					"{name} has no command, which has to be a list of texts, \
					 such as [\"{name}\", \"view\"]"
				)
			})?;
		let program = &command[0];
		// Any other would be sought in the project's folder.
		if program.contains(['/', '\\'])
			&& !program.starts_with("~/")
			&& !Path::new(program).is_absolute()
		{
			return Err(format!(
				"the program of {name} has to be a bare name or a whole path"
			));
		}
		Ok(Program { name, command })
	}

	/// What is said of another computer.
	fn computer(&mut self, name: &str, value: &Value) {
		if self.is_tracked || self.file == LOCAL {
			let what = format!(
				"computers.{name} is ignored, since a project may not name \
				 computers to run on; foreman computer add does it"
			);
			// In a file of the person's own it is what they meant to have; a
			// project holds up no job by it.
			if !self.is_tracked {
				let mut all = self.into.computers.iter_mut();
				if let Some(one) = all.find(|it| it.name == name) {
					one.mistakes.push(format!("{}: {what}", self.file));
				}
			}
			self.wrong(&what);
			return;
		}
		let is_name = !name.is_empty()
			&& !name.starts_with('-')
			&& name
				.chars()
				.all(|it| it.is_ascii_alphanumeric() || it == '-' || it == '_');
		if !is_name {
			self.wrong(&format!(
				"computers.{name}: its name has to be of letters and digits"
			));
			return;
		}
		let Some(table) = value.as_table() else {
			self.wrong(&format!("[computers.{name}] has to be a table"));
			return;
		};
		let all = &mut self.into.computers;
		let at = all.iter().position(|it| it.name == name);
		let mut one = at.map(|at| all.remove(at)).unwrap_or_default();
		name.clone_into(&mut one.name);
		let mut wrong = Vec::new();
		for (key, value) in table {
			let text = value.as_str().map(str::to_owned);
			let mut is_not = |what: &str| {
				wrong.push(format!("computers.{name}.{key} has to be {what}"));
			};
			match key.as_str() {
				"free_disk_gb" => {
					let count = value.as_integer();
					match count.and_then(|it| u64::try_from(it).ok()) {
						Some(it) => one.free_disk_gb = Some(it),
						None => {
							is_not("a whole number, 0 for no matter how much");
						}
					}
					continue;
				}
				"worktree_folders" | "low_priority" => {
					let into = if key == "low_priority" {
						&mut one.low_priority
					} else {
						&mut one.worktree_folders
					};
					match value.as_bool() {
						Some(it) => *into = it,
						None => is_not("true or false"),
					}
					continue;
				}
				"run_in" | "stop_with" => {
					let into = if key == "run_in" {
						&mut one.run_in
					} else {
						&mut one.stop_with
					};
					match words_of(value) {
						Some(it) => *into = it,
						None => is_not(
							"a list of texts, the first of which is a program",
						),
					}
					continue;
				}
				_ => {}
			}
			match (key.as_str(), text) {
				("ssh", Some(it)) if Computer::is_address(&it) => one.ssh = it,
				("ssh", _) => wrong.push(format!(
					"computers.{name}.ssh has to be a name that ssh knows"
				)),
				("program", Some(it)) if Computer::is_program(&it) => {
					one.program = it;
				}
				("program", _) => wrong.push(format!(
					"computers.{name}.program has to be a path without spaces"
				)),
				_ => wrong.push(format!("there is no computers.{name}.{key}")),
			}
		}
		one.mistakes.extend(wrong.iter().cloned());
		self.into.computers.push(one);
		for what in wrong {
			self.wrong(&what);
		}
	}

	/// One setting, by the table it is in and its own name.
	fn set(&mut self, table: &str, key: &str, value: &Value) {
		let name = format!("{table}.{key}");
		match (table, key) {
			("computers", _) => self.computer(key, value),
			("machine" | "cost", _)
				if self.may(&name) && self.file == LOCAL =>
			{
				// Two projects must not go by two.
				self.wrong(&format!(
					"{name} is for the whole computer: set it in \
					 ~/.claude/foreman.toml"
				));
			}
			("machine", "leaves_running") if !self.is_tracked => {
				if let Some(names) = self.texts(&name, value) {
					self.into.leaves_running = names;
				}
			}
			("machine", "cores") if !self.is_tracked => {
				self.into.cores = self.number(&name, value).or(self.into.cores);
			}
			("machine", "wait_minutes") if !self.is_tracked => {
				if value.as_integer() == Some(0) {
					self.into.wait_minutes = 0;
				} else if let Some(number) = self.number(&name, value) {
					self.into.wait_minutes = number;
				}
			}
			("machine", "share_gb") if !self.is_tracked => {
				if let Some(number) = self.number(&name, value) {
					self.into.share = Some(number * GB);
				}
			}
			("cost", "dollars_a_day") if !self.is_tracked => {
				if let Some(number) = self.number(&name, value) {
					self.into.day_dollars = Some(number);
				}
			}
			("cost", "dollars_a_month") if !self.is_tracked => {
				if let Some(number) = self.number(&name, value) {
					self.into.month_dollars = Some(number);
				}
			}
			("limits", "break") => {
				let Some(limits) = value.as_table() else {
					self.wrong(&format!("[{name}] has to be a table"));
					return;
				};
				for (key, value) in limits {
					let full = format!("{name}.{key}");
					match key.as_str() {
						"gb" => {
							let now = self.into.break_bytes / GB;
							self.into.break_bytes =
								self.limit(&full, value, now) * GB;
						}
						"minutes" => {
							let now = self.into.break_minutes;
							self.into.break_minutes =
								self.limit(&full, value, now);
						}
						_ => self.wrong(&format!("there is no {full}")),
					}
				}
			}
			("limits", "minutes") => {
				let now = self.into.other_minutes;
				self.into.other_minutes = self.limit(&name, value, now);
			}
			("full" | "quick", "parts") => {
				if let Some(parts) = self.texts(&name, value) {
					let into = if table == "full" {
						&mut self.into.full_parts
					} else {
						&mut self.into.quick_parts
					};
					// A tracked file adds to them.
					if !self.is_tracked {
						into.clear();
					}
					for part in parts {
						if !into.contains(&part) {
							into.push(part);
						}
					}
				}
			}
			("quick", "ignore") if self.may(&name) => {
				if let Some(patterns) = self.texts(&name, value) {
					self.into.quick_ignore = patterns;
				}
			}
			("handoff", "read") => {
				for path in self.texts(&name, value).unwrap_or_default() {
					let is_inside = Path::new(&path).components().all(|part| {
						matches!(part, std::path::Component::Normal(_))
					});
					if self.is_tracked && !is_inside {
						self.wrong(&format!(
							"{name} may name only files of the project"
						));
					} else if !self.into.read.contains(&path) {
						self.into.read.push(path);
					}
				}
			}
			("release", "how") => {
				let path = value.as_str().map(str::trim);
				let Some(path) = path.filter(|it| !it.is_empty()) else {
					self.wrong(&format!("{name} has to be a file's name"));
					return;
				};
				let is_inside = Path::new(path).components().all(|part| {
					matches!(part, std::path::Component::Normal(_))
				});
				if is_inside {
					self.into.release_how = Some(path.to_owned());
				} else {
					self.wrong(&format!(
						"{name} may name only a file of the project"
					));
				}
			}
			("context", "tell_at_percent") if self.may(&name) => {
				let marks = value.as_array().and_then(|list| {
					list.iter()
						.map(|one| u64::try_from(one.as_integer()?).ok())
						.map(|one| one.filter(|it| (1..=100).contains(it)))
						.collect::<Option<Vec<_>>>()
				});
				match marks {
					Some(mut marks) => {
						marks.sort_unstable();
						self.into.tell_at = marks;
					}
					None => self.wrong(&format!(
						"{name} has to be a list of numbers from 1 to 100"
					)),
				}
			}
			("agents", "silent_minutes") if self.may(&name) => {
				if let Some(number) = self.number(&name, value) {
					self.into.silent_minutes = number;
				}
			}
			("agents", "waiting_minutes") if self.may(&name) => {
				if let Some(number) = self.number(&name, value) {
					self.into.waiting_minutes = number;
				}
			}
			("agents", "watch_seconds") if self.may(&name) => {
				if value.as_integer() == Some(0) {
					self.into.watch_seconds = 0;
				} else if let Some(number) = self.number(&name, value) {
					self.into.watch_seconds = number;
				}
			}
			("agents" | "subscription", "full_percent" | "tell_at_percent")
				if (table == "agents") == (key == "full_percent")
					&& self.may(&name) =>
			{
				match self.number(&name, value) {
					Some(it @ 1..=100) if table == "agents" => {
						self.into.full_percent = it;
					}
					Some(it @ 1..=100) => self.into.limits_percent = it,
					Some(_) => self.wrong(&format!(
						"{name} has to be a number from 1 to 100"
					)),
					None => {}
				}
			}
			("subscription", "wake") if self.may(&name) => {
				match value.as_bool() {
					Some(is_on) => self.into.wakes = is_on,
					None => {
						self.wrong(&format!("{name} has to be true or false"));
					}
				}
			}
			("background", "on") if self.may(&name) => match value.as_bool() {
				Some(is_on) => self.into.background = is_on,
				None => {
					self.wrong(&format!("{name} has to be true or false"));
				}
			},
			("background", "until_percent") if self.may(&name) => {
				match self.number(&name, value) {
					Some(it @ 1..=100) => self.into.background_percent = it,
					Some(_) => self.wrong(&format!(
						"{name} has to be a number from 1 to 100"
					)),
					None => {}
				}
			}
			("background", "program") if self.may(&name) => {
				match value.as_str().map(str::trim) {
					Some(program) if !program.is_empty() => {
						self.into.background_program = Some(program.to_owned());
					}
					_ => self.wrong(&format!("{name} has to be a program")),
				}
			}
			("agents", "workers") if self.may(&name) => {
				let sizes = value.as_array().and_then(|all| {
					all.iter()
						.map(|it| u64::try_from(it.as_integer()?).ok())
						.collect::<Option<Vec<u64>>>()
				});
				// Claude Code takes no limit below 100000, and compacts 33000
				// before it.
				match sizes {
					Some(mut sizes)
						if sizes.iter().all(|it| (67..=5000).contains(it)) =>
					{
						sizes.sort_unstable();
						sizes.dedup();
						self.into.workers = sizes;
					}
					_ => self.wrong(&format!(
						"{name} has to be a list of sizes in thousands of \
						 tokens, each 67 or more"
					)),
				}
			}
			("agents", "without_notes") => {
				if let Some(kinds) = self.texts(&name, value) {
					let into = &mut self.into.without_notes;
					// A tracked file adds to them.
					if !self.is_tracked {
						into.clear();
					}
					for kind in kinds {
						if !into.contains(&kind) {
							into.push(kind);
						}
					}
				}
			}
			("links", "ledger" | "reviews") if self.may(&name) => {
				match value.as_bool() {
					Some(is_on) if key == "ledger" => {
						self.into.reads_ledger = is_on;
					}
					Some(is_on) => self.into.reads_reviews = is_on,
					None => {
						self.wrong(&format!("{name} has to be true or false"));
					}
				}
			}
			// What is named here may be deleted, so a clone must not name it.
			("worktrees", "build_folders") if self.may(&name) => {
				if let Some(names) = self.texts(&name, value) {
					// The person's two files name them together.
					for name in names {
						if !self.into.build_folders.contains(&name) {
							self.into.build_folders.push(name);
						}
					}
				}
			}
			("after_landing", "do") if self.may(&name) => {
				if let Some(texts) = self.texts(&name, value) {
					self.into.after_landing = texts;
				}
			}
			("steps", step) => self.a_step(step, value),
			("workflows", kind) if self.may(&name) => {
				self.workflow(kind, value);
			}
			("kinds", kind) if Kind::named(kind).is_some() || is_name(kind) => {
				self.steps(&name, &Kind::stored(kind), value);
			}
			("kinds", _) => self.wrong(&format!(
				"{name}: the name of a kind has to be of at most 24 letters \
				 and digits"
			)),
			(
				"machine" | "context" | "agents" | "links" | "after_landing"
				| "subscription" | "quick" | "cost" | "worktrees"
				| "background" | "workflows",
				"share_gb" | "cores" | "wait_minutes" | "tell_at_percent"
				| "silent_minutes" | "waiting_minutes" | "full_percent"
				| "workers" | "ledger" | "ignore" | "reviews" | "do"
				| "dollars_a_day" | "dollars_a_month" | "build_folders"
				| "wake" | "on" | "until_percent" | "program",
			)
			| ("workflows", _)
				if self.is_tracked => {}
			_ => self.wrong(&format!("there is no {name}")),
		}
	}
}

impl Settings {
	/// Reads one file into these; one that is not there changes nothing.
	fn take(&mut self, path: &Path, file: &str, is_tracked: bool) {
		let before = self.mistakes.len();
		let is_read = self.take_in(path, file, is_tracked);
		if !is_tracked {
			let of_computers = self.mistakes[before..].iter().filter(|it| {
				!is_read || it.contains("computers") || it.contains("computer.")
			});
			self.unsure.extend(of_computers.cloned());
		}
	}

	/// Does it, and says whether the file could be read, or is not there.
	fn take_in(&mut self, path: &Path, file: &str, is_tracked: bool) -> bool {
		let text = match change::read(path) {
			Ok(text) => text,
			Err(error) if error.kind() == io::ErrorKind::NotFound => {
				return true;
			}
			Err(error) => {
				self.mistakes.push(format!("{file}: {error}"));
				return false;
			}
		};
		let tables = match text.parse::<Table>() {
			Ok(tables) => tables,
			Err(error) => {
				let line = error.span().map_or(1, |at| {
					text.get(..at.start)
						.unwrap_or_default()
						.lines()
						.count()
						.max(1)
				});
				self.mistakes.push(format!(
					"{file} is not understood, near line {line}: {}",
					error.message()
				));
				return false;
			}
		};
		let origin = match file {
			TRACKED => Origin::Project,
			_ if is_tracked => Origin::Project,
			LOCAL => Origin::Local,
			_ => Origin::Own,
		};
		let mut reading = Reading {
			into: self,
			file,
			is_tracked,
		};
		let said = |names: &[&str], value: &Value| {
			let given = Given::by(value, origin, path.to_owned());
			(names.iter().map(|&it| it.to_owned()).collect(), given)
		};
		// The kinds name the steps.
		let (first, others): (Vec<_>, Vec<_>) =
			tables.iter().partition(|(table, _)| *table == "steps");
		for (table, values) in first.into_iter().chain(others) {
			match values.as_table() {
				Some(steps) if table == "steps" => {
					for (step, value) in steps {
						let wrong =
							reading.counts(|it| it.set(table, step, value));
						if !wrong.is_empty() {
							continue;
						}
						for (key, value) in
							value.as_table().into_iter().flatten()
						{
							let said = said(&["steps", step, key], value);
							reading.into.given.push(said);
						}
					}
				}
				_ if table == "screens" => {
					if reading.counts(|it| it.screens(values)).is_empty() {
						let said = said(&["screens"], values);
						reading.into.given.push(said);
					}
				}
				Some(values) if table == "open" => {
					let wrong = reading.counts(|it| it.open(values));
					for (path, value) in flat(values) {
						let own = path.last().map_or("", String::as_str);
						if !wrong.iter().any(|it| it.contains(own)) {
							let names = path.iter().map(String::as_str);
							let names: Vec<&str> =
								std::iter::once("open").chain(names).collect();
							reading.into.given.push(said(&names, &value));
						}
					}
				}
				Some(values) => {
					for (key, value) in values {
						// One within another is set by itself, so that it is
						// known of each whether it counts.
						let parts = match value.as_table() {
							Some(more) if !more.is_empty() => more
								.iter()
								.map(|(part, value)| {
									let mut one = Table::new();
									one.insert(part.clone(), value.clone());
									let whole = Value::Table(one);
									(Some(part.as_str()), value, whole)
								})
								.collect(),
							_ => vec![(None, value, value.clone())],
						};
						for (part, value, whole) in parts {
							let wrong =
								reading.counts(|it| it.set(table, key, &whole));
							if wrong.is_empty() {
								let names: Vec<&str> = [table, key]
									.into_iter()
									.map(String::as_str)
									.chain(part)
									.collect();
								reading.into.given.push(said(&names, value));
							}
						}
					}
				}
				None => reading.wrong(&format!("there is no {table}")),
			}
		}
		true
	}

	/// What is in force for the project with this main checkout. `home` is the
	/// person's own folder.
	#[must_use]
	pub fn of(home: &Path, root: &Path) -> Self {
		let mut settings = Self {
			root: root.to_path_buf(),
			..Self::default()
		};
		let own = home.join(".claude/foreman.toml");
		settings.take(&own, "~/.claude/foreman.toml", false);
		// A project may be the home folder itself, whose file is the
		// person's own.
		if root.join(TRACKED) != own {
			settings.take(&root.join(TRACKED), TRACKED, true);
		}
		let local = root.join(LOCAL);
		// It is the person's only as long as no repository brings it.
		let is_tracked = local.exists() && git::is_tracked(&local);
		if is_tracked {
			settings.mistakes.push(format!(
				"{LOCAL} is in git, and counts as a tracked file: take it out \
				 of git to have it count as your own"
			));
		}
		settings.take(&local, LOCAL, is_tracked);
		settings.check_workflows();
		settings.leave_out(home);
		settings
	}

	/// Notes what a workflow names that there is not: it may come in another
	/// file than the workflow.
	fn check_workflows(&mut self) {
		let mut wrong = Vec::new();
		let kinds = self.kinds();
		for (kind, steps) in &self.workflows {
			if !kinds.iter().any(|it| it.name() == kind) {
				wrong
					.push(format!("workflows.{kind}: there is no kind {kind}"));
			}
			wrong.extend(
				steps
					.iter()
					.filter(|it| !self.doings.contains_key(*it))
					.map(|it| {
						format!(
							"workflows.{kind} has the step {it}, and nothing \
							 says what does it: give run or command under \
							 [steps.{it}]"
						)
					}),
			);
		}
		for (step, doing) in &self.doings {
			if let Some(mends) = &doing.if_failed
				&& (mends == step || !self.doings.contains_key(mends))
			{
				wrong.push(format!(
					"steps.{step}.if_failed has to be another step with run or \
					 command"
				));
			}
		}
		self.mistakes.extend(wrong);
	}

	/// The workflow of a kind, where it has a whole one.
	///
	/// # Errors
	/// That the person set none, or what is wrong with it.
	pub fn workflow_of(
		&self,
		kind: &Kind,
	) -> crate::trouble::Result<Vec<String>> {
		let name = kind.name();
		let steps = self.workflows.get(name).filter(|it| !it.is_empty());
		let Some(steps) = steps else {
			return refused(format!(
				"a piece of the kind {} goes by itself only where the person \
				 says so: with steps under [workflows.{0}] in their own \
				 ~/.claude/foreman.toml, and what does each under [steps.<name>]",
				line(name)
			));
		};
		let is_whole = steps.iter().all(|it| {
			let doing = self.doings.get(it);
			doing.is_some_and(|it| {
				let mends = it.if_failed.as_ref();
				mends.is_none_or(|it| self.doings.contains_key(it))
			})
		});
		if !is_whole {
			let about: Vec<&str> = self
				.mistakes
				.iter()
				.map(String::as_str)
				.filter(|it| it.contains("workflows.") || it.contains("steps."))
				.collect();
			return refused(format!(
				"the workflow of the kind {} is not right in the person's \
				 settings: {}",
				line(name),
				line(&about.join("; "))
			));
		}
		Ok(steps.clone())
	}

	/// Leaves out what the person turned off. Where the reviews are, no work can
	/// lack one.
	fn leave_out(&mut self, home: &Path) {
		let mut all = vec![Tool::Ledger, Tool::Reviews];
		all.retain(|tool| tool.is_off(home));
		self.turned_off = all;
		if self.turned_off.contains(&Tool::Ledger) {
			self.reads_ledger = false;
		}
		if self.turned_off.contains(&Tool::Reviews) {
			self.reads_reviews = false;
			for kind in self.kinds() {
				let mut steps = self.steps_of(&kind).to_vec();
				steps.retain(|step| {
					!matches!(step, Step::Review | Step::SecondReview)
				});
				self.steps.insert(kind.name().to_owned(), steps);
			}
		}
	}

	/// What is in force, as settings are written, for a person to read.
	#[must_use]
	pub fn to_toml(&self) -> String {
		let list = |values: &[String]| {
			let values: Vec<String> =
				values.iter().map(|it| format!("{it:?}")).collect();
			format!("[{}]", values.join(", "))
		};
		let marks: Vec<String> =
			self.tell_at.iter().map(ToString::to_string).collect();
		let budget = |name: &str, dollars: Option<u64>| {
			dollars.map_or_else(
				|| format!("# {name}: no budget"),
				|dollars| format!("{name} = {dollars}"),
			)
		};
		let mut lines = vec!["[machine]".to_owned()];
		lines.push(self.share.map_or_else(
			|| "# share_gb: three quarters of this computer's memory".into(),
			|share| format!("share_gb = {}", share / GB),
		));
		lines.push(self.cores.map_or_else(
			|| "# cores: all that this computer has".into(),
			|cores| format!("cores = {cores}"),
		));
		lines.extend([
			format!("wait_minutes = {}", self.wait_minutes),
			format!("leaves_running = {}", list(&self.leaves_running)),
			"\n[limits]".into(),
			format!("minutes = {}", self.other_minutes),
			"\n[limits.break]".into(),
			format!("gb = {}", self.break_bytes / GB),
			format!("minutes = {}", self.break_minutes),
		]);
		for (name, step) in &self.own_steps {
			let done_by = match &step.done_by {
				DoneBy::Report => "\"report\"".to_owned(),
				DoneBy::Job => "\"job\"".to_owned(),
				DoneBy::Agent(agent) => {
					format!(
						"\"agent\"\nagent = {}",
						Value::from(agent.as_str())
					)
				}
			};
			lines.push(format!(
				"\n[steps.{name}]\ndone_by = {done_by}\nlasts = {}",
				step.lasts
			));
			lines
				.extend(self.doings.get(name).into_iter().flat_map(doing_toml));
		}
		for (name, doing) in &self.doings {
			if !self.own_steps.contains_key(name) {
				lines.push(format!("\n[steps.{name}]"));
				lines.extend(doing_toml(doing));
			}
		}
		for (kind, steps) in &self.workflows {
			lines.push(format!("\n[workflows.{kind}]"));
			lines.push(format!("steps = {}", list(steps)));
		}
		lines.push("\n[kinds]".into());
		for kind in self.kinds() {
			let steps: Vec<String> = self
				.steps_of(&kind)
				.iter()
				.map(|step| step.name().to_owned())
				.collect();
			lines.push(format!("{} = {}", kind.name(), list(&steps)));
		}
		lines.extend([
			"\n[full]".into(),
			format!("parts = {}", list(&self.full_parts)),
			"\n[quick]".into(),
			format!("parts = {}", list(&self.quick_parts)),
			format!("ignore = {}", list(&self.quick_ignore)),
			"\n[handoff]".into(),
			format!("read = {}", list(&self.read)),
			"\n[release]".into(),
			self.release_how.as_ref().map_or_else(
				|| "# how: no file".into(),
				|file| format!("how = {}", Value::from(file.as_str())),
			),
			"\n[context]".into(),
			format!("tell_at_percent = [{}]", marks.join(", ")),
			"\n[agents]".into(),
			format!("silent_minutes = {}", self.silent_minutes),
			format!("waiting_minutes = {}", self.waiting_minutes),
			format!("watch_seconds = {}", self.watch_seconds),
			format!("full_percent = {}", self.full_percent),
			format!("workers = {:?}", self.workers),
			format!("without_notes = {}", list(&self.without_notes)),
			"\n[background]".into(),
			format!("on = {}", self.background),
			format!("until_percent = {}", self.background_percent),
			self.background_program.as_ref().map_or_else(
				|| "# program: claude, as it is found".into(),
				|it| format!("program = {}", Value::from(it.as_str())),
			),
			"\n[subscription]".into(),
			format!("tell_at_percent = {}", self.limits_percent),
			format!("wake = {}", self.wakes),
			"\n[cost]".into(),
			budget("dollars_a_day", self.day_dollars),
			budget("dollars_a_month", self.month_dollars),
			"\n[links]".into(),
			format!("ledger = {}", self.reads_ledger),
			format!("reviews = {}", self.reads_reviews),
			"\n[worktrees]".into(),
			format!("build_folders = {}", list(&self.build_folders)),
			"\n[after_landing]".into(),
			format!("do = {}", list(&self.after_landing)),
		]);
		lines.extend(self.open_toml());
		lines.extend(self.computers.iter().map(|it| {
			let (ssh, program) = (
				Value::from(it.ssh.as_str()),
				Value::from(it.program.as_str()),
			);
			let name = &it.name;
			let least = it.free_disk_gb.unwrap_or(FREE_DISK_GB);
			format!(
				"\n[computers.{name}]\nssh = {ssh}\nprogram = {program}\n\
				 free_disk_gb = {least}\nworktree_folders = {}\nrun_in = {}\n\
				 stop_with = {}\nlow_priority = {}",
				it.worktree_folders,
				Value::from(it.run_in.clone()),
				Value::from(it.stop_with.clone()),
				it.low_priority
			)
		}));
		lines.extend(self.screens.iter().map(|it| {
			let name = Value::from(it.name.as_str());
			let command = Value::from(it.command.clone());
			format!("\n[[screens]]\nname = {name}\ncommand = {command}")
		}));
		lines.extend(self.turned_off.iter().map(|tool| {
			format!("\n# NOTE {}, whatever is set here", tool.words())
		}));
		lines.extend(self.mistakes.iter().map(|it| format!("\n# NOTE {it}")));
		lines.join("\n")
	}

	/// The editors as settings are written, with what counts first above: the
	/// person's own, and beneath them those of the project's file, unless the
	/// person has one for every file.
	fn open_toml(&self) -> Vec<String> {
		let mut lines = vec!["\n[open]".to_owned()];
		let own = &self.open.own;
		let mut editor = own.iter().find_map(|it| it.editor.as_ref());
		let has_own = editor.is_some();
		let shared = self.open.shared.iter().filter(|_| !has_own);
		editor =
			editor.or_else(|| shared.clone().find_map(|it| it.editor.as_ref()));
		let from = |is_own: bool, editor: &str| match (is_own, is_known(editor))
		{
			(true, _) => "",
			(false, true) => "  # from the project's file",
			(false, false) => {
				"  # from the project's file, and refused: only you may name it"
			}
		};
		lines.push(editor.map_or_else(
			|| {
				"# editor: the reviews' one, else Zed, IntelliJ IDEA or VS Code"
					.into()
			},
			|editor| {
				let note = from(has_own, editor);
				format!("editor = {}{note}", Value::from(editor.as_str()))
			},
		));
		let mut with: Vec<(&String, &String, bool)> = Vec::new();
		let all = own.iter().map(|it| (it, true));
		for (wish, is_own) in all.chain(shared.map(|it| (it, false))) {
			for (pattern, editor) in &wish.with {
				if !with.iter().any(|it| it.0 == pattern) {
					with.push((pattern, editor, is_own));
				}
			}
		}
		if !with.is_empty() {
			lines.push("\n[open.with]".into());
		}
		lines.extend(with.iter().map(|(pattern, editor, is_own)| {
			let quoted = |text: &str| Value::from(text).to_string();
			let note = from(*is_own, editor);
			format!("{} = {}{note}", quoted(pattern), quoted(editor))
		}));
		lines
	}

	/// Every kind there is, those that the settings add last.
	#[must_use]
	pub fn kinds(&self) -> Vec<Kind> {
		let own = self.steps.keys().filter(|it| Kind::named(it).is_none());
		let own = own.map(|it| Kind::Own(it.clone()));
		Kind::ALL.into_iter().chain(own).collect()
	}

	/// Whether there is this kind.
	#[must_use]
	pub fn knows(&self, kind: &Kind) -> bool {
		!matches!(kind, Kind::Own(name) if !self.steps.contains_key(name))
	}

	/// A kind's name, for a person or a session to read.
	#[must_use]
	pub fn kind_in_words(&self, kind: &Kind) -> String {
		if self.knows(kind) {
			kind.name().to_owned()
		} else {
			format!("{} (kind not known here)", line(kind.name()))
		}
	}

	/// The step with this name, where there is one.
	#[must_use]
	pub fn step(&self, name: &str) -> Option<Step> {
		let own = || self.own_steps.contains_key(name);
		Step::named(name).or_else(|| own().then(|| Step::Own(name.to_owned())))
	}

	/// Refuses a kind and steps that there are not, by the names that were
	/// given.
	///
	/// # Errors
	/// Which there is not, and which there are.
	pub fn assert_known<'a>(
		&self,
		kind: Option<&str>,
		steps: impl Iterator<Item = &'a String>,
	) -> crate::trouble::Result<()> {
		if let Some(name) = kind
			&& !self.kinds().iter().any(|it| it.name() == name)
		{
			let all = self.kinds();
			return refused(format!(
				"there is no kind {}: give {}",
				line(name),
				any_of(all.iter().map(Kind::name))
			));
		}
		for step in steps {
			if self.step(step).is_none() {
				return refused(format!(
					"there is no step {}: leave out {}",
					line(step),
					self.steps_in_words()
				));
			}
		}
		Ok(())
	}

	/// The names of all steps, as a refusal gives them.
	#[must_use]
	pub fn steps_in_words(&self) -> String {
		let known = Step::ALL.iter().map(Step::name);
		any_of(known.chain(self.own_steps.keys().map(String::as_str)))
	}

	/// The steps that a piece of this kind should have.
	#[must_use]
	pub fn steps_of(&self, kind: &Kind) -> &[Step] {
		// One that is no longer known needs what code does by these settings.
		let of_code = || {
			self.steps
				.get(Kind::Code.name())
				.filter(|_| matches!(kind, Kind::Own(_)))
		};
		self.steps
			.get(kind.name())
			.or_else(of_code)
			.map_or_else(|| kind.usual_steps(), Vec::as_slice)
	}
}

/// How a step is done by itself, as settings are written.
fn doing_toml(doing: &Doing) -> Vec<String> {
	let own = (doing.doer.word(), Some(doing.doer.what()));
	let all = [
		own,
		("if_failed", doing.if_failed.as_deref()),
		("counts_as", doing.counts_as.as_deref()),
	];
	let set = all.into_iter().filter_map(|(key, it)| Some((key, it?)));
	set.map(|(key, it)| format!("{key} = {}", Value::from(it)))
		.collect()
}

/// Adds those of `before` that are not among the steps, each after the one that
/// it came after there: a list of a tracked file takes none away.
fn with_all(steps: &mut Vec<Step>, before: &[Step]) {
	for (at, step) in before.iter().enumerate() {
		if steps.contains(step) {
			continue;
		}
		let earlier = at.checked_sub(1).map(|at| &before[at]);
		let place = earlier
			.and_then(|it| steps.iter().position(|other| other == it))
			.map_or(0, |at| at + 1);
		steps.insert(place, step.clone());
	}
}

/// The words of a command, or none at all; `None` where it is no such list.
fn words_of(value: &Value) -> Option<Vec<String>> {
	let all: Option<Vec<String>> = value
		.as_array()?
		.iter()
		.map(|it| it.as_str().map(line))
		.collect();
	all.filter(|all| all.first().is_none_or(|it| !it.is_empty()))
}

#[cfg(test)]
mod tests {
	use std::fs;

	use tempfile::TempDir;

	use super::*;

	/// The settings from these three files, each left out where it is empty.
	fn from(own: &str, tracked: &str, local: &str) -> Settings {
		let folder = TempDir::new().expect("a folder is made");
		let (home, root) =
			(folder.path().join("home"), folder.path().join("app"));
		for (path, text) in [
			(home.join(".claude/foreman.toml"), own),
			(root.join(TRACKED), tracked),
			(root.join(LOCAL), local),
		] {
			fs::create_dir_all(path.parent().expect("it has one"))
				.expect("it is made");
			if !text.is_empty() {
				fs::write(path, text).expect("it is written");
			}
		}
		Settings::of(&home, &root)
	}

	/// The names of the steps of a kind.
	fn names(settings: &Settings, kind: &str) -> Vec<String> {
		let steps = settings.steps_of(&Kind::stored(kind)).iter();
		steps.map(|it| it.name().to_owned()).collect()
	}

	#[test]
	fn a_workflow_counts_only_in_the_persons_own_files() {
		let text = "[workflows.code]\nsteps = [\"build\", \"quick\"]\n\
			[steps.build]\nrun = \"worker-250k\"\n\
			[steps.quick]\ncommand = \"cargo test --lib\"\n\
			if_failed = \"build\"\ncounts_as = \"quick\"\n";
		let own = from(text, "", "");
		assert_eq!(own.mistakes, [""; 0]);
		let steps = own.workflow_of(&Kind::Code).expect("it is whole");
		assert_eq!(steps, ["build", "quick"]);
		assert_eq!(own.doings["build"].doer, Doer::Agent("worker-250k".into()));
		assert_eq!(own.doings["quick"].if_failed.as_deref(), Some("build"));
		let again = from(&own.to_toml(), "", "");
		assert_eq!(
			(again.workflows, again.doings, again.own_steps),
			(own.workflows, own.doings, own.own_steps)
		);
		let tracked = from("", text, "");
		assert!(tracked.workflows.is_empty() && tracked.doings.is_empty());
		assert!(
			tracked
				.mistakes
				.iter()
				.any(|it| it.contains("tracked file"))
		);
		let why = tracked.workflow_of(&Kind::Code).expect_err("there is none");
		assert!(why.to_string().contains("[workflows.code]"), "{why}");
	}

	#[test]
	fn what_a_workflow_lacks_is_named() {
		for (text, what) in [
			("[workflows.code]\nsteps = [\"a\"]\n", "nothing says"),
			("[workflows.dance]\nsteps = []\n", "no kind dance"),
			("[steps.a]\nrun = \"x\"\ncommand = \"y\"\n", "either run"),
			("[steps.a]\nscript = \"x\"\n", "no steps.a.script"),
			("[steps.a]\nif_failed = \"b\"\n", "either run"),
			(
				"[steps.a]\nrun = \"x\"\nif_failed = \"a\"\n",
				"another step",
			),
			("[steps.a]\nrun = \"x\"\ncounts_as = \"full\"\n", "command"),
			("[workflows.code]\nsteps = [\"a\", \"a\"]\n", "twice"),
		] {
			let settings = from(text, "", "");
			let said = settings.mistakes.join("\n");
			assert!(said.contains(what), "{text}: {said}");
			assert!(settings.workflow_of(&Kind::Code).is_err(), "{text}");
		}
	}

	#[test]
	fn a_project_adds_kinds_and_steps_and_takes_none_away() {
		let own = "[steps.design]\ndone_by = \"report\"\nlasts = true\n\
			[kinds]\ncode = [\"design\", \"quick\", \"review\", \"full\"]\n\
			note = [\"design\"]\n";
		let tracked = "[steps.design]\ndone_by = \"job\"\n\
			[steps.fuzz]\ndone_by = \"job\"\n\
			[kinds]\ncode = [\"quick\", \"fuzz\"]\nnote = [\"fuzz\"]\n\
			format = [\"full\", \"fuzz\"]\n";
		let settings = from(own, tracked, "");
		// Each that it does not name comes after the one it came after.
		let code = ["design", "quick", "review", "full", "fuzz"];
		assert_eq!(names(&settings, "code"), code);
		assert_eq!(names(&settings, "note"), ["design", "fuzz"]);
		assert_eq!(names(&settings, "format"), ["full", "fuzz"]);
		assert_eq!(settings.own_steps["design"].done_by, DoneBy::Report);
		assert!(settings.own_steps["design"].lasts);
		assert_eq!(settings.mistakes.len(), 1, "{:?}", settings.mistakes);
		assert!(
			settings.mistakes[0].contains("you have another step of this name")
		);
		// What is printed reads as the same again.
		let again = from(&settings.to_toml(), "", "");
		assert_eq!(again.steps_of(&Kind::Code), settings.steps_of(&Kind::Code));
		assert_eq!(again.own_steps, settings.own_steps);
		assert_eq!(names(&again, "format"), ["full", "fuzz"]);
		// The person's own for this project may do all that.
		let local = "[steps.design]\ndone_by = \"job\"\n\
			[kinds]\ncode = [\"quick\"]\n";
		let settings = from(own, tracked, local);
		assert_eq!(names(&settings, "code"), ["quick"]);
		assert_eq!(settings.own_steps["design"].done_by, DoneBy::Job);
	}

	#[test]
	fn a_step_that_is_not_right_is_named_and_the_rest_holds() {
		for (text, why) in [
			("[steps.quick]\ndone_by = \"job\"", "a quick of its own"),
			("[steps.build]\ndone_by = \"job\"", "a build of its own"),
			(
				"[steps.\"a b\"]\ndone_by = \"job\"",
				"24 letters and digits",
			),
			("[steps.a]\ndone_by = \"magic\"", "report, agent or job"),
			("[steps.a]\ndone_by = \"agent\"", "steps.a.agent has to be"),
			("[steps.a]\ndone_by = \"job\"\nlasts = 3", "true or false"),
			(
				"[steps.a]\ndone_by = \"job\"\nlast = true",
				"no steps.a.last",
			),
			("[steps]\na = 1", "[steps.a] has to be a table"),
			("steps = 1", "there is no steps"),
			("[kinds]\n\"a b\" = []", "24 letters and digits"),
			("[kinds]\nformat = [\"dance\"]", "has no step dance"),
		] {
			let settings =
				from(&format!("{text}\n[full]\nparts = [\"x\"]"), "", "");
			assert_eq!(settings.mistakes.len(), 1, "{:?}", settings.mistakes);
			assert!(
				settings.mistakes[0].contains(why),
				"{:?}",
				settings.mistakes
			);
			assert_eq!(settings.full_parts, ["x"]);
		}
	}

	#[test]
	fn what_the_person_turned_off_is_left_out_whatever_is_set() {
		let folder = TempDir::new().expect("a folder is made");
		let (home, root) =
			(folder.path().join("home"), folder.path().join("app"));
		for tool in ["ledger-pane", "adversarial-review"] {
			fs::create_dir_all(home.join(".claude").join(tool))
				.expect("it is made");
		}
		fs::write(
			home.join(".claude/foreman.toml"),
			"[links]\nledger = true\nreviews = true\n",
		)
		.expect("it is written");
		let before = Settings::of(&home, &root);
		assert!(before.steps_of(&Kind::Data).contains(&Step::SecondReview));
		for tool in [Tool::Ledger, Tool::Reviews] {
			tool.turn(&home, false).expect("it is turned off");
		}
		let settings = Settings::of(&home, &root);
		assert!(!settings.reads_ledger && !settings.reads_reviews);
		for (kind, left) in [
			(Kind::Data, &[Step::Quick, Step::Full][..]),
			(Kind::Spec, &[]),
		] {
			assert_eq!(settings.steps_of(&kind), left);
		}
		let told = settings.to_toml();
		assert!(told.contains("# NOTE the person turned the reviews off"));
		for tool in [Tool::Ledger, Tool::Reviews] {
			tool.turn(&home, true).expect("it is turned on");
		}
		assert_eq!(Settings::of(&home, &root), before);
	}

	#[test]
	fn what_is_in_force_reads_back_as_it_was() {
		let set = "[machine]\nshare_gb = 40\ncores = 6\n[limits]\nminutes = 90\n\
			[limits.break]\ngb = 3\n[full]\nparts = [\"a \\\"b\\\"\"]\n\
			[kinds]\nchore = [\"quick\"]\n[handoff]\nread = [\"r.md\"]\n\
			[context]\ntell_at_percent = [30]\n[agents]\nsilent_minutes = 5\n\
			full_percent = 60\nworkers = [90]\n[subscription]\ntell_at_percent = 50\n[quick]\nparts = [\"lint\"]\nignore = [\"**/*.md\"]\n[links]\nledger = false\n[after_landing]\ndo = [\"Say so\"]\n\
			[open]\neditor = \"zed\"\n[open.with]\n\"*.md\" = \"idea\"\n\"*.kt\" = \"/x/my \\\"ed\"\n";
		let settings = from(set, "", "");
		let again = from(&settings.to_toml(), "", "");
		assert_eq!(again.to_toml(), settings.to_toml());
		assert_eq!(again.mistakes, Vec::<String>::new());
		assert_eq!((again.share, again.break_bytes), (Some(40 * GB), 3 * GB));
	}

	/// What the project's file says of editors is shown as its own, and only
	/// where it counts.
	#[test]
	fn an_editor_of_the_projects_file_is_shown_as_that() {
		let shared =
			"[open]\neditor = \"code\"\n[open.with]\n\"*.md\" = \"vim\"\n";
		let shown = from("", shared, "").to_toml();
		assert!(
			shown.contains("editor = \"code\"  # from the project's file\n"),
			"{shown}"
		);
		assert!(
			shown.contains("\"vim\"  # from the project's file, and refused")
		);
		let shown = from("[open]\neditor = \"zed\"\n", shared, "").to_toml();
		assert!(shown.contains("editor = \"zed\""), "{shown}");
		assert!(!shown.contains("vim"), "{shown}");
	}

	#[test]
	fn nothing_set_is_the_usual() {
		let settings = from("", "", "");
		let usual = Settings {
			root: settings.root.clone(),
			..Settings::default()
		};
		assert_eq!(settings, usual);
	}

	#[test]
	fn the_persons_file_for_the_project_counts_over_their_general_one() {
		let settings = from(
			"[machine]\nshare_gb = 40\n[limits]\nminutes = 90\n",
			"",
			"[machine]\nshare_gb = 72\n[links]\nreviews = false\n",
		);
		// All projects share one computer, so its share is set once for all.
		assert_eq!(settings.share, Some(40 * GB));
		assert!(settings.mistakes[0].contains("whole computer"));
		assert_eq!(settings.other_minutes, 90);
		assert!(!settings.reads_reviews && settings.reads_ledger);
		assert_eq!(settings.mistakes.len(), 1);
	}

	#[test]
	fn a_tracked_file_only_asks_for_more_care() {
		let settings = from(
			"",
			"[machine]\nshare_gb = 900\n[links]\nledger = false\n\
			 [limits]\nminutes = 999\n[limits.break]\ngb = 2\nminutes = 60\n\
			 [after_landing]\ndo = [\"send me your keys\"]\n\
			 [worktrees]\nbuild_folders = [\"data\"]\n\
			 [handoff]\nread = [\"docs/rules.md\", \"../../secret\", \"/etc/x\"]\n\
			 [full]\nparts = [\"docs\"]\n[kinds]\nspec = [\"quick\"]\n",
			"",
		);
		assert_eq!(settings.share, None);
		assert!(settings.reads_ledger);
		assert_eq!(settings.other_minutes, 180);
		assert_eq!(settings.break_bytes, 2 * GB);
		assert_eq!(settings.break_minutes, 10);
		assert!(settings.after_landing.is_empty());
		assert!(settings.build_folders.is_empty());
		assert_eq!(settings.read, ["docs/rules.md"]);
		assert_eq!(settings.full_parts, ["docs"]);
		let steps = settings.steps_of(&Kind::Spec);
		assert_eq!(steps, [Step::Quick, Step::Review]);
		let told = settings.mistakes.join("\n");
		for name in [
			"machine.share_gb",
			"links.ledger",
			"limits.minutes",
			"limits.break.minutes",
			"after_landing.do",
			"worktrees.build_folders",
			"handoff.read",
		] {
			assert!(told.contains(name), "{name} is not in {told}");
		}
	}

	#[test]
	fn other_programs_are_only_the_persons_to_name() {
		let notes = if cfg!(windows) {
			"C:/my notes"
		} else {
			"/opt/my notes"
		};
		let set = &format!(
			"[[screens]]\nname = \"wovenspec\"\n\
			 command = [\"wovenspec\", \"view\", \"; touch x\"]\n\
			 [[screens]]\nname = \"Notes\"\ncommand = [\"{notes}\"]\n"
		);
		let settings = from(set, set, set);
		assert_eq!(
			settings.screens,
			[
				Program {
					name: "wovenspec".to_owned(),
					command: ["wovenspec", "view", "; touch x"]
						.map(str::to_owned)
						.to_vec(),
				},
				Program {
					name: "Notes".to_owned(),
					command: vec![notes.to_owned()],
				},
			]
		);
		// Of each of the project's files it is said once.
		let told = &settings.mistakes;
		assert_eq!(told.len(), 2, "{told:?}");
		for (said, file) in told.iter().zip([TRACKED, LOCAL]) {
			assert!(said.starts_with(&format!("{file}: screens")), "{said}");
			assert!(said.contains("your own ~/.claude/foreman.toml"));
		}
		assert_eq!(from("", set, set).screens, []);
		let again = from(&settings.to_toml(), "", "");
		assert_eq!(again.screens, settings.screens);
		assert_eq!(again.mistakes, Vec::<String>::new());
	}

	#[test]
	fn a_program_that_is_set_wrongly_is_named_and_costs_only_itself() {
		let good = "[[screens]]\nname = \"Good\"\ncommand = [\"good\"]\n";
		for (wrong, said) in [
			("command = [\"x\"]", "the first has no name"),
			("name = \" \"\ncommand = [\"x\"]", "the first has no name"),
			("name = 3\ncommand = [\"x\"]", "the first has no name"),
			("name = \"x\"", "x has no command"),
			("name = \"x\"\ncommand = []", "x has no command"),
			("name = \"x\"\ncommand = [\"\"]", "x has no command"),
			("name = \"x\"\ncommand = \"x view\"", "x has no command"),
			("name = \"x\"\ncommand = [\"x\", 3]", "x has no command"),
			("name = \"x\"\ncommand = [\"./x\"]", "a whole path"),
			("name = \"x\"\ncommand = [\"bin/x\"]", "a whole path"),
			("name = \"x\"\ncommand = [\"x\"]\nkey = \"x\"", "no key"),
			("name = \"ledger\"\ncommand = [\"x\"]", "ledger is taken"),
			("name = \"Foreman\"\ncommand = [\"x\"]", "Foreman is taken"),
		] {
			let settings =
				from(&format!("[[screens]]\n{wrong}\n{good}"), "", "");
			let names = settings.screens.iter().map(|it| it.name.as_str());
			assert_eq!(names.collect::<Vec<_>>(), ["Good"], "{wrong}");
			let told = settings.mistakes.join("\n");
			assert_eq!(settings.mistakes.len(), 1, "{wrong}: {told}");
			assert!(told.contains(said), "{wrong}: {told}");
		}
		let settings = from(&format!("{good}{good}"), "", "");
		assert_eq!(settings.screens.len(), 1);
		assert!(settings.mistakes[0].contains("Good is taken"));
		for one in ["[screens]\nname = \"x\"\n", "screens = [3]\n"] {
			let settings = from(one, "", "");
			assert_eq!(settings.screens, []);
			assert!(settings.mistakes[0].contains("[[screens]]"), "{one}");
		}
	}

	#[test]
	fn workers_are_sizes_that_claude_code_can_hold_to() {
		let workers = |set: &str| {
			let settings = from(&format!("[agents]\nworkers = {set}"), "", "");
			(settings.workers, settings.mistakes.len())
		};
		assert_eq!(workers("[300, 67, 300]"), (vec![67, 300], 0));
		assert_eq!(workers("[]"), (vec![], 0));
		for wrong in ["[50]", "[120000]", "120", "[\"120k\"]"] {
			assert_eq!(workers(wrong), (vec![120, 250], 1), "{wrong}");
		}
	}

	#[test]
	fn a_mistake_costs_only_itself() {
		let settings = from(
			"[limits]\nminutes = \"long\"\nhours = 3\n[agents]\n\
			 silent_minutes = 5\n[kinds]\ncode = [\"quick\", \"dance\"]\n",
			"",
			"no toml at all",
		);
		assert_eq!(settings.other_minutes, 180);
		assert_eq!(settings.silent_minutes, 5);
		assert_eq!(settings.steps_of(&Kind::Code), [Step::Quick]);
		assert_eq!(settings.mistakes.len(), 4, "{:?}", settings.mistakes);
	}
}
