//! Drawing the settings of the three tools, with where each comes from.

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use tool_screen::settings::{Given, Listing, Origin, Setting};

use super::{
	control::Control,
	looks::Tag,
	paint::{Band, Key, Panel, Part, Row, part},
	screens::{bare, muted, panel},
	wrap::wrap,
};
use crate::text::{clip, line, width};

/// What puts foreman on another computer, for the person to complete: a shell
/// takes nothing in it for its own.
pub(super) const ADD_COMPUTER: &str =
	"~/.claude/foreman/bin/foreman computer add NAME SSH-NAME";

/// The most columns that a setting's name takes.
const NAMES: usize = 34;

/// The look of who said something.
const fn tag_of(origin: Origin) -> Tag {
	match origin {
		Origin::Default => Tag::Muted,
		Origin::Own => Tag::Told,
		Origin::Project => Tag::Committed,
		Origin::Local => Tag::Running,
	}
}

/// Whether a setting is to be shown: one that somebody set, or with `has_all`
/// any, if it has all the words that are sought.
fn is_shown(it: &Setting, tool: &str, control: &Control) -> bool {
	let sought = control.search.to_lowercase();
	// Whoever looks for a word may look for one that nobody set.
	let is_wanted = control.has_defaults
		|| !sought.trim().is_empty()
		|| it.origin() != Origin::Default;
	let about = format!("{tool} {} {} {}", it.name(), it.value, it.about);
	let about = about.to_lowercase();
	is_wanted && sought.split_whitespace().all(|word| about.contains(word))
}

/// What was said of a setting before the last word on it, the weightiest first.
fn before(it: &Setting) -> Option<String> {
	let (_, before) = it.given.split_last()?;
	let told =
		|it: &Given| format!("{} ({})", line(&it.value), it.origin.words());
	let all: Vec<String> = before.iter().rev().map(told).collect();
	(!all.is_empty()).then(|| all.join(", "))
}

/// A setting, with what it does beneath the one that is selected.
fn rows(
	it: &Setting,
	tool: &'static str,
	names: usize,
	control: &Control,
) -> Vec<Row> {
	let key = Key::Setting(tool, it.name());
	let is_selected = control.selected.as_ref() == Some(&key);
	let name = clip(&line(&it.name()), names);
	let origin = it.origin();
	let is_set = origin != Origin::Default;
	let tag = if is_set { Tag::Heading } else { Tag::Muted };
	let left = vec![
		part(format!("{name:<names$}  "), &[tag]),
		if is_set {
			bare(line(&it.value))
		} else {
			muted(line(&it.value))
		},
	];
	let right = vec![part(format!("  {}", origin.words()), &[tag_of(origin)])];
	let mut rows = vec![Row::of(&key, left, right)];
	if is_selected {
		let mut add = |words: String| {
			rows.push(Row::plain(vec![muted(format!("  {words}"))]));
		};
		add(it.about.to_owned());
		if let Some(before) = before(it) {
			add(format!("in place of {before}"));
		}
	}
	rows
}

/// How to have jobs run on another computer, or on one more, unless other
/// words are sought.
fn adding(control: &Control, room: usize) -> Option<Band> {
	let about = "In a terminal of your own, puts foreman on another computer, so \
	             that jobs can run there. NAME is yours to choose, SSH-NAME is \
	             what ssh reaches it by, without asking anything. You can add \
	             several.";
	let all = format!("{ADD_COMPUTER} {about}").to_lowercase();
	let sought = control.search.to_lowercase();
	if !sought.split_whitespace().all(|word| all.contains(word)) {
		return None;
	}
	let key = Key::Whole("The command", ADD_COMPUTER.to_owned());
	let press = Part {
		press: Some(KeyEvent::from(KeyCode::Char('C'))),
		..part("C copy", &[Tag::Heading])
	};
	let mut rows = vec![Row::of(&key, vec![bare(ADD_COMPUTER)], vec![press])];
	let lines = wrap(about, room).into_iter();
	rows.extend(lines.map(|it| Row::plain(vec![muted(it)])));
	let title = "Add a computer for jobs";
	Some(Band::Boxes(vec![panel(title, Tag::Heading, "", rows)]))
}

/// The page.
pub(super) fn all(
	listings: &[Listing],
	control: &Control,
	wide: u16,
) -> Vec<Band> {
	if listings.is_empty() {
		let words = vec![muted("  Reading the files …")];
		return vec![Band::Bare(Row::plain(words))];
	}
	let every = || listings.iter().flat_map(|it| &it.settings);
	let set = every().filter(|it| it.origin() != Origin::Default).count();
	let words = if control.search.trim().is_empty() {
		if control.has_defaults {
			"  All settings"
		} else {
			"  What is not as it comes"
		}
	} else {
		"  What has these words"
	};
	let mut bands = vec![Band::Bare(Row {
		right: vec![muted(format!("{set} set, {} in all", every().count()))],
		..Row::plain(vec![muted(words)])
	})];
	let names = every().map(|it| width(&it.name())).max().unwrap_or(0);
	let names = names.min(NAMES);
	let room = usize::from(wide).saturating_sub(6);
	for listing in listings {
		let mut all: Vec<Row> = listing
			.settings
			.iter()
			.filter(|it| is_shown(it, listing.tool, control))
			.flat_map(|it| rows(it, listing.tool, names, control))
			.collect();
		if all.is_empty() {
			let words = if control.search.trim().is_empty() {
				"All as it comes."
			} else {
				"Nothing here has those words."
			};
			all.push(Row::plain(vec![muted(words)]));
		}
		bands.push(Band::Boxes(vec![panel(
			listing.tool,
			Tag::Heading,
			"",
			all,
		)]));
		if listing.tool == "foreman" {
			bands.extend(adding(control, room));
		}
	}
	let mistakes = listings.iter().flat_map(|it| &it.mistakes);
	let mistakes: Vec<Row> = mistakes
		.enumerate()
		.flat_map(|(at, it)| {
			let lines = wrap(&line(it), room).into_iter().enumerate();
			lines.map(move |(part, text)| match part {
				0 => Row::of(&Key::Line(at), vec![bare(text)], Vec::new()),
				_ => Row::plain(vec![bare(format!("  {text}"))]),
			})
		})
		.collect();
	if !mistakes.is_empty() {
		bands.push(Band::Boxes(vec![Panel {
			most: Some(8),
			..panel("What does not count", Tag::Waiting, "", mistakes)
		}]));
	}
	bands
}
