//! Fitting text to a number of columns, as a terminal counts them.

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// How many columns text takes on one line.
pub(crate) fn width(text: &str) -> usize {
	text.width()
}

/// Text as runs of spaces and runs of anything else, in turn. A mark stays with
/// the word it is at: a line that begins with a closing quote reads badly.
fn runs(text: &str) -> impl Iterator<Item = &str> {
	let mut rest = text;
	std::iter::from_fn(move || {
		let is_space = rest.chars().next()?.is_whitespace();
		let end = rest.find(|c: char| c.is_whitespace() != is_space);
		let (run, after) = rest.split_at(end.unwrap_or(rest.len()));
		rest = after;
		Some(run)
	})
}

/// Text broken into lines of at most `room` columns: at its own breaks, else
/// between words, and within a word only when it is longer than a line. There
/// is always a line, if an empty one.
pub(crate) fn wrap(text: &str, room: usize) -> Vec<String> {
	let room = room.max(1);
	let mut lines = Vec::new();
	for given in text.split('\n') {
		let mut line = String::new();
		for word in runs(given) {
			if width(&line) + width(word) <= room {
				line.push_str(word);
				continue;
			}
			// The space a line is broken at is not carried over.
			if word.chars().all(char::is_whitespace) {
				lines.push(std::mem::take(&mut line));
				continue;
			}
			if !line.is_empty() {
				lines.push(std::mem::take(&mut line));
			}
			let mut pieces = chop(word, room);
			line = pieces.pop().unwrap_or_default();
			lines.append(&mut pieces);
		}
		lines.push(line);
	}
	for line in &mut lines {
		line.truncate(line.trim_end().len());
	}
	lines
}

/// Text cut every `room` columns, wherever that falls. A character wider than
/// a line has one to itself.
fn chop(text: &str, room: usize) -> Vec<String> {
	let mut lines = vec![String::new()];
	let mut taken = 0;
	for character in text.graphemes(true) {
		let wide = width(character);
		if taken + wide > room && taken > 0 {
			lines.push(String::new());
			taken = 0;
		}
		if let Some(line) = lines.last_mut() {
			line.push_str(character);
		}
		taken += wide;
	}
	lines
}

/// What a field shows of the text typed in it: lines broken as [`wrap`] breaks
/// them, but with every character kept on one, so that each has a place. The
/// spaces a line is broken at stay at its end, past its room if need be.
fn flow(text: &str, room: usize) -> Vec<String> {
	let room = room.max(1);
	let mut lines = vec![String::new()];
	for word in runs(text) {
		let taken = lines.last().map_or(0, |line| width(line));
		let is_space = word.chars().all(char::is_whitespace);
		if taken + width(word) <= room || (is_space && taken > 0) {
			if let Some(line) = lines.last_mut() {
				line.push_str(word);
			}
		} else {
			if taken == 0 {
				lines.pop();
			}
			lines.append(&mut chop(word, room));
		}
	}
	lines
}

/// The lines of the text typed in a field, before the place in it and after,
/// broken at its own breaks too; and where among them the place is, as a line
/// and a column.
pub(crate) fn typed(
	(before, after): (&str, &str),
	room: usize,
) -> (Vec<String>, (usize, usize)) {
	// The lines are those of the whole text, so that they do not move with the
	// place, which is found by counting through them.
	let mut lines = Vec::new();
	let (mut at, mut left) = ((0, 0), Some(before.len()));
	for given in format!("{before}{after}").split('\n') {
		let shown = flow(given, room);
		let last = shown.len() - 1;
		for (n, line) in shown.into_iter().enumerate() {
			if let Some(past) = left {
				// At the end of a broken line the place is on the next.
				let is_last_here = n == last && past == line.len();
				if past < line.len() || is_last_here {
					at = (lines.len(), width(&line[..past]).min(room));
					left = None;
				} else {
					left = Some(past - line.len());
				}
			}
			lines.push(line);
		}
		// The break itself is a character too.
		left = left.map(|left| left.saturating_sub(1));
	}
	(lines, at)
}

/// Text cut to `room` columns, a cut one ending in an ellipsis.
pub(crate) fn cut(text: &str, room: usize) -> String {
	if width(text) <= room {
		return text.to_owned();
	}
	if room == 0 {
		return String::new();
	}
	let mut kept = chop(text, room - 1).swap_remove(0);
	if width(&kept) >= room {
		kept.clear();
	}
	kept + "…"
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A line too long is cut off by the terminal, and what is past it lost.
	#[test]
	fn no_line_is_wider_than_its_room() {
		let texts = [
			"Which payment provider should we integrate first?",
			"https://example.test/a/very/long/address/without/a/space",
			"支払いプロバイダーを選んでください",
			"👨‍👩‍👧👨‍👩‍👧 family e\u{301}e\u{301}e\u{301}",
			"",
		];
		for text in texts {
			for room in 2..30 {
				let lines = wrap(text, room);
				assert!(lines.iter().all(|line| width(line) <= room));
				let bare = |text: &str| text.replace(' ', "");
				assert_eq!(bare(&lines.concat()), bare(text), "{room}");
				assert!(width(&cut(text, room)) <= room);
			}
		}
	}

	/// Where the next character goes is found by counting those before it.
	#[test]
	fn what_is_typed_keeps_every_character() {
		for text in ["one two  three ", "  a longest", "支払い é", "", "   "]
		{
			for room in 1..12 {
				assert_eq!(flow(text, room).concat(), text, "{room}");
			}
		}
		assert_eq!(flow("one two three", 8), ["one two ", "three"]);
		assert_eq!(flow("one two  three", 7), ["one two  ", "three"]);
	}

	/// What is typed shows its own breaks, and the place is where the next
	/// character will stand.
	#[test]
	fn typed_text_breaks_where_it_was_broken() {
		let lines = |all: &[&str]| -> Vec<String> {
			all.iter().map(|&it| it.to_owned()).collect()
		};
		let two = lines(&["one", "two"]);
		assert_eq!(typed(("one\ntwo", ""), 9), (two.clone(), (1, 3)));
		assert_eq!(typed(("one\n", "two"), 9), (two.clone(), (1, 0)));
		assert_eq!(typed(("one", "\ntwo"), 9), (two, (0, 3)));
		assert_eq!(typed(("one\n", ""), 9), (lines(&["one", ""]), (1, 0)));
		assert_eq!(typed(("\n\na", ""), 9), (lines(&["", "", "a"]), (2, 1)));
		// Broken for want of room, it goes on beneath.
		let broken = lines(&["one two ", "three"]);
		assert_eq!(typed(("one two ", "three"), 8), (broken, (1, 0)));
		assert_eq!(typed(("", ""), 8), (lines(&[""]), (0, 0)));
	}

	/// Words are kept whole where they can be, and the text's breaks are its
	/// own.
	#[test]
	fn lines_break_between_words() {
		let lines = wrap("one two  three\n\nfour", 8);
		assert_eq!(lines, ["one two", "three", "", "four"]);
		assert_eq!(wrap("a longest", 5), ["a", "longe", "st"]);
		assert_eq!(
			wrap("in \"Dec 23\", then", 7),
			["in \"Dec", "23\",", "then"]
		);
		assert_eq!([cut("abcd", 4), cut("abcde", 4)], ["abcd", "abc…"]);
		assert_eq!([cut("支払い", 4), cut("支", 1)], ["支…", "…"]);
	}
}
