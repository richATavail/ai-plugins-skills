//! The links in a text: `[words](target)`, addresses, and names of files.
//!
//! A text may be anybody's, so a link is one only where it leads to a web page
//! or to what may be a file, and what it says of itself is not taken for true:
//! where its words read like another address than its own, that is shown too.

use std::{
	cell::RefCell,
	collections::{HashMap, HashSet},
	env,
	fmt::Write as _,
	ops::Range,
	path::Path,
	sync::Arc,
};

use url::Url;

use crate::{
	browser,
	editor::{self, Places, Wishes},
	input::is_plain_web,
	named::{self, Folders, Place},
	text::{is_hidden, is_unseen},
};

/// What stands behind a link, and copies where it leads.
pub(crate) const SIGN: &str = "⧉";

/// The most characters that the words of a link are looked for in.
const LONGEST: usize = 500;

/// The most that its target has, as it is of a page in most browsers. Without
/// an end to it, a text of many beginnings would take ever longer.
const LONGEST_TARGET: usize = 2048;

/// How deep brackets may lie within each other.
const DEEPEST: usize = 16;

/// Where a link leads.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Goal {
	/// To a web page, by its address.
	Web(String),
	/// To a file, by its name as it was written, maybe with a line.
	File(String),
}

impl Goal {
	/// Where a target leads that a link is written with; `None` where that is
	/// neither a web page nor what is written as a file is, or is one of those
	/// that `is_file` knows.
	fn of(target: &str, is_file: &dyn Fn(&str) -> bool) -> Option<Self> {
		let scheme = target.split_once("://");
		let path = match scheme {
			Some((scheme, path)) if scheme.eq_ignore_ascii_case("file") => {
				// A file of this computer: no other one's name stands before
				// it. Before the drive on Windows the slash is no part of it.
				let bare = path.strip_prefix('/')?;
				let has_drive = bare.get(1..2) == Some(":")
					&& bare.starts_with(|c: char| c.is_ascii_alphabetic());
				decoded(if has_drive { bare } else { path })
			}
			Some(_) => {
				return is_plain_web(target)
					.then(|| Self::Web(target.to_owned()));
			}
			None => decoded(target),
		};
		// Not what is unseen, nor what would be taken for an address later.
		if is_hidden(&path) || path.contains("://") || path.starts_with('#') {
			return None;
		}
		// `mailto:` and its like: what is no path before a colon, and no line
		// after it.
		if let Some((before, after)) = path.split_once(':')
			&& before.chars().count() > 1
			&& !before.contains(['.', '/', '\\'])
			&& !after.starts_with(|c: char| c.is_ascii_digit())
		{
			return None;
		}
		(named::is_one(&path) || is_file(&path)).then_some(Self::File(path))
	}

	/// The address, as it is shown and opened: a host in other letters than
	/// ours is spelled out, since some look like ours.
	pub(crate) fn address(address: &str) -> String {
		if address.is_ascii() {
			return address.to_owned();
		}
		Url::parse(address).map_or_else(|_| address.to_owned(), String::from)
	}
}

/// A target without `%20` and its like, which a name with a space is written
/// with.
fn decoded(target: &str) -> String {
	let mut bytes = Vec::new();
	let mut rest = target.as_bytes();
	while let [first, after @ ..] = rest {
		let digits = after.get(..2).filter(|_| *first == b'%');
		let digits = digits.and_then(|two| std::str::from_utf8(two).ok());
		let digits = digits
			.filter(|two| two.bytes().all(|byte| byte.is_ascii_hexdigit()));
		let byte = digits.and_then(|two| u8::from_str_radix(two, 16).ok());
		bytes.push(byte.unwrap_or(*first));
		rest = if byte.is_some() { &after[2..] } else { after };
	}
	String::from_utf8(bytes).unwrap_or_else(|_| target.to_owned())
}

/// What is known of a name that a text has for a file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Found {
	/// The files that it is of.
	pub(crate) places: Vec<Place>,
	/// The program that the first one opens in, where there is one.
	pub(crate) opens_in: Option<String>,
}

/// What was found for each name of a file in some texts.
pub(crate) type Files = HashMap<String, Found>;

/// A part of a text: words, or a link.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Bit {
	/// What is shown of it.
	text: String,
	/// Where it leads, if it is a link.
	goal: Option<Goal>,
}

/// A link that a text has at some place, and where in the text it ends.
struct At {
	/// What is shown of it.
	words: String,
	/// Where it leads.
	goal: Goal,
	/// Where it stands.
	range: Range<usize>,
}

/// The parts of a text between backticks, in which brackets are what they are.
fn code(text: &str) -> Vec<Range<usize>> {
	let mut found = Vec::new();
	let mut from = 0;
	while let Some(start) = text[from..].find('`').map(|at| from + at) {
		let ticks = |at: usize| {
			text[at..].bytes().take_while(|byte| *byte == b'`').count()
		};
		let count = ticks(start);
		let mut at = start + count;
		from = at;
		while let Some(end) = text[at..].find('`').map(|next| at + next) {
			let many = ticks(end);
			at = end + many;
			if many == count {
				found.push(start..at);
				from = at;
				break;
			}
		}
	}
	found
}

/// Where the bracket ends that a text begins with; it may have others in it.
fn closed(text: &str) -> Option<usize> {
	let mut depth = 0_usize;
	for (at, c) in text.char_indices().take(LONGEST) {
		match c {
			'[' => depth += 1,
			']' => depth -= 1,
			_ => {}
		}
		match depth {
			0 => return Some(at),
			DEEPEST.. => return None,
			_ => {}
		}
	}
	None
}

/// The link that stands at the very beginning of a text as `[words](target)`:
/// its words, its target and how long all of it is.
fn written(text: &str) -> Option<(&str, &str, usize)> {
	let end = closed(text)?;
	let words = &text[1..end];
	let rest = text[end + 1..].strip_prefix('(')?;
	let start = end + 2;
	let (target, after) = if let Some(inner) = rest.strip_prefix('<') {
		let mut signs = inner.char_indices().take(LONGEST_TARGET);
		let (end, _) = signs.find(|(_, c)| ['>', '<', '\n'].contains(c))?;
		(&inner[..end], inner[end..].strip_prefix('>')?)
	} else {
		let mut depth = 0_usize;
		let mut signs = rest.char_indices().take(LONGEST_TARGET);
		let end = signs.find(|(_, c)| {
			match c {
				'(' => depth += 1,
				')' if depth == 0 => return true,
				')' => depth -= 1,
				_ => {}
			}
			depth > DEEPEST || c.is_whitespace()
		})?;
		rest.split_at(end.0)
	};
	// A title may follow, which is not shown.
	let title = after.trim_start();
	let after = title.strip_prefix('"').map_or(Some(title), |title| {
		title.split_once('"').map(|(_, after)| after.trim_start())
	})?;
	let after = after.strip_prefix(')')?;
	if words.contains("\n\n") || target.is_empty() {
		return None;
	}
	debug_assert!(start < text.len());
	Some((words, target, text.len() - after.len()))
}

/// The address that a text begins with, without the marks of its sentence.
fn address(text: &str) -> Option<&str> {
	let is_scheme = |scheme: &str| {
		text.get(..scheme.len())
			.is_some_and(|it| it.eq_ignore_ascii_case(scheme))
	};
	if !is_scheme("http://") && !is_scheme("https://") {
		return None;
	}
	let ends = |c: char| c.is_whitespace() || "<>\"`“”‘’«»…│".contains(c);
	let start = text.find("://")? + 3;
	let mut signs = text[start..].char_indices().take(LONGEST_TARGET + 1);
	let end = match signs.find(|(_, c)| ends(*c)) {
		Some((at, _)) => start + at,
		// Longer than any: there is no end to be found.
		None if text[start..].chars().nth(LONGEST_TARGET).is_some() => {
			return None;
		}
		None => text.len(),
	};
	let mut found = &text[..end];
	// How many more there are of each closing bracket than of its opening one.
	let mut more = [(')', 0_isize), (']', 0), ('}', 0)];
	for c in found.chars() {
		for ((close, more), open) in more.iter_mut().zip(['(', '[', '{']) {
			*more += isize::from(c == *close) - isize::from(c == open);
		}
	}
	while let Some(last) = found.chars().next_back() {
		let own = more.iter_mut().find(|(close, _)| *close == last);
		match own {
			Some((_, more)) if *more > 0 => *more -= 1,
			None if ".,:;!?'*_|".contains(last) => {}
			_ => break,
		}
		found = &found[..found.len() - last.len_utf8()];
	}
	is_plain_web(found).then_some(found)
}

/// The hosts that words read like, as those of `see:example.com/a` do. What is
/// not seen in them does not count.
fn hosts_in(words: &str) -> Vec<String> {
	let seen: String = words
		.chars()
		.filter(|c| !is_unseen(&c.to_string()))
		.map(|c| {
			if "․﹒。．｡".contains(c) {
				'.'
			} else {
				c
			}
		})
		.collect();
	let parts = |c: char| !c.is_alphanumeric() && !".-/?#".contains(c);
	seen.split(parts).filter_map(host_of).collect()
}

/// The host that a word begins with, if it reads like one.
fn host_of(word: &str) -> Option<String> {
	let bare = word.trim_matches(|c: char| !c.is_alphanumeric());
	let host = bare.split(['/', '?', '#']).next()?.to_lowercase();
	let parts: Vec<&str> = host.split('.').collect();
	let is_part = |part: &&str| {
		!part.is_empty()
			&& part.chars().all(|c| c.is_alphanumeric() || c == '-')
	};
	let last = parts.last()?;
	let is_name =
		last.chars().count() > 1 && last.chars().all(char::is_alphabetic);
	let is_number = parts.len() == 4
		&& parts
			.iter()
			.all(|it| it.bytes().all(|c| c.is_ascii_digit()));
	let is_host =
		parts.len() > 1 && parts.iter().all(is_part) && (is_name || is_number);
	is_host.then(|| host.trim_start_matches("www.").to_owned())
}

/// What is shown of a link: its words, and behind them where it leads if they
/// read like an address of another place.
fn told(words: &str, goal: &Goal) -> String {
	let words = crate::text::flat(words);
	match goal {
		Goal::Web(address) => {
			if words.is_empty() {
				return Goal::address(address);
			}
			let host = Url::parse(address).ok();
			let host = host.and_then(|it| it.host_str().map(str::to_owned));
			let host = host.unwrap_or_default().to_lowercase();
			let bare = host.trim_start_matches("www.");
			if hosts_in(&words).iter().any(|it| it != bare) {
				format!("{words} ({host})")
			} else {
				words
			}
		}
		Goal::File(name) if words.is_empty() => name.clone(),
		Goal::File(name) => {
			let is_like_web = words.contains("://") || words.contains("www.");
			if is_like_web {
				format!("{words} ({name})")
			} else {
				words
			}
		}
	}
}

/// The links of a text, in their order. `is_file` says whether there is a file
/// of a name, and is asked for every word that may be one.
fn links(text: &str, is_file: &dyn Fn(&str) -> bool) -> Vec<At> {
	let mut found: Vec<At> = Vec::new();
	let mut code = code(text).into_iter().peekable();
	let mut next = 0;
	let mut before = None;
	for (at, c) in text.char_indices() {
		let last = before.replace(c);
		if at < next {
			continue;
		}
		let rest = &text[at..];
		let is_in_word = last.is_some_and(char::is_alphanumeric);
		while code.next_if(|it| it.end <= at).is_some() {}
		let is_code = code.peek().is_some_and(|it| it.contains(&at));
		let here = if c == '['
			&& !is_in_word
			&& !matches!(last, Some('\\' | ']' | ')'))
			&& !is_code
			&& let Some((words, target, long)) = written(rest)
			&& let Some(goal) = Goal::of(target, is_file)
		{
			// The mark of a picture, which is a link here.
			let start = if last == Some('!') { at - 1 } else { at };
			Some(At {
				words: told(words, &goal),
				goal,
				range: start..at + long,
			})
		} else if matches!(c, 'h' | 'H')
			&& !is_in_word
			&& let Some(address) = address(rest)
		{
			let goal = Goal::Web(address.to_owned());
			Some(At {
				words: Goal::address(address),
				goal,
				range: at..at + address.len(),
			})
		} else if last.is_none_or(char::is_whitespace) && !c.is_whitespace() {
			named_at(rest, is_file).map(|range| At {
				words: rest[range.clone()].to_owned(),
				goal: Goal::File(rest[range.clone()].to_owned()),
				range: at + range.start..at + range.end,
			})
		} else {
			None
		};
		if let Some(here) = here {
			next = here.range.end;
			found.push(here);
		}
	}
	found
}

/// Where the word that a text begins with names a file, without the marks
/// around it.
fn named_at(
	text: &str,
	is_file: &dyn Fn(&str) -> bool,
) -> Option<Range<usize>> {
	let word = text.split(char::is_whitespace).next()?;
	if word.contains("](") {
		return None;
	}
	let name = named::bare(word);
	let start = name.as_ptr() as usize - word.as_ptr() as usize;
	(named::may_be_one(name) && is_file(name))
		.then(|| start..start + name.len())
}

/// A text taken apart into words and links.
fn bits(text: &str, is_file: &dyn Fn(&str) -> bool) -> Vec<Bit> {
	let mut bits = Vec::new();
	let mut from = 0;
	let plain = |text: &str| Bit {
		text: text.to_owned(),
		goal: None,
	};
	for link in links(text, is_file) {
		if from < link.range.start {
			bits.push(plain(&text[from..link.range.start]));
		}
		from = link.range.end;
		bits.push(Bit {
			text: link.words,
			goal: Some(link.goal),
		});
	}
	if from < text.len() {
		bits.push(plain(&text[from..]));
	}
	bits
}

/// A link in a text as it is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Shown {
	/// Where it stands in that text.
	pub(crate) range: Range<usize>,
	/// Where it leads.
	pub(crate) goal: Arc<Goal>,
	/// Whether this is the sign behind it, which copies.
	pub(crate) is_sign: bool,
}

/// A text as it is shown in full, each link by its words and with the sign
/// behind them, and where the links are in it.
pub(crate) fn laid(text: &str, files: &Files) -> (String, Vec<Shown>) {
	let is_file =
		|name: &str| files.get(name).is_some_and(|it| !it.places.is_empty());
	let (mut all, mut shown) = (String::new(), Vec::new());
	for bit in bits(text, &is_file) {
		let start = all.len();
		all.push_str(&bit.text);
		if let Some(goal) = bit.goal.map(Arc::new) {
			let end = all.len();
			all.push_str(SIGN);
			shown.push(Shown {
				range: start..end,
				goal: Arc::clone(&goal),
				is_sign: false,
			});
			shown.push(Shown {
				range: end..all.len(),
				goal,
				is_sign: true,
			});
		}
	}
	(all, shown)
}

/// A text with each link by its words alone, for where none can be clicked on.
#[must_use]
pub fn labels(text: &str) -> String {
	let bits = bits(text, &|_| false);
	bits.into_iter().map(|bit| bit.text).collect()
}

/// Whether a text has a link, with the files that are known to be there.
pub(crate) fn has_any(text: &str, files: &Files) -> bool {
	!laid(text, files).1.is_empty()
}

/// A text without what is written as a link in it.
pub(crate) fn without(text: &str) -> String {
	let bits = bits(text, &|_| false).into_iter();
	let bits = bits.map(|bit| match bit.goal {
		None => bit.text,
		Some(_) => " ".to_owned(),
	});
	bits.collect()
}

/// Where the links of some texts lead, each once.
#[derive(Debug, Default)]
pub(crate) struct Goals {
	/// The addresses.
	pub(crate) addresses: Vec<String>,
	/// The names of files that links are written with, whether or not there are
	/// any.
	pub(crate) names: Vec<String>,
	/// The words that may name a file by themselves.
	pub(crate) words: Vec<String>,
}

/// Where the links of some texts lead.
pub(crate) fn goals<T: AsRef<str>>(texts: &[T]) -> Goals {
	let words = RefCell::new(Vec::new());
	let seen = RefCell::new(HashSet::new());
	// A word is noted apart from a link's name: it is looked for otherwise.
	let note = |list: &mut Vec<String>, one: &str, kind: u8| {
		if seen.borrow_mut().insert((kind, one.to_owned())) {
			list.push(one.to_owned());
		}
	};
	let mut goals = Goals::default();
	for text in texts {
		let asked = |name: &str| {
			note(&mut words.borrow_mut(), name, 0);
			false
		};
		for link in links(text.as_ref(), &asked) {
			match link.goal {
				Goal::Web(address) => note(&mut goals.addresses, &address, 2),
				Goal::File(name) => note(&mut goals.names, &name, 1),
			}
		}
	}
	goals.words = words.into_inner();
	goals
}

/// Opens what a target leads to, and says so: an address in the browser, and a
/// file of the project in the person's editor.
///
/// # Errors
/// Why nothing was opened.
pub(crate) fn open(root: &Path, target: &str) -> Result<String, String> {
	if is_plain_web(target) {
		browser::open(target)?;
		return Ok(format!("Opened {}", Goal::address(target)));
	}
	if target.contains("://") {
		return Err("it is no address of a web page".to_owned());
	}
	let mut found =
		named::each(vec![target.to_owned()], &Folders::of(root, &[]));
	let places = found.pop().map(|(_, places)| places).unwrap_or_default();
	let place = match &*places {
		[one] => one,
		[] => return Err("there is no such file in the project".to_owned()),
		many => {
			let count = many.len();
			return Err(format!(
				"{count} files have this name; the terminal view asks which"
			));
		}
	};
	let home = env::home_dir().filter(|it| !it.as_os_str().is_empty());
	let view = home.as_deref().unwrap_or_else(|| Path::new(""));
	let view = view.join(".claude/ledger-pane/view.toml");
	let wishes = Wishes::of_project(&view, home.as_deref(), root);
	let at = (place.file.as_path(), place.line);
	let name = editor::open(&place.folder, at, &wishes, &Places::here(home))?;
	Ok(format!("{} is open in {name}.", place.shown()))
}

/// What the box beneath a link says: where it leads, and what a click does.
pub(crate) fn about(goal: &Goal, files: &Files) -> (String, String) {
	match goal {
		Goal::Web(address) => {
			(Goal::address(address), "opens in your browser".to_owned())
		}
		Goal::File(name) => {
			let Some(found) = files.get(name) else {
				return (name.clone(), "a file".to_owned());
			};
			match &*found.places {
				[] => (name.clone(), "not a file of the project".to_owned()),
				[one] => {
					let mut does = String::from("opens in ");
					let editor = found.opens_in.as_deref();
					let _ = write!(does, "{}", editor.unwrap_or("your editor"));
					(one.shown(), does)
				}
				many => (
					name.clone(),
					format!("{} files; a click asks which", many.len()),
				),
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// What is shown of a text, each link as `<words|target>`.
	fn read(text: &str) -> String {
		let is_file = |name: &str| ["src/a.rs", "Makefile"].contains(&name);
		let bits = bits(text, &is_file);
		let bits = bits.into_iter().map(|bit| match bit.goal {
			None => bit.text,
			Some(Goal::Web(to) | Goal::File(to)) => {
				format!("<{}|{to}>", bit.text)
			}
		});
		bits.collect()
	}

	/// A link is read as it is in other programs, within its sentence.
	#[test]
	fn a_link_shows_its_words() {
		let cases = [
			(
				"See [the design](docs/a.md:40).",
				"See <the design|docs/a.md:40>.",
			),
			(
				"([it](https://x.test/a_(b)))",
				"(<it|https://x.test/a_(b)>)",
			),
			("[a [b] c](x.md)", "<a [b] c|x.md>"),
			("[two\nlines](x.md \"a title\")", "<two lines|x.md>"),
			("![a picture](a.png)", "<a picture|a.png>"),
			(
				"[a](<my notes.md>) [b](my%20notes.md)",
				"<a|my notes.md> <b|my notes.md>",
			),
			("[](https://x.test/)", "<https://x.test/|https://x.test/>"),
			("[it](file:///w/a.md)", "<it|/w/a.md>"),
			("[it](file:///C:/w/a.md)", "<it|C:/w/a.md>"),
			("[make](Makefile)", "<make|Makefile>"),
			("[é](x.md)é[ü](y.md)", "<é|x.md>é[ü](y.md)"),
		];
		for (text, expected) in cases {
			assert_eq!(read(text), expected, "{text}");
		}
	}

	/// An address and a file by themselves are links too, without the marks of
	/// the sentence.
	#[test]
	fn an_address_or_a_file_alone_is_a_link() {
		let cases = [
			(
				"At https://x.test/a.",
				"At <https://x.test/a|https://x.test/a>.",
			),
			(
				"(http://x.test/a_(b))",
				"(<http://x.test/a_(b)|http://x.test/a_(b)>)",
			),
			("`https://x.test`,", "`<https://x.test|https://x.test>`,"),
			("**https://x.test**", "**<https://x.test|https://x.test>**"),
			(
				"In `src/a.rs`, or src/b.rs",
				"In `<src/a.rs|src/a.rs>`, or src/b.rs",
			),
		];
		for (text, expected) in cases {
			assert_eq!(read(text), expected, "{text}");
		}
	}

	/// The plugin's pane reads links too, by the same cases.
	#[test]
	fn links_are_read_as_the_plugin_reads_them() {
		let cases = include_str!("../../contract/ledger-pane/links/links.json");
		let cases: Vec<serde_json::Value> =
			serde_json::from_str(cases).expect("they are JSON");
		for case in cases {
			let text = case["text"].as_str().expect("a text");
			assert_eq!(labels(text), case["shown"], "{text}");
			let mut found = Vec::new();
			for link in links(text, &|_| false) {
				let one = match link.goal {
					Goal::Web(to) => ["web".to_owned(), to],
					Goal::File(to) => ["file".to_owned(), to],
				};
				if !found.contains(&one) {
					found.push(one);
				}
			}
			assert_eq!(serde_json::json!(found), case["goals"], "{text}");
		}
	}

	/// The places of the links are those in what is shown.
	#[test]
	fn a_link_is_where_its_words_are_shown() {
		let (text, links) = laid("é [it](x.md), ok", &Files::new());
		assert_eq!(text, "é it⧉, ok");
		let words = links.iter().map(|it| &text[it.range.clone()]);
		assert_eq!(words.collect::<Vec<_>>(), ["it", "⧉"]);
		assert!(!has_any("In src/a.rs [x]", &Files::new()));
	}

	/// Anybody may write an issue, and it is read anew for each drawing.
	#[test]
	fn a_text_of_many_beginnings_is_read_at_once() {
		let begun = std::time::Instant::now();
		let round = |text: &str| text.repeat(50_000 / text.len());
		for text in [
			format!("https://x.test/{}", round(")")),
			round("[a]("),
			round("[a](<"),
			round("`a` ["),
			round("["),
			round("[a](.a"),
			round("https://)"),
			round("` `` "),
		] {
			let _ = labels(&text);
		}
		// Far more than it takes, as this may be a slow computer's test.
		assert!(begun.elapsed().as_secs() < 10, "{:?}", begun.elapsed());
	}

	/// All that the disk is asked for, once each.
	#[test]
	fn the_goals_are_gathered_once() {
		let texts =
			["[a](x.md) https://x.test", "x.md and (y/z), https://x.test"];
		let goals = goals(&texts);
		assert_eq!(goals.addresses, ["https://x.test"]);
		assert_eq!(goals.names, ["x.md"]);
		assert_eq!(goals.words, ["x.md", "y/z"]);
		assert_eq!(without(texts[0]), "   ");
	}
}
