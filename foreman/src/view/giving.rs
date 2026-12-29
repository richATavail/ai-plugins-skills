//! Giving the project what is one's own: the settings that may go, each to be
//! ticked, and those that stay with why.

use tool_screen::settings::Origin;

use super::{
	control::Control,
	looks::Tag,
	paint::{Band, Key, Panel, Row, part},
	screens::{bare, muted, panel},
};
use crate::{
	sharing::{Left, Offer, Sorted},
	text::{clip, line, width},
};

/// The most columns that a setting's name takes.
const NAMES: usize = 40;

/// What could be given, and what of it is ticked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Giving {
	/// Each that may go, and whether it is ticked.
	offers: Vec<(Offer, bool)>,
	/// Those that stay.
	left: Vec<Left>,
}

impl From<Sorted> for Giving {
	/// Nothing is ticked to begin with.
	fn from((offers, left): Sorted) -> Self {
		Self {
			offers: offers.into_iter().map(|it| (it, false)).collect(),
			left,
		}
	}
}

impl Giving {
	/// Ticks one, or takes its tick away.
	pub(crate) fn toggle(&mut self, at: usize) {
		if let Some((_, is_ticked)) = self.offers.get_mut(at) {
			*is_ticked = !*is_ticked;
		}
	}

	/// Those that are ticked.
	pub(crate) fn ticked(&self) -> Vec<Offer> {
		let ticked = self.offers.iter().filter(|(_, is_ticked)| *is_ticked);
		ticked.map(|(it, _)| it.clone()).collect()
	}
}

/// The page.
pub(super) fn all(giving: &Giving, control: &Control) -> Vec<Band> {
	let words =
		"  What you set for yourself, to be given to all in this project.";
	let mut bands = vec![Band::Bare(Row::plain(vec![muted(words)]))];
	let named = |it: &Offer| {
		format!("{} {}", it.tool.to_lowercase(), it.path.join("."))
	};
	let offers = &giving.offers;
	let names = offers.iter().map(|(it, _)| width(&line(&named(it))));
	let names = names.max().unwrap_or(0).min(NAMES);
	let mut rows = Vec::new();
	for (at, (it, is_ticked)) in offers.iter().enumerate() {
		let key = Key::Offer(at);
		let name = clip(&line(&named(it)), names);
		let tick = if *is_ticked { "[x] " } else { "[ ] " };
		let left = vec![
			part(tick, &[Tag::Heading]),
			part(format!("{name:<names$}  "), &[Tag::Heading]),
			bare(line(&it.shown)),
		];
		let right = if it.is_words {
			vec![muted("  your own words")]
		} else {
			Vec::new()
		};
		let is_selected = control.selected.as_ref() == Some(&key);
		rows.push(Row::of(&key, left, right));
		if is_selected && it.is_words {
			let words = "    Read it before you give it to others.";
			rows.push(Row::plain(vec![muted(words)]));
		}
	}
	if rows.is_empty() {
		let words = "Nothing: all of yours that may go is there already.";
		rows.push(Row::plain(vec![muted(words)]));
	}
	let hint = Origin::Project.words();
	bands.push(Band::Boxes(vec![panel(
		"May go into the project",
		Tag::Heading,
		hint,
		rows,
	)]));
	let row = |(at, it): (usize, &Left)| {
		let left = vec![bare(line(&it.name)), muted(format!("  {}", it.why))];
		Row::of(&Key::Line(at), left, Vec::new())
	};
	let left: Vec<Row> = giving.left.iter().enumerate().map(row).collect();
	if !left.is_empty() {
		bands.push(Band::Boxes(vec![Panel {
			grows: true,
			..panel("Stays with you", Tag::Muted, "", left)
		}]));
	}
	bands
}
