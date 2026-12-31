//! Where the person is in the view, and what each key does.
//!
//! A key never changes anything itself. It gives an [`Act`], which names what
//! it is about, so that nothing else can have taken its place by the time it is
//! done.

use std::{
	collections::HashMap,
	path::PathBuf,
	time::{Duration, Instant},
};

use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{
	KeyCode, KeyEvent, KeyEventKind, KeyModifiers,
};
use tool_screen::settings::change::{Change, Form};

use super::{
	changing::{Changing, Input},
	field::Field,
	found::Found,
	giving::Giving,
	load::Whose,
	paint::{Drawn, Key, Tab},
	painting::{self, Painting},
	screens::{all_of, job_of, names, targets, to_acknowledge},
	sets,
	shown::Pick,
};
use crate::{
	cleanup::{self, Age, Part},
	flow,
	kind::Step,
	named::Place,
	piece::{PieceId, Subject},
	plan::PlanId,
	release::{self, List},
	stage::Stage,
	text::{clip, counted, line},
	worktrees::removal::{Removal, What},
};

/// How long a key that changes something is not taken after the list changed
/// beneath the person.
const SURPRISE: Duration = Duration::from_millis(600);

/// The most time between the two clicks of a double one.
const DOUBLE: Duration = Duration::from_millis(500);

/// How far a page goes.
const PAGE: usize = 12;

/// A screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Screen {
	/// The board.
	Board,
	/// A piece.
	Piece(PieceId),
	/// The plan.
	Plan,
	/// A row of it, by its number.
	PlanRow(u32),
	/// A release of it, by its name.
	Release(String),
	/// Every plan of the project.
	Plans,
	/// What was retired.
	History,
	/// What can be deleted of finished work.
	Cleanup,
	/// The sessions.
	Sessions,
	/// What the board can show.
	Shown,
	/// What happened.
	Happened,
	/// The projects.
	Projects,
	/// What the computer is busy with.
	Load,
	/// The programs of one of those there.
	Programs(Whose),
	/// What work costs, or takes of the limits.
	Spending,
	/// The project's worktrees.
	Worktrees,
	/// One of them, by its folder.
	Worktree(String),
	/// The settings of the three tools.
	Settings,
	/// The colors and the layout of the three tools.
	Looks,
	/// What of the person's own settings the project could have.
	Giving,
	/// The end of a job's log.
	Log {
		/// What it is of.
		title: String,
		/// The folder that the job ran in, where the files are that it names.
		folder: PathBuf,
		/// Its lines.
		lines: Vec<String>,
	},
	/// A text that somebody wrote: that of a bead, or an agent's note.
	Text {
		/// What it is, `Bead`.
		what: &'static str,
		/// Its ID and title, or by whom it is and when.
		title: String,
		/// Its text.
		text: String,
	},
	/// The keys.
	Help,
}

/// What lies over a screen until it is done with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Over {
	/// A question before something is done.
	Ask {
		/// The question.
		question: String,
		/// What is done after a yes.
		act: Act,
	},
	/// Whether so many answers that the ledger holds are to be sent before the
	/// view ends.
	Leaving(u32),
	/// A line for a flag being typed.
	Write {
		/// On which piece.
		piece: PieceId,
		/// What is typed.
		field: Field,
	},
	/// To whom the work of a session is to go.
	Give {
		/// Whose.
		from: String,
		/// Those there were when it was asked, by ID and by what they are
		/// called: a digit must not come to mean another.
		targets: Vec<(String, String)>,
	},
	/// Into which release a row of the plan is to go.
	Into {
		/// The row.
		row: u32,
		/// What it is called.
		called: String,
		/// The releases there were when it was asked, as with
		/// [`Give`](Self::Give).
		names: Vec<String>,
	},
	/// A name being typed: that of a new release, or of the plan.
	Name {
		/// The row that is to go into the new release; without one it is the
		/// plan that is named.
		row: Option<u32>,
		/// What is typed.
		field: Field,
	},
	/// Which of several files is to be opened.
	Files(Vec<Place>),
	/// Words to look for being typed.
	Search,
	/// All keys of the screen beneath.
	Keys,
	/// A setting that is being changed.
	Change(Box<Changing>),
	/// A part of the screens whose looks are being changed.
	Paint(Box<Painting>),
}

/// Something that a key has done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Act {
	/// To end the view, once nothing is lost or left by it without a word.
	Quit,
	/// The same, though what was typed and not sent is lost.
	Lose,
	/// To put this text on the clipboard.
	Clip(String),
	/// The same with the texts of what is selected.
	ClipSelected,
	/// To send the answers that the ledger holds, and end the view.
	SendAndLeave,
	/// To end the view as things are.
	Leave,
	/// To retire these.
	Retire(Vec<Subject>),
	/// To bring one back.
	BringBack(Subject),
	/// To say something on a flag, and to open it where there is none.
	Say(PieceId, String),
	/// To close a flag.
	Close(PieceId),
	/// To stop a job.
	Stop(i64),
	/// To open a worker in this terminal, by its number.
	Attach(i64),
	/// To stop one.
	StopWorker(i64),
	/// To have a piece not go on by itself, with what runs of it.
	StopFlow(PieceId),
	/// To have it go on by itself.
	GoOn(PieceId),
	/// To end a standing approval.
	End(String),
	/// To call off a follow-up.
	CallOff(i64),
	/// To give the work of one session to another.
	Give {
		/// Whose.
		from: String,
		/// To whom.
		to: String,
	},
	/// To put a row of a plan into a release, or out of all.
	Put {
		/// The plan.
		plan: PlanId,
		/// The row.
		row: u32,
		/// The release.
		name: Option<String>,
	},
	/// To give a plan another name.
	Rename {
		/// The plan.
		plan: PlanId,
		/// The name.
		name: String,
	},
	/// To close the list of a release, or to open it again.
	SetList {
		/// The plan.
		plan: PlanId,
		/// The release.
		name: String,
		/// Which of the two.
		list: List,
	},
	/// To open the ledger at an item, by its name there.
	Answer(String),
	/// To put a question to the agent, about what is selected.
	Ask(Option<String>),
	/// To open the reviews of a piece.
	Reviews {
		/// Their IDs.
		ids: Vec<String>,
		/// The piece's worktree.
		folder: PathBuf,
	},
	/// To show a log.
	Log {
		/// What it is of.
		title: String,
		/// Its file.
		path: PathBuf,
		/// The folder that the job ran in.
		folder: PathBuf,
	},
	/// To open the file that is named where the person is, or to ask which.
	Named,
	/// To open this one.
	File(Place),
	/// To show the text of a bead, by its ID.
	Bead(String),
	/// To save a copy of the project, with the logs or without.
	Copy(bool),
	/// To delete these parts of finished work.
	Clean(Vec<Part>, Age),
	/// To look over the change of the setting that is being given, and ask.
	LookOver,
	/// The same of looks.
	LookOverLooks,
	/// To make it.
	Change(Vec<Change>),
	/// To look what of the person's own settings the project could have.
	Offer,
	/// To look over what giving it the ticked ones comes to, and ask.
	LookOverAll,
	/// To look whether this is to go of the worktree in this folder, and ask.
	Weigh(String, What),
	/// To delete it, as the question had it.
	Delete(Box<Removal>),
	/// To show another project.
	Go(String),
}

/// A key named at the foot, with the mouse's button down on it.
#[derive(Debug, Clone)]
struct HeldKey {
	/// The key.
	key: KeyEvent,
	/// When the button was pressed.
	when: Instant,
	/// In which column.
	column: u16,
	/// What was selected then, which the key is for.
	selected: Option<Key>,
}

/// What the person picked to be deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Picked {
	/// The parts.
	pub(crate) parts: Vec<Part>,
	/// Of work finished how long ago.
	pub(crate) age: Age,
	/// The copy that was saved since this screen was opened.
	pub(crate) copy: Option<PathBuf>,
	/// Whether the jobs' output is in that.
	pub(crate) has_logs: bool,
}

impl Default for Picked {
	/// What takes the room, of work that is a while ago.
	fn default() -> Self {
		Self {
			parts: vec![Part::Output, Part::Notes, Part::Results],
			age: Age::Week,
			copy: None,
			has_logs: false,
		}
	}
}

impl Picked {
	/// Whether what is picked goes with output that the saved copy lacks.
	pub(crate) fn lacks_output(&self) -> bool {
		let has = |part| self.parts.contains(&part);
		!self.has_logs && (has(Part::Output) || has(Part::Whole))
	}

	/// Picks a part, or leaves it. The output of a job goes with its result,
	/// and whoever picks the whole project picks everything.
	fn toggle(&mut self, part: Part) {
		let has = |all: &[Part], part| all.contains(&part);
		if has(&self.parts, part) {
			self.parts.retain(|one| {
				*one != part && (part != Part::Output || *one != Part::Results)
			});
		} else if part == Part::Whole {
			self.parts = vec![part];
		} else {
			self.parts.retain(|one| *one != Part::Whole);
			self.parts.push(part);
		}
		self.parts = cleanup::with_theirs(&self.parts);
	}
}

/// A look at the worktrees.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Round {
	/// Its number since their page was opened.
	number: u32,
	/// Whether all are counted in it, and not only those that never were.
	pub(crate) counts_all: bool,
}

impl Round {
	/// The one after it.
	const fn next(self, counts_all: bool) -> Self {
		Self {
			number: self.number + 1,
			counts_all,
		}
	}
}

/// Where the person is.
#[derive(Debug, Clone)]
pub(crate) struct Control {
	/// The screen.
	pub(crate) screen: Screen,
	/// Those it was come to from, each with what was selected there.
	back: Vec<(Screen, Option<Key>)>,
	/// What is selected.
	pub(crate) selected: Option<Key>,
	/// The plan that was picked from the project's, until the person is on the
	/// board again; `None` for that of the work at hand.
	pub(crate) plan: Option<PlanId>,
	/// Which of the ledger's items the board shows.
	pub(crate) tab: Tab,
	/// What the board shows.
	pub(crate) shown: Pick,
	/// Whose looks are shown: the place of a tool, or the one after them for
	/// all.
	pub(crate) paints: usize,
	/// Whether that was just picked, and its first item is to be selected.
	has_picked: bool,
	/// What lies over the screen.
	pub(crate) over: Option<Over>,
	/// What was said last, and whether it is bad.
	pub(crate) notice: Option<(String, bool)>,
	/// The words that the history is searched for.
	pub(crate) search: String,
	/// What was picked to be deleted.
	pub(crate) picked: Picked,
	/// Which look at the worktrees is wanted.
	pub(crate) round: Round,
	/// How many months before this one it is whose cost is shown.
	pub(crate) months_back: u32,
	/// The worktree of which something is being deleted, by its folder.
	pub(crate) deleting: Option<String>,
	/// What the project could have of the person's own settings.
	pub(crate) giving: Option<Giving>,
	/// Whether the settings are shown that nobody set.
	pub(crate) has_defaults: bool,
	/// How the person wants the boxes, where they said.
	pub(crate) is_stacked: Option<bool>,
	/// How the boxes stand now.
	pub(crate) stands_stacked: bool,
	/// Whether it still shows the project that it was started with.
	pub(crate) is_first: bool,
	/// What was drawn.
	pub(crate) drawn: Drawn,
	/// What was put aside while it was typed, by project and piece.
	drafts: HashMap<(String, PieceId), String>,
	/// The project that is shown.
	project: String,
	/// When the selection was last moved by other than the person.
	surprised: Option<Instant>,
	/// The key at the foot that the button was pressed on, until it is let go.
	held: Option<HeldKey>,
	/// Since when the keys at the foot have been as they are.
	keys_still: Instant,
}

impl Control {
	/// At the board.
	pub(crate) fn new(project: &str) -> Self {
		Self {
			shown: Pick::All,
			paints: 0,
			plan: None,
			screen: Screen::Board,
			back: Vec::new(),
			selected: None,
			tab: Tab::All,
			has_picked: false,
			over: None,
			notice: None,
			search: String::new(),
			picked: Picked::default(),
			round: Round::default(),
			months_back: 0,
			deleting: None,
			giving: None,
			has_defaults: false,
			is_stacked: None,
			stands_stacked: false,
			is_first: true,
			drawn: Drawn::default(),
			drafts: HashMap::new(),
			project: project.to_owned(),
			surprised: None,
			held: None,
			keys_still: Instant::now(),
		}
	}

	/// The piece that is shown whole.
	pub(crate) const fn piece(&self) -> Option<PieceId> {
		match self.screen {
			Screen::Piece(id) => Some(id),
			_ => None,
		}
	}

	/// The chat whose work the board shows alone.
	pub(crate) fn chat(&self) -> Option<String> {
		match &self.shown {
			Pick::Chat(id) => Some(id.clone()),
			_ => None,
		}
	}

	/// Has the board show this, and goes there.
	fn show(&mut self, pick: Pick) {
		self.shown = pick;
		self.screen = Screen::Board;
		self.back.clear();
		self.selected = None;
		self.surprised = None;
		self.drawn.scroll = 0;
	}

	/// The piece that is shown, or from which this screen was come to.
	pub(crate) fn piece_here(&self) -> Option<PieceId> {
		let behind = self.back.iter().rev().map(|(screen, _)| screen);
		let mut all = std::iter::once(&self.screen).chain(behind);
		all.find_map(|screen| match screen {
			Screen::Piece(id) => Some(*id),
			_ => None,
		})
	}

	/// The row of the plan likewise.
	pub(crate) fn plan_row_here(&self) -> Option<u32> {
		let behind = self.back.iter().rev().map(|(screen, _)| screen);
		let mut all = std::iter::once(&self.screen).chain(behind);
		all.find_map(|screen| match screen {
			Screen::PlanRow(number) => Some(*number),
			_ => None,
		})
	}

	/// Asks which of several files is to be opened, unless something else lies
	/// over the screen by now.
	pub(crate) fn choose(&mut self, places: Vec<Place>) {
		if self.over.is_none() {
			self.over = Some(Over::Files(places));
		}
	}

	/// Says something to the person.
	pub(crate) fn say(&mut self, words: impl Into<String>, is_bad: bool) {
		self.notice = Some((words.into(), is_bad));
	}

	/// Takes back what was said, where it still stands there.
	pub(crate) fn unsay(&mut self, words: &str) {
		self.notice.take_if(|(said, _)| said == words);
	}

	/// Goes to a screen, from which one can come back.
	pub(crate) fn go(&mut self, screen: Screen) {
		if self.screen == screen {
			return;
		}
		let from = std::mem::replace(&mut self.screen, screen);
		self.back.push((from, self.selected.take()));
		self.surprised = None;
		self.drawn.scroll = 0;
	}

	/// Goes back to where this screen was come to from.
	fn go_back(&mut self) {
		if let Some((screen, selected)) = self.back.pop() {
			self.screen = screen;
			self.selected = selected;
			self.search.clear();
			self.drawn.scroll = 0;
		}
	}

	/// Goes to a screen, or back from it.
	fn toggle(&mut self, screen: Screen) {
		if self.screen == screen {
			self.go_back();
		} else {
			self.go(screen);
		}
	}

	/// Starts anew in another project.
	pub(crate) fn at_project(&mut self, project: &str) {
		*self = Self {
			drafts: std::mem::take(&mut self.drafts),
			is_first: false,
			is_stacked: self.is_stacked,
			deleting: self.deleting.take(),
			..Self::new(project)
		};
	}

	/// Where in the grid the selection is: band, box, row.
	fn place(&self) -> Option<(usize, usize, usize)> {
		let selected = self.selected.as_ref()?;
		let grid = self.drawn.grid.iter().enumerate();
		grid.flat_map(|(band, boxes)| {
			let boxes = boxes.iter().enumerate();
			boxes.map(move |(at, keys)| (band, at, keys))
		})
		.find_map(|(band, at, keys)| {
			let row = keys.iter().position(|key| key == selected)?;
			Some((band, at, row))
		})
	}

	/// Takes note of what was drawn. Where the selected row is gone, another
	/// near it is selected.
	pub(crate) fn saw(&mut self, drawn: Drawn) -> bool {
		let before = self.place();
		if drawn.presses != self.drawn.presses {
			self.keys_still = Instant::now();
		}
		self.drawn = drawn;
		if std::mem::take(&mut self.has_picked) {
			let mut keys = self.drawn.grid.iter().flatten().flatten();
			let first = keys.find(|key| {
				matches!(key, Key::Question(_) | Key::Ticket(_) | Key::Flag(_))
			});
			if first.is_some() {
				self.selected = first.cloned();
				return true;
			}
		}
		if self.place().is_some() {
			return false;
		}
		let grid = &self.drawn.grid;
		let near = before.and_then(|(band, at, row)| {
			let keys = grid.get(band)?.get(at)?;
			keys.get(row).or_else(|| keys.last())
		});
		// A piece is what one comes for, whatever stands above it.
		let mut all = grid.iter().flatten().flatten();
		let piece = all.clone().find(|key| matches!(key, Key::Piece(_)));
		let is_board = self.screen == Screen::Board;
		// Nor is it a text about the whole page, or the way from a piece to the
		// plan.
		let is_piece = matches!(self.screen, Screen::Piece(_));
		let mut others = all.clone();
		let other = others.find(|key| match key {
			Key::Whole(..) | Key::Release(_) => false,
			Key::PlanRow(_) | Key::Plan(_) => !is_piece,
			_ => true,
		});
		let first = piece.filter(|_| is_board).or(other);
		let first = first.or_else(|| all.next());
		let new = near.or(first).cloned();
		if before.is_some() || self.selected.is_some() {
			self.surprised = Some(Instant::now());
		}
		let has_changed = self.selected != new;
		self.selected = new;
		has_changed
	}

	/// Selects the row that is `by` rows further down in its box, or in the
	/// boxes after it.
	fn step(&mut self, by: isize) {
		let Some((band, at, row)) = self.place() else {
			return;
		};
		let grid = &self.drawn.grid;
		let keys = &grid[band][at];
		let to = row.saturating_add_signed(by);
		let is_out = by < 0 && row == 0 || to >= keys.len();
		if !is_out {
			self.selected = keys.get(to).cloned();
			return;
		}
		if by.unsigned_abs() > 1 {
			let end = if by < 0 { keys.first() } else { keys.last() };
			self.selected = end.cloned();
			return;
		}
		// Into the next band: the box beneath, else its first with a row.
		let next = if by < 0 {
			band.checked_sub(1)
		} else {
			Some(band + 1)
		};
		let Some(boxes) = next.and_then(|next| grid.get(next)) else {
			return;
		};
		let into = boxes
			.get(at)
			.filter(|keys| !keys.is_empty())
			.or_else(|| boxes.iter().find(|keys| !keys.is_empty()));
		let key = into
			.and_then(|keys| if by < 0 { keys.last() } else { keys.first() });
		self.selected = key.or(self.selected.as_ref()).cloned();
	}

	/// Selects a row in the next box at one side.
	fn aside(&mut self, is_right: bool) {
		let Some((band, at, row)) = self.place() else {
			return;
		};
		let boxes = &self.drawn.grid[band];
		let has_any = |at: &usize| !boxes[*at].is_empty();
		let next = if is_right {
			(at + 1..boxes.len()).find(has_any)
		} else {
			(0..at).rev().find(has_any)
		};
		if let Some(next) = next {
			let keys = &boxes[next];
			self.selected = keys.get(row).or_else(|| keys.last()).cloned();
		}
	}

	/// Selects the first row of the next box, or of the one before.
	fn next_box(&mut self, is_back: bool) {
		let firsts: Vec<&Key> = self
			.drawn
			.grid
			.iter()
			.flatten()
			.filter_map(|keys| keys.first())
			.collect();
		if firsts.is_empty() {
			return;
		}
		let (band, at) =
			self.place().map_or((0, 0), |(band, at, _)| (band, at));
		let grid = &self.drawn.grid;
		let own = grid.get(band).and_then(|it| it.get(at)?.first());
		let here = firsts.iter().position(|key| Some(*key) == own).unwrap_or(0);
		let count = firsts.len();
		let to = if is_back { here + count - 1 } else { here + 1 } % count;
		self.selected = Some(firsts[to].clone());
	}

	/// Selects the first or the last row of the box.
	fn end(&mut self, is_last: bool) {
		if let Some((band, at, _)) = self.place() {
			let keys = &self.drawn.grid[band][at];
			let key = if is_last { keys.last() } else { keys.first() };
			self.selected = key.cloned();
		}
	}

	/// The piece that a key is about: the selected one, or the one shown.
	fn about(&self) -> Option<PieceId> {
		match &self.selected {
			Some(Key::Piece(id) | Key::Flag(id)) => Some(*id),
			_ => self.piece(),
		}
	}

	/// The worktree that is shown whole or selected, by its folder.
	fn tree(&self) -> Option<String> {
		match (&self.screen, &self.selected) {
			(Screen::Worktree(folder), _)
			| (Screen::Worktrees, Some(Key::Tree(folder))) => Some(folder.clone()),
			_ => None,
		}
	}

	/// Has the worktrees looked at once more, as something of one is gone.
	pub(crate) fn look_at_trees_again(&mut self) {
		self.round = self.round.next(false);
	}

	/// Whether the person is typing.
	pub(crate) fn is_writing(&self) -> bool {
		match &self.over {
			Some(Over::Write { .. } | Over::Name { .. } | Over::Search) => true,
			Some(Over::Change(it)) => matches!(it.input, Input::Typed(_)),
			_ => false,
		}
	}

	/// The field that is typed in, if one is open.
	const fn field(&self) -> Option<&Field> {
		match &self.over {
			Some(Over::Write { field, .. } | Over::Name { field, .. }) => {
				Some(field)
			}
			Some(Over::Change(it)) => match &it.input {
				Input::Typed(field) => Some(field),
				Input::Picked(..) => None,
			},
			_ => None,
		}
	}

	/// The same, to be changed.
	const fn field_mut(&mut self) -> Option<&mut Field> {
		match &mut self.over {
			Some(Over::Write { field, .. } | Over::Name { field, .. }) => {
				Some(field)
			}
			Some(Over::Change(it)) => match &mut it.input {
				Input::Typed(field) => Some(field),
				Input::Picked(..) => None,
			},
			_ => None,
		}
	}

	/// The text that is marked in a field.
	pub(crate) fn marked_text(&self) -> Option<&str> {
		self.field()?.marked_text()
	}

	/// Shows on the screen what is marked in a field.
	pub(crate) fn show_marked(&self, screen: &mut Buffer) {
		if let Some(field) = self.field() {
			field.show_marked(screen, self.drawn.typing);
		}
	}

	/// Takes a click where a field may be, and says whether one is there.
	pub(crate) fn click_field(&mut self, (x, y): (u16, u16)) -> bool {
		let laid = self.drawn.typing;
		let at = ratatui::layout::Position::new(x, y);
		self.field_mut().is_some_and(|field| field.click(at, laid))
	}

	/// Marks in a field up to where the mouse was dragged.
	pub(crate) fn drag_field(&mut self, (x, y): (u16, u16)) {
		let laid = self.drawn.typing;
		let at = ratatui::layout::Position::new(x, y);
		if let Some(field) = self.field_mut() {
			field.drag(at, laid);
		}
	}

	/// Whether a second click here marks a word: where a click does nothing.
	pub(crate) fn has_words(&self, (x, y): (u16, u16)) -> bool {
		let at = ratatui::layout::Position::new(x, y);
		self.over.is_none()
			&& !self.drawn.places.iter().any(|(it, _)| it.contains(at))
			&& self.key_at((x, y)).is_none()
	}

	/// Keeps what is being typed on a flag, and leaves the field.
	pub(crate) fn leave_field(&mut self) {
		if let Some(Over::Write { piece, field }) = &self.over {
			let (piece, text) = (*piece, field.text().to_owned());
			self.over = None;
			self.put_aside(piece, text);
		}
	}

	/// The flags that something was typed for and not sent, by the project and
	/// the piece.
	pub(crate) fn unsent(&self) -> impl Iterator<Item = &(String, PieceId)> {
		self.drafts.keys()
	}

	/// Asks before something is done.
	pub(crate) fn ask(&mut self, question: impl Into<String>, act: Act) {
		self.over = Some(Over::Ask {
			question: question.into(),
			act,
		});
	}

	/// Whether the selection moved just now by itself. Says so.
	fn is_surprised(&mut self) -> bool {
		let is = self.surprised.is_some_and(|at| at.elapsed() < SURPRISE);
		if is {
			self.say("The list changed just now; press it again.", true);
		}
		is
	}

	/// Acknowledges what is selected.
	fn acknowledge(&mut self, found: &Found) -> Option<Act> {
		let subject = match &self.selected {
			Some(Key::Wave(name)) => Some(Subject::Wave(name.clone())),
			_ => self.about().map(Subject::Piece),
		};
		let Some(subject) = subject else {
			self.say("Select a piece or a wave that has landed.", true);
			return None;
		};
		if to_acknowledge(found).contains(&subject) {
			return Some(Act::Retire(vec![subject]));
		}
		self.say(
			format!("{subject} is not finished, or retired already."),
			true,
		);
		None
	}

	/// Begins to write on a piece's flag.
	fn flag(&mut self, found: &Found) {
		let Some(id) = self.about() else {
			self.say("Select a finished piece to flag it.", true);
			return;
		};
		if found.state.open.iter().any(|look| look.piece.id == id) {
			let words = format!(
				"{id} is under way. A flag is for finished work: tell the \
				 orchestrator in the chat"
			);
			self.say(words, true);
			return;
		}
		let text = self
			.drafts
			.get(&(self.project.clone(), id))
			.cloned()
			.unwrap_or_default();
		self.over = Some(Over::Write {
			piece: id,
			field: Field::new(text),
		});
	}

	/// Keeps what was typed on a piece's flag, where that is anything.
	fn put_aside(&mut self, piece: PieceId, text: String) {
		if text.trim().is_empty() {
			self.has_said(piece);
		} else {
			self.drafts.insert((self.project.clone(), piece), text);
		}
	}

	/// Lets go of what was typed, once it is written.
	pub(crate) fn has_said(&mut self, piece: PieceId) {
		self.drafts.remove(&(self.project.clone(), piece));
	}

	/// What is selected, or shown, as a question to the agent names it; `None`
	/// where that is nothing one asks about.
	fn about_words(&self, found: &Found) -> Option<String> {
		let state = &found.state;
		let with = |id: String, title: &str| {
			format!("{id} ({})", clip(&line(title), 60))
		};
		let of_row = |number: u32| {
			let look = found.plan.as_ref()?;
			let row = look.plan.row(number)?;
			Some(with(look.plan.named(row), &row.title))
		};
		match &self.selected {
			Some(Key::PlanRow(number)) => return of_row(*number),
			Some(Key::Question(id)) => {
				let mut all = state.questions.iter();
				let one = all.find(|it| it.decision.id == *id)?;
				return Some(with(id.clone(), &one.decision.title));
			}
			Some(Key::Ticket(name)) => {
				let one = state.tickets.iter().find(|it| it.name == *name)?;
				return Some(with(name.clone(), &one.title));
			}
			Some(Key::Bead(id)) => return Some(line(id)),
			Some(Key::Wave(name)) => {
				return Some(format!("wave {}", line(name)));
			}
			_ => {}
		}
		if let Some(id) = self.about() {
			let open = state.open.iter().map(|it| &it.piece);
			let mut all = open.chain(state.finished.iter().map(|it| &it.piece));
			let name = all.find(|it| it.id == id).map(|it| &*it.name);
			return Some(name.map_or_else(
				|| id.to_string(),
				|name| with(id.to_string(), name),
			));
		}
		if let Screen::PlanRow(number) = self.screen {
			return of_row(number);
		}
		None
	}

	/// Opens what is selected.
	fn open(&mut self, found: &Found) -> Option<Act> {
		let selected = self.selected.clone()?;
		if self.screen == Screen::Settings
			&& let Key::Whole(_, text) = selected
		{
			return Some(Act::Clip(text));
		}
		if let Some((what, title, text)) = all_of(&selected, self, found) {
			self.go(Screen::Text { what, title, text });
			return None;
		}
		match selected {
			Key::Question(name) | Key::Ticket(name) => {
				return Some(Act::Answer(name));
			}
			Key::Worker(id) => return Some(Act::Attach(id)),
			Key::Flow(id) => {
				let flow = found.state.flow(id)?;
				match flow.state {
					flow::State::Stopped => {
						let question = format!(
							"Have {id} go on by itself, with {}?",
							flow.steps[flow.at() - 1]
						);
						self.ask(question, Act::GoOn(id));
					}
					flow::State::Goes => {
						self.say("It goes by itself. x stops that.", false)
					}
					flow::State::Done => self.say(
						"All its steps are done: it waits to be merged.",
						false,
					),
				}
			}
			Key::Piece(id) | Key::Flag(id) => self.go(Screen::Piece(id)),
			Key::PlanRow(number) => self.go(Screen::PlanRow(number)),
			Key::Release(name) => self.go(Screen::Release(name)),
			Key::Job(id) => {
				let jobs = &found.state.jobs;
				let job = jobs.iter().find(|job| job.id == id)?;
				if job.began_at.is_none() {
					self.say("It waits, and has printed nothing yet.", false);
					return None;
				}
				let log = format!("logs/{id}.log");
				return Some(Act::Log {
					title: job.title(),
					path: log.into(),
					folder: job.folder.clone().into(),
				});
			}
			Key::Step(at, part) => {
				let id = self.piece()?;
				if found.shows != Some(id) {
					self.say("Looking … press it again in a moment.", false);
					return None;
				}
				let looks =
					found.state.open.iter().chain(&found.state.finished);
				let mut looks = looks.filter(|look| look.piece.id == id);
				let look = looks.next()?;
				let line = look.steps.get(at)?;
				if let Some(job) = job_of(&found.ended, line, part.as_deref())
					&& let Some(log) = &job.log
				{
					return Some(Act::Log {
						title: job.title(),
						path: log.into(),
						folder: job.folder.clone().into(),
					});
				}
				let is_review =
					matches!(line.step, Step::Review | Step::SecondReview);
				if is_review && !look.reviews.is_empty() {
					return self.reviews(found);
				}
				let words = match &line.said {
					Some(report) => format!("Its session says so: {report}"),
					None => "There is no result to show yet.".to_owned(),
				};
				self.say(&words, false);
			}
			Key::Review(_) => return self.reviews(found),
			Key::Project(root) => return Some(Act::Go(root)),
			Key::Share(whose) => self.go(Screen::Programs(whose)),
			Key::Tree(folder) if self.screen == Screen::Worktrees => {
				self.go(Screen::Worktree(folder));
			}
			Key::Pick(pick) => self.show(pick),
			Key::Session(id) => {
				let mut all = found.sessions.iter();
				if all.any(|it| it.session.id == id && it.has_work) {
					self.show(Pick::Chat(id));
				} else {
					let words = "It coordinates no work that could be shown.";
					self.say(words, false);
				}
			}
			Key::Plan(id) => {
				self.plan = Some(id);
				// It takes the place of the list it was picked from.
				if self.screen == Screen::Plans {
					self.go_back();
				}
				self.go(Screen::Plan);
				self.selected = None;
			}
			Key::Bead(id) => return Some(Act::Bead(id)),
			Key::Note(kind, id) => {
				let mut notes = found.agent_notes.iter();
				let note = notes.find(|it| (it.kind, it.id) == (kind, id))?;
				self.go(Screen::Text {
					what: "Note",
					title: format!(
						"{} · {}",
						note.subject,
						note.head(found.state.now)
					),
					text: note.text.clone(),
				});
			}
			Key::Event(id) => {
				let mut events = found.events.iter();
				let event = events.find(|event| event.id == id)?;
				if let Some(id) = event.piece {
					self.go(Screen::Piece(id));
				}
			}
			Key::Setting(tool, name) if name == "looks" => {
				self.paints = painting::place(tool);
				self.go(Screen::Looks);
			}
			Key::Setting(tool, name) => self.change(found, tool, &name),
			Key::Look(name) => {
				match Painting::new(&found.looks, self.paints, &name) {
					Ok(new) => self.over = Some(Over::Paint(Box::new(new))),
					Err(why) => self.say(why, true),
				}
			}
			Key::Wave(_)
			| Key::Tree(_)
			| Key::Tab(_)
			| Key::Clean(_)
			| Key::Offer(_)
			| Key::Line(_)
			| Key::FollowUp(_)
			| Key::Whole(..)
			| Key::Approval(_) => {}
		}
		None
	}

	/// Begins to change a setting.
	fn change(&mut self, found: &Found, tool: &'static str, name: &str) {
		let listing = found.settings.iter().find(|it| it.tool == tool);
		let Some((listing, setting)) = listing.and_then(|it| {
			let mut all = it.settings.iter();
			Some((it, all.find(|one| one.name() == name)?))
		}) else {
			return;
		};
		if let Form::Elsewhere(how) = setting.form {
			self.say(how, false);
			return;
		}
		let new = Changing::new(tool, setting, &listing.files);
		self.over = Some(Over::Change(Box::new(new)));
	}

	/// Opens the file with the last word on a setting, where that stands.
	fn open_setting(
		&mut self,
		found: &Found,
		tool: &str,
		name: &str,
	) -> Option<Act> {
		let listing = found.settings.iter().find(|it| it.tool == tool)?;
		let mut all = listing.settings.iter();
		let setting = all.find(|it| it.name() == name)?;
		let Some(file) = setting.file() else {
			self.say("No file sets it: it is as it comes.", false);
			return None;
		};
		let text = std::fs::read_to_string(file).unwrap_or_default();
		// One of the person's own is in no project that an editor is to open.
		let root = PathBuf::from(&self.project);
		let folder = if file.starts_with(&root) {
			root
		} else {
			std::env::home_dir().unwrap_or(root)
		};
		Some(Act::File(Place {
			folder,
			file: file.to_owned(),
			line: tool_screen::settings::line_of(&text, &setting.path),
		}))
	}

	/// Opens the reviews of the piece that is shown.
	fn reviews(&mut self, found: &Found) -> Option<Act> {
		let id = self.piece()?;
		let looks = found.state.open.iter().chain(&found.state.finished);
		let look = looks.into_iter().find(|look| look.piece.id == id)?;
		let folder = look.standing.worktree.clone();
		if folder.is_none() {
			self.say(
				"Its worktree is gone, and the reviews with it; what is shown \
				 here was kept",
				false,
			);
		}
		Some(Act::Reviews {
			ids: look.reviews.iter().map(|it| it.id.clone()).collect(),
			folder: folder?,
		})
	}

	/// Does what a key does while something lies over the screen.
	fn over_key(
		&mut self,
		over: Over,
		key: KeyEvent,
		found: Option<&Found>,
	) -> Option<Act> {
		match over {
			Over::Ask { act, .. } => {
				if key.code == KeyCode::Char('y') {
					return Some(act);
				}
				self.say("Left as it is.", false);
			}
			Over::Leaving(_) => match key.code {
				KeyCode::Char('y') => return Some(Act::SendAndLeave),
				KeyCode::Char('q') => return Some(Act::Leave),
				_ => {}
			},
			Over::Give { from, targets } => {
				let digit = match key.code {
					KeyCode::Char(digit) => digit.to_digit(10),
					_ => None,
				};
				let at = digit.and_then(|it| it.checked_sub(1));
				let to =
					at.and_then(|at| targets.get(usize::try_from(at).ok()?));
				if let Some((to, name)) = to {
					let state = found.map(|found| &found.state);
					let is_silent = state.is_some_and(|it| it.is_silent(&from));
					let warning = if state.is_some_and(|it| it.is_gone(&from)) {
						""
					} else if is_silent {
						" The one that has it still runs: /reload-plugins there \
						 most likely brings it back."
					} else {
						" The one that has it is still here, and would be told \
						 that its work is another's now."
					};
					let question =
						format!("Give all of it to {name}?{warning}");
					let act = Act::Give {
						from: from.clone(),
						to: to.clone(),
					};
					self.ask(question, act);
				} else if key.code != KeyCode::Esc {
					self.over = Some(Over::Give { from, targets });
				}
			}
			Over::Into { row, called, names } => {
				let plan = found.and_then(|it| it.plan.as_ref())?.plan.id;
				let put = |name| Some(Act::Put { plan, row, name });
				match key.code {
					KeyCode::Char('0') => return put(None),
					KeyCode::Char('n') => {
						let field = Field::new(String::new());
						let row = Some(row);
						self.over = Some(Over::Name { row, field });
						return None;
					}
					KeyCode::Char(digit) => {
						let at = digit.to_digit(10);
						let at = at.and_then(|it| usize::try_from(it).ok());
						let at = at.and_then(|it| it.checked_sub(1));
						let name = at.and_then(|at| names.get(at));
						if name.is_some() {
							return put(name.cloned());
						}
					}
					KeyCode::Esc => return None,
					_ => {}
				}
				self.over = Some(Over::Into { row, called, names });
			}
			Over::Name { row, mut field } => match key.code {
				KeyCode::Esc => self.say("Left as it is.", false),
				KeyCode::Enter => {
					let name = field.text().trim().to_owned();
					let plan = found.and_then(|it| it.plan.as_ref())?.plan.id;
					if !name.is_empty() {
						return Some(match row {
							Some(row) => {
								let name = Some(name);
								Act::Put { plan, row, name }
							}
							None => Act::Rename { plan, name },
						});
					}
					self.over = Some(Over::Name { row, field });
				}
				_ => {
					let copied = field.key(key, self.drawn.typing);
					self.over = Some(Over::Name { row, field });
					return copied.map(Act::Clip);
				}
			},
			Over::Files(places) => {
				let digit = match key.code {
					KeyCode::Char(digit) => digit.to_digit(10),
					_ => None,
				};
				let at = digit.and_then(|it| it.checked_sub(1));
				let place =
					at.and_then(|at| places.get(usize::try_from(at).ok()?));
				if let Some(place) = place {
					return Some(Act::File(place.clone()));
				}
				if key.code != KeyCode::Esc {
					self.over = Some(Over::Files(places));
				}
			}
			Over::Keys => match key.code {
				KeyCode::Esc | KeyCode::Backspace => {}
				KeyCode::Char('?') => self.toggle(Screen::Help),
				code if names(&self.screen, code) => {
					return self.key(key, found);
				}
				_ => self.over = Some(Over::Keys),
			},
			Over::Search => match key.code {
				KeyCode::Esc => self.search.clear(),
				// What changed the list were the person's own words.
				KeyCode::Enter => self.surprised = None,
				code => {
					match code {
						KeyCode::Char(letter) => self.search.push(letter),
						KeyCode::Backspace => {
							self.search.pop();
						}
						_ => {}
					}
					self.over = Some(Over::Search);
				}
			},
			Over::Change(mut changing) => match key.code {
				KeyCode::Esc => self.say("Left as it is.", false),
				KeyCode::Enter => {
					self.over = Some(Over::Change(changing));
					return Some(Act::LookOver);
				}
				_ => {
					let copied = changing.key(key, self.drawn.typing);
					self.over = Some(Over::Change(changing));
					return copied.map(Act::Clip);
				}
			},
			Over::Paint(mut painting) => match key.code {
				KeyCode::Esc => self.say("Left as it is.", false),
				KeyCode::Enter => {
					self.over = Some(Over::Paint(painting));
					return Some(Act::LookOverLooks);
				}
				_ => {
					painting.key(key);
					self.over = Some(Over::Paint(painting));
				}
			},
			Over::Write { piece, mut field } => {
				let is_break = key
					.modifiers
					.intersects(KeyModifiers::ALT | KeyModifiers::SHIFT);
				match key.code {
					KeyCode::Esc => {
						let text = field.text().to_owned();
						if !text.trim().is_empty() {
							self.say(
								"Put aside; f on the piece goes on with it.",
								false,
							);
						}
						self.put_aside(piece, text);
						return None;
					}
					KeyCode::Enter if !is_break => {
						let text = field.text().trim().to_owned();
						if !text.is_empty() {
							// Until it is written, it is kept.
							self.put_aside(piece, text.clone());
							return Some(Act::Say(piece, text));
						}
					}
					_ => {
						let copied = field.key(key, self.drawn.typing);
						self.over = Some(Over::Write { piece, field });
						return copied.map(Act::Clip);
					}
				}
				self.over = Some(Over::Write { piece, field });
			}
		}
		None
	}

	/// Puts pasted text into what is being typed.
	pub(crate) fn paste(&mut self, text: &str) {
		match &mut self.over {
			Some(Over::Write { field, .. }) => field.insert(text),
			Some(Over::Name { field, .. }) => {
				field.insert(&crate::text::line(text));
			}
			Some(Over::Search) => {
				self.search.push_str(&crate::text::line(text))
			}
			Some(Over::Change(it)) => {
				if let Input::Typed(field) = &mut it.input {
					field.insert(&crate::text::line(text));
				}
			}
			_ => {}
		}
	}

	/// Does what a key does, and gives what is to be done for it.
	pub(crate) fn key(
		&mut self,
		key: KeyEvent,
		found: Option<&Found>,
	) -> Option<Act> {
		if key.kind == KeyEventKind::Release {
			return None;
		}
		let is_control = key.modifiers.contains(KeyModifiers::CONTROL);
		let is_marked = self.marked_text().is_some();
		if is_control && key.code == KeyCode::Char('c') && !is_marked {
			// Pressed again at what it asked, it is meant.
			let is_asked = matches!(
				self.over,
				Some(Over::Leaving(_) | Over::Ask { act: Act::Lose, .. })
			);
			return Some(if is_asked { Act::Leave } else { Act::Quit });
		}
		if let Some(over) = self.over.take() {
			return self.over_key(over, key, found);
		}
		self.notice = None;
		if self.screen == Screen::Board {
			self.plan = None;
		}
		if self.screen == Screen::Cleanup
			&& let Some(act) = self.clean_key(key.code, found)
		{
			return act;
		}
		match key.code {
			KeyCode::Enter | KeyCode::Char(' ')
				if self.screen == Screen::Giving =>
			{
				if let (Some(Key::Offer(at)), Some(giving)) =
					(&self.selected, &mut self.giving)
				{
					giving.toggle(*at);
				}
			}
			KeyCode::Char('c') if self.screen == Screen::Settings => {
				self.go(Screen::Looks);
			}
			KeyCode::Char('C') if self.screen == Screen::Settings => {
				return Some(Act::Clip(sets::ADD_COMPUTER.to_owned()));
			}
			KeyCode::Char('g') if self.screen == Screen::Settings => {
				return Some(Act::Offer);
			}
			KeyCode::Char('g') if self.screen == Screen::Giving => {
				return Some(Act::LookOverAll);
			}
			KeyCode::Char('q') => return Some(Act::Quit),
			KeyCode::Char('y') => return Some(Act::ClipSelected),
			KeyCode::Up | KeyCode::Char('k') => self.step(-1),
			KeyCode::Down | KeyCode::Char('j') => self.step(1),
			KeyCode::PageUp => self.step(-PAGE.cast_signed()),
			KeyCode::PageDown => self.step(PAGE.cast_signed()),
			KeyCode::Left if self.screen == Screen::Spending => {
				let its = found.and_then(|it| it.spending.as_ref());
				let has_earlier = its.is_some_and(|it| {
					it.as_ref().is_ok_and(|it| it.has_earlier)
				});
				self.months_back += u32::from(has_earlier);
			}
			KeyCode::Right if self.screen == Screen::Spending => {
				self.months_back = self.months_back.saturating_sub(1);
			}
			KeyCode::Left => self.aside(false),
			KeyCode::Right => self.aside(true),
			KeyCode::Home => self.end(false),
			KeyCode::End => self.end(true),
			KeyCode::Tab | KeyCode::BackTab if self.screen == Screen::Looks => {
				let is_back = key.code == KeyCode::BackTab;
				self.paints = painting::next(self.paints, is_back);
			}
			KeyCode::Tab => self.next_box(false),
			KeyCode::BackTab => self.next_box(true),
			KeyCode::Esc | KeyCode::Backspace
				if self.screen == Screen::Board =>
			{
				if self.shown != Pick::All {
					self.show(Pick::All);
				}
			}
			KeyCode::Esc | KeyCode::Backspace => self.go_back(),
			KeyCode::Char('?') if self.screen != Screen::Help => {
				self.over = Some(Over::Keys);
			}
			KeyCode::Char('?') => self.go_back(),
			KeyCode::Char('p') => self.toggle(Screen::Plan),
			KeyCode::Char('h') => self.toggle(Screen::History),
			KeyCode::Char('a') if self.screen == Screen::Settings => {
				self.has_defaults = !self.has_defaults;
			}
			KeyCode::Char('e') => self.toggle(Screen::Happened),
			KeyCode::Char('s') => self.toggle(Screen::Sessions),
			KeyCode::Char('P') => self.toggle(Screen::Projects),
			KeyCode::Char('m') => self.toggle(Screen::Load),
			KeyCode::Char(',') => self.toggle(Screen::Settings),
			KeyCode::Char('$') => {
				self.months_back = 0;
				self.toggle(Screen::Spending);
			}
			KeyCode::Char('w') => {
				self.round = Round::default();
				self.toggle(Screen::Worktrees);
			}
			KeyCode::Char('r')
				if matches!(
					self.screen,
					Screen::Worktrees | Screen::Worktree(_)
				) =>
			{
				self.round = self.round.next(true);
			}
			KeyCode::Char('r') if self.screen == Screen::Plan => {
				let look = found.and_then(|it| it.plan.as_ref());
				if let Some(plan) = look.map(|it| &it.plan) {
					let field = Field::new(line(&plan.name));
					self.over = Some(Over::Name { row: None, field });
				}
			}
			KeyCode::Char('l')
				if matches!(self.screen, Screen::Plan | Screen::Plans) =>
			{
				self.toggle(Screen::Plans);
			}
			// By their old names too, which nothing tells of any more.
			KeyCode::Char('>' | 'l') => self.pick(self.tab.next(false), found),
			KeyCode::Char('<' | 'L') => self.pick(self.tab.next(true), found),
			KeyCode::Char('T')
				if matches!(self.screen, Screen::Board | Screen::Shown) =>
			{
				self.toggle(Screen::Shown);
				if self.screen == Screen::Shown {
					self.selected = Some(Key::Pick(self.shown.clone()));
				}
			}
			KeyCode::Char('v') => {
				self.is_stacked = Some(!self.stands_stacked);
			}
			KeyCode::Char('D') if self.screen == Screen::History => {
				self.go(Screen::Cleanup);
				self.picked = Picked::default();
				self.selected = Some(Key::Clean(0));
			}
			KeyCode::Char('/')
				if matches!(
					self.screen,
					Screen::History | Screen::Settings
				) =>
			{
				self.over = Some(Over::Search);
			}
			code => return found.and_then(|found| self.act_key(code, found)),
		}
		None
	}

	/// Does what a key does where it is picked what to delete. `None` for one
	/// that does there what it does everywhere.
	fn clean_key(
		&mut self,
		code: KeyCode,
		found: Option<&Found>,
	) -> Option<Option<Act>> {
		match code {
			KeyCode::Enter | KeyCode::Char(' ') => {
				let Some(Key::Clean(at)) = self.selected else {
					return Some(None);
				};
				match Part::ALL.get(at) {
					Some(part) => self.picked.toggle(*part),
					None => self.picked.age = self.picked.age.next(),
				}
				Some(None)
			}
			KeyCode::Char('s') => {
				let parts = &self.picked.parts;
				let has_logs = parts.contains(&Part::Output)
					|| parts.contains(&Part::Whole);
				Some(Some(Act::Copy(has_logs)))
			}
			KeyCode::Char('d') => {
				let look = found.and_then(|it| it.cleanup.as_ref());
				let Some(look) = look.filter(|it| it.age == self.picked.age)
				else {
					self.say("Still looking; press it again.", true);
					return Some(None);
				};
				self.ask_to_clean(look);
				Some(None)
			}
			_ => None,
		}
	}

	/// Asks whether what was picked is to be deleted.
	fn ask_to_clean(&mut self, look: &cleanup::Look) {
		let parts = self.picked.parts.clone();
		let is_whole = parts.contains(&Part::Whole);
		if let (true, Some(why)) = (is_whole, &look.why_not_whole) {
			let words = format!("The project cannot go whole: {why}.");
			self.say(words, true);
			return;
		}
		let sum = look.sum(&parts);
		if sum.count == 0 {
			self.say("There is nothing of that to delete.", false);
			return;
		}
		let what = if is_whole {
			"Delete all that foreman has of this project".to_owned()
		} else {
			let names: Vec<String> =
				parts.iter().map(|it| it.title().to_lowercase()).collect();
			let of = match look.age {
				Age::Any => "finished work".to_owned(),
				age => format!("work finished {}", age.title()),
			};
			format!("Delete of {of}: {}", names.join("; "))
		};
		let copy = self.picked.copy.as_ref().map_or_else(
			|| "You saved no copy; s does that.".to_owned(),
			|file| {
				let lacks = if self.picked.lacks_output() {
					" It does NOT have the jobs' output; s saves one that does."
				} else {
					""
				};
				format!("The copy is {}.{lacks}", file.display())
			},
		);
		let question = format!(
			"{what}? That is {} in {}, and it does not come back. {copy}",
			cleanup::size(sum.bytes),
			counted(usize::try_from(sum.count).unwrap_or(0), "item")
		);
		self.ask(question, Act::Clean(parts, look.age));
	}

	/// Does what a key does that opens or changes something.
	fn act_key(&mut self, code: KeyCode, found: &Found) -> Option<Act> {
		// Enter comes too easily twice, and what it opens is not lost.
		if !matches!(
			code,
			KeyCode::Enter
				| KeyCode::Char(
					'a' | 'A'
						| 'f'
						| 'c'
						| 'x'
						| 'u'
						| 'g'
						| 'd'
						| 'D'
						| 'o'
						| 'n'
						| 't'
				)
		) || self.is_surprised()
		{
			return None;
		}
		match (code, self.selected.clone()) {
			(KeyCode::Enter, _) => return self.open(found),
			(KeyCode::Char('o'), Some(Key::Setting(tool, name))) => {
				return self.open_setting(found, tool, &name);
			}
			(KeyCode::Char('o'), Some(Key::Tree(folder))) => {
				let folder = PathBuf::from(folder);
				return Some(Act::File(Place {
					file: folder.clone(),
					folder,
					line: 0,
				}));
			}
			(KeyCode::Char('o'), _) => return Some(Act::Named),
			(KeyCode::Char('n'), _) => {
				return Some(Act::Ask(self.about_words(found)));
			}
			(KeyCode::Char('a'), _) => return self.acknowledge(found),
			(KeyCode::Char('A'), _) => {
				let all = to_acknowledge(found.on_board());
				if all.is_empty() {
					self.say("Nothing finished is left to acknowledge.", false);
					return None;
				}
				let is_dropped = |look: &&crate::state::PieceLook| {
					matches!(look.standing.stage, Stage::Dropped(_))
				};
				let dropped = found.on_board().state.finished.iter();
				let dropped = dropped.filter(is_dropped).count();
				let dropped = if dropped > 0 {
					format!(", {dropped} of them dropped")
				} else {
					String::new()
				};
				let question = format!(
					"Acknowledge all that is finished: {}{dropped}? They stay \
					 in the history.",
					counted(all.len(), "piece or wave")
						.replace("piece or waves", "pieces and waves")
				);
				self.ask(question, Act::Retire(all));
			}
			(KeyCode::Char('f'), _) => self.flag(found),
			(KeyCode::Char('t'), _) => self.ask_release(found),
			(KeyCode::Char('c'), _)
				if matches!(self.screen, Screen::Release(_)) =>
			{
				return self.turn_list(found);
			}
			(KeyCode::Char('c'), _) => {
				let id = self.about()?;
				if found.state.flags.iter().any(|flag| flag.piece == id) {
					return Some(Act::Close(id));
				}
				self.say(format!("There is no open flag on {id}."), true);
			}
			(KeyCode::Char('x'), Some(Key::Worker(id))) => {
				let mut all = found.state.workers.iter();
				let it = all.find(|it| it.worker.id == id)?;
				let question = format!(
					"Stop \"{}\"? The orchestrator is told that you did. What \
					 it said stays, and it can be told to go on.",
					line(&it.worker.name)
				);
				self.ask(question, Act::StopWorker(id));
			}
			(KeyCode::Char('x'), Some(Key::Flow(id))) => {
				let flow = found.state.flow(id)?;
				if flow.state != flow::State::Goes {
					self.say("It does not go by itself.", true);
					return None;
				}
				let question = format!(
					"Have {id} not go on by itself, and stop what runs of it? \
					 The orchestrator is told that you did. Enter here has it \
					 go on."
				);
				self.ask(question, Act::StopFlow(id));
			}
			(KeyCode::Char('x'), Some(Key::Job(id))) => {
				let job = found.state.jobs.iter().find(|job| job.id == id)?;
				let question = format!(
					"Stop \"{}\" with all it started? The orchestrator is told \
					 that you did.",
					job.title()
				);
				self.ask(question, Act::Stop(id));
			}
			(KeyCode::Char('u'), Some(Key::Piece(id)))
				if self.screen == Screen::History =>
			{
				return Some(Act::BringBack(Subject::Piece(id)));
			}
			(KeyCode::Char('u'), Some(Key::Wave(name)))
				if self.screen == Screen::History =>
			{
				return Some(Act::BringBack(Subject::Wave(name)));
			}
			(KeyCode::Char('u'), _) if self.piece().is_some() => self.go_back(),
			(KeyCode::Char('g'), Some(Key::Session(from))) => {
				let has_work = found
					.sessions
					.iter()
					.any(|it| it.session.id == from && it.has_work);
				if has_work {
					let targets = targets(found, &from);
					self.over = Some(Over::Give { from, targets });
				} else {
					self.say("That session has no work to give.", true);
				}
			}
			(KeyCode::Char('x'), Some(Key::Approval(id))) => {
				let question = format!(
					"End your standing approval {id}? From then on it counts \
					 for nothing, and the orchestrator has to ask again."
				);
				self.ask(question, Act::End(id));
			}
			(KeyCode::Char('d'), _) if self.tree().is_some() => {
				return self.tree().map(|it| Act::Weigh(it, What::Builds));
			}
			(KeyCode::Char('D'), _) if self.tree().is_some() => {
				return self.tree().map(|it| Act::Weigh(it, What::Whole));
			}
			(KeyCode::Char('x'), Some(Key::FollowUp(id))) => {
				self.ask("Call this follow-up off?", Act::CallOff(id));
			}
			(KeyCode::Char('x'), _) => {
				let words =
					"Select a job, a follow-up or an approval to end it.";
				self.say(words, true);
			}
			_ => {}
		}
		None
	}

	/// Asks into which release the row goes that is selected, or shown.
	fn ask_release(&mut self, found: &Found) {
		let row = match (&self.selected, &self.screen) {
			(Some(Key::PlanRow(number)), _) | (_, Screen::PlanRow(number)) => {
				Some(*number)
			}
			_ => None,
		};
		let looks = found.plan.as_ref();
		let found = row.and_then(|row| {
			let look = looks?;
			Some((look, look.plan.row(row)?))
		});
		let Some((look, row)) = found else {
			let words = "Select a row of the plan to put it into a release.";
			self.say(words, true);
			return;
		};
		let releases = look.plan.releases.iter();
		let names = releases
			.filter(|it| {
				release::look(look, &it.name).is_some_and(|it| !it.is_over())
			})
			.map(|it| it.name.clone())
			.take(9)
			.collect();
		let called =
			format!("{} {}", row.called(), clip(&line(&row.title), 60));
		let row = row.number;
		self.over = Some(Over::Into { row, called, names });
	}

	/// Closes the list of the release that is shown, or opens it again.
	fn turn_list(&mut self, found: &Found) -> Option<Act> {
		let Screen::Release(name) = &self.screen else {
			return None;
		};
		let look = found.plan.as_ref()?;
		let its = release::look(look, name)?;
		let list = if its.release.closed_at.is_some() {
			List::Open
		} else {
			List::Closed
		};
		Some(Act::SetList {
			plan: look.plan.id,
			name: name.clone(),
			list,
		})
	}

	/// Shows a tab of the ledger's box, where the board has one.
	fn pick(&mut self, tab: Tab, found: Option<&Found>) {
		let has_tabs = found.is_some_and(|it| it.state.counts.is_some());
		if self.screen != Screen::Board || !has_tabs || tab == self.tab {
			return;
		}
		(self.tab, self.has_picked) = (tab, true);
	}

	/// The key named at this place of the foot.
	fn key_at(&self, (x, y): (u16, u16)) -> Option<KeyEvent> {
		let at = ratatui::layout::Position::new(x, y);
		let mut presses = self.drawn.presses.iter();
		let hit = presses.find(|(place, _)| place.contains(at));
		hit.map(|(_, key)| *key)
	}

	/// Takes the button pressed here, where the foot names a key: it is done
	/// once the button is let go. Says whether one is named here.
	pub(crate) fn press(&mut self, at: (u16, u16)) -> bool {
		self.held = None;
		let Some(key) = self.key_at(at) else {
			return false;
		};
		// Another key may have taken the place of the one clicked first, even
		// the one that says yes to what that one asks: the second click of a
		// double one is not for it.
		if self.keys_still.elapsed() >= DOUBLE {
			self.held = Some(HeldKey {
				key,
				when: Instant::now(),
				column: at.0,
				selected: self.selected.clone(),
			});
		}
		true
	}

	/// Takes the button let go here, and does what the key does that it was
	/// pressed on: not when it was dragged, nor when the keys or what is
	/// selected changed while it was down.
	pub(crate) fn release(
		&mut self,
		at: (u16, u16),
		found: Option<&Found>,
	) -> Option<Act> {
		let held = self.held.take()?;
		if self.keys_still > held.when
			|| held.column.abs_diff(at.0) > 1
			|| self.key_at(at) != Some(held.key)
			|| self.selected != held.selected
		{
			return None;
		}
		self.key(held.key, found)
	}

	/// Whether what is selected is at this place, where a click opens it.
	pub(crate) fn is_selected_at(&self, (x, y): (u16, u16)) -> bool {
		let at = ratatui::layout::Position::new(x, y);
		let hit = self.drawn.places.iter().find(|(it, _)| it.contains(at));
		self.over.is_none()
			&& hit.is_some_and(|(_, key)| self.selected.as_ref() == Some(key))
	}

	/// Selects what was clicked on; a second click opens it.
	pub(crate) fn click(
		&mut self,
		(x, y): (u16, u16),
		found: Option<&Found>,
	) -> Option<Act> {
		let at = ratatui::layout::Position::new(x, y);
		if self.over == Some(Over::Keys) {
			// Beside what it names, a click puts the window away.
			self.over = None;
		} else if self.over.is_none() {
			return self.click_row(at, found);
		}
		None
	}

	/// Selects the row that was clicked on; a second click opens it.
	fn click_row(
		&mut self,
		at: ratatui::layout::Position,
		found: Option<&Found>,
	) -> Option<Act> {
		let hit = self.drawn.places.iter().find(|(it, _)| it.contains(at));
		let key = hit.map(|(_, key)| key.clone())?;
		self.notice = None;
		if let Key::Tab(tab) = key {
			self.pick(tab, found);
			return None;
		}
		if self.selected.as_ref() == Some(&key) {
			return found.and_then(|found| self.open(found));
		}
		self.selected = Some(key);
		None
	}

	/// Whether a click on a file's name opens it here: not where rows are names
	/// that people gave, which a click is to select.
	pub(crate) fn opens_by_click(&self, (x, y): (u16, u16)) -> bool {
		if self.over.is_some() {
			return false;
		}
		let at = ratatui::layout::Position::new(x, y);
		let hit = self.drawn.places.iter().find(|(it, _)| it.contains(at));
		match self.screen {
			Screen::Piece(_)
			| Screen::PlanRow(_)
			| Screen::Text { .. }
			| Screen::Happened
			| Screen::Log { .. } => true,
			Screen::Board => matches!(hit, Some((_, Key::Question(_)))),
			_ => false,
		}
	}

	/// Moves as the wheel does.
	pub(crate) fn wheel(&mut self, is_down: bool) {
		if self.over.is_none() {
			self.step(if is_down { 1 } else { -1 });
		}
	}
}
