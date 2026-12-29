//! What the view shows, and what each key does to it. Nothing here draws or
//! touches a review: it is given what the project has, and says what is to be
//! done with it.

use std::{
	collections::HashSet,
	path::{Path, PathBuf},
	rc::Rc,
	time::{Duration, Instant, SystemTime},
};

use jiff::tz::TimeZone;
use ratatui::{
	buffer::Buffer,
	crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
	layout::Position,
};

use tool_screen::Unsent;

use super::{
	code::Code,
	command,
	field::{Field, Laid},
	new::{self, Hand, Kind, New, Other},
	reviews::{Review, Standing},
	tree::Branch,
};
use crate::{
	handoff::{Chat, What},
	path::told,
	report::order,
	run::{Finding, SEVERITIES},
	start::Touched,
	text::{plain, trim},
};

/// Where the person is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Place {
	/// At the project's reviews.
	Reviews,
	/// In one of them, by its ID, at its findings.
	Findings(String),
	/// At what a new review can be of.
	Kinds,
	/// At what is in it, and who is to do it.
	Picking,
}

impl Place {
	/// How many steps from the project's reviews it is.
	const fn tier(&self) -> usize {
		match self {
			Self::Reviews => 0,
			Self::Findings(_) | Self::Kinds => 1,
			Self::Picking => 2,
		}
	}
}

/// One row of the list.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Row {
	/// A review.
	Review(Rc<Review>),
	/// A finding.
	Finding(Box<Finding>),
	/// A kind of new review.
	Kind(Kind),
	/// A file that a change touches.
	File(Touched),
	/// A file or folder of the project.
	Branch(Box<Branch>),
}

/// What tells one row from every other, whatever changes in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Key {
	/// A review's ID.
	Review(String),
	/// A finding's.
	Finding(String),
	/// A kind of new review.
	Kind(Kind),
	/// The path of a file or folder.
	Path(String),
}

impl Row {
	/// The row's key.
	fn key(&self) -> Key {
		match self {
			Self::Review(review) => Key::Review(review.id.clone()),
			Self::Finding(finding) => Key::Finding(finding.id.clone()),
			Self::Kind(kind) => Key::Kind(*kind),
			Self::File(file) => Key::Path(file.path.clone()),
			Self::Branch(branch) => Key::Path(branch.entry.path.clone()),
		}
	}

	/// Whether a key pressed for the one means the same for the other. A
	/// review that runs changes all the time, which is no surprise.
	fn is_like(&self, other: &Self) -> bool {
		match (self, other) {
			(Self::Review(one), Self::Review(other)) => {
				one.id == other.id && one.standing() == other.standing()
			}
			// What is done with these is done here alone.
			(
				Self::Kind(_) | Self::File(_) | Self::Branch(_),
				Self::Kind(_) | Self::File(_) | Self::Branch(_),
			) => true,
			_ => self == other,
		}
	}
}

/// What a person makes of a finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
	/// It is fixed.
	Fixed,
	/// It is no defect.
	Invalid,
	/// It is for later.
	Later,
}

impl Verdict {
	/// In the order of their numbers.
	pub(crate) const ALL: [Self; 3] = [Self::Fixed, Self::Invalid, Self::Later];

	/// What it is called.
	pub(crate) const fn name(self) -> &'static str {
		match self {
			Self::Fixed => "Fixed",
			Self::Invalid => "Not a defect",
			Self::Later => "Later",
		}
	}

	/// What the words with it are for.
	pub(crate) const fn hint(self) -> &'static str {
		match self {
			Self::Fixed => "the code handles it now",
			Self::Invalid => "with the reason",
			Self::Later => "with where it went",
		}
	}

	/// What the person is asked for.
	pub(crate) const fn question(self) -> &'static str {
		match self {
			Self::Fixed => "What changed? May be left empty.",
			Self::Invalid => "Why is it none?",
			Self::Later => "Where did it go, such as an issue?",
		}
	}

	/// How a run's files have it.
	pub(crate) const fn status(self) -> &'static str {
		match self {
			Self::Fixed => "fixed",
			Self::Invalid => "invalid",
			Self::Later => "deferred",
		}
	}

	/// What a run's files say.
	pub(crate) fn of(status: &str) -> Option<Self> {
		Self::ALL.into_iter().find(|one| one.status() == status)
	}
}

/// How long after what is selected changed by itself a key does nothing to it:
/// the person may have pressed it for what was there before.
pub(crate) const SURPRISE: Duration = Duration::from_millis(700);

/// How long word of something gone wrong is kept whatever is pressed.
const KEPT: Duration = Duration::from_millis(1500);

/// A finding that is written about, with its review: the person may be shown
/// another by then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct About {
	/// The review's ID.
	pub(crate) review: String,
	/// The finding, as the person read it.
	pub(crate) finding: Finding,
}

/// What was typed and not saved.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Draft {
	/// The review's ID.
	review: String,
	/// The finding's.
	finding: String,
	/// What it was for.
	verdict: Verdict,
	/// The text.
	text: String,
}

impl Draft {
	/// Whether it was typed for this.
	fn is_for(&self, about: &About, verdict: Verdict) -> bool {
		self.review == about.review
			&& self.finding == about.finding.id
			&& self.verdict == verdict
	}
}

/// What the person is asked before it is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Question {
	/// Whether to delete a review.
	Delete,
	/// Whether to end one that stopped.
	End,
}

/// What has the keyboard besides the list.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Mode {
	/// Nothing has.
	List,
	/// The list of keys is shown until any key.
	Help,
	/// What the reviews cost is, likewise.
	Sums,
	/// A field is typed in, about the finding.
	Writing(Box<About>, Verdict, Field),
	/// Something is asked about the review.
	Asking(Question, Rc<Review>),
}

/// Something to be done to a review, or with the view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Act {
	/// To record what became of a finding, with words if there are any.
	Settle(Box<About>, Verdict, String),
	/// To open a finding again.
	Unsettle(Box<About>),
	/// To close a review, by its ID.
	Close(String),
	/// To open one again.
	Reopen(String),
	/// To delete one.
	Delete(String),
	/// To end one that stopped.
	End(String),
	/// To open a finding's place in an editor.
	Open(Box<Finding>),
	/// To hand a new review to a chat.
	Give(Chat, What, bool),
	/// To take it back.
	TakeBack,
	/// To start Claude Code with it, or to copy its command.
	Command(Other, What, bool),
	/// To put this text on the clipboard.
	Copy(String),
	/// To end the view.
	Quit,
}

/// What an act came to, in words for the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Done {
	/// It was done.
	Yes(String),
	/// It was not, and what they typed for it is kept.
	No(String),
}

/// Which part of the screen the mouse is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Over {
	/// The list.
	List,
	/// The details beside it.
	Detail,
	/// The code across the bottom.
	Code,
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
	/// The first line of the code that is shown, and the last that can be.
	pub(crate) code: (usize, usize),
	/// How far the table of costs can be scrolled.
	pub(crate) sums: usize,
	/// Where the text of a field is.
	pub(crate) field: Laid,
}

/// The view, but for how it looks.
#[derive(Debug)]
pub(crate) struct State {
	/// Whether foreman's view opened this one, and is waited for to come back.
	pub(crate) is_from_foreman: bool,
	/// Where it was when the first key was pressed.
	came_to: Option<Place>,
	/// The folder that a review begun here is of: the project's, or one of its
	/// worktrees.
	pub(crate) root: PathBuf,
	/// That worktree's name, where it is another folder than the project's.
	pub(crate) begins_in: Option<String>,
	/// Its name: the folder's.
	pub(crate) project: String,
	/// Where the person is.
	pub(crate) place: Place,
	/// What is picked for a new review.
	pub(crate) new: New,
	/// The project's reviews, the newest first.
	pub(crate) reviews: Vec<Rc<Review>>,
	/// The only ones that are listed, by their IDs; `None` for all.
	pub(crate) only: Option<HashSet<String>>,
	/// The worktrees there are, where they share one place for their reviews.
	pub(crate) worktrees: Vec<String>,
	/// Whether the reviews are of several, so that each is to say of which.
	pub(crate) names_worktrees: bool,
	/// The rows of the list.
	pub(crate) rows: Vec<Row>,
	/// How much is left out of the list for being done.
	pub(crate) hidden: usize,
	/// The selected row, by its place among them.
	pub(crate) selected: usize,
	/// Whether findings that are dealt with are shown.
	pub(crate) shows_done: bool,
	/// Whether closed reviews are.
	pub(crate) shows_closed: bool,
	/// Whether the person went into the selected row's details.
	pub(crate) is_open: bool,
	/// How far they are scrolled.
	pub(crate) scroll: usize,
	/// The code of the selected finding.
	pub(crate) code: Option<Rc<Code>>,
	/// The first line of it to show, where the person scrolled it.
	pub(crate) code_from: Option<usize>,
	/// What has the keyboard.
	pub(crate) mode: Mode,
	/// What there is to tell the person, and whether something went wrong.
	pub(crate) notice: Option<(String, bool)>,
	/// When that was said.
	noticed: Option<Instant>,
	/// When what is selected last changed without the person's doing.
	surprised: Option<Instant>,
	/// Whether a click on an option was just refused, as they had just moved.
	pub(crate) is_refused: bool,
	/// What the last drawing showed the details of.
	drawn: Option<Key>,
	/// Whether the details are beside the list, where the person said so with
	/// a key; else the settings and the width decide.
	pub(crate) is_side: Option<bool>,
	/// What the last drawing showed.
	seen: Seen,
	/// The first line of the table of costs that is shown.
	pub(crate) sums_from: usize,
	/// What was typed and put aside.
	drafts: Vec<Draft>,
	/// The time, for how long something has been so.
	pub(crate) now: SystemTime,
	/// Where the person is, for when a review was made.
	pub(crate) zone: TimeZone,
	/// Whether the reviews were ever read.
	is_read: bool,
}

impl State {
	/// A view of a project's reviews, which are yet to be read.
	pub(crate) fn new(root: PathBuf, now: SystemTime, zone: TimeZone) -> Self {
		let name = root.file_name().unwrap_or(root.as_os_str());
		Self {
			is_from_foreman: false,
			came_to: None,
			project: name.to_string_lossy().into_owned(),
			root,
			begins_in: None,
			place: Place::Reviews,
			new: New::default(),
			reviews: Vec::new(),
			only: None,
			worktrees: Vec::new(),
			names_worktrees: false,
			rows: Vec::new(),
			hidden: 0,
			selected: 0,
			shows_done: false,
			shows_closed: true,
			is_open: false,
			scroll: 0,
			code: None,
			code_from: None,
			mode: Mode::List,
			notice: None,
			noticed: None,
			surprised: None,
			is_refused: false,
			drawn: None,
			is_side: None,
			seen: Seen::default(),
			sums_from: 0,
			drafts: Vec::new(),
			now,
			zone,
			is_read: false,
		}
	}

	/// The reviews that are listed, but for the closed ones that are hidden.
	pub(crate) fn listed(&self) -> impl Iterator<Item = &Rc<Review>> {
		let is_wanted = |one: &&Rc<Review>| {
			let only = self.only.as_ref();
			only.is_none_or(|only| only.contains(&one.id))
		};
		self.reviews.iter().filter(is_wanted)
	}

	/// Goes to the list with only these reviews, or all of them, from wherever
	/// the person is by now. A new one is of the folder `root` from now on; if
	/// it `is_elsewhere`, and not in the project's own, that is said.
	pub(crate) fn come_to(
		&mut self,
		reviews: Option<Vec<String>>,
		root: &Path,
		is_elsewhere: bool,
	) {
		self.put_aside();
		self.came_to = None;
		if self.root != root {
			self.new = New::default();
			self.root = root.to_owned();
		} else if matches!(self.new.hand, Hand::Waiting(..)) {
			(self.new.hand, self.new.awaited) = (Hand::Choosing, None);
		}
		let name = root.file_name().unwrap_or(root.as_os_str());
		self.begins_in =
			is_elsewhere.then(|| name.to_string_lossy().into_owned());
		self.only = reviews.map(|all| all.into_iter().collect());
		self.place = Place::Reviews;
		self.gather();
		self.selected = 0;
		self.close();
	}

	/// What was typed and is not sent, in this project.
	pub(crate) fn unsent(&self, project: &str) -> Vec<Unsent> {
		let aside = self.drafts.iter().map(|one| (&one.finding, &one.review));
		let open = match &self.mode {
			Mode::Writing(about, _, field) if !field.text().is_empty() => {
				Some((&about.finding.id, &about.review))
			}
			_ => None,
		};
		let all = aside.chain(open).map(|(finding, review)| Unsent {
			project: project.to_owned(),
			of: format!("{finding} of the review {review}"),
		});
		let mut all: Vec<Unsent> = all.collect();
		// Several may be for one finding.
		all.sort();
		all.dedup();
		all
	}

	/// How many of the project's reviews are at work, or have findings that
	/// wait. One whose reviewer is gone is not at work.
	pub(crate) fn open_count(&self) -> usize {
		let is_open = |one: &&Rc<Review>| match one.standing() {
			Standing::Running => one.stopped_for(self.now).is_none(),
			standing => standing == Standing::Open,
		};
		self.reviews.iter().filter(is_open).count()
	}

	/// The review whose findings are shown, or that is selected.
	pub(crate) fn review(&self) -> Option<&Rc<Review>> {
		match (&self.place, self.rows.get(self.selected)) {
			(Place::Findings(id), _) => {
				self.reviews.iter().find(|one| one.id == *id)
			}
			(Place::Reviews, Some(Row::Review(review))) => Some(review),
			_ => None,
		}
	}

	/// Where the review stands that the person is in.
	fn standing(&self) -> Option<Standing> {
		let is_within = matches!(self.place, Place::Findings(_));
		let review = self.review().filter(|_| is_within);
		review.map(|review| review.standing())
	}

	/// The selected finding.
	pub(crate) fn finding(&self) -> Option<&Finding> {
		match self.rows.get(self.selected) {
			Some(Row::Finding(finding)) => Some(finding),
			_ => None,
		}
	}

	/// Takes the reviews as they are now. What is selected and what is typed
	/// stay as they are.
	pub(crate) fn take(&mut self, reviews: Vec<Rc<Review>>) {
		let (place, stood) = (self.place.clone(), self.standing());
		self.reviews = reviews;
		let of = self.reviews.iter().map(|one| one.worktree(&self.worktrees));
		self.names_worktrees =
			!self.worktrees.is_empty() && of.collect::<HashSet<_>>().len() > 1;
		if let Place::Findings(id) = &self.place
			&& !self.reviews.iter().any(|one| one.id == *id)
		{
			self.place = Place::Reviews;
		}
		let old = self.rows.get(self.selected).cloned();
		self.follow();
		if matches!(self.place, Place::Kinds | Place::Picking) {
			// What comes and goes there does so with the person's own keys.
			self.is_read = true;
			return;
		}
		self.gather();
		if let Some(old) = &old {
			self.select(&old.key());
		} else {
			self.selected = 0;
			self.close();
		}
		let is_like = match (&old, self.rows.get(self.selected)) {
			(Some(old), Some(new)) => old.is_like(new),
			(old, new) => old.is_none() && new.is_none(),
		};
		// What `c` does goes by where the review stands, whatever is selected.
		let is_like = is_like && stood == self.standing();
		if self.is_read && (self.place != place || !is_like) {
			self.surprised = Some(Instant::now());
		}
		self.is_read = true;
	}

	/// Goes to the review that was handed over, once it begins, if the person
	/// still waits for it. What was picked for it has done its work.
	fn follow(&mut self) {
		let Some(before) = &self.new.awaited else {
			return;
		};
		if matches!(self.new.hand, Hand::Waiting(..)) {
			return;
		}
		// Their names begin with when they were made. It may be over already,
		// when Claude Code had the terminal meanwhile.
		let mut newer = self.reviews.iter().take_while(|one| one.id > *before);
		let begun = newer.find(|one| {
			let written = one.written.as_ref();
			written.is_ok_and(|written| {
				// One of another worktree may be about the same.
				let of = &written.facts.worktree;
				let is_here = if of.is_empty() {
					one.folder.ancestors().nth(2) == Some(&*self.root)
				} else {
					*of == told(&self.root)
				};
				is_here && self.new.is_of(&written.facts)
			})
		});
		let Some(id) = begun.map(|one| one.id.clone()) else {
			return;
		};
		self.new = New {
			changes: None,
			..New::default()
		};
		if let Some(only) = &mut self.only {
			only.insert(id.clone());
		}
		if matches!(self.place, Place::Kinds | Place::Picking) {
			self.go_to(id);
			self.say("The review has begun.", false);
		}
	}

	/// Shows a new review as it is now, after something in it was looked up.
	pub(crate) fn renew(&mut self) {
		if !matches!(self.place, Place::Kinds | Place::Picking) {
			return;
		}
		let old = self.selected_key();
		self.gather();
		if let Some(old) = old {
			self.select(&old);
		}
		if !self.new.kinds().contains(&self.new.kind) {
			self.new.kind = Kind::Code;
		}
	}

	/// Takes the chats that are open now. When others are there than before, a
	/// number may mean another one.
	pub(crate) fn take_chats(&mut self, chats: Vec<Chat>) -> bool {
		let before = self.new.chats.clone();
		if self.new.take_chats(chats) {
			self.surprised = Some(Instant::now());
		}
		self.new.chats != before
	}

	/// Stops waiting for chats to answer. Without any, the numbers are for other
	/// ways from now on.
	pub(crate) fn stop_looking(&mut self) {
		if self.new.is_looking {
			self.new.is_looking = false;
			if self.new.chats.is_empty() {
				self.surprised = Some(Instant::now());
			}
		}
	}

	/// `n`: goes to what a new review can be of. What was picked before stays,
	/// but what git said of it is asked again.
	fn begin(&mut self) {
		self.new.changes = None;
		self.new.hand = Hand::Choosing;
		self.new.tree.forget_files();
		self.place = Place::Kinds;
		self.gather();
		self.selected = 0;
		self.close();
		self.select(&Key::Kind(self.new.kind));
	}

	/// Goes on to what is in a kind of review.
	fn choose_kind(&mut self, kind: Kind) {
		match self.new.change(kind) {
			Some(Err(why)) => {
				let words = format!("This cannot be reviewed: {why}.");
				self.say(words, true);
				return;
			}
			Some(Ok(change)) if change.files.is_empty() => {
				self.say("Nothing changed there.", true);
				return;
			}
			None if kind != Kind::Code => {
				self.say("Git is still asked what changed.", true);
				return;
			}
			_ => {}
		}
		self.new.kind = kind;
		self.new.hand = Hand::Choosing;
		self.place = Place::Picking;
		self.gather();
		self.selected = 0;
		self.close();
	}

	/// Does what a number does where a review is handed over.
	fn hand_over(&mut self, number: usize) -> Option<Act> {
		if !(1..=self.new.numbers()).contains(&number) {
			return None;
		}
		if !self.new.is_other() && number == self.new.numbers() {
			self.new.hand = Hand::Other;
			return None;
		}
		let is_deep = self.new.is_deep;
		// A name that a chat has to refuse is not handed to it.
		let what = self.new.what().and_then(|what| {
			command::arguments(&what, is_deep, &self.root, &self.root)
				.map(|_| what)
		});
		let what = match what {
			Ok(what) => what,
			Err(why) => {
				self.say(why, true);
				return None;
			}
		};
		if self.new.is_other() {
			let other = *self.new.others().get(number - 1)?;
			return Some(Act::Command(other, what, is_deep));
		}
		let chat = self.new.chats.get(number - 1)?.clone();
		Some(Act::Give(chat, what, is_deep))
	}

	/// Notes that a review which begins from now on is the one that was asked
	/// for.
	fn expect(&mut self) {
		let newest = self.reviews.first().map(|one| one.id.clone());
		self.new.awaited = Some(newest.unwrap_or_default());
	}

	/// Takes word that the review was left for a chat.
	pub(crate) fn given(&mut self, chat: Chat) {
		self.expect();
		self.new.hand = Hand::Waiting(chat, Instant::now());
	}

	/// Takes word that the chat has it.
	pub(crate) fn taken(&mut self) {
		if let Hand::Waiting(chat, _) = &self.new.hand {
			self.new.hand = Hand::Taken(chat.clone());
		}
	}

	/// Takes word that it was taken back, by the person or for having waited
	/// too long.
	pub(crate) fn taken_back(&mut self, is_lapsed: bool) {
		self.new.hand = Hand::Choosing;
		self.new.awaited = None;
		if is_lapsed {
			let words = "The chat did not take it, so it was taken back and \
			             will not start. Is the chat still open?";
			self.say(words, true);
		} else {
			self.say("Taken back. Nothing starts.", false);
		}
	}

	/// Takes word that a command for it is about to be used.
	pub(crate) fn commanded(&mut self) {
		self.expect();
	}

	/// Moves the mark on the selected file or folder on.
	fn mark(&mut self) {
		let Some(Row::Branch(branch)) = self.rows.get(self.selected) else {
			return;
		};
		if let Err(why) = self.new.tree.mark(&branch.entry) {
			self.say(why, true);
		}
		self.regather();
	}

	/// Opens or closes the selected folder; `None` for whichever it is not.
	fn unfold(&mut self, is_open: Option<bool>) {
		let Some(Row::Branch(branch)) = self.rows.get(self.selected) else {
			return;
		};
		if branch.entry.is_folder && branch.depth > 0 {
			let is_open = is_open.unwrap_or(!branch.is_open);
			self.new.tree.open(&branch.entry.path, is_open);
			self.regather();
		}
	}

	/// Whether the person may change what is picked: not while it waits for a
	/// chat, or that has it.
	pub(crate) fn is_picking(&self) -> bool {
		self.place == Place::Picking
			&& matches!(self.new.hand, Hand::Choosing | Hand::Other)
	}

	/// Does what a key does where a review is picked and handed over, if it
	/// means something else there than elsewhere.
	fn picking_key(&mut self, code: KeyCode) -> Option<Option<Act>> {
		let is_picking = self.is_picking();
		let act = match code {
			KeyCode::Char('x' | 'u') | KeyCode::Esc | KeyCode::Backspace
				if matches!(self.new.hand, Hand::Waiting(..)) =>
			{
				Some(Act::TakeBack)
			}
			KeyCode::Char('u') | KeyCode::Backspace | KeyCode::Esc
				if self.new.hand == Hand::Other =>
			{
				self.new.hand = Hand::Choosing;
				None
			}
			KeyCode::Char('n') if matches!(self.new.hand, Hand::Taken(_)) => {
				self.new.hand = Hand::Choosing;
				None
			}
			KeyCode::Char(' ') if is_picking => {
				self.mark();
				None
			}
			KeyCode::Right if is_picking => {
				self.unfold(Some(true));
				None
			}
			KeyCode::Left if is_picking => {
				self.unfold(Some(false));
				None
			}
			KeyCode::Char('d') if is_picking => {
				self.new.is_deep = !self.new.is_deep;
				None
			}
			KeyCode::Char('c') if is_picking => {
				self.new.tree.marks.clear();
				self.regather();
				None
			}
			KeyCode::Char(digit @ '1'..='9') => {
				self.hand_over(digit as usize - '0' as usize)
			}
			KeyCode::Char('s' | 'c' | 'x' | 'o' | 'n' | ' ' | 'd') => None,
			_ => return None,
		};
		Some(act)
	}

	/// Makes the rows anew.
	fn gather(&mut self) {
		(self.rows, self.hidden) = (Vec::new(), 0);
		if self.place == Place::Kinds {
			let kinds = self.new.kinds().iter();
			self.rows = kinds.map(|kind| Row::Kind(*kind)).collect();
			return;
		}
		if self.place == Place::Picking {
			self.rows = if self.new.kind == Kind::Code {
				let rows = self.new.tree.rows().into_iter();
				rows.map(|one| Row::Branch(Box::new(one))).collect()
			} else {
				new::files(&self.new).into_iter().map(Row::File).collect()
			};
			return;
		}
		let Place::Findings(id) = &self.place else {
			let mut shown: Vec<_> = self.listed().cloned().collect();
			let all = shown.len();
			if !self.shows_closed {
				shown.retain(|one| one.standing() != Standing::Closed);
			}
			self.hidden = all - shown.len();
			self.rows = shown.into_iter().map(Row::Review).collect();
			return;
		};
		let review = self.reviews.iter().find(|one| one.id == *id);
		let mut found: Vec<&Finding> = review
			.map_or(&[][..], |one| one.findings())
			.iter()
			.collect();
		// The worst first; what is dealt with after it, by what became of it.
		found.sort_by(|a, b| {
			let group = |one: &Finding| {
				let mut after = Verdict::ALL.iter();
				let after = after.position(|it| it.status() == one.status);
				after.map_or_else(
					|| {
						let of = |known: &&str| *known == one.severity;
						let at = SEVERITIES.iter().position(of);
						if one.is_older {
							SEVERITIES.len()
						} else {
							at.unwrap_or(0)
						}
					},
					|at| SEVERITIES.len() + 1 + at,
				)
			};
			(group(a), order(&a.id)).cmp(&(group(b), order(&b.id)))
		});
		let open = found.iter().filter(|one| one.status == "open").count();
		// With nothing open, what became of it all is what is left to see.
		if !self.shows_done && open > 0 {
			self.hidden = found.len() - open;
			found.truncate(open);
		}
		let row = |one: &Finding| Row::Finding(Box::new(one.clone()));
		self.rows = found.into_iter().map(row).collect();
	}

	/// Selects the row of this key, or what took its place in the list, and
	/// closes the details when they are another's.
	fn select(&mut self, key: &Key) {
		let found = self.rows.iter().position(|row| row.key() == *key);
		if let Some(at) = found {
			self.selected = at;
			return;
		}
		self.selected = self.selected.min(self.rows.len().saturating_sub(1));
		self.close();
	}

	/// Leaves the details, and what was scrolled.
	const fn close(&mut self) {
		self.is_open = false;
		self.scroll = 0;
		self.code_from = None;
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
		self.is_within() || self.place.tier() > top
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
		self.drawn = (seen.is_side || self.is_open)
			.then(|| self.selected_key())
			.flatten();
		self.scroll = self.scroll.min(seen.further);
		self.sums_from = self.sums_from.min(seen.sums);
		is_other
	}

	/// The first line of the list that was shown last.
	pub(crate) const fn top(&self) -> usize {
		self.seen.top
	}

	/// The finding whose code is to be shown: the one whose details are.
	pub(crate) fn finding_shown(&self) -> Option<&Finding> {
		self.finding().filter(|_| self.seen.is_side || self.is_open)
	}

	/// The code of a finding, once it was read.
	pub(crate) fn code_of(&self, finding: &Finding) -> Option<&Code> {
		let line = usize::try_from(finding.line).unwrap_or(0);
		let code = self.code.as_deref();
		code.filter(|code| code.file == finding.file && code.line == line)
	}

	/// Takes the code of the finding that is shown.
	pub(crate) fn show_code(&mut self, code: Option<Rc<Code>>) {
		let place = |code: &Option<Rc<Code>>| {
			code.as_ref().map(|code| (code.file.clone(), code.line))
		};
		if place(&code) != place(&self.code) {
			self.code_from = None;
		}
		self.code = code;
	}

	/// Tells the person something.
	fn say(&mut self, words: impl Into<String>, is_error: bool) {
		self.notice = Some((words.into(), is_error));
		self.noticed = Some(Instant::now());
	}

	/// Takes what an act came to.
	pub(crate) fn done(&mut self, done: Done) {
		match done {
			Done::Yes(words) => {
				if let Mode::Writing(about, verdict, _) = &self.mode {
					self.drafts.retain(|one| !one.is_for(about, *verdict));
					self.mode = Mode::List;
				}
				self.say(words, false);
			}
			Done::No(words) => self.say(words, true),
		}
	}

	/// Goes to a review's findings.
	pub(crate) fn go_to(&mut self, id: String) {
		self.place = Place::Findings(id);
		self.gather();
		self.selected = 0;
		self.close();
	}

	/// Goes up to the reviews, to the one that was left; from what is picked
	/// for a new one, to what that can be of.
	fn up(&mut self) {
		if matches!(self.place, Place::Kinds | Place::Picking) {
			let is_taken = matches!(self.new.hand, Hand::Taken(_));
			let is_picking = self.place == Place::Picking && !is_taken;
			self.place = if is_picking {
				Place::Kinds
			} else {
				Place::Reviews
			};
			self.gather();
			self.selected = 0;
			self.close();
			if is_picking {
				self.select(&Key::Kind(self.new.kind));
			}
			return;
		}
		if let Place::Findings(id) = self.place.clone() {
			self.place = Place::Reviews;
			if self
				.reviews
				.iter()
				.any(|one| one.id == id && one.standing() == Standing::Closed)
			{
				// It may have been closed just now, and would be gone.
				self.shows_closed = true;
			}
			self.gather();
			self.selected = 0;
			self.close();
			self.select(&Key::Review(id));
		}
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
		let by = if is_down { 1 } else { -1 };
		if self.is_open && is_more {
			self.scroll = self.scroll.saturating_add_signed(by);
		} else {
			self.move_by(by);
		}
	}

	/// Goes into the selected review, or into or out of a finding's details.
	fn enter(&mut self) {
		match self.rows.get(self.selected) {
			Some(Row::Review(review)) => self.go_to(review.id.clone()),
			Some(Row::Finding(_)) => {
				self.is_open = !self.is_open;
				self.scroll = 0;
			}
			Some(Row::Kind(kind)) => {
				let kind = *kind;
				self.choose_kind(kind);
			}
			Some(Row::Branch(_)) if self.is_picking() => self.unfold(None),
			Some(Row::Branch(_) | Row::File(_)) | None => {}
		}
	}

	/// The selected finding, to write about.
	fn about(&self) -> Option<Box<About>> {
		let Place::Findings(review) = &self.place else {
			return None;
		};
		Some(Box::new(About {
			review: review.clone(),
			finding: self.finding()?.clone(),
		}))
	}

	/// Begins writing about the selected finding, going on with what was typed
	/// for it before.
	fn write(&mut self, verdict: Verdict) {
		let Some(about) = self.about() else {
			return;
		};
		let draft = self.drafts.iter().find(|one| one.is_for(&about, verdict));
		let text = draft.map(|one| one.text.clone()).unwrap_or_default();
		self.mode = Mode::Writing(about, verdict, Field::new(text));
	}

	/// Leaves the field, keeping what is typed in it.
	fn put_aside(&mut self) {
		if let Mode::Writing(about, verdict, field) = &self.mode {
			self.drafts.retain(|one| !one.is_for(about, *verdict));
			if !field.text().is_empty() {
				self.drafts.push(Draft {
					review: about.review.clone(),
					finding: about.finding.id.clone(),
					verdict: *verdict,
					text: field.text().to_owned(),
				});
			}
		}
		self.mode = Mode::List;
	}

	/// Puts the details beside the list, or beneath the row, whichever they are
	/// not now. What the person was reading is still on the screen after.
	fn switch_layout(&mut self) {
		let is_side = !self.seen.is_side;
		self.is_side = Some(is_side);
		// The next key may come before the next drawing.
		self.seen.is_side = is_side;
		self.is_open = !is_side && self.finding().is_some();
		self.scroll = 0;
	}

	/// What the selected row is of.
	pub(crate) fn selected_key(&self) -> Option<Key> {
		self.rows.get(self.selected).map(Row::key)
	}

	/// The numbers that do something to the selected finding: three for one
	/// that is open, and one that opens it again.
	pub(crate) fn numbers(&self) -> &'static [usize] {
		if !matches!(self.place, Place::Findings(_)) {
			return &[];
		}
		let standing = self.review().map(|one| one.standing());
		match (standing, self.finding()) {
			(Some(Standing::Running | Standing::Closed) | None, _)
			| (_, None) => &[],
			(_, Some(finding)) if finding.status == "open" => &[1, 2, 3],
			_ => &[4],
		}
	}

	/// `1` to `4`: decides on the selected finding, or opens it again.
	fn answer(&mut self, number: usize) -> Option<Act> {
		if self.place == Place::Kinds {
			let kind = *self.new.kinds().get(number - 1)?;
			self.select(&Key::Kind(kind));
			self.choose_kind(kind);
			return None;
		}
		self.finding()?;
		if !self.numbers().contains(&number) {
			match self.review().map(|one| one.standing()) {
				Some(Standing::Running) => {
					self.say("The review is still running.", true);
				}
				Some(Standing::Closed) => {
					self.say("The review is closed; c opens it again.", true);
				}
				_ => {}
			}
			return None;
		}
		// What is not on the screen is not decided on unread.
		if !self.seen.is_side && !self.is_open {
			self.is_open = true;
			return None;
		}
		// Nor is what will be there with the next drawing: keys may come
		// faster than a slow terminal draws.
		if self.drawn != self.selected_key() {
			return None;
		}
		self.choose(number)
	}

	/// Does what a number does, once it is known to be meant.
	fn choose(&mut self, number: usize) -> Option<Act> {
		if !self.numbers().contains(&number) {
			return None;
		}
		if let Some(verdict) = Verdict::ALL.get(number - 1) {
			self.write(*verdict);
			return None;
		}
		self.about().map(Act::Unsettle)
	}

	/// `c`: closes the review, or opens a closed one again.
	fn close_review(&mut self) -> Option<Act> {
		let review = Rc::clone(self.review()?);
		match review.standing() {
			Standing::Closed => Some(Act::Reopen(review.id.clone())),
			Standing::Running => {
				self.say("The review is still running.", true);
				None
			}
			Standing::Unreadable => {
				self.say("This review cannot be read.", true);
				None
			}
			_ if review.open() > 0 => {
				let words = match review.open() {
					1 => "A finding is still open.".to_owned(),
					open => format!("{open} findings are still open."),
				};
				self.say(words, true);
				None
			}
			_ => Some(Act::Close(review.id.clone())),
		}
	}

	/// `x`: asks whether to delete a closed review, or to end one that stopped.
	fn put_away(&mut self) {
		let Some(review) = self.review().cloned() else {
			return;
		};
		if review.standing() == Standing::Closed {
			self.mode = Mode::Asking(Question::Delete, review);
		} else if review.stopped_for(self.now).is_some() {
			self.mode = Mode::Asking(Question::End, review);
		} else if review.standing() == Standing::Running {
			let quiet = review.written.as_ref().map(|it| it.facts.quiet());
			let minutes = quiet.unwrap_or_default().as_secs() / 60;
			let words = format!(
				"The review is still running. It can be ended once nothing in \
				 it has changed for {minutes} minutes."
			);
			self.say(words, true);
		} else {
			self.say("Only a closed review can be deleted.", true);
		}
	}

	/// Shows other rows than before, keeping to the selected one.
	pub(crate) fn regather(&mut self) {
		let old = self.selected_key();
		self.gather();
		if let Some(old) = old {
			self.select(&old);
		}
	}

	/// Does what a key pressed in the list does.
	fn list_key(&mut self, code: KeyCode) -> Option<Act> {
		self.sets_out();
		if self.place == Place::Picking
			&& let Some(act) = self.picking_key(code)
		{
			return act;
		}
		let page = isize::try_from(self.seen.page.max(2) - 1).unwrap_or(1);
		match code {
			KeyCode::Up | KeyCode::Char('k') => self.step(false),
			KeyCode::Down | KeyCode::Char('j') => self.step(true),
			KeyCode::PageUp => self.move_by(-page),
			KeyCode::PageDown => self.move_by(page),
			KeyCode::Home => self.move_by(isize::MIN),
			KeyCode::End => self.move_by(isize::MAX),
			KeyCode::Enter => self.enter(),
			KeyCode::Esc => return self.go_back(),
			KeyCode::Backspace | KeyCode::Char('u') => self.up(),
			KeyCode::Char('q') => return Some(Act::Quit),
			KeyCode::Char('?') => self.mode = Mode::Help,
			KeyCode::Char('$') => {
				self.sums_from = 0;
				self.mode = Mode::Sums;
			}
			KeyCode::Char('s') => {
				match self.place {
					Place::Reviews => self.shows_closed = !self.shows_closed,
					Place::Findings(_) => self.shows_done = !self.shows_done,
					Place::Kinds | Place::Picking => {}
				}
				self.regather();
			}
			KeyCode::Char('v') => self.switch_layout(),
			KeyCode::Char('n') => self.begin(),
			KeyCode::Char('a')
				if self.place == Place::Reviews && self.only.is_some() =>
			{
				self.only = None;
				self.regather();
			}
			KeyCode::Char('o') => {
				let finding = self.finding()?.clone();
				return Some(Act::Open(Box::new(finding)));
			}
			KeyCode::Char('c') => return self.close_review(),
			KeyCode::Char('x') => self.put_away(),
			KeyCode::Char('y') => {
				let texts = self.texts();
				return (!texts.is_empty())
					.then(|| Act::Copy(texts.join("\n")));
			}
			KeyCode::Char(digit @ '1'..='4') => {
				return self.answer(digit as usize - '0' as usize);
			}
			_ => {}
		}
		None
	}

	/// What the field's text is to do, when it can be saved.
	fn send(&mut self) -> Option<Act> {
		let Mode::Writing(about, verdict, field) = &self.mode else {
			return None;
		};
		let text = trim(field.text()).to_owned();
		if text.is_empty() && *verdict != Verdict::Fixed {
			self.say("Write a word on it, or press Esc to leave it.", true);
			return None;
		}
		Some(Act::Settle(about.clone(), *verdict, text))
	}

	/// Does what a key pressed in a field does.
	fn field_key(&mut self, key: KeyEvent) -> Option<Act> {
		let Mode::Writing(_, _, field) = &mut self.mode else {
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
	/// down. Many terminals do not tell a held key from one pressed again, so
	/// each one refused has the next wait as long again.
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
		matches!(self.mode, Mode::Writing(..))
	}

	/// Does what a key does, and returns what is to be done.
	pub(crate) fn key(&mut self, key: KeyEvent) -> Option<Act> {
		let is_control = key.modifiers.contains(KeyModifiers::CONTROL);
		let is_marked = self.marked_text().is_some();
		if is_control && key.code == KeyCode::Char('c') && !is_marked {
			return Some(Act::Quit);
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
				let is_acting = matches!(
					key.code,
					KeyCode::Char('1'..='9' | 'c' | 'x' | 'o' | ' ')
				);
				if is_acting && !self.is_meant(key.kind) {
					return None;
				}
				self.list_key(key.code)
			}
			Mode::Help => {
				self.mode = Mode::List;
				None
			}
			Mode::Sums => {
				self.sums_key(key.code);
				None
			}
			Mode::Writing(..) => self.field_key(key),
			Mode::Asking(question, review) => {
				let id = review.id.clone();
				let act = match question {
					Question::Delete => Act::Delete(id),
					Question::End => Act::End(id),
				};
				self.mode = Mode::List;
				(key.code == KeyCode::Char('y')).then_some(act)
			}
		}
	}

	/// Takes a click where a field may be, and says whether one is there: the
	/// next character goes where it was.
	pub(crate) fn click_field(&mut self, at: Position) -> bool {
		match &mut self.mode {
			Mode::Writing(_, _, field) => field.click(at, self.seen.field),
			_ => false,
		}
	}

	/// The texts of the selected finding as the screen shows them, but for how
	/// their lines are broken to fit.
	pub(crate) fn texts(&self) -> Vec<String> {
		let Some(finding) = self.finding() else {
			return Vec::new();
		};
		let place = super::draw::place(finding);
		let texts = [
			finding.summary.as_str(),
			place.as_deref().unwrap_or_default(),
			&finding.failure_scenario,
			&finding.evidence,
			&finding.resolution,
			&finding.settled_command,
			&finding.settled_showed,
		];
		let also = finding.also_at.iter().map(String::as_str);
		let texts = texts.into_iter().chain(also).map(str::trim);
		texts.filter(|it| !it.is_empty()).map(plain).collect()
	}

	/// The text that is marked in a field.
	pub(crate) fn marked_text(&self) -> Option<&str> {
		match &self.mode {
			Mode::Writing(_, _, field) => field.marked_text(),
			_ => None,
		}
	}

	/// Shows on the screen what is marked in a field.
	pub(crate) fn show_marked(&self, screen: &mut Buffer) {
		if let Mode::Writing(_, _, field) = &self.mode {
			field.show_marked(screen, self.seen.field);
		}
	}

	/// Marks in a field up to where the mouse was dragged.
	pub(crate) fn drag_field(&mut self, at: Position) {
		if let Mode::Writing(_, _, field) = &mut self.mode {
			field.drag(at, self.seen.field);
		}
	}

	/// Takes text pasted, which only a field has a use for.
	pub(crate) fn paste(&mut self, text: &str) {
		if let Mode::Writing(_, _, field) = &mut self.mode {
			field.insert(text);
		}
	}

	/// Takes a click on a row: it selects one, and goes into one selected.
	pub(crate) fn click(&mut self, row: usize) {
		if self.mode != Mode::List || row >= self.rows.len() {
			return;
		}
		self.sets_out();
		self.notice = None;
		if self.is_picking() {
			// Here it does what is done most, as Space does.
			self.selected = row;
			self.mark();
		} else if row == self.selected {
			self.enter();
		} else {
			self.selected = row;
			self.close();
		}
	}

	/// Takes a click on a tier's name in the trail, counted from the project's
	/// reviews down. On the one the person is at it does nothing.
	pub(crate) fn click_trail(&mut self, tier: usize) {
		let is_waiting = matches!(self.new.hand, Hand::Waiting(..));
		if self.mode == Mode::List && tier == 0 && !is_waiting {
			self.sets_out();
			self.notice = None;
			while self.place != Place::Reviews {
				self.up();
			}
		}
	}

	/// Takes a click on what a number does.
	pub(crate) fn click_option(&mut self, number: usize) -> Option<Act> {
		if self.mode != Mode::List {
			return None;
		}
		self.notice = None;
		if self.place == Place::Picking {
			return self.hand_over(number);
		}
		self.choose(number)
	}

	/// Scrolls the table of costs; the next drawing says how far that can go.
	fn scroll_sums(&mut self, by: isize) {
		self.sums_from = self.sums_from.saturating_add_signed(by);
	}

	/// Does what a key says while the table of costs is shown: any that does
	/// not scroll closes it.
	fn sums_key(&mut self, code: KeyCode) {
		match code {
			KeyCode::Down | KeyCode::Char('j') => self.scroll_sums(1),
			KeyCode::Up | KeyCode::Char('k') => self.scroll_sums(-1),
			KeyCode::PageDown => self.scroll_sums(10),
			KeyCode::PageUp => self.scroll_sums(-10),
			KeyCode::Home => self.sums_from = 0,
			KeyCode::End => self.sums_from = self.seen.sums,
			_ => self.mode = Mode::List,
		}
	}

	/// Takes a turn of the wheel.
	pub(crate) fn wheel(&mut self, is_down: bool, over: Over) {
		if self.mode == Mode::Sums {
			self.scroll_sums(if is_down { 1 } else { -1 });
		}
		if self.mode != Mode::List {
			return;
		}
		let by = if is_down { 1 } else { -1 };
		// Beneath the row the details are in the list.
		let is_within =
			self.is_open && !self.seen.is_side && self.seen.further > 0;
		if over == Over::Code {
			let (from, last) = self.seen.code;
			let from = self.code_from.unwrap_or(from);
			let from = from.saturating_add_signed(by * 3).min(last);
			self.code_from = Some(from);
		} else if over == Over::Detail || is_within {
			let scroll = self.scroll.saturating_add_signed(by);
			self.scroll = scroll.min(self.seen.further);
		} else {
			self.move_by(by);
		}
	}
}

#[cfg(test)]
mod tests {
	use super::{
		super::reviews::made::{dealt, finding, review, with},
		*,
	};

	/// The newest review of the tests.
	const NEW: &str = "20261224T034800Z-aaa";
	/// An older one.
	const OLD: &str = "20261221T143100Z-bbb";

	/// A key pressed.
	fn press(state: &mut State, code: char) -> Option<Act> {
		let code = match code {
			'\n' => KeyCode::Enter,
			'\x1b' => KeyCode::Esc,
			c => KeyCode::Char(c),
		};
		state.key(KeyEvent::from(code))
	}

	/// Has the view drawn, with the details beside the list.
	fn draw(state: &mut State) {
		state.saw(Seen {
			is_side: true,
			page: 20,
			..Seen::default()
		});
	}

	/// Types words.
	fn type_in(state: &mut State, words: &str) {
		for c in words.chars() {
			assert_eq!(press(state, c), None);
		}
	}

	/// The findings of the newest review.
	fn findings() -> Vec<Finding> {
		vec![
			finding("F1", "low", "one"),
			dealt(finding("F2", "high", "two"), "fixed", "done"),
			finding("F10", "high", "three"),
			finding("F3", "high", "four"),
			dealt(finding("F4", "low", "five"), "deferred", "#1"),
			dealt(finding("F5", "low", "six"), "invalid", "no"),
		]
	}

	/// Takes these reviews, as if nothing had surprised the person for long.
	fn give(state: &mut State, reviews: Vec<Review>) {
		state.take(reviews.into_iter().map(Rc::new).collect());
		state.surprised = None;
	}

	/// A view with two reviews, at the findings of the newest.
	fn at_findings() -> State {
		let mut state = State::new(
			"/work/harbor-app".into(),
			SystemTime::UNIX_EPOCH,
			TimeZone::UTC,
		);
		let old = with(review(OLD, Vec::new()), |facts| facts.is_closed = true);
		give(&mut state, vec![review(NEW, findings()), old]);
		press(&mut state, '\n');
		draw(&mut state);
		state
	}

	/// The names of the rows.
	fn rows(state: &State) -> Vec<String> {
		let name = |row: &Row| match row.key() {
			Key::Review(id) | Key::Finding(id) | Key::Path(id) => id,
			Key::Kind(kind) => kind.name().to_owned(),
		};
		state.rows.iter().map(name).collect()
	}

	/// Whoever may not end a review yet is told how long that takes for it.
	#[test]
	fn it_is_told_when_a_running_review_can_be_ended() {
		for (has_copy, words) in [(false, "10 minutes"), (true, "45 minutes")] {
			let mut state = at_findings();
			let running = with(review(NEW, findings()), |facts| {
				facts.state = "running".into();
				if has_copy {
					facts.exact = Some(crate::run::Exact {
						kind: "staged".into(),
						commit: String::new(),
						tree: "a".into(),
						head: String::new(),
						base: "b".into(),
						paths: Vec::new(),
						is_held: false,
						moved_on: String::new(),
					});
				}
			});
			state.now = running.changed.expect("it says when");
			give(&mut state, vec![running]);
			press(&mut state, 'x');
			let (said, _) = state.notice.clone().expect("it is told");
			assert!(said.contains(words), "{said}");
		}
	}

	/// What is worst comes first, and what is done waits to be asked for.
	#[test]
	fn findings_are_listed_by_how_bad_they_are() {
		let mut state = at_findings();
		assert_eq!(rows(&state), ["F3", "F10", "F1"]);
		assert_eq!(state.hidden, 3);
		press(&mut state, 's');
		assert_eq!(rows(&state), ["F3", "F10", "F1", "F2", "F5", "F4"]);
		press(&mut state, 's');
		let all_done: Vec<Finding> = findings()
			.into_iter()
			.map(|one| dealt(one, "fixed", ""))
			.collect();
		give(&mut state, vec![review(NEW, all_done)]);
		assert_eq!(rows(&state).len(), 6);
	}

	/// The person goes back to where they came from, also when that one was
	/// hidden for being closed.
	#[test]
	fn going_up_is_to_the_review_that_was_left() {
		let mut state = at_findings();
		press(&mut state, 'u');
		assert_eq!(state.selected_key(), Some(Key::Review(NEW.to_owned())));
		press(&mut state, 's');
		assert_eq!(rows(&state), [NEW]);
		press(&mut state, 's');
		press(&mut state, 'j');
		press(&mut state, '\n');
		assert_eq!(state.place, Place::Findings(OLD.to_owned()));
		state.click_trail(0);
		assert_eq!(state.selected_key(), Some(Key::Review(OLD.to_owned())));
	}

	/// Later and no defect are worth nothing to the next reader without a
	/// word; that something was fixed is.
	#[test]
	fn a_finding_is_decided_with_a_number_and_words() {
		for (number, verdict) in ['1', '2', '3'].into_iter().zip(Verdict::ALL) {
			let mut state = at_findings();
			assert_eq!(press(&mut state, number), None);
			let act = press(&mut state, '\n');
			let about = state.about().expect("one is selected");
			if verdict == Verdict::Fixed {
				let act = act.expect("no words are needed");
				assert_eq!(
					act,
					Act::Settle(about.clone(), verdict, String::new())
				);
			} else {
				assert_eq!(act, None);
				assert!(state.is_writing());
			}
			type_in(&mut state, " so it is ");
			let act = press(&mut state, '\n');
			let words = "so it is".to_owned();
			assert_eq!(act, Some(Act::Settle(about, verdict, words)));
		}
	}

	/// Words are not lost to a wrong key, or to somebody else's change.
	#[test]
	fn words_that_were_not_saved_are_kept() {
		let mut state = at_findings();
		press(&mut state, '2');
		type_in(&mut state, "by design");
		press(&mut state, '\n');
		state.done(Done::No("It has changed.".to_owned()));
		assert!(state.is_writing());
		press(&mut state, '\x1b');
		press(&mut state, '3');
		assert!(matches!(&state.mode, Mode::Writing(_, _, field)
			if field.text().is_empty()));
		press(&mut state, '\x1b');
		press(&mut state, '2');
		assert!(matches!(&state.mode, Mode::Writing(_, _, field)
			if field.text() == "by design"));
		press(&mut state, '\n');
		state.done(Done::Yes("Saved.".to_owned()));
		assert_eq!(state.mode, Mode::List);
		press(&mut state, '2');
		assert!(matches!(&state.mode, Mode::Writing(_, _, field)
			if field.text().is_empty()));
	}

	/// A finding that is dealt with has one number, which undoes that.
	#[test]
	fn a_settled_finding_is_opened_again_with_four() {
		let mut state = at_findings();
		assert_eq!(press(&mut state, '4'), None);
		assert_eq!(state.mode, Mode::List);
		press(&mut state, 's');
		for _ in 0..3 {
			press(&mut state, 'j');
		}
		draw(&mut state);
		assert_eq!(press(&mut state, '1'), None);
		assert_eq!(state.mode, Mode::List);
		let about = state.about().expect("one is selected");
		assert_eq!(about.finding.id, "F2");
		assert_eq!(press(&mut state, '4'), Some(Act::Unsettle(about)));
	}

	/// Reviewers may still write to it, and a closed one is not changed.
	#[test]
	fn nothing_is_decided_while_a_review_runs_or_once_it_is_closed() {
		for is_closed in [false, true] {
			let mut state = at_findings();
			let changed = with(review(NEW, findings()), |facts| {
				if is_closed {
					facts.is_closed = true;
				} else {
					facts.state = "running".to_owned();
				}
			});
			give(&mut state, vec![changed]);
			draw(&mut state);
			assert_eq!(press(&mut state, '1'), None);
			assert_eq!(state.mode, Mode::List);
			assert!(matches!(state.notice, Some((_, true))));
			assert_eq!(state.click_option(1), None);
			assert_eq!(state.mode, Mode::List);
		}
	}

	/// With the details beneath the row a number shows them first.
	#[test]
	fn nothing_is_decided_unread() {
		let mut state = at_findings();
		state.saw(Seen::default());
		press(&mut state, '1');
		assert_eq!((state.is_open, &state.mode), (true, &Mode::List));
		// Not drawn yet.
		press(&mut state, '1');
		assert_eq!(state.mode, Mode::List);
		state.saw(Seen::default());
		press(&mut state, '1');
		assert!(state.is_writing());
		press(&mut state, '\x1b');
		draw(&mut state);
		press(&mut state, 'j');
		press(&mut state, '1');
		assert_eq!(state.mode, Mode::List);
	}

	/// An agent settles what is selected just as the person presses a key.
	#[test]
	fn a_key_pressed_for_what_was_there_before_does_nothing() {
		let mut state = at_findings();
		let mut later = findings();
		later[3].summary = "reworded".to_owned();
		state.take(vec![Rc::new(review(NEW, later.clone()))]);
		draw(&mut state);
		assert_eq!(press(&mut state, '1'), None);
		assert_eq!(state.mode, Mode::List);
		assert!(matches!(state.notice, Some((_, true))));

		state.surprised = None;
		later[3].status = "fixed".to_owned();
		state.take(vec![Rc::new(review(NEW, later.clone()))]);
		assert_eq!(state.finding().expect("the next").id, "F10");
		draw(&mut state);
		assert_eq!(press(&mut state, '1'), None);
		assert_eq!(state.mode, Mode::List);

		// Another finding's change is none of it.
		state.surprised = None;
		later[0].summary = "reworded".to_owned();
		state.take(vec![Rc::new(review(NEW, later))]);
		draw(&mut state);
		press(&mut state, '1');
		assert!(state.is_writing());
	}

	/// What is written about stays the finding that was read.
	#[test]
	fn words_go_to_the_finding_they_were_begun_for() {
		let mut state = at_findings();
		press(&mut state, '1');
		give(&mut state, vec![review(OLD, Vec::new())]);
		assert_eq!(state.place, Place::Reviews);
		let act = press(&mut state, '\n');
		assert!(matches!(act, Some(Act::Settle(about, ..))
			if about.review == NEW && about.finding.id == "F3"));
	}

	/// `c` closes only what is dealt with, and undoes itself.
	#[test]
	fn a_review_is_closed_once_nothing_is_open() {
		let mut state = at_findings();
		assert_eq!(press(&mut state, 'c'), None);
		assert!(matches!(&state.notice, Some((words, true))
			if words == "3 findings are still open."));
		let done = vec![dealt(finding("F1", "low", "one"), "fixed", "")];
		give(&mut state, vec![review(NEW, done.clone())]);
		let act = press(&mut state, 'c');
		assert_eq!(act, Some(Act::Close(NEW.to_owned())));
		let closed = with(review(NEW, done), |facts| facts.is_closed = true);
		// Closed by somebody else, just as the person presses for it.
		state.take(vec![Rc::new(closed.clone())]);
		assert_eq!(press(&mut state, 'c'), None);
		give(&mut state, vec![closed]);
		let act = press(&mut state, 'c');
		assert_eq!(act, Some(Act::Reopen(NEW.to_owned())));
	}

	/// Deleting cannot be undone, and ending a review that runs would spoil it.
	#[test]
	fn deleting_and_ending_are_asked_about_first() {
		let mut state = at_findings();
		press(&mut state, 'x');
		assert_eq!(state.mode, Mode::List);
		press(&mut state, 'u');
		press(&mut state, 'j');
		for (key, act) in [('n', None), ('y', Some(Act::Delete(OLD.into())))] {
			press(&mut state, 'x');
			assert!(matches!(&state.mode, Mode::Asking(Question::Delete, _)));
			assert_eq!(press(&mut state, key), act);
			assert_eq!(state.mode, Mode::List);
		}
		let running = with(review(NEW, Vec::new()), |facts| {
			facts.state = "running".to_owned();
		});
		let at = running.changed.expect("it says when");
		give(&mut state, vec![running]);
		state.now = at + Duration::from_secs(60);
		press(&mut state, 'x');
		assert_eq!(state.mode, Mode::List);
		state.now = at + Duration::from_secs(660);
		press(&mut state, 'x');
		let act = press(&mut state, 'y');
		assert_eq!(act, Some(Act::End(NEW.to_owned())));
	}

	/// The code can be looked around in, and another finding's begins anew.
	#[test]
	fn the_wheel_scrolls_the_code() {
		let mut state = at_findings();
		state.saw(Seen {
			is_side: true,
			code: (30, 40),
			..Seen::default()
		});
		state.wheel(false, Over::Code);
		assert_eq!(state.code_from, Some(27));
		for _ in 0..9 {
			state.wheel(true, Over::Code);
		}
		assert_eq!(state.code_from, Some(40));
		let code = |file: &str| Some(Rc::new(Code::none(file, 1)));
		state.show_code(code("a"));
		assert_eq!(state.code_from, None);
		state.wheel(true, Over::Code);
		state.show_code(code("a"));
		assert!(state.code_from.is_some());
		state.show_code(code("b"));
		assert_eq!(state.code_from, None);
		let selected = state.selected;
		state.wheel(true, Over::List);
		assert_eq!(state.selected, selected + 1);
	}

	/// A chat of the tests.
	fn chat(id: &str) -> Chat {
		Chat {
			id: id.to_owned(),
			app: "Zed".to_owned(),
			name: String::new(),
			is_busy: false,
		}
	}

	/// A view at a new review of code, with two chats and a tree.
	fn picking() -> State {
		let held = tempfile::tempdir().expect("a folder can be made");
		for path in ["src/a.rs", "src/b.rs", "tools/c.rs"] {
			let path = held.path().join(path);
			std::fs::create_dir_all(path.parent().expect("a folder"))
				.expect("it is made");
			std::fs::write(path, "x").expect("it is written");
		}
		let mut state = at_findings();
		press(&mut state, 'n');
		state.new.changes = Some(None);
		state.renew();
		assert_eq!(rows(&state), ["Files and folders as they stand"]);
		press(&mut state, '\n');
		let settings = new::settings(held.path(), None);
		while let Some(folder) = state.new.tree.wanted() {
			let list = super::super::tree::list(
				held.path(),
				&folder,
				false,
				&settings,
			);
			state.new.tree.take(folder, list);
			state.renew();
		}
		assert!(state.take_chats(vec![chat("a"), chat("b")]));
		state.surprised = None;
		draw(&mut state);
		state
	}

	/// Has what is picked counted.
	fn count(state: &mut State) {
		let size = new::Size {
			files: 2,
			lines: 9,
			flagged: Vec::new(),
		};
		state.new.size = Some((state.new.picked(), Ok(size)));
	}

	/// The person picks, and the chat they chose gets it, once.
	#[test]
	fn what_is_picked_goes_to_the_chat_with_the_number() {
		let mut state = picking();
		assert_eq!(rows(&state), ["", "src", "tools"]);
		assert_eq!(press(&mut state, '1'), None);
		assert!(matches!(&state.notice, Some((words, true))
			if words.starts_with("Pick at least one")));
		press(&mut state, 'j');
		press(&mut state, ' ');
		press(&mut state, '\n');
		press(&mut state, 'd');
		assert_eq!(press(&mut state, '2'), None, "it is not counted yet");
		count(&mut state);
		let marks = [("src".to_owned(), crate::handoff::Mark::Picked)].into();
		let act = press(&mut state, '2');
		let what = What::Code { marks };
		assert_eq!(act, Some(Act::Give(chat("b"), what, true)));
		state.given(chat("b"));
		assert_eq!(press(&mut state, '2'), None);
		press(&mut state, ' ');
		assert_eq!(state.new.picked().len(), 1);
		assert_eq!(press(&mut state, 'x'), Some(Act::TakeBack));
		state.taken_back(false);
		assert_eq!(state.new.hand, Hand::Choosing);
		assert_eq!(state.new.picked().len(), 1);
	}

	/// A chat closes just as its number is pressed, and another one has it.
	#[test]
	fn a_number_is_not_taken_for_another_chat() {
		let mut state = picking();
		press(&mut state, ' ');
		count(&mut state);
		assert!(state.take_chats(vec![chat("b"), chat("c")]));
		assert_eq!(press(&mut state, '1'), None);
		assert!(matches!(state.notice, Some((_, true))));
		state.surprised = None;
		let act = press(&mut state, '1');
		assert!(matches!(act, Some(Act::Give(given, ..)) if given.id == "b"));
	}

	/// It is refused where the person sees it, and not in the chat.
	#[test]
	fn a_name_that_could_run_something_is_not_handed_over() {
		let mut state = picking();
		let mark = crate::handoff::Mark::Picked;
		state.new.tree.marks.insert("a`id`".to_owned(), mark);
		count(&mut state);
		assert_eq!(press(&mut state, '1'), None);
		assert!(matches!(&state.notice, Some((words, true))
			if words.contains("backtick")));
	}

	/// The first chat answers just as the person presses `1` for another way.
	#[test]
	fn a_number_waits_when_it_begins_to_mean_something_else() {
		let mut state = picking();
		press(&mut state, ' ');
		count(&mut state);
		state.new.can_start = true;
		for is_first in [true, false] {
			state.new.chats.clear();
			state.new.is_looking = true;
			if is_first {
				state.take_chats(vec![chat("a")]);
			} else {
				state.stop_looking();
			}
			assert_eq!(press(&mut state, '1'), None);
			assert!(matches!(state.notice, Some((_, true))));
			state.surprised = None;
			assert!(press(&mut state, '1').is_some());
		}
	}

	/// With no chat, and with another way wished for, there is the command.
	#[test]
	fn there_is_a_way_without_a_chat() {
		let mut state = picking();
		press(&mut state, ' ');
		count(&mut state);
		assert_eq!(press(&mut state, '3'), None);
		assert!(state.new.is_other());
		let act = press(&mut state, '1');
		assert!(matches!(act, Some(Act::Command(Other::Copy, ..))));
		press(&mut state, 'u');
		assert!(!state.new.is_other());
		state.take_chats(Vec::new());
		state.surprised = None;
		state.new.can_start = true;
		let act = press(&mut state, '1');
		assert!(matches!(act, Some(Act::Command(Other::Start, ..))));
	}

	/// The person watches what they asked for begin, unless they went on to
	/// something else.
	#[test]
	fn the_view_goes_to_the_review_that_was_handed_over() {
		let later = "20261224T120000Z-ccc";
		for is_left in [false, true] {
			let mut state = picking();
			press(&mut state, ' ');
			count(&mut state);
			state.given(chat("a"));
			state.taken();
			if is_left {
				press(&mut state, 'u');
				assert_eq!(state.place, Place::Reviews);
			}
			// Another chat's, of something else, is not taken for it.
			let other = review("20261224T110000Z-ddd", Vec::new());
			give(&mut state, vec![other.clone(), review(NEW, findings())]);
			assert!(state.new.awaited.is_some());
			let begun = with(review(later, Vec::new()), |facts| {
				facts.is_path = true;
				facts.paths = vec![".".to_owned()];
			});
			give(&mut state, vec![begun, other, review(NEW, findings())]);
			let place = if is_left {
				Place::Reviews
			} else {
				Place::Findings(later.to_owned())
			};
			assert_eq!(state.place, place);
			assert_eq!(state.new, New::default());
		}
	}

	/// The view must not say that it has begun while it still lies there, to be
	/// taken back by going elsewhere.
	#[test]
	fn a_review_that_waits_for_its_chat_has_not_begun() {
		let mut state = picking();
		press(&mut state, ' ');
		count(&mut state);
		state.given(chat("a"));
		let same = with(review("20261224T110000Z-ddd", vec![]), |facts| {
			facts.is_path = true;
			facts.paths = vec![".".to_owned()];
		});
		give(&mut state, vec![same, review(NEW, findings())]);
		assert_eq!(state.place, Place::Picking);
		assert!(matches!(state.new.hand, Hand::Waiting(..)));
	}

	/// Going back keeps what was picked.
	#[test]
	fn a_new_review_is_left_a_step_at_a_time() {
		let mut state = picking();
		press(&mut state, ' ');
		count(&mut state);
		press(&mut state, 'u');
		assert_eq!(state.place, Place::Kinds);
		press(&mut state, 'u');
		assert_eq!(state.place, Place::Reviews);
		press(&mut state, 'n');
		assert_eq!(state.new.picked().len(), 1);
		let change = new::Change {
			files: Vec::new(),
			commits: 0,
		};
		state.new.changes = Some(Some(new::Changes {
			branch: None,
			base: None,
			since: Err("there is no branch".to_owned()),
			uncommitted: Ok(change),
		}));
		state.renew();
		assert_eq!(rows(&state).len(), 3);
		for (key, words) in [('1', "no branch"), ('2', "Nothing changed")] {
			press(&mut state, key);
			assert_eq!(state.place, Place::Kinds);
			assert!(matches!(&state.notice, Some((said, true))
				if said.contains(words)));
		}
		press(&mut state, '3');
		assert_eq!(state.place, Place::Picking);
	}
}
