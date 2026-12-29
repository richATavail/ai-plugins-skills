//! What a tool's screen has to do so that it can be shown in a terminal of its
//! own, or as one of several in another program.
//!
//! The screen has its state, takes what the person does, looks for news and
//! draws into the part of the window that it is given. Whoever runs it owns
//! the terminal: its modes, its signals, and what happens on a panic, which a
//! program can arrange for only once. So a [`Screen`] never touches the
//! terminal, and asks for what it needs with a [`Want`].

pub mod clip;
pub mod palette;
pub mod select;
pub mod settings;

use std::{collections::VecDeque, io, process::Command, time::Duration};

use ratatui::{
	Frame,
	crossterm::event::{
		self, Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton,
		MouseEvent, MouseEventKind,
	},
	layout::Rect,
};

/// How long is waited for what is there already. Without any time at all
/// nothing is looked for.
pub const NOW: Duration = Duration::from_millis(1);

/// How soon the next key of a paste follows the last.
const PASTE: Duration = Duration::from_millis(15);

/// A tool's screen, run by a program that owns the terminal.
///
/// It is given turns by [`turn`](Self::turn), and drawn when one of its calls
/// says so. What the terminal reports comes one event at a time, from a
/// [`Waiting`].
pub trait Screen {
	/// Looks for news, as often as it needs to. One that is not shown keeps
	/// only [`open_count`](Self::open_count) current. Returns whether
	/// anything is to be drawn anew.
	fn turn(&mut self, is_shown: bool) -> bool;

	/// Takes one thing that the terminal reports, and says what it wants of
	/// whoever runs it.
	fn take(&mut self, event: Event) -> Want;

	/// Draws into this part of the window, and nowhere else. Returns whether
	/// it has to be drawn once more at once, as when it learned only by
	/// drawing how much fits.
	fn draw(&mut self, frame: &mut Frame<'_>, area: Rect) -> bool;

	/// For how long it can do without a turn.
	fn patience(&self) -> Duration;

	/// Whether the person is typing in a field, where every character is
	/// text.
	fn is_writing(&self) -> bool;

	/// Whether text is marked, which Ctrl-C then copies: whoever runs it does
	/// not end by that key meanwhile.
	fn has_marked(&self) -> bool;

	/// What was typed and is neither sent nor thrown away.
	fn unsent(&self) -> Vec<Unsent>;

	/// How much is open there for the person; `None` while that is not known.
	fn open_count(&self) -> Option<usize>;

	/// Hears that it has the terminal again after a [`Want::Lend`], and why
	/// the program could not be run if it could not.
	fn is_back(&mut self, came: Result<(), String>);
}

/// Something that the person typed and did not send.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Unsent {
	/// The folder of the project that it belongs to.
	pub project: String,
	/// What it was typed for, in a few words such as an item's name.
	pub of: String,
}

/// What a screen wants after it took an event.
#[derive(Debug)]
pub enum Want {
	/// To go on.
	Stay,
	/// To be drawn before it is given another event, so that the person sees
	/// what came of this one.
	Pause,
	/// To be left.
	Leave,
	/// To have this program run in the terminal until it ends.
	Lend(Box<Command>),
}

/// Whether something may be drawn otherwise after this. The terminal reports
/// every movement of the mouse, which screens go by only while the left button
/// is down, to mark text.
#[must_use]
pub const fn is_seen(event: &Event) -> bool {
	!matches!(
		event,
		Event::Mouse(MouseEvent {
			kind: MouseEventKind::Moved
				| MouseEventKind::Drag(
					MouseButton::Right | MouseButton::Middle
				),
			..
		})
	)
}

/// Whether the person does something new with this, and does not only let go of
/// a key or a button.
#[must_use]
pub fn is_begun(event: &Event) -> bool {
	match event {
		Event::Key(key) => key.kind != KeyEventKind::Release,
		Event::Mouse(mouse) => {
			is_seen(event)
				&& !matches!(
					mouse.kind,
					MouseEventKind::Up(_) | MouseEventKind::Drag(_)
				)
		}
		_ => false,
	}
}

/// Whether this is a click, or either half of one, which is for what is on the
/// screen.
const fn is_click(event: &Event) -> bool {
	matches!(
		event,
		Event::Mouse(MouseEvent {
			kind: MouseEventKind::Down(_) | MouseEventKind::Up(_),
			..
		})
	)
}

/// Whether this is a key pressed, and not only let go.
fn is_press(event: &Event) -> bool {
	matches!(event, Event::Key(key) if key.kind != KeyEventKind::Release)
}

/// Whether this is Enter pressed.
fn is_enter(event: &Event) -> bool {
	is_press(event)
		&& matches!(event, Event::Key(key) if key.code == KeyCode::Enter)
}

/// Whether the terminal was closed on its other side. It still says that it is
/// one, and reading from it gives nothing as if no key were pressed.
#[cfg(unix)]
fn is_gone() -> bool {
	use rustix::event::{PollFd, PollFlags, Timespec, poll};
	let stdin = io::stdin();
	let mut asked = [PollFd::new(&stdin, PollFlags::IN)];
	let at_once = Timespec::default();
	poll(&mut asked, Some(&at_once)).is_ok()
		&& asked[0].revents().contains(PollFlags::HUP)
}

/// Whether the terminal was closed: Windows ends all that ran in it.
#[cfg(not(unix))]
const fn is_gone() -> bool {
	false
}

/// What the terminal reported and no screen has taken yet.
#[derive(Debug, Default)]
pub struct Waiting(VecDeque<Event>);

impl Waiting {
	/// Whether nothing waits.
	#[must_use]
	pub fn is_empty(&self) -> bool {
		self.0.is_empty()
	}

	/// Adds all that the terminal has reported by now. Where that is nothing,
	/// the first thing is waited for, for as long as this.
	///
	/// # Errors
	/// When the terminal cannot be read, or is there no longer. Whoever closes
	/// its window mostly has the program told to end, but not always; and one
	/// that is gone gives nothing at once, for ever, so that waiting for it
	/// would keep the computer busy.
	pub fn gather(&mut self, patience: Duration) -> io::Result<()> {
		if is_gone() {
			return Err(io::Error::other("its terminal was closed"));
		}
		let mut patience = patience;
		while event::poll(patience)? {
			self.0.push_back(event::read()?);
			patience = NOW;
		}
		Ok(())
	}

	/// The next event for the screen, as long as there is one that it can
	/// take. Before all `is_drawn`, a click stays where it is: what lies where
	/// is known only of what is on the screen.
	///
	/// While the person `is_writing` on Windows, where a paste comes as keys,
	/// an Enter with more keys right after it breaks the line. The first line
	/// of what is pasted is not to be sent by itself.
	///
	/// # Errors
	/// When the terminal cannot be read.
	pub fn next(
		&mut self,
		is_drawn: bool,
		is_writing: bool,
	) -> io::Result<Option<Event>> {
		let has_paste_of_keys = cfg!(windows) && is_writing;
		self.next_with(is_drawn, has_paste_of_keys, |waiting| {
			waiting.gather(PASTE)
		})
	}

	/// The next event, as [`next`](Self::next) gives it. Whether an Enter may be
	/// part of a paste is said, and `more` adds what comes right after it.
	fn next_with(
		&mut self,
		is_drawn: bool,
		has_paste_of_keys: bool,
		more: impl FnOnce(&mut Self) -> io::Result<()>,
	) -> io::Result<Option<Event>> {
		if !is_drawn && self.0.front().is_some_and(is_click) {
			return Ok(None);
		}
		let Some(mut event) = self.0.pop_front() else {
			return Ok(None);
		};
		if has_paste_of_keys && is_enter(&event) {
			if !self.0.iter().any(is_press) {
				more(self)?;
			}
			// As it does with Alt held.
			if self.0.iter().any(is_press)
				&& let Event::Key(key) = &mut event
			{
				key.modifiers = KeyModifiers::ALT;
			}
		}
		Ok(Some(event))
	}

	/// Forgets all of it, as after another program had the terminal: it was
	/// not meant for what is shown now.
	pub fn clear(&mut self) {
		self.0.clear();
	}
}

#[cfg(test)]
mod tests {
	use ratatui::crossterm::event::KeyEvent;

	use super::*;

	/// A key pressed.
	fn key(code: KeyCode) -> Event {
		Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
	}

	/// Something done with the mouse.
	fn mouse(kind: MouseEventKind) -> Event {
		Event::Mouse(MouseEvent {
			kind,
			column: 3,
			row: 4,
			modifiers: KeyModifiers::NONE,
		})
	}

	/// All of these, waiting.
	fn waiting<const N: usize>(events: [Event; N]) -> Waiting {
		Waiting(events.into())
	}

	#[test]
	fn a_click_waits_until_all_is_drawn() {
		let down = mouse(MouseEventKind::Down(MouseButton::Left));
		let up = mouse(MouseEventKind::Up(MouseButton::Left));
		for click in [down, up] {
			let mut all = waiting([click.clone(), key(KeyCode::Down)]);
			assert_eq!(all.next(false, false).unwrap(), None);
			// Nor does what came after it pass it.
			assert_eq!(all.next(false, false).unwrap(), None);
			assert_eq!(all.next(true, false).unwrap(), Some(click));
			let next = all.next(false, false).unwrap();
			assert_eq!(next, Some(key(KeyCode::Down)));
			assert!(all.is_empty());
		}
		// The wheel is for what is under it whenever that is drawn.
		let wheel = mouse(MouseEventKind::ScrollDown);
		let mut all = waiting([wheel.clone()]);
		assert_eq!(all.next(false, false).unwrap(), Some(wheel));
	}

	#[test]
	fn a_paste_of_keys_sends_nothing() {
		let enter = key(KeyCode::Enter);
		let broken =
			Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT));
		let none = |_: &mut Waiting| Ok(());
		// More is there already.
		let mut all = waiting([enter.clone(), key(KeyCode::Char('a'))]);
		let next = all.next_with(true, true, none).unwrap();
		assert_eq!(next, Some(broken.clone()));
		// More comes right after.
		let mut all = waiting([enter.clone()]);
		let more = |all: &mut Waiting| {
			all.0.push_back(key(KeyCode::Char('a')));
			Ok(())
		};
		let next = all.next_with(true, true, more).unwrap();
		assert_eq!(next, Some(broken));
		// Its own release, which Windows reports too, is no more.
		let mut release = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
		release.kind = KeyEventKind::Release;
		let mut all = waiting([enter.clone(), Event::Key(release)]);
		let next = all.next_with(true, true, none).unwrap();
		assert_eq!(next, Some(enter.clone()));
		// Where nothing is typed, or a paste comes as one, it stays as it is.
		let mut all = waiting([enter.clone(), key(KeyCode::Char('a'))]);
		let next = all.next_with(true, false, none).unwrap();
		assert_eq!(next, Some(enter));
	}

	#[test]
	fn keys_come_in_their_order() {
		let codes = [KeyCode::Char('a'), KeyCode::Enter, KeyCode::Char('b')];
		let mut all = waiting(codes.map(key));
		for code in codes {
			assert_eq!(all.next(false, false).unwrap(), Some(key(code)));
		}
		assert_eq!(all.next(true, false).unwrap(), None);
		let mut all = waiting(codes.map(key));
		all.clear();
		assert!(all.is_empty());
	}

	#[test]
	fn what_is_let_go_or_only_moved_begins_nothing() {
		let moved = mouse(MouseEventKind::Moved);
		assert!(!is_seen(&moved) && !is_begun(&moved));
		let up = mouse(MouseEventKind::Up(MouseButton::Left));
		assert!(is_seen(&up) && !is_begun(&up));
		let drag = mouse(MouseEventKind::Drag(MouseButton::Left));
		assert!(is_seen(&drag) && !is_begun(&drag));
		let down = mouse(MouseEventKind::Down(MouseButton::Left));
		assert!(is_begun(&down) && is_begun(&key(KeyCode::Enter)));
		assert!(is_seen(&Event::Resize(80, 24)));
	}
}
