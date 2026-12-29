//! Changing colors and layout on their page: every part of a tool's screen is
//! shown as it looks, and what is picked for one is seen before it is written.

use std::{
	fs, io, iter,
	path::{Path, PathBuf},
};

use ratatui::{
	crossterm::event::{KeyCode, KeyEvent},
	style::Style,
};
use toml::{Table, Value};
use tool_screen::{
	palette::{COLORS, Palette, WAYS, color, painted, said},
	settings::{
		Origin,
		change::{Change, changed},
	},
};

use super::{
	control::{Act, Control, Over},
	looks::{self, Tag},
	paint::{Band, Key, Panel, Part, Row, part},
	screens::{bare, muted, panel},
	wrap::wrap,
};
use crate::{
	listing::{FOREMAN, REVIEWS},
	text::{line, width},
};

/// The parts that are no color of one thing.
const GROUND: &str = "background";

/// Where the boxes or the details are.
const LAYOUT: &str = "layout";

/// How many tools there are; the choice after them is all at once.
const TOOLS: usize = 3;

/// The columns that a part's name takes.
const NAMES: usize = 12;

/// The file with the looks of one tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Look {
	/// Whose they are, as on the page of the settings.
	pub(crate) tool: &'static str,
	/// The file, which need not be there.
	pub(crate) file: PathBuf,
	/// What it holds; `None` where there is none.
	source: Option<String>,
	/// Why it could not be read.
	wrong: Option<String>,
}

impl Look {
	/// Its text, or that which is being tried in its place.
	fn text<'a>(&'a self, trying: &'a [(PathBuf, String)]) -> &'a str {
		let tried = trying.iter().find(|(file, _)| *file == self.file);
		let own = || self.source.as_deref().unwrap_or_default();
		tried.map_or_else(own, |(_, text)| text)
	}

	/// How the tool's screen looks by this text.
	fn palette(&self, text: &str, has_color: bool) -> Palette {
		match self.tool {
			FOREMAN => looks::palette(text, has_color),
			REVIEWS => adversarial_review::view::palette(text, has_color),
			_ => ledger_pane::view::palette(text, has_color),
		}
	}
}

/// Reads the looks of the three tools, in the order of the settings.
pub(crate) fn read(home: &Path) -> Vec<Look> {
	let of = |tool, folder: &str| {
		let file = home.join(".claude").join(folder).join("view.toml");
		let (source, wrong) = match fs::read_to_string(&file) {
			Ok(text) => (Some(text), None),
			Err(why) if why.kind() == io::ErrorKind::NotFound => (None, None),
			Err(why) => (None, Some(why.to_string())),
		};
		Look {
			tool,
			file,
			source,
			wrong,
		}
	};
	vec![
		of(FOREMAN, "foreman"),
		of("Ledger", "ledger-pane"),
		of(REVIEWS, "adversarial-review"),
	]
}

/// Those that are changed together: one tool's, or all.
fn picked(all: &[Look], whom: usize) -> &[Look] {
	all.get(whom..=whom).unwrap_or(all)
}

/// The one of whom it is after this one, or before it.
pub(crate) const fn next(whom: usize, is_back: bool) -> usize {
	let by = if is_back { TOOLS } else { 1 };
	(whom + by) % (TOOLS + 1)
}

/// The place of a tool among them.
pub(crate) fn place(tool: &str) -> usize {
	[FOREMAN, "Ledger", REVIEWS]
		.iter()
		.position(|it| *it == tool)
		.unwrap_or(TOOLS)
}

/// One thing that can be said of a part.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Line {
	/// Its name in the file.
	name: &'static str,
	/// What there is to pick, the first empty for saying nothing of it.
	choices: Vec<String>,
	/// What is picked; a color may be typed too.
	value: String,
	/// Whether any color will do.
	is_color: bool,
}

impl Line {
	/// One of a color, after these words.
	fn color(name: &'static str, words: &[&str], value: String) -> Self {
		let colors = COLORS.iter().map(|(name, _)| *name);
		let all = ["".into()].into_iter();
		let words = words.iter().copied().chain(colors);
		Self {
			name,
			choices: all.chain(words.map(str::to_owned)).collect(),
			value,
			is_color: true,
		}
	}

	/// One of a few words.
	fn words(name: &'static str, words: &[&str], value: String) -> Self {
		let all = [""].iter().chain(words);
		Self {
			name,
			choices: all.map(|it| (*it).to_owned()).collect(),
			value,
			is_color: false,
		}
	}

	/// Picks the next one, or the one before.
	fn turn(&mut self, is_back: bool) {
		let count = self.choices.len();
		let at = self.choices.iter().position(|it| *it == self.value);
		let at = match (at, is_back) {
			(Some(at), false) => (at + 1) % count,
			(Some(at), true) => (at + count - 1) % count,
			// From a color of the person's own to either end.
			(None, false) => 0,
			(None, true) => count - 1,
		};
		self.value.clone_from(&self.choices[at]);
	}

	/// Takes a letter of a color such as `#16181d`. Says whether it was one.
	fn types(&mut self, code: KeyCode) -> bool {
		if !self.is_color {
			return false;
		}
		let is_typed = self.value.starts_with('#');
		match code {
			KeyCode::Char('#') => self.value = "#".into(),
			KeyCode::Char(it)
				if is_typed
					&& it.is_ascii_hexdigit()
					&& self.value.len() < 7 =>
			{
				self.value.push(it.to_ascii_lowercase());
			}
			KeyCode::Backspace if is_typed => {
				self.value.pop();
			}
			_ => return false,
		}
		true
	}

	/// What is picked, for the file; `None` for nothing.
	fn given(&self) -> Option<Value> {
		match &*self.value {
			"" => None,
			"on" => Some(true.into()),
			"off" => Some(false.into()),
			other => Some(other.into()),
		}
	}
}

/// A part whose looks are being changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Painting {
	/// Its name in the settings.
	name: String,
	/// What of the screen it is.
	about: String,
	/// The files that are to say it.
	files: Vec<(PathBuf, Option<String>)>,
	/// What can be said of it.
	lines: Vec<Line>,
	/// Which of them is being changed.
	at: usize,
	/// Why the last try was refused.
	pub(crate) wrong: Option<String>,
}

impl Painting {
	/// Begins with what the files say now; where they differ, with the first
	/// that says anything.
	///
	/// # Errors
	/// That one of the files cannot be read.
	pub(crate) fn new(
		all: &[Look],
		whom: usize,
		name: &str,
	) -> Result<Self, String> {
		let its = picked(all, whom);
		if let Some((one, why)) =
			its.iter().find_map(|it| Some((it, it.wrong.as_ref()?)))
		{
			return Err(format!("{}: {why}", one.file.display()));
		}
		let texts = || its.iter().map(|it| it.text(&[]));
		let lines = match name {
			GROUND => {
				let now = texts().map(|it| outside(it, GROUND));
				let now = now.flatten().next().unwrap_or_default();
				vec![Line::color(GROUND, &["transparent", "opaque"], now)]
			}
			LAYOUT => {
				let now = texts().map(|it| outside(it, LAYOUT));
				let now = now.flatten().next().unwrap_or_default();
				vec![Line::words(LAYOUT, &["auto", "side", "stacked"], now)]
			}
			_ => {
				let mut own = texts().map(|it| said(it, name));
				let own = own.find(|it| !it.is_empty()).unwrap_or_default();
				let color = |of: &str| {
					let it = own.get(of).and_then(Value::as_str);
					it.unwrap_or_default().to_owned()
				};
				let mut lines = vec![
					Line::color("text", &[], color("text")),
					Line::color("background", &[], color("background")),
				];
				lines.extend(WAYS.iter().map(|(way, _)| {
					let now = match own.get(*way).and_then(Value::as_bool) {
						Some(true) => "on",
						Some(false) => "off",
						None => "",
					};
					Line::words(way, &["on", "off"], now.into())
				}));
				lines
			}
		};
		Ok(Self {
			name: name.to_owned(),
			about: {
				let all: Vec<_> =
					its.iter().map(|it| it.palette("", true)).collect();
				let begins = all.iter().map(|it| &*it.built_in);
				let about = about(its, name);
				match one_word(begins, name) {
					Some(words) => format!("{about} As it comes: {words}."),
					None => about,
				}
			},
			files: its
				.iter()
				.map(|it| (it.file.clone(), it.source.clone()))
				.collect(),
			lines,
			at: 0,
			wrong: None,
		})
	}

	/// Does what a key does but Enter and Esc.
	pub(crate) fn key(&mut self, key: KeyEvent) {
		self.wrong = None;
		let count = self.lines.len();
		let line = &mut self.lines[self.at];
		if line.types(key.code) {
			return;
		}
		match key.code {
			KeyCode::Down => self.at = (self.at + 1) % count,
			KeyCode::Up => self.at = (self.at + count - 1) % count,
			KeyCode::Right => line.turn(false),
			KeyCode::Left => line.turn(true),
			KeyCode::Char('r') => {
				for line in &mut self.lines {
					line.value.clear();
				}
			}
			_ => {}
		}
	}

	/// What one file is to hold.
	fn after(&self, source: &str) -> Result<String, String> {
		for line in &self.lines {
			if line.value.starts_with('#') && color(&line.value).is_none() {
				return Err(format!(
					"{} is no color: it takes six digits after the #, as in \
					 #16181d",
					line.value
				));
			}
		}
		if [GROUND, LAYOUT].contains(&&*self.name) {
			let line = &self.lines[0];
			let path = [self.name.clone()];
			let value = line.given();
			if value.is_none() && outside(source, &self.name).is_none() {
				return Ok(source.to_owned());
			}
			return changed(source, &path, value.as_ref());
		}
		let all = self.lines.iter();
		let looks: Table = all
			.filter_map(|it| Some((it.name.to_owned(), it.given()?)))
			.collect();
		painted(source, &self.name, &looks)
	}

	/// The changes that this comes to, one for each file that says anything
	/// else.
	///
	/// # Errors
	/// Why it cannot be done, or that there is nothing to do.
	pub(crate) fn changes(&self) -> Result<Vec<Change>, String> {
		let mut changes = Vec::new();
		for (file, before) in &self.files {
			let text = before.as_deref().unwrap_or_default();
			let after = self
				.after(text)
				.map_err(|why| format!("{}: {why}", file.display()))?;
			if after != text {
				changes.push(Change {
					path: Vec::new(),
					file: file.clone(),
					origin: Origin::Own,
					before: before.clone(),
					after,
					instead: None,
				});
			}
		}
		if changes.is_empty() {
			return Err("That is how it looks already".into());
		}
		Ok(changes)
	}

	/// The lines at the foot while it is changed; in a low window only the
	/// one that is being changed.
	pub(crate) fn rows(&self, wide: usize, is_low: bool) -> Vec<Vec<Part>> {
		let title = format!("{}: {}", self.name, self.about);
		let mut rows: Vec<Vec<Part>> = wrap(&title, wide)
			.into_iter()
			.map(|it| vec![part(it, &[Tag::Heading])])
			.collect();
		for (at, line) in self.lines.iter().enumerate() {
			let is_it = at == self.at;
			if is_low && !is_it {
				continue;
			}
			let mark = if is_it { "▸" } else { " " };
			let mut row = vec![part(
				format!("{mark} {:<NAMES$}", line.name),
				if is_it {
					&[Tag::Heading]
				} else {
					&[Tag::Muted]
				},
			)];
			if !is_it {
				row.extend(value(&line.value, false));
				rows.push(row);
				continue;
			}
			let own = (!line.choices.contains(&line.value))
				.then_some(&line.value)
				.into_iter();
			let mut taken = NAMES + 2;
			for it in line.choices.iter().chain(own) {
				let is_picked = *it == line.value;
				let one = value(it, is_picked);
				let its: usize = one.iter().map(|it| width(&it.text)).sum();
				if taken + its > wide {
					rows.push(std::mem::take(&mut row));
					row.push(bare(" ".repeat(NAMES + 2)));
					taken = NAMES + 2;
				}
				taken += its;
				row.extend(one);
			}
			rows.push(row);
		}
		if let Some(why) = &self.wrong {
			let lines = wrap(why, wide).into_iter();
			rows.extend(lines.map(|it| vec![part(it, &[Tag::Failed])]));
		}
		rows
	}
}

/// Something picked, with its color before it where it is one: a word in that
/// color itself could not be read on a background like it.
fn value(it: &str, is_picked: bool) -> Vec<Part> {
	let words = if it.is_empty() { "as it comes" } else { it };
	let (open, close) = if is_picked { ("[", "]") } else { (" ", " ") };
	let color = color(it).filter(|_| looks::has_color());
	let sample = color.map(|it| Part {
		style: Some(Style::new().fg(it)),
		..bare("■ ")
	});
	let words = part(
		format!("{words}{close}"),
		if is_picked { &[Tag::Heading] } else { &[] },
	);
	iter::once(bare(open))
		.chain(sample)
		.chain([words])
		.collect()
}

/// What settings say outside of all tables.
fn outside(source: &str, name: &str) -> Option<String> {
	let all = source.parse::<Table>().ok()?;
	Some(all.get(name)?.as_str()?.to_owned())
}

/// What a part is.
fn about(its: &[Look], name: &str) -> String {
	match name {
		GROUND => "What is behind everything.".into(),
		LAYOUT => {
			"Side by side, one above the other, or by the room there is.".into()
		}
		_ => {
			let shades = its[0].palette("", true).shades.into_iter();
			let mut its = shades.filter(|it| it.name == name);
			its.next().map_or("", |it| it.about).to_owned()
		}
	}
}

/// What would be written by what the person is doing now, by file, so that it
/// can be shown before.
pub(crate) fn trying(control: &Control) -> Vec<(PathBuf, String)> {
	let of = |changes: &[Change]| {
		let all = changes.iter();
		all.map(|it| (it.file.clone(), it.after.clone())).collect()
	};
	match &control.over {
		Some(Over::Paint(it)) => {
			it.changes().map(|it| of(&it)).unwrap_or_default()
		}
		Some(Over::Ask {
			act: Act::Change(changes),
			..
		}) => of(changes),
		_ => Vec::new(),
	}
}

/// What a file says of a part, in words; `None` where it says nothing.
fn in_words(source: &str, name: &str) -> Option<String> {
	if [GROUND, LAYOUT].contains(&name) {
		return outside(source, name).map(|it| line(&it));
	}
	let own = said(source, name);
	let one = |(name, value): (&String, &Value)| match (&**name, value) {
		("text", it) => it.as_str().map(line),
		("background", it) => Some(format!("on {}", line(it.as_str()?))),
		(way, Value::Boolean(true)) => Some(line(way)),
		(way, Value::Boolean(false)) => Some(format!("not {}", line(way))),
		_ => None,
	};
	let all: Vec<String> = own.iter().filter_map(one).collect();
	(!all.is_empty()).then(|| all.join(", "))
}

/// What several files say of a part, in words, or that they differ.
fn one_word<'a>(
	texts: impl Iterator<Item = &'a str>,
	name: &str,
) -> Option<String> {
	let mut all = texts.map(|it| in_words(it, name));
	let first = all.next()?;
	if all.all(|it| it == first) {
		first
	} else {
		Some("differs".into())
	}
}

/// The page.
pub(crate) fn all(looks: &[Look], control: &Control) -> Vec<Band> {
	let its = picked(looks, control.paints);
	if its.is_empty() {
		let words = vec![muted("  Reading the files …")];
		return vec![Band::Bare(Row::plain(words))];
	}
	let trying = trying(control);
	let texts: Vec<&str> = its.iter().map(|it| it.text(&trying)).collect();
	let drawn: Vec<Palette> = its
		.iter()
		.zip(&texts)
		.map(|(it, text)| it.palette(text, looks::has_color()))
		.collect();
	let mut whom = vec![muted("  For  ")];
	let names = looks.iter().map(|it| it.tool).chain(["all three"]);
	for (at, name) in names.enumerate() {
		whom.push(if at == control.paints {
			part(format!("[{name}] "), &[Tag::Heading])
		} else {
			bare(format!(" {name}  "))
		});
	}
	let told = |name: &str| {
		let own = one_word(texts.iter().copied(), name);
		own.map_or_else(
			|| {
				let begins = drawn.iter().map(|it| &*it.built_in);
				let begins = one_word(begins, name).unwrap_or_default();
				muted(format!("  {begins}"))
			},
			|it| part(format!("  {it} · set"), &[Tag::Heading]),
		)
	};
	let row = |name: &str, sample: Vec<Part>| {
		let mut left = vec![part(format!("{name:<NAMES$}"), &[Tag::Heading])];
		left.extend(sample);
		Row::of(&Key::Look(name.to_owned()), left, vec![told(name)])
	};
	let mut rows: Vec<Row> = [GROUND, LAYOUT]
		.into_iter()
		.map(|name| row(name, vec![bare(about(its, name))]))
		.collect();
	for shade in &drawn[0].shades {
		// Of all three only what all three have.
		let same: Option<Vec<_>> = drawn
			.iter()
			.map(|it| it.shades.iter().find(|it| it.name == shade.name))
			.collect();
		let Some(same) = same else {
			continue;
		};
		let styled = |text: &str, style: Style| Part {
			style: Some(Style::reset().patch(style)),
			..bare(text)
		};
		let mut sample = Vec::new();
		if let [one] = &*same {
			sample.push(styled(one.about, one.style));
		} else {
			for (it, look) in same.iter().zip(its) {
				sample.push(styled(look.tool, it.style));
				sample.push(bare("  "));
			}
			sample.push(muted(shade.about));
		}
		rows.push(row(shade.name, sample));
	}
	let mut bands = vec![
		Band::Bare(Row::plain(whom)),
		Band::Boxes(vec![Panel {
			grows: true,
			..panel("Colors and layout", Tag::Heading, "Enter changes", rows)
		}]),
	];
	let wrong = its.iter().zip(&drawn).flat_map(|(look, palette)| {
		let all = look.wrong.iter().chain(&palette.mistakes);
		all.map(|it| format!("{}: {}", look.tool, line(it)))
	});
	let wrong: Vec<Row> = wrong
		.enumerate()
		.map(|(at, it)| Row::of(&Key::Line(at), vec![bare(it)], Vec::new()))
		.collect();
	if !wrong.is_empty() {
		bands.push(Band::Boxes(vec![Panel {
			most: Some(4),
			..panel("What does not count", Tag::Waiting, "", wrong)
		}]));
	}
	bands
}
