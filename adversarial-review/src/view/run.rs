//! Running the view in a terminal: reading the reviews when they change, doing
//! what the keys ask, and leaving the terminal as it was.

use std::{
	collections::{HashMap, VecDeque},
	env, fs,
	io::{self, IsTerminal, stdout},
	mem, panic,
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
	DefaultTerminal, Terminal,
	backend::CrosstermBackend,
	crossterm::{
		cursor,
		event::{
			self, DisableBracketedPaste, DisableMouseCapture,
			EnableBracketedPaste, EnableMouseCapture, Event, KeyCode, KeyEvent,
			KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
			MouseEventKind,
		},
		execute,
		terminal::{Clear, ClearType, EnterAlternateScreen, enable_raw_mode},
	},
	layout::{Position, Rect},
};

use super::{
	code::Code,
	command,
	draw::{Places, draw},
	looks::{Looks, Mistake, as_text},
	new::{self, Changes, Kind, Other, Picked, Size},
	reviews::Reader,
	state::{About, Act, Done, Key, Over, Place, SURPRISE, State, Verdict},
	tree,
};
use crate::{
	editor, exact,
	handoff::{self, Caller, Chat, Given, What},
	path::told,
	place::{self, Place as Kept, Reviewed},
	runs::{self, FOLDER, Settling},
};

/// How long the view goes between two looks at the files.
const LOOK: Duration = Duration::from_secs(1);

/// The longest it waits for a key, so that being told to end is noticed.
const WAIT: Duration = Duration::from_millis(250);

/// How often it is asked anew where the reviews are.
const PLACE: Duration = Duration::from_secs(30);

/// What is said beside code when the worktree it was reviewed in is no more.
const GONE: &str =
	"Its worktree is gone. This is the main checkout's file, which may differ.";

/// How often the chats are asked anew.
const CALL: Duration = Duration::from_secs(3);

/// How long a chat may take to answer: its plugin looks every two seconds.
const ANSWER: Duration = Duration::from_secs(4);

/// How long what is picked stays as it is before it is measured.
const SETTLED: Duration = Duration::from_millis(300);

/// How long it waits for what is there already. Without any time at all
/// nothing is looked for.
const NOW: Duration = Duration::from_millis(1);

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
		Settling::Unreported(why) => Done::Yes(format!(
			"{id} {told}. The report could not be made anew: {why}."
		)),
		Settling::Changed => Done::No(format!(
			"{id} has changed since you read it, so nothing was saved. Look at \
			 it again; what you typed is kept."
		)),
	})
}

/// Finds out where the reviews of a project are, and of which worktrees they can
/// be.
fn look_for(
	root: &Path,
	home: Option<&Path>,
) -> Result<(Kept, Vec<String>), String> {
	let place = Kept::of(root, home)?;
	let worktrees = place.known().iter().map(|one| told(one)).collect();
	Ok((place, worktrees))
}

/// Does what the person asked to the review in `run`, and says what came of it.
fn perform(run: &Path, act: &Act) -> Result<Done, String> {
	let now = SystemTime::now();
	let yes = |words: &str| Done::Yes(words.to_owned());
	Ok(match act {
		// These are done elsewhere.
		Act::Quit
		| Act::Open(_)
		| Act::Give(..)
		| Act::TakeBack
		| Act::Command(..) => yes(""),
		Act::Settle(about, verdict, words) => {
			let told = match verdict {
				Verdict::Fixed => "is fixed",
				Verdict::Invalid => "is no defect",
				Verdict::Later => "is for later",
			};
			settle(run, about, verdict.status(), Some(words), told)?
		}
		Act::Unsettle(about) => {
			settle(run, about, "open", None, "is open again")?
		}
		Act::Close(_) => {
			runs::close_by_person(run, now)?;
			yes("The review is closed. c opens it again, and x deletes it.")
		}
		Act::Reopen(_) => {
			runs::reopen(run)?;
			yes("The review is open again.")
		}
		Act::Delete(_) => {
			runs::delete(run, run.parent().unwrap_or(run))?;
			yes("The review is deleted.")
		}
		Act::End(_) => {
			if runs::end_stopped(run, now)? {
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

/// What was looked up while the view went on.
enum Found {
	/// Where the reviews are.
	Where(Result<(Kept, Vec<String>), String>),
	/// What git says changed.
	Changes(Option<Changes>),
	/// How much there is to read in what was picked.
	Size(Picked, Result<Size, String>),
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
	place: Kept,
	/// When that was last asked for, and whether it is being.
	placed: (Instant, bool),
	/// What each review is of, by its folder.
	reviewed: HashMap<PathBuf, Reviewed>,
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
	/// The person's folder for handing a review over.
	handoff: PathBuf,
	/// Asks which chats are open, while the person picks.
	caller: Option<Caller>,
	/// Since when it does, and when it last did.
	called: (Instant, Instant),
	/// The review that waits for its chat.
	given: Option<Given>,
	/// Whether git is being asked what changed.
	is_asking: bool,
	/// What was picked when last looked at, and since when it is that.
	picked: (Picked, Instant),
	/// Whether what was picked is being measured.
	is_measuring: bool,
	/// Where word comes of what was looked up meanwhile.
	found: (Sender<Found>, Receiver<Found>),
	/// The command Claude Code is to be started with, in this terminal.
	leaving: Option<(PathBuf, String)>,
	/// Whether it has the terminal, so that being told to end waits for it.
	is_away: Arc<AtomicBool>,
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
		self.look_for_place();
		let found = self.reader.look(&self.place.folders);
		let is_new = found.is_some();
		if let Some(reviews) = found {
			self.state.take(reviews);
		}
		is_new
	}

	/// Has it found out now and then where the reviews are, since worktrees come
	/// and go. That asks git, so the view goes on meanwhile.
	fn look_for_place(&mut self) {
		let (asked, is_asking) = self.placed;
		// Where the folder is gone there is no better answer than the last.
		if is_asking || asked.elapsed() < PLACE || !self.root.is_dir() {
			return;
		}
		self.placed = (Instant::now(), true);
		let (root, home) = (self.root.clone(), self.home.clone());
		let found = self.found.0.clone();
		thread::spawn(move || {
			// The view may have ended meanwhile.
			let _ = found.send(Found::Where(look_for(&root, home.as_deref())));
		});
	}

	/// Takes where the reviews are.
	fn take_place(&mut self, (place, worktrees): (Kept, Vec<String>)) {
		self.state.worktrees = worktrees;
		self.place = place;
		self.reviewed.clear();
	}

	/// The folder of a review.
	fn folder_of(&self, id: &str) -> PathBuf {
		let found = self.state.reviews.iter().find(|one| one.id == id);
		found.map_or_else(|| self.place.out.join(id), |one| one.folder.clone())
	}

	/// What the review shown is of: the folder its findings' files are in.
	fn reviewed_shown(&mut self) -> Reviewed {
		let shown = self.state.review().and_then(|review| {
			Some((review.folder.clone(), review.written.as_ref().ok()?))
		});
		let Some((folder, written)) = shown else {
			return Reviewed {
				root: self.root.clone(),
				is_gone: false,
			};
		};
		let found = self.reviewed.entry(folder);
		let found = found
			.or_insert_with_key(|run| place::reviewed(run, &written.facts));
		found.clone()
	}

	/// The copy that was read for the review shown, if it was of one.
	fn copy_shown(&self) -> Option<PathBuf> {
		let review = self.state.review()?;
		review.written.as_ref().ok()?.facts.exact.as_ref()?;
		exact::copy_of(&review.folder, self.home.as_deref()?)
	}

	/// Sees to it that the code is that of the finding shown, as its file is
	/// now. Returns whether it is another than before.
	fn look_at_code(&mut self) -> bool {
		let finding = self.state.finding_shown();
		let finding = finding.filter(|one| !one.file.is_empty());
		let Some(finding) = finding.cloned() else {
			let had_any = self.state.code.is_some();
			self.state.show_code(None);
			return had_any;
		};
		let (file, line) = (&finding.file, finding.line);
		// The lines are those of the state that was reviewed, while it is here.
		let copy = self.copy_shown();
		let of = self.reviewed_shown();
		let note = if of.is_gone && copy.is_none() {
			GONE
		} else {
			""
		};
		let root = copy.as_ref().unwrap_or(&of.root);
		let is_of =
			|code: &Rc<Code>| code.is_of(root, file, line) && code.note == note;
		if self.state.code.as_ref().is_some_and(is_of) {
			return false;
		}
		let mut code = Code::read(root, file, line);
		code.note = note;
		self.state.show_code(Some(Rc::new(code)));
		true
	}

	/// Looks up what the screens of a new review need, and how far the handing
	/// over is. Returns whether anything is another than before.
	fn look_at_new(&mut self) -> bool {
		let mut is_new = false;
		while let Ok(found) = self.found.1.try_recv() {
			match found {
				Found::Where(place) => {
					self.placed.1 = false;
					if let Ok(place) = place {
						self.take_place(place);
					}
				}
				Found::Changes(changes) => {
					self.is_asking = false;
					self.state.new.tree.is_git = changes.is_some();
					self.state.new.changes = Some(changes);
				}
				Found::Size(picked, size) => {
					self.is_measuring = false;
					self.state.new.size = Some((picked, size));
				}
			}
			self.state.renew();
			is_new = true;
		}
		let is_picking = self.state.place == Place::Picking;
		if !is_picking {
			// Nobody need answer, and nothing waits, once they went elsewhere.
			(self.caller, self.given) = (None, None);
		}
		if !is_picking && self.state.place != Place::Kinds {
			return is_new;
		}
		if self.state.new.changes.is_none() && !self.is_asking {
			self.is_asking = true;
			let (root, home) = (self.root.clone(), self.home.clone());
			let found = self.found.0.clone();
			thread::spawn(move || {
				let changes = Changes::look(&root, home.as_deref());
				let _ = found.send(Found::Changes(changes));
			});
		}
		if is_picking {
			is_new |= self.look_at_tree();
			is_new |= self.look_at_chats();
			is_new |= self.look_at_given();
		}
		is_new
	}

	/// Reads the folders of the tree that were opened, and has what is picked
	/// measured once the person left it as it is for a moment.
	fn look_at_tree(&mut self) -> bool {
		let new = &mut self.state.new;
		if new.kind != Kind::Code || new.changes.is_none() {
			return false;
		}
		let home = self.home.as_deref();
		let mut is_new = false;
		if new.tree.wanted().is_some() {
			let settings = new::settings(&self.root, home);
			while let Some(folder) = new.tree.wanted() {
				let is_git = new.tree.is_git;
				let listing =
					tree::list(&self.root, &folder, is_git, &settings);
				new.tree.take(folder, listing);
			}
			is_new = true;
		}
		is_new |= new.tree.ask_git(&self.root);
		let picked = new.picked();
		if picked != self.picked.0 {
			self.picked = (picked.clone(), Instant::now());
		}
		let is_known = new.size.as_ref().is_some_and(|(of, _)| *of == picked);
		if !is_known
			&& !self.is_measuring
			&& self.picked.1.elapsed() >= SETTLED
			&& !picked.is_empty()
		{
			self.is_measuring = true;
			let (root, home) = (self.root.clone(), self.home.clone());
			let found = self.found.0.clone();
			thread::spawn(move || {
				let size = Size::of(&root, &picked, home.as_deref());
				let _ = found.send(Found::Size(picked, size));
			});
		}
		if is_new {
			self.state.renew();
		}
		is_new
	}

	/// Goes on asking which chats are open, and takes their answers.
	fn look_at_chats(&mut self) -> bool {
		let Some(caller) = &self.caller else {
			let caller = Caller::new(self.handoff.clone(), self.root.clone());
			self.called = (Instant::now(), Instant::now());
			let places = editor::Places::here(self.home.clone());
			let claude = command::claude(&places, &self.root);
			self.state.new.can_start = claude.is_some();
			self.state.new.is_looking = caller.is_ok();
			match caller {
				Ok(caller) => self.caller = Some(caller),
				Err(why) if self.state.notice.is_none() => {
					self.state.done(Done::No(format!("{why}.")));
				}
				Err(_) => {}
			}
			return true;
		};
		if self.called.1.elapsed() >= CALL {
			self.called.1 = Instant::now();
			// The next one may be written again.
			let _ = caller.call();
		}
		let chats = caller.chats(SystemTime::now());
		let mut is_new = self.state.take_chats(chats);
		if self.state.new.is_looking && self.called.0.elapsed() >= ANSWER {
			self.state.stop_looking();
			is_new = true;
		}
		is_new
	}

	/// Sees whether the chat took the review, and takes it back once it had
	/// long enough.
	fn look_at_given(&mut self) -> bool {
		let Some(given) = &self.given else {
			return false;
		};
		let left = self.state.new.left().unwrap_or_default();
		if given.is_taken() {
			self.state.taken();
		} else if left.is_zero() {
			if given.take_back() {
				self.state.taken_back(true);
			} else {
				self.state.taken();
			}
		} else {
			// The seconds that are left are shown.
			return true;
		}
		self.given = None;
		true
	}

	/// Hands a review to a chat.
	fn give(&mut self, chat: &Chat, what: What, is_deep: bool) {
		let given = self
			.caller
			.as_ref()
			.ok_or_else(|| "no chat was asked yet".to_owned())
			.and_then(|caller| caller.give(chat, what, is_deep));
		match given {
			Ok(given) => {
				self.given = Some(given);
				self.state.given(chat.clone());
			}
			Err(why) => {
				self.state
					.done(Done::No(format!("Not handed over: {why}.")));
			}
		}
	}

	/// Copies the command for a review, or has Claude Code be started with it.
	fn command(&mut self, other: Other, what: &What, is_deep: bool) {
		let line = match command::line(what, is_deep, &self.root) {
			Ok(line) => line,
			Err(why) => return self.state.done(Done::No(why)),
		};
		self.state.commanded();
		let places = editor::Places::here(self.home.clone());
		let claude = command::claude(&places, &self.root);
		let done = match (other, claude) {
			(Other::Start, Some(claude)) => {
				self.leaving = Some((claude, line));
				return;
			}
			(Other::Start, None) => {
				Done::No("Claude Code is not there any more.".to_owned())
			}
			(Other::Copy, _) if command::copy(&line) => {
				Done::Yes("Copied. Paste it in a Claude chat.".to_owned())
			}
			(Other::Copy, _) => Done::Yes(
				"Your terminal was asked to copy it. If it did not, select the \
				 command here."
					.to_owned(),
			),
		};
		self.state.done(done);
	}

	/// Leaves the terminal to Claude Code until the person ends it, and takes
	/// it again.
	fn leave_to(
		&mut self,
		terminal: &mut DefaultTerminal,
		claude: &Path,
		line: &str,
	) -> io::Result<()> {
		self.is_away.store(true, Ordering::Relaxed);
		put_back();
		ratatui::try_restore()?;
		let ran = command::start(claude, &self.root, line);
		enable_raw_mode()?;
		execute!(
			stdout(),
			EnterAlternateScreen,
			Clear(ClearType::All),
			EnableMouseCapture,
			EnableBracketedPaste
		)?;
		// Anew, as nothing of what it drew is there. To clear this one would ask
		// the terminal where the cursor is, which not every one answers.
		let new = Terminal::new(CrosstermBackend::new(stdout()))?;
		// The old one is not let go in the ordinary way, as at the view's end.
		mem::forget(mem::replace(terminal, new));
		self.is_away.store(false, Ordering::Relaxed);
		if let Err(why) = ran {
			self.state.done(Done::No(why));
		}
		Ok(())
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
		let (root, home) = (self.reviewed_shown().root, self.home.clone());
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
			Act::Give(chat, what, is_deep) => {
				self.give(chat, what.clone(), *is_deep);
				return true;
			}
			Act::TakeBack => {
				if let Some(given) = self.given.take() {
					if given.take_back() {
						self.state.taken_back(false);
					} else {
						self.state.taken();
					}
				}
				return true;
			}
			Act::Command(other, what, is_deep) => {
				self.command(*other, what, *is_deep);
				return true;
			}
			_ => {}
		}
		let begun = Instant::now();
		let of = match act {
			Act::Settle(about, ..) | Act::Unsettle(about) => &about.review,
			Act::Close(id)
			| Act::Reopen(id)
			| Act::Delete(id)
			| Act::End(id) => id,
			_ => "",
		};
		let run = self.folder_of(of);
		let done = perform(&run, act).unwrap_or_else(|mut why| {
			why.push('.');
			Done::No(why)
		});
		if let (Done::Yes(_), Act::Close(_) | Act::Delete(_), Some(home)) =
			(&done, act, &self.home)
		{
			exact::let_go(&run, home);
		}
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
			is_new |= self.look_at_new();
			if is_new {
				self.look_at_code();
				let mut places = Places::default();
				terminal.draw(|frame| {
					places =
						draw(frame, &self.state, &self.looks, &self.mistakes);
				})?;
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
				// What is shown now may be another finding than the code is of,
				// which is known only once it is drawn.
				is_new = self.look_at_code() | is_other;
			}
			let until = LOOK.saturating_sub(looked.elapsed()).min(WAIT);
			if waiting.is_empty() {
				// Even when there is more to draw at once, a key gets its turn.
				let until = if is_new { NOW } else { until };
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
				if let Some((claude, line)) = self.leaving.take() {
					self.leave_to(terminal, &claude, &line)?;
					waiting.clear();
					break;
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

/// Shows the reviews of the project that `here` is in, in this terminal, until
/// the person quits. `home` is the person's own folder.
///
/// # Errors
/// When this is no terminal, or the terminal fails; it is put back as it was
/// all the same.
pub fn run(
	here: &Path,
	settings_at: PathBuf,
	home: PathBuf,
	is_from_foreman: bool,
) -> io::Result<()> {
	if !io::stdin().is_terminal() || !stdout().is_terminal() {
		return Err(io::Error::other("the view needs a terminal"));
	}
	let root = runs::project_of(here).map_err(io::Error::other)?;
	if root.join(FOLDER).is_symlink() {
		// It would show another project's reviews, and change them.
		let words = format!("{FOLDER} is a link here, which is not followed");
		return Err(io::Error::other(words));
	}
	let is_ended = Arc::new(AtomicBool::new(false));
	let is_away = Arc::new(AtomicBool::new(false));
	let mut running = Running {
		handoff: handoff::folder_in(&home),
		caller: None,
		called: (Instant::now(), Instant::now()),
		given: None,
		is_asking: false,
		picked: (Vec::new(), Instant::now()),
		is_measuring: false,
		found: channel(),
		leaving: None,
		is_away: Arc::clone(&is_away),
		// What is wrong in a setting is told where a review is started.
		place: Kept::own(root.clone()),
		placed: (Instant::now(), false),
		reviewed: HashMap::new(),
		home: Some(home),
		reader: Reader::default(),
		settings: settings_at,
		state: State::new(root.clone(), SystemTime::now(), TimeZone::system()),
		root,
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
	running.state.is_from_foreman = is_from_foreman;
	if let Ok(place) = look_for(&running.root, running.home.as_deref()) {
		running.take_place(place);
	}
	running.look_at_reviews();
	running.look_at_settings();

	let ends = Arc::clone(&is_ended);
	// Being told to stop from outside ends it as `q` does. But a review may be
	// waited for just then, or a key that never comes, as its terminal was
	// closed. Where this cannot be arranged the view still works.
	let _ = ctrlc::set_handler(move || {
		ends.store(true, Ordering::Relaxed);
		// Claude Code has the terminal, and is told by itself; the view ends
		// after it.
		if is_away.load(Ordering::Relaxed) {
			return;
		}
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
	// closed it cannot, and to say so there would bring the program down, with
	// a review that waits for its chat not taken back.
	mem::forget(terminal);
	shown.and(restored)
}
