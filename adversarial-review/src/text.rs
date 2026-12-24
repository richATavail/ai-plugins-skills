//! Text as it may be shown in a terminal. A finding is a model's words about
//! somebody's code, and a file may be anybody's: neither may act on the
//! terminal, or pass for a part of the view.

use std::sync::LazyLock;

use regex::Regex;

/// Compiles a pattern written in this crate.
fn pattern(source: &str) -> Regex {
	Regex::new(source).expect("the pattern is a constant of this crate")
}

/// Whether a character is white space.
pub(crate) const fn is_space(c: char) -> bool {
	matches!(
		c,
		'\t'..='\r'
			| ' ' | '\u{a0}'
			| '\u{1680}'
			| '\u{2000}'..='\u{200a}'
			| '\u{2028}'
			| '\u{2029}'
			| '\u{202f}'
			| '\u{205f}'
			| '\u{3000}'
			| '\u{feff}'
	)
}

/// Text without the white space around it.
pub(crate) fn trim(text: &str) -> &str {
	text.trim_matches(is_space)
}

/// Each run of white space made one space, and none left at either end.
pub(crate) fn flat(text: &str) -> String {
	text.split(is_space)
		.filter(|word| !word.is_empty())
		.collect::<Vec<_>>()
		.join(" ")
}

/// What a terminal acts on: a sequence carrying text of its own, up to its
/// end; one that styles or moves; any other escape; a control character left
/// over, but for line breaks and tabs; and the characters that reorder the
/// text around them. A sequence whose text never ends loses only its opening,
/// so that it cannot swallow what follows.
static ACTED_ON: LazyLock<Regex> = LazyLock::new(|| {
	pattern(
		&[
			r"(?:\x1b[P\]X^_]|[\x{90}\x{98}\x{9d}-\x{9f}])[^\x07\x1b\x{90}\x{98}\x{9c}-\x{9f}]*(?:\x07|\x1b\\|\x{9c})",
			r"(?:\x1b\[|\x{9b})[0-?]*[ -/]*[@-~]",
			r"\x1b[ -/]*[0-~]",
			r"[\p{Cc}--\n\t]",
			r"[\x{61c}\x{200e}\x{200f}\x{202a}-\x{202e}\x{2066}-\x{2069}]",
		]
		.join("|"),
	)
});

/// Text as an agent or a person may be shown it: nothing in it that a
/// terminal acts on or that reorders it. A title may be anyone's, and a
/// ledger holds what other programs wrote.
pub(crate) fn plain(text: &str) -> String {
	ACTED_ON
		.replace_all(text, "")
		.replace(['\u{2028}', '\u{2029}'], "\n")
}

/// The same on one line: a break in a title would draw what passes for
/// another item.
pub(crate) fn plain_line(text: &str) -> String {
	flat(&plain(text))
}

/// Text cut to `width` characters, a cut one ending in an ellipsis.
pub(crate) fn clip(text: &str, width: usize) -> String {
	if text.chars().count() <= width {
		return text.to_owned();
	}
	let kept: String = text.chars().take(width.saturating_sub(1)).collect();
	kept + "…"
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A title could else move the cursor, or draw what passes for a button.
	#[test]
	fn nothing_is_left_that_a_terminal_acts_on() {
		for (given, expected) in [
			("a\x1b[31mb\x1b[0m", "ab"),
			("a\x1b]8;;https://x.test\x07b", "ab"),
			("a\x1b]0;never ends", "a0;never ends"),
			("a\x08\x7f\u{9b}2Jb", "ab"),
			("a\u{202e}b", "ab"),
			("one\u{2028}two\tthree", "one\ntwo\tthree"),
		] {
			assert_eq!(plain(given), expected, "{given:?}");
		}
		assert_eq!(plain_line(" a\r\n\x1b[2J b\t"), "a b");
		assert_eq!([clip("abcd", 4), clip("abcde", 4)], ["abcd", "abc…"]);
	}
}
