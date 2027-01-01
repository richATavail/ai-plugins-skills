//! Drawing the view. It only shows what the state holds, and says where on
//! the screen it put what, for the mouse and the next key to go by.

use std::{mem, sync::Arc};

use ratatui::{
	Frame,
	crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
	layout::{Position, Rect},
	style::Style,
	text::{Line, Span},
	widgets::Clear,
};

use super::{
	ask::Told,
	field::{Field, Laid},
	looks::{Layout, Looks, Mistake, Tag},
	state::{
		Count, End, Held, Mode, NUMBERED, Place, Row, Seen, State, Tab,
		Writing, count_of, is_held, project_name, reply_number,
	},
	wrap::{cut, width, wrap, wrap_at},
};
use crate::{
	item::{Batch, Contents, GONE, Item, ItemKind},
	links::{self, Files, Goal, has_any, labels},
	text::{day_label, plain, plain_line},
};

mod questions;

/// From how many columns on the details are beside the list.
const SIDE_FROM: u16 = 100;

/// How many lines of a tracker's text are shown.
const TOLD_MOST: usize = 1000;

/// The smallest screen there is anything to be shown on.
const SMALLEST: (u16, u16) = (20, 6);

/// Where things were put on the screen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Places {
	/// What the state goes by.
	pub(crate) seen: Seen,
	/// Where the trail at the top names each tier, from every project down.
	pub(crate) trail: Vec<Rect>,
	/// Where it names each tab.
	pub(crate) tabs: Vec<(Rect, Tab)>,
	/// Where the line at the bottom names each key, with the words and the key.
	pub(crate) keys: Vec<(Rect, &'static str, KeyEvent)>,
	/// Where the list is.
	pub(crate) list: Rect,
	/// The row on each line of the list, by its place among the rows.
	pub(crate) rows: Vec<Option<usize>>,
	/// Where the details are, when they are beside the list.
	pub(crate) detail: Option<Rect>,
	/// Where a decision's options are, line by line, each with its place among
	/// them; the one after the last is for a reply.
	pub(crate) options: Vec<(Rect, usize)>,
	/// The decision they are of: its ID, its title and all its options.
	pub(crate) asked: Option<(String, String, Vec<String>)>,
	/// Where a click copies one message of a thread, by its place among them.
	pub(crate) copies: Vec<(Rect, usize)>,
	/// Where a line is drawn before the details beneath a row.
	pub(crate) guide: Option<Rect>,
	/// Where links are, and the signs that copy them. One that goes on over a
	/// line's end has several places.
	pub(crate) links: Vec<LinkAt>,
}

/// Where a link is on the screen, or the sign behind it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinkAt {
	/// The place.
	pub(crate) at: Rect,
	/// Where it leads. All places of one link share it.
	pub(crate) goal: Arc<Goal>,
	/// Whether this is the sign, which copies.
	pub(crate) is_sign: bool,
}

impl Places {
	/// Notes which decision the options are of, when there are any.
	fn note_asked(&mut self, item: &Item) {
		if let ItemKind::Decision { options, .. } = &item.kind
			&& !self.options.is_empty()
		{
			self.asked =
				Some((item.id.clone(), item.title.clone(), options.clone()));
		}
	}
}

/// The lines that tell all of an item.
#[derive(Default)]
struct Details {
	/// The lines.
	lines: Vec<Pieces>,
	/// Which of them the first line of the options is.
	first: usize,
	/// The option that each line from there on is of.
	options: Vec<usize>,
	/// The line that the newest of what was said on a question begins at.
	newest: Option<usize>,
	/// What is named among them for a click.
	named: Vec<Named>,
}

/// What a click on words among the details does.
#[derive(Clone, Copy)]
enum Click {
	/// It presses this key.
	Key(KeyEvent),
	/// It copies one message of the thread, by its place among them.
	Copy(usize),
}

/// Words among the details that take a click.
struct Named {
	/// Which line they are on.
	line: usize,
	/// How many columns are before them.
	column: usize,
	/// The words.
	words: &'static str,
	/// What a click on them does.
	click: Click,
}

impl Details {
	/// The option that a line is of.
	fn option_at(&self, line: usize) -> Option<usize> {
		self.options.get(line.checked_sub(self.first)?).copied()
	}
}

/// A line being put together, of texts each with its marks.
type Pieces = Vec<Piece>;

/// A part of a line.
#[derive(Debug, Clone, Default)]
struct Piece {
	/// Its text.
	text: String,
	/// Its marks.
	marks: Vec<Tag>,
	/// Where it leads as a link, and whether it is the sign behind one.
	link: Option<(Arc<Goal>, bool)>,
}

/// A piece with one mark, or none.
fn piece(text: impl Into<String>, mark: Option<Tag>) -> Piece {
	Piece {
		text: text.into(),
		marks: mark.into_iter().collect(),
		link: None,
	}
}

/// How many columns pieces take.
fn pieces_width(pieces: &Pieces) -> usize {
	pieces.iter().map(|one| width(&one.text)).sum()
}

/// A part of the screen, drawn on line by line.
struct Part<'a, 'f> {
	/// What is drawn on.
	frame: &'a mut Frame<'f>,
	/// The looks in force.
	looks: &'a Looks,
	/// Which area it is.
	area: Tag,
	/// Where it is.
	at: Rect,
	/// The links that were drawn on it.
	links: Vec<LinkAt>,
}

impl Part<'_, '_> {
	/// Fills the part with its area's look.
	fn clear(&mut self) {
		let style = self.looks.style(self.area, &[]);
		self.frame.buffer_mut().set_style(self.at, style);
	}

	/// Draws one line, `marks` lying over all of it to its end.
	fn line(&mut self, y: usize, pieces: &Pieces, marks: &[Tag]) {
		let Some(at) = self.row(y) else {
			return;
		};
		let ground = self.looks.style(self.area, marks);
		let spans: Vec<Span<'_>> = pieces
			.iter()
			.map(|one| {
				let own = one.marks.iter().chain(marks);
				let all: Vec<Tag> = own.copied().collect();
				Span::styled(&*one.text, self.looks.style(self.area, &all))
			})
			.collect();
		let mut from = at.x;
		for one in pieces {
			let wide = u16::try_from(width(&one.text)).unwrap_or(u16::MAX);
			if let Some((goal, is_sign)) = &one.link {
				let place = Rect {
					x: from,
					width: wide,
					..at
				};
				self.links.push(LinkAt {
					at: place.intersection(at),
					goal: Arc::clone(goal),
					is_sign: *is_sign,
				});
			}
			from = from.saturating_add(wide);
		}
		self.frame.buffer_mut().set_style(at, ground);
		self.frame
			.render_widget(Line::from(spans).style(Style::new()), at);
	}

	/// Where the text of a line is, after an `indent`.
	fn text_at(&self, y: usize, indent: u16, text: &Pieces) -> Option<Rect> {
		let row = self.row(y)?;
		let wide = u16::try_from(pieces_width(text)).unwrap_or(u16::MAX);
		let at = Rect {
			x: row.x.saturating_add(indent),
			width: wide,
			..row
		};
		Some(at.intersection(row))
	}

	/// Where a line of the part is; `None` past its end.
	fn row(&self, y: usize) -> Option<Rect> {
		let y = u16::try_from(y).ok().filter(|y| *y < self.at.height)?;
		Some(Rect {
			y: self.at.y + y,
			height: 1,
			..self.at
		})
	}
}

/// How many threads a row of the list has: `3 threads`.
fn threads(count: usize) -> String {
	format!("{count} thread{}", if count == 1 { "" } else { "s" })
}

/// How much is outstanding, in the signs of the list: `3 ?  1 ●`.
fn counted(count: Count) -> String {
	format!("{} ?  {} ●", count.decisions, count.tickets)
}

/// The tabs with how much is open on each, for as much room as there is beside
/// the path: in words, by their first letters (Threads by two, as Tickets has
/// the T), or only the one that is picked.
/// The last says besides how many answers are new.
/// Each takes as much room picked or not, so that none moves under the mouse.
fn tabs(state: &State, path: usize, room: usize) -> Vec<(Tab, String)> {
	let count = state.waiting();
	let all = |letters: usize| -> Vec<(Tab, String)> {
		let one = |tab: Tab| {
			let letters = match tab {
				Tab::Questions => letters.max(2),
				_ => letters,
			};
			let name = tab.name().get(..letters).unwrap_or(tab.name());
			let new = match count.answers {
				answers @ 1.. if tab == Tab::Questions => {
					format!(", {answers} new")
				}
				_ => String::new(),
			};
			let text = format!("{name} {}{new}", tab.of(count));
			let is_picked = tab == state.tab;
			let (from, to) = if is_picked { ("[", "]") } else { (" ", " ") };
			(tab, format!("{from}{text}{to}"))
		};
		let mut tabs = Tab::ALL.map(one).to_vec();
		if letters > 1 {
			for (_, text) in tabs.iter_mut().skip(1) {
				text.insert(0, ' ');
			}
		}
		tabs
	};
	let wide = |tabs: &[(Tab, String)]| -> usize {
		tabs.iter().map(|(_, text)| width(text)).sum()
	};
	let words = all(usize::MAX);
	if path + wide(&words) + 3 <= room {
		return words;
	}
	let mut letters = all(1);
	if wide(&letters) + 12 > room {
		letters.retain(|(tab, _)| *tab == state.tab);
	}
	letters
}

/// How many answers are held in a row's place, and how many decisions are left
/// there: `3 held, 2 left`. Empty when none is held.
fn held_in(held: usize, left: usize) -> String {
	match held {
		0 => String::new(),
		_ => format!("{held} held, {left} left"),
	}
}

/// The line that says that answers are held, at every tier while they are.
fn batch_line(batch: Batch) -> Option<String> {
	batch.is_on.then(|| match batch.held {
		0 => "Batch on: what you answer is held until you press b".to_owned(),
		1 => "Batch on: 1 answer held · b sends it".to_owned(),
		held => format!("Batch on: {held} answers held · b sends them"),
	})
}

/// Text at the left and small print at the right of one line, or on two where
/// one has no room.
fn with_note(mut left: Pieces, note: Pieces, room: usize) -> Vec<Pieces> {
	let (taken, wide) = (pieces_width(&left), pieces_width(&note));
	if wide == 0 {
		return vec![left];
	}
	let gap = |taken: usize| {
		piece(" ".repeat(room.saturating_sub(1 + wide + taken)), None)
	};
	if taken + 2 + wide < room {
		left.push(gap(taken));
		left.extend(note);
		return vec![left];
	}
	let mut below = vec![gap(0)];
	below.extend(note);
	vec![left, below]
}

/// What is said of an item at the right of its row.
fn item_note(item: &Item, room: usize) -> Pieces {
	let room = room.saturating_sub(4).min(40);
	let said = match &item.kind {
		ItemKind::Decision {
			settlement: Some(settled),
			..
		} => {
			let words = settled.words.as_deref().map(titled);
			let words = words.filter(|words| !words.is_empty());
			let word = settled.outcome.as_str().to_owned();
			(words.unwrap_or(word), Tag::Done)
		}
		ItemKind::Decision {
			held: Some(held), ..
		} => {
			let words = titled(held.said.text());
			if held.stands {
				(format!("→ {words}"), Tag::Answered)
			} else {
				(format!("not sent: {words}"), Tag::Error)
			}
		}
		ItemKind::Decision {
			answer: Some(answer),
			..
		} => {
			let words = titled(answer.said.text());
			(format!("answered: {words}"), Tag::Answered)
		}
		ItemKind::Decision { .. } => return Vec::new(),
		ItemKind::Ticket { .. } => (ticket_status(item), Tag::Muted),
	};
	if said.0.is_empty() {
		return Vec::new();
	}
	vec![piece(cut(&said.0, room), Some(said.1))]
}

/// A ticket's status in its tracker's own word, with the day it was heard.
/// Empty when none was, and for a bead that is simply open.
fn ticket_status(item: &Item) -> String {
	let ItemKind::Ticket {
		status,
		reported_at,
		..
	} = &item.kind
	else {
		return String::new();
	};
	if status.is_empty() || (item.is_bead() && status == "open") {
		return String::new();
	}
	format!("{}, {}", plain_line(status), day_label(reported_at))
}

/// An item's mark and its tag: a sign and a color say the same.
fn item_mark(item: &Item) -> (&'static str, Tag) {
	match (&item.kind, item.is_outstanding()) {
		(_, false) => ("✓", Tag::Done),
		(ItemKind::Decision { .. }, true) if is_held(item) => {
			("✎", Tag::Answered)
		}
		(ItemKind::Decision { .. }, true) => ("?", Tag::Decision),
		(ItemKind::Ticket { .. }, true) => ("●", Tag::Ticket),
	}
}

/// An item's row, on as many lines as its title takes.
fn item_lines(item: &Item, room: usize) -> Vec<Pieces> {
	let title = titled(&item.title);
	let note = item_note(item, room);
	item_row(item_mark(item), &item.name(), &title, note, room)
}

/// A row of a mark, a name, a title and a note at the right, on as many lines
/// as the title takes.
fn item_row(
	(sign, tag): (&str, Tag),
	name: &str,
	title: &str,
	note: Pieces,
	room: usize,
) -> Vec<Pieces> {
	let name = format!("   {sign} {}", plain_line(name));
	let title_mark = (tag == Tag::Done).then_some(Tag::Done);
	let beside = width(&name) + 2;
	let mut lines: Vec<Pieces> = Vec::new();
	let indent = if beside <= room / 2 { beside } else { 5 };
	let mut texts = wrap(title, room.saturating_sub(indent + 1)).into_iter();
	let mut first = vec![piece(cut(&name, room), Some(tag))];
	if indent == beside {
		first.push(piece("  ", None));
		first.push(piece(texts.next().unwrap_or_default(), title_mark));
	}
	lines.push(first);
	lines.extend(texts.map(|text| {
		vec![piece(" ".repeat(indent), None), piece(text, title_mark)]
	}));
	let last = lines.pop().unwrap_or_default();
	lines.extend(with_note(last, note, room));
	lines
}

/// A row of the list, on as many lines as it takes.
fn row_lines(
	row: &Row,
	is_shared: bool,
	state: &State,
	room: usize,
) -> Vec<Pieces> {
	let counted = |count: Count| {
		if state.tab == Tab::Questions {
			threads(count.questions)
		} else {
			counted(count)
		}
	};
	let named = |name: String, mark, indent: usize| -> Vec<Pieces> {
		let texts = wrap(&name, room.saturating_sub(indent + 1));
		let indent = " ".repeat(indent);
		let line = |text| vec![piece(&*indent, None), piece(text, Some(mark))];
		texts.into_iter().map(line).collect()
	};
	let (mut lines, note, held) = match row {
		Row::Item(item) => return item_lines(item, room),
		Row::Question(question) => {
			return questions::row(question, state.contents(), room);
		}
		Row::Project(one) => {
			let name = if is_shared {
				&one.root
			} else {
				project_name(&one.root)
			};
			let count = count_of(one);
			let held = held_in(one.held as usize, one.left as usize);
			(
				named(plain_line(name), Tag::Heading, 1),
				counted(count),
				held,
			)
		}
		Row::Topic {
			name,
			is_archived,
			count,
			..
		} => {
			let away = if *is_archived { " (archived)" } else { "" };
			let name = format!("{}{away}", plain_line(name));
			let held = held_in(count.held, count.left);
			(named(name, Tag::Heading, 1), counted(*count), held)
		}
		Row::Session { id, name, count } => {
			let name = format!("{id}  {}", plain_line(name));
			let held = held_in(count.held, count.left);
			(named(name, Tag::Muted, 2), String::new(), held)
		}
	};
	let last = lines.pop().unwrap_or_default();
	let gap = if note.is_empty() || held.is_empty() {
		""
	} else {
		"   "
	};
	let note = vec![
		piece(held + gap, Some(Tag::Answered)),
		piece(note, Some(Tag::Muted)),
	];
	lines.extend(with_note(last, note, room));
	lines
}

/// Text in as many lines as it takes, all with one mark.
fn lines_of(text: &str, mark: Option<Tag>, room: usize) -> Vec<Pieces> {
	let texts = wrap(text, room);
	texts
		.into_iter()
		.map(|text| vec![piece(text, mark)])
		.collect()
}

/// Text in as many lines as it takes, all with one mark, and its links with
/// theirs.
fn linked(
	text: &str,
	mark: Option<Tag>,
	room: usize,
	files: &Files,
) -> Vec<Pieces> {
	let (text, links) = links::laid(text, files);
	let lines = wrap_at(&text, room).into_iter();
	lines
		.map(|line| {
			let mut pieces = Pieces::new();
			let mut from = line.start;
			for link in &links {
				let (start, end) =
					(link.range.start.max(from), link.range.end.min(line.end));
				if start >= end {
					continue;
				}
				if from < start {
					pieces.push(piece(&text[from..start], mark));
				}
				let mut own = piece(&text[start..end], mark);
				own.marks.push(if link.is_sign {
					Tag::Muted
				} else {
					Tag::Link
				});
				own.link = Some((Arc::clone(&link.goal), link.is_sign));
				pieces.push(own);
				from = end;
			}
			if from < line.end || pieces.is_empty() {
				pieces.push(piece(&text[from..line.end], mark));
			}
			pieces
		})
		.collect()
}

/// A title as a row of the list has it: on one line, and its links by their
/// words, since a click there selects.
fn titled(text: &str) -> String {
	labels(&plain_line(text))
}

/// A decision's options, each at the digit that answers with it, and each line
/// with the place of its option among them.
fn option_lines(
	options: &[String],
	room: usize,
	files: &Files,
) -> Vec<(Pieces, usize)> {
	let mut lines = Vec::new();
	let more = (String::from("Something else…"), Some(reply_number(options)));
	let numbered = options.iter().enumerate().map(|(at, option)| {
		(plain_line(option), Some(at + 1).filter(|n| *n <= NUMBERED))
	});
	for (at, (text, number)) in numbered.chain([more]).enumerate() {
		let digit = number.map_or_else(|| "·".to_owned(), |n| n.to_string());
		let mut lead = piece(format!(" {digit}  "), Some(Tag::Heading));
		for mut line in linked(&text, None, room.saturating_sub(4), files) {
			line.insert(0, lead);
			lines.push((line, at));
			lead = piece("    ", None);
		}
	}
	lines
}

/// What a tracker said of a ticket, or why it did not.
fn told_lines(
	tracker: &str,
	told: &Told,
	room: usize,
	files: &Files,
) -> Vec<Pieces> {
	let tracker = plain_line(tracker);
	match told {
		Told::Asking => {
			lines_of(&format!("Asking {tracker}…"), Some(Tag::Muted), room)
		}
		Told::Failed(why) => {
			lines_of(&format!("{tracker}: {why}"), Some(Tag::Error), room)
		}
		Told::Text(printed) => {
			let mut lines = linked(&printed.text, None, room, files);
			let is_long = lines.len() > TOLD_MOST;
			lines.truncate(TOLD_MOST);
			if is_long || printed.is_cut {
				let cut = "… cut here; the tracker has the rest";
				lines.extend(lines_of(cut, Some(Tag::Muted), room));
			}
			lines
		}
	}
}

/// Everything the ledger holds of an item, and what its tracker said of it, to
/// be read beside the list.
fn detail_lines(
	item: &Item,
	contents: &Contents,
	(told, is_left): (Option<&Told>, bool),
	files: &Files,
	room: usize,
) -> Details {
	let (_, tag) = item_mark(item);
	let (mut first, mut chosen) = (0, Vec::new());
	let mut lines =
		vec![vec![piece(cut(&plain_line(&item.name()), room), Some(tag))]];
	let standing = match &item.kind {
		ItemKind::Decision {
			settlement: Some(settled),
			..
		} => settled.outcome.as_str(),
		_ if item.is_outstanding() => "open",
		_ => "done",
	};
	lines[0].push(piece(format!("  {standing}"), Some(Tag::Muted)));
	lines.push(Vec::new());
	lines.extend(linked(&plain(&item.title), None, room, files));
	lines.push(Vec::new());
	let muted = |text: &str| lines_of(text, Some(Tag::Muted), room);
	let who = if item.raiser.is_claude() {
		"Claude"
	} else {
		"another agent"
	};
	match &item.kind {
		ItemKind::Decision {
			options,
			settlement,
			answer,
			held,
			edited_at,
			promoted_to,
		} => {
			if let Some(settled) = settlement {
				if let Some(words) = &settled.words {
					lines.extend(linked(&plain(words), None, room, files));
					lines.push(Vec::new());
				}
			} else {
				first = lines.len();
				for (line, at) in option_lines(options, room, files) {
					lines.push(line);
					chosen.push(at);
				}
				lines.push(Vec::new());
			}
			if let Some(held) = held {
				let (head, mark) = if held.stands {
					("Your answer, held and not sent yet:", Tag::Answered)
				} else {
					(
						"Not sent, as the question was changed or answered \
						 since. You had answered:",
						Tag::Error,
					)
				};
				lines.extend(lines_of(head, Some(mark), room));
				let words = plain(held.said.text());
				lines.extend(linked(&words, None, room, files));
				lines.push(Vec::new());
			}
			if let Some(answer) = answer {
				let day = day_label(&answer.at);
				let head = format!(
					"You answered, {day}, and {who} has yet to settle it:"
				);
				lines.extend(lines_of(&head, Some(Tag::Answered), room));
				let words = plain(answer.said.text());
				lines.extend(linked(&words, None, room, files));
				lines.push(Vec::new());
			}
			if is_left {
				let words = "The Claude chat that asked is not open, as far as \
				             the ledger can tell. An answer waits until it is.";
				lines.extend(lines_of(words, Some(Tag::Error), room));
				lines.push(Vec::new());
			}
			if let Some(at) = edited_at {
				let day = day_label(at);
				lines.extend(muted(&format!("Reworded, {day}")));
			}
			if let Some(bead) = promoted_to {
				let bead = plain_line(bead);
				lines.extend(muted(&format!("Promoted to {bead}")));
			}
		}
		ItemKind::Ticket { status, url, .. } => {
			if item.is_bead() && status == GONE {
				lines.extend(muted("bd did not have it when last asked."));
			} else if !status.is_empty() {
				let said = ticket_status(item);
				let said = if said.is_empty() {
					status.clone()
				} else {
					said
				};
				lines.extend(muted(&format!("Last heard: {}", plain(&said))));
			}
			if let Some(url) = url {
				lines.extend(linked(&plain_line(url), None, room, files));
			}
		}
	}
	let name = contents
		.sessions
		.iter()
		.find(|session| session.id == item.ledger_session)
		.map(|session| format!(" \"{}\"", plain_line(&session.name)));
	lines.extend(muted(&format!(
		"Raised by {who} in {}{}, {}",
		item.ledger_session,
		name.unwrap_or_default(),
		day_label(&item.created_at)
	)));
	if let ItemKind::Ticket { tracker, .. } = &item.kind
		&& let Some(told) = told
	{
		lines.push(Vec::new());
		lines.extend(told_lines(tracker, told, room, files));
	}
	Details {
		lines,
		first,
		options: chosen,
		..Details::default()
	}
}

/// Where the person is, from every project down.
fn trail(state: &State) -> Vec<String> {
	let mut trail = vec!["All".to_owned()];
	trail.extend(state.project().map(|root| plain_line(project_name(root))));
	let contents = state.contents();
	let named = |topic: Option<&String>| {
		let topics = contents.map(|all| &all.topics);
		let found = topics
			.and_then(|all| all.iter().find(|one| Some(&one.id) == topic));
		plain_line(found.map_or("Unsorted", |one| one.name.as_str()))
	};
	match &state.place {
		Place::All | Place::Project(_) => {}
		Place::Topic(_, topic) => trail.push(named(topic.as_ref())),
		Place::Session(_, id) => {
			let session = contents
				.and_then(|all| all.sessions.iter().find(|one| one.id == *id));
			trail.push(named(session.and_then(|one| one.topic.as_ref())));
			let name = session.map_or("", |one| one.name.as_str());
			trail.push(format!("{id} {}", plain_line(name)));
		}
	}
	trail
}

/// Draws the line at the top: where the person is, and the tabs with what waits
/// there. Notes in `places` where each tier and each tab is named.
fn draw_top(part: &mut Part<'_, '_>, state: &State, places: &mut Places) {
	part.clear();
	let room = usize::from(part.at.width);
	let (lead, between) = (" Ledger  ", " › ");
	let mut trail = trail(state);
	if state.is_built_in {
		// What it is a part of has a list of projects itself. The tier keeps
		// its place among them.
		trail.remove(0);
		places.trail.push(Rect::default());
	}
	let path = format!("{lead}{}", trail.join(between));
	let tabs = tabs(state, width(&path), room);
	let wide: usize = tabs.iter().map(|(_, text)| width(text)).sum();
	let left = room.saturating_sub(wide + 2);
	let path = cut(&path, left);
	let mut from = width(lead);
	for name in &trail {
		// What was cut off has no width, but its place among them.
		let to = (from + width(name)).min(width(&path));
		if let (Ok(x), Ok(wide)) =
			(u16::try_from(from), u16::try_from(to.saturating_sub(from)))
		{
			places.trail.push(Rect {
				x: part.at.x + x,
				width: wide,
				..part.at
			});
		}
		from += width(name) + width(between);
	}
	let gap = " ".repeat((left + 1).saturating_sub(width(&path)));
	let mut line = vec![piece(path, None), piece(gap, None)];
	for (tab, text) in tabs {
		let from = u16::try_from(pieces_width(&line)).unwrap_or(u16::MAX);
		let mark = (tab == state.tab).then_some(Tag::Heading);
		let text = piece(text, mark);
		let at = part.text_at(0, from, &vec![text.clone()]);
		places.tabs.extend(at.map(|at| (at, tab)));
		line.push(text);
	}
	part.line(0, &line, &[]);
}

/// The keys to be named for what has the keyboard, the most useful first.
fn keys(state: &State, is_side: bool) -> Vec<&'static str> {
	match &state.mode {
		Mode::Asking(asking, _) if asking.of.is_none() => {
			vec![
				"enter send",
				"tab other topic",
				"alt-enter new line",
				"esc put aside",
			]
		}
		Mode::Asking(asking, _) if asking.before.is_some() => {
			vec!["enter send", "alt-enter new line", "esc leave it as it was"]
		}
		Mode::Writing(..) | Mode::Asking(..) => {
			vec!["enter send", "alt-enter new line", "esc put aside"]
		}
		Mode::Untracking(_) => vec!["y stop tracking it", "any other key not"],
		Mode::TakingBack(..) => vec!["y take back", "any other key not"],
		Mode::Promoting(..) => vec!["y make a bead", "any other key not"],
		Mode::Giving(giving) => {
			let mut keys = vec!["1-9 give"];
			if giving.all.len() > 1 {
				keys.push(if giving.is_all {
					"a only this one"
				} else {
					"a all of that chat"
				});
			}
			keys.push("esc not");
			keys
		}
		Mode::Choosing(_) => vec!["1-9 open", "esc not"],
		Mode::Leaving => {
			vec!["b send", "q keep", "esc stay"]
		}
		Mode::Help => vec!["any key back"],
		Mode::List => {
			let mut keys = Vec::new();
			if state.moving.is_some() {
				if state.target().is_ok() {
					keys.push("m put it here");
				}
				keys.push("x let go");
			}
			if let Some(item) = state.item() {
				let is_ticket = matches!(item.kind, ItemKind::Ticket { .. });
				let act = match (is_ticket, item.is_outstanding()) {
					(false, true) => &["1-9 answer", "r resolve", "d drop"][..],
					(true, true) if !item.is_bead() => {
						&["r done", "d untrack"][..]
					}
					(false, false) => &["o reopen"][..],
					(true, false) if !item.is_bead() => {
						&["o reopen", "d untrack"][..]
					}
					(true, _) => &["d untrack"][..],
				};
				keys.extend(act);
			} else if let Some(question) = state.question() {
				if state.plan_row_here().is_some() {
					keys.push("enter to the plan");
				}
				keys.push(questions::REPLY);
				if question.changeable().is_some() {
					keys.push("e edit");
				}
				if question.closed_at.is_none() {
					keys.push("c close");
				}
				if question.waits && question.chat.is_some() {
					keys.push("g by topic");
				}
				if question.waits {
					keys.push(if question.is_urgent {
						"! stop urgent"
					} else {
						"! make urgent"
					});
				}
				if question.bead.is_none() {
					keys.push("p make a bead");
				}
				keys.extend(state.may_open());
			} else {
				keys.push("enter open");
			}
			if has_held(state) {
				keys.push("w take back");
			}
			if state.item().is_some_and(|item| state.is_left(item))
				&& state.used_chats().next().is_some()
			{
				keys.push("g give to an open chat");
			}
			keys.push(if state.batch().is_on {
				"b send"
			} else {
				"b batch"
			});
			if state.item().is_some() && state.moving.is_none() {
				keys.push("m move");
			}
			if state.item().is_some_and(Item::is_outstanding) {
				keys.extend(state.may_open());
			}
			if state.tab == Tab::Questions && state.project().is_some() {
				// What the tab is for comes before all that every tab has.
				let at = keys.len() - 1;
				keys.insert(at, "n ask");
			}
			if state.goes_back() {
				keys.push("esc back");
			}
			if state.moving.is_none() {
				keys.push("> next tab");
			}
			if state.tab != Tab::Questions && state.project().is_some() {
				keys.push("n ask");
			}
			let done = if state.shows_done {
				"s hide done"
			} else {
				"s show done"
			};
			keys.push(done);
			if matches!(state.place, Place::Project(_)) && state.tab == Tab::All
			{
				keys.push(if state.is_folded {
					"i unfold"
				} else {
					"i fold"
				});
			}
			keys.push(if is_side {
				"v stacked"
			} else {
				"v side by side"
			});
			keys.extend(["? help", "q quit"]);
			keys
		}
	}
}

/// Whether an answer is held to the selected decision, or in the project, topic
/// or session selected.
fn has_held(state: &State) -> bool {
	match state.rows.get(state.selected) {
		Some(Row::Project(one)) => one.held > 0,
		Some(Row::Topic { count, .. } | Row::Session { count, .. }) => {
			count.held > 0
		}
		Some(Row::Item(item)) => {
			matches!(&item.kind, ItemKind::Decision { held: Some(_), .. })
		}
		Some(Row::Question(_)) | None => false,
	}
}

/// Draws the line of keys, as many as there is room for, and notes in `places`
/// where each is.
fn draw_keys(part: &mut Part<'_, '_>, state: &State, places: &mut Places) {
	part.clear();
	let room = usize::from(part.at.width);
	if state.is_refused {
		// Said here, and not above, since that would move the options again.
		let words = cut("Options just moved. Click again.", room - 1);
		let line = vec![piece(" ", None), piece(words, Some(Tag::Error))];
		part.line(0, &line, &[]);
		return;
	}
	let mut line = String::new();
	let mut keys = keys(state, places.seen.is_side);
	if let Some(at) = keys.iter().position(|key| *key == "q quit") {
		keys[at] = state.leaving();
		if state.is_from_foreman {
			// First, since the last ones are left out in a narrow window.
			keys[..=at].rotate_right(1);
		}
	}
	// The key that lists the others is there whatever is left out for it.
	let help = "   ? help";
	// And so is the way out.
	let leave = keys.iter().find(|key| **key == state.leaving());
	let leave = leave.map_or(0, |key| width(key) + 3);
	for key in &keys {
		let gap = if line.is_empty() { " " } else { "   " };
		let kept = match *key {
			key if key == state.leaving() => 0,
			"? help" => leave,
			_ if keys.contains(&"? help") => width(help) + leave,
			_ => 0,
		};
		let from = width(&line) + width(gap);
		if from + width(key) + kept < room {
			line.push_str(gap);
			line.push_str(key);
			let indent = u16::try_from(from).unwrap_or(u16::MAX);
			let at = part.text_at(0, indent, &vec![piece(*key, None)]);
			// As this drawing has it, which is what the key will go by.
			let shows_options = places.seen.is_side || state.is_open;
			let pressed = key_of(key, shows_options);
			let named = at.zip(pressed).map(|(at, one)| (at, *key, one));
			places.keys.extend(named);
		}
	}
	part.line(0, &vec![piece(line, None)], &[]);
}

/// The key that is named by these words of the line of keys, for a click on
/// them; `None` where they name none by itself.
fn key_of(words: &str, shows_options: bool) -> Option<KeyEvent> {
	let (name, _) = words.split_once(' ')?;
	let code = match name {
		// Which option is not said, but one not on the screen is shown first.
		"1-9" if shows_options => return None,
		"1-9" => KeyCode::Char('1'),
		"enter" => KeyCode::Enter,
		"tab" => KeyCode::Tab,
		"alt-enter" => {
			return Some(KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT));
		}
		// Any key does, or any but the one named before.
		"esc" | "any" => KeyCode::Esc,
		_ => KeyCode::Char(name.chars().next()?),
	};
	Some(KeyEvent::from(code))
}

/// Every key, for the person who asks.
const HELP: [(&str, &str); 20] = [
	("↑ ↓  k j, page, home, end", "move"),
	("enter", "open what is selected, or its details"),
	(
		"esc; u, backspace",
		"back a step, keeping what is typed; up",
	),
	("1 to 9", "answer the decision with that option"),
	("r", "resolve the decision, or mark the ticket done"),
	("d", "drop the decision, or stop tracking the ticket"),
	("o", "open its link or file, or again what is done"),
	("m", "take up an item, or put it here; x lets go"),
	("b", "hold your answers in a batch, or send them all"),
	("w", "take back an answer held, or all in that place"),
	("g", "pass on a closed chat's decision, or a thread"),
	("n", "begin a thread with the agent, from any tab"),
	("r, e, c", "a thread: reply, edit what is unread, close"),
	("!, p", "make it urgent or not; make a bead of it"),
	(">, <", "the next tab, or the one before"),
	("s, i", "show or hide what is done; fold a project"),
	("v", "details beside the list, or beneath the row"),
	("in a field", "shift-← marks, ctrl-c, ctrl-x; ctrl-z undo"),
	(
		"mouse, y, Y",
		"drag to copy; y newest or all, Y whole thread",
	),
	("q, ctrl-c", "quit"),
];

/// Draws the list of keys in place of everything else.
fn draw_help(part: &mut Part<'_, '_>) {
	part.clear();
	let version = format!(" ledger-pane {}", crate::VERSION);
	part.line(0, &vec![piece(version, Some(Tag::Muted))], &[]);
	let room = usize::from(part.at.width);
	let beside = room >= 80;
	let mut y = 1;
	for (key, does) in HELP {
		let lead = if beside {
			format!(" {key:<31}")
		} else {
			format!(" {key}  ")
		};
		let indent = width(&lead);
		let mut lead = piece(lead, Some(Tag::Heading));
		for text in wrap(does, room.saturating_sub(indent + 1)) {
			part.line(y, &vec![lead, piece(text, None)], &[]);
			lead = piece(" ".repeat(indent), None);
			y += 1;
		}
	}
}

/// What to say where the list has no rows.
fn empty_words(state: &State) -> (String, Option<Tag>) {
	match &state.held {
		Held::Nothing => (
			"There is no ledger yet. It is made when an agent first records \
			 a decision or a ticket."
				.to_owned(),
			None,
		),
		Held::Unusable(why) => (plain(why), Some(Tag::Error)),
		Held::Ledger(..) if state.tab == Tab::Questions => (
			"No threads here. n begins one with a question for the agent, \
			 which gets it with its next message."
				.to_owned(),
			None,
		),
		Held::Ledger(..) => ("Nothing is waiting here.".to_owned(), None),
	}
}

/// Draws the list, with the details of the open row beneath it when they have
/// no place of their own, and notes in `places` what is where.
fn draw_list(part: &mut Part<'_, '_>, state: &State, places: &mut Places) {
	part.clear();
	let (room, height) =
		(usize::from(part.at.width), usize::from(part.at.height));
	places.list = part.at;
	places.rows = vec![None; height];
	places.seen.page = height;
	if state.rows.is_empty() {
		let (words, mark) = empty_words(state);
		let mut lines = lines_of(&words, mark, room.saturating_sub(3));
		if state.hidden > 0 {
			let more = format!("{} done; s shows them.", state.hidden);
			lines.push(vec![piece(more, Some(Tag::Muted))]);
		}
		for (y, mut line) in lines.into_iter().enumerate() {
			line.insert(0, piece("  ", None));
			part.line(y + 1, &line, &[]);
		}
		return;
	}
	let names: Vec<&str> = state
		.rows
		.iter()
		.filter_map(|row| match row {
			Row::Project(one) => Some(project_name(&one.root)),
			_ => None,
		})
		.collect();
	// Each line with its row, and whether it is one of its details'.
	let mut lines: Vec<(Pieces, Option<usize>, bool)> = Vec::new();
	let mut details = Details::default();
	let mut chosen = 0..0;
	for (at, row) in state.rows.iter().enumerate() {
		if at > 0 && matches!(row, Row::Topic { .. }) {
			lines.push((Vec::new(), None, false));
		}
		let start = lines.len();
		let is_shared = matches!(row, Row::Project(one)
			if names.iter().filter(|name| **name == project_name(&one.root)).count() > 1);
		let own = row_lines(row, is_shared, state, room);
		lines.extend(own.into_iter().map(|line| (line, Some(at), false)));
		if at == state.selected {
			if let (Row::Item(item), Some(contents), true) =
				(row, state.contents(), state.is_open && !places.seen.is_side)
			{
				let room = room.saturating_sub(7);
				let told = state.told.as_deref();
				details = detail_lines(
					item,
					contents,
					(told, state.is_left(item)),
					&state.files,
					room,
				);
				// The row gives its name already, and its title when that has
				// no lines of its own, and no link to click on.
				let title = plain(&item.title);
				let known =
					if title.contains('\n') || has_any(&title, &state.files) {
						2
					} else {
						3 + lines_of(&title, None, room).len()
					};
				let own = details.lines.drain(..).skip(known);
				// Where the options are among the list's lines instead.
				// Without any, there may be fewer lines before them than known.
				details.first =
					lines.len() + details.first.saturating_sub(known);
				lines.extend(own.map(|mut line| {
					line.insert(0, piece("   │  ", Some(Tag::Border)));
					(line, Some(at), true)
				}));
			}
			if let (Row::Question(question), true) =
				(row, state.is_open && !places.seen.is_side)
			{
				let room = room.saturating_sub(7);
				let known = questions::known(question, &state.files, room);
				let own = questions::details(question, state, room);
				let among = lines.len();
				let moved = |line: usize| {
					line.checked_sub(known).map(|line| among + line)
				};
				details.named = own.named;
				details.named.retain_mut(|one| {
					let line = moved(one.line);
					one.line = line.unwrap_or_default();
					line.is_some()
				});
				let newest = own.newest.and_then(moved);
				places.seen.newest = newest.map_or(0, |line| line - start);
				let own = own.lines;
				lines.extend(own.into_iter().skip(known).map(|mut line| {
					line.insert(0, piece("   │  ", Some(Tag::Border)));
					(line, Some(at), true)
				}));
			}
			chosen = start..lines.len();
		}
	}
	if state.hidden > 0 {
		let more = format!("  {} done; s shows them.", state.hidden);
		lines.push((Vec::new(), None, false));
		lines.push((vec![piece(more, Some(Tag::Muted))], None, false));
	}
	let mut top = state.top().min(lines.len().saturating_sub(height));
	if chosen.len() > height {
		places.seen.further = chosen.len() - height;
		top = chosen.start + state.scroll.min(places.seen.further);
	} else {
		top = top.min(chosen.start).max(chosen.end.saturating_sub(height));
		// The headings above the first rows are shown with them.
		if chosen.end <= height {
			top = 0;
		}
	}
	places.seen.top = top;
	let shown = lines.iter().skip(top).take(height).enumerate();
	for (y, (line, row, is_detail)) in shown {
		let is_selected = *row == Some(state.selected) && !is_detail;
		let marks: &[Tag] = if is_selected { &[Tag::Selected] } else { &[] };
		if *is_detail {
			part.area = Tag::Detail;
		}
		part.line(y, line, marks);
		part.area = Tag::List;
		if let Some(option) = details.option_at(top + y) {
			let text = line[1..].to_vec();
			let at = part.text_at(y, 6, &text);
			places.options.extend(at.map(|at| (at, option)));
		}
		places.links.append(&mut part.links);
		if *is_detail {
			let own = part.row(y).map(|row| Rect {
				width: row.width.min(6),
				..row
			});
			places.guide = places
				.guide
				.map_or(own, |it| Some(own.map_or(it, |own| it.union(own))));
		}
		note_named(part, (y, top + y, 6), &details.named, state, places);
		// A click on the details is not one on their row, which closes them.
		places.rows[y] = row.filter(|_| !is_detail);
	}
	if let Some(item) = state.item() {
		places.note_asked(item);
	}
}

/// Notes where a line names something for a click: not while a field has the
/// keys, which would type them. The line is the `y`th of the part and the
/// `line`th of all, and its text is set in by `indent`.
fn note_named(
	part: &Part<'_, '_>,
	(y, line, indent): (usize, usize, usize),
	named: &[Named],
	state: &State,
	places: &mut Places,
) {
	if state.mode != Mode::List {
		return;
	}
	for one in named.iter().filter(|one| one.line == line) {
		let column = u16::try_from(indent + one.column).unwrap_or(u16::MAX);
		let Some(at) = part.text_at(y, column, &vec![piece(one.words, None)])
		else {
			continue;
		};
		match one.click {
			Click::Key(key) => places.keys.push((at, one.words, key)),
			Click::Copy(which) => places.copies.push((at, which)),
		}
	}
}

/// Draws the details beside the list.
fn draw_detail(part: &mut Part<'_, '_>, state: &State, places: &mut Places) {
	part.clear();
	places.detail = Some(part.at);
	let room = usize::from(part.at.width).saturating_sub(3);
	let height = usize::from(part.at.height).saturating_sub(1);
	let mut details = if let Some(question) = state.question() {
		questions::details(question, state, room)
	} else if let Some((item, contents)) = state.item().zip(state.contents()) {
		let told = state.told.as_deref();
		detail_lines(
			item,
			contents,
			(told, state.is_left(item)),
			&state.files,
			room,
		)
	} else {
		return;
	};
	let lines = mem::take(&mut details.lines);
	places.seen.further = lines.len().saturating_sub(height);
	places.seen.newest = details.newest.unwrap_or(0);
	let scroll = state.scroll.min(places.seen.further);
	for (y, mut line) in lines.into_iter().skip(scroll).take(height).enumerate()
	{
		if let Some(option) = details.option_at(scroll + y) {
			let at = part.text_at(y + 1, 2, &line);
			places.options.extend(at.map(|at| (at, option)));
		}
		note_named(part, (y + 1, scroll + y, 2), &details.named, state, places);
		line.insert(0, piece("  ", None));
		part.line(y + 1, &line, &[]);
	}
	places.links.append(&mut part.links);
	if let Some(item) = state.item() {
		places.note_asked(item);
	}
}

/// What a field shows: what it is for, its lines, and where in
/// them the next character goes, as line and column.
struct Typed {
	/// What it is for.
	head: String,
	/// What is typed.
	lines: Vec<String>,
	/// Where the place is; `None` for a question, which is not typed in.
	at: Option<(usize, usize)>,
}

/// What to show of the field or the question that has the keyboard.
fn field_box(state: &State, names: &[String], room: usize) -> Option<Typed> {
	match &state.mode {
		Mode::List | Mode::Help => None,
		Mode::TakingBack(_, ids) => {
			let count = ids.len();
			let words = if count == 1 {
				"Take back the answer held here? It is not sent.".to_owned()
			} else {
				format!(
					"Take back the {count} answers held here? They are not sent."
				)
			};
			Some(Typed {
				head: String::new(),
				lines: wrap(&words, room),
				at: None,
			})
		}
		Mode::Giving(giving) => {
			let what = if giving.is_all {
				format!("all {} open questions of that chat", giving.all.len())
			} else {
				plain_line(&giving.id)
			};
			let head = format!(
				"Give {what} to which open chat? Answers that wait go too."
			);
			let mut lines = wrap(&head, room);
			for (at, name) in names.iter().enumerate() {
				lines.push(cut(&format!("{} {name}", at + 1), room));
			}
			Some(Typed {
				head: String::new(),
				lines,
				at: None,
			})
		}
		Mode::Choosing(ends) => {
			let is_file = |end: &End| matches!(end, End::File(_));
			let asks = if ends.iter().all(is_file) {
				"Which file?"
			} else {
				"Which one?"
			};
			let mut lines = vec![asks.to_owned()];
			for (at, end) in ends.iter().take(9).enumerate() {
				let words = format!("{} {}", at + 1, plain_line(&end.shown()));
				lines.push(cut(&words, room));
			}
			if ends.len() > 9 {
				let words = "There are more: click on the name of one.";
				lines.extend(wrap(words, room));
			}
			Some(Typed {
				head: String::new(),
				lines,
				at: None,
			})
		}
		Mode::Leaving => {
			let words =
				"Answers are held. b sends them, q keeps them for later.";
			Some(Typed {
				head: String::new(),
				lines: wrap(words, room),
				at: None,
			})
		}
		Mode::Untracking(about) => {
			let name = plain_line(&about.item.name());
			let words = format!("Stop tracking {name}? The tracker keeps it.");
			Some(Typed {
				head: String::new(),
				lines: wrap(&words, room),
				at: None,
			})
		}
		Mode::Writing(about, writing, field) => {
			let item = &about.item;
			let head = match writing {
				Writing::Reply => format!("Reply to {}", item.id),
				Writing::Resolution => {
					format!("How is {} resolved? May be empty", item.id)
				}
				Writing::Reason => {
					format!("Why is {} dropped? May be empty", item.id)
				}
			};
			Some(typed(head, field, room))
		}
		Mode::Asking(asking, field) => {
			let topic = asking.topic.as_deref();
			let head = asking.of.as_ref().map_or_else(
				|| {
					let about = asking.about.as_ref();
					let about = about
						.map(|it| format!(", about {it}"))
						.unwrap_or_default();
					let picked = asking.picked.as_ref();
					let picked = picked.filter(|_| asking.chat.is_some());
					let whom = picked.map_or_else(
						|| {
							format!(
								"the agent, in {}",
								state.topic_words(topic)
							)
						},
						|(_, name)| name.clone(),
					);
					format!("Ask {whom}{about} (! first: urgent)")
				},
				|id| {
					let id = plain_line(id);
					if asking.before.is_some() {
						format!(
							"Edit your message on {id} (held back meanwhile)"
						)
					} else {
						format!("Reply on {id}")
					}
				},
			);
			Some(typed(head, field, room))
		}
		Mode::Promoting(_, question) => {
			let id = plain_line(&question.id);
			let words = format!(
				"Make a bead of {id} with bd? It then waits for no answer, \
				 and stays here until you close it."
			);
			Some(Typed {
				head: String::new(),
				lines: wrap(&words, room),
				at: None,
			})
		}
	}
}

/// What a field with this head shows.
fn typed(head: String, field: &Field, room: usize) -> Typed {
	let (lines, at) = field.lines(room);
	Typed {
		head,
		lines,
		at: Some(at),
	}
}

/// Draws the field or question at the bottom of `at`, and returns what is left
/// of it above.
fn draw_field(
	frame: &mut Frame<'_>,
	looks: &Looks,
	state: &State,
	at: Rect,
	laid: &mut Laid,
) -> Rect {
	let room = usize::from(at.width).saturating_sub(2).max(1);
	let names: Vec<String> = match &state.mode {
		Mode::Giving(giving) => {
			let chats = giving.chats.iter();
			chats
				.map(|it| state.chat_name(it.session.as_deref()))
				.collect()
		}
		_ => Vec::new(),
	};
	let Some(shown) = field_box(state, &names, room) else {
		return at;
	};
	let is_typed = shown.at.is_some();
	let last = shown.at.map_or(0, |(line, _)| line + 1);
	let lines = shown.lines.len().max(last);
	let head = usize::from(is_typed);
	let most = (usize::from(at.height) * 2 / 3).max(head + 1);
	let height = (lines + head).min(most);
	let height = u16::try_from(height).unwrap_or(at.height).min(at.height);
	let (above, below) = (
		Rect {
			height: at.height - height,
			..at
		},
		Rect {
			y: at.y + at.height - height,
			height,
			..at
		},
	);
	let mut part = Part {
		frame,
		looks,
		area: Tag::Field,
		at: below,
		links: Vec::new(),
	};
	part.clear();
	if is_typed {
		let head = cut(&format!(" {}", shown.head), room + 1);
		part.line(0, &vec![piece(head, Some(Tag::Heading))], &[]);
	}
	let fits = usize::from(height).saturating_sub(head);
	let line = shown.at.map_or(0, |(line, _)| line);
	let top = (line + 1).saturating_sub(fits);
	for (y, text) in shown.lines.iter().skip(top).take(fits).enumerate() {
		let line = vec![piece(" ", None), piece(text.as_str(), None)];
		part.line(y + head, &line, &[]);
	}
	if is_typed {
		let head = u16::try_from(head).unwrap_or(0).min(height);
		*laid = Laid {
			area: Rect {
				y: below.y + head,
				height: height - head,
				..below
			},
			left: below.x + 1,
			top,
			room,
		};
	}
	if let Some((line, column)) = shown.at
		&& let Some(row) = part.row((line + head).saturating_sub(top))
	{
		let x = u16::try_from(column + 1).unwrap_or(0).min(row.width - 1);
		frame.set_cursor_position(Position::new(row.x + x, row.y));
	}
	above
}

/// The line that names the item held to be moved, and says what to do with it.
/// Of a long title there is as much as there is room for.
fn held_line(state: &State, room: usize) -> Option<String> {
	let item = &state.moving.as_ref()?.item;
	let lead = format!("Moving {}", plain_line(&item.name()));
	let long = ". Go where it belongs and press m; x lets it go.";
	let short = ": m puts, x lets it go.";
	// With at least the beginning of the title, and its quotes and space.
	let left = |tail: &str| {
		room.checked_sub(width(&lead) + width(tail) + 3)
			.filter(|left| *left >= 8)
	};
	let (tail, left) = match (left(long), left(short)) {
		(Some(left), _) => (long, left),
		(None, Some(left)) => (short, left),
		(None, None) => return Some(cut(&format!("{lead}{short}"), room)),
	};
	let title = cut(&plain_line(&item.title), left);
	Some(format!("{lead} \"{title}\"{tail}"))
}

/// What there is to tell the person: what their last key came to, or else what
/// is wrong with their settings.
fn notices(
	state: &State,
	mistakes: &[Mistake],
	room: usize,
) -> Vec<(String, Option<Tag>)> {
	if let Some((words, is_error)) = &state.notice {
		let mark = is_error.then_some(Tag::Error);
		let lines = wrap(&plain(words), room);
		return lines.into_iter().take(3).map(|line| (line, mark)).collect();
	}
	if let Some(why) = &state.trouble {
		let lines = wrap(&plain(why), room);
		let marked = |line| (line, Some(Tag::Error));
		return lines.into_iter().take(3).map(marked).collect();
	}
	let Some(first) = mistakes.first() else {
		return Vec::new();
	};
	let more = match mistakes.len() - 1 {
		0 => String::new(),
		more => format!(" (and {more} more)"),
	};
	let lines = wrap(&format!("{first}{more}"), room);
	let marked = |line| (line, Some(Tag::Error));
	lines.into_iter().take(3).map(marked).collect()
}

/// Draws the whole view into this part of the window, and says what is where.
pub(crate) fn draw(
	frame: &mut Frame<'_>,
	all: Rect,
	state: &State,
	looks: &Looks,
	mistakes: &[Mistake],
) -> Places {
	let mut places = Places::default();
	if all.width < SMALLEST.0 || all.height < SMALLEST.1 {
		let words = "Too small to show the ledger";
		frame.render_widget(Line::raw(words), all);
		return places;
	}
	let row = |y: u16, height: u16| Rect { y, height, ..all };
	let mut part =
		|area: Tag, at: Rect, draw: &mut dyn FnMut(&mut Part<'_, '_>)| {
			draw(&mut Part {
				frame,
				looks,
				area,
				at,
				links: Vec::new(),
			});
		};
	places.seen.is_side = state.is_side.unwrap_or(match looks.layout {
		Layout::Auto => all.width >= SIDE_FROM,
		Layout::Side => true,
		Layout::Stacked => false,
	});
	part(Tag::Top, row(all.y, 1), &mut |part| {
		draw_top(part, state, &mut places)
	});
	let bottom = all.y + all.height - 1;
	part(Tag::Keys, row(bottom, 1), &mut |part| {
		draw_keys(part, state, &mut places);
	});
	let room = usize::from(all.width) - 2;
	let mut told = notices(state, mistakes, room);
	told.extend(held_line(state, room).map(|line| (line, None)));
	let told_height = u16::try_from(told.len()).unwrap_or(0);
	let left = all.height - 2 - told_height;
	let held = batch_line(state.batch()).filter(|_| left > 1);
	let held_height = u16::from(held.is_some());
	if let Some(words) = held {
		part(Tag::List, row(all.y + 1, 1), &mut |part| {
			part.clear();
			let words = piece(cut(&words, room), Some(Tag::Answered));
			part.line(0, &vec![piece(" ", None), words], &[]);
		});
	}
	let body = row(all.y + 1 + held_height, left - held_height);
	let told_at = row(body.y + body.height, told_height);
	part(Tag::List, told_at, &mut |part| {
		part.clear();
		for (y, (text, mark)) in told.iter().enumerate() {
			let line = vec![piece(" ", None), piece(text.as_str(), *mark)];
			part.line(y, &line, &[]);
		}
	});
	if state.mode == Mode::Help {
		part(Tag::List, body, &mut draw_help);
		return places;
	}
	if !places.seen.is_side {
		let body =
			draw_field(frame, looks, state, body, &mut places.seen.field);
		let mut part = Part {
			frame,
			looks,
			area: Tag::List,
			at: body,
			links: Vec::new(),
		};
		draw_list(&mut part, state, &mut places);
		return places;
	}
	let list = Rect {
		width: all.width * 3 / 5,
		..body
	};
	let line = Rect {
		x: list.x + list.width,
		width: 1,
		..body
	};
	let beside = Rect {
		x: line.x + 1,
		width: all.width - list.width - 1,
		..body
	};
	part(Tag::List, list, &mut |part| {
		draw_list(part, state, &mut places)
	});
	part(Tag::List, line, &mut |part| {
		part.clear();
		for y in 0..usize::from(part.at.height) {
			part.line(y, &vec![piece("│", Some(Tag::Border))], &[]);
		}
	});
	let beside =
		draw_field(frame, looks, state, beside, &mut places.seen.field);
	let mut part = Part {
		frame,
		looks,
		area: Tag::Detail,
		at: beside,
		links: Vec::new(),
	};
	draw_detail(&mut part, state, &mut places);
	places
}

/// The most lines of a target that the box at a link shows.
const CARD_MOST: usize = 5;

/// Draws a box beneath a link that says where it leads, or above it where
/// there is no room beneath: over the view, so that nothing moves.
pub(crate) fn draw_card(
	frame: &mut Frame<'_>,
	all: Rect,
	looks: &Looks,
	link: Rect,
	(target, does): (&str, &str),
) {
	let widest = usize::from(all.width).saturating_sub(4).min(76);
	if widest < 10 {
		return;
	}
	let mut lines = wrap(&plain_line(target), widest);
	if lines.len() > CARD_MOST {
		lines.truncate(CARD_MOST);
		if let Some(last) = lines.last_mut() {
			// It ends so by itself where it takes the whole line.
			let whole = format!("{last} …");
			*last = cut(&whole, widest);
		}
	}
	let rest = wrap(&format!("{does} · {} copies it", links::SIGN), widest);
	let wide = lines.iter().chain(&rest).map(|line| width(line)).max();
	let size = |count: usize| u16::try_from(count).unwrap_or(u16::MAX);
	let wide = size(wide.unwrap_or(0) + 4);
	let high = size(lines.len() + rest.len() + 2);
	let y = if link.bottom() + high <= all.bottom() {
		link.bottom()
	} else if link.y >= all.y + high {
		link.y - high
	} else {
		return;
	};
	let at = Rect {
		x: link.x.min(all.right() - wide).max(all.x),
		y,
		width: wide,
		height: high,
	};
	frame.render_widget(Clear, at);
	let mut part = Part {
		frame,
		looks,
		area: Tag::Field,
		at,
		links: Vec::new(),
	};
	part.clear();
	let border = |text: String| piece(text, Some(Tag::Border));
	let room = usize::from(wide) - 4;
	let edge = "─".repeat(room + 2);
	part.line(0, &vec![border(format!("┌{edge}┐"))], &[]);
	let own = lines.into_iter().map(|line| (line, None));
	let rest = rest.into_iter().map(|line| (line, Some(Tag::Muted)));
	for (y, (line, mark)) in own.chain(rest).enumerate() {
		let gap = " ".repeat(room - width(&line));
		let line = vec![
			border("│ ".to_owned()),
			piece(line, mark),
			border(format!("{gap} │")),
		];
		part.line(y + 1, &line, &[]);
	}
	part.line(
		usize::from(high) - 1,
		&vec![border(format!("└{edge}┘"))],
		&[],
	);
}

#[cfg(test)]
mod tests {
	use ratatui::{
		Terminal, backend::TestBackend, buffer::Buffer, style::Color,
	};

	use super::*;
	use crate::{
		item::{
			Answer, BEADS, HeldAnswer, Outcome, ProjectSummary, Question,
			Raiser, Said, Session, Settlement, Speaker, Topic, Word,
		},
		view::state::Act,
	};

	/// The project of the tests.
	const ROOT: &str = "/work/harbor-app";

	/// A decision with these options.
	fn decision(
		id: &str,
		session: &str,
		title: &str,
		options: &[&str],
	) -> Item {
		Item {
			id: id.to_owned(),
			ledger_session: session.to_owned(),
			title: title.to_owned(),
			raiser: Raiser::claude("chat"),
			created_at: "2026-12-22T12:00:00.000Z".to_owned(),
			settled_at: None,
			kind: ItemKind::Decision {
				held: None,
				options: options.iter().copied().map(str::to_owned).collect(),
				settlement: None,
				answer: None,
				edited_at: None,
				promoted_to: None,
			},
		}
	}

	/// A ticket with this status.
	fn ticket(tracker: &str, id: &str, session: &str, status: &str) -> Item {
		Item {
			title: "Refund rounding".to_owned(),
			kind: ItemKind::Ticket {
				tracker: tracker.to_owned(),
				status: status.to_owned(),
				url: Some("https://example.test/SHOP-118".to_owned()),
				reported_at: "2026-12-21T12:00:00.000Z".to_owned(),
			},
			..decision(id, session, "", &[])
		}
	}

	/// The same decision, answered or settled.
	fn with(mut item: Item, said: Option<&str>, settled: Option<&str>) -> Item {
		if let ItemKind::Decision {
			answer, settlement, ..
		} = &mut item.kind
		{
			*answer = said.map(|text| Answer {
				said: Said::Reply(text.to_owned()),
				at: "2026-12-22T12:00:00.000Z".to_owned(),
			});
			*settlement = settled.map(|words| Settlement {
				outcome: Outcome::Resolved,
				words: Some(words.to_owned()),
			});
		}
		item.settled_at =
			settled.map(|_| "2026-12-22T13:00:00.000Z".to_owned());
		item
	}

	/// What the mockups show.
	fn contents() -> Contents {
		let providers = ["Stripe", "Adyen", "Both, behind one interface"];
		let topic = |id: &str, name: &str| Topic {
			id: id.to_owned(),
			name: name.to_owned(),
			is_archived: false,
		};
		let session = |id: &str, name: &str, topic: Option<&str>| Session {
			id: id.to_owned(),
			name: name.to_owned(),
			topic: topic.map(str::to_owned),
		};
		let keep = decision("D-M3FA", "S-4KT2", "Keep guest checkout?", &[]);
		let engine = decision("D-1ZN4", "S-WW61", "Which search engine?", &[]);
		Contents {
			questions: Vec::new(),
			batch: Batch::default(),
			items: vec![
				decision(
					"D-7QX1",
					"S-4KT2",
					"Which payment provider should we integrate first?",
					&providers,
				),
				with(keep, Some("Yes"), None),
				ticket("jira", "SHOP-118", "S-4KT2", "In Review"),
				ticket(BEADS, "hb-3fa", "S-WW61", "in_progress"),
				with(engine, None, Some("Meilisearch")),
				decision("D-K85J", "S-0RPC", "Which date library?", &[]),
			],
			topics: vec![topic("T-1", "checkout"), topic("T-2", "search")],
			sessions: vec![
				session("S-4KT2", "Dec 22", Some("T-1")),
				session("S-WW61", "Dec 20", Some("T-2")),
				session("S-0RPC", "Dec 22", None),
			],
		}
	}

	/// The view open at the project, holding these.
	fn view(contents: Contents) -> State {
		let mut state = State::new(Some(ROOT.to_owned()));
		let project = ProjectSummary {
			root: ROOT.to_owned(),
			decisions: 3,
			tickets: 2,
			beads: 1,
			held: 0,
			left: 0,
			questions: 0,
			answers: 0,
		};
		state.take(Held::Ledger(vec![project], contents));
		press(&mut state, KeyCode::Char('i'));
		pick(&mut state);
		state.chats = vec![crate::chats::Chat {
			id: "chat".to_owned(),
			session: None,
			carries: Vec::new(),
			is_used: true,
			used_at: 1,
			leads: false,
			works: None,
			since: None,
			is_attended: true,
		}];
		state
	}

	/// The key would only say that there is none to give it to.
	#[test]
	fn giving_to_a_chat_is_offered_where_the_person_uses_one() {
		let mut state = view(contents());
		let offers = |state: &State| {
			keys(state, false).contains(&"g give to an open chat")
		};
		state.chats[0].id = "worker".to_owned();
		assert!(offers(&state));
		state.chats[0].is_attended = false;
		assert!(!offers(&state));
	}

	/// Selects the first item.
	fn pick(state: &mut State) {
		let is_item = |row: &Row| matches!(row, Row::Item(_));
		state.selected = state.rows.iter().position(is_item).unwrap_or(0);
	}

	/// Draws the state on a screen of this size, as often as it takes for what
	/// is seen to be taken into account.
	fn show(
		state: &mut State,
		looks: &Looks,
		(width, height): (u16, u16),
	) -> (Buffer, Places) {
		let mut terminal = Terminal::new(TestBackend::new(width, height))
			.expect("the test's screen can be drawn on");
		let mut places = Places::default();
		for _ in 0..2 {
			terminal
				.draw(|frame| {
					places = draw(frame, frame.area(), state, looks, &[])
				})
				.expect("it draws");
			state.saw(places.seen);
		}
		(terminal.backend().buffer().clone(), places)
	}

	/// The text on a screen, line by line.
	fn text(screen: &Buffer) -> Vec<String> {
		let area = screen.area;
		(0..area.height)
			.map(|y| {
				let mut line = String::new();
				let mut x = 0;
				while x < area.width {
					let symbol = screen[(x, y)].symbol();
					line.push_str(symbol);
					x += u16::try_from(width(symbol).max(1)).unwrap_or(1);
				}
				line.trim_end().to_owned()
			})
			.collect()
	}

	/// Presses a key.
	fn press(state: &mut State, code: KeyCode) {
		state.key(KeyEvent::from(code));
	}

	/// Looks in which every tag has a color of its own, found by its name.
	fn told_apart() -> (Looks, impl Fn(&str) -> Color) {
		let names = [
			"top", "list", "detail", "field", "keys", "border", "heading",
			"muted", "decision", "ticket", "done", "answered", "error",
			"selected",
		];
		let lines: Vec<String> = names
			.iter()
			.enumerate()
			.map(|(n, name)| format!("{name} = \"#0000{n:02x}\""))
			.collect();
		let source = format!("[colors]\n{}", lines.join("\n"));
		let (looks, mistakes) = Looks::read(&source, true);
		assert_eq!(mistakes, []);
		let color = move |name: &str| {
			let n = names.iter().position(|one| *one == name);
			let n = n.unwrap_or_else(|| panic!("no tag {name}"));
			Color::Rgb(0, 0, u8::try_from(n).expect("there are few"))
		};
		(looks, color)
	}

	/// The color of the first character of `words` on a screen.
	fn color_of(screen: &Buffer, words: &str) -> Color {
		let (y, line) = text(screen)
			.into_iter()
			.enumerate()
			.find(|(_, line)| line.contains(words))
			.unwrap_or_else(|| panic!("{words} is not on the screen"));
		let before = line.split(words).next().unwrap_or_default();
		let at = (width(before), y);
		let at = [at.0, at.1].map(|n| u16::try_from(n).expect("it is near"));
		screen[(at[0], at[1])].fg
	}

	/// The look the person chose from the mockups.
	#[test]
	fn the_details_are_beside_the_list_where_there_is_room() {
		let mut state = view(contents());
		let (screen, places) = show(&mut state, &Looks::default(), (112, 14));
		let day = day_label("2026-12-21T12:00:00.000Z");
		let expected = [
			" Ledger  All › harbor-app                               [All 5]  Decisions 3   Beads 1   Tickets 1   Threads 0",
			" checkout                                                 2 ?  1 ● │",
			"  S-4KT2  Dec 22                                                   │  D-7QX1  open",
			"   ? D-7QX1  Which payment provider should we integrate first?     │",
			"   ? D-M3FA  Keep guest checkout?                    answered: Yes │  Which payment provider should we",
			&format!(
				"   ● jira SHOP-118  Refund rounding              In Review, {day} │  integrate first?"
			),
			"                                                                   │",
			" search                                                   0 ?  1 ● │   1  Stripe",
			"  S-WW61  Dec 20                                                   │   2  Adyen",
			&format!(
				"   ● hb-3fa  Refund rounding                   in_progress, {day} │   3  Both, behind one interface"
			),
			"                                                                   │   4  Something else…",
			" Unsorted                                                 1 ?  0 ● │",
			"  S-0RPC  Dec 22                                                   │  Raised by Claude in S-4KT2 \"Dec 22\", Dec",
			" 1-9 answer   r resolve   d drop   b batch   m move   esc back   > next tab   n ask   i fold   ? help   q quit",
		];
		assert_eq!(text(&screen), expected);
		assert!(places.seen.is_side);
		// The mouse goes by what is on each line.
		let rows = [Some(0), Some(1), Some(2), Some(3), Some(4), None, Some(5)];
		assert_eq!(places.rows[..7], rows);
		assert_eq!(
			clickable(&screen, &places),
			[
				(0, " 1  Stripe".to_owned()),
				(1, " 2  Adyen".to_owned()),
				(2, " 3  Both, behind one interface".to_owned()),
				(3, " 4  Something else…".to_owned()),
			]
		);
	}

	/// The top line tells what waits where the person is, and no more: in a
	/// project all of it, in a topic or a session what is in that one.
	#[test]
	fn the_top_line_counts_where_the_person_is() {
		let topic = |id: Option<&str>| {
			Place::Topic(ROOT.to_owned(), id.map(str::to_owned))
		};
		let session = |id: &str| Place::Session(ROOT.to_owned(), id.to_owned());
		let mut state = view(contents());
		let expected = [
			(Place::All, [5, 3, 1, 1]),
			(Place::Project(ROOT.to_owned()), [5, 3, 1, 1]),
			(topic(Some("T-1")), [3, 2, 0, 1]),
			(topic(Some("T-2")), [1, 0, 1, 0]),
			(topic(None), [1, 1, 0, 0]),
			(session("S-WW61"), [1, 0, 1, 0]),
		];
		for (place, [all, decisions, beads, tickets]) in expected {
			state.place = place;
			let (screen, _) = show(&mut state, &Looks::default(), (130, 14));
			let top = text(&screen).swap_remove(0);
			let words = format!(
				"[All {all}]  Decisions {decisions}   Beads {beads}   \
				 Tickets {tickets}   Threads 0"
			);
			assert!(top.trim_end().ends_with(&words), "{top}");
		}
	}

	/// The words go before the path is cut short: where they have no room
	/// beside it, their first letters stand for them, and at last only the one
	/// that is picked is named.
	#[test]
	fn the_tabs_take_the_room_there_is() {
		let mut state = view(contents());
		let mut top = |columns| {
			let (screen, _) =
				show(&mut state, &Looks::default(), (columns, 14));
			text(&screen).swap_remove(0).trim_end().to_owned()
		};
		let words = "[All 5]  Decisions 3   Beads 1   Tickets 1   Threads 0";
		assert!(top(90).ends_with(words), "{}", top(90));
		assert!(
			top(60).ends_with("[A 5] D 3  B 1  T 1  Th 0"),
			"{}",
			top(60)
		);
		assert!(top(60).contains("All › harbor-app"));
		assert!(top(24).ends_with("[A 5]"), "{}", top(24));
	}

	/// Each tab is where a click finds it, and none moves as another is picked.
	#[test]
	fn a_tab_shows_its_own_items_wherever_one_is() {
		let mut state = view(contents());
		let items = |state: &State| -> Vec<String> {
			let item = |row: &Row| match row {
				Row::Item(item) => Some(item.name()),
				_ => None,
			};
			state.rows.iter().filter_map(item).collect()
		};
		let (_, places) = show(&mut state, &Looks::default(), (112, 14));
		let first: Vec<Rect> = places.tabs.iter().map(|(at, _)| *at).collect();
		press(&mut state, KeyCode::Char('i'));
		assert_eq!(items(&state), [""; 0]);
		for (tab, shown) in [
			(Tab::Decisions, vec!["D-7QX1", "D-M3FA", "D-0RPC"]),
			(Tab::Beads, vec!["hb-3fa"]),
			(Tab::Tickets, vec!["jira SHOP-118"]),
		] {
			press(&mut state, KeyCode::Char('>'));
			assert_eq!(state.tab, tab);
			// Folded or not, and without the topics that have none.
			assert_eq!(items(&state).len(), shown.len(), "{:?}", items(&state));
			assert!(items(&state).contains(&shown[0].to_owned()));
			let (screen, places) =
				show(&mut state, &Looks::default(), (112, 14));
			let now: Vec<Rect> =
				places.tabs.iter().map(|(at, _)| *at).collect();
			assert_eq!(now, first);
			let picked = format!("[{} {}]", tab.name(), shown.len());
			assert!(text(&screen)[0].contains(&picked), "{:?}", text(&screen));
		}
		press(&mut state, KeyCode::Char('L'));
		assert_eq!(state.tab, Tab::Beads);
		// To move one, every place it can go to is shown.
		press(&mut state, KeyCode::Char('m'));
		assert_eq!(state.tab, Tab::All);
		press(&mut state, KeyCode::Char('l'));
		assert_eq!(state.tab, Tab::All);
	}

	/// A long option is one wherever it is clicked, scrolled or not, and one
	/// that is settled has none.
	#[test]
	fn the_mouse_finds_options_beneath_the_row() {
		let mut contents = contents();
		if let ItemKind::Decision { options, .. } = &mut contents.items[0].kind
		{
			options[1] = "Adyen, though only after the summer sale".to_owned();
		}
		let mut state = view(contents);
		press(&mut state, KeyCode::Enter);
		let (screen, places) = show(&mut state, &Looks::default(), (40, 20));
		let expected = [
			(0, " 1  Stripe"),
			(1, " 2  Adyen, though only after the"),
			(1, "    summer sale"),
			(2, " 3  Both, behind one interface"),
			(3, " 4  Something else…"),
		]
		.map(|(at, text)| (at, text.to_owned()));
		assert_eq!(clickable(&screen, &places), expected);
		// Taller than the terminal, it shows its end when scrolled there.
		state.scroll = usize::MAX;
		let (screen, places) = show(&mut state, &Looks::default(), (40, 8));
		let found = clickable(&screen, &places);
		assert!(!found.is_empty() && found.len() < expected.len());
		assert!(expected.ends_with(&found));
		press(&mut state, KeyCode::Char('s'));
		let is_settled =
			|row: &Row| matches!(row, Row::Item(item) if item.id == "D-1ZN4");
		let settled = state.rows.iter().position(is_settled);
		state.selected = settled.expect("it is shown");
		let (_, places) = show(&mut state, &Looks::default(), (112, 20));
		assert!(places.options.is_empty());
	}

	/// Each key named at the bottom is there for the mouse too, as far as there
	/// is room for it, whatever has the keyboard.
	#[test]
	fn every_key_named_can_be_clicked() {
		let named = |state: &mut State, columns| {
			let (screen, places) =
				show(state, &Looks::default(), (columns, 14));
			let read = |(at, words, key): &(Rect, &str, KeyEvent)| {
				let cells = at.positions().map(|one| screen[one].symbol());
				let shown = cells.collect::<String>();
				assert_eq!(shown, *words);
				(shown, *key)
			};
			places.keys.iter().map(read).collect::<Vec<_>>()
		};
		let is = |words: &str, code| (words.to_owned(), KeyEvent::from(code));
		let mut state = view(contents());
		let expected = [
			is("r resolve", KeyCode::Char('r')),
			is("d drop", KeyCode::Char('d')),
			is("b batch", KeyCode::Char('b')),
			is("m move", KeyCode::Char('m')),
			is("esc back", KeyCode::Esc),
			is("> next tab", KeyCode::Char('>')),
			is("n ask", KeyCode::Char('n')),
			is("s show done", KeyCode::Char('s')),
			is("i fold", KeyCode::Char('i')),
			is("v stacked", KeyCode::Char('v')),
			is("? help", KeyCode::Char('?')),
			is("q quit", KeyCode::Char('q')),
		];
		assert_eq!(named(&mut state, 140), expected);
		// The options are not shown there yet, and a digit shows them. The
		// first drawing in another layout must know that already: then the
		// digit would answer, or do nothing.
		let mut terminal = Terminal::new(TestBackend::new(40, 14))
			.expect("the test's screen can be drawn on");
		let mut places = Places::default();
		terminal
			.draw(|frame| {
				places =
					draw(frame, frame.area(), &state, &Looks::default(), &[]);
			})
			.expect("it draws");
		assert_eq!(places.keys[0].1, "1-9 answer");
		let narrow = named(&mut state, 40);
		assert_eq!(narrow[0], is("1-9 answer", KeyCode::Char('1')));
		// Named however little room there is: the list of keys, and the way out.
		assert_eq!(narrow[narrow.len() - 2..], expected[10..]);
		press(&mut state, KeyCode::Char('i'));
		let unfold = is("i unfold", KeyCode::Char('i'));
		assert!(named(&mut state, 112).contains(&unfold));
		press(&mut state, KeyCode::Char('i'));
		pick(&mut state);
		press(&mut state, KeyCode::Char('r'));
		let mut broken = KeyEvent::from(KeyCode::Enter);
		broken.modifiers = KeyModifiers::ALT;
		let expected = [
			is("enter send", KeyCode::Enter),
			("alt-enter new line".to_owned(), broken),
			is("esc put aside", KeyCode::Esc),
		];
		assert_eq!(named(&mut state, 112), expected);
		press(&mut state, KeyCode::Esc);
		press(&mut state, KeyCode::Char('?'));
		let expected = [is("any key back", KeyCode::Esc)];
		assert_eq!(named(&mut state, 112), expected);
	}

	/// What is held is named for as long as it is, with what can be done.
	#[test]
	fn a_held_item_is_named_above_the_keys() {
		let mut contents = contents();
		let long = "Which of the many stores is it to be then? ".repeat(9);
		contents.items[0].title = long;
		let mut state = view(contents);
		let id = state.item().expect("an item is selected").id.clone();
		let lines = |state: &mut State, size| {
			text(&show(state, &Looks::default(), size).0)
		};
		let shown = lines(&mut state, (112, 14));
		assert!(shown[13].contains("   m move   "), "{}", shown[13]);
		press(&mut state, KeyCode::Char('m'));
		assert!(state.target().is_err(), "it is there already");
		for columns in [112, 60, 40] {
			let shown = lines(&mut state, (columns, 14));
			let line = &shown[12];
			assert!(line.starts_with(&format!(" Moving {id}")), "{line}");
			assert!(line.ends_with("x lets it go."), "{line}");
			assert!(shown[13].starts_with(" x let go   "), "{}", shown[13]);
		}
		for columns in 60..=112 {
			let shown = lines(&mut state, (columns, 14));
			let line = &shown[12];
			assert!(line.contains(" \"Which o"), "at {columns}: {line}");
		}
		// Where it can go, that is the first key.
		press(&mut state, KeyCode::End);
		assert!(state.target().is_ok(), "the last row is another session's");
		let (screen, places) = show(&mut state, &Looks::default(), (112, 14));
		assert!(text(&screen)[13].starts_with(" m put it here   x let go   "));
		assert_eq!(places.keys[0].2, KeyEvent::from(KeyCode::Char('m')));
		assert_eq!(places.keys[1].2, KeyEvent::from(KeyCode::Char('x')));
	}

	/// Each name in the trail is where a click finds that tier, as far as it is
	/// shown.
	#[test]
	fn the_trail_names_every_tier_and_where_it_is() {
		let mut state = view(contents());
		state.place = Place::Session(ROOT.to_owned(), "S-4KT2".to_owned());
		let trail = |state: &mut State, columns| {
			let (screen, places) =
				show(state, &Looks::default(), (columns, 14));
			let read = |at: &Rect| {
				let cells = at.positions().map(|one| screen[one].symbol());
				cells.collect::<String>()
			};
			places.trail.iter().map(read).collect::<Vec<_>>()
		};
		let all = ["All", "harbor-app", "checkout", "S-4KT2 Dec 22"];
		assert_eq!(trail(&mut state, 112), all);
		assert_eq!(trail(&mut state, 45), ["All", "h…", "", ""]);
		state.place = Place::Session(ROOT.to_owned(), "S-0RPC".to_owned());
		assert_eq!(trail(&mut state, 112)[2], "Unsorted");
		state.place = Place::All;
		assert_eq!(trail(&mut state, 112), ["All"]);
	}

	/// What has no options is opened all the same, also as the first row.
	#[test]
	fn a_ticket_opens_beneath_its_row() {
		let mut contents = contents();
		contents.items = vec![ticket("jira", "SHOP-118", "S-0RPC", "Open")];
		let mut state = view(contents);
		press(&mut state, KeyCode::Enter);
		let (screen, places) = show(&mut state, &Looks::default(), (60, 20));
		assert!(text(&screen).concat().contains("Last heard: Open"));
		assert_eq!((places.options, places.asked), (vec![], None));
	}

	/// Each place a click finds an option, with what the screen has there.
	fn clickable(screen: &Buffer, places: &Places) -> Vec<(usize, String)> {
		let read = |at: &Rect| {
			let cells = at.positions().map(|one| screen[one].symbol());
			cells.collect::<String>()
		};
		let options = places.options.iter();
		options.map(|(at, option)| (*option, read(at))).collect()
	}

	/// In an editor's side panel there is no room beside the list.
	#[test]
	fn the_details_open_beneath_the_row_in_a_narrow_terminal() {
		let mut state = view(contents());
		let (screen, places) = show(&mut state, &Looks::default(), (40, 20));
		assert!(!places.seen.is_side);
		assert!(!text(&screen).concat().contains("Stripe"));
		press(&mut state, KeyCode::Enter);
		let (screen, _) = show(&mut state, &Looks::default(), (40, 20));
		assert_eq!(
			text(&screen)[..13],
			[
				" Ledger  Al… [A 5] D 3  B 1  T 1  Th 0",
				" checkout                      2 ?  1 ●",
				"  S-4KT2  Dec 22",
				"   ? D-7QX1  Which payment provider",
				"             should we integrate first?",
				"   │   1  Stripe",
				"   │   2  Adyen",
				"   │   3  Both, behind one interface",
				"   │   4  Something else…",
				"   │",
				"   │  Raised by Claude in S-4KT2 \"Dec",
				"   │  22\", Dec 22",
				"   ? D-M3FA  Keep guest checkout?",
			]
		);
		assert!(text(&screen)[19].ends_with("? help   q quit"));
	}

	/// What the person was reading stays on the screen, whatever the settings
	/// and the width would have.
	#[test]
	fn a_key_switches_the_layout() {
		let shown = |state: &mut State, source: &str, width| {
			let (looks, _) = Looks::read(source, true);
			let (screen, places) = show(state, &looks, (width, 20));
			let text = text(&screen).concat();
			assert!(text.contains("Stripe"), "{text}");
			(places.seen.is_side, text.contains("v side by side"))
		};
		let mut state = view(contents());
		assert_eq!(shown(&mut state, "", 130), (true, false));
		press(&mut state, KeyCode::Char('v'));
		assert_eq!(shown(&mut state, "layout = \"side\"", 150), (false, true));
		press(&mut state, KeyCode::Char('v'));
		assert_eq!(shown(&mut state, "", 80), (true, false));
	}

	/// The person chooses the layout whatever the width.
	#[test]
	fn the_layout_can_be_set() {
		let is_side = |layout: &str, width| {
			let source = format!("layout = \"{layout}\"");
			let (looks, _) = Looks::read(&source, true);
			show(&mut view(contents()), &looks, (width, 20))
				.1
				.seen
				.is_side
		};
		assert!(is_side("side", 40) && !is_side("stacked", 200));
		assert!(is_side("auto", 100) && !is_side("auto", 99));
	}

	/// The person sets a color by a tag's name, and it must be on what the
	/// table in the design says.
	#[test]
	fn every_part_is_drawn_by_its_tag() {
		let (looks, color) = told_apart();
		let mut state = view(contents());
		press(&mut state, KeyCode::Char('s'));
		press(&mut state, KeyCode::Down);
		let (screen, _) = show(&mut state, &looks, (112, 24));
		for (words, tag) in [
			("Ledger  All", "top"),
			("checkout", "heading"),
			("2 ?  1 ●", "muted"),
			("S-4KT2  Dec", "muted"),
			("? D-7QX1", "decision"),
			("Which payment", "list"),
			("? D-M3FA", "selected"),
			("answered: Yes", "selected"),
			("● jira", "ticket"),
			("In Review", "muted"),
			("✓ D-1ZN4", "done"),
			("Meilisearch", "done"),
			("│", "border"),
			("You answered", "answered"),
			("Something else", "detail"),
			("1  Something", "heading"),
			("Raised by", "muted"),
			("1-9 answer", "keys"),
		] {
			assert_eq!(color_of(&screen, words), color(tag), "{words}");
		}
		press(&mut state, KeyCode::Char('r'));
		state.paste("Yes, keep it");
		state.notice = Some(("It went wrong.".to_owned(), true));
		let (screen, _) = show(&mut state, &looks, (112, 24));
		for (words, tag) in [
			("How is", "heading"),
			("Yes, keep it", "field"),
			("It went", "error"),
		] {
			assert_eq!(color_of(&screen, words), color(tag), "{words}");
		}
		// The selected row is marked to its end, not only under its words.
		let (screen, places) = show(&mut state, &Looks::default(), (112, 24));
		let y = places.rows.iter().position(|row| *row == Some(3));
		let y = u16::try_from(y.expect("it is shown")).expect("near") + 1;
		assert!((0..67).all(|x| screen[(x, y)].bg == Color::Cyan));
		assert!(screen[(68, y)].bg != Color::Cyan);
	}

	/// Titles and replies are anyone's text, and a terminal acts on some.
	#[test]
	fn nothing_in_the_ledger_reaches_the_terminal_but_as_plain_text() {
		let hostile = "\x1b]0;x\x07\x1b[2J支払い\u{202e}\r\n\t👨‍👩‍👧 \u{9b}31m end";
		let mut all = contents();
		all.items[0] =
			decision("D-\x1b[1m1", "S-4KT2", hostile, &[hostile; 12]);
		all.items[1] = with(all.items[1].clone(), Some(hostile), None);
		all.items[4] = with(all.items[4].clone(), None, Some(hostile));
		all.items[2] = ticket(hostile, hostile, "S-4KT2", hostile);
		all.topics[0].name = hostile.to_owned();
		all.sessions[0].name = hostile.to_owned();
		let mut state = view(all);
		press(&mut state, KeyCode::Char('s'));
		for size in [(112, 40), (60, 90), (21, 60)] {
			for row in 0..state.rows.len() {
				(state.selected, state.is_open) = (row, true);
				let (screen, _) = show(&mut state, &Looks::default(), size);
				let shown = text(&screen).concat();
				let is_acted_on = |c: char| c.is_control() || c == '\u{202e}';
				assert!(!shown.contains(is_acted_on), "{shown:?}");
				// Ratatui drops what it cannot draw, and would leave the rest
				// of a sequence standing there.
				let is_left = ["[2J", "0;x", "31m", "[1m"]
					.iter()
					.any(|rest| shown.contains(rest));
				assert!(!is_left, "{shown}");
			}
		}
	}

	/// The person may make the terminal any size, with anything open.
	#[test]
	fn it_draws_at_any_size() {
		let mut states: Vec<State> = Vec::new();
		for keys in ["", "?", "4", "r", "s"] {
			let mut state = view(contents());
			for key in keys.chars() {
				show(&mut state, &Looks::default(), (112, 24));
				press(&mut state, KeyCode::Char(key));
			}
			state.paste("a reply of some length\n\nand lines");
			states.push(state);
		}
		let mut asking = view(contents());
		asking.selected = 4;
		press(&mut asking, KeyCode::Char('d'));
		states.push(asking);
		states.push(State::new(None));
		let layouts = ["auto", "side", "stacked"];
		let looks = layouts.map(|layout| {
			Looks::read(&format!("layout = \"{layout}\""), true).0
		});
		for state in &mut states {
			for (n, size) in (1..130)
				.step_by(3)
				.flat_map(|wide| [1, 5, 6, 7, 9, 25].map(|high| (wide, high)))
				.enumerate()
			{
				state.is_open = n % 2 == 0;
				let long = "Something went wrong, at some length. ".repeat(3);
				state.notice = (n % 5 == 0).then_some((long, true));
				show(state, &looks[n % 3], size);
			}
		}
	}

	/// What is selected must be on the screen, wherever it is in the list.
	#[test]
	fn the_selected_row_is_always_in_view() {
		let mut all = contents();
		for n in 0..60 {
			let id = format!("D-{n:04}");
			all.items
				.push(decision(&id, "S-WW61", "One more?", &["Yes"]));
		}
		for (size, is_open) in [((112, 12), false), ((50, 12), true)] {
			let mut state = view(all.clone());
			let last = state.rows.len() - 1;
			for row in (0..=last).chain((0..=last).rev()) {
				(state.selected, state.is_open) = (row, is_open);
				let (_, places) = show(&mut state, &Looks::default(), size);
				assert!(places.rows.contains(&Some(row)), "{row}");
			}
		}
	}

	/// A long reply or a list of options may be taller than the terminal.
	#[test]
	fn long_details_can_be_read_to_their_end() {
		let mut all = contents();
		let many: Vec<String> = (0..40).map(|n| format!("Way {n}")).collect();
		let many: Vec<&str> = many.iter().map(String::as_str).collect();
		all.items[0] = decision("D-7QX1", "S-4KT2", "Which way?", &many);
		for size in [(112, 14), (50, 14)] {
			let mut state = view(all.clone());
			press(&mut state, KeyCode::Enter);
			let (screen, places) = show(&mut state, &Looks::default(), size);
			assert!(!text(&screen).concat().contains("Raised by"));
			for _ in 0..places.seen.further {
				press(&mut state, KeyCode::Down);
			}
			let (screen, _) = show(&mut state, &Looks::default(), size);
			assert!(text(&screen).concat().contains("Raised by"));
			assert_eq!(state.selected, 2);
			press(&mut state, KeyCode::Down);
			assert_eq!(state.selected, 3);
		}
	}

	/// The cursor is where the next character goes, on lines broken to fit.
	#[test]
	fn the_cursor_is_at_the_place_in_the_field() {
		let mut state = view(contents());
		press(&mut state, KeyCode::Char('r'));
		state.paste("one two three four five six\nab");
		let mut place = |keys: &[KeyCode]| {
			for key in keys {
				press(&mut state, *key);
			}
			let backend = TestBackend::new(24, 16);
			let mut terminal = Terminal::new(backend).expect("a screen");
			let drawn = terminal
				.draw(|frame| {
					draw(frame, frame.area(), &state, &Looks::default(), &[]);
				})
				.map(|_| ());
			drawn.expect("it draws");
			let at = terminal.backend().cursor_position();
			let line =
				text(terminal.backend().buffer())[usize::from(at.y)].clone();
			(line, at.x)
		};
		assert_eq!(place(&[]), (" ab".to_owned(), 3));
		assert_eq!(
			place(&[KeyCode::Up]),
			(" one two three four".to_owned(), 3)
		);
		assert_eq!(place(&[KeyCode::End]), (" five six".to_owned(), 9));
		assert_eq!(place(&[KeyCode::Left; 8]), (" five six".to_owned(), 1));
		let back = (" one two three four".to_owned(), 19);
		assert_eq!(place(&[KeyCode::Left]), back);
	}

	/// The person must learn why there is nothing, and what would help.
	#[test]
	fn with_nothing_to_show_it_says_why() {
		let words = |state: &mut State| {
			let (screen, _) = show(state, &Looks::default(), (80, 10));
			text(&screen).concat()
		};
		let mut state = State::new(None);
		assert!(words(&mut state).contains("There is no ledger yet."));
		state.take(Held::Unusable("The ledger has schema 3.".to_owned()));
		assert!(words(&mut state).contains("has schema 3."));
		let idle = ProjectSummary {
			root: ROOT.to_owned(),
			decisions: 0,
			tickets: 0,
			beads: 0,
			held: 0,
			left: 0,
			questions: 0,
			answers: 0,
		};
		state.take(Held::Ledger(vec![idle], Contents::default()));
		let said = words(&mut state);
		assert!(said.contains("Nothing is waiting here."), "{said}");
		assert!(said.contains("1 done; s shows them."), "{said}");
	}

	/// Two projects may have one name, and a person must tell them apart.
	#[test]
	fn projects_of_one_name_are_shown_by_their_folders() {
		let project = |root: &str| ProjectSummary {
			root: root.to_owned(),
			decisions: 1,
			tickets: 0,
			beads: 0,
			held: 0,
			left: 0,
			questions: 0,
			answers: 0,
		};
		let all = ["/a/app", "/b/app", "/b/other"].map(project).to_vec();
		let mut state = State::new(None);
		state.take(Held::Ledger(all, Contents::default()));
		let (screen, _) = show(&mut state, &Looks::default(), (60, 10));
		let lines = text(&screen);
		assert!(
			lines[1].starts_with(" /a/app") && lines[2].starts_with(" /b/app")
		);
		assert!(lines[3].starts_with(" other"));
	}

	/// A person changing colors sees at once what was not understood.
	#[test]
	fn mistakes_in_the_settings_are_told() {
		let source = "[colors]\nbordr = \"red\"\nfoo = 1";
		let (looks, mistakes) = Looks::read(source, true);
		let state = view(contents());
		let mut terminal =
			Terminal::new(TestBackend::new(80, 12)).expect("a screen");
		let drawn = terminal
			.draw(|frame| {
				draw(frame, frame.area(), &state, &looks, &mistakes);
			})
			.map(|_| ());
		drawn.expect("it draws");
		let line = &text(terminal.backend().buffer())[10];
		assert_eq!(
			line,
			" view.toml, line 2: there is no tag \"bordr\" (and 1 more)"
		);
	}

	/// The project with a batch on, two answers held in it, one of which no
	/// longer stands.
	fn in_a_batch() -> Contents {
		let mut contents = contents();
		contents.batch = Batch {
			is_on: true,
			held: 1,
		};
		let mut hold = |id: &str, stands: bool| {
			let item = contents.items.iter_mut().find(|one| one.id == id);
			if let Some(ItemKind::Decision { held, .. }) =
				item.map(|one| &mut one.kind)
			{
				let said = Said::Option("Adyen\nfirst".to_owned());
				*held = Some(HeldAnswer { said, stands });
			}
		};
		hold("D-7QX1", true);
		hold("D-K85J", false);
		contents
	}

	/// An answer that is held must not pass for one that was sent, nor one
	/// that will not be for one that will.
	#[test]
	fn a_batch_is_seen_for_what_it_is() {
		for size in [(120, 30), (70, 40)] {
			let mut state = view(in_a_batch());
			let (screen, _) = show(&mut state, &Looks::default(), size);
			let lines = text(&screen);
			assert_eq!(lines[1], " Batch on: 1 answer held · b sends it");
			let all = lines.join("\n");
			for words in [
				"✎ D-7QX1",
				"→ Adyen first",
				"? D-K85J",
				"not sent: Adyen first",
				"1 held, 0 left",
				"w take back",
				"b send",
			] {
				assert!(all.contains(words), "{words} in\n{all}");
			}
			press(&mut state, KeyCode::Enter);
			let (screen, _) = show(&mut state, &Looks::default(), size);
			let all = text(&screen).join("\n");
			assert!(all.contains("Your answer, held and not sent"), "{all}");
		}
	}

	/// The first line stays wherever the person goes, so that the mode is not
	/// forgotten, and there is none when it is off.
	#[test]
	fn the_batch_is_named_at_every_tier() {
		let mut state = view(in_a_batch());
		loop {
			let (screen, _) = show(&mut state, &Looks::default(), (90, 20));
			assert!(text(&screen)[1].starts_with(" Batch on: 1 answer held"));
			if state.place == Place::All {
				break;
			}
			press(&mut state, KeyCode::Char('u'));
		}
		let mut state = view(contents());
		let (screen, _) = show(&mut state, &Looks::default(), (90, 20));
		let all = text(&screen).join("\n");
		assert!(
			!all.contains("Batch on") && all.contains("b batch"),
			"{all}"
		);
	}

	/// It cannot be scrolled, and says how to quit at its end.
	#[test]
	fn every_key_has_room_on_a_common_screen() {
		let mut state = view(in_a_batch());
		press(&mut state, KeyCode::Char('?'));
		let (screen, _) = show(&mut state, &Looks::default(), (80, 24));
		let all = text(&screen).join("\n");
		for (key, does) in HELP {
			assert!(all.contains(key) && all.contains(does), "{key} in\n{all}");
		}
	}

	/// What is not named there is not known to be there to choose.
	#[test]
	fn leaving_names_every_choice_in_a_small_terminal() {
		let mut state = view(in_a_batch());
		press(&mut state, KeyCode::Char('q'));
		let (screen, _) = show(&mut state, &Looks::default(), (30, 10));
		let all = text(&screen).join("\n");
		for words in ["b send", "q keep", "esc stay", "later."] {
			assert!(all.contains(words), "{words} in\n{all}");
		}
	}

	/// A click goes by where things are drawn, and the line moves them down.
	#[test]
	fn rows_are_found_beneath_the_line_of_the_batch() {
		let mut state = view(in_a_batch());
		let (screen, places) = show(&mut state, &Looks::default(), (120, 30));
		let lines = text(&screen);
		for (y, row) in places.rows.iter().enumerate() {
			let Some(Row::Item(item)) = row.map(|at| &state.rows[at]) else {
				continue;
			};
			let line = &lines[usize::from(places.list.y) + y];
			if line.contains(" D-") {
				assert!(line.contains(&item.id), "{line}");
			}
		}
	}

	/// A question, by its ID and the topic it is in, with who said what on it
	/// how many seconds ago.
	fn asked(id: &str, topic: &str, said: &[(Speaker, &str, i64)]) -> Question {
		let at = |ago: i64| {
			let now = jiff::Timestamp::now().as_second();
			let at = jiff::Timestamp::from_second(now - ago);
			at.expect("it is near").to_string()
		};
		let last = said.last().expect("something is said").0;
		Question {
			id: id.to_owned(),
			topic: Some(topic.to_owned()),
			chat: None,
			said: said
				.iter()
				.map(|(who, words, ago)| Word {
					who: *who,
					words: (*words).to_owned(),
					is_asking: false,
					at: at(*ago),
				})
				.collect(),
			is_urgent: false,
			waits: last == Speaker::Person,
			is_new: last == Speaker::Agent,
			bead: None,
			plan_row: None,
			told_to: None,
			told: 0,
			is_told: false,
			is_held: false,
			created_at: at(said[0].2),
			closed_at: None,
		}
	}

	/// What the design shows, in the topic of the first mockup.
	fn with_questions() -> Contents {
		use Speaker::{Agent, Person};
		let urgent = Question {
			is_urgent: true,
			..asked(
				"Q-8MW1",
				"T-1",
				&[(Person, "Is the Windows build signed?", 65)],
			)
		};
		let bead = Question {
			bead: Some("hb-3fa".to_owned()),
			plan_row: Some("P-2 D".to_owned()),
			is_new: false,
			..asked(
				"Q-1TR7",
				"T-1",
				&[
					(Person, "Could the export take a date?", 90_000),
					(Agent, "It could.\nAs a bead.", 7300),
				],
			)
		};
		Contents {
			questions: vec![
				asked(
					"Q-4KD2",
					"T-1",
					&[(Person, "Why do we keep two copies?", 7300)],
				),
				urgent,
				bead,
				asked("Q-0LD5", "T-1", &[(Person, "Still there?", 200_000)]),
				asked(
					"Q-NEW1",
					"T-1",
					&[(Person, "Which one?", 90), (Agent, "The first.", 80)],
				),
			],
			..contents()
		}
	}

	/// The tab as the design has it: who waits, since when, and what became of
	/// one, whose bead is said with how it stands.
	#[test]
	fn the_questions_are_listed_with_how_each_stands() {
		let mut state = view(with_questions());
		state.pick(Tab::Questions);
		let (screen, _) = show(&mut state, &Looks::default(), (170, 14));
		let half = |line: String| -> String {
			line.split('│').next().unwrap_or_default().trim_end().into()
		};
		let all: Vec<String> = text(&screen).into_iter().map(half).collect();
		assert!(all[0].ends_with("[Threads 5, 1 new]"), "{}", all[0]);
		assert!(all[1].starts_with(" checkout"), "{all:#?}");
		assert!(all[1].ends_with("5 threads"), "{all:#?}");
		for (line, from, to) in [
			(2, "   ? Q-4KD2  Why do we keep two copies?", "waits · 2 h"),
			(3, "   ! Q-8MW1  Is the Windows build", "urgent · 1 min"),
			(
				4,
				"   ✓ Q-1TR7  Could the export",
				"answered · hb-3fa, in_progress · plan P-2 D · 2 h",
			),
			(5, "   ? Q-0LD5  Still there?", "waits · 2 days"),
			(6, "   ✓ Q-NEW1  Which one?", "new · answered · 1 min"),
		] {
			let line = &all[line];
			assert!(line.starts_with(from) && line.ends_with(to), "{line}");
		}
		let keys = all.last().expect("there are lines");
		let expected = " r reply   e edit   c close   ! make urgent   p make a bead   \
		                n ask";
		assert!(keys.starts_with(expected), "{keys}");
	}

	/// What waited too long is told by its color, and an urgent one too.
	#[test]
	fn a_question_that_waits_too_long_is_marked() {
		let mut state = view(with_questions());
		state.pick(Tab::Questions);
		let (looks, color) = told_apart();
		let (screen, _) = show(&mut state, &looks, (150, 14));
		assert_eq!(color_of(&screen, "waits · 2 days"), color("error"));
		assert_eq!(color_of(&screen, "! Q-8MW1"), color("error"));
		assert_eq!(color_of(&screen, "✓ Q-1TR7"), color("answered"));
		assert_eq!(color_of(&screen, "new · "), color("heading"));
	}

	/// Whoever wrote it, each message of a thread begins in the same color.
	#[test]
	fn the_messages_of_a_thread_begin_alike() {
		use Speaker::{Agent, Person};
		let said = [
			(Person, "Why?", 90),
			(Agent, "So.", 80),
			(Person, "Ah.", 70),
		];
		let mut state = view(Contents {
			questions: vec![asked("Q-THRD", "T-1", &said)],
			..contents()
		});
		state.pick(Tab::Questions);
		let row = |row: &Row| matches!(row, Row::Question(_));
		state.selected = state.rows.iter().position(row).expect("it is there");
		let (looks, color) = told_apart();
		let (screen, _) = show(&mut state, &looks, (150, 24));
		assert_eq!(color_of(&screen, "The agent, "), color("answered"));
		assert_eq!(color_of(&screen, "You, "), color("answered"));
	}

	/// Opened, it is whole: all that was said, and who will get what waits.
	#[test]
	fn a_question_is_read_whole_in_both_layouts() {
		for wide in [60, 150] {
			let mut state = view(with_questions());
			state.pick(Tab::Questions);
			let mut read = |id: &str| {
				let at = state.rows.iter().position(
					|row| matches!(row, Row::Question(one) if one.id == id),
				);
				state.selected = at.expect("it is listed");
				state.is_open = true;
				let (screen, _) =
					show(&mut state, &Looks::default(), (wide, 30));
				text(&screen).join("\n")
			};
			let all = read("Q-1TR7");
			for words in ["It could.", "As a bead.", "The agent, ", "Became"] {
				assert!(all.contains(words), "{wide}: {words} in\n{all}");
			}
			assert!(!all.contains("No chat that"), "{all}");
			let all = read("Q-0LD5");
			assert!(all.contains("It has waited for 2 days."), "{all}");
			assert!(all.contains("No chat that you use"), "{all}");
		}
	}

	/// Of a long thread the newest is read first, and beneath an answer a click
	/// begins the reply, once: while a field is open it would type the key.
	#[test]
	fn an_answer_is_replied_to_where_it_is_read() {
		use Speaker::{Agent, Person};
		let long = "a line of it\n".repeat(40) + "its end";
		for wide in [60, 150] {
			let mut state = view(Contents {
				questions: vec![asked(
					"Q-L0NG",
					"T-1",
					&[
						(Person, "Is it long?", 900),
						(Agent, &long, 800),
						(Person, "And now?", 700),
						(Agent, "Now it is short.", 600),
					],
				)],
				..contents()
			});
			state.pick(Tab::Questions);
			state.selected = state
				.rows
				.iter()
				.position(|row| matches!(row, Row::Question(_)))
				.expect("it is listed");
			state.is_open = true;
			let (screen, places) =
				show(&mut state, &Looks::default(), (wide, 24));
			let all = text(&screen).join("\n");
			assert!(all.contains("Now it is short."), "{wide}:\n{all}");
			let replies = |places: &Places| -> Vec<Rect> {
				let keys = places.keys.iter();
				let own = keys.filter(|it| it.1 == questions::REPLY);
				own.map(|it| it.0).collect()
			};
			// On the line of keys, and beneath the answer.
			let found = replies(&places);
			assert_eq!(found.len(), 2, "{wide}: {found:?}\n{all}");
			for at in found {
				let cells =
					(at.x..at.right()).map(|x| screen[(x, at.y)].symbol());
				assert_eq!(cells.collect::<String>(), questions::REPLY);
			}
			// What the person then scrolls to stays.
			state.scroll = 1;
			show(&mut state, &Looks::default(), (wide, 24));
			assert_eq!(state.scroll, 1);
			press(&mut state, KeyCode::Char('r'));
			assert!(matches!(&state.mode, Mode::Asking(asking, _)
				if asking.of.as_deref() == Some("Q-L0NG")));
			let (_, places) = show(&mut state, &Looks::default(), (wide, 24));
			assert_eq!(replies(&places), []);
		}
	}

	/// By a click on what is named there: each message, and all of them. While a
	/// field is open that does nothing.
	#[test]
	fn a_message_or_a_whole_thread_is_copied() {
		use Speaker::{Agent, Person};
		let said = [
			(Person, "Is it long?", 900),
			(Agent, "It is\nof two lines.", 800),
			(Person, "Thanks.", 700),
		];
		for wide in [60, 150] {
			let mut state = view(Contents {
				questions: vec![asked("Q-L0NG", "T-1", &said)],
				..contents()
			});
			state.pick(Tab::Questions);
			state.selected = state
				.rows
				.iter()
				.position(|row| matches!(row, Row::Question(_)))
				.expect("it is listed");
			state.is_open = true;
			let (screen, places) =
				show(&mut state, &Looks::default(), (wide, 30));
			let all = text(&screen).join("\n");
			let words = |at: Rect| -> String {
				(at.x..at.right())
					.map(|x| screen[(x, at.y)].symbol())
					.collect()
			};
			let which: Vec<usize> =
				places.copies.iter().map(|it| it.1).collect();
			assert_eq!(which, [0, 1, 2], "{wide}:\n{all}");
			for (at, which) in &places.copies {
				assert_eq!(words(*at), questions::COPY, "{wide}:\n{all}");
				let act = Act::Copy(said[*which].1.to_owned());
				assert_eq!(state.copy_message(*which), Some(act));
			}
			let mut keys = places.keys.iter();
			let whole = keys.find(|it| it.1 == questions::COPY_ALL);
			let (at, _, key) = whole.expect("it is named");
			assert_eq!(words(*at), questions::COPY_ALL, "{wide}:\n{all}");
			assert_eq!(places.guide.is_some(), wide == 60);
			let Some(Act::Copy(copied)) = state.key(*key) else {
				panic!("it is copied");
			};
			let blocks: Vec<&str> = copied.split("\n\n").collect();
			assert_eq!(blocks.len(), 3, "{copied}");
			let is_of = |at: usize, who: &str, words: &str| {
				blocks[at].starts_with(who)
					&& blocks[at].ends_with(&format!(":\n{words}"))
			};
			assert!(is_of(0, "You, ", said[0].1), "{copied}");
			assert!(is_of(1, "The agent, ", said[1].1), "{copied}");
			assert!(is_of(2, "You, ", said[2].1), "{copied}");
			press(&mut state, KeyCode::Char('r'));
			let (_, places) = show(&mut state, &Looks::default(), (wide, 30));
			assert_eq!(places.copies, []);
		}
	}

	/// The field says where a question goes, and what makes it urgent.
	#[test]
	fn the_field_of_a_question_says_its_topic() {
		let mut state = view(with_questions());
		press(&mut state, KeyCode::Char('n'));
		let (screen, _) = show(&mut state, &Looks::default(), (150, 14));
		let all = text(&screen).join("\n");
		let head = "Ask the agent, in topic checkout (! first: urgent)";
		assert!(all.contains(head), "{all}");
		assert!(all.contains("tab other topic"), "{all}");
		press(&mut state, KeyCode::Tab);
		let (screen, _) = show(&mut state, &Looks::default(), (150, 14));
		assert!(text(&screen).join("\n").contains("in topic search"));
	}
}
