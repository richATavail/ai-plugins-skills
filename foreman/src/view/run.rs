//! The view in a terminal: its loop, and doing what a key asks for.

use std::{
	fs,
	io::{self, IsTerminal, stdout},
	mem,
	path::{Path, PathBuf},
	process::{self, Command, ExitStatus},
	sync::{
		Arc,
		atomic::{AtomicBool, Ordering},
		mpsc::{Receiver, Sender, TryRecvError, channel},
	},
	thread,
	time::{Duration, Instant, SystemTime},
};

use ratatui::{
	DefaultTerminal, Frame, Terminal,
	backend::CrosstermBackend,
	buffer::{Buffer, Cell},
	crossterm::{
		cursor,
		event::{
			DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste,
			EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers,
			MouseButton, MouseEvent, MouseEventKind,
		},
		execute,
		style::Print,
		terminal::{Clear, ClearType, EnterAlternateScreen, enable_raw_mode},
	},
	layout::Rect,
	widgets::Paragraph,
};
use tool_screen::{
	NOW, Waiting, Want, clip, is_seen,
	select::{Marked, Marking},
};

use super::{
	changing,
	control::{Act, Control, Over, Screen},
	found::{self, Found, Told, Wanted},
	giving::Giving,
	looks::{Layout, Looks, as_text, has_color},
	paint, painting,
	screens::{Room, SMALLEST, folders, sheet, texts},
	shown::Pick,
	tabs::{self, Asks, At, Tabs, To},
};
use crate::{
	approval, ask,
	cleanup::{self, Age, Part},
	editor::{self, Places, Wishes},
	export, fault, flag, flow, follow, link, listing,
	named::{self, Folders, Place},
	notes,
	piece::{self, Subject, Which},
	plan::{self, Look, PlanId},
	project::{self, name as project_name},
	release::{self, List},
	session,
	settings::{Program, Settings},
	sharing,
	store::Store,
	text::{Moment, counted, line},
	trouble::{Result, Trouble, refused},
	worker::own,
	worktrees::removal::{self, Removal, What},
};

/// How long is waited for a key before looking whether anything is new.
const WAIT: Duration = Duration::from_millis(100);

/// How often the settings are looked at.
const SETTINGS: Duration = Duration::from_secs(1);

/// How much of a log's end is shown, in bytes and in lines.
const LOG: (u64, usize) = (512 * 1024, 2000);

/// The person's settings; empty where they have none.
fn settings(path: &Path) -> io::Result<String> {
	match fs::read(path) {
		Ok(bytes) => as_text(bytes)
			.ok_or_else(|| io::Error::other("it is neither UTF-8 nor UTF-16")),
		Err(error) if error.kind() == io::ErrorKind::NotFound => {
			Ok(String::new())
		}
		Err(error) => Err(error),
	}
}

/// The settings in force, complete, for the person to start a file from, and
/// what in their file was not understood.
///
/// # Errors
/// When there is a file and it cannot be read.
pub fn looks_in_force(home: &Path) -> io::Result<(String, Vec<String>)> {
	let (looks, mistakes) =
		Looks::read(&settings(&settings_at(home))?, has_color());
	let mistakes = mistakes.iter().map(ToString::to_string).collect();
	Ok((looks.to_toml(), mistakes))
}

/// Where the settings of the view are.
fn settings_at(home: &Path) -> PathBuf {
	home.join(".claude/foreman/view.toml")
}

/// What is said while a worktree is looked at once more, before the question.
const WEIGHING: &str = "Looking at it once more …";

/// Where the person was when they asked for something that takes a while: once
/// they have gone on, what comes of it is no more what they look at.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Asked {
	/// The project.
	project: String,
	/// The screen.
	screen: Screen,
	/// The row that was selected.
	selected: Option<paint::Key>,
}

/// What came of something that takes a while, and is done beside the view.
enum Came {
	/// These files are named where the person was.
	Files(Asked, Vec<Place>),
	/// This is to be said of it, and whether it is bad.
	Said(String, bool),
	/// This can go of a worktree, or why it cannot.
	Weighed(Asked, Result<Removal>),
	/// It was deleted, or why not.
	Deleted(Result<String>),
	/// The text of a bead.
	Bead {
		/// Where it was asked for.
		from: Asked,
		/// Its ID and title.
		title: String,
		/// Its text.
		text: String,
	},
}

/// The word at a place of the screen: what stands there between spaces and the
/// lines of boxes.
fn word_at(screen: &Buffer, (x, y): (u16, u16)) -> String {
	let is_in = |x: &u16| {
		let symbol = screen.cell((*x, y)).map_or(" ", |cell| cell.symbol());
		!symbol.trim().is_empty() && symbol != "│"
	};
	if !is_in(&x) {
		return String::new();
	}
	let from = (0..x).rev().take_while(is_in).last().unwrap_or(x);
	let word = (from..screen.area.right()).take_while(is_in);
	word.filter_map(|x| Some(screen.cell((x, y))?.symbol()))
		.collect()
}

/// What comes after an event was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
	/// The next event.
	Go,
	/// Drawing first, so that the next is for what the person sees.
	Draw,
	/// The end of the view.
	End,
}

/// The view while it runs.
struct Running {
	/// The person's own folder.
	home: PathBuf,
	/// The record's file.
	record: PathBuf,
	/// Where the person is.
	control: Control,
	/// What is looked at.
	wanted: Wanted,
	/// The row of the plan, by its name, that a question led to and whose plan is
	/// still looked up.
	to_row: Option<String>,
	/// What there is to show, once it is known.
	found: Option<Found>,
	/// What to look at goes here.
	ask: Sender<Wanted>,
	/// And what was found comes here.
	told: Receiver<Told>,
	/// What takes a while tells here what came of it.
	tell: Sender<Came>,
	/// And that is heard here.
	came: Receiver<Came>,
	/// What this program's own tab shows.
	screen: Buffer,
	/// The tools' screens, and which tab is shown.
	tabs: Tabs,
	/// Whether the mouse's button was last pressed on the line of tabs.
	is_on_line: bool,
	/// Where the button was pressed on what a click opens, and what was selected
	/// then: it may be the start of marking its text.
	opening: Option<((u16, u16), Option<paint::Key>)>,
	/// The text that is marked, but for what is in a field.
	marking: Marking,
	/// Whether the button is down on the text of a field.
	is_in_field: bool,
	/// Whether another program has the terminal.
	is_away: Arc<AtomicBool>,
	/// Whether one had it since the last event.
	has_lent: bool,
	/// The looks.
	looks: Looks,
	/// What is wrong in their settings.
	mistakes: Vec<String>,
	/// When the settings were last written, as last seen.
	settings_seen: Option<Option<SystemTime>>,
}

/// Turns off what Ratatui does not know was turned on.
fn put_back() {
	let _ = execute!(
		stdout(),
		DisableMouseCapture,
		DisableBracketedPaste,
		cursor::Show
	);
}

/// The plan of this number, to change it: one that was closed stays as it is.
fn open_plan(
	write: &rusqlite::Connection,
	project: &str,
	id: PlanId,
) -> Result<plan::Plan> {
	let is_open = plan::all_open(write)?
		.iter()
		.any(|it| it.project == project && it.id == id);
	let plan = plan::load(write, project, id)?;
	plan.filter(|_| is_open)
		.map_or_else(|| refused(format!("{id} is closed")), Ok)
}

/// Takes the terminal over. A panic of this thread gives it back from now on,
/// unless it is caught.
fn take_over() -> io::Result<DefaultTerminal> {
	let terminal = ratatui::try_init()?;
	// After Ratatui put its own hook before all others.
	fault::watch_terminal();
	execute!(stdout(), EnableMouseCapture, EnableBracketedPaste)?;
	Ok(terminal)
}

/// How another program went that had the terminal, in words where it went wrong.
fn went(ran: io::Result<ExitStatus>) -> std::result::Result<(), String> {
	match ran {
		Ok(status) if status.success() => Ok(()),
		// What it said went with the screen it said it on.
		Ok(status) => Err(format!(
			"ended with an error ({status}). Start it by itself to see what it \
			 says."
		)),
		Err(error) => Err(format!("could not be started: {error}.")),
	}
}

/// Turns off what a program that was killed may have left on, and that neither
/// crossterm nor Ratatui knows of: reports of the window's focus, other codes for
/// the arrows and the keypad, and both ways to tell more of a key.
const LEFT_ON: &str = "\x1b[?1004l\x1b[?1l\x1b>\x1b[>4;0m\x1b[<9u";

/// The mode the terminal is in, as the person's shell set it. What is found once
/// a program ended is not to be taken for it: that may have been killed.
#[cfg(unix)]
struct Mode(Option<rustix::termios::Termios>);

#[cfg(unix)]
impl Mode {
	/// The one of now, where this is a terminal.
	fn now() -> Self {
		Self(rustix::termios::tcgetattr(io::stdin()).ok())
	}

	/// Sets it again.
	fn set(&self) {
		use rustix::termios::{OptionalActions, tcsetattr};
		if let Some(mode) = &self.0 {
			// Where that fails the terminal is gone, which the next key tells.
			let _ = tcsetattr(io::stdin(), OptionalActions::Now, mode);
		}
	}
}

/// The mode the terminal is in. Windows' console has no more of it than what
/// crossterm sets by itself.
#[cfg(windows)]
struct Mode;

#[cfg(windows)]
impl Mode {
	/// The one of now.
	const fn now() -> Self {
		Self
	}

	/// Sets it again.
	const fn set(&self) {}
}

/// Leaves the terminal to another program until that ends, and takes it again.
/// Gives how that went.
fn lend(
	terminal: &mut DefaultTerminal,
	command: &mut Command,
	is_away: &AtomicBool,
) -> io::Result<io::Result<ExitStatus>> {
	is_away.store(true, Ordering::Relaxed);
	put_back();
	ratatui::try_restore()?;
	let mode = Mode::now();
	let ran = command.status();
	mode.set();
	enable_raw_mode()?;
	execute!(
		stdout(),
		Print(LEFT_ON),
		EnterAlternateScreen,
		Clear(ClearType::All),
		EnableMouseCapture,
		EnableBracketedPaste
	)?;
	// Anew, as nothing of what it drew is there. To clear this one would ask the
	// terminal where the cursor is, which not every one answers.
	let new = Terminal::new(CrosstermBackend::new(stdout()))?;
	// The old one is not let go in the ordinary way, as at the view's end.
	mem::forget(mem::replace(terminal, new));
	is_away.store(false, Ordering::Relaxed);
	Ok(ran)
}

impl Running {
	/// Takes what was found. Says whether there was anything.
	fn hear(&mut self) -> io::Result<bool> {
		let mut has_any = false;
		loop {
			match found::next_of(&self.told, &self.wanted) {
				Ok(found) => match found {
					Ok(found) => {
						let tools =
							tabs::tools(&self.home, &found.state.settings);
						self.tabs.hear(&found.state, tools);
						self.tabs.has_others(&found.state.settings.screens);
						self.found = Some(found);
						self.come_to_row();
						has_any = true;
					}
					Err(why) => {
						self.control.say(why, true);
						has_any = true;
					}
				},
				Err(TryRecvError::Empty) => return Ok(has_any),
				Err(TryRecvError::Disconnected) => {
					let why = fault::elsewhere();
					let why =
						why.map_or_else(String::new, |it| format!(": {it}"));
					return Err(io::Error::other(format!(
						"looking at the work ended by an error{why}"
					)));
				}
			}
		}
	}

	/// Takes what came of what was done beside the view. Says whether there was
	/// anything.
	fn hear_of(&mut self) -> bool {
		let mut has_any = false;
		let here = self.here();
		while let Ok(came) = self.came.try_recv() {
			has_any = true;
			match came {
				Came::Said(words, is_bad) => self.control.say(words, is_bad),
				// The person may have gone on meanwhile.
				Came::Files(from, places) if from == here => {
					self.open_one(places);
				}
				Came::Bead { from, title, text }
					if from == here && self.control.over.is_none() =>
				{
					self.control.notice = None;
					self.control.go(Screen::Text {
						what: "Bead",
						title,
						text,
					});
				}
				Came::Weighed(from, weighed)
					if from == here && self.control.over.is_none() =>
				{
					self.control.notice = None;
					match weighed {
						Ok(it) => {
							let question = it.question();
							let act = Act::Delete(Box::new(it));
							self.control.ask(question, act);
						}
						Err(why) => self.control.say(why.to_string(), true),
					}
				}
				Came::Deleted(done) => {
					self.control.deleting = None;
					self.control.look_at_trees_again();
					match done {
						Ok(said) => self.control.say(said, false),
						Err(why) => self.control.say(why.to_string(), true),
					}
				}
				Came::Weighed(..) => self.control.unsay(WEIGHING),
				Came::Files(..) | Came::Bead { .. } => {}
			}
		}
		has_any
	}

	/// Where the person is now.
	fn here(&self) -> Asked {
		Asked {
			project: self.wanted.project.clone(),
			screen: self.control.screen.clone(),
			selected: self.control.selected.clone(),
		}
	}

	/// Opens the one file there is, or asks which.
	fn open_one(&mut self, mut places: Vec<Place>) {
		match places.len() {
			0 => self
				.control
				.say("No file of the project is named here.", true),
			1 => self.open_file(places.remove(0)),
			_ => {
				self.control.notice = None;
				self.control.choose(places);
			}
		}
	}

	/// Opens a file in the person's editor, beside the view.
	fn open_file(&mut self, place: Place) {
		let wishes = self
			.found
			.as_ref()
			.map_or_else(Wishes::default, |it| it.state.settings.open.clone());
		let home = self.home.clone();
		let tell = self.tell.clone();
		self.control
			.say(format!("Opening {} …", place.shown()), false);
		thread::spawn(move || {
			let places = Places::here(Some(home));
			let at = (place.file.as_path(), place.line);
			let came = match editor::open(&place.folder, at, &wishes, &places) {
				Ok(name) => Came::Said(
					format!("{} is open in {name}", place.shown()),
					false,
				),
				Err(why) => Came::Said(
					format!("{} not opened: {why}", place.shown()),
					true,
				),
			};
			let _ = tell.send(came);
		});
	}

	/// The folders whose files are likely meant where the person is.
	fn folders(&self) -> Vec<PathBuf> {
		let found = self.found.as_ref();
		found.map_or_else(Vec::new, |it| folders(&self.control, it))
	}

	/// The texts in which files may be named: see [`texts`].
	fn texts(&self) -> (Vec<String>, Vec<String>) {
		let room = Room {
			wide: self.screen.area.width,
			high: self.screen.area.height,
			is_stacked: self.control.stands_stacked,
			has_tabs: !self.tabs.is_alone(),
		};
		let sheet = sheet(&self.control, self.found.as_ref(), room, &[]);
		texts(&self.control, self.found.as_ref(), &sheet)
	}

	/// Copies a text, and says so.
	fn clip(&mut self, text: &str) {
		self.control.say(clip::said(clip::copy(text)), false);
	}

	/// The texts of what is shown, by which lines broken to fit are whole again
	/// when they are copied.
	fn whole_texts(&self) -> Vec<String> {
		let (mut texts, all) = self.texts();
		texts.extend(all);
		texts.iter().map(|text| crate::text::plain(text)).collect()
	}

	/// Takes what the mouse did where it marks text. Returns whether that was
	/// all it did.
	fn mark(&mut self, event: MouseEvent) -> bool {
		let at = (event.column, event.row);
		match event.kind {
			MouseEventKind::Down(MouseButton::Left) => {
				self.is_in_field = self.control.click_field(at);
				if self.is_in_field {
					self.marking.clear();
					return true;
				}
			}
			MouseEventKind::Drag(MouseButton::Left) if self.is_in_field => {
				self.control.drag_field(at);
				return true;
			}
			MouseEventKind::Up(MouseButton::Left) if self.is_in_field => {
				self.is_in_field = false;
				return true;
			}
			_ => {}
		}
		let has_words = self.control.has_words(at);
		let mut marking = mem::take(&mut self.marking);
		let done = marking.mouse(event, has_words, || self.whole_texts());
		self.marking = marking;
		if done == Marked::Nothing {
			return false;
		}
		self.opening = None;
		if let Marked::Copy(text) = &done {
			self.clip(text);
		}
		true
	}

	/// Looks beside the view for the files that are named where the person is.
	fn find_named(&mut self) {
		let (own, all) = self.texts();
		let (about, from) = (self.folders(), self.here());
		let root = PathBuf::from(&self.wanted.project);
		let tell = self.tell.clone();
		self.control.say("Looking for the file …", false);
		thread::spawn(move || {
			let folders = Folders::of(&root, &about);
			let mut places = named::places(&own, &folders);
			if places.is_empty() {
				places = named::places(&all, &folders);
			}
			let _ = tell.send(Came::Files(from, places));
		});
	}

	/// Opens the file whose name was clicked on, if it is one. Says whether it
	/// was.
	fn click_file(&mut self, at: (u16, u16)) -> bool {
		if !self.control.opens_by_click(at) {
			return false;
		}
		let word = word_at(&self.screen, at);
		// Asked at once, for the click is else one on the row; so only for what
		// may be a path.
		if !named::may_be_one(&word) {
			return false;
		}
		let (mut texts, all) = self.texts();
		texts.extend(all);
		let root = Path::new(&self.wanted.project);
		let folders = Folders::of(root, &self.folders());
		let places = named::meant(&word, &texts, &folders);
		if places.is_empty() {
			return false;
		}
		self.open_one(places);
		true
	}

	/// Has the text of a bead read, beside the view.
	fn read_bead(&mut self, id: String) {
		let root = PathBuf::from(&self.wanted.project);
		let (tell, from) = (self.tell.clone(), self.here());
		self.control.say(format!("Reading {id} …"), false);
		thread::spawn(move || {
			let came = match link::tickets::text(&root, &id) {
				Ok((title, text)) => Came::Bead {
					from,
					title: format!("{id} {}", crate::text::line(&title)),
					text,
				},
				Err(why) => Came::Said(format!("{id} not read: {why}"), true),
			};
			let _ = tell.send(came);
		});
	}

	/// Looks over the change of a setting that the person gave, and asks
	/// whether it is to be made, or says there why it cannot.
	fn look_over(&mut self) {
		let Some(Over::Change(it)) = &mut self.control.over else {
			return;
		};
		let root = Path::new(&self.wanted.project);
		let places = (&*self.home, root);
		let weighed =
			listing::weigh(places, it.tool, &it.path, it.origin(), it.typed());
		match weighed {
			Ok(change) => {
				let changes = vec![change];
				let question = changing::question(&changes, &self.home, root);
				self.control.ask(question, Act::Change(changes));
			}
			Err(why) => it.wrong = Some(why),
		}
	}

	/// The same of the looks that the person picked.
	fn look_over_looks(&mut self) {
		let Some(Over::Paint(it)) = &mut self.control.over else {
			return;
		};
		match it.changes() {
			Ok(changes) => {
				let root = Path::new(&self.wanted.project);
				let question = changing::question(&changes, &self.home, root);
				self.control.ask(question, Act::Change(changes));
			}
			Err(why) => it.wrong = Some(why),
		}
	}

	/// The same of all that the person ticked to give it to the project.
	fn look_over_all(&mut self) {
		let ticked = self.control.giving.as_ref().map(Giving::ticked);
		let ticked = ticked.unwrap_or_default();
		if ticked.is_empty() {
			self.control.say("Tick what is to go, with Space.", true);
			return;
		}
		let root = Path::new(&self.wanted.project);
		match sharing::give(&self.home, root, &ticked) {
			Ok(changes) => {
				let question = changing::question(&changes, &self.home, root);
				self.control.ask(question, Act::Change(changes));
			}
			Err(why) => self.control.say(why, true),
		}
	}

	/// Looks beside the view whether this can go of a worktree, to ask the
	/// person.
	fn weigh(&mut self, folder: String, what: What) {
		if self.control.deleting.is_some() {
			self.control.say("One is being deleted: wait for it.", true);
			return;
		}
		let (home, record) = (self.home.clone(), self.record.clone());
		let project = self.wanted.project.clone();
		let (tell, from) = (self.tell.clone(), self.here());
		self.control.say(WEIGHING, false);
		thread::spawn(move || {
			let weighed = Store::open(&record).and_then(|store| {
				let of = (&*folder, what);
				removal::prepare(store.read(), &home, &project, of)
			});
			let _ = tell.send(Came::Weighed(from, weighed));
		});
	}

	/// Deletes beside the view what the person said yes to: that can take
	/// minutes.
	fn delete(&mut self, removal: Removal) {
		self.control.deleting = Some(removal.folder.clone());
		self.control.say("Deleting …", false);
		let (home, record) = (self.home.clone(), self.record.clone());
		let tell = self.tell.clone();
		thread::spawn(move || {
			let _ = tell.send(Came::Deleted(removal.run(&home, &record)));
		});
	}

	/// Reads the settings again if they changed. Says whether they did.
	fn look_at_settings(&mut self) -> bool {
		let path = settings_at(&self.home);
		let now = fs::metadata(&path).and_then(|it| it.modified()).ok();
		if self.settings_seen == Some(now) {
			return false;
		}
		self.settings_seen = Some(now);
		match settings(&path) {
			Ok(source) => {
				let (looks, mistakes) = Looks::read(&source, has_color());
				self.looks = looks;
				self.mistakes =
					mistakes.iter().map(ToString::to_string).collect();
			}
			Err(error) => {
				self.mistakes = vec![format!("view.toml: {error}")];
			}
		}
		true
	}

	/// The looks in force, or those that the person tries.
	fn looks_now(&self) -> Looks {
		let own = settings_at(&self.home);
		let trying = painting::trying(&self.control).into_iter();
		let mut its = trying.filter(|(file, _)| *file == own);
		its.next().map_or_else(
			|| self.looks.clone(),
			|(_, text)| Looks::read(&text, has_color()).0,
		)
	}

	/// How the room of a window is used, laid out like this.
	fn room(&self, (wide, high): (u16, u16), layout: Layout) -> Room {
		let said = self.control.is_stacked.or(match layout {
			Layout::Auto => None,
			Layout::Side => Some(false),
			Layout::Stacked => Some(true),
		});
		Room {
			has_tabs: !self.tabs.is_alone(),
			..Room::of(wide, high, said)
		}
	}

	/// Draws the window. Says whether it is to be drawn once more at once.
	fn draw(&mut self, terminal: &mut DefaultTerminal) -> io::Result<bool> {
		let mut is_new = false;
		terminal.draw(|frame| {
			let mut area = frame.area();
			if area.width < SMALLEST.0 || area.height < SMALLEST.1 {
				let words = "This window is too small.";
				frame.render_widget(Paragraph::new(words), area);
				return;
			}
			if !self.tabs.is_alone() {
				let looks = self.looks_now();
				self.tabs.draw_line(frame, &looks);
				(area.y, area.height) = (area.y + 1, area.height - 1);
			}
			if self.tabs.at() == At::Foreman {
				self.draw_own(frame, area);
			} else {
				is_new = self.tabs.draw(frame, area, &self.looks);
			}
		})?;
		Ok(is_new)
	}

	/// Draws this program's own screen into a part of the window.
	fn draw_own(&mut self, frame: &mut Frame<'_>, area: Rect) {
		let looks = self.looks_now();
		let room = self.room((area.width, area.height), looks.layout);
		self.control.stands_stacked = room.is_stacked;
		// Twice at the most: what is selected first is known once it is drawn.
		for _ in 0..2 {
			let sheet =
				sheet(&self.control, self.found.as_ref(), room, &self.mistakes);
			// As if there were nothing above it. The mouse's rows are told to it
			// likewise.
			let own = Rect::new(0, 0, area.width, area.height);
			self.screen = Buffer::empty(own);
			let drawn = paint::draw(
				&sheet,
				&looks,
				self.control.selected.as_ref(),
				self.control.drawn.scroll,
				&mut self.screen,
			);
			let cursor = drawn.cursor;
			if self.control.saw(drawn) {
				continue;
			}
			if let Some(at) = cursor {
				frame.set_cursor_position((area.x + at.x, area.y + at.y));
			}
			break;
		}
		let parts = self.control.drawn.parts.clone();
		self.marking.draw(&mut self.screen, parts);
		self.control.show_marked(&mut self.screen);
		for (row, from) in area.rows().zip(own_rows(&self.screen)) {
			for (at, cell) in row.columns().zip(from) {
				frame.buffer_mut()[(at.x, at.y)].clone_from(cell);
			}
		}
	}

	/// Has it looked at what is shown now.
	fn want(&mut self) {
		let _ = self.ask.send(self.wanted.clone());
	}

	/// Has looked at what the screen is about, where that is another now.
	fn want_what_is_shown(&mut self) {
		let wanted = Wanted {
			project: self.wanted.project.clone(),
			piece: self.control.piece(),
			chat: self.control.chat(),
			plan: self.control.plan,
			lists_plans: self.control.screen == Screen::Plans,
			cleans: (self.control.screen == Screen::Cleanup)
				.then_some(self.control.picked.age),
			weighs: matches!(
				self.control.screen,
				Screen::Load | Screen::Programs(_)
			),
			spends: (self.control.screen == Screen::Spending)
				.then_some(self.control.months_back),
			helps: self.control.screen == Screen::Help,
			trees: matches!(
				self.control.screen,
				Screen::Worktrees | Screen::Worktree(_)
			)
			.then_some(self.control.round),
			sets: self.control.screen == Screen::Settings,
			paints: self.control.screen == Screen::Looks,
		};
		if wanted != self.wanted {
			self.wanted = wanted;
			self.want();
		}
	}

	/// Goes on to the row of the plan that a question led to, once its plan is
	/// there.
	fn come_to_row(&mut self) {
		if self.control.screen != Screen::Plan {
			self.to_row = None;
		}
		let shown = self.found.as_ref().and_then(|it| it.plan.as_ref());
		let is_it = |look: &&Look| Some(look.plan.id) == self.control.plan;
		let Some(look) = shown.filter(is_it) else {
			return;
		};
		let Some(name) = self.to_row.take() else {
			return;
		};
		let mut rows = look.plan.rows.iter();
		if let Some(row) = rows.find(|row| look.plan.named(row) == name) {
			self.control.go(Screen::PlanRow(row.number));
		} else {
			let words = format!("The plan has no row {} any more", line(&name));
			self.control.say(words, true);
		}
	}

	/// Changes something in the record, and gives what to say of it.
	fn change(
		&self,
		act: impl FnOnce(&rusqlite::Connection, &str, Moment) -> Result<String>,
	) -> Result<String> {
		let mut store = Store::open(&self.record)?;
		let write = store.write()?;
		let said = act(&write, &self.wanted.project, Moment::now())?;
		write.commit()?;
		Ok(said)
	}

	/// Saves a copy of the project in the person's own folder.
	fn copy(&mut self, has_logs: bool) -> Result<String> {
		let mut store = Store::open(&self.record)?;
		let (project, now) = (&self.wanted.project, Moment::now());
		let file = export::usual_file(&self.home, project, now);
		let to = (&*file, has_logs);
		let done = export::export(&mut store, &self.home, project, to, now)?;
		let said = format!(
			"Saved as {}{}, {}. It may hold a key: keep it out of git",
			file.display(),
			if has_logs {
				""
			} else {
				" without the jobs' output"
			},
			cleanup::size(done.bytes)
		);
		self.control.picked.copy = Some(file);
		self.control.picked.has_logs = has_logs;
		Ok(said)
	}

	/// Deletes what the person picked and said yes to.
	fn clean(&mut self, parts: &[Part], age: Age) -> Result<String> {
		let mut store = Store::open(&self.record)?;
		let (project, now) = (&self.wanted.project, Moment::now());
		let what = (parts, age);
		let (sum, is_smaller) =
			cleanup::clean(&mut store, &self.home, project, what, now)?;
		self.control.picked.copy = None;
		let left = if is_smaller {
			""
		} else {
			". The record's file gets smaller at the next cleanup, as another \
			 program was using it"
		};
		Ok(format!("{} deleted{left}", cleanup::size(sum.bytes)))
	}

	/// Runs the ledger's own program in this terminal until it is over: at an
	/// item, where one is named.
	fn open_ledger(
		&mut self,
		item: Option<&str>,
		terminal: &mut DefaultTerminal,
	) -> io::Result<()> {
		let mut command =
			Command::new(link::program(&self.home, "ledger-pane"));
		command.arg("view");
		let found = self.found.as_ref();
		if let Some(id) = item {
			if found.is_some_and(|it| it.state.counts.is_some()) {
				let tab = self.control.tab.name().to_lowercase();
				command.args(["--item", id, "--tab", &tab]);
			} else {
				// One from before it had tabs.
				command.args(["--decision", id]);
			}
			if let Some(topic) = self.topic(id) {
				command.args(["--topic", &topic]);
			}
		}
		command
			.arg("--from-foreman")
			.current_dir(&self.wanted.project);
		self.has_lent = true;
		let why = match lend(terminal, &mut command, &self.is_away)? {
			Ok(status) if status.success() => None,
			Ok(_) => Some(
				"The ledger could not be shown there. Bring its plugin up to \
				 date, and run /ledger-terminal once",
			),
			Err(_) => Some(
				"The ledger has no program for the terminal yet: run \
				 /ledger-terminal once in Claude Code",
			),
		};
		if let Some(why) = why {
			self.tabs.say(format!("{why}."));
			self.control.say(why, true);
		}
		self.want();
		Ok(())
	}

	/// Opens a worker that foreman started in this terminal, for as long as the
	/// person stays with it. It goes on after that.
	fn attach(
		&mut self,
		id: i64,
		terminal: &mut DefaultTerminal,
	) -> io::Result<()> {
		let at = (&*self.home, &*self.wanted.project);
		let command = Store::open(&self.record)
			.and_then(|store| own::attach(store.read(), at, id));
		let why = match command {
			Ok(mut command) => {
				self.has_lent = true;
				went(lend(terminal, &mut command, &self.is_away)?).err()
			}
			Err(why) => Some(format!("was not opened: {why}")),
		};
		if let Some(why) = why {
			self.control.say(format!("The worker {why}"), true);
		}
		self.want();
		Ok(())
	}

	/// The topic to show an item of the ledger in; none where the board shows
	/// every topic.
	fn topic(&self, item: &str) -> Option<String> {
		match &self.control.shown {
			Pick::EveryTopic | Pick::Topic(None) => None,
			Pick::Topic(topic) => topic.clone(),
			Pick::All | Pick::Chat(_) => {
				let found = self.found.as_ref();
				let state = found.map(|it| &it.on_board().state);
				state.and_then(|it| topic_of(it, item)).map(str::to_owned)
			}
		}
	}

	/// Asks what has to be asked before the view ends. Says whether it goes on.
	fn quit(&mut self) -> bool {
		self.control.leave_field();
		let named = |of: &str, project: &str| {
			format!("{of} in {}", project_name(project))
		};
		let mut all: Vec<String> = self
			.tabs
			.unsent()
			.iter()
			.map(|it| named(&it.of, &it.project))
			.collect();
		let flags = self.control.unsent();
		all.extend(flags.map(|(project, piece)| {
			named(&format!("the flag on {piece}"), project)
		}));
		let deletes = self.control.deleting.is_some();
		if all.is_empty() && !deletes {
			return self.lose();
		}
		all.sort();
		let mut question = String::new();
		if deletes {
			question.push_str(
				"Something of a worktree is still being deleted. If you quit, \
				 the rest of it may stay. ",
			);
		}
		question.push_str(&match &*all {
			[] => "Quit?".to_owned(),
			all => format!(
				"You typed something and did not send it, for {}. Quit, and \
				 lose that?",
				all.join(", ")
			),
		});
		self.tabs.go(At::Foreman);
		self.control.ask(question, Act::Lose);
		true
	}

	/// Asks whether held answers are to be sent, where there are any. Says
	/// whether the view goes on.
	fn lose(&mut self) -> bool {
		let held = self.tabs.held_count();
		if held > 0 {
			self.tabs.go(At::Foreman);
			self.control.over = Some(Over::Leaving(held));
		}
		held > 0
	}

	/// Does what a key asked for. Says whether the view goes on.
	fn act(
		&mut self,
		act: Act,
		terminal: &mut DefaultTerminal,
	) -> io::Result<bool> {
		let mut said = None;
		let done = match act {
			Act::Quit => return Ok(self.quit()),
			Act::Lose => return Ok(self.lose()),
			Act::Leave => return Ok(false),
			Act::SendAndLeave => match self.tabs.send_held() {
				Ok(()) => return Ok(false),
				Err(why) => {
					self.control.say(format!("Not sent: {why}"), true);
					return Ok(true);
				}
			},
			Act::Retire(all) => self.change(|write, project, now| {
				let mut open = 0;
				for subject in &all {
					piece::retire(write, project, subject, Some(now))?;
				}
				// Those of a wave are those of its pieces too.
				let pieces = piece::all(write, project, Which::All)?;
				let is_its = |id| {
					let wave = pieces.iter().find(|it| it.id == id);
					let wave = wave.and_then(|it| it.wave.clone());
					all.contains(&Subject::Piece(id))
						|| wave
							.is_some_and(|it| all.contains(&Subject::Wave(it)))
				};
				for it in follow::open(write, project)? {
					let of_wave = matches!(&it.due,
						follow::Due::Landed(of) if all.contains(of));
					open +=
						usize::from(it.piece.is_some_and(is_its) || of_wave);
				}
				let what = match &*all {
					[one] => format!("{one} is acknowledged"),
					all => format!("{} are acknowledged", all.len()),
				};
				Ok(match open {
					0 => format!("{what}; h shows it"),
					_ => format!(
						"{what}; {} of it still to be done",
						counted(open, "follow-up")
					),
				})
			}),
			Act::BringBack(subject) => self.change(|write, project, _| {
				piece::retire(write, project, &subject, None)?;
				Ok(format!("{subject} is back on the board"))
			}),
			Act::Say(id, text) => self
				.change(|write, project, now| {
					flag::say(write, project, id, true, &text, now)?;
					Ok(format!("The orchestrator gets your line on {id}"))
				})
				.inspect(|_| said = Some(id)),
			Act::Close(id) => self.change(|write, project, now| {
				flag::close(write, project, id, now)?;
				Ok(format!("The flag on {id} is closed"))
			}),
			Act::Stop(id) => self.change(|write, _, now| {
				write.execute(
					"UPDATE jobs SET stop_asked_at = ?2
					 WHERE id = ?1 AND ended_at IS NULL",
					rusqlite::params![id, now.0],
				)?;
				Ok("It is being stopped".into())
			}),
			Act::StopWorker(id) => {
				let at = (&*self.home, &*self.wanted.project);
				Store::open(&self.record).and_then(|mut store| {
					own::stop(&mut store, at, id, None, Moment::now())
				})
			}
			Act::StopFlow(id) => {
				let at = (&*self.home, &*self.wanted.project);
				let now = Moment::now();
				Store::open(&self.record).and_then(|mut store| {
					let write = store.write()?;
					let why = "you stopped it in the view";
					flow::stop(&write, at.1, id, why, true, now)?;
					write.commit()?;
					flow::stop_running(&mut store, at, id, now)?;
					Ok(format!("{id} does not go on by itself"))
				})
			}
			Act::GoOn(id) => {
				let at = (&*self.home, &*self.wanted.project);
				let now = Moment::now();
				Store::open(&self.record).and_then(|mut store| {
					flow::end_stop(&mut store, at, id, now)?;
					let old = flow::outdated(store.read(), at, id)?;
					let write = store.write()?;
					let from = (None, None);
					let old = (&*old, true);
					let it = flow::go_on(&write, at, id, from, old, now)?;
					write.commit()?;
					Ok(it.said)
				})
			}
			Act::End(id) => self.change(|write, project, now| {
				approval::end(write, project, &id, now)?;
				Ok(format!("{id} counts for nothing from now on"))
			}),
			Act::Put { plan, row, name } => {
				self.change(|write, project, now| {
					let plan = open_plan(write, project, plan)?;
					let whose = (project, &plan);
					let name = name.as_deref();
					let name = release::put(write, whose, row, name, now)?;
					let row = plan.row(row).map(plan::Row::called);
					let row = line(&row.unwrap_or_default());
					Ok(name.map_or_else(
						|| format!("{row} is in no release now"),
						|name| format!("{row} goes into {}", line(&name)),
					))
				})
			}
			Act::Rename { plan, name } => self.change(|write, project, now| {
				let plan = open_plan(write, project, plan)?;
				let given = (Some(&*name), None);
				let name = plan::rename(write, project, &plan, given, now)?;
				Ok(format!("{} is called {} now", plan.id, line(&name)))
			}),
			Act::SetList { plan, name, list } => {
				self.change(|write, project, now| {
					let plan = open_plan(write, project, plan)?;
					let whose = (project, &plan);
					let how = (list, None);
					let name =
						release::set_list(write, whose, &name, how, now)?;
					let name = line(&name);
					Ok(match list {
						List::Closed => format!(
							"The list of {name} is closed: a session has to ask \
							 you before it changes it"
						),
						List::Open => {
							format!("The list of {name} is open again")
						}
					})
				})
			}
			Act::CallOff(id) => self.change(|write, project, now| {
				let is_owed = notes::owed(write, project)?;
				if is_owed.iter().any(|it| it.id == id) {
					let why = "the person called it off in the view";
					let how = (follow::End::Dropped, why);
					notes::settle(write, project, id, how, now)?;
				} else {
					follow::end(write, project, id, follow::End::Dropped, now)?;
				}
				Ok("It is called off".into())
			}),
			Act::Copy(has_logs) => self.copy(has_logs),
			Act::Clean(parts, age) => self.clean(&parts, age),
			Act::Give { from, to } => {
				let said = self.change(|write, project, now| {
					session::give(write, project, (&from, &to), now)?;
					Ok("Its work is the other session's now, which is told \
					    within a minute"
						.into())
				});
				if said.is_ok() {
					let project = &self.wanted.project;
					link::ledger::pass_questions(
						&self.home,
						project,
						(&from, &to),
					);
				}
				said
			}
			Act::Answer(id) => {
				let to = To::Item {
					topic: self.topic(&id),
					name: id.clone(),
				};
				self.tabs.come(At::Ledger, &to);
				// What was typed there is shown first, as it is kept nowhere
				// else.
				if self.tabs.has_other_form() && self.tabs.typed().is_empty() {
					self.tabs.go(At::Foreman);
					self.open_ledger(Some(&id), terminal)?;
				}
				return Ok(true);
			}
			Act::Ask(about) => {
				if !self.tabs.has(At::Ledger) {
					let why = "There is no ledger here that could keep a \
					           question for the agent";
					self.control.say(why, true);
					return Ok(true);
				}
				let topics = self.found.as_ref().and_then(|found| {
					let state = &found.on_board().state;
					Some(state.scope.topics.as_ref()?.as_slice())
				});
				// With several the ledger says where, and Tab changes it.
				let topic = match (&self.control.shown, topics) {
					(Pick::Topic(Some(one)), _) | (_, Some([one])) => {
						Some(one.clone())
					}
					_ => None,
				};
				let sessions = self.found.iter().flat_map(|it| &it.sessions);
				let picked = self.control.chat();
				let chat = sessions
					.map(|it| (it.session.id.clone(), it.session.called()))
					.find(|(id, _)| Some(id) == picked.as_ref());
				let to = To::Ask { about, topic, chat };
				self.tabs.come(At::Ledger, &to);
				return Ok(true);
			}
			Act::Attach(id) => {
				self.attach(id, terminal)?;
				return Ok(true);
			}
			Act::AskGoOn(id) => {
				let at = (&*self.home, &*self.wanted.project);
				let step = Store::open(&self.record)
					.and_then(|it| flow::goes_on_with(it.read(), at, id));
				match step {
					Ok(Some(step)) => {
						let question = format!(
							"Have {id} go on by itself, with {}?",
							line(&step)
						);
						self.control.ask(question, Act::GoOn(id));
					}
					Ok(None) => {}
					Err(why) => self.control.say(why.to_string(), true),
				}
				return Ok(true);
			}
			Act::Reviews { ids, folder } => {
				let to = To::Reviews { ids, folder };
				self.tabs.come(At::Reviews, &to);
				return Ok(true);
			}
			Act::Named => {
				self.find_named();
				return Ok(true);
			}
			Act::File(place) => {
				self.open_file(place);
				return Ok(true);
			}
			Act::Clip(text) => {
				self.clip(&text);
				return Ok(true);
			}
			Act::ClipSelected => {
				let (texts, _) = self.texts();
				if !texts.is_empty() {
					self.clip(&texts.join("\n"));
				}
				return Ok(true);
			}
			Act::LookOver => {
				self.look_over();
				return Ok(true);
			}
			Act::Change(changes) => {
				let root = Path::new(&self.wanted.project);
				let done = listing::make(&changes, &self.home, root);
				// What is given already is not to be offered again.
				if self.control.screen == Screen::Giving {
					let offers = sharing::for_project(&self.home, root);
					self.control.giving = Some(offers.into());
				}
				// Not as before until the next look at the file.
				self.look_at_settings();
				done.map_err(Trouble::Refused)
			}
			Act::Offer => {
				let root = Path::new(&self.wanted.project);
				let offers = sharing::for_project(&self.home, root);
				self.control.giving = Some(offers.into());
				self.control.go(Screen::Giving);
				return Ok(true);
			}
			Act::LookOverLooks => {
				self.look_over_looks();
				return Ok(true);
			}
			Act::LookOverAll => {
				self.look_over_all();
				return Ok(true);
			}
			Act::Weigh(folder, what) => {
				self.weigh(folder, what);
				return Ok(true);
			}
			Act::Delete(removal) => {
				self.delete(*removal);
				return Ok(true);
			}
			Act::Bead(id) => {
				self.read_bead(id);
				return Ok(true);
			}
			Act::Log {
				title,
				path,
				folder,
			} => {
				// A running job's is named from the record's folder on.
				let path = self.record.with_file_name("").join(path);
				let lines = log_end(&path);
				let last = lines.len().saturating_sub(1);
				self.control.go(Screen::Log {
					title,
					folder,
					lines,
				});
				self.control.selected = Some(paint::Key::Line(last));
				return Ok(true);
			}
			Act::Go(root) => {
				self.leave();
				self.wanted = Wanted {
					project: root,
					piece: None,
					chat: None,
					plan: None,
					lists_plans: false,
					cleans: None,
					weighs: false,
					spends: None,
					helps: false,
					trees: None,
					sets: false,
					paints: false,
				};
				self.found = None;
				self.control.at_project(&self.wanted.project);
				let root = Path::new(&self.wanted.project);
				let settings = Settings::of(&self.home, root);
				let tools = tabs::tools(&self.home, &settings);
				self.tabs.at_project(&self.wanted.project, tools);
				self.tabs.has_others(&settings.screens);
				self.want();
				return Ok(true);
			}
		};
		if let Some(id) = said {
			self.control.has_said(id);
		}
		match done {
			Ok(said) => self.control.say(said, false),
			Err(why) => self.control.say(why.to_string(), true),
		}
		self.want();
		Ok(true)
	}

	/// Notes that the person left the project, by which what is new is told
	/// the next time.
	fn leave(&self) {
		if self.record.exists()
			&& let Ok(mut store) = Store::open(&self.record)
		{
			let _ = found::leave(&mut store, &self.wanted.project);
		}
	}

	/// Whether the person is typing, so that every character is text.
	fn is_writing(&self) -> bool {
		if self.tabs.at() == At::Foreman {
			self.control.is_writing()
		} else {
			self.tabs.is_writing()
		}
	}

	/// Goes to another tab by this. The work may stand otherwise once the person
	/// is back from a tool.
	fn change_tab(
		&mut self,
		go: impl FnOnce(&mut Tabs),
		terminal: &mut DefaultTerminal,
	) -> io::Result<Next> {
		let before = self.tabs.at();
		go(&mut self.tabs);
		let due = self.tabs.due();
		let is_changed = self.tabs.at() != before || due.is_some();
		if let Some(program) = due {
			self.run_other(&program, terminal)?;
		}
		if is_changed && self.tabs.at() == At::Foreman {
			self.want();
		}
		Ok(Next::Draw)
	}

	/// Runs another program of the person's in this terminal and the project's
	/// folder until it is over. No shell reads its command.
	fn run_other(
		&mut self,
		program: &Program,
		terminal: &mut DefaultTerminal,
	) -> io::Result<()> {
		let (name, root) = (&program.name, Path::new(&self.wanted.project));
		let Some((first, rest)) = program.command.split_first() else {
			return Ok(());
		};
		let places = Places::here(Some(self.home.clone()));
		let found = editor::program(root, first, &places).and_then(|found| {
			// Else it would be said that there is no such program.
			let is_there = root.is_dir();
			let none = || "the project's folder is gone".to_owned();
			is_there.then_some(found).ok_or_else(none)
		});
		let path = match found {
			Ok(path) => path,
			Err(why) => {
				self.control
					.say(format!("{name} was not started: {why}"), true);
				return Ok(());
			}
		};
		let mut command = Command::new(path);
		command.args(rest).current_dir(root);
		self.has_lent = true;
		let ran = lend(terminal, &mut command, &self.is_away)?;
		if let Err(why) = went(ran) {
			self.control.say(format!("{name} {why}"), true);
		}
		Ok(())
	}

	/// Takes one event, and gives it to the tab that is shown unless it is for
	/// the tabs themselves.
	fn take(
		&mut self,
		mut event: Event,
		terminal: &mut DefaultTerminal,
	) -> io::Result<Next> {
		match &mut event {
			Event::Key(key) if key.kind != KeyEventKind::Release => {
				let is_control = key.modifiers.contains(KeyModifiers::CONTROL);
				let is_own = self.tabs.at() == At::Foreman;
				match key.code {
					// The end of all of it, whatever is shown.
					KeyCode::Char('c')
						if is_control && !is_own && !self.tabs.has_marked() =>
					{
						let goes_on = self.act(Act::Quit, terminal)?;
						return Ok(if goes_on {
							Next::Draw
						} else {
							Next::End
						});
					}
					KeyCode::Char(way @ ('[' | ']'))
						if !self.tabs.is_alone() && !self.is_writing() =>
					{
						return self
							.change_tab(|it| it.step(way == '['), terminal);
					}
					_ => {}
				}
			}
			Event::Mouse(mouse) if !self.tabs.is_alone() => {
				let is_down = matches!(mouse.kind, MouseEventKind::Down(_));
				if is_down {
					self.is_on_line = mouse.row == 0;
				}
				let is_of_button = is_down
					|| matches!(
						mouse.kind,
						MouseEventKind::Up(_) | MouseEventKind::Drag(_)
					);
				if self.is_on_line && is_of_button {
					let is_left =
						mouse.kind == MouseEventKind::Down(MouseButton::Left);
					let at = self.tabs.tab_at(mouse.column);
					return match at.filter(|_| is_left) {
						Some(at) => self.change_tab(|it| it.go(at), terminal),
						None => Ok(Next::Go),
					};
				}
				if self.tabs.at() == At::Foreman {
					// Its own rows begin beneath the line.
					mouse.row = mouse.row.checked_sub(1).unwrap_or(u16::MAX);
				}
			}
			_ => {}
		}
		if self.tabs.at() == At::Foreman {
			return self.take_own(event, terminal);
		}
		let asks = self.tabs.take(event);
		if let Some(name) = self.tabs.plan_row() {
			return self.go_to_row(&name, terminal);
		}
		Ok(match asks {
			Asks::Of(Want::Stay) => Next::Go,
			Asks::Of(Want::Pause) => Next::Draw,
			Asks::Of(Want::Leave) => {
				self.change_tab(|it| it.go(At::Foreman), terminal)?
			}
			Asks::Of(Want::Lend(mut command)) => {
				self.has_lent = true;
				let ran = lend(terminal, &mut command, &self.is_away)?;
				self.tabs.is_back(went(ran));
				Next::Draw
			}
			Asks::OwnProgram => {
				self.open_ledger(None, terminal)?;
				Next::Draw
			}
		})
	}

	/// Shows a row of the plan by its name in the ledger, or says why not.
	fn go_to_row(
		&mut self,
		name: &str,
		terminal: &mut DefaultTerminal,
	) -> io::Result<Next> {
		let next = self.change_tab(|it| it.go(At::Foreman), terminal)?;
		// It may be of another plan than the one at hand.
		let number = name.strip_prefix("P-").and_then(|rest| {
			rest.split([' ', '.']).next()?.parse::<u32>().ok()
		});
		if let Some(number) = number {
			self.control.plan = Some(PlanId(number));
			self.to_row = Some(name.to_owned());
			self.control.go(Screen::Plan);
			self.want_what_is_shown();
			self.come_to_row();
		} else {
			let words = format!("There is no row {} of a plan", line(name));
			self.control.say(words, true);
		}
		Ok(next)
	}

	/// Takes the button let go here: on a key at the foot, or where it was
	/// pressed on a file that is named, or on the row that was selected then.
	fn let_go(&mut self, at: (u16, u16)) -> Option<Act> {
		let found = self.found.as_ref();
		let Some((from, before)) = self.opening.take() else {
			return self.control.release(at, found);
		};
		if from.1 != at.1
			|| from.0.abs_diff(at.0) > 1
			|| self.click_file(at)
			|| self.control.selected != before
			|| !self.control.is_selected_at(at)
		{
			return None;
		}
		self.control.click(at, self.found.as_ref())
	}

	/// Takes one event for this program's own screen.
	fn take_own(
		&mut self,
		event: Event,
		terminal: &mut DefaultTerminal,
	) -> io::Result<Next> {
		let is_seen = is_seen(&event);
		let act = match event {
			Event::Key(key) if key.kind != KeyEventKind::Release => {
				let is_copy = key.code == KeyCode::Char('c')
					&& key.modifiers.contains(KeyModifiers::CONTROL);
				let text = if is_copy && self.marking.is_any() {
					self.marking.text(&self.whole_texts())
				} else {
					String::new()
				};
				if self.marking.clear() && is_copy {
					Some(Act::Clip(text))
				} else {
					self.control.key(key, self.found.as_ref())
				}
			}
			Event::Paste(text) => {
				self.control.paste(&text);
				None
			}
			Event::Mouse(mouse) if self.mark(mouse) => None,
			Event::Mouse(mouse) => match mouse.kind {
				MouseEventKind::Down(MouseButton::Left)
					if self.control.press((mouse.column, mouse.row)) =>
				{
					self.opening = None;
					None
				}
				MouseEventKind::Up(MouseButton::Left) => {
					self.let_go((mouse.column, mouse.row))
				}
				MouseEventKind::Down(MouseButton::Left) => {
					let at = (mouse.column, mouse.row);
					self.opening = Some((at, self.control.selected.clone()));
					if self.control.is_selected_at(at) {
						None
					} else {
						self.control.click(at, self.found.as_ref())
					}
				}
				MouseEventKind::ScrollDown => {
					self.control.wheel(true);
					None
				}
				MouseEventKind::ScrollUp => {
					self.control.wheel(false);
					None
				}
				_ => None,
			},
			_ => None,
		};
		let goes_on = match act {
			Some(act) => self.act(act, terminal)?,
			None => true,
		};
		self.want_what_is_shown();
		Ok(match goes_on {
			false => Next::End,
			// Where a key leads to goes by what was drawn before it.
			true if is_seen => Next::Draw,
			true => Next::Go,
		})
	}

	/// Shows the view until the person quits.
	fn go(
		&mut self,
		terminal: &mut DefaultTerminal,
		is_ended: &AtomicBool,
	) -> io::Result<()> {
		let mut looked = Instant::now();
		let mut waiting = Waiting::default();
		let mut is_new = true;
		while !is_ended.load(Ordering::Relaxed) {
			is_new |= self.hear()? | self.hear_of();
			if looked.elapsed() >= SETTINGS {
				looked = Instant::now();
				is_new |= self.look_at_settings();
			}
			is_new |= self.tabs.turn();
			if is_new {
				is_new = self.draw(terminal)?;
			}
			if waiting.is_empty() {
				let patience = self.tabs.patience().unwrap_or(WAIT).min(WAIT);
				// Even when there is more to draw at once, a key gets its turn.
				waiting.gather(if is_new { NOW } else { patience })?;
			}
			while let Some(event) = waiting.next(!is_new, self.is_writing())? {
				is_new |= is_seen(&event);
				self.has_lent = false;
				let next = self.take(event, terminal)?;
				if self.has_lent {
					// It was typed for what had the terminal.
					waiting.clear();
				}
				match next {
					Next::Go => {}
					Next::Draw => {
						is_new = true;
						break;
					}
					Next::End => return Ok(()),
				}
			}
		}
		Ok(())
	}
}

/// The rows of a buffer, from above.
fn own_rows(buffer: &Buffer) -> impl Iterator<Item = &[Cell]> {
	buffer.content.chunks(usize::from(buffer.area.width).max(1))
}

/// The last lines of a log.
fn log_end(path: &Path) -> Vec<String> {
	use io::{Read, Seek, SeekFrom};
	let read = || -> io::Result<String> {
		let mut file = fs::File::open(path)?;
		let length = file.metadata()?.len();
		file.seek(SeekFrom::Start(length.saturating_sub(LOG.0)))?;
		let mut end = Vec::new();
		file.take(LOG.0).read_to_end(&mut end)?;
		Ok(String::from_utf8_lossy(&end).into_owned())
	};
	match read() {
		Ok(text) if text.trim().is_empty() => vec!["(nothing yet)".into()],
		Ok(text) => {
			let lines: Vec<&str> = text.trim_end().lines().collect();
			let from = lines.len().saturating_sub(LOG.1);
			lines[from..].iter().map(|&line| line.to_owned()).collect()
		}
		Err(error) => vec![format!("{}: {error}", path.display())],
	}
}

/// Has the view end once it is told to stop from outside, as `q` does; and where
/// a closed terminal gives no more keys, it ends all the same.
///
/// An interrupt is no such word: while the view has the terminal, ctrl-c is a
/// key like any other. It comes only where another program has the terminal,
/// which gives it to all that runs there, and is meant for that one.
fn ends_when_told(is_ended: &Arc<AtomicBool>, is_away: &Arc<AtomicBool>) {
	let (is_ended, is_away) = (Arc::clone(is_ended), Arc::clone(is_away));
	when_told(move || {
		is_ended.store(true, Ordering::Relaxed);
		// Whatever has the terminal is told by itself; the view ends after it.
		if is_away.load(Ordering::Relaxed) {
			return;
		}
		thread::sleep(Duration::from_secs(1));
		put_back();
		let _ = ratatui::try_restore();
		process::exit(1);
	});
}

/// Calls this, on a thread of its own, once the program is told to stop, and
/// keeps an interrupt from ending it.
#[cfg(unix)]
fn when_told(told: impl Fn() + Send + 'static) {
	use signal_hook::{
		consts::{SIGHUP, SIGINT, SIGTERM},
		iterator::Signals,
	};
	// Where it cannot be had, each ends the view at once, as any program.
	if let Ok(mut signals) = Signals::new([SIGHUP, SIGINT, SIGTERM]) {
		thread::spawn(move || {
			let all = signals.forever();
			all.filter(|it| *it != SIGINT).for_each(|_| told());
		});
	}
}

/// The same on Windows, where nothing but an interrupt is told in time: it ends
/// a program itself when it closes its terminal.
#[cfg(not(unix))]
fn when_told(_: impl Fn() + Send + 'static) {
	let _ = ctrlc::set_handler(|| {});
}

/// Shows the work in this terminal until the person quits. It opens at the
/// project of the folder it is started in, or where that has no work but
/// others do, at the projects.
///
/// # Errors
/// When this is no terminal, or the terminal fails; it is put back as it was
/// all the same.
pub fn run(home: &Path, here: &Path) -> io::Result<()> {
	if !io::stdin().is_terminal() || !stdout().is_terminal() {
		return Err(io::Error::other("the view needs a terminal"));
	}
	let own = project::of(here).map_err(io::Error::other)?;
	let record = ask::record(home);
	let mut control = Control::new(&own);
	if record.exists() {
		let store = Store::open(&record).map_err(io::Error::other)?;
		let known = found::projects(store.read()).unwrap_or_default();
		let is_known = known.iter().any(|it| it.root == own);
		if !is_known && !known.is_empty() {
			control.go(Screen::Projects);
			control.say(
				format!("{} has no work yet; others do", project_name(&own)),
				false,
			);
		}
	}
	let wanted = Wanted {
		project: own,
		piece: None,
		chat: None,
		plan: None,
		lists_plans: false,
		cleans: None,
		weighs: false,
		spends: None,
		helps: false,
		trees: None,
		sets: false,
		paints: false,
	};
	let (ask, told) =
		found::follow(home.to_owned(), record.clone(), wanted.clone());
	let is_ended = Arc::new(AtomicBool::new(false));
	let is_away = Arc::new(AtomicBool::new(false));
	let (tell, came) = channel();
	let project = Path::new(&wanted.project);
	let settings = Settings::of(home, project);
	let tools = tabs::tools(home, &settings);
	let mut tabs = Tabs::new(tabs::maker(home), &wanted.project, tools);
	tabs.has_others(&settings.screens);
	let mut running = Running {
		to_row: None,
		home: home.to_owned(),
		record,
		control,
		wanted,
		found: None,
		ask,
		told,
		tell,
		came,
		screen: Buffer::default(),
		tabs,
		is_on_line: false,
		opening: None,
		marking: Marking::default(),
		is_in_field: false,
		is_away: Arc::clone(&is_away),
		has_lent: false,
		looks: Looks::default(),
		mistakes: Vec::new(),
		settings_seen: None,
	};
	running.look_at_settings();
	ends_when_told(&is_ended, &is_away);
	// Ratatui puts its own hook before this one.
	let hook = std::panic::take_hook();
	std::panic::set_hook(Box::new(move |info| {
		put_back();
		hook(info);
	}));
	let mut terminal = take_over()?;
	let shown = running.go(&mut terminal, &is_ended);
	running.leave();
	put_back();
	let restored = ratatui::try_restore();
	// All it would do now is to show the cursor again. Where the terminal was
	// closed it cannot, and to say so there would bring the program down.
	mem::forget(terminal);
	shown.and(restored)
}

/// The topic that the ledger is to open in at an item: that of the work here,
/// where the item is in it and the ledger knows the option, as one does that
/// tells of its sessions.
fn topic_of<'a>(state: &'a crate::state::State, name: &str) -> Option<&'a str> {
	let topics = state.scope.topics.as_ref()?;
	if !state.scope.has_tickets {
		return None;
	}
	let questions = state.questions.iter();
	let topic = questions
		.filter(|it| it.decision.id == name)
		.map(|it| it.decision.topic.as_ref())
		.chain(
			state
				.tickets
				.iter()
				.filter(|it| it.name == name)
				.map(|it| it.topic.as_ref()),
		)
		.next()??;
	topics.contains(topic).then_some(topic.as_str())
}
