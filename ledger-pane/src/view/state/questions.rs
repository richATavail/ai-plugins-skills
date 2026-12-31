//! What the person asks the agent, as the view has it: the tab that lists it,
//! and what each key does to one.

use std::time::Instant;

use super::{
	Act, Contents, Count, Done, Gathering, Mode, Place, Row, State, Tab,
};
use crate::{
	chats::Chat,
	item::{Question, Speaker, Word},
	text::{day_label, plain_line, trim},
	view::field::Field,
};

/// What a new question is called while it has no ID.
const NEW: &str = "a new question";

/// How long one may wait until that is marked, in seconds.
const LATE: i64 = 24 * 60 * 60;

/// Who said a message of a thread, and when: `The agent, Dec 30:`.
pub(crate) fn heading(one: &Word) -> String {
	let who = match (one.who, one.is_asking) {
		(Speaker::Person, _) => "You",
		(Speaker::Agent, true) => "The agent asks",
		(Speaker::Agent, false) => "The agent",
	};
	format!("{who}, {}:", day_label(&one.at))
}

/// What a change of the last message on a question is called.
fn edited(id: &str) -> String {
	format!("{id}, edited")
}

/// Whom a question is written by, and to what.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Asking {
	/// The project's folder.
	pub(crate) root: String,
	/// The topic a new one goes in; `None` for none.
	pub(crate) topic: Option<String>,
	/// The chat that it is for, by its ID; `None` where it goes by its topic.
	pub(crate) chat: Option<String>,
	/// What the person picked it for in the view that this one is a part of: that
	/// chat, by its ID and what it is called there.
	pub(crate) picked: Option<(String, String)>,
	/// The question that more is written on; `None` for a new one.
	pub(crate) of: Option<String>,
	/// What a new one is about, where the person came with something selected in
	/// the view that this one is a part of. It goes in the question.
	pub(crate) about: Option<String>,
	/// The last message on `of` as the person read it, where they are changing
	/// that and write no more on it.
	pub(crate) before: Option<String>,
}

/// Where a new question goes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Goes {
	/// The topic it is in, by ID; `None` for none.
	pub(crate) topic: Option<String>,
	/// The chat it is written to, by ID; `None` where the topic says it.
	pub(crate) chat: Option<String>,
}

/// The message that the person is changing: the project's folder, the
/// question's ID and how it was.
pub(crate) type Changing = (String, String, String);

impl Asking {
	/// What it is written for, as it is named to the person. There is one new
	/// question of a project's at a time on one thing, whichever topic it was
	/// begun in.
	pub(crate) fn name(&self) -> String {
		match (&self.of, &self.about) {
			(Some(id), _) if self.before.is_some() => edited(id),
			(Some(id), _) => id.clone(),
			(None, Some(about)) => format!("{NEW} about {about}"),
			(None, None) => NEW.to_owned(),
		}
	}
}

/// What the keys of a question go by, as it was read: how much was said on it,
/// whether it is urgent and closed, and its bead.
pub(super) type AsRead = (usize, bool, bool, Option<String>);

/// See [`AsRead`].
pub(super) fn as_read(question: &Question) -> AsRead {
	let is_closed = question.closed_at.is_some();
	let said = question.said.len();
	(said, question.is_urgent, is_closed, question.bead.clone())
}

/// Whether a question has waited for too long without the person being told.
pub(crate) fn is_late(question: &Question, age: Option<i64>) -> bool {
	question.waits && age.is_some_and(|age| age > LATE)
}

/// Since when a question is as it is: since the first of the person's words
/// that the agent has not answered, or since the last that was said. Where the
/// agent answered while the person wrote, the first of those is not known here
/// and the last is taken.
pub(crate) fn since(question: &Question) -> &str {
	let said = &question.said;
	let first = if question.waits {
		let own = |one: &&Word| one.who == Speaker::Person;
		said.iter().rev().take_while(own).last()
	} else {
		None
	};
	let one = first.or(said.last());
	one.map_or(&question.created_at, |one| &one.at)
}

impl Count {
	/// Counts these questions too.
	pub(super) fn with<'a>(
		mut self,
		questions: impl IntoIterator<Item = &'a Question>,
	) -> Self {
		let open = questions.into_iter().filter(|it| it.closed_at.is_none());
		for one in open {
			self.questions += 1;
			self.answers += usize::from(one.is_new);
		}
		self
	}
}

/// The questions of a topic, `None` for those in none.
pub(super) fn in_topic<'a>(
	contents: &'a Contents,
	topic: Option<&'a str>,
) -> impl Iterator<Item = &'a Question> {
	let all = contents.questions.iter();
	all.filter(move |it| it.topic.as_deref() == topic)
}

impl Gathering<'_> {
	/// Adds the questions of a topic: what is new or waits is not sorted
	/// before the rest, so that none moves as it is answered.
	fn questions(&mut self, topic: Option<&str>) {
		for one in in_topic(self.contents, topic) {
			if self.shows_done || one.closed_at.is_none() {
				self.rows.push(Row::Question(Box::new(one.clone())));
			} else {
				self.hidden += 1;
			}
		}
	}

	/// Adds the questions of a place: of a project beneath their topics, and
	/// of a ledger session those of its topic, as none is in a session.
	pub(super) fn questions_at(&mut self, place: &Place) {
		let contents = self.contents;
		match place {
			Place::All => {}
			Place::Topic(_, topic) => self.questions(topic.as_deref()),
			Place::Session(_, id) => {
				let mut sessions = contents.sessions.iter();
				let session = sessions.find(|it| it.id == *id);
				self.questions(session.and_then(|it| it.topic.as_deref()));
			}
			Place::Project(_) => {
				let topics = contents.topics.iter();
				let topics = topics
					.map(|it| (Some(it.id.as_str()), &*it.name, it.is_archived))
					.chain([(None, "Unsorted", false)]);
				for (id, name, is_archived) in topics {
					let at = self.rows.len();
					self.questions(id);
					if self.rows.len() == at {
						continue;
					}
					let count = Count::in_topic(contents, id);
					let row = Row::Topic {
						id: id.map(str::to_owned),
						name: name.to_owned(),
						is_archived,
						count,
					};
					self.rows.insert(at, row);
				}
			}
		}
	}
}

impl State {
	/// The selected question, if one is selected.
	pub(crate) fn question(&self) -> Option<&Question> {
		match self.rows.get(self.selected) {
			Some(Row::Question(question)) => Some(question),
			_ => None,
		}
	}

	/// The topic a new question goes in: the one the person is at. A project's
	/// list has all of them, and which row is selected there may be nobody's
	/// choice: its topic counts where a chat that the person uses is open in it,
	/// or where those are not all in one other. `None` for none.
	fn topic_to_ask_in(&self) -> Option<String> {
		let here = self.topic_here();
		if !matches!(self.place, Place::Project(_)) {
			return here;
		}
		let sessions = self.contents().map_or(&[][..], |it| &it.sessions);
		let mut open: Vec<Option<&str>> = self
			.used_chats()
			.filter_map(|chat| {
				let id = chat.session.as_ref()?;
				let session = sessions.iter().find(|it| it.id == *id)?;
				Some(session.topic.as_deref())
			})
			.collect();
		open.sort_unstable();
		open.dedup();
		match &*open {
			[one] if *one != here.as_deref() => one.map(str::to_owned),
			_ => here,
		}
	}

	/// Tab in the field of a new question: has it go in the next topic, those put
	/// away left out, and after the last in none. One that was begun for a chat
	/// goes to that again after these.
	pub(super) fn next_topic(&mut self) {
		let topics = self.contents().map_or(&[][..], |it| &it.topics);
		let all: Vec<Option<String>> = topics
			.iter()
			.filter(|topic| !topic.is_archived)
			.map(|topic| Some(topic.id.clone()))
			.chain([None])
			.collect();
		let Mode::Asking(asking, _) = &self.mode else {
			return;
		};
		let next = if asking.chat.is_some() {
			0
		} else {
			let at = all.iter().position(|one| *one == asking.topic);
			at.map_or(0, |at| at + 1)
		};
		let picked = asking.picked.as_ref().map(|(id, _)| id.clone());
		let is_past = next == all.len();
		let chat = picked.filter(|_| is_past);
		let topic = match &chat {
			Some(id) => self.topic_of_chat(id).flatten(),
			None => all[next % all.len()].clone(),
		};
		if let Mode::Asking(asking, _) = &mut self.mode {
			(asking.topic, asking.chat) = (topic, chat);
		}
	}

	/// The topic that an open chat is in, `None` within for none; `None` where
	/// that is not known here.
	fn topic_of_chat(&self, id: &str) -> Option<Option<String>> {
		let chat = self.chats.iter().find(|it| it.gets_for(id))?;
		let session = chat.session.as_ref()?;
		let mut sessions = self.contents()?.sessions.iter();
		Some(sessions.find(|it| it.id == *session)?.topic.clone())
	}

	/// The topic the person is at: that of the place, or in a project that of
	/// the selected row. `None` for none.
	fn topic_here(&self) -> Option<String> {
		let contents = self.contents()?;
		let of_session = |id: &str| {
			let mut sessions = contents.sessions.iter();
			sessions
				.find(|it| it.id == id)
				.and_then(|it| it.topic.clone())
		};
		match &self.place {
			Place::All => None,
			Place::Topic(_, topic) => topic.clone(),
			Place::Session(_, id) => of_session(id),
			Place::Project(_) => match self.rows.get(self.selected)? {
				Row::Project(_) => None,
				Row::Topic { id, .. } => id.clone(),
				Row::Session { id, .. } => of_session(id),
				Row::Item(item) => of_session(&item.ledger_session),
				Row::Question(question) => question.topic.clone(),
			},
		}
	}

	/// How a topic is named in a sentence.
	pub(crate) fn topic_words(&self, topic: Option<&str>) -> String {
		topic.and_then(|id| self.topic_name(id)).map_or_else(
			|| "no topic".to_owned(),
			|name| format!("topic {}", plain_line(name)),
		)
	}

	/// The open chats that a question of this topic may go to: those of the
	/// topic, and for one in no topic, where no such chat is open, any.
	fn takers(&self, topic: Option<&str>) -> Vec<&Chat> {
		let sessions = self.contents().map_or(&[][..], |it| &it.sessions);
		let of = |chat: &Chat| {
			let id = chat.session.as_ref()?;
			sessions.iter().find(|it| it.id == *id)?.topic.as_deref()
		};
		let used = || self.used_chats().filter(|it| it.is_used);
		let own: Vec<&Chat> = used().filter(|it| of(it) == topic).collect();
		if own.is_empty() && topic.is_none() {
			return used().collect();
		}
		own
	}

	/// Who gets a question of this topic or written to this chat, and when, in
	/// words for the person. Of several chats it is the one that coordinates,
	/// else the one used last, as the plugin's `telling.ts` has it.
	pub(crate) fn who_gets(
		&self,
		(topic, chat): (Option<&str>, Option<&str>),
		is_urgent: bool,
	) -> String {
		let takers = match chat {
			Some(id) => {
				let own = self.used_chats().filter(|it| it.gets_for(id));
				own.collect()
			}
			None => self.takers(topic),
		};
		let first = takers.into_iter().max_by(|one, other| {
			let rank = |chat: &Chat| (chat.leads, chat.used_at);
			let ranks = rank(one).cmp(&rank(other));
			ranks.then_with(|| other.id.cmp(&one.id))
		});
		// The plugin before 3.11 does not say whether its chat works, nor does it
		// know that a thread may be for one chat.
		let is_old = |it: &&Chat| {
			let own = self.topic_of_chat(&it.id).flatten();
			it.works.is_none()
				&& it.is_used
				&& chat.is_some_and(|id| !it.gets_for(id))
				&& (topic.is_none() || own.as_deref() == topic)
		};
		if let Some(old) = self.chats.iter().find(is_old) {
			let name = self.chat_name(old.session.as_deref());
			return format!(
				"{name} runs an older ledger-pane and may take this, though it \
				 is for another chat. Type /reload-plugins there first."
			);
		}
		let is_its = |it: &Chat| chat.is_some_and(|id| it.gets_for(id));
		if first.is_none() && self.chats.iter().any(is_its) {
			return "The chat it is for works in the background: it gets it \
			        once you have typed there. g has it go by its topic instead."
				.into();
		}
		if first.is_none() && chat.is_some() {
			return "The chat it is for is not open: it gets it once it is. g \
			        has it go by its topic instead."
				.into();
		}
		let Some(chat) = first else {
			let of = topic.map_or_else(
				|| "in this project".to_owned(),
				|_| format!("in {}", self.topic_words(topic)),
			);
			return format!(
				"No chat that you use is open {of}: the next one there gets it."
			);
		};
		let name = self.chat_name(chat.session.as_deref());
		// Its plugin gives it nothing by itself before that.
		if !chat.is_used {
			return format!(
				"Goes to {name}, with its next message: it has had no turn yet."
			);
		}
		if is_urgent {
			return format!("Goes to {name}, at once.");
		}
		let now = match chat.works {
			Some(true) => " It works now.",
			Some(false) => " It is idle now.",
			None => "",
		};
		format!(
			"Goes to {name}, with its next message or once it is idle for 2 \
			 minutes.{now}"
		)
	}

	/// Whose turn it is with a question that waits, and what for, in words for
	/// the person.
	pub(crate) fn whose_turn(&self, question: &Question) -> String {
		let told = question.told_to.as_deref();
		let has = |told| self.used_chats().find(|it| it.gets_for(told));
		if let Some(chat) = told.filter(|_| question.is_told).and_then(has) {
			let name = self.chat_name(chat.session.as_deref());
			return format!("{name} has it, and has yet to answer.");
		}
		let to = (question.topic.as_deref(), question.chat.as_deref());
		self.who_gets(to, question.is_urgent)
	}

	/// `n`: begins a question to the agent, or goes on with the one begun.
	pub(super) fn ask(&mut self) {
		let Some(root) = self.project().map(str::to_owned) else {
			self.say("Go into a project first, to ask its agent.", true);
			return;
		};
		if self.contents().is_none() {
			self.say("There is no ledger yet that could keep it.", true);
			return;
		}
		let topic = self.topic_to_ask_in();
		self.begin(Asking {
			root,
			topic,
			chat: None,
			picked: None,
			of: None,
			about: None,
			before: None,
		});
	}

	/// Begins a question on what the person had selected in the view that this
	/// one is a part of, if anything: beside the project's others, and in the
	/// topic of this name where there is one. With a chat, by its ID and what it
	/// is called, it goes to that one, whichever topic that is in.
	pub(crate) fn ask_about(
		&mut self,
		about: Option<&str>,
		topic: Option<&str>,
		chat: Option<(&str, &str)>,
	) {
		self.put_aside();
		self.came_to = None;
		self.tab = Tab::Questions;
		if let Some(root) = self.project().map(str::to_owned) {
			self.go(Place::Project(root));
		}
		self.ask();
		let topics = self.contents().map_or(&[][..], |it| &it.topics);
		let named = topics.iter().find(|it| Some(&*it.name) == topic);
		let named = named.map(|it| it.id.clone());
		let of_chat = chat.map(|(id, _)| self.topic_of_chat(id).flatten());
		let Mode::Asking(asking, _) = &self.mode else {
			return;
		};
		let mut asking = (**asking).clone();
		asking.topic = match of_chat {
			// Where it has none here, the question has none either.
			Some(of_chat) => named.or(of_chat),
			None => named.or(asking.topic),
		};
		asking.chat = chat.map(|(id, _)| id.to_owned());
		asking.picked =
			chat.map(|(id, name)| (id.to_owned(), plain_line(name)));
		asking.about = about.map(plain_line);
		self.begin(asking);
	}

	/// Enter on a question that is open: to the row of the plan that has its
	/// bead, in a view that has the plan. Says whether it leads there.
	pub(super) fn follow_plan(&mut self) -> bool {
		self.to_plan_row = self.plan_row_here().map(str::to_owned);
		self.to_plan_row.is_some()
	}

	/// The row of the plan that Enter leads to now.
	pub(crate) fn plan_row_here(&self) -> Option<&str> {
		let is_there = self.is_built_in && self.is_open;
		let question = self.question().filter(|it| is_there && !it.is_new)?;
		question.plan_row.as_deref()
	}

	/// `r`: replies on the selected question.
	pub(super) fn reply(&mut self) {
		self.keep_as_reply();
		let Some((question, root)) = self.question().zip(self.project()) else {
			return;
		};
		self.begin(Asking {
			root: root.to_owned(),
			topic: question.topic.clone(),
			chat: question.chat.clone(),
			picked: None,
			of: Some(question.id.clone()),
			about: None,
			before: None,
		});
	}

	/// `e`: changes the last message on the selected question, which no agent
	/// was given yet.
	pub(super) fn edit(&mut self) {
		let is_kept = self.keep_as_reply();
		let Some((question, root)) = self.question().zip(self.project()) else {
			return;
		};
		let Some(last) = question.changeable() else {
			let words = format!(
				"The agent has all you wrote on {}, so nothing of it can be \
				 changed. r replies on it.",
				question.id
			);
			self.say(words, true);
			return;
		};
		self.begin(Asking {
			root: root.to_owned(),
			topic: question.topic.clone(),
			chat: question.chat.clone(),
			picked: None,
			of: Some(question.id.clone()),
			about: None,
			before: Some(last.words.clone()),
		});
		if is_kept {
			let words = "This is what you wrote last. What you typed to change \
			             the message before it is kept: r has it, as a reply.";
			self.say(words.to_owned(), false);
		}
	}

	/// The message that is being changed, which no chat is to be given
	/// meanwhile; `None` where none is.
	pub(crate) fn changing(&self) -> Option<Changing> {
		let Mode::Asking(asking, _) = &self.mode else {
			return None;
		};
		let (id, before) = (asking.of.clone()?, asking.before.clone()?);
		Some((asking.root.clone(), id, before))
	}

	/// Takes that the message being changed can be changed no more. What was
	/// typed becomes a reply, after one that was begun before.
	pub(super) fn given_meanwhile(&mut self) {
		let Some((root, id, before)) = self.changing() else {
			return;
		};
		let begun = self.draft(&root, &id, None);
		let Mode::Asking(asking, field) = &mut self.mode else {
			return;
		};
		let next = if field.text() == before {
			self.mode = Mode::List;
			"r replies on it."
		} else {
			asking.before = None;
			let name = edited(&id);
			self.drafts.retain(|one| !one.is_for(&root, &name, None));
			if !begun.is_empty() {
				*field = Field::new(format!("{begun}\n{}", field.text()));
			}
			"Enter sends what you typed as a reply."
		};
		let words = format!(
			"What you wrote on {id} went to an agent or was changed elsewhere \
			 meanwhile, so it stays as it is. {next}"
		);
		self.say(words, true);
	}

	/// Has what was typed to change a message of a question that can be changed
	/// no more lie aside as a reply, after one that was begun before. Says
	/// whether there was such a text.
	fn keep_as_reply(&mut self) -> bool {
		let Some((question, root)) = self.question().zip(self.project()) else {
			return false;
		};
		let (root, id) = (root.to_owned(), question.id.clone());
		let last = question.changeable().map(|it| it.words.clone());
		let Some(at) = self.drafts.iter().position(|one| {
			one.before.is_some()
				&& one.before != last
				&& one.is_for(&root, &edited(&id), None)
		}) else {
			return false;
		};
		let mut kept = self.drafts.remove(at);
		let begun = self.draft(&root, &id, None);
		if !begun.is_empty() {
			self.drafts.retain(|one| !one.is_for(&root, &id, None));
			kept.text = format!("{begun}\n{}", kept.text);
		}
		kept.name = id;
		kept.before = None;
		self.drafts.push(kept);
		true
	}

	/// Opens the field for this, with what was typed for it before.
	fn begin(&mut self, asking: Asking) {
		let mut text = self.draft(&asking.root, &asking.name(), None);
		if text.is_empty() {
			text = asking.before.clone().unwrap_or_default();
		}
		self.mode = Mode::Asking(Box::new(asking), Field::new(text));
	}

	/// `c`: closes the selected question.
	pub(super) fn close_question(&mut self) -> Option<Act> {
		let question = self.question()?;
		if question.closed_at.is_some() {
			let words = format!(
				"{} is closed already. r replies on it and opens it again.",
				question.id
			);
			self.say(words, true);
			return None;
		}
		let id = question.id.clone();
		Some(Act::Close(self.project()?.to_owned(), id))
	}

	/// `g` on a question: has one that was written to a chat go by its topic,
	/// as where that chat is not opened any more.
	pub(super) fn free_question(&mut self) -> Option<Act> {
		let question = self.question()?;
		let id = question.id.clone();
		if question.chat.is_none() || !question.waits {
			let words = if question.waits {
				format!("{id} goes by its topic already.")
			} else {
				format!("{id} does not wait for the agent.")
			};
			self.say(words, true);
			return None;
		}
		let gets = self.who_gets((question.topic.as_deref(), None), false);
		Some(Act::Free(self.project()?.to_owned(), id, gets))
	}

	/// `!`: marks the selected question urgent, or takes that back.
	pub(super) fn turn_urgent(&mut self) -> Option<Act> {
		let question = self.question()?;
		if !question.waits {
			let words = format!("{} does not wait for the agent.", question.id);
			self.say(words, true);
			return None;
		}
		let to = (question.topic.as_deref(), question.chat.as_deref());
		let gets = self.who_gets(to, true);
		let (id, is_urgent) = (question.id.clone(), !question.is_urgent);
		let words = if is_urgent {
			format!("{id} is urgent. {gets}")
		} else {
			format!("{id} is not urgent any more.")
		};
		let root = self.project()?.to_owned();
		Some(Act::Urgent(root, id, is_urgent, words))
	}

	/// `p`: asks whether to make a bead of the selected question.
	pub(super) fn ask_promotion(&mut self) {
		let Some((question, root)) = self.question().zip(self.project()) else {
			return;
		};
		let is_made = self
			.making
			.contains(&(root.to_owned(), question.id.clone()));
		let words = match &question.bead {
			Some(bead) => {
				format!("{} is bead {} already.", question.id, plain_line(bead))
			}
			None if is_made => {
				format!("A bead of {} is being made.", question.id)
			}
			None => {
				let question = Box::new(question.clone());
				self.mode = Mode::Promoting(root.to_owned(), question);
				return;
			}
		};
		self.say(words, true);
	}

	/// Goes to a question of the project that is shown, and opens it. Returns
	/// whether there is one of this ID.
	pub(super) fn show_question(&mut self, id: &str) -> bool {
		let questions = self.contents().map_or(&[][..], |it| &it.questions);
		let Some(found) = questions.iter().find(|it| it.id == id) else {
			return false;
		};
		let is_closed = found.closed_at.is_some();
		let Some(root) = self.project().map(str::to_owned) else {
			return false;
		};
		self.shows_done |= is_closed;
		self.tab = Tab::Questions;
		self.go(Place::Project(root));
		self.select(Some(&super::Key::Question(id.to_owned())));
		self.is_open = true;
		true
	}

	/// That the person has seen all that was said on the selected question,
	/// where something was new to them.
	pub(super) fn see(&self) -> Option<Act> {
		let question = self.question().filter(|it| it.is_new)?;
		let (id, read) = (question.id.clone(), question.said.len());
		Some(Act::See(self.project()?.to_owned(), id, read))
	}

	/// What the text of the field of a question is to do, when it can be sent.
	/// A new one that begins with an exclamation mark is urgent.
	pub(super) fn send_question(&mut self) -> Option<Act> {
		let Mode::Asking(asking, field) = &self.mode else {
			return None;
		};
		let text = trim(field.text());
		let (is_urgent, text) = match text.strip_prefix('!') {
			Some(rest) if asking.of.is_none() => (true, trim(rest)),
			_ => (false, text),
		};
		if text.is_empty() {
			let words = "Write something, or press Esc to leave it.";
			self.say(words, true);
			return None;
		}
		let text = asking.about.as_ref().map_or_else(
			|| text.to_owned(),
			|about| format!("About {about}: {text}"),
		);
		let root = asking.root.clone();
		if asking.before.as_deref().map(trim) == Some(&*text) {
			let id = asking.of.as_deref().unwrap_or_default();
			let words = format!("{id} is as it was.");
			self.put_aside();
			self.say(words, false);
			return None;
		}
		Some(if let Some(id) = &asking.of {
			let found = self
				.contents()
				.and_then(|all| all.questions.iter().find(|it| it.id == *id));
			let is_urgent = found.is_some_and(|it| it.is_urgent);
			let to = (asking.topic.as_deref(), asking.chat.as_deref());
			let gets = self.who_gets(to, is_urgent);
			match asking.before.clone() {
				Some(before) => {
					Act::Change((root, id.clone(), before), text, gets)
				}
				None => Act::WriteOn(root, id.clone(), text, gets),
			}
		} else {
			let goes = Goes {
				topic: asking.topic.clone(),
				chat: asking.chat.clone(),
			};
			let to = (goes.topic.as_deref(), goes.chat.as_deref());
			let gets = self.who_gets(to, is_urgent);
			Act::Ask(root, goes, (text, is_urgent), gets)
		})
	}

	/// Notes that a bead is being made of a question of the project's.
	pub(crate) fn makes(&mut self, root: &str, id: &str) {
		self.making.push((root.to_owned(), id.to_owned()));
		self.say(format!("Making a bead of {id} …"), false);
	}

	/// Takes what came of making one.
	pub(crate) fn made(&mut self, root: &str, id: &str, done: Done) {
		self.making.retain(|(at, one)| at != root || one != id);
		match done {
			Done::Yes(words) => self.say(words, false),
			Done::No(words) => {
				self.say(words, true);
				// Nobody waits for it at the keyboard, as for what a key does.
				self.noticed = Some(Instant::now());
			}
			Done::Moved(..) | Done::Given | Done::Quietly => {}
		}
	}
}

#[cfg(test)]
mod tests {
	use ratatui::crossterm::event::{KeyCode, KeyEvent};

	use super::*;
	use crate::{
		item::{ProjectSummary, Session, Topic},
		view::state::{Held, Key, Seen},
	};

	/// The project of the tests.
	const ROOT: &str = "/work/app";

	/// A question in a topic, that waits.
	fn question(id: &str, topic: Option<&str>) -> Question {
		Question {
			id: id.to_owned(),
			topic: topic.map(str::to_owned),
			chat: None,
			said: vec![word(Speaker::Person, "Why?", "2026-12-28T10:00:00Z")],
			is_urgent: false,
			waits: true,
			is_new: false,
			bead: None,
			plan_row: None,
			told_to: None,
			told: 0,
			is_told: false,
			is_held: false,
			created_at: "2026-12-28T10:00:00Z".to_owned(),
			closed_at: None,
		}
	}

	/// Something said at a time.
	fn word(who: Speaker, words: &str, at: &str) -> Word {
		Word {
			who,
			words: words.to_owned(),
			is_asking: false,
			at: at.to_owned(),
		}
	}

	/// The same question, with an answer that is new.
	fn answered(mut question: Question) -> Question {
		let answer = word(Speaker::Agent, "So.", "2026-12-28T11:00:00Z");
		question.said.push(answer);
		(question.waits, question.is_new) = (false, true);
		question
	}

	/// A project with two topics and a chat's ledger session in each, and one
	/// in no topic.
	fn held(questions: Vec<Question>) -> Held {
		let topic = |id: &str, name: &str| Topic {
			id: id.to_owned(),
			name: name.to_owned(),
			is_archived: false,
		};
		let session = |id: &str, topic: Option<&str>| Session {
			id: id.to_owned(),
			name: "Dec 28".to_owned(),
			topic: topic.map(str::to_owned),
		};
		let project = ProjectSummary {
			root: ROOT.to_owned(),
			decisions: 0,
			tickets: 0,
			beads: 0,
			held: 0,
			left: 0,
			questions: 0,
			answers: 0,
		};
		let contents = Contents {
			questions,
			topics: vec![topic("T-1", "export"), topic("T-2", "import")],
			sessions: vec![
				session("S-1", Some("T-1")),
				session("S-2", Some("T-2")),
				session("S-3", None),
			],
			..Contents::default()
		};
		Held::Ledger(vec![project], contents)
	}

	/// The view of a project with these questions, at their tab.
	fn view(questions: Vec<Question>) -> State {
		let mut state = State::new(Some(ROOT.to_owned()));
		state.take(held(questions));
		state.pick(Tab::Questions);
		state.saw(Seen {
			is_side: true,
			page: 10,
			..Seen::default()
		});
		state
	}

	/// Presses a key.
	fn press(state: &mut State, code: KeyCode) -> Option<Act> {
		state.key(KeyEvent::from(code))
	}

	/// Presses the keys of a text.
	fn enter(state: &mut State, text: &str) -> Option<Act> {
		let mut act = None;
		for one in text.chars() {
			act = press(state, KeyCode::Char(one));
		}
		act
	}

	/// An open chat whose ledger session this is.
	fn chat(session: &str) -> Chat {
		Chat {
			id: format!("chat of {session}"),
			session: Some(session.to_owned()),
			carries: Vec::new(),
			is_used: true,
			used_at: 1,
			leads: false,
			works: Some(false),
			since: None,
			is_attended: true,
		}
	}

	/// The rows' names.
	fn rows(state: &State) -> Vec<String> {
		let name = |row: &Row| match row {
			Row::Topic { name, .. } => name.clone(),
			Row::Question(one) => one.id.clone(),
			_ => "?".to_owned(),
		};
		state.rows.iter().map(name).collect()
	}

	#[test]
	fn they_are_beneath_their_topics_and_closed_ones_are_hidden() {
		let mut closed = question("Q-3", None);
		closed.closed_at = Some("2026-12-28T12:00:00Z".to_owned());
		let all = vec![
			question("Q-1", Some("T-1")),
			answered(question("Q-2", None)),
			closed,
		];
		let mut state = view(all);
		assert_eq!(rows(&state), ["export", "Q-1", "Unsorted", "Q-2"]);
		assert_eq!((state.hidden, state.selected), (1, 1));
		let count = state.waiting();
		assert_eq!((count.questions, count.answers), (2, 1));
		assert_eq!(Tab::All.of(count), 0);
		enter(&mut state, "s");
		assert_eq!(rows(&state).last().expect("rows"), "Q-3");
		// A session has none of its own, and shows those of its topic.
		state.place = Place::Session(ROOT.to_owned(), "S-1".to_owned());
		state.regather();
		assert_eq!(rows(&state), ["Q-1"]);
		assert_eq!(state.waiting().questions, 1);
	}

	/// It goes in the topic the person is at, from whichever tab.
	#[test]
	fn one_is_put_down_from_any_tab() {
		for tab in Tab::ALL {
			let mut state = view(vec![question("Q-1", Some("T-2"))]);
			state.place = Place::Topic(ROOT.to_owned(), Some("T-1".into()));
			state.chats = vec![chat("S-1"), chat("S-2")];
			state.regather();
			state.pick(tab);
			enter(&mut state, "nHow long?");
			assert!(state.is_writing());
			let act = press(&mut state, KeyCode::Enter);
			let Some(Act::Ask(root, goes, said, gets)) = act else {
				panic!("it is put down");
			};
			assert_eq!((&*root, goes.topic.as_deref()), (ROOT, Some("T-1")));
			assert_eq!(said, ("How long?".to_owned(), false));
			assert!(gets.contains("S-1 \"Dec 28\" in export"), "{gets}");
		}
		// In a project it goes with the row, and nowhere without a project.
		let mut state = view(vec![question("Q-1", Some("T-2"))]);
		enter(&mut state, "n! Now?");
		let act = press(&mut state, KeyCode::Enter);
		let said = ("Now?".to_owned(), true);
		assert!(matches!(act, Some(Act::Ask(_, goes, one, _))
			if goes.topic.as_deref() == Some("T-2") && one == said));
		let mut state = State::new(None);
		enter(&mut state, "n");
		assert!(!state.is_writing() && state.notice.is_some());
	}

	/// The thought must not be lost by going elsewhere or by an error.
	#[test]
	fn what_is_typed_is_kept_until_it_is_put_down() {
		let mut state = view(vec![question("Q-1", Some("T-1"))]);
		enter(&mut state, "nHow");
		press(&mut state, KeyCode::Esc);
		assert_eq!(state.typed(), [(NEW.to_owned(), "How".to_owned())]);
		enter(&mut state, "rMore");
		assert_eq!(state.unsent().len(), 2);
		press(&mut state, KeyCode::Esc);
		enter(&mut state, "n");
		assert!(press(&mut state, KeyCode::Enter).is_some());
		state.done(Done::No("The disk is full.".to_owned()));
		assert!(state.is_writing());
		state.done(Done::Yes("It is put down.".to_owned()));
		assert_eq!(state.typed(), [("Q-1".to_owned(), "More".to_owned())]);
		// Nothing, or only the mark, is no question.
		for nothing in ["n ", "n!"] {
			enter(&mut state, nothing);
			assert_eq!(press(&mut state, KeyCode::Enter), None);
			assert!(state.is_writing());
			for _ in nothing.chars().skip(1) {
				press(&mut state, KeyCode::Backspace);
			}
			press(&mut state, KeyCode::Esc);
		}
	}

	#[test]
	fn each_key_does_its_part_to_the_selected_one() {
		let mut state = view(vec![question("Q-1", None)]);
		state.chats = vec![chat("S-2")];
		let (root, id) = (ROOT.to_owned(), "Q-1".to_owned());
		let act = enter(&mut state, "c");
		assert_eq!(act, Some(Act::Close(root.clone(), id.clone())));
		let act = enter(&mut state, "!");
		assert!(matches!(act, Some(Act::Urgent(_, _, true, words))
			if words.contains("at once")));
		enter(&mut state, "rAnd?");
		let act = press(&mut state, KeyCode::Enter);
		assert!(matches!(act, Some(Act::WriteOn(_, one, words, _))
			if one == id && words == "And?"));
		state.done(Done::Quietly);
		press(&mut state, KeyCode::Esc);
		// A bead only after a yes.
		enter(&mut state, "p");
		assert_eq!(enter(&mut state, "n"), None);
		assert_eq!(state.mode, Mode::List);
		enter(&mut state, "p");
		let act = enter(&mut state, "y");
		assert!(matches!(act, Some(Act::Promote(at, one))
			if at == root && one.id == id));
		// And one, however often it is pressed.
		state.makes(&root, &id);
		enter(&mut state, "p");
		assert_eq!(state.mode, Mode::List);
		state.made(&root, &id, Done::No("bd was not found".to_owned()));
		enter(&mut state, "p");
		assert!(matches!(state.mode, Mode::Promoting(..)));
	}

	/// What no agent has can be changed; what one has cannot, and what was
	/// typed for it is then a reply.
	#[test]
	fn the_last_message_is_changed_while_no_agent_has_it() {
		let mut state = view(vec![question("Q-1", None)]);
		let changing = (ROOT.to_owned(), "Q-1".to_owned(), "Why?".to_owned());
		enter(&mut state, "e");
		assert_eq!(state.changing(), Some(changing.clone()));
		assert!(state.typed().is_empty(), "nothing is typed yet");
		// Left as it was, nothing is sent.
		assert_eq!(press(&mut state, KeyCode::Enter), None);
		assert_eq!((&state.mode, state.changing()), (&Mode::List, None));
		enter(&mut state, "e Now?");
		press(&mut state, KeyCode::Esc);
		assert_eq!(state.changing(), None);
		let typed = ("Q-1, edited".to_owned(), "Why? Now?".to_owned());
		assert_eq!(state.typed(), [typed]);
		// What is typed as a reply is another text.
		enter(&mut state, "rSo");
		press(&mut state, KeyCode::Esc);
		enter(&mut state, "e");
		let act = press(&mut state, KeyCode::Enter);
		assert!(matches!(act, Some(Act::Change(one, words, _))
			if one == changing && words == "Why? Now?"));
		state.done(Done::Given);
		assert_eq!(state.changing(), None);
		let act = press(&mut state, KeyCode::Enter);
		assert!(matches!(act, Some(Act::WriteOn(_, _, words, _))
			if words == "So\nWhy? Now?"));
		state.done(Done::Yes("Written.".to_owned()));
		// Given before anything was typed, the field goes.
		enter(&mut state, "e");
		press(&mut state, KeyCode::Esc);
		let mut state = view(vec![question("Q-1", None)]);
		enter(&mut state, "e");
		state.done(Done::Given);
		assert_eq!(state.mode, Mode::List);
		let mut told = question("Q-1", None);
		told.told = 1;
		for one in [told, answered(question("Q-1", None))] {
			let mut state = view(vec![one]);
			enter(&mut state, "e");
			assert_eq!(state.mode, Mode::List);
			assert!(state.notice.is_some());
		}
	}

	/// What was typed to change one message is no change of a later one: it is
	/// kept as a reply.
	#[test]
	fn what_was_typed_to_change_a_message_changes_no_later_one() {
		let mut state = view(vec![question("Q-1", None)]);
		enter(&mut state, "e Now?");
		press(&mut state, KeyCode::Esc);
		enter(&mut state, "rSo");
		press(&mut state, KeyCode::Esc);
		let mut later = question("Q-1", None);
		later.told = 1;
		later.said.push(Word {
			words: "And how?".to_owned(),
			..later.said[0].clone()
		});
		state.take(held(vec![later]));
		state.surprised = None;
		enter(&mut state, "e");
		let is_its = |mode: &Mode| {
			matches!(mode, Mode::Asking(_, field)
				if field.text() == "And how?")
		};
		assert!(is_its(&state.mode), "{:?}", state.mode);
		assert!(state.notice.is_some(), "it is said where the other went");
		press(&mut state, KeyCode::Esc);
		let typed = ("Q-1".to_owned(), "So\nWhy? Now?".to_owned());
		assert_eq!(state.typed(), [typed]);
	}

	/// What was typed to change a message that an agent has by now is what r
	/// opens, once: sent, nothing of it is left.
	#[test]
	fn a_change_that_comes_too_late_is_a_reply_once() {
		let mut state = view(vec![question("Q-1", None)]);
		enter(&mut state, "e Now?");
		press(&mut state, KeyCode::Esc);
		enter(&mut state, "e");
		state.done(Done::Given);
		let act = press(&mut state, KeyCode::Enter);
		assert!(matches!(act, Some(Act::WriteOn(_, _, words, _))
			if words == "Why? Now?"));
		state.done(Done::Yes("Written.".to_owned()));
		assert!(state.typed().is_empty(), "{:?}", state.typed());

		for keys in ["r", "er"] {
			let mut state = view(vec![question("Q-1", None)]);
			enter(&mut state, "e Now?");
			press(&mut state, KeyCode::Esc);
			let mut told = question("Q-1", None);
			told.told = 1;
			state.take(held(vec![told]));
			state.surprised = None;
			enter(&mut state, keys);
			let is_its = matches!(&state.mode, Mode::Asking(_, field)
				if field.text() == "Why? Now?");
			assert!(is_its, "{keys}: {:?}", state.mode);
			assert_eq!(state.typed().len(), 1);
		}
	}

	#[test]
	fn an_answer_is_new_until_it_is_opened() {
		let mut state = view(vec![question("Q-1", None)]);
		assert_eq!(press(&mut state, KeyCode::Enter), None);
		assert!(state.is_open);
		// It comes while the question is open, just as `c` is pressed.
		state.take(held(vec![answered(question("Q-1", None))]));
		assert_eq!(enter(&mut state, "c"), None);
		assert!(state.question().is_some_and(|it| it.is_new));
		let act = press(&mut state, KeyCode::Enter);
		let seen = Act::See(ROOT.to_owned(), "Q-1".to_owned(), 2);
		assert_eq!(act, Some(seen.clone()));
		state.is_open = false;
		assert_eq!(state.click(state.selected), Some(seen));
	}

	/// Foreman goes to one by its ID, a closed one too.
	#[test]
	fn one_is_gone_to_by_its_id() {
		let mut closed = question("Q-1", Some("T-1"));
		closed.closed_at = Some("2026-12-28T12:00:00Z".to_owned());
		let mut state = view(vec![closed]);
		state.pick(Tab::All);
		state.show("Q-1", None);
		assert_eq!(state.selected_key(), Some(Key::Question("Q-1".into())));
		assert!(state.is_open && state.tab == Tab::Questions);
	}

	/// The first topic of a project is selected by itself, and nobody may ever
	/// answer there.
	#[test]
	fn in_a_project_one_goes_where_a_chat_is_open() {
		let topic = |chats: &[&str], tabs: usize| {
			let mut state = view(vec![question("Q-1", Some("T-1"))]);
			state.chats = chats.iter().map(|it| chat(it)).collect();
			enter(&mut state, "nHow?");
			for _ in 0..tabs {
				press(&mut state, KeyCode::Tab);
			}
			let Some(Act::Ask(_, goes, (words, _), _)) =
				press(&mut state, KeyCode::Enter)
			else {
				panic!("it is put down");
			};
			assert_eq!(words, "How?");
			goes.topic
		};
		let first = Some("T-1".to_owned());
		let second = Some("T-2".to_owned());
		assert_eq!(topic(&[], 0), first);
		assert_eq!(topic(&["S-2"], 0), second);
		assert_eq!(topic(&["S-3"], 0), None);
		assert_eq!(topic(&["S-1", "S-2"], 0), first);
		assert_eq!(topic(&["S-2", "S-3"], 0), first);
		// And the person has the last word.
		assert_eq!(topic(&["S-2"], 1), None);
		assert_eq!(topic(&["S-2"], 2), first);
		// More on one that is there goes where that is.
		let mut state = view(vec![question("Q-1", Some("T-1"))]);
		enter(&mut state, "rSo");
		press(&mut state, KeyCode::Tab);
		assert!(matches!(&state.mode, Mode::Asking(asking, _)
			if asking.topic.as_deref() == Some("T-1")));
	}

	#[test]
	fn it_is_said_who_gets_one() {
		let mut state = view(Vec::new());
		let gets = |state: &State, topic| state.who_gets((topic, None), false);
		assert_eq!(
			gets(&state, Some("T-1")),
			"No chat that you use is open in topic export: the next one there \
			 gets it."
		);
		state.chats = vec![chat("S-2")];
		assert!(gets(&state, Some("T-1")).starts_with("No chat"));
		// One in no topic would wait for ever where every chat is in one.
		assert!(gets(&state, None).contains("S-2"));
		state.chats.push(chat("S-3"));
		assert!(gets(&state, None).contains("S-3"));
		// Of several it is the one used last, but for one that coordinates.
		let mut later = chat("S-4");
		later.used_at = 2;
		later.works = Some(true);
		state.chats.push(later);
		let words = gets(&state, None);
		assert!(words.contains("S-4") && words.contains("works now"));
		state.chats[1].leads = true;
		assert!(gets(&state, None).contains("S-3"));
	}

	/// A chat in the background is given none, so none is said to go there.
	#[test]
	fn one_in_the_background_is_not_named() {
		let worker = || Chat {
			is_attended: false,
			leads: true,
			used_at: 9,
			..chat("S-1")
		};
		let mut state = view(vec![question("Q-1", Some("T-1"))]);
		state.chats = vec![worker()];
		let mut one = question("Q-1", Some("T-1"));
		assert_eq!(
			state.whose_turn(&one),
			"No chat that you use is open in topic export: the next one there \
			 gets it."
		);
		let of_none = state.who_gets((None, None), false);
		assert!(of_none.starts_with("No chat that you use"), "{of_none}");
		// It was told by mistake: it goes to one that the person uses.
		one.told_to = Some("chat of S-1".to_owned());
		one.is_told = true;
		assert!(state.whose_turn(&one).starts_with("No chat"));
		state.chats.push(chat("S-2"));
		// Where the person asks, its topic does not count as one to ask in.
		enter(&mut state, "nHow?");
		let Some(Act::Ask(_, goes, _, gets)) =
			press(&mut state, KeyCode::Enter)
		else {
			panic!("it is put down");
		};
		assert_eq!(goes.topic.as_deref(), Some("T-2"));
		assert!(gets.contains("S-2"), "{gets}");
		// Written to it alone, it waits until the person comes there.
		one.chat = one.told_to.take();
		one.is_told = false;
		let words = state.whose_turn(&one);
		assert!(words.contains("once you have typed there"), "{words}");
	}

	/// The person came to it and sent nothing yet: nothing is given to it then,
	/// however long it is idle, nor at once.
	#[test]
	fn one_that_had_no_turn_gets_it_with_a_message() {
		let mut state = view(Vec::new());
		state.chats = vec![Chat {
			is_used: false,
			used_at: 0,
			..chat("S-1")
		}];
		let to = (Some("T-1"), Some("chat of S-1"));
		for is_urgent in [false, true] {
			let words = state.who_gets(to, is_urgent);
			assert!(words.contains("with its next message"), "{words}");
			assert!(!words.contains("idle for"), "{words}");
			assert!(!words.contains("at once"), "{words}");
		}
		state.chats[0].is_used = true;
		assert!(state.who_gets(to, false).contains("idle for 2 minutes"));
		assert!(state.who_gets(to, true).contains("at once"));
	}

	#[test]
	fn it_is_said_which_chat_has_one() {
		let mut state = view(Vec::new());
		state.chats = vec![chat("S-2"), chat("S-3")];
		let mut one = question("Q-1", None);
		one.told_to = Some("chat of S-3".to_owned());
		one.is_told = false;
		assert!(state.whose_turn(&one).starts_with("Goes to"));
		one.is_told = true;
		let words = state.whose_turn(&one);
		assert!(words.contains("S-3") && words.contains("has it"), "{words}");
		// It is closed: another gets it.
		state.chats.pop();
		assert!(state.whose_turn(&one).starts_with("Goes to"));
	}

	#[test]
	fn it_waits_since_the_first_word_without_an_answer() {
		let mut one = answered(question("Q-1", None));
		assert_eq!(since(&one), "2026-12-28T11:00:00Z");
		one.said
			.push(word(Speaker::Person, "And", "2026-12-28T12:00:00Z"));
		one.said
			.push(word(Speaker::Person, "so?", "2026-12-28T13:00:00Z"));
		one.waits = true;
		assert_eq!(since(&one), "2026-12-28T12:00:00Z");
		assert!(!is_late(&one, Some(LATE)) && is_late(&one, Some(LATE + 1)));
		one.waits = false;
		assert!(!is_late(&one, Some(LATE + 1)));
	}

	/// From another view one asks on what was selected there, and Enter on a
	/// question that is in the plan leads to its row.
	#[test]
	fn a_view_with_the_plan_asks_and_is_led_there() {
		let mut planned = question("Q-0001", Some("T-1"));
		planned.plan_row = Some("P-2 D".to_owned());
		let enter = KeyEvent::from(KeyCode::Enter);
		// By itself the ledger has no plan to go to.
		let mut alone = State::new(Some(ROOT.to_owned()));
		alone.take(held(vec![planned.clone()]));
		alone.show("Q-0001", None);
		alone.key(enter);
		assert!(alone.to_plan_row.is_none() && !alone.is_open);
		let mut state = State::new(Some(ROOT.to_owned()));
		state.build_in();
		state.take(held(vec![planned]));
		state.show("Q-0001", None);
		state.key(enter);
		assert_eq!(state.to_plan_row.take().as_deref(), Some("P-2 D"));
		assert!(state.is_open);
		state.ask_about(Some("W-05 (One place)"), Some("import"), None);
		assert!(state.typed().is_empty(), "nothing is typed yet");
		state.paste("! Why?");
		let sent = state.key(enter);
		let Some(Act::Ask(_, goes, (text, is_urgent), _)) = sent else {
			panic!("it is asked: {sent:?}");
		};
		assert_eq!(text, "About W-05 (One place): Why?");
		assert!(is_urgent && goes.topic.as_deref() == Some("T-2"));
		assert_eq!(goes.chat, None);
	}

	/// Where the person looks at the work of one chat, that one gets it.
	#[test]
	fn one_for_a_chat_goes_there_whatever_its_topic() {
		let begin = || {
			let mut state = view(Vec::new());
			state.chats = vec![chat("S-1"), chat("S-2")];
			state.ask_about(None, None, Some(("chat of S-2", "Zed trial")));
			state.paste("Why?");
			state
		};
		let send = |state: &mut State| {
			let sent = state.key(KeyEvent::from(KeyCode::Enter));
			let Some(Act::Ask(_, goes, _, gets)) = sent else {
				panic!("it is asked: {sent:?}");
			};
			(goes.topic, goes.chat, gets)
		};
		let to = Some("chat of S-2".to_owned());
		let second = Some("T-2".to_owned());
		let mut state = begin();
		let (topic, chat, gets) = send(&mut state);
		assert_eq!((topic, chat), (second.clone(), to.clone()));
		assert!(gets.contains("S-2"), "{gets}");
		// Tab has it go by the topic, on through all, and back to the chat.
		let mut state = begin();
		press(&mut state, KeyCode::Tab);
		let (topic, chat, _) = send(&mut state);
		assert_eq!((topic, chat), (Some("T-1".to_owned()), None));
		let mut state = begin();
		for _ in 0..4 {
			press(&mut state, KeyCode::Tab);
		}
		let (topic, chat, _) = send(&mut state);
		assert_eq!((topic, chat), (second, to.clone()));
		// One that is closed gets it later, unless the person says otherwise.
		let mut one = question("Q-1", Some("T-1"));
		one.chat = Some("gone".to_owned());
		let mut state = view(vec![one.clone()]);
		state.chats = vec![self::chat("S-1")];
		assert!(state.whose_turn(&one).contains("is not open"));
		// One with an older plugin may take it, which the person is to know.
		if let Some(old) = state.chats.last_mut() {
			old.works = None;
		}
		let words = state.whose_turn(&one);
		assert!(words.contains("older ledger-pane"), "{words}");
		if let Some(old) = state.chats.last_mut() {
			old.works = Some(false);
		}
		state.show("Q-1", None);
		let act = press(&mut state, KeyCode::Char('g'));
		assert!(matches!(act, Some(Act::Free(_, id, gets))
			if id == "Q-1" && gets.contains("S-1")));
	}
}
