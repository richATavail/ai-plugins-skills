//! The view as a screen: reading the ledger when it changes, doing what the
//! keys and the mouse ask, and drawing. It can be run in a terminal of its own
//! or by another program, which owns the terminal.

use std::{
	env, fs, io,
	path::{Path, PathBuf},
	sync::{
		Arc,
		atomic::AtomicBool,
		mpsc::{Receiver, Sender, channel},
	},
	thread::{self, JoinHandle},
	time::{Duration, Instant, SystemTime},
};

use ratatui::{
	Frame,
	buffer::Buffer,
	crossterm::event::{
		Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton,
		MouseEvent, MouseEventKind,
	},
	layout::{Position, Rect},
};
use tool_screen::{
	NOW, Screen, Unsent, Want, clip, is_begun,
	select::{Marked, Marking, set_in},
};

use super::{
	ask::Asker,
	draw::{LinkAt, Places, draw, draw_card},
	looks::{Looks, Mistake, as_text},
	making::make_bead,
	state::{
		Act, Done, End, Held, Key, Mode, SURPRISE, State, Tab,
		questions::Changing,
	},
};
use crate::{
	browser,
	chats::Chat,
	editor::{self, Places as Installed, Wishes},
	item::{Contents, Item, Outcome, Settlement, name},
	links::{self, Files, Found as FoundFile, Goal},
	named::{self, Folders, Place},
	project::{Project, project_of},
	store::{AnswerOutcome, Ledger, LedgerError, SettleOutcome, Standing},
};

/// How long the view goes between two looks at the files.
const LOOK: Duration = Duration::from_secs(1);

/// The longest it goes without a turn, so that being told to end is noticed.
const WAIT: Duration = Duration::from_millis(250);

/// The longest it waits while a tracker is asked, or is about to be.
const SOON: Duration = Duration::from_millis(50);

/// How soon the second click of a double one follows the first.
const DOUBLE: Duration = Duration::from_millis(500);

/// How long a message that the person is changing is held back before that is
/// said again, well before it lapses.
const HOLD: Duration = Duration::from_secs(30);

/// What to say when the ledger the view showed is there no longer.
const NO_LEDGER: &str = "The ledger is not there any more.";

/// What a file is like, which every write changes: its size and when it was
/// modified. `None` for one that is not there.
type Stamp = Option<(u64, Option<SystemTime>)>;

/// What a file is like now.
fn stamp(path: &Path) -> Stamp {
	let found = fs::metadata(path).ok()?;
	Some((found.len(), found.modified().ok()))
}

/// What the ledger's files are like now: the database, and beside it what was
/// written and not yet moved into it.
fn stamps(database: &Path) -> [Stamp; 2] {
	let mut ahead = database.as_os_str().to_owned();
	ahead.push("-wal");
	// A reader may make an empty one, which is no change.
	let ahead = stamp(Path::new(&ahead)).filter(|(size, _)| *size > 0);
	[stamp(database), ahead]
}

/// Opens the ledger if there is one. Built into another program it is never
/// taken to another form.
pub(super) fn open(
	database: &Path,
	is_built_in: bool,
) -> Result<Option<Ledger>, LedgerError> {
	if is_built_in {
		Ledger::open_as_it_is(database)
	} else {
		Ledger::open_existing(database)
	}
}

/// What a look at the ledger found.
struct Found {
	/// What the view shows: every project, and all of the one it is in.
	held: Held,
	/// The decisions with a held answer that would be sent, in every project.
	standing: Vec<(String, String)>,
	/// Those that had one before and are open no more: each by its ID, with
	/// how it was settled, or `None` when it is not in the ledger.
	gone: Vec<(String, Option<Outcome>)>,
}

/// Reads what the view shows, in the light of the decisions that had an answer
/// held to them `before`.
fn read(
	database: &Path,
	is_built_in: bool,
	project: Option<&str>,
	before: &[(String, String)],
) -> std::result::Result<Found, LedgerError> {
	let Some(mut ledger) = open(database, is_built_in)? else {
		return Ok(Found {
			held: Held::Nothing,
			standing: Vec::new(),
			gone: Vec::new(),
		});
	};
	let projects = ledger.projects()?;
	let contents = match project {
		Some(root) => ledger.contents(root)?,
		// The batch is no project's alone.
		None => Contents {
			batch: ledger.batch()?,
			..Contents::default()
		},
	};
	let standing = ledger.held_decisions()?;
	let mut gone = Vec::new();
	for (root, id) in before.iter().filter(|one| !standing.contains(one)) {
		match ledger.standing(root, id)? {
			Standing::Open => {}
			Standing::Settled(outcome) => {
				gone.push((id.clone(), Some(outcome)))
			}
			Standing::Gone => gone.push((id.clone(), None)),
		}
	}
	Ok(Found {
		held: Held::Ledger(projects, contents),
		standing,
		gone,
	})
}

/// Whether the ledger has this project.
pub(super) fn has_project(database: &Path, root: &str) -> bool {
	matches!(read(database, false, None, &[]).map(|found| found.held),
		Ok(Held::Ledger(projects, _))
		if projects.iter().any(|one| one.root == *root))
}

/// The settings as written; empty where there are none.
pub(crate) fn settings(path: &Path) -> io::Result<String> {
	match fs::read(path) {
		Err(error) if error.kind() == io::ErrorKind::NotFound => {
			Ok(String::new())
		}
		read => as_text(read?)
			.ok_or_else(|| io::Error::other("it is not saved as UTF-8")),
	}
}

/// Whether the person wants color: `NO_COLOR` set to anything says no.
fn has_color() -> bool {
	env::var_os("NO_COLOR").is_none_or(|value| value.is_empty())
}

/// Who gets an answer, and when. `is_left` is whether the chat that asked is
/// closed.
fn saved(item: &Item, is_left: bool) -> String {
	if is_left {
		"Saved, but the Claude chat that asked is not open: it gets this when \
		 you next open it. g gives the question to an open chat."
	} else if item.raiser.is_claude() {
		"Saved. The Claude chat that asked gets it now, or when you next open \
		 it."
	} else {
		"Saved. The agent sees it the next time it uses the ledger; send it a \
		 message if it is waiting."
	}
	.to_owned()
}

/// What to say of a decision reworded since the person read it.
fn reworded(id: &str) -> Done {
	Done::No(format!(
		"{id} was reworded since you read it, so nothing was saved. Look at it \
		 again; what you typed is kept."
	))
}

/// What settling a decision came to, in words.
fn settled(id: &str, asked: &Settlement, outcome: SettleOutcome) -> Done {
	match outcome {
		SettleOutcome::Settled => {
			Done::Yes(format!("{id} is {}.", asked.outcome.as_str()))
		}
		SettleOutcome::Already(standing) => Done::No(format!(
			"{id} is already {}. Press o to reopen it.",
			standing.outcome.as_str()
		)),
		SettleOutcome::Reworded => reworded(id),
		SettleOutcome::Unfamiliar | SettleOutcome::Missing => {
			Done::No(format!("{id} is not open any more."))
		}
	}
}

/// What came of looking for a file or opening it, which is done beside the view.
enum Came {
	/// The item that was selected leads to these.
	Ends(Option<Key>, Vec<End>),
	/// These files are named by the texts of this project.
	Found((String, Vec<String>), Files),
	/// This address was not opened, for this reason.
	NotOpened(String, String),
	/// This is to be said of it, and whether something went wrong.
	Said(String, bool),
	/// A bead was to be made of a question of this project's, by its folder and
	/// the question's ID, and this came of it.
	Made(String, String, Done),
}

/// The word at a place of the screen: what stands there between spaces and the
/// lines of boxes.
fn word_at(screen: &Buffer, at: Position) -> String {
	let is_in = |x: &u16| {
		let cell = screen.cell((*x, at.y));
		let symbol = cell.map_or(" ", |cell| cell.symbol());
		!symbol.trim().is_empty() && symbol != "│"
	};
	if !is_in(&at.x) {
		return String::new();
	}
	let from = (0..at.x).rev().take_while(is_in).last().unwrap_or(at.x);
	let word = (from..screen.area.right()).take_while(is_in);
	word.filter_map(|x| Some(screen.cell((x, at.y))?.symbol()))
		.collect()
}

/// The project of this folder, as the ledger names it, with the address of its
/// repository where git tells of one.
fn project_at(root: &str) -> Project {
	project_of(root)
		.ok()
		.filter(|project| project.root == root)
		.unwrap_or_else(|| Project {
			root: root.to_owned(),
			remote: None,
		})
}

/// Does what the person asked to the ledger, and says what came of it.
fn perform(
	database: &Path,
	is_built_in: bool,
	act: &Act,
	chats: &[Chat],
) -> Result<Done, LedgerError> {
	let Some(mut ledger) = open(database, is_built_in)? else {
		return Ok(Done::No(NO_LEDGER.to_owned()));
	};
	let gone = |name: &str| Done::No(format!("{name} has changed meanwhile."));
	Ok(match act {
		// None is for the ledger, or not at once.
		Act::Quit
		| Act::Copy(_)
		| Act::Named(..)
		| Act::Open(_)
		| Act::Promote(..) => Done::Quietly,
		Act::Ask(root, goes, (words, is_urgent), gets) => {
			let to = (goes.topic.as_deref(), goes.chat.as_deref());
			let project = project_at(root);
			let id =
				ledger.put_question_for(&project, to, words, *is_urgent)?;
			Done::Yes(format!("{id} is put down. {gets}"))
		}
		Act::WriteOn(root, id, words, gets) => {
			if ledger.write_on_question(root, id, words)? {
				Done::Yes(format!("Written on {id}. {gets}"))
			} else {
				Done::No(format!("{id} is not in the ledger any more."))
			}
		}
		Act::Change((root, id, before), words, gets) => {
			if ledger.change_question_words(root, id, before, words)? {
				Done::Yes(format!("Changed {id}. {gets}"))
			} else {
				Done::Given
			}
		}
		Act::Free(root, id, gets) => {
			if ledger.free_question(root, id)? {
				Done::Yes(format!("{id} goes by its topic now. {gets}"))
			} else {
				gone(id)
			}
		}
		Act::Close(root, id) => {
			if ledger.close_question(root, id)? {
				Done::Yes(format!("{id} is closed. s shows what is done."))
			} else {
				gone(id)
			}
		}
		Act::Urgent(root, id, is_urgent, words) => {
			if ledger.mark_urgent(root, id, *is_urgent)? {
				Done::Yes(words.clone())
			} else {
				gone(id)
			}
		}
		Act::See(root, id, read) => {
			ledger.see_question(root, id, *read)?;
			Done::Quietly
		}
		Act::Batch(true) => {
			ledger.begin_batch()?;
			Done::Yes(
				"Your answers are held from now on. b sends them.".to_owned(),
			)
		}
		Act::Batch(false) | Act::SendAndQuit => {
			let sent = ledger.leave_batch()?;
			Done::Yes(match sent {
				0 => "The batch is off. Nothing was held.".to_owned(),
				1 => "Sent the answer. The batch is off.".to_owned(),
				_ => format!("Sent {sent} answers. The batch is off."),
			})
		}
		Act::TakeBack(root, ids) => {
			let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
			let taken = ledger.take_back(root, &ids)?;
			match taken {
				0 => Done::No("Nothing is held there any more.".to_owned()),
				1 => Done::Yes("Took the answer back.".to_owned()),
				_ => Done::Yes(format!("Took {taken} answers back.")),
			}
		}
		Act::Answer(root, item, said, seen) => {
			match ledger.answer(root, &item.id, said, seen.as_deref())? {
				AnswerOutcome::Saved => {
					let raiser = item.raiser.as_str();
					let is_left = item.raiser.is_claude()
						&& !chats.iter().any(|it| it.gets_for(raiser));
					Done::Yes(saved(item, is_left))
				}
				AnswerOutcome::Held => {
					Done::Yes("Held. It goes when you press b, or when nothing is left to answer.".to_owned())
				}
				AnswerOutcome::NotOpen => {
					Done::No(format!("{} is not open any more.", item.id))
				}
				AnswerOutcome::Reworded => reworded(&item.id),
			}
		}
		Act::Give(root, ids, from, chat, name) => {
			let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
			match ledger.give(root, &ids, from, &chat.id)? {
				0 => Done::No("Nothing of that chat is open any more.".into()),
				1 => Done::Yes(format!(
					"Given to {name}, with your answer if there is one."
				)),
				given => Done::Yes(format!(
					"Gave {given} to {name}, with the answers there are."
				)),
			}
		}
		Act::Settle(root, id, asked, seen) => {
			let outcome =
				ledger.settle_as_read(root, id, asked, seen.as_deref())?;
			settled(id, asked, outcome)
		}
		Act::Reopen(root, id) => {
			if ledger.reopen_decision(root, id)? {
				Done::Yes(format!("{id} is open again."))
			} else {
				gone(id)
			}
		}
		Act::Mark(root, (tracker, id), is_open) => {
			let name = name(tracker, id);
			if ledger.mark_ticket(root, tracker, id, *is_open)? {
				let now = if *is_open { "open again" } else { "done" };
				Done::Yes(format!("{name} is marked {now} here."))
			} else {
				gone(&name)
			}
		}
		Act::Move(root, (tracker, id), target, (name, words)) => {
			match ledger.move_item(root, tracker, id, target)? {
				Some(_) => Done::Moved(name.clone(), words.clone()),
				// It, the session or the topic went meanwhile.
				None => Done::No(format!(
					"{name} was not moved: it or that place has changed."
				)),
			}
		}
		Act::Untrack(root, (tracker, id)) => {
			let name = name(tracker, id);
			if ledger.untrack(root, tracker, id)? {
				Done::Yes(format!("{name} is not tracked any more."))
			} else {
				gone(&name)
			}
		}
	})
}

/// A key of the line of keys, with the mouse's button down on it.
struct HeldKey {
	/// The key.
	key: KeyEvent,
	/// When the button was pressed.
	when: Instant,
	/// Where it was.
	at: Position,
	/// What was selected then, which the key is for.
	selected: Option<Key>,
}

/// The ledger's screen.
pub struct LedgerScreen {
	/// Where the ledger is.
	database: PathBuf,
	/// Where the person's settings for the view are.
	settings: PathBuf,
	/// What is shown.
	state: State,
	/// The looks in force.
	looks: Looks,
	/// What was not understood in the settings.
	mistakes: Vec<Mistake>,
	/// What the ledger's files were like just before they were last read;
	/// `None` when they are to be read whatever they are like.
	ledger_seen: Option<[Stamp; 2]>,
	/// What the settings were like likewise.
	settings_seen: Option<Stamp>,
	/// Asks trackers about tickets.
	asker: Asker,
	/// What is done beside the view tells here what came of it.
	tell: Sender<Came>,
	/// And that is heard here.
	came: Receiver<Came>,
	/// What the screen shows.
	screen: Buffer,
	/// Where the last drawing put things.
	places: Places,
	/// Since when the options have been where they are.
	still: Instant,
	/// When and where the mouse's button was pressed on which option, until it
	/// is let go.
	pressed: Option<(Instant, Position, usize)>,
	/// The key of the line of keys that the button was pressed on, likewise.
	pressed_key: Option<HeldKey>,
	/// Since when the line of keys has been as it is.
	keys_still: Instant,
	/// When which option was last clicked.
	chosen: Option<(Instant, usize)>,
	/// Whether the ledger was found to have another form.
	has_other_form: bool,
	/// When the files were last looked at.
	looked: Instant,
	/// Has the commands that ask trackers end, once it is set.
	is_ended: Arc<AtomicBool>,
	/// The threads in which beads are made.
	making: Vec<JoinHandle<()>>,
	/// The message that is held back, as the person is changing it, and since
	/// when.
	held: Option<(Changing, Instant)>,
	/// Where the button was pressed on what a click opens, and what was selected
	/// then: it may be the start of marking its text.
	opening: Option<(Position, Option<Key>)>,
	/// The text that is marked, but for what is in a field.
	marking: Marking,
	/// Whether the button is down on the text of a field.
	is_in_field: bool,
	/// Puts text on the clipboard, and says whether it is sure to be there.
	/// The tests leave the person's alone.
	clip: fn(&str) -> bool,
	/// Opens an address in the person's browser, which the tests leave alone too.
	browse: fn(&str) -> Result<(), String>,
	/// The project and the texts whose files were last looked for.
	looked_for: Option<(String, Vec<String>)>,
	/// Where the mouse is, until a key is pressed.
	pointer: Option<Position>,
	/// The link that it was on at the last drawing.
	hovered: Option<LinkAt>,
	/// Whether it is on another one since, or on none.
	is_pointed_anew: bool,
	/// The link that was last opened, and when: the second click of a double
	/// one does not open it again.
	followed: Option<(Instant, Goal)>,
}

impl Drop for LedgerScreen {
	/// A bead that is being made is noted on its question first, and a message
	/// that was being changed goes out as it was.
	fn drop(&mut self) {
		self.state.mode = Mode::List;
		self.hold_back();
		for thread in self.making.drain(..) {
			let _ = thread.join();
		}
	}
}

impl LedgerScreen {
	/// A screen that opens at a project, or at every one, and has read all
	/// there is. The looks and the notes on trackers lie in the folder of the
	/// settings.
	///
	/// One that `is_built_in` is a part of another program's view: it is of
	/// its project alone, and what leaves it only goes back there.
	#[must_use]
	pub fn new(
		database: PathBuf,
		settings_at: PathBuf,
		project: Option<String>,
		is_built_in: bool,
	) -> Self {
		let is_ended = Arc::new(AtomicBool::new(false));
		let (tell, came) = channel();
		let mut screen = Self {
			database,
			asker: Asker::new(
				settings_at.with_file_name("trackers.json"),
				env::home_dir().filter(|home| !home.as_os_str().is_empty()),
				Arc::clone(&is_ended),
			),
			settings: settings_at,
			state: State::new(project),
			looks: Looks::default(),
			mistakes: Vec::new(),
			ledger_seen: None,
			settings_seen: None,
			tell,
			came,
			screen: Buffer::default(),
			places: Places::default(),
			still: Instant::now(),
			pressed: None,
			pressed_key: None,
			keys_still: Instant::now(),
			chosen: None,
			has_other_form: false,
			looked: Instant::now(),
			is_ended,
			making: Vec::new(),
			held: None,
			opening: None,
			marking: Marking::default(),
			is_in_field: false,
			clip: clip::copy,
			browse: browser::open,
			looked_for: None,
			pointer: None,
			hovered: None,
			is_pointed_anew: false,
			followed: None,
		};
		if is_built_in {
			screen.state.build_in();
		}
		screen.look_at_ledger();
		screen.look_at_settings();
		screen.look_at_chats();
		screen
	}

	/// Has it say that leaving leads to foreman's view, which opened it and
	/// waits.
	pub(super) const fn comes_from_foreman(&mut self) {
		self.state.is_from_foreman = true;
	}

	/// What has the commands that ask trackers end at once when it is set, as
	/// where the program itself is told to.
	pub(super) fn ends(&self) -> Arc<AtomicBool> {
		Arc::clone(&self.is_ended)
	}

	/// Shows the items of a tab.
	pub(super) fn pick(&mut self, tab: Tab) {
		self.state.pick(tab);
	}

	/// Goes to the topic of this name.
	pub(super) fn show_topic(&mut self, name: &str) {
		self.state.show_topic(name);
	}

	/// Goes to an item by its name in the ledger, and opens its details; with
	/// the name of the topic it is in, in that topic's list. Text that was being
	/// typed is put aside, for the item that it was typed for.
	pub fn show(&mut self, item: &str, topic: Option<&str>) {
		self.look_at_ledger();
		self.state.come_to(item, topic);
	}

	/// Begins a question of the person's to the agent, on what they had selected
	/// in the view that this one is a part of: for this chat, by its ID and what
	/// it is called, or else in the topic of this name. Text that was being typed is put aside, for the item that it was typed
	/// for.
	pub fn ask_about(
		&mut self,
		about: Option<&str>,
		topic: Option<&str>,
		chat: Option<(&str, &str)>,
	) {
		self.look_at_ledger();
		self.state.ask_about(about, topic, chat);
	}

	/// The row of the plan that the person went to from its question, once, as
	/// [`Ledger::set_plan_rows`](crate::store::Ledger::set_plan_rows) was given
	/// it.
	pub fn plan_row(&mut self) -> Option<String> {
		self.state.to_plan_row.take()
	}

	/// Whether the ledger has another form than this program uses, and only
	/// its own program can show it. What was typed is still here.
	#[must_use]
	pub const fn has_other_form(&self) -> bool {
		self.has_other_form
	}

	/// Every text that was typed and is not sent, with the name of the item that
	/// it was typed for.
	#[must_use]
	pub fn typed(&self) -> Vec<(String, String)> {
		self.state.typed()
	}

	/// How many answers are held, to be sent together.
	#[must_use]
	pub fn held_count(&self) -> u32 {
		self.state.batch().held
	}

	/// Sends the answers that are held.
	///
	/// # Errors
	/// Why they were not sent.
	pub fn send_held(&mut self) -> Result<(), String> {
		let is_built_in = self.state.is_built_in;
		let act = Act::Batch(false);
		let done = perform(&self.database, is_built_in, &act, &[]);
		self.ledger_seen = None;
		self.look_at_ledger();
		match done {
			Ok(Done::No(why)) => Err(why),
			Ok(_) => Ok(()),
			Err(error) => Err(error.to_string()),
		}
	}

	/// Reads the ledger again if it changed. One that cannot be read for the
	/// moment leaves what is shown, says so, and is tried at the next look.
	/// Returns whether anything did.
	fn look_at_ledger(&mut self) -> bool {
		// Before reading, so that a write meanwhile is seen as a change.
		let now = stamps(&self.database);
		if self.ledger_seen.as_ref() == Some(&now) {
			return false;
		}
		let (project, before) = (self.state.project(), &self.state.standing);
		match read(&self.database, self.state.is_built_in, project, before) {
			Ok(found) => {
				self.state.take(found.held);
				self.state.standing = found.standing;
				self.state.tell_gone(&found.gone);
				self.state.trouble = None;
				self.ledger_seen = Some(now);
				self.has_other_form = false;
			}
			Err(LedgerError::Unusable(error))
				if self.state.contents().is_some() =>
			{
				let words = LedgerError::Unusable(error).to_string();
				self.state.trouble = Some(words);
				self.ledger_seen = None;
			}
			Err(error) => {
				self.has_other_form = error.is_of_other_form();
				self.state.take(Held::Unusable(error.to_string()));
				self.state.trouble = None;
				self.ledger_seen = None;
			}
		}
		true
	}

	/// Sees anew which chats are open. Returns whether others are.
	fn look_at_chats(&mut self) -> bool {
		let project = self.state.project();
		let mut chats = project.map_or_else(Vec::new, |project| {
			crate::chats::open_in(&self.database, project)
		});
		let known = &self.state.chats;
		let is_same = known.len() == chats.len()
			&& known.iter().zip(&chats).all(|(one, now)| {
				one.id == now.id
					&& one.carries == now.carries
					&& one.is_used == now.is_used
					&& one.is_attended == now.is_attended
			});
		// One may record its first item later.
		if is_same && known.iter().all(|it| it.session.is_some()) {
			return false;
		}
		if let Some(project) = project
			&& let Ok(Some(ledger)) =
				open(&self.database, self.state.is_built_in)
			&& let Ok(sessions) = ledger.chats(project)
		{
			for chat in &mut chats {
				let own = sessions.iter().find(|it| it["id"] == *chat.id);
				let own = own.and_then(|it| it["ledger_session"].as_str());
				chat.session = own.map(str::to_owned);
			}
		}
		let is_other = chats != self.state.chats;
		self.state.chats = chats;
		is_other
	}

	/// Reads the settings again if they changed. Returns whether they did.
	fn look_at_settings(&mut self) -> bool {
		let now = stamp(&self.settings);
		if self.settings_seen == Some(now) {
			return false;
		}
		self.settings_seen = Some(now);
		match settings(&self.settings) {
			Ok(source) => {
				let before = self.looks.layout;
				(self.looks, self.mistakes) = Looks::read(&source, has_color());
				if self.looks.layout != before {
					self.state.is_side = None;
				}
			}
			Err(error) => {
				let words = format!("view.toml could not be read: {error}.");
				self.state.notice = Some((words, true));
			}
		}
		true
	}

	/// Takes what came of what was done beside the view. Returns whether there
	/// was anything.
	fn hear(&mut self) -> bool {
		let mut has_any = false;
		while let Ok(came) = self.came.try_recv() {
			has_any = true;
			match came {
				Came::Said(words, is_error) => {
					self.state.notice = Some((words, is_error));
				}
				// The person may have gone on meanwhile.
				Came::Ends(of, ends) if of == self.state.selected_key() => {
					self.open_one(ends);
				}
				Came::Ends(..) => {}
				// Others may be shown by now, whose own come later.
				Came::Found(of, files) => {
					if self.looked_for.as_ref() == Some(&of) {
						self.state.files = files;
					}
				}
				Came::NotOpened(address, why) => {
					let words = if (self.clip)(&address) {
						"The address is copied instead."
					} else {
						"The address is given to your terminal to copy."
					};
					let words = format!("Not opened: {why}. {words}");
					self.state.notice = Some((words, false));
				}
				Came::Made(root, id, done) => {
					self.ledger_seen = None;
					self.look_at_ledger();
					self.state.made(&root, &id, done);
				}
			}
		}
		has_any
	}

	/// Opens the one file or page there is, or asks which.
	fn open_one(&mut self, mut ends: Vec<End>) {
		match ends.len() {
			0 => {
				let words = "No file of the project is named here.";
				self.state.notice = Some((words.to_owned(), true));
			}
			1 => self.open_end(ends.remove(0)),
			_ => self.state.choose_end(ends),
		}
	}

	/// Opens what a link leads to.
	fn open_end(&mut self, end: End) {
		match end {
			End::File(place) => self.open_file(place),
			End::Web(address) => self.open_page(address),
		}
	}

	/// Opens a web page in the person's browser, beside the view.
	fn open_page(&mut self, address: String) {
		let shown = crate::text::plain_line(&Goal::address(&address));
		self.state.notice = Some((format!("Opening {shown} …"), false));
		let (browse, tell) = (self.browse, self.tell.clone());
		thread::spawn(move || {
			let came = match browse(&address) {
				Ok(()) => Came::Said(format!("Opened {shown}"), false),
				Err(why) => Came::NotOpened(address, why),
			};
			let _ = tell.send(came);
		});
	}

	/// Looks beside the view for the files that the selected item names, so
	/// that they are drawn as links, once for each text.
	fn look_for_files(&mut self) {
		let Some(root) = self.state.project() else {
			return;
		};
		let now = (root.to_owned(), self.state.plain_whole());
		if self.looked_for.as_ref() == Some(&now) {
			return;
		}
		let is_elsewhere =
			self.looked_for.as_ref().is_none_or(|it| it.0 != now.0);
		let goals = links::goals(&now.1);
		let names = [goals.names, goals.words].concat();
		self.looked_for = Some(now.clone());
		if is_elsewhere || names.is_empty() {
			self.state.files.clear();
		}
		if names.is_empty() {
			return;
		}
		let settings = self.settings.clone();
		let tell = self.tell.clone();
		thread::spawn(move || {
			let home = env::home_dir().filter(|it| !it.as_os_str().is_empty());
			let folder = Path::new(&now.0);
			let wishes = Wishes::of_project(&settings, home.as_deref(), folder);
			let installed = Installed::here(home);
			let found = named::each(names, &Folders::of(folder, &[]));
			let files = found.into_iter().map(|(name, places)| {
				let opens_in = places.first().and_then(|one| {
					let within = one.file.strip_prefix(&one.folder).ok()?;
					let within = named::written(within);
					let editor =
						editor::find(&one.folder, &within, &wishes, &installed);
					Some(editor::name(&editor.ok()?))
				});
				(name, FoundFile { places, opens_in })
			});
			let _ = tell.send(Came::Found(now.clone(), files.collect()));
		});
	}

	/// Opens a file in the person's editor, beside the view.
	fn open_file(&mut self, place: Place) {
		let shown = crate::text::plain_line(&place.shown());
		self.state.notice = Some((format!("Opening {shown} …"), false));
		let root = self.state.project().unwrap_or_default().to_owned();
		let (view, tell) = (self.settings.clone(), self.tell.clone());
		thread::spawn(move || {
			let home = env::home_dir().filter(|it| !it.as_os_str().is_empty());
			let wishes =
				Wishes::of_project(&view, home.as_deref(), Path::new(&root));
			let at = (place.file.as_path(), place.line);
			let installed = Installed::here(home);
			let came =
				match editor::open(&place.folder, at, &wishes, &installed) {
					Ok(name) => (format!("{shown} is open in {name}."), false),
					Err(why) => (format!("{shown} not opened: {why}."), true),
				};
			let _ = tell.send(Came::Said(came.0, came.1));
		});
	}

	/// Looks beside the view for what these texts lead to, and opens it.
	fn find_named(&mut self, root: String, texts: Vec<String>) {
		let words = "Looking for it …".to_owned();
		self.state.notice = Some((words, false));
		let (tell, of) = (self.tell.clone(), self.state.selected_key());
		thread::spawn(move || {
			let folders = Folders::of(Path::new(&root), &[]);
			let goals = links::goals(&texts);
			// A link's name is taken as it is, and the rest word by word.
			let its = named::each(goals.names, &folders).into_iter();
			let mut places: Vec<Place> = Vec::new();
			let rest: Vec<String> =
				texts.iter().map(|text| links::without(text)).collect();
			let its = its.flat_map(|(_, its)| its);
			for place in its.chain(named::places(&rest, &folders)) {
				if !places.contains(&place) {
					places.push(place);
				}
			}
			let ends = goals.addresses.into_iter().map(End::Web);
			let ends = ends.chain(places.into_iter().map(End::File));
			let _ = tell.send(Came::Ends(of, ends.collect()));
		});
	}

	/// Looks beside the view for the file of this very name, and opens it.
	fn find_file(&mut self, root: String, name: String) {
		self.state.notice = Some(("Looking for it …".to_owned(), false));
		let (tell, of) = (self.tell.clone(), self.state.selected_key());
		thread::spawn(move || {
			let folders = Folders::of(Path::new(&root), &[]);
			let found = named::each(vec![name], &folders).into_iter();
			let ends = found.flat_map(|(_, places)| places).map(End::File);
			let _ = tell.send(Came::Ends(of, ends.collect()));
		});
	}

	/// Has a bead made of a question of a project's, beside the view.
	fn promote(&mut self, root: &str, id: &str) {
		self.state.makes(root, id);
		let (root, id) = (root.to_owned(), id.to_owned());
		let (database, tell) = (self.database.clone(), self.tell.clone());
		let is_built_in = self.state.is_built_in;
		self.making.retain(|thread| !thread.is_finished());
		self.making.push(thread::spawn(move || {
			let project = project_at(&root);
			let done = make_bead(&database, is_built_in, &project, &id);
			// The view may have ended meanwhile.
			let _ = tell.send(Came::Made(root, id, done));
		}));
	}

	/// Opens the file whose name was clicked on in the details, if it is one.
	/// Returns whether it was.
	fn click_file(&mut self, at: Position) -> bool {
		let line = usize::from(at.y.saturating_sub(self.places.list.y));
		let is_beneath = self.places.list.contains(at)
			&& self.places.rows.get(line) == Some(&None);
		let is_beside = self.places.detail.is_some_and(|it| it.contains(at));
		if self.state.mode != Mode::List || !(is_beneath || is_beside) {
			return false;
		}
		let word = word_at(&self.screen, at);
		let Some(root) = self.state.project() else {
			return false;
		};
		if !named::may_be_one(&word) {
			return false;
		}
		let folders = Folders::of(Path::new(root), &[]);
		let places = named::meant(&word, &self.state.texts(), &folders);
		if places.is_empty() {
			return false;
		}
		self.open_one(places.into_iter().map(End::File).collect());
		true
	}

	/// The link at this place, or the sign behind one.
	fn link_at(&self, at: Position) -> Option<&LinkAt> {
		self.places.links.iter().find(|one| one.at.contains(at))
	}

	/// Opens a link that was clicked on, or copies where it leads.
	fn follow(&mut self, link: &LinkAt) {
		if link.is_sign {
			let target = match &*link.goal {
				Goal::Web(address) => address.clone(),
				Goal::File(name) => {
					let found = self.state.files.get(name);
					match found.map(|it| &*it.places) {
						Some([one]) => named::written(&one.file),
						_ => name.clone(),
					}
				}
			};
			self.copy(&target);
			return;
		}
		let is_again = self.followed.as_ref().is_some_and(|(when, goal)| {
			when.elapsed() < DOUBLE && *goal == *link.goal
		});
		self.followed = Some((Instant::now(), (*link.goal).clone()));
		if is_again {
			return;
		}
		match &*link.goal {
			Goal::Web(address) => self.open_page(address.clone()),
			Goal::File(name) => {
				let Some(root) = self.state.project() else {
					return;
				};
				self.find_file(root.to_owned(), name.clone());
			}
		}
	}

	/// Shows a box at the link that the mouse is on.
	fn show_card(&mut self, frame: &mut Frame<'_>, area: Rect) {
		self.is_pointed_anew = false;
		let on = self.pointer.and_then(|at| self.link_at(at)).cloned();
		if let Some(link) = on.as_ref().filter(|_| !self.has_marked()) {
			let same = |it: &&LinkAt| Arc::ptr_eq(&it.goal, &link.goal);
			let last = self.places.links.iter().rfind(same);
			let last = last.map_or(link.at, |it| it.at);
			let at = Rect {
				x: link.at.x,
				..last
			};
			let (target, does) = links::about(&link.goal, &self.state.files);
			draw_card(frame, area, &self.looks, at, (&target, &does));
		}
		self.hovered = on;
	}

	/// Does an act, and reads what it changed. Returns whether to go on.
	fn act(&mut self, act: &Act) -> bool {
		if *act == Act::Quit {
			return false;
		}
		match act {
			Act::Named(root, texts) => {
				self.find_named(root.clone(), texts.clone());
				return true;
			}
			Act::Open(end) => {
				self.open_end(end.clone());
				return true;
			}
			Act::Copy(text) => {
				self.copy(text);
				return true;
			}
			Act::Promote(root, question) => {
				self.promote(root, &question.id);
				return true;
			}
			_ => {}
		}
		let begun = Instant::now();
		let done = perform(
			&self.database,
			self.state.is_built_in,
			act,
			&self.state.chats,
		)
		.unwrap_or_else(|error| Done::No(error.to_string()));
		// Not when it failed: they would find out only at the next start.
		if *act == Act::SendAndQuit && matches!(done, Done::Yes(_)) {
			return false;
		}
		self.ledger_seen = None;
		self.look_at_ledger();
		self.look_at_chats();
		self.state.done(done);
		self.leave_out(begun);
		true
	}

	/// Has no chat given the message that the person is changing, for as long as
	/// they do, and one that they left go out. Returns whether what is shown
	/// changed.
	fn hold_back(&mut self) -> bool {
		let now = self.state.changing();
		let is_other = self.held.as_ref().map(|it| &it.0) != now.as_ref();
		let is_due = self.held.as_ref().is_none_or(|it| it.1.elapsed() >= HOLD);
		if !is_other && (now.is_none() || !is_due) {
			return false;
		}
		let left = self.held.take().filter(|_| is_other);
		let done = open(&self.database, self.state.is_built_in)
			.and_then(|ledger| {
				let Some(mut ledger) = ledger else {
					return Ok(Done::Quietly);
				};
				if let Some(((root, id, _), _)) = left {
					ledger.release_question(&root, &id)?;
				}
				let is_held = match &now {
					None => true,
					Some((root, id, before)) => {
						ledger.hold_question(root, id, before)?
					}
				};
				Ok(if is_held { Done::Quietly } else { Done::Given })
			})
			// It is tried again. Whether it was given meanwhile is found out
			// at the latest when it is sent.
			.unwrap_or(Done::Quietly);
		let is_new = done != Done::Quietly;
		if is_new {
			self.state.done(done);
		} else {
			self.held = now.map(|now| (now, Instant::now()));
		}
		is_new
	}

	/// Copies a text, and says so.
	fn copy(&mut self, text: &str) {
		let words = clip::said((self.clip)(text));
		self.state.notice = Some((words.to_owned(), false));
	}

	/// Whether a second click here marks a word: where a click does nothing
	/// else.
	fn has_words(&self, at: Position) -> bool {
		let line = usize::from(at.y.saturating_sub(self.places.list.y));
		let is_beneath = self.places.list.contains(at)
			&& self.places.rows.get(line) == Some(&None);
		let is_beside = self.places.detail.is_some_and(|it| it.contains(at));
		(is_beneath || is_beside)
			&& self.option_at(at).is_none()
			&& self.key_at(at).is_none()
			&& self.copy_at(at).is_none()
			&& self.link_at(at).is_none()
	}

	/// Takes what the mouse did where it marks text. Returns whether that was
	/// all it did.
	fn mark(&mut self, event: MouseEvent) -> bool {
		let at = Position::new(event.column, event.row);
		match event.kind {
			MouseEventKind::Down(MouseButton::Left) => {
				self.is_in_field = self.state.click_field(at);
				if self.is_in_field {
					self.marking.clear();
					return true;
				}
			}
			MouseEventKind::Drag(MouseButton::Left) if self.is_in_field => {
				self.state.drag_field(at);
				return true;
			}
			MouseEventKind::Up(MouseButton::Left) if self.is_in_field => {
				self.is_in_field = false;
				return true;
			}
			_ => {}
		}
		let has_words = self.has_words(at);
		let state = &self.state;
		let done = self.marking.mouse(event, has_words, || state.plain_texts());
		if done == Marked::Nothing {
			return false;
		}
		// It is no click on what was there.
		(self.pressed, self.pressed_key) = (None, None);
		self.opening = None;
		if let Marked::Copy(text) = done {
			self.copy(&self.without_signs(&text));
		}
		true
	}

	/// Text of the screen without the signs that the view put behind links.
	fn without_signs(&self, text: &str) -> String {
		if self.places.links.is_empty() {
			text.to_owned()
		} else {
			text.replace(links::SIGN, "")
		}
	}

	/// Takes what the mouse did, on what is under it, and returns what is to be
	/// done with the ledger.
	fn mouse(&mut self, event: MouseEvent) -> Option<Act> {
		self.pointer = Some(Position::new(event.column, event.row));
		if event.kind == MouseEventKind::Moved {
			let on = self.pointer.and_then(|at| self.link_at(at));
			self.is_pointed_anew = on != self.hovered.as_ref();
			return None;
		}
		if self.mark(event) {
			return None;
		}
		let at = Position::new(event.column, event.row);
		let is_detail = self.places.detail.is_some_and(|one| one.contains(at));
		match event.kind {
			MouseEventKind::ScrollUp => self.state.wheel(false, is_detail),
			MouseEventKind::ScrollDown => self.state.wheel(true, is_detail),
			MouseEventKind::Down(MouseButton::Left) => return self.press(at),
			MouseEventKind::Up(MouseButton::Left) => return self.release(at),
			_ => {}
		}
		None
	}

	/// The option at this place, by its place among them.
	fn option_at(&self, at: Position) -> Option<usize> {
		let mut options = self.places.options.iter();
		let found = options.find(|(place, _)| place.contains(at));
		found.map(|(_, option)| *option)
	}

	/// The message of a thread that a click at this place copies, by its place
	/// among them.
	fn copy_at(&self, at: Position) -> Option<usize> {
		let mut copies = self.places.copies.iter();
		let found = copies.find(|(place, _)| place.contains(at));
		found.map(|(_, which)| *which)
	}

	/// The key named at this place of the line of keys.
	fn key_at(&self, at: Position) -> Option<KeyEvent> {
		let mut keys = self.places.keys.iter();
		let found = keys.find(|(place, ..)| place.contains(at));
		found.map(|(.., key)| *key)
	}

	/// Takes the button let go here after it was pressed on a key of the line
	/// of keys, and does what the key does: not when it was dragged, nor when
	/// the keys or what is selected changed while it was down.
	fn release_key(&mut self, at: Position, held: &HeldKey) -> Option<Act> {
		if self.keys_still > held.when
			|| held.at.x.abs_diff(at.x) > 1
			|| self.key_at(at) != Some(held.key)
			|| self.state.selected_key() != held.selected
		{
			return None;
		}
		self.state.key(held.key)
	}

	/// Takes the mouse's button pressed here. An option is answered with, and a
	/// key of the line of keys pressed, only when it is let go there. Returns
	/// what is to be done with the ledger at once.
	fn press(&mut self, at: Position) -> Option<Act> {
		self.pressed = None;
		// Another key may have taken the place of the one clicked first, even
		// the one that says yes to what that one asks: the second click of a
		// double one is not for it.
		let is_known = self.keys_still.elapsed() >= DOUBLE;
		let key = self.key_at(at).filter(|_| is_known);
		self.pressed_key = key.map(|key| HeldKey {
			key,
			when: Instant::now(),
			at,
			selected: self.state.selected_key(),
		});
		self.opening = None;
		let mut trail = self.places.trail.iter();
		let mut tabs = self.places.tabs.iter();
		if self.link_at(at).is_some() {
			// Also one in an option, which is not answered with by it.
			self.opening = Some((at, self.state.selected_key()));
		} else if let Some(option) = self.option_at(at) {
			// What moved the option here may be the first click of a double
			// one, a turn of the wheel or an agent: the person aimed at what
			// was here before.
			if self.state.is_writing() {
			} else if self.still.elapsed() < SURPRISE {
				self.state.is_refused = true;
			} else if !self.is_chosen_just_now(option) {
				self.pressed = Some((Instant::now(), at, option));
			}
		} else if let Some((_, tab)) = tabs.find(|(one, _)| one.contains(at)) {
			self.state.pick(*tab);
		} else if let Some(tier) = trail.position(|one| one.contains(at)) {
			self.state.click_trail(tier);
		} else if self.places.list.contains(at) {
			self.opening = Some((at, self.state.selected_key()));
			let row = self.row_at(at);
			if let Some(row) = row.filter(|row| *row != self.state.selected) {
				return self.state.click(row);
			}
		} else {
			self.opening = Some((at, self.state.selected_key()));
		}
		None
	}

	/// The row at this place of the list.
	fn row_at(&self, at: Position) -> Option<usize> {
		let list = self.places.list;
		let line = usize::from(at.y.checked_sub(list.y)?);
		let row = self.places.rows.get(line).filter(|_| list.contains(at));
		row.copied().flatten()
	}

	/// Takes the button let go where it was pressed on what a click opens: a file
	/// that is named there, or else the row, if it was selected before. A message
	/// of a thread is copied by the same click.
	fn open(&mut self, at: Position) -> Option<Act> {
		let (from, before) = self.opening.take()?;
		if from.y != at.y || from.x.abs_diff(at.x) > 1 {
			return None;
		}
		if let Some(which) = self.copy_at(at) {
			let is_it = self.state.selected_key() == before;
			return is_it.then(|| self.state.copy_message(which)).flatten();
		}
		if let Some(link) = self.link_at(at).cloned() {
			if self.state.selected_key() == before {
				self.follow(&link);
			}
			return None;
		}
		if self.click_file(at) {
			return None;
		}
		let row = self.row_at(at)?;
		let is_it =
			row == self.state.selected && self.state.selected_key() == before;
		is_it.then(|| self.state.click(row)).flatten()
	}

	/// Takes the button let go here, and answers with the option it was pressed
	/// on: not when it was dragged, as over text to select it, nor when the
	/// options have moved since.
	fn release(&mut self, at: Position) -> Option<Act> {
		if let Some(key) = self.pressed_key.take() {
			return self.release_key(at, &key);
		}
		let Some((when, from, option)) = self.pressed.take() else {
			return self.open(at);
		};
		if self.still > when {
			self.state.is_refused = true;
			return None;
		}
		if from.x.abs_diff(at.x) > 1 || self.option_at(at) != Some(option) {
			return None;
		}
		self.chosen = Some((Instant::now(), option));
		self.state.click_option(option)
	}

	/// Whether a press on this option is the second of a double click, and for
	/// what the first did.
	fn is_chosen_just_now(&self, option: usize) -> bool {
		self.chosen.is_some_and(|(when, same)| {
			same == option && when.elapsed() < DOUBLE
		})
	}

	/// Leaves the time since `begun` out of what is between two clicks: the
	/// second may have been made while the ledger was waited for.
	fn leave_out(&mut self, begun: Instant) {
		if let Some((when, _)) = &mut self.chosen {
			*when += begun.elapsed();
		}
	}
}

impl Screen for LedgerScreen {
	fn turn(&mut self, is_shown: bool) -> bool {
		let mut is_new = self.hold_back();
		if self.looked.elapsed() >= LOOK {
			self.looked = Instant::now();
			is_new |= self.look_at_ledger();
			if is_shown {
				is_new |= self.look_at_settings();
				is_new |= self.look_at_chats();
			}
			self.leave_out(self.looked);
		}
		// A tracker is asked only for a person who looks.
		if is_shown {
			let told = self.asker.look(self.state.ticket_shown());
			if self.state.told != told {
				self.state.told = told;
				is_new = true;
			}
			self.look_for_files();
		}
		is_new | self.hear() | self.is_pointed_anew
	}

	fn take(&mut self, event: Event) -> Want {
		let project = self.state.project().map(str::to_owned);
		let told = self.state.notice.clone();
		if is_begun(&event) {
			self.state.is_refused = false;
		}
		let act = match event {
			// Windows reports a key's release as well.
			Event::Key(key) if key.kind != KeyEventKind::Release => {
				self.pointer = None;
				let text = self.marking.text(&self.state.plain_texts());
				let text = self.without_signs(&text);
				let is_copy = key.code == KeyCode::Char('c')
					&& key.modifiers.contains(KeyModifiers::CONTROL);
				if self.marking.clear() && is_copy {
					Some(Act::Copy(text))
				} else {
					self.state.key(key)
				}
			}
			Event::Mouse(event) => self.mouse(event),
			Event::Paste(text) => {
				self.state.paste(&text);
				None
			}
			_ => None,
		};
		if act.is_some_and(|act| !self.act(&act)) {
			return Want::Leave;
		}
		if self.state.project() != project.as_deref() {
			self.ledger_seen = None;
			self.look_at_ledger();
		}
		self.hold_back();
		// What an act came to is drawn before the next key can take it away.
		if self.state.notice == told {
			Want::Stay
		} else {
			Want::Pause
		}
	}

	fn draw(&mut self, frame: &mut Frame<'_>, area: Rect) -> bool {
		let places =
			draw(frame, area, &self.state, &self.looks, &self.mistakes);
		self.screen.clone_from(frame.buffer_mut());
		let parts = [Some(places.list), places.detail.map(|it| set_in(it, 2))]
			.into_iter();
		let parts = parts.flatten().filter(|_| self.state.mode != Mode::Help);
		self.marking.leave_out(places.guide.into_iter().collect());
		self.marking.draw(frame.buffer_mut(), parts.collect());
		let is_other = self.state.saw(places.seen);
		self.state.show_marked(frame.buffer_mut());
		if (&places.options, &places.asked)
			!= (&self.places.options, &self.places.asked)
		{
			self.still = Instant::now();
		}
		if places.keys != self.places.keys {
			self.keys_still = Instant::now();
		}
		self.places = places;
		self.show_card(frame, area);
		is_other
	}

	fn patience(&self) -> Duration {
		let wait = if self.asker.is_waiting() { SOON } else { WAIT };
		LOOK.saturating_sub(self.looked.elapsed())
			.min(wait)
			.max(NOW)
	}

	fn is_writing(&self) -> bool {
		self.state.is_writing()
	}

	fn has_marked(&self) -> bool {
		self.marking.is_any() || self.state.marked_text().is_some()
	}

	fn unsent(&self) -> Vec<Unsent> {
		self.state.unsent()
	}

	fn open_count(&self) -> Option<usize> {
		self.state.open_count()
	}

	fn is_back(&mut self, _: Result<(), String>) {
		// It never lends the terminal.
	}
}

/// The settings in force, complete, for the person to start a file from, and
/// what in their file was not understood.
///
/// # Errors
/// When there is a file and it cannot be read.
pub fn looks_in_force(settings_at: &Path) -> io::Result<(String, Vec<String>)> {
	let (looks, mistakes) = Looks::read(&settings(settings_at)?, has_color());
	let mistakes = mistakes.iter().map(ToString::to_string).collect();
	Ok((looks.to_toml(), mistakes))
}

#[cfg(test)]
mod tests {
	use ratatui::{Terminal, backend::TestBackend, style::Modifier};
	use tempfile::TempDir;

	use super::*;
	use crate::{
		item::{ItemKind, Raiser},
		project::Project,
	};

	/// The project that the screens here are of.
	const ROOT: &str = "/work/harbor-app";

	/// A screen of a ledger with two projects, and with two decisions and their
	/// options in this one. The folder it lies in goes with it.
	fn screen(is_built_in: bool) -> (TempDir, LedgerScreen) {
		let folder = tempfile::tempdir().expect("a folder can be made");
		let database = folder.path().join("ledger.db");
		let mut ledger = Ledger::open(&database).expect("it opens");
		let mut chat = None;
		for (root, title) in [
			(ROOT, "Which store?"),
			(ROOT, "Which port?"),
			("/work/b", "Theirs"),
		] {
			let project = Project {
				root: root.to_owned(),
				remote: None,
			};
			let options = ["SQLite".to_owned(), "Files".to_owned()];
			let recorded = ledger
				.open_decision(&project, chat.as_ref(), title, &options)
				.expect("it is recorded");
			// All of the project's are of one chat, as answers are held only
			// until it has none left to wait for.
			chat = chat.or(recorded.begun.as_deref().map(Raiser::chat));
		}
		let screen = LedgerScreen::new(
			database,
			folder.path().join("view.toml"),
			Some(ROOT.to_owned()),
			is_built_in,
		);
		(folder, screen)
	}

	/// The ID of a decision of the project's.
	fn an_id(screen: &LedgerScreen) -> String {
		let contents = screen.state.contents().expect("there is a ledger");
		contents.items[0].id.clone()
	}

	/// Draws it into a part of a window that is full of dots, as often as it
	/// asks for.
	fn show(
		screen: &mut LedgerScreen,
		(width, height): (u16, u16),
		area: Rect,
	) -> Buffer {
		let mut terminal = Terminal::new(TestBackend::new(width, height))
			.expect("the test's window can be drawn on");
		let mut is_new = true;
		while is_new {
			terminal
				.draw(|frame| {
					for cell in &mut frame.buffer_mut().content {
						cell.set_symbol("·");
					}
					is_new = screen.draw(frame, area);
				})
				.expect("it draws");
		}
		terminal.backend().buffer().clone()
	}

	/// The lines of a window.
	fn lines(window: &Buffer) -> Vec<String> {
		let line = |y| {
			let cells = (0..window.area.width).map(|x| window[(x, y)].symbol());
			cells.collect()
		};
		(0..window.area.height).map(line).collect()
	}

	/// Presses a key.
	fn press(screen: &mut LedgerScreen, code: KeyCode) -> Want {
		screen.take(Event::Key(KeyEvent::from(code)))
	}

	/// Clicks where these words are.
	fn click(screen: &mut LedgerScreen, window: &Buffer, words: &str) {
		let lines = lines(window);
		let mut found = lines.iter().enumerate().filter_map(|(y, line)| {
			let before = line.split_once(words)?.0.chars().count();
			Some((before, y))
		});
		let (x, y) = found.next().expect("the words are there");
		for kind in [
			MouseEventKind::Down(MouseButton::Left),
			MouseEventKind::Up(MouseButton::Left),
		] {
			screen.take(Event::Mouse(MouseEvent {
				kind,
				column: u16::try_from(x).expect("it is small"),
				row: u16::try_from(y).expect("it is small"),
				modifiers: KeyModifiers::NONE,
			}));
		}
	}

	#[test]
	fn it_draws_only_within_its_area() {
		let (_folder, mut screen) = screen(true);
		let area = Rect::new(4, 3, 90, 20);
		let window = show(&mut screen, (100, 30), area);
		for y in 0..30 {
			for x in 0..100 {
				let is_within = area.contains(Position::new(x, y));
				let is_left = window[(x, y)].symbol() == "·";
				assert!(is_within || is_left, "at {x}, {y}");
			}
		}
		let all = lines(&window);
		assert!(all[3].contains("harbor-app"), "{all:#?}");
		assert!(all[22].contains("? help"), "{all:#?}");
		// What is clicked is found where it was drawn. The keys take a click
		// once they have been there for a moment.
		screen.keys_still = Instant::now()
			.checked_sub(DOUBLE)
			.expect("the computer runs for longer");
		click(&mut screen, &window, "? help");
		assert_eq!(screen.state.mode, Mode::Help);
	}

	#[test]
	fn what_is_typed_outlives_a_window_too_small() {
		let (_folder, mut screen) = screen(true);
		let id = an_id(&screen);
		screen.show(&id, None);
		let large = Rect::new(0, 1, 100, 29);
		show(&mut screen, (100, 30), large);
		press(&mut screen, KeyCode::Char('3'));
		assert!(screen.is_writing());
		screen.take(Event::Paste("as we did before".to_owned()));
		let small = show(&mut screen, (12, 4), Rect::new(0, 1, 12, 3));
		assert!(lines(&small)[1].starts_with("Too small"), "{small:?}");
		press(&mut screen, KeyCode::Char('!'));
		let again = lines(&show(&mut screen, (100, 30), large)).join("\n");
		assert!(again.contains("as we did before!"), "{again}");
	}

	/// The next character goes where the click was, also in a view that begins
	/// further down in its window.
	#[test]
	fn a_click_in_a_field_goes_there() {
		let (_folder, mut screen) = screen(true);
		let id = an_id(&screen);
		screen.show(&id, None);
		let area = Rect::new(4, 2, 60, 26);
		show(&mut screen, (70, 30), area);
		press(&mut screen, KeyCode::Char('3'));
		let text = "a first line that is too long for the room there is here";
		screen.take(Event::Paste(format!("{text}\nand another")));
		let window = show(&mut screen, (70, 30), area);
		click(&mut screen, &window, "and another");
		press(&mut screen, KeyCode::Char('1'));
		let window = show(&mut screen, (70, 30), area);
		click(&mut screen, &window, "too long");
		press(&mut screen, KeyCode::Char('2'));
		let window = lines(&show(&mut screen, (70, 30), area)).join("\n");
		assert!(window.contains("1and another"), "{window}");
		assert!(window.contains("that is 2too long"), "{window}");
	}

	#[test]
	fn built_in_it_ends_at_the_project() {
		let (_folder, mut screen) = screen(true);
		let whole = Rect::new(0, 0, 100, 30);
		let window = lines(&show(&mut screen, (100, 30), whole));
		assert!(!window[0].contains("All ›"), "{}", window[0]);
		// Up from an item to its project, and no further.
		let id = an_id(&screen);
		screen.show(&id, None);
		for _ in 0..4 {
			assert!(matches!(
				press(&mut screen, KeyCode::Char('u')),
				Want::Stay
			));
			assert_eq!(screen.state.project(), Some(ROOT));
		}
		screen.state.click_trail(0);
		assert_eq!(screen.state.project(), Some(ROOT));
		assert!(matches!(press(&mut screen, KeyCode::Esc), Want::Leave));
	}

	/// The ledger may have nothing of a project yet, or no more.
	#[test]
	fn built_in_it_stays_at_a_project_that_the_ledger_does_not_have() {
		let (folder, _) = screen(true);
		let mut other = LedgerScreen::new(
			folder.path().join("ledger.db"),
			folder.path().join("view.toml"),
			Some("/work/new".to_owned()),
			true,
		);
		let whole = Rect::new(0, 0, 100, 30);
		let window = lines(&show(&mut other, (100, 30), whole)).join("\n");
		assert!(window.contains("Unsorted"), "{window}");
		assert_eq!(other.state.project(), Some("/work/new"));
		assert_eq!(other.open_count(), Some(0));
	}

	#[test]
	fn alone_it_goes_up_to_every_project() {
		let (_folder, mut screen) = screen(false);
		press(&mut screen, KeyCode::Char('u'));
		assert_eq!(screen.state.project(), None);
		assert_eq!(screen.state.rows.len(), 2);
	}

	/// Leaving it for foreman's view leaves nothing, so nothing is asked.
	#[test]
	fn built_in_it_is_left_without_a_question() {
		for is_built_in in [true, false] {
			let (_folder, mut screen) = screen(is_built_in);
			let id = an_id(&screen);
			screen.show(&id, None);
			show(&mut screen, (100, 30), Rect::new(0, 0, 100, 30));
			press(&mut screen, KeyCode::Char('b'));
			press(&mut screen, KeyCode::Char('1'));
			assert_eq!(
				screen.state.batch().held,
				1,
				"{:?}",
				screen.state.notice
			);
			let left = press(&mut screen, KeyCode::Char('q'));
			assert_eq!(matches!(left, Want::Leave), is_built_in);
			assert_eq!(screen.state.mode == Mode::Leaving, !is_built_in);
			assert_eq!(screen.held_count(), 1);
			assert_eq!(screen.send_held(), Ok(()));
			assert_eq!(screen.held_count(), 0);
		}
	}

	#[test]
	fn what_is_typed_for_an_item_stays_with_it() {
		let (_folder, mut screen) = screen(true);
		let id = an_id(&screen);
		assert_eq!(screen.unsent(), []);
		screen.show(&id, None);
		show(&mut screen, (100, 30), Rect::new(0, 0, 100, 30));
		press(&mut screen, KeyCode::Char('3'));
		screen.take(Event::Paste("a thought".to_owned()));
		let of_it = [Unsent {
			project: ROOT.to_owned(),
			of: id.clone(),
		}];
		assert_eq!(screen.unsent(), of_it);
		// Sent to an item from outside while it is being typed.
		screen.show(&id, None);
		assert!(!screen.is_writing());
		assert_eq!(screen.unsent(), of_it);
		let text = "a thought".to_owned();
		assert_eq!(screen.typed(), [(id.clone(), text.clone())]);
		show(&mut screen, (100, 30), Rect::new(0, 0, 100, 30));
		press(&mut screen, KeyCode::Char('3'));
		assert_eq!(screen.typed(), [(id, text)]);
		press(&mut screen, KeyCode::Enter);
		assert_eq!(screen.unsent(), []);
	}

	/// What the tests put on the clipboard: nothing, as it is the person's.
	const fn no_clip(_: &str) -> bool {
		true
	}

	/// Does something with the left button at a place.
	fn mouse(
		screen: &mut LedgerScreen,
		kind: fn(MouseButton) -> MouseEventKind,
		(column, row): (u16, u16),
	) {
		screen.take(Event::Mouse(MouseEvent {
			kind: kind(MouseButton::Left),
			column,
			row,
			modifiers: KeyModifiers::NONE,
		}));
	}

	/// Moves the mouse to a place, with no button down.
	fn point(screen: &mut LedgerScreen, (column, row): (u16, u16)) {
		screen.take(Event::Mouse(MouseEvent {
			kind: MouseEventKind::Moved,
			column,
			row,
			modifiers: KeyModifiers::NONE,
		}));
	}

	/// What the screen says when what it does beside itself has ended.
	fn said(screen: &mut LedgerScreen) -> String {
		let until = Instant::now() + Duration::from_secs(10);
		loop {
			screen.turn(true);
			let notice = screen.state.notice.clone().unwrap_or_default().0;
			if !notice.ends_with('…') || Instant::now() > until {
				return notice;
			}
			thread::sleep(Duration::from_millis(5));
		}
	}

	/// A screen with a decision that has links in its title and in an option,
	/// in a project with a file.
	fn with_links(is_beside: bool) -> (TempDir, LedgerScreen, Rect) {
		let folder = tempfile::tempdir().expect("a folder can be made");
		let root = folder.path().join("app");
		fs::create_dir_all(root.join("docs")).expect("it is made");
		fs::write(root.join("docs/plan.md"), "a\n").expect("it is written");
		let root = root.canonicalize().expect("it is there");
		let root = named::written(&root);
		let database = folder.path().join("ledger.db");
		let project = Project {
			root: root.clone(),
			remote: None,
		};
		let options = ["As [shop](https://bank.test/a) has it".to_owned()];
		let title = "Go by [the plan](docs/plan.md:7), and docs/plan.md?";
		Ledger::open(&database)
			.expect("it opens")
			.open_decision(&project, None, title, &options)
			.expect("it is recorded");
		let mut screen = LedgerScreen::new(
			database,
			folder.path().join("view.toml"),
			Some(root),
			false,
		);
		screen.clip = no_clip;
		screen.browse = |_| Ok(());
		screen.show(&an_id(&screen), None);
		let size = if is_beside { (120, 24) } else { (80, 24) };
		let area = Rect::new(0, 0, size.0, size.1);
		let until = Instant::now() + Duration::from_secs(10);
		while screen.state.files.is_empty() && Instant::now() < until {
			screen.turn(true);
			thread::sleep(Duration::from_millis(5));
		}
		show(&mut screen, size, area);
		(folder, screen, area)
	}

	/// The first place of the link or the sign with this target.
	fn place_of(
		screen: &LedgerScreen,
		target: &str,
		is_sign: bool,
	) -> (u16, u16) {
		let mut links = screen.places.links.iter();
		let one = links.find(|it| {
			let (Goal::Web(to) | Goal::File(to)) = &*it.goal;
			to == target && it.is_sign == is_sign
		});
		let at = one.expect("it is there").at;
		(at.x, at.y)
	}

	/// The link shows its words, says where it leads while the mouse is on it,
	/// and moves nothing by that.
	#[test]
	fn a_link_says_where_it_leads() {
		for is_beside in [true, false] {
			let (_folder, mut screen, area) = with_links(is_beside);
			let size = (area.width, area.height);
			let before = lines(&show(&mut screen, size, area));
			let window = before.join("\n");
			assert!(window.contains("the plan⧉, and"), "{window}");
			assert!(window.contains("As shop⧉ has it"), "{window}");
			assert!(!window.contains("]("), "{window}");
			let web = place_of(&screen, "https://bank.test/a", false);
			point(&mut screen, web);
			assert!(screen.turn(true), "it is drawn anew");
			let on = lines(&show(&mut screen, size, area));
			let beneath = usize::from(web.1) + 1;
			assert_eq!(on[..beneath], before[..beneath]);
			let window = on.join("\n");
			assert!(on[beneath].contains('┌'), "{window}");
			assert!(on[beneath + 1].contains("https://bank.test/a"));
			assert!(window.contains("opens in your browser · ⧉ copies it"));
			let file = place_of(&screen, "docs/plan.md:7", false);
			point(&mut screen, file);
			let window = lines(&show(&mut screen, size, area)).join("\n");
			assert!(window.contains("│ docs/plan.md:7 "), "{window}");
			point(&mut screen, (0, 0));
			assert!(screen.turn(true), "the box goes");
			assert_eq!(lines(&show(&mut screen, size, area)), before);
			point(&mut screen, (1, 0));
			assert!(!screen.turn(true), "nothing changed");
		}
	}

	/// A click on a link opens it and one on its sign copies where it leads;
	/// neither answers with the option that they are in.
	#[test]
	fn a_link_is_opened_and_copied_by_a_click() {
		let (_folder, mut screen, _) = with_links(true);
		let click = |screen: &mut LedgerScreen, at| {
			mouse(screen, MouseEventKind::Down, at);
			mouse(screen, MouseEventKind::Up, at);
		};
		thread::sleep(SURPRISE);
		let web = place_of(&screen, "https://bank.test/a", false);
		click(&mut screen, web);
		assert_eq!(said(&mut screen), "Opened https://bank.test/a");
		screen.state.notice = None;
		click(&mut screen, web);
		assert_eq!(said(&mut screen), "", "the second of a double click");
		let sign = place_of(&screen, "https://bank.test/a", true);
		click(&mut screen, sign);
		assert_eq!(said(&mut screen), "Copied.");
		let contents = screen.state.contents().expect("a ledger");
		assert!(contents.items.iter().all(|item| item.is_outstanding()
			&& !matches!(
				&item.kind,
				ItemKind::Decision {
					answer: Some(_),
					..
				}
			)));
		screen.followed = None;
		screen.browse = |_| Err("there is no browser".to_owned());
		click(&mut screen, web);
		assert_eq!(
			said(&mut screen),
			"Not opened: there is no browser. The address is copied instead."
		);
	}

	/// What the person wrote in a thread shows its links by their words, and is
	/// there to be edited as it was written.
	#[test]
	fn a_message_has_its_links_and_is_edited_as_it_was_written() {
		let (folder, mut screen, area) = with_links(true);
		let root = screen.state.project().expect("one").to_owned();
		let words = "Is [the design](docs/plan.md:40) done?";
		let id = Ledger::open(&folder.path().join("ledger.db"))
			.expect("it opens")
			.put_question_for(&project_at(&root), (None, None), words, false)
			.expect("it is put down");
		screen.show(&id, None);
		let size = (area.width, area.height);
		let window = lines(&show(&mut screen, size, area)).join("\n");
		assert!(window.contains("Is the design⧉ done?"), "{window}");
		assert!(!window.contains("](docs"), "{window}");
		press(&mut screen, KeyCode::Char('e'));
		let window = lines(&show(&mut screen, size, area)).join("\n");
		assert!(window.contains("[the design](docs/plan.md:40)"), "{window}");
		press(&mut screen, KeyCode::Esc);
		let window = lines(&show(&mut screen, size, area)).join("\n");
		assert!(!window.contains("](docs"), "{window}");
	}

	/// A name with a space or a bracket is one name, and no word of it another
	/// file's; a ticket's own address is opened by the key too.
	#[test]
	fn a_link_opens_the_file_of_its_very_name() {
		let (folder, mut screen, area) = with_links(true);
		let root = PathBuf::from(screen.state.project().expect("one"));
		for name in ["my notes.md", "notes.md", "[slug].tsx"] {
			fs::write(root.join(name), "a\n").expect("it is written");
		}
		fs::write(root.join("own"), "").expect("it is written");
		// An editor that is not there: which file it is, is said all the same.
		let none = "[open]\neditor = \"/nowhere/editor\"\n";
		fs::write(folder.path().join("view.toml"), none).expect("written");
		for (name, shown) in [
			("my notes.md", "my notes.md not opened"),
			("[slug].tsx", "[slug].tsx not opened"),
			("gone.md", "No file of the project is named here."),
		] {
			screen.find_file(
				root.to_string_lossy().into_owned(),
				name.to_owned(),
			);
			let words = said(&mut screen);
			assert!(words.starts_with(shown), "{name}: {words}");
		}
		let project = Project {
			root: root.to_string_lossy().into_owned(),
			remote: None,
		};
		let ticket = crate::store::NewTicket {
			tracker: "jira".to_owned(),
			id: "A-1".to_owned(),
			title: "One".to_owned(),
			url: Some("https://x.test/7".to_owned()),
			status: String::new(),
			is_open: true,
		};
		Ledger::open(&folder.path().join("ledger.db"))
			.expect("it opens")
			.track_ticket(&project, None, &ticket)
			.expect("it is recorded");
		screen.show("jira A-1", None);
		show(&mut screen, (area.width, area.height), area);
		press(&mut screen, KeyCode::Char('o'));
		assert_eq!(said(&mut screen), "Opened https://x.test/7");
	}

	/// By a key one is asked which, and what is copied has no signs.
	#[test]
	fn links_are_opened_by_a_key_and_copied_without_signs() {
		let (_folder, mut screen, area) = with_links(true);
		press(&mut screen, KeyCode::Char('o'));
		assert_eq!(said(&mut screen), "");
		let size = (area.width, area.height);
		let window = lines(&show(&mut screen, size, area)).join("\n");
		assert!(window.contains("Which one?"), "{window}");
		assert!(window.contains("1 https://bank.test/a"), "{window}");
		assert!(window.contains("2 docs/plan.md:7"), "{window}");
		press(&mut screen, KeyCode::Char('1'));
		assert_eq!(said(&mut screen), "Opened https://bank.test/a");
		assert_eq!(screen.without_signs("the plan⧉, and"), "the plan, and");
	}

	/// Dragging over an option copies it and gives no answer; Ctrl-C copies
	/// what is marked, and ends the view only where nothing is.
	#[test]
	fn text_is_marked_and_copied() {
		let (_folder, mut screen) = screen(false);
		screen.clip = no_clip;
		screen.show(&an_id(&screen), None);
		let area = Rect::new(0, 0, 120, 24);
		let window = show(&mut screen, (120, 24), area);
		let (at, _) = *screen.places.options.first().expect("it has options");
		thread::sleep(SURPRISE);
		mouse(&mut screen, MouseEventKind::Down, (at.x + 4, at.y));
		mouse(&mut screen, MouseEventKind::Drag, (at.x + 6, at.y));
		let marked = show(&mut screen, (120, 24), area);
		assert_ne!(marked, window);
		assert_eq!(lines(&marked), lines(&window));
		mouse(&mut screen, MouseEventKind::Up, (at.x + 6, at.y));
		let is_answered = |screen: &LedgerScreen| {
			let all = &screen.state.contents().expect("a ledger").items;
			all.iter().any(|item| {
				matches!(
					&item.kind,
					ItemKind::Decision {
						answer: Some(_),
						..
					}
				)
			})
		};
		assert!(!is_answered(&screen));
		let said = |screen: &LedgerScreen| {
			let notice = screen.state.notice.as_ref();
			notice.map(|it| it.0.clone()).unwrap_or_default()
		};
		assert_eq!(said(&screen), "Copied.");
		assert!(screen.has_marked());
		screen.state.notice = None;
		let control_c = || {
			let key = KeyCode::Char('c');
			Event::Key(KeyEvent::new(key, KeyModifiers::CONTROL))
		};
		assert!(!matches!(screen.take(control_c()), Want::Leave));
		assert_eq!(said(&screen), "Copied.");
		assert!(!screen.has_marked());
		assert!(matches!(screen.take(control_c()), Want::Leave));
		// A click there is an answer still.
		show(&mut screen, (120, 24), area);
		mouse(&mut screen, MouseEventKind::Down, (at.x + 4, at.y));
		mouse(&mut screen, MouseEventKind::Up, (at.x + 4, at.y));
		assert!(is_answered(&screen));
	}

	/// In a field dragging only marks: what is on the clipboard may be what is
	/// to be there instead.
	#[test]
	fn text_is_marked_in_a_field() {
		let (_folder, mut screen) = screen(false);
		screen.clip = no_clip;
		screen.show(&an_id(&screen), None);
		press(&mut screen, KeyCode::Char('r'));
		screen.take(Event::Paste("one two".to_owned()));
		let area = Rect::new(0, 0, 120, 24);
		show(&mut screen, (120, 24), area);
		let laid = screen.state.seen_field();
		let from = (laid.left + 4, laid.area.y);
		mouse(&mut screen, MouseEventKind::Down, from);
		mouse(&mut screen, MouseEventKind::Drag, (from.0 + 3, from.1));
		mouse(&mut screen, MouseEventKind::Up, (from.0 + 3, from.1));
		assert_eq!(screen.state.marked_text(), Some("two"));
		assert!(screen.has_marked() && screen.state.notice.is_none());
		let window = show(&mut screen, (120, 24), area);
		let look = |x| window[(x, from.1)].modifier;
		assert!(look(from.0).contains(Modifier::REVERSED));
		assert!(!look(from.0 - 1).contains(Modifier::REVERSED));
		press(&mut screen, KeyCode::Char('x'));
		assert_eq!(screen.state.typed()[0].1, "one x");
	}
}
