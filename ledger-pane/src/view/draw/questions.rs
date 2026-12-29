//! Drawing the person's questions for the agent.

use super::{Details, Pieces, item_row, lines_of, piece};
use crate::{
	item::{Contents, GONE, ItemKind, Question, Speaker},
	text::{age, day_label, plain, plain_line},
	view::{
		looks::Tag,
		state::{
			State,
			questions::{is_late, since},
		},
	},
};

/// How a question stands, in a word or two, with its sign and its tag: a sign
/// and a color say the same.
fn standing(question: &Question) -> (&'static str, &'static str, Tag) {
	let is_last_agents = question
		.said
		.last()
		.is_some_and(|last| last.who == Speaker::Agent);
	if question.closed_at.is_some() {
		("✓", "closed", Tag::Done)
	} else if question.waits && question.is_urgent {
		("!", "urgent", Tag::Error)
	} else if question.waits {
		("?", "waits", Tag::Ticket)
	} else if question.asks_again() {
		("?", "asks you", Tag::Decision)
	} else if question.bead.is_some() && !is_last_agents {
		("✓", "a bead", Tag::Answered)
	} else {
		("✓", "answered", Tag::Answered)
	}
}

/// How the bead of a question stands, by what the ledger last heard of it;
/// empty where it has none of it.
fn bead_status(bead: &str, contents: Option<&Contents>) -> String {
	let mut items = contents.into_iter().flat_map(|all| &all.items);
	let found = items.find(|it| it.is_bead() && it.id == bead);
	match found.map(|it| &it.kind) {
		Some(ItemKind::Ticket { status, .. }) if status != GONE => {
			plain_line(status)
		}
		_ => String::new(),
	}
}

/// What a question became, with how its bead stands: `ps-c1x, open`, and
/// `plan P-2 D`.
fn became(question: &Question, contents: Option<&Contents>) -> Vec<String> {
	let bead = question.bead.as_ref().map(|bead| {
		let status = bead_status(bead, contents);
		let bead = plain_line(bead);
		if status.is_empty() {
			bead
		} else {
			format!("{bead}, {status}")
		}
	});
	let row = question.plan_row.as_ref();
	let row = row.map(|row| format!("plan {}", plain_line(row)));
	bead.into_iter().chain(row).collect()
}

/// A question's row, on as many lines as its words take.
pub(super) fn row(
	question: &Question,
	contents: Option<&Contents>,
	room: usize,
) -> Vec<Pieces> {
	let (sign, state, tag) = standing(question);
	let seconds = crate::text::seconds_since(since(question));
	let mut note = Vec::new();
	if question.is_new && question.closed_at.is_none() {
		note.push(piece("new · ", Some(Tag::Heading)));
	}
	let is_late = is_late(question, seconds);
	let mut said = vec![state.to_owned()];
	said.extend(became(question, contents));
	if question.closed_at.is_none() {
		said.extend(seconds.map(age));
	}
	let mark = if is_late { Tag::Error } else { tag };
	note.push(piece(said.join(" · "), Some(mark)));
	let title = plain_line(first(question));
	item_row((sign, tag), &question.id, &title, note, room)
}

/// The question itself, as the person first wrote it.
fn first(question: &Question) -> &str {
	question.said.first().map_or("", |one| &one.words)
}

/// How many of the first lines of [`details`] the row of a question gives
/// already.
pub(super) fn known(question: &Question, room: usize) -> usize {
	let title = plain(first(question));
	if title.contains('\n') {
		2
	} else {
		3 + lines_of(&title, None, room).len()
	}
}

/// The key that answers back, as it is named beneath an answer and below.
pub(super) const REPLY: &str = "r reply";

/// All that was said on a question, and what became of it.
pub(super) fn details(
	question: &Question,
	state: &State,
	room: usize,
) -> Details {
	let (_, stands, tag) = standing(question);
	let mut lines = vec![vec![
		piece(plain_line(&question.id), Some(tag)),
		piece(format!("  {stands}"), Some(Tag::Muted)),
	]];
	lines.push(Vec::new());
	lines.extend(lines_of(&plain(first(question)), None, room));
	lines.push(Vec::new());
	let mut newest = None;
	for one in question.said.iter().skip(1) {
		newest = Some(lines.len());
		let who = match (one.who, one.is_asking) {
			(Speaker::Person, _) => "You",
			(Speaker::Agent, true) => "The agent asks",
			(Speaker::Agent, false) => "The agent",
		};
		// All in one color, by which one sees where each message begins.
		let head = format!("{who}, {}:", day_label(&one.at));
		lines.extend(lines_of(&head, Some(Tag::Answered), room));
		lines.extend(lines_of(&plain(&one.words), None, room));
		lines.push(Vec::new());
	}
	// Where one has just read an answer, it is said how to answer back.
	let last = question.said.last();
	let reply = last.filter(|it| it.who == Speaker::Agent).map(|_| {
		lines.push(vec![piece(REPLY, Some(Tag::Heading))]);
		lines.push(Vec::new());
		lines.len() - 2
	});
	let muted = |text: &str| lines_of(text, Some(Tag::Muted), room);
	let topic = question.topic.as_deref();
	if question.waits {
		let gets = if question.is_held {
			"You are editing your last message: it goes out after that.".into()
		} else {
			state.who_gets(topic, question.is_urgent)
		};
		lines.extend(muted(&gets));
		let seconds = crate::text::seconds_since(since(question));
		if is_late(question, seconds) {
			let words = format!(
				"It has waited for {}.",
				seconds.map(age).unwrap_or_default()
			);
			lines.extend(lines_of(&words, Some(Tag::Error), room));
		}
	}
	let became = became(question, state.contents());
	if !became.is_empty() {
		lines.extend(muted(&format!("Became {}", became.join(" · "))));
	}
	lines.extend(muted(&format!(
		"Put down in {}, {}",
		state.topic_words(topic),
		day_label(&question.created_at)
	)));
	Details {
		lines,
		newest,
		reply,
		..Details::default()
	}
}
