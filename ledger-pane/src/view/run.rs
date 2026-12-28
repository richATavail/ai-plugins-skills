//! Running the view in a terminal: reading the ledger when it changes, doing
//! what the keys ask, and leaving the terminal as it was.

use std::{
	collections::VecDeque,
	env, fs,
	io::{self, IsTerminal, stdout},
	mem, panic,
	path::{Path, PathBuf},
	process,
	sync::{
		Arc,
		atomic::{AtomicBool, Ordering},
		mpsc::{Receiver, Sender, channel},
	},
	thread,
	time::{Duration, Instant, SystemTime},
};

use ratatui::{
	DefaultTerminal,
	buffer::Buffer,
	crossterm::{
		cursor,
		event::{
			self, DisableBracketedPaste, DisableMouseCapture,
			EnableBracketedPaste, EnableMouseCapture, Event, KeyCode, KeyEvent,
			KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
			MouseEventKind,
		},
		execute,
	},
	layout::Position,
};

use super::{
	ask::Asker,
	draw::{Places, draw},
	looks::{Looks, Mistake, as_text},
	state::{Act, Done, Held, Key, Mode, SURPRISE, State, Tab},
};
use crate::{
	chats::Chat,
	editor::{self, Places as Installed, Wishes},
	item::{Contents, Item, Outcome, Settlement, name},
	named::{self, Folders, Place},
	project::project_of,
	store::{AnswerOutcome, Ledger, LedgerError, SettleOutcome, Standing},
};

/// How long the view goes between two looks at the files.
const LOOK: Duration = Duration::from_secs(1);

/// The longest it waits for a key, so that being told to end is noticed.
const WAIT: Duration = Duration::from_millis(250);

/// The longest it waits while a tracker is asked, or is about to be.
const SOON: Duration = Duration::from_millis(50);

/// How long it waits for what is there already. Without any time at all
/// nothing is looked for.
const NOW: Duration = Duration::from_millis(1);

/// How soon the next key of a paste follows the last.
const PASTE: Duration = Duration::from_millis(15);

/// How soon the second click of a double one follows the first.
const DOUBLE: Duration = Duration::from_millis(500);

/// How long the view has to end by itself once it is told to.
const LAST: Duration = Duration::from_secs(1);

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
	project: Option<&str>,
	before: &[(String, String)],
) -> std::result::Result<Found, LedgerError> {
	let Some(mut ledger) = Ledger::open_existing(database)? else {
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
	/// These are named by the item that was selected.
	Files(Option<Key>, Vec<Place>),
	/// This is to be said of it, and whether something went wrong.
	Said(String, bool),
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

/// Does what the person asked to the ledger, and says what came of it.
fn perform(
	database: &Path,
	act: &Act,
	chats: &[Chat],
) -> Result<Done, LedgerError> {
	let Some(mut ledger) = Ledger::open_existing(database)? else {
		return Ok(Done::No(NO_LEDGER.to_owned()));
	};
	let gone = |name: &str| Done::No(format!("{name} has changed meanwhile."));
	Ok(match act {
		// Neither is for the ledger.
		Act::Quit | Act::Named(..) | Act::File(_) => Done::Yes(String::new()),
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

/// Whether something may be drawn otherwise after this. The terminal reports
/// every movement of the mouse, which none of it goes by.
const fn is_seen(event: &Event) -> bool {
	!matches!(
		event,
		Event::Mouse(MouseEvent {
			kind: MouseEventKind::Moved | MouseEventKind::Drag(_),
			..
		})
	)
}

/// Whether the person does something new with this, and does not only let go
/// of a key or a button.
fn is_begun(event: &Event) -> bool {
	match event {
		Event::Key(key) => key.kind != KeyEventKind::Release,
		Event::Mouse(mouse) => {
			is_seen(event) && !matches!(mouse.kind, MouseEventKind::Up(_))
		}
		_ => false,
	}
}

/// Whether this is a click, or either half of one, which is for what is on the screen.
const fn is_click(event: &Event) -> bool {
	matches!(
		event,
		Event::Mouse(MouseEvent {
			kind: MouseEventKind::Down(_) | MouseEventKind::Up(_),
			..
		})
	)
}

/// All that the terminal has reported by now, after what is `waiting`.
fn gather(waiting: &mut VecDeque<Event>, patience: Duration) -> io::Result<()> {
	let mut patience = patience;
	while event::poll(patience)? {
		waiting.push_back(event::read()?);
		patience = NOW;
	}
	Ok(())
}

/// Whether a key was pressed among these, and not only let go.
fn has_press(waiting: &VecDeque<Event>) -> bool {
	waiting.iter().any(
		|event| matches!(event, Event::Key(key) if key.kind != KeyEventKind::Release),
	)
}

/// Whether this is Enter pressed.
fn is_enter(event: &Event) -> bool {
	matches!(event, Event::Key(key)
		if key.code == KeyCode::Enter && key.kind != KeyEventKind::Release)
}

/// Has Enter break the line, as it does with Alt held.
const fn breaking(event: &mut Event) {
	if let Event::Key(key) = event {
		key.modifiers = KeyModifiers::ALT;
	}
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

/// The view as it runs.
struct Running {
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
}

impl Running {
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
		match read(&self.database, project, before) {
			Ok(found) => {
				self.state.take(found.held);
				self.state.standing = found.standing;
				self.state.tell_gone(&found.gone);
				self.state.trouble = None;
				self.ledger_seen = Some(now);
			}
			Err(LedgerError::Unusable(error))
				if self.state.contents().is_some() =>
			{
				let words = LedgerError::Unusable(error).to_string();
				self.state.trouble = Some(words);
				self.ledger_seen = None;
			}
			Err(error) => {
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
				one.id == now.id && one.carries == now.carries
			});
		// One may record its first item later.
		if is_same && known.iter().all(|it| it.session.is_some()) {
			return false;
		}
		if let Some(project) = project
			&& let Ok(Some(ledger)) = Ledger::open_existing(&self.database)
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
				Came::Files(of, places) if of == self.state.selected_key() => {
					self.open_one(places);
				}
				Came::Files(..) => {}
			}
		}
		has_any
	}

	/// Opens the one file there is, or asks which.
	fn open_one(&mut self, mut places: Vec<Place>) {
		match places.len() {
			0 => {
				let words = "No file of the project is named here.";
				self.state.notice = Some((words.to_owned(), true));
			}
			1 => self.open_file(places.remove(0)),
			_ => self.state.choose_file(places),
		}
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

	/// Looks beside the view for the files that these texts name.
	fn find_named(&mut self, root: String, texts: Vec<String>) {
		let words = "Looking for the file …".to_owned();
		self.state.notice = Some((words, false));
		let (tell, of) = (self.tell.clone(), self.state.selected_key());
		thread::spawn(move || {
			let folders = Folders::of(Path::new(&root), &[]);
			let _ = tell.send(Came::Files(of, named::places(&texts, &folders)));
		});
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
		self.open_one(places);
		true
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
			Act::File(place) => {
				self.open_file(place.clone());
				return true;
			}
			_ => {}
		}
		let begun = Instant::now();
		let done = perform(&self.database, act, &self.state.chats)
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

	/// Takes what the mouse did, on what is under it, and returns what is to be
	/// done with the ledger.
	fn mouse(&mut self, event: MouseEvent) -> Option<Act> {
		let at = Position::new(event.column, event.row);
		let is_detail = self.places.detail.is_some_and(|one| one.contains(at));
		match event.kind {
			MouseEventKind::ScrollUp => self.state.wheel(false, is_detail),
			MouseEventKind::ScrollDown => self.state.wheel(true, is_detail),
			MouseEventKind::Down(MouseButton::Left) => self.press(at),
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
	/// key of the line of keys pressed, only when it is let go there.
	fn press(&mut self, at: Position) {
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
		if self.option_at(at).is_none() && self.click_file(at) {
			return;
		}
		let mut trail = self.places.trail.iter();
		let mut tabs = self.places.tabs.iter();
		if let Some(option) = self.option_at(at) {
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
			let line = usize::from(at.y - self.places.list.y);
			if let Some(Some(row)) = self.places.rows.get(line) {
				self.state.click(*row);
			}
		}
	}

	/// Takes the button let go here, and answers with the option it was pressed
	/// on: not when it was dragged, as over text to select it, nor when the
	/// options have moved since.
	fn release(&mut self, at: Position) -> Option<Act> {
		if let Some(key) = self.pressed_key.take() {
			return self.release_key(at, &key);
		}
		let (when, from, option) = self.pressed.take()?;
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

	/// Takes one thing the terminal reports. Returns whether to go on.
	fn take(&mut self, event: Event) -> bool {
		let project = self.state.project().map(str::to_owned);
		if is_begun(&event) {
			self.state.is_refused = false;
		}
		let act = match event {
			// Windows reports a key's release as well.
			Event::Key(key) if key.kind != KeyEventKind::Release => {
				self.state.key(key)
			}
			Event::Mouse(event) => self.mouse(event),
			Event::Paste(text) => {
				self.state.paste(&text);
				None
			}
			_ => None,
		};
		if act.is_some_and(|act| !self.act(&act)) {
			return false;
		}
		if self.state.project() != project.as_deref() {
			self.ledger_seen = None;
			self.look_at_ledger();
		}
		true
	}

	/// Shows the view until the person quits or `is_ended` says to.
	fn go(
		&mut self,
		terminal: &mut DefaultTerminal,
		is_ended: &AtomicBool,
	) -> io::Result<()> {
		let mut looked = Instant::now();
		let mut is_new = true;
		let mut waiting = VecDeque::new();
		while !is_ended.load(Ordering::Relaxed) {
			let told = self.asker.look(self.state.ticket_shown());
			if self.state.told != told {
				self.state.told = told;
				is_new = true;
			}
			is_new |= self.hear();
			if is_new {
				let mut places = Places::default();
				let done = terminal.draw(|frame| {
					places =
						draw(frame, &self.state, &self.looks, &self.mistakes);
				})?;
				self.screen.clone_from(done.buffer);
				let is_other = self.state.saw(places.seen);
				if (&places.options, &places.asked)
					!= (&self.places.options, &self.places.asked)
				{
					self.still = Instant::now();
				}
				if places.keys != self.places.keys {
					self.keys_still = Instant::now();
				}
				self.places = places;
				is_new = is_other;
			}
			let wait = if self.asker.is_waiting() { SOON } else { WAIT };
			let until =
				LOOK.saturating_sub(looked.elapsed()).min(wait).max(NOW);
			if waiting.is_empty() {
				gather(&mut waiting, until)?;
			}
			// All there is by now, before drawing: a held key and the wheel
			// come faster than a slow terminal draws. But what an act came to is
			// drawn before the next key can take it away.
			while let Some(mut event) = waiting.pop_front() {
				// Places are known only for what is drawn.
				if is_new && is_click(&event) {
					waiting.push_front(event);
					break;
				}
				is_new |= is_seen(&event);
				// On Windows a paste comes as keys, and its first line must not
				// be sent by itself.
				if cfg!(windows) && self.state.is_writing() && is_enter(&event)
				{
					if !has_press(&waiting) {
						gather(&mut waiting, PASTE)?;
					}
					if has_press(&waiting) {
						breaking(&mut event);
					}
				}
				let told = self.state.notice.clone();
				if !self.take(event) {
					return Ok(());
				}
				if self.state.notice != told {
					break;
				}
			}
			if looked.elapsed() >= LOOK {
				looked = Instant::now();
				is_new |= self.look_at_ledger();
				is_new |= self.look_at_settings();
				is_new |= self.look_at_chats();
				self.leave_out(looked);
			}
		}
		Ok(())
	}
}

/// Turns off what Ratatui does not know was turned on, and shows the cursor,
/// which it does only when it ends in the ordinary way. It fails only where
/// there is no terminal left to put right.
fn put_back() {
	let _ = execute!(
		stdout(),
		DisableMouseCapture,
		DisableBracketedPaste,
		cursor::Show
	);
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

/// What the view opens at.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Opening {
	/// An item, by its name in the ledger.
	pub item: Option<String>,
	/// The tab.
	pub tab: Tab,
	/// The name of a topic of the project.
	pub topic: Option<String>,
}

/// Shows the ledger in this terminal until the person quits. It opens at the
/// project of the folder it is started in when the ledger has that one, and
/// else at them all. It never makes a ledger.
///
/// # Errors
/// When this is no terminal, or the terminal fails; it is put back as it was
/// all the same.
pub fn run(
	database: PathBuf,
	settings_at: PathBuf,
	Opening { item, tab, topic }: Opening,
	is_from_foreman: bool,
) -> io::Result<()> {
	if !io::stdin().is_terminal() || !stdout().is_terminal() {
		return Err(io::Error::other("the view needs a terminal"));
	}
	let here = env::current_dir().ok();
	let here = here.as_deref().and_then(Path::to_str);
	let here = here.and_then(|folder| project_of(folder).ok());
	let is_known = |root: &String| {
		matches!(read(&database, None, &[]).map(|found| found.held),
			Ok(Held::Ledger(projects, _))
			if projects.iter().any(|one| one.root == *root))
	};
	let project = here.map(|project| project.root).filter(is_known);
	let is_ended = Arc::new(AtomicBool::new(false));
	let (tell, came) = channel();
	let mut running = Running {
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
	};
	running.state.is_from_foreman = is_from_foreman;
	running.look_at_ledger();
	running.look_at_settings();
	running.look_at_chats();
	running.state.pick(tab);
	match (item, topic) {
		(Some(id), topic) => running.state.show(&id, topic.as_deref()),
		(None, Some(topic)) => running.state.show_topic(&topic),
		(None, None) => {}
	}

	let ends = Arc::clone(&is_ended);
	// Being told to stop from outside ends it as `q` does. But the ledger may
	// be waited for just then, or a key that never comes, as its terminal was
	// closed. Where this cannot be arranged the view still works.
	let _ = ctrlc::set_handler(move || {
		ends.store(true, Ordering::Relaxed);
		thread::sleep(LAST);
		put_back();
		let _ = ratatui::try_restore();
		process::exit(1);
	});
	// Ratatui puts its own hook before this one.
	let hook = panic::take_hook();
	panic::set_hook(Box::new(move |info| {
		put_back();
		hook(info);
	}));
	let mut terminal = ratatui::try_init()?;
	let shown = execute!(stdout(), EnableMouseCapture, EnableBracketedPaste)
		.and_then(|()| running.go(&mut terminal, &is_ended));
	put_back();
	let restored = ratatui::try_restore();
	// All it would do now is to show the cursor again. Where the terminal was
	// closed it cannot, and to say so there would bring the program down.
	mem::forget(terminal);
	shown.and(restored)
}
