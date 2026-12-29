//! Changing one setting in a file that a person wrote: nothing else in it is
//! touched, not a comment and not a space.
//!
//! The text is changed where the value stands. What comes of it is read once
//! more, and refused if it says anything else than was meant.

use std::{
	cell::RefCell,
	fs, io,
	ops::Range,
	path::{Path, PathBuf},
};

use toml::{
	Table, Value,
	de::{DeTable, DeValue},
};

use super::{Listing, Origin, line_of};

/// How a person gives a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Form {
	/// A whole number.
	Number,
	/// Some of them, with commas between.
	Numbers,
	/// A text.
	Text,
	/// Some of them, with commas between.
	Texts,
	/// Yes or no.
	Flag,
	/// One of these.
	OneOf(Vec<String>),
	/// Not by a line that is typed: these words say how.
	Elsewhere(&'static str),
}

/// What is said of a setting that a line is too little for.
pub const IN_ITS_FILE: &str =
	"This one is more than a line: write it in its file, which o opens.";

impl Form {
	/// The form that a value like this has.
	#[must_use]
	pub fn of(value: &Value) -> Self {
		match value {
			Value::Integer(_) => Self::Number,
			Value::Boolean(_) => Self::Flag,
			Value::String(_) => Self::Text,
			Value::Array(all) if all.iter().all(Value::is_str) => Self::Texts,
			Value::Array(all) if all.iter().all(Value::is_integer) => {
				Self::Numbers
			}
			_ => Self::Elsewhere(IN_ITS_FILE),
		}
	}

	/// Those to choose from, where nothing is typed.
	#[must_use]
	pub fn choices(&self) -> Vec<String> {
		match self {
			Self::Flag => vec!["true".into(), "false".into()],
			Self::OneOf(all) => all.clone(),
			_ => Vec::new(),
		}
	}

	/// Reads what was typed; nothing is `None`, which is not to set it.
	///
	/// # Errors
	/// That it is not of this form, in words for the person.
	pub fn read(&self, typed: &str) -> Result<Option<Value>, String> {
		let typed = typed.trim();
		if typed.is_empty() {
			return Ok(None);
		}
		let number = |text: &str| {
			let number = text.trim().parse::<i64>();
			number
				.map(Value::Integer)
				.map_err(|_| format!("{} is no whole number", text.trim()))
		};
		// Written as in the file, a text may have a comma in it.
		let parts = if typed.starts_with('[') {
			let whole = format!("it = {typed}").parse::<Table>();
			let whole = whole.ok().and_then(|mut it| it.remove("it"));
			let Some(whole @ Value::Array(_)) = whole else {
				return Err("This list is not closed, or not right".into());
			};
			Some(whole)
		} else {
			None
		};
		let texts = || typed.split(',').map(str::trim);
		let value = match self {
			Self::Number => number(typed)?,
			Self::Flag => match typed {
				"true" => Value::Boolean(true),
				"false" => Value::Boolean(false),
				_ => return Err("It has to be true or false".into()),
			},
			Self::OneOf(all) if !all.iter().any(|it| it == typed) => {
				return Err(format!("It has to be one of {}", all.join(", ")));
			}
			Self::Text | Self::OneOf(_) => Value::from(typed),
			Self::Numbers => match parts {
				Some(all) => all,
				None => {
					Value::Array(texts().map(number).collect::<Result<_, _>>()?)
				}
			},
			Self::Texts => parts.unwrap_or_else(|| {
				let all = texts().filter(|it| !it.is_empty());
				Value::Array(all.map(Value::from).collect())
			}),
			Self::Elsewhere(how) => return Err((*how).to_owned()),
		};
		Ok(Some(value))
	}
}

/// A value as a person would type it.
#[must_use]
pub fn typed(value: &Value) -> String {
	let is_plain = |it: &Value| match it {
		Value::String(text) => {
			!text.is_empty()
				&& text.trim() == text
				&& !text.contains([',', '\n'])
				&& !text.starts_with('[')
		}
		Value::Integer(_) => true,
		_ => false,
	};
	match value {
		Value::String(text) => text.clone(),
		Value::Array(all) if !all.is_empty() && all.iter().all(is_plain) => {
			let all: Vec<String> = all.iter().map(typed).collect();
			all.join(", ")
		}
		other => other.to_string(),
	}
}

/// Where something stands in a file: its name, and its value.
struct Found<'a> {
	/// The place of the name.
	key: Range<usize>,
	/// The place of the value.
	at: Range<usize>,
	/// It.
	value: &'a DeValue<'a>,
}

/// What stands at a path.
fn find<'a>(table: &'a DeTable<'a>, path: &[String]) -> Option<Found<'a>> {
	let (first, rest) = path.split_first()?;
	let (key, value) =
		table.iter().find(|(key, _)| *key.get_ref() == **first)?;
	if rest.is_empty() {
		return Some(Found {
			key: key.span(),
			at: value.span(),
			value: value.get_ref(),
		});
	}
	match value.get_ref() {
		DeValue::Table(more) => find(more, rest),
		_ => None,
	}
}

/// Where the line begins that a place is on.
fn line_start(text: &str, at: usize) -> usize {
	text[..at].rfind('\n').map_or(0, |it| it + 1)
}

/// Where the line ends that a place is on, with its end.
fn line_end(text: &str, at: usize) -> usize {
	text[at..].find('\n').map_or(text.len(), |it| at + it + 1)
}

/// A name as it is written in a file.
fn quoted(name: &str) -> String {
	let is_bare = !name.is_empty()
		&& name
			.chars()
			.all(|it| it.is_ascii_alphanumeric() || "-_".contains(it));
	if is_bare {
		name.to_owned()
	} else {
		Value::from(name).to_string()
	}
}

/// A file's text with one more setting in it.
fn with(
	text: &str,
	table: &DeTable<'_>,
	path: &[String],
	value: &str,
) -> String {
	let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
	let (key, tables) = path.split_last().expect("a setting has a name");
	let is_outside = tables.is_empty();
	let own = format!("{} = {value}", quoted(key));
	let within = |table: &DeTable<'_>| {
		// The last one that is written there by its name alone.
		let its = table.iter().filter(|(_, it)| {
			!matches!(it.get_ref(), DeValue::Table(_))
				&& !matches!(it.get_ref(), DeValue::Array(all)
				if all.iter().any(|it| {
					matches!(it.get_ref(), DeValue::Table(_))
				}))
		});
		its.map(|(key, it)| (key.span(), it.span()))
			.max_by_key(|(_, it)| it.end)
	};
	let last = match find(table, tables).map(|it| it.value) {
		_ if is_outside => within(table),
		Some(DeValue::Table(its)) => within(its),
		_ => None,
	};
	if let Some((key, at)) = last {
		let before = &text[line_start(text, key.start)..key.start];
		if before.contains('{') {
			return format!("{}, {own}{}", &text[..at.end], &text[at.end..]);
		}
		let next = line_end(text, at.end);
		let above = &text[..next];
		let gap = if above.ends_with('\n') { "" } else { end };
		return format!("{above}{gap}{before}{own}{end}{}", &text[next..]);
	}
	if is_outside {
		// What stands beneath a table's title is in that table.
		let gap = if text.is_empty() { "" } else { end };
		return format!("{own}{end}{gap}{text}");
	}
	// A table without anything in it yet, else none.
	let header = usize::try_from(line_of(text, path)).unwrap_or(1);
	let mut starts = text.split_inclusive('\n').scan(0, |at, line| {
		*at += line.len();
		Some((*at, line))
	});
	let whole: Vec<String> = tables.iter().map(|it| quoted(it)).collect();
	let title = format!("[{}]", whole.join("."));
	if let Some((next, line)) = starts.nth(header - 1)
		&& line.trim_start().starts_with(&title)
	{
		let above = &text[..next];
		let gap = if above.ends_with('\n') { "" } else { end };
		return format!("{above}{gap}{own}{end}{}", &text[next..]);
	}
	let gap = match text {
		"" => String::new(),
		_ if text.ends_with('\n') => end.to_owned(),
		_ => format!("{end}{end}"),
	};
	format!("{text}{gap}{title}{end}{own}{end}")
}

/// Puts a value into a table at a path, or takes out what is there.
fn put(table: &mut Table, path: &[String], value: Option<Value>) -> Option<()> {
	let (first, rest) = path.split_first()?;
	if rest.is_empty() {
		match value {
			Some(value) => table.insert(first.clone(), value),
			None => table.remove(first),
		};
		return Some(());
	}
	table
		.entry(first.clone())
		.or_insert_with(|| Value::Table(Table::new()))
		.as_table_mut()
		.and_then(|more| put(more, rest, value))
}

/// A table without those in it that are empty.
fn without_empty(table: &Table) -> Table {
	let of = |(key, value): (&String, &Value)| {
		let value = match value {
			Value::Table(more) => {
				let more = without_empty(more);
				if more.is_empty() {
					return None;
				}
				Value::Table(more)
			}
			other => other.clone(),
		};
		Some((key.clone(), value))
	};
	table.iter().filter_map(of).collect()
}

/// A file's text with this one setting changed, or with `None` taken out.
///
/// # Errors
/// Why it cannot be done here, in words for the person.
pub fn changed(
	text: &str,
	path: &[String],
	value: Option<&Value>,
) -> Result<String, String> {
	let too_much = || {
		"It cannot be changed here without changing more of that file: o opens \
		 it"
		.to_owned()
	};
	let table = DeTable::parse(text)
		.map_err(|why| format!("The file is not right: {}", why.message()))?;
	let table = table.get_ref();
	// One in braces is a value like any other, for another one or for none.
	let is_in_braces = |at: &Range<usize>| {
		let own = &text[at.clone()];
		own.starts_with('{')
			&& !own.contains('\n')
			&& value.is_none_or(Value::is_table)
	};
	let new = match (find(table, path), value) {
		(
			Some(Found {
				value: DeValue::Table(_),
				at,
				..
			}),
			_,
		) if !is_in_braces(&at) => {
			return Err(too_much());
		}
		(Some(it), Some(value)) => {
			format!("{}{value}{}", &text[..it.at.start], &text[it.at.end..])
		}
		(Some(it), None) => {
			let start = line_start(text, it.key.start);
			let next = line_end(text, it.at.end);
			let after = text[it.at.end..next].trim();
			let is_alone = !text[start..it.key.start].contains(['{', ','])
				&& (after.is_empty() || after.starts_with('#'));
			if !is_alone {
				return Err(too_much());
			}
			format!("{}{}", &text[..start], &text[next..])
		}
		(None, Some(value)) => with(text, table, path, &value.to_string()),
		(None, None) => return Err("That file does not set it".into()),
	};
	let mut meant: Table = text.parse().map_err(|_| too_much())?;
	put(&mut meant, path, value.cloned()).ok_or_else(too_much)?;
	let is_as_meant = new
		.parse::<Table>()
		.is_ok_and(|it| without_empty(&it) == without_empty(&meant));
	if is_as_meant {
		Ok(new)
	} else {
		Err(too_much())
	}
}

/// The lines that go and those that come between two texts.
#[must_use]
pub fn difference<'a>(
	before: &'a str,
	after: &'a str,
) -> (Vec<&'a str>, Vec<&'a str>) {
	let (one, other): (Vec<&str>, Vec<&str>) =
		(before.lines().collect(), after.lines().collect());
	let pairs = one.iter().zip(&other);
	let same = pairs.take_while(|(one, other)| one == other).count();
	let (one, other) = (&one[same..], &other[same..]);
	let pairs = one.iter().rev().zip(other.iter().rev());
	let same = pairs.take_while(|(one, other)| one == other).count();
	(
		one[..one.len() - same].to_vec(),
		other[..other.len() - same].to_vec(),
	)
}

thread_local! {
	/// The file that is read as if it held this text.
	static SUPPOSED: RefCell<Option<(PathBuf, String)>> =
		const { RefCell::new(None) };
}

/// Does something as if a file held this text, for all that reads its settings
/// through [`read`] on this thread. So a tool can say what it would make of a
/// change, by the very rules it goes by, before anything is written.
pub fn supposing<T>(file: &Path, text: &str, act: impl FnOnce() -> T) -> T {
	/// Takes it back, also where `act` does not come to its end.
	struct Back;
	impl Drop for Back {
		fn drop(&mut self) {
			SUPPOSED.set(None);
		}
	}
	SUPPOSED.set(Some((file.to_owned(), text.to_owned())));
	let _back = Back;
	act()
}

/// Reads a file with settings.
///
/// # Errors
/// Those of [`fs::read_to_string`].
pub fn read(file: &Path) -> io::Result<String> {
	let supposed = SUPPOSED.with_borrow(|it| {
		let (of, text) = it.as_ref()?;
		(of == file).then(|| text.clone())
	});
	supposed.map_or_else(|| fs::read_to_string(file), Ok)
}

/// Whether there is a file with settings.
#[must_use]
pub fn is_there(file: &Path) -> bool {
	let is_supposed = SUPPOSED
		.with_borrow(|it| it.as_ref().is_some_and(|(of, _)| of == file));
	is_supposed || file.is_file()
}

/// The file that is written for this one: where a link leads, the file there.
///
/// # Errors
/// That a link leads to nothing, or a project's file out of the project: a
/// clone may bring such a link, and what is said of it would be of another file.
fn meant(file: &Path, origin: Origin) -> Result<PathBuf, String> {
	let Ok(real) = fs::canonicalize(file) else {
		return if fs::symlink_metadata(file).is_ok_and(|it| it.is_symlink()) {
			Err(format!(
				"{} is a link to a file that is not there",
				file.display()
			))
		} else {
			Ok(file.to_owned())
		};
	};
	// It lies in the folder `.claude` of the project.
	let root = file.parent().and_then(Path::parent);
	let root = root.and_then(|it| fs::canonicalize(it).ok());
	let is_inside = root.is_some_and(|it| real.starts_with(it));
	if origin != Origin::Own && !is_inside {
		return Err(format!(
			"{} is a link that leads out of the project, to {}",
			file.display(),
			real.display()
		));
	}
	Ok(real)
}

/// Writes a file, unless it holds anything else by now than `before`; `None`
/// where there was none.
///
/// # Errors
/// That it was changed meanwhile, or could not be written.
pub fn write(
	file: &Path,
	origin: Origin,
	before: Option<&str>,
	after: &str,
) -> Result<(), String> {
	let real = meant(file, origin)?;
	let failed = |why: io::Error| format!("{}: {why}", file.display());
	let now = match fs::read_to_string(file) {
		Ok(text) => Some(text),
		Err(why) if why.kind() == io::ErrorKind::NotFound => None,
		Err(why) => return Err(failed(why)),
	};
	if now.as_deref() != before {
		return Err(format!(
			"{} was changed meanwhile, and is left as it is",
			file.display()
		));
	}
	if let Some(folder) = real.parent() {
		fs::create_dir_all(folder).map_err(failed)?;
	}
	let mut name = real.file_name().unwrap_or_default().to_owned();
	name.push(format!(".{}", std::process::id()));
	let passing = real.with_file_name(name);
	let done = fs::write(&passing, after)
		.and_then(|()| match fs::metadata(&real) {
			Ok(it) => fs::set_permissions(&passing, it.permissions()),
			Err(_) => Ok(()),
		})
		.and_then(|()| fs::rename(&passing, &real));
	if done.is_err() {
		let _ = fs::remove_file(&passing);
	}
	done.map_err(failed)
}

/// A change of one setting, looked over and not made yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
	/// The names of the setting; none where it is several.
	pub path: Vec<String>,
	/// The file that is changed.
	pub file: PathBuf,
	/// For whom it counts.
	pub origin: Origin,
	/// What the file held; `None` where there is none.
	pub before: Option<String>,
	/// What it is to hold.
	pub after: String,
	/// What holds then, and by whose word, where that is not this one's.
	pub instead: Option<(String, Origin)>,
}

impl Change {
	/// Makes it.
	///
	/// # Errors
	/// Those of [`write()`].
	pub fn write(&self) -> Result<(), String> {
		write(&self.file, self.origin, self.before.as_deref(), &self.after)
	}
}

/// Looks over the change of a setting: the tool lists its settings as they
/// would be, and what it does not take is refused in its own words. `list`
/// lists them, and `typed` is the new value as the person gave it.
///
/// # Errors
/// Why it is not to be made, in words for the person.
pub fn weigh(
	list: &dyn Fn() -> Listing,
	path: &[String],
	origin: Origin,
	typed: &str,
) -> Result<Change, String> {
	let now = list();
	let its =
		|all: &Listing| all.settings.iter().find(|it| it.path == path).cloned();
	let setting = its(&now).ok_or("There is no such setting any more")?;
	let value = setting.form.read(typed)?;
	let mut files = now.files.iter();
	let file = files.find(|(of, _)| *of == origin).map(|(_, file)| file);
	let file = file.ok_or("There is no file for that")?.clone();
	meant(&file, origin)?;
	let before = match fs::read_to_string(&file) {
		Ok(text) => Some(text),
		Err(why) if why.kind() == io::ErrorKind::NotFound => None,
		Err(why) => return Err(format!("{}: {why}", file.display())),
	};
	let text = before.as_deref().unwrap_or_default();
	let after = changed(text, path, value.as_ref())?;
	if after == text {
		return Err("That is what the file says already".into());
	}
	let then = supposing(&file, &after, list);
	if let Some(why) = &then.broken
		&& now.broken.is_none()
	{
		return Err(why.clone());
	}
	let setting = its(&then);
	let given = setting.as_ref().map_or(&[][..], |it| &it.given);
	let of_file = given.iter().any(|it| it.file.as_ref() == Some(&file));
	if of_file != value.is_some() {
		// A new mistake says why. One where it does count is another file's,
		// which may say no more than this one allows.
		let mut new = then.mistakes.iter();
		let new = new.find(|it| !now.mistakes.contains(it));
		return Err(new
			.or(then.broken.as_ref())
			.cloned()
			.unwrap_or_else(|| "It would not count there".to_owned()));
	}
	let last = given.last();
	let is_last = last.is_some_and(|it| it.file.as_ref() == Some(&file));
	let instead = setting
		.as_ref()
		.filter(|_| !is_last)
		.map(|it| (it.value.clone(), it.origin()));
	Ok(Change {
		path: path.to_vec(),
		file,
		origin,
		before,
		after,
		instead,
	})
}

/// Of several settings those with which the tool still works, each tried beside
/// those before it, and as often as another one of them makes a difference. With
/// them come the others, with why.
fn that_hold<'a>(
	list: &dyn Fn() -> Listing,
	file: &Path,
	text: &str,
	all: &[&'a (Vec<String>, Value)],
) -> (Vec<&'a (Vec<String>, Value)>, Refused) {
	let mut kept: Vec<&'a (Vec<String>, Value)> = Vec::new();
	let mut left = all.to_vec();
	let mut text = text.to_owned();
	loop {
		let mut refused = Refused::new();
		let count = left.len();
		left.retain(|&it| {
			let (path, value) = it;
			let tried = changed(&text, path, Some(value)).and_then(|new| {
				supposing(file, &new, list).broken.map_or(Ok(new), Err)
			});
			match tried {
				Ok(new) => {
					text = new;
					kept.push(it);
					false
				}
				Err(why) => {
					refused.push((path.clone(), why));
					true
				}
			}
		});
		if left.len() == count || left.is_empty() {
			return (kept, refused);
		}
	}
}

/// Those that were refused, by their names, each with why.
pub type Refused = Vec<(Vec<String>, String)>;

/// Looks over the change of several settings in one file, as [`weigh`] does
/// with one: together, since one may count only with another. Those that the tool
/// does not take there are left out and told. There is no change where the file
/// says all of it already.
///
/// # Errors
/// That none can be changed there, in words for the person.
pub fn weigh_all(
	list: &dyn Fn() -> Listing,
	origin: Origin,
	all: &[(Vec<String>, Value)],
) -> Result<(Option<Change>, Refused), String> {
	let now = list();
	let mut files = now.files.iter();
	let file = files.find(|(of, _)| *of == origin).map(|(_, file)| file);
	let file = file.ok_or("There is no file for that")?.clone();
	meant(&file, origin)?;
	let before = match fs::read_to_string(&file) {
		Ok(text) => Some(text),
		Err(why) if why.kind() == io::ErrorKind::NotFound => None,
		Err(why) => return Err(format!("{}: {why}", file.display())),
	};
	let mut wanted: Vec<&(Vec<String>, Value)> = all.iter().collect();
	let mut refused = Refused::new();
	let text = before.clone().unwrap_or_default();
	loop {
		let mut after = text.clone();
		wanted.retain(|(path, value)| {
			match changed(&after, path, Some(value)) {
				Ok(text) => {
					after = text;
					true
				}
				Err(why) => {
					refused.push((path.clone(), why));
					false
				}
			}
		});
		let then = supposing(&file, &after, list);
		if then.broken.is_some() && now.broken.is_none() {
			// Those that a review could not go by are found one by one.
			let (kept, broken) = that_hold(list, &file, &text, &wanted);
			wanted = kept;
			refused.extend(broken);
			continue;
		}
		let count = wanted.len();
		wanted.retain(|(path, _)| {
			let mut settings = then.settings.iter();
			let its = settings.find(|it| it.path == *path);
			let given = its.map_or(&[][..], |it| &it.given);
			let counts = given.iter().any(|it| it.file.as_ref() == Some(&file));
			if !counts {
				let name = path.join(".");
				let mut why = then.mistakes.iter();
				let why = why.find(|it| it.contains(&name)).cloned();
				let why =
					why.unwrap_or_else(|| "it does not count there".into());
				refused.push((path.clone(), why));
			}
			counts
		});
		if wanted.len() < count {
			continue;
		}
		let change = Change {
			path: Vec::new(),
			file,
			origin,
			instead: None,
			after,
			before,
		};
		let is_new = change.after != change.before.as_deref().unwrap_or("");
		return Ok((is_new.then_some(change), refused));
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A path of names.
	fn path(name: &str) -> Vec<String> {
		name.split('/').map(str::to_owned).collect()
	}

	/// A file as people write them.
	const TEXT: &str = "# Mine.\n[limits]  # for jobs\n  minutes = 5 # short\n\
		break = { gb = 4 }\n\n# Next.\n[handoff]\nread = [\n  \"a\", # one\n  \
		\"b\",\n]\n[empty]\n[open.with]\n\"*.md\" = 'code'\n";

	/// Changes the text, and gives the lines that went and those that came.
	fn change(name: &str, value: Option<&str>) -> (String, String) {
		let value = value.map(|it| {
			let table: Table = format!("it = {it}").parse().expect("right");
			table["it"].clone()
		});
		// What holds with one way to end a line holds with the other.
		let windows = TEXT.replace('\n', "\r\n");
		let of = |text: &str| {
			changed(text, &path(name), value.as_ref()).expect("it is changed")
		};
		let new = of(TEXT);
		assert_eq!(of(&windows), new.replace('\n', "\r\n"));
		let (went, came) = difference(TEXT, &new);
		(went.join("|"), came.join("|"))
	}

	#[test]
	fn only_the_value_changes() {
		let line = |text: &str| text.to_owned();
		assert_eq!(
			change("limits/minutes", Some("70")),
			(
				line("  minutes = 5 # short"),
				line("  minutes = 70 # short")
			)
		);
		assert_eq!(
			change("limits/break/gb", Some("8")),
			(line("break = { gb = 4 }"), line("break = { gb = 8 }"))
		);
		assert_eq!(
			change("open/with/*.md", Some("\"zed\"")).1,
			"\"*.md\" = \"zed\""
		);
		assert_eq!(change("handoff/read", Some("[\"c\"]")).1, "read = [\"c\"]");
	}

	#[test]
	fn a_new_one_goes_into_its_table() {
		for (name, came) in [
			("limits/hours", "  hours = 1"),
			("limits/break/minutes", "break = { gb = 4, minutes = 1 }"),
			("handoff/more", "more = 1"),
			("empty/one", "one = 1"),
			("open/with/*.rs", "\"*.rs\" = 1"),
			("agents/silent", "|[agents]|silent = 1"),
			("quick/a.b/c", "|[quick.\"a.b\"]|c = 1"),
		] {
			let (went, new) = change(name, Some("1"));
			assert_eq!(new, came, "{name}");
			let is_same_line = name == "limits/break/minutes";
			assert_eq!(went.is_empty(), !is_same_line, "{name}: {went}");
		}
		let new = changed("", &path("a/b"), Some(&Value::from(1)));
		assert_eq!(new.as_deref(), Ok("[a]\nb = 1\n"));
		// Of a file whose last line has no end.
		let new = changed("[a]\nc = 2", &path("a/b"), Some(&Value::from(1)));
		assert_eq!(new.as_deref(), Ok("[a]\nc = 2\nb = 1\n"));
		let new = changed("[a]", &path("a/b"), Some(&Value::from(1)));
		assert_eq!(new.as_deref(), Ok("[a]\nb = 1\n"));
		let new = changed("[c]", &path("a/b"), Some(&Value::from(1)));
		assert_eq!(new.as_deref(), Ok("[c]\n\n[a]\nb = 1\n"));
	}

	#[test]
	fn one_outside_of_all_tables_stands_before_them() {
		let side = Value::from("side");
		for (before, after) in [
			("", "layout = \"side\"\n"),
			("[a]\nb = 1\n", "layout = \"side\"\n\n[a]\nb = 1\n"),
			(
				"# Mine.\nc = 1 # one\n\n[a]\nb = 1\n",
				"# Mine.\nc = 1 # one\nlayout = \"side\"\n\n[a]\nb = 1\n",
			),
		] {
			let new = changed(before, &["layout".into()], Some(&side));
			assert_eq!(new.as_deref(), Ok(after), "{before}");
		}
	}

	#[test]
	fn one_is_taken_out_and_what_is_said_above_it_stays() {
		assert_eq!(
			change("limits/minutes", None),
			("  minutes = 5 # short".into(), String::new())
		);
		let (went, _) = change("handoff/read", None);
		assert_eq!(went, "read = [|  \"a\", # one|  \"b\",|]");
		for name in ["limits/break/gb", "limits/none", "limits"] {
			assert!(changed(TEXT, &path(name), None).is_err(), "{name}");
		}
	}

	/// Whatever a file is like, the change is made as it was meant or not at
	/// all.
	#[test]
	fn what_cannot_be_changed_alone_is_refused() {
		let one = Value::from(1);
		for (text, name) in [
			("a.b = 1\n", "a/c"),
			("a = 1\n", "a/c"),
			("[a", "a/c"),
			("[[a]]\nb = 1\n", "a/b"),
			("[a.b]\nc = 1\n", "a/b"),
		] {
			if let Ok(new) = changed(text, &path(name), Some(&one)) {
				let new: Table = new.parse().expect("it is right");
				let mut meant: Table = text.parse().expect("it is right");
				put(&mut meant, &path(name), Some(one.clone()));
				assert_eq!(new, meant, "{text}");
			}
		}
		assert!(changed("a = 1\n", &path("a/c"), Some(&one)).is_err());
		assert!(changed("[a", &path("a/c"), Some(&one)).is_err());
	}

	#[test]
	fn what_is_typed_is_read_by_its_form() {
		let read = |form: &Form, text: &str| form.read(text);
		let texts = |all: &[&str]| {
			Ok(Some(Value::Array(
				all.iter().copied().map(Value::from).collect(),
			)))
		};
		assert_eq!(read(&Form::Number, " 5 "), Ok(Some(Value::from(5))));
		assert!(read(&Form::Number, "5 GB").is_err());
		assert_eq!(read(&Form::Number, ""), Ok(None));
		assert_eq!(read(&Form::Texts, "a, b c,"), texts(&["a", "b c"]));
		assert_eq!(read(&Form::Texts, "[\"a, b\"]"), texts(&["a, b"]));
		assert_eq!(read(&Form::Texts, "[]"), texts(&[]));
		assert!(read(&Form::Texts, "[\"a").is_err());
		let some = Value::Array(vec![Value::from(30), Value::from(45)]);
		assert_eq!(read(&Form::Numbers, "30, 45"), Ok(Some(some.clone())));
		assert!(read(&Form::Numbers, "30, x").is_err());
		let one = Form::OneOf(vec!["low".into(), "max".into()]);
		assert_eq!(read(&one, "max"), Ok(Some(Value::from("max"))));
		assert!(read(&one, "mix").is_err());
		assert!(read(&Form::Elsewhere(IN_ITS_FILE), "x").is_err());
		// And what is there is typed so that it reads as the same.
		let sentence = Value::Array(vec![Value::from("a, b"), "c".into()]);
		let empty = Value::Array(Vec::new());
		for value in [some, sentence, empty, Value::from(3), Value::from("x")] {
			let form = Form::of(&value);
			assert_eq!(read(&form, &typed(&value)), Ok(Some(value)));
		}
	}

	/// What a link leads to is written, but nothing that is not there, and
	/// nothing out of a project.
	#[cfg(unix)]
	#[test]
	fn a_link_leads_nowhere_unsaid() {
		use std::os::unix::fs::symlink;
		let held = std::env::temp_dir()
			.join(format!("tool-screen-links-{}", std::process::id()));
		let folder = held.join("app/.claude");
		fs::create_dir_all(&folder).expect("it is made");
		let (file, away) = (folder.join("x.toml"), held.join("mine.toml"));
		symlink(&away, &file).expect("it is linked");
		for origin in [Origin::Own, Origin::Project] {
			let why = write(&file, origin, None, "a = 1\n");
			assert!(why.expect_err("it is gone").contains("not there"));
		}
		fs::write(&away, "a = 1\n").expect("it is written");
		let before = Some("a = 1\n");
		let why = write(&file, Origin::Project, before, "a = 2\n");
		assert!(why.expect_err("it is away").contains("out of the project"));
		write(&file, Origin::Own, before, "a = 2\n").expect("it is theirs");
		assert_eq!(fs::read_to_string(&away).expect("it reads"), "a = 2\n");
		let left = fs::symlink_metadata(&file).expect("it is there");
		assert!(left.is_symlink());
		fs::remove_dir_all(&held).expect("it goes");
	}

	#[test]
	fn a_file_that_changed_meanwhile_is_left_alone() {
		let held = std::env::temp_dir()
			.join(format!("tool-screen-write-{}", std::process::id()));
		let file = held.join("deep/one.toml");
		write(&file, Origin::Own, None, "a = 1\n").expect("it is made");
		assert!(write(&file, Origin::Own, None, "a = 2\n").is_err());
		assert!(write(&file, Origin::Own, Some("a = 3\n"), "a = 2\n").is_err());
		write(&file, Origin::Own, Some("a = 1\n"), "a = 2\n")
			.expect("it is written");
		assert_eq!(read(&file).expect("it reads"), "a = 2\n");
		let said = supposing(&file, "a = 9\n", || {
			(read(&file).expect("it reads"), is_there(&file))
		});
		assert_eq!(said, ("a = 9\n".into(), true));
		assert_eq!(read(&file).expect("it reads"), "a = 2\n");
		let left = fs::read_dir(held.join("deep")).expect("it reads").count();
		assert_eq!(left, 1, "nothing else is left there");
		fs::remove_dir_all(&held).expect("it goes");
	}
}
