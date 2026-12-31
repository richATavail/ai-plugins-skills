//! What the view shows, and what each key does to it. Nothing here draws or
//! touches the ledger: it is given what the ledger holds, and says what is to
//! be done with it.

use std::{
	cmp::Ordering,
	mem,
	rc::Rc,
	time::{Duration, Instant},
};

use ratatui::{
	buffer::Buffer,
	crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
	layout::Position,
};

use tool_screen::Unsent;

use self::questions::{Asking, Changing, Goes};
use super::{
	ask::Told,
	field::{Field, Laid},
};
use crate::{
	chats::Chat,
	item::{
		Batch, Contents, Item, ItemKind, Outcome, ProjectSummary, Question,
		Said, Settlement,
	},
	links::{self, Files},
	named::Place as FilePlace,
	store::Target,
	text::{named_after, now, plain, plain_line, trim},
	tracker::Ticket,
};

pub(crate) mod questions;

/// Where in the ledger the person is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Place {
	/// At every project.
	All,
	/// In a project, by its folder.
	Project(String),
	/// In a topic of a project, by its ID; `None` is what is in no topic.
	Topic(String, Option<String>),
	/// In a ledger session of a project, by its ID.
	Session(String, String),
}

impl Place {
	/// How many tiers down from every project it is.
	const fn tier(&self) -> usize {
		match self {
			Self::All => 0,
			Self::Project(_) => 1,
			Self::Topic(..) => 2,
			Self::Session(..) => 3,
		}
	}
}

impl Place {
	/// The project it is in.
	pub(crate) fn project(&self) -> Option<&str> {
		match self {
			Self::All => None,
			Self::Project(root)
			| Self::Topic(root, _)
			| Self::Session(root, _) => Some(root),
		}
	}
}

/// Whether an answer to a decision is held that would be sent.
pub(crate) fn is_held(item: &Item) -> bool {
	matches!(&item.kind, ItemKind::Decision { held: Some(held), .. }
		if held.stands)
}

/// How much is outstanding.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Count {
	/// Open decisions.
	pub(crate) decisions: usize,
	/// Open tickets, beads among them.
	pub(crate) tickets: usize,
	/// Of the tickets, how many are beads.
	pub(crate) beads: usize,
	/// Of the decisions, how many have an answer held in the batch.
	pub(crate) held: usize,
	/// Of the decisions, how many have no answer that stands, held or sent.
	pub(crate) left: usize,
	/// The person's questions for the agent that they have not closed.
	pub(crate) questions: usize,
	/// Of those, how many have an answer that is new to the person.
	pub(crate) answers: usize,
}

impl Count {
	/// Counts what is outstanding among some items.
	pub(crate) fn of<'a>(items: impl IntoIterator<Item = &'a Item>) -> Self {
		let mut count = Self::default();
		for item in items.into_iter().filter(|item| item.is_outstanding()) {
			match &item.kind {
				ItemKind::Decision { answer, .. } => {
					count.decisions += 1;
					if is_held(item) {
						count.held += 1;
					} else if answer.is_none() {
						count.left += 1;
					}
				}
				ItemKind::Ticket { .. } => {
					count.tickets += 1;
					count.beads += usize::from(item.is_bead());
				}
			}
		}
		count
	}

	/// Counts what is outstanding in a topic; `None` is what is in none.
	fn in_topic(contents: &Contents, topic: Option<&str>) -> Self {
		let is_in = |item: &&Item| {
			contents.sessions.iter().any(|session| {
				session.id == item.ledger_session
					&& session.topic.as_deref() == topic
			})
		};
		Self::of(contents.items.iter().filter(is_in))
			.with(questions::in_topic(contents, topic))
	}
}

/// Which items are shown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
	/// All of them.
	#[default]
	All,
	/// Decisions.
	Decisions,
	/// The tickets of `bd`.
	Beads,
	/// Those of every other tracker.
	Tickets,
	/// What the person asks the agent. Nothing waits on the person there, so
	/// it is not on the tab of all.
	Questions,
}

impl Tab {
	/// Each, as they stand beside each other.
	pub const ALL: [Self; 5] = [
		Self::All,
		Self::Decisions,
		Self::Beads,
		Self::Tickets,
		Self::Questions,
	];

	/// What it is called.
	#[must_use]
	pub const fn name(self) -> &'static str {
		match self {
			Self::All => "All",
			Self::Decisions => "Decisions",
			Self::Beads => "Beads",
			Self::Tickets => "Tickets",
			Self::Questions => "Threads",
		}
	}

	/// The word that names it on a command line.
	#[must_use]
	pub const fn word(self) -> &'static str {
		match self {
			Self::Questions => "threads",
			_ => self.name(),
		}
	}

	/// The one after it, or before it.
	fn next(self, is_back: bool) -> Self {
		let at = Self::ALL.iter().position(|one| *one == self);
		let by = if is_back { Self::ALL.len() - 1 } else { 1 };
		Self::ALL[(at.unwrap_or(0) + by) % Self::ALL.len()]
	}

	/// Whether an item is shown on it.
	fn has(self, item: &Item) -> bool {
		match self {
			Self::All => true,
			Self::Decisions => matches!(item.kind, ItemKind::Decision { .. }),
			Self::Beads => item.is_bead(),
			Self::Questions => false,
			Self::Tickets => {
				matches!(item.kind, ItemKind::Ticket { .. }) && !item.is_bead()
			}
		}
	}

	/// How many of these are its own.
	pub(crate) const fn of(self, count: Count) -> usize {
		match self {
			Self::All => count.decisions + count.tickets,
			Self::Decisions => count.decisions,
			Self::Beads => count.beads,
			Self::Tickets => count.tickets - count.beads,
			Self::Questions => count.questions,
		}
	}
}

/// What is outstanding in a project, by its summary.
pub(crate) const fn count_of(one: &ProjectSummary) -> Count {
	Count {
		decisions: one.decisions as usize,
		tickets: one.tickets as usize,
		beads: one.beads as usize,
		held: 0,
		left: 0,
		questions: one.questions as usize,
		answers: one.answers as usize,
	}
}

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Row {
	/// A project, with how much waits there.
	Project(ProjectSummary),
	/// A topic, by its ID; `None` is what is in no topic.
	Topic {
		/// Its ID.
		id: Option<String>,
		/// Its name.
		name: String,
		/// Whether it was put away.
		is_archived: bool,
		/// What is outstanding in it.
		count: Count,
	},
	/// A ledger session.
	Session {
		/// Its ID.
		id: String,
		/// Its name.
		name: String,
		/// What is outstanding in it.
		count: Count,
	},
	/// A decision or a ticket.
	Item(Box<Item>),
	/// A question of the person's for the agent.
	Question(Box<Question>),
}

/// What tells one row from every other, however the ledger changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Key {
	/// A project's folder.
	Project(String),
	/// A topic's ID.
	Topic(Option<String>),
	/// A ledger session's ID.
	Session(String),
	/// An item's name, which its tracker is part of.
	Item(String),
	/// A question's ID.
	Question(String),
}

impl Row {
	/// The row's key.
	fn key(&self) -> Key {
		match self {
			Self::Project(summary) => Key::Project(summary.root.clone()),
			Self::Topic { id, .. } => Key::Topic(id.clone()),
			Self::Session { id, .. } => Key::Session(id.clone()),
			Self::Item(item) => Key::Item(item.name()),
			Self::Question(question) => Key::Question(question.id.clone()),
		}
	}
}

/// What reading the ledger came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Held {
	/// There is none yet.
	Nothing,
	/// It cannot be shown, and this is why.
	Unusable(String),
	/// What it holds: every project, and all of the one that
	/// [`State::project`] names.
	Ledger(Vec<ProjectSummary>, Contents),
}

/// What the person writes in a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Writing {
	/// A reply to a decision.
	Reply,
	/// What was decided, which may be left empty.
	Resolution,
	/// Why it is dropped, which may be left empty.
	Reason,
}

/// How long after what is selected changed by itself a key does nothing to it:
/// the person may have pressed it for what was there before.
pub(crate) const SURPRISE: Duration = Duration::from_millis(700);

/// How long word of something gone wrong is kept whatever is pressed: keys may
/// have been waiting while the ledger was busy.
const KEPT: Duration = Duration::from_millis(1500);

/// An item that something is written or asked about, with its project: the
/// person may be shown another by then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct About {
	/// The project's folder.
	root: String,
	/// The item, as the person read it.
	pub(crate) item: Item,
}

/// What was typed and not saved.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Draft {
	/// The project's folder.
	root: String,
	/// The name of what it is for: an item's, or a question's.
	name: String,
	/// What it was for; `None` for a question's own words.
	writing: Option<Writing>,
	/// The message that it was typed to change; `None` for all else.
	before: Option<String>,
	/// The text.
	text: String,
}

impl Draft {
	/// Whether it was typed for this.
	fn is_for(&self, root: &str, name: &str, writing: Option<Writing>) -> bool {
		self.root == root && self.name == name && self.writing == writing
	}
}

/// What has the keyboard besides the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Mode {
	/// Nothing has.
	List,
	/// The list of keys is shown until any key.
	Help,
	/// A field is typed in, about the item.
	Writing(Box<About>, Writing, Field),
	/// A field is typed in, with words for the agent.
	Asking(Box<Asking>, Field),
	/// It is asked whether to make a bead of this question of the project's.
	Promoting(String, Box<Question>),
	/// It is asked whether to stop tracking the ticket.
	Untracking(Box<About>),
	/// It is asked whether to take back the answers held to these decisions of
	/// the project's.
	TakingBack(String, Vec<String>),
	/// It is asked which open chat gets decisions of one that is closed.
	Giving(Box<Giving>),
	/// It is asked which of these is to be opened.
	Choosing(Vec<End>),
	/// It is asked what to do with the answers held, before the view ends.
	Leaving,
}

/// Decisions of a closed chat's, and who may get them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Giving {
	/// The project's folder.
	pub(crate) root: String,
	/// The chat that asked.
	pub(crate) from: String,
	/// The decision that is selected.
	pub(crate) id: String,
	/// All that are open of that chat's, the selected one among them.
	pub(crate) all: Vec<String>,
	/// Whether all go, and not only the selected one.
	pub(crate) is_all: bool,
	/// The chats that are open, by the digits that choose them.
	pub(crate) chats: Vec<Chat>,
}

/// What a link leads to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum End {
	/// A web page, by its address.
	Web(String),
	/// A place in a file.
	File(FilePlace),
}

impl End {
	/// Its name for the person.
	pub(crate) fn shown(&self) -> String {
		match self {
			Self::Web(address) => links::Goal::address(address),
			Self::File(place) => place.shown(),
		}
	}
}

/// Something to be done to the ledger, or with the view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Act {
	/// To keep an answer to a decision of the project's, as the person read
	/// it: with when it had last been reworded.
	Answer(String, Box<Item>, Said, Option<String>),
	/// To settle a decision of the project's, as the person read it likewise.
	Settle(String, String, Settlement, Option<String>),
	/// To open a settled decision of the project's again.
	Reopen(String, String),
	/// To mark a ticket of the project's, by tracker and ID, as open or not.
	Mark(String, (String, String), bool),
	/// To stop tracking a ticket of the project's, by tracker and ID.
	Untrack(String, (String, String)),
	/// To move an item of the project's, by tracker and ID; then come its name,
	/// and what to say once it is there.
	Move(String, (String, String), Target, (String, String)),
	/// To hold the person's answers from now on, or to send those held and
	/// hold no more.
	Batch(bool),
	/// To take back the answers held to these decisions of the project's.
	TakeBack(String, Vec<String>),
	/// To give these decisions of the project's from one chat to another; then
	/// comes that one's name for the person.
	Give(String, Vec<String>, String, Chat, String),
	/// To put this text on the clipboard.
	Copy(String),
	/// To open what these texts of the project's lead to, or to ask which.
	Named(String, Vec<String>),
	/// To open this.
	Open(End),
	/// To put down a question of the project's: where it goes, its words, and
	/// whether it is urgent. Then comes who gets it, in a sentence.
	Ask(String, Goes, (String, bool), String),
	/// To write these words on a question of the project's; then comes who gets
	/// them.
	WriteOn(String, String, String, String),
	/// To change the last message on a question to these words; then comes who
	/// gets them.
	Change(Changing, String, String),
	/// To close a question of the project's.
	Close(String, String),
	/// To have a question that was written to one chat go by its topic; then
	/// comes who gets it.
	Free(String, String, String),
	/// To mark a question of the project's as urgent or not, and what to say
	/// then.
	Urgent(String, String, bool, String),
	/// To note that the person has seen this many words of a question's.
	See(String, String, usize),
	/// To make a bead of a question of the project's.
	Promote(String, Box<Question>),
	/// To send the answers held, and then end the view.
	SendAndQuit,
	/// To end the view.
	Quit,
}

/// What an act came to, in words for the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Done {
	/// It was done.
	Yes(String),
	/// The item of this name was moved.
	Moved(String, String),
	/// It was not, and what they typed for it is kept.
	No(String),
	/// The message that was being changed can be changed no more: an agent was
	/// given it.
	Given,
	/// It was done, and there is nothing to say of it.
	Quietly,
}

/// What the last drawing showed, which the next key goes by.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Seen {
	/// Whether the details are beside the list.
	pub(crate) is_side: bool,
	/// How many lines of the list there is room for.
	pub(crate) page: usize,
	/// The first line of the list that is shown.
	pub(crate) top: usize,
	/// How far the details can be scrolled.
	pub(crate) further: usize,
	/// How far down in them the newest of what was said on a question begins.
	pub(crate) newest: usize,
	/// Where the text of a field is.
	pub(crate) field: Laid,
}

/// The view, but for how it looks.
#[derive(Debug)]
pub(crate) struct State {
	/// Whether foreman's view opened this one, and is waited for to come back.
	pub(crate) is_from_foreman: bool,
	/// Whether it is a part of another program's view, and of one project alone.
	pub(crate) is_built_in: bool,
	/// Where it was when the first key was pressed.
	came_to: Option<Place>,
	/// Where the person is.
	pub(crate) place: Place,
	/// What the ledger holds.
	pub(crate) held: Held,
	/// Which items are shown.
	pub(crate) tab: Tab,
	/// The rows of the list.
	pub(crate) rows: Vec<Row>,
	/// How much is left out of the list for being done.
	pub(crate) hidden: usize,
	/// The selected row, by its place among them.
	pub(crate) selected: usize,
	/// Whether what is done is shown.
	pub(crate) shows_done: bool,
	/// Whether the person went into the selected item's details.
	pub(crate) is_open: bool,
	/// How far they are scrolled.
	pub(crate) scroll: usize,
	/// What has the keyboard.
	pub(crate) mode: Mode,
	/// What there is to tell the person, and whether something went wrong.
	pub(crate) notice: Option<(String, bool)>,
	/// When that was said.
	noticed: Option<Instant>,
	/// Why the ledger cannot be read for the moment.
	pub(crate) trouble: Option<String>,
	/// What was selected before the ledger could not be shown.
	missed: Option<Key>,
	/// When what is selected last changed without the person's doing.
	surprised: Option<Instant>,
	/// Whether a click on an option was just refused, as they had just moved.
	pub(crate) is_refused: bool,
	/// What the last drawing showed the details of.
	drawn: Option<Key>,
	/// What the tracker said of the selected ticket.
	pub(crate) told: Option<Rc<Told>>,
	/// The files that the selected item names, as far as they were found by now.
	pub(crate) files: Files,
	/// Whether the details are beside the list, where the person said so with a
	/// key; else the settings and the width decide.
	pub(crate) is_side: Option<bool>,
	/// Whether a project shows its topics only.
	pub(crate) is_folded: bool,
	/// The row of the plan that the person goes to, in a view that has it.
	pub(crate) to_plan_row: Option<String>,
	/// What the last drawing showed.
	seen: Seen,
	/// What was typed and put aside.
	drafts: Vec<Draft>,
	/// The item held to be moved, until it is put down.
	pub(crate) moving: Option<Box<About>>,
	/// When the last one was.
	moved: Option<Instant>,
	/// Whether the place's contents are yet to be read for the first time.
	is_awaited: bool,
	/// What the person has just turned the batch to, until that is read.
	switched: Option<bool>,
	/// The decisions with a held answer that would be sent, each by its
	/// project's folder and its ID: in every project.
	pub(crate) standing: Vec<(String, String)>,
	/// The Claude chats that are open in the project.
	pub(crate) chats: Vec<Chat>,
	/// The questions of which a bead is being made, each by its project's
	/// folder and its ID.
	making: Vec<(String, String)>,
}

/// The tracker and ID that name a ticket.
fn ticket_key(item: &Item) -> Option<(String, String)> {
	match &item.kind {
		ItemKind::Ticket { tracker, .. } => {
			Some((tracker.clone(), item.id.clone()))
		}
		ItemKind::Decision { .. } => None,
	}
}

/// What the keys of an item go by, as it was read: when it had last been
/// reworded, and whether it is still open. `o` opens a file or the item again.
fn as_read(item: &Item) -> (Option<String>, bool) {
	(read_at(item), item.is_outstanding())
}

/// When a decision had last been reworded, as this item was read.
fn read_at(item: &Item) -> Option<String> {
	match &item.kind {
		ItemKind::Decision { edited_at, .. } => edited_at.clone(),
		ItemKind::Ticket { .. } => None,
	}
}

/// A project's name: its folder's.
pub(crate) fn project_name(root: &str) -> &str {
	let name = root.trim_end_matches('/').rsplit('/').next();
	name.filter(|name| !name.is_empty()).unwrap_or(root)
}

/// The items of one ledger session as they are listed: open decisions, then
/// open tickets, and what is done last, each the newest first.
fn in_session<'a>(contents: &'a Contents, session: &str) -> Vec<&'a Item> {
	let mut items: Vec<&Item> = contents
		.items
		.iter()
		.filter(|item| item.ledger_session == session)
		.collect();
	// They come the newest first, and sorting keeps that.
	items.sort_by_key(|item| {
		let is_ticket = matches!(item.kind, ItemKind::Ticket { .. });
		(!item.is_outstanding(), is_ticket)
	});
	items
}

/// Rows being gathered, and how much was left out of them.
struct Gathering<'a> {
	/// The project's items.
	contents: &'a Contents,
	/// Which of them are wanted.
	tab: Tab,
	/// Whether an item is to be put into a topic, for which all are shown.
	is_moving: bool,
	/// Whether what is done is wanted.
	shows_done: bool,
	/// The rows.
	rows: Vec<Row>,
	/// How many were left out.
	hidden: usize,
}

impl Gathering<'_> {
	/// Adds what a ledger session holds.
	fn items(&mut self, session: &str) {
		let all = in_session(self.contents, session);
		for item in all.into_iter().filter(|item| self.tab.has(item)) {
			if self.shows_done || item.is_outstanding() {
				self.rows.push(Row::Item(Box::new(item.clone())));
			} else {
				self.hidden += 1;
			}
		}
	}

	/// Adds the ledger sessions of a topic, each with what it holds. One with
	/// nothing to show is left out.
	fn sessions(&mut self, topic: Option<&str>) {
		for session in &self.contents.sessions {
			if session.topic.as_deref() != topic {
				continue;
			}
			let at = self.rows.len();
			self.items(&session.id);
			if self.rows.len() > at {
				let own = in_session(self.contents, &session.id);
				let row = Row::Session {
					id: session.id.clone(),
					name: session.name.clone(),
					count: Count::of(own),
				};
				self.rows.insert(at, row);
			}
		}
	}

	/// Adds a project's topics, and beneath each what it holds unless they
	/// are folded.
	fn topics(&mut self, is_folded: bool) {
		let mut topics: Vec<(Option<&str>, &str, bool)> = self
			.contents
			.topics
			.iter()
			.map(|one| (Some(one.id.as_str()), &*one.name, one.is_archived))
			.collect();
		topics.push((None, "Unsorted", false));
		for (id, name, is_archived) in topics {
			let count = Count::in_topic(self.contents, id);
			if is_archived && !self.shows_done {
				self.hidden += 1;
				continue;
			}
			// Beneath a tab only what has something for it is worth a row.
			let at = self.rows.len();
			let is_all = self.tab == Tab::All || self.is_moving;
			if !is_all && !self.shows_done && self.tab.of(count) == 0 {
				continue;
			}
			self.rows.push(Row::Topic {
				id: id.map(str::to_owned),
				name: name.to_owned(),
				is_archived,
				count,
			});
			if !is_folded {
				self.sessions(id);
				if !is_all && self.rows.len() == at + 1 {
					self.rows.pop();
				}
			}
		}
	}
}

impl State {
	/// A view that opens at a project, or at every one.
	pub(crate) fn new(project: Option<String>) -> Self {
		Self {
			is_from_foreman: false,
			is_built_in: false,
			came_to: None,
			place: project.map_or(Place::All, Place::Project),
			held: Held::Nothing,
			tab: Tab::All,
			rows: Vec::new(),
			hidden: 0,
			selected: 0,
			shows_done: false,
			is_open: false,
			scroll: 0,
			mode: Mode::List,
			notice: None,
			noticed: None,
			trouble: None,
			missed: None,
			surprised: None,
			is_refused: false,
			told: None,
			files: Files::new(),
			drawn: None,
			is_side: None,
			is_folded: true,
			seen: Seen::default(),
			drafts: Vec::new(),
			moving: None,
			moved: None,
			is_awaited: true,
			to_plan_row: None,
			switched: None,
			standing: Vec::new(),
			chats: Vec::new(),
			making: Vec::new(),
		}
	}

	/// Makes it a part of foreman's view.
	pub(crate) const fn build_in(&mut self) {
		(self.is_from_foreman, self.is_built_in) = (true, true);
	}

	/// The project whose contents are to be read.
	pub(crate) fn project(&self) -> Option<&str> {
		self.place.project()
	}

	/// What the project the person is in holds.
	pub(crate) const fn contents(&self) -> Option<&Contents> {
		match &self.held {
			Held::Ledger(_, contents) => Some(contents),
			Held::Nothing | Held::Unusable(_) => None,
		}
	}

	/// Whether answers are held, and how many are, in every project.
	pub(crate) fn batch(&self) -> Batch {
		self.contents().map(|all| all.batch).unwrap_or_default()
	}

	/// What is outstanding where the person is.
	pub(crate) fn waiting(&self) -> Count {
		let Held::Ledger(projects, contents) = &self.held else {
			return Count::default();
		};
		match &self.place {
			Place::All => {
				let mut all = Count::default();
				for one in projects.iter().map(count_of) {
					all.decisions += one.decisions;
					all.tickets += one.tickets;
					all.beads += one.beads;
					all.questions += one.questions;
					all.answers += one.answers;
				}
				all
			}
			Place::Project(_) => {
				Count::of(&contents.items).with(&contents.questions)
			}
			Place::Topic(_, topic) => {
				Count::in_topic(contents, topic.as_deref())
			}
			Place::Session(_, id) => {
				let items = contents.items.iter();
				let own = items.filter(|item| item.ledger_session == *id);
				let mut sessions = contents.sessions.iter();
				let topic = sessions
					.find(|it| it.id == *id)
					.and_then(|it| it.topic.as_deref());
				Count::of(own).with(questions::in_topic(contents, topic))
			}
		}
	}

	/// The selected item, if an item is selected.
	pub(crate) fn item(&self) -> Option<&Item> {
		match self.rows.get(self.selected) {
			Some(Row::Item(item)) => Some(item),
			_ => None,
		}
	}

	/// Takes what the ledger holds now. What is selected and what is typed
	/// stay as they are, and so does what was shown when the ledger cannot be
	/// read for the moment.
	pub(crate) fn take(&mut self, held: Held) {
		let was_known =
			!self.is_awaited && matches!(self.held, Held::Ledger(..));
		let (place, was_empty) = (self.place.clone(), self.rows.is_empty());
		let was_on = self.batch().is_on;
		self.held = held;
		if let Held::Ledger(projects, contents) = &self.held {
			let is_gone = match &self.place {
				Place::All => false,
				Place::Project(root) => {
					!self.is_built_in
						&& !projects.iter().any(|one| one.root == *root)
				}
				Place::Topic(_, topic) => topic.as_ref().is_some_and(|id| {
					!contents.topics.iter().any(|one| one.id == *id)
				}),
				Place::Session(_, id) => {
					!contents.sessions.iter().any(|one| one.id == *id)
				}
			};
			if is_gone {
				self.place = match &self.place {
					Place::Topic(root, _) | Place::Session(root, _) => {
						Place::Project(root.clone())
					}
					Place::All | Place::Project(_) => Place::All,
				};
			}
		}
		let old = self.rows.get(self.selected).map(Row::key);
		let old = old.or_else(|| self.missed.take());
		let as_read = |state: &Self| {
			let question = state.question().map(questions::as_read);
			(state.item().map(as_read), question)
		};
		let read = as_read(self);
		self.gather();
		self.follow_hold();
		if self.rows.is_empty() {
			self.missed = old;
			self.select_first();
		} else if old.is_none() {
			self.select_first();
		} else {
			self.select(old.as_ref());
			let is_same = self.rows.get(self.selected).map(Row::key) == old;
			if !is_same || as_read(self) != read {
				self.surprised = Some(Instant::now());
			}
		}
		if matches!(self.held, Held::Ledger(..)) {
			self.is_awaited = false;
			// A key does something in an empty place too.
			let is_other =
				self.place != place || self.rows.is_empty() != was_empty;
			// Turned by another window, the key for it does the opposite now.
			let is_on = self.batch().is_on;
			let is_turned = is_on != was_on && self.switched != Some(is_on);
			if was_known && (is_other || is_turned) {
				self.surprised = Some(Instant::now());
			}
		}
	}

	/// Makes the rows anew.
	fn gather(&mut self) {
		(self.rows, self.hidden) = (Vec::new(), 0);
		let Held::Ledger(projects, contents) = &self.held else {
			return;
		};
		if self.place == Place::All {
			let mut shown: Vec<&ProjectSummary> = projects.iter().collect();
			if !self.shows_done {
				shown.retain(|one| self.tab.of(count_of(one)) > 0);
			}
			self.hidden = projects.len() - shown.len();
			shown.sort_by_cached_key(|one| {
				(project_name(&one.root).to_lowercase(), one.root.clone())
			});
			self.rows = shown.into_iter().cloned().map(Row::Project).collect();
			return;
		}
		let mut found = Gathering {
			contents,
			tab: self.tab,
			is_moving: self.moving.is_some(),
			shows_done: self.shows_done,
			rows: Vec::new(),
			hidden: 0,
		};
		if self.tab == Tab::Questions {
			found.questions_at(&self.place);
		} else {
			match &self.place {
				Place::All => {}
				Place::Project(_) => found.topics(self.folds()),
				Place::Topic(_, topic) => found.sessions(topic.as_deref()),
				Place::Session(_, id) => found.items(id),
			}
		}
		(self.rows, self.hidden) = (found.rows, found.hidden);
	}

	/// Selects the row of this key, or what took its place in the list, and
	/// closes the details when they are another's.
	fn select(&mut self, key: Option<&Key>) {
		let found = self.rows.iter().position(|row| Some(&row.key()) == key);
		if let Some(at) = found {
			self.selected = at;
			return;
		}
		self.selected = self.selected.min(self.rows.len().saturating_sub(1));
		self.close();
	}

	/// Selects the first item or question, which is what a person comes for, or
	/// the first row where there is none.
	fn select_first(&mut self) {
		let is_item =
			|row: &Row| matches!(row, Row::Item(_) | Row::Question(_));
		self.selected = self.rows.iter().position(is_item).unwrap_or(0);
		self.close();
	}

	/// Whether a project shows its topics only: not on a tab, which is picked
	/// for what is in them.
	pub(crate) fn folds(&self) -> bool {
		self.is_folded && self.tab == Tab::All
	}

	/// Shows the items of a tab. While one is being moved all stay, so that
	/// each place it can go to is there.
	pub(crate) fn pick(&mut self, tab: Tab) {
		if self.mode != Mode::List || self.moving.is_some() || tab == self.tab {
			return;
		}
		self.notice = None;
		self.tab = tab;
		let old = self.rows.get(self.selected).map(Row::key);
		self.gather();
		// A topic is on either, but the person comes here for the questions.
		let is_kept = tab != Tab::Questions
			&& self.rows.iter().any(|row| Some(row.key()) == old);
		if is_kept {
			self.select(old.as_ref());
		} else {
			self.select_first();
		}
	}

	/// Leaves the details.
	const fn close(&mut self) {
		self.is_open = false;
		self.scroll = 0;
	}

	/// How the key that leaves is named: by where it leads to.
	pub(crate) fn leaving(&self) -> &'static str {
		match (self.is_from_foreman, self.goes_back()) {
			(true, false) => "esc back to foreman",
			(true, true) => "q back to foreman",
			(false, _) => "q quit",
		}
	}

	/// Whether the details lie beneath their row, where they are left by a key
	/// of their own.
	const fn is_within(&self) -> bool {
		self.is_open && !self.seen.is_side
	}

	/// Whether Esc goes back within this view: out of the details, or up a tier.
	/// Opened from foreman, it goes no further up than where that led to.
	pub(crate) fn goes_back(&self) -> bool {
		// Until the person does something, they are where they came to.
		let start = self.came_to.as_ref().unwrap_or(&self.place);
		let top = if self.is_from_foreman {
			start.tier()
		} else {
			0
		};
		let top = top.max(self.least_tier());
		self.is_within() || self.place.tier() > top
	}

	/// The tier that it goes no further up than.
	fn least_tier(&self) -> usize {
		usize::from(self.is_built_in)
	}

	/// Notes where the person was when they first did something: a key or a
	/// click may lead on from there.
	fn sets_out(&mut self) {
		if self.came_to.is_none() {
			self.came_to = Some(self.place.clone());
		}
	}

	/// Esc, which goes back in every view alike: a step within this one, else
	/// to foreman's where that opened it.
	fn go_back(&mut self) -> Option<Act> {
		if self.is_within() {
			self.close();
		} else if self.goes_back() {
			self.up();
		} else if self.is_from_foreman {
			return self.list_key(KeyCode::Char('q'));
		}
		None
	}

	/// Takes note of what a drawing showed. Says whether the details lie
	/// elsewhere than was known: what the keys do goes by that, so it is to be
	/// drawn again.
	pub(crate) fn saw(&mut self, seen: Seen) -> bool {
		let is_other = self.seen.is_side != seen.is_side;
		self.seen = seen;
		let shown = (seen.is_side || self.is_open)
			.then(|| self.selected_key())
			.flatten();
		// Of a long thread the person reads what came last, once it comes up.
		let comes_up = shown.is_some() && shown != self.drawn;
		let is_moved = comes_up && self.question().is_some() && {
			let newest = seen.newest.min(seen.further);
			mem::replace(&mut self.scroll, newest) != newest
		};
		self.drawn = shown;
		self.scroll = self.scroll.min(seen.further);
		is_other || is_moved
	}

	/// The first line of the list that was shown last.
	pub(crate) const fn top(&self) -> usize {
		self.seen.top
	}

	/// Tells the person something.
	fn say(&mut self, words: impl Into<String>, is_error: bool) {
		self.notice = Some((words.into(), is_error));
		self.noticed = Some(Instant::now());
	}

	/// Tells of the decisions, by ID and with how each was settled if it was,
	/// that had an answer held to them. It is true too of one that was sent
	/// since the last read, as while the computer slept.
	pub(crate) fn tell_gone(&mut self, gone: &[(String, Option<Outcome>)]) {
		let answer = match gone.len() {
			0 => return,
			1 => "your answer to it is",
			_ => "your answers to them are",
		};
		let each: Vec<String> = gone
			.iter()
			.map(|(id, outcome)| match outcome {
				Some(outcome) => format!("{id} is {}", outcome.as_str()),
				None => format!("{id} is no longer in the ledger"),
			})
			.collect();
		self.say(
			format!("{}, so {answer} held no more.", each.join(", ")),
			true,
		);
	}

	/// Takes what an act came to.
	pub(crate) fn done(&mut self, done: Done) {
		self.switched = None;
		// What the person did to a question themselves is no surprise to them.
		if self.question().is_some() && !matches!(done, Done::No(_)) {
			self.surprised = None;
		}
		match done {
			Done::Yes(words) => {
				if let Some((root, name, writing, _)) = self.typing() {
					self.drafts
						.retain(|one| !one.is_for(&root, &name, writing));
					self.mode = Mode::List;
				}
				self.say(words, false);
			}
			Done::Moved(name, words) => {
				self.moving = None;
				// Followed to where it is now, if that is on the screen.
				let key = Key::Item(name);
				if self.rows.iter().any(|row| row.key() == key) {
					self.select(Some(&key));
					self.close();
				}
				self.surprised = None;
				self.moved = Some(Instant::now());
				self.say(words, false);
			}
			Done::No(words) => self.say(words, true),
			Done::Given => self.given_meanwhile(),
			Done::Quietly => {}
		}
	}

	/// Goes to a place whose rows are to be read, or are there already.
	fn go(&mut self, place: Place) {
		self.place = place;
		self.missed = None;
		self.gather();
		self.select_first();
	}

	/// Goes to an item of the project that is shown, by its name in the ledger,
	/// and opens its details, or says that there is none.
	///
	/// With the name of a topic that the item is in, the list is that topic's.
	pub(crate) fn show(&mut self, id: &str, topic: Option<&str>) {
		if self.show_question(id) {
			return;
		}
		let found = self.contents().and_then(|contents| {
			contents.items.iter().find(|item| item.name() == id)
		});
		let Some((item, root)) = found.cloned().zip(self.project()) else {
			self.say(format!("This project's ledger has no {id}."), true);
			return;
		};
		let root = root.to_owned();
		self.shows_done |= !item.is_outstanding();
		if !self.tab.has(&item) {
			self.tab = Tab::All;
		}
		let key = Key::Item(item.name());
		// On a tab the whole project's are one list, as foreman shows them.
		let topic = self
			.topic_of(&item)
			.filter(|it| topic == self.topic_name(it) && self.tab != Tab::All);
		self.go(if let Some(topic) = topic {
			Place::Topic(root, Some(topic))
		} else if self.tab == Tab::All {
			Place::Session(root, item.ledger_session)
		} else {
			Place::Project(root)
		});
		self.select(Some(&key));
		self.is_open = true;
	}

	/// Goes to an item as [`show`](Self::show) does, from wherever the person
	/// is by now. Esc then leads from there to where they came from.
	pub(crate) fn come_to(&mut self, id: &str, topic: Option<&str>) {
		self.put_aside();
		self.came_to = None;
		self.show(id, topic);
	}

	/// Every text that was typed and is not sent, with the name of the item that
	/// it was typed for.
	pub(crate) fn typed(&self) -> Vec<(String, String)> {
		let aside = self.drafts.iter();
		let aside = aside.map(|one| (one.name.clone(), one.text.clone()));
		let open = self.typing().filter(|(.., text)| !text.is_empty());
		let open = open.map(|(_, name, _, text)| (name, text.to_owned()));
		let mut all: Vec<_> = aside.chain(open).collect();
		all.sort();
		// The one being typed may lie aside too, as it was before.
		all.dedup();
		all
	}

	/// What was typed and is not sent.
	pub(crate) fn unsent(&self) -> Vec<Unsent> {
		let of = |project: &str, of: &str| Unsent {
			project: project.to_owned(),
			of: of.to_owned(),
		};
		let aside = self.drafts.iter().map(|one| of(&one.root, &one.name));
		let open = self.typing().filter(|(.., text)| !text.is_empty());
		let open = open.map(|(root, name, ..)| of(&root, &name));
		let all = aside.chain(open);
		let mut all: Vec<Unsent> = all.collect();
		// Several may be for one item.
		all.sort();
		all.dedup();
		all
	}

	/// How many decisions and tickets are open in the project; `None` while
	/// there is no ledger to be read.
	pub(crate) fn open_count(&self) -> Option<usize> {
		let count = Count::of(&self.contents()?.items);
		Some(Tab::All.of(count))
	}

	/// The ID of the topic an item is in.
	fn topic_of(&self, item: &Item) -> Option<String> {
		let mut sessions = self.contents()?.sessions.iter();
		sessions
			.find(|it| it.id == item.ledger_session)
			.and_then(|it| it.topic.clone())
	}

	/// The name of the topic with this ID.
	fn topic_name(&self, id: &str) -> Option<&str> {
		let mut topics = self.contents()?.topics.iter();
		topics.find(|it| it.id == id).map(|it| it.name.as_str())
	}

	/// Goes to the topic of this name in the project that is shown, where there
	/// is one.
	pub(crate) fn show_topic(&mut self, name: &str) {
		let found = self.contents().and_then(|contents| {
			contents.topics.iter().find(|it| it.name == name)
		});
		let id = found.map(|it| it.id.clone());
		if let Some((id, root)) = id.zip(self.project().map(str::to_owned)) {
			self.go(Place::Topic(root, Some(id)));
		} else {
			let words = format!("This project's ledger has no topic {name}.");
			self.say(words, true);
		}
	}

	/// Goes up a tier, to the row of what was left.
	fn up(&mut self) {
		if self.place.tier() <= self.least_tier() {
			return;
		}
		let (place, left) = match self.place.clone() {
			Place::All => return,
			Place::Project(root) => (Place::All, Key::Project(root)),
			Place::Topic(root, topic) => {
				(Place::Project(root), Key::Topic(topic))
			}
			Place::Session(root, id) => {
				let sessions = self.contents().map(|all| &all.sessions);
				let topic = sessions
					.and_then(|all| all.iter().find(|one| one.id == id))
					.and_then(|session| session.topic.clone());
				(Place::Topic(root, topic), Key::Session(id))
			}
		};
		self.place = place;
		self.gather();
		self.select_first();
		self.select(Some(&left));
	}

	/// Moves the selection by so many rows.
	fn move_by(&mut self, rows: isize) {
		let last = self.rows.len().saturating_sub(1);
		self.selected = self.selected.saturating_add_signed(rows).min(last);
		self.close();
	}

	/// Moves by a line: through the details when the person is in them and
	/// they go on that way, and else to the next row.
	fn step(&mut self, is_down: bool) {
		let is_more = if is_down {
			self.scroll < self.seen.further
		} else {
			self.scroll > 0
		};
		if self.is_open && is_more {
			self.scroll = if is_down {
				self.scroll + 1
			} else {
				self.scroll - 1
			};
		} else {
			self.move_by(if is_down { 1 } else { -1 });
		}
	}

	/// Goes into the selected row, or out of its details. Returns that an
	/// answer has been seen, where one was new.
	fn enter(&mut self) -> Option<Act> {
		let Some(root) = self.project().map(str::to_owned) else {
			if let Some(Row::Project(one)) = self.rows.get(self.selected) {
				self.place = Place::Project(one.root.clone());
				self.missed = None;
				self.is_awaited = true;
				// Its contents are yet to be read, and are not this one's.
				self.rows = Vec::new();
				if let Held::Ledger(_, contents) = &mut self.held {
					*contents = Contents {
						batch: contents.batch,
						..Contents::default()
					};
				}
			}
			return None;
		};
		match self.rows.get(self.selected) {
			Some(Row::Topic { id, .. }) => {
				self.go(Place::Topic(root, id.clone()));
			}
			Some(Row::Session { id, .. }) => {
				self.go(Place::Session(root, id.clone()));
			}
			Some(Row::Item(_)) => {
				self.is_open = !self.is_open;
				self.scroll = 0;
			}
			// Beside the list it is read already, and Enter only says so. One
			// that came while it was open has been read when it is left.
			Some(Row::Question(_)) => {
				if self.follow_plan() {
					return None;
				}
				self.is_open = !self.is_open;
				if !self.seen.is_side {
					self.scroll = 0;
				}
				return self.see();
			}
			Some(Row::Project(_)) | None => {}
		}
		None
	}

	/// The selected item, to write or ask about.
	fn about(&self) -> Option<Box<About>> {
		let (root, item) = (self.project()?.to_owned(), self.item()?.clone());
		Some(Box::new(About { root, item }))
	}

	/// Begins writing about the selected item, going on with what was typed
	/// for it before.
	fn write(&mut self, writing: Writing) {
		let Some(about) = self.about() else {
			return;
		};
		let text = self.draft(&about.root, &about.item.name(), Some(writing));
		self.mode = Mode::Writing(about, writing, Field::new(text));
	}

	/// What was typed for this and put aside; empty where nothing was.
	fn draft(
		&self,
		root: &str,
		name: &str,
		writing: Option<Writing>,
	) -> String {
		let mut drafts = self.drafts.iter();
		let found = drafts.find(|one| one.is_for(root, name, writing));
		found.map(|one| one.text.clone()).unwrap_or_default()
	}

	/// What is typed now: the project's folder, the name of what it is for, what
	/// it is to be for that, and the text; `None` while no field is open.
	fn typing(&self) -> Option<(String, String, Option<Writing>, &str)> {
		match &self.mode {
			Mode::Writing(about, writing, field) => Some((
				about.root.clone(),
				about.item.name(),
				Some(*writing),
				field.text(),
			)),
			Mode::Asking(asking, field) => {
				// A message that is not changed yet is nothing typed.
				let is_as_it_was =
					asking.before.as_deref() == Some(field.text());
				let text = if is_as_it_was { "" } else { field.text() };
				Some((asking.root.clone(), asking.name(), None, text))
			}
			_ => None,
		}
	}

	/// Leaves the field, keeping what is typed in it.
	fn put_aside(&mut self) {
		if let Some((root, name, writing, text)) = self.typing() {
			let text = text.to_owned();
			let before = match &self.mode {
				Mode::Asking(asking, _) => asking.before.clone(),
				_ => None,
			};
			self.drafts.retain(|one| !one.is_for(&root, &name, writing));
			if !text.is_empty() {
				self.drafts.push(Draft {
					root,
					name,
					writing,
					before,
					text,
				});
			}
		}
		self.mode = Mode::List;
	}

	/// The ticket whose details are on the screen, and whether the person opened
	/// them, which beside the list they need not.
	pub(crate) fn ticket_shown(&self) -> Option<(Ticket, bool)> {
		let item = self.item()?;
		let ItemKind::Ticket { tracker, url, .. } = &item.kind else {
			return None;
		};
		(self.seen.is_side || self.is_open).then_some(())?;
		let ticket = Ticket {
			root: self.project()?.to_owned(),
			tracker: tracker.clone(),
			id: item.id.clone(),
			url: url.clone(),
		};
		Some((ticket, self.is_open))
	}

	/// Puts the details beside the list, or beneath the row, whichever they are
	/// not now. What the person was reading is still on the screen after.
	fn switch_layout(&mut self) {
		let is_side = !self.seen.is_side;
		self.is_side = Some(is_side);
		// The next key may come before the next drawing.
		self.seen.is_side = is_side;
		let has_details = self.item().is_some() || self.question().is_some();
		self.is_open = !is_side && has_details;
		self.scroll = 0;
	}

	/// What the selected row is of.
	pub(crate) fn selected_key(&self) -> Option<Key> {
		self.rows.get(self.selected).map(Row::key)
	}

	/// Answers the selected decision with its option of this number, or opens
	/// a field for a reply with the number after the last.
	fn answer(&mut self, number: usize) -> Option<Act> {
		let item = self.item()?.clone();
		let ItemKind::Decision { options, .. } = &item.kind else {
			return None;
		};
		if !item.is_outstanding() {
			return None;
		}
		// What is not on the screen is not answered unread.
		if !self.seen.is_side && !self.is_open {
			self.is_open = true;
			return None;
		}
		// Nor is what will be there with the next drawing: keys may come
		// faster than a slow terminal draws.
		if self.drawn != self.selected_key() {
			return None;
		}
		let reply = reply_number(options);
		let at = match number.cmp(&reply) {
			Ordering::Less => number - 1,
			Ordering::Equal => options.len(),
			Ordering::Greater => return None,
		};
		self.choose(at)
	}

	/// Answers the selected decision with its option at this place, or opens a
	/// field for a reply at the one after the last.
	fn choose(&mut self, at: usize) -> Option<Act> {
		let item = self.item()?.clone();
		let ItemKind::Decision { options, .. } = &item.kind else {
			return None;
		};
		if !item.is_outstanding() {
			return None;
		}
		if at == options.len() {
			self.write(Writing::Reply);
			return None;
		}
		let said = Said::Option(options.get(at)?.clone());
		let root = self.project()?.to_owned();
		let seen = read_at(&item);
		Some(Act::Answer(root, Box::new(item), said, seen))
	}

	/// `r`: asks how the decision was resolved, or marks the ticket done.
	fn resolve(&mut self) -> Option<Act> {
		let item = self.item()?.clone();
		if !item.is_outstanding() {
			return None;
		}
		let Some(key) = ticket_key(&item) else {
			self.write(Writing::Resolution);
			return None;
		};
		if item.is_bead() {
			self.say("A bead is closed with bd, which speaks for it.", true);
			return None;
		}
		Some(Act::Mark(self.project()?.to_owned(), key, false))
	}

	/// `d`: asks why the decision is dropped, or whether to stop tracking the
	/// ticket.
	fn drop_it(&mut self) {
		let Some(item) = self.item().cloned() else {
			return;
		};
		if matches!(item.kind, ItemKind::Ticket { .. }) {
			if let Some(about) = self.about() {
				self.mode = Mode::Untracking(about);
			}
		} else if item.is_outstanding() {
			self.write(Writing::Reason);
		}
	}

	/// The texts of the selected item, in which files may be named.
	pub(crate) fn texts(&self) -> Vec<String> {
		if let Some(question) = self.question() {
			let said = question.said.iter();
			return said.map(|one| one.words.clone()).collect();
		}
		let Some(item) = self.item() else {
			return Vec::new();
		};
		let mut texts = vec![item.title.clone()];
		if let ItemKind::Decision {
			options,
			settlement,
			answer,
			..
		} = &item.kind
		{
			texts.extend(options.iter().cloned());
			let words = settlement.as_ref().and_then(|it| it.words.clone());
			texts.extend(words);
			let said = answer.as_ref().map(|it| it.said.text().to_owned());
			texts.extend(said);
		}
		if let Some(Told::Text(printed)) = self.told.as_deref() {
			texts.push(printed.text.clone());
		}
		texts
	}

	/// The same, with what else the details show of what somebody wrote: a
	/// ticket's address, and an answer that is held.
	fn all_texts(&self) -> Vec<String> {
		let mut texts = self.texts();
		match self.item().map(|item| &item.kind) {
			Some(ItemKind::Ticket { url, .. }) => texts.extend(url.clone()),
			Some(ItemKind::Decision {
				held: Some(held), ..
			}) => texts.push(held.said.text().to_owned()),
			_ => {}
		}
		texts
	}

	/// `y`: copies the newest message of a question, or all texts of an item.
	fn copy(&self) -> Option<Act> {
		let mut texts = self.texts();
		if self.question().is_some() {
			texts = texts.pop().into_iter().collect();
		}
		(!texts.is_empty()).then(|| Act::Copy(texts.join("\n")))
	}

	/// Copies one message of a thread, by its place among them.
	pub(crate) fn copy_message(&self, which: usize) -> Option<Act> {
		let one = self.question()?.said.get(which)?;
		Some(Act::Copy(one.words.clone()))
	}

	/// `Y`: copies a thread, each message under who said it and when; of
	/// anything else the same as `y`.
	fn copy_all(&self) -> Option<Act> {
		let Some(question) = self.question() else {
			return self.copy();
		};
		let said = question.said.iter();
		let said = said.map(|one| {
			format!("{}\n{}", questions::heading(one), one.words.trim_end())
		});
		Some(Act::Copy(said.collect::<Vec<_>>().join("\n\n")))
	}

	/// The field that is typed in, if one is open.
	const fn field(&self) -> Option<&Field> {
		match &self.mode {
			Mode::Writing(_, _, field) | Mode::Asking(_, field) => Some(field),
			_ => None,
		}
	}

	/// Where the last drawing put the text of a field.
	#[cfg(test)]
	pub(crate) const fn seen_field(&self) -> Laid {
		self.seen.field
	}

	/// The text that is marked in a field.
	pub(crate) fn marked_text(&self) -> Option<&str> {
		self.field()?.marked_text()
	}

	/// Shows on the screen what is marked in a field.
	pub(crate) fn show_marked(&self, screen: &mut Buffer) {
		if let Some(field) = self.field() {
			field.show_marked(screen, self.seen.field);
		}
	}

	/// Marks in a field up to where the mouse was dragged.
	pub(crate) fn drag_field(&mut self, at: Position) {
		if let Mode::Writing(_, _, field) | Mode::Asking(_, field) =
			&mut self.mode
		{
			field.drag(at, self.seen.field);
		}
	}

	/// The same texts as the screen shows them, but for how their lines are
	/// broken to fit.
	pub(crate) fn plain_texts(&self) -> Vec<String> {
		let texts = self.plain_whole().into_iter();
		texts.map(|it| links::laid(&it, &self.files).0).collect()
	}

	/// The same texts, without the signs behind links.
	pub(crate) fn plain_whole(&self) -> Vec<String> {
		self.all_texts().iter().map(|text| plain(text)).collect()
	}

	/// The key that opens what the selected item leads to, as it is named, if
	/// it may lead to anything by how its words are written.
	pub(crate) fn may_open(&self) -> Option<&'static str> {
		let texts = self.all_texts();
		let none = Files::new();
		if texts.iter().any(|text| links::has_any(text, &none)) {
			return Some("o open a link");
		}
		let mut words = texts.iter().flat_map(|it| it.split_whitespace());
		words
			.any(crate::named::may_be_one)
			.then_some("o open a file")
	}

	/// Asks which of these is to be opened, unless something else has the
	/// keyboard.
	pub(crate) fn choose_end(&mut self, ends: Vec<End>) {
		if self.mode == Mode::List {
			self.notice = None;
			self.mode = Mode::Choosing(ends);
		} else {
			let words = "It leads to several files: click on it again once \
			             you are done here, to pick one.";
			self.notice = Some((words.to_owned(), true));
		}
	}

	/// `o`: opens a file that is named, or again what is settled.
	fn reopen(&mut self) -> Option<Act> {
		if self.question().is_some() {
			let root = self.project()?.to_owned();
			return Some(Act::Named(root, self.all_texts()));
		}
		let item = self.item()?.clone();
		let root = self.project()?.to_owned();
		if item.is_outstanding() {
			return Some(Act::Named(root, self.all_texts()));
		}
		let Some(key) = ticket_key(&item) else {
			return Some(Act::Reopen(root, item.id));
		};
		if item.is_bead() {
			self.say("A bead is reopened with bd, which speaks for it.", true);
			return None;
		}
		Some(Act::Mark(root, key, true))
	}

	/// Where the held item would go from here; else why it cannot, in words for
	/// the person.
	pub(crate) fn target(&self) -> Result<Target, String> {
		let Some(about) = &self.moving else {
			return Err("Nothing is held to be moved.".to_owned());
		};
		let name = about.item.name();
		let Some(contents) = self.contents() else {
			return Err(format!(
				"The ledger cannot be read, so {name} cannot be moved now."
			));
		};
		if self.project() != Some(&*about.root) {
			let project = project_name(&about.root);
			return Err(format!(
				"{name} can only be moved within its project, {project}."
			));
		}
		let new = |topic: &Option<String>| Target::New {
			topic: topic.clone(),
			name: named_after(&now(), &about.item.title),
		};
		let target = match (self.rows.get(self.selected), &self.place) {
			(Some(Row::Topic { id, .. }), _) => new(id),
			(Some(Row::Session { id, .. }), _) => Target::Session(id.clone()),
			(Some(Row::Item(item)), _) => {
				Target::Session(item.ledger_session.clone())
			}
			// Nothing to select there: it goes into the place itself.
			(None, Place::Topic(_, topic)) => new(topic),
			(None, Place::Session(_, id)) => Target::Session(id.clone()),
			(Some(Row::Project(_) | Row::Question(_)), _)
			| (None, Place::All | Place::Project(_)) => {
				return Err(format!("Select where {name} is to go."));
			}
		};
		// Where it is by now, which may not be where it was when taken up.
		let is_there = contents.items.iter().any(|item| {
			item.name() == name
				&& target == Target::Session(item.ledger_session.clone())
		});
		if is_there {
			return Err(format!("{name} is in this session already."));
		}
		Ok(target)
	}

	/// What to say of an item that went there.
	fn told_of(&self, name: &str, target: &Target) -> String {
		let sessions = self.contents().map_or(&[][..], |all| &all.sessions);
		let topics = self.contents().map_or(&[][..], |all| &all.topics);
		let (session, topic) = match target {
			Target::Session(id) => {
				let session = sessions.iter().find(|one| one.id == *id);
				let named = session.map_or(&**id, |one| &*one.name);
				let topic = session.and_then(|one| one.topic.as_ref());
				(format!("\"{named}\" now"), topic)
			}
			Target::New { topic, .. } => {
				("a new session now".to_owned(), topic.as_ref())
			}
		};
		let topic =
			topic.and_then(|id| topics.iter().find(|one| one.id == *id));
		let topic = topic.map_or_else(
			|| "Unsorted".to_owned(),
			|topic| format!("topic \"{}\"", topic.name),
		);
		format!("{name} is in {session}, in {topic}.")
	}

	/// `m`: holds the selected item, or puts the one held where the person is.
	fn hold_or_move(&mut self) -> Option<Act> {
		let Some(about) = &self.moving else {
			self.moving = self.about();
			if self.moving.is_none() {
				self.say("Select a decision or ticket to move first.", true);
			}
			return None;
		};
		let (root, name) = (about.root.clone(), about.item.name());
		let key = ticket_key(&about.item)
			.unwrap_or_else(|| (String::new(), about.item.id.clone()));
		match self.target() {
			Ok(target) => {
				let words = self.told_of(&name, &target);
				Some(Act::Move(root, key, target, (name, words)))
			}
			Err(why) => {
				self.say(why, true);
				None
			}
		}
	}

	/// `x`: lets the held item go.
	fn let_go(&mut self) {
		if let Some(about) = self.moving.take() {
			let name = about.item.name();
			self.say(format!("{name} stays where it was."), false);
		}
	}

	/// `w`: takes back the answer held to the selected decision, whether or not
	/// it would still be sent, or asks whether to take back all that would be
	/// in the project, topic or session selected.
	fn take_back(&mut self) -> Option<Act> {
		let contents = self.contents()?;
		let held_in = |is_in: &dyn Fn(&str) -> bool| -> Vec<String> {
			let items = contents.items.iter();
			items
				.filter(|item| is_held(item) && is_in(&item.ledger_session))
				.map(|item| item.id.clone())
				.collect()
		};
		let (root, ids) = match self.rows.get(self.selected)? {
			Row::Question(_) => return None,
			Row::Project(one) => {
				let own =
					self.standing.iter().filter(|(at, _)| *at == one.root);
				(one.root.clone(), own.map(|(_, id)| id.clone()).collect())
			}
			Row::Item(item) => {
				let has_one = matches!(
					&item.kind,
					ItemKind::Decision { held: Some(_), .. }
				);
				let root = self.project()?.to_owned();
				return has_one
					.then(|| Act::TakeBack(root, vec![item.id.clone()]));
			}
			Row::Session { id, .. } => (
				self.project()?.to_owned(),
				held_in(&|session| session == id),
			),
			Row::Topic { id, .. } => {
				let is_in = |session: &str| {
					contents
						.sessions
						.iter()
						.any(|one| one.id == session && one.topic == *id)
				};
				(self.project()?.to_owned(), held_in(&is_in))
			}
		};
		if !ids.is_empty() {
			self.mode = Mode::TakingBack(root, ids);
		}
		None
	}

	/// Whether this is an open decision that a Claude chat asked which gives no
	/// sign of being open: an answer then reaches nobody for now.
	pub(crate) fn is_left(&self, item: &Item) -> bool {
		matches!(item.kind, ItemKind::Decision { .. })
			&& item.is_outstanding()
			&& item.raiser.is_claude()
			&& !self
				.chats
				.iter()
				.any(|it| it.gets_for(item.raiser.as_str()))
	}

	/// The open chats that the person uses. What they write goes to none in the
	/// background that they have not come to, but for the answers to what that
	/// one asked itself.
	pub(crate) fn used_chats(&self) -> impl Iterator<Item = &Chat> {
		self.chats.iter().filter(|it| it.is_attended)
	}

	/// How a chat is named for the person: its ledger session, and the topic
	/// that is in.
	pub(crate) fn chat_name(&self, session: Option<&str>) -> String {
		let Some(session) = session else {
			return "a chat that has recorded nothing yet".to_owned();
		};
		let contents = self.contents();
		let found = contents
			.and_then(|all| all.sessions.iter().find(|it| it.id == session));
		let Some(found) = found else {
			return session.to_owned();
		};
		let topics = contents.map(|all| &all.topics);
		let topic = topics.and_then(|all| {
			all.iter().find(|it| Some(&it.id) == found.topic.as_ref())
		});
		let topic = topic.map_or_else(String::new, |it| {
			format!(" in {}", plain_line(&it.name))
		});
		format!("{session} \"{}\"{topic}", plain_line(&found.name))
	}

	/// `g`: asks which open chat gets the selected decision, whose own is
	/// closed.
	fn give(&mut self) {
		let Some(item) = self.item().cloned() else {
			return;
		};
		if !self.is_left(&item) {
			return;
		}
		if self.used_chats().next().is_none() {
			self.say(
				"No Claude chat that you use is open in this project to give \
				 it to.",
				true,
			);
			return;
		}
		let Some(root) = self.project().map(str::to_owned) else {
			return;
		};
		let items = self.contents().map(|all| &all.items);
		let all = items
			.into_iter()
			.flatten()
			.filter(|it| it.raiser == item.raiser && self.is_left(it))
			.map(|it| it.id.clone())
			.collect();
		self.mode = Mode::Giving(Box::new(Giving {
			root,
			from: item.raiser.as_str().to_owned(),
			id: item.id,
			all,
			is_all: false,
			chats: self.used_chats().take(9).cloned().collect(),
		}));
	}

	/// Keeps to the held item as it is by now, whose title names a session made
	/// for it, and lets it go when its project does not have it any more.
	fn follow_hold(&mut self) {
		let Some(about) = &self.moving else {
			return;
		};
		if self.project() != Some(&*about.root) {
			return;
		}
		let Some(contents) = self.contents() else {
			return;
		};
		let name = about.item.name();
		let now = contents.items.iter().find(|item| item.name() == name);
		let now = now.cloned();
		if let (Some(item), Some(about)) = (now, &mut self.moving) {
			about.item = item;
			return;
		}
		self.moving = None;
		self.say(format!("{name} is not in the ledger any more."), true);
	}

	/// Shows other rows than before, keeping to the selected one.
	fn regather(&mut self) {
		let old = self.rows.get(self.selected).map(Row::key);
		self.gather();
		self.select(old.as_ref());
	}

	/// Does what a key pressed in the list does.
	fn list_key(&mut self, code: KeyCode) -> Option<Act> {
		self.sets_out();
		let page = isize::try_from(self.seen.page.max(2) - 1).unwrap_or(1);
		match code {
			KeyCode::Up | KeyCode::Char('k') => self.step(false),
			KeyCode::Down | KeyCode::Char('j') => self.step(true),
			KeyCode::PageUp => self.move_by(-page),
			KeyCode::PageDown => self.move_by(page),
			KeyCode::Home => self.move_by(isize::MIN),
			KeyCode::End => self.move_by(isize::MAX),
			KeyCode::Enter => return self.enter(),
			KeyCode::Esc => return self.go_back(),
			KeyCode::Backspace | KeyCode::Char('u') => self.up(),
			// Going back to what it is a part of leaves nothing.
			KeyCode::Char('q')
				if self.batch().held > 0 && !self.is_built_in =>
			{
				self.mode = Mode::Leaving;
			}
			KeyCode::Char('q') => return Some(Act::Quit),
			// By what is shown: another window may have pressed it already,
			// and then nothing is done twice.
			KeyCode::Char('b') if self.contents().is_some() => {
				let is_on = !self.batch().is_on;
				self.switched = Some(is_on);
				return Some(Act::Batch(is_on));
			}
			KeyCode::Char('w') => return self.take_back(),
			KeyCode::Char('g') if self.question().is_some() => {
				return self.free_question();
			}
			KeyCode::Char('g') => self.give(),
			KeyCode::Char('n') => self.ask(),
			KeyCode::Char('c') => return self.close_question(),
			KeyCode::Char('!') => return self.turn_urgent(),
			KeyCode::Char('e') => self.edit(),
			KeyCode::Char('y') => return self.copy(),
			KeyCode::Char('Y') => return self.copy_all(),
			KeyCode::Char('p') => self.ask_promotion(),
			KeyCode::Char('?') => self.mode = Mode::Help,
			KeyCode::Char('s') => {
				self.shows_done = !self.shows_done;
				self.regather();
			}
			// By their old names too, which nothing tells of any more.
			KeyCode::Char('>' | 'l') => self.pick(self.tab.next(false)),
			KeyCode::Char('<' | 'L') => self.pick(self.tab.next(true)),
			KeyCode::Char('i')
				if matches!(self.place, Place::Project(_))
					&& self.tab == Tab::All =>
			{
				self.is_folded = !self.is_folded;
				self.regather();
			}
			KeyCode::Char('v') => self.switch_layout(),
			KeyCode::Char('r') if self.question().is_some() => {
				self.reply();
			}
			KeyCode::Char('r') => return self.resolve(),
			KeyCode::Char('d') => self.drop_it(),
			KeyCode::Char('o') => return self.reopen(),
			KeyCode::Char('m') => {
				let act = self.hold_or_move();
				if self.moving.is_some() && self.tab != Tab::All {
					self.tab = Tab::All;
					self.regather();
				}
				return act;
			}
			KeyCode::Char('x') => self.let_go(),
			KeyCode::Char(digit @ '1'..='9') => {
				return self.answer(digit as usize - '0' as usize);
			}
			_ => {}
		}
		None
	}

	/// What the field's text is to do, when it can be sent.
	fn send(&mut self) -> Option<Act> {
		if matches!(self.mode, Mode::Asking(..)) {
			return self.send_question();
		}
		let Mode::Writing(about, writing, field) = &self.mode else {
			return None;
		};
		let About { root, item } = &**about;
		let text = trim(field.text()).to_owned();
		let settle = |outcome, text: String| {
			let words = Some(text).filter(|text| !text.is_empty());
			let settlement = Settlement { outcome, words };
			let seen = read_at(item);
			Some(Act::Settle(root.clone(), item.id.clone(), settlement, seen))
		};
		match writing {
			Writing::Resolution => settle(Outcome::Resolved, text),
			Writing::Reason => settle(Outcome::Dropped, text),
			Writing::Reply if text.is_empty() => {
				self.say("Write an answer, or press Esc to leave it.", true);
				None
			}
			Writing::Reply => {
				let seen = read_at(item);
				let said = Said::Reply(text);
				Some(Act::Answer(
					root.clone(),
					Box::new(item.clone()),
					said,
					seen,
				))
			}
		}
	}

	/// Does what a key pressed in a field does.
	fn field_key(&mut self, key: KeyEvent) -> Option<Act> {
		let is_new = matches!(&self.mode, Mode::Asking(asking, _) if asking.of.is_none());
		if is_new && key.code == KeyCode::Tab {
			self.next_topic();
			return None;
		}
		let (Mode::Writing(_, _, field) | Mode::Asking(_, field)) =
			&mut self.mode
		else {
			return None;
		};
		let breaks = KeyModifiers::ALT | KeyModifiers::SHIFT;
		match key.code {
			KeyCode::Enter if !key.modifiers.intersects(breaks) => {
				return self.send();
			}
			KeyCode::Esc => self.put_aside(),
			_ => return field.key(key, self.seen.field).map(Act::Copy),
		}
		None
	}

	/// Whether the person can have meant a key for what is selected now: not
	/// when that has only just changed by itself, nor when the key is held
	/// down, which would do the same to one item after another. Many terminals
	/// do not tell a held key from one pressed again, so each one refused has
	/// the next wait as long again.
	fn is_meant(&mut self, kind: KeyEventKind) -> bool {
		let since = self.surprised.map(|since| since.elapsed());
		if since.is_some_and(|since| since < SURPRISE) {
			let words = "The list changed just then, so nothing was done. \
			             Press it again if you mean this one.";
			self.say(words, true);
			self.surprised = Some(Instant::now());
			return false;
		}
		kind != KeyEventKind::Repeat
	}

	/// Whether a field is typed in.
	pub(crate) const fn is_writing(&self) -> bool {
		matches!(self.mode, Mode::Writing(..) | Mode::Asking(..))
	}

	/// Does what a key does, and returns what is to be done with the ledger.
	pub(crate) fn key(&mut self, key: KeyEvent) -> Option<Act> {
		let is_control = key.modifiers.contains(KeyModifiers::CONTROL);
		let is_marked = self.marked_text().is_some();
		if is_control && key.code == KeyCode::Char('c') && !is_marked {
			return Some(Act::Quit);
		}
		// Pressed once too often, or held down, it would take up what is
		// selected now, and what was said of the move would be gone.
		let is_just_moved =
			self.moved.is_some_and(|since| since.elapsed() < SURPRISE);
		if is_just_moved
			&& self.mode == Mode::List
			&& key.code == KeyCode::Char('m')
		{
			self.moved = Some(Instant::now());
			return None;
		}
		let is_kept =
			self.notice.as_ref().is_some_and(|(_, is_error)| *is_error)
				&& self.noticed.is_some_and(|since| since.elapsed() < KEPT);
		if !is_kept {
			self.notice = None;
		}
		match &self.mode {
			Mode::List if is_control => None,
			Mode::List => {
				let is_done_to_item = matches!(
					key.code,
					KeyCode::Char(
						'1'..='9'
							| 'r'
							| 'd'
							| 'o'
							| 'm'
							| 'w'
							| 'b'
							| 'g'
							| 'a'
							| 'c'
							| 'e'
							| '!'
							| 'p'
					)
				);
				if is_done_to_item && !self.is_meant(key.kind) {
					return None;
				}
				self.list_key(key.code)
			}
			Mode::Help => {
				self.mode = Mode::List;
				None
			}
			Mode::Writing(..) | Mode::Asking(..) => self.field_key(key),
			Mode::Promoting(root, question) => {
				let act = (key.code == KeyCode::Char('y'))
					.then(|| Act::Promote(root.clone(), question.clone()));
				self.mode = Mode::List;
				act
			}
			Mode::Untracking(about) => {
				let act = ticket_key(&about.item)
					.filter(|_| key.code == KeyCode::Char('y'))
					.map(|key| Act::Untrack(about.root.clone(), key));
				self.mode = Mode::List;
				act
			}
			Mode::TakingBack(root, ids) => {
				let act = (key.code == KeyCode::Char('y'))
					.then(|| Act::TakeBack(root.clone(), ids.clone()));
				self.mode = Mode::List;
				act
			}
			Mode::Giving(giving) => {
				let mut giving = giving.clone();
				if key.code == KeyCode::Char('a') && giving.all.len() > 1 {
					giving.is_all = !giving.is_all;
					self.mode = Mode::Giving(giving);
					return None;
				}
				self.mode = Mode::List;
				let KeyCode::Char(digit @ '1'..='9') = key.code else {
					return None;
				};
				let at = digit as usize - '1' as usize;
				let chat = giving.chats.get(at)?.clone();
				let name = self.chat_name(chat.session.as_deref());
				let ids = if giving.is_all {
					giving.all
				} else {
					vec![giving.id]
				};
				Some(Act::Give(giving.root, ids, giving.from, chat, name))
			}
			Mode::Choosing(ends) => {
				let end = match key.code {
					KeyCode::Char(digit @ '1'..='9') => {
						ends.get(digit as usize - '1' as usize)
					}
					_ => None,
				};
				let act = end.map(|end| Act::Open(end.clone()));
				if act.is_some() || key.code == KeyCode::Esc {
					self.mode = Mode::List;
				}
				act
			}
			Mode::Leaving => {
				self.mode = Mode::List;
				match key.code {
					KeyCode::Char('b') => Some(Act::SendAndQuit),
					KeyCode::Char('q') => Some(Act::Quit),
					_ => None,
				}
			}
		}
	}

	/// Takes a click where a field may be, and says whether one is there: the
	/// next character goes where it was.
	pub(crate) fn click_field(&mut self, at: Position) -> bool {
		match &mut self.mode {
			Mode::Writing(_, _, field) | Mode::Asking(_, field) => {
				field.click(at, self.seen.field)
			}
			_ => false,
		}
	}

	/// Takes text pasted, which only a field has a use for.
	pub(crate) fn paste(&mut self, text: &str) {
		if let Mode::Writing(_, _, field) | Mode::Asking(_, field) =
			&mut self.mode
		{
			field.insert(text);
		}
	}

	/// Takes a click on a row: it selects one, and goes into one selected. What
	/// is to be done then is as with the key.
	pub(crate) fn click(&mut self, row: usize) -> Option<Act> {
		if self.mode != Mode::List || row >= self.rows.len() {
			return None;
		}
		self.sets_out();
		self.notice = None;
		if row == self.selected {
			return self.enter();
		}
		self.selected = row;
		self.close();
		None
	}

	/// Takes a click on a tier's name in the trail, counted from every project
	/// down, and goes up to that tier. On the one the person is at it does
	/// nothing.
	pub(crate) fn click_trail(&mut self, tier: usize) {
		if self.mode != Mode::List {
			return;
		}
		self.sets_out();
		self.notice = None;
		while self.place.tier() > tier.max(self.least_tier()) {
			self.up();
		}
	}

	/// Takes a click on the option at this place of the selected decision, and
	/// returns what is to be done with the ledger.
	pub(crate) fn click_option(&mut self, at: usize) -> Option<Act> {
		if self.mode != Mode::List {
			return None;
		}
		self.notice = None;
		self.choose(at)
	}

	/// Takes a turn of the wheel, over the details or the list.
	pub(crate) fn wheel(&mut self, is_down: bool, is_detail: bool) {
		if self.mode != Mode::List {
			return;
		}
		// Beneath the row the details are in the list.
		let is_within = self.is_open && !self.seen.is_side;
		if is_detail || (is_within && self.seen.further > 0) {
			let scroll =
				self.scroll
					.saturating_add_signed(if is_down { 1 } else { -1 });
			self.scroll = scroll.min(self.seen.further);
		} else {
			self.move_by(if is_down { 1 } else { -1 });
		}
	}
}

/// How many of a decision's options have a digit: `9` is kept for a reply.
pub(crate) const NUMBERED: usize = 8;

/// The digit that opens a field for a reply: the one after the last option's.
pub(crate) fn reply_number(options: &[String]) -> usize {
	options.len().min(NUMBERED) + 1
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::item::{BEADS, HeldAnswer, Raiser, Session, Topic};

	/// The project of the tests.
	const ROOT: &str = "/work/app";

	/// A decision in a ledger session, with three options.
	fn decision(id: &str, session: &str) -> Item {
		Item {
			id: id.to_owned(),
			ledger_session: session.to_owned(),
			title: format!("What of {id}?"),
			raiser: Raiser::claude("chat"),
			created_at: "2026-12-22T12:00:00.000Z".to_owned(),
			settled_at: None,
			kind: ItemKind::Decision {
				held: None,
				options: ["One", "Two", "Three"].map(str::to_owned).to_vec(),
				settlement: None,
				answer: None,
				edited_at: Some("then".to_owned()),
				promoted_to: None,
			},
		}
	}

	/// A ticket of a tracker's in a ledger session.
	fn ticket(tracker: &str, id: &str, session: &str) -> Item {
		Item {
			title: format!("Do {id}"),
			kind: ItemKind::Ticket {
				tracker: tracker.to_owned(),
				status: "Open".to_owned(),
				url: None,
				reported_at: "2026-12-22T12:00:00.000Z".to_owned(),
			},
			..decision(id, session)
		}
	}

	/// The same item, done.
	fn done(item: Item) -> Item {
		Item {
			settled_at: Some("2026-12-22T13:00:00.000Z".to_owned()),
			..item
		}
	}

	/// A project with a topic, one put away, and a ledger session of each
	/// sort: in the topic, unsorted, finished, and in the topic put away.
	fn contents() -> Contents {
		let topic = |id: &str, name: &str, is_archived| Topic {
			id: id.to_owned(),
			name: name.to_owned(),
			is_archived,
		};
		let session = |id: &str, topic: Option<&str>| Session {
			id: id.to_owned(),
			name: "Dec 22".to_owned(),
			topic: topic.map(str::to_owned),
		};
		Contents {
			questions: Vec::new(),
			batch: Batch::default(),
			items: vec![
				ticket("jira", "P-1", "S-A"),
				decision("D-1", "S-A"),
				done(decision("D-2", "S-A")),
				decision("D-3", "S-B"),
				ticket(BEADS, "ab-1", "S-B"),
				done(ticket("jira", "P-2", "S-C")),
				decision("D-4", "S-D"),
			],
			topics: vec![
				topic("T-1", "checkout", false),
				topic("T-2", "old", true),
			],
			sessions: vec![
				session("S-A", Some("T-1")),
				session("S-B", None),
				session("S-C", None),
				session("S-D", Some("T-2")),
			],
		}
	}

	/// The ledger with some contents of the project's.
	fn held(contents: Contents) -> Held {
		let summary = |root: &str, decisions, tickets| ProjectSummary {
			root: root.to_owned(),
			decisions,
			tickets,
			beads: tickets / 2,
			held: 0,
			left: 0,
			questions: 0,
			answers: 0,
		};
		let projects = vec![
			summary(ROOT, 3, 2),
			summary("/work/idle", 0, 0),
			summary("/work/Alone", 1, 0),
		];
		Held::Ledger(projects, contents)
	}

	/// A view open at the project, all of it unfolded, with the details beside
	/// the list.
	fn view() -> State {
		let mut state = State::new(Some(ROOT.to_owned()));
		state.is_folded = false;
		state.take(held(contents()));
		state.saw(Seen {
			is_side: true,
			page: 10,
			..Seen::default()
		});
		state
	}

	/// The rows, each by what names it.
	fn rows(state: &State) -> Vec<String> {
		state
			.rows
			.iter()
			.map(|row| match row {
				Row::Project(one) => project_name(&one.root).to_owned(),
				Row::Topic { name, count, .. } => {
					format!("{name} {}?{}", count.decisions, count.tickets)
				}
				Row::Session { id, .. } => id.clone(),
				Row::Item(item) => item.name(),
				Row::Question(question) => question.id.clone(),
			})
			.collect()
	}

	/// Presses a key with nothing held.
	fn press(state: &mut State, code: KeyCode) -> Option<Act> {
		state.key(KeyEvent::from(code))
	}

	/// Presses a letter or digit.
	fn tap(state: &mut State, letter: char) -> Option<Act> {
		press(state, KeyCode::Char(letter))
	}

	/// Selects the row of this name.
	fn pick(state: &mut State, name: &str) {
		state.selected = rows(state)
			.iter()
			.position(|row| {
				row.split(' ').next_back() == Some(name) || row == name
			})
			.unwrap_or_else(|| panic!("no row {name}"));
		state.close();
		state.saw(state.seen);
	}

	/// An open chat of this ID.
	fn chat(id: &str, is_attended: bool) -> Chat {
		Chat {
			id: id.to_owned(),
			session: None,
			carries: Vec::new(),
			is_used: is_attended,
			used_at: 0,
			leads: false,
			works: Some(false),
			since: None,
			is_attended,
		}
	}

	/// An answer reaches such a chat all the same, so its own decisions are not
	/// left; but nobody else's is given to it.
	#[test]
	fn a_chat_in_the_background_is_given_no_decision_but_keeps_its_own() {
		let mut state = view();
		pick(&mut state, "D-1");
		state.chats = vec![chat("chat", false)];
		let item = state.item().expect("it is selected").clone();
		assert!(!state.is_left(&item));
		state.chats = vec![chat("worker", false)];
		assert!(state.is_left(&item));
		tap(&mut state, 'g');
		assert!(!matches!(state.mode, Mode::Giving(_)));
		state.chats.push(chat("theirs", true));
		tap(&mut state, 'g');
		let Mode::Giving(giving) = &state.mode else {
			panic!("it is asked which chat gets it");
		};
		let ids: Vec<&str> =
			giving.chats.iter().map(|it| it.id.as_str()).collect();
		assert_eq!(ids, ["theirs"]);
	}

	/// The name of the selected row.
	fn picked(state: &State) -> String {
		rows(state)[state.selected].clone()
	}

	/// Foreman opens the view at an item and on a tab of its own.
	#[test]
	fn an_item_is_gone_to_by_its_name_whatever_tab_is_picked() {
		let mut state = view();
		state.pick(Tab::Tickets);
		assert_eq!(rows(&state), ["checkout 1?1", "S-A", "jira P-1"]);
		state.show("jira P-1", None);
		assert_eq!(picked(&state), "jira P-1");
		assert!(state.is_open && state.tab == Tab::Tickets);
		assert_eq!(state.place, Place::Project(ROOT.to_owned()));
		state.show("ab-1", None);
		assert_eq!((&*picked(&state), state.tab), ("ab-1", Tab::All));
		state.show("D-9", None);
		let said = state.notice.expect("it is said");
		assert_eq!(said.0, "This project's ledger has no D-9.");
	}

	/// A person comes for what waits on them, wherever in the project it is.
	#[test]
	fn a_project_unfolds_to_what_is_outstanding() {
		let mut state = view();
		assert_eq!(
			rows(&state),
			[
				"checkout 1?1",
				"S-A",
				"D-1",
				"jira P-1",
				"Unsorted 1?1",
				"S-B",
				"D-3",
				"ab-1",
			]
		);
		assert_eq!(state.hidden, 3);
		assert_eq!(picked(&state), "D-1");
		tap(&mut state, 's');
		assert_eq!(
			rows(&state),
			[
				"checkout 1?1",
				"S-A",
				"D-1",
				"jira P-1",
				"D-2",
				"old 1?0",
				"S-D",
				"D-4",
				"Unsorted 1?1",
				"S-B",
				"D-3",
				"ab-1",
				"S-C",
				"jira P-2",
			]
		);
		assert_eq!((state.hidden, picked(&state)), (0, "D-1".to_owned()));
		tap(&mut state, 's');
		tap(&mut state, 'i');
		assert_eq!(rows(&state), ["checkout 1?1", "Unsorted 1?1"]);
	}

	/// Going up must lead back to where one came from.
	#[test]
	fn it_opens_at_a_decision_wherever_that_is() {
		for id in ["D-1", "D-2", "D-3", "D-4"] {
			let mut state = State::new(Some(ROOT.to_owned()));
			state.take(held(contents()));
			state.show(id, None);
			assert_eq!(picked(&state), id);
			assert!(state.is_open, "{id}");
		}
		// A ticket is none, and nothing of the view changes.
		for id in ["P-1", "D-9"] {
			let mut state = view();
			let before = rows(&state);
			state.show(id, None);
			assert_eq!(rows(&state), before);
			assert!(state.notice.as_ref().is_some_and(|(_, is_bad)| *is_bad));
		}
	}

	#[test]
	fn the_tiers_are_gone_through_and_back() {
		let mut state = view();
		pick(&mut state, "Unsorted 1?1");
		press(&mut state, KeyCode::Enter);
		assert_eq!(state.place, Place::Topic(ROOT.to_owned(), None));
		assert_eq!(rows(&state), ["S-B", "D-3", "ab-1"]);
		pick(&mut state, "S-B");
		press(&mut state, KeyCode::Enter);
		assert_eq!(rows(&state), ["D-3", "ab-1"]);
		press(&mut state, KeyCode::Backspace);
		assert_eq!(picked(&state), "S-B");
		tap(&mut state, 'u');
		assert_eq!(picked(&state), "Unsorted 1?1");
		tap(&mut state, 'u');
		assert_eq!(rows(&state), ["Alone", "app"]);
		assert_eq!((state.hidden, picked(&state)), (1, "app".to_owned()));
		tap(&mut state, 'u');
		assert_eq!(state.place, Place::All);
		pick(&mut state, "Alone");
		press(&mut state, KeyCode::Enter);
		// What was read is the other project's, and is not shown as this one's.
		assert_eq!(state.project(), Some("/work/Alone"));
		assert_eq!(rows(&state), [""; 0]);
	}

	/// Other programs write all the while. What the person is about to act on
	/// must not change under their finger.
	#[test]
	fn the_selection_stays_on_its_item_as_the_ledger_changes() {
		let mut state = view();
		pick(&mut state, "D-3");
		press(&mut state, KeyCode::Enter);
		let mut more = contents();
		more.items.insert(0, decision("D-9", "S-A"));
		state.take(held(more));
		assert_eq!((picked(&state), state.is_open), ("D-3".to_owned(), true));
		let mut fewer = contents();
		fewer.items.retain(|item| item.id != "D-3");
		state.take(held(fewer));
		// The next takes its place, without its details being opened.
		assert_eq!((picked(&state), state.is_open), ("ab-1".to_owned(), false));
	}

	/// The person may clear a topic or a project in the pane while it is open
	/// here.
	#[test]
	fn a_place_that_goes_leads_up() {
		let mut state = view();
		state.go(Place::Session(ROOT.to_owned(), "S-A".to_owned()));
		let mut fewer = contents();
		fewer.sessions.remove(0);
		state.take(held(fewer));
		assert_eq!(state.place, Place::Project(ROOT.to_owned()));
		state.take(Held::Ledger(Vec::new(), Contents::default()));
		assert_eq!(state.place, Place::All);
		state.take(Held::Unusable("Why.".to_owned()));
		assert_eq!(rows(&state), [""; 0]);
		assert_eq!(press(&mut state, KeyCode::Enter), None);
	}

	/// An option goes off as it is pressed, so it must be the one shown.
	#[test]
	fn a_digit_answers_with_the_option_it_stands_at() {
		let mut state = view();
		let act = tap(&mut state, '2').expect("it answers");
		let Act::Answer(root, item, said, seen) = act else {
			panic!("it is an answer");
		};
		assert_eq!((root.as_str(), item.id.as_str()), (ROOT, "D-1"));
		assert_eq!(said, Said::Option("Two".to_owned()));
		assert_eq!(seen.as_deref(), Some("then"));
		assert_eq!(tap(&mut state, '5'), None);
		assert_eq!(state.mode, Mode::List);
		tap(&mut state, 's');
		for other in ["D-2", "jira P-1", "S-A"] {
			pick(&mut state, other);
			assert_eq!(tap(&mut state, '1'), None, "{other}");
		}
	}

	/// Beneath the row, the options are not on the screen until it is opened.
	#[test]
	fn options_not_shown_are_shown_and_not_answered() {
		let mut state = view();
		state.saw(Seen::default());
		assert_eq!(tap(&mut state, '1'), None);
		assert!(state.is_open);
		// Keys may come faster than the terminal draws.
		assert_eq!(tap(&mut state, '1'), None);
		state.saw(state.seen);
		assert!(tap(&mut state, '1').is_some());
	}

	/// The same goes for another layout, and for another decision.
	#[test]
	fn options_not_drawn_yet_are_not_answered() {
		let mut state = view();
		state.saw(Seen::default());
		tap(&mut state, 'v');
		assert!(state.seen.is_side);
		assert_eq!(tap(&mut state, '1'), None);
		state.saw(state.seen);
		assert!(tap(&mut state, '1').is_some());
		pick(&mut state, "D-1");
		let first = state.selected;
		pick(&mut state, "D-3");
		state.saw(state.seen);
		state.selected = first;
		assert_eq!(tap(&mut state, '1'), None);
	}

	/// A list of options may be longer than there are digits, and a reply
	/// must still be possible.
	#[test]
	fn nine_is_kept_for_a_reply() {
		let options = |n: usize| vec![String::new(); n];
		let numbers = [0, 3, 8, 12].map(|n| reply_number(&options(n)));
		assert_eq!(numbers, [1, 4, 9, 9]);
	}

	/// Letters are letters in a field, whatever they do in the list.
	#[test]
	fn a_reply_is_typed_and_sent_whole() {
		let mut state = view();
		assert_eq!(tap(&mut state, '4'), None);
		assert_eq!(press(&mut state, KeyCode::Enter), None);
		assert!(state.notice.as_ref().is_some_and(|(_, is_error)| *is_error));
		for letter in "q2".chars() {
			tap(&mut state, letter);
		}
		let break_line = KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT);
		state.key(break_line);
		state.key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::CONTROL));
		state.paste("u\nd ");
		let act = press(&mut state, KeyCode::Enter);
		let Some(Act::Answer(_, _, Said::Reply(text), _)) = act else {
			panic!("it is a reply");
		};
		assert_eq!(text, "q2\n\nu\nd");
	}

	/// The agent may reword its question while the person writes. What they
	/// wrote took thought, and must not be lost with the refusal.
	#[test]
	fn what_is_typed_is_kept_until_it_is_saved() {
		let mut state = view();
		tap(&mut state, 'r');
		state.paste("Use it");
		state.take(held(Contents::default()));
		state.done(Done::No("It was reworded.".to_owned()));
		let Mode::Writing(_, _, field) = &state.mode else {
			panic!("the field stays");
		};
		assert_eq!(field.text(), "Use it");
		state.take(held(contents()));
		press(&mut state, KeyCode::Esc);
		assert_eq!(state.mode, Mode::List);
		// Reworded meanwhile, it is written about again as it now stands.
		let mut newer = contents();
		if let ItemKind::Decision { edited_at, .. } = &mut newer.items[1].kind {
			*edited_at = Some("since".to_owned());
		}
		state.take(held(newer));
		pick(&mut state, "D-1");
		// Some time after the change.
		state.surprised = None;
		tap(&mut state, 'r');
		let act = press(&mut state, KeyCode::Enter);
		let Some(Act::Settle(_, _, settlement, seen)) = act else {
			panic!("it is settled");
		};
		assert_eq!(settlement.words.as_deref(), Some("Use it"));
		assert_eq!(seen.as_deref(), Some("since"));
		state.done(Done::Yes("Resolved.".to_owned()));
		state.take(held(contents()));
		state.surprised = None;
		pick(&mut state, "D-1");
		// A reason to drop it is something else than how it was resolved.
		tap(&mut state, 'd');
		assert!(
			matches!(&state.mode, Mode::Writing(_, _, f) if f.text().is_empty())
		);
		press(&mut state, KeyCode::Esc);
		tap(&mut state, 'd');
		state.paste("No need");
		press(&mut state, KeyCode::Esc);
		tap(&mut state, 'd');
		let act = press(&mut state, KeyCode::Enter);
		let settlement = Settlement {
			outcome: Outcome::Dropped,
			words: Some("No need".to_owned()),
		};
		let expected = Act::Settle(
			ROOT.to_owned(),
			"D-1".to_owned(),
			settlement,
			Some("then".to_owned()),
		);
		assert_eq!(act, Some(expected));
		state.done(Done::Yes("Dropped.".to_owned()));
		assert_eq!(state.mode, Mode::List);
		pick(&mut state, "D-1");
		tap(&mut state, 'd');
		assert!(
			matches!(&state.mode, Mode::Writing(_, _, f) if f.text().is_empty())
		);
	}

	/// A person goes from one question to another and back before they are done
	/// with either.
	#[test]
	fn what_is_put_aside_is_kept_for_each_item_and_use() {
		let mut state = view();
		let typed = |state: &State| match &state.mode {
			Mode::Writing(_, _, field) => field.text().to_owned(),
			_ => panic!("the field is open"),
		};
		tap(&mut state, 'r');
		state.paste("long thought");
		press(&mut state, KeyCode::Esc);
		tap(&mut state, 'd');
		assert_eq!(typed(&state), "");
		press(&mut state, KeyCode::Esc);
		pick(&mut state, "D-3");
		tap(&mut state, 'r');
		assert_eq!(typed(&state), "");
		state.paste("other");
		state.done(Done::Yes("Resolved.".to_owned()));
		pick(&mut state, "D-1");
		tap(&mut state, 'r');
		assert_eq!(typed(&state), "long thought");
	}

	/// The ledger may be put back or made anew while a reply is typed.
	#[test]
	fn a_reply_goes_to_its_project_wherever_the_view_is_by_then() {
		let mut state = view();
		tap(&mut state, '4');
		state.paste("Both");
		state.take(Held::Ledger(Vec::new(), Contents::default()));
		assert_eq!(state.place, Place::All);
		let act = press(&mut state, KeyCode::Enter);
		assert!(matches!(act, Some(Act::Answer(root, ..)) if root == ROOT));
	}

	/// An agent settles the question in the moment the person presses a key
	/// for it, and the next question is in its place.
	#[test]
	fn a_key_does_nothing_to_what_has_just_taken_a_place() {
		let mut state = view();
		let mut fewer = contents();
		fewer.items.retain(|item| item.id != "D-1");
		pick(&mut state, "D-1");
		state.take(held(fewer.clone()));
		assert_eq!(picked(&state), "jira P-1");
		assert_eq!(tap(&mut state, 'r'), None);
		assert!(state.notice.is_some());
		// Nor when it would open a field or a question first, nor after a
		// move that was for the old list too.
		for letter in ['d', 'o', '1'] {
			press(&mut state, KeyCode::Down);
			press(&mut state, KeyCode::Up);
			assert_eq!(tap(&mut state, letter), None);
			assert_eq!(state.mode, Mode::List);
		}
		// Some time after, it is meant; and each refusal began that anew.
		let since = state.surprised.map(|since| since.elapsed());
		assert!(since.is_some_and(|since| since < SURPRISE / 2));
		state.surprised = Instant::now().checked_sub(SURPRISE);
		assert!(tap(&mut state, 'r').is_some());
	}

	/// The plugin may be upgrading the ledger, which cannot be shown meanwhile.
	/// The person's place in it is kept.
	#[test]
	fn the_selection_outlasts_a_ledger_away_for_a_moment() {
		let mut state = view();
		pick(&mut state, "D-3");
		state.take(Held::Unusable("Older.".to_owned()));
		state.take(Held::Nothing);
		state.take(held(contents()));
		assert_eq!(picked(&state), "D-3");
		state.take(Held::Nothing);
		let mut fewer = contents();
		fewer.items.retain(|item| item.id != "D-3");
		state.take(held(fewer));
		assert_eq!(tap(&mut state, '1'), None);
	}

	/// `o` opens a file that an open question names, and a settled question
	/// again: one that was settled just now is not opened by it.
	#[test]
	fn a_question_settled_just_now_is_not_opened_again() {
		let mut state = view();
		state.shows_done = true;
		state.regather();
		pick(&mut state, "D-1");
		let mut newer = contents();
		let item = newer.items.iter_mut().find(|item| item.id == "D-1");
		item.expect("it is there").settled_at = Some("now".to_owned());
		state.take(held(newer));
		assert_eq!(picked(&state), "D-1");
		assert_eq!(tap(&mut state, 'o'), None);
		assert!(state.notice.is_some());
	}

	/// The same goes for a question whose words changed as it was answered.
	#[test]
	fn a_key_does_nothing_to_a_question_just_reworded() {
		let mut state = view();
		let mut newer = contents();
		if let ItemKind::Decision { edited_at, .. } = &mut newer.items[1].kind {
			*edited_at = Some("since".to_owned());
		}
		state.take(held(contents()));
		assert!(tap(&mut state, '1').is_some());
		state.take(held(newer));
		assert_eq!(picked(&state), "D-1");
		assert_eq!(tap(&mut state, '1'), None);
	}

	/// A key held down would mark one ticket after another.
	#[test]
	fn a_key_held_down_acts_once() {
		let mut state = view();
		pick(&mut state, "jira P-1");
		let mut key = KeyEvent::from(KeyCode::Char('r'));
		assert!(state.key(key).is_some());
		key.kind = KeyEventKind::Repeat;
		assert_eq!(state.key(key), None);
		key.code = KeyCode::Down;
		state.key(key);
		assert_ne!(picked(&state), "jira P-1");
	}

	/// Keys pressed while the ledger was busy come right after the refusal.
	#[test]
	fn word_of_a_failure_outlasts_the_keys_already_pressed() {
		let mut state = view();
		state.done(Done::No("It was not saved.".to_owned()));
		press(&mut state, KeyCode::Down);
		assert!(state.notice.is_some());
		state.noticed = Instant::now().checked_sub(KEPT);
		press(&mut state, KeyCode::Down);
		assert_eq!(state.notice, None);
	}

	/// In a narrow panel the details are in the list, under the same wheel.
	#[test]
	fn the_wheel_scrolls_details_beneath_their_row() {
		let mut state = view();
		press(&mut state, KeyCode::Enter);
		state.saw(Seen {
			further: 1,
			..Seen::default()
		});
		state.wheel(true, false);
		state.wheel(true, false);
		assert_eq!((state.scroll, state.is_open), (1, true));
		assert_eq!(picked(&state), "D-1");
	}

	/// The words are the person's to leave out.
	#[test]
	fn a_decision_is_resolved_without_words_too() {
		let mut state = view();
		tap(&mut state, 'r');
		let act = press(&mut state, KeyCode::Enter);
		let Some(Act::Settle(_, _, settlement, _)) = act else {
			panic!("it is settled");
		};
		let expected = Settlement {
			outcome: Outcome::Resolved,
			words: None,
		};
		assert_eq!(settlement, expected);
	}

	/// A bead's standing is asked of `bd`, which would undo a mark made here.
	#[test]
	fn a_ticket_is_marked_but_a_bead_is_not() {
		let mut state = view();
		let mark = |id: &str, is_open| {
			let key = ("jira".to_owned(), id.to_owned());
			Some(Act::Mark(ROOT.to_owned(), key, is_open))
		};
		pick(&mut state, "jira P-1");
		// Of what is open, it is a file that is named which opens.
		let named = Act::Named(ROOT.to_owned(), vec!["Do P-1".into()]);
		assert_eq!(tap(&mut state, 'o'), Some(named));
		assert_eq!(tap(&mut state, 'r'), mark("P-1", false));
		pick(&mut state, "ab-1");
		assert_eq!(tap(&mut state, 'r'), None);
		assert!(state.notice.is_some());
		tap(&mut state, 's');
		pick(&mut state, "jira P-2");
		assert_eq!(tap(&mut state, 'r'), None);
		assert_eq!(tap(&mut state, 'o'), mark("P-2", true));
		pick(&mut state, "D-2");
		assert_eq!(tap(&mut state, 'd'), None);
		assert_eq!(state.mode, Mode::List);
		let reopen = Act::Reopen(ROOT.to_owned(), "D-2".to_owned());
		assert_eq!(tap(&mut state, 'o'), Some(reopen));
	}

	/// Untracking cannot be undone from here.
	#[test]
	fn untracking_takes_a_yes() {
		let mut state = view();
		pick(&mut state, "ab-1");
		tap(&mut state, 'd');
		assert_eq!(tap(&mut state, 'd'), None);
		assert_eq!(state.mode, Mode::List);
		tap(&mut state, 'd');
		let key = (BEADS.to_owned(), "ab-1".to_owned());
		let untrack = Act::Untrack(ROOT.to_owned(), key);
		assert_eq!(tap(&mut state, 'y'), Some(untrack));
		assert_eq!(state.mode, Mode::List);
	}

	/// What `m` asks for: the held item's key, where it goes, and the words.
	fn moved(act: Option<Act>) -> (String, Target, String) {
		match act {
			Some(Act::Move(root, (tracker, id), target, (name, words))) => {
				assert_eq!(root, ROOT);
				assert_eq!(name, [&*tracker, &*id].join(" ").trim_start());
				(id, target, words)
			}
			other => panic!("nothing is moved: {other:?}"),
		}
	}

	/// The held item goes where the person is by then.
	#[test]
	fn an_item_goes_where_m_is_pressed_again() {
		let into = |id: &str| Target::Session(id.to_owned());
		let mut state = view();
		pick(&mut state, "D-1");
		assert_eq!(tap(&mut state, 'm'), None);
		assert_eq!(state.moving.as_ref().map(|one| &*one.item.id), Some("D-1"));
		pick(&mut state, "S-B");
		let (id, target, words) = moved(tap(&mut state, 'm'));
		assert_eq!((&*id, target), ("D-1", into("S-B")));
		assert_eq!(words, "D-1 is in \"Dec 22\" now, in Unsorted.");
		pick(&mut state, "ab-1");
		assert_eq!(moved(tap(&mut state, 'm')).1, into("S-B"));

		let new = |topic: Option<&str>| {
			let title = "What of D-1?";
			(topic.map(str::to_owned), named_after(&now(), title))
		};
		for (row, topic, place) in [
			("checkout", Some("T-1"), "topic \"checkout\""),
			("Unsorted", None, "Unsorted"),
		] {
			state.selected = rows(&state)
				.iter()
				.position(|one| one.starts_with(row))
				.expect("the topic is there");
			let (_, target, words) = moved(tap(&mut state, 'm'));
			let (topic, name) = new(topic);
			assert_eq!(target, Target::New { topic, name });
			assert_eq!(
				words,
				format!("D-1 is in a new session now, in {place}.")
			);
		}
	}

	/// The place may have nothing in it to select.
	#[test]
	fn an_item_goes_into_an_empty_place_too() {
		let mut state = view();
		pick(&mut state, "D-1");
		tap(&mut state, 'm');
		state.go(Place::Session(ROOT.to_owned(), "S-C".to_owned()));
		assert_eq!(state.rows, []);
		let target = moved(tap(&mut state, 'm')).1;
		assert_eq!(target, Target::Session("S-C".to_owned()));
		let mut contents = contents();
		contents.topics.push(Topic {
			id: "T-3".to_owned(),
			name: "empty".to_owned(),
			is_archived: false,
		});
		state.take(held(contents));
		state.go(Place::Topic(ROOT.to_owned(), Some("T-3".to_owned())));
		assert_eq!(state.rows, []);
		let target = moved(tap(&mut state, 'm')).1;
		assert!(
			matches!(target, Target::New { topic: Some(id), .. } if id == "T-3")
		);
	}

	/// An ID is an item's in its own project only.
	#[test]
	fn where_an_item_cannot_go_it_stays_held() {
		let mut state = view();
		pick(&mut state, "S-A");
		assert_eq!(tap(&mut state, 'm'), None);
		let said = |state: &State| state.notice.clone().expect("it says why");
		assert_eq!(
			said(&state).0,
			"Select a decision or ticket to move first."
		);
		pick(&mut state, "D-1");
		tap(&mut state, 'm');
		for row in ["S-A", "jira P-1"] {
			pick(&mut state, row);
			assert_eq!(tap(&mut state, 'm'), None);
			assert_eq!(
				said(&state),
				("D-1 is in this session already.".to_owned(), true)
			);
		}
		for (_, project) in [(0, "all"), (1, "alone")] {
			while project == "all" && state.place != Place::All {
				tap(&mut state, 'u');
			}
			if project == "alone" {
				pick(&mut state, "Alone");
				press(&mut state, KeyCode::Enter);
				state.take(held(Contents::default()));
			}
			assert_eq!(tap(&mut state, 'm'), None);
			let words = "D-1 can only be moved within its project, app.";
			assert_eq!(said(&state).0, words);
			assert!(state.moving.is_some());
		}
	}

	/// Moving something is no reason to lose a hold by the way.
	#[test]
	fn an_item_is_held_until_it_is_put_down() {
		let mut state = view();
		pick(&mut state, "jira P-1");
		tap(&mut state, 'm');
		tap(&mut state, 'u');
		pick(&mut state, "app");
		press(&mut state, KeyCode::Enter);
		assert!(state.moving.is_some(), "its project is yet to be read");
		state.take(held(contents()));
		state.done(Done::Yes("Something else was done.".to_owned()));
		state.done(Done::No("The ledger is busy.".to_owned()));
		assert!(state.moving.is_some());

		let mut after = contents();
		after.items[0].ledger_session = "S-B".to_owned();
		state.take(held(after));
		state.done(Done::Moved("jira P-1".to_owned(), "There.".to_owned()));
		assert!(state.moving.is_none());
		assert_eq!(state.notice, Some(("There.".to_owned(), false)));
		assert_eq!(picked(&state), "jira P-1");
	}

	/// The hold ends by `x`, or with the item.
	#[test]
	fn x_lets_an_item_go() {
		let mut state = view();
		assert_eq!(tap(&mut state, 'x'), None);
		assert_eq!(state.notice, None, "nothing is held");
		pick(&mut state, "D-1");
		tap(&mut state, 'm');
		tap(&mut state, 'x');
		assert!(state.moving.is_none());
		assert_eq!(
			state.notice,
			Some(("D-1 stays where it was.".to_owned(), false))
		);

		tap(&mut state, 'm');
		let mut without = contents();
		without.items.retain(|item| item.id != "D-1");
		state.take(held(without));
		assert!(state.moving.is_none());
	}

	/// Nothing to select is something to put an item into, so a key is not
	/// meant for a list that has only just become empty, or been filled.
	#[test]
	fn an_item_is_not_put_where_the_list_just_changed() {
		let with = |change: &dyn Fn(&mut Contents)| {
			let mut all = contents();
			all.topics.push(Topic {
				id: "T-3".to_owned(),
				name: "empty".to_owned(),
				is_archived: false,
			});
			change(&mut all);
			held(all)
		};
		let nothing = |_: &mut Contents| {};
		let holding = |place: Place| {
			let mut state = view();
			state.take(with(&nothing));
			pick(&mut state, "D-1");
			tap(&mut state, 'm');
			state.go(place);
			state
		};
		let topic =
			|id: &str| Place::Topic(ROOT.to_owned(), Some(id.to_owned()));
		// The topic goes, and the view up to the project.
		let mut state = holding(topic("T-3"));
		assert!(state.target().is_ok(), "it could go there before");
		state.take(with(&|all| all.topics.retain(|one| one.id != "T-3")));
		assert_eq!(state.place, Place::Project(ROOT.to_owned()));
		assert_eq!(tap(&mut state, 'm'), None);
		assert!(state.moving.is_some());
		// An agent's item comes into the empty topic.
		let mut state = holding(topic("T-3"));
		state.take(with(&|all| all.sessions[1].topic = Some("T-3".to_owned())));
		assert_eq!(tap(&mut state, 'm'), None);
		// The last item there is settled.
		let mut state = holding(topic("T-2"));
		state.take(with(&|all| all.items.retain(|one| one.id != "D-4")));
		assert_eq!(state.rows, []);
		assert_eq!(tap(&mut state, 'm'), None);
		// What is read for the first time is no surprise.
		let mut state = holding(Place::Project(ROOT.to_owned()));
		tap(&mut state, 'u');
		pick(&mut state, "app");
		press(&mut state, KeyCode::Enter);
		state.take(with(&nothing));
		pick(&mut state, "S-B");
		assert!(tap(&mut state, 'm').is_some());
	}

	/// The new session keeps the title for good.
	#[test]
	fn a_held_item_is_known_as_it_is_by_now() {
		let mut state = view();
		pick(&mut state, "D-1");
		tap(&mut state, 'm');
		let mut reworded = contents();
		reworded.items[1].title = "Which one, then?".to_owned();
		state.take(held(reworded));
		let about = state.moving.as_ref().expect("it is held still");
		assert_eq!(about.item.title, "Which one, then?");
	}

	/// The key may be pressed twice, or be held down.
	#[test]
	fn a_second_m_takes_nothing_up_again() {
		let mut state = view();
		pick(&mut state, "D-1");
		tap(&mut state, 'm');
		state.done(Done::Moved("D-1".to_owned(), "There.".to_owned()));
		assert_eq!(tap(&mut state, 'm'), None);
		assert!(state.moving.is_none());
		assert_eq!(state.notice, Some(("There.".to_owned(), false)));
	}

	/// It is not the project that is wrong when nothing can be read.
	#[test]
	fn a_ledger_that_cannot_be_read_is_what_is_told_of() {
		let mut state = view();
		pick(&mut state, "D-1");
		tap(&mut state, 'm');
		state.take(Held::Unusable("It is of a newer kind.".to_owned()));
		let words = "The ledger cannot be read, so D-1 cannot be moved now.";
		assert_eq!(state.target(), Err(words.to_owned()));
	}

	/// In a field they are letters like any other.
	#[test]
	fn m_and_x_are_typed_in_a_field() {
		let mut state = view();
		pick(&mut state, "D-1");
		tap(&mut state, 'r');
		tap(&mut state, 'm');
		tap(&mut state, 'x');
		let Mode::Writing(_, _, field) = &state.mode else {
			panic!("no field is open");
		};
		assert_eq!(field.text(), "mx");
		assert!(state.moving.is_none());
	}

	/// Long details are read to their end before the next row is come to.
	#[test]
	fn arrows_go_through_open_details_and_on() {
		let mut state = view();
		press(&mut state, KeyCode::Enter);
		state.saw(Seen {
			further: 1,
			..Seen::default()
		});
		press(&mut state, KeyCode::Down);
		assert_eq!((picked(&state), state.scroll), ("D-1".to_owned(), 1));
		press(&mut state, KeyCode::Down);
		assert_eq!((picked(&state), state.scroll), ("jira P-1".to_owned(), 0));
		press(&mut state, KeyCode::End);
		assert_eq!(picked(&state), "ab-1");
		press(&mut state, KeyCode::Home);
		press(&mut state, KeyCode::Up);
		assert_eq!(state.selected, 0);
	}

	/// The mouse does what Enter does, on what is under it.
	#[test]
	fn a_click_selects_and_another_opens() {
		let mut state = view();
		state.click(6);
		assert_eq!((picked(&state), state.is_open), ("D-3".to_owned(), false));
		state.click(6);
		assert!(state.is_open);
		state.click(99);
		assert_eq!(picked(&state), "D-3");
		tap(&mut state, 'r');
		state.click(2);
		assert_eq!(picked(&state), "D-3");
	}

	/// As `u` does, it selects what the person came from.
	#[test]
	fn a_click_on_the_trail_goes_up_to_that_tier() {
		let mut state = view();
		let session = Place::Session(ROOT.to_owned(), "S-A".to_owned());
		state.go(session.clone());
		state.click_trail(3);
		assert_eq!(state.place, session);
		state.click_trail(1);
		assert_eq!(state.place, Place::Project(ROOT.to_owned()));
		let topic = Some(Key::Topic(Some("T-1".to_owned())));
		assert_eq!(state.rows.get(state.selected).map(Row::key), topic);
		// It never goes down, nor away from what is being typed.
		state.click_trail(2);
		assert_eq!(state.place, Place::Project(ROOT.to_owned()));
		pick(&mut state, "D-1");
		tap(&mut state, 'r');
		state.click_trail(0);
		assert_eq!(state.place, Place::Project(ROOT.to_owned()));
		press(&mut state, KeyCode::Esc);
		state.click_trail(0);
		assert_eq!(state.place, Place::All);
	}

	/// An option clicked is one chosen, also where it has no digit.
	#[test]
	fn a_click_on_an_option_answers_with_it() {
		let said = |act| match act {
			Some(Act::Answer(_, item, said, _)) => Some((item.id, said)),
			_ => None,
		};
		let mut many = contents();
		if let ItemKind::Decision { options, .. } = &mut many.items[1].kind {
			*options = (1..=10).map(|n| format!("Way {n}")).collect();
		}
		let mut state = view();
		state.take(held(many));
		state.surprised = None;
		let tenth = Some(("D-1".to_owned(), Said::Option("Way 10".to_owned())));
		assert_eq!(said(state.click_option(9)), tenth);
		assert_eq!(state.click_option(11), None);
		assert_eq!(state.mode, Mode::List);
		// The one after the last is for a reply, and the field then open
		// takes no clicks.
		assert_eq!(state.click_option(10), None);
		assert!(state.is_writing());
		assert_eq!(state.click_option(0), None);
		press(&mut state, KeyCode::Esc);
		tap(&mut state, 's');
		for other in ["D-2", "jira P-1", "S-A"] {
			pick(&mut state, other);
			assert_eq!(state.click_option(0), None, "{other}");
		}
	}

	/// Ctrl-C ends any program, whatever it is doing.
	#[test]
	fn it_ends_when_told_to() {
		let mut state = view();
		let stop = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
		assert_eq!(tap(&mut state, 'q'), Some(Act::Quit));
		tap(&mut state, 'r');
		assert_eq!(tap(&mut state, 'q'), None);
		assert_eq!(state.key(stop), Some(Act::Quit));
		press(&mut state, KeyCode::Esc);
		tap(&mut state, '?');
		assert_eq!(tap(&mut state, 'q'), None);
		assert_eq!(state.mode, Mode::List);
	}

	/// Typed with AltGr, `@` and `{` come with two modifiers held.
	#[test]
	fn characters_of_other_keyboards_are_typed() {
		let mut state = view();
		tap(&mut state, 'r');
		let both = KeyModifiers::CONTROL | KeyModifiers::ALT;
		state.key(KeyEvent::new(KeyCode::Char('@'), both));
		state.key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::CONTROL));
		state.key(KeyEvent::new(KeyCode::Char('É'), KeyModifiers::SHIFT));
		let Mode::Writing(_, _, field) = &state.mode else {
			panic!("the field is open");
		};
		assert_eq!(field.text(), "@É");
	}

	/// A project may hold hundreds of items, and its topics tell the person
	/// where to look.
	#[test]
	fn a_project_opens_at_its_topics() {
		let mut state = State::new(Some(ROOT.to_owned()));
		state.take(held(contents()));
		assert_eq!(rows(&state), ["checkout 1?1", "Unsorted 1?1"]);
		assert_eq!(state.selected, 0);
		tap(&mut state, 'i');
		assert!(rows(&state).contains(&"D-1".to_owned()));
		assert_eq!(picked(&state), "checkout 1?1");
	}

	/// A project's folder may be a drive or the top of the disk.
	#[test]
	fn a_project_is_named_by_its_folder() {
		let names = ["/work/app", "C:/work/app", "C:/", "/"].map(project_name);
		assert_eq!(names, ["app", "app", "C:", "/"]);
	}

	/// The contents with an answer held to each of these decisions.
	fn holding(ids: &[&str], stands: bool) -> Contents {
		let mut contents = contents();
		for item in &mut contents.items {
			if let ItemKind::Decision { held, .. } = &mut item.kind
				&& ids.contains(&&*item.id)
			{
				let said = Said::Reply("yes".to_owned());
				*held = Some(HeldAnswer { said, stands });
			}
		}
		let held = if stands { ids.len() } else { 0 };
		contents.batch = Batch {
			is_on: true,
			held: u32::try_from(held).expect("there are few"),
		};
		contents
	}

	/// The key goes by what is on the screen, so that two windows pressing it
	/// at once do not undo each other.
	#[test]
	fn b_begins_a_batch_and_sends_it() {
		let mut state = view();
		assert_eq!(tap(&mut state, 'b'), Some(Act::Batch(true)));
		assert_eq!(tap(&mut state, 'b'), Some(Act::Batch(true)));
		state.take(held(holding(&[], true)));
		state.done(Done::Yes(String::new()));
		assert_eq!(tap(&mut state, 'b'), Some(Act::Batch(false)));
		let mut key = KeyEvent::from(KeyCode::Char('b'));
		key.kind = KeyEventKind::Repeat;
		assert_eq!(state.key(key), None);
	}

	/// Turned by another window just then, it would do the opposite of what
	/// was meant.
	#[test]
	fn b_waits_when_the_batch_was_turned_elsewhere() {
		let mut state = view();
		state.take(held(holding(&[], true)));
		assert_eq!(tap(&mut state, 'b'), None);
		assert!(state.notice.is_some());
	}

	/// On a decision it takes back that answer, sent or not to be; on what
	/// holds several it asks first.
	#[test]
	fn w_takes_back_what_is_held() {
		let ids: Vec<String> = contents()
			.items
			.iter()
			.filter(|one| {
				one.is_outstanding()
					&& matches!(one.kind, ItemKind::Decision { .. })
			})
			.map(|one| one.id.clone())
			.collect();
		let id = &*ids[0];
		for stands in [true, false] {
			let mut state = view();
			tap(&mut state, 'w');
			state.take(held(holding(&[id], stands)));
			state.surprised = None;
			pick(&mut state, id);
			let act = Act::TakeBack(ROOT.to_owned(), vec![id.to_owned()]);
			assert_eq!(tap(&mut state, 'w'), Some(act.clone()));
			let is_above = |row: &Row| match row {
				Row::Session { count, .. } | Row::Topic { count, .. } => {
					count.held > 0
				}
				_ => false,
			};
			let above: Vec<usize> = (0..state.rows.len())
				.filter(|at| is_above(&state.rows[*at]))
				.collect();
			assert_eq!(above.len(), if stands { 2 } else { 0 });
			for at in above {
				state.selected = at;
				assert_eq!(tap(&mut state, 'w'), None);
				assert_eq!(tap(&mut state, 'n'), None);
				assert_eq!(state.mode, Mode::List);
				tap(&mut state, 'w');
				assert_eq!(tap(&mut state, 'y'), Some(act.clone()));
			}
		}
	}

	/// Pressed for the row that was there before, it would take back another
	/// answer.
	#[test]
	fn w_waits_when_the_list_has_just_changed() {
		let mut state = view();
		state.take(held(holding(&["D-1"], true)));
		pick(&mut state, "D-1");
		assert_eq!(tap(&mut state, 'w'), None);
		assert_eq!(state.mode, Mode::List);
		assert!(state.notice.is_some());
	}

	/// Every project has them counted, whose decisions are not read there.
	#[test]
	fn w_on_a_project_asks_for_all_in_it() {
		let mut state = State::new(None);
		let project = |root: &str, held| ProjectSummary {
			root: root.to_owned(),
			decisions: 2,
			tickets: 0,
			beads: 0,
			held,
			left: 0,
			questions: 0,
			answers: 0,
		};
		let projects = vec![project("/a", 0), project("/b", 2)];
		state.take(Held::Ledger(projects, Contents::default()));
		state.standing = [("/b", "D-1"), ("/c", "D-9"), ("/b", "D-2")]
			.map(|(root, id)| (root.to_owned(), id.to_owned()))
			.to_vec();
		assert_eq!(tap(&mut state, 'w'), None);
		assert_eq!(state.mode, Mode::List);
		press(&mut state, KeyCode::Down);
		tap(&mut state, 'w');
		let ids = vec!["D-1".to_owned(), "D-2".to_owned()];
		let act = Act::TakeBack("/b".to_owned(), ids);
		assert_eq!(tap(&mut state, 'y'), Some(act));
	}

	/// They might otherwise be forgotten, with the agents waiting for them.
	#[test]
	fn leaving_with_answers_held_asks_what_to_do() {
		let mut state = view();
		state.take(held(holding(&["D-1"], true)));
		assert_eq!(tap(&mut state, 'q'), None);
		assert_eq!(press(&mut state, KeyCode::Esc), None);
		assert_eq!(state.mode, Mode::List);
		tap(&mut state, 'q');
		assert_eq!(tap(&mut state, 'q'), Some(Act::Quit));
		tap(&mut state, 'q');
		assert_eq!(tap(&mut state, 'b'), Some(Act::SendAndQuit));
		tap(&mut state, 'q');
		let mut key = KeyEvent::from(KeyCode::Char('c'));
		key.modifiers = KeyModifiers::CONTROL;
		assert_eq!(state.key(key), Some(Act::Quit));
		state.take(held(holding(&[], true)));
		assert_eq!(tap(&mut state, 'q'), Some(Act::Quit));
	}

	/// What is counted is the batch's whole, wherever the person is.
	#[test]
	fn b_and_w_are_typed_in_a_field_and_the_batch_is_kept_on_the_way() {
		let mut state = view();
		state.take(held(holding(&["D-1"], true)));
		state.surprised = None;
		pick(&mut state, "D-1");
		tap(&mut state, 'r');
		assert_eq!([tap(&mut state, 'b'), tap(&mut state, 'w')], [None, None]);
		assert!(matches!(&state.mode, Mode::Writing(_, _, field)
			if field.text() == "bw"));
		press(&mut state, KeyCode::Esc);
		while state.place != Place::All {
			tap(&mut state, 'u');
		}
		press(&mut state, KeyCode::Enter);
		assert_eq!(state.batch().held, 1);
	}
}
