//! The colors of a tool's screen: the words that people set them by, what each
//! part of a screen looks like, and changing one in the file that says it.

use ratatui::style::{Color, Modifier, Style};
use toml::{Table, Value};

use crate::settings::change::changed;

/// The terminal's sixteen colors, by the names the settings give them.
pub const COLORS: [(&str, Color); 16] = [
	("black", Color::Black),
	("red", Color::Red),
	("green", Color::Green),
	("yellow", Color::Yellow),
	("blue", Color::Blue),
	("magenta", Color::Magenta),
	("cyan", Color::Cyan),
	("white", Color::Gray),
	("bright-black", Color::DarkGray),
	("bright-red", Color::LightRed),
	("bright-green", Color::LightGreen),
	("bright-yellow", Color::LightYellow),
	("bright-blue", Color::LightBlue),
	("bright-magenta", Color::LightMagenta),
	("bright-cyan", Color::LightCyan),
	("bright-white", Color::White),
];

/// The ways of setting text besides its color, by the names the settings give
/// them.
pub const WAYS: [(&str, Modifier); 5] = [
	("bold", Modifier::BOLD),
	("dim", Modifier::DIM),
	("italic", Modifier::ITALIC),
	("underline", Modifier::UNDERLINED),
	("reverse", Modifier::REVERSED),
];

/// A color as the settings give it: one of [`COLORS`], or `#rrggbb`.
#[must_use]
pub fn color(given: &str) -> Option<Color> {
	if let Some((_, color)) = COLORS.iter().find(|(name, _)| *name == given) {
		return Some(*color);
	}
	let digits = given.strip_prefix('#')?;
	if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
		return None;
	}
	u32::from_str_radix(digits, 16).ok().map(Color::from_u32)
}

/// A color as the settings would give it.
#[must_use]
pub fn color_name(color: Color) -> String {
	if let Color::Rgb(red, green, blue) = color {
		return format!("#{red:02x}{green:02x}{blue:02x}");
	}
	let found = COLORS.iter().find(|(_, one)| *one == color);
	found.map_or("white", |(name, _)| name).to_owned()
}

/// A part of a tool's screen, as it is drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shade {
	/// Its name in the settings.
	pub name: &'static str,
	/// What of the screen it is, in a few words.
	pub about: &'static str,
	/// How text in it looks.
	pub style: Style,
}

/// How a tool's whole screen looks by some settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
	/// Its parts, in the order of the settings.
	pub shades: Vec<Shade>,
	/// What in the settings was not understood.
	pub mistakes: Vec<String>,
	/// Settings that say what holds where nothing is set.
	pub built_in: String,
}

/// The names that lead to a part's looks in the settings.
fn path_of(part: &str) -> Vec<String> {
	vec!["colors".to_owned(), part.to_owned()]
}

/// What the settings say of a part's looks themselves, a color alone as that of
/// its text; empty where they say nothing.
#[must_use]
pub fn said(source: &str, part: &str) -> Table {
	let all = source.parse::<Table>().unwrap_or_default();
	match all.get("colors").and_then(|it| it.get(part)) {
		Some(Value::Table(own)) => own.clone(),
		Some(Value::String(text)) => {
			Table::from_iter([("text".to_owned(), Value::from(&**text))])
		}
		_ => Table::new(),
	}
}

/// The settings with this said of a part's looks and nothing else; nothing at
/// all where it is empty. All else in them stays as it is written.
///
/// # Errors
/// Why it cannot be done here, in words for the person.
pub fn painted(
	source: &str,
	part: &str,
	looks: &Table,
) -> Result<String, String> {
	let before = said(source, part);
	if before == *looks {
		return Ok(source.to_owned());
	}
	let path = path_of(part);
	let whole = (!looks.is_empty()).then(|| Value::Table(looks.clone()));
	let refused = match changed(source, &path, whole.as_ref()) {
		Ok(new) => return Ok(new),
		Err(why) => why,
	};
	// It may have a table of its own, over several lines.
	let mut names: Vec<&String> = before.keys().chain(looks.keys()).collect();
	names.sort();
	names.dedup();
	let mut text = source.to_owned();
	for name in names {
		if before.get(name) != looks.get(name) {
			let mut path = path.clone();
			path.push(name.clone());
			text = changed(&text, &path, looks.get(name))
				.map_err(|_| refused.clone())?;
		}
	}
	Ok(text)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Some looks.
	fn looks(text: &str) -> Table {
		text.parse().expect("it is right")
	}

	#[test]
	fn a_part_is_painted_and_all_else_is_left() {
		let red = looks("text = \"red\"\nbold = true");
		let none = Table::new();
		for (before, to, after) in [
			(
				"",
				&red,
				"[colors]\nfailed = { text = \"red\", bold = true }\n",
			),
			(
				"# Mine.\nlayout = \"side\"\n\n[colors]\ntop = \"blue\" # sky\n",
				&red,
				"# Mine.\nlayout = \"side\"\n\n[colors]\ntop = \"blue\" # sky\n\
				 failed = { text = \"red\", bold = true }\n",
			),
			(
				"[colors]\nfailed = \"green\" # was red\ntop = \"blue\"\n",
				&red,
				"[colors]\nfailed = { text = \"red\", bold = true } # was red\n\
				 top = \"blue\"\n",
			),
			(
				"[colors]\nfailed   = { text = \"#00ff00\", dim = true } # it\n",
				&red,
				"[colors]\nfailed   = { text = \"red\", bold = true } # it\n",
			),
			(
				"[colors]\nfailed = { dim = true }\ntop = \"blue\"\n",
				&none,
				"[colors]\ntop = \"blue\"\n",
			),
			(
				"[colors.failed]\n# Why.\ntext = \"blue\"\ndim = true\n",
				&red,
				"[colors.failed]\n# Why.\ntext = \"red\"\nbold = true\n",
			),
		] {
			let new = painted(before, "failed", to);
			assert_eq!(new.as_deref(), Ok(after), "{before}");
			assert_eq!(said(after, "failed"), *to);
		}
	}

	#[test]
	fn what_is_not_right_is_left_alone() {
		let red = looks("text = \"red\"");
		for text in ["[colors\n", "colors = 1\n"] {
			assert!(painted(text, "failed", &red).is_err(), "{text}");
		}
		let same = "[colors]\nfailed = \"red\"\n";
		assert_eq!(painted(same, "failed", &red).as_deref(), Ok(same));
	}
}
