//! What the ledger holds, as the store gives it.

/// The tracker of `bd`, whose tickets are called beads.
pub const BEADS: &str = "bd";

/// The status of a bead that `bd` had no longer when the plugin last asked.
pub const GONE: &str = "gone";

/// Who raised an item, or whom a change is told to, as the ledger names them:
/// a Claude Code session's ID, or `mcp:` and an ID for a chat of another
/// agent's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raiser(String);

impl Raiser {
	/// What the name of another agent's chat begins with. The plugin knows
	/// by it that an item is not Claude's to act on.
	const OTHER_AGENT: &str = "mcp:";

	/// The chat whose first recording began the ledger session `session`.
	/// It keeps this name when the person moves its work elsewhere.
	#[must_use]
	pub fn chat(session: &str) -> Self {
		Self(format!("{}{session}", Self::OTHER_AGENT))
	}

	/// A chat that gave no ledger session, and so cannot be told anything.
	#[must_use]
	pub fn unnamed() -> Self {
		Self(Self::OTHER_AGENT.to_owned())
	}

	/// A Claude Code session, by its ID.
	#[must_use]
	pub fn claude(session: &str) -> Self {
		Self(session.to_owned())
	}

	/// The name as the ledger holds it.
	#[must_use]
	pub fn as_str(&self) -> &str {
		&self.0
	}

	/// Whether it is a Claude Code session, which the plugin sends what waits
	/// for it. Any other agent asks the ledger for its own.
	#[must_use]
	pub fn is_claude(&self) -> bool {
		!self.0.starts_with(Self::OTHER_AGENT)
	}
}

/// Who changes an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By<'a> {
	/// A chat, which knows what it did.
	Agent(&'a Raiser),
	/// The person. The chat that raised the item is told.
	Person,
}

/// How a decision was settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
	/// The person decided.
	Resolved,
	/// It no longer applies.
	Dropped,
}

impl Outcome {
	/// The word the ledger keeps as the decision's status, and as the action
	/// of the event that settled it.
	#[must_use]
	pub const fn as_str(self) -> &'static str {
		match self {
			Self::Resolved => "resolved",
			Self::Dropped => "dropped",
		}
	}
}

/// A decision's outcome with the words given for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settlement {
	/// Whether it was decided or let go.
	pub outcome: Outcome,
	/// What was decided, or why it was dropped; `None` when no words were
	/// given.
	pub words: Option<String>,
}

/// What the person said of an open decision in the pane. It settles nothing:
/// whoever raised the decision judges whether it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
	/// The option they chose, or the reply they wrote.
	pub said: Said,
	/// When, as [`Item::created_at`] is written.
	pub at: String,
}

/// An answer the person gave while answers are held. No agent learns of it
/// until it is sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldAnswer {
	/// The option they chose, or the reply they wrote.
	pub said: Said,
	/// Whether it would be sent as things are. One given to an older wording
	/// is not: it is kept for the person alone to see.
	pub stands: bool,
}

/// Whether answers are held, and how many are, in the whole ledger.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Batch {
	/// Whether an answer given now is held.
	pub is_on: bool,
	/// How many are held and would be sent.
	pub held: u32,
}

/// The two ways of answering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
	/// One of the options offered.
	Option(String),
	/// Words of their own.
	Reply(String),
}

impl Said {
	/// The words, whichever way they were given.
	#[must_use]
	pub fn text(&self) -> &str {
		match self {
			Self::Option(text) | Self::Reply(text) => text,
		}
	}
}

/// One decision or ticket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
	/// Its ID: the ledger's own for a decision, its tracker's for a ticket.
	pub id: String,
	/// The ledger session it is in.
	pub ledger_session: String,
	/// What it is about, as it was given; it may hold anything.
	pub title: String,
	/// Who raised it.
	pub raiser: Raiser,
	/// When it was recorded: ISO 8601 in UTC, which sorts as text.
	pub created_at: String,
	/// When it was settled, written likewise; `None` while it is outstanding.
	pub settled_at: Option<String>,
	/// What only a decision or only a ticket has.
	pub kind: ItemKind,
}

/// What sets the two kinds of item apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemKind {
	/// Something the person is asked to decide.
	Decision {
		/// The choices offered.
		options: Vec<String>,
		/// How it was settled; `None` while it is open.
		settlement: Option<Settlement>,
		/// What the person last said of it, if that still stands.
		answer: Option<Answer>,
		/// What they said that is held in a batch, and has not been sent.
		held: Option<HeldAnswer>,
		/// When it was last reworded.
		edited_at: Option<String>,
		/// The bead the person promoted it to.
		promoted_to: Option<String>,
	},
	/// An issue in some tracker, as it was last reported.
	Ticket {
		/// The tracker's name, in lowercase.
		tracker: String,
		/// The tracker's own word for where it stands; empty when none was
		/// reported.
		status: String,
		/// Where the tracker shows it.
		url: Option<String>,
		/// When the status was reported.
		reported_at: String,
	},
}

impl Item {
	/// Whether it still waits on someone.
	#[must_use]
	pub const fn is_outstanding(&self) -> bool {
		self.settled_at.is_none()
	}

	/// Whether it is a ticket of `bd`.
	#[must_use]
	pub fn is_bead(&self) -> bool {
		matches!(&self.kind, ItemKind::Ticket { tracker, .. } if tracker == BEADS)
	}

	/// What it is called: see [`name`].
	#[must_use]
	pub fn name(&self) -> String {
		match &self.kind {
			ItemKind::Decision { .. } => name("", &self.id),
			ItemKind::Ticket { tracker, .. } => name(tracker, &self.id),
		}
	}
}

/// What an item is called: a decision or bead by its ID, any other ticket by
/// its tracker too, since two trackers may share an ID. `tracker` is empty for
/// a decision.
#[must_use]
pub fn name(tracker: &str, id: &str) -> String {
	if tracker.is_empty() || tracker == BEADS {
		id.to_owned()
	} else {
		format!("{tracker} {id}")
	}
}

/// Who said something on a question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speaker {
	/// The person, whose question it is.
	Person,
	/// The agent that answers.
	Agent,
}

impl Speaker {
	/// The ledger's word for them.
	#[must_use]
	pub const fn as_str(self) -> &'static str {
		match self {
			Self::Person => "person",
			Self::Agent => "agent",
		}
	}

	/// Whom the ledger's word names. Whatever is not the person is an agent.
	#[must_use]
	pub fn named(word: &str) -> Self {
		if word == "person" {
			Self::Person
		} else {
			Self::Agent
		}
	}
}

/// What was said on a question at one time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
	/// Who said it.
	pub who: Speaker,
	/// What, as it was given; it may hold anything, and many lines.
	pub words: String,
	/// Whether the agent asks the person back by it.
	pub is_asking: bool,
	/// When, as [`Item::created_at`] is written.
	pub at: String,
}

/// A question that the person put down for the agent, to be answered when it
/// suits the work. It is no [`Item`]: nothing waits on the person in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
	/// Its ID, `Q-` and four characters.
	pub id: String,
	/// The topic it is in, by ID; `None` for none.
	pub topic: Option<String>,
	/// The Claude chat that the person wrote it to, by its ID; `None` where it
	/// goes by its topic.
	pub chat: Option<String>,
	/// All that was said, the question itself first.
	pub said: Vec<Word>,
	/// Whether it goes to the agent at once.
	pub is_urgent: bool,
	/// Whether the person said something that the agent has yet to answer.
	pub waits: bool,
	/// Whether the agent said something that the person has not opened.
	pub is_new: bool,
	/// The bead it became.
	pub bead: Option<String>,
	/// The row of foreman's plan that has that bead, as foreman calls it.
	pub plan_row: Option<String>,
	/// The Claude chat that was last given it.
	pub told_to: Option<String>,
	/// How much of what was said that chat was given, from the first on.
	pub told: u32,
	/// Whether that was all.
	pub is_told: bool,
	/// Whether its last message is held back, as the person is changing it.
	pub is_held: bool,
	/// When it was put down, as [`Item::created_at`] is written.
	pub created_at: String,
	/// When the person closed it, who alone may; `None` while it is open.
	pub closed_at: Option<String>,
}

impl Question {
	/// Whether the agent asked back, and the person has not written since.
	#[must_use]
	pub fn asks_again(&self) -> bool {
		self.said.last().is_some_and(|last| last.is_asking)
	}

	/// The last message, where the person can still change it: it is theirs, and
	/// no agent was given it.
	#[must_use]
	pub fn changeable(&self) -> Option<&Word> {
		let told = usize::try_from(self.told).unwrap_or(usize::MAX);
		let is_unread = self.waits && self.said.len() > told;
		let last = self.said.last();
		last.filter(|last| is_unread && last.who == Speaker::Person)
	}
}

/// A named group of ledger sessions, which the person makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Topic {
	/// Its ID.
	pub id: String,
	/// Its name, unique in the project whatever the case.
	pub name: String,
	/// Whether the person has put it away.
	pub is_archived: bool,
}

/// How much waits on the person in a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectSummary {
	/// The project's folder.
	pub root: String,
	/// How many of its decisions are open.
	pub decisions: u32,
	/// How many of its tickets are, beads among them.
	pub tickets: u32,
	/// How many of those are beads.
	pub beads: u32,
	/// How many answers to its decisions are held in the batch.
	pub held: u32,
	/// How many of its open decisions have no answer that stands, held or sent.
	pub left: u32,
	/// How many questions for the agent the person has not closed.
	pub questions: u32,
	/// How many of those have an answer that is new to the person.
	pub answers: u32,
}

/// Where items are filed: one for each chat, until the person rearranges
/// them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
	/// Its ID.
	pub id: String,
	/// The day it began, or the person's name for it.
	pub name: String,
	/// The topic it is in, by ID.
	pub topic: Option<String>,
}

/// All that a project's ledger holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Contents {
	/// Every item, newest first.
	pub items: Vec<Item>,
	/// Every question of the person's for the agent, newest first.
	pub questions: Vec<Question>,
	/// Every topic, by name.
	pub topics: Vec<Topic>,
	/// Every ledger session, newest first.
	pub sessions: Vec<Session>,
	/// The batch, which is the whole ledger's and not the project's alone.
	pub batch: Batch,
}

/// An answer that waits for the chat that raised the decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingAnswer {
	/// The decision's ID.
	pub id: String,
	/// Its wording.
	pub title: String,
	/// What the person said.
	pub said: Said,
}

/// A change the person made in the pane to something of a chat's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
	/// The tracker of the ticket `id` names; empty for anything else.
	pub tracker: String,
	/// The item's ID, or that of the topic or ledger session changed.
	pub id: String,
	/// Its title or name at the time.
	pub title: String,
	/// The ledger's word for what was done, such as `dropped`. Other versions
	/// may write words this one does not know.
	pub action: String,
	/// What the action needs besides: a resolution, a bead, where it moved.
	pub detail: Option<String>,
}

/// What a chat has to be told.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Waiting {
	/// Answers to decisions it has not settled, given until it does.
	pub answers: Vec<WaitingAnswer>,
	/// Changes the person made since it last asked, given once.
	pub changes: Vec<Change>,
	/// Whether some of it could not be read, and waits for the next call.
	pub is_partial: bool,
}
