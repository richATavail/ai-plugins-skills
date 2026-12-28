//! The view in a terminal: its loop, and doing what a key asks for.

use std::{
	env, fs,
	io::{self, IsTerminal, stdout},
	mem,
	path::{Path, PathBuf},
	process::{self, Command},
	sync::{
		Arc,
		atomic::{AtomicBool, Ordering},
		mpsc::{Receiver, Sender, TryRecvError, channel},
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
			EnableBracketedPaste, EnableMouseCapture, Event, MouseButton,
			MouseEventKind,
		},
		execute,
	},
	widgets::Paragraph,
};

use super::{
	control::{Act, Control, Screen},
	found::{self, Found, Told, Wanted},
	looks::{Layout, Looks, as_text},
	paint,
	screens::{Room, SMALLEST, folders, sheet, texts},
};
use crate::{
	approval, ask,
	editor::{self, Places, Wishes},
	flag, follow, link,
	named::{self, Folders, Place},
	notes,
	piece::{self, Subject, Which},
	project::{self, name as project_name},
	session,
	store::Store,
	text::{Moment, counted},
	trouble::Result,
};

/// How long is waited for a key before looking whether anything is new.
const WAIT: Duration = Duration::from_millis(100);

/// How often the settings are looked at.
const SETTINGS: Duration = Duration::from_secs(1);

/// How much of a log's end is shown, in bytes and in lines.
const LOG: (u64, usize) = (512 * 1024, 2000);

/// Whether colors may be used: not where `NO_COLOR` says otherwise.
fn has_color() -> bool {
	env::var_os("NO_COLOR").is_none_or(|it| it.is_empty())
}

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
	/// What the screen shows.
	screen: Buffer,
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

/// Takes the terminal over.
fn take_over() -> io::Result<DefaultTerminal> {
	let terminal = ratatui::try_init()?;
	execute!(stdout(), EnableMouseCapture, EnableBracketedPaste)?;
	Ok(terminal)
}

impl Running {
	/// Takes what was found. Says whether there was anything.
	fn hear(&mut self) -> io::Result<bool> {
		let mut has_any = false;
		loop {
			match self.told.try_recv() {
				Ok((wanted, found)) => {
					// Of what was wanted before nothing is shown any more.
					if wanted.project != self.wanted.project {
						continue;
					}
					match found {
						Ok(found) => {
							self.found = Some(found);
							has_any = true;
						}
						Err(why) => {
							self.control.say(why, true);
							has_any = true;
						}
					}
				}
				Err(TryRecvError::Empty) => return Ok(has_any),
				Err(TryRecvError::Disconnected) => {
					return Err(io::Error::other(
						"looking at the work ended by an error",
					));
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
					self.control.go(Screen::Bead { title, text });
				}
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
		};
		let sheet = sheet(&self.control, self.found.as_ref(), room, &[]);
		texts(&self.control, self.found.as_ref(), &sheet)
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

	/// How the room of a window is used.
	fn room(&self, (wide, high): (u16, u16)) -> Room {
		let said = self.control.is_stacked.or(match self.looks.layout {
			Layout::Auto => None,
			Layout::Side => Some(false),
			Layout::Stacked => Some(true),
		});
		Room::of(wide, high, said)
	}

	/// Draws the screen.
	fn draw(&mut self, terminal: &mut DefaultTerminal) -> io::Result<()> {
		// Twice at the most: what is selected first is known once it is drawn.
		for _ in 0..2 {
			let size = terminal.size()?;
			let room = self.room((size.width, size.height));
			self.control.stands_stacked = room.is_stacked;
			let mut drawn = None;
			let done = terminal.draw(|frame| {
				let area = frame.area();
				if area.width < SMALLEST.0 || area.height < SMALLEST.1 {
					let words = "This window is too small.";
					frame.render_widget(Paragraph::new(words), area);
					return;
				}
				let sheet = sheet(
					&self.control,
					self.found.as_ref(),
					room,
					&self.mistakes,
				);
				let done = paint::draw(
					&sheet,
					&self.looks,
					self.control.selected.as_ref(),
					self.control.drawn.scroll,
					frame.buffer_mut(),
				);
				if let Some(at) = done.cursor {
					frame.set_cursor_position(at);
				}
				drawn = Some(done);
			})?;
			self.screen.clone_from(done.buffer);
			if !drawn.is_some_and(|drawn| self.control.saw(drawn)) {
				break;
			}
		}
		Ok(())
	}

	/// Has it looked at what is shown now.
	fn want(&mut self) {
		let _ = self.ask.send(self.wanted.clone());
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

	/// Runs another program in this terminal until it is over.
	fn lend(
		&mut self,
		terminal: &mut DefaultTerminal,
		mut command: Command,
		what: &str,
	) -> io::Result<()> {
		put_back();
		ratatui::try_restore()?;
		let ran = command.status();
		*terminal = take_over()?;
		match ran {
			Ok(status) if status.success() => {}
			Ok(_) => self.control.say(
				format!(
					"{what} could not be shown there. Bring its plugin up to \
					 date, and run its command for the terminal once"
				),
				true,
			),
			Err(_) => self.control.say(
				format!(
					"{what} has no program for the terminal yet: run its \
					 command for that once in Claude Code"
				),
				true,
			),
		}
		self.want();
		Ok(())
	}

	/// Does what a key asked for. Says whether the view goes on.
	fn act(
		&mut self,
		act: Act,
		terminal: &mut DefaultTerminal,
	) -> io::Result<bool> {
		let mut said = None;
		let done = match act {
			Act::Quit => return Ok(false),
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
			Act::End(id) => self.change(|write, project, now| {
				approval::end(write, project, &id, now)?;
				Ok(format!("{id} counts for nothing from now on"))
			}),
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
			Act::Give { from, to } => self.change(|write, project, now| {
				session::give(write, project, (&from, &to), now)?;
				Ok("Its work is the other session's now, which is told within \
				    a minute"
					.into())
			}),
			Act::Answer(id) => {
				let program = link::program(&self.home, "ledger-pane");
				let mut command = Command::new(program);
				let found = self.found.as_ref();
				if found.is_some_and(|it| it.state.counts.is_some()) {
					let tab = self.control.tab.name().to_lowercase();
					command.args(["view", "--item", &id, "--tab", &tab]);
				} else {
					// One from before it had tabs.
					command.args(["view", "--decision", &id]);
				}
				let topic = found
					.filter(|_| !self.control.has_all_topics)
					.and_then(|it| topic_of(&it.state, &id));
				if let Some(topic) = topic {
					command.args(["--topic", topic]);
				}
				command
					.arg("--from-foreman")
					.current_dir(&self.wanted.project);
				self.lend(terminal, command, "The ledger")?;
				return Ok(true);
			}
			Act::Reviews(folder) => {
				let program = link::program(&self.home, "adversarial-review");
				let mut command = Command::new(program);
				command.args(["view", "--from-foreman"]).current_dir(folder);
				self.lend(terminal, command, "The reviews")?;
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
				};
				self.found = None;
				self.control.at_project(&self.wanted.project);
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

	/// Takes one event. Gives whether the view goes on.
	fn take(
		&mut self,
		event: Event,
		terminal: &mut DefaultTerminal,
	) -> io::Result<bool> {
		let act = match event {
			Event::Key(key) => self.control.key(key, self.found.as_ref()),
			Event::Paste(text) => {
				self.control.paste(&text);
				None
			}
			Event::Mouse(mouse) => match mouse.kind {
				MouseEventKind::Down(MouseButton::Left)
					if self.control.press((mouse.column, mouse.row)) =>
				{
					None
				}
				MouseEventKind::Up(MouseButton::Left) => self
					.control
					.release((mouse.column, mouse.row), self.found.as_ref()),
				MouseEventKind::Down(MouseButton::Left)
					if self.click_file((mouse.column, mouse.row)) =>
				{
					None
				}
				MouseEventKind::Down(MouseButton::Left) => self
					.control
					.click((mouse.column, mouse.row), self.found.as_ref()),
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
		if self.control.piece() != self.wanted.piece {
			self.wanted.piece = self.control.piece();
			self.want();
		}
		Ok(goes_on)
	}

	/// Shows the view until the person quits.
	fn go(
		&mut self,
		terminal: &mut DefaultTerminal,
		is_ended: &AtomicBool,
	) -> io::Result<()> {
		let mut looked = Instant::now();
		let mut is_new = true;
		while !is_ended.load(Ordering::Relaxed) {
			is_new |= self.hear()? | self.hear_of();
			if looked.elapsed() >= SETTINGS {
				looked = Instant::now();
				is_new |= self.look_at_settings();
			}
			if is_new {
				self.draw(terminal)?;
				is_new = false;
			}
			if !event::poll(WAIT)? {
				continue;
			}
			// All there is by now is taken before drawing again: a held key
			// comes faster than a slow terminal draws.
			loop {
				let event = event::read()?;
				let moves = !matches!(&event, Event::Mouse(mouse)
					if mouse.kind == MouseEventKind::Moved);
				is_new |= moves;
				if !self.take(event, terminal)? {
					return Ok(());
				}
				// What a key came to is drawn before the next is taken.
				if self.control.notice.is_some()
					|| !event::poll(Duration::ZERO)?
				{
					break;
				}
				if is_new {
					self.draw(terminal)?;
				}
			}
		}
		Ok(())
	}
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
	};
	let (ask, told) =
		found::follow(home.to_owned(), record.clone(), wanted.clone());
	let is_ended = Arc::new(AtomicBool::new(false));
	let (tell, came) = channel();
	let mut running = Running {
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
		looks: Looks::default(),
		mistakes: Vec::new(),
		settings_seen: None,
	};
	running.look_at_settings();
	let ends = Arc::clone(&is_ended);
	// Being told to stop from outside ends it as `q` does; and where a closed
	// terminal gives no more keys, it ends all the same.
	let _ = ctrlc::set_handler(move || {
		ends.store(true, Ordering::Relaxed);
		thread::sleep(Duration::from_secs(1));
		put_back();
		let _ = ratatui::try_restore();
		process::exit(1);
	});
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
