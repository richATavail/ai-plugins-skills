//! The state page: what the orchestrator reads in place of remembering.
//!
//! One line for one thing, and nothing on it that is done. Text of others is
//! on its line and nowhere else, so that a name cannot pass for an approval.

use std::collections::BTreeMap;

use crate::{
	agent::{self, Agent},
	flow::{self, Flow},
	happened,
	job::Job,
	kind::{Kind, Step},
	link::ledger::Decision,
	notes::Kept,
	outcome::{StepLine, StepState},
	piece::{Piece, PieceId, Which},
	session,
	stage::{Stage, Unseen},
	state::{PieceLook, State, WaveLook},
	switch::Tool,
	text::{Moment, clip, counted, lasting, line},
	trouble::Result,
	worker::{ON_NO_PIECE, WorkerLook},
};

/// How many notes of its agents a piece's page names.
const NOTES: usize = 8;

/// The most columns that a text of others takes on the page.
const MOST: usize = 120;

/// How many finished pieces a search gives at once.
const AT_ONCE: usize = 10;

/// Text of others, on one line and cut.
fn said(text: &str) -> String {
	clip(&line(text), MOST)
}

/// Text of others in quotation marks, whole, which it cannot end itself.
fn quoted(text: &str) -> String {
	format!("\"{}\"", line(text).replace(['"', '“', '”'], "'"))
}

/// The page while it is made: lines under labels.
#[derive(Default)]
struct Page(Vec<String>);

impl Page {
	/// Adds lines under a label, which stands before the first.
	/// Whatever a line has in it, it stays one.
	fn add(&mut self, label: &str, lines: impl IntoIterator<Item = String>) {
		for (at, line) in lines.into_iter().enumerate() {
			let line = line.replace(char::is_control, " ");
			let label = if at == 0 { label } else { "" };
			self.0
				.push(format!("{label:<9}{line}").trim_end().to_owned());
		}
	}
}

/// A step in a few words, where it is worth saying.
pub(crate) fn step_words(line: &StepLine) -> Option<String> {
	let title = line.step.title();
	let lacking: Vec<String> = line
		.parts
		.iter()
		.filter(|(_, state)| !matches!(state, StepState::Passed))
		.map(|(part, _)| said(part))
		.collect();
	let of = if lacking.is_empty() {
		String::new()
	} else {
		format!(" ({})", lacking.join(", "))
	};
	let by = line.said.as_ref();
	let by = by.map(|it| format!(" (said: {})", said(it)));
	let of = of + &by.unwrap_or_default();
	Some(match &line.state {
		StepState::Passed | StepState::LeftOut(_) => return None,
		StepState::Missing => format!("no {title}{of} yet"),
		StepState::Running(_) => format!("{title}{of} running"),
		StepState::Older {
			files,
			holds,
			ran_in: Some(folder),
		} => format!(
			"{title}{of} ran in {}, where {} other than here{}",
			said(folder),
			counted_are(files.len()),
			holds
				.as_ref()
				.map(|why| format!(", said to hold: {}", said(why)))
				.unwrap_or_default()
		),
		StepState::Older { files, holds, .. } => {
			let holds = holds
				.as_ref()
				.map(|why| format!(", said to hold: {}", said(why)));
			format!(
				"{title}{of} older by {}{}",
				counted(files.len(), "file"),
				holds.unwrap_or_default()
			)
		}
		StepState::Unknown(why) => format!("{title}{of}: {why}"),
		StepState::Failed(why) => format!("{title}{of} failed: {}", said(why)),
	})
}

/// The kinds that the settings add, and those with steps that they add, each
/// with its steps in their order: nobody knows them otherwise.
fn kinds_line(state: &State) -> Option<String> {
	let settings = &state.settings;
	let is_own = |it: &Kind| {
		matches!(it, Kind::Own(_)) || crate::early::has_order(settings, it)
	};
	let kinds: Vec<String> = settings
		.kinds()
		.iter()
		.filter(|it| is_own(it))
		.map(|it| {
			let steps: Vec<&str> =
				settings.steps_of(it).iter().map(Step::name).collect();
			format!("{} ({})", it.name(), steps.join(", "))
		})
		.collect();
	(!kinds.is_empty()).then(|| {
		format!(
			"a piece may also be of the project's own: {}",
			kinds.join(" · ")
		)
	})
}

/// So many files, and whether that is one or more of them.
fn counted_are(files: usize) -> String {
	let verb = if files == 1 { "is" } else { "are" };
	format!("{} {verb}", counted(files, "file"))
}

/// What something landed without, and why.
fn lacking_words(it: &crate::landing::Lacking) -> String {
	let why = it.why.as_deref().map_or_else(
		|| "no reason was given".to_owned(),
		|why| format!("why: {}", said(why)),
	);
	format!("with {}; {why}", said(&it.what))
}

/// Where a piece stands, in a word or two.
fn stage_words(stage: &Stage) -> String {
	match stage {
		Stage::InDevelopment => "in development".into(),
		Stage::Committed => "committed".into(),
		Stage::Landed(landing) => {
			let commit = landing.commit.get(..7).unwrap_or(&landing.commit);
			let told = if landing.is_told { " (told)" } else { "" };
			format!("landed as {commit}{told}")
		}
		Stage::Dropped(dropped) => format!("dropped: {}", said(&dropped.why)),
	}
}

/// The stage of a piece in words. One that is all committed counts as in
/// development while an agent is on it, who may only be testing it.
fn standing_words(look: &PieceLook) -> String {
	let it = &look.standing;
	if it.stage == Stage::InDevelopment
		&& it.commits > 0
		&& it.changes == 0
		&& !look.agents.is_empty()
	{
		return "committed, with an agent at work on it".into();
	}
	stage_words(&it.stage)
}

/// An agent's title without the piece that it begins with, where that is said
/// already.
fn title_on(agent: &Agent, id: PieceId) -> String {
	let title = line(&agent.title);
	let own = title
		.strip_prefix(&id.to_string())
		.map(|it| it.trim_start_matches([' ', ':', ',', '-']).to_owned());
	said(&own.filter(|it| !it.is_empty()).unwrap_or(title))
}

/// What could not be seen of a piece.
const fn unseen_words(unseen: Unseen) -> &'static str {
	match unseen {
		Unseen::BranchGone => {
			"its branch is gone or renamed: say its branch with change, or the \
			 commit it landed as with landed, or drop it"
		}
		Unseen::WorktreeGone => "its worktree is gone",
	}
}

/// An agent at work: `opus 22 min, context 88k of 200k (44%) (a1b2c3)`; with how
/// often it was compacted. Where nobody could say how full it is now, it says so.
fn agent_words(agent: &Agent, state: &State) -> String {
	let model = agent.model.as_deref().unwrap_or("agent");
	let time = lasting(state.now.seconds_since(agent.began_at));
	let size = agent.size().zip(agent.percent());
	let size = size.map_or_else(
		|| ", context not known".to_owned(),
		|(it, part)| format!(", context {it} ({part}%)"),
	);
	let compacted = agent.compacted().map(|it| format!(", {it}"));
	let cost = agent.cost.map(|it| format!(", cost {it}"));
	let full =
		size + &compacted.unwrap_or_default() + &cost.unwrap_or_default();
	let waits = agent
		.waits_words(state.now)
		.map_or_else(String::new, |it| format!(", {it}"));
	format!("{} {time}{waits}{full} ({})", said(model), agent.id)
}

/// A worker from outside a chat, with what is known of it.
fn worker_words(look: &WorkerLook, state: &State) -> String {
	let it = &look.worker;
	let latest = look.latest.as_ref().map(|it| format!(": {}", quoted(it)));
	format!(
		"worker {} {} {}{}",
		it.id,
		quoted(&it.name),
		look.standing(state.now),
		latest.unwrap_or_default()
	)
}

/// The line of a piece.
fn piece_line(look: &PieceLook, state: &State) -> String {
	let mut parts = vec![standing_words(look)];
	parts.extend(state.flow(look.piece.id).map(Flow::words));
	parts.extend(look.agents.iter().map(|it| agent_words(it, state)));
	let workers = state.workers_on(Some(look.piece.id));
	parts.extend(workers.map(|it| worker_words(it, state)));
	let left = state
		.unfinished
		.iter()
		.find(|agent| agent.piece == Some(look.piece.id));
	// Who coordinates may have committed it since.
	if look.agents.is_empty()
		&& look.standing.changes > 0
		&& let Some(agent) = left
	{
		parts.push(format!(
			"{}: {}",
			agent.left_words(),
			title_on(agent, look.piece.id)
		));
	}
	let noted = state.left.iter().find(|(id, _)| *id == look.piece.id);
	if let Some((_, head)) = noted {
		parts.push(format!("notes left for the next agent: {}", said(head)));
	}
	let own = crate::piece::Subject::Piece(look.piece.id);
	let handed = state.jobs.iter().filter(|job| {
		state.handed.contains(&job.id)
			&& job.project == state.project
			&& job.subject.as_ref() == Some(&own)
	});
	let handed = handed.count();
	if handed > 0 {
		parts
			.push(format!("{} handed over, under way", counted(handed, "job")));
	}
	if let Some(unseen) = look.standing.unseen {
		parts.push(unseen_words(unseen).into());
	}
	if look.standing.is_merged {
		parts.push("what is committed is in the main branch".into());
	}
	if look.standing.changes > 0 {
		let count = counted(look.standing.changes, "file");
		parts.push(format!("{count} not committed"));
	}
	let lacking: Vec<_> = look.steps.iter().filter_map(step_words).collect();
	if lacking.is_empty() && !look.steps.is_empty() {
		parts.push("all current".into());
	}
	parts.extend(lacking);
	if look.open_findings() > 0 {
		parts.push(counted(look.open_findings(), "open finding"));
	}
	if look.not_in_wave > 0 {
		parts.push(format!(
			"{} not in the wave",
			counted(look.not_in_wave, "commit")
		));
	}
	if look.may_hold_a_fault {
		parts.push("its folder may still hold a fault from a break job".into());
	}
	for job in state.jobs.iter().filter(|job| {
		!job.host.is_empty()
			&& job.began_at.is_some()
			&& job.project == state.project
			&& job.subject == Some(crate::piece::Subject::Piece(look.piece.id))
	}) {
		parts.push(format!("uses the machine {}", said(&job.host)));
	}
	format!(
		"{} {}  {}",
		look.piece.id,
		clip(&line(&look.piece.name), 100),
		parts.join(" · ")
	)
}

/// The line of a wave.
fn wave_line(look: &WaveLook, state: &State) -> String {
	let its: Vec<String> = state
		.open
		.iter()
		.chain(&state.finished)
		.filter(|piece| piece.piece.wave.as_ref() == Some(&look.wave.name))
		.map(|piece| piece.piece.id.to_string())
		.collect();
	// Its branch is no further than the pieces that are to come into it.
	let still = state
		.open
		.iter()
		.filter(|piece| {
			piece.piece.wave.as_ref() == Some(&look.wave.name)
				&& (piece.standing.stage == Stage::InDevelopment
					|| piece.not_in_wave > 0)
		})
		.count();
	let is_open =
		matches!(look.standing.stage, Stage::InDevelopment | Stage::Committed);
	let mut parts = vec![if is_open && still > 0 {
		format!(
			"{still} of {} not all in it yet",
			counted(its.len(), "piece")
		)
	} else {
		stage_words(&look.standing.stage)
	}];
	if !its.is_empty() {
		parts.push(its.join(", "));
	}
	if let Some(unseen) = look.standing.unseen {
		parts.push(unseen_words(unseen).into());
	}
	parts.push(
		step_words(&look.full).unwrap_or_else(|| "full checks current".into()),
	);
	parts.extend(look.lacking.iter().map(lacking_words));
	parts.extend(look.quick.as_ref().map(|it| {
		step_words(it).unwrap_or_else(|| "quick checks current".into())
	}));
	format!("{}  {}", said(&look.wave.name), parts.join(" · "))
}

/// The jobs that run or wait: those of this project, and of all others only how
/// many there are. What they are is not for this session, which might take a
/// piece of theirs for one of its own.
fn job_lines(state: &State) -> Vec<String> {
	let (own, others): (Vec<&Job>, Vec<&Job>) = state
		.jobs
		.iter()
		.partition(|it| it.project == state.project);
	let mut lines: Vec<String> =
		own.iter().map(|job| job_line(job, state)).collect();
	if !others.is_empty() {
		lines.push(format!(
			"{} of other projects on this computer",
			counted(others.len(), "job")
		));
	}
	lines
}

/// The line of a job that runs or waits.
fn job_line(job: &Job, state: &State) -> String {
	let host = if job.host.is_empty() {
		String::new()
	} else {
		format!(" on {}", said(&job.host))
	};
	let how = match job.began_at {
		Some(at) => {
			let alone = if job.is_alone { ", alone" } else { "" };
			let silent = state.silence(job).map(|it| format!(", {it}"));
			format!(
				"running {}{}{alone}{}",
				lasting(state.now.seconds_since(at)),
				job.progress(),
				silent.unwrap_or_default()
			)
		}
		None => format!(
			"waits {}, {}",
			lasting(state.now.seconds_since(job.asked_at)),
			state.waits_for(job)
		),
	};
	let handed = if state.handed.contains(&job.id) {
		", handed over: no agent waits for it"
	} else {
		""
	};
	format!(
		"job {}, {}{host}: {how}{handed}",
		job.id,
		said(&job.title())
	)
}

/// What was approved: question, answer and who gave it.
fn approval_line(decision: &Decision, now: Moment) -> Option<String> {
	let (answer, source) = decision.outcome()?;
	let at = decision
		.answer
		.as_ref()
		.map(|it| it.at)
		.or_else(|| decision.settled.as_ref().map(|it| it.at))?;
	// The question and the answer are given in full: cut, an approval could
	// lose what it is for. Who answered stands before the answer, whose words
	// could else say it.
	Some(format!(
		"{} {} {}, {}: {}",
		said(&decision.id),
		quoted(&decision.title),
		source.words(),
		at.label(now),
		quoted(answer)
	))
}

/// How much of the limits of the subscription is used, in one line; none where
/// nobody told of them.
fn limits(state: &State) -> Option<String> {
	let mut all: Vec<String> =
		state.limits.iter().map(|it| it.words(state.now)).collect();
	all.extend(crate::limits::heard(&state.limits, state.now));
	let is_plans = !state.limits.iter().any(crate::limits::Limit::is_spending);
	let whose = if is_plans { "subscription" } else { "limits" };
	(!all.is_empty())
		.then(|| format!("of the person's {whose} used: {}", all.join(" · ")))
}

/// What work costs, in one line; none where Claude is not billed by use.
fn costs(state: &State) -> Option<String> {
	let costs = state.costs.as_ref()?;
	let me = state.session.as_ref();
	let own = me.and_then(|me| costs.sessions.get(&me.id));
	let own = own.map(|it| format!("this session {it}, its agents included"));
	let [day, month] = costs.spent(&state.settings, state.now);
	let mut all: Vec<String> = own.into_iter().collect();
	for spent in [day, month] {
		let reached = if spent.is_reached {
			", the budget is reached"
		} else {
			""
		};
		all.push(format!("{}{reached}", spent.words));
	}
	Some(format!(
		"{}, not the bill: {}",
		costs.kind(),
		all.join(" · ")
	))
}

/// What the session that asked works on, and what went on without it. That it
/// works it knows.
fn now_lines(state: &State) -> Vec<String> {
	let me = state.session.as_ref().map(|it| &it.id);
	let own = state.now_on.iter().find(|it| Some(&it.session) == me);
	let Some(own) = own else {
		return Vec::new();
	};
	let runs = own.runs_in_words(state.now);
	let runs =
		runs.map(|it| format!("ran when you last stopped or waited: {it}"));
	let first: Vec<String> = own.on.iter().cloned().chain(runs).collect();
	let first = (!first.is_empty()).then(|| first.join(" · "));
	first
		.into_iter()
		.chain(own.left_in_words(state.now))
		.collect()
}

/// The page with the state of the work, for the session that asked. One that
/// still knows the answers it was given gets only their names: the full words
/// of all of them would be longer than the rest of the page.
#[must_use]
pub fn text(state: &State, knows_answers: bool) -> String {
	let me = state.session.as_ref();
	let mine = |session: &str| me.is_none_or(|me| me.id == session);
	let mut page = Page::default();
	let agents: Vec<&Agent> =
		state.agents.iter().filter(|it| mine(&it.session)).collect();
	let mut first = Vec::new();
	first.extend(me.and_then(|me| me.context).map(|it| it.words()));
	if !knows_answers && me.is_some_and(|me| me.context.is_none()) {
		first.push("its size is known after your next answer".into());
	}
	let workers: Vec<_> = state
		.workers
		.iter()
		.filter(|it| mine(&it.worker.session))
		.collect();
	first.push(match agents.len() {
		0 if !state.is_followed => "agents not followed yet: they are from \
		                            this session's first piece on"
			.into(),
		0 => "no agents at work".into(),
		count => format!("{} at work", counted(count, "agent")),
	});
	if !workers.is_empty() {
		let count = counted(workers.len(), "worker");
		first.push(format!("{count} from outside the chat"));
	}
	// Several of these may be in one context.
	first.push(format!("as of {}", state.now.full()));
	page.add("context", [first.join(" · ")]);
	page.add("now", now_lines(state));
	page.add("limits", limits(state));
	page.add("cost", costs(state));
	page.add("plan", state.plan.as_ref().map(crate::plan_page::in_line));
	let releases = state.plan.as_ref();
	page.add(
		"release",
		releases.map_or_else(Vec::new, |look| {
			crate::plan_page::releases_in_lines(look, state.now)
		}),
	);
	page.add("kinds", kinds_line(state));
	page.add("jobs", job_lines(state));
	page.add("elsewhere", elsewhere_line(state));
	page.add("update", crate::install::newer_plugin().map(update_line));
	page.add(
		"read",
		(!state.settings.read.is_empty())
			.then(|| state.settings.read.join(" · ")),
	);
	let waves = state.waves.iter().filter(|look| {
		look.wave.landed.is_none()
			&& look.wave.dropped.is_none()
			&& mine(&look.wave.session)
	});
	page.add("waves", waves.map(|look| wave_line(look, state)));
	let own = state.open.iter().filter(|look| mine(&look.piece.session));
	page.add("pieces", own.map(|look| piece_line(look, state)));
	let others: Vec<_> = state
		.open
		.iter()
		.filter(|look| !mine(&look.piece.session))
		.collect();
	if !others.is_empty() {
		let is_gone =
			others.iter().any(|look| state.is_gone(&look.piece.session));
		let gone = if is_gone {
			"; the person can give the work of a session that is gone to this \
			 one, with /foreman take"
		} else {
			""
		};
		page.add(
			"others",
			[format!(
				"{} of other sessions{gone}",
				counted(others.len(), "open piece")
			)],
		);
	}
	let homeless = agents.iter().filter(|agent| agent.piece.is_none());
	page.add(
		"agents",
		homeless.map(|agent| {
			let on = state.reviewed_by(agent).map_or_else(
				|| "on no piece".to_owned(),
				|id| format!("reviews {id}"),
			);
			format!(
				"{}: {}, {on}",
				agent_words(agent, state),
				said(&agent.title)
			)
		}),
	);
	let homeless = workers.iter().filter(|it| it.worker.piece.is_none());
	let mut homeless: Vec<String> = homeless
		.map(|it| format!("{}, on no piece", worker_words(it, state)))
		.collect();
	if !homeless.is_empty() {
		homeless.push(ON_NO_PIECE.into());
	}
	page.add("workers", homeless);
	let mut due: Vec<String> = state
		.due
		.iter()
		.filter(|it| mine(&it.session))
		.map(|it| format!("{}. {}", it.id, said(&it.what)))
		.collect();
	if !due.is_empty() {
		due.push(
			"take off what is done: follow_up, action done, with its number; \
			 or action drop with why, where it is not needed this time"
				.into(),
		);
	}
	page.add("due", due);
	let later = state.later.iter().filter(|it| mine(&it.session));
	page.add(
		"later",
		later.map(|it| {
			let when = said(&it.due.words());
			format!("{}. {when}: {}", it.id, said(&it.what))
		}),
	);
	page.add("owed", owed_lines(&state.owed));
	page.add("PR points", points_line(&state.pr_points));
	add_decisions(&mut page, state, knows_answers);
	page.add(
		"flagged",
		state.flags.iter().filter_map(|flag| {
			let look =
				state.finished.iter().find(|it| it.piece.id == flag.piece)?;
			if !mine(&look.piece.session) {
				return None;
			}
			let last = flag.lines.last()?;
			let by = if last.is_persons { "the person" } else { "you" };
			Some(format!(
				"{} {}, by {by}: {}",
				flag.piece,
				clip(&line(&look.piece.name), 100),
				quoted(&last.text)
			))
		}),
	);
	let off = state.settings.turned_off.iter();
	page.add("off", off.map(|tool| tool.words().to_owned()));
	page.add("trouble", state.troubles.iter().map(|it| said(it)));
	if state.done > 0 {
		page.add("done", [format!("not shown: {}", state.done)]);
	}
	page.0.join("\n")
}

/// That a newer foreman is installed than the one that the chat has.
fn update_line(newer: String) -> String {
	format!(
		"foreman {newer} is installed, and this chat still has {}: ask the \
		 person to type /reload-plugins in it",
		env!("CARGO_PKG_VERSION")
	)
}

/// The other computers that jobs may run on, and how.
fn elsewhere_line(state: &State) -> Option<String> {
	let all = state.settings.computers.iter().filter(|it| it.is_whole());
	let names: Vec<String> = all
		.map(|it| {
			let mut seen = state.computers.iter();
			let seen = seen.find(|one| one.name == it.name);
			match seen.and_then(|it| it.silent.as_ref()) {
				Some((since, _)) => format!(
					"{} (no answer since {})",
					said(&it.name),
					since.label(state.now)
				),
				None if it.run_in.is_empty() => said(&it.name),
				None => format!(
					"{} (each command within the person's {})",
					said(&it.name),
					said(&it.run_in[0])
				),
			}
		})
		.collect();
	(!names.is_empty()).then(|| {
		format!(
			"jobs run on {} too: foreman run --on <name> sends the files of \
			 the folder there by itself, and the result counts for them",
			names.join(", ")
		)
	})
}

/// What the person asked the agent and has no answer to yet. Any session may ask
/// for the page, a worker too, and it is not known which of them the person
/// uses: so the line says whose the questions are to answer.
fn asked_line(state: &State) -> Option<String> {
	/// How many are named.
	const NAMED: usize = 5;
	if state.asked.is_empty() {
		return None;
	}
	let mut names: Vec<String> = state
		.asked
		.iter()
		.take(NAMED)
		.map(|one| {
			let urgent = if one.is_urgent { "urgent, " } else { "" };
			let words = quoted(&clip(&line(&one.words), 60));
			format!("{urgent}{} {words}", said(&one.id))
		})
		.collect();
	if state.asked.len() > NAMED {
		names.push(format!("{} more", state.asked.len() - NAMED));
	}
	let verb = if state.asked.len() == 1 {
		"waits"
	} else {
		"wait"
	};
	Some(format!(
		"{} of the person's {verb} in the ledger for the session that they \
		 use, which reads each by query_ledger with the id and answers at a \
		 pause with answer_question; a worker in the background leaves them \
		 to it: {}",
		counted(state.asked.len(), "question"),
		names.join(", ")
	))
}

/// Adds the questions that wait, and what was approved.
fn add_decisions(page: &mut Page, state: &State, knows_answers: bool) {
	let me = state.session.as_ref();
	let is_mine = |raiser: &str| {
		me.is_none_or(|me| me.id == raiser)
			|| state.formers.iter().any(|it| it == raiser)
	};
	let (mine, others): (Vec<_>, Vec<_>) =
		state.questions.iter().partition(|question| {
			state.scope.has_question(question)
				|| is_mine(&question.decision.raised_by_session)
		});
	let mut lines: Vec<String> = mine
		.iter()
		.map(|question| {
			let holds: Vec<String> =
				question.holds.iter().map(PieceId::to_string).collect();
			let holds = if holds.is_empty() {
				"no piece is said to wait for it".into()
			} else {
				format!("holds {}", holds.join(", "))
			};
			let answered = question.decision.answer.as_ref().map(|answer| {
				format!(", answered, not settled: {}", quoted(&answer.words))
			});
			format!(
				"{} {} {holds}{}",
				said(&question.decision.id),
				quoted(&question.decision.title),
				answered.unwrap_or_default()
			)
		})
		.collect();
	if !others.is_empty() {
		let count = counted(others.len(), "question");
		let mut topics: BTreeMap<&str, usize> = BTreeMap::new();
		for question in &others {
			let topic = question.decision.topic.as_deref();
			*topics.entry(topic.unwrap_or_default()).or_default() += 1;
		}
		let topics: Vec<String> = topics
			.iter()
			.map(|(topic, count)| match *topic {
				"" => format!("{count} in no topic"),
				topic => format!("{count} in {}", quoted(topic)),
			})
			.collect();
		lines.push(format!(
			"{count} of other sessions of this project: {}",
			topics.join(", ")
		));
	}
	page.add("waits", lines);
	page.add("asked", asked_line(state));
	if state.settings.turned_off.contains(&Tool::Ledger) {
		return;
	}
	if !state.settings.reads_ledger {
		page.add(
			"approved",
			["not shown, since the link to the ledger is off".to_owned()],
		);
		return;
	}
	let standing = state.approvals.iter().map(|it| {
		let done = if it.is_done.is_empty() {
			String::new()
		} else {
			let names: Vec<_> = it.is_done.iter().map(|it| said(it)).collect();
			// Not that this is all: how it is worded is not understood here.
			format!(
				" · of what it names or was given for, {} {} done; whether it \
				 is for more, only the person can say: before you go by it \
				 again, ask them whether it still stands; they end it in the \
				 view",
				names.join(", "),
				if names.len() == 1 { "is" } else { "are" }
			)
		};
		format!(
			"standing: {} {} by the person, {}: {}{done}",
			it.decision,
			quoted(&it.question),
			it.given_at.label(state.now),
			quoted(&it.answer)
		)
	});
	let holds_up = |it: &Decision| {
		let mut open = state.open.iter();
		open.any(|look| look.piece.waits_for.contains(&it.id))
	};
	let settled = state.settled.iter().filter(|it| {
		it.is_decided()
			&& !state.ended.contains(&it.id)
			&& !state.approvals.iter().any(|kept| kept.decision == it.id)
			&& (is_mine(&it.raised_by_session) || holds_up(it))
	});
	let (whole, named): (Vec<_>, Vec<_>) =
		settled.partition(|it| !knows_answers || holds_up(it));
	let settled = whole
		.into_iter()
		.filter_map(|it| approval_line(it, state.now));
	// Without the answer, so that none is taken for one that it is not.
	let names: Vec<String> = named
		.iter()
		.map(|it| {
			format!("{} {}", said(&it.id), quoted(&clip(&line(&it.title), 60)))
		})
		.collect();
	let named = (!names.is_empty()).then(|| {
		format!(
			"settled since your last compaction, the answers by \
			 query_ledger with the id: {}",
			names.join(", ")
		)
	});
	page.add("approved", standing.chain(settled).chain(named));
}

/// What is owed, a line each, as many as a page has room for.
fn owed_lines(owed: &[Kept]) -> Vec<String> {
	/// How many are shown.
	const MOST: usize = 12;
	let mut lines: Vec<String> = owed
		.iter()
		.take(MOST)
		.map(|it| {
			let on = it.on().map(|on| format!(" ({})", said(&on)));
			format!("{}. {}{}", it.id, said(&it.text), on.unwrap_or_default())
		})
		.collect();
	if owed.len() > MOST {
		lines.push(format!(
			"and {} more: foreman notes prints them",
			owed.len() - MOST
		));
	}
	if !lines.is_empty() {
		lines.push(
			"ends only by a word: follow_up, action done or drop, with id and \
			 why"
			.into(),
		);
	}
	lines
}

/// How many points there are for the pull request of each open piece and wave.
fn points_line(points: &[Kept]) -> Option<String> {
	let mut counts: std::collections::BTreeMap<String, usize> =
		std::collections::BTreeMap::new();
	for on in points.iter().filter_map(Kept::on) {
		*counts.entry(said(&on)).or_default() += 1;
	}
	(!counts.is_empty()).then(|| {
		let counts: Vec<String> = counts
			.iter()
			.map(|(on, count)| format!("{count} on {on}"))
			.collect();
		format!(
			"{} · follow_up, action pr_points, gives those of a wave or piece",
			counts.join(" · ")
		)
	})
}

/// The last tasks that a piece was given, the newest first, each in one line, and
/// where to read all of them: its workers get only two.
fn task_lines(id: PieceId, tasks: &[String]) -> Vec<String> {
	/// How many are shown.
	const SHOWN: usize = 8;
	let count = tasks.len();
	let mut lines: Vec<String> = tasks
		.iter()
		.enumerate()
		.rev()
		.take(SHOWN)
		.map(|(at, it)| {
			format!("{} of {count}: {}", at + 1, clip(&line(it), 100))
		})
		.collect();
	if count > 1 {
		lines.push(format!(
			"{count} tasks, whole: foreman's tool state, piece {id}, only tasks"
		));
	}
	lines
}

/// The tasks that a piece was given, each whole, the newest first and from this
/// one on: as many as an answer holds, and at least one.
///
/// # Errors
/// That there is no such piece, or the record could not be read.
pub fn tasks(
	read: &rusqlite::Connection,
	project: &str,
	id: PieceId,
	from: usize,
) -> Result<String> {
	/// The most that an answer has of them, in bytes, unless one alone is longer.
	const MOST: usize = 20_000;
	crate::piece::find(read, project, id)?;
	let all = flow::tasks(read, project, id)?;
	let count = all.len();
	if count == 0 {
		return Ok(format!(
			"{id} never went through steps by itself, so it was given no task"
		));
	}
	if from >= count {
		return Ok(format!(
			"{id} was given {}: from is how many to pass over",
			counted(count, "task")
		));
	}
	let mut text = String::new();
	let mut given = from;
	for (at, task) in all.iter().enumerate().rev().skip(from) {
		let first = if at == 0 { ", the first" } else { "" };
		let one = format!("[task {} of {count}{first}]\n{task}", at + 1);
		if !text.is_empty() {
			if text.len() + one.len() > MOST {
				break;
			}
			text += "\n\n";
		}
		text += &one;
		given += 1;
	}
	if given < count {
		text += &format!(
			"\n\n{} more: ask again with from: {given}",
			count - given
		);
	}
	Ok(text)
}

/// Everything there is on one piece.
///
/// # Errors
/// That the record could not be read.
pub fn piece(
	read: &rusqlite::Connection,
	state: &State,
	look: &PieceLook,
) -> Result<String> {
	let piece = &look.piece;
	let mut page = Page::default();
	page.add(
		"piece",
		[format!(
			"{} {} · {} · {}",
			piece.id,
			said(&piece.name),
			state.settings.kind_in_words(&piece.kind),
			standing_words(look)
		)],
	);
	page.add(
		"cleaned",
		piece.cleaned_at.map(|at| {
			format!(
				"{}: the person had its results, reviews and events deleted; \
				 that none are here says nothing about it",
				at.label(state.now)
			)
		}),
	);
	page.add("itself", state.flow(piece.id).map(Flow::words));
	page.add(
		"tasks",
		task_lines(piece.id, &flow::tasks(read, &state.project, piece.id)?),
	);
	let folder = look.standing.worktree.as_deref().map_or_else(
		|| "no worktree".to_owned(),
		|folder| folder.display().to_string(),
	);
	page.add(
		"code",
		[format!(
			"{} · {folder} · {}, {} not committed, {} behind the main branch",
			piece.branch,
			counted(look.standing.commits, "commit"),
			counted(look.standing.changes, "file"),
			look.standing.behind
		)],
	);
	let list = |values: &[String]| {
		(!values.is_empty()).then(|| {
			values
				.iter()
				.map(|it| said(it))
				.collect::<Vec<_>>()
				.join(" · ")
		})
	};
	page.add("wave", piece.wave.as_ref().map(|it| said(it)));
	page.add("rows", list(&piece.rows));
	page.add("tickets", list(&piece.tickets));
	page.add("sections", list(&piece.sections));
	page.add("read", list(&piece.read));
	page.add("waits", list(&piece.waits_for));
	let its = |it: &&Kept| it.piece == Some(piece.id);
	let owed: Vec<Kept> = state.owed.iter().filter(its).cloned().collect();
	page.add("owed", owed_lines(&owed));
	let points = state.pr_points.iter().filter(its);
	page.add(
		"PR points",
		points.map(|it| format!("{}. {}", it.id, said(&it.text))),
	);
	let steps = look.steps.iter().map(|step| match &step.state {
		StepState::Passed if step.said.is_some() => format!(
			"{}: said to be done: {}",
			step.step.title(),
			said(step.said.as_deref().unwrap_or_default())
		),
		// A review is done, whatever it found.
		StepState::Passed
			if matches!(
				step.step,
				crate::kind::Step::Review | crate::kind::Step::SecondReview
			) =>
		{
			let open: usize =
				look.reviews.iter().map(|it| it.findings.open).sum();
			let open = match open {
				0 => "nothing open".to_owned(),
				open => format!("{} open", counted(open, "finding")),
			};
			format!("{}: done, {open}", step.step.title())
		}
		StepState::Passed => format!("{}: passed", step.step.title()),
		StepState::LeftOut(why) => {
			format!("{}: left out: {}", step.step.title(), said(why))
		}
		StepState::Older { files, .. } => format!(
			"{}: {}",
			step_words(step).unwrap_or_default(),
			said(&files.join(", "))
		),
		_ => step_words(step).unwrap_or_default(),
	});
	page.add("steps", steps);
	page.add("landed", look.lacking.iter().map(lacking_words));
	page.add(
		"reviews",
		look.reviews.iter().map(|review| {
			let found = review.findings;
			let cost = review.cost_usd.map(|it| format!(" · ${it:.2}"));
			format!(
				"{} {}{} · {} found, {} open, {} fixed, {} put off, {} invalid{}",
				said(&review.id),
				said(&review.state),
				review
					.conclusion
					.as_ref()
					.map(|it| format!(", {}", said(it)))
					.unwrap_or_default(),
				found.all(),
				found.open,
				found.fixed,
				found.deferred,
				found.invalid,
				cost.unwrap_or_default()
			)
		}),
	);
	let jobs = crate::job::ended(
		read,
		&state.project,
		&crate::piece::Subject::Piece(piece.id),
	)?;
	let subject = crate::piece::Subject::Piece(piece.id);
	let now = state.jobs.iter().filter(|job| {
		job.project == state.project && job.subject.as_ref() == Some(&subject)
	});
	page.add("at work", now.map(|job| job_line(job, state)));
	page.add(
		"jobs",
		jobs.iter().take(8).map(|job| {
			let host = if job.host.is_empty() {
				String::new()
			} else {
				format!(" on {}", said(&job.host))
			};
			let copy = if job.is_in_copy {
				" (in a copy, by its session's word)"
			} else {
				""
			};
			format!(
				"{}{copy}{host}: {}, {}, {} · {}",
				job.what(),
				job.how(),
				lasting(job.ran_ms / 1000),
				job.ended_at
					.map(|at| at.label(state.now))
					.unwrap_or_default(),
				job.log.as_deref().unwrap_or("no log")
			)
		}),
	);
	let notes = crate::agent_notes::on(read, &state.project, &subject)?;
	let shown = notes.iter().take(NOTES).map(|it| {
		let first = clip(&it.gist(), 100);
		format!("{} · {}", said(&it.head(state.now)), said(&first))
	});
	let more = (!notes.is_empty()).then(|| {
		format!(
			"{} of its agents, whole: foreman notes {} --agents",
			counted(notes.len(), "note"),
			piece.id
		)
	});
	page.add("notes", shown.chain(more));
	let (count, all) =
		crate::handover::cold_loads(read, &state.project, piece.id)?;
	page.add(
		"cold",
		(count > 0).then(|| {
			format!(
				"its agents went on cold {count}×, with {} tokens loaded again",
				crate::text::tokens(all)
			)
		}),
	);
	let flag = state.flags.iter().find(|flag| flag.piece == piece.id);
	page.add(
		"flag",
		flag.into_iter().flat_map(|flag| &flag.lines).map(|it| {
			let by = if it.is_persons { "the person" } else { "you" };
			format!("{by}, {}: {}", it.at.label(state.now), line(&it.text))
		}),
	);
	let events = happened::last(read, &state.project, Some(piece.id), 12)?;
	page.add(
		"happened",
		events.iter().map(|event| {
			format!(
				"{} {} {}",
				event.at.label(state.now),
				event.what,
				said(&event.detail)
			)
		}),
	);
	Ok(page.0.join("\n"))
}

/// What to look for among the finished pieces.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Search {
	/// Words that are all in the name, the tickets, the sections or the
	/// branch.
	pub words: String,
	/// Its wave.
	pub wave: Option<String>,
	/// The day it was finished, `2026-12-26`.
	pub day: Option<String>,
	/// How many to pass over.
	pub from: usize,
}

/// Whether a finished piece is what is looked for.
fn is_sought(piece: &Piece, search: &Search) -> bool {
	let hay = [
		vec![
			piece.id.to_string(),
			piece.name.clone(),
			piece.branch.clone(),
		],
		piece.tickets.clone(),
		piece.sections.clone(),
	]
	.concat()
	.join(" ")
	.to_lowercase();
	let has_words = search
		.words
		.to_lowercase()
		.split_whitespace()
		.all(|word| hay.contains(word));
	let at = piece
		.landed
		.as_ref()
		.map(|it| it.at)
		.or_else(|| piece.dropped.as_ref().map(|it| it.at));
	let is_day = search
		.day
		.as_ref()
		.is_none_or(|day| at.is_some_and(|at| at.day() == *day));
	let is_wave = search.wave.is_none() || search.wave == piece.wave;
	has_words && is_day && is_wave
}

/// The finished pieces that are looked for, a line for each.
///
/// # Errors
/// That they could not be read.
pub fn done(
	read: &rusqlite::Connection,
	project: &str,
	search: &Search,
	now: Moment,
) -> Result<String> {
	let all = crate::piece::all(read, project, Which::Finished)?;
	let found: Vec<&Piece> = all
		.iter()
		.filter(|piece| is_sought(piece, search))
		.collect();
	if found.is_empty() {
		return Ok("nothing finished matches that".into());
	}
	let mut lines: Vec<String> = found
		.iter()
		.skip(search.from)
		.take(AT_ONCE)
		.map(|piece| {
			let (stage, at) = match (&piece.landed, &piece.dropped) {
				(Some(landing), _) => {
					(stage_words(&Stage::Landed(landing.clone())), landing.at)
				}
				(_, Some(dropped)) => (
					format!(
						"{}, last commit {}, not in the main branch",
						stage_words(&Stage::Dropped(dropped.clone())),
						piece
							.last_commit
							.as_deref()
							.and_then(|it| it.get(..7))
							.unwrap_or("none")
					),
					dropped.at,
				),
				_ => (String::new(), now),
			};
			let retired = piece.retired_at.map(|at| {
				format!(" · retired by the person, {}", at.label(now))
			});
			format!(
				"{} {} · {stage}, {}{}",
				piece.id,
				said(&piece.name),
				at.label(now),
				retired.unwrap_or_default()
			)
		})
		.collect();
	let left = found.len().saturating_sub(search.from + AT_ONCE);
	if left > 0 {
		lines.push(format!(
			"{left} more: ask again with from: {}",
			search.from + AT_ONCE
		));
	}
	Ok(lines.join("\n"))
}

/// What only the successor of another session needs, once.
///
/// # Errors
/// That the record could not be read.
pub fn for_successor(
	read: &rusqlite::Connection,
	state: &State,
) -> Result<String> {
	let Some(former) =
		state.session.as_ref().and_then(|me| me.taken_from.as_ref())
	else {
		return Ok(String::new());
	};
	let mut page = Page::default();
	let whose = session::find(read, former)?
		.map_or_else(|| "session before".into(), |it| it.in_words());
	page.add(
		"from",
		[format!(
			"you go on with the work of the {whose}. Its agents ended \
			 with it, unless it still runs"
		)],
	);
	if let Some(former) = session::find(read, former)?
		&& let Some((kept, at)) = former.kept
	{
		page.add(
			"kept",
			[format!(
				"at its last compaction, {}: {}",
				at.full(),
				line(&kept)
			)],
		);
	}
	let agents = agent::left_by(read, former)?;
	page.add(
		"agents",
		agents.iter().map(|agent| {
			format!(
				"{}{} · last seen {} · told: {} · transcript: {}",
				agent.piece.map(|id| format!("{id} ")).unwrap_or_default(),
				said(&agent.title),
				agent.seen_at.full(),
				clip(&line(&agent.task), 400),
				agent.transcript.as_deref().unwrap_or("not known")
			)
		}),
	);
	let left = state.open.iter().filter(|look| look.standing.changes > 0);
	page.add(
		"changes",
		left.map(|look| {
			format!(
				"{} has {} not committed in {}",
				look.piece.id,
				counted(look.standing.changes, "file"),
				look.standing
					.worktree
					.as_deref()
					.map(|it| it.display().to_string())
					.unwrap_or_default()
			)
		}),
	);
	Ok(page.0.join("\n"))
}
