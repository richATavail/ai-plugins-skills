//! What each part of the view looks like.
//!
//! Nothing that draws names a color. It names a [`Tag`], and what a tag looks
//! like is told here: by the person's settings, and where they set nothing by
//! the built-in look, which keeps to the terminal's own sixteen colors so that
//! it suits a light theme and a dark one.

use std::fmt::{self, Write};

use ratatui::style::{Color, Modifier, Style};
use toml::{
	Spanned,
	de::{DeTable, DeValue},
};
use tool_screen::palette::{Palette, Shade, WAYS, color, color_name};

/// What a part of the view is. The first five are areas, which color all that
/// is in them. The others are marks: each lies over its area and over the
/// marks before it here, and changes only what it sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tag {
	/// The line at the top.
	Top,
	/// The list.
	List,
	/// The details.
	Detail,
	/// A field being typed in, or a question asked.
	Field,
	/// The line of keys.
	Keys,
	/// Lines between parts.
	Border,
	/// What was asked of a review, names of groups, and an option's number.
	Heading,
	/// Days, counts and other small print.
	Muted,
	/// The code around a finding's line.
	Code,
	/// The line itself.
	Cited,
	/// A file and line, which can be opened.
	Place,
	/// A finding that is `high`.
	High,
	/// One that is `medium`.
	Medium,
	/// One that is `low`.
	Low,
	/// A review whose reviewers are at work.
	Running,
	/// What is dealt with or closed.
	Done,
	/// What went well: a finding that is fixed, a review that was taken.
	Answered,
	/// What is to be read by a new review.
	Picked,
	/// What is to be left out of it.
	Excluded,
	/// What went wrong.
	Error,
	/// The selected row.
	Selected,
}

impl Tag {
	/// Every tag, areas first, each at the place its number gives.
	const ALL: [Self; 21] = [
		Self::Top,
		Self::List,
		Self::Detail,
		Self::Field,
		Self::Keys,
		Self::Border,
		Self::Heading,
		Self::Muted,
		Self::Code,
		Self::Cited,
		Self::Place,
		Self::High,
		Self::Medium,
		Self::Low,
		Self::Running,
		Self::Done,
		Self::Answered,
		Self::Picked,
		Self::Excluded,
		Self::Error,
		Self::Selected,
	];

	/// The tag's name in the settings.
	const fn name(self) -> &'static str {
		match self {
			Self::Top => "top",
			Self::List => "list",
			Self::Detail => "detail",
			Self::Field => "field",
			Self::Keys => "keys",
			Self::Border => "border",
			Self::Heading => "heading",
			Self::Muted => "muted",
			Self::Code => "code",
			Self::Cited => "cited",
			Self::Place => "place",
			Self::High => "high",
			Self::Medium => "medium",
			Self::Low => "low",
			Self::Running => "running",
			Self::Done => "done",
			Self::Answered => "answered",
			Self::Picked => "picked",
			Self::Excluded => "excluded",
			Self::Error => "error",
			Self::Selected => "selected",
		}
	}

	/// What it is, for the person who sets it.
	const fn about(self) -> &'static str {
		match self {
			Self::Top => "The line at the top.",
			Self::List => "The list.",
			Self::Detail => "The details of what is selected.",
			Self::Field => "Where you type, and what you are asked.",
			Self::Keys => "The line of keys at the foot.",
			Self::Border => "The lines between parts.",
			Self::Heading => "What a review was asked, and names of groups.",
			Self::Muted => "Days, counts and other small print.",
			Self::Code => "The code around a finding's line.",
			Self::Cited => "That line itself.",
			Self::Place => "A file and line that can be opened.",
			Self::High => "A finding that is high.",
			Self::Medium => "A finding that is medium.",
			Self::Low => "A finding that is low.",
			Self::Running => "A review at work.",
			Self::Done => "What is dealt with or closed.",
			Self::Answered => "What went well, such as a fixed finding.",
			Self::Picked => "What a new review is to read.",
			Self::Excluded => "What it is to leave out.",
			Self::Error => "What went wrong.",
			Self::Selected => "The row that is selected.",
		}
	}

	/// Whether it is an area.
	const fn is_area(self) -> bool {
		(self as usize) <= Self::Keys as usize
	}
}

/// What one tag sets. What it does not set shows from beneath.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Look {
	/// The text's color.
	text: Option<Color>,
	/// The color behind it.
	background: Option<Color>,
	/// Which of [`WAYS`] it turns on.
	on: Modifier,
	/// Which it turns off.
	off: Modifier,
}

impl Look {
	/// A look in this color, or in none, and these ways.
	const fn new(text: Option<Color>, on: Modifier) -> Self {
		Self {
			text,
			background: None,
			on,
			off: Modifier::empty(),
		}
	}

	/// Turns one of [`WAYS`] on or off.
	fn set(&mut self, way: Modifier, is_on: bool) {
		self.on.set(way, is_on);
		self.off.set(way, !is_on);
	}

	/// The same without its colors.
	const fn without_color(self) -> Self {
		Self {
			text: None,
			background: None,
			..self
		}
	}
}

/// The built-in look of a tag.
const fn built_in(tag: Tag) -> Look {
	match tag {
		Tag::List | Tag::Detail | Tag::Field => {
			Look::new(None, Modifier::empty())
		}
		Tag::Top | Tag::Heading | Tag::Cited => Look::new(None, Modifier::BOLD),
		Tag::Keys | Tag::Border | Tag::Muted | Tag::Done => {
			Look::new(None, Modifier::DIM)
		}
		Tag::Code => Look::new(None, Modifier::empty()),
		Tag::Place => Look::new(Some(Color::Cyan), Modifier::empty()),
		Tag::High | Tag::Error => Look::new(Some(Color::Red), Modifier::BOLD),
		Tag::Medium => Look::new(Some(Color::Yellow), Modifier::BOLD),
		Tag::Low => Look::new(Some(Color::Blue), Modifier::BOLD),
		Tag::Running | Tag::Picked => {
			Look::new(Some(Color::Green), Modifier::BOLD)
		}
		Tag::Answered => Look::new(Some(Color::Green), Modifier::empty()),
		Tag::Excluded => Look::new(Some(Color::Red), Modifier::empty()),
		Tag::Selected => Look {
			text: Some(Color::Black),
			background: Some(Color::Cyan),
			on: Modifier::BOLD,
			// Small print on the selected row is read like the rest of it.
			off: Modifier::DIM,
		},
	}
}

/// What is behind all that is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ground {
	/// The terminal's own background shows.
	Transparent,
	/// Black, with the terminal's usual text on it.
	Opaque,
	/// This color.
	Of(Color),
}

/// Where the details are.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Layout {
	/// Beside the list where there is room, and else beneath the row.
	#[default]
	Auto,
	/// Beside the list.
	Side,
	/// Beneath the row they are of.
	Stacked,
}

/// The layouts by the names the settings give them.
const LAYOUTS: [(&str, Layout); 3] = [
	("auto", Layout::Auto),
	("side", Layout::Side),
	("stacked", Layout::Stacked),
];

/// Something in the settings that was not understood, and so has no effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Mistake {
	/// The line it is on, counted from 1.
	line: usize,
	/// What is wrong there.
	what: String,
}

impl fmt::Display for Mistake {
	/// Names the file as well, since the person sees this in the view.
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "view.toml, line {}: {}", self.line, self.what)
	}
}

/// The looks in force.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Looks {
	/// Each tag's, at the tag's place in [`Tag::ALL`].
	tags: [Look; Tag::ALL.len()],
	/// What covers the terminal's own background.
	ground: Ground,
	/// Where the details are.
	pub(crate) layout: Layout,
}

/// Reads the settings, noting where in them each mistake is.
struct Reader<'a> {
	/// The settings as written.
	source: &'a str,
	/// The mistakes so far, each with its place in the text: a table is not
	/// read in the order it is written.
	mistakes: Vec<(usize, Mistake)>,
}

impl Reader<'_> {
	/// Notes a mistake at a place in the settings.
	fn note(&mut self, at: usize, what: String) {
		let before = self.source.get(..at).unwrap_or(self.source);
		let line = before.matches('\n').count() + 1;
		self.mistakes.push((at, Mistake { line, what }));
	}

	/// One of the words a setting may have.
	fn word<T: Copy>(
		&mut self,
		setting: &str,
		given: &Spanned<DeValue<'_>>,
		words: &[(&str, T)],
	) -> Option<T> {
		let said = given.get_ref().as_str();
		let found = words.iter().find(|(word, _)| Some(*word) == said);
		if found.is_none() {
			let words: Vec<String> = words
				.iter()
				.map(|(word, _)| format!("\"{word}\""))
				.collect();
			let what = format!("{setting} must be {}", words.join(" or "));
			self.note(given.span().start, what);
		}
		found.map(|(_, value)| *value)
	}

	/// A color, noting one that is none.
	fn color(&mut self, given: &Spanned<DeValue<'_>>) -> Option<Color> {
		let found = given.get_ref().as_str().and_then(color);
		if found.is_none() {
			let what = "a color is a name such as \"yellow\" or \
			            \"bright-blue\", or \"#rrggbb\"";
			self.note(given.span().start, what.to_owned());
		}
		found
	}

	/// Puts what the settings say of a tag over the look it has.
	fn look(&mut self, look: &mut Look, given: &Spanned<DeValue<'_>>) {
		let Some(table) = given.get_ref().as_table() else {
			look.text = self.color(given).or(look.text);
			return;
		};
		for (key, value) in table {
			let name = key.get_ref().as_ref();
			let way = WAYS.iter().find(|(way, _)| *way == name);
			match (name, way, value.get_ref().as_bool()) {
				("text", ..) => look.text = self.color(value).or(look.text),
				("background", ..) => {
					look.background = self.color(value).or(look.background);
				}
				(_, Some((_, way)), Some(is_on)) => look.set(*way, is_on),
				(_, Some(_), None) => {
					let what = format!("{name} must be true or false");
					self.note(value.span().start, what);
				}
				_ => {
					let what = format!("a tag has no \"{}\"", plain(name));
					self.note(key.span().start, what);
				}
			}
		}
	}
}

/// The settings' text: UTF-8, or UTF-16 as Windows' own PowerShell writes what
/// a program prints. `None` where it is neither.
pub(crate) fn as_text(bytes: Vec<u8>) -> Option<String> {
	if let Some(wide) = bytes.strip_prefix(b"\xff\xfe") {
		let units = wide.chunks(2).map(|two| match *two {
			[low, high] => Some(u16::from_le_bytes([low, high])),
			_ => None,
		});
		return String::from_utf16(&units.collect::<Option<Vec<_>>>()?).ok();
	}
	let text = String::from_utf8(bytes).ok()?;
	Some(text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned())
}

/// A name from the settings as it may be shown.
fn plain(name: &str) -> String {
	crate::text::clip(&crate::text::plain_line(name), 40)
}

impl Default for Looks {
	/// The built-in look.
	fn default() -> Self {
		Self {
			tags: Tag::ALL.map(built_in),
			ground: Ground::Transparent,
			layout: Layout::Auto,
		}
	}
}

impl Looks {
	/// Reads the person's settings over the built-in look. A mistake costs
	/// only itself; but where the text is no TOML at all, none of it counts.
	/// Without `has_color` no color is used, whoever set it.
	pub(crate) fn read(source: &str, has_color: bool) -> (Self, Vec<Mistake>) {
		let mut looks = Self::default();
		let mut reader = Reader {
			source,
			mistakes: Vec::new(),
		};
		match DeTable::parse(source) {
			Ok(table) => looks.take(&mut reader, table.get_ref()),
			Err(error) => {
				let at = error.span().map_or(0, |span| span.start);
				let what = plain(error.message());
				reader.note(at, format!("none of it is used: {what}"));
			}
		}
		if !has_color {
			looks.tags = looks.tags.map(Look::without_color);
			looks.ground = Ground::Transparent;
			// Nothing else would show which row it is.
			looks.tags[Tag::Selected as usize].set(Modifier::REVERSED, true);
		}
		reader.mistakes.sort_by_key(|(at, _)| *at);
		let mistakes = reader.mistakes.into_iter().map(|(_, one)| one);
		(looks, mistakes.collect())
	}

	/// Takes over what a table of settings says.
	fn take(&mut self, reader: &mut Reader<'_>, table: &DeTable<'_>) {
		for (key, value) in table {
			match key.get_ref().as_ref() {
				"background" => {
					let said = value.get_ref().as_str();
					let ground = match said {
						Some("transparent") => Some(Ground::Transparent),
						Some("opaque") => Some(Ground::Opaque),
						said => said.and_then(color).map(Ground::Of),
					};
					if ground.is_none() {
						let what = "background must be \"transparent\", \
						            \"opaque\", or a color such as \"blue\" \
						            or \"#16181d\"";
						reader.note(value.span().start, what.to_owned());
					}
					self.ground = ground.unwrap_or(self.ground);
				}
				"layout" => {
					let said = reader.word("layout", value, &LAYOUTS);
					self.layout = said.unwrap_or(self.layout);
				}
				"colors" => {
					let Some(tags) = value.get_ref().as_table() else {
						let what = "colors must be a table of tags";
						reader.note(value.span().start, what.to_owned());
						continue;
					};
					for (key, value) in tags {
						let name = key.get_ref().as_ref();
						let tag =
							Tag::ALL.into_iter().find(|tag| tag.name() == name);
						if let Some(tag) = tag {
							reader.look(&mut self.tags[tag as usize], value);
						} else {
							let what =
								format!("there is no tag \"{}\"", plain(name));
							reader.note(key.span().start, what);
						}
					}
				}
				other => {
					let what =
						format!("there is no setting \"{}\"", plain(other));
					reader.note(key.span().start, what);
				}
			}
		}
	}

	/// How to draw something in an area with these marks, in whatever order
	/// they are given.
	pub(crate) fn style(&self, area: Tag, marks: &[Tag]) -> Style {
		debug_assert!(area.is_area() && !marks.iter().any(|tag| tag.is_area()));
		let mut style = Style::new();
		match self.ground {
			Ground::Transparent => {}
			Ground::Opaque => style = style.fg(Color::Gray).bg(Color::Black),
			Ground::Of(color) => style = style.bg(color),
		}
		for tag in Tag::ALL {
			if tag == area || marks.contains(&tag) {
				let look = self.tags[tag as usize];
				style = style.patch(Style {
					fg: look.text,
					bg: look.background,
					add_modifier: look.on,
					sub_modifier: look.off,
					..Style::new()
				});
			}
		}
		style
	}

	/// The settings that give these looks, complete, for the person to start
	/// a file from.
	pub(crate) fn to_toml(&self) -> String {
		let ground = match self.ground {
			Ground::Transparent => "transparent".to_owned(),
			Ground::Opaque => "opaque".to_owned(),
			Ground::Of(color) => color_name(color),
		};
		let layout = LAYOUTS.iter().find(|(_, one)| *one == self.layout);
		let layout = layout.map_or("auto", |(name, _)| name);
		let mut all = format!(
			"background = \"{ground}\"\nlayout = \"{layout}\"\n\n[colors]\n"
		);
		for tag in Tag::ALL {
			let look = self.tags[tag as usize];
			let colors = [("text", look.text), ("background", look.background)];
			let colors = colors.into_iter().filter_map(|(name, color)| {
				Some(format!("{name} = \"{}\"", color_name(color?)))
			});
			let ways = WAYS.into_iter().filter_map(|(name, way)| {
				let is_on = look.on.contains(way);
				(is_on || look.off.contains(way))
					.then(|| format!("{name} = {is_on}"))
			});
			let set: Vec<String> = colors.chain(ways).collect();
			let set = if set.is_empty() {
				"{}".to_owned()
			} else {
				format!("{{ {} }}", set.join(", "))
			};
			// Writing to a string cannot fail.
			let _ = writeln!(all, "{:<8} = {set}", tag.name());
		}
		all
	}
}

/// How the whole screen looks by these settings, for a page on which a person
/// changes them.
#[must_use]
pub fn palette(source: &str, has_color: bool) -> Palette {
	let (looks, mistakes) = Looks::read(source, has_color);
	let shades = Tag::ALL.into_iter().map(|tag| Shade {
		name: tag.name(),
		about: tag.about(),
		style: if tag.is_area() {
			looks.style(tag, &[])
		} else {
			looks.style(Tag::List, &[tag])
		},
	});
	Palette {
		shades: shades.collect(),
		mistakes: mistakes.iter().map(ToString::to_string).collect(),
		built_in: Looks::default().to_toml(),
	}
}

#[cfg(test)]
mod tests {
	use tool_screen::palette::COLORS;

	use super::*;

	/// The looks some settings give, which must hold no mistake.
	fn sound(source: &str) -> Looks {
		let (looks, mistakes) = Looks::read(source, true);
		assert_eq!(mistakes, []);
		looks
	}

	/// The mistakes in some settings, as the person is told them.
	fn wrong(source: &str) -> Vec<String> {
		let (_, mistakes) = Looks::read(source, true);
		mistakes.iter().map(ToString::to_string).collect()
	}

	/// Tags are looked up by their number.
	#[test]
	fn every_tag_is_at_its_place() {
		for (at, tag) in Tag::ALL.into_iter().enumerate() {
			assert_eq!(tag as usize, at, "{tag:?}");
		}
	}

	/// Windows' own PowerShell writes `view --looks > view.toml` in UTF-16,
	/// and some programs there put a mark before UTF-8.
	#[test]
	fn settings_are_read_however_windows_wrote_them() {
		let text = "layout = \"side\" # é修";
		let units = "\u{feff}".encode_utf16().chain(text.encode_utf16());
		let wide: Vec<u8> = units.flat_map(u16::to_le_bytes).collect();
		let marked = ["\u{feff}", text].concat().into_bytes();
		for bytes in [text.as_bytes().to_vec(), marked, wide] {
			assert_eq!(as_text(bytes).as_deref(), Some(text));
		}
		let odd = [&b"a = \"\xe9\""[..], b"\xff\xfea", b"\xff\xfe\x00\xd8"];
		for bytes in odd {
			assert_eq!(as_text(bytes.to_vec()), None, "{bytes:?}");
		}
	}

	/// The example is copied as it stands, and shows all there is to set.
	#[test]
	fn the_example_is_the_built_in_look_whole() {
		let example = include_str!("../../view.example.toml");
		assert_eq!(sound(example), Looks::default());
		let table: toml::Table = example.parse().expect("it is TOML");
		let mut settings: Vec<_> = table.keys().map(String::as_str).collect();
		settings.sort_unstable();
		assert_eq!(settings, ["background", "colors", "layout"]);
		let colors = table["colors"].as_table().expect("it is a table");
		for tag in Tag::ALL {
			assert!(colors.contains_key(tag.name()), "{tag:?}");
		}
	}

	/// The person's theme chooses what the sixteen look like; any other color
	/// may be unreadable on their background.
	#[test]
	fn the_built_in_look_keeps_to_the_terminals_colors() {
		let looks = Looks::default();
		for look in looks.tags {
			for color in [look.text, look.background].into_iter().flatten() {
				assert!(COLORS.iter().any(|(_, one)| *one == color));
			}
		}
		let ground = looks.style(Tag::List, &[]);
		assert_eq!((ground.fg, ground.bg), (None, None));
	}

	/// A yellow finding must stay readable where the row is selected.
	#[test]
	fn a_mark_changes_what_it_sets_and_the_selection_goes_over_all() {
		let looks = sound("[colors]\nlist = { background = \"#1e1e2e\" }");
		let ground = Color::Rgb(0x1e, 0x1e, 0x2e);
		let medium = looks.style(Tag::List, &[Tag::Medium]);
		assert_eq!(medium.fg, Some(Color::Yellow));
		assert_eq!(medium.bg, Some(ground));
		let marks = [Tag::Selected, Tag::Medium, Tag::Muted];
		let selected = looks.style(Tag::List, &marks);
		assert_eq!(selected.fg, Some(Color::Black));
		assert_eq!(selected.bg, Some(Color::Cyan));
		assert!(!selected.add_modifier.contains(Modifier::DIM));
	}

	/// Setting a color must not undo that a tag is bold, and the person can
	/// say that it is not to be.
	#[test]
	fn what_the_person_sets_goes_over_the_built_in_look() {
		let looks = sound(
			"[colors]\nmedium = \"bright-blue\"\n\
			 heading = { bold = false, italic = true }",
		);
		let medium = looks.style(Tag::List, &[Tag::Medium]);
		assert_eq!(medium.fg, Some(Color::LightBlue));
		assert!(medium.add_modifier.contains(Modifier::BOLD));
		let heading = looks.style(Tag::Top, &[Tag::Heading]);
		assert!(!heading.add_modifier.contains(Modifier::BOLD));
		assert!(heading.add_modifier.contains(Modifier::ITALIC));
	}

	/// An area with a background of its own keeps it either way.
	#[test]
	fn an_opaque_background_covers_the_terminals() {
		let looks = sound(
			"background = \"opaque\"\n[colors]\n\
			 detail = { background = \"blue\" }",
		);
		assert_eq!(looks.style(Tag::List, &[]).bg, Some(Color::Black));
		assert_eq!(looks.style(Tag::Detail, &[]).bg, Some(Color::Blue));
	}

	/// The person tries things out in this file with the view open. One slip
	/// must not take the rest away, and must be easy to find.
	#[test]
	fn a_mistake_costs_only_itself_and_is_named() {
		let source = "layout = \"wide\"\nfont = \"Menlo\"\n[colors]\n\
		              bordr = \"red\"\nplace = \"pink\"\n\
		              done = { text = \"#12345\", shiny = true, bold = 1 }\n\
		              answered = \"magenta\"\n";
		assert_eq!(
			wrong(source),
			[
				"view.toml, line 1: layout must be \"auto\" or \"side\" or \
				 \"stacked\"",
				"view.toml, line 2: there is no setting \"font\"",
				"view.toml, line 4: there is no tag \"bordr\"",
				"view.toml, line 5: a color is a name such as \"yellow\" or \
				 \"bright-blue\", or \"#rrggbb\"",
				"view.toml, line 6: a color is a name such as \"yellow\" or \
				 \"bright-blue\", or \"#rrggbb\"",
				"view.toml, line 6: a tag has no \"shiny\"",
				"view.toml, line 6: bold must be true or false",
			]
		);
		let (looks, _) = Looks::read(source, true);
		let answered = looks.style(Tag::List, &[Tag::Answered]);
		assert_eq!(answered.fg, Some(Color::Magenta));
		let place = looks.style(Tag::List, &[Tag::Place]);
		assert_eq!(place.fg, Some(Color::Cyan));
		assert_eq!(
			wrong("colors = 1"),
			["view.toml, line 1: colors must be a table of tags"]
		);
	}

	/// While a line is half typed the file is no TOML, and the view goes on.
	#[test]
	fn settings_that_do_not_parse_leave_the_built_in_look() {
		let source = "layout = \"side\"\n[colors]\nplace = \n";
		let (looks, mistakes) = Looks::read(source, true);
		assert_eq!(looks, Looks::default());
		assert_eq!(mistakes.len(), 1);
		let said = mistakes[0].to_string();
		assert!(said.starts_with("view.toml, line 3: none of it"), "{said}");
	}

	/// `NO_COLOR` is the person's wish for every program, this file's too.
	#[test]
	fn without_color_the_selected_row_is_still_shown() {
		let source = "background = \"opaque\"\n[colors]\nlist = \"red\"";
		let (looks, _) = Looks::read(source, false);
		for area in [Tag::Top, Tag::List, Tag::Detail, Tag::Field, Tag::Keys] {
			for mark in Tag::ALL.into_iter().filter(|tag| !tag.is_area()) {
				let style = looks.style(area, &[mark]);
				assert_eq!((style.fg, style.bg), (None, None), "{mark:?}");
			}
		}
		let selected = looks.style(Tag::List, &[Tag::Selected]);
		assert!(selected.add_modifier.contains(Modifier::REVERSED));
	}

	/// A file started from what is printed must change nothing.
	#[test]
	fn printed_settings_read_back_as_they_were() {
		let source = "background = \"opaque\"\nlayout = \"stacked\"\n\
		              [colors]\nfield = { background = \"#0a0b0c\" }\n\
		              keys = { dim = false, underline = true }\n\
		              done = \"bright-black\"";
		for looks in [Looks::default(), sound(source)] {
			assert_eq!(sound(&looks.to_toml()), looks, "{}", looks.to_toml());
		}
	}
}
