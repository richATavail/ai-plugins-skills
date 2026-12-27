//! A field the person types in.

use unicode_segmentation::UnicodeSegmentation;

/// Text being typed, of one line or several, and the place in it. Everything
/// moves by what a person sees as one character, whatever it is made of.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Field {
	/// What is typed so far.
	text: String,
	/// Where the next character goes, in bytes. Always between two characters.
	at: usize,
}

impl Field {
	/// A field that holds this text, with the place at its end.
	pub(crate) const fn new(text: String) -> Self {
		let at = text.len();
		Self { text, at }
	}

	/// What is typed so far.
	pub(crate) fn text(&self) -> &str {
		&self.text
	}

	/// What stands before the place, and after it.
	pub(crate) fn parts(&self) -> (&str, &str) {
		self.text.split_at(self.at)
	}

	/// Puts text in at the place, and goes past it. Tabs become spaces and
	/// other characters a terminal acts on are left out: a paste may hold any.
	pub(crate) fn insert(&mut self, text: &str) {
		let text = text.replace("\r\n", "\n").replace('\r', "\n");
		let text = crate::text::plain(&text).replace('\t', "    ");
		self.text.insert_str(self.at, &text);
		self.at += text.len();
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

	/// Takes out the character before the place.
	pub(crate) fn backspace(&mut self) {
		let start = self.at - self.before();
		self.text.replace_range(start..self.at, "");
		self.at = start;
	}

	/// Takes out the character after the place.
	pub(crate) fn delete(&mut self) {
		let end = self.at + self.after();
		self.text.replace_range(self.at..end, "");
	}

	/// Goes one character back.
	pub(crate) fn left(&mut self) {
		self.at -= self.before();
	}

	/// Goes one character on.
	pub(crate) fn right(&mut self) {
		self.at += self.after();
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

	/// Goes to the start of the line.
	pub(crate) fn home(&mut self) {
		self.at = self.line_start();
	}

	/// Goes to the end of the line.
	pub(crate) fn end(&mut self) {
		self.at = self.line_end(self.at);
	}

	/// Goes to the line that starts at `start`, as far along it as `along`
	/// characters.
	fn go_along(&mut self, start: usize, along: usize) {
		let line = &self.text[start..self.line_end(start)];
		let past: usize = line.graphemes(true).take(along).map(str::len).sum();
		self.at = start + past;
	}

	/// Goes up a line, or to the start of the first.
	pub(crate) fn up(&mut self) {
		let start = self.line_start();
		let along = self.text[start..self.at].graphemes(true).count();
		if start == 0 {
			self.at = 0;
		} else {
			let above =
				self.text[..start - 1].rfind('\n').map_or(0, |at| at + 1);
			self.go_along(above, along);
		}
	}

	/// Goes down a line, or to the end of the last.
	pub(crate) fn down(&mut self) {
		let start = self.line_start();
		let along = self.text[start..self.at].graphemes(true).count();
		let end = self.line_end(start);
		if end == self.text.len() {
			self.at = end;
		} else {
			self.go_along(end + 1, along);
		}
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

	/// A family, a flag and an accent are each one character to a person, and
	/// half of one left behind could not be read.
	#[test]
	fn it_goes_by_what_a_person_sees_as_a_character() {
		let mut field = Field::new("a👨‍👩‍👧e\u{301}".to_owned());
		field.backspace();
		assert_eq!(shown(&field), "a👨‍👩‍👧|");
		field.left();
		assert_eq!(shown(&field), "a|👨‍👩‍👧");
		field.delete();
		field.delete();
		assert_eq!(shown(&field), "a|");
		field.left();
		field.left();
		field.backspace();
		assert_eq!(shown(&field), "|a");
		field.right();
		field.right();
		assert_eq!(shown(&field), "a|");
	}

	/// A reply may have several lines.
	#[test]
	fn it_moves_between_lines() {
		let mut field = Field::new("first\nab\nthird".to_owned());
		field.up();
		assert_eq!(shown(&field), "first\nab|\nthird");
		field.up();
		assert_eq!(shown(&field), "fi|rst\nab\nthird");
		field.up();
		assert_eq!(shown(&field), "|first\nab\nthird");
		field.end();
		field.down();
		assert_eq!(shown(&field), "first\nab|\nthird");
		field.home();
		field.down();
		field.down();
		assert_eq!(shown(&field), "first\nab\nthird|");
	}

	/// Text copied from a terminal or a web page is drawn as it is typed.
	#[test]
	fn a_paste_goes_in_at_the_place_as_plain_text() {
		let mut field = Field::new("ad".to_owned());
		field.left();
		field.insert("b\r\n\x1b[31mc\t\x07");
		assert_eq!(shown(&field), "ab\nc    |d");
	}
}
