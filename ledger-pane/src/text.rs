//! How text, times and IDs are written, so that two programs comparing them
//! as text find them alike.
//!
//! "White space" throughout is what `JavaScript` calls so, which the plugin
//! goes by: unlike Rust it counts U+FEFF and does not count U+0085.

use std::sync::LazyLock;

use jiff::{Timestamp, tz::TimeZone};
use regex::Regex;

/// The inside of a character class matching white space.
const SPACE: &str = r"\t-\r \u{a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}";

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

/// Text on one line without control characters, which a terminal would act
/// on: how a ticket's title and status are kept.
pub(crate) fn one_line(text: &str) -> String {
	let kept: String = text
		.chars()
		.filter(|&c| is_space(c) || !c.is_control())
		.collect();
	flat(&kept)
}

/// Text as the database holds it. A NUL becomes U+FFFD, since the `sqlite3`
/// shell the plugin reads with ends text at one.
pub(crate) fn storable(text: &str) -> String {
	text.replace('\0', "\u{fffd}")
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

/// What an ID or a link may not hold: white space, a control character, or an
/// invisible formatting one, any of which could make it read as another.
static UNFIT: LazyLock<Regex> =
	LazyLock::new(|| pattern(&format!(r"[{SPACE}\p{{Cc}}\p{{Cf}}]")));

/// Whether text holds a character no ID or link may; see [`UNFIT`].
pub(crate) fn is_unfit(text: &str) -> bool {
	UNFIT.is_match(text)
}

/// What is not seen in a text, or orders it otherwise.
static HIDDEN: LazyLock<Regex> =
	LazyLock::new(|| pattern(r"[\p{Cc}\p{Cf}\u{2028}\u{2029}]"));

/// The same, with the marks that may lie on or beside a letter.
static UNSEEN: LazyLock<Regex> =
	LazyLock::new(|| pattern(r"[\p{Cc}\p{Cf}\p{Mn}\p{Me}\u{2028}\u{2029}]"));

/// Whether text holds a character that may not be noticed.
pub(crate) fn is_unseen(text: &str) -> bool {
	UNSEEN.is_match(text)
}

/// Whether text holds a character that is not seen.
pub(crate) fn is_hidden(text: &str) -> bool {
	HIDDEN.is_match(text)
}

/// Now, as every time in the ledger is written: UTC to the millisecond,
/// `2026-12-22T15:00:00.000Z`, which sorts as text.
pub(crate) fn now() -> String {
	format!("{:.3}", Timestamp::now())
}

/// The day of such a time where the person is, `Dec 22`. A time no program
/// wrote reads as `?`.
pub(crate) fn day_label(time: &str) -> String {
	time.parse::<Timestamp>().map_or_else(
		|_| "?".to_owned(),
		|at| {
			at.to_zoned(TimeZone::system())
				.strftime("%b %-d")
				.to_string()
		},
	)
}

/// How many seconds ago such a time was, none for one yet to come; `None` for a
/// time no program wrote.
pub(crate) fn seconds_since(time: &str) -> Option<i64> {
	let at = time.parse::<Timestamp>().ok()?;
	Some((Timestamp::now().as_second() - at.as_second()).max(0))
}

/// So many seconds in the largest unit that fits: `now`, `5 min`, `2 h`,
/// `3 days`.
pub(crate) fn age(seconds: i64) -> String {
	match seconds {
		..60 => "now".to_owned(),
		60..3600 => format!("{} min", seconds / 60),
		3600..86_400 => format!("{} h", seconds / 3600),
		86_400..172_800 => "1 day".to_owned(),
		_ => format!("{} days", seconds / 86_400),
	}
}

/// Today where the person is, `2026-12-22`, as a copy's name has it.
pub(crate) fn today() -> String {
	Timestamp::now()
		.to_zoned(TimeZone::system())
		.strftime("%Y-%m-%d")
		.to_string()
}

/// How many characters of a title a session's name keeps, as JavaScript counts
/// them, which the plugin is written in.
const NAME_MOST: usize = 120;

/// A name for a ledger session made for an item at `time`, of the day and
/// the item's title on one line: `Dec 23 · Which store?`. The plugin names
/// one so too, by the cases in `contract/ledger-pane/names`.
pub(crate) fn named_after(time: &str, title: &str) -> String {
	let (day, words) = (day_label(time), flat(title));
	if words.is_empty() {
		return day;
	}
	if words.encode_utf16().count() <= NAME_MOST {
		return format!("{day} · {words}");
	}
	let mut room = NAME_MOST - 1;
	let kept: String = words
		.chars()
		.take_while(|c| {
			let left = room.checked_sub(c.len_utf16());
			room = left.unwrap_or(0);
			left.is_some()
		})
		.collect();
	format!("{day} · {kept}…")
}

/// Crockford's base32, which leaves out I, L, O and U.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// A fresh ID: a letter for what it names and four characters, short enough
/// to type. About a million values make a collision in one project unlikely,
/// not impossible, so whoever writes one checks that it is free.
pub(crate) fn short_id(prefix: char) -> String {
	let drawn =
		(0..4).map(|_| char::from(ALPHABET[fastrand::usize(..ALPHABET.len())]));
	[prefix, '-'].into_iter().chain(drawn).collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The two programs compare times as text, so one of another shape would
	/// sort wrongly among the plugin's.
	#[test]
	fn a_time_has_the_plugins_shape() {
		let shape = pattern(r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$");
		assert!(shape.is_match(&now()), "{}", now());
	}

	#[test]
	fn an_age_is_in_the_largest_unit_that_fits() {
		let ages = [0, 59, 60, 7199, 86_399, 90_000, 200_000].map(age);
		let expected =
			["now", "now", "1 min", "1 h", "23 h", "1 day", "2 days"];
		assert_eq!(ages, expected);
		assert_eq!(seconds_since("2999-01-01T00:00:00.000Z"), Some(0));
		assert_eq!(seconds_since("then"), None);
	}

	/// A time that some other tool wrote must not stop a whole answer.
	#[test]
	fn a_day_is_short_and_a_time_unread_is_marked() {
		// Noon, so that the day is the same in nearly every time zone.
		assert_eq!(day_label("2026-12-05T12:00:00.000Z"), "Dec 5");
		assert_eq!(day_label("yesterday"), "?");
	}

	/// An ID outside this form would not be typed back or known for one.
	#[test]
	fn an_id_is_a_letter_and_four_characters() {
		let shape = pattern("^D-[0-9A-HJKMNP-TV-Z]{4}$");
		for _ in 0..200 {
			let id = short_id('D');
			assert!(shape.is_match(&id), "{id}");
		}
	}

	/// A title comes from anyone who may file a ticket, and must reach
	/// neither a terminal's controls nor the line after it.
	#[test]
	fn text_shown_holds_nothing_acted_on() {
		assert_eq!(plain_line("a\u{1b}[31mred\u{1b}[0m\nb"), "ared b");
		assert_eq!(plain_line("a\u{1b}]0;title\u{7}b"), "ab");
		assert_eq!(plain_line("a\u{1b}]0;never ended"), "a0;never ended");
		assert_eq!(plain_line("a\u{202e}b\u{2028}c\u{9b}1mD"), "ab cD");
		assert_eq!(plain("two\nlines\tkept\0"), "two\nlines\tkept");
	}

	/// The width counts the ellipsis, and a cut never splits a character.
	#[test]
	fn a_cut_text_is_as_wide_as_allowed() {
		assert_eq!(clip("ééééé", 5), "ééééé");
		assert_eq!(clip("éééééé", 5), "éééé…");
	}

	/// The plugin names such a session too, and by the same cases.
	#[test]
	fn a_session_is_named_as_the_plugin_names_it() {
		let cases =
			include_str!("../../contract/ledger-pane/names/sessions.json");
		let cases: serde_json::Value =
			serde_json::from_str(cases).expect("the cases are JSON");
		let time = "2026-10-23T12:00:00.000Z";
		for case in cases.as_array().expect("a list") {
			let [title, named] =
				["title", "named"].map(|key| case[key].as_str().expect("text"));
			let named = named.replace("DAY", &day_label(time));
			assert_eq!(named_after(time, title), named);
		}
	}
}
