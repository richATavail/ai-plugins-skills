//! What the person has the board show: the work of all chats, that of one, or
//! the ledger's items of another topic. It changes the view alone; nothing is
//! moved, and no chat hears of it.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::{
	control::Control,
	found::{Found, Working},
	looks::Tag,
	paint::{Band, Key, Panel, Row, part},
	screens::{bare, muted, panel, without_piece},
};
use crate::{
	job::Job,
	piece::{PieceId, Subject},
	plan::{Look, Standing},
	state::{Scope, State},
	text::{Moment, clip, counted, line},
};

/// How long a chat's name is shown at most beside what it coordinates.
const SHORT: usize = 20;

/// What the board shows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) enum Pick {
	/// The work of every chat, with what the ledger has in their topics.
	#[default]
	All,
	/// That of one chat, by its ID.
	Chat(String),
	/// The work of every chat, with what the ledger has in this topic; `None`
	/// for what is in no topic.
	Topic(Option<String>),
	/// The same with every topic.
	EveryTopic,
}

/// How much of other chats' work is left out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Hidden {
	/// Their pieces.
	pieces: usize,
	/// Their waves.
	waves: usize,
	/// The begun rows of their plan that have no piece.
	rows: usize,
	/// Their agents.
	agents: usize,
	/// Their workers from outside a chat.
	workers: usize,
	/// Their jobs.
	jobs: usize,
	/// What is due or comes due of theirs.
	follow_ups: usize,
	/// Whether any of them coordinates work.
	is_at_work: bool,
}

impl Hidden {
	/// It in words.
	pub(crate) fn words(self) -> String {
		let all = [
			(self.pieces, "piece"),
			(self.waves, "wave"),
			(self.rows, "plan row"),
			(self.agents, "agent"),
			(self.workers, "worker"),
			(self.jobs, "job"),
			(self.follow_ups, "follow-up"),
		];
		let all: Vec<String> = all
			.iter()
			.filter(|(count, _)| *count > 0)
			.map(|(count, noun)| counted(*count, noun))
			.collect();
		if all.is_empty() && self.is_at_work {
			"What other chats have is hidden".to_owned()
		} else if all.is_empty() {
			"Other chats have no work under way".to_owned()
		} else {
			format!("Hidden of other chats: {}", all.join(", "))
		}
	}
}

/// The chat whose work is shown alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Alone {
	/// What it is called.
	pub(crate) name: String,
	/// What is left out.
	pub(crate) hidden: Hidden,
	/// The jobs that are, by their numbers: those shown may wait for them.
	jobs: HashSet<i64>,
}

impl Alone {
	/// Whether a job is of another chat.
	pub(crate) fn hides(&self, job: &Job) -> bool {
		self.jobs.contains(&job.id)
	}
}

/// A chat's name beside what it coordinates; of one without a name, when it
/// began.
pub(crate) fn brief(name: &str) -> String {
	clip(name.strip_prefix("Session of ").unwrap_or(name), SHORT)
}

/// The chats that coordinate work, by ID and name, where there are several:
/// with one there is nothing to tell apart.
pub(crate) fn names(sessions: &[Working]) -> HashMap<String, String> {
	let all = sessions.iter().filter(|it| it.has_work);
	let all: HashMap<String, String> = all
		.map(|it| (it.session.id.clone(), it.session.called()))
		.collect();
	if all.len() > 1 { all } else { HashMap::new() }
}

/// What there is of the work of one chat alone. `sessions` are its ID and those
/// of the chats whose work it took over, `until` when they gave it, and `plan` is
/// its own. All open work is written to who took it over, so what is still
/// another's was begun since; only what was asked goes by who asked it.
pub(crate) fn alone(
	found: &Found,
	(chat, sessions, until): (&str, Vec<String>, Vec<(String, Moment)>),
	plan: Option<Look>,
) -> Found {
	let mut new = found.clone();
	let is_its = |session: &String| session == chat;
	let mut hidden = Hidden {
		is_at_work: found
			.sessions
			.iter()
			.any(|it| it.has_work && it.session.id != chat),
		..Hidden::default()
	};
	let state = &mut new.state;
	let all = state.open.iter().chain(&state.finished);
	let retired = found.retired.iter();
	let own: HashSet<PieceId> = all
		.map(|look| &look.piece)
		.chain(retired)
		.filter(|piece| is_its(&piece.session))
		.map(|piece| piece.id)
		.collect();
	let of = |id: &Option<PieceId>| id.is_none_or(|id| own.contains(&id));

	state.open.retain(|look| {
		let is_own = own.contains(&look.piece.id);
		hidden.pieces += usize::from(!is_own);
		is_own
	});
	state.finished.retain(|look| {
		let is_own = own.contains(&look.piece.id);
		let is_shown = look.piece.retired_at.is_none();
		hidden.pieces += usize::from(!is_own && is_shown);
		is_own
	});
	// A wave may have pieces of several chats.
	let mut waves: HashSet<String> = state
		.open
		.iter()
		.chain(&state.finished)
		.filter_map(|look| look.piece.wave.clone())
		.collect();
	state.waves.retain(|look| {
		let is_own =
			is_its(&look.wave.session) || waves.contains(&look.wave.name);
		let is_shown = look.wave.retired_at.is_none();
		hidden.waves += usize::from(!is_own && is_shown);
		is_own
	});
	waves.extend(state.waves.iter().map(|look| look.wave.name.clone()));

	let count = state.agents.len();
	// One that was started before the work was given goes with its piece.
	let has = |session: &String, piece: &Option<PieceId>| {
		piece.map_or_else(|| is_its(session), |id| own.contains(&id))
	};
	state.agents.retain(|it| has(&it.session, &it.piece));
	hidden.agents = count - state.agents.len();
	let count = state.workers.len();
	state.workers.retain(|it| is_its(&it.worker.session));
	hidden.workers = count - state.workers.len();
	state.unfinished.retain(|it| has(&it.session, &it.piece));
	state.now_on.retain(|it| is_its(&it.session));
	let count = state.due.len() + state.later.len();
	state.due.retain(|it| is_its(&it.session));
	state.later.retain(|it| is_its(&it.session));
	hidden.follow_ups = count - state.due.len() - state.later.len();
	state.flags.retain(|it| own.contains(&it.piece));
	state.owed.retain(|it| of(&it.piece));
	state.left.retain(|(id, _)| own.contains(id));
	for question in &mut state.questions {
		question.holds.retain(|id| own.contains(id));
	}
	let is_others = |job: &&Job| {
		job.project == state.project
			&& match &job.subject {
				Some(Subject::Piece(id)) => !own.contains(id),
				Some(Subject::Wave(name)) => !waves.contains(name),
				None => false,
			}
	};
	let jobs: HashSet<i64> = state
		.jobs
		.iter()
		.filter(is_others)
		.map(|it| it.id)
		.collect();
	hidden.jobs = jobs.len();
	state.scope = Scope {
		topics: Some(state.topics.get(chat).cloned().into_iter().collect()),
		has_tickets: state.scope.has_tickets,
		is_one_chat: true,
		until,
		sessions,
	};
	let is_same = |look: &Look| {
		plan.as_ref().is_some_and(|it| it.plan.id == look.plan.id)
	};
	if state.plan.as_ref().is_some_and(|look| !is_same(look)) {
		hidden.rows = [Standing::InProgress, Standing::Built]
			.iter()
			.map(|is| without_piece(state, is).len())
			.sum();
	}
	state.plan = plan;

	new.sessions.retain(|it| it.session.id == chat);
	let name = new.sessions.first().map(|it| it.session.called());
	new.names.clear();
	new.alone = Some(Alone {
		name: name.unwrap_or_else(|| "a chat that is gone".into()),
		hidden,
		jobs,
	});
	new
}

/// How much the ledger has open in each topic, by its name.
fn topics(state: &State) -> BTreeMap<Option<&String>, usize> {
	let mut counts = BTreeMap::new();
	let questions = state.questions.iter();
	let questions = questions.map(|it| it.decision.topic.as_ref());
	let tickets = state.tickets.iter().map(|it| it.topic.as_ref());
	for topic in questions.chain(tickets) {
		*counts.entry(topic).or_default() += 1;
	}
	counts
}

/// The list to pick from.
pub(crate) fn all(found: &Found, control: &Control) -> Vec<Band> {
	let state = &found.state;
	let row = |pick: Pick, name: String, about: String| {
		let mark = if pick == control.shown { "● " } else { "  " };
		let left = vec![muted(mark), part(name, &[Tag::Heading])];
		Row::of(&Key::Pick(pick), left, vec![muted(about)])
	};
	let mut chats = vec![row(
		Pick::All,
		"All chats".into(),
		"the ledger in their topics".into(),
	)];
	for working in found.sessions.iter().filter(|it| it.has_work) {
		let session = &working.session;
		let mut about: Vec<String> = Vec::new();
		about.extend(state.topics.get(&session.id).map(|it| line(it)));
		about.push(counted(working.open, "open piece"));
		if session.is_gone(state.now) {
			about.push("gone".into());
		}
		let pick = Pick::Chat(session.id.clone());
		chats.push(row(pick, session.called(), about.join(" · ")));
	}
	let mut bands = vec![Band::Boxes(vec![panel(
		"What the board shows",
		Tag::Heading,
		"Enter shows it · Esc on the board goes back to all",
		chats,
	)])];
	let topics = topics(state);
	if !topics.is_empty() {
		let mut rows: Vec<Row> = topics
			.into_iter()
			.map(|(topic, count)| {
				let name = topic_words(topic.map(String::as_str));
				let pick = Pick::Topic(topic.cloned());
				row(pick, name, format!("{count} open"))
			})
			.collect();
		let count = state.questions.len() + state.tickets.len();
		let every = format!("{count} open");
		rows.push(row(Pick::EveryTopic, "Every topic".into(), every));
		bands.push(Band::Boxes(vec![Panel {
			grows: true,
			..panel(
				"The ledger of another topic, beside the work of all chats",
				Tag::Heading,
				"",
				rows,
			)
		}]));
	}
	bands
}

/// A topic by its name.
pub(crate) fn topic_words(topic: Option<&str>) -> String {
	topic.map_or_else(
		|| "no topic".to_owned(),
		|topic| format!("topic {}", line(topic)),
	)
}

/// What is said above the board where the work of one chat is shown alone.
pub(crate) fn left_out(found: &Found) -> Option<Row> {
	let words = found.alone.as_ref()?.hidden.words();
	Some(Row::plain(vec![
		muted(format!("  {words} · ")),
		bare("Esc shows all"),
	]))
}
