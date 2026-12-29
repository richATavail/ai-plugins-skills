//! The view as a screen: reading the reviews when they change, doing what the
//! keys and the mouse ask, and drawing. It can be run in a terminal of its own
//! or by another program, which owns the terminal.

use std::{
	collections::HashMap,
	env, fs, io,
	path::{Path, PathBuf},
	process::Command,
	rc::Rc,
	sync::mpsc::{Receiver, Sender, channel},
	thread,
	time::{Duration, Instant, SystemTime},
};

use jiff::tz::TimeZone;
use ratatui::{
	Frame,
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
	code::Code,
	command,
	draw::{Places, draw},
	looks::{Looks, Mistake, as_text},
	new::{self, Changes, Kind, Other, Picked, Size},
	reviews::Reader,
	state::{
		About, Act, Done, Key, Mode, Over, Place, SURPRISE, State, Verdict,
	},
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

/// The longest it goes without a turn, so that being told to end is noticed.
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

/// How soon the second click of a double one follows the first.
const DOUBLE: Duration = Duration::from_millis(500);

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
///
/// Of `every` worktree they are looked for also where each keeps its own.
fn look_for(
	root: &Path,
	home: Option<&Path>,
	every: bool,
) -> Result<(Kept, Vec<String>), String> {
	let mut place = Kept::of(root, home)?;
	if every {
		place.span();
	}
	let mut known = place.known();
	if every && known.is_empty() {
		known = place.every();
	}
	let worktrees = known.iter().map(|one| told(one)).collect();
	Ok((place, worktrees))
}

/// Does what the person asked to the review in `run`, and says what came of it.
fn perform(run: &Path, act: &Act) -> Result<Done, String> {
	let now = SystemTime::now();
	let yes = |words: &str| Done::Yes(words.to_owned());
	Ok(match act {
		// These are done elsewhere.
		Act::Quit
		| Act::Copy(_)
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

/// The screen of a project's reviews.
pub struct ReviewsScreen {
	/// The project's folder, whose reviews are shown.
	project: PathBuf,
	/// The folder that a review begun here is of: the project's, or one of its
	/// worktrees.
	root: PathBuf,
	/// Whether it is a part of another program's view.
	is_built_in: bool,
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
	/// The command to start Claude Code with, in this terminal.
	leaving: Option<Command>,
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
	/// Since when the line of keys has been as it is.
	keys_still: Instant,
	/// When which option was last clicked.
	chosen: Option<(Instant, usize)>,
	/// When the files were last looked at.
	looked: Instant,
}

impl ReviewsScreen {
	/// A screen of the reviews of the project that `here` is in, which has read
	/// all there is. `home` is the person's own folder.
	///
	/// One that `is_built_in` is a part of another program's view: it shows
	/// the reviews of all the project's worktrees, wherever each keeps them, and
	/// what leaves it only goes back there.
	///
	/// # Errors
	/// When the folder cannot be looked at, or its reviews are another
	/// project's.
	pub fn new(
		here: &Path,
		settings_at: PathBuf,
		home: PathBuf,
		is_built_in: bool,
	) -> io::Result<Self> {
		let root = runs::project_of(here).map_err(io::Error::other)?;
		if root.join(FOLDER).is_symlink() {
			// It would show another project's reviews, and change them.
			let words =
				format!("{FOLDER} is a link here, which is not followed");
			return Err(io::Error::other(words));
		}
		let mut screen = Self {
			handoff: handoff::folder_in(&home),
			caller: None,
			called: (Instant::now(), Instant::now()),
			given: None,
			is_asking: false,
			picked: (Vec::new(), Instant::now()),
			is_measuring: false,
			found: channel(),
			leaving: None,
			// What is wrong in a setting is told where a review is started.
			place: Kept::own(root.clone()),
			placed: (Instant::now(), false),
			reviewed: HashMap::new(),
			home: Some(home),
			reader: Reader::default(),
			settings: settings_at,
			state: State::new(
				root.clone(),
				SystemTime::now(),
				TimeZone::system(),
			),
			project: root.clone(),
			root,
			is_built_in,
			looks: Looks::default(),
			mistakes: Vec::new(),
			settings_seen: None,
			told: channel(),
			places: Places::default(),
			still: Instant::now(),
			pressed: None,
			pressed_key: None,
			opening: None,
			marking: Marking::default(),
			is_in_field: false,
			clip: clip::copy,
			keys_still: Instant::now(),
			chosen: None,
			looked: Instant::now(),
		};
		screen.state.is_from_foreman = is_built_in;
		let home = screen.home.as_deref();
		if let Ok(place) = look_for(&screen.project, home, is_built_in) {
			screen.take_place(place);
		}
		screen.look_at_reviews();
		screen.look_at_settings();
		Ok(screen)
	}

	/// Has it say that leaving leads to foreman's view, which opened it and
	/// waits.
	pub(super) const fn comes_from_foreman(&mut self) {
		self.state.is_from_foreman = true;
	}

	/// Shows the list of reviews with only these of them, by their IDs, until
	/// the person asks for all; `None` shows all.
	///
	/// A review that is begun from now on is of the worktree `begins_in`, and
	/// else of the project's own folder. Text that was being typed is put aside
	/// for the finding that it was typed for.
	pub fn show_only(
		&mut self,
		reviews: Option<Vec<String>>,
		begins_in: Option<&Path>,
	) {
		self.look_at_reviews();
		let root = begins_in
			.and_then(|folder| runs::project_of(folder).ok())
			.unwrap_or_else(|| self.project.clone());
		self.state.come_to(reviews, &root, root != self.project);
		if root != self.root {
			self.root = root;
			// What is still being looked up is of the other folder.
			self.found = channel();
			(self.is_asking, self.is_measuring) = (false, false);
			self.placed.1 = false;
		}
		(self.caller, self.given) = (None, None);
	}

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
		if is_asking || asked.elapsed() < PLACE || !self.project.is_dir() {
			return;
		}
		self.placed = (Instant::now(), true);
		let (root, home) = (self.project.clone(), self.home.clone());
		let (found, every) = (self.found.0.clone(), self.is_built_in);
		thread::spawn(move || {
			let place = look_for(&root, home.as_deref(), every);
			// The view may have ended meanwhile.
			let _ = found.send(Found::Where(place));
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
				root: self.project.clone(),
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

	/// Takes what was looked up beside the view. Returns whether anything was.
	fn take_found(&mut self) -> bool {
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
		is_new
	}

	/// Looks up what the screens of a new review need, and how far the handing
	/// over is. Returns whether anything is another than before.
	fn look_at_new(&mut self) -> bool {
		let mut is_new = false;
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
				self.leaving = Some(command::start(&claude, &self.root, &line));
				return;
			}
			(Other::Start, None) => {
				Done::No("Claude Code is not there any more.".to_owned())
			}
			(Other::Copy, _) if (self.clip)(&line) => {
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
			Act::Copy(text) => {
				self.copy(text);
				return true;
			}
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
		let beside = [self.places.detail, self.places.code_text];
		let is_beside = beside.iter().flatten().any(|it| it.contains(at));
		(is_beneath || is_beside)
			&& self.option_at(at).is_none()
			&& self.key_at(at).is_none()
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
		let done = self.marking.mouse(event, has_words, || state.texts());
		if done == Marked::Nothing {
			return false;
		}
		// It is no click on what was there.
		(self.pressed, self.pressed_key) = (None, None);
		self.opening = None;
		if let Marked::Copy(text) = done {
			self.copy(&text);
		}
		true
	}

	/// Takes what the mouse did, on what is under it, and returns what is to be
	/// done.
	fn mouse(&mut self, event: MouseEvent) -> Option<Act> {
		if self.mark(event) {
			return None;
		}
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
		self.opening = None;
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
			let selected = self.state.selected;
			let is_picking = self.state.is_picking();
			match self.row_at(at) {
				Some(row) if row != selected || is_picking => {
					self.state.click(row);
				}
				Some(_) => {
					self.opening = Some((at, self.state.selected_key()));
				}
				None => {}
			}
		}
	}

	/// The row at this place of the list.
	fn row_at(&self, at: Position) -> Option<usize> {
		let list = self.places.list;
		let line = usize::from(at.y.checked_sub(list.y)?);
		let row = self.places.rows.get(line).filter(|_| list.contains(at));
		row.copied().flatten()
	}

	/// Takes the button let go on the row that it was pressed on, which was
	/// selected then: a click goes into it.
	fn go_in(&mut self, at: Position) {
		let Some((from, before)) = self.opening.take() else {
			return;
		};
		let row = self.row_at(at);
		let is_it = from.y == at.y
			&& from.x.abs_diff(at.x) <= 1
			&& self.state.selected_key() == before;
		if let Some(row) =
			row.filter(|row| is_it && *row == self.state.selected)
		{
			self.state.click(row);
		}
	}

	/// Takes the button let go here, and answers with the option it was pressed
	/// on: not when it was dragged, as over text to select it, nor when the
	/// options have moved since.
	fn release(&mut self, at: Position) -> Option<Act> {
		if let Some(key) = self.pressed_key.take() {
			return self.release_key(at, &key);
		}
		let Some((when, from, option)) = self.pressed.take() else {
			self.go_in(at);
			return None;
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
	/// second may have been made while a review was waited for.
	fn leave_out(&mut self, begun: Instant) {
		if let Some((when, _)) = &mut self.chosen {
			*when += begun.elapsed();
		}
	}
}

impl Screen for ReviewsScreen {
	fn turn(&mut self, is_shown: bool) -> bool {
		let mut is_new = false;
		if self.looked.elapsed() >= LOOK {
			self.looked = Instant::now();
			// The number of what is open goes by the time as well: a reviewer that
			// says nothing for long is no longer at work.
			is_new |= self.look_at_time();
			is_new |= self.look_at_reviews();
			if is_shown {
				is_new |= self.look_at_code();
				is_new |= self.look_at_settings();
			}
			self.leave_out(self.looked);
		}
		while let Ok(done) = self.told.1.try_recv() {
			// What was said since is newer than this.
			if !self.state.is_writing() {
				self.state.done(done);
				is_new = true;
			}
		}
		is_new |= self.take_found();
		if is_shown {
			is_new |= self.look_at_new();
		} else if self.given.is_some() {
			// Its time runs out all the same.
			is_new |= self.look_at_given();
		}
		is_new
	}

	fn take(&mut self, event: Event) -> Want {
		let told = self.state.notice.clone();
		if is_begun(&event) {
			self.state.is_refused = false;
		}
		let act = match event {
			// Windows reports a key's release as well.
			Event::Key(key) if key.kind != KeyEventKind::Release => {
				let text = self.marking.text(&self.state.texts());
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
		if let Some(claude) = self.leaving.take() {
			return Want::Lend(Box::new(claude));
		}
		// What an act came to is drawn before the next key can take it away.
		if self.state.notice == told {
			Want::Stay
		} else {
			Want::Pause
		}
	}

	fn draw(&mut self, frame: &mut Frame<'_>, area: Rect) -> bool {
		self.look_at_code();
		let places =
			draw(frame, area, &self.state, &self.looks, &self.mistakes);
		let parts = [
			Some(places.list),
			places.detail.map(|it| set_in(it, 2)),
			places.code_text,
		];
		let is_there = !matches!(self.state.mode, Mode::Help | Mode::Sums);
		let parts = parts.into_iter().flatten().filter(|_| is_there);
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
		// What is shown now may be another finding than the code is of, which is
		// known only once it is drawn.
		self.look_at_code() | is_other
	}

	fn patience(&self) -> Duration {
		LOOK.saturating_sub(self.looked.elapsed())
			.min(WAIT)
			.max(NOW)
	}

	fn is_writing(&self) -> bool {
		self.state.is_writing()
	}

	fn has_marked(&self) -> bool {
		self.marking.is_any() || self.state.marked_text().is_some()
	}

	fn unsent(&self) -> Vec<Unsent> {
		self.state.unsent(&told(&self.project))
	}

	fn open_count(&self) -> Option<usize> {
		Some(self.state.open_count())
	}

	fn is_back(&mut self, came: Result<(), String>) {
		if let Err(why) = came {
			self.state.done(Done::No(format!("Claude Code {why}")));
		}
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
	use std::process::Command;

	use ratatui::{
		Terminal,
		backend::TestBackend,
		buffer::Buffer,
		crossterm::event::{KeyCode, KeyModifiers},
	};
	use serde_json::json;
	use tempfile::TempDir;

	use super::*;
	use crate::view::state::Mode;

	/// The reviews that there are: one of the main checkout and two of a
	/// worktree that lies within it, each kept where it is of.
	const RUNS: [(&str, &str); 3] = [
		("20260104T120000Z-aaa", ""),
		("20260105T120000Z-bbb", "trees/retry"),
		("20260106T120000Z-ccc", "trees/retry"),
	];

	/// A project with those reviews, and the person's own folder beside it.
	fn project() -> (TempDir, PathBuf) {
		let folder = tempfile::tempdir().expect("a folder can be made");
		let root = folder.path().canonicalize().expect("it is there");
		// Without what Windows puts before a resolved path.
		let project = crate::path::plain(&root).join("harbor-app");
		fs::create_dir_all(&project).expect("it is made");
		let git = |arguments: &[&str]| {
			let ran = Command::new("git")
				.args(["-c", "user.name=t", "-c", "user.email=t@t.invalid"])
				.args(arguments)
				.current_dir(&project)
				.output()
				.expect("git runs");
			assert!(ran.status.success(), "{arguments:?}");
		};
		git(&["init", "-q", "-b", "main", "--template="]);
		git(&["commit", "-q", "--allow-empty", "-m", "x"]);
		git(&["worktree", "add", "-q", "trees/retry", "-b", "retry"]);
		for (id, tree) in RUNS {
			let run = project.join(tree).join(FOLDER).join(id);
			fs::create_dir_all(&run).expect("it is made");
			let facts = json!({
				"run_id": id, "variant": "generic", "review": "blind",
				"mode": "base", "scope": format!("what {id} is of"),
				"base_commit": "", "reviewer_model": "m",
				"goal_source": "none", "state": "complete",
			});
			let finding = json!({
				"id": "D1-1", "severity": "high", "dimension": "d",
				"file": "a.rs", "line": 1, "summary": "A slip",
				"failure_scenario": "It fails.", "verdict": "confirmed",
				"status": "open",
			});
			for (name, text) in [
				("run.json", facts.to_string()),
				("findings.jsonl", format!("{finding}\n")),
				("checks.jsonl", String::new()),
			] {
				fs::write(run.join(name), text).expect("it is written");
			}
		}
		(folder, project)
	}

	/// A screen of that project.
	fn screen(project: &Path, is_built_in: bool) -> ReviewsScreen {
		let home = project.with_file_name("home");
		let settings = home.join("view.toml");
		ReviewsScreen::new(project, settings, home, is_built_in)
			.expect("it can be shown")
	}

	/// Draws it into a part of a window that is full of dots, as often as it
	/// asks for.
	fn show(
		screen: &mut ReviewsScreen,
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

	/// The lines of a window of the usual size that it has for itself.
	fn alone(screen: &mut ReviewsScreen) -> String {
		let window = show(screen, (110, 40), Rect::new(0, 0, 110, 40));
		lines(&window).join("\n")
	}

	/// Presses a key.
	fn press(screen: &mut ReviewsScreen, code: KeyCode) -> Want {
		screen.take(Event::Key(KeyEvent::from(code)))
	}

	#[test]
	fn it_draws_only_within_its_area() {
		let (_folder, project) = project();
		let mut screen = screen(&project, true);
		let area = Rect::new(4, 3, 90, 26);
		let window = show(&mut screen, (100, 32), area);
		for y in 0..32 {
			for x in 0..100 {
				let is_within = area.contains(Position::new(x, y));
				let is_left = window[(x, y)].symbol() == "·";
				assert!(is_within || is_left, "at {x}, {y}");
			}
		}
		let all = lines(&window);
		assert!(all[3].contains("harbor-app"), "{all:#?}");
		let (before, _) = all[28].split_once("? help").expect("it is there");
		// The keys take a click once they have been there for a moment.
		screen.keys_still = Instant::now()
			.checked_sub(DOUBLE)
			.expect("the computer runs for longer");
		for kind in [
			MouseEventKind::Down(MouseButton::Left),
			MouseEventKind::Up(MouseButton::Left),
		] {
			screen.take(Event::Mouse(MouseEvent {
				kind,
				column: u16::try_from(before.chars().count()).expect("small"),
				row: 28,
				modifiers: KeyModifiers::NONE,
			}));
		}
		assert_eq!(screen.state.mode, Mode::Help);
	}

	#[test]
	fn what_is_typed_outlives_a_window_too_small() {
		let (_folder, project) = project();
		let mut screen = screen(&project, true);
		alone(&mut screen);
		press(&mut screen, KeyCode::Enter);
		alone(&mut screen);
		press(&mut screen, KeyCode::Char('2'));
		assert!(screen.is_writing(), "{:?}", screen.state.notice);
		screen.take(Event::Paste("it cannot happen".to_owned()));
		let small = show(&mut screen, (12, 4), Rect::new(0, 1, 12, 3));
		assert!(lines(&small)[1].starts_with("Too small"), "{small:?}");
		press(&mut screen, KeyCode::Char('!'));
		let again = alone(&mut screen);
		assert!(again.contains("it cannot happen!"), "{again}");
		let of_it = [Unsent {
			project: told(&project),
			of: format!("D1-1 of the review {}", RUNS[2].0),
		}];
		assert_eq!(screen.unsent(), of_it);
		// Sent elsewhere from outside, it is kept for what it was typed for.
		screen.show_only(None, None);
		assert!(!screen.is_writing());
		assert_eq!(screen.unsent(), of_it);
	}

	/// The next character goes where the click was, also in a view that begins
	/// further down in its window.
	#[test]
	fn a_click_in_a_field_goes_there() {
		let (_folder, project) = project();
		let mut screen = screen(&project, true);
		let area = Rect::new(4, 2, 100, 36);
		show(&mut screen, (110, 40), area);
		press(&mut screen, KeyCode::Enter);
		show(&mut screen, (110, 40), area);
		press(&mut screen, KeyCode::Char('2'));
		screen.take(Event::Paste("it cannot happen\nat all".to_owned()));
		let window = lines(&show(&mut screen, (110, 40), area));
		let found = window.iter().enumerate().find_map(|(y, line)| {
			let before = line.split_once("cannot happen")?.0;
			Some((before.chars().count(), y))
		});
		let (x, y) = found.expect("it is shown");
		screen.take(Event::Mouse(MouseEvent {
			kind: MouseEventKind::Down(MouseButton::Left),
			column: u16::try_from(x).expect("small"),
			row: u16::try_from(y).expect("small"),
			modifiers: KeyModifiers::NONE,
		}));
		press(&mut screen, KeyCode::Char('!'));
		let window = lines(&show(&mut screen, (110, 40), area)).join("\n");
		assert!(window.contains("it !cannot happen"), "{window}");
	}

	/// Alone it shows those of the checkout it is started in, as that keeps its
	/// own.
	#[test]
	fn built_in_it_shows_the_reviews_of_every_worktree() {
		let (_folder, project) = project();
		let mut own = screen(&project, false);
		assert_eq!((own.state.rows.len(), own.open_count()), (1, Some(1)));
		let mut all = screen(&project, true);
		assert_eq!((all.state.rows.len(), all.open_count()), (3, Some(3)));
		assert!(alone(&mut all).contains("retry"));
		assert!(!alone(&mut own).contains("retry"));
		assert!(matches!(press(&mut all, KeyCode::Esc), Want::Leave));
		assert!(matches!(press(&mut own, KeyCode::Esc), Want::Stay));
	}

	#[test]
	fn one_piece_reviews_only_and_all_again() {
		let (_folder, project) = project();
		let tree = project.join("trees/retry");
		let mut screen = screen(&project, true);
		let own = vec![RUNS[1].0.to_owned()];
		screen.show_only(Some(own), Some(&tree));
		let shown = alone(&mut screen);
		assert_eq!(screen.state.rows.len(), 1, "{shown}");
		assert!(shown.contains(&format!("what {} is of", RUNS[1].0)));
		assert!(shown.contains("a all reviews"), "{shown}");
		assert!(shown.contains("1 open"), "{shown}");
		// The number of the tab is the project's all the same.
		assert_eq!(screen.open_count(), Some(3));
		// A new one is of the piece's worktree, and that is said.
		press(&mut screen, KeyCode::Char('n'));
		assert_eq!(screen.root, tree);
		assert!(alone(&mut screen).contains("new review of retry"));
		press(&mut screen, KeyCode::Char('u'));
		press(&mut screen, KeyCode::Char('a'));
		let shown = alone(&mut screen);
		assert_eq!(screen.state.rows.len(), 3, "{shown}");
		assert!(!shown.contains("a all reviews"), "{shown}");
		// Without a piece it is of the project's own folder again.
		screen.show_only(None, None);
		press(&mut screen, KeyCode::Char('n'));
		assert_eq!(screen.root, project);
		assert!(!alone(&mut screen).contains("new review of"));
	}

	#[test]
	fn a_piece_without_a_review_says_how_to_begin_one() {
		let (_folder, project) = project();
		let mut screen = screen(&project, true);
		screen.show_only(Some(Vec::new()), None);
		let shown = alone(&mut screen);
		assert!(shown.contains("Nothing here was reviewed yet."), "{shown}");
	}

	/// Whoever shows it in a tab tells the number of what is open there.
	#[test]
	fn what_is_open_is_counted_while_it_is_not_shown() {
		let (_folder, project) = project();
		let mut screen = screen(&project, true);
		assert_eq!(screen.open_count(), Some(3));
		let ago = |by: Duration| Instant::now().checked_sub(by).expect("later");
		let mut until = |count: usize| {
			let since = Instant::now();
			while screen.open_count() != Some(count) {
				assert!(since.elapsed().as_secs() < 20, "it is not {count}");
				(screen.placed.0, screen.looked) =
					(ago(PLACE * 2), ago(LOOK * 2));
				screen.turn(false);
				thread::sleep(Duration::from_millis(20));
			}
		};
		let asked = ["worktree", "add", "-q", "trees/new", "-b", "new"];
		let ran = Command::new("git")
			.args(asked)
			.current_dir(&project)
			.output();
		assert!(ran.expect("git runs").status.success());
		let run = project.join("trees/new").join(FOLDER);
		let run = run.join("20260107T120000Z-ddd");
		fs::create_dir_all(&run).expect("it is made");
		let from = project.join("trees/retry").join(FOLDER).join(RUNS[1].0);
		for name in ["findings.jsonl", "checks.jsonl"] {
			fs::write(run.join(name), "").expect("it is written");
		}
		let facts = fs::read_to_string(from.join("run.json")).expect("text");
		let facts = facts.replace("complete", "running");
		fs::write(run.join("run.json"), facts).expect("it is written");
		until(4);
		for name in ["run.json", "findings.jsonl", "checks.jsonl"] {
			let file = fs::File::options().write(true).open(run.join(name));
			let then = SystemTime::now() - Duration::from_hours(72);
			file.and_then(|it| it.set_modified(then))
				.expect("it is set");
		}
		until(3);
	}
}
