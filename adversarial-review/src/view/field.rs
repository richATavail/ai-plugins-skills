//! A field the person types in. It is the same in foreman, ledger-pane and
//! adversarial-review, so that a hand used to one of them knows the others.

use ratatui::{
	buffer::Buffer,
	crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
	layout::{Position, Rect},
	style::Modifier,
};
use unicode_segmentation::UnicodeSegmentation;

use super::wrap::{flow, width};

/// How many changes can be undone.
const UNDONE: usize = 200;

/// What the last change was, as far as the next may be one with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
	/// A character was typed; whether it was a space.
	Typed(bool),
	/// One character was taken out.
	TakenOut,
}

/// Where the last drawing put a field's text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Laid {
	/// The rows it is on, over their whole width.
	pub(crate) area: Rect,
	/// The column its lines begin at.
	pub(crate) left: u16,
	/// Which of its lines is on the first row.
	pub(crate) top: usize,
	/// How many columns its lines are broken at; 0 before it was drawn.
	pub(crate) room: usize,
}

impl Laid {
	/// How many columns lines are broken at, none of them before a drawing.
	const fn room(self) -> usize {
		if self.room == 0 {
			usize::MAX
		} else {
			self.room
		}
	}
}

/// Text being typed, of one line or several, and the place in it. Everything
/// moves by what a person sees as one character, whatever it is made of.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Field {
	/// What is typed so far.
	text: String,
	/// Where the next character goes, in bytes. Always between two characters.
	at: usize,
	/// Where what is marked begins or ends, the place being its other end.
	mark: Option<usize>,
	/// What the text and the place were before each change, the last one last.
	past: Vec<(String, usize)>,
	/// The last change, while the next may be undone together with it.
	last: Option<Change>,
}

impl Field {
	/// A field that holds this text, with the place at its end.
	pub(crate) const fn new(text: String) -> Self {
		let at = text.len();
		Self {
			text,
			at,
			mark: None,
			past: Vec::new(),
			last: None,
		}
	}

	/// What is typed so far.
	pub(crate) fn text(&self) -> &str {
		&self.text
	}

	/// What is marked, from where to where; `None` where nothing is.
	fn marked(&self) -> Option<(usize, usize)> {
		let mark = self.mark.filter(|mark| *mark != self.at)?;
		Some((mark.min(self.at), mark.max(self.at)))
	}

	/// The text that is marked; `None` where none is.
	pub(crate) fn marked_text(&self) -> Option<&str> {
		self.marked().map(|(from, to)| &self.text[from..to])
	}

	/// What stands before the place, and after it.
	fn parts(&self) -> (&str, &str) {
		self.text.split_at(self.at)
	}

	/// Keeps what there is before it is changed. What is typed is undone word
	/// by word, and characters taken out one after another at once.
	fn keep(&mut self, change: Option<Change>) {
		let goes_on = match (self.last, change) {
			(Some(Change::Typed(was_space)), Some(Change::Typed(is_space))) => {
				is_space || !was_space
			}
			(last, Some(Change::TakenOut)) => last == Some(Change::TakenOut),
			_ => false,
		};
		self.last = change;
		if goes_on {
			return;
		}
		if self.past.len() == UNDONE {
			self.past.remove(0);
		}
		self.past.push((self.text.clone(), self.at));
	}

	/// Takes the last change back.
	fn undo(&mut self) {
		self.last = None;
		self.mark = None;
		if let Some((text, at)) = self.past.pop() {
			(self.text, self.at) = (text, at);
		}
	}

	/// Puts text in at the place, instead of what is marked, and goes past it. Tabs become spaces and
	/// other characters a terminal acts on are left out: a paste may hold any.
	pub(crate) fn insert(&mut self, text: &str) {
		self.put(text, None);
	}

	/// The same for a change that may be one with the last.
	fn put(&mut self, text: &str, change: Option<Change>) {
		let text = text.replace("\r\n", "\n").replace('\r', "\n");
		let text = crate::text::plain(&text).replace('\t', "    ");
		if text.is_empty() {
			return;
		}
		if let Some((from, to)) = self.marked() {
			self.keep(None);
			self.text.replace_range(from..to, "");
			self.at = from;
			// What is typed after it is undone with it.
			self.last = change;
		} else {
			self.keep(change);
		}
		self.mark = None;
		self.text.insert_str(self.at, &text);
		self.at += text.len();
	}

	/// Takes out what is between two places, and goes there.
	fn take_out(&mut self, from: usize, to: usize, change: Option<Change>) {
		self.mark = None;
		if from < to {
			self.keep(change);
			self.text.replace_range(from..to, "");
			self.at = from;
		}
	}

	/// How many bytes the character before the place takes; 0 at the start.
	fn before(&self) -> usize {
		self.parts()
			.0
			.graphemes(true)
			.next_back()
			.map_or(0, str::len)
	}

	/// How many bytes the character after the place takes; 0 at the end.
	fn after(&self) -> usize {
		self.parts().1.graphemes(true).next().map_or(0, str::len)
	}

	/// Where the word before the place starts, past what is no word.
	fn word_start(&self) -> usize {
		let mut start = self.at;
		for piece in self.parts().0.split_word_bounds().rev() {
			start -= piece.len();
			if piece.chars().any(char::is_alphanumeric) {
				break;
			}
		}
		start
	}

	/// Where the word after the place ends, past what is no word.
	fn word_end(&self) -> usize {
		let mut end = self.at;
		for piece in self.parts().1.split_word_bounds() {
			end += piece.len();
			if piece.chars().any(char::is_alphanumeric) {
				break;
			}
		}
		end
	}

	/// Where the place's line starts.
	fn line_start(&self) -> usize {
		self.parts().0.rfind('\n').map_or(0, |at| at + 1)
	}

	/// Where the line that starts at `start` ends.
	fn line_end(&self, start: usize) -> usize {
		self.text[start..]
			.find('\n')
			.map_or(self.text.len(), |at| start + at)
	}

	/// The lines in which the text is shown in so many columns, broken at its
	/// own breaks too, and where among them the place is, as a line and a
	/// column.
	pub(crate) fn lines(&self, room: usize) -> (Vec<String>, (usize, usize)) {
		let (shown, line) = self.laid(room);
		let (start, text) = &shown[line];
		let column = width(&text[..self.at - start]).min(room);
		let lines = shown.into_iter().map(|(_, text)| text).collect();
		(lines, (line, column))
	}

	/// The same lines, each with where it starts in the text, and which of them
	/// the place is on. They are those of the whole text, so that they do not
	/// move with the place.
	fn laid(&self, room: usize) -> (Vec<(usize, String)>, usize) {
		let mut shown = Vec::new();
		let mut start = 0;
		for given in self.text.split('\n') {
			for line in flow(given, room) {
				let next = start + line.len();
				shown.push((start, line));
				start = next;
			}
			// The break itself is a character too.
			start += 1;
		}
		// At the end of a broken line the place is on the next.
		let line = shown.iter().rposition(|(start, _)| *start <= self.at);
		(shown, line.unwrap_or(0))
	}

	/// Goes to what is shown at this line and column where there are `room`
	/// columns: before the character there, or to the end of a line that is
	/// shorter.
	fn go_to(&mut self, line: usize, column: usize, room: usize) {
		self.last = None;
		let (shown, _) = self.laid(room);
		let Some((start, text)) = shown.get(line) else {
			self.at = self.text.len();
			return;
		};
		let (mut at, mut taken) = (*start, 0);
		// The end of a broken line is the start of the next.
		let is_broken = shown
			.get(line + 1)
			.is_some_and(|(next, _)| *next == start + text.len());
		let end = start + text.len();
		for character in text.graphemes(true) {
			taken += width(character);
			if taken > column || (is_broken && at + character.len() == end) {
				break;
			}
			at += character.len();
		}
		self.at = at;
	}

	/// Goes to where a click was, and says whether it was on the field. What is
	/// marked by [`drag`](Self::drag) after that begins there.
	pub(crate) fn click(&mut self, at: Position, laid: Laid) -> bool {
		if !laid.area.contains(at) {
			return false;
		}
		self.go_to_position(at, laid);
		self.mark = Some(self.at);
		true
	}

	/// Marks up to where the mouse was dragged, beside the field to its end
	/// there.
	pub(crate) fn drag(&mut self, at: Position, laid: Laid) {
		let last = laid.area.bottom().saturating_sub(1).max(laid.area.y);
		let at = Position::new(at.x, at.y.clamp(laid.area.y, last));
		self.go_to_position(at, laid);
	}

	/// Goes to what is shown at this position.
	fn go_to_position(&mut self, at: Position, laid: Laid) {
		let line = laid.top + usize::from(at.y - laid.area.y);
		let column = usize::from(at.x.saturating_sub(laid.left));
		self.go_to(line, column, laid.room());
	}

	/// Shows what is marked, where the last drawing put the text.
	pub(crate) fn show_marked(&self, screen: &mut Buffer, laid: Laid) {
		let Some((from, to)) = self.marked() else {
			return;
		};
		let (shown, _) = self.laid(laid.room());
		let rows = usize::from(laid.area.height);
		let lines = shown.iter().skip(laid.top).take(rows);
		for ((start, text), y) in lines.zip(laid.area.y..) {
			let mut taken = 0;
			let mut at = *start;
			for character in text.graphemes(true) {
				let wide = width(character);
				for column in taken..taken + wide {
					let x = u16::try_from(column).unwrap_or(u16::MAX);
					let x = laid.left.saturating_add(x);
					let place = Position::new(x, y);
					if (from..to).contains(&at)
						&& laid.area.contains(place)
						&& let Some(cell) = screen.cell_mut(place)
					{
						cell.modifier.toggle(Modifier::REVERSED);
					}
				}
				taken += wide;
				at += character.len();
			}
		}
	}

	/// Goes up a line as they are shown, or to the start from the first.
	fn up(&mut self, room: usize) {
		let (_, (line, column)) = self.lines(room);
		match line.checked_sub(1) {
			Some(above) => self.go_to(above, column, room),
			None => self.at = 0,
		}
	}

	/// Goes down a line as they are shown, or to the end from the last.
	fn down(&mut self, room: usize) {
		let (_, (line, column)) = self.lines(room);
		self.go_to(line + 1, column, room);
	}

	/// Does what a key does in any field, by where the last drawing put its
	/// text. What sends the text or leaves it is for the caller. Returns text
	/// that is to be copied: with Shift the keys that go elsewhere mark what is
	/// between, and Ctrl with `c` or `x` copies that or cuts it out.
	///
	/// Terminals keep some keys for themselves and send others as something
	/// else: Option with an arrow comes from many on a Mac as Alt with `b` or
	/// `f`, and Command with one as Ctrl with `a` or `e`. So there is more than
	/// one key for most.
	pub(crate) fn key(&mut self, key: KeyEvent, laid: Laid) -> Option<String> {
		let has = |modifier| key.modifiers.contains(modifier);
		let (control, alt) =
			(has(KeyModifiers::CONTROL), has(KeyModifiers::ALT));
		let by_word = control || alt;
		if control
			&& !alt
			&& let KeyCode::Char(letter @ ('c' | 'C' | 'x' | 'X')) = key.code
		{
			let (from, to) = self.marked()?;
			let text = self.text[from..to].to_owned();
			if letter.eq_ignore_ascii_case(&'x') {
				self.take_out(from, to, None);
			}
			return Some(text);
		}
		if let KeyCode::Backspace | KeyCode::Delete = key.code
			&& let Some((from, to)) = self.marked()
		{
			self.take_out(from, to, None);
			return None;
		}
		let at = self.at;
		let marked = self.marked();
		let goes = matches!(
			key.code,
			KeyCode::Left
				| KeyCode::Right
				| KeyCode::Up
				| KeyCode::Down
				| KeyCode::Home
				| KeyCode::End
		);
		if goes && has(KeyModifiers::SHIFT) {
			self.mark = self.mark.or(Some(at));
		} else if goes || !is_change(key) {
			self.mark = None;
		}
		match key.code {
			// To the end of what was marked, and not past it.
			KeyCode::Left if self.mark.is_none() && marked.is_some() => {
				self.at = marked.map_or(at, |(from, _)| from);
			}
			KeyCode::Right if self.mark.is_none() && marked.is_some() => {
				self.at = marked.map_or(at, |(_, to)| to);
			}
			KeyCode::Enter => self.insert("\n"),
			KeyCode::Tab => self.insert("\t"),
			// AltGr, which types characters on many keyboards, comes as both.
			KeyCode::Char(letter) if control == alt => {
				let change = Change::Typed(letter.is_whitespace());
				self.put(letter.encode_utf8(&mut [0; 4]), Some(change));
			}
			KeyCode::Char(letter) => {
				// With Shift or Caps Lock some terminals send the capital.
				let letter = letter.to_ascii_lowercase();
				if control {
					self.control(letter);
				} else {
					match letter {
						'b' => self.at = self.word_start(),
						'f' => self.at = self.word_end(),
						'd' => self.take_out(at, self.word_end(), None),
						_ => {}
					}
				}
			}
			KeyCode::Backspace if by_word => {
				self.take_out(self.word_start(), at, None);
			}
			KeyCode::Backspace => self.backspace(),
			KeyCode::Delete if by_word => {
				self.take_out(at, self.word_end(), None);
			}
			KeyCode::Delete => {
				let change = Some(Change::TakenOut);
				self.take_out(at, at + self.after(), change);
			}
			KeyCode::Left if by_word => self.at = self.word_start(),
			KeyCode::Right if by_word => self.at = self.word_end(),
			KeyCode::Left => self.at -= self.before(),
			KeyCode::Right => self.at += self.after(),
			KeyCode::Up => self.up(laid.room()),
			KeyCode::Down => self.down(laid.room()),
			KeyCode::Home => self.at = self.line_start(),
			KeyCode::End => self.at = self.line_end(at),
			_ => {}
		}
		// What is typed elsewhere is a change of its own.
		if self.at != at && !is_change(key) {
			self.last = None;
		}
		None
	}

	/// Takes out the character before the place.
	fn backspace(&mut self) {
		let start = self.at - self.before();
		self.take_out(start, self.at, Some(Change::TakenOut));
	}

	/// Does what Ctrl with a letter does.
	fn control(&mut self, letter: char) {
		let at = self.at;
		match letter {
			'a' => self.at = self.line_start(),
			'e' => self.at = self.line_end(at),
			'j' => self.insert("\n"),
			// What some terminals send for Backspace.
			'h' => self.backspace(),
			'k' => self.take_out(at, self.line_end(at), None),
			'u' => self.take_out(self.line_start(), at, None),
			'w' => self.take_out(self.word_start(), at, None),
			// The second is how Ctrl with an underscore arrives, which undoes
			// in a shell.
			'z' | '7' | '_' => self.undo(),
			_ => {}
		}
	}
}

/// Whether a key can change the text, and not only go elsewhere in it, as some
/// letters do with Ctrl or Alt.
const fn is_change(key: KeyEvent) -> bool {
	let control = key.modifiers.contains(KeyModifiers::CONTROL);
	let alt = key.modifiers.contains(KeyModifiers::ALT);
	match key.code {
		KeyCode::Char('a' | 'A' | 'e' | 'E') => !control || alt,
		KeyCode::Char('b' | 'B' | 'f' | 'F') => !alt || control,
		KeyCode::Char(_)
		| KeyCode::Backspace
		| KeyCode::Delete
		| KeyCode::Enter
		| KeyCode::Tab => true,
		_ => false,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The field's text with a bar at the place.
	fn shown(field: &Field) -> String {
		let (before, after) = field.parts();
		format!("{before}|{after}")
	}

	/// The text of this field after these keys, with a bar at the place.
	fn after(field: &mut Field, keys: &[(KeyCode, KeyModifiers)]) -> String {
		for (code, modifiers) in keys {
			field.key(KeyEvent::new(*code, *modifiers), Laid::default());
		}
		shown(field)
	}

	/// A field with the place where the bar is in this text.
	fn field_of(text: &str) -> Field {
		let (before, after) = text.split_once('|').expect("it has a bar");
		Field {
			at: before.len(),
			..Field::new(format!("{before}{after}"))
		}
	}

	/// No modifier, Ctrl and Alt, for short.
	const PLAIN: KeyModifiers = KeyModifiers::NONE;
	/// See [`PLAIN`].
	const CONTROL: KeyModifiers = KeyModifiers::CONTROL;
	/// See [`PLAIN`].
	const ALT: KeyModifiers = KeyModifiers::ALT;

	/// See [`PLAIN`].
	const SHIFT: KeyModifiers = KeyModifiers::SHIFT;

	#[test]
	fn what_is_marked_is_copied_cut_or_replaced() {
		let mut field = field_of("one |two\nthree");
		let right = (KeyCode::Right, SHIFT);
		after(&mut field, &[right, right]);
		assert_eq!(field.marked_text(), Some("tw"));
		let mut key = |code, modifiers| {
			let key = KeyEvent::new(code, modifiers);
			let copied = field.key(key, Laid::default());
			(copied, shown(&field), field.marked_text().is_some())
		};
		let text = |text: &str| text.to_owned();
		let copied = key(KeyCode::Char('c'), CONTROL);
		assert_eq!(copied, (Some(text("tw")), text("one tw|o\nthree"), true));
		// Going elsewhere leaves it at its end, and marks nothing.
		let left = key(KeyCode::Left, PLAIN);
		assert_eq!(left, (None, text("one |two\nthree"), false));
		assert_eq!(key(KeyCode::Char('c'), CONTROL).0, None);
		key(KeyCode::Right, SHIFT | ALT);
		let cut = key(KeyCode::Char('x'), CONTROL);
		assert_eq!(cut, (Some(text("two")), text("one |\nthree"), false));
		assert_eq!(key(KeyCode::Char('z'), CONTROL).1, "one two|\nthree");
		key(KeyCode::Down, SHIFT);
		// What is typed is there instead, and all of it is undone at once.
		key(KeyCode::Char('a'), PLAIN);
		assert_eq!(key(KeyCode::Char('b'), PLAIN).1, "one twoab|");
		assert_eq!(key(KeyCode::Char('z'), CONTROL).1, "one two\nthree|");
		key(KeyCode::Home, SHIFT);
		assert_eq!(key(KeyCode::Backspace, PLAIN).1, "one two\n|");
	}

	#[test]
	fn dragging_marks_and_shows_it() {
		let mut field = Field::new("支払い one two".to_owned());
		let laid = Laid {
			area: Rect::new(0, 1, 12, 2),
			left: 1,
			top: 0,
			room: 11,
		};
		assert!(field.click(Position::new(3, 1), laid));
		assert_eq!(field.marked_text(), None);
		field.drag(Position::new(3, 9), laid);
		assert_eq!(field.marked_text(), Some("払い one tw"));
		let mut screen = Buffer::empty(Rect::new(0, 0, 14, 4));
		field.show_marked(&mut screen, laid);
		let is_marked = |x, y| screen[(x, y)].modifier == Modifier::REVERSED;
		assert!(!is_marked(2, 1) && is_marked(3, 1) && is_marked(10, 1));
		assert!(is_marked(1, 2) && is_marked(2, 2) && !is_marked(3, 2));
		field.insert("x");
		assert_eq!(shown(&field), "支x|o");
	}

	/// Each terminal has its own keys for the same.
	#[test]
	fn it_goes_and_takes_out_by_words() {
		let back = [
			(KeyCode::Left, ALT),
			(KeyCode::Left, CONTROL),
			(KeyCode::Char('b'), ALT),
		];
		for key in back {
			let mut field = field_of("it doesn't, 支払い é|t\nx");
			assert_eq!(after(&mut field, &[key]), "it doesn't, 支払い |ét\nx");
			let mut field = field_of("it doesn't, |so");
			assert_eq!(after(&mut field, &[key]), "it |doesn't, so");
			assert_eq!(after(&mut field, &[key, key]), "|it doesn't, so");
		}
		let on = [
			(KeyCode::Right, ALT),
			(KeyCode::Right, CONTROL),
			(KeyCode::Char('f'), ALT),
		];
		for key in on {
			let mut field = field_of("on|e, two!");
			assert_eq!(after(&mut field, &[key]), "one|, two!");
			assert_eq!(after(&mut field, &[key]), "one, two|!");
			assert_eq!(after(&mut field, &[key, key]), "one, two!|");
		}
		let out = [
			(KeyCode::Backspace, ALT),
			(KeyCode::Backspace, CONTROL),
			(KeyCode::Char('w'), CONTROL),
		];
		for key in out {
			let mut field = field_of("one two, |three");
			assert_eq!(after(&mut field, &[key]), "one |three");
			assert_eq!(after(&mut field, &[key, key]), "|three");
		}
		let out_on = [
			(KeyCode::Delete, ALT),
			(KeyCode::Delete, CONTROL),
			(KeyCode::Char('d'), ALT),
		];
		for key in out_on {
			assert_eq!(after(&mut field_of("one| two."), &[key]), "one|.");
		}
	}

	/// As in a shell, and only within the line.
	#[test]
	fn it_goes_and_takes_out_by_lines() {
		for (letter, then) in [
			('a', "one\n|two\nthree"),
			('e', "one\ntwo|\nthree"),
			('u', "one\n|o\nthree"),
			('k', "one\ntw|\nthree"),
		] {
			let mut field = field_of("one\ntw|o\nthree");
			let key = (KeyCode::Char(letter), CONTROL);
			assert_eq!(after(&mut field, &[key]), then, "{letter}");
			// There is nothing more on the line to do it to.
			assert_eq!(after(&mut field, &[key]), then, "{letter}");
		}
	}

	/// What is typed after going elsewhere is taken back by itself, whichever
	/// key went there.
	#[test]
	fn what_is_typed_elsewhere_is_taken_back_alone() {
		for go in [
			(KeyCode::Home, PLAIN),
			(KeyCode::Char('a'), CONTROL),
			(KeyCode::Char('A'), CONTROL),
			(KeyCode::Char('b'), ALT),
			(KeyCode::Left, ALT),
		] {
			let mut field = Field::default();
			let typed = |letter| (KeyCode::Char(letter), PLAIN);
			after(&mut field, &[typed('i'), typed('t'), go, typed('x')]);
			let undo = [(KeyCode::Char('z'), CONTROL)];
			assert_eq!(after(&mut field, &undo), "|it", "{go:?}");
		}
	}

	/// Letters with a modifier are commands, but for AltGr's.
	#[test]
	fn only_what_types_a_character_types_one() {
		let mut field = Field::default();
		let both = CONTROL | ALT;
		let keys = [
			(KeyCode::Char('@'), both),
			(KeyCode::Char('A'), KeyModifiers::SHIFT),
			(KeyCode::Char('x'), CONTROL),
			(KeyCode::Char('x'), ALT),
			(KeyCode::F(1), PLAIN),
		];
		assert_eq!(after(&mut field, &keys), "@A|");
	}

	/// A word at a time comes back, not a letter, and never more than was lost.
	#[test]
	fn a_change_can_be_undone() {
		let undo = (KeyCode::Char('z'), CONTROL);
		let mut field = Field::new("so ".to_owned());
		for letter in "one two".chars() {
			after(&mut field, &[(KeyCode::Char(letter), PLAIN)]);
		}
		assert_eq!(after(&mut field, &[undo]), "so one |");
		assert_eq!(after(&mut field, &[undo]), "so |");
		assert_eq!(after(&mut field, &[undo]), "so |");
		field.insert("a paste of words");
		let back = (KeyCode::Backspace, PLAIN);
		after(&mut field, &[back, back, back]);
		assert_eq!(after(&mut field, &[undo]), "so a paste of words|");
		after(&mut field, &[(KeyCode::Char('u'), CONTROL)]);
		assert_eq!(shown(&field), "|");
		assert_eq!(after(&mut field, &[undo]), "so a paste of words|");
		assert_eq!(after(&mut field, &[undo]), "so |");
		// What is typed elsewhere is not one with it.
		let typed = |letter| (KeyCode::Char(letter), PLAIN);
		let left = (KeyCode::Left, PLAIN);
		after(&mut field, &[typed('b'), left, typed('a')]);
		assert_eq!(shown(&field), "so a|b");
		assert_eq!(after(&mut field, &[undo]), "so |b");
	}

	/// What is typed shows its own breaks, and the place is where the next
	/// character will stand.
	#[test]
	fn its_lines_say_where_the_place_is() {
		let lines = |text: &str, room| field_of(text).lines(room);
		let all = |all: &[&str]| -> Vec<String> {
			all.iter().map(|&it| it.to_owned()).collect()
		};
		let two = all(&["one", "two"]);
		assert_eq!(lines("one\ntwo|", 9), (two.clone(), (1, 3)));
		assert_eq!(lines("one\n|two", 9), (two.clone(), (1, 0)));
		assert_eq!(lines("one|\ntwo", 9), (two, (0, 3)));
		assert_eq!(lines("one\n|", 9), (all(&["one", ""]), (1, 0)));
		assert_eq!(lines("\n\na|", 9), (all(&["", "", "a"]), (2, 1)));
		// Broken for want of room, it goes on beneath.
		let broken = all(&["one two ", "three"]);
		assert_eq!(lines("one two |three", 8), (broken, (1, 0)));
		assert_eq!(lines("|", 8), (all(&[""]), (0, 0)));
	}

	/// A click on any character leads to just before it, and one past a line to
	/// its end.
	#[test]
	fn a_click_leads_to_what_is_shown_there() {
		// Shown as "one two ", "支払い", "é" and "end".
		let mut field = Field::new("one two 支払いé\nend".to_owned());
		let laid = Laid {
			area: Rect::new(0, 5, 20, 3),
			left: 2,
			top: 0,
			room: 8,
		};
		for (x, y, then) in [
			(2, 5, "|one two 支払いé\nend"),
			(6, 5, "one |two 支払いé\nend"),
			// In the margin before a line, and past a broken one.
			(0, 5, "|one two 支払いé\nend"),
			(19, 5, "one two| 支払いé\nend"),
			// The second half of a wide character is that character too.
			(4, 6, "one two 支|払いé\nend"),
			(5, 6, "one two 支|払いé\nend"),
			(19, 6, "one two 支払いé|\nend"),
			(3, 7, "one two 支払いé\ne|nd"),
			(19, 7, "one two 支払いé\nend|"),
		] {
			assert!(field.click(Position::new(x, y), laid));
			assert_eq!(shown(&field), then, "{x} {y}");
		}
		assert!(!field.click(Position::new(3, 4), laid));
		assert!(!field.click(Position::new(3, 8), laid));
		// Of a long text the first lines may be out of sight.
		let laid = Laid { top: 1, ..laid };
		assert!(field.click(Position::new(2, 5), laid));
		assert_eq!(shown(&field), "one two |支払いé\nend");
	}

	/// A long question is one line to the program and several to a person.
	#[test]
	fn up_and_down_go_by_the_lines_as_they_are_shown() {
		let laid = Laid {
			room: 8,
			..Laid::default()
		};
		let mut field = field_of("one two three fo|ur");
		let mut go = |code| {
			field.key(KeyEvent::from(code), laid);
			shown(&field)
		};
		// Shown as "one two ", "three " and "four".
		assert_eq!(go(KeyCode::Up), "one two th|ree four");
		assert_eq!(go(KeyCode::Up), "on|e two three four");
		assert_eq!(go(KeyCode::Up), "|one two three four");
		assert_eq!(go(KeyCode::Down), "one two |three four");
		assert_eq!(go(KeyCode::Down), "one two three |four");
		assert_eq!(go(KeyCode::Down), "one two three four|");
	}

	/// Presses a key by itself.
	fn press(field: &mut Field, code: KeyCode) {
		field.key(KeyEvent::from(code), Laid::default());
	}

	/// A family, a flag and an accent are each one character to a person, and
	/// half of one left behind could not be read.
	#[test]
	fn it_goes_by_what_a_person_sees_as_a_character() {
		let mut field = Field::new("a👨‍👩‍👧e\u{301}".to_owned());
		press(&mut field, KeyCode::Backspace);
		assert_eq!(shown(&field), "a👨‍👩‍👧|");
		press(&mut field, KeyCode::Left);
		assert_eq!(shown(&field), "a|👨‍👩‍👧");
		press(&mut field, KeyCode::Delete);
		press(&mut field, KeyCode::Delete);
		assert_eq!(shown(&field), "a|");
		press(&mut field, KeyCode::Left);
		press(&mut field, KeyCode::Left);
		press(&mut field, KeyCode::Backspace);
		assert_eq!(shown(&field), "|a");
		press(&mut field, KeyCode::Right);
		press(&mut field, KeyCode::Right);
		assert_eq!(shown(&field), "a|");
	}

	/// A reply may have several lines.
	#[test]
	fn it_moves_between_lines() {
		let mut field = Field::new("first\nab\nthird".to_owned());
		press(&mut field, KeyCode::Up);
		assert_eq!(shown(&field), "first\nab|\nthird");
		press(&mut field, KeyCode::Up);
		assert_eq!(shown(&field), "fi|rst\nab\nthird");
		press(&mut field, KeyCode::Up);
		assert_eq!(shown(&field), "|first\nab\nthird");
		press(&mut field, KeyCode::End);
		press(&mut field, KeyCode::Down);
		assert_eq!(shown(&field), "first\nab|\nthird");
		press(&mut field, KeyCode::Home);
		press(&mut field, KeyCode::Down);
		press(&mut field, KeyCode::Down);
		assert_eq!(shown(&field), "first\nab\nthird|");
	}

	/// Text copied from a terminal or a web page is drawn as it is typed.
	#[test]
	fn a_paste_goes_in_at_the_place_as_plain_text() {
		let mut field = Field::new("ad".to_owned());
		press(&mut field, KeyCode::Left);
		field.insert("b\r\n\x1b[31mc\t\x07");
		assert_eq!(shown(&field), "ab\nc    |d");
	}
}
