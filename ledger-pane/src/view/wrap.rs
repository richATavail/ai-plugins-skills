//! Fitting text to a number of columns, as a terminal counts them.

use std::ops::Range;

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
	let lines = wrap_at(text, room).into_iter();
	lines.map(|at| text[at].to_owned()).collect()
}

/// The same lines, by where in the text each stands.
pub(crate) fn wrap_at(text: &str, room: usize) -> Vec<Range<usize>> {
	let room = room.max(1);
	let mut lines = Vec::new();
	let mut next = 0;
	for given in text.split('\n') {
		let mut line = next..next;
		for word in runs(given) {
			let start = next;
			next += word.len();
			if width(&text[line.clone()]) + width(word) <= room {
				line.end = next;
				continue;
			}
			// The space a line is broken at is not carried over.
			if word.chars().all(char::is_whitespace) {
				lines.push(line);
				line = next..next;
				continue;
			}
			if !line.is_empty() {
				lines.push(line);
			}
			line = start..start;
			for piece in chop(word, room) {
				if !line.is_empty() {
					lines.push(line.clone());
				}
				line = line.end..line.end + piece.len();
			}
		}
		lines.push(line);
		// The break itself.
		next += 1;
	}
	for line in &mut lines {
		line.end = line.start + text[line.clone()].trim_end().len();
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
pub(crate) fn flow(text: &str, room: usize) -> Vec<String> {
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
			// Not by its width: some characters have none.
			if lines.last().is_some_and(String::is_empty) {
				lines.pop();
			}
			lines.append(&mut chop(word, room));
		}
	}
	lines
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
