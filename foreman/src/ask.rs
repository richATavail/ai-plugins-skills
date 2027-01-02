//! What the Claude Code plugin asks for: one JSON object in, one JSON value
//! out.
//!
//! The plugin holds no rules of its own. It passes on what Claude calls its
//! tools with, and what Claude Code tells of the session and its agents, and
//! does what it is answered. The two are delivered together, so an ask may
//! change whenever its use there does. The plugin's integration tests run the
//! two together.

use std::{
	collections::BTreeMap,
	path::{Path, PathBuf},
};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
	agent::{self, Agent, Began},
	agent_notes::{self, NoteKind, Writer},
	approval,
	code::{self, Code},
	costs,
	early::{self, Begun},
	flag, flow,
	follow::{self, Due, End},
	git, happened, install,
	job::JobKind,
	kind::{DoneBy, OwnStep, Step, any_of},
	limits, line as turns,
	link::{
		Link,
		ledger::{self, Decision},
		reviews::Review,
	},
	notes, outcome,
	outcome::{StepReport, StepState},
	page,
	piece::{self, Given, Landing, PieceId, Subject, Which},
	plan, plan_page, project, release, running,
	session::{self, Context},
	settings::Settings,
	spent,
	stage::{Grounds, Stage, Standing},
	state::{self, Asker, Memory, PieceLook, State, Whole},
	store::Store,
	switch::Tool,
	text::{Moment, counted, line},
	trouble::{Result, Trouble, refused},
	worker::own,
	worktrees,
};

/// A call of the tool `plan`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanCall {
	/// What to do.
	action: String,
	/// The plan's name.
	name: Option<String>,
	/// What it is about.
	about: Option<String>,
	/// The rows to add or to change.
	#[serde(default)]
	rows: Vec<plan::Given>,
	/// The one row that it is about.
	row: Option<String>,
	/// More rows that were begun, built or done at once.
	#[serde(default)]
	several: Vec<String>,
	/// The tickets to move.
	#[serde(default)]
	tickets: Vec<String>,
	/// The reason.
	why: Option<String>,
	/// Until what a row is held.
	until: Option<String>,
	/// The decision with which the person approved it.
	decision: Option<String>,
	/// Whether finished rows are shown too.
	#[serde(default)]
	all: bool,
	/// Only rows needed for this are shown.
	target: Option<String>,
	/// The file of an exported plan.
	file: Option<String>,
	/// What to do with a release; to show it where nothing is said.
	step: Option<String>,
	/// Something small that was mended for a release on the way.
	mended: Option<String>,
}

/// What the tool `worker` is called with.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkerCall {
	/// What to do.
	action: String,
	/// The piece that it is to work on.
	piece: Option<String>,
	/// What it does, in a few words.
	name: Option<String>,
	/// What it is told.
	task: Option<String>,
	/// Its type.
	#[serde(rename = "type")]
	kind: Option<String>,
	/// Its model.
	model: Option<String>,
	/// Which one, by its number.
	worker: Option<i64>,
	/// How foreman's own type is told to work: the plugin adds it.
	prompt: Option<String>,
}

/// What a session is told that takes over the work of another.
const TAKEN: &str = "You coordinate the work of another session from now on. \
	This is foreman's state page. Read the files it names under read, then say \
	briefly where things stand and go on.";

/// What the summary of any agent is to keep.
const AGENT_KEEPS: &str = "This is an agent that does one task for another \
	session, and goes on with it after this summary. Keep word for word: the \
	task it was given, with every rule and limit in it, and what it was told \
	since. Keep too: which files it changed and why; what it tried that did not \
	work, and why; what each check or test said, with the path of its log; \
	commands that still run in the background; what it decided; and what is left \
	to do, the next step first. Leave out the contents of files, which it can \
	read again.";

/// What every ask says of who asks.
#[derive(Debug, Deserialize)]
struct Whose {
	/// The Claude session.
	session: String,
	/// The folder it is in.
	folder: PathBuf,
	/// The tokens of its context in use.
	tokens: Option<u64>,
	/// The tokens there is room for.
	window: Option<u64>,
	/// What it knows of the limits of the subscription.
	#[serde(default)]
	limits: Vec<limits::Limit>,
	/// What it has cost, where Claude is billed by use.
	cost: Option<costs::Told>,
	/// Whether it works, and what goes on without it.
	doing: Option<crate::now::Doing>,
	/// How full its agents are at this moment. Without it nobody could say so now.
	#[serde(default)]
	sizes: Vec<Size>,
}

/// An ask, ready to be done.
struct Asking {
	/// The person's own folder.
	home: PathBuf,
	/// The record.
	store: Store,
	/// The project.
	project: String,
	/// The session.
	session: String,
	/// When it was asked.
	now: Moment,
	/// What the session told of its cost.
	cost: Option<costs::Told>,
	/// How full its agents are, as it told with this very ask.
	sizes: Vec<Size>,
}

/// Where the record lies in the person's folder.
#[must_use]
pub fn record(home: &Path) -> PathBuf {
	home.join(".claude/foreman/foreman.db")
}

/// Reads what was given, or says what is wrong with it.
fn read<T: for<'a> Deserialize<'a>>(given: &Value) -> Result<T> {
	T::deserialize(given).map_err(|error| {
		Trouble::Refused(format!("that was not understood: {error}"))
	})
}

/// Does what the plugin asks.
///
/// # Errors
/// Why it was not done, in words for whoever asked.
pub fn answer(home: &Path, what: &str, given: &Value) -> Result<Value> {
	if what == "install" {
		#[derive(Deserialize)]
		struct Install {
			/// Whether only a copy that is there is brought up to date.
			is_update: bool,
		}
		let Install { is_update } = read(given)?;
		let folder = home.join(".claude/foreman/bin");
		let copy =
			install::keep(&folder, is_update).map_err(Trouble::Refused)?;
		return Ok(copy.map_or(
			Value::Null,
			|copy| json!({"path": copy.path, "version": copy.version}),
		));
	}
	if what == "switch" {
		#[derive(Deserialize)]
		struct Switch {
			/// The tool, as the person calls it.
			tool: String,
			/// Whether it is to be on.
			is_on: bool,
		}
		let Switch { tool, is_on } = read(given)?;
		let Some(tool) = Tool::named(&tool) else {
			return refused(format!("{} has no switch", line(&tool)));
		};
		let text = tool
			.turn(home, is_on)
			.map_err(|error| Trouble::Refused(error.to_string()))?;
		return Ok(json!({"text": text}));
	}
	let whose: Whose = read(given)?;
	let path = record(home);
	// Most sessions coordinate nothing, and leave no record behind.
	if what == "tick" && !path.exists() {
		// But for the workers, which are to be there with its first piece.
		let is_start = given.get("is_start") == Some(&Value::Bool(true));
		let workers = is_start.then(|| {
			let project = project::of(&whose.folder).unwrap_or_default();
			Settings::of(home, Path::new(&project)).workers
		});
		return Ok(json!({
			"orchestrates": false, "news": [], "workers": workers,
		}));
	}
	if what == "cost" && !path.exists() {
		return Ok(Value::Null);
	}
	let mut asking = Asking {
		cost: whose.cost,
		sizes: whose.sizes,
		store: Store::open(&path)?,
		home: home.to_owned(),
		project: project::of(&whose.folder)?,
		session: whose.session,
		now: Moment::now(),
	};
	turns::tidy(&mut asking.store, asking.now)?;
	if !whose.limits.is_empty() {
		let known = session::find(asking.store.read(), &asking.session)?;
		let known = known.and_then(|it| it.context).map(|it| it.tokens);
		// Its context has another size with each answer of Claude's.
		let is_fresh = whose.tokens.is_some() && whose.tokens != known;
		limits::take(home, &whose.limits, is_fresh, asking.now);
	}
	asking.take_cost(!whose.limits.iter().all(limits::Limit::is_spending))?;
	// A session is recorded once it has work, or asks for some. One that never
	// coordinates leaves no trace.
	let context = whose
		.tokens
		.zip(whose.window)
		.map(|(tokens, window)| Context { tokens, window });
	let is_known =
		session::find(asking.store.read(), &asking.session)?.is_some();
	if (is_known && what != "ended") || matches!(what, "tool" | "turn" | "take")
	{
		let doing = whose.doing.filter(|_| what != "ended");
		let seen = doing
			.as_ref()
			.and_then(|it| it.look(home, &asking.session, asking.now));
		let write = asking.store.write()?;
		session::seen(
			&write,
			&asking.project,
			&asking.session,
			context,
			asking.now,
		)?;
		let running = running::all(home);
		let its = running.iter().find(|it| it.session_id == asking.session);
		if let Some(name) = its.and_then(running::Running::named) {
			session::name(&write, &asking.session, name)?;
		}
		if let Some(doing) = doing {
			crate::now::take(&write, &asking.session, &doing, seen.as_ref())?;
		}
		write.commit()?;
	}
	match what {
		"tool" => asking.tool(given),
		"agents" => asking.agents(given),
		"starting" => asking.starting(given),
		"unchecked" => asking.unchecked(given),
		// By itself, since it may ask git, the tracker and the ledger: what else
		// there is to tell does not wait for these.
		"landed" => asking.landed(given),
		"told" => {
			#[derive(Deserialize)]
			struct Told {
				/// The handovers whose message the session has.
				ids: Vec<i64>,
				/// What it has heard of its plan, by the names it was given with.
				#[serde(default)]
				plan: Vec<String>,
			}
			let Told { ids, plan } = read(given)?;
			let write = asking.store.write()?;
			crate::handover::has_told(&write, &ids, asking.now)?;
			plan::has_heard(&write, &asking.session, &plan)?;
			write.commit()?;
			Ok(Value::Null)
		}
		"tick" => {
			#[derive(Deserialize)]
			struct Tick {
				/// Whether Claude Code was just started with this session.
				#[serde(default)]
				is_start: bool,
				/// Which agents are at work then: all go on when only the
				/// plugin was loaded again.
				#[serde(default)]
				agents: Vec<String>,
			}
			let Tick { is_start, agents } = read(given)?;
			let mut said =
				asking.tick(context, is_start.then_some(&*agents))?;
			said["toast"] = asking.budget_words()?.into();
			Ok(said)
		}
		// Of a session that coordinates nothing, whose cost counts all the same.
		"cost" => Ok(json!({"toast": asking.budget_words()?})),
		"compacting" => asking.compacting(given),
		"compacted" => asking.compacted(given),
		"agent_compacting" => asking.agent_compacting(given),
		"turn" => asking.turn(given),
		"take" => asking.take(given),
		"ended" => asking.ended(),
		"cut_off" => {
			let settings = Settings::of(home, Path::new(&asking.project));
			if settings.wakes {
				let whose = (&*asking.project, &*asking.session);
				let write = asking.store.write()?;
				crate::waking::cut_off(&write, whose, home, asking.now)?;
				write.commit()?;
			}
			Ok(Value::Null)
		}
		_ => refused(format!("there is no ask {what}")),
	}
}

/// What the tool `piece` is called with.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct PieceCall {
	/// What to do.
	action: String,
	/// Which piece.
	piece: Option<String>,
	/// Which wave, or the one a piece is in.
	wave: Option<String>,
	/// See [`Given::name`].
	name: Option<String>,
	/// See [`Given::kind`].
	kind: Option<String>,
	/// The branch.
	branch: Option<String>,
	/// The folder.
	worktree: Option<String>,
	/// The piece it is to come before.
	before: Option<String>,
	/// See [`Given::tickets`].
	tickets: Option<Vec<String>>,
	/// See [`Given::sections`].
	sections: Option<Vec<String>>,
	/// See [`Given::read`].
	read: Option<Vec<String>>,
	/// See [`Given::waits_for`].
	waits_for: Option<Vec<String>>,
	/// See [`Given::rows`].
	rows: Option<Vec<String>>,
	/// The steps left out, each with why.
	leave_out: Option<BTreeMap<String, String>>,
	/// Why something is dropped, or an older result holds.
	why: Option<String>,
	/// The step whose result holds.
	step: Option<String>,
	/// Its part.
	part: Option<String>,
	/// The commit that something landed as.
	commit: Option<String>,
	/// What to answer on a flag.
	text: Option<String>,
	/// The report on a step that was done.
	report: Option<String>,
	/// What a piece is to do that goes through its steps by itself.
	task: Option<String>,
	/// How foreman's own type of worker is told to work.
	prompt: Option<String>,
}

/// When a follow-up is due, as the tool `follow_up` is told.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct When {
	/// Once this piece or wave has landed.
	lands: Option<String>,
	/// Once this decision is settled.
	settled: Option<String>,
	/// At this time.
	at: Option<String>,
	/// Once this limit starts anew.
	reset: Option<String>,
}

/// What the tool `follow_up` is called with.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FollowCall {
	/// What to do.
	action: String,
	/// What is to be done, or the note.
	what: Option<String>,
	/// The piece it is about.
	piece: Option<String>,
	/// When it is due; at once where it is left out.
	when: Option<When>,
	/// Several PR points or things that are owed at once.
	several: Vec<String>,
	/// The wave it is about.
	wave: Option<String>,
	/// Which one a PR point or something owed takes the place of.
	corrects: Option<i64>,
	/// How something that was owed was settled, or why it is not owed.
	why: Option<String>,
	/// Which follow-up.
	id: Option<i64>,
	/// The decision that approves something for good.
	decision: Option<String>,
}

/// What the tool `state` is called with.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct StateCall {
	/// The one piece to tell of.
	piece: Option<String>,
	/// `context`, `done`, `worktrees` or `tasks`.
	only: Option<String>,
	/// Whether the worktrees are to be counted.
	measure: Option<bool>,
	/// Words to look for among what is done.
	words: Option<String>,
	/// Its wave.
	wave: Option<String>,
	/// Its day.
	day: Option<String>,
	/// How many to pass over.
	from: Option<usize>,
}

/// How full an agent's context is.
#[derive(Debug, Deserialize)]
struct Size {
	/// The agent's ID.
	id: String,
	/// The tokens in use.
	tokens: u64,
	/// The tokens there is room for.
	window: u64,
}

/// What an agent has cost so far.
#[derive(Debug, Deserialize)]
struct AgentCost {
	/// The agent's ID.
	id: String,
	/// Its cost in dollars.
	usd: f64,
}

/// What Claude Code tells of an agent.
#[derive(Debug, Deserialize)]
#[serde(tag = "what", rename_all = "snake_case")]
enum Told {
	/// It began.
	Began {
		/// Its ID.
		id: String,
		/// What it is called.
		#[serde(default)]
		title: String,
		/// What it is told to do.
		#[serde(default)]
		task: String,
		/// Its model.
		model: Option<String>,
		/// The agent that started it.
		parent: Option<String>,
		/// The folder it works in.
		folder: Option<String>,
		/// Its type, `general-purpose`.
		kind: Option<String>,
		/// How many tokens before its limit Claude Code compacts it; `None`
		/// where it does not by itself.
		reserve: Option<u64>,
		/// The window that the person set for all, which counts for it too.
		window: Option<u64>,
		/// Whether it was at work before anybody followed it.
		#[serde(default)]
		is_there: bool,
		/// Whether something of its still runs though its task is over.
		#[serde(default)]
		has_left: bool,
	},
	/// It had ended, and works again.
	Woke {
		/// Its ID.
		id: String,
	},
	/// These gave a sign of life.
	Seen {
		/// Their IDs.
		ids: Vec<String>,
	},
	/// What these have cost so far.
	Costs {
		/// Each of them.
		costs: Vec<AgentCost>,
	},
	/// How full the contexts of these are.
	Sizes {
		/// Each of them.
		sizes: Vec<Size>,
	},
	/// It was compacted.
	Compacted {
		/// Its ID.
		id: String,
		/// How many tokens it held before.
		before: Option<u64>,
	},
	/// It waits for its own background work.
	Waits {
		/// Its ID.
		id: String,
	},
	/// It had handed in, and something of its runs still or no longer.
	Left {
		/// Its ID.
		id: String,
		/// Whether it does.
		is_running: bool,
	},
	/// It ended.
	Ended {
		/// Its ID.
		id: String,
		/// `completed`, `failed` or `stopped`.
		how: String,
		/// Whether it handed in a report.
		has_reported: bool,
		/// The report.
		report: Option<String>,
	},
	/// Its transcript is this file.
	Transcript {
		/// Its ID.
		id: String,
		/// The file.
		path: String,
	},
}

/// A piece's ID as an agent gave it.
fn id_of(text: &str) -> Result<PieceId> {
	PieceId::read(text).map_or_else(
		|| {
			refused(format!(
				"{} is no piece: its ID is written W-12",
				line(text)
			))
		},
		Ok,
	)
}

/// Something that must have been given.
fn wanted(given: Option<String>, what: &str) -> Result<String> {
	given
		.filter(|it| !it.trim().is_empty())
		.map_or_else(|| refused(format!("give {what}")), Ok)
}

/// A piece or a wave by what an agent called it.
fn subject_of(text: &str) -> Subject {
	PieceId::read(text)
		.map_or_else(|| Subject::Wave(line(text)), Subject::Piece)
}

impl Asking {
	/// Who looks at the state.
	fn asker(&self) -> Asker {
		Asker {
			home: self.home.clone(),
			project: self.project.clone(),
			session: Some(self.session.clone()),
			now: self.now,
		}
	}

	/// The state of the work.
	fn look(&mut self, whole: Whole) -> Result<State> {
		let asker = self.asker();
		state::look(&mut self.store, &asker, whole, &mut Memory::default())
	}

	/// Has an agent's size be the one that came with this ask, and else not
	/// known: what the record has of it may be of any time, and what is made of
	/// it here says as of when it is. The record stays as it is.
	fn size_now(&self, agent: &mut Agent) {
		let its = self.sizes.iter().find(|it| it.id == agent.id);
		agent.context = its.map(|it| Context {
			tokens: it.tokens,
			window: it.window,
		});
	}

	/// The page of the state; at its first after a takeover, with what only a
	/// successor needs.
	fn page(&mut self, is_agent: bool, is_first: bool) -> Result<String> {
		let mut state = self.look(Whole::None)?;
		let on_pieces = state.open.iter_mut().flat_map(|it| &mut it.agents);
		for agent in state.agents.iter_mut().chain(on_pieces) {
			self.size_now(agent);
		}
		let mut text = page::text(&state, !is_first && !is_agent);
		if is_agent {
			return Ok(text);
		}
		let write = self.store.write()?;
		let is_new = write.execute(
			"UPDATE sessions SET taken_shown_at = ?2 WHERE id = ?1
				AND taken_from IS NOT NULL AND taken_shown_at IS NULL",
			rusqlite::params![self.session, self.now.0],
		)?;
		if is_new > 0 {
			let more = page::for_successor(&write, &state)?;
			text = format!("{more}\n\n{text}");
		}
		write.commit()?;
		Ok(text)
	}

	/// Refuses a session that would change work it gave to another.
	fn assert_not_given(&self, subject: &Subject) -> Result<()> {
		let read = self.store.read();
		let me = session::find(read, &self.session)?;
		if me.is_none_or(|me| me.given_to.is_none()) {
			return Ok(());
		}
		let whose = match subject {
			Subject::Piece(id) => {
				piece::find(read, &self.project, *id)?.session
			}
			Subject::Wave(name) => {
				piece::find_wave(read, &self.project, name)?.session
			}
		};
		if whose != self.session {
			return refused(format!(
				"the person gave this session's work to another session, which \
				 coordinates {subject} now. Change nothing of it, and tell the \
				 person if they should know something about it"
			));
		}
		Ok(())
	}

	/// Refuses what is not this session's any more to change, once its work was
	/// given to another: a follow-up, something owed, or a PR point.
	fn assert_mine(&self, id: i64, of: notes::Of) -> Result<()> {
		let read = self.store.read();
		let me = session::find(read, &self.session)?;
		let is_given = me.is_some_and(|me| me.given_to.is_some());
		let whose = notes::session_of(read, &self.project, id, of)?;
		if is_given && whose.is_some_and(|it| it != self.session) {
			return refused(
				"the person gave this session's work to another session, and \
				 this follow-up or note with it",
			);
		}
		Ok(())
	}

	/// A call of one of Claude's tools.
	fn tool(&mut self, given: &Value) -> Result<Value> {
		#[derive(Deserialize)]
		struct Call {
			/// The tool.
			tool: String,
			/// What it is called with.
			input: Value,
			/// The agent that calls it; `None` for the session itself.
			agent: Option<String>,
		}
		let Call { tool, input, agent } = read(given)?;
		let is_agent =
			agent.is_some() || own::is_one(self.store.read(), &self.session)?;
		if tool != "state" && is_agent {
			return refused(
				"only the session that coordinates the work changes the \
					 record, and no agent of it. Say in your report what should \
					 be recorded. You can call state, and run your builds and \
					 checks with foreman run",
			);
		}
		let text = match tool.as_str() {
			"state" => self.state(&input, is_agent)?,
			"piece" => self.piece(read(&input)?)?,
			"follow_up" => self.follow_up(read(&input)?)?,
			"worker" => self.worker(read(&input)?)?,
			"plan" => {
				let said = self.plan(read(&input)?)?;
				let whose = (&*self.home, &*self.project);
				if Settings::of(whose.0, Path::new(whose.1)).reads_ledger {
					plan_page::show_on_questions(
						self.store.read(),
						whose,
						self.now,
						&mut plan_page::Kept::default(),
					);
				}
				said
			}
			_ => return refused(format!("there is no tool {tool}")),
		};
		Ok(json!({"text": text}))
	}

	/// The tool `worker`: starts one in the background, tells it something, or
	/// stops it.
	fn worker(&mut self, call: WorkerCall) -> Result<String> {
		let now = self.now;
		let at = (&*self.home, &*self.project);
		let piece = match (call.worker, call.action.as_str()) {
			(Some(id), "tell" | "stop") => {
				own::piece_of(self.store.read(), at.1, id)?
			}
			(_, "start") => call.piece.as_deref().map(id_of).transpose()?,
			_ => None,
		};
		if let Some(id) = piece {
			self.assert_not_given(&Subject::Piece(id))?;
		}
		let id = |id: Option<i64>| {
			id.map_or_else(|| refused("say which worker, by its number"), Ok)
		};
		match call.action.as_str() {
			"start" => {
				let wanted = own::Wanted {
					piece: call.piece.unwrap_or_default(),
					name: call.name.unwrap_or_default(),
					task: call.task.unwrap_or_default(),
					kind: call.kind,
					model: call.model,
					prompt: call.prompt.unwrap_or_default(),
				};
				own::start(&mut self.store, at, &self.session, &wanted, now)
			}
			"tell" => {
				let text = call.task.unwrap_or_default();
				own::tell(&mut self.store, at, id(call.worker)?, &text, now)
			}
			"stop" => {
				let by = Some(&*self.session);
				own::stop(&mut self.store, at, id(call.worker)?, by, now)
			}
			other => refused(format!(
				"action is start, tell or stop, not {}",
				line(other)
			)),
		}
	}

	/// The tool `state`.
	fn state(&mut self, input: &Value, is_agent: bool) -> Result<String> {
		let call: StateCall = read(input)?;
		if let Some(id) = &call.piece {
			let id = id_of(id)?;
			if call.only.as_deref() == Some("tasks") {
				return page::tasks(
					self.store.read(),
					&self.project,
					id,
					call.from.unwrap_or(0),
				);
			}
			let state = self.look(Whole::One(id))?;
			let look = state
				.open
				.iter()
				.chain(&state.finished)
				.find(|look| look.piece.id == id);
			if let Some(look) = look {
				return page::piece(self.store.read(), &state, look);
			}
			// One that the person retired is not among those looked at.
			let piece = piece::find(self.store.read(), &self.project, id)?;
			let search = page::Search {
				words: piece.id.to_string(),
				..page::Search::default()
			};
			return page::done(
				self.store.read(),
				&self.project,
				&search,
				self.now,
			);
		}
		match call.only.as_deref() {
			Some("context") => {
				let me = session::find(self.store.read(), &self.session)?;
				Ok(me.and_then(|me| me.context).map_or_else(
					|| "the size is not known before the first answer".into(),
					Context::words,
				))
			}
			Some("done") => page::done(
				self.store.read(),
				&self.project,
				&page::Search {
					words: call.words.unwrap_or_default(),
					wave: call.wave,
					day: call.day,
					from: call.from.unwrap_or(0),
				},
				self.now,
			),
			Some("worktrees") => worktrees::page(
				self.store.read(),
				&self.home,
				&self.project,
				call.measure.unwrap_or(false),
			),
			Some("tasks") => refused(
				"give the piece whose tasks you want, such as W-12, as piece",
			),
			Some(other) => refused(format!(
				"only is context, done, worktrees or tasks, not {}",
				line(other)
			)),
			None => self.page(is_agent, false),
		}
	}

	/// The tool `piece`.
	fn piece(&mut self, mut call: PieceCall) -> Result<String> {
		// An empty field is one a caller filled without meaning it.
		call.step = call.step.filter(|it| !line(it).is_empty());
		let now = self.now;
		let (project, session) = (self.project.clone(), self.session.clone());
		let whose = (&*project, &*session);
		let is_new = matches!(call.action.as_str(), "start" | "start_wave");
		if is_new && call.piece.is_some() {
			return refused(
				"foreman gives a new piece its ID, and a wave has none: leave \
				 piece out, and take the ID from the answer. For a piece that \
				 is there, use change or go_on. So nothing was started",
			);
		}
		let given = Given {
			name: call.name.clone(),
			kind: call.kind,
			branch: call.branch.clone(),
			worktree: call.worktree.clone(),
			wave: call.wave.clone(),
			before: call.before.as_deref().map(id_of).transpose()?,
			tickets: call.tickets,
			sections: call.sections,
			read: call.read,
			waits_for: call.waits_for,
			rows: call.rows.map(|rows| self.fixed_rows(&rows)).transpose()?,
			left_out: call.leave_out.map(|it| it.into_iter().collect()),
		};
		let settings = Settings::of(&self.home, Path::new(&self.project));
		let left = given.left_out.iter().flatten().map(|(step, _)| step);
		settings.assert_known(given.kind.as_deref(), left)?;
		let subject = match (&call.piece, &call.wave) {
			(Some(id), _) => Some(Subject::Piece(id_of(id)?)),
			(None, Some(name)) => Some(Subject::Wave(line(name))),
			(None, None) => None,
		};
		if let Some(subject) = &subject
			&& !is_new
		{
			self.assert_not_given(subject)?;
		}
		let wanted_subject = || {
			subject.clone().map_or_else(
				|| refused("give the piece, such as W-12, or the wave"),
				Ok,
			)
		};
		let asked = given.waits_for.clone().unwrap_or_default();
		let holding = self.questions_in_words(&asked)?;
		let answer = match call.action.as_str() {
			"start" => {
				let at = (&*self.home, &*project);
				let task = call.task.as_deref();
				let prompt = call.prompt.as_deref().unwrap_or_default();
				let step = call.step.as_deref();
				let write = self.store.write()?;
				let id = piece::start(&write, whose, &given, now)?;
				if let Some(task) = task {
					let said =
						flow::begin(&write, at, id, (task, prompt), step, now)?;
					write.commit()?;
					self.first_step(id)?;
					return Ok(format!("{id} is started. {said}{holding}"));
				}
				let is_first: bool = write.query_row(
					"SELECT COUNT(*) = 1 FROM pieces WHERE session = ?1",
					[&self.session],
					|row| row.get(0),
				)?;
				write.commit()?;
				let workers = if is_first {
					self.workers_in_words()
				} else {
					String::new()
				};
				format!(
					"{id} is started. Name {id} in the task of each agent that \
					 works on it, and that it hands jobs over 5 minutes to \
					 foreman run --then <notes> and ends, unless it is in the \
					 middle of writing{workers}{holding}"
				)
			}
			"start_wave" => {
				// An empty field is one a caller filled without meaning it.
				let [name, wave] = [call.name, call.wave]
					.map(|it| it.filter(|it| !line(it).is_empty()));
				// Either of two would be the ID from then on, so none is picked.
				if let (Some(name), Some(wave)) = (&name, &wave)
					&& line(name) != line(wave)
				{
					return refused(format!(
						"a wave has one name, which everything calls it by \
						 from then on, and two were given: {} and {}. Give \
						 the short one as name, and leave wave out. So \
						 nothing was started",
						line(name),
						line(wave)
					));
				}
				let name = wanted(name.or(wave), "the wave's name")?;
				let branch = wanted(call.branch, "the wave's branch")?;
				let write = self.store.write()?;
				piece::start_wave(
					&write,
					whose,
					(&name, &branch),
					call.worktree.as_deref(),
					now,
				)?;
				write.commit()?;
				format!(
					"wave {} is started. Put a piece into it with change and wave",
					line(&name)
				)
			}
			"change" => {
				let id = id_of(&wanted(call.piece, "the piece")?)?;
				let write = self.store.write()?;
				piece::change(&write, &project, id, &given, now)?;
				let steps = if given.kind.is_some() {
					flow::after_change(&write, (&self.home, &project), id)?
				} else {
					String::new()
				};
				write.commit()?;
				format!("{id} is changed{steps}{holding}")
			}
			"go_on" => {
				let id = id_of(&wanted(call.piece, "the piece")?)?;
				let at = (&*self.home, &*project);
				let task = call.task.as_deref();
				let prompt = call.prompt.as_deref().unwrap_or_default();
				flow::end_stop(&mut self.store, at, id, now)?;
				let seen = flow::look(self.store.read(), at, id)?;
				let write = self.store.write()?;
				let (said, found) = if let Some(task) = task
					&& flow::of(&write, &project, id)?.is_none()
				{
					let step = call.step.as_deref();
					let said =
						flow::begin(&write, at, id, (task, prompt), step, now)?;
					(said, String::new())
				} else {
					let from = (call.step.as_deref(), task);
					let seen = (&seen, false);
					let it = flow::go_on(&write, at, id, from, seen, now)?;
					(it.said, it.found)
				};
				write.commit()?;
				// What was found counts as heard, so it is said either way.
				self.first_step(id)
					.or_else(|why| refused(format!("{why}{found}")))?;
				said + &found
			}
			"stop" => {
				let id = id_of(&wanted(call.piece, "the piece")?)?;
				let why = call.why.as_deref().map(line);
				let why = why.filter(|it| !it.is_empty());
				let why = why.unwrap_or_else(|| "taken over by hand".into());
				self.stop_flow(id, &why)?
			}
			"drop" => {
				let subject = wanted_subject()?;
				if let Subject::Piece(id) = subject
					&& flow::of(self.store.read(), &project, id)?
						.is_some_and(|it| it.state == flow::State::Goes)
				{
					self.stop_flow(id, "the piece is dropped")?;
				}
				let write = self.store.write()?;
				let why = call.why.unwrap_or_default();
				piece::drop(&write, &project, &subject, &why, now)?;
				write.commit()?;
				format!("{subject} is dropped")
			}
			"landed" => self.landed_as(
				&wanted_subject()?,
				&wanted(call.commit, "the commit it landed as")?,
			)?,
			"holds" => self.holds(
				&wanted_subject()?,
				&wanted(call.step, "the step")?,
				call.part.as_deref().unwrap_or_default(),
				call.why.as_deref().unwrap_or_default(),
			)?,
			"did" => self.did(
				id_of(&wanted(call.piece, "the piece")?)?,
				&wanted(call.step, "the step")?,
				&wanted(call.report, "the report")?,
			)?,
			"explain" => {
				let subject = wanted_subject()?;
				let why = call.why.unwrap_or_default();
				let write = self.store.write()?;
				crate::landing::explain(&write, &project, &subject, &why, now)?;
				write.commit()?;
				format!("it is kept with {subject}")
			}
			"answer_flag" => {
				let id = id_of(&wanted(call.piece, "the piece")?)?;
				let text = wanted(call.text, "what to answer, as text")?;
				let write = self.store.write()?;
				flag::say(&write, &project, id, false, &text, now)?;
				write.commit()?;
				format!("the person sees your answer on {id}")
			}
			other => {
				return refused(format!(
					"action is start, start_wave, change, go_on, stop, drop, \
					 landed, holds, did, explain or answer_flag, not {}",
					line(other)
				));
			}
		};
		Ok(answer)
	}

	/// Has the step of a piece begin that comes next, at once: what is wrong with
	/// it is said to whoever asked, and not later.
	fn first_step(&mut self, id: PieceId) -> Result<()> {
		let at = (&*self.home, &*self.project);
		flow::tend_one(&mut self.store, at, id, self.now)?;
		let flow = flow::of(self.store.read(), &self.project, id)?;
		let stopped = flow.filter(|it| it.state == flow::State::Stopped);
		let Some(flow) = stopped else {
			return Ok(());
		};
		let write = self.store.write()?;
		flow::told(&write, &self.project, id, self.now)?;
		write.commit()?;
		refused(format!(
			"{id} is there, and does not go by itself: {}. Once that is right, \
			 have it go on with action go_on",
			flow.why.unwrap_or_default()
		))
	}

	/// Has a piece not go by itself any more, with what is at work on it.
	fn stop_flow(&mut self, id: PieceId, why: &str) -> Result<String> {
		let write = self.store.write()?;
		flow::stop(&write, &self.project, id, why, false, self.now)?;
		write.commit()?;
		let at = (&*self.home, &*self.project);
		let begins = flow::stop_running(&mut self.store, at, id, self.now)?;
		Ok(format!(
			"{id} does not go by itself any more, and {}. What was done stays; \
			 action go_on has it go on",
			if begins {
				"the step that was just beginning is ended as soon as it is \
				 there"
			} else {
				"nobody works on it"
			}
		))
	}

	/// Records what something landed as, where git does not show it.
	fn landed_as(&mut self, subject: &Subject, commit: &str) -> Result<String> {
		let root = PathBuf::from(&self.project);
		let Some(full) = git::commit(&root, commit) else {
			return refused(format!("git knows no commit {}", line(commit)));
		};
		let is_in = git::main_tips(&root)
			.iter()
			.any(|main| git::is_in(&root, &full, main));
		if !is_in {
			return refused(format!(
				"{} is not in the main branch here: pull first, or give the \
				 commit that is",
				line(commit)
			));
		}
		let settings = Settings::of(&self.home, &root);
		let landing = Landing {
			at: self.now,
			commit: full,
			is_told: true,
		};
		let write = self.store.write()?;
		let tip_of = |branch: &str, seen: Option<&String>| {
			git::tip(&root, branch).or_else(|| seen.cloned())
		};
		let (tip, has_follow_ups) = match subject {
			Subject::Piece(id) => {
				let piece = piece::find(&write, &self.project, *id)?;
				let tip = tip_of(&piece.branch, piece.last_commit.as_ref());
				(tip, piece.wave.is_none())
			}
			Subject::Wave(name) => {
				let wave = piece::find_wave(&write, &self.project, name)?;
				(tip_of(&wave.branch, wave.last_commit.as_ref()), true)
			}
		};
		let is_new = piece::land(
			&write,
			&self.project,
			subject,
			&landing,
			tip.as_deref(),
		)?;
		if !is_new {
			return refused(format!("{subject} is finished already"));
		}
		if has_follow_ups {
			state::after_landing(
				&write,
				&self.project,
				&self.session,
				subject,
				&settings,
				self.now,
			)?;
		}
		// The pieces landed with it whose commits are all in its branch.
		let mut left = Vec::new();
		if let Subject::Wave(name) = subject {
			for piece in piece::all(&write, &self.project, Which::Open)? {
				if piece.wave.as_ref() != Some(name) {
					continue;
				}
				let own = tip_of(&piece.branch, piece.last_commit.as_ref());
				let is_with_it = own.as_ref().zip(tip.as_ref()).is_some_and(
					|(own, wave)| {
						*own != piece.base && git::is_in(&root, own, wave)
					},
				);
				if !is_with_it {
					left.push(piece.id.to_string());
					continue;
				}
				let id = Subject::Piece(piece.id);
				piece::land(
					&write,
					&self.project,
					&id,
					&landing,
					own.as_deref(),
				)?;
			}
		}
		write.commit()?;
		if left.is_empty() {
			return Ok(format!("{subject} has landed"));
		}
		Ok(format!(
			"{subject} has landed. Still open, since not all their commits are \
			 in its branch: {}. Say landed of each that did",
			left.join(", ")
		))
	}

	/// Records that a step was done which nothing shows, with its report.
	fn did(&mut self, id: PieceId, step: &str, report: &str) -> Result<String> {
		let settings = Settings::of(&self.home, Path::new(&self.project));
		let own = settings.own_steps.get(step);
		if own.is_none_or(|it| it.done_by != DoneBy::Report) {
			let all = settings.own_steps.iter();
			let all = all.filter(|(_, it)| it.done_by == DoneBy::Report);
			let all = any_of(all.map(|(name, _)| name.as_str()));
			let which = if all.is_empty() {
				"the settings name none that a report shows".to_owned()
			} else {
				format!("give {all}")
			};
			return refused(format!(
				"foreman sees by itself whether {} was done, or there is no \
				 such step: {which}",
				line(step)
			));
		}
		let grounds = Grounds::of(&self.project);
		let piece = piece::find(self.store.read(), &self.project, id)?;
		if !settings
			.steps_of(&piece.kind)
			.iter()
			.any(|it| it.name() == step)
		{
			return refused(format!(
				"{id} is of the kind {}, which has no step {step}",
				settings.kind_in_words(&piece.kind)
			));
		}
		let standing = grounds.piece(&piece, false, self.now);
		let report = self.report_named(standing.worktree.as_deref(), report)?;
		let said = StepReport {
			step: step.to_owned(),
			agent: None,
			report: report.clone(),
			tree: code_now(&grounds, &standing)?.map(|it| it.tree),
			at: self.now,
		};
		let write = self.store.write()?;
		outcome::report(&write, &self.project, id, &said)?;
		write.commit()?;
		Ok(format!(
			"Kept with {id}: {} is done by your word, with {report} as its \
			 report",
			Step::stored(step).title()
		))
	}

	/// A report by what it was named: a decision, a review, or a file of the
	/// piece's worktree or of the project, as the path from there on.
	fn report_named(&self, tree: Option<&Path>, name: &str) -> Result<String> {
		let name = name.trim();
		if name.starts_with("D-") {
			let settings = Settings::of(&self.home, Path::new(&self.project));
			if settings.reads_ledger {
				let ids = [name.to_owned()];
				let read =
					ledger::read(&self.home, &self.project, self.now, &ids);
				let found = read.read();
				if found.is_some_and(|it| {
					it.decisions.iter().any(|one| one.id == name)
				}) {
					return Ok(name.to_owned());
				}
			}
		}
		for folder in tree.into_iter().chain([Path::new(&self.project)]) {
			let path = folder.join(name);
			// Neither by a link nor by its name may it lead out of there.
			let Ok(whole) = path.canonicalize() else {
				continue;
			};
			let Ok(folder) = folder.canonicalize() else {
				continue;
			};
			if whole.is_file()
				&& let Ok(within) = whole.strip_prefix(&folder)
			{
				return Ok(line(&crate::project::written(within)));
			}
		}
		let reviews = crate::link::reviews::read(&self.home, &self.project);
		if reviews
			.read()
			.is_some_and(|all| all.iter().any(|it| it.id == name))
		{
			return Ok(name.to_owned());
		}
		refused(format!(
			"there is no {}: a report is a file of the project, a review or a \
			 decision in the ledger",
			line(name)
		))
	}

	/// Records that an older result still holds.
	fn holds(
		&mut self,
		subject: &Subject,
		step: &str,
		part: &str,
		why: &str,
	) -> Result<String> {
		let settings = Settings::of(&self.home, Path::new(&self.project));
		let Some(step) = settings.step(step) else {
			return refused(format!(
				"there is no step {}: give {}",
				line(step),
				settings.steps_in_words()
			));
		};
		let grounds = Grounds::of(&self.project);
		let standing = match subject {
			Subject::Piece(id) => {
				let read = self.store.read();
				let piece = piece::find(read, &self.project, *id)?;
				if step == Step::Full && piece.wave.is_some() {
					return refused(
						"the full checks are the wave's: say it of the wave",
					);
				}
				grounds.piece(&piece, false, self.now)
			}
			Subject::Wave(name) => {
				let read = self.store.read();
				let wave = piece::find_wave(read, &self.project, name)?;
				grounds.wave(&wave, self.now)
			}
		};
		let code = code_now(&grounds, &standing)?;
		let write = self.store.write()?;
		outcome::hold(
			&write,
			&self.project,
			subject,
			(&step, part),
			code.as_ref(),
			why,
			self.now,
		)?;
		write.commit()?;
		Ok(format!(
			"Noted of {} of {subject}, for the code as it is now: if it passed \
			 on older code, it still holds; if it failed, it stays failed, \
			 with your words beside it",
			step.title()
		))
	}

	/// The tool `follow_up`.
	fn follow_up(&mut self, call: FollowCall) -> Result<String> {
		let now = self.now;
		let (project, session) = (self.project.clone(), self.session.clone());
		let whose = (&*project, &*session);
		let piece = call.piece.as_deref().map(id_of).transpose()?;
		if let Some(id) = piece {
			self.assert_not_given(&Subject::Piece(id))?;
		}
		if let Some(name) = &call.wave {
			self.assert_not_given(&Subject::Wave(line(name)))?;
		}
		let of = match call.action.as_str() {
			"pr_point" => call.corrects.map(|id| (id, notes::Of::Points)),
			"owe" => call.corrects.map(|id| (id, notes::Of::Owed)),
			_ => call.id.map(|id| (id, notes::Of::Owed)),
		};
		if let Some((id, of)) = of {
			self.assert_mine(id, of)?;
		}
		if let Some(id) = call.id {
			let is_owed = notes::owed(self.store.read(), &project)?
				.iter()
				.any(|it| it.id == id);
			if is_owed && matches!(call.action.as_str(), "done" | "drop") {
				let how = if call.action == "done" {
					End::Done
				} else {
					End::Dropped
				};
				let why = call.why.unwrap_or_default();
				let write = self.store.write()?;
				notes::settle(&write, &project, id, (how, &why), now)?;
				write.commit()?;
				return Ok(format!("{id} is not owed any more"));
			}
		}
		match call.action.as_str() {
			"add" => {
				let what = wanted(call.what, "what is to be done, as what")?;
				let when = call.when.unwrap_or_default();
				let due = match (when.lands, when.settled, when.at, when.reset)
				{
					(Some(subject), None, None, None) => {
						Due::Landed(subject_of(&subject))
					}
					(None, Some(decision), None, None) => {
						Due::Settled(decision)
					}
					(None, None, Some(at), None) => {
						let Some(at) = Moment::written(&at) else {
							return refused(
								"at is a time where the person is, such as \
								 2026-12-31T13:00",
							);
						};
						if at <= now {
							return refused(format!(
								"{} is over: it is {} now",
								at.full(),
								now.full()
							));
						}
						Due::At(at)
					}
					(None, None, None, Some(limit)) => {
						let known = limits::known(&self.home, now);
						let (limit, at) = limits::meant(&known, &limit)?;
						Due::Reset {
							limit,
							at,
							is_cut: false,
						}
					}
					(None, None, None, None) => Due::Now,
					_ => {
						return refused(
							"when is one of lands, settled, at and reset",
						);
					}
				};
				let write = self.store.write()?;
				let id = follow::add(&write, whose, piece, &what, &due, now)?;
				write.commit()?;
				Ok(due.wakes_at().map_or_else(
					|| format!("follow-up {id} is kept"),
					|at| {
						format!(
							"follow-up {id} is kept: you get it as a prompt on \
							 {}, if this chat is open then, and else once it is \
							 opened",
							at.full()
						)
					},
				))
			}
			"done" | "drop" => {
				let Some(id) = call.id else {
					return refused("give the follow-up's id, its number");
				};
				let how = if call.action == "done" {
					End::Done
				} else {
					End::Dropped
				};
				let write = self.store.write()?;
				follow::end(&write, &project, id, how, now)?;
				write.commit()?;
				Ok(format!("follow-up {id} is off the page"))
			}
			"pr_point" | "owe" => {
				let is_point = call.action == "pr_point";
				let on = match (piece, call.wave.as_deref()) {
					(Some(_), Some(_)) => {
						return refused("name the piece or the wave, not both");
					}
					(Some(id), None) => Some(Subject::Piece(id)),
					(None, Some(name)) => Some(Subject::Wave(line(name))),
					(None, None) => None,
				};
				let mut all = call.several;
				all.splice(..0, call.what);
				if all.is_empty() {
					return refused("say it, as what, or several as several");
				}
				if call.corrects.is_some() && all.len() > 1 {
					return refused("one corrects another: give only that one");
				}
				let write = self.store.write()?;
				let mut ids = Vec::new();
				for text in &all {
					let add = if is_point { notes::point } else { notes::owe };
					let id = add(
						&write,
						whose,
						on.as_ref(),
						text,
						call.corrects,
						now,
					)?;
					ids.push(id.to_string());
				}
				write.commit()?;
				let noun = if is_point { "PR point" } else { "owed, as" };
				Ok(format!("kept: {noun} {}", ids.join(", ")))
			}
			"pr_points" => {
				let of = match (piece, call.wave.as_deref()) {
					(Some(id), None) => Subject::Piece(id),
					(None, Some(name)) => Subject::Wave(line(name)),
					_ => return refused("name the wave, or one piece"),
				};
				notes::pr_text(self.store.read(), &project, &of)
			}
			"note" => {
				let text = wanted(call.what, "the note, as what")?;
				let write = self.store.write()?;
				follow::note(&write, whose, piece, &text, now)?;
				write.commit()?;
				Ok("the person sees the note".into())
			}
			"approve" => {
				let id = wanted(call.decision, "the decision, such as D-7KQ2")?;
				self.approve(&id)
			}
			other => refused(format!(
				"action is add, done, drop, pr_point, pr_points, owe, note or \
				 approve, not {}",
				line(other)
			)),
		}
	}

	/// A decision as the ledger has it.
	fn decision(&self, id: &str) -> Result<Decision> {
		let named = [id.trim().to_owned()];
		let read = ledger::read(&self.home, &self.project, self.now, &named);
		let decisions = match &read {
			Link::Read(found) => &found.decisions,
			Link::Off => {
				return refused("the person turned the link to the ledger off");
			}
			other => {
				return refused(
					other
						.trouble("the ledger is", "/ledger-terminal")
						.unwrap_or_default(),
				);
			}
		};
		let Some(decision) = decisions.iter().find(|it| it.id == named[0])
		else {
			return refused(format!("the ledger has no decision {}", line(id)));
		};
		Ok(decision.clone())
	}

	/// Keeps a decision as a standing approval, as the ledger has it.
	fn approve(&mut self, id: &str) -> Result<String> {
		let decision = self.decision(id)?;
		let write = self.store.write()?;
		approval::mark(
			&write,
			(&self.project, &self.session),
			&decision,
			self.now,
		)?;
		write.commit()?;
		Ok(format!(
			"{} stands until the person ends it",
			line(&decision.id)
		))
	}

	/// What Claude Code tells of the session's agents.
	fn agents(&mut self, given: &Value) -> Result<Value> {
		#[derive(Deserialize)]
		struct Agents {
			/// It, in the order it happened.
			told: Vec<Told>,
		}
		let Agents { told } = read(given)?;
		if !session::orchestrates(self.store.read(), &self.session)? {
			return Ok(json!({"orchestrates": false}));
		}
		for told in told {
			if let Told::Ended {
				id,
				how,
				has_reported,
				report,
			} = told
			{
				self.end_agent(&id, (&how, has_reported), report)?;
				continue;
			}
			let began = match &told {
				// Of one that is only found at work nobody knows what it began
				// with.
				Told::Began { id, is_there, .. } if !is_there => {
					Some(id.clone())
				}
				_ => None,
			};
			let whose = (&*self.project, &*self.session);
			let write = self.store.write()?;
			match told {
				Told::Began {
					id,
					title,
					task,
					model,
					parent,
					folder,
					kind,
					reserve,
					window,
					is_there,
					has_left,
				} => {
					let known = agent::find(&write, &id)?;
					let has_reported = known.as_ref().is_some_and(|it| {
						it.ended_at.is_some() && it.reported_at.is_some()
					});
					if is_there && has_left && has_reported {
						agent::leaves(&write, &id, true, self.now)?;
						write.commit()?;
						continue;
					}
					if is_there && known.is_some() {
						agent::woke(&write, &id, self.now)?;
						write.commit()?;
						continue;
					}
					let folders = [Path::new(&self.project), &self.home]
						.map(|it| it.join(".claude/agents"));
					let own = kind.as_ref().and_then(|kind| {
						agent::limit_of(kind, &folders, reserve)
					});
					let all = window.zip(reserve);
					let all = all.map(|(it, kept)| it.saturating_sub(kept));
					let compacts_at = own.into_iter().chain(all).min();
					let began = Began {
						id,
						title,
						task,
						model,
						parent,
						folder,
						compacts_at,
						kind,
					};
					agent::began(&write, whose, &began, self.now)?;
				}
				Told::Seen { ids } => agent::seen(&write, &ids, self.now)?,
				Told::Sizes { sizes } => {
					for Size { id, tokens, window } in sizes {
						let size = Context { tokens, window };
						agent::has_size(&write, &id, size)?;
					}
				}
				Told::Costs { costs } => {
					let run = self.cost.map_or(0, |it| it.run);
					for AgentCost { id, usd } in costs {
						costs::take_agent(&write, &id, usd, run)?;
					}
				}
				Told::Compacted { id, before } => {
					let it = (&*id, before);
					agent::compacted(&write, whose.0, it, self.now)?;
				}
				Told::Woke { id } => agent::woke(&write, &id, self.now)?,
				Told::Waits { id } => agent::waits(&write, &id, self.now)?,
				Told::Left { id, is_running } => {
					agent::leaves(&write, &id, is_running, self.now)?;
				}
				Told::Transcript { id, path } => {
					agent::has_transcript(&write, &id, &path)?;
				}
				// Done above.
				Told::Ended { .. } => {}
			}
			write.commit()?;
			if let Some(id) = began {
				self.note_code(&id)?;
			}
		}
		Ok(json!({"orchestrates": true}))
	}

	/// What the piece that is worked on in a folder lacks of its quick checks,
	/// for whoever has just begun a review of it.
	fn unchecked(&mut self, given: &Value) -> Result<Value> {
		#[derive(Deserialize)]
		struct Unchecked {
			/// The folder whose code is reviewed.
			at: PathBuf,
		}
		let Unchecked { at } = read(given)?;
		if !session::orchestrates(self.store.read(), &self.session)? {
			return Ok(json!({"text": null}));
		}
		let Ok(at) = crate::project::real(&at) else {
			return Ok(json!({"text": null}));
		};
		let state = self.look(Whole::Landings)?;
		let is_here = |look: &&PieceLook| {
			let folder = look.standing.worktree.as_ref();
			folder.is_some_and(|it| Path::new(&at).starts_with(it))
		};
		let look = state.open.iter().find(is_here);
		let lacks = look.and_then(|it| Some((it.piece.id, lacks_quick(it)?)));
		let early = match look {
			Some(look) => self.untold_early(look, Begun::Review)?,
			None => Vec::new(),
		};
		let (whats, early): (Vec<_>, Vec<_>) = early.into_iter().unzip();
		if !whats.is_empty() {
			self.note_told(&whats)?;
		}
		let text = lacks.map(|(id, words)| {
			format!(
				"foreman: {id} has {words}. They find in a minute what a review \
				 finds late: have them run now, beside it. Nothing is held up \
				 for them."
			)
		});
		let early = early_words(early).map(|it| format!("foreman: {it}"));
		let all: Vec<String> = text.into_iter().chain(early).collect();
		let text = (!all.is_empty()).then(|| all.join("\n"));
		Ok(json!({"text": text}))
	}

	/// The session's waves that have another commit than when they were last
	/// looked at, each with the name under which that is noted.
	fn moved_waves(&self) -> Result<Vec<(String, String)>> {
		if !session::orchestrates(self.store.read(), &self.session)? {
			return Ok(Vec::new());
		}
		let waves = self.own_waves()?;
		let root = Path::new(&self.project);
		let mut moved = Vec::new();
		for wave in waves {
			let branch = format!("refs/heads/{}", wave.branch);
			let Ok(tip) = git::text(root, &["rev-parse", "--verify", &branch])
			else {
				continue;
			};
			let what = format!("wave {} at {tip}", wave.name);
			if !self.has_told(&what)? {
				moved.push((wave.name, what));
			}
		}
		Ok(moved)
	}

	/// What was merged into its wave without quick checks that count, told once
	/// for each state of it: the long checks of the wave would find it late.
	/// Seen by looking at git once the wave has another commit.
	fn merged_news(&mut self) -> Result<Option<String>> {
		let moved = self.moved_waves()?;
		if moved.is_empty() {
			return Ok(None);
		}
		let state = self.look(Whole::Landings)?;
		let mut lacking = Vec::new();
		let mut early = Vec::new();
		let mut whats = Vec::new();
		for look in &state.open {
			let wave = look.piece.wave.as_ref();
			let is_in = wave
				.is_some_and(|it| moved.iter().any(|(name, _)| name == it))
				&& look.not_in_wave == 0
				&& look.standing.own_tip.is_some();
			let Some(tip) = look.standing.tip.as_ref().filter(|_| is_in) else {
				continue;
			};
			early.extend(self.untold_early(look, Begun::Merge)?);
			let what = format!("{} unchecked at {tip}", look.piece.id);
			if let Some(words) = lacks_quick(look)
				&& !self.has_told(&what)?
			{
				lacking.push(format!("{} has {words}", look.piece.id));
				whats.push(what);
			}
		}
		whats.extend(moved.into_iter().map(|(_, what)| what));
		let (early, more) = early.into_iter().unzip();
		whats.extend::<Vec<String>>(early);
		self.note_told(&whats)?;
		let unchecked = (!lacking.is_empty()).then(|| {
			format!(
				"Merged into its wave without quick checks that count: {}. They \
				 find in a minute what the long checks of the wave find late: \
				 have them run before those, on the wave if you like. Nothing \
				 is held up for them.",
				lacking.join("; ")
			)
		});
		let all: Vec<String> =
			unchecked.into_iter().chain(early_words(more)).collect();
		Ok((!all.is_empty()).then(|| all.join(" ")))
	}

	/// Notes what the session is told once.
	fn note_told(&mut self, whats: &[String]) -> Result<()> {
		let write = self.store.write()?;
		for what in whats {
			write.execute(
				"INSERT OR IGNORE INTO told (session, what) VALUES (?1, ?2)",
				[&self.session, what],
			)?;
		}
		write.commit().map_err(Into::into)
	}

	/// The steps that a piece lacks though a later one was begun, of which the
	/// session was not told: under which name that is noted, and the words.
	fn untold_early(
		&self,
		look: &PieceLook,
		begun: Begun,
	) -> Result<Vec<(String, String)>> {
		let mut all = Vec::new();
		for (step, words) in early::lacking(look, begun) {
			let what = format!("{} early without {step}", look.piece.id);
			if !self.has_told(&what)? {
				all.push((what, words));
			}
		}
		Ok(all)
	}

	/// The session's pieces whose steps have an order, and on which a job or an
	/// agent has begun since they were last looked at: under which name that is
	/// noted, and the piece.
	fn begun_since(
		&self,
		settings: &Settings,
	) -> Result<Vec<(String, PieceId)>> {
		if settings.own_steps.is_empty()
			|| !session::orchestrates(self.store.read(), &self.session)?
		{
			return Ok(Vec::new());
		}
		let mut its =
			piece::all(self.store.read(), &self.project, Which::Open)?;
		its.retain(|it| {
			it.session == self.session && early::has_order(settings, &it.kind)
		});
		let mut moved = Vec::new();
		for piece in its {
			let begun: String = self.store.read().query_row(
				"SELECT (SELECT COALESCE(MAX(id), 0) FROM jobs
						WHERE project = ?1 AND piece = ?2) || ' '
					|| (SELECT COUNT(*) FROM agents
						WHERE project = ?1 AND piece = ?2)",
				rusqlite::params![self.project, piece.id.0],
				|row| row.get(0),
			)?;
			let what = format!("{} begun {begun}", piece.id);
			if begun != "0 0" && !self.has_told(&what)? {
				moved.push((what, piece.id));
			}
		}
		Ok(moved)
	}

	/// What was begun on a piece while a step before it is lacking, told once
	/// for each such step.
	fn begun_news(&mut self) -> Result<Option<String>> {
		let settings = Settings::of(&self.home, Path::new(&self.project));
		let begun = self.begun_since(&settings)?;
		if begun.is_empty() {
			return Ok(None);
		}
		let (mut whats, moved): (Vec<_>, Vec<_>) = begun.into_iter().unzip();
		let state = self.look(Whole::Landings)?;
		let mut words = Vec::new();
		for look in &state.open {
			if moved.contains(&look.piece.id) {
				for (what, it) in self.untold_early(look, Begun::Nothing)? {
					whats.push(what);
					words.push(it);
				}
			}
		}
		self.note_told(&whats)?;
		Ok(early_words(words))
	}

	/// The waves that the session has open.
	fn own_waves(&self) -> Result<Vec<piece::Wave>> {
		let mut waves = piece::waves(self.store.read(), &self.project)?;
		waves.retain(|it| {
			it.session == self.session
				&& it.landed.is_none()
				&& it.dropped.is_none()
		});
		Ok(waves)
	}

	/// Whether the session was told this.
	fn has_told(&self, what: &str) -> Result<bool> {
		Ok(self.store.read().query_row(
			"SELECT EXISTS (SELECT 1 FROM told
				WHERE session = ?1 AND what = ?2)",
			[&*self.session, what],
			|row| row.get(0),
		)?)
	}

	/// An agent is about to start: what is added to its task, if it is to work
	/// on a piece.
	fn starting(&self, given: &Value) -> Result<Value> {
		#[derive(Deserialize)]
		struct Starting {
			/// What it is called.
			title: String,
			/// What it is told to do.
			task: String,
			/// The agent that starts it.
			parent: Option<String>,
			/// The folder it is to work in, where one was given.
			folder: Option<String>,
			/// Its type.
			kind: Option<String>,
		}
		let Starting {
			title,
			task,
			parent,
			folder,
			kind,
		} = read(given)?;
		let settings = Settings::of(&self.home, Path::new(&self.project));
		let its = (kind.as_deref(), parent.as_deref());
		if agent::is_of(self.store.read(), its, &settings.without_notes)? {
			return Ok(json!({"text": null}));
		}
		let began = Began {
			title,
			task,
			parent,
			folder,
			..Began::default()
		};
		let read = self.store.read();
		let piece = agent::piece_for(read, &self.project, &began)?;
		let text = match piece {
			Some(piece) if session::orchestrates(read, &self.session)? => {
				let has = self.has_command();
				let (project, now) = (&self.project, self.now);
				agent_notes::for_next(read, project, piece, has, now)?
			}
			_ => None,
		};
		Ok(json!({"text": text}))
	}

	/// Whether the program lies where agents are told to start it: it does only
	/// for somebody who asked for the terminal view.
	fn has_command(&self) -> bool {
		let copies = self.home.join(".claude/foreman/bin");
		["foreman", "foreman.exe"]
			.iter()
			.any(|it| copies.join(it).exists())
	}

	/// Keeps which code an agent begins with that does a step of its piece: what
	/// changes while it works it may not have seen. By itself, since it asks git.
	fn note_code(&mut self, id: &str) -> Result<()> {
		let settings = Settings::of(&self.home, Path::new(&self.project));
		let Some(agent) = agent::find(self.store.read(), id)? else {
			return Ok(());
		};
		let Some(piece) = agent.piece else {
			return Ok(());
		};
		if own_steps_of(&settings, &agent).next().is_none() {
			return Ok(());
		}
		let piece = piece::find(self.store.read(), &self.project, piece)?;
		let grounds = Grounds::of(&self.project);
		let standing = grounds.piece(&piece, false, self.now);
		// Without it the step is shown as one of code not recorded.
		if let Ok(Some(code)) = code_now(&grounds, &standing) {
			let write = self.store.write()?;
			agent::begins_with(&write, id, &code.tree)?;
			write.commit()?;
		}
		Ok(())
	}

	/// Records that an agent ended, and what it leaves behind on its piece: its
	/// report, or, where it was cut off, the last it said.
	fn end_agent(
		&mut self,
		id: &str,
		(how, has_reported): (&str, bool),
		report: Option<String>,
	) -> Result<()> {
		let project = &*self.project;
		let has_left = has_left_work(&self.store, project, id)?;
		let agent = agent::find(self.store.read(), id)?;
		let settings = Settings::of(&self.home, Path::new(project));
		// Its report would put an end to notes that it was not given.
		let is_apart =
			agent::is_apart(self.store.read(), id, &settings.without_notes)?;
		let on = agent.as_ref().filter(|_| !is_apart);
		let on = on.and_then(|it| Some((it, it.piece?)));
		// One that works without notes may be just whom a step asks for. One that
		// was cut off may leave words too, and has done nothing by them.
		let is_done = has_reported && how == "completed";
		let its = agent.as_ref().filter(|_| is_done);
		let done = match its.and_then(|it| Some((it, it.piece?))) {
			Some(its) => steps_done(&self.store, &settings, project, its)?,
			None => Vec::new(),
		};
		let left = on.and_then(|(agent, piece)| {
			let note = if has_reported {
				(NoteKind::Report, report?)
			} else {
				let told = agent.transcript.as_ref().map(PathBuf::from);
				let file = told.or_else(|| {
					agent_notes::transcript_of(&self.home, &agent.session, id)
				})?;
				(NoteKind::LastWords, agent_notes::last_words(&file)?)
			};
			let by = Writer {
				agent: Some(agent.id.clone()),
				name: Some(line(&agent.title)),
			};
			Some((Subject::Piece(piece), by, note))
		});
		let write = self.store.write()?;
		let told = (how, has_reported);
		agent::ended(&write, project, id, told, has_left, self.now)?;
		for (piece, mut it) in done {
			it.at = self.now;
			outcome::report(&write, project, piece, &it)?;
		}
		if let Some((subject, by, (kind, text))) = &left {
			let whose = (subject, by);
			agent_notes::keep(&write, project, whose, (*kind, text), self.now)?;
		}
		write.commit()?;
		Ok(())
	}

	/// Takes what the session told of its cost. One that a subscription pays
	/// for costs nothing, whatever Claude Code would have it be.
	fn take_cost(&mut self, has_plan: bool) -> Result<()> {
		let whose = (&*self.project, &*self.session);
		if has_plan {
			self.cost = None;
			if costs::has_any(self.store.read(), whose.1)? {
				let write = self.store.write()?;
				costs::forget(&write, whose.1)?;
				write.commit()?;
			}
		} else if let Some(told) = self.cost {
			let write = self.store.write()?;
			costs::take(&write, whose, told, self.now)?;
			write.commit()?;
			// What was not read yet, or cannot be, is read by the next look:
			// what this session said of itself counts without it.
			let _ = spent::glance(&self.home, self.now);
		}
		Ok(())
	}

	/// What this session is to show the person of a budget that is reached,
	/// once.
	fn budget_words(&mut self) -> Result<Option<String>> {
		if self.cost.is_none() {
			return Ok(None);
		}
		let settings = Settings::of(&self.home, Path::new(&self.project));
		let whose = (&*self.project, &*self.session);
		let write = self.store.write()?;
		let news = costs::reached(
			&write, &self.home, whose, "person", &settings, self.now,
		)?;
		write.commit()?;
		Ok((!news.is_empty()).then(|| {
			format!(
				"Your budget for Claude is reached: {}, estimated. Nothing is \
				 stopped.",
				news.join(" · ")
			)
		}))
	}

	/// What the session is to be told now: asked every few seconds.
	fn tick(
		&mut self,
		context: Option<Context>,
		started: Option<&[String]>,
	) -> Result<Value> {
		let me = session::find(self.store.read(), &self.session)?;
		let settings = Settings::of(&self.home, Path::new(&self.project));
		let workers = started.map(|_| settings.workers.clone());
		if me.is_none() {
			return Ok(json!({
				"orchestrates": false, "news": [], "workers": workers,
			}));
		}
		// Whatever was at work when Claude Code ended is no more.
		if let Some(at_work) = started {
			self.end_agents(at_work)?;
			let write = self.store.write()?;
			crate::now::forget_turn(&write, &self.session)?;
			write.commit()?;
		}
		self.end_silent(&settings)?;
		let whose = (&*self.project, &*self.session);
		let mut news: Vec<String> = Vec::new();
		// These ask git, and no other session is to wait for that.
		let at = (&*self.home, &*self.project);
		crate::worker::look(&mut self.store, at, self.now)?;
		own::tend(&mut self.store, at, self.now)?;
		// That may have taken a while.
		flow::tend(&mut self.store, at, Moment::now())?;
		let outdated = crate::stop::outdated(self.store.read(), whose)?;
		// Without it an agent can keep no note, and is not to count as reminded.
		let has_command = self.has_command();
		// Told once that its work went to another.
		let write = self.store.write()?;
		let was_given: Option<String> = {
			let mut asked = write.prepare(
				"UPDATE sessions SET given_told_at = ?2 WHERE id = ?1
					AND given_to IS NOT NULL AND given_told_at IS NULL
				 RETURNING given_to",
			)?;
			let mut rows =
				asked.query(rusqlite::params![self.session, self.now.0])?;
			rows.next()?.map(|row| row.get(0)).transpose()?
		};
		if let Some(to) = was_given {
			let whose = session::find(&write, &to)?
				.map_or_else(|| "next one".into(), |it| it.in_words());
			news.push(format!(
				"The person gave the work you coordinated to another session, \
				 the {whose}. Stop coordinating it: start nothing and change \
				 nothing of it."
			));
			write.commit()?;
			return Ok(json!({
				"orchestrates": false, "is_known": true, "news": news,
				"workers": workers,
			}));
		}
		if !session::orchestrates(&write, &self.session)? {
			return Ok(json!({
				"orchestrates": false, "is_known": true, "news": news,
				"workers": workers,
			}));
		}
		for (piece, text) in flag::untold(&write, whose, self.now)? {
			let it = piece::find(&write, &self.project, piece)?;
			let commit = it.landed.as_ref().map_or_else(
				|| "which did not land".to_owned(),
				|landing| format!("landed as {}", landing.commit),
			);
			news.push(format!(
				"The person flagged {piece} ({}), {commit}: \"{text}\". Answer \
				 them here, and with one line on the flag (piece, action \
				 answer_flag). A decision that comes of it goes to the ledger, \
				 and work that comes of it is a new piece.",
				line(&it.name)
			));
		}
		let (warned, over) =
			crate::handover::news(&write, &self.home, whose, self.now)?;
		news.extend(warned);
		let landed = crate::landing::question(&write, whose, self.now)?;
		let has_landed = landed.is_some();
		news.extend(landed);
		let percent = settings.limits_percent;
		for limit in
			limits::untold(&self.home, &self.session, percent, self.now)
		{
			let left = with_files_left(&write, whose, self.now)?;
			let left = if left.is_empty() {
				"none of them has files that are not committed".to_owned()
			} else {
				format!("with files not committed: {}", left.join(", "))
			};
			let which = if limit.is_spending() {
				"What the person may spend"
			} else {
				"A limit of the person's subscription"
			};
			let leave = limit.resets().map_or_else(String::new, |_| {
				let span = limits::span(&limit.kind);
				format!(
					" Then leave what comes next with foreman's tool follow_up: \
					 action add, what, and when {{reset: \"{}\"}}. You get it \
					 as a prompt once the limit has started anew.",
					span.trim_start_matches("the ")
				)
			});
			news.push(format!(
				"{which} is nearly used up: {}. \
				 It is for all their sessions. Once it is reached, everything \
				 stops until it starts anew: start nothing large that would not be \
				 done by then, and have the agents that work now commit or \
				 write down what they have ({left}). Leave those that wait \
				 alone: a message has all they know loaded again.{leave}",
				limit.words(self.now)
			));
		}
		let wakes = settings.wakes;
		let at = (&*self.home, self.now);
		news.extend(crate::waking::news(&write, whose, at, wakes)?);
		let reached = if self.cost.is_some() {
			costs::reached(
				&write, &self.home, whose, "session", &settings, self.now,
			)?
		} else {
			Vec::new()
		};
		if !reached.is_empty() {
			news.push(format!(
				"The budget that the person set for Claude is reached: {}. It \
				 is an estimate over all their projects and sessions, and \
				 nothing is stopped. Mention it to them in your next answer, \
				 with what this work still has before it: whether it goes on \
				 as planned is theirs to say.",
				reached.join(" · ")
			));
		}
		for agent in agent::silent(&write, whose, &settings, self.now)? {
			let minutes = self.now.seconds_since(agent.seen_at) / 60;
			let piece = agent
				.piece
				.map(|id| format!(" on {id}"))
				.unwrap_or_default();
			news.push(format!(
				"The agent \"{}\"{piece} ({}) has given no sign of life for \
				 {minutes} minutes. See whether it still works.",
				agent.title, agent.id
			));
		}
		news.extend(crate::worker::news(
			&write, whose, &self.home, &settings, self.now,
		)?);
		news.extend(flow::news(&write, whose, self.now)?);
		for agent in agent::often_compacted(&write, whose)? {
			let on = agent.piece.map(|id| format!(" on {id}"));
			let begun = match agent.piece {
				Some(id) => {
					what_is_begun(&write, &self.project, id, agent.began_at)?
				}
				None => None,
			};
			let advice = match (agent.piece, begun) {
				// Which folder it works in is not known then.
				(None, _) => "If what is left of its task stands by itself, \
				              have it finish at a good point and give that to \
				              a fresh agent; else let it go on"
					.to_owned(),
				(_, None) => "Nothing in the worktree has changed since it \
				              began, so what fills it is what it read, and a \
				              fresh agent would have to read that again: let \
				              it go on, and have it write down what it found"
					.to_owned(),
				(_, Some(begun)) => format!(
					"Since it began there {begun}. If what is left stands by \
					 itself, have it finish at a good point and give that to \
					 a fresh agent; else let it go on"
				),
			};
			news.push(format!(
				"The agent \"{}\"{} ({}) has been compacted {} times, as of \
				 {}. {advice}. It goes on by itself, and you are told this \
				 once.",
				agent.title,
				on.unwrap_or_default(),
				agent.id,
				agent.compactions,
				self.now.label(self.now)
			));
		}
		let full = if has_command {
			agent::filled(&write, whose, &settings, self.now)?
		} else {
			Vec::new()
		};
		let remind: Vec<Value> = full
			.iter()
			.filter_map(|agent| {
				let text = agent_notes::reminder(agent, agent.piece?, self.now);
				Some(json!({"id": agent.id, "text": text}))
			})
			.collect();
		let mut asked = write.prepare(&format!(
			"SELECT id, kind, piece, wave, part FROM jobs WHERE project = ?1
				AND ended_by = 'person' AND stop_told_at IS NULL
				AND ended_at IS NOT NULL
				AND NOT EXISTS (SELECT 1 FROM handoffs WHERE job = jobs.id
					AND (notes <> '' OR told_at IS NULL))
				AND NOT {}
				AND (EXISTS (SELECT 1 FROM pieces
						WHERE pieces.project = jobs.project
						AND number = piece AND session = ?2)
					OR EXISTS (SELECT 1 FROM waves
						WHERE waves.project = jobs.project
						AND name = wave AND session = ?2))",
			flow::will_tell_of_stop()
		))?;
		let stopped: Vec<(i64, String)> = asked
			.query_map([whose.0, whose.1], |row| {
				let kind: String = row.get(1)?;
				let piece: Option<u32> = row.get(2)?;
				let part: Option<String> = row.get(4)?;
				let kind = JobKind::named(&kind).map_or_else(
					|| "job".to_owned(),
					|it| it.title_with(part.as_deref(), ""),
				);
				let wave: Option<String> = row.get(3)?;
				let piece = piece
					.map(|id| format!(" of {}", PieceId(id)))
					.or_else(|| wave.map(|it| format!(" of wave {it}")));
				Ok((
					row.get(0)?,
					format!("{kind}{}", piece.unwrap_or_default()),
				))
			})?
			.collect::<rusqlite::Result<_>>()?;
		std::mem::drop(asked);
		for (id, title) in stopped {
			write.execute(
				"UPDATE jobs SET stop_told_at = ?2 WHERE id = ?1",
				rusqlite::params![id, self.now.0],
			)?;
			news.push(format!("The person stopped a job: {title}."));
		}
		for (id, text) in outdated {
			let is_first = write.execute(
				"INSERT OR IGNORE INTO told (session, what) VALUES (?1, ?2)",
				[whose.1, &format!("outdated {id}")],
			)?;
			if is_first > 0 {
				news.push(text);
			}
		}
		let size = context.and_then(|context| {
			session::passed_mark(
				&write,
				&self.session,
				context,
				&settings.tell_at,
			)
			.transpose()
			.map(|mark| mark.map(|_| context))
		});
		let size = size.transpose()?.map(|context| {
			format!(
				"Your context holds {} (as of {}). Choose a moment with nothing \
				 half done, and compact yourself with foreman's tool compact.",
				context.words(),
				self.now.label(self.now)
			)
		});
		write.commit()?;
		if has_landed {
			news.extend(self.questions_at_a_pause(&settings));
		}
		news.extend(self.news_of_taken()?);
		Ok(json!({
			"orchestrates": true, "is_known": true, "news": news, "size": size,
			"over": over,
			// For these agents themselves, and nothing that the session reads.
			"remind": remind,
			// Whether to ask what landed, which asks git: of waves too, whose
			// merges are looked at with it, and of pieces on which something
			// has begun.
			"has_plan": plan::is_open_in(self.store.read(), &self.session)?
				|| !self.own_waves()?.is_empty()
				|| !self.begun_since(&settings)?.is_empty(),
			"workers": settings.workers,
		}))
	}

	/// What a session is told of work that it took over: the page at first, if
	/// the person gave it in the view; and then what the one before waited for.
	fn news_of_taken(&mut self) -> Result<Vec<String>> {
		let mut news = Vec::new();
		let is_new: bool = self.store.read().query_row(
			"SELECT taken_from IS NOT NULL AND taken_shown_at IS NULL
			 FROM sessions WHERE id = ?1",
			[&self.session],
			|row| row.get(0),
		)?;
		if is_new {
			let page = self.page(false, true)?;
			news.push(format!("{TAKEN}\n\n{page}"));
		}
		let formers = session::formers(self.store.read(), &self.session)?;
		if formers.is_empty() {
			return Ok(news);
		}
		let settings = Settings::of(&self.home, Path::new(&self.project));
		let write = self.store.write()?;
		// Another program is asked for these, and not at every look.
		let is_time = write.execute(
			"UPDATE sessions SET asked_ledger_at = ?2 WHERE id = ?1
				AND COALESCE(asked_ledger_at, 0) < ?2 - 20000",
			rusqlite::params![self.session, self.now.0],
		)? > 0;
		write.commit()?;
		let mut told: Vec<(String, String)> = Vec::new();
		if is_time && settings.reads_ledger {
			let read = ledger::read(&self.home, &self.project, self.now, &[]);
			for it in read.read().into_iter().flat_map(|it| &it.decisions) {
				if let Some(answer) = &it.answer
					&& formers.contains(&it.raised_by_session)
				{
					told.push((
						format!("{} {}", it.id, answer.at.0),
						format!(
							"The person answered {} (\"{}\"), which the \
							 session before you asked: \"{}\". Settle it in the \
							 ledger if that answers it.",
							line(&it.id),
							line(&it.title),
							line(&answer.words)
						),
					));
				}
			}
		}
		let jobs: Vec<(i64, String)> = {
			let mut asked = self.store.read().prepare(
				"SELECT jobs.id, CASE WHEN jobs.kind = 'step' THEN jobs.part
						ELSE jobs.kind END || ' of ' || COALESCE(jobs.wave,
						printf('W-%02d', jobs.piece)) || ': '
						|| CASE WHEN jobs.exit = 0 AND jobs.ended_by IS NULL
							THEN 'passed' ELSE 'did not pass' END
				 FROM jobs JOIN sessions AS me ON me.id = ?2
				 JOIN sessions AS former ON former.given_to = me.id
				 LEFT JOIN pieces ON pieces.project = jobs.project
					AND number = jobs.piece
				 LEFT JOIN waves ON waves.project = jobs.project
					AND waves.name = jobs.wave
				 WHERE jobs.project = ?1 AND jobs.began_at IS NOT NULL
					AND NOT EXISTS (SELECT 1 FROM handoffs
						WHERE job = jobs.id)
					AND jobs.asked_at < former.given_at
					AND jobs.ended_at >= former.given_at
					AND COALESCE(pieces.session, waves.session) = ?2",
			)?;
			let rows = asked
				.query_map([&self.project, &self.session], |row| {
					Ok((row.get(0)?, row.get(1)?))
				})?;
			rows.collect::<rusqlite::Result<_>>()?
		};
		told.extend(jobs.into_iter().map(|(id, what)| {
			let words = "A job is over that the session before you started";
			(format!("job {id}"), format!("{words}: {what}."))
		}));
		let write = self.store.write()?;
		for (what, text) in told {
			let is_first = write.execute(
				"INSERT OR IGNORE INTO told (session, what) VALUES (?1, ?2)",
				[&self.session, &what],
			)?;
			if is_first > 0 {
				news.push(text);
			}
		}
		write.commit()?;
		Ok(news)
	}

	/// Refuses to change the plan that went to another session with the work. One
	/// that this session began since is its own.
	fn assert_has_plan(&self, sessions: &[String]) -> Result<()> {
		let read = self.store.read();
		let me = session::find(read, &self.session)?;
		if me.is_some_and(|me| me.given_to.is_some())
			&& plan::of(read, &self.project, sessions)?.is_none()
		{
			return refused(
				"the person gave the work of this session to another, and its \
				 plan with it",
			);
		}
		Ok(())
	}

	/// The rows that a piece is said to work on, by what they are called for
	/// good.
	fn fixed_rows(&self, names: &[String]) -> Result<Vec<String>> {
		if names.is_empty() {
			return Ok(Vec::new());
		}
		let plan = plan::current(
			self.store.read(),
			&self.project,
			std::slice::from_ref(&self.session),
		)?;
		names
			.iter()
			.map(|name| plan.meant(name).map(|row| plan.fixed(row)))
			.collect()
	}

	/// The session's plan with all that is known of it.
	fn plan_look(
		&self,
		sessions: &[String],
	) -> Result<(plan::Look, Vec<String>)> {
		let whose = (&*self.home, &*self.project);
		let found = plan_page::look(
			self.store.read(),
			whose,
			sessions,
			self.now,
			&mut plan_page::Kept::default(),
		)?;
		let Some((look, mut troubles)) = found else {
			let read = self.store.read();
			let others =
				plan_page::of_others(read, &self.project, &self.session)?;
			return refused(others.map_or_else(
				|| {
					"this session has no plan: begin one with action create"
						.to_owned()
				},
				|others| {
					format!(
						"this session has no plan, but the project has: \
						 {others}. Read one with the command foreman plan and \
						 its number. For work that is in none of them begin \
						 one with action create"
					)
				},
			));
		};
		let id = look.plan.id;
		let read = self.store.read();
		troubles.extend(plan_page::not_shown(read, &self.project, id)?);
		Ok((look, troubles))
	}

	/// What the tool `plan` does with a release.
	fn release(&mut self, call: &PlanCall) -> Result<String> {
		let now = self.now;
		let sessions = [self.session.clone()];
		let project = self.project.clone();
		let name = wanted(call.target.clone(), "the release, as target")?;
		let (look, troubles) = self.plan_look(&sessions)?;
		if let Some(what) = &call.mended {
			if call.step.is_some() {
				return refused("give either a step or mended");
			}
			let write = self.store.write()?;
			let plan = plan::current(&write, &project, &sessions)?;
			let whose = (&*project, &plan);
			let name = release::mend(&write, whose, (&name, what), now)?;
			write.commit()?;
			return Ok(format!("kept as mended for {}", line(&name)));
		}
		let mut said = String::new();
		match call.step.as_deref() {
			None | Some("show") => {}
			Some("open") => {
				return refused(
					"only the person opens a closed list again, with c in the \
					 plan of foreman's view. For single rows ask them in the \
					 ledger, by a decision that names the release and the rows",
				);
			}
			Some("close") => {
				let id = wanted(
					call.decision.clone(),
					"the decision by which the person said so",
				)?;
				let decision = self.decision(&id)?;
				let answer = release::yes_of(&decision, &name)?;
				let write = self.store.write()?;
				let plan = plan::current(&write, &project, &sessions)?;
				let how = (release::List::Closed, Some(&decision));
				let whose = (&*project, &plan);
				release::set_list(&write, whose, &name, how, now)?;
				write.commit()?;
				said = format!("By the person's answer \"{answer}\":\n");
			}
			Some("begin") => {
				let write = self.store.write()?;
				let plan = plan::current(&write, &project, &sessions)?;
				release::begin(&write, (&project, &plan), &name, now)?;
				write.commit()?;
			}
			Some("out") => {
				let write = self.store.write()?;
				let name = release::out(&write, &project, &look, &name, now)?;
				write.commit()?;
				return Ok(format!(
					"{} is released. Say done of its rows that only waited for \
					 that",
					line(&name)
				));
			}
			Some(other) => {
				return refused(format!(
					"step is show, close, open, begin or out, not {}",
					line(other)
				));
			}
		}
		// Anew: a step may have changed it.
		let look = if said.is_empty() && call.step.is_none() {
			look
		} else {
			self.plan_look(&sessions)?.0
		};
		let Some(its) = release::look(&look, &name) else {
			return refused(format!(
				"the plan has no release {}: a row goes into one by its target",
				line(&name)
			));
		};
		let settings = Settings::of(&self.home, Path::new(&project));
		let how = settings.release_how.as_deref();
		let is_there = how
			.map(|file| Path::new(&project).join(file))
			.is_some_and(|path| path.is_file());
		said += &plan_page::release(&look, &its, (how, is_there), now);
		for trouble in troubles {
			said += &format!("\n! {trouble}");
		}
		Ok(said)
	}

	/// Creates, changes and shows the plan of the session's work.
	fn plan(&mut self, call: PlanCall) -> Result<String> {
		let now = self.now;
		let sessions = [self.session.clone()];
		let (project, session) = (self.project.clone(), self.session.clone());
		let why = call.why.clone().unwrap_or_default();
		if !matches!(call.action.as_str(), "create" | "import") {
			self.assert_has_plan(&sessions)?;
		}
		for row in &call.rows {
			// Refused where the ledger has no such decision.
			let ids = row.waits_for.clone().unwrap_or_default();
			self.questions_in_words(&ids)?;
		}
		let named = |plan: &plan::Plan, numbers: &[u32]| {
			let names: Vec<String> = numbers
				.iter()
				.filter_map(|number| plan.row(*number))
				.map(|row| match &row.label {
					Some(label) => {
						format!("{label} is {}.{}", plan.id, row.number)
					}
					None => format!("{}.{}", plan.id, row.number),
				})
				.collect();
			names.join(", ")
		};
		Ok(match call.action.as_str() {
			"create" => {
				let write = self.store.write()?;
				let id = plan::create(
					&write,
					(&project, &session),
					&sessions,
					(
						&call.name.unwrap_or_default(),
						&call.about.unwrap_or_default(),
					),
					now,
				)?;
				let added =
					plan::add(&write, &project, &sessions, &call.rows, now)?;
				if let Some(decision) = &call.decision {
					plan::approve(&write, &project, id, decision, now)?;
				}
				let plan = plan::current(&write, &project, &sessions)?;
				let others = plan_page::of_others(&write, &project, &session)?;
				write.commit()?;
				let rows = named(&plan, &added);
				let others = others.map(|others| {
					format!(
						". The project also has {others}: where that is the \
						 same work, ask the person which of the two is to stay"
					)
				});
				format!(
					"{id} is begun with {}: {rows}. Tag pieces with rows, or \
					 name their tickets in the rows{}",
					counted(added.len(), "row"),
					others.unwrap_or_default()
				)
			}
			"add" | "change" => {
				let rows = &call.rows;
				if rows.is_empty() {
					return refused("give the rows, as a list");
				}
				let decision = call.decision.as_deref();
				let decision =
					decision.map(|id| self.decision(id)).transpose()?;
				let write = self.store.write()?;
				let before = plan::current(&write, &project, &sessions)?;
				let done = if call.action == "add" {
					plan::add(&write, &project, &sessions, rows, now)?
				} else {
					let what = (rows.as_slice(), &*why);
					plan::change(&write, &project, &sessions, what, now)?
				};
				let plan = plan::current(&write, &project, &sessions)?;
				let decision = decision.as_ref();
				let both = (&before, &plan);
				release::assert_kept(&write, &project, both, decision, now)?;
				write.commit()?;
				let word = if call.action == "add" {
					"added"
				} else {
					"changed"
				};
				format!("{word}: {}", named(&plan, &done))
			}
			"tickets" => {
				if call.tickets.is_empty() {
					return refused("give the tickets, as a list");
				}
				if call.row.is_none() {
					let (look, _) = self.plan_look(&sessions)?;
					if look.is_blind() {
						return refused(
							"bd did not tell of the plan's tickets, so nobody \
							 knows which lie under an epic of it: try again \
							 once it answers",
						);
					}
					for ticket in &call.tickets {
						if let Some(row) = plan::by_epic(&look, ticket.trim()) {
							return refused(format!(
								"{} lies under an epic of {}: say to which row \
								 it goes",
								line(ticket),
								row.called()
							));
						}
					}
				}
				let what = (&*call.tickets, call.row.as_deref(), &*why);
				let write = self.store.write()?;
				plan::move_tickets(&write, &project, &sessions, what, now)?;
				write.commit()?;
				let to = call.row.map_or_else(
					|| "in no row now".to_owned(),
					|row| format!("in {} now", line(&row)),
				);
				format!("{} {to}", line(&call.tickets.join(", ")))
			}
			"begin" | "built" | "done" | "hold" | "free" | "drop" => {
				let mut rows: Vec<String> = call.row.into_iter().collect();
				let is_for_many =
					matches!(call.action.as_str(), "begin" | "built" | "done");
				if !is_for_many && !call.several.is_empty() {
					return refused("give this of one row at a time, as row");
				}
				rows.extend(call.several);
				if rows.is_empty() {
					return refused("give the row, by its ID or label");
				}
				let (look, troubles) = self.plan_look(&sessions)?;
				let verdict = match call.action.as_str() {
					"begin" => plan::Verdict::Begin,
					"built" => plan::Verdict::Built,
					"done" => plan::Verdict::Done,
					"hold" => plan::Verdict::Hold(plan::Held {
						why: why.clone(),
						until: call.until,
					}),
					"free" => plan::Verdict::Free,
					_ => plan::Verdict::Drop,
				};
				let write = self.store.write()?;
				let mut said = Vec::new();
				for row in &rows {
					said.push(plan::decide(
						&write,
						&project,
						(&look, &sessions),
						(row, &verdict, &why),
						now,
					)?);
				}
				write.commit()?;
				let mut said = said.join(", ");
				for trouble in troubles {
					said += &format!(". But {trouble}");
				}
				said
			}
			"import" => {
				let file = wanted(call.file, "the file, as file")?;
				let path = Path::new(&project).join(&file);
				let Ok(text) = std::fs::read_to_string(&path) else {
					return refused(format!(
						"{} cannot be read",
						path.display()
					));
				};
				let whose = (&*project, &*session);
				let write = self.store.write()?;
				let id = plan::import(&write, whose, &sessions, &text, now)?;
				write.commit()?;
				format!("{id} is there as it was exported")
			}
			"rename" => {
				let write = self.store.write()?;
				let plan = plan::current(&write, &project, &sessions)?;
				let given = (call.name.as_deref(), call.about.as_deref());
				let name = plan::rename(&write, &project, &plan, given, now)?;
				write.commit()?;
				format!("{} is called {name}", plan.id)
			}
			"approve" => {
				let decision = wanted(call.decision, "the ledger's decision")?;
				let write = self.store.write()?;
				let plan = plan::current(&write, &project, &sessions)?;
				plan::approve(&write, &project, plan.id, &decision, now)?;
				write.commit()?;
				format!("{} is approved by {}", plan.id, line(&decision))
			}
			"release" => self.release(&call)?,
			"close" => {
				let write = self.store.write()?;
				let plan = plan::current(&write, &project, &sessions)?;
				plan::close(&write, &project, plan.id, &why, now)?;
				write.commit()?;
				format!("{} is closed", plan.id)
			}
			"show" => {
				let (look, troubles) = self.plan_look(&sessions)?;
				let mut said = match call.row {
					Some(row) => {
						let mut said = plan_page::row(
							self.store.read(),
							(&project, look.plan.id),
							&look,
							&row,
							now,
						)?;
						let number = look.plan.meant(&row)?.number;
						let mut all = look.rows.iter();
						// The person reads the same text, without this.
						if all.any(|it| {
							it.row.number == number && it.as_of.is_some()
						}) {
							said += "\nother trackers: query_ledger has the \
							         ledger look at open ones again";
						}
						said
					}
					None => plan_page::rows(
						&look,
						&plan_page::Wanted {
							all: call.all,
							target: call.target,
						},
					),
				};
				for trouble in troubles {
					said += &format!("\n! {trouble}");
				}
				said
			}
			other => {
				return refused(format!(
					"action is create, add, change, tickets, begin, built, \
					 done, hold, free, drop, release, rename, approve, import, \
					 close or show, not {}",
					line(other)
				));
			}
		})
	}

	/// The person's questions that wait for this session, for a message on
	/// something that landed: its work pauses there.
	fn questions_at_a_pause(&self, settings: &Settings) -> Option<String> {
		settings.reads_ledger.then(|| {
			ledger::take_questions(&self.home, &self.project, &self.session)
		})?
	}

	/// What landed or began. With `gives` the session is told of it now, and gets
	/// the words: those of the plan until it is known to have them, and the rest
	/// once. Without, as while a turn runs, the plan is only brought up to date,
	/// and nothing counts as told: until the turn is over, the session may settle
	/// what it would be asked.
	fn landed(&mut self, given: &Value) -> Result<Value> {
		#[derive(Deserialize)]
		struct Landed {
			/// Whether to give the words.
			#[serde(default = "yes")]
			gives: bool,
		}
		/// What is meant where nothing is said.
		const fn yes() -> bool {
			true
		}
		let Landed { gives } = read(given)?;
		if !gives {
			// What waits from before is to be told though this fails.
			let failed = self.plan_news(false).err().map(|why| why.to_string());
			let waits = self.has_news_waiting()?;
			return Ok(json!({"waits": waits, "failed": failed}));
		}
		let mut plan = None;
		let of_plan = self.plan_news(true).map(|(news, words)| {
			plan = words;
			news
		});
		// What one of them found is noted as told, so that no other may lose
		// it by failing.
		let looks = [of_plan, self.merged_news(), self.begun_news()];
		let (news, failed) = match apart(looks) {
			Err(why) if plan.is_some() => (None, Some(why.to_string())),
			all => all?,
		};
		let told = plan.as_ref().map_or(&[][..], |it| &it.told);
		let waits = self.plan_waits(told)?;
		let plan = plan.map(|it| json!({"text": it.text, "told": it.told}));
		Ok(json!({
			"news": news, "plan": plan, "waits": waits, "failed": failed,
		}))
	}

	/// Whether the session is still to hear something of its plan besides this.
	fn plan_waits(&self, told: &[String]) -> Result<bool> {
		let whose = [self.session.clone()];
		let read = self.store.read();
		let Some(plan) = plan::of(read, &self.project, &whose)? else {
			return Ok(false);
		};
		plan::has_waiting(read, &self.session, plan.id, told)
	}

	/// Whether there may be something to tell of what landed or began. Cheap, as
	/// it is asked every few seconds, and nothing is noted as told by it.
	fn has_news_waiting(&self) -> Result<bool> {
		let whose = [self.session.clone()];
		let read = self.store.read();
		if let Some(plan) = plan::of(read, &self.project, &whose)?
			&& release::has_news(read, (&self.project, plan.id))?
		{
			return Ok(true);
		}
		let settings = Settings::of(&self.home, Path::new(&self.project));
		Ok(self.plan_waits(&[])?
			|| !self.moved_waves()?.is_empty()
			|| !self.begun_since(&settings)?.is_empty())
	}

	/// Brings the session's plan up to date with what landed. Where it `gives`,
	/// also what the session is told: what counts as told from then on, and the
	/// words on the plan, which it gets again until it has heard them.
	fn plan_news(
		&mut self,
		gives: bool,
	) -> Result<(Option<String>, Option<plan::News>)> {
		let sessions = [self.session.clone()];
		let project = self.project.clone();
		let Some(plan) = plan::of(self.store.read(), &project, &sessions)?
		else {
			return Ok((None, None));
		};
		let grounds = Grounds::of(&project);
		let main = grounds.main.join(" ");
		let now = self.now;
		let known = plan::main_of(self.store.read(), &project, plan.id)?;
		// Landings are seen by looking at git: once the main branch has moved,
		// and until nothing in it is held back by a change in its folder or by
		// an agent.
		let looks = known.is_to_be_looked_at(&main, now);
		let mut is_held_back = false;
		if looks {
			let state = self.look(Whole::Landings)?;
			is_held_back = state
				.open
				.iter()
				.map(|look| &look.standing)
				.chain(state.waves.iter().map(|look| &look.standing))
				.any(|it| {
					it.is_merged
						&& !matches!(
							it.stage,
							Stage::Landed(_) | Stage::Dropped(_)
						)
				});
			// What it landed without is judged once the reviews can be read.
			is_held_back |= state.are_reviews_failing
				&& !crate::landing::unjudged(self.store.read(), &project)?
					.is_empty();
		}
		// Whether a tip that was there is not in what there is now. What is gone
		// may also come back.
		let was_moved = looks
			&& known.seen.as_ref().is_some_and(|before| {
				before.split(' ').filter(|tip| !tip.is_empty()).any(|tip| {
					!grounds
						.main
						.iter()
						.any(|now| git::is_in(&grounds.root, tip, now))
				})
			});
		let has_gone =
			!plan::gone(self.store.read(), &project, plan.id)?.is_empty();
		let checks = was_moved || (looks && has_gone);
		let has_news =
			plan::has_news(self.store.read(), &project, plan.id, now)?;
		let is_to_word = gives && self.plan_waits(&[])?;
		let look = if has_news || checks || is_to_word {
			Some(self.plan_look(&sessions)?.0)
		} else {
			None
		};
		// All at once: what is noted as seen is told, or kept to be told.
		let mut said = Vec::new();
		let mut words = None;
		let write = self.store.write()?;
		// The work may have been taken over while the tracker was asked. What
		// was noted here would then reach nobody: the look of whoever has the
		// plan now finds all of it.
		if plan::of(&write, &project, &sessions)?
			.is_none_or(|it| it.id != plan.id)
		{
			return Ok((None, None));
		}
		// Which pieces are of a row is not known without the tickets.
		let is_blind =
			checks && look.as_ref().is_some_and(plan::Look::is_blind);
		if gives {
			said.extend(release::take_news(&write, (&project, plan.id))?);
		}
		if let Some(look) = &look {
			if checks && !is_blind {
				let (tips, its) = (&grounds.main, (look, &sessions[..]));
				plan::gone_from_main(&write, &project, its, tips, now)?;
			}
			plan::landed(&write, &project, (look, &sessions), now)?;
			if gives {
				words = plan::words(&write, &project, look, &self.session)?;
			}
		}
		if looks {
			let kept = plan::Main {
				seen: if is_blind {
					known.seen
				} else {
					Some(main.clone())
				},
				tried: Some(main),
				tried_at: now,
				is_held_back: is_held_back || is_blind,
			};
			plan::keep_main(&write, &project, plan.id, &kept)?;
		}
		write.commit()?;
		let settings = Settings::of(&self.home, Path::new(&project));
		if words.as_ref().is_some_and(|it| it.has_landed) {
			said.extend(self.questions_at_a_pause(&settings));
		}
		let said = (!said.is_empty()).then(|| said.join("\n\n"));
		Ok((said, words))
	}

	/// The questions that a piece is to wait for, by their titles, so that a
	/// wrong number is seen. One that the ledger does not have is refused: it
	/// would hold the piece up for good.
	fn questions_in_words(&self, ids: &[String]) -> Result<String> {
		let settings = Settings::of(&self.home, Path::new(&self.project));
		if ids.is_empty() || !settings.reads_ledger {
			return Ok(String::new());
		}
		let read = ledger::read(&self.home, &self.project, self.now, ids);
		let Some(found) = read.read() else {
			return Ok(String::new());
		};
		let mut names = Vec::new();
		for id in ids {
			let it = found.decisions.iter().find(|it| it.id == id.trim());
			let Some(it) = it else {
				return refused(format!(
					"this project's ledger has no decision {}",
					line(id)
				));
			};
			let settled = if it.settled.is_some() {
				", which is settled"
			} else {
				""
			};
			names.push(format!("{} \"{}\"{settled}", it.id, line(&it.title)));
		}
		Ok(format!(". It waits for {}", names.join(" and ")))
	}

	/// The types of agent that compact at a size of their own, for a session
	/// that has just begun to coordinate and was not offered them yet.
	fn workers_in_words(&self) -> String {
		let settings = Settings::of(&self.home, Path::new(&self.project));
		let names: Vec<String> = settings
			.workers
			.iter()
			.map(|size| format!("foreman:worker-{size}k"))
			.collect();
		if names.is_empty() {
			return String::new();
		}
		format!(
			". For an agent that is to compact at a size of your choice there \
			 are the types {}",
			names.join(", ")
		)
	}

	/// Keeps what the session wants kept when one of its agents compacts.
	fn keep_for(&mut self, id: &str, keep: &str) -> Result<Value> {
		let write = self.store.write()?;
		let agent = agent::find(&write, id.trim())?
			.filter(|it| it.session == self.session && it.ended_at.is_none());
		let Some(mut agent) = agent else {
			return refused(format!(
				"you have no agent {} at work; the state page names them",
				line(id)
			));
		};
		agent::keep(&write, &agent.id, keep.trim())?;
		write.commit()?;
		self.size_now(&mut agent);
		let time = self.now.label(self.now);
		let at = agent
			.size()
			.map_or_else(String::new, |it| format!(" ({it} as of {time})"));
		Ok(json!({"is_for_agent": true, "text": format!(
			"kept for \"{}\"{at}: its summary will hold to this when it \
			 compacts by itself. Nobody can have it compact now. To have it \
			 stop earlier, tell it to finish at a good point, and give the \
			 rest to a fresh agent",
			line(&agent.title)
		)}))
	}

	/// An agent compacts: what its summary is to keep.
	fn agent_compacting(&self, given: &Value) -> Result<Value> {
		#[derive(Deserialize)]
		struct Which {
			/// Its ID.
			id: String,
		}
		let Which { id } = read(given)?;
		let Some(agent) = agent::find(self.store.read(), &id)? else {
			return Ok(Value::Null);
		};
		let mut text = AGENT_KEEPS.to_owned();
		if let Some(id) = agent.piece {
			let piece = piece::find(self.store.read(), &self.project, id)?;
			let folder = piece.worktree.as_deref().unwrap_or("none of its own");
			text += &format!(
				"\nIt works on foreman's piece {id}, {}: branch {}, worktree \
				 {folder}.",
				line(&piece.name),
				piece.branch
			);
		}
		if let Some(keep) = &agent.keep {
			text += "\nThe session that gave it the task wants this kept above \
				all:\n";
			text += keep;
		}
		Ok(json!({"text": text}))
	}

	/// The session asks to be compacted.
	fn compacting(&mut self, given: &Value) -> Result<Value> {
		#[derive(Deserialize)]
		struct Compacting {
			/// What its summary is to keep.
			keep: String,
			/// Whether it knows of what is half done.
			#[serde(default)]
			anyway: bool,
			/// The agent that it is for, in place of the session.
			agent: Option<String>,
		}
		let Compacting {
			keep,
			anyway,
			agent,
		} = read(given)?;
		if keep.trim().is_empty() {
			return refused(
				"say in keep what the summary is to keep: your rules, what you \
				 were about to do, and what is in no file",
			);
		}
		if let Some(id) = agent {
			return self.keep_for(&id, &keep);
		}
		let root = PathBuf::from(&self.project);
		let state = self.look(Whole::None)?;
		let whose = (&*self.project, &*self.session);
		let read = self.store.read();
		let committed_at = |id: PieceId| {
			let piece = piece::find(read, &self.project, id).ok()?;
			// Without commits of its own, the last one is of before.
			let tip = git::tip(&root, &piece.branch)?;
			if git::ahead(&root, &piece.base, &tip) == 0 {
				return None;
			}
			let asked = ["log", "-1", "--format=%ct", &piece.branch, "--"];
			let said = git::text(&root, &asked).ok()?;
			said.parse::<i64>().ok().map(|it| Moment(it * 1000))
		};
		let half = agent::half_done(read, whose, |id| {
			let reviewed =
				state.open.iter().find(|look| look.piece.id == id).and_then(
					|look| look.reviews.iter().map(Review::began).max(),
				);
			committed_at(id).max(reviewed)
		})?;
		if !half.is_empty() && !anyway {
			let named: Vec<String> = half
				.iter()
				.map(|agent| {
					format!(
						"\"{}\" on {}",
						agent.title,
						agent
							.piece
							.map(|it| it.to_string())
							.unwrap_or_default()
					)
				})
				.collect();
			return refused(format!(
				"these agents handed in, and nothing was recorded on their \
				 pieces since: {}. Deal with that first, or call compact again \
				 with anyway: true",
				named.join(", ")
			));
		}
		let write = self.store.write()?;
		session::keep(&write, &self.session, &keep, self.now)?;
		write.commit()?;
		Ok(
			json!({"text": "you are compacted once this turn is over: end it now"}),
		)
	}

	/// The session was compacted, whoever caused it: gives the page to put
	/// before it, or nothing where it coordinates no work.
	fn compacted(&mut self, given: &Value) -> Result<Value> {
		#[derive(Deserialize)]
		struct Compacted {
			/// Who caused it, in Claude Code's word.
			trigger: String,
		}
		let Compacted { trigger } = read(given)?;
		// One that asked for it by foreman's own tool gets the page in any case.
		let has_asked = trigger == "plugin";
		if !has_asked
			&& !session::orchestrates(self.store.read(), &self.session)?
		{
			return Ok(Value::Null);
		}
		let write = self.store.write()?;
		let how = match trigger.as_str() {
			"auto" => "by itself",
			"manual" => "by the person",
			_ => "by its own wish",
		};
		// What was settled since the compaction before this one belongs on the
		// page, so that the time of this one is set once the page is made.
		let before = session::find(&write, &self.session)?
			.and_then(|me| me.compacted_at);
		session::compacted(
			&write,
			&self.project,
			&self.session,
			how,
			self.now,
		)?;
		session::set_compacted_at(&write, &self.session, before)?;
		write.commit()?;
		let text = self.page(false, true)?;
		let write = self.store.write()?;
		session::set_compacted_at(&write, &self.session, Some(self.now))?;
		write.commit()?;
		Ok(json!({"text": format!(
			"This is foreman's state page, made just now, after the \
			 compaction. It is the record of the work you coordinate: go by it, \
			 and not by what the summary says of where things stand. Call \
			 foreman's tool state for a newer one.\n\n{text}"
		)}))
	}

	/// The person turns coordinating on or off.
	fn turn(&mut self, given: &Value) -> Result<Value> {
		#[derive(Deserialize)]
		struct Turn {
			/// Whether it is to be on.
			is_on: bool,
		}
		let Turn { is_on } = read(given)?;
		let open = session::open_work(self.store.read(), &self.session)?;
		let write = self.store.write()?;
		session::turn(&write, &self.session, is_on)?;
		write.commit()?;
		let text = match (is_on, open) {
			(true, _) => {
				"This session coordinates work now: it is told its context's \
				 size, gets the state page after each compaction, and is not \
				 woken without news."
			}
			(false, 0) => "This session no longer coordinates work.",
			(false, _) => {
				"This session has open pieces, and coordinates them until they \
				 are finished or given to another."
			}
		};
		Ok(json!({"text": text}))
	}

	/// The person takes the work of another session into this one. Without
	/// saying which, they are told what there is.
	fn take(&mut self, given: &Value) -> Result<Value> {
		#[derive(Deserialize)]
		struct Take {
			/// The beginning of the session's ID, and `yes` where it is
			/// alive.
			#[serde(default)]
			which: String,
		}
		let Take { which } = read(given)?;
		let sessions = session::all(
			self.store.read(),
			&self.home,
			&self.project,
			self.now,
		)?;
		let mut with_work = Vec::new();
		for session in sessions {
			if session.id != self.session
				&& session::orchestrates(self.store.read(), &session.id)?
			{
				with_work.push(session);
			}
		}
		if with_work.is_empty() {
			return Ok(json!({"text":
				"No other session of this project has open work."}));
		}
		let mut words = which.split_whitespace();
		// By the beginning of its ID, which stays the same whatever comes and
		// goes; and only where that is one session's.
		let named = words.next().unwrap_or_default();
		let mut fitting = with_work
			.iter()
			.filter(|it| !named.is_empty() && it.id.starts_with(named));
		let is_sure = words.next() == Some("yes");
		let (Some(chosen), None) = (fitting.next(), fitting.next()) else {
			let mut lines =
				vec!["Sessions of this project with open work:".to_owned()];
			for session in &with_work {
				let count = session::open_work(self.store.read(), &session.id)?;
				let state = if session.is_gone(self.now) {
					"gone"
				} else if session.is_silent(self.now) {
					"still runs, but foreman hears nothing of it: type \
					 /reload-plugins there"
				} else {
					"still there"
				};
				lines.push(format!(
					"  {} · {} · {state}, last seen {} · {}",
					session.short(),
					session.called(),
					session.seen_at.full(),
					crate::text::counted(count, "open piece")
				));
			}
			lines.push(format!(
				"Type /foreman take and the first word of its line, such as \
				 /foreman take {}",
				with_work[0].short()
			));
			return Ok(json!({"text": lines.join("\n")}));
		};
		if !chosen.is_gone(self.now) && !is_sure {
			let state = if chosen.is_silent(self.now) {
				"That session still runs, but foreman hears nothing of it. \
				 Typing /reload-plugins there most likely mends that, and it \
				 goes on with its work."
			} else {
				"That session is still there. It would be told that its work is \
				 yours now."
			};
			return Ok(json!({"text": format!(
				"{state} To take it all the same, type /foreman take {} yes",
				chosen.short()
			)}));
		}
		let from = chosen.id.clone();
		let whose = chosen.in_words();
		let write = self.store.write()?;
		session::give(&write, &self.project, (&from, &self.session), self.now)?;
		write.commit()?;
		let chats = (&*from, &*self.session);
		ledger::pass_questions(&self.home, &self.project, chats);
		let page = self.page(false, true)?;
		Ok(json!({
			"text": format!("This session has the work of the {whose} now."),
			"prompt": format!("{TAKEN}\n\n{page}"),
		}))
	}

	/// Ends the agents that were at work for the session.
	fn end_agents(&mut self, but: &[String]) -> Result<()> {
		for agent in agent::left_by(self.store.read(), &self.session)? {
			if agent.ended_at.is_some() || but.contains(&agent.id) {
				continue;
			}
			self.end_agent(&agent.id, (agent::WITH_SESSION, false), None)?;
		}
		let write = self.store.write()?;
		agent::forget_left(&write, &self.session, but)?;
		write.commit()?;
		Ok(())
	}

	/// Ends the agents that only their own background work woke after they had
	/// handed in, and that say nothing more. A session whose work went to another
	/// passes on no signs of its agents, so theirs are no silence.
	fn end_silent(&mut self, settings: &Settings) -> Result<()> {
		let whose = (&*self.project, &*self.session);
		if !session::orchestrates(self.store.read(), whose.1)? {
			return Ok(());
		}
		let read = self.store.read();
		for it in agent::fallen_silent(read, whose, settings, true, self.now)? {
			let has_left = has_left_work(&self.store, whose.0, &it.id)?;
			let write = self.store.write()?;
			agent::over_by_silence(
				&write, whose.0, &it.id, has_left, self.now,
			)?;
			write.commit()?;
		}
		Ok(())
	}

	/// The session ended.
	fn ended(&mut self) -> Result<Value> {
		self.end_agents(&[])?;
		let write = self.store.write()?;
		session::ended(&write, &self.session, self.now)?;
		crate::now::forget(&write, &self.session)?;
		happened::note(
			&write,
			&self.project,
			(None, None),
			self.now,
			"session ended",
			"",
		)?;
		write.commit()?;
		Ok(Value::Null)
	}
}

/// The session's agents that work now, and do not wait, whose piece has files
/// that are not
/// committed: `"Write" on W-04 (a1)`.
fn with_files_left(
	read: &rusqlite::Connection,
	(project, session): (&str, &str),
	now: Moment,
) -> Result<Vec<String>> {
	let grounds = Grounds::of(project);
	let mut named = Vec::new();
	for agent in agent::left_by(read, session)? {
		let Some(id) = agent.piece.filter(|_| {
			agent.ended_at.is_none() && agent.waits_since.is_none()
		}) else {
			continue;
		};
		let piece = piece::find(read, project, id)?;
		if grounds.piece(&piece, false, now).changes > 0 {
			named.push(format!(
				"\"{}\" on {id} ({})",
				line(&agent.title),
				agent.id
			));
		}
	}
	Ok(named)
}

/// What came to a piece since an agent began on it, `are 2 commits and 1 file
/// not committed`; `None` where nothing did.
fn what_is_begun(
	read: &rusqlite::Connection,
	project: &str,
	id: PieceId,
	since: Moment,
) -> Result<Option<String>> {
	let piece = piece::find(read, project, id)?;
	let root = Path::new(project);
	// Git counts in whole seconds, and takes in the one it is given.
	let after = format!("--since=@{}", since.0.div_euclid(1000));
	let branch = format!("refs/heads/{}", piece.branch);
	let asked = [
		"rev-list",
		"--count",
		&after,
		&branch,
		"--not",
		&piece.base,
		"--",
	];
	let commits: usize = crate::git::text(root, &asked)
		.ok()
		.and_then(|count| count.parse().ok())
		.unwrap_or(0);
	let files = piece.worktree.as_ref().map_or(0, |folder| {
		crate::git::changed_since(Path::new(folder), since)
	});
	let words = |count, what: &str| {
		(count > 0).then(|| crate::text::counted(count, what))
	};
	let all: Vec<String> = [
		words(commits, "commit"),
		words(files, "file").map(|it| format!("{it} not committed")),
	]
	.into_iter()
	.flatten()
	.collect();
	let is = if commits + files == 1 { "is" } else { "are" };
	Ok((!all.is_empty()).then(|| format!("{is} {}", all.join(" and "))))
}

/// The words on steps that were passed over; `None` where there are none.
fn early_words(all: Vec<String>) -> Option<String> {
	(!all.is_empty()).then(|| {
		format!(
			"{}. Nothing is held up by it: have it done now, or leave it out \
			 with why (piece, action change, leave_out).",
			all.join("; ")
		)
	})
}

/// The code of a piece or a wave as it is now; `None` where git cannot tell.
fn code_now(grounds: &Grounds, standing: &Standing) -> Result<Option<Code>> {
	Ok(match (&standing.worktree, &standing.tip) {
		(Some(folder), _) if standing.changes > 0 => Some(code::tree(folder)?),
		(_, Some(tip)) => code::of_commit(&grounds.root, tip),
		_ => None,
	})
}

/// The news of several looks as one text, and why one of them failed.
///
/// # Errors
/// The first error, where there is no news to lose by it.
fn apart<const N: usize>(
	looks: [Result<Option<String>>; N],
) -> Result<(Option<String>, Option<String>)> {
	let mut news = Vec::new();
	let mut failed = None;
	for look in looks {
		match look {
			Ok(words) => news.extend(words),
			Err(why) => failed = failed.or(Some(why)),
		}
	}
	match failed {
		Some(why) if news.is_empty() => Err(why),
		failed => Ok((
			(!news.is_empty()).then(|| news.join("\n\n")),
			failed.map(|why| why.to_string()),
		)),
	}
}

/// The steps that the settings have done by agents of this one's type, by name.
fn own_steps_of<'a>(
	settings: &'a Settings,
	agent: &'a agent::Agent,
) -> impl Iterator<Item = &'a String> {
	let is_its = |own: &OwnStep| matches!(&own.done_by, DoneBy::Agent(kind) if agent.is_a(kind));
	let own = settings.own_steps.iter();
	own.filter(move |(_, own)| is_its(own))
		.map(|(name, _)| name)
}

/// The steps of its piece that an agent did which now reported, by its type, for
/// the code that it began with.
fn steps_done(
	store: &Store,
	settings: &Settings,
	project: &str,
	(agent, id): (&agent::Agent, PieceId),
) -> Result<Vec<(PieceId, StepReport)>> {
	let names: Vec<&String> = own_steps_of(settings, agent).collect();
	if names.is_empty() || piece::find(store.read(), project, id).is_err() {
		return Ok(Vec::new());
	}
	let tree = agent::began_with(store.read(), &agent.id)?;
	let title = line(&agent.title);
	let report = |name: &String| StepReport {
		step: name.clone(),
		agent: Some(title.clone()),
		report: title.clone(),
		tree: tree.clone(),
		at: Moment::now(),
	};
	Ok(names.into_iter().map(|name| (id, report(name))).collect())
}

/// What a piece lacks of its quick checks, in words; `None` where nothing is
/// lacking, it does without them, or they run.
fn lacks_quick(look: &PieceLook) -> Option<String> {
	let quick = look.steps.iter().find(|it| it.step == Step::Quick)?;
	let runs = matches!(quick.state, StepState::Running(_));
	page::step_words(quick).filter(|_| !runs)
}

/// Whether an agent that ends leaves its piece with changes that nobody
/// committed.
fn has_left_work(store: &Store, project: &str, id: &str) -> Result<bool> {
	let agent = agent::find(store.read(), id)?;
	let Some(piece) = agent.and_then(|agent| agent.piece) else {
		return Ok(false);
	};
	let Ok(piece) = piece::find(store.read(), project, piece) else {
		return Ok(false);
	};
	let standing = Grounds::of(project).piece(&piece, false, Moment::now());
	Ok(!piece.is_finished() && standing.changes > 0)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// What was noted as told would else never be told.
	#[test]
	fn a_look_that_fails_takes_no_news_of_the_others_along() {
		let news = |text: &str| Ok(Some(text.to_owned()));
		let said = apart([news("one"), Ok(None), refused("busy")]);
		let said = said.expect("there is news");
		assert_eq!(said, (Some("one".into()), Some("busy".into())));
		let said = apart([refused("busy"), news("one"), news("two")]);
		let (text, failed) = said.expect("there is news");
		assert_eq!(text.as_deref(), Some("one\n\ntwo"));
		assert!(failed.is_some());
		assert!(apart([Ok(None), refused("busy")]).is_err());
		assert_eq!(apart([Ok(None)]).expect("it is well"), (None, None));
	}
}
