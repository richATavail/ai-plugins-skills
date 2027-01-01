//! How text of others, times and lengths are written for a person or an agent.
//!
//! A name, a reason or a flag's line may be anybody's. On the state page and in
//! the view each stands on a line of its own, so nothing in it may begin
//! another line, or be acted on by a terminal.

use std::sync::LazyLock;

use jiff::{Timestamp, tz::TimeZone};
use regex::Regex;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// What a terminal acts on: a sequence with text of its own, one that styles
/// or moves, any other escape, a control character, and the characters that
/// reorder the text around them.
static ACTED_ON: LazyLock<Regex> = LazyLock::new(|| {
	let parts = [
		r"(?:\x1b[P\]X^_]|[\x{90}\x{98}\x{9d}-\x{9f}])[^\x07\x1b\x{90}\x{98}\x{9c}-\x{9f}]*(?:\x07|\x1b\\|\x{9c})",
		r"(?:\x1b\[|\x{9b})[0-?]*[ -/]*[@-~]",
		r"\x1b[ -/]*[0-~]",
		r"[\p{Cc}--\s]",
		r"[\x{61c}\x{200b}\x{200e}\x{200f}\x{202a}-\x{202e}\x{2060}-\x{2069}\x{feff}]",
	];
	Regex::new(&parts.join("|")).expect("the pattern is this crate's own")
});

/// Text on one line, with nothing in it that a terminal acts on.
#[must_use]
pub fn line(text: &str) -> String {
	let plain = ACTED_ON.replace_all(text, "");
	plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Text with nothing in it that a terminal acts on but breaks and tabs.
#[must_use]
pub fn plain(text: &str) -> String {
	ACTED_ON.replace_all(text, "").into_owned()
}

/// How many columns a text takes.
#[must_use]
pub fn width(text: &str) -> usize {
	text.width()
}

/// Text cut to `most` columns; a cut one ends in an ellipsis.
#[must_use]
pub fn clip(text: &str, most: usize) -> String {
	if width(text) <= most {
		return text.to_owned();
	}
	let mut kept = String::new();
	let mut taken = 1;
	for part in text.graphemes(true) {
		taken += part.width();
		if taken > most {
			break;
		}
		kept.push_str(part);
	}
	if most > 0 {
		kept.push('…');
	}
	kept
}

/// A moment, in milliseconds since 1970, as the record holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment(pub i64);

impl Moment {
	/// This moment.
	#[must_use]
	pub fn now() -> Self {
		Self(Timestamp::now().as_millisecond())
	}

	/// How many whole seconds lie between an earlier moment and this one; none
	/// where the other is later, as after a clock was set.
	#[must_use]
	pub fn seconds_since(self, earlier: Self) -> u64 {
		u64::try_from((self.0 - earlier.0) / 1000).unwrap_or(0)
	}

	/// The noon of a day where the person is, written `2026-12-08`.
	#[must_use]
	pub fn noon_of(day: &str) -> Option<Self> {
		let day: jiff::civil::Date = day.trim().parse().ok()?;
		let noon = day.at(12, 0, 0, 0).to_zoned(jiff::tz::TimeZone::system());
		Some(Self(noon.ok()?.timestamp().as_millisecond()))
	}

	/// The moment that is written so, `2026-12-31T13:00`: where the person is,
	/// unless it says how far that is from UTC.
	#[must_use]
	pub fn written(text: &str) -> Option<Self> {
		let text = text.trim();
		if let Ok(at) = text.parse::<Timestamp>() {
			return Some(Self(at.as_millisecond()));
		}
		let at: jiff::civil::DateTime = text.parse().ok()?;
		let at = at.to_zoned(TimeZone::system()).ok()?;
		Some(Self(at.timestamp().as_millisecond()))
	}

	/// The moment where the person is, by a pattern of `strftime`.
	fn by(self, pattern: &str) -> String {
		Timestamp::from_millisecond(self.0).map_or_else(
			|_| "?".to_owned(),
			|at| {
				at.to_zoned(TimeZone::system())
					.strftime(pattern)
					.to_string()
			},
		)
	}

	/// Its day where the person is, `2026-12-26`, by which two are compared.
	#[must_use]
	pub fn day(self) -> String {
		self.by("%Y-%m-%d")
	}

	/// Its month, `2026-12`, likewise.
	#[must_use]
	pub fn month(self) -> String {
		self.by("%Y-%m")
	}

	/// The month so many before its own, likewise.
	#[must_use]
	pub fn months_before(self, count: u32) -> String {
		let own = self.month();
		let first: Option<jiff::civil::Date> = format!("{own}-01").parse().ok();
		let before = first.and_then(|it| {
			it.checked_sub(jiff::Span::new().try_months(count).ok()?)
				.ok()
		});
		before.map_or(own, |it| it.strftime("%Y-%m").to_string())
	}

	/// Which day of its month it is, how many that has, and how many of a
	/// thousand parts of the month are over.
	#[must_use]
	pub fn in_month(self) -> (u32, u32, u32) {
		let Ok(at) = Timestamp::from_millisecond(self.0) else {
			return (1, 31, 0);
		};
		let at = at.to_zoned(TimeZone::system());
		let day = at.day().unsigned_abs().into();
		let days: u32 = at.days_in_month().unsigned_abs().into();
		let hour: u32 = at.hour().unsigned_abs().into();
		(day, days, ((day - 1) * 24 + hour) * 1000 / (days * 24))
	}

	/// Its month by name, `December`.
	#[must_use]
	pub fn month_name(self) -> String {
		self.by("%B")
	}

	/// When it was, for somebody reading it at `now`: the time alone on the
	/// same day, `20:35`, and else the day, `Dec 8`.
	#[must_use]
	pub fn label(self, now: Self) -> String {
		self.by(if self.day() == now.day() {
			"%H:%M"
		} else {
			"%b %-d"
		})
	}

	/// The day and the time, `Dec 26, 09:12`.
	#[must_use]
	pub fn full(self) -> String {
		self.by("%b %-d, %H:%M")
	}
}

/// A length of time in its largest fitting unit or two: `45 s`, `22 min`,
/// `4 h 10 min`, `3 days`.
#[must_use]
pub fn lasting(seconds: u64) -> String {
	let (minutes, hours) = (seconds / 60, seconds / 3600);
	match () {
		() if seconds < 60 => format!("{seconds} s"),
		() if minutes < 60 => format!("{minutes} min"),
		() if hours < 48 && minutes % 60 == 0 => format!("{hours} h"),
		() if hours < 48 => format!("{hours} h {} min", minutes % 60),
		() => format!("{} days", hours / 24),
	}
}

/// A number of tokens, `358k` or `1M`.
#[must_use]
pub fn tokens(count: u64) -> String {
	if count >= 1_000_000 && count.is_multiple_of(1_000_000) {
		format!("{}M", count / 1_000_000)
	} else if count >= 1000 {
		format!("{}k", count / 1000)
	} else {
		count.to_string()
	}
}

/// A count with its noun, `1 file`, `3 files` or `3 processes`.
#[must_use]
pub fn counted(count: usize, noun: &str) -> String {
	let ending = match count {
		1 => "",
		_ if noun.ends_with('s') => "es",
		_ => "s",
	};
	format!("{count} {noun}{ending}")
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn text_of_others_stays_on_its_line_and_does_nothing() {
		let hostile =
			"a\nb\r\n\x1b[31mc\x1b]0;title\x07 \u{202e}d\u{2028}e\t f";
		assert_eq!(line(hostile), "a b c d e f");
	}

	/// A count stands in many sentences, so its noun has to be a word.
	#[test]
	fn a_count_has_its_noun() {
		let said = ["file", "process"]
			.map(|noun| [0, 1, 2].map(|count| counted(count, noun)));
		assert_eq!(said[0], ["0 files", "1 file", "2 files"]);
		assert_eq!(said[1], ["0 processes", "1 process", "2 processes"]);
	}

	#[test]
	fn a_clipped_text_fits_whatever_its_characters() {
		assert_eq!(clip("short", 5), "short");
		assert_eq!(clip("longer", 5), "long…");
		// Each of these takes two columns.
		assert_eq!(clip("日本語です", 5), "日本…");
		assert_eq!(clip("any", 0), "");
	}

	#[test]
	fn lengths_and_sizes_read_as_a_person_says_them() {
		let said = [59, 60, 7200, 15_000, 200_000].map(lasting);
		assert_eq!(said, ["59 s", "1 min", "2 h", "4 h 10 min", "2 days"]);
		let said = [999, 358_100, 1_000_000, 1_500_000].map(tokens);
		assert_eq!(said, ["999", "358k", "1M", "1500k"]);
	}
}
