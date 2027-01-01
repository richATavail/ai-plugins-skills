//! What each screen shows, told as rows and boxes.

use std::{cmp::Reverse, collections::BTreeMap, iter, path::PathBuf};

use ratatui::{
	crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
	layout::Rect,
};

use super::{
	changing::{Changing, Input},
	control::{Control, Over, Screen},
	field::{Field, Laid},
	found::{Found, Working},
	giving,
	load::{Load, Share, Whose},
	looks::Tag,
	paint::{Band, Key, Panel, Part, Row, Sheet, Tab, Tabs, part},
	painting, sets,
	shown::{self, Pick, brief, topic_words},
	spending, trees,
	wrap::{width, wrap},
};
use crate::{
	agent::Agent,
	agent_notes::{AgentNote, NoteKind},
	cleanup::{self, Age},
	computer::Seen,
	flag::Flag,
	flow::{self, Flow, Mark, Outcome},
	follow::{Due, FollowUp},
	happened::Event,
	job::{Job, JobKind},
	kind::Step,
	link::{
		ledger::{Decision, Open, Ticket},
		reviews::Review,
	},
	notes::Kept,
	outcome::{StepLine, StepState},
	piece::{Piece, PieceId, Subject},
	plan::{Look, PlanId, RowLook, Standing},
	plan_page,
	project::name as project_name,
	release::{self, ReleaseLook},
	settings::GB,
	stage::{Stage, Unseen},
	state::{PieceLook, Question, State, WaveLook},
	text::{Moment, clip, counted, lasting, line, tokens},
	worker::WorkerLook,
};

/// The columns from which on boxes stand side by side by themselves.
const WIDE: u16 = 100;

/// The rows from which on the board shows all it has.
const HIGH: u16 = 24;

/// The smallest window that anything is shown in.
pub(crate) const SMALLEST: (u16, u16) = (40, 8);

/// A window's room, and how a sheet uses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Room {
	/// Its columns.
	pub(crate) wide: u16,
	/// Its rows.
	pub(crate) high: u16,
	/// Whether boxes stand one above the other.
	pub(crate) is_stacked: bool,
	/// Whether the tabs of the tools stand above it, which say already whose
	/// view it is.
	pub(crate) has_tabs: bool,
}

impl Room {
	/// The room of a window, where the person did not say how to use it.
	pub(crate) const fn of(wide: u16, high: u16, said: Option<bool>) -> Self {
		let is_stacked = match said {
			Some(is_stacked) => is_stacked,
			None => wide < WIDE,
		};
		Self {
			wide,
			high,
			is_stacked,
			has_tabs: false,
		}
	}

	/// Whether there are too few rows for all of a board.
	const fn is_low(self) -> bool {
		self.high < HIGH && !self.is_stacked
	}
}

/// Small print.
pub(super) fn muted(text: impl AsRef<str>) -> Part {
	part(text, &[Tag::Muted])
}

/// Text of the area's own look.
pub(super) fn bare(text: impl AsRef<str>) -> Part {
	part(text, &[])
}

/// A box.
pub(super) fn panel(
	title: &str,
	tag: Tag,
	hint: impl AsRef<str>,
	rows: Vec<Row>,
) -> Panel {
	Panel {
		title: part(title, &[tag]),
		hint: muted(hint),
		rows,
		grows: false,
		tabs: None,
		most: None,
	}
}

/// How much memory, `31 GB`.
fn gigabytes(bytes: u64) -> String {
	format!("{} GB", (bytes + GB / 2) / GB)
}

/// How long ago something was.
fn since(at: Moment, now: Moment) -> String {
	lasting(now.seconds_since(at))
}

/// A model as a person calls it: `Opus` for `claude-opus-5-6`.
fn model(name: Option<&str>) -> String {
	let name = name.unwrap_or("agent");
	let name = name.strip_prefix("claude-").unwrap_or(name);
	let first = name.split(['-', '[']).next().unwrap_or(name);
	let mut letters = first.chars();
	letters.next().map_or_else(String::new, |letter| {
		letter.to_uppercase().chain(letters).collect()
	})
}

/// Who works on a piece and for how long.
fn worker(agent: &Agent, now: Moment) -> String {
	let waits = match agent.waits_since {
		Some(at) if now.seconds_since(at) > crate::handover::COLD_AFTER => {
			", waits, cold"
		}
		Some(_) => ", waits",
		None => "",
	};
	let who = model(agent.model.as_deref());
	format!("{who}, {}{waits}", since(agent.began_at, now))
}

/// A worker from outside a chat, and for how long, in a few words for a card.
fn outside(look: &WorkerLook, now: Moment) -> String {
	let it = &look.worker;
	let needs = it.own.as_ref().and_then(|own| own.needs.as_ref());
	let waits = match needs {
		Some(_) => ", waits for you",
		None if look.waits => ", waits",
		None => "",
	};
	format!("{}, {}{waits}", clip(&it.name, 40), since(it.began_at, now))
}

/// A worker from outside a chat, in a line of its own.
fn worker_line(look: &WorkerLook, now: Moment) -> Vec<Part> {
	let who = format!("▸ {}", outside(look, now));
	let seen = since(look.worker.seen_at, now);
	vec![
		part(who, &[Tag::Running]),
		muted(format!(" · seen {seen} ago")),
	]
}

/// The lines beneath that: the latest that is known of it, and what it is.
fn worker_more(look: &WorkerLook) -> [Vec<Part>; 2] {
	let own = look.worker.own.as_ref();
	if let Some(own) = own {
		let words = own.needs.as_ref().map_or_else(
			|| muted("  in the background"),
			|needs| part(format!("  needs you: {needs}"), &[Tag::Waiting]),
		);
		let said = look.latest.as_ref();
		let said = said.map_or_else(String::new, |it| format!(" · {it}"));
		let to_say = own.to_say.as_ref();
		let more = to_say.map_or("", |_| " · gets more once it is done");
		return [
			vec![words, muted(said)],
			vec![muted(format!("  Enter opens it, x stops it{more}"))],
		];
	}
	let words = look.latest.as_deref().unwrap_or("it said nothing yet");
	let pid = look.worker.pid();
	let pid = pid.map_or_else(String::new, |it| format!(", process {it}"));
	[
		vec![muted(format!("  {words}"))],
		vec![muted(format!("  outside the chat{pid}"))],
	]
}

/// How full an agent's context is, in a few words for a card.
fn fullness(agent: &Agent) -> String {
	agent
		.percent()
		.map_or_else(String::new, |it| format!(", {it}% full"))
}

/// The mark of a step, and what it is.
const fn mark(state: &StepState) -> (&'static str, Tag) {
	match state {
		StepState::Passed => ("✓", Tag::Passed),
		StepState::Older { .. } | StepState::Unknown(_) => ("◑", Tag::Older),
		StepState::Running(_) => ("▸", Tag::Running),
		StepState::Failed(_) => ("✗", Tag::Failed),
		StepState::Missing => ("·", Tag::Missing),
		StepState::LeftOut(_) => ("–", Tag::Missing),
	}
}

/// A step's name on a card.
fn short(step: &Step) -> String {
	let known = match step {
		Step::Quick => "quick",
		Step::Review => "review",
		Step::SecondReview => "2nd",
		Step::System => "system",
		Step::Full => "full",
		Step::Own(_) => return clip(&step.title(), 10),
	};
	known.to_owned()
}

/// The mark of a whole step: one that was only said to be done looks other than
/// what was seen.
const fn mark_of(line: &StepLine) -> (&'static str, Tag) {
	match (&line.state, &line.said) {
		(StepState::Passed, Some(_)) => ("✓", Tag::Told),
		(state, _) => mark(state),
	}
}

/// How many steps a card has room to name.
const NAMED: usize = 4;

/// The steps of a card in one line. Of more than it has room for, only the
/// first is named that is still lacking.
fn steps(lines: &[StepLine]) -> Vec<Part> {
	let mut parts = Vec::new();
	if lines.len() > NAMED {
		for line in lines {
			let (sign, tag) = mark_of(line);
			parts.push(part(format!("{sign} "), &[tag]));
		}
		let is_done = |it: &&StepLine| {
			matches!(
				it.state,
				StepState::Passed
					| StepState::LeftOut(_)
					| StepState::Older { holds: Some(_), .. }
			)
		};
		let next = lines.iter().find(|it| !is_done(it));
		parts.extend(
			next.map(|it| {
				muted(format!(" next: {}", clip(&it.step.title(), 24)))
			}),
		);
		return parts;
	}
	for line in lines {
		let (sign, tag) = mark_of(line);
		parts.push(muted(format!("{} ", short(&line.step))));
		parts.push(part(format!("{sign}  "), &[tag]));
	}
	parts
}

/// The findings of all reviews of a piece, as a landed card says them.
fn found_words(reviews: &[Review]) -> Option<String> {
	let sum = |of: fn(&Review) -> usize| reviews.iter().map(of).sum::<usize>();
	if reviews.is_empty() {
		return None;
	}
	let all = sum(|it| it.findings.all());
	if all == 0 {
		return Some("reviewed, nothing found".into());
	}
	let mut words = vec![format!("{all} found")];
	for (count, word) in [
		(sum(|it| it.findings.fixed), "fixed"),
		(sum(|it| it.findings.deferred), "put off"),
		(sum(|it| it.findings.invalid), "invalid"),
		(sum(|it| it.findings.open), "open"),
	] {
		if count > 0 {
			words.push(format!("{count} {word}"));
		}
	}
	Some(words.join(", "))
}

/// The one thing most worth knowing of a piece.
fn worth_knowing(look: &PieceLook, state: &State) -> Vec<Part> {
	let failed = |text: String| vec![part(text, &[Tag::Failed])];
	match look.standing.unseen {
		Some(Unseen::BranchGone) => {
			return failed("its branch is gone or renamed".into());
		}
		Some(Unseen::WorktreeGone) => {
			return failed("its worktree is gone".into());
		}
		None => {}
	}
	if let Stage::Dropped(dropped) = &look.standing.stage {
		return vec![muted(format!("dropped: {}", dropped.why))];
	}
	if matches!(look.standing.stage, Stage::Landed(_)) {
		return found_words(&look.reviews).map(muted).into_iter().collect();
	}
	let left = state
		.unfinished
		.iter()
		.find(|it| it.piece == Some(look.piece.id));
	if look.agents.is_empty()
		&& look.standing.changes > 0
		&& let Some(agent) = left
	{
		return failed(format!("{}: {}", agent.left_words(), agent.title));
	}
	let broken = look.steps.iter().find_map(|line| match &line.state {
		StepState::Failed(why) => Some(format!("{}: {why}", line.step.title())),
		_ => None,
	});
	if let Some(broken) = broken {
		return failed(broken);
	}
	let question = state
		.questions
		.iter()
		.find(|it| it.holds.contains(&look.piece.id));
	if let Some(question) = question {
		let words = format!("waits for {}", question.decision.id);
		return vec![part(words, &[Tag::Waiting])];
	}
	let mut parts = Vec::new();
	if look.open_findings() > 0 {
		let words = counted(look.open_findings(), "open finding");
		parts.push(part(words, &[Tag::Failed]));
	}
	let older = look.steps.iter().find_map(|line| match &line.state {
		StepState::Older {
			files, holds: None, ..
		} => Some(format!(
			"{} older by {}",
			short(&line.step),
			counted(files.len(), "file")
		)),
		_ => None,
	});
	if let Some(older) = older {
		if !parts.is_empty() {
			parts.push(muted(", "));
		}
		parts.push(part(older, &[Tag::Older]));
	}
	if !parts.is_empty() {
		return parts;
	}
	if look.may_hold_a_fault {
		let words = "may still hold a fault that was tried";
		return vec![part(words, &[Tag::Breaking])];
	}
	let running = look.steps.iter().find_map(|line| match &line.state {
		StepState::Running(at) => Some(format!(
			"{} running, {}",
			short(&line.step),
			since(*at, state.now)
		)),
		_ => None,
	});
	if let Some(running) = running {
		return vec![part(running, &[Tag::Running])];
	}
	if look.not_in_wave > 0 {
		let count = counted(look.not_in_wave, "commit");
		return vec![part(format!("{count} not in the wave"), &[Tag::Older])];
	}
	if look.standing.changes > 0 {
		let count = counted(look.standing.changes, "file");
		return vec![muted(format!("{count} not committed"))];
	}
	Vec::new()
}

/// How a piece stands that goes through its steps by itself, or did.
fn itself(flow: &Flow) -> Vec<Part> {
	let tag = match flow.state {
		flow::State::Goes if flow.why.is_some() => Tag::Older,
		flow::State::Goes => Tag::Running,
		flow::State::Stopped => Tag::Failed,
		flow::State::Done => Tag::Passed,
	};
	vec![part(flow.standing(), &[tag])]
}

/// Its steps with how each stands: `✓ build  ▶ quick  · review`.
fn its_steps(flow: &Flow) -> Vec<Part> {
	let marks = flow.marks().flat_map(|(step, mark)| {
		let tag = match mark {
			Mark::Open => Tag::Missing,
			Mark::Runs => Tag::Running,
			Mark::Over(Outcome::Passed) => Tag::Passed,
			Mark::Over(Outcome::Left) => Tag::Muted,
			// That colors findings not dealt with too.
			Mark::ToJudge | Mark::Over(_) => Tag::Failed,
		};
		[
			part(format!("{} ", mark.sign()), &[tag]),
			muted(format!("{step}  ")),
		]
	});
	marks.collect()
}

/// A piece on the board: its rows.
fn card(look: &PieceLook, found: &Found, is_low: bool) -> Vec<Row> {
	let (state, piece) = (&found.state, &look.piece);
	let key = Key::Piece(piece.id);
	let row = |left, right| Row::of(&key, left, right);
	let name = vec![part(&piece.name, &[Tag::Heading])];
	let mut rows = vec![row(name, vec![muted(piece.id.to_string())])];
	let commits = counted(look.standing.commits, "commit");
	let mut second = Vec::new();
	match &look.standing.stage {
		Stage::Landed(landing) => {
			let commit = landing.commit.get(..7).unwrap_or(&landing.commit);
			second.push(muted(format!("{commit} · {commits}")));
			if landing.is_told {
				second.push(part(" told", &[Tag::Told]));
			}
		}
		_ => {
			if let Some(agent) = look.agents.first() {
				second.push(part(worker(agent, state.now), &[Tag::Running]));
				let is_full = agent.is_full(state.settings.full_percent);
				let tag = if is_full { Tag::Older } else { Tag::Muted };
				second.push(part(fullness(agent), &[tag]));
				if look.agents.len() > 1 {
					let more = look.agents.len() - 1;
					second.push(muted(format!(" and {more} more")));
				}
				second.push(muted(" · "));
			} else if let Some(worker) = state.workers_on(Some(piece.id)).next()
			{
				let words = outside(worker, state.now);
				second.push(part(words, &[Tag::Running]));
				second.push(muted(" · "));
			}
			second.push(muted(commits));
			if let Some(wave) = &piece.wave {
				second.push(muted(format!(" · in wave {wave}")));
			}
		}
	}
	let whose = found.chat_of(&piece.session);
	let whose = whose.map(|name| muted(brief(name))).into_iter().collect();
	rows.push(row(second, whose));
	let flow = state.flow(piece.id).filter(|_| !piece.is_finished());
	rows.extend(flow.map(|it| row(itself(it), Vec::new())));
	if !look.steps.is_empty() {
		rows.push(row(steps(&look.steps), Vec::new()));
	}
	let last = worth_knowing(look, state);
	if !is_low && !last.is_empty() {
		rows.push(row(last, Vec::new()));
	}
	rows
}

/// The line of a wave above its pieces.
fn wave_row(look: &WaveLook) -> Row {
	let (sign, tag) = mark(&look.full.state);
	let name = part(format!("Wave {}  ", look.wave.name), &[Tag::Heading]);
	let mut left = if look.wave.cleaned_at.is_some() {
		vec![name, muted("cleaned up")]
	} else {
		vec![name, muted("full "), part(sign, &[tag])]
	};
	if let StepState::Failed(why) = &look.full.state {
		left.push(part(format!("  {why}"), &[Tag::Failed]));
	}
	let right = match &look.standing.stage {
		Stage::Landed(landing) => {
			landing.commit.get(..7).unwrap_or_default().to_owned()
		}
		_ => String::new(),
	};
	Row::of(&Key::Wave(look.wave.name.clone()), left, vec![muted(right)])
}

/// The cards of a lane, each wave's together under its line.
fn lane<'a>(
	looks: impl Iterator<Item = &'a PieceLook>,
	waves: &[&WaveLook],
	found: &Found,
	is_low: bool,
) -> Vec<Row> {
	let looks: Vec<&PieceLook> = looks.collect();
	let mut rows: Vec<Row> = Vec::new();
	let mut add = |more: Vec<Row>| {
		if !rows.is_empty() {
			rows.push(Row::default());
		}
		rows.extend(more);
	};
	for wave in waves {
		add(vec![wave_row(wave)]);
		for look in &looks {
			if look.piece.wave.as_ref() == Some(&wave.wave.name) {
				add(card(look, found, is_low));
			}
		}
	}
	for look in &looks {
		let wave = look.piece.wave.as_ref();
		if !waves.iter().any(|it| Some(&it.wave.name) == wave) {
			add(card(look, found, is_low));
		}
	}
	rows
}

/// The rows of the plan that the session began and named no piece for, which
/// the board would else know nothing of. What a row is a part of is left out
/// where the part is there itself.
pub(crate) fn without_piece<'a>(
	state: &'a State,
	is: &Standing,
) -> Vec<&'a RowLook> {
	let all = || state.plan.iter().flat_map(|look| &look.rows);
	let is_on = |it: &&RowLook| {
		matches!(it.standing, Standing::InProgress | Standing::Built)
			&& (it.row.begun_at.is_some() || it.row.built_at.is_some())
	};
	all()
		.filter(is_on)
		.filter(|it| it.standing == *is && it.open.is_empty())
		.filter(|it| {
			let mut on = all().filter(is_on);
			!on.any(|part| part.row.group == Some(it.row.number))
		})
		.collect()
}

/// Such a row on the board.
fn row_card(look: &Look, it: &RowLook) -> Vec<Row> {
	let key = Key::PlanRow(it.row.number);
	let name = vec![part(line(&it.row.title), &[Tag::Heading])];
	let words = if it.standing == Standing::Built {
		"built, by the plan · no branch named"
	} else {
		"begun, by the plan · no branch named"
	};
	let id = vec![muted(look.plan.named(&it.row))];
	vec![
		Row::of(&key, name, id),
		Row::of(&key, vec![muted(words)], Vec::new()),
	]
}

/// What a flag says last, and who did.
fn flag_words(flag: &Flag) -> (String, &'static str) {
	let last = flag.lines.last();
	let of_person = flag.lines.iter().rfind(|it| it.is_persons);
	let said = of_person.map(|it| it.text.clone()).unwrap_or_default();
	let answer = if last.is_some_and(|it| !it.is_persons) {
		"answered"
	} else {
		"no answer yet"
	};
	(said, answer)
}

/// The name of a piece that is not among those looked at.
fn name_of(found: &Found, id: PieceId) -> String {
	let looks = found.state.open.iter().chain(&found.state.finished);
	let mut pieces = looks.map(|look| &look.piece).chain(&found.retired);
	pieces
		.find(|piece| piece.id == id)
		.map_or_else(|| id.to_string(), |piece| piece.name.clone())
}

/// The pieces that a question holds up, by name.
fn holds(found: &Found, holds: &[PieceId]) -> String {
	if holds.is_empty() {
		return "holds nothing that was said".into();
	}
	let names: Vec<String> =
		holds.iter().map(|id| name_of(found, *id)).collect();
	format!("holds {}", names.join(", "))
}

/// The questions to show, by what the person picked.
fn questions<'a>(state: &'a State, pick: &Pick) -> Vec<&'a Question> {
	let is_shown = |it: &&Question| match pick {
		Pick::EveryTopic => true,
		Pick::Topic(topic) => it.decision.topic == *topic,
		_ => !state.scope.is_known() || state.scope.has_question(it),
	};
	state.questions.iter().filter(is_shown).collect()
}

/// The open tickets to show, likewise.
fn tickets<'a>(state: &'a State, pick: &Pick) -> Vec<&'a Ticket> {
	let is_known = state.scope.is_known();
	// What a piece is for is of the work, whichever topic it is in.
	let is_of_piece = |ticket: &Ticket| {
		state.open.iter().any(|look| {
			look.piece.tickets.iter().any(|id| {
				*id == ticket.name
					|| ticket.name.rsplit(' ').next() == Some(id.as_str())
			})
		})
	};
	let is_shown = |it: &&Ticket| match pick {
		Pick::EveryTopic => true,
		Pick::Topic(topic) => it.topic == *topic,
		// With a plan, beads are seen there: here is what waits for the person.
		_ => {
			(state.plan.is_none() || !it.is_bead)
				&& (!is_known || state.scope.has_ticket(it) || is_of_piece(it))
		}
	};
	state.tickets.iter().filter(is_shown).collect()
}

/// How many other topics the board names, those with the most first.
const TOPICS_NAMED: usize = 3;

/// How many there are of each topic.
fn in_topics<'a>(
	all: impl IntoIterator<Item = Option<&'a String>>,
) -> BTreeMap<Option<&'a String>, usize> {
	let mut counts = BTreeMap::new();
	for topic in all {
		*counts.entry(topic).or_default() += 1;
	}
	counts
}

/// What of the ledger the board leaves out, by topic, in one line; or that it
/// leaves out nothing, and why.
fn left_out(state: &State, pick: &Pick) -> Option<Row> {
	let words = if let Pick::Topic(topic) = pick {
		let topic = topic_words(topic.as_deref());
		format!("  Shown of the ledger is only {topic} · Esc goes back")
	} else if !state.scope.is_known() {
		let topics = state.questions.iter();
		let topics = topics.map(|it| it.decision.topic.as_ref());
		// With one topic there is nothing to mistake.
		if state.scope.sessions.is_empty() || in_topics(topics).len() < 2 {
			return None;
		}
		"  The ledger does not tell the topic of the work here: shown is \
		 every topic's"
			.to_owned()
	} else {
		let shown = questions(state, &Pick::All);
		let mut rest: Vec<_> = state
			.questions
			.iter()
			.filter(|it| {
				!shown.iter().any(|one| one.decision.id == it.decision.id)
			})
			.map(|it| it.decision.topic.as_ref())
			.collect();
		let shown = tickets(state, &Pick::All);
		rest.extend(
			state
				.tickets
				.iter()
				.filter(|it| state.plan.is_none() || !it.is_bead)
				.filter(|it| !shown.iter().any(|one| one.name == it.name))
				.map(|it| it.topic.as_ref()),
		);
		if rest.is_empty() {
			return None;
		}
		let left = rest.len();
		// What is in no topic is left out for the chat that put it down, also
		// where the work here is in none.
		let has_others = state.scope.is_one_chat
			|| *pick == Pick::All && rest.contains(&None);
		if *pick == Pick::EveryTopic {
			"  Shown is every topic's · Esc only those of the work here"
				.to_owned()
		} else {
			let mut all: Vec<_> = in_topics(rest).into_iter().collect();
			all.sort_by_key(|(_, count)| Reverse(*count));
			// One more is named rather than counted.
			let most = if all.len() == TOPICS_NAMED + 1 {
				all.len()
			} else {
				TOPICS_NAMED
			};
			let others = all.split_off(most.min(all.len()));
			let mut named: Vec<String> = all
				.into_iter()
				.map(|(topic, count)| match topic {
					Some(topic) => format!("{count} in {}", line(topic)),
					None => format!("{count} in no topic"),
				})
				.collect();
			if !others.is_empty() {
				let count: usize = others.iter().map(|it| it.1).sum();
				named.push(format!("{count} in {} others", others.len()));
			}
			let whose = if has_others {
				"other chats and topics"
			} else {
				"other topics"
			};
			format!("  T shows {left} more, of {whose}: {}", named.join(", "))
		}
	};
	Some(Row::plain(vec![muted(words)]))
}

/// What waits on the person, and what is flagged.
fn waiting(found: &Found, room: Room, pick: &Pick) -> Vec<Row> {
	let mut rows = Vec::new();
	let now = found.state.now;
	let mut questions = questions(&found.state, pick);
	questions.sort_by_key(|it| !it.decision.waits());
	for question in questions {
		let decision = &question.decision;
		let key = Key::Question(decision.id.clone());
		let title = ledger_pane::links::labels(&decision.title);
		let left = vec![part("? ", &[Tag::Waiting]), bare(&title)];
		let about = if decision.answer.is_some() {
			"you answered; not settled yet".to_owned()
		} else {
			holds(found, &question.holds)
		};
		let time = muted(since(decision.raised_at, now));
		if room.is_stacked {
			rows.push(Row::of(&key, left, vec![time]));
			let about = format!("  {} · {about}", decision.id);
			rows.push(Row::of(&key, vec![muted(about)], Vec::new()));
		} else {
			let about = format!("{} · {about}   ", decision.id);
			rows.push(Row::of(&key, left, vec![muted(about), time]));
		}
	}
	for flag in &found.state.flags {
		let (said, answer) = flag_words(flag);
		let left = vec![
			part("⚑ ", &[Tag::Flagged]),
			bare(name_of(found, flag.piece)),
			muted(format!(" · you: {said}")),
		];
		let right = vec![part(answer, &[Tag::Flagged])];
		rows.push(Row::of(&Key::Flag(flag.piece), left, right));
	}
	rows
}

/// How many rows the ledger's box has at most, so that many tickets leave the
/// board its room.
const IN_LEDGER: usize = 6;

/// How many rows the box of the jobs has at most, for the same reason.
const IN_JOBS: usize = 5;

/// The same for the work of a row of the plan, above what else is told of it.
const IN_ROW: usize = 12;

/// How much is open of what is shown: the ledger's own count without what is
/// left out.
fn counts(state: &State, all: Open, pick: &Pick) -> Open {
	let beads = |all: &[&Ticket]| all.iter().filter(|it| it.is_bead).count();
	let shown = tickets(state, pick);
	match pick {
		Pick::EveryTopic => return all,
		Pick::Topic(_) => {
			let beads = beads(&shown);
			return Open {
				decisions: questions(state, pick).len(),
				beads,
				tickets: shown.len() - beads,
			};
		}
		_ if !state.scope.is_known() && state.plan.is_none() => return all,
		_ => {}
	}
	let every = tickets(state, &Pick::EveryTopic);
	let left = every.len() - shown.len();
	let beads = beads(&every) - beads(&shown);
	let asked = state.questions.len() - questions(state, pick).len();
	Open {
		decisions: all.decisions.saturating_sub(asked),
		// The ledger counts more than it lists, and with a plan none is here.
		beads: if state.plan.is_some() {
			0
		} else {
			all.beads.saturating_sub(beads)
		},
		tickets: all.tickets.saturating_sub(left - beads),
	}
}

/// The ledger's box, with what is open there on the tab that is picked. What
/// waits on the person comes first, and their flags stand with it.
fn ledger_box(
	found: &Found,
	open: Open,
	picked: Tab,
	waits: Vec<Row>,
	pick: &Pick,
) -> Panel {
	let (mut rows, mut flags) = (Vec::new(), Vec::new());
	for row in waits {
		match row.key {
			Some(Key::Flag(_)) => flags.push(row),
			_ => rows.push(row),
		}
	}
	if picked == Tab::All {
		rows.append(&mut flags);
	}
	if matches!(picked, Tab::Beads | Tab::Tickets) {
		rows.clear();
	}
	let is_on = |ticket: &&Ticket| match picked {
		Tab::All => true,
		Tab::Decisions => false,
		Tab::Beads => ticket.is_bead,
		Tab::Tickets => !ticket.is_bead,
	};
	let tickets = tickets(&found.state, pick).into_iter();
	rows.extend(tickets.filter(is_on).map(|ticket| {
		let status = ticket.status.as_deref().unwrap_or_default();
		let about = match (ticket.is_bead, status) {
			(true, "") => format!("bd {}", ticket.name),
			(true, status) => format!("bd {} · {status}", ticket.name),
			(false, "") => ticket.name.clone(),
			(false, status) => format!("{} · {status}", ticket.name),
		};
		let left = vec![part("● ", &[Tag::Muted]), bare(&ticket.title)];
		Row::of(&Key::Ticket(ticket.name.clone()), left, vec![muted(about)])
	}));
	if rows.is_empty() {
		rows.push(Row::plain(vec![muted("Nothing of this is open.")]));
	}
	let tickets = open.beads + open.tickets;
	let all = open.decisions + tickets;
	Panel {
		tabs: Some(Tabs {
			picked,
			counts: [all, open.decisions, open.beads, open.tickets],
		}),
		most: Some(IN_LEDGER),
		..panel("Ledger", Tag::Waiting, "> next tab · Enter opens", rows)
	}
}

/// A job's row: its number, what it is, how far, and what it takes.
fn job_row(job: &Job, found: &Found, room: Room) -> Row {
	let state = &found.state;
	let is_break = job.kind == JobKind::Break;
	let (sign, tag) = match job.began_at {
		_ if is_break => ("⚠ ", Tag::Breaking),
		Some(_) => ("▶ ", Tag::Running),
		None => ("⧗ ", Tag::Muted),
	};
	let name = match (&job.why, &job.subject) {
		(Some(why), _) if is_break => format!("breaking: {why}"),
		_ => job.title(),
	};
	let mut left = vec![
		part(sign, &[tag]),
		muted(format!("{} ", job.id)),
		bare(format!("{name}  ")),
	];
	if job.project != state.project {
		let project = project_name(&job.project);
		left.push(muted(format!("of {project}  ")));
	}
	if !job.host.is_empty() {
		left.push(muted(format!("on {}  ", job.host)));
	}
	let limits = job.most_bytes.map(|most| {
		format!(
			" · at most {} and {}",
			gigabytes(most),
			lasting(job.most_seconds)
		)
	});
	let silent = state.silence(job).map(|it| format!(" · {it}"));
	let limits = job.progress()
		+ &silent.unwrap_or_default()
		+ &limits.unwrap_or_default();
	if job.began_at.is_some() {
		let ran = job.ran_ms / 1000;
		if let Some(&usual) = found.usual.get(&job.id)
			&& usual > 0
			&& !room.is_stacked
		{
			let full =
				usize::try_from(ran.min(usual) * 16 / usual).unwrap_or(0);
			left.push(part("━".repeat(full), &[Tag::Running]));
			left.push(muted("━".repeat(16 - full)));
			left.push(muted(format!(
				"  {} of about {}{limits}",
				lasting(ran),
				lasting(usual)
			)));
		} else {
			left.push(muted(format!("{}{limits}", lasting(ran))));
		}
	} else if job.runner.is_some() {
		let what = state.waits_for(job);
		let since = lasting(state.now.seconds_since(job.asked_at));
		left.push(muted(format!("waits {since}, {what}{limits}")));
	}
	let takes = if job.is_alone {
		"alone".to_owned()
	} else {
		String::new()
	};
	let memory = if job.began_at.is_some() {
		gigabytes(job.held)
	} else {
		gigabytes(job.expects)
	};
	let takes = if found.state.handed.contains(&job.id) {
		format!("handed over {takes}")
	} else {
		takes
	};
	let cores = match job.cores {
		0 => String::new(),
		cores => format!(
			" · {}",
			counted(usize::try_from(cores).unwrap_or(0), "core")
		),
	};
	let right = muted(format!("{memory}{cores} {takes}").trim());
	Row::of(&Key::Job(job.id), left, vec![right])
}

/// The memory that all jobs hold, of what there is to share.
fn in_use(found: &Found) -> String {
	// What another computer has is none of this one's.
	let here = found.state.jobs.iter().filter(|job| job.host.is_empty());
	let held: u64 = here.map(|job| job.held).sum();
	format!("{} of {} in use", held.div_ceil(GB), gigabytes(found.share))
}

/// How many chats are named in one line at most.
const CHATS_NAMED: usize = 3;

/// Each of several that coordinate work, with its own context and its own
/// agents: one number for all would be nobody's.
fn each_of(several: &[&Working], state: &State) -> Vec<Part> {
	let mut parts = Vec::new();
	for working in several.iter().take(CHATS_NAMED) {
		if !parts.is_empty() {
			parts.push(bare("   "));
		}
		let session = &working.session;
		let name = brief(&session.called());
		if session.is_silent(state.now) {
			let words = format!("{name} runs, but is not heard");
			parts.push(part(words, &[Tag::Waiting]));
			continue;
		}
		let size = session.context.map_or_else(
			|| "size not known yet".to_owned(),
			|it| format!("{} of {}", tokens(it.tokens), tokens(it.window)),
		);
		let agents = state.agents.iter();
		let agents = agents.filter(|it| it.session == session.id).count();
		let workers = state.workers.iter();
		let workers = workers.filter(|it| it.worker.session == session.id);
		let mut words = vec![format!("{name} {size}")];
		let costs = state.costs.as_ref();
		let own = costs.and_then(|it| it.sessions.get(&session.id));
		words.extend(own.map(|it| format!("{it} with its agents")));
		words.push(counted(agents, "agent"));
		let workers = workers.count();
		if workers > 0 {
			words.push(counted(workers, "worker"));
		}
		parts.push(muted(words.join(" · ")));
	}
	if several.len() > CHATS_NAMED {
		let more = several.len() - CHATS_NAMED;
		parts.push(muted(format!("   and {more} more, s shows them")));
	}
	parts
}

/// The line of whoever coordinates the work.
fn orchestrator(found: &Found, room: Room) -> Row {
	let state = &found.state;
	let with_work = || found.sessions.iter().filter(|it| it.has_work);
	let there = with_work().find(|it| it.session.hears(state.now));
	let silent = || with_work().find(|it| it.session.is_silent(state.now));
	let mut parts = Vec::new();
	let several: Vec<&Working> = with_work()
		.filter(|it| !it.session.is_gone(state.now))
		.collect();
	match (there.or_else(silent), with_work().next()) {
		(Some(_), _) if several.len() > 1 => {
			parts.extend(each_of(&several, state));
		}
		(Some(silent), _) if silent.session.is_silent(state.now) => {
			let words = format!(
				"nothing heard of the orchestrator since {}, but it still runs \
				 · type /reload-plugins there",
				silent.session.seen_at.label(state.now)
			);
			parts.push(part(words, &[Tag::Waiting]));
		}
		(Some(working), _) => {
			let size = working.session.context.map_or_else(
				|| "size not known yet".to_owned(),
				|it| format!("{} of {}", tokens(it.tokens), tokens(it.window)),
			);
			parts.push(muted(format!("orchestrator {size}")));
			let costs = state.costs.as_ref();
			let own = costs.and_then(|it| it.sessions.get(&working.session.id));
			parts.extend(
				own.map(|it| muted(format!(" · {it} with its agents"))),
			);
			let is_there = |agent: &&Agent| !state.is_gone(&agent.session);
			let agents = state.agents.iter().filter(is_there).count();
			parts.push(muted(format!(" · {}", counted(agents, "agent"))));
			if !state.workers.is_empty() {
				let count = counted(state.workers.len(), "worker");
				parts.push(muted(format!(" · {count}")));
			}
		}
		(None, Some(gone)) => {
			let words = format!(
				"orchestrator gone since {} · s, then g gives its work to another",
				gone.session.seen_at.label(state.now)
			);
			parts.push(part(words, &[Tag::Failed]));
		}
		(None, None) => parts.push(muted("no orchestrator")),
	}
	if !state.due.is_empty() {
		parts.push(muted(format!(" · {} due, e shows them", state.due.len())));
	}
	let right = if !state.jobs.is_empty() && room.is_low() {
		vec![muted(in_use(found))]
	} else {
		Vec::new()
	};
	Row {
		left: parts,
		right,
		key: None,
	}
}

/// The finished pieces and waves that the person has not acknowledged.
pub(crate) fn to_acknowledge(found: &Found) -> Vec<Subject> {
	let pieces = found.state.finished.iter().map(|look| &look.piece);
	let pieces = pieces
		.filter(|piece| piece.retired_at.is_none())
		.map(|piece| Subject::Piece(piece.id));
	let waves = found.state.waves.iter().map(|look| &look.wave);
	let waves = waves
		.filter(|wave| wave.retired_at.is_none())
		.filter(|wave| wave.landed.is_some() || wave.dropped.is_some())
		.map(|wave| Subject::Wave(wave.name.clone()));
	pieces.chain(waves).collect()
}

/// Whose questions and tickets the board shows, by the ledger's topics; `None`
/// where that is not known.
fn topic(found: &Found, pick: &Pick) -> Option<String> {
	let state = &found.state;
	match pick {
		Pick::EveryTopic => return Some("every topic".into()),
		Pick::Topic(topic) => return Some(topic_words(topic.as_deref())),
		_ => {}
	}
	if let Some(alone) = &found.alone {
		return Some(alone.name.clone());
	}
	if !state.scope.is_known() {
		return (!found.names.is_empty()).then(|| "all chats".into());
	}
	let mut topics: Vec<String> = state
		.scope
		.topics
		.iter()
		.flatten()
		.map(|it| line(it))
		.collect();
	topics.sort();
	topics.dedup();
	Some(match &*topics {
		[] => "no topic".into(),
		// Two still tell where one is; more would push out what waits.
		[_] | [_, _] => topics.join(", "),
		_ => format!("{} topics", topics.len()),
	})
}

/// The line at the top.
fn top(control: &Control, found: &Found, room: Room, place: &str) -> Row {
	let found = found.on_board();
	let state = &found.state;
	let mut left = vec![bare(project_name(&state.project))];
	if !room.has_tabs {
		left.insert(0, bare("Foreman   "));
	}
	if !place.is_empty() {
		left.push(bare(format!(" › {place}")));
	} else {
		if let Some(topic) = topic(found, &control.shown) {
			let press = plain(KeyCode::Char('T'));
			let mut add = |part: Part| left.push(Part { press, ..part });
			add(bare(format!(" › {topic}")));
			if !found.names.is_empty() && control.shown == Pick::All {
				add(muted("  T picks a chat"));
			}
		}
		if let Some(at) = found.left_at.filter(|_| control.is_first) {
			let words =
				format!("   since you last looked, {}", since(at, state.now));
			left.push(muted(words));
		}
	}
	let mut right = Vec::new();
	let mut add = |count: usize, words: &str, tag: Tag| {
		if count > 0 {
			right.push(part(format!("   {count} {words}"), &[tag]));
		}
	};
	let waits = questions(state, &control.shown)
		.into_iter()
		.filter(|it| it.decision.waits())
		.count();
	add(waits, "waiting", Tag::Waiting);
	add(state.flags.len(), "flagged", Tag::Flagged);
	add(to_acknowledge(found).len(), "to acknowledge", Tag::Landed);
	if right.is_empty() && place.is_empty() {
		right.push(muted("nothing waits on you"));
	}
	Row {
		left,
		right,
		key: None,
	}
}

/// How much of the limits of the subscription is used, in one line.
fn limits(state: &State) -> Option<Row> {
	if state.limits.is_empty() {
		return None;
	}
	let is_plans = !state.limits.iter().any(crate::limits::Limit::is_spending);
	let what = if is_plans { "Subscription" } else { "Limits" };
	let mut parts = vec![muted(format!("  {what} used: "))];
	for (at, limit) in state.limits.iter().enumerate() {
		if at > 0 {
			parts.push(muted(" · "));
		}
		let words = limit.words(state.now);
		let is_near = limit.percent() >= state.settings.limits_percent;
		parts.push(if is_near {
			part(words, &[Tag::Waiting])
		} else {
			muted(words)
		});
	}
	let heard = crate::limits::heard(&state.limits, state.now);
	parts.extend(heard.map(|it| muted(format!(" · {it}"))));
	Some(Row::plain(parts))
}

/// What work costs, in one line; none where Claude is not billed by use. What
/// matters least comes last, where a narrow window cuts it.
fn costs(state: &State) -> Option<Row> {
	let costs = state.costs.as_ref()?;
	let mut parts = vec![muted("  Cost, estimated: ")];
	for (at, spent) in costs
		.spent(&state.settings, state.now)
		.into_iter()
		.enumerate()
	{
		if at > 0 {
			parts.push(muted(" · "));
		}
		parts.push(if spent.is_reached {
			part(spent.words, &[Tag::Waiting])
		} else {
			muted(spent.words)
		});
	}
	if let Some(here) = costs.projects.get(&state.project)
		&& costs.projects.len() > 1
	{
		parts.push(muted(format!(", {here} of it here")));
	}
	if let Some((month, cost)) = &costs.earlier {
		parts.push(muted(format!(" · {month} {cost}")));
	}
	if costs.is_unsure {
		parts.push(muted(" · a model without a known price is in it"));
	}
	Some(Row::plain(parts))
}

/// What each session does now, of which there may be several; in a low window
/// only the first line.
fn now_on(found: &Found, is_low: bool) -> Vec<Row> {
	let state = &found.state;
	let mut rows = Vec::new();
	for it in state.now_on.iter().filter(|it| it.is_known()) {
		let label = if rows.is_empty() {
			"  Now  "
		} else {
			"       "
		};
		let mut left = vec![muted(label)];
		if let Some(name) = found.chat_of(&it.session) {
			left.push(muted(format!("{}: ", brief(name))));
		}
		let without = left.len();
		left.extend(it.on.as_ref().map(bare));
		let asks = |one: &&Question| {
			one.decision.waits() && one.decision.raised_by_session == it.session
		};
		let asked = state.questions.iter().filter(asks).count();
		if let Some(words) = it.doing(asked, state.now) {
			if left.len() > without {
				left.push(muted(" · "));
			}
			left.push(match (it.is_working(), asked) {
				(true, _) => part(words, &[Tag::Running]),
				(false, 0) => muted(words),
				(false, _) => part(words, &[Tag::Waiting]),
			});
		}
		if left.len() > without {
			rows.push(Row::plain(left));
		}
		for words in it.left_in_words(state.now) {
			let label = if rows.is_empty() {
				"  Now  "
			} else {
				"       "
			};
			rows.push(Row::plain(vec![muted(label), muted(words)]));
		}
	}
	// One on a piece stands with that.
	for worker in state.workers_on(None) {
		let mut line = vec![muted(if rows.is_empty() {
			"  Now  "
		} else {
			"       "
		})];
		line.extend(worker_line(worker, state.now));
		line.push(muted(" · on no piece"));
		rows.push(Row::plain(line));
	}
	rows.truncate(if is_low { 1 } else { rows.len() });
	rows
}

/// The plan in one line of the board; of several chats' the one made last.
fn plan_in_line(found: &Found) -> Option<Row> {
	let look = found.state.plan.as_ref()?;
	let mut hint = String::new();
	let whose = found.planner.as_deref().and_then(|it| found.chat_of(it));
	if let Some(name) = whose {
		hint = format!("of {}", brief(name));
		if found.other_plans > 0 {
			let more = counted(found.other_plans, "more plan");
			hint += &format!(", and {more}");
		}
		hint += " · ";
	}
	Some(Row {
		left: vec![muted(format!("  Plan {}", plan_page::in_line(look)))],
		right: vec![muted(format!("{hint}p opens it"))],
		key: None,
	})
}

/// The sign of a row of the plan, and how it is drawn.
const fn plan_mark(standing: &Standing) -> (&'static str, Tag) {
	match standing {
		Standing::Done => ("✓", Tag::Passed),
		Standing::InProgress => ("▶", Tag::Running),
		Standing::Built => ("●", Tag::Committed),
		Standing::Ready => ("○", Tag::Developing),
		Standing::Unseen => ("!", Tag::Failed),
		Standing::Waits(_) => ("?", Tag::Waiting),
		Standing::Held(_) => ("‖", Tag::Older),
		Standing::Planned(_) => ("·", Tag::Muted),
		Standing::Dropped(_) => ("✗", Tag::Muted),
	}
}

/// A row of the plan in the table.
fn plan_row(look: &Look, it: &RowLook, wide: usize, now: Moment) -> Row {
	let (sign, tag) = plan_mark(&it.standing);
	let inner = if it.row.group.is_some() { "  " } else { "" };
	let called = line(&it.row.called());
	let name = format!("{inner}{called:<wide$}  ");
	let mut left = vec![part(format!("{inner}{sign} "), &[tag])];
	left.push(part(name.trim_start(), &[Tag::Heading]));
	let title = line(&it.row.title);
	left.push(if it.row.is_over() {
		muted(title)
	} else {
		bare(title)
	});
	let mut right = Vec::new();
	let pr: Vec<String> = it
		.row
		.pointers
		.iter()
		.filter(|it| it.kind == "pr")
		.map(|it| format!("#{}", line(&it.to)))
		.collect();
	let state = match (&it.standing, it.row.done_at) {
		(Standing::Done, Some(at)) => {
			let by = if pr.is_empty() {
				String::new()
			} else {
				format!(" · {}", pr.join(", "))
			};
			format!("done {}{by}", at.label(now))
		}
		_ => plan_page::standing_words(look, it),
	};
	right.push(part(state, &[tag]));
	let mut more = plan_page::progress_words(it);
	more.extend(it.row.target.as_ref().map(|it| line(it)));
	if let Some(word) = look.plan.since_approval(&it.row) {
		more.push(word.into());
	}
	if !more.is_empty() {
		right.push(muted(format!(" · {}", more.join(" · "))));
	}
	Row::of(&Key::PlanRow(it.row.number), left, right)
}

/// A release in a line: how its list is, and how far it has come.
fn release_row(it: &ReleaseLook<'_>, wide: usize, now: Moment) -> Row {
	let (sign, tag) = if it.release.is_under_way() {
		("▶", Tag::Running)
	} else if !it.rows.is_empty() && it.built() == it.rows.len() {
		("●", Tag::Committed)
	} else {
		("·", Tag::Muted)
	};
	let name = line(&it.release.name);
	let left = vec![
		part(format!("{sign} "), &[tag]),
		part(format!("{name:<wide$}  "), &[Tag::Heading]),
		bare(it.list_words("you", now)),
	];
	let right = vec![muted(it.progress_words())];
	Row::of(&Key::Release(it.release.name.clone()), left, right)
}

/// The release that is under way in a line of the board, with what its session
/// waits for.
fn release_in_line(found: &Found) -> Option<Row> {
	let state = &found.state;
	let look = state.plan.as_ref()?;
	let it = release::under_way(look)?;
	let mut words = format!(
		"  Release {} · {}",
		line(&it.release.name),
		it.progress_words()
	);
	let mut all = state.now_on.iter();
	let own = all.find(|it| Some(&it.session) == found.planner.as_ref());
	let waits = own
		.filter(|it| !it.is_working())
		.and_then(|it| it.runs_in_words(state.now));
	if let Some(waits) = waits {
		words += &format!(" · waits for: {waits}");
	}
	Some(Row::plain(vec![part(words, &[Tag::Running])]))
}

/// All of one release.
fn whole_release(name: &str, found: &Found) -> Vec<Band> {
	let look = found.plan.as_ref();
	let its = look.and_then(|look| Some((look, release::look(look, name)?)));
	let Some((look, its)) = its else {
		let words = "The plan has no such release any more.";
		return vec![Band::Bare(Row::plain(vec![muted(words)]))];
	};
	let now = found.state.now;
	let wide = look
		.rows
		.iter()
		.map(|it| line(&it.row.called()).chars().count())
		.max()
		.unwrap_or(0);
	let mut rows: Vec<Row> = Vec::new();
	for one in &its.rows {
		rows.push(plan_row(look, one, wide, now));
		let number = Some(one.row.number);
		let parts = look.rows.iter().filter(|it| it.row.group == number);
		rows.extend(parts.map(|it| plan_row(look, it, wide, now)));
	}
	if rows.is_empty() {
		let words = "Nothing is in it: t on a row of the plan puts it here.";
		rows.push(Row::plain(vec![muted(words)]));
	}
	let hint =
		format!("{} · {}", its.list_words("you", now), its.progress_words());
	let title = format!("{} {}", look.plan.id, line(&its.release.name));
	let mut boxes = vec![Panel {
		grows: true,
		..panel(&title, Tag::Heading, hint, rows)
	}];
	if !its.needed.is_empty() {
		let rows = its
			.needed
			.iter()
			.map(|(one, by)| {
				let mut row = plan_row(look, one, wide, now);
				let words =
					format!("  {} comes after it", line(&by.row.called()));
				row.left.push(muted(words));
				row
			})
			.collect();
		let hint = "t puts one into a release";
		let title = "Needed, and not in it";
		boxes.push(panel(title, Tag::Waiting, hint, rows));
	}
	if !its.dropped.is_empty() {
		let rows = its.dropped.iter();
		let rows = rows.map(|it| plan_row(look, it, wide, now)).collect();
		boxes.push(panel("Dropped from the plan", Tag::Heading, "", rows));
	}
	if !its.release.mended.is_empty() {
		let mended = its.release.mended.iter();
		let rows = mended
			.map(|it| {
				let key = Key::Whole("Also mended", it.what.clone());
				let at = vec![muted(it.at.label(now))];
				Row::of(&key, vec![bare(line(&it.what))], at)
			})
			.collect();
		boxes.push(panel("Also mended", Tag::Heading, "", rows));
	}
	boxes.into_iter().map(|it| Band::Boxes(vec![it])).collect()
}

/// The plan: what it is about, its releases, and all its rows.
fn plan(control: &Control, found: &Found) -> Vec<Band> {
	let is_it =
		|look: &&Look| control.plan.is_none_or(|picked| picked == look.plan.id);
	let Some(look) = found.plan.as_ref().filter(is_it) else {
		let words = if control.plan.is_some() {
			"Looking …"
		} else {
			"There is no open plan. The session that coordinates the work can \
			 keep one here, with foreman's tool plan."
		};
		return vec![Band::Bare(Row::plain(vec![muted(words)]))];
	};
	let wide = look
		.rows
		.iter()
		.map(|it| line(&it.row.called()).chars().count())
		.max()
		.unwrap_or(0);
	let mut rows: Vec<Row> = Vec::new();
	for top in look.rows.iter().filter(|it| it.row.group.is_none()) {
		rows.push(plan_row(look, top, wide, found.state.now));
		let number = Some(top.row.number);
		let parts = look.rows.iter().filter(|it| it.row.group == number);
		rows.extend(parts.map(|it| plan_row(look, it, wide, found.state.now)));
	}
	let about = &look.plan.about;
	let key = Key::Whole("What the plan is about", about.clone());
	let mut bands: Vec<Band> = about
		.lines()
		.take(4)
		.map(|it| {
			let left = vec![muted(format!("  {}", line(it)))];
			Band::Bare(Row::of(&key, left, Vec::new()))
		})
		.collect();
	let mut hint = format!(
		"{} · {} open",
		plan_page::progress_in_words(look),
		counted(plan_page::open_tickets(look), "ticket")
	);
	let whose = found.planner.as_deref().and_then(|it| found.chat_of(it));
	if let Some(name) = whose {
		hint += &format!(" · of {}", brief(name));
	}
	if let Some((decision, _)) = &look.plan.approved {
		hint += &format!(" · approved {}", line(decision));
	}
	let new = look.plan.added_since();
	if new > 0 {
		let words = format!(
			"  {} came after your approval, marked new. Nothing waits for you \
			 for it.",
			counted(new, "open row")
		);
		bands.push(Band::Bare(Row::plain(vec![muted(words)])));
	}
	let releases = release::open(look);
	if !releases.is_empty() {
		let now = found.state.now;
		let names = releases.iter().map(|it| line(&it.release.name));
		let wide = names.map(|it| it.chars().count()).max().unwrap_or(0);
		let rows = releases.iter().map(|it| release_row(it, wide, now));
		let rows = rows.collect();
		bands.push(Band::Boxes(vec![panel(
			"Releases",
			Tag::Heading,
			"",
			rows,
		)]));
	}
	let title = format!("{} {}", look.plan.id, line(&look.plan.name));
	bands.push(Band::Boxes(vec![Panel {
		grows: true,
		..panel(&title, Tag::Heading, hint, rows)
	}]));
	if !look.loose.is_empty() || look.elsewhere > 0 {
		let words = format!(
			"  {} in no row, and {} elsewhere in the tracker",
			counted(look.loose.len(), "open ticket"),
			look.elsewhere
		);
		bands.push(Band::Bare(Row::plain(vec![muted(words)])));
	}
	bands
}

/// Every plan of the project: whose it is, and how far it has come.
fn plans(found: &Found) -> Vec<Band> {
	let Some(all) = &found.plans else {
		return vec![Band::Bare(Row::plain(vec![muted("Looking …")]))];
	};
	let now = found.state.now;
	let shown = found.state.plan.as_ref().map(|look| look.plan.id);
	let mut rows: Vec<Row> = all
		.iter()
		.map(|one| {
			let it = &one.plan;
			let name = format!("{:<5} {}", it.id.to_string(), line(&it.name));
			let mut left = vec![if it.closed_at.is_some() {
				muted(name)
			} else {
				part(name, &[Tag::Heading])
			}];
			if shown == Some(it.id) {
				left.push(muted("  the work at hand"));
			}
			let mut right: Vec<String> = Vec::new();
			let done = one.progress;
			right.extend(
				done.map(|(done, all)| format!("{done} of {all} done")),
			);
			let session = one.session.as_ref();
			right.extend(session.map(|it| line(it)));
			right.push(it.closed_at.map_or_else(
				|| format!("made {}", it.made_at.label(now)),
				|at| format!("closed {}", at.label(now)),
			));
			let right = vec![muted(right.join(" · "))];
			Row::of(&Key::Plan(it.id), left, right)
		})
		.collect();
	if rows.is_empty() {
		let words = "No session has kept a plan here yet.";
		rows.push(Row::plain(vec![muted(words)]));
	}
	vec![Band::Boxes(vec![Panel {
		grows: true,
		..panel("Plans", Tag::Heading, "Enter opens one", rows)
	}])]
}

/// Everything on one row of the plan. Its pieces and the decisions that it
/// waits for can be opened.
fn whole_row(number: u32, found: &Found, room: Room) -> Vec<Band> {
	let text = found.plan_rows.get(&number);
	let its = found
		.plan
		.as_ref()
		.and_then(|look| look.rows.iter().find(|it| it.row.number == number));
	let (Some(text), Some(it)) = (text, its) else {
		let words = "The plan has no such row any more.";
		return vec![Band::Bare(Row::plain(vec![muted(words)]))];
	};
	let mut links = Vec::new();
	for id in it.open.iter().chain(&it.landed) {
		let all = found.state.open.iter().chain(&found.state.finished);
		let name = all
			.filter(|look| look.piece.id == *id)
			.map(|look| line(&look.piece.name))
			.next();
		let left = vec![bare(format!("{id}  {}", name.unwrap_or_default()))];
		links.push(Row::of(&Key::Piece(*id), left, Vec::new()));
	}
	for id in &it.row.waits_for {
		let left = vec![part(format!("? {}", line(id)), &[Tag::Waiting])];
		let key = Key::Question(id.clone());
		links.push(Row::of(&key, left, vec![muted("Enter answers it")]));
	}
	// Those it names, and what is open below its epics.
	let below = it.open_tickets.iter();
	let below = below.filter(|id| !it.row.tickets.contains(id));
	for id in it.row.tickets.iter().chain(below) {
		// Another tracker's has no text here: the ledger leads to it.
		let known = found.state.tickets.iter().find(|it| it.name == *id);
		let is_bead =
			known.map_or(!id.contains([' ', '/', '#']), |it| it.is_bead);
		if is_bead {
			let title = known.map(|it| format!("  {}", line(&it.title)));
			let title = title.unwrap_or_default();
			let left = vec![bare(line(id)), muted(title)];
			let hint = vec![muted("Enter reads it")];
			links.push(Row::of(&Key::Bead(id.clone()), left, hint));
		}
	}
	let mut bands = Vec::new();
	if !links.is_empty() {
		let one = Panel {
			most: Some(IN_ROW),
			..panel("Its work", Tag::Heading, "Enter opens", links)
		};
		bands.push(Band::Boxes(vec![one]));
	}
	let rows = wrapped(text.lines(), room);
	bands.push(Band::Boxes(vec![Panel {
		grows: true,
		..panel("All of it", Tag::Heading, "", rows)
	}]));
	bands
}

/// How much of one line is shown, in characters: a log may have one of
/// megabytes.
const LONGEST_LINE: usize = 8_000;

/// Lines wrapped into the room there is, each selected as a whole.
fn wrapped<'a>(
	lines: impl IntoIterator<Item = &'a str>,
	room: Room,
) -> Vec<Row> {
	let wide = usize::from(room.wide).saturating_sub(6).max(20);
	let lines = lines.into_iter().enumerate();
	let rows = lines.flat_map(|(at, text)| {
		let text = crate::text::plain(text).replace('\t', "    ");
		let text = clip(&text, LONGEST_LINE);
		wrap(&text, wide).into_iter().map(move |line| {
			Row::of(&Key::Line(at), vec![bare(line)], Vec::new())
		})
	});
	rows.collect()
}

/// All of what a row has no room for: what it is, its title, and the text.
/// `None` for a row that leads elsewhere, or where there is no more to it.
pub(crate) fn all_of(
	key: &Key,
	control: &Control,
	found: &Found,
) -> Option<(&'static str, String, String)> {
	let state = &found.state;
	let own = control.piece();
	match key {
		Key::Whole(what, text) => {
			let title = own.map(|id| name_of(found, id)).unwrap_or_default();
			Some((what, title, text.clone()))
		}
		Key::Event(id) => {
			let event = found.events.iter().find(|it| it.id == *id)?;
			// Among those of all pieces it leads to its own.
			if event.piece.is_some() && control.screen == Screen::Happened {
				return None;
			}
			let at = event.at.label(state.now);
			let title = format!("{}, {at}", line(&event.what));
			Some(("What happened", title, event.detail.clone()))
		}
		Key::FollowUp(id) => {
			let mut all = state.due.iter().chain(&state.later);
			let noted = all.find(|it| it.id == *id);
			let owed = || state.owed.iter().find(|it| it.id == *id);
			let (title, text) = match noted {
				Some(it) => (it.due.words(), &it.what),
				None => ("owed".to_owned(), &owed()?.text),
			};
			Some(("To be done", title, text.clone()))
		}
		Key::Approval(id) => {
			let mut all = state.approvals.iter();
			let it = all.find(|it| it.decision == *id)?;
			let text = format!("{}\n\nyou: {}", it.question, it.answer);
			Some(("Your standing approval", id.clone(), text))
		}
		Key::Flag(id) if own == Some(*id) => {
			let flag = state.flags.iter().find(|it| it.piece == *id)?;
			let said = flag.lines.iter().map(|it| {
				let who = if it.is_persons { "you" } else { "orchestrator" };
				format!("{who}, {}:\n{}", it.at.label(state.now), it.text)
			});
			let text = said.collect::<Vec<_>>().join("\n\n");
			Some(("Flag", name_of(found, *id), text))
		}
		Key::Piece(id) if own == Some(*id) => {
			let piece = found.retired.iter().find(|it| it.id == *id)?;
			let why = piece.dropped.as_ref()?.why.clone();
			Some(("Why it was dropped", piece.name.clone(), why))
		}
		Key::Wave(name) => {
			let look = state.wave(name)?;
			let mut text = match &look.full.state {
				StepState::Failed(why) => format!("Full checks: {why}\n"),
				_ => String::new(),
			};
			if let Some(it) = &look.lacking {
				text += &format!("Landed with {}\n{}", it.what, why_so(it));
			}
			(!text.is_empty()).then(|| ("Wave", line(name), text))
		}
		Key::Step(at, None) => {
			let mut looks = state.open.iter().chain(&state.finished);
			let look = looks.find(|it| Some(it.piece.id) == own)?;
			let step = look.steps.get(*at)?;
			let StepState::LeftOut(why) = &step.state else {
				return None;
			};
			Some(("Left out", step.step.title().into_owned(), why.clone()))
		}
		_ => None,
	}
}

/// Why something landed without all of its checks.
fn why_so(it: &crate::landing::Lacking) -> String {
	let why = it.why.as_deref().unwrap_or("no reason was given");
	format!("why: {}", line(why))
}

/// A text that somebody wrote, wrapped into the room there is.
fn text_whole(what: &str, text: &str, room: Room) -> Vec<Band> {
	let rows = wrapped(text.lines(), room);
	vec![Band::Boxes(vec![Panel {
		grows: true,
		..panel(what, Tag::Heading, "o opens a file it names", rows)
	}])]
}

/// The board.
fn board(found: &Found, room: Room, (tab, pick): (Tab, &Pick)) -> Vec<Band> {
	let state = &found.state;
	let is_low = room.is_low();
	let mut bands = Vec::new();
	let waits = waiting(found, room, pick);
	bands.extend(shown::left_out(found).map(Band::Bare));
	bands.extend(now_on(found, is_low).into_iter().map(Band::Bare));
	if !is_low {
		bands.extend(limits(state).map(Band::Bare));
	}
	bands.extend(costs(state).map(Band::Bare));
	bands.extend(release_in_line(found).map(Band::Bare));
	if !is_low {
		bands.extend(plan_in_line(found).map(Band::Bare));
	}
	if is_low {
		let more = waits.len().saturating_sub(3);
		bands.extend(waits.into_iter().take(3).map(Band::Bare));
		if more > 0 {
			let words = format!("  and {more} more, in a higher window");
			bands.push(Band::Bare(Row::plain(vec![muted(words)])));
		}
	} else if let Some(all) = state.counts {
		let open = counts(state, all, pick);
		let is_empty = open == Open::default() && waits.is_empty();
		bands.push(if is_empty {
			let words = "Ledger: nothing is open";
			Band::Bare(Row::plain(vec![muted(words)]))
		} else {
			Band::Boxes(vec![ledger_box(found, open, tab, waits, pick)])
		});
	} else if !waits.is_empty() {
		let hint = "Enter answers in the ledger";
		let title = "Waiting on you";
		let one = panel(title, Tag::Waiting, hint, waits);
		bands.push(Band::Boxes(vec![one]));
	}
	bands.extend(left_out(state, pick).map(Band::Bare));
	let is_stage =
		|look: &&PieceLook, is: fn(&Stage) -> bool| is(&look.standing.stage);
	let waves = |is: fn(&Stage) -> bool| -> Vec<&WaveLook> {
		let all = state.waves.iter();
		all.filter(|look| is(&look.standing.stage))
			.filter(|look| look.wave.retired_at.is_none())
			.collect()
	};
	let developing: fn(&Stage) -> bool = |it| *it == Stage::InDevelopment;
	let committed: fn(&Stage) -> bool = |it| *it == Stage::Committed;
	let finished: fn(&Stage) -> bool =
		|it| matches!(it, Stage::Landed(_) | Stage::Dropped(_));
	let lanes = [
		(
			"In development",
			Tag::Developing,
			developing,
			Standing::InProgress,
			"Nothing is under way.",
		),
		(
			"Committed",
			Tag::Committed,
			committed,
			Standing::Built,
			"Nothing waits to land.",
		),
	];
	let mut boxes = Vec::new();
	for (title, tag, is, standing, nothing) in lanes {
		let its = || state.open.iter().filter(move |it| is_stage(it, is));
		let mut rows = lane(its(), &waves(is), found, is_low);
		let planned = without_piece(state, &standing);
		for it in &planned {
			if !rows.is_empty() {
				rows.push(Row::default());
			}
			rows.extend(state.plan.iter().flat_map(|look| row_card(look, it)));
		}
		if rows.is_empty() {
			rows.push(Row::plain(vec![muted(nothing)]));
		}
		let count = its().count() + planned.len();
		boxes.push(Panel {
			grows: true,
			..panel(title, tag, count.to_string(), rows)
		});
	}
	let shown = || {
		state
			.finished
			.iter()
			.filter(|look| look.piece.retired_at.is_none())
	};
	let is_new = |look: &&PieceLook| {
		let at = look.piece.landed.as_ref().map(|it| it.at);
		at > found.left_at && at.is_some()
	};
	let mut rows = lane(shown(), &waves(finished), found, is_low);
	if rows.is_empty() {
		let words = if found.retired.is_empty() {
			["Nothing has landed yet.", ""]
		} else {
			["You have seen all that landed.", "h shows the history."]
		};
		rows.extend(words.map(|it| Row::plain(vec![muted(it)])));
	}
	let hint = format!("{} new", shown().filter(is_new).count());
	boxes.push(Panel {
		grows: true,
		..panel("Landed", Tag::Landed, hint, rows)
	});
	bands.push(Band::Boxes(boxes));
	let mut jobs: Vec<&Job> = state
		.jobs
		.iter()
		.filter(|job| !found.alone.as_ref().is_some_and(|it| it.hides(job)))
		.collect();
	// Of a long line, what runs is seen without scrolling.
	jobs.sort_by_key(|job| job.began_at.is_none());
	let run = jobs.iter().filter(|job| job.began_at.is_some()).count();
	let hint = if jobs.len() > IN_JOBS {
		let wait = jobs.len() - run;
		format!("{run} running, {wait} waiting · {}", in_use(found))
	} else {
		in_use(found)
	};
	let jobs: Vec<Row> =
		jobs.iter().map(|job| job_row(job, found, room)).collect();
	if is_low {
		let more = jobs.len().saturating_sub(1);
		if let Some(mut first) = jobs.into_iter().next() {
			if more > 0 {
				first.left.push(muted(format!("   and {more} more")));
			}
			bands.push(Band::Bare(first));
		}
	} else if !jobs.is_empty() {
		let one = Panel {
			most: Some(IN_JOBS),
			..panel("Jobs", Tag::Heading, hint, jobs)
		};
		bands.push(Band::Boxes(vec![one]));
	}
	bands
}

/// What is told where there is no work.
fn empty() -> Vec<Band> {
	let lines = [
		"",
		"The board fills when a Claude session in this project starts a piece \
		 of work.",
		"",
		"In Claude Code, say for example:  Coordinate this with foreman.",
		"",
	];
	let rows = lines.map(|line| Row::plain(vec![bare(line)])).to_vec();
	vec![Band::Boxes(vec![Panel {
		grows: true,
		..panel("No work yet", Tag::Heading, "", rows)
	}])]
}

/// The job that a step stands as it does by: that of the part which lacks
/// most, where it has parts, or of the one named. `ended` has the newest first.
pub(crate) fn job_of<'a>(
	ended: &'a [Job],
	line: &StepLine,
	part: Option<&str>,
) -> Option<&'a Job> {
	let kind = match &line.step {
		Step::Quick => JobKind::Quick,
		Step::Full => JobKind::Full,
		Step::System => JobKind::System,
		Step::Review | Step::SecondReview => return None,
		Step::Own(name) => {
			let has_failed = matches!(line.state, StepState::Failed(_));
			return ended.iter().find(|job| {
				job.kind == JobKind::Step
					&& job.part.as_ref() == Some(name)
					&& job.has_passed() != has_failed
			});
		}
	};
	let state = part.and_then(|part| {
		line.parts
			.iter()
			.find(|(name, _)| name == part)
			.map(|it| &it.1)
	});
	let state = state.unwrap_or(&line.state);
	let part = part.or_else(|| {
		let worst = line.parts.iter().find(|(_, it)| it == state);
		worst.map(|(name, _)| name.as_str())
	});
	let has_failed = matches!(state, StepState::Failed(_));
	let is_it = |job: &&Job| job.kind == kind && job.has_passed() != has_failed;
	let mut its = ended.iter().filter(is_it);
	let of_part = its.clone().find(|job| job.part.as_deref() == part);
	// A run of everything does for each part.
	of_part.or_else(|| its.find(|job| job.part.is_none()))
}

/// How a step stands, in words.
fn step_words(line: &StepLine, found: &Found) -> String {
	let now = found.state.now;
	let job = job_of(&found.ended, line, None);
	let of_job = job.and_then(|job| {
		Some(format!(
			", {} ago · {}",
			since(job.ended_at?, now),
			lasting(job.ran_ms / 1000)
		))
	});
	let of_job = of_job.unwrap_or_default();
	match &line.state {
		StepState::Passed => match &line.said {
			Some(report) => format!("said to be done: {report}"),
			None => format!("passed{of_job}"),
		},
		StepState::Missing => "no result yet".into(),
		StepState::LeftOut(why) => format!("left out: {why}"),
		StepState::Running(at) => format!("since {}", since(*at, now)),
		StepState::Older {
			files,
			holds,
			ran_in,
		} => {
			let holds = holds.as_ref().map(|why| format!(", holds: {why}"));
			let place = ran_in.as_ref().map(|it| format!(", ran in {it}"));
			format!(
				"{} by {}{}{}",
				if place.is_some() { "differs" } else { "older" },
				counted(files.len(), "file"),
				place.unwrap_or_default(),
				holds.unwrap_or_default()
			)
		}
		StepState::Unknown(why) => (*why).to_owned(),
		StepState::Failed(why) => format!("{why}{of_job}"),
	}
}

/// The box with a piece's steps.
fn steps_panel(look: &PieceLook, found: &Found) -> Panel {
	let mut rows = Vec::new();
	for (at, line) in look.steps.iter().enumerate() {
		let key = Key::Step(at, None);
		let (sign, tag) = mark_of(line);
		let words = step_words(line, found);
		rows.push(Row::of(
			&key,
			vec![
				part(format!("{sign} "), &[tag]),
				bare(format!("{:<14} ", line.step.title())),
				muted(words),
			],
			Vec::new(),
		));
		for (name, state) in &line.parts {
			let (sign, tag) = mark(state);
			rows.push(Row::of(
				&Key::Step(at, Some(name.clone())),
				vec![part(format!("    {sign} "), &[tag]), muted(name)],
				Vec::new(),
			));
		}
	}
	if let Some(at) = look.piece.cleaned_at {
		let words = format!(
			"You had its details deleted, {}",
			at.label(found.state.now)
		);
		rows.push(Row::plain(vec![muted(words)]));
	}
	panel("Steps", Tag::Heading, "Enter shows a log", rows)
}

/// The box with what goes on in a piece now.
fn now_panel(look: &PieceLook, found: &Found) -> Panel {
	let now = found.state.now;
	let mut rows = Vec::new();
	let flow = found.state.flow(look.piece.id);
	if let Some(flow) = flow.filter(|_| !look.piece.is_finished()) {
		let key = Key::Flow(flow.piece);
		rows.push(Row::of(&key, itself(flow), Vec::new()));
		rows.push(Row::plain(its_steps(flow)));
	}
	let mut add = |parts: Vec<Part>| rows.push(Row::plain(parts));
	for agent in &look.agents {
		let who = format!("▸ {}", worker(agent, now));
		let seen = since(agent.seen_at, now);
		let size = agent
			.size()
			.map_or_else(String::new, |it| format!(" · {it}"));
		let compacted = agent.compacted().map(|it| format!(" · {it}"));
		let cost = agent.cost.map(|it| format!(" · {it}"));
		let size =
			size + &compacted.unwrap_or_default() + &cost.unwrap_or_default();
		let is_full = agent.is_full(found.state.settings.full_percent);
		let tag = if is_full { Tag::Older } else { Tag::Muted };
		add(vec![
			part(who, &[Tag::Running]),
			part(size, &[tag]),
			muted(format!(" · {} · seen {seen} ago", agent.title)),
		]);
	}
	for worker in found.state.workers_on(Some(look.piece.id)) {
		let its = worker_line(worker, now);
		rows.push(if worker.worker.own.is_some() {
			Row::of(&Key::Worker(worker.worker.id), its, Vec::new())
		} else {
			Row::plain(its)
		});
		let [latest, what] = worker_more(worker);
		let whole = worker.whole.clone().unwrap_or_default();
		let key = Key::Whole("The latest of the worker", whole);
		rows.push(if worker.whole.is_some() {
			Row::of(&key, latest, Vec::new())
		} else {
			Row::plain(latest)
		});
		rows.push(Row::plain(what));
	}
	let known = worth_knowing(look, &found.state);
	if !known.is_empty() {
		let words = known.iter().map(|it| &*it.text).collect::<String>();
		rows.push(Row::of(
			&Key::Whole("How it stands", words),
			known,
			Vec::new(),
		));
	}
	let mut add = |parts: Vec<Part>| rows.push(Row::plain(parts));
	if let Some(name) = found.chat_of(&look.piece.session) {
		add(vec![muted(format!("coordinated by {name}"))]);
	}
	let costs = found.state.costs.as_ref();
	if let Some(cost) = costs.and_then(|it| it.pieces.get(&look.piece.id)) {
		add(vec![muted(format!(
			"{cost} so far by its agents, estimated"
		))]);
	}
	let folder = look.standing.worktree.as_ref();
	let folder = folder.map_or_else(
		|| "no worktree".to_owned(),
		|folder| crate::project::written(folder),
	);
	let key = Key::Whole("Its folder", folder.clone());
	rows.push(Row::of(&key, vec![muted(folder)], Vec::new()));
	let words = format!(
		"{} · {} · {} not committed · {} behind",
		look.piece.branch,
		counted(look.standing.commits, "commit"),
		counted(look.standing.changes, "file"),
		look.standing.behind
	);
	let key = Key::Whole("Its branch", words.clone());
	rows.push(Row::of(&key, vec![muted(words)], Vec::new()));
	let mut add = |parts: Vec<Part>| rows.push(Row::plain(parts));
	if let Stage::Landed(landing) = &look.standing.stage {
		let commit = landing.commit.get(..12).unwrap_or(&landing.commit);
		let mut parts = vec![muted(format!("git show {commit}"))];
		if landing.is_told {
			parts.push(part(" told by the orchestrator", &[Tag::Told]));
		}
		add(parts);
	}
	if let Some(it) = &look.lacking {
		add(vec![part(
			format!("landed with {}", it.what),
			&[Tag::Older],
		)]);
		let words = why_so(it);
		let key = Key::Whole("Why it landed so", words.clone());
		rows.push(Row::of(&key, vec![muted(words)], Vec::new()));
	}
	let mut add = |parts: Vec<Part>| rows.push(Row::plain(parts));
	for id in &look.piece.tickets {
		let title = found.tickets.iter().find(|it| it.id == *id);
		let title = title.map(|it| format!("  {} ({})", it.title, it.status));
		let title = title.unwrap_or_default();
		add(vec![bare(id), muted(title)]);
	}
	for (label, values) in [
		("sections", &look.piece.sections),
		("read", &look.piece.read),
	] {
		if !values.is_empty() {
			let words = format!("{label}: {}", values.join(", "));
			let what = if label == "read" {
				"What its agents read"
			} else {
				"Its sections"
			};
			let key = Key::Whole(what, values.join("\n"));
			rows.push(Row::of(&key, vec![muted(words)], Vec::new()));
		}
	}
	panel("Now", Tag::Heading, "", rows)
}

/// What a piece is in the plan that is looked at: a line for each of its rows,
/// one for each of another plan, or that it has none. Nothing where the project
/// has no plan.
fn plan_lines(look: &PieceLook, found: &Found) -> Vec<Row> {
	let piece = &look.piece;
	// `P-2.3`, as a row is written on a piece.
	let named: Vec<(PlanId, u32, &str)> = piece
		.rows
		.iter()
		.filter_map(|name| {
			let (plan, row) = name.strip_prefix("P-")?.split_once('.')?;
			Some((PlanId(plan.parse().ok()?), row.parse().ok()?, &**name))
		})
		.collect();
	let mut lines = Vec::new();
	let shown = found.plan.as_ref();
	for it in shown.iter().flat_map(|plan| &plan.rows) {
		let number = it.row.number;
		let is_its = it.open.contains(&piece.id)
			|| it.landed.contains(&piece.id)
			|| shown.is_some_and(|plan| {
				let mut all = named.iter();
				all.any(|(id, row, _)| (*id, *row) == (plan.plan.id, number))
			});
		let Some(plan) = shown.filter(|_| is_its) else {
			continue;
		};
		let title = line(&it.row.title);
		// The ID is what others name it by, and the label what the person does.
		let mut name = plan.plan.fixed(&it.row);
		if let Some(label) = &it.row.label {
			name = format!("{name}  {}", line(label));
		}
		let standing = plan_page::standing_words(plan, it);
		let (_, tag) = plan_mark(&it.standing);
		let left = vec![
			part(format!("  Plan  {name}"), &[Tag::Planned]),
			bare(format!("  {title}")),
			muted(" · "),
			part(standing, &[tag]),
		];
		let right = vec![muted("Enter opens it")];
		lines.push(Row::of(&Key::PlanRow(number), left, right));
	}
	for (id, _, name) in named {
		if shown.is_none_or(|plan| plan.plan.id != id) {
			let left = vec![
				part(format!("  Plan  {name}"), &[Tag::Planned]),
				muted(" · of another plan"),
			];
			let right = vec![muted("Enter opens that")];
			lines.push(Row::of(&Key::Plan(id), left, right));
		}
	}
	if let Some(plan) = shown
		&& lines.is_empty()
		&& piece.dropped.is_none()
	{
		let words = if plan.is_blind() {
			"not known: the tickets of the plan could not be read".to_owned()
		} else if found.other_plans > 0 {
			format!("not in {} {}", plan.plan.id, line(&plan.plan.name))
		} else {
			"not in the plan".to_owned()
		};
		lines.push(Row::plain(vec![muted(format!("  Plan  {words}"))]));
	}
	lines
}

/// A decision with all it says, over as many rows as it takes.
fn decision_rows(decision: &Decision, now: Moment, room: usize) -> Vec<Row> {
	let key = Key::Question(decision.id.clone());
	let mut rows = Vec::new();
	// Its links are to be clicked on in the ledger's tab.
	let title = ledger_pane::links::labels(&decision.title);
	let lines = wrap(&crate::text::line(&title), room.max(20));
	for (at, line) in lines.iter().enumerate() {
		let right = if at == 0 {
			let time = since(decision.raised_at, now);
			vec![muted(format!("{} · {time}", decision.id))]
		} else {
			Vec::new()
		};
		rows.push(Row::of(&key, vec![bare(line)], right));
	}
	let options: Vec<String> = decision
		.options
		.iter()
		.enumerate()
		.map(|(at, option)| {
			format!("{} {}", at + 1, ledger_pane::links::labels(option))
		})
		.collect();
	if !options.is_empty() {
		let options = muted(options.join("   "));
		rows.push(Row::of(&key, vec![options], Vec::new()));
	}
	rows
}

/// The box with what the agents of a piece left, the newest first.
fn notes_panel(notes: &[AgentNote], now: Moment) -> Panel {
	let row = |note: &AgentNote| {
		let tag = match note.kind {
			NoteKind::LastWords => Tag::Older,
			_ => Tag::Heading,
		};
		let by = note.by.name.as_deref().unwrap_or("not known by whom");
		Row::of(
			&Key::Note(note.kind, note.id),
			vec![
				part(format!("{:<12}", note.kind.name()), &[tag]),
				bare(note.gist()),
			],
			vec![muted(format!(
				"{} · {}",
				crate::text::clip(by, 30),
				note.at.label(now)
			))],
		)
	};
	let rows = notes.iter().map(row).collect();
	panel(
		"Notes of its agents",
		Tag::Heading,
		"Enter shows one whole",
		rows,
	)
}

/// The box with a piece's reviews.
fn reviews_panel(reviews: &[Review], now: Moment) -> Panel {
	let row = |review: &Review| {
		let tag = match review.state.as_str() {
			"running" => Tag::Running,
			"failed" => Tag::Failed,
			_ if review.findings.open > 0 => Tag::Failed,
			_ => Tag::Passed,
		};
		let findings = match review.findings.all() {
			0 if review.is_running() => String::new(),
			0 => "  nothing found".into(),
			_ => {
				let words = found_words(std::slice::from_ref(review));
				format!("  {}", words.unwrap_or_default())
			}
		};
		let said = review
			.conclusion
			.as_ref()
			.map_or_else(|| review.state.clone(), Clone::clone);
		let mut about = vec![model(review.model.as_deref())];
		about.extend(review.cost_usd.map(|cost| format!("${cost:.2}")));
		about.push(review.began().label(now));
		Row::of(
			&Key::Review(review.id.clone()),
			vec![part(said, &[tag]), bare(findings)],
			vec![muted(about.join(" · "))],
		)
	};
	let rows = reviews.iter().map(row).collect();
	panel("Reviews", Tag::Heading, "Enter opens them", rows)
}

/// A row of what happened; the selected one is shown whole.
fn event_rows(
	event: &Event,
	control: &Control,
	now: Moment,
	(room, names): (usize, bool),
) -> Vec<Row> {
	let key = Key::Event(event.id);
	let tag = match event.what.as_str() {
		"landed" => Tag::Landed,
		"flagged" | "flag answered" => Tag::Flagged,
		"broke" => Tag::Breaking,
		"job ended" | "agent silent" => Tag::Failed,
		_ => Tag::Heading,
	};
	let subject = event
		.piece
		.map(|id| id.to_string())
		.or_else(|| event.wave.as_ref().map(|name| format!("wave {name}")));
	let subject = subject.filter(|_| names);
	let subject = subject.map(|it| format!("{it}  ")).unwrap_or_default();
	let time = format!("{:<7}", event.at.label(now));
	let left = vec![
		muted(time),
		bare(subject),
		part(format!("{}  ", event.what), &[tag]),
		muted(&event.detail),
	];
	let taken: usize = left.iter().map(|it| width(&it.text)).sum();
	let mut rows = vec![Row::of(&key, left, Vec::new())];
	if control.selected.as_ref() == Some(&key) && taken > room {
		let lines = wrap(&crate::text::line(&event.detail), room.max(20) - 7);
		rows[0].left.pop();
		rows.extend(lines.iter().map(|line| {
			Row::of(&key, vec![muted(format!("       {line}"))], Vec::new())
		}));
	}
	rows
}

/// The box with a piece's follow-ups and notes.
fn next_panel(look: &PieceLook, found: &Found) -> Panel {
	let (state, id) = (&found.state, look.piece.id);
	let is_its = |subject: &Subject| {
		*subject == Subject::Piece(id)
			|| matches!(subject, Subject::Wave(name)
				if Some(name) == look.piece.wave.as_ref())
	};
	let mut rows = Vec::new();
	for it in state.due.iter().chain(&state.later) {
		let is_for = matches!(&it.due, Due::Landed(subject) if is_its(subject));
		if it.piece == Some(id) || is_for {
			let when = format!("{}  ", it.due.words());
			rows.push(Row::of(
				&Key::FollowUp(it.id),
				vec![muted(when), bare(&it.what)],
				Vec::new(),
			));
		}
	}
	let its_wave = look.piece.wave.as_ref();
	let is_on = |it: &&Kept| {
		it.piece == Some(id)
			|| it.wave.is_some() && it.wave.as_ref() == its_wave
	};
	for it in state.owed.iter().filter(is_on) {
		let left = vec![part("owed  ", &[Tag::Waiting]), bare(&it.text)];
		rows.push(Row::of(&Key::FollowUp(it.id), left, Vec::new()));
	}
	for it in state.pr_points.iter().filter(is_on) {
		let key = Key::Whole("For the pull request", it.text.clone());
		let left = vec![muted("for the PR  "), bare(&it.text)];
		rows.push(Row::of(&key, left, Vec::new()));
	}
	let notes = state.notes.iter().filter(|note| note.piece == Some(id));
	for note in notes {
		let left = vec![part("told  ", &[Tag::Told]), bare(&note.text)];
		let right = vec![muted(note.at.label(state.now))];
		let key = Key::Whole("Told by the session", note.text.clone());
		rows.push(Row::of(&key, left, right));
	}
	if rows.is_empty() {
		rows.push(Row::plain(vec![muted("Nothing is noted for later.")]));
	}
	panel("Next", Tag::Heading, "x calls one off", rows)
}

/// The box with the talk on a flag.
fn flag_panel(flag: &Flag, now: Moment, room: usize) -> Panel {
	let key = Key::Flag(flag.piece);
	let mut rows = Vec::new();
	for line in &flag.lines {
		let who = if line.is_persons {
			"you"
		} else {
			"orchestrator"
		};
		let text = format!("{who}: {}", line.text);
		for (at, text) in wrap(&text, room.max(30) - 8).iter().enumerate() {
			let time = if at == 0 {
				line.at.label(now)
			} else {
				String::new()
			};
			let tag = if line.is_persons {
				Tag::Flagged
			} else {
				Tag::Told
			};
			let left = vec![part(text, &[tag])];
			rows.push(Row::of(&key, left, vec![muted(time)]));
		}
	}
	panel("Flag", Tag::Flagged, "f says more, c closes it", rows)
}

/// A piece with all there is on it.
fn whole(
	id: PieceId,
	control: &Control,
	found: &Found,
	room: Room,
) -> (String, Vec<Band>) {
	let state = &found.state;
	let look = state.open.iter().chain(&state.finished);
	let mut look = look.filter(|look| look.piece.id == id);
	let half = usize::from(if room.is_stacked {
		room.wide
	} else {
		room.wide / 2
	});
	let half = half.saturating_sub(6);
	let full = usize::from(room.wide).saturating_sub(24);
	let events = found.events.iter();
	let events = events.filter(|event| event.piece == Some(id));
	let mut happened: Vec<Row> = events
		.flat_map(|it| event_rows(it, control, state.now, (half, false)))
		.collect();
	if happened.is_empty() {
		let words = "Nothing lately.";
		happened.push(Row::plain(vec![muted(words)]));
	}
	let happened = Panel {
		grows: true,
		..panel("What happened", Tag::Heading, "", happened)
	};
	let Some(look) = look.next() else {
		// It was retired, and is looked back on.
		let mut bands = Vec::new();
		if let Some(piece) = found.retired.iter().find(|it| it.id == id) {
			let row = retired_row(piece, state.now);
			let one = panel("Retired by you", Tag::Heading, "", vec![row]);
			bands.push(Band::Boxes(vec![one]));
		}
		if found.shows == Some(id) && !found.agent_notes.is_empty() {
			let one = notes_panel(&found.agent_notes, state.now);
			bands.push(Band::Boxes(vec![one]));
		}
		bands.push(Band::Boxes(vec![happened]));
		return (name_of(found, id), bands);
	};
	let plan = plan_lines(look, found).into_iter();
	let mut bands: Vec<Band> = plan.map(Band::Bare).collect();
	bands.push(Band::Boxes(vec![
		steps_panel(look, found),
		now_panel(look, found),
	]));
	let questions = state.questions.iter().filter(|it| it.holds.contains(&id));
	let questions: Vec<Row> = questions
		.flat_map(|it| decision_rows(&it.decision, state.now, full))
		.collect();
	if !questions.is_empty() {
		let hint = "Enter answers in the ledger";
		let one = panel("Waiting on you", Tag::Waiting, hint, questions);
		bands.push(Band::Boxes(vec![one]));
	}
	if let Some(flag) = state.flags.iter().find(|flag| flag.piece == id) {
		bands.push(Band::Boxes(vec![flag_panel(flag, state.now, full)]));
	}
	if !look.reviews.is_empty() {
		let one = reviews_panel(&look.reviews, state.now);
		bands.push(Band::Boxes(vec![one]));
	}
	if found.shows == Some(id) && !found.agent_notes.is_empty() {
		let one = notes_panel(&found.agent_notes, state.now);
		bands.push(Band::Boxes(vec![one]));
	}
	bands.push(Band::Boxes(vec![happened, next_panel(look, found)]));
	let stage = match &look.standing.stage {
		Stage::InDevelopment => "in development",
		Stage::Committed => "committed",
		Stage::Landed(_) => "landed",
		Stage::Dropped(_) => "dropped",
	};
	let name = format!(
		"{}   {id} · {} · {stage}",
		look.piece.name,
		found.state.settings.kind_in_words(&look.piece.kind)
	);
	(name, bands)
}

/// A retired piece in one row.
fn retired_row(piece: &Piece, now: Moment) -> Row {
	let (sign, tag, how, at) = match (&piece.landed, &piece.dropped) {
		(Some(landing), _) => (
			"✓ ",
			Tag::Passed,
			landing.commit.get(..7).unwrap_or_default().to_owned(),
			landing.at,
		),
		(_, Some(dropped)) => (
			"✗ ",
			Tag::Missing,
			format!("not in main · dropped: {}", dropped.why),
			dropped.at,
		),
		_ => ("· ", Tag::Missing, String::new(), now),
	};
	Row::of(
		&Key::Piece(piece.id),
		vec![
			part(sign, &[tag]),
			bare(format!("{:<30}  ", piece.name)),
			muted(format!("{:<6} {how}", piece.id.to_string())),
		],
		vec![muted(at.label(now))],
	)
}

/// What the person retired.
fn history(control: &Control, found: &Found) -> Vec<Band> {
	let sought = control.search.to_lowercase();
	let is_sought = |piece: &&Piece| {
		let about = [
			vec![piece.name.clone(), piece.id.to_string()],
			piece.tickets.clone(),
			piece.sections.clone(),
			vec![piece.branch.clone(), piece.wave.clone().unwrap_or_default()],
		];
		let about = about.concat().join(" ").to_lowercase();
		sought.split_whitespace().all(|word| about.contains(word))
	};
	let mut rows: Vec<Row> = found
		.retired
		.iter()
		.filter(is_sought)
		.map(|piece| {
			let mut row = retired_row(piece, found.state.now);
			if found.state.flags.iter().any(|flag| flag.piece == piece.id) {
				row.right.insert(0, part("⚑ open   ", &[Tag::Flagged]));
			}
			row
		})
		.collect();
	if rows.is_empty() {
		let words = if found.retired.is_empty() {
			"Nothing yet. a on the board acknowledges what landed, and it goes \
			 here."
		} else {
			"Nothing here has those words."
		};
		rows.push(Row::plain(vec![muted(words)]));
	}
	let waves = found.state.waves.iter().map(|look| &look.wave);
	for wave in waves.filter(|wave| wave.retired_at.is_some()) {
		if sought.split_whitespace().all(|it| wave.name.contains(it)) {
			let words = "u brings it back with its pieces";
			let left = vec![
				part(format!("Wave {}  ", wave.name), &[Tag::Heading]),
				muted(words),
			];
			rows.push(Row::of(&Key::Wave(wave.name.clone()), left, Vec::new()));
		}
	}
	let (record, logs) = found.sizes;
	let size = |bytes: u64| format!("{} MB", bytes.div_ceil(1 << 20));
	let hint = format!(
		"{} · record {}, logs {}",
		counted(found.retired.len(), "piece"),
		size(record),
		size(logs)
	);
	vec![Band::Boxes(vec![Panel {
		grows: true,
		..panel("Retired by you, newest first", Tag::Heading, hint, rows)
	}])]
}

/// What can be deleted of finished work, each with how much it is.
fn cleaning(control: &Control, found: &Found) -> Vec<Band> {
	let picked = &control.picked;
	let look = found.cleanup.as_ref().filter(|it| it.age == picked.age);
	let mut rows: Vec<Row> = cleanup::Part::ALL
		.iter()
		.enumerate()
		.map(|(at, part)| {
			let sign = if picked.parts.contains(part) {
				"[x] "
			} else {
				"[ ] "
			};
			let amount = look.map(|it| it.of(*part));
			let why_not = look
				.and_then(|it| it.why_not_whole.as_ref())
				.filter(|_| *part == cleanup::Part::Whole);
			let right = match (why_not, amount) {
				(Some(why), _) => format!("not now: {why}"),
				(None, Some(it)) => {
					format!("{:>6}   {:>9}", it.count, cleanup::size(it.bytes))
				}
				(None, None) => "…".to_owned(),
			};
			let left = vec![bare(sign), bare(part.title())];
			Row::of(&Key::Clean(at), left, vec![muted(right)])
		})
		.collect();
	rows.push(Row::default());
	let mut ages = vec![bare("Finished   ")];
	for age in Age::ALL {
		let title = age.title();
		ages.push(if age == picked.age {
			bare(format!("[{title}]  "))
		} else {
			muted(format!(" {title}   "))
		});
	}
	rows.push(Row::of(
		&Key::Clean(cleanup::Part::ALL.len()),
		ages,
		Vec::new(),
	));
	rows.push(Row::default());
	let copy = picked.copy.as_ref().map_or_else(
		|| "No copy is saved yet: s writes the project into one file".into(),
		|file| {
			let lacks = if picked.has_logs {
				""
			} else {
				", without the jobs' output"
			};
			format!("Saved: {}{lacks}", file.display())
		},
	);
	for words in [
		"Of each finished piece one line stays: name, tickets, branch, commit.",
		"Open work is never touched, nor anything in git or your trackers.",
		&copy,
	] {
		rows.push(Row::plain(vec![muted(words)]));
	}
	let hint = look.map_or_else(String::new, |it| {
		let pieces = usize::try_from(it.pieces).unwrap_or(0);
		let sum = cleanup::size(it.sum(&picked.parts).bytes);
		format!("{} · picked {sum}", counted(pieces, "finished piece"))
	});
	vec![Band::Boxes(vec![Panel {
		grows: true,
		..panel(
			"Delete what finished work left behind",
			Tag::Heading,
			hint,
			rows,
		)
	}])]
}

/// What a session has, in two rows.
fn session_rows(working: &Working, found: &Found) -> Vec<Row> {
	let (session, state) = (&working.session, &found.state);
	let key = Key::Session(session.id.clone());
	let is_gone = session.is_gone(state.now);
	let seen = since(session.seen_at, state.now);
	let size = session
		.context
		.map(|it| format!(" · {} of {}", tokens(it.tokens), tokens(it.window)));
	let is_silent = session.is_silent(state.now);
	let right = if is_silent {
		format!("runs, not heard for {seen} · /reload-plugins there")
	} else if is_gone {
		format!("last seen {seen} ago")
	} else {
		format!("here{}", size.unwrap_or_default())
	};
	let of = |session_of: &str| session_of == session.id;
	let topic = state.topics.get(&session.id);
	let mut has: Vec<String> = topic.map(|it| line(it)).into_iter().collect();
	has.push(counted(working.open, "open piece"));
	let due = state.due.iter().chain(&state.later);
	for (count, noun) in [
		(due.filter(|it| of(&it.session)).count(), "follow-up"),
		(
			state.agents.iter().filter(|it| of(&it.session)).count(),
			"agent",
		),
	] {
		if count > 0 {
			has.push(counted(count, noun));
		}
	}
	let given = session
		.given_to
		.as_ref()
		.map(|_| "its work went to another");
	if working.open == 0 && working.has_work {
		has.retain(|it| !it.starts_with("0 "));
		has.extend(working.other.iter().cloned());
	}
	let has = match given {
		Some(words) if !working.has_work => words.to_owned(),
		_ if !working.has_work => "no work".to_owned(),
		_ => has.join(" · "),
	};
	// Without a name it is called by that.
	let began = session.name.as_ref();
	let began = began.map(|_| format!(" · since {}", session.label()));
	let began = began.unwrap_or_default();
	let tag = if is_gone && working.has_work {
		Tag::Failed
	} else if is_silent {
		Tag::Waiting
	} else {
		Tag::Heading
	};
	vec![
		Row::of(
			&key,
			vec![
				part(session.called(), &[tag]),
				muted(format!("  {}{began}", session.short())),
			],
			vec![muted(right)],
		),
		Row::of(&key, vec![muted(format!("  {has}"))], Vec::new()),
	]
}

/// The sessions, gone ones with open work first.
fn sessions(found: &Found) -> Vec<Band> {
	let now = found.state.now;
	let is_lost = |it: &&Working| it.has_work && it.session.is_gone(now);
	let mut lost = Vec::new();
	let mut others = Vec::new();
	for working in &found.sessions {
		let to = if is_lost(&working) {
			&mut lost
		} else {
			&mut others
		};
		to.extend(session_rows(working, found));
	}
	let mut bands = Vec::new();
	if !lost.is_empty() {
		let hint = "g gives its work to another";
		let one = panel("Gone, with open work", Tag::Failed, hint, lost);
		bands.push(Band::Boxes(vec![one]));
	}
	if others.is_empty() {
		let words = "No other session of this project is known.";
		others.push(Row::plain(vec![muted(words)]));
	}
	bands.push(Band::Boxes(vec![Panel {
		grows: true,
		..panel("Sessions", Tag::Heading, "", others)
	}]));
	bands
}

/// All follow-ups that are due, what is owed, and what is for later that no
/// piece shows.
fn to_do(found: &Found) -> Vec<Row> {
	let state = &found.state;
	let row = |it: &FollowUp, when: Part| {
		let whose = it.piece.map(|id| format!("{id}  ")).unwrap_or_default();
		let left = vec![when, muted(whose), bare(&it.what)];
		Row::of(&Key::FollowUp(it.id), left, Vec::new())
	};
	let due = state.due.iter();
	let due = due.map(|it| row(it, part("due  ", &[Tag::Waiting])));
	let later = state.later.iter().filter(|it| {
		let is_for_piece = matches!(&it.due, Due::Landed(Subject::Piece(_)));
		it.piece.is_none() && !is_for_piece
	});
	let later = later.map(|it| row(it, muted(format!("{}  ", it.due.words()))));
	let owed = state.owed.iter().map(|it| {
		let on = it.on().map(|on| format!("{on}  ")).unwrap_or_default();
		let when = part("owed  ", &[Tag::Waiting]);
		let left = vec![when, muted(on), bare(&it.text)];
		Row::of(&Key::FollowUp(it.id), left, Vec::new())
	});
	due.chain(owed).chain(later).collect()
}

/// What happened in the project, under what the person approved for good.
fn happened(control: &Control, found: &Found, room: Room) -> Vec<Band> {
	let state = &found.state;
	let wide = usize::from(room.wide).saturating_sub(6);
	let mut bands = Vec::new();
	let approvals: Vec<Row> = state
		.approvals
		.iter()
		.flat_map(|it| {
			let key = Key::Approval(it.decision.clone());
			let time = it.given_at.label(state.now);
			let done = (!it.is_done.is_empty()).then(|| {
				let names = it.is_done.join(", ");
				// The names last: a narrow window cuts the end.
				let words = format!(
					"        done so far, and only you can say if it is for \
					 more: {names}"
				);
				Row::of(&key, vec![part(words, &[Tag::Waiting])], Vec::new())
			});
			let mut rows = vec![
				Row::of(
					&key,
					vec![
						muted(format!("{}  ", it.decision)),
						bare(&it.question),
					],
					vec![muted(time)],
				),
				Row::of(
					&key,
					vec![
						muted("        you: "),
						part(&it.answer, &[Tag::Passed]),
					],
					Vec::new(),
				),
			];
			rows.extend(done);
			rows
		})
		.collect();
	if !approvals.is_empty() {
		let title = "Your standing approvals";
		let one = panel(title, Tag::Heading, "x ends one", approvals);
		bands.push(Band::Boxes(vec![one]));
	}
	let follow_ups = to_do(found);
	if !follow_ups.is_empty() {
		let title = "To be done";
		let hint = "x calls one off";
		let one = panel(title, Tag::Heading, hint, follow_ups);
		bands.push(Band::Boxes(vec![one]));
	}
	let mut rows: Vec<Row> = found
		.events
		.iter()
		.flat_map(|it| event_rows(it, control, state.now, (wide, true)))
		.collect();
	if rows.is_empty() {
		rows.push(Row::plain(vec![muted("Nothing yet.")]));
	}
	bands.push(Band::Boxes(vec![Panel {
		grows: true,
		..panel("What happened, newest first", Tag::Heading, "", rows)
	}]));
	bands
}

/// How much memory, to a tenth: `3.7 GB`, or `120 MB`.
fn memory(bytes: u64) -> String {
	let tenths = (bytes.saturating_mul(10) + GB / 2) / GB;
	if tenths < 10 {
		return format!("{} MB", bytes >> 20);
	}
	format!("{}.{} GB", tenths / 10, tenths % 10)
}

/// Thousandths of a core as cores: `1.3`.
fn cores(thousandths: u64) -> String {
	let tenths = (thousandths + 50) / 100;
	format!("{}.{}", tenths / 10, tenths % 10)
}

/// What something uses, in two columns.
fn uses(bytes: u64, thousandths: u64) -> Vec<Part> {
	vec![
		bare(format!("{:>9}", memory(bytes))),
		muted(format!("{:>7}", cores(thousandths))),
	]
}

/// How much of something is in use, as a bar with its words.
pub(super) fn gauge(
	what: &str,
	(used, all): (u64, u64),
	words: &str,
	wide: u16,
) -> Row {
	let columns = u64::from((wide / 3).clamp(8, 40));
	let full = (used.min(all) * columns).checked_div(all).unwrap_or(0);
	// Where so much is in use, what comes next has to wait or is slow.
	let is_full = used.saturating_mul(100) >= all.saturating_mul(85);
	let tag = if is_full { Tag::Older } else { Tag::Running };
	let line = |count: u64| "━".repeat(usize::try_from(count).unwrap_or(0));
	Row::plain(vec![
		muted(format!("  {what:<8}")),
		part(line(full), &[tag]),
		muted(line(columns - full)),
		bare(format!("  {words}")),
	])
}

/// What one session, or another program, uses.
fn share_row(it: &Share, column: usize) -> Row {
	let mut left = Vec::new();
	match &it.whose {
		Whose::Rest => {
			let count = counted(it.programs.len(), "more program");
			left.push(muted(count));
		}
		Whose::Other(name) => {
			left.push(bare(name));
			if it.programs.len() > 1 {
				let count = counted(it.programs.len(), "program");
				left.push(muted(format!("  {count}")));
			}
		}
		_ => {
			let project = format!("{:<column$}  ", it.project);
			left.push(part(project, &[Tag::Heading]));
			left.push(bare(&it.name));
			let tag = match &*it.state {
				"working" => Tag::Running,
				_ => Tag::Muted,
			};
			left.push(part(format!("  {}", it.state), &[tag]));
		}
	}
	let key = Key::Share(it.whose.clone());
	Row::of(&key, left, uses(it.memory, it.cores))
}

/// A job of any project, with what it really uses.
fn job_here(job: &Job, state: &State, load: &Load, column: usize) -> Row {
	let project = line(&project_name(&job.project));
	let mut left = vec![
		part(format!("{project:<column$}  "), &[Tag::Heading]),
		muted(format!("{} ", job.id)),
		bare(line(&job.title())),
	];
	let key = Key::Job(job.id);
	if job.began_at.is_none() {
		let since = lasting(state.now.seconds_since(job.asked_at));
		let what = state.waits_for(job);
		left.push(muted(format!("  waits {since}, {what}")));
		return Row::of(&key, left, Vec::new());
	}
	left.push(muted(format!("  {}", lasting(job.ran_ms / 1000))));
	if !job.host.is_empty() {
		left.push(muted(format!("  on {}", job.host)));
	}
	let its = load.of(|it| *it == Whose::Job(job.id)).next();
	let mut used = its.map_or((0, 0), |it| (it.memory, it.cores));
	if !job.host.is_empty() {
		used.0 = job.held;
		let words = state.silence(job).map(|it| format!("  {it}"));
		left.extend(words.map(|it| part(it, &[Tag::Waiting])));
	}
	Row::of(&key, left, uses(used.0, used.1))
}

/// Another computer: what there was of it when it last answered, or that it does
/// not.
fn other_computer(it: &Seen, now: Moment) -> Row {
	let name = part(format!("{}  ", line(&it.name)), &[Tag::Heading]);
	if let Some((since, why)) = &it.silent {
		let words =
			format!("no answer since {}: {}", since.label(now), line(why));
		return Row::plain(vec![name, part(words, &[Tag::Waiting])]);
	}
	let at = it
		.at
		.map_or_else(String::new, |at| format!("  as of {}", at.label(now)));
	let cores = usize::try_from(it.room.cores).unwrap_or(0);
	let words = format!(
		"{} of {} free, {}",
		memory(it.room.free),
		gigabytes(it.room.memory),
		counted(cores, "core")
	);
	Row::plain(vec![name, bare(words), muted(at)])
}

/// What the computer is busy with, and whose it is.
fn computer(found: &Found, room: Room) -> Vec<Band> {
	let Some(load) = &found.load else {
		let words = vec![muted("  Measuring …")];
		return vec![Band::Bare(Row::plain(words))];
	};
	let used = load.used.total.saturating_sub(load.used.free);
	let words = format!(
		"{} of {}, {} free",
		memory(used),
		gigabytes(load.used.total),
		memory(load.used.free)
	);
	let all = load.cores * 1000;
	let busy = load.used.cores.unwrap_or(0).min(all);
	let mut bands = vec![
		Band::Bare(gauge("Memory", (used, load.used.total), &words, room.wide)),
		Band::Bare(gauge(
			"Cores",
			(busy, all),
			&format!("{} of {}", cores(busy), load.cores),
			room.wide,
		)),
	];
	// As wide as the longest name, where there is room for it.
	let names = load.shares.iter().map(|it| width(&it.project));
	let column = names.max().unwrap_or(0).min(usize::from(room.wide) / 4);
	let sessions = load.of(|it| matches!(it, Whose::Session(_)));
	let mut sessions: Vec<Row> =
		sessions.map(|it| share_row(it, column)).collect();
	if sessions.is_empty() {
		sessions.push(Row::plain(vec![muted("None runs.")]));
	}
	if load.lacks_names {
		let words = "Claude Code no longer says in a way known here what they \
		             are called.";
		sessions.push(Row::plain(vec![muted(words)]));
	}
	let columns = "memory  cores";
	let mut add = |title: &str, rows: Vec<Row>| {
		let one = panel(title, Tag::Heading, columns, rows);
		bands.push(Band::Boxes(vec![one]));
	};
	add("Claude sessions, with all they started", sessions);
	let jobs = found.state.jobs.iter();
	let jobs: Vec<Row> = jobs
		.map(|it| job_here(it, &found.state, load, column))
		.collect();
	if !jobs.is_empty() {
		add("foreman's jobs", jobs);
	}
	let named = &found.state.settings.computers;
	let others = found.state.computers.iter();
	let others =
		others.filter(|it| named.iter().any(|one| one.name == it.name));
	let others: Vec<Row> = others
		.map(|it| other_computer(it, found.state.now))
		.collect();
	if !others.is_empty() {
		add("Your other computers", others);
	}
	let others = load.of(|it| matches!(it, Whose::Other(_) | Whose::Rest));
	let mut others: Vec<Row> = others.map(|it| share_row(it, column)).collect();
	if load.untold > 0 {
		let words = format!(
			"The system does not tell what {} here use.",
			counted(load.untold, "program")
		);
		others.push(Row::plain(vec![muted(words)]));
	}
	bands.push(Band::Boxes(vec![Panel {
		grows: true,
		..panel("Everything else", Tag::Heading, columns, others)
	}]));
	bands
}

/// The programs of a session, or of what else uses the computer.
fn programs(found: &Found, whose: &Whose) -> Vec<Band> {
	let share = found
		.load
		.as_ref()
		.and_then(|load| load.of(|it| it == whose).next());
	let Some(share) = share else {
		let words = vec![muted("  Nothing of it runs any more.")];
		return vec![Band::Bare(Row::plain(words))];
	};
	let title = match &share.whose {
		Whose::Rest => "Everything else".to_owned(),
		Whose::Other(name) => name.clone(),
		_ => format!("{}  {}", share.project, share.name),
	};
	let rows = share.programs.iter().enumerate().map(|(at, it)| {
		let left =
			vec![muted(format!("{:>7}  ", it.pid)), bare(line(&it.name))];
		Row::of(&Key::Line(at), left, uses(it.memory, it.cores))
	});
	vec![Band::Boxes(vec![Panel {
		grows: true,
		..panel(&title, Tag::Heading, "memory  cores", rows.collect())
	}])]
}

/// The projects with a record.
fn projects(found: &Found) -> Vec<Band> {
	let mut rows: Vec<Row> = found
		.projects
		.iter()
		.map(|project| {
			let costs = found.state.costs.as_ref();
			let cost = costs.and_then(|it| it.projects.get(&project.root));
			let cost = cost.map_or_else(String::new, |it| {
				format!("{it} in {} · ", found.state.now.month_name())
			});
			let counts = format!(
				"{cost}{} open · {} to acknowledge",
				project.open, project.finished
			);
			Row::of(
				&Key::Project(project.root.clone()),
				vec![
					part(
						format!("{:<24}  ", project_name(&project.root)),
						&[Tag::Heading],
					),
					muted(&project.root),
				],
				vec![muted(counts)],
			)
		})
		.collect();
	if rows.is_empty() {
		rows.push(Row::plain(vec![muted("No project has a record yet.")]));
	}
	vec![Band::Boxes(vec![Panel {
		grows: true,
		..panel("Projects", Tag::Heading, "Enter opens one", rows)
	}])]
}

/// The screens by the key that leads there, each with what it is good for:
/// whoever asks for help may not know that there is one for what they look for.
const SCREENS: [(&str, &str); 13] = [
	(
		"Esc",
		"back, up to the board: what is under way, and what waits for you",
	),
	(
		"Enter",
		"on a piece: what it still lacks, who is at it, what holds it up",
	),
	(
		"p",
		"the plan: how far all of the work is, and what comes next",
	),
	(
		"]",
		"the ledger: what you are asked to decide, and the tickets",
	),
	(
		"] twice",
		"the reviews: what reviewers found, and what is open",
	),
	("e", "events: what happened while you were away"),
	("h", "the history: the work that you acknowledged"),
	("s", "the sessions: which chat coordinates what"),
	("P", "your other projects"),
	(
		"m",
		"this computer: which session, job or program uses its memory and cores",
	),
	(
		"$",
		"cost and use: how much of your budget or limits is gone, and what took it",
	),
	(
		"w",
		"the worktrees: which are in use or free, and how much disk they take",
	),
	(
		",",
		"the settings of all three tools: Enter changes one, g gives yours to \
		 the project",
	),
];

/// The versions of the programs in this one, as the help names them.
fn versions() -> String {
	format!(
		" foreman {} · ledger {} · reviews {}",
		env!("CARGO_PKG_VERSION"),
		ledger_pane::VERSION,
		adversarial_review::VERSION
	)
}

/// What each screen is good for, every key with what it does, and which version
/// this is; `newer` is one that was installed since this one was started.
fn help(newer: Option<&str>) -> Vec<Band> {
	let keys: [(&str, &str); 31] = [
		("← → ↑ ↓", "move, as j and k do; Tab goes to the next box"),
		(
			"Enter",
			"opens a piece, a log, a review, a question, or the whole of a \
			 text that is cut",
		),
		("Esc, Backspace", "goes back"),
		(
			"?",
			"shows every key of the screen you are on; pressed again, this",
		),
		(
			"a click",
			"on a key named at the foot does what the key does",
		),
		(
			"o",
			"opens the file that is named there in your editor, as a click on it does",
		),
		(
			"a",
			"acknowledges a finished piece or wave: it leaves the board",
		),
		("A", "the same of all that is finished"),
		(
			"f",
			"flags a finished piece with a line to the orchestrator, or says \
		       more on a flag",
		),
		(
			"y, dragging",
			"copies the texts of what is selected; what you drag over is copied",
		),
		(
			"in a text",
			"Alt or Ctrl with ← → goes a word; Shift marks; Ctrl-C, X, Z copy, cut, undo",
		),
		("c", "closes a flag"),
		(
			"n",
			"puts a question to the agent, about what is selected; it is kept in \
		       the ledger",
		),
		(
			"x",
			"ends what is selected: a job with all it started, a worker, steps that \
		       go by themselves, a follow-up, or a standing approval",
		),
		(
			"h",
			"shows what you acknowledged; there u brings one back, / searches, \
		       D cleans up",
		),
		(
			"s",
			"shows the sessions; there Enter shows the work of one alone, and g \
		       gives it to another",
		),
		("P", "shows the projects"),
		(
			"e",
			"shows what happened, what is still to be done, and your standing \
		       approvals",
		),
		(
			"d, D",
			"at a free worktree d deletes its build folders, and D the whole \
		       of it",
		),
		(">, <", "the ledger's next tab, or the one before"),
		("p", "the plan of the work, and back; l there has all plans"),
		(
			"t, c",
			"on a row of the plan t puts it into a release; in a release c \
			 closes its list, which a session may then not change unasked",
		),
		(
			"T",
			"picks what the board shows: all chats, one, or a topic of the \
			 ledger; Esc shows all",
		),
		("v", "boxes side by side, or one above the other"),
		(
			"], [",
			"the next of the tabs at the top, and the one before; a click \
		       goes to one",
		),
		("q", "quits"),
		("", ""),
		("✓ ◑ ▸", "a step is done, done on older code, under way"),
		("✗ · –", "it failed, has no result, is left out"),
		("! review", "it was made, and left something to judge"),
		("colors", "are changed from the settings: , then c"),
	];
	// Each row can be selected, so that a low window can be gone through.
	let rows = |of: &[(&str, &str)], first: usize| -> Vec<Row> {
		let row = |(at, (key, does)): (usize, &(&str, &str))| {
			let words =
				vec![part(format!("{key:<16}"), &[Tag::Heading]), bare(*does)];
			Row::of(&Key::Line(first + at), words, Vec::new())
		};
		of.iter().enumerate().map(row).collect()
	};
	let newer = newer.map(|version| {
		let words = format!(
			" foreman {version} is installed, and this view is still the one \
			 before. Close it and open it again."
		);
		Band::Bare(Row::plain(vec![part(words, &[Tag::Waiting])]))
	});
	let version = Band::Bare(Row::plain(vec![muted(versions())]));
	let all = vec![
		Band::Boxes(vec![panel(
			"Where to look",
			Tag::Heading,
			"",
			rows(&SCREENS, 0),
		)]),
		Band::Boxes(vec![Panel {
			grows: true,
			..panel("Keys", Tag::Heading, "", rows(&keys, SCREENS.len()))
		}]),
	];
	iter::once(version).chain(newer).chain(all).collect()
}

/// A key as the foot names it, with what it does, and the key itself; `None`
/// for words that stand for no single one.
type Named = (&'static str, Option<KeyEvent>);

/// A key without any other held down.
const fn plain(code: KeyCode) -> Option<KeyEvent> {
	Some(KeyEvent::new(code, KeyModifiers::NONE))
}

/// A letter as the foot names it.
const fn letter(words: &'static str, letter: char) -> Named {
	(words, plain(KeyCode::Char(letter)))
}

/// The way back.
const BACK: Named = ("Esc back", plain(KeyCode::Esc));
/// To what is selected.
const OPEN: Named = ("Enter open", plain(KeyCode::Enter));
/// To the next box.
const NEXT: Named = ("Tab next box", plain(KeyCode::Tab));
/// To a file that is named.
const FILE: Named = letter("o open a file", 'o');
/// To new sizes of the worktrees.
const COUNT: Named = letter("r count anew", 'r');
/// To less on the disk.
const CLEAR: Named = letter("d delete builds", 'd');
/// To one worktree less.
const REMOVE: Named = letter("D remove it", 'D');
/// To a flag.
const FLAG: Named = letter("f flag", 'f');
/// To acknowledge what is finished.
const DONE: Named = letter("a acknowledge", 'a');
/// To a question to the agent.
const ASK: Named = letter("n ask", 'n');
/// To all keys of the screen.
const HELP: Named = letter("? all keys", '?');
/// To the end.
const QUIT: Named = letter("q quit", 'q');
/// Through a long text.
const MOVES: [Named; 4] = [
	("↑", plain(KeyCode::Up)),
	("↓", plain(KeyCode::Down)),
	("PgUp", plain(KeyCode::PageUp)),
	("PgDn", plain(KeyCode::PageDown)),
];

/// The keys that do something on a screen, in the order they matter.
fn keys(screen: &Screen) -> Vec<Named> {
	let [up, down, page_up, page_down] = MOVES;
	match screen {
		Screen::Board => vec![
			OPEN,
			FLAG,
			DONE,
			letter("x stop job", 'x'),
			letter("p plan", 'p'),
			ASK,
			letter("h history", 'h'),
			letter("e events", 'e'),
			letter("s sessions", 's'),
			HELP,
			QUIT,
		],
		Screen::Piece(_) => vec![
			BACK,
			NEXT,
			OPEN,
			FILE,
			FLAG,
			DONE,
			letter("c close a flag", 'c'),
			ASK,
			HELP,
			QUIT,
		],
		Screen::Plan => {
			let open = ("Enter open a row", OPEN.1);
			let into = letter("t into a release", 't');
			let name = letter("r rename", 'r');
			let all = letter("l all plans", 'l');
			vec![BACK, NEXT, open, into, name, all, ASK, HELP, QUIT]
		}
		Screen::Release(_) => vec![
			BACK,
			NEXT,
			OPEN,
			letter("c close or open its list", 'c'),
			letter("t into another release", 't'),
			ASK,
			HELP,
			QUIT,
		],
		Screen::Plans => vec![BACK, OPEN, HELP, QUIT],
		Screen::PlanRow(_) => {
			let into = letter("t into a release", 't');
			vec![BACK, NEXT, OPEN, into, FILE, ASK, HELP, QUIT]
		}
		Screen::Cleanup => vec![
			BACK,
			("Space pick", plain(KeyCode::Char(' '))),
			letter("s save a copy", 's'),
			letter("d delete", 'd'),
			HELP,
			QUIT,
		],
		Screen::History => vec![
			BACK,
			OPEN,
			letter("u bring back", 'u'),
			FLAG,
			letter("/ search", '/'),
			letter("D clean up", 'D'),
			HELP,
			QUIT,
		],
		Screen::Sessions => {
			let show = ("Enter show its work alone", OPEN.1);
			let give = letter("g give its work to another", 'g');
			vec![BACK, show, give, HELP, QUIT]
		}
		Screen::Shown => {
			let show = ("Enter show it", OPEN.1);
			vec![BACK, show, NEXT, HELP, QUIT]
		}
		Screen::Happened => {
			vec![BACK, OPEN, letter("x end or call off", 'x'), HELP, QUIT]
		}
		Screen::Projects => vec![BACK, OPEN, HELP, QUIT],
		Screen::Load => vec![
			BACK,
			NEXT,
			("Enter its programs", OPEN.1),
			letter("x stop job", 'x'),
			HELP,
			QUIT,
		],
		Screen::Programs(_) => vec![BACK, HELP, QUIT],
		Screen::Spending => vec![
			BACK,
			("← month before", plain(KeyCode::Left)),
			("→ month after", plain(KeyCode::Right)),
			NEXT,
			OPEN,
			HELP,
			QUIT,
		],
		Screen::Worktrees => {
			let open = letter("o open folder", 'o');
			vec![BACK, NEXT, OPEN, open, COUNT, CLEAR, REMOVE, HELP, QUIT]
		}
		Screen::Worktree(_) => {
			vec![BACK, NEXT, FILE, COUNT, CLEAR, REMOVE, HELP, QUIT]
		}
		Screen::Settings => {
			let open = ("Enter change", OPEN.1);
			let others = letter("a all, or what is set", 'a');
			let file = letter("o open its file", 'o');
			let search = letter("/ search", '/');
			let give = letter("g give to the project", 'g');
			let looks = letter("c colors", 'c');
			let add = letter("C copy how to add a computer", 'C');
			vec![
				BACK, open, file, looks, give, others, search, add, HELP, QUIT,
			]
		}
		Screen::Looks => vec![
			BACK,
			("Enter change", OPEN.1),
			("Tab one tool, or all three", plain(KeyCode::Tab)),
			HELP,
			QUIT,
		],
		Screen::Giving => vec![
			BACK,
			("Space tick", plain(KeyCode::Char(' '))),
			letter("g give the ticked ones", 'g'),
			HELP,
			QUIT,
		],
		Screen::Log { .. } | Screen::Text { .. } => {
			vec![BACK, up, down, page_up, page_down, FILE, HELP, QUIT]
		}
		Screen::Help => vec![BACK, up, down, page_up, page_down, QUIT],
	}
}

/// What does something on every screen, or on most, and is not named at the
/// foot of each.
const EVERYWHERE: [Named; 20] = [
	("↑↓ move", None),
	("←→ box beside", None),
	("Home first", plain(KeyCode::Home)),
	("End last", plain(KeyCode::End)),
	("PgUp page up", MOVES[2].1),
	("PgDn page down", MOVES[3].1),
	NEXT,
	FILE,
	ASK,
	letter("y copy", 'y'),
	letter("p plan", 'p'),
	letter("h history", 'h'),
	letter("e events", 'e'),
	letter("s sessions", 's'),
	letter("w worktrees", 'w'),
	letter("m this computer", 'm'),
	letter("$ cost and use", '$'),
	letter("P projects", 'P'),
	letter(", settings", ','),
	letter("v side by side or not", 'v'),
];

/// Every key that does something on a screen, those of its foot first; without
/// the one that shows them.
fn every_key(screen: &Screen) -> Vec<Named> {
	let mut all = keys(screen);
	// Arrows without a word say something only in a row of them.
	all.retain(|it| it.0.contains(' '));
	let its_own: &[Named] = match screen {
		Screen::Board => &[
			letter("A acknowledge all", 'A'),
			letter("c close a flag", 'c'),
			letter("> next ledger tab", '>'),
			letter("< ledger tab before", '<'),
			letter("T pick what is shown", 'T'),
		],
		_ => &[],
	};
	for one in its_own.iter().chain(&EVERYWHERE) {
		if one.1.is_none() || all.iter().all(|it| it.1 != one.1) {
			all.push(*one);
		}
	}
	all.retain(|it| *it != HELP);
	all
}

/// Whether the window with all keys of a screen names this one.
pub(crate) fn names(screen: &Screen, code: KeyCode) -> bool {
	let is_it = |it: &Named| it.1.is_some_and(|key| key.code == code);
	every_key(screen).iter().any(is_it)
}

/// The window with all keys of a screen and this version, in as many columns as
/// it takes and there is room for. What is left out in a small window is counted.
fn keys_window(screen: &Screen, room: Room) -> Panel {
	/// The columns between two keys.
	const GAP: usize = 3;
	// Those go to the tabs, which are above every screen.
	let tabs: &[Named] = if room.has_tabs {
		&[("] next tab above", None), ("[ tab before", None)]
	} else {
		&[]
	};
	let all: Vec<(&str, &str, Option<KeyEvent>)> = every_key(screen)
		.into_iter()
		.chain(tabs.iter().copied())
		.map(|(words, key)| {
			let (name, does) = words.split_once(' ').unwrap_or((words, ""));
			(name, does, key)
		})
		.collect();
	let widest = |of: fn(&(&str, &str, Option<KeyEvent>)) -> usize| {
		all.iter().map(of).max().unwrap_or(0)
	};
	let name = widest(|it| width(it.0));
	let one = name + 2 + widest(|it| width(it.1));
	// Without its borders and the space within them.
	let wide = usize::from(room.wide).saturating_sub(4);
	// Nor the top and the foot of the screen, its own borders, and what it
	// says at its end.
	let high = usize::from(room.high).saturating_sub(8).max(1);
	let fitting = ((wide + GAP) / (one + GAP)).max(1);
	let columns = all.len().div_ceil(high).max(2).min(fitting);
	let each = all.len().div_ceil(columns).min(high);
	let mut rows = Vec::new();
	for at in 0..each {
		let mut left = Vec::new();
		for (name_of, does, key) in
			all.iter().skip(at).step_by(each).take(columns)
		{
			if !left.is_empty() {
				left.push(bare(" ".repeat(GAP)));
			}
			let gap = " ".repeat(name + 2 - width(name_of));
			let fill = " ".repeat(one - name - 2 - width(does));
			left.push(Part {
				press: *key,
				..part(format!("{name_of}{gap}"), &[Tag::Heading])
			});
			left.push(Part {
				press: *key,
				..bare(format!("{does}{fill}"))
			});
		}
		rows.push(Row::plain(left));
	}
	let more = all.len().saturating_sub(each * columns);
	let whole = match more {
		0 => "? the whole help".to_owned(),
		_ => format!("? help, {more} more"),
	};
	rows.push(Row::plain(Vec::new()));
	rows.push(Row::plain(vec![
		Part {
			press: HELP.1,
			..bare(whole)
		},
		bare("   "),
		Part {
			press: BACK.1,
			..bare("Esc close")
		},
	]));
	// Whoever reports a fault looks for it here first.
	let version = concat!("foreman ", env!("CARGO_PKG_VERSION"));
	panel("Keys here", Tag::Heading, version, rows)
}

/// The columns between two keys of the foot.
const APART: &str = "   ";

/// Keys in lines of the foot, as many as they take, on each of which a click
/// presses it.
fn named(keys: &[Named], room: Room) -> Vec<(Tag, Row)> {
	// A line has a space on either side.
	let wide = usize::from(room.wide).saturating_sub(2);
	let mut rows: Vec<Vec<Part>> = Vec::new();
	let mut taken = 0;
	for (words, key) in keys {
		let one = Part {
			press: *key,
			..bare(words)
		};
		let its = width(&one.text);
		match rows.last_mut() {
			Some(row) if taken + APART.len() + its <= wide => {
				row.extend([bare(APART), one]);
				taken += APART.len() + its;
			}
			_ => {
				rows.push(vec![one]);
				taken = its;
			}
		}
	}
	let rows = rows.into_iter();
	rows.map(|it| (Tag::Keys, Row::plain(it))).collect()
}

/// The keys of a screen at its foot: in two lines at most, and in a low window
/// in one. What has no room there gives way, the least important first, but
/// never the way to all keys, nor the way out.
fn keys_at_foot(screen: &Screen, room: Room) -> Vec<(Tag, Row)> {
	let most = if room.high < HIGH { 1 } else { 2 };
	let mut all = keys(screen);
	loop {
		let rows = named(&all, room);
		let last = all.iter().rposition(|it| ![HELP, QUIT].contains(it));
		match last {
			Some(at) if rows.len() > most => {
				all.remove(at);
			}
			_ => return rows,
		}
	}
}

/// A line of the foot that is one of several to pick from, by its digit or by
/// a click.
fn pick(at: usize, words: &str) -> (Tag, Row) {
	let digit = u32::try_from(at + 1).ok();
	let digit = digit.and_then(|it| char::from_digit(it, 10));
	let part = Part {
		press: digit.map(|it| KeyEvent::from(KeyCode::Char(it))),
		..bare(format!("{}  {words}", at + 1))
	};
	(Tag::Field, Row::plain(vec![part]))
}

/// The lines at the foot.
#[derive(Default)]
struct Foot {
	/// Each with its area.
	lines: Vec<(Tag, Row)>,
	/// Where the cursor is among them, as a row and a column.
	cursor: Option<(usize, usize)>,
	/// Where among them the text of a field is, by the first as row 0.
	typing: Laid,
}

impl From<Vec<(Tag, Row)>> for Foot {
	/// Lines without a cursor.
	fn from(lines: Vec<(Tag, Row)>) -> Self {
		Self {
			lines,
			..Self::default()
		}
	}
}

/// Puts the text of a field among the lines at the foot. Gives where the cursor
/// is among them, and where the text.
fn typed(
	field: &Field,
	room: Room,
	lines: &mut Vec<(Tag, Row)>,
) -> ((usize, usize), Laid) {
	let wide = usize::from(room.wide).saturating_sub(4);
	let (typed, (line, column)) = field.lines(wide);
	// Of a long text there is the part that is being written.
	let fits = (usize::from(room.high) * 2 / 3)
		.saturating_sub(lines.len() + 1)
		.max(1);
	let top = (line + 1).saturating_sub(fits);
	let first = lines.len();
	for line in typed.into_iter().skip(top).take(fits) {
		lines.push((Tag::Field, Row::plain(vec![bare(format!(" {line}"))])));
	}
	let rows = |it: usize| u16::try_from(it).unwrap_or(u16::MAX);
	let typing = Laid {
		area: Rect {
			x: 0,
			y: rows(first),
			width: room.wide,
			height: rows(lines.len() - first),
		},
		left: 2,
		top,
		room: wide.max(1),
	};
	((first + line - top, column + 1), typing)
}

/// Parts on one line, or on as many as they need.
fn in_rows(parts: Vec<Part>, wide: usize) -> Vec<(Tag, Row)> {
	let mut rows: Vec<Vec<Part>> = vec![Vec::new()];
	let mut taken = 0;
	for part in parts {
		let its = width(part.text.trim_end());
		if taken > 0 && taken + its > wide {
			rows.push(Vec::new());
			taken = 0;
		}
		taken += width(&part.text);
		if let Some(row) = rows.last_mut() {
			row.push(part);
		}
	}
	let rows = rows.into_iter();
	rows.map(|it| (Tag::Field, Row::plain(it))).collect()
}

/// The lines at the foot while a setting is changed.
fn change(it: &Changing, room: Room) -> Foot {
	let wide = usize::from(room.wide).saturating_sub(4);
	let mut lines = Vec::new();
	let title = format!("{}: {}", it.path.join("."), it.about);
	for line in wrap(&title, wide) {
		let words = vec![part(line, &[Tag::Heading])];
		lines.push((Tag::Field, Row::plain(words)));
	}
	let (cursor, typing) = match &it.input {
		Input::Typed(field) => {
			let (cursor, typing) = typed(field, room, &mut lines);
			(Some(cursor), typing)
		}
		Input::Picked(..) => {
			lines.extend(in_rows(it.picks().unwrap_or_default(), wide));
			(None, Laid::default())
		}
	};
	lines.extend(in_rows(it.whom(), wide));
	if let Some(why) = &it.wrong {
		for line in wrap(why, wide) {
			let words = vec![part(line, &[Tag::Failed])];
			lines.push((Tag::Field, Row::plain(words)));
		}
	}
	let mut keys = vec![
		("Enter go on", plain(KeyCode::Enter)),
		("Tab for whom", plain(KeyCode::Tab)),
		("Esc leave it", plain(KeyCode::Esc)),
	];
	match &it.input {
		Input::Typed(_) => {
			keys.push(("empty: take it out of the file", None));
		}
		Input::Picked(..) => {
			keys.insert(1, ("→ next value", plain(KeyCode::Right)));
		}
	}
	lines.extend(named(&keys, room));
	Foot {
		lines,
		cursor,
		typing,
	}
}

/// The lines at the foot: what is asked or typed, else what was said last, and
/// the keys. With them comes where the cursor is.
fn foot(
	control: &Control,
	found: Option<&Found>,
	room: Room,
	mistakes: &[String],
) -> Foot {
	let mut lines = Vec::new();
	let wide = usize::from(room.wide).saturating_sub(4);
	match &control.over {
		Some(Over::Ask { question, .. }) => {
			for line in wrap(question, wide) {
				lines.push((Tag::Field, Row::plain(vec![bare(line)])));
			}
			lines.extend(named(
				&[
					letter("y yes", 'y'),
					("any other key: no", plain(KeyCode::Esc)),
				],
				room,
			));
			return lines.into();
		}
		Some(Over::Paint(it)) => {
			for row in it.rows(wide, room.is_low()) {
				lines.push((Tag::Field, Row::plain(row)));
			}
			lines.extend(named(
				&[
					("Enter go on", plain(KeyCode::Enter)),
					("→ next", plain(KeyCode::Right)),
					("↓ next line", plain(KeyCode::Down)),
					("# a color of your own", plain(KeyCode::Char('#'))),
					("r all as it comes", plain(KeyCode::Char('r'))),
					("Esc leave it", plain(KeyCode::Esc)),
				],
				room,
			));
			return lines.into();
		}
		Some(Over::Leaving(held)) => {
			let question = format!(
				"{} held in the ledger, to be sent together. Send them now?",
				match held {
					1 => "1 answer is".to_owned(),
					_ => format!("{held} answers are"),
				}
			);
			for line in wrap(&question, wide) {
				lines.push((Tag::Field, Row::plain(vec![bare(line)])));
			}
			lines.extend(named(
				&[
					letter("y send and quit", 'y'),
					letter("q quit, they stay held", 'q'),
					("Esc stay", plain(KeyCode::Esc)),
				],
				room,
			));
			return lines.into();
		}
		Some(Over::Give { targets, .. }) => {
			let title = "Give the work of the session to which other?";
			lines.push((
				Tag::Field,
				Row::plain(vec![part(title, &[Tag::Heading])]),
			));
			for (at, (_, name)) in targets.iter().enumerate() {
				lines.push(pick(at, name));
			}
			let words = "Or type /foreman take in the session that is to have \
			             it. Everything goes over: pieces, follow-ups, notes, \
			             flags and approvals.";
			for line in wrap(words, wide) {
				lines.push((Tag::Field, Row::plain(vec![muted(line)])));
			}
			lines.extend(named(
				&[("1-9 give", None), ("Esc leave it", plain(KeyCode::Esc))],
				room,
			));
			return lines.into();
		}
		Some(Over::Into { called, names, .. }) => {
			let title = format!("{called} goes into which release?");
			for line in wrap(&title, wide) {
				let title = vec![part(line, &[Tag::Heading])];
				lines.push((Tag::Field, Row::plain(title)));
			}
			let look = found.and_then(|it| it.plan.as_ref());
			for (at, name) in names.iter().enumerate() {
				let its = look.and_then(|look| release::look(look, name));
				let is_closed = its.is_some_and(|it| it.release.is_settled());
				let closed = if is_closed { "  list closed" } else { "" };
				lines.push(pick(at, &format!("{}{closed}", line(name))));
			}
			let few = [
				("1-9 pick", None),
				letter("n a new release", 'n'),
				letter("0 none", '0'),
				("Esc leave it", plain(KeyCode::Esc)),
			];
			let from = usize::from(names.is_empty());
			lines.extend(named(&few[from..], room));
			return lines.into();
		}
		Some(Over::Name { row, field }) => {
			let (title, does) = if row.is_some() {
				let title = "The name of the new release, such as 1.2.0:";
				(title, "Enter make it")
			} else {
				("The new name of the plan:", "Enter rename it")
			};
			let title = vec![part(title, &[Tag::Heading])];
			lines.push((Tag::Field, Row::plain(title)));
			let (cursor, typing) = typed(field, room, &mut lines);
			let keys = [
				(does, plain(KeyCode::Enter)),
				("Esc leave it", plain(KeyCode::Esc)),
			];
			lines.extend(named(&keys, room));
			return Foot {
				lines,
				cursor: Some(cursor),
				typing,
			};
		}
		Some(Over::Files(places)) => {
			let title = "Which file?";
			lines.push((
				Tag::Field,
				Row::plain(vec![part(title, &[Tag::Heading])]),
			));
			for (at, place) in places.iter().take(9).enumerate() {
				lines.push(pick(at, &place.shown()));
			}
			if places.len() > 9 {
				let words = format!(
					"and {} more: a click on a name asks only for that one",
					places.len() - 9
				);
				lines.push((Tag::Field, Row::plain(vec![muted(words)])));
			}
			lines.extend(named(
				&[("1-9 open", None), ("Esc leave it", plain(KeyCode::Esc))],
				room,
			));
			return lines.into();
		}
		Some(Over::Write { piece, field }) => {
			let name = found.map(|it| name_of(it, *piece)).unwrap_or_default();
			let title = format!(
				"Flag {name}: the orchestrator gets this once it is free, and \
				 answers here and in the chat"
			);
			for line in wrap(&title, wide) {
				lines.push((
					Tag::Field,
					Row::plain(vec![part(line, &[Tag::Flagged])]),
				));
			}
			let (cursor, typing) = typed(field, room, &mut lines);
			lines.extend(named(
				&[
					("Enter send", plain(KeyCode::Enter)),
					(
						"Alt-Enter new line",
						Some(KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT)),
					),
					("Esc put aside", plain(KeyCode::Esc)),
				],
				room,
			));
			return Foot {
				lines,
				cursor: Some(cursor),
				typing,
			};
		}
		Some(Over::Change(it)) => return change(it, room),
		Some(Over::Search) => {
			let text = format!("Search: {}", control.search);
			let column = width(&text);
			lines.push((Tag::Field, Row::plain(vec![bare(text)])));
			lines.extend(named(
				&[
					("Enter keep", plain(KeyCode::Enter)),
					("Esc show all", plain(KeyCode::Esc)),
				],
				room,
			));
			return Foot {
				cursor: Some((0, column)),
				..lines.into()
			};
		}
		// The screen beneath goes on naming its own.
		Some(Over::Keys) | None => {}
	}
	if let Some(found) = found
		&& matches!(control.screen, Screen::Board)
	{
		lines.push((Tag::Keys, orchestrator(found.on_board(), room)));
	}
	let troubles = found.map(|it| it.state.troubles.as_slice());
	let all: Vec<&String> = mistakes
		.iter()
		.chain(troubles.unwrap_or_default())
		.collect();
	if let Some((words, is_bad)) = &control.notice {
		let tag = if *is_bad { Tag::Failed } else { Tag::Passed };
		for line in wrap(words, wide).into_iter().take(3) {
			lines.push((Tag::Keys, Row::plain(vec![part(line, &[tag])])));
		}
	} else if let Some(first) = all.first() {
		let more = match all.len() {
			1 => String::new(),
			count => format!(" (and {} more, e shows them)", count - 1),
		};
		let words = part(format!("{first}{more}"), &[Tag::Failed]);
		lines.push((Tag::Keys, Row::plain(vec![words])));
	}
	lines.extend(keys_at_foot(&control.screen, room));
	lines.into()
}

/// The sessions that could be given the work of another, those that are there:
/// their IDs, and what they are called.
pub(crate) fn targets(found: &Found, from: &str) -> Vec<(String, String)> {
	let is_there = |it: &&Working| {
		it.session.id != from && it.session.hears(found.state.now)
	};
	let mut there: Vec<&Working> =
		found.sessions.iter().filter(is_there).collect();
	there.sort_by_key(|it| it.session.began_at);
	let name = |it: &Working| {
		let has = if it.open == 0 {
			"without open pieces".to_owned()
		} else {
			counted(it.open, "open piece")
		};
		let (whose, id) = (it.session.in_words(), it.session.short());
		format!("the {whose} ({id}), {has}")
	};
	there
		.into_iter()
		.take(9)
		.map(|it| (it.session.id.clone(), name(it)))
		.collect()
}

/// All that a screen shows in a window.
pub(crate) fn sheet(
	control: &Control,
	found: Option<&Found>,
	room: Room,
	mistakes: &[String],
) -> Sheet {
	let foot = foot(control, found, room, mistakes);
	let mut sheet = Sheet {
		area: Tag::Board,
		top: Row::plain(match room.has_tabs {
			true => Vec::new(),
			false => vec![bare("Foreman")],
		}),
		bands: Vec::new(),
		foot: foot.lines,
		cursor: foot.cursor,
		typing: foot.typing,
		is_stacked: room.is_stacked,
		over: matches!(control.over, Some(Over::Keys))
			.then(|| keys_window(&control.screen, room)),
	};
	let place = match &control.screen {
		Screen::Board => "",
		Screen::Piece(_) => "piece",
		Screen::Plan => "Plan",
		Screen::Plans => "Plans",
		Screen::PlanRow(_) => "row of the plan",
		Screen::Release(_) => "release",
		Screen::History => "History",
		Screen::Cleanup => "Clean up",
		Screen::Sessions => "Sessions",
		Screen::Shown => "What the board shows",
		Screen::Happened => "What happened",
		Screen::Projects => "Projects",
		Screen::Load => "This computer",
		Screen::Programs(_) => "programs",
		Screen::Spending => "Cost and use",
		Screen::Worktrees => "Worktrees",
		Screen::Worktree(_) => "worktree",
		Screen::Settings => "Settings",
		Screen::Looks => "Colors and layout",
		Screen::Giving => "Settings for the project",
		Screen::Log { title, .. } | Screen::Text { title, .. } => title,
		Screen::Help => "Help",
	};
	let mut place = place.to_owned();
	sheet.bands = match (&control.screen, found) {
		(Screen::Help, found) => help(found.and_then(|it| it.newer.as_deref())),
		(Screen::Log { lines, .. }, _) => {
			let rows = wrapped(lines.iter().map(String::as_str), room);
			vec![Band::Boxes(vec![Panel {
				grows: true,
				..panel("Log", Tag::Heading, "its last lines", rows)
			}])]
		}
		(Screen::Text { what, text, .. }, _) => text_whole(what, text, room),
		(_, None) => {
			let words = vec![muted("Looking …")];
			vec![Band::Bare(Row::plain(words))]
		}
		(Screen::Board, Some(found)) => {
			let state = &found.state;
			let has_any = !state.open.is_empty()
				|| !state.finished.is_empty()
				|| !state.waves.is_empty()
				|| !found.retired.is_empty()
				|| !state.questions.is_empty()
				|| state.plan.is_some()
				|| !state.jobs.is_empty();
			if has_any {
				let found = found.on_board();
				board(found, room, (control.tab, &control.shown))
			} else {
				empty()
			}
		}
		(Screen::Piece(id), Some(found)) => {
			sheet.area = Tag::Detail;
			let (name, bands) = whole(*id, control, found, room);
			place = name;
			bands
		}
		(Screen::Plan, Some(found)) => plan(control, found),
		(Screen::Plans, Some(found)) => plans(found),
		(Screen::PlanRow(number), Some(found)) => {
			whole_row(*number, found, room)
		}
		(Screen::Release(name), Some(found)) => {
			place = format!("Plan › {}", line(name));
			whole_release(name, found)
		}
		(Screen::History, Some(found)) => history(control, found),
		(Screen::Cleanup, Some(found)) => cleaning(control, found),
		(Screen::Sessions, Some(found)) => sessions(found),
		(Screen::Shown, Some(found)) => shown::all(found, control),
		(Screen::Happened, Some(found)) => {
			let mut bands = happened(control, found, room);
			let troubles = mistakes.iter().chain(&found.state.troubles);
			let rows: Vec<Row> = troubles
				.map(|it| {
					let key = Key::Whole("What is wrong", it.clone());
					let left = vec![part(line(it), &[Tag::Failed])];
					Row::of(&key, left, Vec::new())
				})
				.collect();
			if !rows.is_empty() {
				let hint = "Enter shows all of one";
				let one = panel("What is wrong", Tag::Failed, hint, rows);
				bands.insert(0, Band::Boxes(vec![one]));
			}
			bands
		}
		(Screen::Projects, Some(found)) => projects(found),
		(Screen::Load, Some(found)) => computer(found, room),
		(Screen::Programs(whose), Some(found)) => programs(found, whose),
		(Screen::Spending, Some(found)) => spending::all(found, room),
		(Screen::Settings, Some(found)) => {
			sets::all(&found.settings, control, room.wide)
		}
		(Screen::Looks, Some(found)) => painting::all(&found.looks, control),
		(Screen::Giving, _) => {
			let giving = control.giving.as_ref();
			giving.map_or_else(Vec::new, |it| giving::all(it, control))
		}
		(Screen::Worktrees, Some(found)) => {
			let deleting = control.deleting.as_deref();
			trees::all(&found.trees, deleting, found.state.now, room.wide)
		}
		(Screen::Worktree(folder), Some(found)) => {
			trees::one(&found.trees, folder, found.state.now)
		}
	};
	if let Some(found) = found {
		sheet.top = top(control, found, room, &place);
	}
	sheet
}

/// A row's text, with a space where its two sides meet.
fn text_of(row: &Row) -> String {
	let of = |parts: &[Part]| -> String {
		parts.iter().map(|it| it.text.as_str()).collect()
	};
	format!("{} {}", of(&row.left), of(&row.right))
}

/// The texts in which a file may be named where the person is: those of the
/// selected row, with what it stands for, and after them those of the screen
/// where it is about one thing.
pub(crate) fn texts(
	control: &Control,
	found: Option<&Found>,
	sheet: &Sheet,
) -> (Vec<String>, Vec<String>) {
	let rows = || {
		sheet.bands.iter().flat_map(|band| match band {
			Band::Bare(row) => vec![row],
			Band::Boxes(boxes) => {
				boxes.iter().flat_map(|it| &it.rows).collect()
			}
		})
	};
	let is_selected =
		|row: &&Row| row.key.is_some() && row.key == control.selected;
	let mut own: Vec<String> =
		rows().filter(is_selected).map(text_of).collect();
	if let Some(found) = found {
		own.extend(match &control.selected {
			Some(Key::Question(id)) => found
				.state
				.questions
				.iter()
				.filter(|it| it.decision.id == *id)
				.flat_map(|it| {
					// Whole, where the row has no room for all of it.
					let title = std::iter::once(&it.decision.title);
					title.chain(&it.decision.options)
				})
				.cloned()
				.collect(),
			Some(Key::Piece(id) | Key::Flag(id)) => found
				.state
				.open
				.iter()
				.chain(&found.state.finished)
				.filter(|look| look.piece.id == *id)
				.flat_map(|it| it.piece.read.iter().chain(&it.piece.sections))
				.cloned()
				.collect(),
			Some(Key::PlanRow(number)) => {
				found.plan_rows.get(number).cloned().into_iter().collect()
			}
			Some(Key::Whole(_, text)) => vec![text.clone()],
			_ => Vec::new(),
		});
	}
	let is_of_one = matches!(
		control.screen,
		Screen::Piece(_) | Screen::PlanRow(_) | Screen::Text { .. }
	);
	let mut all: Vec<String> =
		rows().filter(|_| is_of_one).map(text_of).collect();
	// A line as it is, and not as it was wrapped for this window.
	if let Some(Key::Line(at)) = control.selected {
		let line = match &control.screen {
			Screen::Text { text, .. } => text.lines().nth(at),
			Screen::Log { lines, .. } => lines.get(at).map(String::as_str),
			Screen::PlanRow(number) => found
				.and_then(|it| it.plan_rows.get(number))
				.and_then(|text| text.lines().nth(at)),
			_ => None,
		};
		if let Some(line) = line {
			own = vec![line.to_owned()];
		}
	}
	if let Screen::Text { text, .. } = &control.screen {
		all = vec![text.clone()];
	}
	(own, all)
}

/// The folders whose files are likely meant where the person is: the worktree
/// of the piece, or of those of the row of the plan or the question.
pub(crate) fn folders(control: &Control, found: &Found) -> Vec<PathBuf> {
	let mut folders = Vec::new();
	if let Screen::Log { folder, .. } = &control.screen {
		folders.push(folder.clone());
	}
	if let Screen::Worktree(folder) = &control.screen {
		folders.push(folder.into());
	}
	let state = &found.state;
	let mut pieces: Vec<PieceId> = Vec::new();
	let of_row = |number: u32| {
		let rows = found.plan.iter().flat_map(|look| &look.rows);
		rows.filter(move |it| it.row.number == number)
			.flat_map(|it| it.open.iter().copied())
	};
	match &control.selected {
		Some(Key::Piece(id) | Key::Flag(id)) => pieces.push(*id),
		Some(Key::PlanRow(number)) => pieces.extend(of_row(*number)),
		Some(Key::Question(name)) => {
			let its = state.questions.iter();
			let its = its.filter(|it| it.decision.id == *name);
			pieces.extend(its.flat_map(|it| &it.holds));
		}
		Some(Key::Event(id)) => {
			let its = found.events.iter().find(|it| it.id == *id);
			pieces.extend(its.and_then(|it| it.piece));
		}
		_ => {}
	}
	pieces.extend(control.piece_here());
	pieces.extend(control.plan_row_here().into_iter().flat_map(of_row));
	let looks = || state.open.iter().chain(&state.finished);
	folders.extend(pieces.iter().filter_map(|id| {
		let look = looks().find(|look| look.piece.id == *id)?;
		look.standing.worktree.clone()
	}));
	folders
}
