//! Running the view in a terminal: reading the reviews when they change, doing
//! what the keys ask, and leaving the terminal as it was.

use std::{
	collections::VecDeque,
	env, fs,
	io::{self, IsTerminal, stdout},
	panic,
	path::{Path, PathBuf},
	process,
	rc::Rc,
	sync::{
		Arc,
		atomic::{AtomicBool, Ordering},
		mpsc::{Receiver, Sender, channel},
	},
	thread,
	time::{Duration, Instant, SystemTime},
};

use jiff::tz::TimeZone;
use ratatui::{
	DefaultTerminal,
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
	layout::{Position, Rect},
};

use super::{
	code::Code,
	draw::{Places, draw},
	looks::{Looks, Mistake},
	reviews::{QUIET, Reader},
	state::{About, Act, Done, Key, Over, SURPRISE, State, Verdict},
};
use crate::{
	editor, git, path,
	runs::{self, FOLDER, Settling},
};

/// How long the view goes between two looks at the files.
const LOOK: Duration = Duration::from_secs(1);

/// The longest it waits for a key, so that being told to end is noticed.
const WAIT: Duration = Duration::from_millis(250);

/// How soon the next key of a paste follows the last.
const PASTE: Duration = Duration::from_millis(15);

/// How soon the second click of a double one follows the first.
const DOUBLE: Duration = Duration::from_millis(500);

/// How long the view has to end by itself once it is told to.
const LAST: Duration = Duration::from_secs(1);

/// What a file is like, which every write changes: its size and when it was
/// modified. `None` for one that is not there.
type Stamp = Option<(u64, Option<SystemTime>)>;

/// What a file is like now.
fn stamp(path: &Path) -> Stamp {
	let found = fs::metadata(path).ok()?;
	Some((found.len(), found.modified().ok()))
}

/// The settings as written; empty where there are none.
fn settings(path: &Path) -> io::Result<String> {
	match fs::read_to_string(path) {
		Err(error) if error.kind() == io::ErrorKind::NotFound => {
			Ok(String::new())
		}
		read => read,
	}
}

/// Whether the person wants color: `NO_COLOR` set to anything says no.
fn has_color() -> bool {
	env::var_os("NO_COLOR").is_none_or(|value| value.is_empty())
}

/// Records what the person made of a finding, if it is still as they read it.
fn settle(
	run: &Path,
	about: &About,
	status: &str,
	words: Option<&str>,
	told: &str,
) -> Result<Done, String> {
	let id = &about.finding.id;
	let settling = runs::settle_as_read(run, &about.finding, status, words)?;
	Ok(match settling {
		Settling::Done => Done::Yes(format!("{id} {told}.")),
		Settling::Changed => Done::No(format!(
			"{id} has changed since you read it, so nothing was saved. Look at \
			 it again; what you typed is kept."
		)),
	})
}

/// Does what the person asked to a review of those in `out`, and says what
/// came of it.
fn perform(out: &Path, act: &Act) -> Result<Done, String> {
	let now = SystemTime::now();
	let yes = |words: &str| Done::Yes(words.to_owned());
	Ok(match act {
		Act::Quit | Act::Open(_) => yes(""),
		Act::Settle(about, verdict, words) => {
			let told = match verdict {
				Verdict::Fixed => "is fixed",
				Verdict::Invalid => "is no defect",
				Verdict::Later => "is for later",
			};
			let run = out.join(&about.review);
			settle(&run, about, verdict.status(), Some(words), told)?
		}
		Act::Unsettle(about) => {
			let run = out.join(&about.review);
			settle(&run, about, "open", None, "is open again")?
		}
		Act::Close(id) => {
			runs::close(&out.join(id), "person", "", now)?;
			yes("The review is closed. c opens it again, and x deletes it.")
		}
		Act::Reopen(id) => {
			runs::reopen(&out.join(id))?;
			yes("The review is open again.")
		}
		Act::Delete(id) => {
			runs::delete(&out.join(id), out)?;
			yes("The review is deleted.")
		}
		Act::End(id) => {
			if runs::end_stopped(&out.join(id), QUIET, now)? {
				yes("The review is ended. What was found stays.")
			} else {
				Done::No("Something in it just changed, so it goes on.".into())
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
		patience = Duration::ZERO;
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
	/// The project's folder.
	root: PathBuf,
	/// Where its reviews are.
	out: PathBuf,
	/// The person's own folder, where their editor is set.
	home: Option<PathBuf>,
	/// Reads the reviews.
	reader: Reader,
	/// Where the person's settings for the view are.
	settings: PathBuf,
	/// What is shown.
	state: State,
	/// The looks in force.
	looks: Looks,
	/// What was not understood in the settings.
	mistakes: Vec<Mistake>,
	/// What the settings were like just before they were last read.
	settings_seen: Option<Stamp>,
	/// Where word comes of an editor that was to open.
	told: (Sender<Done>, Receiver<Done>),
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
	/// Reads the reviews again that changed. Returns whether any did.
	fn look_at_reviews(&mut self) -> bool {
		let found = self.reader.look(&self.out);
		let is_new = found.is_some();
		if let Some(reviews) = found {
			self.state.take(reviews);
		}
		is_new
	}

	/// Sees to it that the code is that of the finding shown, as its file is
	/// now. Returns whether it is another than before.
	fn look_at_code(&mut self) -> bool {
		let finding = self.state.finding_shown();
		let finding = finding.filter(|one| !one.file.is_empty());
		let Some(finding) = finding else {
			let had_any = self.state.code.is_some();
			self.state.show_code(None);
			return had_any;
		};
		let (file, line) = (&finding.file, finding.line);
		let is_of = |code: &Rc<Code>| code.is_of(&self.root, file, line);
		if self.state.code.as_ref().is_some_and(is_of) {
			return false;
		}
		let code = Code::read(&self.root, file, line);
		self.state.show_code(Some(Rc::new(code)));
		true
	}

	/// Takes note of the time. Returns whether what is shown goes by it.
	fn look_at_time(&mut self) -> bool {
		let minute = |time: SystemTime| {
			let since = time.duration_since(SystemTime::UNIX_EPOCH);
			since.unwrap_or_default().as_secs() / 60
		};
		let now = SystemTime::now();
		let is_new = minute(now) != minute(self.state.now);
		self.state.now = now;
		is_new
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

	/// Opens a finding's place in the person's editor. That may take a moment,
	/// in which the view goes on.
	fn open(&mut self, file: String, line: i64) {
		let (root, home) = (self.root.clone(), self.home.clone());
		let told = self.told.0.clone();
		self.state.done(Done::Yes("Opening it…".to_owned()));
		thread::spawn(move || {
			let line = u64::try_from(line).unwrap_or(0);
			let places = editor::Places::here(home);
			let done = match editor::open(&root, &file, line, &places) {
				Ok(editor) => Done::Yes(format!("Opened in {editor}.")),
				Err(why) => Done::No(format!("Not opened: {why}.")),
			};
			// The view may have ended meanwhile.
			let _ = told.send(done);
		});
	}

	/// Does an act, and reads what it changed. Returns whether to go on.
	fn act(&mut self, act: &Act) -> bool {
		match act {
			Act::Quit => return false,
			Act::Open(finding) => {
				self.open(finding.file.clone(), finding.line);
				return true;
			}
			_ => {}
		}
		let begun = Instant::now();
		let done = perform(&self.out, act).unwrap_or_else(|mut why| {
			why.push('.');
			Done::No(why)
		});
		self.look_at_reviews();
		self.state.done(done);
		self.leave_out(begun);
		true
	}

	/// Takes what the mouse did, on what is under it, and returns what is to be
	/// done.
	fn mouse(&mut self, event: MouseEvent) -> Option<Act> {
		let at = Position::new(event.column, event.row);
		let is_at =
			|place: Option<Rect>| place.is_some_and(|place| place.contains(at));
		let over = if is_at(self.places.code) {
			Over::Code
		} else if is_at(self.places.detail) {
			Over::Detail
		} else {
			Over::List
		};
		match event.kind {
			MouseEventKind::ScrollUp => self.state.wheel(false, over),
			MouseEventKind::ScrollDown => self.state.wheel(true, over),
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
		let mut trail = self.places.trail.iter();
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
	/// second may have been made while a review was waited for.
	fn leave_out(&mut self, begun: Instant) {
		if let Some((when, _)) = &mut self.chosen {
			*when += begun.elapsed();
		}
	}

	/// Takes one thing the terminal reports. Returns whether to go on.
	fn take(&mut self, event: Event) -> bool {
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
		act.is_none_or(|act| self.act(&act))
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
			while let Ok(done) = self.told.1.try_recv() {
				// What was said since is newer than this.
				if !self.state.is_writing() {
					self.state.done(done);
					is_new = true;
				}
			}
			if is_new {
				self.look_at_code();
				let mut places = Places::default();
				terminal.draw(|frame| {
					places =
						draw(frame, &self.state, &self.looks, &self.mistakes);
				})?;
				self.state.saw(places.seen);
				if (&places.options, &places.asked)
					!= (&self.places.options, &self.places.asked)
				{
					self.still = Instant::now();
				}
				if places.keys != self.places.keys {
					self.keys_still = Instant::now();
				}
				self.places = places;
				// What is shown now may be another finding than the code is of,
				// which is known only once it is drawn.
				is_new = self.look_at_code();
			}
			let until = LOOK.saturating_sub(looked.elapsed()).min(WAIT);
			if waiting.is_empty() && !is_new {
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
				is_new |= self.look_at_time();
				is_new |= self.look_at_reviews();
				is_new |= self.look_at_code();
				is_new |= self.look_at_settings();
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

/// The folder of the project that `here` is in: the repository's, or without
/// one the nearest that has reviews.
///
/// # Errors
/// That git refuses the repository.
fn project(here: &Path) -> Result<PathBuf, String> {
	if let Some(root) = git::root(here)? {
		return Ok(root);
	}
	let here = path::as_stored(&path::real(here));
	let has_any = |folder: &&Path| folder.join(FOLDER).is_dir();
	Ok(here.ancestors().find(has_any).unwrap_or(&here).to_owned())
}

/// Shows the reviews of the project that `here` is in, in this terminal, until
/// the person quits. `home` is the person's own folder.
///
/// # Errors
/// When this is no terminal, or the terminal fails; it is put back as it was
/// all the same.
pub fn run(
	here: &Path,
	settings_at: PathBuf,
	home: Option<PathBuf>,
) -> io::Result<()> {
	if !io::stdin().is_terminal() || !stdout().is_terminal() {
		return Err(io::Error::other("the view needs a terminal"));
	}
	let root = project(here).map_err(io::Error::other)?;
	let name = root.file_name().unwrap_or(root.as_os_str());
	let name = name.to_string_lossy().into_owned();
	let is_ended = Arc::new(AtomicBool::new(false));
	let mut running = Running {
		out: root.join(FOLDER),
		root,
		home,
		reader: Reader::default(),
		settings: settings_at,
		state: State::new(name, SystemTime::now(), TimeZone::system()),
		looks: Looks::default(),
		mistakes: Vec::new(),
		settings_seen: None,
		told: channel(),
		places: Places::default(),
		still: Instant::now(),
		pressed: None,
		pressed_key: None,
		keys_still: Instant::now(),
		chosen: None,
	};
	running.look_at_reviews();
	running.look_at_settings();

	let ends = Arc::clone(&is_ended);
	// Being told to stop from outside ends it as `q` does. But when its terminal
	// was closed waiting for a key never ends, and a review may be waited for
	// just then. Where this cannot be arranged the view still works.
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
	shown.and(restored)
}
