//! JSON as the files of a run hold it.
//!
//! Agents write these files, and an escape such as `\ud800`, half of a pair
//! that stands for one character, is JSON but no text. It must not cost the
//! finding it is in. It is held as a character of its own in Unicode's last
//! private range and written back as the escape it was; see [`shown`].

use std::io;

use serde::Serialize;
use serde_json::{
	Map, Value,
	ser::{Formatter, Serializer},
};

/// A JSON object, with its fields in the order they were written.
pub type Object = Map<String, Value>;

/// Why a text is not the object it should be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flaw {
	/// It is no JSON, as when it was cut off.
	NotJson,
	/// It is JSON, but no object.
	NotAnObject,
}

impl Flaw {
	/// The flaw in words.
	#[must_use]
	pub const fn words(self) -> &'static str {
		match self {
			Self::NotJson => "not valid JSON",
			Self::NotAnObject => "expected a JSON object",
		}
	}
}

/// What is added to half of a pair to hold it as a character.
const HELD: u32 = 0x10_0000;

/// Reads one JSON object.
///
/// # Errors
/// What it is instead.
pub fn object(text: &str) -> Result<Object, Flaw> {
	match serde_json::from_str(&hold_halves(text)) {
		Ok(Value::Object(object)) => Ok(object),
		Ok(_) => Err(Flaw::NotAnObject),
		Err(_) => Err(Flaw::NotJson),
	}
}

/// The four digits of an escape `\uXXXX` that `text` begins with.
fn escape(text: &str) -> Option<u32> {
	let digits = text.strip_prefix("\\u")?.get(..4)?;
	digits
		.bytes()
		.all(|byte| byte.is_ascii_hexdigit())
		.then(|| u32::from_str_radix(digits, 16).ok())
		.flatten()
}

/// Puts a character in place of each escape that is half of a pair and has
/// no other half beside it.
fn hold_halves(text: &str) -> String {
	let mut kept = String::with_capacity(text.len());
	let mut rest = text;
	while let Some(at) = rest.find('\\') {
		kept.push_str(&rest[..at]);
		rest = &rest[at..];
		let taken = match escape(rest) {
			Some(0xd800..0xdc00)
				if matches!(escape(&rest[6..]), Some(0xdc00..0xe000)) =>
			{
				12
			}
			Some(half @ 0xd800..0xe000) => {
				kept.extend(char::from_u32(HELD + half));
				rest = &rest[6..];
				continue;
			}
			Some(_) => 6,
			// The backslash and what it escapes, which may be another.
			None => 1 + rest[1..].chars().next().map_or(0, char::len_utf8),
		};
		kept.push_str(&rest[..taken]);
		rest = &rest[taken..];
	}
	kept + rest
}

/// Text as it can be written: half of a pair as the escape it came from.
#[must_use]
pub fn shown(text: &str) -> String {
	let mut shown = String::with_capacity(text.len());
	for c in text.chars() {
		match u32::from(c).wrapping_sub(HELD) {
			half @ 0xd800..0xe000 => shown.push_str(&format!("\\u{half:04x}")),
			_ => shown.push(c),
		}
	}
	shown
}

/// Writes JSON on one line as Python does, with a space after each comma and
/// colon, so that a file written by either program looks the same.
struct Spaced;

impl Formatter for Spaced {
	fn begin_array_value<W: ?Sized + io::Write>(
		&mut self,
		writer: &mut W,
		is_first: bool,
	) -> io::Result<()> {
		writer.write_all(if is_first { b"" } else { b", " })
	}

	fn begin_object_key<W: ?Sized + io::Write>(
		&mut self,
		writer: &mut W,
		is_first: bool,
	) -> io::Result<()> {
		writer.write_all(if is_first { b"" } else { b", " })
	}

	fn begin_object_value<W: ?Sized + io::Write>(
		&mut self,
		writer: &mut W,
	) -> io::Result<()> {
		writer.write_all(b": ")
	}
}

/// An object as a line of a file, with its line end.
#[must_use]
pub fn line(object: &Object) -> String {
	let mut bytes = Vec::new();
	let mut writer = Serializer::with_formatter(&mut bytes, Spaced);
	// Neither can fail: a map of JSON is JSON, and memory takes any bytes.
	let _ = object.serialize(&mut writer);
	shown(&String::from_utf8_lossy(&bytes)) + "\n"
}

#[cfg(test)]
mod tests {
	use super::*;

	/// What is read is written as it was, but for how Python spells numbers.
	#[test]
	fn a_line_is_written_as_it_was_read() {
		for text in [
			r#"{"b": "a\ud800b", "a": [1, 2.5, null, {"x": true}], "c": {}}"#,
			r#"{"a": "\\ud800 \\", "b": "é😀\n\u0001"}"#,
			r#"{"a": "\udc00\ud800"}"#,
		] {
			let read = object(text).expect("it is an object");
			assert_eq!(line(&read).trim_end(), text);
		}
		let pair = object(r#"{"a": "\ud83d\ude00"}"#).expect("an object");
		assert_eq!(pair["a"], "😀");
	}

	/// Whether a last line was cut off is told by which of the two it is.
	#[test]
	fn what_is_no_object_is_told_apart() {
		assert_eq!(object("[1]"), Err(Flaw::NotAnObject));
		for text in ["", "{", r#"{"a": "\ud8"#, r#"{"a": "\"#, "{} x"] {
			assert_eq!(object(text), Err(Flaw::NotJson), "{text}");
		}
	}
}
