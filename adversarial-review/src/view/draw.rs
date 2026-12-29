//! Drawing the view. It only shows what the state holds, and says where on
//! the screen it put what, for the mouse and the next key to go by.

use std::{ops::Range, time::Duration};

use ratatui::{
	Frame,
	crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
	layout::{Position, Rect},
	style::Style,
	text::{Line, Span},
};
use tool_screen::select::set_in as set_in_part;

use super::{
	code::Code,
	command,
	field::Laid,
	looks::{Layout, Looks, Mistake, Tag},
	new::{Changes, Hand, Kind, NUMBERED},
	reviews::{Review, Standing, Written},
	state::{Mode, Place, Question, Row, Seen, State, Verdict},
	sums::{Sum, Sums},
	tree::Branch,
	wrap::{cut, width, wrap},
};
use crate::{
	conclusion::{Outcome, said as said_by, unchecked},
	handoff::{Chat, Mark},
	pair::{Compared, asked},
	run::{Facts, Finding},
	start::Touched,
	text::{plain, plain_line},
	time,
};

/// From how many columns on the details are beside the list.
const SIDE_FROM: u16 = 100;

/// From how many rows on the code has a part of the screen to itself.
const CODE_FROM: u16 = 24;

/// How many rows that part has at least: a line, the place, and seven of code.
const CODE_LEAST: u16 = 9;

/// How many lines of code there are within the details instead.
const CODE_WITHIN: usize = 5;

/// How many files of a change are named beside it.
const TOLD_MOST: usize = 500;

/// How many lines what was asked, or found, may take in the list. The details
/// have all of it.
const LINES_MOST: usize = 2;

/// The smallest screen there is anything to be shown on.
const SMALLEST: (u16, u16) = (20, 6);

/// Where things were put on the screen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Places {
	/// What the state goes by.
	pub(crate) seen: Seen,
	/// Where the trail at the top names the project, and then the review.
	pub(crate) trail: Vec<Rect>,
	/// Where a key is named, with the words and the key: on the line at the
	/// bottom, and where a finding's place is.
	pub(crate) keys: Vec<(Rect, &'static str, KeyEvent)>,
	/// Where the list is.
	pub(crate) list: Rect,
	/// The row on each line of the list, by its place among the rows.
	pub(crate) rows: Vec<Option<usize>>,
	/// Where the details are, when they are beside the list.
	pub(crate) detail: Option<Rect>,
	/// Where the code is, when it is across the bottom.
	pub(crate) code: Option<Rect>,
	/// Where its text is, without the numbers of its lines.
	pub(crate) code_text: Option<Rect>,
	/// Where what a number does is said, each with its number.
	pub(crate) options: Vec<(Rect, usize)>,
	/// What the numbers are for: the finding as it is shown, or the chats.
	pub(crate) asked: Option<String>,
}

impl Places {
	/// Notes what the numbers are for, when there are any.
	fn note_asked(&mut self, state: &State) {
		self.asked = if self.options.is_empty() {
			None
		} else if state.place == Place::Picking {
			let ids = state.new.chats.iter().map(|chat| &*chat.id);
			Some(ids.collect::<Vec<_>>().join(" "))
		} else {
			state.finding().map(|finding| format!("{finding:?}"))
		};
	}
}

/// What a click on a line of the details does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Press {
	/// What a number does.
	Number(usize),
	/// It opens the finding's place.
	Open,
}

/// The lines that tell all of a row.
#[derive(Default)]
struct Details {
	/// The lines.
	lines: Vec<Pieces>,
	/// Those of them that can be clicked.
	presses: Vec<(usize, Press)>,
}

impl Details {
	/// Adds lines.
	fn add(&mut self, lines: impl IntoIterator<Item = Pieces>) {
		self.lines.extend(lines);
	}

	/// Adds an empty line.
	fn gap(&mut self) {
		self.lines.push(Vec::new());
	}

	/// What a click on a line does.
	fn press_at(&self, line: usize) -> Option<Press> {
		let found = self.presses.iter().find(|(at, _)| *at == line);
		found.map(|(_, press)| *press)
	}
}

/// A line being put together, of texts each with its marks.
type Pieces = Vec<(String, Vec<Tag>)>;

/// A piece with one mark, or none.
fn piece(text: impl Into<String>, mark: Option<Tag>) -> (String, Vec<Tag>) {
	(text.into(), mark.into_iter().collect())
}

/// How many columns pieces take.
fn pieces_width(pieces: &Pieces) -> usize {
	pieces.iter().map(|(text, _)| width(text)).sum()
}

/// A part of the screen, drawn on line by line.
struct Part<'a, 'f> {
	/// What is drawn on.
	frame: &'a mut Frame<'f>,
	/// The looks in force.
	looks: &'a Looks,
	/// Which area it is.
	area: Tag,
	/// Where it is.
	at: Rect,
}

impl Part<'_, '_> {
	/// Fills the part with its area's look.
	fn clear(&mut self) {
		let style = self.looks.style(self.area, &[]);
		self.frame.buffer_mut().set_style(self.at, style);
	}

	/// Draws one line, `marks` lying over all of it to its end.
	fn line(&mut self, y: usize, pieces: &Pieces, marks: &[Tag]) {
		let Some(at) = self.row(y) else {
			return;
		};
		let ground = self.looks.style(self.area, marks);
		let spans: Vec<Span<'_>> = pieces
			.iter()
			.map(|(text, own)| {
				let all: Vec<Tag> = own.iter().chain(marks).copied().collect();
				Span::styled(text, self.looks.style(self.area, &all))
			})
			.collect();
		self.frame.buffer_mut().set_style(at, ground);
		self.frame
			.render_widget(Line::from(spans).style(Style::new()), at);
	}

	/// Where the text of a line is, after an `indent`.
	fn text_at(&self, y: usize, indent: u16, text: &Pieces) -> Option<Rect> {
		let row = self.row(y)?;
		let wide = u16::try_from(pieces_width(text)).unwrap_or(u16::MAX);
		let at = Rect {
			x: row.x.saturating_add(indent),
			width: wide,
			..row
		};
		Some(at.intersection(row))
	}

	/// Where a line of the part is; `None` past its end.
	fn row(&self, y: usize) -> Option<Rect> {
		let y = u16::try_from(y).ok().filter(|y| *y < self.at.height)?;
		Some(Rect {
			y: self.at.y + y,
			height: 1,
			..self.at
		})
	}
}

/// Text at the left and small print at the right of one line, or on two where
/// one has no room.
fn with_note(mut left: Pieces, note: Pieces, room: usize) -> Vec<Pieces> {
	let (taken, wide) = (pieces_width(&left), pieces_width(&note));
	if wide == 0 {
		return vec![left];
	}
	let gap = |taken: usize| {
		piece(" ".repeat(room.saturating_sub(1 + wide + taken)), None)
	};
	if taken + 2 + wide < room {
		left.push(gap(taken));
		left.extend(note);
		return vec![left];
	}
	let mut below = vec![gap(0)];
	below.extend(note);
	vec![left, below]
}

/// Lines of text, all but the first set in, as many as `most`: what is left of
/// a longer one is cut.
fn few(text: &str, room: usize, most: usize) -> Vec<String> {
	let mut lines = wrap(text, room);
	if lines.len() > most {
		let rest = lines.split_off(most.saturating_sub(1)).join(" ");
		// One more column than there is, so that it is always cut.
		lines.push(cut(&format!("{rest} …"), room));
	}
	lines
}

/// Text in as many lines as it takes, all with one mark.
fn lines_of(text: &str, mark: Option<Tag>, room: usize) -> Vec<Pieces> {
	let texts = wrap(text, room);
	texts
		.into_iter()
		.map(|text| vec![piece(text, mark)])
		.collect()
}

/// How long something has been so, in words.
fn lasting(time: Duration) -> String {
	let minutes = time.as_secs() / 60;
	let (count, unit) = match minutes {
		0 => return "less than a minute".to_owned(),
		1..60 => (minutes, "minute"),
		60..2880 => (minutes / 60, "hour"),
		_ => (minutes / 1440, "day"),
	};
	let s = if count == 1 { "" } else { "s" };
	format!("{count} {unit}{s}")
}

/// When a review was made, for the person; its name where that does not say.
fn when(state: &State, review: &Review) -> String {
	let label = review
		.began
		.map(|at| time::label(at, state.now, &state.zone));
	label.unwrap_or_else(|| plain_line(&review.id))
}

/// A review's mark and its tag, and where it stands in a word: a sign, a color
/// and the word say the same.
fn stands(state: &State, review: &Review) -> (&'static str, Tag, String) {
	let open = review.open();
	match review.standing() {
		Standing::Running => {
			let stopped = review.stopped_for(state.now);
			stopped.map_or_else(
				|| ("◐", Tag::Running, "running".to_owned()),
				|since| {
					let since = lasting(since);
					("◌", Tag::Error, format!("nothing new for {since}"))
				},
			)
		}
		Standing::Open => ("●", Tag::Medium, format!("{open} open")),
		Standing::Settled => ("✓", Tag::Done, "all dealt with".to_owned()),
		Standing::Failed if open > 0 => {
			("✗", Tag::Error, format!("failed, {open} open"))
		}
		Standing::Failed => ("✗", Tag::Error, "failed".to_owned()),
		Standing::Closed => ("■", Tag::Done, "closed".to_owned()),
		Standing::Unreadable => ("!", Tag::Error, "cannot be read".to_owned()),
	}
}

/// How many of something there are, with the words after it: `, 2 done`.
fn and(count: usize, words: &str) -> String {
	if count == 0 {
		String::new()
	} else {
		format!(", {count} {words}")
	}
}

/// The tag of a severity.
fn severity(finding: &Finding) -> Tag {
	match &*finding.severity {
		"high" => Tag::High,
		"medium" => Tag::Medium,
		_ => Tag::Low,
	}
}

/// A finding's mark and its tag.
fn finding_mark(finding: &Finding) -> (&'static str, Tag) {
	match Verdict::of(&finding.status) {
		None => ("●", severity(finding)),
		Some(Verdict::Fixed) => ("✓", Tag::Answered),
		Some(Verdict::Invalid) => ("–", Tag::Done),
		Some(Verdict::Later) => ("→", Tag::Done),
	}
}

/// A review's row: what was asked, and beneath it when and where it stands.
fn review_lines(state: &State, review: &Review, room: usize) -> Vec<Pieces> {
	let (sign, tag, word) = stands(state, review);
	let is_done = matches!(review.standing(), Standing::Closed);
	let mark = is_done.then_some(Tag::Done);
	let asked = plain_line(review.asked());
	let mut lead = piece(format!("  {sign} "), Some(tag));
	let mut lines = Vec::new();
	for text in few(&asked, room.saturating_sub(5), LINES_MOST) {
		lines.push(vec![lead, piece(text, mark)]);
		lead = piece("    ", None);
	}
	let count = review.findings().len();
	let more = if review.standing() == Standing::Running {
		and(count, "found")
	} else {
		and(count - review.open(), "done")
	};
	let mut day = when(state, review);
	if state.names_worktrees {
		let of = plain_line(&review.worktree(&state.worktrees));
		day = format!("{day} · {}", cut(&of, room.saturating_sub(30).max(8)));
	}
	let long = width(&day) + width(&word) + width(&more) + 8;
	let more = if long > room { String::new() } else { more };
	lines.push(vec![
		piece(format!("    {day} · "), Some(Tag::Muted)),
		piece(word, Some(tag)),
		piece(more, Some(Tag::Muted)),
	]);
	lines
}

/// A finding's row.
fn finding_lines(finding: &Finding, room: usize) -> Vec<Pieces> {
	let (sign, tag) = finding_mark(finding);
	let name = format!("   {sign} {}", plain_line(&finding.id));
	let is_open = finding.status == "open";
	let mark = (!is_open).then_some(Tag::Done);
	let indent = width(&name) + 2;
	let summary = plain_line(&finding.summary);
	let mut lead = vec![piece(name, Some(tag)), piece("  ", None)];
	let mut lines = Vec::new();
	for text in few(&summary, room.saturating_sub(indent + 1), LINES_MOST) {
		lead.push(piece(text, mark));
		lines.push(lead);
		lead = vec![piece(" ".repeat(indent), None)];
	}
	lines
}

/// The group a finding is listed in, by name, with the name's tag.
fn group(finding: &Finding) -> (&'static str, Tag) {
	match Verdict::of(&finding.status) {
		Some(verdict) => (verdict.name(), Tag::Heading),
		None if finding.is_older => ("Older than the change", Tag::Heading),
		None => match severity(finding) {
			Tag::High => ("High", Tag::High),
			Tag::Medium => ("Medium", Tag::Medium),
			_ => ("Low", Tag::Low),
		},
	}
}

/// Where a finding is, as `file:line`; `None` when it is in no one place.
pub(super) fn place(finding: &Finding) -> Option<String> {
	let file = plain_line(&finding.file);
	if file.is_empty() {
		return None;
	}
	let line = finding.line;
	Some(if line > 0 {
		format!("{file}:{line}")
	} else {
		file
	})
}

/// A finding's place as a line, with how it is opened.
fn place_line(place: &str, room: usize) -> Pieces {
	let hint = "   o opens it";
	let is_room = width(place) + width(hint) <= room;
	vec![
		piece(cut(place, room), Some(Tag::Place)),
		piece(if is_room { hint } else { "" }, Some(Tag::Muted)),
	]
}

/// As many lines of code as `rows`, around the finding's or from where the
/// person scrolled to; or why there are none.
fn code_lines(
	code: &Code,
	rows: usize,
	scrolled: Option<usize>,
	room: usize,
) -> Vec<Pieces> {
	let lines = match &code.lines {
		Ok(lines) => lines,
		Err(why) => {
			let mut why = plain_line(why);
			why.push('.');
			return lines_of(&why, Some(Tag::Muted), room);
		}
	};
	let mut shown = Vec::new();
	let mut rows = rows;
	if !code.note.is_empty() {
		shown.push(vec![piece(cut(code.note, room), Some(Tag::Error))]);
		rows = rows.saturating_sub(1);
	}
	if code.is_short() {
		let count = lines.len();
		let s = if count == 1 { "" } else { "s" };
		let words = format!("The file has only {count} line{s} now.");
		shown.push(vec![piece(cut(&words, room), Some(Tag::Error))]);
		rows = rows.saturating_sub(1);
	}
	let (from, _) = code.from(rows, scrolled);
	let last = (from + rows).min(lines.len());
	let digits = last.to_string().len();
	for (at, text) in lines.iter().enumerate().take(last).skip(from) {
		let is_it = at + 1 == code.line;
		let sign = if is_it { "▸" } else { " " };
		let number = format!("{sign}{:>digits$} ", at + 1);
		let left = room.saturating_sub(width(&number));
		let (of_number, of_text) = if is_it {
			(Tag::Cited, Tag::Cited)
		} else {
			(Tag::Muted, Tag::Code)
		};
		let mut text = cut(text, left);
		if is_it {
			// Its look, such as a color behind it, goes on to the end.
			text += &" ".repeat(left - width(&text));
		}
		let line =
			vec![piece(number, Some(of_number)), piece(text, Some(of_text))];
		shown.push(line);
	}
	shown
}

/// Everything there is to a finding. `within` is its code, when that has no
/// part of the screen to itself. The summary is left out where the row has it.
fn finding_details(
	state: &State,
	finding: &Finding,
	within: Option<Option<&Code>>,
	has_summary: bool,
	room: usize,
) -> Details {
	let mut all = Details::default();
	let muted = |text: &str| lines_of(text, Some(Tag::Muted), room);
	let (_, tag) = finding_mark(finding);
	let verdict = Verdict::of(&finding.status);
	let review = state.review().and_then(|one| one.written.as_ref().ok());
	let is_unverified =
		review.is_some_and(|one| one.facts.is_unverified(finding));
	let head = vec![
		piece(plain_line(&finding.id), Some(tag)),
		piece(
			format!(
				"  {}, {}{}{}",
				finding.severity_told(),
				finding.verdict,
				if is_unverified { ", not verified" } else { "" },
				if finding.is_older {
					", older than the change"
				} else {
					""
				}
			),
			Some(Tag::Muted),
		),
	];
	let by = piece(plain_line(&finding.dimension), Some(Tag::Muted));
	all.add(with_note(head, vec![by], room + 1));
	all.gap();
	if has_summary {
		let summary = plain(&finding.summary);
		all.add(lines_of(&summary, Some(Tag::Heading), room));
		all.gap();
	}
	if let Some(code) = within
		&& let Some(place) = place(finding)
	{
		all.presses.push((all.lines.len(), Press::Open));
		all.add([place_line(&place, room)]);
		if let Some(code) = code {
			all.gap();
			all.add(code_lines(code, CODE_WITHIN, None, room));
		}
		all.gap();
	}
	let words = plain(finding.resolution.trim());
	if let Some(verdict) = verdict {
		let (name, tag) = match verdict {
			Verdict::Fixed => ("Fixed", Tag::Answered),
			Verdict::Invalid => ("Not a defect", Tag::Heading),
			Verdict::Later => ("Later", Tag::Heading),
		};
		all.add(lines_of(name, Some(tag), room));
		if !words.is_empty() {
			all.add(lines_of(&words, None, room));
		}
		if !finding.settled_command.trim().is_empty() {
			all.add(muted("Settled by running"));
			let command = plain(finding.settled_command.trim());
			all.add(lines_of(&command, Some(Tag::Code), room));
			all.add(muted("which showed"));
			let showed = plain(finding.settled_showed.trim());
			all.add(lines_of(&showed, None, room));
		}
		all.gap();
	}
	all.add(lines_of(&plain(&finding.failure_scenario), None, room));
	all.gap();
	if !finding.evidence.trim().is_empty() {
		all.add(muted(if finding.verdict == "confirmed" {
			"How that was confirmed"
		} else {
			"What speaks for it"
		}));
		all.add(lines_of(&plain(finding.evidence.trim()), None, room));
		all.gap();
	}
	if !finding.also_at.is_empty() {
		all.add(muted("The same at"));
		for other in &finding.also_at {
			all.add(lines_of(&plain_line(other), None, room));
		}
		all.gap();
	}
	if let Some(first) = finding.was.first() {
		all.add(muted("Corrected by its reviewer. At first it said"));
		let place = place(first).map(|at| format!(", {at}"));
		let head = format!(
			"{}{}: {}",
			first.severity,
			place.unwrap_or_default(),
			first.summary
		);
		all.add(lines_of(&plain_line(&head), None, room));
		all.gap();
	}
	if verdict.is_none() && !words.is_empty() {
		all.add(muted("Said of it before it was opened again"));
		all.add(lines_of(&words, None, room));
		all.gap();
	}
	for number in state.numbers() {
		let (name, hint) = Verdict::ALL
			.get(number - 1)
			.map_or(("Open it again", ""), |one| (one.name(), one.hint()));
		let mut line = vec![
			piece(format!("{number}"), Some(Tag::Heading)),
			piece(format!("  {name:<14}"), None),
		];
		if pieces_width(&line) + width(hint) <= room {
			line.push(piece(hint, Some(Tag::Muted)));
		}
		all.presses.push((all.lines.len(), Press::Number(*number)));
		all.lines.push(line);
	}
	all
}

/// What the reviewers of a review concluded together, where that can be read.
fn outcome_of(written: &Written) -> Option<Outcome> {
	let said = written.conclusions.as_ref().ok()?.as_deref();
	Outcome::of(&written.facts, &written.findings, said)
}

/// What a conclusion is marked as.
fn outcome_tag(outcome: &Outcome) -> Tag {
	if outcome.says.as_deref() == Some("ready") {
		Tag::Answered
	} else {
		Tag::Heading
	}
}

/// What the reviewers of a review concluded, and why.
fn conclusion_lines(written: &Written, room: usize) -> Vec<Pieces> {
	if let Err(why) = &written.conclusions {
		return lines_of(&plain_line(why), Some(Tag::Error), room);
	}
	let Some(outcome) = outcome_of(written) else {
		return Vec::new();
	};
	let title = plain_line(&outcome.title());
	let mut lines = lines_of(&title, Some(outcome_tag(&outcome)), room);
	let is_only = outcome.given.len() + outcome.missing.len() == 1;
	for one in &outcome.given {
		let why = if is_only {
			one.why.clone()
		} else {
			format!("{}: {}. {}", one.reviewer, said_by(one), one.why)
		};
		lines.extend(lines_of(&plain_line(&why), None, room));
	}
	lines
}

/// Everything there is to a review.
fn review_details(state: &State, review: &Review, room: usize) -> Details {
	let mut all = Details::default();
	let muted = |text: &str| lines_of(text, Some(Tag::Muted), room);
	let (_, tag, word) = stands(state, review);
	let mut head = vec![piece(word, Some(tag))];
	let written = match &review.written {
		Ok(written) => written,
		Err(why) => {
			all.lines.push(head);
			all.gap();
			all.add(lines_of(&plain_line(why), None, room));
			return all;
		}
	};
	let Written {
		facts,
		findings,
		checks,
		gaps,
		followed,
		..
	} = written;
	let is_running = review.standing() == Standing::Running;
	let stopped = review.stopped_for(state.now);
	let since = review.began.filter(|_| is_running && stopped.is_none());
	if let Some(since) = since.and_then(|at| state.now.duration_since(at).ok())
	{
		let since = format!("  for {}", lasting(since));
		head.push(piece(since, Some(Tag::Muted)));
	}
	let kind = if facts.mode == "deep" {
		format!("deep, {}", facts.review)
	} else {
		facts.review.clone()
	};
	let kind = piece(plain_line(&kind), Some(Tag::Muted));
	all.add(with_note(head, vec![kind], room + 1));
	all.gap();
	all.add(lines_of(&plain(review.asked()), Some(Tag::Heading), room));
	if !facts.goal.trim().is_empty() {
		all.add(muted(&plain_line(&facts.scope)));
	}
	all.add(muted(&when(state, review)));
	let by = if facts.is_by_session {
		", started by a session"
	} else {
		""
	};
	let with = format!("{}{by}", facts.reviewed_with());
	all.add(muted(&plain_line(&with)));
	if let Some(cost) = &written.cost {
		let mut words = cost.words();
		let time = cost.time();
		if !time.is_empty() && !is_running {
			words.push_str(&format!(" · {time}"));
		}
		all.add(muted(&plain_line(&words)));
	}
	if !facts.building.words().is_empty() {
		all.add(muted(&plain_line(&format!("{}.", facts.building.words()))));
	}
	if let Some(program) = &facts.program {
		let words = format!("Program: {}", program.words());
		all.add(if program.is_replaced {
			lines_of(&plain_line(&words), Some(Tag::Error), room)
		} else {
			muted(&plain_line(&words))
		});
	}
	if let Some(left) = &facts.left {
		let words = format!(
			"Left by the reviewers in the run's folder: {} ({})",
			left.names.join(", "),
			left.words()
		);
		all.add(muted(&plain_line(&words)));
	}
	if let Some(holds) = &facts.holds {
		let words = format!("On disk at its end: {}", holds.words());
		all.add(muted(&plain_line(&words)));
	}
	if state.names_worktrees {
		let of = review.worktree(&state.worktrees);
		all.add(muted(&plain_line(&format!("Worktree: {of}"))));
	}
	all.gap();
	if is_running {
		let words = if stopped.is_some() {
			"Its chat was most likely closed. x ends it; what was found stays."
		} else {
			"This fills in by itself. Nothing can be decided until the \
			 review is over."
		};
		all.add(muted(words));
		all.gap();
	}
	let exact = facts.exact.as_ref();
	let moved_on = exact.map_or("", |exact| &exact.moved_on);
	if !moved_on.is_empty() {
		all.add(lines_of(&plain_line(moved_on), Some(Tag::Error), room));
		all.gap();
	}
	let concluded = conclusion_lines(written, room);
	if !concluded.is_empty() {
		all.add(concluded);
		all.gap();
	}
	let so_far = if is_running { " so far" } else { "" };
	let heading = |words: &str| {
		vec![piece(format!("{words}{so_far}"), Some(Tag::Heading))]
	};
	if let Some(found) = compared(state, review) {
		all.lines
			.push(vec![piece("Two reviews", Some(Tag::Heading))]);
		all.add(lines_of(&plain_line(&found.words()), None, room));
		for (pair, other) in found
			.both
			.iter()
			.map(|(this, other)| (Some(this), other))
			.chain(found.only_other.iter().map(|other| (None, other)))
		{
			let (sign, tag) = finding_mark(other);
			let own = pair.map_or_else(
				|| {
					if found.is_compared {
						"only there"
					} else {
						"there"
					}
					.to_owned()
				},
				|this| format!("{} here", plain_line(&this.id)),
			);
			let lead = format!("{sign} {}, {own}  ", plain_line(&other.id));
			let indent = width(&lead).min(room / 2);
			let mut lead = piece(lead, Some(tag));
			let older = if other.is_older { "(older) " } else { "" };
			let summary = format!("{older}{}", plain_line(&other.summary));
			for text in few(&summary, room.saturating_sub(indent), LINES_MOST) {
				all.lines.push(vec![lead, piece(text, None)]);
				lead = piece(" ".repeat(indent), None);
			}
		}
		for (with, goal) in found.with.iter().zip(found.goals.iter().flatten())
		{
			let words = plain_line(&format!("{with} {}", asked(goal)));
			for text in few(&words, room, LINES_MOST) {
				all.lines.push(vec![piece(text, Some(Tag::Muted))]);
			}
		}
		all.add(muted(&plain_line(&found.seen())));
		all.gap();
	}
	let earlier = written.earlier.as_deref().unwrap_or_default();
	let gap = &facts.since_gap;
	if !earlier.is_empty() || !gap.is_empty() {
		let title = if facts.since_other.is_empty() {
			"Found by an earlier review"
		} else {
			"Found by two earlier reviews"
		};
		all.lines.push(vec![piece(title, Some(Tag::Heading))]);
		for one in earlier {
			let mark = match one.words() {
				"gone" => Tag::Done,
				"still there" => Tag::Error,
				_ => Tag::Muted,
			};
			let lead = format!("{}: ", one.words());
			let indent = width(&lead);
			let mut lead = piece(lead, Some(mark));
			let words = plain_line(&format!("{} {}", one.id, one.summary));
			for text in few(&words, room.saturating_sub(indent), LINES_MOST) {
				all.lines.push(vec![lead, piece(text, None)]);
				lead = piece(" ".repeat(indent), None);
			}
		}
		if !gap.is_empty() {
			all.add(muted(&plain_line(gap)));
		}
		all.gap();
	}
	if !findings.is_empty() {
		all.lines.push(heading("Found"));
		for row in in_order(findings) {
			let (sign, tag) = finding_mark(row);
			let name = format!("{sign} {}  ", plain_line(&row.id));
			let indent = width(&name);
			let mark = (row.status != "open").then_some(Tag::Done);
			let mut lead = piece(name, Some(tag));
			let summary = plain_line(&row.summary);
			for text in few(&summary, room.saturating_sub(indent), LINES_MOST) {
				all.lines.push(vec![lead, piece(text, mark)]);
				lead = piece(" ".repeat(indent), None);
			}
		}
		all.gap();
	}
	let unchecked = match gaps {
		Ok(gaps) => {
			unchecked(facts, gaps.as_deref().unwrap_or_default(), followed)
		}
		Err(why) => {
			all.add(lines_of(&plain_line(why), Some(Tag::Error), room));
			all.gap();
			Vec::new()
		}
	};
	if !unchecked.is_empty() {
		all.lines.push(heading("Not checked"));
		for one in unchecked {
			let (mark, tag) = match one.followed {
				Some(_) => ("✓ ", Tag::Answered),
				None => ("– ", Tag::Muted),
			};
			let mut lead = piece(mark, Some(tag));
			let room = room.saturating_sub(2);
			let what = format!("{} {}", one.id, one.what);
			for text in wrap(plain_line(&what).trim_start(), room) {
				all.lines.push(vec![lead, piece(text, None)]);
				lead = piece("  ", None);
			}
			let done = one
				.followed
				.map(|it| format!("Followed up: {}", it.resolution));
			for words in [Some(one.why), done].into_iter().flatten() {
				for text in wrap(&plain_line(&words), room) {
					let text = piece(text, Some(Tag::Muted));
					all.lines.push(vec![piece("  ", None), text]);
				}
			}
		}
		all.gap();
	}
	match checks {
		Ok(checks) if !checks.is_empty() => {
			all.lines.push(heading("Checked"));
			for check in checks {
				let mut lead = piece("✓ ", Some(Tag::Answered));
				let room = room.saturating_sub(2);
				for text in wrap(&plain_line(&check.name), room) {
					all.lines.push(vec![lead, piece(text, None)]);
					lead = piece("  ", None);
				}
				let covered = plain_line(&check.covered);
				for text in wrap(&covered, room) {
					let text = piece(text, Some(Tag::Muted));
					all.lines.push(vec![piece("  ", None), text]);
				}
			}
		}
		Ok(_) if findings.is_empty() && !is_running => {
			all.add(muted("Nobody left word of having looked at anything."));
		}
		Ok(_) => {}
		Err(why) => {
			let why = plain_line(why);
			all.add(lines_of(&why, Some(Tag::Error), room));
		}
	}
	all
}

/// What a review and the other of its pair found, once both are over and among
/// those that are read.
fn compared<'a>(state: &'a State, review: &'a Review) -> Option<Compared<'a>> {
	let own = review.written.as_ref().ok()?;
	let name = &own.facts.pair.as_ref()?.other;
	let folder = review.folder.with_file_name(name);
	let other = state.reviews.iter().find(|one| one.folder == folder)?;
	let other = other.written.as_ref().ok()?;
	let is_over = |facts: &Facts| facts.state == "complete";
	if !is_over(&own.facts) || !is_over(&other.facts) {
		return None;
	}
	Compared::of(&own.facts, &own.findings, &other.facts, &other.findings)
}

/// The findings that are open, the worst first, and then the others.
fn in_order(findings: &[Finding]) -> Vec<&Finding> {
	let mut all: Vec<&Finding> = findings.iter().collect();
	all.sort_by_key(|one| {
		let rank = match severity(one) {
			Tag::High => 0,
			Tag::Medium => 1,
			_ => 2,
		};
		(one.status != "open", one.is_older, rank)
	});
	all
}

/// The name of the project, and that of the review the person is in.
fn trail(state: &State) -> Vec<String> {
	let mut trail = vec![plain_line(&state.project)];
	match state.place {
		Place::Reviews => {}
		Place::Findings(_) => {
			trail.extend(state.review().map(|review| when(state, review)));
		}
		Place::Kinds | Place::Picking => {
			trail.push(state.begins_in.as_ref().map_or_else(
				|| "new review".to_owned(),
				|name| format!("new review of {}", plain_line(name)),
			));
		}
	}
	trail
}

/// What waits in the project, or in the review the person is in: in words, or
/// in letters where those have no room.
fn tally(state: &State, is_short: bool) -> Pieces {
	let mut counts = Vec::new();
	if matches!(state.place, Place::Kinds | Place::Picking) {
		let picked = state.new.picked();
		let is_code = state.new.kind == Kind::Code;
		if state.place == Place::Kinds || !is_code {
			return Vec::new();
		}
		let of = |wanted| picked.iter().filter(|(_, it)| *it == wanted).count();
		let (read, left) = (of(Mark::Picked), of(Mark::Excluded));
		counts.push((read, Tag::Picked, "picked", " picked"));
		counts.push((left, Tag::Excluded, "left out", " left out"));
	} else if let (Place::Findings(_), Some(review)) =
		(&state.place, state.review())
	{
		let open = || review.findings().iter().filter(|it| it.status == "open");
		for (tag, name, letter) in [
			(Tag::High, "high", "H"),
			(Tag::Medium, "medium", "M"),
			(Tag::Low, "low", "L"),
		] {
			let own = open().filter(|one| !one.is_older);
			let count = own.filter(|one| severity(one) == tag).count();
			counts.push((count, tag, name, letter));
		}
		let older = open().filter(|one| one.is_older).count();
		counts.push((older, Tag::Muted, "older", " older"));
	} else {
		let open = state.listed();
		let open = open.filter(|one| one.standing() != Standing::Running);
		let open = open.map(|one| one.open()).sum();
		let running = state.listed().filter(|one| {
			one.standing() == Standing::Running
				&& one.stopped_for(state.now).is_none()
		});
		counts.push((open, Tag::Medium, "open", " open"));
		counts.push((running.count(), Tag::Running, "running", " running"));
	}
	let mut all = Vec::new();
	for (count, tag, name, letter) in counts {
		if count == 0 {
			continue;
		}
		if !all.is_empty() {
			all.push(piece(if is_short { " " } else { "  " }, None));
		}
		let words = if is_short {
			format!("{count}{letter}")
		} else {
			format!("{count} {name}")
		};
		all.push(piece(words, Some(tag)));
	}
	let is_new = matches!(state.place, Place::Kinds | Place::Picking);
	if all.is_empty() && !state.reviews.is_empty() && !is_new {
		all.push(piece("nothing open", Some(Tag::Answered)));
	}
	all
}

/// Draws the line at the top: where the person is, and what waits there. Notes
/// in `places` where each tier is named.
fn draw_top(part: &mut Part<'_, '_>, state: &State, places: &mut Places) {
	part.clear();
	let room = usize::from(part.at.width);
	let (lead, between) = (" Reviews  ", " › ");
	let trail = trail(state);
	let whole = format!("{lead}{}", trail.join(between));
	let mut count = tally(state, false);
	if width(&whole) + pieces_width(&count) + 4 > room {
		count = tally(state, true);
	}
	let left = room.saturating_sub(pieces_width(&count) + 3);
	let path = cut(&whole, left);
	let mut from = width(lead);
	for name in &trail {
		// What was cut off has no width, but its place among them.
		let to = (from + width(name)).min(width(&path));
		if let (Ok(x), Ok(wide)) =
			(u16::try_from(from), u16::try_from(to.saturating_sub(from)))
		{
			places.trail.push(Rect {
				x: part.at.x + x,
				width: wide,
				..part.at
			});
		}
		from += width(name) + width(between);
	}
	let gap = " ".repeat((left + 1).saturating_sub(width(&path)));
	let mut line = vec![piece(path, None), piece(gap, None)];
	line.extend(count);
	part.line(0, &line, &[]);
}

/// The keys to be named for what has the keyboard, the most useful first.
fn keys(state: &State, is_side: bool) -> Vec<&'static str> {
	match &state.mode {
		Mode::Writing(..) => {
			vec!["enter save", "alt-enter new line", "esc put aside"]
		}
		Mode::Asking(Question::Delete, _) => {
			vec!["y delete it", "any other key not"]
		}
		Mode::Asking(Question::End, _) => vec!["y end it", "any other key not"],
		Mode::Help => vec!["any key back"],
		Mode::Sums => vec!["↑ ↓ scroll", "any other key back"],
		Mode::List if state.place == Place::Kinds => {
			vec!["enter choose", "esc all reviews", "? help", "q quit"]
		}
		Mode::List if state.place == Place::Picking => picking_keys(state),
		Mode::List => {
			let mut keys = Vec::new();
			match (state.numbers(), state.finding()) {
				([4], _) => keys.push("4 open again"),
				([_, ..], _) => keys.push("1-3 decide"),
				([], _) => {}
			}
			if state.finding().is_some_and(|one| !one.file.is_empty()) {
				keys.push("o open in editor");
			}
			let is_within = matches!(state.place, Place::Findings(_));
			if !is_within && !state.rows.is_empty() {
				keys.push("enter open");
			}
			if let Some(review) = state.review() {
				match review.standing() {
					Standing::Settled => keys.push("c close the review"),
					Standing::Failed if review.open() == 0 => {
						keys.push("c close the review");
					}
					Standing::Closed => {
						keys.extend(["c open the review again", "x delete it"]);
					}
					_ if review.stopped_for(state.now).is_some() => {
						keys.push("x end it");
					}
					_ => {}
				}
			}
			if is_within {
				keys.push("esc all reviews");
			}
			if !is_within && state.only.is_some() {
				keys.push("a all reviews");
			}
			keys.push("n new review");
			if !is_within && !state.rows.is_empty() {
				keys.push("$ costs");
			}
			keys.push(
				match (is_within, state.shows_done, state.shows_closed) {
					(true, false, _) => "s show done",
					(true, true, _) => "s hide done",
					(false, _, false) => "s show closed",
					(false, _, true) => "s hide closed",
				},
			);
			keys.push(if is_side { "v stacked" } else { "v split" });
			keys.extend(["? help", "q quit"]);
			keys
		}
	}
}

/// The keys where a review is picked and handed over.
fn picking_keys(state: &State) -> Vec<&'static str> {
	let mut keys = match state.new.hand {
		Hand::Waiting(..) => return vec!["x take it back", "q quit"],
		Hand::Taken(_) => {
			return vec![
				"esc all reviews",
				"n change what is picked",
				"q quit",
			];
		}
		Hand::Choosing | Hand::Other => Vec::new(),
	};
	if state.new.kind == Kind::Code {
		keys.extend(["space pick, leave out", "enter open folder"]);
	}
	keys.push(if state.new.is_other() {
		"1-9 choose"
	} else {
		"1-9 hand over"
	});
	keys.push(if state.new.is_deep {
		"d not deep"
	} else {
		"d deep"
	});
	if state.new.kind == Kind::Code {
		keys.push("c clear");
	}
	keys.extend(["esc back", "? help", "q quit"]);
	keys
}

/// Draws the line of keys, as many as there is room for, and notes in `places`
/// where each is.
fn draw_keys(part: &mut Part<'_, '_>, state: &State, places: &mut Places) {
	part.clear();
	let room = usize::from(part.at.width);
	if state.is_refused {
		// Said here, and not above, since that would move the options again.
		let words = cut("Options just moved. Click again.", room - 1);
		let line = vec![piece(" ", None), piece(words, Some(Tag::Error))];
		part.line(0, &line, &[]);
		return;
	}
	let mut line = String::new();
	let mut keys = keys(state, places.seen.is_side);
	if let Some(at) = keys.iter().position(|key| *key == "q quit") {
		keys[at] = state.leaving();
		if state.is_from_foreman {
			// First, since the last ones are left out in a narrow window.
			keys[..=at].rotate_right(1);
		}
	}
	// The key that lists the others is there whatever is left out for it.
	let help = "   ? help";
	for key in &keys {
		let gap = if line.is_empty() { " " } else { "   " };
		let kept = match *key {
			"q quit" | "? help" => 0,
			_ if keys.contains(&"? help") => width(help),
			_ => 0,
		};
		let from = width(&line) + width(gap);
		if from + width(key) + kept < room {
			line.push_str(gap);
			line.push_str(key);
			let indent = u16::try_from(from).unwrap_or(u16::MAX);
			let at = part.text_at(0, indent, &vec![piece(*key, None)]);
			// As this drawing has it, which is what the key will go by.
			let shows_options = places.seen.is_side || state.is_open;
			let pressed = key_of(key, shows_options);
			let named = at.zip(pressed).map(|(at, one)| (at, *key, one));
			places.keys.extend(named);
		}
	}
	part.line(0, &vec![piece(line, None)], &[]);
}

/// The key that is named by these words of the line of keys, for a click on
/// them; `None` where they name none by itself.
fn key_of(words: &str, shows_options: bool) -> Option<KeyEvent> {
	let (name, _) = words.split_once(' ')?;
	let code = match name {
		// Which of them is not said, but one not on the screen is shown.
		"1-3" if shows_options => return None,
		"1-3" => KeyCode::Char('1'),
		"1-9" => return None,
		"enter" => KeyCode::Enter,
		"space" => KeyCode::Char(' '),
		"alt-enter" => {
			return Some(KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT));
		}
		// Any key does, or any but the one named before.
		"esc" | "any" => KeyCode::Esc,
		_ => KeyCode::Char(name.chars().next()?),
	};
	Some(KeyEvent::from(code))
}

/// Every key, for the person who asks.
const HELP: [(&str, &str); 20] = [
	("↑ ↓  k j", "move"),
	("page up, page down, home, end", "move further"),
	("enter", "open a review, or go into a finding's details"),
	("u, backspace", "go up to all reviews at once"),
	(
		"1  2  3",
		"the finding is fixed, is no defect, or is for later",
	),
	("4", "open a finding again"),
	("o", "open the finding's place in your editor"),
	("c", "close a review with nothing open, or open it again"),
	("x", "delete a closed review, or end one that stopped"),
	("n", "a new review, handed to a Claude chat"),
	(
		"space",
		"there: pick a file or folder, leave it out, or neither",
	),
	(
		"d, c",
		"there: a deep review or not; clear all that is picked",
	),
	("s", "show or hide what is done"),
	("v", "put the details beside the list, or beneath the row"),
	("esc", "go back a step; what is typed is kept"),
	("in a field", "shift-← marks, ctrl-c, ctrl-x; ctrl-z undo"),
	(
		"mouse, y",
		"drag to copy what is marked; y copies all of a finding",
	),
	("$", "what the reviews cost, beside what they found"),
	("?", "this list"),
	("q, ctrl-c", "quit"),
];

/// The columns of the table of costs, the first to give way in a narrow
/// terminal last: its title, and what it has for a sum.
type Column = (&'static str, fn(&Sum) -> String);

/// Those columns, in the order they are shown, each with how early it gives
/// way; 0 for never.
const COLUMNS: [(u8, Column); 10] = [
	(0, ("reviews", |sum| sum.reviews.to_string())),
	(
		0,
		("real", |sum| sum.real.iter().sum::<usize>().to_string()),
	),
	(3, ("high", |sum| sum.real[0].to_string())),
	(3, ("medium", |sum| sum.real[1].to_string())),
	(3, ("low", |sum| sum.real[2].to_string())),
	(0, ("false", |sum| sum.wrong.to_string())),
	(2, ("open", |sum| sum.open.to_string())),
	(0, ("cost", Sum::cost)),
	(1, ("each", Sum::cost_each)),
	(1, ("time each", Sum::time_each)),
];

/// The lines of the table of costs.
fn sums_lines(state: &State, room: usize) -> Vec<Pieces> {
	let sums = Sums::of(&state.reviews);
	let s = if sums.reviews == 1 { "" } else { "s" };
	let head = format!("What {} review{s} cost, at list prices", sums.reviews);
	let mut lines = vec![vec![piece(head, Some(Tag::Heading))], Vec::new()];
	let parts = [("By model", &sums.models), ("By profile", &sums.profiles)];
	let rows = || parts.iter().flat_map(|(_, all)| all.iter());
	let titles = parts.iter().map(|(title, _)| width(title));
	let names = rows().map(|sum| width(&plain_line(&sum.name)));
	let lead = titles.chain(names).max().unwrap_or(0).min(room / 2);
	let wide = |(title, cell): &Column| {
		let cells = rows().map(|sum| width(&cell(sum)));
		cells.max().unwrap_or(0).max(width(title)) + 2
	};
	let mut given_way = u8::MAX;
	let columns: Vec<Column> = loop {
		let kept = COLUMNS.iter().filter(|(early, _)| *early < given_way);
		let kept: Vec<Column> = kept.map(|(_, column)| *column).collect();
		let all = lead + kept.iter().map(wide).sum::<usize>();
		if all <= room || given_way == 1 {
			break kept;
		}
		given_way = given_way.min(4) - 1;
	};
	for (title, all) in parts.iter().filter(|(_, all)| !all.is_empty()) {
		let mut line = format!("{title:<lead$}");
		for column in &columns {
			line.push_str(&format!("{:>1$}", column.0, wide(column)));
		}
		lines.push(vec![piece(cut(&line, room), Some(Tag::Muted))]);
		for sum in *all {
			let name = cut(&plain_line(&sum.name), lead);
			let gap = " ".repeat(lead - width(&name));
			let mut line = format!("{name}{gap}");
			for column in &columns {
				let cell = (column.1)(sum);
				let gap = wide(column).saturating_sub(width(&cell));
				line.push_str(&format!("{}{cell}", " ".repeat(gap)));
			}
			lines.push(vec![piece(cut(&line, room), None)]);
		}
		lines.push(Vec::new());
	}
	let mut notes = Vec::new();
	if sums.others > 0 {
		let is = if sums.others == 1 { "is" } else { "are" };
		notes.push(format!(
			"{} more {is} at work or cannot be read, and not in it.",
			sums.others
		));
	}
	notes.push(
		"Real is what was fixed or put off, false what is invalid; open counts \
		 for neither."
			.to_owned(),
	);
	notes.push(
		"By the price list, and only what the reviewers used: a subscription or \
		 a discount is not in it."
			.to_owned(),
	);
	for note in notes {
		lines.extend(lines_of(&note, Some(Tag::Muted), room));
	}
	lines
}

/// Draws what the reviews cost in place of everything else, and gives how far
/// that can be scrolled.
fn draw_sums(part: &mut Part<'_, '_>, state: &State) -> usize {
	part.clear();
	let room = usize::from(part.at.width).saturating_sub(2);
	let rows = usize::from(part.at.height).saturating_sub(1);
	let lines = sums_lines(state, room);
	// What does not fit gives one row to say so.
	let shown = if lines.len() > rows {
		rows.saturating_sub(1).max(1)
	} else {
		rows
	};
	let further = lines.len().saturating_sub(shown);
	let from = state.sums_from.min(further);
	for (y, line) in lines.iter().skip(from).take(shown).enumerate() {
		let mut line = line.clone();
		line.insert(0, piece(" ", None));
		part.line(y + 1, &line, &[]);
	}
	let left = further - from;
	if left > 0 {
		let s = if left == 1 { "" } else { "s" };
		let words = format!(" ↓ {left} more line{s}");
		part.line(shown + 1, &vec![piece(words, Some(Tag::Muted))], &[]);
	}
	further
}

/// Draws the list of keys in place of everything else.
fn draw_help(part: &mut Part<'_, '_>, state: &State) {
	part.clear();
	let version = format!(" adversarial-review {}", crate::VERSION);
	part.line(0, &vec![piece(version, Some(Tag::Muted))], &[]);
	let room = usize::from(part.at.width);
	let beside = room >= 80;
	let mut y = 1;
	let of_some = [("a", "all of the project's reviews again")];
	let of_some = of_some.into_iter().filter(|_| state.only.is_some());
	for (key, does) in HELP.into_iter().chain(of_some) {
		let lead = if beside {
			format!(" {key:<31}")
		} else {
			format!(" {key}  ")
		};
		let indent = width(&lead);
		let mut lead = piece(lead, Some(Tag::Heading));
		for text in wrap(does, room.saturating_sub(indent + 1)) {
			part.line(y, &vec![lead, piece(text, None)], &[]);
			lead = piece(" ".repeat(indent), None);
			y += 1;
		}
	}
}

/// A line of the list: what is on it, the row it is of, and whether it is one
/// of the row's details, which are drawn otherwise.
type Listed = (Pieces, Option<usize>, bool);

/// What stands above a review's findings: what was asked, and how.
fn asked_lines(state: &State, review: &Review, room: usize) -> Vec<Listed> {
	let asked = plain_line(review.asked());
	let texts = few(&asked, room.saturating_sub(3), LINES_MOST);
	let mut lines: Vec<Listed> = texts
		.into_iter()
		.map(|text| {
			let line = vec![piece("  ", None), piece(text, Some(Tag::Heading))];
			(line, None, false)
		})
		.collect();
	let (_, tag, word) = stands(state, review);
	let standing = vec![piece("  ", None), piece(word, Some(tag))];
	lines.push((standing, None, false));
	let Ok(written) = &review.written else {
		return lines;
	};
	let mut add = |text: String, tag: Tag| {
		for text in few(&text, room.saturating_sub(3), LINES_MOST) {
			let line = vec![piece("  ", None), piece(text, Some(tag))];
			lines.push((line, None, false));
		}
	};
	if let Some(outcome) = outcome_of(written) {
		add(plain_line(&outcome.title()), outcome_tag(&outcome));
	}
	let gaps = written.gaps.as_ref().ok().and_then(Option::as_deref);
	let gaps = gaps.unwrap_or_default();
	let count = unchecked(&written.facts, gaps, &written.followed)
		.iter()
		.filter(|one| one.followed.is_none())
		.count();
	if count > 0 {
		add(format!("{count} not checked"), Tag::Muted);
	}
	lines
}

/// A kind of new review as a row: its number and name, and what is in it.
fn kind_lines(
	state: &State,
	kind: Kind,
	at: usize,
	room: usize,
) -> Vec<Pieces> {
	let new = &state.new;
	let files = |count: usize| match count {
		1 => "1 file".to_owned(),
		count => format!("{count} files"),
	};
	let told = match (kind, new.change(kind)) {
		(Kind::Code, _) => "whether or not they changed".to_owned(),
		(_, None) => "asking git…".to_owned(),
		(_, Some(Err(why))) => why.clone(),
		(_, Some(Ok(change))) if change.files.is_empty() => {
			"nothing changed".to_owned()
		}
		(Kind::Uncommitted, Some(Ok(change))) => files(change.files.len()),
		(Kind::Branch, Some(Ok(change))) => {
			let changes = new.changes.iter().flatten().next();
			let (branch, base) = changes.map_or((None, None), |one| {
				(one.branch.clone(), one.base.clone())
			});
			let branch = branch.unwrap_or_else(|| "no branch".to_owned());
			let s = if change.commits == 1 { "" } else { "s" };
			format!(
				"{branch}, {} commit{s} since {}, {}",
				change.commits,
				base.unwrap_or_default(),
				files(change.files.len())
			)
		}
	};
	let mut lines = vec![vec![
		piece(format!("  {at}"), Some(Tag::Heading)),
		piece(format!("  {}", kind.name()), None),
	]];
	for text in few(&plain_line(&told), room.saturating_sub(6), LINES_MOST) {
		lines.push(vec![piece("     ", None), piece(text, Some(Tag::Muted))]);
	}
	lines
}

/// A file that a change touches, as a line, with how many lines came and went.
fn file_line(file: &Touched, room: usize) -> Pieces {
	let note = match file.lines {
		None => "new".to_owned(),
		Some((came, went)) => format!("+{came} -{went}"),
	};
	let left = room.saturating_sub(width(&note) + 5);
	let name = cut(&plain_line(&file.path), left);
	let gap = " ".repeat(left + 2 - width(&name));
	vec![
		piece("  ", None),
		piece(name, Some(Tag::Place)),
		piece(gap + &note, Some(Tag::Muted)),
	]
}

/// A row of the tree. Brackets hold the row's own mark; one without them comes
/// from a folder above.
fn branch_line(state: &State, branch: &Branch, room: usize) -> Pieces {
	let (sign, tag) = match branch.mark {
		None => (' ', Tag::Muted),
		Some(Mark::Picked) => ('+', Tag::Picked),
		Some(Mark::Excluded) => ('-', Tag::Excluded),
	};
	let is_own = branch.own.is_some() || branch.mark.is_none();
	let mark = if is_own {
		format!("  [{sign}] ")
	} else {
		format!("   {sign}  ")
	};
	let path = &branch.entry.path;
	let name = if path.is_empty() {
		format!("{} (all of it)", plain_line(&state.project))
	} else {
		let end = if branch.entry.is_folder { "/" } else { "" };
		plain_line(&crate::path::shown(crate::path::name(path))) + end
	};
	let fold =
		match (branch.entry.is_folder && branch.depth > 0, branch.is_open) {
			(false, _) => "  ",
			(true, false) => "▸ ",
			(true, true) => "▾ ",
		};
	let depth = branch.depth.saturating_sub(1).min(room / 6);
	let lead = format!("{}{fold}", "  ".repeat(depth));
	let taken = width(&mark) + width(&lead);
	let name = cut(&name, room.saturating_sub(taken + 1));
	let left = room.saturating_sub(taken + width(&name) + 4);
	let is_plain = branch.mark == Some(Mark::Picked);
	let mut line = vec![
		piece(mark, Some(tag)),
		piece(lead, Some(Tag::Muted)),
		piece(name.clone(), (!is_plain).then_some(Tag::Muted)),
	];
	if !branch.entry.note.is_empty() && left >= 8 {
		let note = cut(&branch.entry.note, left);
		let gap = room.saturating_sub(taken + width(&name) + width(&note) + 1);
		line.push(piece(" ".repeat(gap) + &note, Some(Tag::Muted)));
	}
	line
}

/// Everything there is to a kind of new review.
fn kind_details(state: &State, kind: Kind, room: usize) -> Details {
	let mut all = Details::default();
	all.add(lines_of(kind.name(), Some(Tag::Heading), room));
	all.gap();
	match state.new.change(kind) {
		_ if kind == Kind::Code => {
			let words = "Pick them from the project's tree. They are read as \
			             they are now, all of them and not only what changed.";
			all.add(lines_of(words, Some(Tag::Muted), room));
		}
		None => all.add(lines_of("Asking git…", Some(Tag::Muted), room)),
		Some(Err(why)) => {
			all.add(lines_of(&plain_line(why), Some(Tag::Error), room));
		}
		Some(Ok(change)) => {
			let lines = change.files.iter().take(TOLD_MOST);
			all.add(lines.map(|file| file_line(file, room + 1).split_off(1)));
			if let Some(more) = change.files.len().checked_sub(TOLD_MOST + 1) {
				let more = format!("and {} more", more + 1);
				all.add(lines_of(&more, Some(Tag::Muted), room));
			}
		}
	}
	all
}

/// A number with thousands set apart.
fn grouped(number: usize) -> String {
	let digits = number.to_string();
	let mut text = String::new();
	for (at, digit) in digits.chars().enumerate() {
		if at > 0 && (digits.len() - at).is_multiple_of(3) {
			text.push(',');
		}
		text.push(digit);
	}
	text
}

/// What the new review is of, and who is to do it. Where the tree is above it,
/// what is picked is not said again, and where that leaves little room, only who
/// is to do it.
fn picking_details(
	state: &State,
	is_beside: bool,
	is_brief: bool,
	room: usize,
) -> Details {
	let mut all = Details::default();
	if is_brief {
		hand_details(state, room, &mut all);
		return all;
	}
	let new = &state.new;
	let told = |all: &mut Details, name: &str, words: &str, tag| {
		let mut lead = piece(format!("{name:<10}"), Some(Tag::Muted));
		for text in wrap(words, room.saturating_sub(10)) {
			all.lines.push(vec![lead, piece(text, tag)]);
			lead = piece(" ".repeat(10), None);
		}
	};
	if is_beside {
		all.add(lines_of("This review", Some(Tag::Heading), room));
		all.gap();
	}
	if new.kind == Kind::Code {
		let picked = new.picked();
		let of = |wanted: Mark| {
			let marks = picked.iter().filter(|(_, mark)| *mark == wanted);
			let names = marks.map(|(path, _)| match &**path {
				"" => "everything".to_owned(),
				path => plain_line(&crate::path::shown(path)),
			});
			names.collect::<Vec<_>>().join(", ")
		};
		let (read, left) = (of(Mark::Picked), of(Mark::Excluded));
		if is_beside {
			let words = if read.is_empty() {
				"nothing yet"
			} else {
				&read
			};
			told(&mut all, "Read", words, None);
			if !left.is_empty() {
				told(&mut all, "Left out", &left, None);
			}
		}
		match &new.size {
			_ if read.is_empty() => {}
			Some((of, Ok(size))) if *of == picked => {
				let of = |count: usize, name: &str| {
					let s = if count == 1 { "" } else { "s" };
					format!("{} {name}{s}", grouped(count))
				};
				let words = format!(
					"{}, {}",
					of(size.files, "file"),
					of(size.lines, "line")
				);
				told(&mut all, "Size", &words, None);
				if !size.flagged.is_empty() {
					let flagged = size.flagged.join(", ");
					let words = format!(
						"{}: Claude decides whether to read what looks like \
						 build output or dependencies",
						plain_line(&flagged)
					);
					told(&mut all, "Not sure", &words, Some(Tag::Muted));
				}
			}
			Some((of, Err(why))) if *of == picked => {
				told(&mut all, "Size", &plain_line(why), Some(Tag::Error));
			}
			_ => told(&mut all, "Size", "counting…", Some(Tag::Muted)),
		}
	} else {
		let words = match new.changes.iter().flatten().next() {
			Some(Changes {
				base: Some(base), ..
			}) if new.kind == Kind::Branch => {
				format!("all since the branch left {base}")
			}
			_ => "what is not committed".to_owned(),
		};
		told(&mut all, "Read", &plain_line(&words), None);
	}
	let depth = if new.is_deep {
		"deep: one reviewer for each kind of check, then others who try to \
		 refute each finding"
	} else {
		"one reviewer, or more where there is much to read; d makes it deep"
	};
	told(&mut all, "Depth", depth, None);
	all.gap();
	hand_details(state, room, &mut all);
	all
}

/// Adds who is to do the review, and how far the handing over is.
fn hand_details(state: &State, room: usize, all: &mut Details) {
	let new = &state.new;
	let heading = |words: &str| lines_of(words, Some(Tag::Heading), room);
	let muted = |words: &str| lines_of(words, Some(Tag::Muted), room);
	let option = |number: usize| {
		(number, piece(format!("{number}"), Some(Tag::Heading)))
	};
	let add_option = |all: &mut Details, number, rest: Pieces| {
		let (number, lead) = option(number);
		all.presses.push((all.lines.len(), Press::Number(number)));
		let mut line = vec![lead, piece("  ", None)];
		line.extend(rest);
		all.lines.push(line);
	};
	if new.is_other() {
		all.add(heading(if new.chats.is_empty() {
			"No Claude chat is open in this project"
		} else {
			"Another way"
		}));
		for (at, other) in new.others().iter().enumerate() {
			let name = cut(other.name(), room.saturating_sub(3));
			add_option(all, at + 1, vec![piece(name, None)]);
		}
		if let Ok(line) = new
			.what()
			.and_then(|what| command::line(&what, new.is_deep, &state.root))
		{
			all.gap();
			all.add(lines_of(&line, Some(Tag::Code), room));
		}
		all.gap();
		all.add(muted(
			"A chat that has the plugin, 0.9.0 or later, appears here by \
			 itself when it is opened.",
		));
		return;
	}
	let named = |chat: &Chat| {
		let name = plain_line(&chat.name);
		let name = if name.is_empty() {
			"a new chat".to_owned()
		} else {
			name
		};
		(plain_line(&chat.app), name)
	};
	match &new.hand {
		Hand::Choosing | Hand::Other => {
			all.add(heading("Hand it to"));
			if new.chats.is_empty() {
				all.add(muted("Looking for open Claude chats…"));
			}
			for (at, chat) in new.chats.iter().take(NUMBERED).enumerate() {
				let (app, name) = named(chat);
				let (state, tag) = if chat.is_busy {
					("at work", Tag::Muted)
				} else {
					("idle", Tag::Answered)
				};
				let app = format!("{:<13}", cut(&app, 12));
				let left = room.saturating_sub(3 + 13 + 9);
				let name = cut(&name, left);
				let gap = " ".repeat(left + 2 - width(&name));
				add_option(
					all,
					at + 1,
					vec![
						piece(app, None),
						piece(name + &gap, Some(Tag::Muted)),
						piece(state, Some(tag)),
					],
				);
			}
			add_option(all, new.numbers(), vec![piece("Another way…", None)]);
			all.gap();
			all.add(muted(
				"Claude asks there for the goal and the models, and has you \
				 confirm before anything runs.",
			));
		}
		Hand::Waiting(chat, _) => {
			let (app, name) = named(chat);
			all.add(heading(&format!("Handed to {app}")));
			all.add([vec![piece(cut(&name, room), Some(Tag::Muted))]]);
			all.gap();
			let left = new.left().unwrap_or_default().as_secs();
			all.lines.push(vec![
				piece("Waiting for the chat to take it…  ", None),
				piece(format!("{left} s"), Some(Tag::Running)),
			]);
			all.gap();
			all.add(muted(
				"If it does not, this is taken back, and nothing starts later \
				 by surprise. x takes it back now.",
			));
		}
		Hand::Taken(chat) => {
			let (app, name) = named(chat);
			let has_it = format!("{app} has it");
			all.add(lines_of(&has_it, Some(Tag::Answered), room));
			all.add([vec![piece(cut(&name, room), Some(Tag::Muted))]]);
			all.gap();
			let words = if chat.is_busy {
				"That chat is at work, and begins with this once it is done. It \
				 then asks for the goal and the models, and has you confirm."
			} else {
				"Go to that chat: it asks for the goal and the models, and has \
				 you confirm."
			};
			all.add(lines_of(words, None, room));
			all.gap();
			all.add(muted("The review shows here once it begins."));
		}
	}
}

/// What to say where the list has no rows.
fn empty_words(state: &State) -> (String, Option<Tag>) {
	match (&state.place, state.review()) {
		(Place::Findings(_), Some(review)) => match &review.written {
			Err(why) => (plain_line(why), Some(Tag::Error)),
			Ok(_) if review.standing() == Standing::Running => {
				("Nothing was found so far.".to_owned(), None)
			}
			Ok(_) => ("Nothing was found.".to_owned(), None),
		},
		_ if state.hidden > 0 => ("Every review is closed.".to_owned(), None),
		_ if state.only.is_some() => (
			"Nothing here was reviewed yet. n starts a review, and a shows all \
			 of the project."
				.to_owned(),
			None,
		),
		_ => (
			"No review was made in this project yet. n starts one.".to_owned(),
			None,
		),
	}
}

/// The lines of the list, those of the selected row, and what a click on some
/// of them does.
fn list_lines(
	state: &State,
	is_side: bool,
	room: usize,
) -> (Vec<Listed>, Range<usize>, Vec<(usize, Press)>) {
	let mut lines: Vec<Listed> = Vec::new();
	let (mut chosen, mut presses) = (0..0, Vec::new());
	if let (Place::Findings(_), Some(review)) = (&state.place, state.review()) {
		lines.extend(asked_lines(state, review, room));
	}
	let head = match state.place {
		Place::Kinds => Some("What should be reviewed?"),
		Place::Picking if state.new.kind == Kind::Code => {
			Some("What should be read?")
		}
		Place::Picking => Some(state.new.kind.name()),
		_ => None,
	};
	if let Some(head) = head {
		let head = vec![piece(format!("  {head}"), Some(Tag::Heading))];
		lines.push((head, None, false));
		lines.push((Vec::new(), None, false));
	}
	let is_dense = matches!(state.place, Place::Picking);
	let mut last = None;
	for (at, row) in state.rows.iter().enumerate() {
		if let Row::Finding(finding) = row {
			let group_of = group(finding);
			if last != Some(group_of) {
				last = Some(group_of);
				let is_in = |row: &&Row| matches!(row, Row::Finding(one) if group(one) == group_of);
				let count = state.rows.iter().filter(is_in).count().to_string();
				let (name, tag) = group_of;
				let head = vec![piece(format!("  {name}"), Some(tag))];
				let count = vec![piece(count, Some(Tag::Muted))];
				lines.push((Vec::new(), None, false));
				let head = with_note(head, count, room);
				lines.extend(head.into_iter().map(|line| (line, None, false)));
			}
		} else if at > 0 && !is_dense {
			lines.push((Vec::new(), None, false));
		}
		let start = lines.len();
		let own = match row {
			Row::Review(review) => review_lines(state, review, room),
			Row::Finding(finding) => finding_lines(finding, room),
			Row::Kind(kind) => kind_lines(state, *kind, at + 1, room),
			Row::File(file) => vec![file_line(file, room)],
			Row::Branch(branch) => vec![branch_line(state, branch, room)],
		};
		lines.extend(own.into_iter().map(|line| (line, Some(at), false)));
		if at == state.selected {
			if state.is_open
				&& !is_side
				&& let Row::Finding(finding) = row
			{
				let summary = plain_line(&finding.summary);
				let name = width(&plain_line(&finding.id)) + 7;
				let beside = room.saturating_sub(name + 1);
				let is_cut = wrap(&summary, beside).len() > LINES_MOST;
				let room = room.saturating_sub(7);
				let code = state.code_of(finding);
				let mut details =
					finding_details(state, finding, Some(code), is_cut, room);
				let first = lines.len();
				let found = details.presses.drain(..);
				presses.extend(found.map(|(at, press)| (first + at, press)));
				lines.extend(details.lines.into_iter().map(|mut line| {
					line.insert(0, piece("   │  ", Some(Tag::Border)));
					(line, Some(at), true)
				}));
			}
			chosen = start..lines.len();
		}
	}
	if state.place == Place::Picking && state.new.kind == Kind::Code {
		let words = "  + picked   - left out   [+] marked by you";
		let line = vec![piece(cut(words, room), Some(Tag::Muted))];
		lines.push((Vec::new(), None, false));
		lines.push((line, None, false));
	}
	if state.hidden > 0 {
		let (count, words) = match state.place {
			Place::Reviews => (state.hidden, "closed"),
			_ => (state.hidden, "dealt with"),
		};
		let more = vec![piece(format!("  {count} {words}"), Some(Tag::Muted))];
		let hint = vec![piece("s shows them", Some(Tag::Muted))];
		lines.push((Vec::new(), None, false));
		let more = with_note(more, hint, room);
		lines.extend(more.into_iter().map(|line| (line, None, false)));
	}
	(lines, chosen, presses)
}

/// Notes where something can be clicked.
fn note_press(places: &mut Places, at: Option<Rect>, press: Press) {
	let Some(at) = at else {
		return;
	};
	match press {
		Press::Number(number) => places.options.push((at, number)),
		Press::Open => {
			let key = KeyEvent::from(KeyCode::Char('o'));
			places.keys.push((at, "o", key));
		}
	}
}

/// Draws the list, with the details of the open row beneath it when they have
/// no place of their own, and notes in `places` what is where.
fn draw_list(part: &mut Part<'_, '_>, state: &State, places: &mut Places) {
	part.clear();
	let (room, height) =
		(usize::from(part.at.width), usize::from(part.at.height));
	places.list = part.at;
	places.rows = vec![None; height];
	places.seen.page = height;
	let is_side = places.seen.is_side;
	let (mut lines, chosen, presses) = list_lines(state, is_side, room);
	if state.rows.is_empty() {
		let (words, mark) = empty_words(state);
		let words = lines_of(&words, mark, room.saturating_sub(3));
		let words = words.into_iter().map(|mut line| {
			line.insert(0, piece("  ", None));
			(line, None, false)
		});
		let at = lines.len() - if state.hidden > 0 { 2 } else { 0 };
		let gap = (Vec::new(), None, false);
		lines.splice(at..at, [gap].into_iter().chain(words));
	}
	// A line of air at the top, as beside it.
	let room_for = height.saturating_sub(1);
	let mut top = state.top().min(lines.len().saturating_sub(room_for));
	if chosen.len() > room_for {
		places.seen.further = chosen.len() - room_for;
		top = chosen.start + state.scroll.min(places.seen.further);
	} else {
		top = top
			.min(chosen.start)
			.max(chosen.end.saturating_sub(room_for));
		// What stands above the first rows is shown with them.
		if chosen.end <= room_for {
			top = 0;
		}
	}
	places.seen.top = top;
	let shown = lines.iter().enumerate().skip(top).take(room_for);
	for (at, (line, row, is_detail)) in shown {
		let y = at - top + 1;
		let is_selected = *row == Some(state.selected) && !is_detail;
		let marks: &[Tag] = if is_selected { &[Tag::Selected] } else { &[] };
		if *is_detail {
			part.area = Tag::Detail;
		}
		part.line(y, line, marks);
		part.area = Tag::List;
		if let Some((_, press)) = presses.iter().find(|(line, _)| *line == at) {
			let text = line[1..].to_vec();
			note_press(places, part.text_at(y, 6, &text), *press);
		}
		// A click on the details is not one on their row, which closes them.
		places.rows[y] = row.filter(|_| !is_detail);
	}
	places.note_asked(state);
}

/// Draws the details beside the list.
fn draw_detail(part: &mut Part<'_, '_>, state: &State, places: &mut Places) {
	part.clear();
	places.detail = Some(part.at);
	let room = usize::from(part.at.width).saturating_sub(3);
	let height = usize::from(part.at.height).saturating_sub(1);
	let details = match state.rows.get(state.selected) {
		_ if state.place == Place::Picking => {
			picking_details(state, true, false, room)
		}
		Some(Row::Kind(kind)) => kind_details(state, *kind, room),
		Some(Row::Review(review)) => review_details(state, review, room),
		Some(Row::Finding(finding)) => {
			let code = state.code_of(finding);
			let within = places.code.is_none().then_some(code);
			finding_details(state, finding, within, true, room)
		}
		_ => match state.review() {
			Some(review) => review_details(state, review, room),
			None => return,
		},
	};
	places.seen.further = details.lines.len().saturating_sub(height);
	let scroll = state.scroll.min(places.seen.further);
	let shown = details.lines.iter().enumerate().skip(scroll).take(height);
	for (at, line) in shown {
		let y = at - scroll + 1;
		if let Some(press) = details.press_at(at) {
			note_press(places, part.text_at(y, 2, line), press);
		}
		let mut line = line.clone();
		line.insert(0, piece("  ", None));
		part.line(y, &line, &[]);
	}
	places.note_asked(state);
}

/// Draws what a new review is of, and who is to do it, beneath the tree, and
/// returns what is left of the place above.
fn draw_beneath(
	frame: &mut Frame<'_>,
	looks: &Looks,
	state: &State,
	at: Rect,
	places: &mut Places,
) -> Rect {
	let room = usize::from(at.width).saturating_sub(3);
	let most = at.height * 3 / 5;
	let mut details = picking_details(state, false, false, room);
	if details.lines.len() >= usize::from(most) {
		details = picking_details(state, false, true, room);
	}
	let lines = u16::try_from(details.lines.len()).unwrap_or(u16::MAX);
	let height = lines.saturating_add(1).min(most);
	let (above, below) = (
		Rect {
			height: at.height - height,
			..at
		},
		Rect {
			y: at.y + at.height - height,
			height,
			..at
		},
	);
	let mut part = Part {
		frame,
		looks,
		area: Tag::Detail,
		at: below,
	};
	part.clear();
	let line = "─".repeat(usize::from(at.width));
	part.line(0, &vec![piece(line, Some(Tag::Border))], &[]);
	let shown = details.lines.iter().enumerate();
	for (at, line) in shown.take(usize::from(height).saturating_sub(1)) {
		if let Some(press) = details.press_at(at) {
			note_press(places, part.text_at(at + 1, 2, line), press);
		}
		let mut line = line.clone();
		line.insert(0, piece("  ", None));
		part.line(at + 1, &line, &[]);
	}
	places.note_asked(state);
	above
}

/// Draws the code of the selected finding across the bottom, beneath a line
/// that meets the one between the parts above at `joint`.
fn draw_code(
	part: &mut Part<'_, '_>,
	state: &State,
	joint: u16,
	places: &mut Places,
) {
	part.clear();
	let wide = usize::from(part.at.width);
	let line: String = (0..part.at.width)
		.map(|x| if x == joint { '┴' } else { '─' })
		.collect();
	part.line(0, &vec![piece(line, Some(Tag::Border))], &[]);
	places.code = Some(part.at);
	let room = wide.saturating_sub(3);
	let Some(finding) = state.finding() else {
		return;
	};
	let set_in = |mut line: Pieces, by: &str| {
		line.insert(0, piece(by, None));
		line
	};
	let Some(place) = place(finding) else {
		let words = "This finding is in no one place.";
		let line = vec![piece(words, Some(Tag::Muted))];
		part.line(1, &set_in(line, "  "), &[]);
		return;
	};
	let head = place_line(&place, room);
	let at = part.text_at(1, 2, &head[..1].to_vec());
	note_press(places, at, Press::Open);
	part.line(1, &set_in(head, "  "), &[]);
	let Some(code) = state.code_of(finding) else {
		return;
	};
	let rows = usize::from(part.at.height).saturating_sub(2);
	places.seen.code = code.from(rows, state.code_from);
	let lines = code_lines(code, rows, state.code_from, room);
	let number = lines.last().and_then(|line| line.first());
	let number = number.filter(|_| code.lines.is_ok());
	let number = 1 + number.map_or(0, |(text, _)| width(text));
	let below = Rect {
		y: part.at.y + 2.min(part.at.height),
		height: part.at.height.saturating_sub(2),
		..part.at
	};
	let number = u16::try_from(number).unwrap_or(u16::MAX);
	places.code_text = Some(set_in_part(below, number));
	for (y, line) in lines.into_iter().take(rows).enumerate() {
		// The mark stands out to the left of the numbers.
		part.line(y + 2, &set_in(line, " "), &[]);
	}
}

/// What a field shows: what it is for, its lines, and where in
/// them the next character goes, as line and column.
struct Typed {
	/// What it is for.
	head: String,
	/// What is typed.
	lines: Vec<String>,
	/// Where the place is; `None` for a question, which is not typed in.
	at: Option<(usize, usize)>,
}

/// What to show of the field or the question that has the keyboard.
fn field_box(mode: &Mode, room: usize) -> Option<Typed> {
	let asked = |words: String| Typed {
		head: String::new(),
		lines: wrap(&words, room),
		at: None,
	};
	match mode {
		Mode::List | Mode::Help | Mode::Sums => None,
		Mode::Asking(question, review) => {
			let name = cut(&plain_line(review.asked()), 80);
			Some(asked(match question {
				Question::Delete => format!(
					"Delete the review \"{name}\", with its findings and its \
					 report? This cannot be undone."
				),
				Question::End => format!(
					"End the review \"{name}\" as failed? What was found \
					 stays."
				),
			}))
		}
		Mode::Writing(about, verdict, field) => {
			let id = plain_line(&about.finding.id);
			let head =
				format!("{id}: {}. {}", verdict.name(), verdict.question());
			let (lines, at) = field.lines(room);
			Some(Typed {
				head,
				lines,
				at: Some(at),
			})
		}
	}
}

/// Draws the field or question at the bottom of `at`, and returns what is left
/// of it above.
fn draw_field(
	frame: &mut Frame<'_>,
	looks: &Looks,
	state: &State,
	at: Rect,
	laid: &mut Laid,
) -> Rect {
	let room = usize::from(at.width).saturating_sub(2).max(1);
	let Some(shown) = field_box(&state.mode, room) else {
		return at;
	};
	let is_typed = shown.at.is_some();
	let last = shown.at.map_or(0, |(line, _)| line + 1);
	let lines = shown.lines.len().max(last);
	let head = usize::from(is_typed);
	let most = (usize::from(at.height) * 2 / 3).max(head + 1);
	let height = (lines + head).min(most);
	let height = u16::try_from(height).unwrap_or(at.height).min(at.height);
	let (above, below) = (
		Rect {
			height: at.height - height,
			..at
		},
		Rect {
			y: at.y + at.height - height,
			height,
			..at
		},
	);
	let mut part = Part {
		frame,
		looks,
		area: Tag::Field,
		at: below,
	};
	part.clear();
	if is_typed {
		let head = cut(&format!(" {}", shown.head), room + 1);
		part.line(0, &vec![piece(head, Some(Tag::Heading))], &[]);
	}
	let fits = usize::from(height).saturating_sub(head);
	let line = shown.at.map_or(0, |(line, _)| line);
	let top = (line + 1).saturating_sub(fits);
	for (y, text) in shown.lines.iter().skip(top).take(fits).enumerate() {
		let line = vec![piece(" ", None), piece(text.as_str(), None)];
		part.line(y + head, &line, &[]);
	}
	if is_typed {
		let head = u16::try_from(head).unwrap_or(0).min(height);
		*laid = Laid {
			area: Rect {
				y: below.y + head,
				height: height - head,
				..below
			},
			left: below.x + 1,
			top,
			room,
		};
	}
	if let Some((line, column)) = shown.at
		&& let Some(row) = part.row((line + head).saturating_sub(top))
	{
		let x = u16::try_from(column + 1).unwrap_or(0).min(row.width - 1);
		frame.set_cursor_position(Position::new(row.x + x, row.y));
	}
	above
}

/// What there is to tell the person: what their last key came to, or else what
/// is wrong with their settings.
fn notices(
	state: &State,
	mistakes: &[Mistake],
	room: usize,
) -> Vec<(String, Option<Tag>)> {
	if let Some((words, is_error)) = &state.notice {
		let mark = is_error.then_some(Tag::Error);
		let lines = wrap(&plain(words), room);
		return lines.into_iter().take(3).map(|line| (line, mark)).collect();
	}
	let Some(first) = mistakes.first() else {
		return Vec::new();
	};
	let more = match mistakes.len() - 1 {
		0 => String::new(),
		more => format!(" (and {more} more)"),
	};
	let lines = wrap(&format!("{first}{more}"), room);
	let marked = |line| (line, Some(Tag::Error));
	lines.into_iter().take(3).map(marked).collect()
}

/// Draws the whole view into this part of the window, and says what is where.
pub(crate) fn draw(
	frame: &mut Frame<'_>,
	all: Rect,
	state: &State,
	looks: &Looks,
	mistakes: &[Mistake],
) -> Places {
	let mut places = Places::default();
	if all.width < SMALLEST.0 || all.height < SMALLEST.1 {
		let words = "Too small to show the reviews";
		frame.render_widget(Line::raw(words), all);
		return places;
	}
	let row = |y: u16, height: u16| Rect { y, height, ..all };
	let mut part =
		|area: Tag, at: Rect, draw: &mut dyn FnMut(&mut Part<'_, '_>)| {
			draw(&mut Part {
				frame,
				looks,
				area,
				at,
			});
		};
	places.seen.is_side = state.is_side.unwrap_or(match looks.layout {
		Layout::Auto => all.width >= SIDE_FROM,
		Layout::Side => true,
		Layout::Stacked => false,
	});
	part(Tag::Top, row(all.y, 1), &mut |part| {
		draw_top(part, state, &mut places)
	});
	let bottom = all.y + all.height - 1;
	part(Tag::Keys, row(bottom, 1), &mut |part| {
		draw_keys(part, state, &mut places);
	});
	let room = usize::from(all.width) - 2;
	let told = notices(state, mistakes, room);
	let told_height = u16::try_from(told.len()).unwrap_or(0);
	let body = row(all.y + 1, all.height - 2 - told_height);
	let told_at = row(body.y + body.height, told_height);
	part(Tag::List, told_at, &mut |part| {
		part.clear();
		for (y, (text, mark)) in told.iter().enumerate() {
			let line = vec![piece(" ", None), piece(text.as_str(), *mark)];
			part.line(y, &line, &[]);
		}
	});
	if state.mode == Mode::Help {
		part(Tag::List, body, &mut |part| draw_help(part, state));
		return places;
	}
	if state.mode == Mode::Sums {
		part(Tag::List, body, &mut |part| {
			places.seen.sums = draw_sums(part, state);
		});
		return places;
	}
	if !places.seen.is_side {
		let mut body =
			draw_field(frame, looks, state, body, &mut places.seen.field);
		if state.place == Place::Picking {
			body = draw_beneath(frame, looks, state, body, &mut places);
		}
		let mut part = Part {
			frame,
			looks,
			area: Tag::List,
			at: body,
		};
		draw_list(&mut part, state, &mut places);
		return places;
	}
	let list_wide = all.width * 9 / 20;
	let mut body = body;
	if all.height >= CODE_FROM && state.finding().is_some() {
		let height = (all.height / 3).max(CODE_LEAST);
		body.height -= height;
		let at = row(body.y + body.height, height);
		part(Tag::Detail, at, &mut |part| {
			draw_code(part, state, list_wide, &mut places);
		});
	}
	let list = Rect {
		width: list_wide,
		..body
	};
	let line = Rect {
		x: list.x + list.width,
		width: 1,
		..body
	};
	let beside = Rect {
		x: line.x + 1,
		width: all.width - list.width - 1,
		..body
	};
	part(Tag::List, list, &mut |part| {
		draw_list(part, state, &mut places)
	});
	part(Tag::List, line, &mut |part| {
		part.clear();
		for y in 0..usize::from(part.at.height) {
			part.line(y, &vec![piece("│", Some(Tag::Border))], &[]);
		}
	});
	let beside =
		draw_field(frame, looks, state, beside, &mut places.seen.field);
	let mut part = Part {
		frame,
		looks,
		area: Tag::Detail,
		at: beside,
	};
	draw_detail(&mut part, state, &mut places);
	places
}

#[cfg(test)]
mod tests {
	use std::rc::Rc;

	use jiff::tz::TimeZone;
	use ratatui::{
		Terminal, backend::TestBackend, buffer::Buffer, style::Color,
	};

	use crate::{
		pair::Pair,
		run::FollowUp,
		run::{Conclusion, DimensionReviewer, Exact},
		second::Earlier,
	};

	use super::{
		super::{
			new::{Change, Size},
			reviews::made::{dealt, finding, review, saying, with},
		},
		*,
	};

	/// The newest review of the tests, which runs.
	const RUNNING: &str = "20261224T091200Z-aaa";
	/// One with findings.
	const OPEN: &str = "20261223T224800Z-bbb";

	/// The file of the tests' findings.
	const PLACE: &str = "src/checkout/charge.ts";

	/// What is in it.
	const CHARGE: &str = "\
export async function charge(card: Card, order: Order) {
  // Banks time out now and then, so this tries again.
  if (order.total === 0) return refund(order)
  const id = newKey()
  for (let n = 0; n < TRIES; n++) {
\tconst paid = await bank.charge(card, newKey())
    if (paid.ok) return paid
    await pause(n)
  }
  throw new Error('no answer')
}
";

	/// The findings of the mockups.
	fn findings() -> Vec<Finding> {
		let lost = "The bank takes the charge, but its answer is lost on the \
		            way. The loop tries again with a new key, so the bank sees \
		            a new charge and takes the money twice.";
		let first = Finding {
			line: 6,
			failure_scenario: lost.to_owned(),
			also_at: vec!["src/checkout/refund.ts:18 - the same loop".into()],
			..finding("F1", "high", "A retry charges the card a second time")
		};
		vec![
			first,
			finding("F4", "high", "A refund of 0 is sent to the bank"),
			finding(
				"F2",
				"medium",
				"A lost reply leaves the order unpaid, and nothing tells the \
				 person who paid that it will be looked at by hand tomorrow",
			),
			finding("F3", "low", "The amount is logged in cents as dollars"),
			dealt(
				finding("F5", "low", "A closed cart can still be paid"),
				"fixed",
				"The cart is locked first.",
			),
			dealt(
				finding("F6", "medium", "No test covers a declined card"),
				"deferred",
				"Issue #218",
			),
		]
	}

	/// The reviews of the mockups.
	fn reviews() -> Vec<Rc<Review>> {
		let twice = finding("D1-F1", "high", "A refund runs twice");
		let running = with(review(RUNNING, vec![twice]), |facts| {
			facts.state = "running".to_owned();
			facts.goal = "Refunds never exceed what was paid".to_owned();
		});
		let settled = vec![dealt(finding("F1", "low", "x"), "fixed", "")];
		let settled = with(review("20261223T162000Z-ccc", settled), |facts| {
			facts.goal = String::new();
		});
		let failed = with(review("20261222T110500Z-ddd", vec![]), |facts| {
			facts.state = "failed".to_owned();
			facts.goal = "src/billing as it stands".to_owned();
		});
		let closed = with(review("20261221T143100Z-eee", vec![]), |facts| {
			facts.is_closed = true;
			facts.goal = "A guest can pay without an account".to_owned();
		});
		let mut broken = review("20261220T143100Z-fff", vec![]);
		broken.written = Err("findings.jsonl line 1: bad".to_owned());
		let open = review(OPEN, findings());
		[running, open, settled, failed, closed, broken]
			.map(Rc::new)
			.to_vec()
	}

	/// A view of them, some minutes after the newest began.
	fn state() -> State {
		let now = time::began("20261224T091600Z-x").expect("it is a time");
		let mut state =
			State::new("/work/harbor-app".into(), now, TimeZone::UTC);
		state.take(reviews());
		state
	}

	/// The view at the findings of the review that has some.
	fn at_findings() -> State {
		let mut state = state();
		state.go_to(OPEN.to_owned());
		let code = Code::made(PLACE, 6, CHARGE);
		state.show_code(Some(Rc::new(code)));
		state
	}

	/// Presses keys, each after a drawing, as a person would.
	fn press(state: &mut State, wide: u16, high: u16, keys: &str) {
		for key in keys.chars() {
			let (_, places) = drawn(state, wide, high);
			state.saw(places.seen);
			let code = match key {
				'\n' => KeyCode::Enter,
				key => KeyCode::Char(key),
			};
			let _ = state.key(KeyEvent::from(code));
		}
	}

	/// The screen as drawn, and where things are on it.
	fn drawn(state: &State, wide: u16, high: u16) -> (Buffer, Places) {
		drawn_in(state, &Looks::default(), wide, high)
	}

	/// The same in some looks.
	fn drawn_in(
		state: &State,
		looks: &Looks,
		wide: u16,
		high: u16,
	) -> (Buffer, Places) {
		let mut terminal =
			Terminal::new(TestBackend::new(wide, high)).expect("it is made");
		let mut places = Places::default();
		terminal
			.draw(|frame| places = draw(frame, frame.area(), state, looks, &[]))
			.expect("it is drawn");
		(terminal.backend().buffer().clone(), places)
	}

	/// The text of a screen, without the spaces at the ends of its lines.
	fn text(buffer: &Buffer) -> String {
		let area = buffer.area;
		let line = |y| {
			let line: String =
				(0..area.width).map(|x| buffer[(x, y)].symbol()).collect();
			line.trim_end().to_owned()
		};
		let lines: Vec<String> = (0..area.height).map(line).collect();
		lines.join("\n")
	}

	/// What a screen shows.
	fn shown(state: &State, wide: u16, high: u16) -> String {
		text(&drawn(state, wide, high).0)
	}

	/// Whether a screen has these lines, one beneath the other, in this order.
	#[track_caller]
	fn assert_lines(screen: &str, lines: &[&str]) {
		let mut rest = screen.lines();
		for line in lines {
			assert!(
				rest.any(|one| one.contains(line)),
				"no {line:?} there:\n{screen}"
			);
		}
	}

	/// Where the work stands is seen without opening anything.
	#[test]
	fn the_reviews_say_where_each_one_stands() {
		let screen = shown(&state(), 112, 30);
		assert_lines(
			&screen,
			&[
				"4 open  1 running",
				"◐ Refunds never exceed what was paid",
				"Dec 24, 9:12 AM · running, 1 found",
				"● An order is charged exactly once",
				"Dec 23, 10:48 PM · 4 open, 2 done",
				"✓ the branch checkout-retry against main",
				"all dealt with, 1 done",
				"✗ src/billing as it stands",
				"· failed",
				"■ A guest can pay without an account",
				"· closed",
				"! 20261220T143100Z-fff",
				"· cannot be read",
				"enter open   n new review   $ costs   s hide closed",
			],
		);
		assert_lines(
			&screen,
			&[
				"running  for 4 minutes",
				"Refunds never exceed what was paid",
				"This fills in by itself.",
				"Found so far",
				"● D1-F1  A refund runs twice",
				"Checked so far",
				"✓ test gaps",
			],
		);
	}

	/// A review whose chat was closed would else seem to run for good.
	#[test]
	fn a_review_that_stopped_says_so() {
		let mut state = state();
		state.now += Duration::from_secs(20 * 60);
		let screen = shown(&state, 112, 30);
		assert_lines(
			&screen,
			&[
				"4 open",
				"nothing new for 24 minutes",
				"x ends it",
				"x end it",
			],
		);
		assert!(!screen.contains("1 running"), "{screen}");
		press(&mut state, 112, 30, "x");
		let screen = shown(&state, 112, 30);
		assert_lines(
			&screen,
			&[
				"End the review \"Refunds never exceed what was paid\"",
				"y end it",
			],
		);
	}

	/// All that is needed to decide is on one screen.
	#[test]
	fn a_finding_is_read_beside_the_list_with_its_code_beneath() {
		let (buffer, places) = drawn(&at_findings(), 112, 30);
		assert_lines(
			&text(&buffer),
			&[
				" Reviews  harbor-app › Dec 23, 10:48 PM",
				"An order is charged exactly once                │  F1  high",
				"│  A retry charges the card a second time",
				"● F1  A retry charges the card a second time   │  The bank",
				"Medium                                        1 │",
				"and nothing tells the person who paid t… │",
				"2 dealt with                       s shows them │  1  Fixed",
				"──┴──",
				"  src/checkout/charge.ts:6   o opens it",
				"  5   for (let n = 0; n < TRIES; n++) {",
				" ▸6     const paid = await bank.charge(card, newKey())",
				"1-3 decide   o open in editor   esc all reviews   n new review",
			],
		);
		assert_eq!(places.code, Some(Rect::new(0, 19, 112, 10)));
		let numbers: Vec<usize> =
			places.options.iter().map(|(_, number)| *number).collect();
		assert_eq!(numbers, [1, 2, 3]);
	}

	/// Where there is little height, or no width, the code comes with the
	/// rest.
	#[test]
	fn the_code_is_among_the_details_where_it_has_no_room_of_its_own() {
		let (buffer, places) = drawn(&at_findings(), 112, 23);
		assert_eq!(places.code, None);
		let within = [
			"src/checkout/charge.ts:6   o opens it",
			" 5   for (let n",
			"▸6     const paid",
			"The bank takes",
		];
		assert_lines(&text(&buffer), &within);
		let mut state = at_findings();
		press(&mut state, 56, 38, "\n");
		let (buffer, places) = drawn(&state, 56, 38);
		assert_eq!(places.code, None);
		let mut lines = vec!["● F1  A retry", "│  F1  high, confirmed"];
		lines.extend(within);
		lines.extend(["│  1  Fixed", "● F4  A refund"]);
		assert_lines(&text(&buffer), &lines);
		assert_eq!(places.options.len(), 3);
	}

	/// A long summary is cut in the list, and never lost.
	#[test]
	fn the_details_have_the_whole_summary() {
		for (wide, keys) in [(112, "jj"), (56, "jj\n")] {
			let mut state = at_findings();
			press(&mut state, wide, 38, keys);
			let screen = shown(&state, wide, 38);
			assert_lines(&screen, &["tomorrow"]);
		}
	}

	/// What became of a finding is said before what it was.
	#[test]
	fn what_is_dealt_with_says_how() {
		let mut state = at_findings();
		press(&mut state, 112, 30, "sjjjjj");
		assert_lines(&shown(&state, 112, 30), &["s hide done"]);
		assert_lines(
			&shown(&state, 112, 30),
			&[
				"F6  medium",
				"Later",
				"Issue #218",
				"The answer is lost",
				"4  Open it again",
			],
		);
	}

	/// Whether it can go in, and what nobody looked at, come before the rest.
	#[test]
	fn a_review_says_what_its_reviewer_concluded() {
		let mut state = state();
		let review = saying(review(OPEN, findings()), "ready_after", &["F1"]);
		state.take(vec![Rc::new(review)]);
		assert_lines(
			&shown(&state, 112, 44),
			&[
				"Ready after F1 (open), F4 (open)",
				"Money can be taken twice.",
				"Found",
				"Not checked",
				"a reinstall while it runs",
				"could not be run: there is no Windows",
			],
		);
		// With no room for the details, its head still says it.
		press(&mut state, 56, 44, "\n");
		assert_lines(
			&shown(&state, 56, 44),
			&["Ready after F1 (open), F4 (open)", "1 not checked", "High"],
		);
	}

	/// How hard its reviewer thought tells how far to trust it.
	#[test]
	fn a_review_says_what_it_was_done_with() {
		let mut state = state();
		let review = with(review(OPEN, vec![]), |facts| {
			facts.reviewer_model = "opus".to_owned();
			facts.reviewer_effort = "high".to_owned();
			facts.is_by_session = true;
		});
		state.take(vec![Rc::new(review)]);
		assert_lines(
			&shown(&state, 112, 44),
			&["opus at high effort, started by a session"],
		);
	}

	/// Reviews of several worktrees are told apart by what is checked out
	/// there; of one alone it need not be said.
	#[test]
	fn a_review_says_which_worktree_it_is_of() {
		let of = |id: &str, branch: &str, worktree: &str| {
			let review = with(review(id, vec![]), |facts| {
				facts.branch = branch.to_owned();
				facts.worktree = worktree.to_owned();
			});
			Rc::new(review)
		};
		let mut state = state();
		state.worktrees = vec!["/work/harbor-app".into(), "/work/w".into()];
		let main = of(OPEN, "trunk", "");
		state.take(vec![Rc::clone(&main)]);
		assert!(!shown(&state, 112, 44).contains("trunk"));
		state.take(vec![
			of(RUNNING, "feature-w", "/work/w"),
			main,
			of("20260101T000000Z-old", "", "/work/gone"),
		]);
		let screen = shown(&state, 112, 44);
		for words in ["feature-w", "trunk", "gone (removed)"] {
			assert!(screen.contains(words), "{words}: {screen}");
		}
	}

	/// What was there before the change is named as that, and what somebody did
	/// about a gap stands beside it.
	#[test]
	fn older_defects_and_gaps_stand_apart() {
		let mut state = state();
		let first = finding("F1", "low", "it is slow");
		let mut older = finding("F2", "high", "it loses data");
		older.is_older = true;
		older.was = vec![finding("F2", "low", "it may lose data")];
		let all = vec![first, older];
		let mut review = saying(review(OPEN, all), "ready", &[]);
		let written = review.written.as_mut().expect("it is read");
		written.followed = vec![FollowUp {
			gap: "N1".into(),
			resolution: "tried by hand".into(),
			command: String::new(),
			showed: String::new(),
		}];
		state.take(vec![Rc::new(review)]);
		let screen = shown(&state, 112, 44);
		assert_lines(
			&screen,
			&["Ready", "it is slow", "it loses data", "N1 a reinstall"],
		);
		assert!(screen.contains("Followed up: tried by hand"), "{screen}");
		assert!(!screen.contains("1 not checked"), "{screen}");
		press(&mut state, 112, 44, "\nj");
		let screen = shown(&state, 112, 44);
		for words in [
			"1 low  1 older",
			"Older than the change",
			"high, confirmed, older than the change",
			"At first it said",
			"it may lose data",
		] {
			assert!(screen.contains(words), "{words}: {screen}");
		}
	}

	/// Two reviews of the same stand side by side in either.
	#[test]
	fn two_reviews_are_shown_side_by_side() {
		let mut state = state();
		let pair = |other: &str, same: (&str, &str)| Pair {
			other: other.to_owned(),
			same: Some(vec![(same.0.into(), same.1.into())]),
			seen: Some(false),
			is_joined: false,
		};
		let made = |id: &str, model: &str, pair: Pair, all: Vec<Finding>| {
			let mut review = review(id, all);
			let written = review.written.as_mut().expect("it is read");
			model.clone_into(&mut written.facts.reviewer_model);
			written.facts.pair = Some(pair);
			Rc::new(review)
		};
		let (one, two) = ("20260102T000000Z-b", "20260102T000001Z-b");
		state.reviews = vec![
			made(
				one,
				"opus",
				pair(two, ("F1", "F2")),
				vec![finding("F1", "high", "it loses data")],
			),
			made(
				two,
				"sonnet",
				pair(one, ("F2", "F1")),
				vec![
					finding("F1", "low", "it is slow"),
					finding("F2", "high", "data goes missing"),
				],
			),
		];
		state.regather();
		let screen = shown(&state, 130, 44);
		for words in [
			"Two reviews",
			"1 found by both, 0 only by opus, 1 only by sonnet",
			"F2, F1 here  data goes missing",
			"F1, only there  it is slow",
			"Neither came across",
		] {
			assert!(screen.contains(words), "{words}: {screen}");
		}
		assert!(!screen.contains("was asked"), "{screen}");
		let mut other = (*state.reviews[1]).clone();
		let written = other.written.as_mut().expect("it is read");
		written.facts.goal = "Nothing is lost.".into();
		let old = std::mem::replace(&mut state.reviews[1], Rc::new(other));
		state.regather();
		let screen = shown(&state, 130, 44);
		for words in [
			"opus was asked: An order is charged exactly once",
			"sonnet was asked: Nothing is lost.",
		] {
			assert!(screen.contains(words), "{words}: {screen}");
		}
		state.reviews[1] = old;
		// Until somebody compared them nobody knows that it is only there.
		let mut early = (*state.reviews[0]).clone();
		let written = early.written.as_mut().expect("it is read");
		let pair = written.facts.pair.as_mut().expect("it is one of two");
		pair.same = None;
		state.reviews[0] = Rc::new(early);
		state.regather();
		let screen = shown(&state, 130, 44);
		assert!(screen.contains("F1, there  it is slow"), "{screen}");
		assert!(!screen.contains("only there"), "{screen}");
	}

	/// What an earlier review found stands before what this one did.
	#[test]
	fn earlier_findings_are_told_with_what_became_of_them() {
		let mut state = state();
		let mut review = (*state.reviews[0]).clone();
		let written = review.written.as_mut().expect("it is read");
		let one = |id: &str, says: &str| Earlier {
			id: id.into(),
			severity: "high".into(),
			summary: "loses data".into(),
			says: says.into(),
			why: String::new(),
		};
		written.earlier = Some(vec![
			one("F1", "gone"),
			one("F2", "still_there"),
			one("F3", ""),
		]);
		state.reviews[0] = Rc::new(review);
		state.regather();
		let screen = shown(&state, 120, 40);
		for words in [
			"Found by an earlier review",
			"gone: F1 loses data",
			"still there: F2 loses data",
			"unanswered: F3 loses data",
		] {
			assert!(screen.contains(words), "{words}: {screen}");
		}
	}

	/// The table is there in a narrow terminal too, with less in it.
	#[test]
	fn what_reviews_cost_is_a_table() {
		let mut state = state();
		press(&mut state, 112, 44, "$");
		let screen = shown(&state, 112, 44);
		for words in ["at list prices", "By model", "time each", "not recorded"]
		{
			assert!(screen.contains(words), "{words}: {screen}");
		}
		let narrow = shown(&state, 60, 24);
		assert!(narrow.contains("By model"), "{narrow}");
		assert!(!narrow.contains("time each"), "{narrow}");
		// Where it does not fit it says so, and scrolls to its end and back.
		let last = "discount is not in it";
		let short = shown(&state, 60, 10);
		assert!(
			short.contains("more line") && !short.contains(last),
			"{short}"
		);
		press(&mut state, 60, 10, "jjjjjjjjjjjjjjjjjjjj");
		let short = shown(&state, 60, 10);
		assert!(short.contains(last), "{short}");
		assert!(!short.contains("more line"), "{short}");
		// It went no further than its end, so one step back shows at once.
		press(&mut state, 60, 10, "k");
		assert!(shown(&state, 60, 10).contains("more line"));
		press(&mut state, 60, 10, "kkkkkkkkkkkkkkkkkkkk");
		assert!(shown(&state, 60, 10).contains("at list prices"));
		press(&mut state, 112, 44, "x");
		assert_eq!(state.mode, Mode::List);
	}

	/// Whoever acts on the findings is to know that the code is another now.
	#[test]
	fn a_worktree_that_moved_on_is_told_before_the_conclusion() {
		let mut state = state();
		let words = "The worktree has moved on since: 1 file differs.";
		let said = saying(review(OPEN, vec![]), "ready", &[]);
		let review = with(said, |facts| {
			facts.exact = Some(Exact {
				kind: "staged".to_owned(),
				commit: String::new(),
				head: String::new(),
				tree: "ab".to_owned(),
				base: "cd".to_owned(),
				paths: Vec::new(),
				is_held: true,
				moved_on: words.to_owned(),
			});
		});
		state.take(vec![Rc::new(review)]);
		let screen = shown(&state, 112, 44);
		let at = |words: &str| screen.find(words).expect("it is shown");
		assert!(at("The worktree has moved on") < at("Ready"), "{screen}");
	}

	/// It is said once the review is over, and nothing of it for a review from
	/// before that was asked.
	#[test]
	fn no_conclusion_is_shown_too_early_or_made_up() {
		let mut state = state();
		assert!(!shown(&state, 112, 44).contains("eady"));
		let running =
			with(saying(review(RUNNING, vec![]), "ready", &[]), |facts| {
				facts.state = "running".to_owned()
			});
		state.take(vec![Rc::new(running)]);
		let screen = shown(&state, 112, 44);
		assert!(!screen.contains("Ready"), "{screen}");
		assert_lines(&screen, &["Not checked so far"]);
		let mut lost = saying(review(OPEN, vec![]), "ready", &[]);
		if let Ok(written) = &mut lost.written {
			written.conclusions = Err("conclusions.jsonl line 1: bad".into());
		}
		state.take(vec![Rc::new(lost)]);
		assert_lines(&shown(&state, 112, 44), &["conclusions.jsonl line 1"]);
	}

	/// What was not reviewed is named with what was not checked.
	#[test]
	fn a_dimension_that_failed_is_named() {
		let mut state = state();
		let review = saying(review(OPEN, vec![]), "ready", &[]);
		let review = with(review, |facts| {
			facts.dimension_reviewers = vec![DimensionReviewer {
				id: "D2".to_owned(),
				dimension: "test-gaps".to_owned(),
				is_failed: true,
			}];
		});
		state.take(vec![Rc::new(review)]);
		assert_lines(
			&shown(&state, 112, 44),
			&[
				"No conclusion for the whole: D2 did not finish",
				"Not checked",
				"test-gaps",
				"its reviewer (D2) did not finish",
			],
		);
	}

	/// Of several reviewers one may see it otherwise, and is named.
	#[test]
	fn each_reviewer_says_why() {
		let mut state = state();
		let mut review = with(review(OPEN, findings()), |facts| {
			let named = ["D1", "D2"].map(|id| DimensionReviewer {
				id: id.to_owned(),
				dimension: "test-gaps".to_owned(),
				is_failed: false,
			});
			facts.dimension_reviewers = named.to_vec();
		});
		if let Ok(written) = &mut review.written {
			let said = [("D2", "not_yet", ""), ("D1", "ready_after", "F1")];
			let said = said.map(|(who, says, after)| Conclusion {
				reviewer: who.to_owned(),
				says: says.to_owned(),
				after: after.split_whitespace().map(str::to_owned).collect(),
				why: "It fails.".to_owned(),
			});
			written.conclusions = Ok(Some(said.to_vec()));
		}
		state.take(vec![Rc::new(review)]);
		assert_lines(
			&shown(&state, 112, 44),
			&[
				"Not yet",
				"D1: ready after F1. It fails.",
				"D2: not yet. It fails.",
			],
		);
	}

	/// Two people may weigh a finding differently, and one may have shown why.
	#[test]
	fn a_finding_says_who_rated_it_and_what_settled_it() {
		let settled = Finding {
			own_severity: "low".to_owned(),
			settled_command: "npm test charge".to_owned(),
			settled_showed: "one charge".to_owned(),
			..dealt(finding("F1", "high", "x"), "fixed", "One key.")
		};
		let mut state = state();
		let review = with(review(OPEN, vec![settled]), |facts| {
			facts.marks_verified = true;
		});
		state.take(vec![Rc::new(review)]);
		state.go_to(OPEN.to_owned());
		press(&mut state, 112, 44, "s");
		assert_lines(
			&shown(&state, 112, 44),
			&[
				"F1  high, rated low since, confirmed, not verified",
				"One key.",
				"npm test charge",
				"one charge",
			],
		);
	}

	/// The words are typed where the person was reading.
	#[test]
	fn a_field_says_what_it_is_for() {
		let mut state = at_findings();
		press(&mut state, 112, 30, "2by design");
		assert_lines(
			&shown(&state, 112, 30),
			&[
				"F1: Not a defect. Why is it none?",
				" by design",
				"──┴──",
				"enter save",
			],
		);
	}

	/// The file is as it is now, which may be any way.
	#[test]
	fn code_that_cannot_be_shown_says_why() {
		let mut state = at_findings();
		for (code, words) in [
			(Code::none(PLACE, 6), "charge.ts is not there."),
			(
				Code::made(PLACE, 6, "x\ny"),
				"The file has only 2 lines now.",
			),
			(Code::made(PLACE, 6, "x"), "The file has only 1 line now."),
		] {
			state.show_code(Some(Rc::new(code)));
			assert_lines(&shown(&state, 112, 30), &[words]);
		}
		let nowhere = Finding {
			file: String::new(),
			..finding("F1", "high", "one")
		};
		state.take(vec![Rc::new(review(OPEN, vec![nowhere]))]);
		state.show_code(None);
		let screen = shown(&state, 112, 30);
		assert_lines(&screen, &["This finding is in no one place."]);
		assert!(!screen.contains("o open in editor"), "{screen}");
	}

	/// A click does what is under it, and what it opens is where it says.
	#[test]
	fn what_can_be_clicked_is_where_it_is_drawn() {
		for (wide, keys) in [(112, ""), (56, "\n")] {
			let mut state = at_findings();
			press(&mut state, wide, 38, keys);
			let (buffer, places) = drawn(&state, wide, 38);
			let at = |rect: &Rect| -> String {
				(rect.x..rect.right())
					.map(|x| buffer[(x, rect.y)].symbol())
					.collect()
			};
			assert!(at(&places.options[1].0).starts_with("2  Not a defect"));
			let opens = places.keys.iter().find(|(_, words, _)| *words == "o");
			let (rect, ..) = opens.expect("the place is there");
			assert!(at(rect).starts_with("src/checkout/charge.ts:6"));
			assert_eq!(at(&places.trail[0]), "harbor-app");
			assert_eq!(at(&places.trail[1]), "Dec 23, 10:48 PM");
			for (y, row) in places.rows.iter().enumerate() {
				let Some(Row::Finding(one)) = row.map(|row| &state.rows[row])
				else {
					continue;
				};
				let y = places.list.y + u16::try_from(y).expect("it fits");
				let is_first = at(&Rect::new(0, y, 9, 1)).contains(&one.id);
				let is_next = at(&Rect::new(0, y, 9, 1)).trim().is_empty();
				assert!(is_first || is_next, "{}", one.id);
			}
		}
	}

	/// Each tag that a person sets is seen somewhere.
	#[test]
	fn every_tag_colors_something() {
		let names = [
			"top", "list", "detail", "field", "keys", "border", "heading",
			"muted", "code", "cited", "place", "high", "medium", "low",
			"running", "done", "answered", "error", "selected", "picked",
			"excluded",
		];
		for name in names {
			let source = format!(
				"[colors]\n{name} = {{ text = \"#010203\", \
				 background = \"#040506\" }}"
			);
			let (looks, mistakes) = Looks::read(&source, true);
			assert_eq!(mistakes, [], "{name}");
			let mut writing = at_findings();
			press(&mut writing, 112, 30, "s1");
			let is_seen = |state: &State| {
				let (buffer, _) = drawn_in(state, &looks, 112, 30);
				let color = Color::Rgb(1, 2, 3);
				buffer.content.iter().any(|cell| cell.fg == color)
			};
			let all = [state(), writing, at_tree()];
			assert!(all.iter().any(is_seen), "{name}");
		}
	}

	/// A pane is dragged through every size, and any text may come.
	#[test]
	fn no_size_and_no_text_breaks_it() {
		let mut odd = finding("F\u{1b}[2J1", "high", "支払い\u{202e}\nx\u{7}");
		odd.file = "a\u{1b}]0;x\u{7}.rs".to_owned();
		odd.failure_scenario = "e\u{301}".repeat(300);
		odd.also_at = vec![String::new()];
		let mut states = vec![state(), at_findings(), at_findings(), state()];
		press(&mut states[1], 112, 30, "1words");
		states[2].take(vec![Rc::new(review(OPEN, vec![odd]))]);
		press(&mut states[2], 56, 38, "\n");
		press(&mut states[3], 112, 30, "jjjjx");
		let mut empty = state();
		empty.take(Vec::new());
		let mut nothing = state();
		nothing.go_to("20261222T110500Z-ddd".to_owned());
		let mut help = state();
		help.mode = Mode::Help;
		let mut other = at_tree();
		press(&mut other, 112, 30, "3");
		states.extend([empty, nothing, help, at_kinds(), at_tree(), other]);
		for state in &states {
			for wide in (1..130).step_by(12) {
				for high in (1..12).chain([19, 23, 24, 25, 44]) {
					let (buffer, _) = drawn(state, wide, high);
					let screen = text(&buffer);
					assert!(!screen.contains(['\u{1b}', '\u{202e}', '\u{7}']));
				}
			}
		}
	}

	/// A chat of the mockups.
	fn chat(id: &str, app: &str, name: &str, is_busy: bool) -> Chat {
		Chat {
			id: id.to_owned(),
			app: app.to_owned(),
			name: name.to_owned(),
			is_busy,
		}
	}

	/// A view at the kinds of new review, with what git said.
	fn at_kinds() -> State {
		let touched = |path: &str, lines| Touched {
			path: path.to_owned(),
			lines,
		};
		let since = Change {
			files: vec![
				touched("src/checkout/charge.ts", Some((38, 12))),
				touched("docs/payments.md", None),
			],
			commits: 4,
		};
		let uncommitted = Change {
			files: Vec::new(),
			commits: 0,
		};
		let mut state = state();
		press(&mut state, 112, 30, "n");
		state.new.changes = Some(Some(Changes {
			branch: Some("checkout-retry".to_owned()),
			base: Some("main".to_owned()),
			since: Ok(since),
			uncommitted: Ok(uncommitted),
		}));
		state.new.tree.is_git = true;
		state
	}

	/// A view at the tree of a project with `src/` picked.
	fn at_tree() -> State {
		let held = tempfile::tempdir().expect("a folder can be made");
		for path in ["src/billing/a.rs", "src/gen/b.rs", "node_modules/x"] {
			let path = held.path().join(path);
			std::fs::create_dir_all(path.parent().expect("a folder"))
				.expect("it is made");
			std::fs::write(path, "x").expect("it is written");
		}
		let mut state = at_kinds();
		press(&mut state, 112, 30, "3");
		state.new.tree.is_git = false;
		let settings = super::super::new::settings(held.path(), None);
		state.new.tree.open("src", true);
		for (path, mark) in [("src", Mark::Picked), ("src/gen", Mark::Excluded)]
		{
			state.new.tree.marks.insert(path.to_owned(), mark);
		}
		while let Some(folder) = state.new.tree.wanted() {
			let list = super::super::tree::list(
				held.path(),
				&folder,
				false,
				&settings,
			);
			state.new.tree.take(folder, list);
		}
		let size = Size {
			files: 41,
			lines: 6210,
			flagged: vec!["src/build".to_owned()],
		};
		state.new.size = Some((state.new.picked(), Ok(size)));
		state.new.chats = vec![
			chat("a", "Zed", "Fix refund rounding", false),
			chat("b", "Claude Code", "Plan the search index", true),
		];
		state.renew();
		state
	}

	/// What there is to review is known before anything is chosen.
	#[test]
	fn the_kinds_of_review_say_what_is_in_them() {
		let state = at_kinds();
		assert_lines(
			&shown(&state, 112, 30),
			&[
				"harbor-app › new review",
				"What should be reviewed?",
				"1  This branch",
				"checkout-retry, 4 commits since main, 2",
				"2  What is not committed",
				"nothing changed",
				"3  Files and folders as they stand",
			],
		);
		assert_lines(
			&shown(&state, 112, 30),
			&["src/checkout/charge.ts", "docs/payments.md"],
		);
	}

	/// The person sees what each mark comes to, and who could do it.
	#[test]
	fn files_are_picked_beside_who_is_to_review_them() {
		for (wide, high) in [(112, 30), (56, 38)] {
			let (buffer, places) = drawn(&at_tree(), wide, high);
			let screen = text(&buffer);
			assert_lines(
				&screen,
				&[
					"1 picked",
					"What should be read?",
					"[ ]   harbor-app (all of it)",
					"[ ] ▸ node_modules/",
					"[+] ▾ src/",
					" +    ▸ billing/",
					"[-]   ▸ gen/",
				],
			);
			assert_lines(
				&screen,
				&[
					"41 files, 6,210 lines",
					"src/build: Claude decides",
					"Hand it to",
					"1  Zed          Fix refund rounding",
					"2  Claude Code  Plan the search index",
					"3  Another way…",
				],
			);
			assert!(screen.contains("idle") && screen.contains("at work"));
			assert_eq!(places.options.len(), 3);
		}
		let (_, places) = drawn(&at_tree(), 40, 20);
		assert_eq!(places.options.len(), 3, "the chats come first");
	}

	/// Each step says what happens next, and what does not.
	#[test]
	fn the_way_to_a_chat_is_told() {
		let mut state = at_tree();
		press(&mut state, 112, 30, "3");
		assert_lines(
			&shown(&state, 112, 30),
			&[
				"Another way",
				"1  Copy the command",
				"/adversarial-review:adversarial-review --path src",
				"--exclude src/gen",
				"1-9 choose",
			],
		);
		state.take_chats(Vec::new());
		state.new.can_start = true;
		assert_lines(
			&shown(&state, 112, 30),
			&["No Claude chat is open", "1  Start Claude Code", "2  Copy"],
		);
		let mut state = at_tree();
		state.given(chat("a", "Zed", "Fix refund rounding", true));
		assert_lines(
			&shown(&state, 112, 30),
			&[
				"Handed to Zed",
				"Fix refund rounding",
				"Waiting for the chat to take it…",
				"and nothing starts",
				"x take it back",
			],
		);
		state.taken();
		assert_lines(
			&shown(&state, 112, 30),
			&[
				"Zed has it",
				"is at work, and begins with this once",
				"esc all",
			],
		);
	}
}
