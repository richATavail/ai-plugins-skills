//! Drawing: boxes of rows, side by side or one above the other, in whatever
//! room there is.
//!
//! What a screen holds is told as a [`Sheet`], in which nothing knows where it
//! goes. Here it is given its place, scrolled so that the selected row shows,
//! and drawn; and it is noted where each row went, for the mouse.

use ratatui::{
	buffer::Buffer,
	crossterm::event::KeyEvent,
	layout::{Position, Rect},
	style::{Modifier, Style},
};

use super::{
	field::Laid,
	load::Whose,
	looks::{Looks, Tag},
	shown::Pick,
	wrap::{cut, width},
};
use crate::{agent_notes::NoteKind, piece::PieceId, plan::PlanId};

/// What a row is of, by which it is selected.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Key {
	/// A question, by its decision's ID.
	Question(String),
	/// A flag on a piece.
	Flag(PieceId),
	/// A piece.
	Piece(PieceId),
	/// A row of the plan, by its number.
	PlanRow(u32),
	/// A release of the plan, by its name.
	Release(String),
	/// A plan of the project.
	Plan(PlanId),
	/// A wave.
	Wave(String),
	/// A job that runs or waits.
	Job(i64),
	/// A worker that foreman started, by its number.
	Worker(i64),
	/// The steps that a piece goes through by itself.
	Flow(PieceId),
	/// A step of the piece that is shown, by its place, or a part of it.
	Step(usize, Option<String>),
	/// A review, by its ID.
	Review(String),
	/// A follow-up.
	FollowUp(i64),
	/// A standing approval, by its decision's ID.
	Approval(String),
	/// A session.
	Session(String),
	/// A project, by its folder.
	Project(String),
	/// Something that happened, by its number.
	Event(i64),
	/// A line of a log, by its place.
	Line(usize),
	/// A ticket, by its name in the ledger.
	Ticket(String),
	/// A bead of a row of the plan, by its ID.
	Bead(String),
	/// A note of an agent, by its kind and its number.
	Note(NoteKind, i64),
	/// Something to delete, by its place, or after them the age.
	Clean(usize),
	/// What somebody's programs use of the computer.
	Share(Whose),
	/// A worktree, by its folder.
	Tree(String),
	/// A part of the screens, by its name in the looks.
	Look(String),
	/// A setting, by its tool and its name.
	Setting(&'static str, String),
	/// A setting that may go into the project, by its place.
	Offer(usize),
	/// What the board can show.
	Pick(Pick),
	/// A text that has no number of its own: what it is, and all of it.
	Whole(&'static str, String),
	/// A tab, which is clicked and never selected.
	Tab(Tab),
}

/// Which items of the ledger the board shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) enum Tab {
	/// All, and the flags too.
	#[default]
	All,
	/// Decisions.
	Decisions,
	/// The tickets of `bd`.
	Beads,
	/// Those of every other tracker.
	Tickets,
}

impl Tab {
	/// Each, as they stand beside each other.
	pub(crate) const ALL: [Self; 4] =
		[Self::All, Self::Decisions, Self::Beads, Self::Tickets];

	/// What it is called.
	pub(crate) const fn name(self) -> &'static str {
		match self {
			Self::All => "All",
			Self::Decisions => "Decisions",
			Self::Beads => "Beads",
			Self::Tickets => "Tickets",
		}
	}

	/// The one after it, or before it.
	pub(crate) fn next(self, is_back: bool) -> Self {
		let at = Self::ALL.iter().position(|one| *one == self);
		let by = if is_back { Self::ALL.len() - 1 } else { 1 };
		Self::ALL[(at.unwrap_or(0) + by) % Self::ALL.len()]
	}
}

/// The tabs in a box's upper line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Tabs {
	/// Which is picked.
	pub(crate) picked: Tab,
	/// How much is on each.
	pub(crate) counts: [usize; 4],
}

impl Tabs {
	/// Each as it is written, in words or by its first letter. One takes as
	/// much room picked or not, so that none moves under the mouse.
	fn texts(self, is_short: bool) -> [(Tab, String); 4] {
		let mut all = Tab::ALL.into_iter().zip(self.counts);
		std::array::from_fn(|_| {
			let (tab, count) = all.next().unwrap_or_default();
			let name = tab.name();
			let name = if is_short { &name[..1] } else { name };
			let is_picked = tab == self.picked;
			let (from, to) = if is_picked { ("[", "]") } else { (" ", " ") };
			(tab, format!("{from}{name} {count}{to}"))
		})
	}
}

/// Some text of one look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Part {
	/// The text, which holds nothing that a terminal acts on.
	pub(crate) text: String,
	/// What it is.
	pub(crate) marks: Vec<Tag>,
	/// How it looks, whatever it is and wherever it stands: a sample.
	pub(crate) style: Option<Style>,
	/// The key that a click on it stands for.
	pub(crate) press: Option<KeyEvent>,
}

/// Text with these marks. It may be anybody's.
pub(crate) fn part(text: impl AsRef<str>, marks: &[Tag]) -> Part {
	let text = crate::text::plain(text.as_ref());
	let text = text.replace(char::is_whitespace, " ");
	Part {
		text,
		marks: marks.to_vec(),
		style: None,
		press: None,
	}
}

/// One row: what stands at its left, and at its right.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Row {
	/// At the left, cut where there is no room.
	pub(crate) left: Vec<Part>,
	/// At the right, which goes first where there is little room.
	pub(crate) right: Vec<Part>,
	/// What it is of; `None` for one that cannot be selected.
	pub(crate) key: Option<Key>,
}

impl Row {
	/// One that cannot be selected.
	pub(crate) fn plain(left: Vec<Part>) -> Self {
		Self {
			left,
			..Self::default()
		}
	}

	/// One of something.
	pub(crate) fn of(key: &Key, left: Vec<Part>, right: Vec<Part>) -> Self {
		Self {
			left,
			right,
			key: Some(key.clone()),
		}
	}
}

/// A box with a title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Panel {
	/// Its title, in its upper line.
	pub(crate) title: Part,
	/// A count or a hint, at the right of that.
	pub(crate) hint: Part,
	/// What is in it.
	pub(crate) rows: Vec<Row>,
	/// Whether it takes the room that is left.
	pub(crate) grows: bool,
	/// The tabs after its title.
	pub(crate) tabs: Option<Tabs>,
	/// How many rows it shows at most; the others are scrolled to.
	pub(crate) most: Option<usize>,
}

/// A part of a sheet, over its full width.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Band {
	/// Boxes, side by side.
	Boxes(Vec<Panel>),
	/// A row in no box.
	Bare(Row),
}

/// All that a screen shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sheet {
	/// Which area its bands are.
	pub(crate) area: Tag,
	/// The line at the top.
	pub(crate) top: Row,
	/// The bands, from above.
	pub(crate) bands: Vec<Band>,
	/// The lines at the foot, each in its area.
	pub(crate) foot: Vec<(Tag, Row)>,
	/// Where in the foot the cursor is, as a row of it and a column.
	pub(crate) cursor: Option<(usize, usize)>,
	/// Where in the foot the text of a field is, by the first row as 0.
	pub(crate) typing: Laid,
	/// Whether boxes stand one above the other.
	pub(crate) is_stacked: bool,
	/// A window over the bands, in the middle of them.
	pub(crate) over: Option<Panel>,
}

/// The rows' keys as they stand to each other: bands from above, in each its
/// boxes from the left, in each its keys.
pub(crate) type Grid = Vec<Vec<Vec<Key>>>;

/// What was drawn where.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Drawn {
	/// Each row that can be selected.
	pub(crate) places: Vec<(Rect, Key)>,
	/// Each text that a click presses a key on, and which.
	pub(crate) presses: Vec<(Rect, KeyEvent)>,
	/// How the keys stand to each other.
	pub(crate) grid: Grid,
	/// How far the whole is scrolled.
	pub(crate) scroll: u16,
	/// What is within each box, where text can be marked.
	pub(crate) parts: Vec<Rect>,
	/// Where the cursor is.
	pub(crate) cursor: Option<Position>,
	/// Where the text of a field is.
	pub(crate) typing: Laid,
}

/// The fewest rows that a box keeps where there is little room.
const FEWEST: u16 = 5;

/// A count as a number of rows.
fn rows(count: usize) -> u16 {
	u16::try_from(count).unwrap_or(u16::MAX)
}

impl Panel {
	/// How many rows it takes to show all of it.
	fn height(&self) -> u16 {
		let most = self.most.unwrap_or(usize::MAX);
		rows(self.rows.len().min(most)).saturating_add(2)
	}
}

impl Band {
	/// How many rows it takes to show all of it.
	fn height(&self) -> u16 {
		match self {
			Self::Boxes(all) => {
				all.iter().map(Panel::height).max().unwrap_or(0)
			}
			Self::Bare(_) => 1,
		}
	}

	/// Whether it takes the room that is left.
	fn grows(&self) -> bool {
		matches!(self, Self::Boxes(all) if all.iter().any(|it| it.grows))
	}
}

/// Gives each band its height in `room` rows, and says whether all fit.
fn heights(bands: &[Band], room: u16, is_stacked: bool) -> (Vec<u16>, bool) {
	let mut all: Vec<u16> = bands.iter().map(Band::height).collect();
	let sum = |all: &[u16]| all.iter().fold(0_u16, |a, b| a.saturating_add(*b));
	if sum(&all) <= room {
		if let Some(at) = bands.iter().position(Band::grows) {
			all[at] += room - sum(&all);
		}
		return (all, true);
	}
	if is_stacked {
		// The whole scrolls. A box taller than the window scrolls in itself, so
		// that a long log or lane does not make the page without end.
		for (height, band) in all.iter_mut().zip(bands) {
			if matches!(band, Band::Boxes(_)) {
				*height = (*height).min(room.saturating_sub(1).max(FEWEST));
			}
		}
		return (all, false);
	}
	// Those that grow give way first, and then the tallest.
	for only_growing in [true, false] {
		while sum(&all) > room {
			let tallest = (0..bands.len())
				.filter(|&at| !only_growing || bands[at].grows())
				.filter(|&at| all[at] > FEWEST)
				.max_by_key(|&at| all[at]);
			let Some(at) = tallest else {
				break;
			};
			all[at] -= 1;
		}
	}
	let fits = sum(&all) <= room;
	(all, fits)
}

/// Draws with some looks onto a buffer.
struct Painter<'a> {
	/// The looks.
	looks: &'a Looks,
	/// Where to.
	buffer: &'a mut Buffer,
	/// The selected row's key.
	selected: Option<&'a Key>,
	/// Where the rows went.
	places: Vec<(Rect, Key)>,
	/// Where the texts went that stand for a key.
	presses: Vec<(Rect, KeyEvent)>,
	/// What is within each box.
	parts: Vec<Rect>,
}

impl Painter<'_> {
	/// Draws parts from a column on, in at most `room` columns; gives how many
	/// they took.
	fn parts(
		&mut self,
		(x, y): (u16, u16),
		room: usize,
		all: &[Part],
		style: impl Fn(&[Tag]) -> Style,
	) -> usize {
		let mut taken = 0;
		for (at, one) in all.iter().enumerate() {
			let left = room.saturating_sub(taken);
			if left == 0 {
				break;
			}
			// What does not fit is seen to be cut, also between two parts.
			let after: usize = all[at + 1..]
				.iter()
				.map(|it| width(it.text.trim_end()))
				.sum();
			let is_whole = width(&one.text) + after.min(1) <= left;
			let text = if is_whole {
				one.text.clone()
			} else {
				cut(&format!("{} ", one.text), left)
			};
			self.buffer.set_stringn(
				x + rows(taken),
				y,
				&text,
				left,
				// As it is by itself, whatever was drawn there before it.
				Style::new()
					.remove_modifier(Modifier::all())
					.patch(one.style.unwrap_or_else(|| style(&one.marks))),
			);
			if let Some(key) = one.press {
				let wide = rows(width(&text).min(left));
				let place = Rect::new(x + rows(taken), y, wide, 1);
				self.presses.push((place, key));
			}
			taken += width(&text);
			if !is_whole {
				break;
			}
		}
		taken.min(room)
	}

	/// Draws a row over some columns.
	fn row(&mut self, at: Rect, area: Tag, row: &Row) {
		let is_selected =
			row.key.is_some() && row.key.as_ref() == self.selected;
		let looks = self.looks;
		let style = |marks: &[Tag]| {
			let mut marks = marks.to_vec();
			if is_selected {
				marks.push(Tag::Selected);
			}
			looks.style(area, &marks)
		};
		self.buffer.set_style(at, style(&[]));
		let room = usize::from(at.width);
		let right: usize = row.right.iter().map(|it| width(&it.text)).sum();
		// The name is worth more than what stands at the right.
		let right = if right + 12 <= room { right } else { 0 };
		let gap = usize::from(right > 0);
		self.parts((at.x, at.y), room - right - gap, &row.left, style);
		if right > 0 {
			let x = at.x + at.width - rows(right);
			self.parts((x, at.y), right, &row.right, style);
		}
		if let Some(key) = &row.key {
			self.places.push((at, key.clone()));
		}
	}

	/// Draws a row over a whole line of the window, with a space on either side.
	fn line(&mut self, at: Rect, area: Tag, row: &Row) {
		self.buffer.set_style(at, self.looks.style(area, &[]));
		let wide = at.width.saturating_sub(2);
		self.row(Rect::new(at.x + 1, at.y, wide, 1), area, row);
	}

	/// Draws a box.
	fn panel(&mut self, at: Rect, area: Tag, panel: &Panel) {
		let border = self.looks.style(area, &[Tag::Border]);
		self.buffer.set_style(at, self.looks.style(area, &[]));
		if at.width < 4 || at.height < 2 {
			return;
		}
		let inner = usize::from(at.width) - 2;
		let (right, bottom) = (at.x + at.width - 1, at.y + at.height - 1);
		let line = "─".repeat(inner);
		self.buffer
			.set_string(at.x, at.y, format!("╭{line}╮"), border);
		self.buffer
			.set_string(at.x, bottom, format!("╰{line}╯"), border);
		for y in at.y + 1..bottom {
			self.buffer.set_string(at.x, y, "│", border);
			self.buffer.set_string(right, y, "│", border);
		}
		let looks = self.looks;
		let style = |marks: &[Tag]| looks.style(area, marks);
		let title = part(format!(" {} ", panel.title.text), &panel.title.marks);
		let taken = self.parts(
			(at.x + 2, at.y),
			inner.saturating_sub(2),
			&[title],
			style,
		);
		let taken = taken
			+ self.tabs(
				(at.x + 2 + rows(taken), at.y),
				panel,
				{ inner.saturating_sub(taken + 2) },
				area,
			);
		let hint = format!(" {} ", panel.hint.text);
		if !panel.hint.text.is_empty() && taken + width(&hint) + 3 < inner {
			let x = right - 1 - rows(width(&hint));
			let hint = part(hint, &panel.hint.marks);
			self.parts((x, at.y), inner, &[hint], style);
		}
		self.parts.push(Rect::new(
			at.x + 2,
			at.y + 1,
			at.width - 4,
			at.height - 2,
		));
		let room = usize::from(at.height) - 2;
		let from = self.first_row(panel, room);
		let shown = panel.rows.iter().skip(from).take(room);
		for (y, row) in (at.y + 1..bottom).zip(shown) {
			let place = Rect::new(at.x + 2, y, at.width - 4, 1);
			self.row(place, area, row);
		}
		let below = panel.rows.len().saturating_sub(from + room);
		let more: Vec<String> = [("▴", from), ("▾", below)]
			.into_iter()
			.filter(|(_, count)| *count > 0)
			.map(|(mark, count)| format!("{mark} {count}"))
			.collect();
		if !more.is_empty() {
			let more = format!(" {} ", more.join("  "));
			let x = right.saturating_sub(1 + rows(width(&more)));
			let muted = self.looks.style(area, &[Tag::Muted]);
			self.buffer.set_string(x.max(at.x + 1), bottom, more, muted);
		}
	}

	/// Draws a box as wide and high as what is in it, over the middle of some
	/// room.
	fn window(&mut self, room: Rect, panel: &Panel) {
		let wide = |row: &Row| -> usize {
			row.left.iter().map(|it| width(&it.text)).sum()
		};
		let widest = panel.rows.iter().map(wide).max().unwrap_or(0);
		let size = (rows(widest + 4), panel.height());
		let (wide, high) = (size.0.min(room.width), size.1.min(room.height));
		let at = Rect::new(
			room.x + (room.width - wide) / 2,
			room.y + (room.height - high) / 2,
			wide,
			high,
		);
		for place in at.positions() {
			if let Some(cell) = self.buffer.cell_mut(place) {
				cell.reset();
			}
		}
		self.panel(at, Tag::Detail, panel);
	}

	/// Draws a box's tabs from a column on, where there are any, and gives how
	/// many columns they took.
	fn tabs(
		&mut self,
		(x, y): (u16, u16),
		panel: &Panel,
		room: usize,
		area: Tag,
	) -> usize {
		let Some(tabs) = panel.tabs else {
			return 0;
		};
		let wide = |all: &[(Tab, String); 4]| -> usize {
			all.iter().map(|(_, text)| width(text) + 1).sum()
		};
		let mut all = tabs.texts(false);
		if wide(&all) > room {
			all = tabs.texts(true);
		}
		let mut taken = 0;
		for (tab, text) in all {
			let columns = width(&text);
			if taken + columns + 1 > room {
				break;
			}
			let is_picked = tab == tabs.picked;
			let tag = if is_picked { Tag::Heading } else { Tag::Muted };
			let style = self.looks.style(area, &[tag]);
			let x = x + rows(taken);
			// With the gap after it, through which the border would show.
			self.buffer.set_string(x, y, format!("{text} "), style);
			let place = Rect::new(x, y, rows(columns), 1);
			self.places.push((place, Key::Tab(tab)));
			taken += columns + 1;
		}
		taken
	}

	/// The first row of a box that is shown, so that the selected ones are.
	fn first_row(&self, panel: &Panel, room: usize) -> usize {
		let is_it =
			|row: &Row| row.key.is_some() && row.key.as_ref() == self.selected;
		let Some(first) = panel.rows.iter().position(is_it) else {
			return 0;
		};
		let last = panel.rows.iter().rposition(is_it).unwrap_or(first);
		// With one more row below, so that it is seen to go on.
		let most = panel.rows.len().saturating_sub(room);
		(last + 2).saturating_sub(room).min(most).min(first)
	}
}

/// Draws a row over a line of a window by itself: its text begins in the second
/// column.
pub(crate) fn line(
	row: &Row,
	area: Tag,
	looks: &Looks,
	at: Rect,
	buffer: &mut Buffer,
) {
	let mut painter = Painter {
		looks,
		buffer,
		selected: None,
		places: Vec::new(),
		presses: Vec::new(),
		parts: Vec::new(),
	};
	painter.line(at, area, row);
}

/// Draws a sheet over the whole of a buffer. `scroll` is how far it was
/// scrolled before.
pub(crate) fn draw(
	sheet: &Sheet,
	looks: &Looks,
	selected: Option<&Key>,
	scroll: u16,
	buffer: &mut Buffer,
) -> Drawn {
	let all = buffer.area;
	buffer.set_style(all, looks.style(sheet.area, &[]));
	let foot = rows(sheet.foot.len()).min(all.height.saturating_sub(2));
	let room = all.height - 1 - foot;
	let bands: Vec<Band> = if sheet.is_stacked {
		let apart = |band: &Band| match band {
			Band::Boxes(all) => {
				all.iter().map(|it| Band::Boxes(vec![it.clone()])).collect()
			}
			Band::Bare(_) => vec![band.clone()],
		};
		sheet.bands.iter().flat_map(apart).collect()
	} else {
		sheet.bands.clone()
	};
	let (heights, fits) = heights(&bands, room, sheet.is_stacked);
	let whole = heights.iter().fold(0_u16, |a, b| a.saturating_add(*b));
	// All of it is drawn, and then as much of that shown as there is room.
	let mut page = Buffer::empty(Rect::new(0, 0, all.width, whole.max(room)));
	page.set_style(page.area, looks.style(sheet.area, &[]));
	let mut painter = Painter {
		looks,
		buffer: &mut page,
		selected,
		places: Vec::new(),
		presses: Vec::new(),
		parts: Vec::new(),
	};
	let mut y = 0;
	for (band, height) in bands.iter().zip(&heights) {
		if y + height > painter.buffer.area.height {
			break;
		}
		match band {
			Band::Bare(row) => {
				let place = Rect::new(1, y, all.width.saturating_sub(2), 1);
				painter.row(place, sheet.area, row);
			}
			Band::Boxes(boxes) => {
				let count = rows(boxes.len()).max(1);
				let each = (all.width - (count - 1)) / count;
				let mut x = 0;
				for (at, one) in boxes.iter().enumerate() {
					let is_last = at + 1 == boxes.len();
					let wide = if is_last { all.width - x } else { each };
					painter.panel(
						Rect::new(x, y, wide, *height),
						sheet.area,
						one,
					);
					x += wide + 1;
				}
			}
		}
		y += height;
	}
	let (mut places, mut parts) = (painter.places, painter.parts);
	let mut presses = painter.presses;
	let of_selected = places
		.iter()
		.filter(|(_, key)| Some(key) == selected)
		.map(|(at, _)| at.y);
	let ends = of_selected.clone().min().zip(of_selected.max());
	let most = if fits { 0 } else { whole.saturating_sub(room) };
	let scroll = ends.map_or(scroll, |(first, last)| {
		// With a row more on either side, where a box may have its title.
		let lowest = (last + 2).saturating_sub(room);
		scroll.clamp(lowest.min(first), first.saturating_sub(1).max(lowest))
	});
	let scroll = scroll.min(most);
	for y in 0..room {
		for x in 0..all.width {
			if let (Some(from), Some(to)) = (
				page.cell(Position::new(x, y + scroll)),
				buffer.cell_mut(Position::new(x, y + 1)),
			) {
				*to = from.clone();
			}
		}
	}
	places.retain(|(at, _)| (scroll..scroll + room).contains(&at.y));
	for (at, _) in &mut places {
		at.y = at.y - scroll + 1;
	}
	presses.retain(|(at, _)| (scroll..scroll + room).contains(&at.y));
	for (at, _) in &mut presses {
		at.y = at.y - scroll + 1;
	}
	let seen = Rect::new(0, scroll, all.width, room);
	for at in &mut parts {
		*at = at.intersection(seen);
		at.y = at.y.saturating_sub(scroll) + 1;
	}
	parts.retain(|at| !at.is_empty());
	let mut painter = Painter {
		looks,
		buffer,
		selected: None,
		places: Vec::new(),
		presses: Vec::new(),
		parts: Vec::new(),
	};
	let line = |y| Rect::new(all.x, y, all.width, 1);
	painter.line(line(0), Tag::Top, &sheet.top);
	let begins = all.height - foot;
	for (at, (area, row)) in sheet.foot.iter().take(foot.into()).enumerate() {
		painter.line(line(begins + rows(at)), *area, row);
	}
	if let Some(panel) = &sheet.over {
		painter.window(Rect::new(all.x, all.y + 1, all.width, room), panel);
		// What is beneath takes neither a click nor a mark.
		places.clear();
		parts.clear();
		presses.clear();
	}
	presses.extend(painter.presses);
	let cursor = sheet.cursor.map(|(row, column)| {
		let x = (rows(column) + 1).min(all.width.saturating_sub(1));
		Position::new(x, (begins + rows(row)).min(all.height - 1))
	});
	let mut typing = sheet.typing;
	typing.area.y = typing.area.y.saturating_add(begins);
	typing.area = typing.area.intersection(all);
	Drawn {
		places,
		presses,
		parts,
		grid: grid(&bands),
		scroll,
		cursor,
		typing,
	}
}

/// How the keys of some bands stand to each other.
fn grid(bands: &[Band]) -> Grid {
	let keys = |rows: &[Row]| {
		let mut keys: Vec<Key> =
			rows.iter().filter_map(|row| row.key.clone()).collect();
		keys.dedup();
		keys
	};
	bands
		.iter()
		.map(|band| match band {
			Band::Boxes(all) => all.iter().map(|it| keys(&it.rows)).collect(),
			Band::Bare(row) => vec![row.key.iter().cloned().collect()],
		})
		.filter(|band: &Vec<Vec<Key>>| band.iter().any(|it| !it.is_empty()))
		.collect()
}

#[cfg(test)]
mod tests {
	use ratatui::crossterm::event::KeyCode;

	use super::*;

	/// A box with so many rows, each of its own.
	fn panel(name: &str, count: usize, grows: bool) -> Panel {
		let row = |at: usize| {
			let key = Key::Review(format!("{name}{at}"));
			Row::of(
				&key,
				vec![part(format!("{name} row {at}"), &[])],
				vec![part("end", &[])],
			)
		};
		Panel {
			title: part(name, &[Tag::Heading]),
			hint: part(format!("{count}"), &[]),
			rows: (0..count).map(row).collect(),
			grows,
			tabs: None,
			most: None,
		}
	}

	/// A sheet with three boxes side by side and one beneath.
	fn sheet(is_stacked: bool) -> Sheet {
		Sheet {
			area: Tag::Board,
			top: Row::plain(vec![part("Top", &[])]),
			bands: vec![
				Band::Boxes(vec![
					panel("a", 30, true),
					panel("b", 2, true),
					panel("c", 0, true),
				]),
				Band::Boxes(vec![panel("d", 3, false)]),
			],
			foot: vec![(Tag::Keys, Row::plain(vec![part("keys", &[])]))],
			cursor: None,
			typing: Laid::default(),
			is_stacked,
			over: None,
		}
	}

	/// What a sheet looks like in a window of this size, and what was drawn.
	fn shown(
		sheet: &Sheet,
		(wide, high): (u16, u16),
		selected: Option<&Key>,
	) -> (Vec<String>, Drawn) {
		let mut buffer = Buffer::empty(Rect::new(0, 0, wide, high));
		let drawn = draw(sheet, &Looks::default(), selected, 0, &mut buffer);
		let line = |y| {
			(0..wide)
				.filter_map(|x| buffer.cell(Position::new(x, y)))
				.map(ratatui::buffer::Cell::symbol)
				.collect::<String>()
		};
		((0..high).map(line).collect(), drawn)
	}

	#[test]
	fn every_window_shows_the_selected_row_and_its_keys() {
		for is_stacked in [false, true] {
			let sheet = sheet(is_stacked);
			for size in [(120, 40), (100, 24), (60, 30), (40, 8)] {
				for name in ["a0", "a17", "a29", "b1", "d2"] {
					let key = Key::Review(name.into());
					let (lines, drawn) = shown(&sheet, size, Some(&key));
					let place = drawn.places.iter().find(|(_, it)| *it == key);
					let place = place.unwrap_or_else(|| {
						panic!("{name} {size:?} {}", lines.join("\n"))
					});
					let line = &lines[usize::from(place.0.y)];
					let row = format!("{} row", &name[..1]);
					assert!(
						line.contains(&row) || size.0 < 40,
						"{name} {size:?}:\n{}",
						lines.join("\n")
					);
					assert!(lines[lines.len() - 1].contains("keys"));
				}
			}
		}
	}

	#[test]
	fn boxes_stand_side_by_side_or_one_above_the_other() {
		let (lines, drawn) = shown(&sheet(false), (90, 24), None);
		assert!(lines[1].contains("─ a ") && lines[1].contains("─ c "));
		assert_eq!(drawn.grid.len(), 2);
		assert_eq!(drawn.grid[0].len(), 3);
		// More than fits is said to be there.
		assert!(lines.iter().any(|line| line.contains("▾ ")), "{lines:#?}");
		let (_, drawn) = shown(&sheet(true), (50, 24), None);
		assert_eq!(drawn.grid.len(), 3);
	}

	#[test]
	fn a_box_without_end_shows_what_fits_of_it() {
		let sheet = Sheet {
			bands: vec![Band::Boxes(vec![panel("a", 60_000, true)])],
			..sheet(true)
		};
		for name in ["a0", "a31000", "a59999"] {
			let key = Key::Review(name.into());
			let (lines, drawn) = shown(&sheet, (90, 30), Some(&key));
			let row = format!("a row {}", &name[1..]);
			assert!(lines.iter().any(|line| line.contains(&row)), "{name}");
			assert!(drawn.places.len() > 20);
		}
	}

	#[test]
	fn text_that_does_not_fit_is_seen_to_be_cut() {
		let long = "支払い provider that takes very long to name";
		let row = Row {
			left: vec![part(long, &[]), part(" · more", &[])],
			right: vec![part("W-12", &[])],
			key: None,
		};
		let sheet = Sheet {
			bands: vec![Band::Bare(row)],
			..sheet(false)
		};
		let (lines, _) = shown(&sheet, (30, 6), None);
		let line = lines[1].trim_end();
		assert!(line.contains('…') && line.ends_with("W-12"), "{line}");
	}

	/// It stands on the box's line, which is faint, and is not to be so too.
	#[test]
	fn a_title_is_bold_and_not_faint() {
		let mut buffer = Buffer::empty(Rect::new(0, 0, 60, 12));
		draw(&sheet(true), &Looks::default(), None, 0, &mut buffer);
		let (area, mut seen) = (buffer.area, 0);
		for at in area.positions().filter(|at| at.x == 3) {
			if ["a", "b", "c", "d"].contains(&buffer[at].symbol())
				&& buffer[Position::new(5, at.y)].symbol() == "─"
			{
				assert_eq!(buffer[at].modifier, Modifier::BOLD, "{at}");
				seen += 1;
			}
		}
		assert!(seen > 0, "{buffer:?}");
	}

	#[test]
	fn a_key_that_is_cut_is_clicked_only_where_it_shows() {
		let [first, second] = ['f', 'g'].map(|key| Part {
			press: Some(KeyEvent::from(KeyCode::Char(key))),
			..part(format!("{key} does this"), &[])
		});
		let foot = vec![first, part("   ", &[]), second];
		let sheet = Sheet {
			foot: vec![(Tag::Keys, Row::plain(foot))],
			..sheet(false)
		};
		let (_, drawn) = shown(&sheet, (90, 8), None);
		let places: Vec<Rect> = drawn.presses.iter().map(|it| it.0).collect();
		assert_eq!(places, [Rect::new(1, 7, 11, 1), Rect::new(15, 7, 11, 1)]);
		let (_, drawn) = shown(&sheet, (20, 8), None);
		let places: Vec<Rect> = drawn.presses.iter().map(|it| it.0).collect();
		assert_eq!(places, [Rect::new(1, 7, 11, 1), Rect::new(15, 7, 4, 1)]);
	}

	#[test]
	fn a_part_keeps_the_spaces_around_it_and_nothing_a_terminal_acts_on() {
		assert_eq!(part("  a\n\x1b[31mb  c ", &[]).text, "  a b  c ");
		assert_eq!(part("   ", &[]).text, "   ");
		assert_eq!(part("", &[]).text, "");
	}
}
