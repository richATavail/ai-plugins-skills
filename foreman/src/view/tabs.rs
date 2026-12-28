//! The tools whose screens are a part of this view, each in a tab of its own,
//! and the line at the top that names them.
//!
//! A screen is made when its tab is first shown, and kept with all that is
//! typed and selected in it, for each project by itself. One that fails takes
//! nothing down with it: its tab says what happened, and makes it anew.

use std::{
	collections::BTreeMap,
	path::{Path, PathBuf},
	time::{Duration, Instant},
};

use adversarial_review::view::ReviewsScreen;
use ledger_pane::view::LedgerScreen;
use ratatui::{
	Frame,
	crossterm::event::{Event, KeyCode, KeyEventKind},
	layout::Rect,
};
use tool_screen::{Screen, Unsent, Want};

use super::{
	looks::{Looks, Tag},
	paint::{self, Row, part},
	wrap::{width, wrap},
};
use crate::{
	fault::guarded, link, project::name as project_name, settings::Settings,
	state::State,
};

/// How long a key does nothing on a page that took a screen's place while the
/// person was typing there.
const SURPRISE: Duration = Duration::from_millis(700);

/// A tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum At {
	/// This program's own view.
	Foreman,
	/// The ledger.
	Ledger,
	/// The reviews.
	Reviews,
}

impl At {
	/// What its tab is called.
	const fn name(self) -> &'static str {
		match self {
			Self::Foreman => "foreman",
			Self::Ledger => "Ledger",
			Self::Reviews => "Reviews",
		}
	}
}

/// What a tool's screen is to show when the person comes to it from a row of
/// this view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum To {
	/// An item of the ledger.
	Item {
		/// Its name there.
		name: String,
		/// The topic to show it in.
		topic: Option<String>,
	},
	/// Some reviews and no others.
	Reviews {
		/// Their IDs.
		ids: Vec<String>,
		/// The worktree that one begun from there is of.
		folder: PathBuf,
	},
}

/// A tool's screen with what this view needs of it besides.
pub(crate) trait Shown {
	/// The screen.
	fn screen(&self) -> &dyn Screen;

	/// The screen, to change it.
	fn screen_mut(&mut self) -> &mut dyn Screen;

	/// Goes to what the person came for.
	fn come(&mut self, to: &To);

	/// Whether its record has a form that only the tool's own program knows.
	fn has_other_form(&self) -> bool {
		false
	}

	/// What was typed there and not sent: what it is for, and the text.
	fn typed(&self) -> Vec<(String, String)> {
		Vec::new()
	}

	/// How many answers are held there, to be sent together.
	fn held_count(&self) -> u32 {
		0
	}

	/// Sends them, or says why they were not.
	fn send_held(&mut self) -> Result<(), String> {
		Ok(())
	}
}

impl Shown for LedgerScreen {
	fn screen(&self) -> &dyn Screen {
		self
	}

	fn screen_mut(&mut self) -> &mut dyn Screen {
		self
	}

	fn come(&mut self, to: &To) {
		if let To::Item { name, topic } = to {
			self.show(name, topic.as_deref());
		}
	}

	fn has_other_form(&self) -> bool {
		self.has_other_form()
	}

	fn typed(&self) -> Vec<(String, String)> {
		self.typed()
	}

	fn held_count(&self) -> u32 {
		self.held_count()
	}

	fn send_held(&mut self) -> Result<(), String> {
		self.send_held()
	}
}

impl Shown for ReviewsScreen {
	fn screen(&self) -> &dyn Screen {
		self
	}

	fn screen_mut(&mut self) -> &mut dyn Screen {
		self
	}

	fn come(&mut self, to: &To) {
		if let To::Reviews { ids, folder } = to {
			self.show_only(Some(ids.clone()), Some(folder));
		}
	}
}

/// Makes a tool's screen for a project, or says why it cannot.
type Maker = Box<dyn Fn(At, &str) -> Result<Box<dyn Shown>, String>>;

/// The maker of the real ones, for the person with this home folder.
pub(crate) fn maker(home: &Path) -> Maker {
	let home = home.to_owned();
	Box::new(move |at, project| {
		let own = |tool: &str| home.join(format!(".claude/{tool}/view.toml"));
		Ok(match at {
			At::Foreman => return Err("it has no screen of its own".into()),
			At::Ledger => Box::new(LedgerScreen::new(
				link::ledger::database(&home),
				own("ledger-pane"),
				Some(project.to_owned()),
				true,
			)),
			At::Reviews => Box::new(
				ReviewsScreen::new(
					Path::new(project),
					own("adversarial-review"),
					home.clone(),
					true,
				)
				.map_err(|error| error.to_string())?,
			),
		})
	})
}

/// The tools that have a tab: those the person has and did not turn off.
pub(crate) fn tools(home: &Path, settings: &Settings) -> Vec<At> {
	[
		(At::Ledger, settings.reads_ledger, "ledger-pane"),
		(At::Reviews, settings.reads_reviews, "adversarial-review"),
	]
	.into_iter()
	.filter(|(_, is_on, name)| *is_on && link::has_plugin(home, name))
	.map(|(at, ..)| at)
	.collect()
}

/// What there is of a tool in a project.
enum Kept {
	/// Its screen.
	Works {
		/// It.
		screen: Box<dyn Shown>,
		/// Since when its record has a form that it does not know.
		other_since: Option<Instant>,
	},
	/// Why there is none, and whether it had one that failed.
	Failed(String, bool),
}

/// What a tab wants after it took an event.
pub(crate) enum Asks {
	/// What its screen wants.
	Of(Want),
	/// To have the tool's own program run, which knows its record.
	OwnProgram,
}

/// The tabs, and which is shown.
pub(crate) struct Tabs {
	/// Makes a screen.
	make: Maker,
	/// The project that is shown.
	project: String,
	/// The tools that have a tab.
	tools: Vec<At>,
	/// How much is open in each, as the record tells it: for one whose
	/// screen was not made yet.
	counts: BTreeMap<At, usize>,
	/// Which is shown.
	at: At,
	/// The screens, by project.
	kept: BTreeMap<(String, At), Kept>,
	/// Where the line has the tabs.
	places: Vec<(Rect, At)>,
	/// How far a page of this module's own is scrolled.
	scroll: usize,
	/// What is to be said on such a page.
	said: Option<String>,
}

impl Tabs {
	/// With this program's own tab shown.
	pub(crate) fn new(make: Maker, project: &str, tools: Vec<At>) -> Self {
		Self {
			make,
			project: project.to_owned(),
			tools,
			counts: BTreeMap::new(),
			at: At::Foreman,
			kept: BTreeMap::new(),
			places: Vec::new(),
			scroll: 0,
			said: None,
		}
	}

	/// Which is shown.
	pub(crate) const fn at(&self) -> At {
		self.at
	}

	/// Whether there is nothing but this program's own view, which then has no
	/// line above it.
	pub(crate) const fn is_alone(&self) -> bool {
		self.tools.is_empty()
	}

	/// Whether a tool has a tab.
	pub(crate) fn has(&self, at: At) -> bool {
		at == At::Foreman || self.tools.contains(&at)
	}

	/// Shows another project's from now on. What there is of the last is kept.
	pub(crate) fn at_project(&mut self, project: &str, tools: Vec<At>) {
		project.clone_into(&mut self.project);
		self.counts.clear();
		self.has_tools(tools);
	}

	/// Takes which tools there are now. Of one that is gone nothing is shown.
	fn has_tools(&mut self, tools: Vec<At>) {
		self.tools = tools;
		if !self.has(self.at) {
			self.at = At::Foreman;
		}
	}

	/// Takes what was found out about the project's work.
	pub(crate) fn hear(&mut self, state: &State, tools: Vec<At>) {
		let ledger =
			state.counts.map(|it| it.decisions + it.beads + it.tickets);
		let all = [(At::Ledger, ledger), (At::Reviews, state.open_reviews)];
		let known = all.into_iter().filter_map(|(at, it)| Some((at, it?)));
		self.counts = known.collect();
		self.has_tools(tools);
	}

	/// The key of what is shown.
	fn key(&self) -> (String, At) {
		(self.project.clone(), self.at)
	}

	/// What there is of the tool that is shown.
	fn shown(&self) -> Option<&Kept> {
		self.kept.get(&self.key())
	}

	/// Goes to a tab.
	pub(crate) fn go(&mut self, at: At) {
		if !self.has(at) {
			return;
		}
		self.at = at;
		(self.scroll, self.said) = (0, None);
		// One that could not be made is tried again; one that failed is made
		// anew when the person says so.
		let is_there = matches!(
			self.shown(),
			Some(Kept::Works { .. } | Kept::Failed(_, true))
		);
		if at != At::Foreman && !is_there {
			self.make();
		}
	}

	/// Makes the screen that is shown, in the place of what there is.
	fn make(&mut self) {
		let (at, make) = (self.at, &self.make);
		let made = guarded(|| make(at, &self.project));
		let kept = match made {
			Ok(Ok(screen)) => Kept::Works {
				other_since: screen.has_other_form().then(Instant::now),
				screen,
			},
			Ok(Err(why)) => Kept::Failed(why, false),
			Err(said) => Kept::Failed(said, true),
		};
		self.scroll = 0;
		self.kept.insert(self.key(), kept);
	}

	/// Goes to the next tab, or to the one before.
	pub(crate) fn step(&mut self, is_back: bool) {
		let all: Vec<At> = self.all().collect();
		let at = all.iter().position(|one| *one == self.at).unwrap_or(0);
		let by = if is_back { all.len() - 1 } else { 1 };
		self.go(all[(at + by) % all.len()]);
	}

	/// Every tab, from the left.
	fn all(&self) -> impl Iterator<Item = At> {
		std::iter::once(At::Foreman).chain(self.tools.iter().copied())
	}

	/// Goes to a tool for something that it is to show.
	pub(crate) fn come(&mut self, at: At, to: &To) {
		self.go(at);
		let _ = self.act(&self.key(), |shown| shown.come(to));
	}

	/// Has a screen do something. One that panics is let go; `None` where
	/// there is none, or it did.
	fn act<T>(
		&mut self,
		key: &(String, At),
		act: impl FnOnce(&mut dyn Shown) -> T,
	) -> Option<T> {
		let kept = self.kept.get_mut(key)?;
		let Kept::Works {
			screen,
			other_since,
		} = kept
		else {
			return None;
		};
		let came = guarded(|| {
			let came = act(screen.as_mut());
			(came, screen.has_other_form())
		});
		match came {
			Ok((came, is_other)) => {
				*other_since = other_since
					.filter(|_| is_other)
					.or_else(|| is_other.then(Instant::now));
				Some(came)
			}
			Err(said) => {
				let failed = std::mem::replace(kept, Kept::Failed(said, true));
				// Nor may what it does at its end take anything down.
				let _ = guarded(|| drop(failed));
				None
			}
		}
	}

	/// Has a screen tell something, which may panic as well.
	fn ask<T>(kept: &Kept, ask: impl FnOnce(&dyn Shown) -> T) -> Option<T> {
		match kept {
			Kept::Works { screen, .. } => guarded(|| ask(screen.as_ref())).ok(),
			Kept::Failed(..) => None,
		}
	}

	/// How much is open in a tool, where that is known.
	fn count(&self, at: At) -> Option<usize> {
		let kept = self.kept.get(&(self.project.clone(), at));
		kept.and_then(|kept| Self::ask(kept, |it| it.screen().open_count())?)
			.or_else(|| self.counts.get(&at).copied())
	}

	/// Gives every screen its turn. Says whether anything is to be drawn anew.
	pub(crate) fn turn(&mut self) -> bool {
		let numbers = |tabs: &Self| -> Vec<Option<usize>> {
			tabs.tools.iter().map(|at| tabs.count(*at)).collect()
		};
		let (before, shown) = (numbers(self), self.key());
		let mut is_new = false;
		let keys: Vec<_> = self.kept.keys().cloned().collect();
		for key in keys {
			let is_shown = key == shown;
			let had_one = matches!(self.kept[&key], Kept::Works { .. });
			let came = self.act(&key, |it| it.screen_mut().turn(is_shown));
			is_new |= is_shown && had_one && came.unwrap_or(true);
		}
		is_new || numbers(self) != before
	}

	/// For how long all can do without a turn.
	pub(crate) fn patience(&self) -> Option<Duration> {
		Self::ask(self.shown()?, |it| it.screen().patience())
	}

	/// Whether the shown screen is what the person sees, and not a page of this
	/// module's in its place.
	fn is_seen(&self) -> bool {
		matches!(
			self.shown(),
			Some(Kept::Works {
				other_since: None,
				..
			})
		)
	}

	/// Whether the person is typing in a field of the tab that is shown.
	pub(crate) fn is_writing(&self) -> bool {
		self.is_seen()
			&& self
				.shown()
				.and_then(|kept| Self::ask(kept, |it| it.screen().is_writing()))
				.unwrap_or(false)
	}

	/// Gives the shown tool an event, and says what it wants.
	pub(crate) fn take(&mut self, event: Event) -> Asks {
		if self.is_seen() {
			let want = self.act(&self.key(), |it| it.screen_mut().take(event));
			return Asks::Of(want.unwrap_or(Want::Pause));
		}
		let Event::Key(key) = event else {
			return Asks::Of(Want::Stay);
		};
		if key.kind == KeyEventKind::Release {
			return Asks::Of(Want::Stay);
		}
		match key.code {
			KeyCode::Esc | KeyCode::Char('q') => return Asks::Of(Want::Leave),
			KeyCode::Down => self.scroll += 1,
			KeyCode::Up => self.scroll = self.scroll.saturating_sub(1),
			KeyCode::Enter => match self.shown() {
				Some(Kept::Works {
					other_since: Some(since),
					..
				}) => {
					// Not with an Enter that was meant to send what was typed.
					if since.elapsed() >= SURPRISE {
						return Asks::OwnProgram;
					}
				}
				_ => self.make(),
			},
			_ => {}
		}
		Asks::Of(Want::Pause)
	}

	/// Tells the shown screen that it has the terminal again.
	pub(crate) fn is_back(&mut self, came: Result<(), String>) {
		self.act(&self.key(), |it| it.screen_mut().is_back(came));
	}

	/// Whether the shown tool's record has a form that only its own program
	/// knows.
	pub(crate) fn has_other_form(&self) -> bool {
		matches!(
			self.shown(),
			Some(Kept::Works {
				other_since: Some(_),
				..
			})
		)
	}

	/// Says something on the page that is shown in a screen's place.
	pub(crate) fn say(&mut self, words: String) {
		self.said = Some(words);
	}

	/// What was typed in the shown tab and not sent, with what it is for.
	pub(crate) fn typed(&self) -> Vec<(String, String)> {
		let kept = self.shown();
		kept.and_then(|kept| Self::ask(kept, |it| it.typed()))
			.unwrap_or_default()
	}

	/// What was typed in any tab of any project and not sent.
	pub(crate) fn unsent(&self) -> Vec<Unsent> {
		let all = self.kept.values();
		all.filter_map(|kept| Self::ask(kept, |it| it.screen().unsent()))
			.flatten()
			.collect()
	}

	/// How many answers are held in the ledger. They are of no project alone, so
	/// any of its screens tells of all.
	pub(crate) fn held_count(&self) -> u32 {
		let all = self.kept.values();
		all.filter_map(|kept| Self::ask(kept, |it| it.held_count()))
			.max()
			.unwrap_or(0)
	}

	/// Sends them, or says why they were not.
	pub(crate) fn send_held(&mut self) -> Result<(), String> {
		let keys: Vec<_> = self.kept.keys().cloned().collect();
		for key in keys {
			let has_any = self.act(&key, |it| it.held_count() > 0);
			if has_any == Some(true) {
				return self
					.act(&key, |it| it.send_held())
					.unwrap_or_else(|| Err("the ledger failed".to_owned()));
			}
		}
		Ok(())
	}

	/// The line at the top. One tab takes as much room picked or not, so that
	/// none moves under the mouse.
	fn line(&self) -> Row {
		let mut left = Vec::new();
		for at in self.all() {
			let count = self.count(at).filter(|count| *count > 0);
			let count = count.map_or_else(String::new, |it| format!(" {it}"));
			let name = at.name();
			let (text, tag) = if at == self.at {
				(format!("[{name}{count}]"), Tag::Heading)
			} else {
				(format!(" {name}{count} "), Tag::Muted)
			};
			left.push(part(text, &[tag]));
			left.push(part(" ", &[]));
		}
		let project = project_name(&self.project);
		Row {
			left,
			right: vec![part(project, &[Tag::Muted])],
			key: None,
		}
	}

	/// Draws the line at the top of a window, and notes where each tab is.
	pub(crate) fn draw_line(&mut self, frame: &mut Frame<'_>, looks: &Looks) {
		let area = Rect {
			height: 1,
			..frame.area()
		};
		let row = self.line();
		let mut places = Vec::new();
		// Where the line's own text begins: see `paint::line`.
		let mut x = area.x + 1;
		for (at, text) in self.all().zip(row.left.iter().step_by(2)) {
			let wide = u16::try_from(width(&text.text)).unwrap_or(u16::MAX);
			let place = Rect::new(x, area.y, wide, 1).intersection(area);
			places.push((place, at));
			x = x.saturating_add(wide).saturating_add(1);
		}
		self.places = places;
		paint::line(&row, Tag::Top, looks, area, frame.buffer_mut());
	}

	/// The tab at this column of the line.
	pub(crate) fn tab_at(&self, column: u16) -> Option<At> {
		let is_there =
			|place: &Rect| (place.left()..place.right()).contains(&column);
		let mut all = self.places.iter();
		all.find(|(place, _)| is_there(place)).map(|(_, at)| *at)
	}

	/// Draws the shown tool into a part of the window. Says whether it has to
	/// be drawn once more at once.
	pub(crate) fn draw(
		&mut self,
		frame: &mut Frame<'_>,
		area: Rect,
		looks: &Looks,
	) -> bool {
		if self.is_seen() {
			let drawn =
				self.act(&self.key(), |it| it.screen_mut().draw(frame, area));
			// What it learned by drawing may be that its record changed.
			if let Some(is_new) = drawn {
				return is_new;
			}
		}
		let text = self.page();
		let room = usize::from(area.width.saturating_sub(2));
		let lines = wrap(&crate::text::plain(&text), room);
		let high = usize::from(area.height);
		self.scroll = self.scroll.min(lines.len().saturating_sub(high));
		let buffer = frame.buffer_mut();
		for y in area.rows().map(|row| row.y) {
			for x in area.left()..area.right() {
				buffer[(x, y)].reset();
			}
		}
		buffer.set_style(area, looks.style(Tag::Board, &[]));
		let shown = lines.iter().skip(self.scroll);
		for (y, line) in (area.top()..area.bottom()).zip(shown) {
			let style = looks.style(Tag::Board, &[]);
			buffer.set_stringn(area.x + 1, y, line, room, style);
		}
		false
	}

	/// The text that is shown where a tool's screen cannot be.
	fn page(&self) -> String {
		let tool = match self.at {
			At::Reviews => "The reviews",
			_ => "The ledger",
		};
		let mut text = match self.shown() {
			Some(Kept::Works { .. }) => {
				let mut text = format!(
					"{tool} here has another form than this version of foreman \
					 knows: its plugin is of another version. foreman changes \
					 nothing in it.\n\nEnter   opens it in its own program\n\
					 Esc     back to foreman"
				);
				let typed = self.typed();
				if !typed.is_empty() {
					text.push_str(
						"\n\nThis you typed and did not send. It is kept only \
						 here, until you quit foreman, so copy what you want \
						 to keep (↑ ↓ scroll):",
					);
				}
				for (of, typed) in typed {
					text.push_str(&format!("\n\n{of}\n{typed}"));
				}
				text
			}
			Some(Kept::Failed(why, true)) => format!(
				"{tool} failed: {why}\n\nThe rest of foreman goes on. What was \
				 typed here and not sent is lost; all that was saved is not \
				 touched.\n\nEnter   opens it anew\nEsc     back to foreman"
			),
			Some(Kept::Failed(why, false)) => format!(
				"{tool} cannot be shown: {why}\n\nEnter   tries again\n\
				 Esc     back to foreman"
			),
			None => String::new(),
		};
		if let Some(said) = &self.said {
			text = format!("{said}\n\n{text}");
		}
		text
	}
}

#[cfg(test)]
mod tests {
	use std::{cell::RefCell, rc::Rc};

	use ratatui::{Terminal, backend::TestBackend, crossterm::event::KeyEvent};

	use super::*;

	/// What the stand-ins were asked to do, each with its tool and project.
	type Told = Rc<RefCell<Vec<String>>>;

	/// A stand-in for a tool's screen, which types what it is given.
	struct StandIn {
		/// Whose it is.
		of: String,
		/// The project.
		project: String,
		/// What was typed.
		text: String,
		/// At which call it is to panic.
		panics_at: Rc<RefCell<&'static str>>,
		/// Where it tells what it was asked.
		told: Told,
	}

	impl StandIn {
		/// Tells that this was asked of it, and panics where it is to.
		fn tell(&self, what: &str) {
			self.told.borrow_mut().push(format!("{} {what}", self.of));
			assert!(*self.panics_at.borrow() != what, "a fault in {what}");
		}
	}

	impl Screen for StandIn {
		fn turn(&mut self, is_shown: bool) -> bool {
			self.tell(if is_shown { "turn" } else { "turn aside" });
			false
		}

		fn take(&mut self, event: Event) -> Want {
			self.tell("take");
			if let Event::Key(key) = event
				&& let KeyCode::Char(letter) = key.code
			{
				self.text.push(letter);
			}
			Want::Stay
		}

		fn draw(&mut self, frame: &mut Frame<'_>, area: Rect) -> bool {
			let text = format!("{} has {}", self.of, self.text);
			frame.buffer_mut().set_string(
				area.x,
				area.y,
				text,
				ratatui::style::Style::new(),
			);
			self.tell("draw");
			false
		}

		fn patience(&self) -> Duration {
			Duration::from_millis(9)
		}

		fn is_writing(&self) -> bool {
			!self.text.is_empty()
		}

		fn unsent(&self) -> Vec<Unsent> {
			vec![Unsent {
				project: self.project.clone(),
				of: self.text.clone(),
			}]
		}

		fn open_count(&self) -> Option<usize> {
			Some(self.text.len())
		}

		fn is_back(&mut self, _: Result<(), String>) {}
	}

	impl Shown for StandIn {
		fn screen(&self) -> &dyn Screen {
			self
		}

		fn screen_mut(&mut self) -> &mut dyn Screen {
			self
		}

		fn come(&mut self, _: &To) {
			self.tell("come");
		}
	}

	/// Tabs with both tools as stand-ins, what those tell, and where they are
	/// told to panic.
	fn tabs() -> (Tabs, Told, Rc<RefCell<&'static str>>) {
		crate::fault::watch();
		let told = Told::default();
		let panics_at = Rc::new(RefCell::new(""));
		let (tell, at_what) = (Rc::clone(&told), Rc::clone(&panics_at));
		let make: Maker = Box::new(move |at, project| {
			let screen = StandIn {
				of: at.name().to_owned(),
				project: project.to_owned(),
				text: String::new(),
				panics_at: Rc::clone(&at_what),
				told: Rc::clone(&tell),
			};
			screen.tell("make");
			Ok(Box::new(screen))
		});
		let tools = vec![At::Ledger, At::Reviews];
		(Tabs::new(make, "/work/app", tools), told, panics_at)
	}

	/// Types a letter in the shown tab.
	fn type_in(tabs: &mut Tabs, letter: char) {
		tabs.take(Event::Key(KeyEvent::from(KeyCode::Char(letter))));
	}

	/// The window with the line and the shown tab beneath it.
	fn window(tabs: &mut Tabs) -> Vec<String> {
		let mut terminal = Terminal::new(TestBackend::new(70, 12))
			.expect("the test's window can be drawn on");
		terminal
			.draw(|frame| {
				let looks = Looks::default();
				tabs.draw_line(frame, &looks);
				tabs.draw(frame, Rect::new(0, 1, 70, 11), &looks);
			})
			.expect("it draws");
		let shown = terminal.backend().buffer();
		let line = |y| (0..70).map(|x| shown[(x, y)].symbol()).collect();
		(0..12).map(line).collect()
	}

	#[test]
	fn only_the_shown_tab_gets_keys_and_draws() {
		let (mut tabs, told, _) = tabs();
		assert!(told.borrow().is_empty(), "none is made before it is shown");
		tabs.step(false);
		type_in(&mut tabs, 'a');
		tabs.step(false);
		told.borrow_mut().clear();
		type_in(&mut tabs, 'b');
		window(&mut tabs);
		tabs.turn();
		let told = told.borrow();
		let told: Vec<&str> = told.iter().map(String::as_str).collect();
		assert_eq!(
			told,
			[
				"Reviews take",
				"Reviews draw",
				"Ledger turn aside",
				"Reviews turn"
			]
		);
		assert!(tabs.is_writing());
		tabs.step(false);
		assert_eq!(tabs.at(), At::Foreman);
		assert!(!tabs.is_writing());
	}

	#[test]
	fn another_project_and_back_finds_it_as_it_was() {
		let (mut tabs, ..) = tabs();
		let tools = || vec![At::Ledger, At::Reviews];
		tabs.go(At::Ledger);
		type_in(&mut tabs, 'x');
		tabs.at_project("/work/other", tools());
		tabs.go(At::Ledger);
		assert!(window(&mut tabs)[1].starts_with("Ledger has  "));
		let line = window(&mut tabs).remove(0);
		assert!(line.trim_end().ends_with("other"), "{line}");
		let unsent = tabs.unsent();
		assert!(unsent.contains(&Unsent {
			project: "/work/app".to_owned(),
			of: "x".to_owned(),
		}));
		tabs.at_project("/work/app", tools());
		let shown = window(&mut tabs);
		assert!(shown[1].starts_with("Ledger has x"), "{shown:#?}");
		// A tool turned off meanwhile is not shown, and loses nothing.
		tabs.at_project("/work/app", vec![At::Reviews]);
		assert_eq!(tabs.at(), At::Foreman);
		tabs.at_project("/work/app", tools());
		tabs.go(At::Ledger);
		assert!(window(&mut tabs)[1].starts_with("Ledger has x"));
	}

	#[test]
	fn a_panic_leaves_the_others() {
		for call in ["make", "turn", "take", "draw", "come"] {
			let (mut tabs, _, panics_at) = tabs();
			tabs.go(At::Reviews);
			type_in(&mut tabs, 'r');
			if call != "make" {
				tabs.go(At::Ledger);
			}
			*panics_at.borrow_mut() = call;
			tabs.go(At::Ledger);
			match call {
				"turn" => assert!(tabs.turn(), "that it failed is drawn"),
				"take" => type_in(&mut tabs, 'a'),
				"come" => {
					let to = To::Item {
						name: "D-1".to_owned(),
						topic: None,
					};
					tabs.come(At::Ledger, &to);
				}
				_ => {}
			}
			let shown = window(&mut tabs);
			let what = format!("The ledger failed: a fault in {call}");
			assert!(shown[1].contains(&what), "{call}: {shown:#?}");
			assert!(!shown.join("").contains("has  "), "{shown:#?}");
			assert!(!tabs.is_writing());
			*panics_at.borrow_mut() = "";
			// The other tab knows nothing of it.
			tabs.step(false);
			assert!(window(&mut tabs)[1].starts_with("Reviews has r"));
			// And the one that failed is made anew when the person says so.
			tabs.step(true);
			assert!(window(&mut tabs)[1].contains("The ledger failed"));
			tabs.take(Event::Key(KeyEvent::from(KeyCode::Enter)));
			assert!(window(&mut tabs)[1].starts_with("Ledger has "));
		}
	}

	#[test]
	fn foreman_alone_has_no_line() {
		let (mut tabs, ..) = tabs();
		assert!(!tabs.is_alone());
		tabs.at_project("/work/app", Vec::new());
		assert!(tabs.is_alone());
		tabs.step(false);
		assert_eq!(tabs.at(), At::Foreman);
		tabs.go(At::Ledger);
		assert_eq!(tabs.at(), At::Foreman);
	}

	#[test]
	fn a_tab_is_where_it_is_clicked() {
		let (mut tabs, ..) = tabs();
		tabs.counts.insert(At::Ledger, 4);
		let line = window(&mut tabs).remove(0);
		assert!(
			line.starts_with(" [foreman]  Ledger 4   Reviews  "),
			"{line}"
		);
		for (column, at) in [
			(0, None),
			(1, Some(At::Foreman)),
			(9, Some(At::Foreman)),
			(10, None),
			(11, Some(At::Ledger)),
			(20, Some(At::Ledger)),
			(22, Some(At::Reviews)),
			(40, None),
		] {
			assert_eq!(tabs.tab_at(column), at, "{column}");
		}
		// None moves when another is picked.
		let places = tabs.places.clone();
		tabs.at = At::Reviews;
		window(&mut tabs);
		assert_eq!(tabs.places, places);
	}
}
