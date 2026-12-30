//! Marking text of a screen with the mouse, to copy it.
//!
//! What is marked is what stands on the screen, within the part of it in which
//! the button was pressed: what is beside that is not copied with it. A line
//! that was only broken to fit is one line again when it is copied, which the
//! screen's own texts tell.

use std::time::{Duration, Instant};

use ratatui::{
	buffer::Buffer,
	crossterm::event::{MouseButton, MouseEvent, MouseEventKind},
	layout::{Position, Rect},
	style::{Modifier, Style},
	text::Span,
};

/// How soon the next click of a double or a triple one follows the last.
const AGAIN: Duration = Duration::from_millis(500);

/// What came of something done with the mouse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Marked {
	/// It is no concern of what is marked: the screen does with it what it
	/// always does.
	Nothing,
	/// It is dealt with, and the screen is to be drawn anew.
	Drawn,
	/// This was marked, and is to be copied.
	Copy(String),
}

/// A place in a part of the screen, by its line and its column there.
type Spot = (u16, u16);

/// How often the button was pressed at one place.
#[derive(Debug, Clone, Copy)]
struct Clicks {
	/// When it was last.
	when: Instant,
	/// Where.
	at: Position,
	/// How often, up to three.
	count: u8,
}

/// The text that the person marks.
#[derive(Debug, Default)]
pub struct Marking {
	/// The parts of the screen in which text can be marked, as last drawn.
	parts: Vec<Rect>,
	/// Where a line is drawn within those before the text, which is no part of
	/// it.
	guides: Vec<Rect>,
	/// What stood on the screen then, but for what is marked and for the guides.
	screen: Buffer,
	/// Where the button was pressed, and in which part, until it is let go.
	pressed: Option<(Rect, Spot)>,
	/// What is marked: the part, and the first and the last character.
	marked: Option<(Rect, Spot, Spot)>,
	/// The clicks before.
	clicks: Option<Clicks>,
}

/// A part of the screen without so many columns at its left, as where its text
/// is set in.
#[must_use]
pub fn set_in(part: Rect, columns: u16) -> Rect {
	let columns = columns.min(part.width);
	Rect {
		x: part.x + columns,
		width: part.width - columns,
		..part
	}
}

/// The place at this position, moved into the part if it is beside it.
fn spot(part: Rect, at: Position) -> Spot {
	let last = |from: u16, size: u16| (from + size).saturating_sub(1);
	let y = at.y.clamp(part.y, last(part.y, part.height));
	let x = at.x.clamp(part.x, last(part.x, part.width));
	(y - part.y, x - part.x)
}

/// What stands on a line of the part between two columns, both included. A
/// character that takes two columns is there once.
fn text_of(screen: &Buffer, part: Rect, y: u16, from: u16, to: u16) -> String {
	let mut text = String::new();
	let mut next = 0;
	for x in 0..part.width {
		let at = Position::new(part.x + x, part.y + y);
		let Some(cell) = screen.cell(at) else {
			break;
		};
		if x < next {
			continue;
		}
		let wide = Span::raw(cell.symbol()).width().max(1);
		next = x + u16::try_from(wide).unwrap_or(1);
		if next > from && x <= to {
			text.push_str(cell.symbol());
		}
	}
	text
}

/// What stands between two lines that the screen shows one beneath the other:
/// what one of the texts has there, where it goes on from the one to the
/// other, and else a line's end. The upper may begin with what is not of the
/// text, such as a name before it.
fn between<'a>(above: &str, below: &str, texts: &'a [String]) -> &'a str {
	let (mut above, below) = (above.trim(), below.trim());
	if below.is_empty() {
		return "\n";
	}
	while !above.is_empty() {
		for text in texts {
			for (at, _) in text.match_indices(above) {
				let rest = &text[at + above.len()..];
				let next = rest.trim_start_matches([' ', '\t']);
				if next.starts_with(below) {
					return &rest[..rest.len() - next.len()];
				}
			}
		}
		let word = above.find(char::is_whitespace).unwrap_or(above.len());
		above = above[word..].trim_start();
	}
	"\n"
}

impl Marking {
	/// Says where a line is drawn before the text of a part, as beside what
	/// belongs to a row: it is neither marked nor copied. It counts for what is
	/// drawn next, and until it is said anew.
	pub fn leave_out(&mut self, guides: Vec<Rect>) {
		self.guides = guides;
	}

	/// The screen without the guides.
	fn without_guides(&self, screen: &Buffer) -> Buffer {
		let mut screen = screen.clone();
		for guide in &self.guides {
			for at in guide.intersection(screen.area).positions() {
				screen[at].set_symbol(" ");
			}
		}
		screen
	}

	/// Which columns of a line are marked, both included: none where the first
	/// is past the last.
	fn columns(
		&self,
		part: Rect,
		(first, last): (Spot, Spot),
		y: u16,
	) -> (u16, u16) {
		let row = Position::new(part.x, part.y + y);
		let guide = self.guides.iter().find(|guide| guide.contains(row));
		let start = guide.map_or(0, |guide| guide.right() - part.x);
		let from = if y == first.0 { first.1 } else { 0 };
		let end = part.width.saturating_sub(1);
		let to = if y == last.0 { last.1 } else { end };
		(from.max(start), to)
	}

	/// Takes what was just drawn: in which `parts` text can be marked, and shows
	/// what is. Where other text stands there by now nothing is marked any more.
	pub fn draw(&mut self, screen: &mut Buffer, parts: Vec<Rect>) {
		let clean = self.without_guides(screen);
		// A part may grow or shrink at its lower end, as where something is said
		// beneath it.
		let now = |part: Rect, first: u16, last: u16| -> Option<Rect> {
			let is_it = |it: &&Rect| {
				(it.x, it.y, it.width) == (part.x, part.y, part.width)
					&& last < it.height
			};
			let line = |of: &Buffer, y| text_of(of, part, y, 0, part.width);
			let is_same = |y| line(&self.screen, y) == line(&clean, y);
			let found = parts.iter().find(is_it)?;
			(first..=last).all(is_same).then_some(*found)
		};
		self.marked = self.marked.and_then(|(part, first, last)| {
			Some((now(part, first.0, last.0)?, first, last))
		});
		self.pressed = self
			.pressed
			.and_then(|(part, from)| Some((now(part, from.0, from.0)?, from)));
		self.parts = parts;
		self.screen = clean;
		let Some((part, first, last)) = self.marked else {
			return;
		};
		for y in first.0..=last.0 {
			let (from, to) = self.columns(part, (first, last), y);
			// Not the empty rest of a line, which is not copied either.
			let line = text_of(&self.screen, part, y, 0, part.width);
			let wide = Span::raw(line.trim_end()).width();
			let wide = u16::try_from(wide).unwrap_or(u16::MAX);
			for x in from..=to.min(wide.saturating_sub(1)) {
				let at = Position::new(part.x + x, part.y + y);
				if let Some(cell) = screen.cell_mut(at).filter(|_| x < wide) {
					cell.modifier.toggle(Modifier::REVERSED);
				}
			}
		}
	}

	/// Whether anything is marked.
	#[must_use]
	pub const fn is_any(&self) -> bool {
		self.marked.is_some()
	}

	/// Marks nothing any more. Returns whether anything was.
	pub fn clear(&mut self) -> bool {
		self.pressed = None;
		self.marked.take().is_some()
	}

	/// Takes what the mouse did. Text is marked by dragging over it. Where
	/// `has_words`, and a click does nothing else, a second click marks the word
	/// and a third the line. `texts` are those that the screen shows, whole.
	pub fn mouse(
		&mut self,
		event: MouseEvent,
		has_words: bool,
		texts: impl FnOnce() -> Vec<String>,
	) -> Marked {
		let at = Position::new(event.column, event.row);
		match event.kind {
			MouseEventKind::Down(MouseButton::Left) => {
				self.press(at, has_words, texts)
			}
			MouseEventKind::Drag(MouseButton::Left) => {
				let Some((part, from)) = self.pressed else {
					return Marked::Nothing;
				};
				// The next press is no second click.
				self.clicks = None;
				let to = spot(part, at);
				if to == from && self.marked.is_none() {
					return Marked::Nothing;
				}
				self.marked = Some((part, from.min(to), from.max(to)));
				Marked::Drawn
			}
			MouseEventKind::Up(MouseButton::Left) => {
				let was_pressed = self.pressed.take().is_some();
				if was_pressed && self.is_any() {
					self.copied(texts)
				} else {
					Marked::Nothing
				}
			}
			_ => Marked::Nothing,
		}
	}

	/// Takes the button pressed here.
	fn press(
		&mut self,
		at: Position,
		has_words: bool,
		texts: impl FnOnce() -> Vec<String>,
	) -> Marked {
		self.clear();
		let part = self.parts.iter().find(|part| part.contains(at));
		let Some(part) = part.copied() else {
			self.clicks = None;
			return Marked::Nothing;
		};
		let is_again = |last: &Clicks| {
			last.when.elapsed() < AGAIN
				&& last.at.y == at.y
				&& last.at.x.abs_diff(at.x) <= 1
		};
		let before = self.clicks.filter(is_again).map_or(0, |it| it.count);
		let count = before % 3 + 1;
		self.clicks = Some(Clicks {
			when: Instant::now(),
			at,
			count,
		});
		let (y, x) = spot(part, at);
		if has_words && count > 1 {
			let line = text_of(&self.screen, part, y, 0, part.width);
			let found = if count == 2 {
				word_in(&line, x)
			} else {
				let start = line.len() - line.trim_start().len();
				let end = Span::raw(line.trim_end()).width();
				let end = u16::try_from(end).unwrap_or(u16::MAX);
				let start = u16::try_from(start).unwrap_or(u16::MAX);
				(start < end).then(|| (start, end - 1))
			};
			if let Some((from, to)) = found {
				self.marked = Some((part, (y, from), (y, to)));
				return self.copied(texts);
			}
		}
		self.pressed = Some((part, (y, x)));
		Marked::Nothing
	}

	/// What is marked, to be copied.
	fn copied(&self, texts: impl FnOnce() -> Vec<String>) -> Marked {
		match self.text(&texts()) {
			text if text.trim().is_empty() => Marked::Drawn,
			text => Marked::Copy(text),
		}
	}

	/// What is marked; empty where nothing is.
	#[must_use]
	pub fn text(&self, texts: &[String]) -> String {
		let Some((part, first, last)) = self.marked else {
			return String::new();
		};
		let mut text = String::new();
		let whole = |y| text_of(&self.screen, part, y, 0, part.width);
		for y in first.0..=last.0 {
			let (from, to) = self.columns(part, (first, last), y);
			let line = text_of(&self.screen, part, y, from, to);
			let mut line = line.trim_end();
			if y > first.0 {
				let gap = between(&whole(y - 1), &whole(y), texts);
				text.push_str(gap);
				if gap != "\n" {
					line = line.trim_start();
				}
			}
			text.push_str(line);
		}
		text
	}
}

/// The first and the last column of the word at this column of a line: what
/// stands between spaces, without the marks around it.
fn word_in(line: &str, column: u16) -> Option<(u16, u16)> {
	let mut cells = Vec::new();
	let line = Span::raw(line);
	for one in line.styled_graphemes(Style::new()) {
		let wide = Span::raw(one.symbol).width();
		cells.extend(std::iter::repeat_n(one.symbol, wide));
	}
	let is_space = |at: &usize| cells[*at].trim().is_empty();
	let column = usize::from(column);
	if column >= cells.len() || is_space(&column) {
		return None;
	}
	let from = (0..column).rev().find(is_space).map_or(0, |at| at + 1);
	let to = (column..cells.len()).find(is_space).unwrap_or(cells.len());
	let is_word = |at: &usize| cells[*at].chars().any(char::is_alphanumeric);
	let first = (from..to).find(is_word).filter(|at| *at <= column);
	let last = (from..to).rev().find(is_word).filter(|at| *at >= column);
	let from = first.unwrap_or(from);
	let to = last.unwrap_or(to - 1);
	Some((u16::try_from(from).ok()?, u16::try_from(to).ok()?))
}

#[cfg(test)]
mod tests {
	use ratatui::crossterm::event::KeyModifiers;

	use super::*;

	/// A screen of these lines, whose first part goes up to the bar.
	fn drawn(lines: &[&str]) -> (Marking, Buffer, Vec<Rect>) {
		let screen = Buffer::with_lines(lines.iter().copied());
		let bar = Span::raw(lines[0].split('│').next().unwrap_or("")).width();
		let bar = u16::try_from(bar).expect("it is small");
		let area = screen.area;
		let parts = vec![
			Rect { width: bar, ..area },
			Rect {
				x: bar + 1,
				width: area.width.saturating_sub(bar + 1),
				..area
			},
		];
		let mut marking = Marking::default();
		marking.draw(&mut screen.clone(), parts.clone());
		(marking, screen, parts)
	}

	/// Something done with the left button at a column and a row.
	fn left(
		kind: fn(MouseButton) -> MouseEventKind,
		at: (u16, u16),
	) -> MouseEvent {
		MouseEvent {
			kind: kind(MouseButton::Left),
			column: at.0,
			row: at.1,
			modifiers: KeyModifiers::NONE,
		}
	}

	/// What is copied by dragging from one place to another.
	fn drag(
		marking: &mut Marking,
		from: (u16, u16),
		to: (u16, u16),
		texts: &[&str],
	) -> Marked {
		let texts = || texts.iter().map(|it| (*it).to_owned()).collect();
		let down = left(MouseEventKind::Down, from);
		assert_eq!(marking.mouse(down, true, Vec::new), Marked::Nothing);
		let moved = left(MouseEventKind::Drag, to);
		assert_eq!(marking.mouse(moved, true, Vec::new), Marked::Drawn);
		marking.mouse(left(MouseEventKind::Up, to), true, texts)
	}

	/// This, copied.
	fn copy(text: &str) -> Marked {
		Marked::Copy(text.to_owned())
	}

	/// Wherever the button is pressed and let go, and a line that was broken
	/// to fit is one again.
	#[test]
	fn a_guide_before_the_text_is_not_copied() {
		let lines = ["a row ", " │ one", " │ two", " │   x"];
		let screen = Buffer::with_lines(lines);
		let area = screen.area;
		let guide = Rect {
			y: 1,
			width: 3,
			height: 3,
			..area
		};
		let mut marking = Marking::default();
		marking.leave_out(vec![guide]);
		marking.draw(&mut screen.clone(), vec![area]);
		let all = drag(&mut marking, (0, 0), (5, 3), &["one two"]);
		assert_eq!(all, copy("a row\none two\n  x"));
		let from_guide = drag(&mut marking, (1, 1), (1, 3), &["one two"]);
		assert_eq!(from_guide, copy("one two\n"));
		let mut shown = screen.clone();
		marking.draw(&mut shown, vec![area]);
		let is_marked = |x, y| shown[(x, y)].modifier == Modifier::REVERSED;
		assert!(is_marked(3, 1) && is_marked(5, 2));
		assert!(!is_marked(1, 1) && !is_marked(1, 2) && !is_marked(1, 3));
	}

	#[test]
	fn what_is_beside_the_part_is_not_copied() {
		let lines = ["one two  │three", "four     │five ", "six      │seven"];
		let (mut marking, screen, parts) = drawn(&lines);
		let found = drag(&mut marking, (4, 0), (1, 2), &[]);
		assert_eq!(found, copy("two\nfour\nsi"));
		// Upward and past the part it is the same as far as that goes.
		let found = drag(&mut marking, (12, 1), (0, 0), &[]);
		assert_eq!(found, copy("three\nfiv"));
		// It is shown, the empty ends of lines left out.
		let mut shown = screen.clone();
		marking.draw(&mut shown, parts.clone());
		let is_marked = |x, y| shown[(x, y)].modifier == Modifier::REVERSED;
		assert!(is_marked(10, 0) && is_marked(14, 0) && is_marked(12, 1));
		assert!(!is_marked(13, 1) && !is_marked(9, 0) && !is_marked(0, 0));
		// And drawn again, until other text stands there.
		marking.draw(&mut screen.clone(), parts.clone());
		assert!(marking.is_any());
		let mut other = screen.clone();
		other[(0, 0)].set_symbol("X");
		marking.draw(&mut other, parts.clone());
		assert!(marking.is_any(), "that is in the other part");
		let mut lower = parts.clone();
		lower[1].height = 2;
		marking.draw(&mut other, lower);
		assert!(marking.is_any(), "what is marked is there still");
		other[(11, 1)].set_symbol("X");
		marking.draw(&mut other, parts);
		assert!(!marking.is_any());
	}

	/// A path that was broken within is whole when it is pasted.
	#[test]
	fn lines_broken_to_fit_are_whole_again() {
		let (mut marking, ..) = drawn(&[
			"  see the      ",
			"  file at      ",
			"  /tmp/long-pa ",
			"  th/a.rs      ",
			"  And more.    ",
		]);
		let text = "see the  file at\t/tmp/long-path/a.rs\nAnd more.";
		let found = drag(&mut marking, (2, 0), (14, 4), &["Other", text]);
		assert_eq!(
			found,
			copy("see the  file at\t/tmp/long-path/a.rs\n  And more.")
		);
		// Also beside a name that is not of it.
		let named = ["the file  at /tmp/long-pa", "th/a.rs"].concat();
		let found = drag(&mut marking, (2, 0), (14, 3), &[&named]);
		assert_eq!(found, copy("see the\n  file at /tmp/long-path/a.rs"));
		// Of a text that is not known each line is its own.
		let found = drag(&mut marking, (6, 0), (5, 1), &[]);
		assert_eq!(found, copy("the\n  file"));
	}

	#[test]
	fn a_word_or_a_line_is_marked_by_clicking_again() {
		let lines = ["say \"支払い\", (see a_b.rs).  "];
		let (mut marking, ..) = drawn(&lines);
		let mut click = |x, has_words| {
			let down = left(MouseEventKind::Down, (x, 0));
			let found = marking.mouse(down, has_words, Vec::new);
			let up = left(MouseEventKind::Up, (x, 0));
			assert_eq!(marking.mouse(up, has_words, Vec::new), Marked::Nothing);
			found
		};
		assert_eq!(click(20, true), Marked::Nothing);
		assert_eq!(click(20, true), copy("a_b.rs"));
		assert_eq!(click(20, true), copy(lines[0].trim()));
		assert_eq!(click(20, true), Marked::Nothing);
		assert_eq!(click(6, true), Marked::Nothing);
		assert_eq!(click(6, true), copy("支払い"));
		// Where a click does something else it goes on doing that.
		assert_eq!(click(0, false), Marked::Nothing);
		assert_eq!(click(0, false), Marked::Nothing);
	}

	#[test]
	fn a_click_alone_marks_nothing() {
		let (mut marking, ..) = drawn(&["one two"]);
		drag(&mut marking, (0, 0), (2, 0), &[]);
		assert!(marking.is_any());
		let down = left(MouseEventKind::Down, (4, 0));
		assert_eq!(marking.mouse(down, true, Vec::new), Marked::Nothing);
		assert!(!marking.is_any());
		let still = left(MouseEventKind::Drag, (4, 0));
		assert_eq!(marking.mouse(still, true, Vec::new), Marked::Nothing);
		let up = left(MouseEventKind::Up, (4, 0));
		assert_eq!(marking.mouse(up, true, Vec::new), Marked::Nothing);
		assert!(!marking.clear());
	}
}
