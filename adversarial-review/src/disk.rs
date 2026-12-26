//! What a review holds on disk: its run's folder, the copy that its reviewer
//! read, and what was removed of that when the review ended.

use std::{
	collections::HashSet,
	fs::{self, Metadata},
	path::Path,
};

use serde_json::{Value, json};

use crate::{exact, json::Object};

/// How many names of what was removed are told in words.
const NAMED: usize = 3;

/// How many of them are kept at all.
const KEPT: usize = 20;

/// How much there is of files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sum {
	/// How many there are.
	pub files: u64,
	/// How large they are together, in bytes.
	pub bytes: u64,
}

impl Sum {
	/// What `run.json` keeps of it.
	fn kept(self) -> Value {
		json!({"files": self.files, "bytes": self.bytes})
	}

	/// Reads it from what `run.json` kept.
	fn read(raw: &Value) -> Result<Self, String> {
		let count = |key: &str| {
			raw.get(key)
				.and_then(Value::as_u64)
				.ok_or_else(|| format!("field '{key}' must be a whole number"))
		};
		Ok(Self {
			files: count("files")?,
			bytes: count("bytes")?,
		})
	}
}

/// Counts files, each once however many names it has.
#[derive(Default)]
pub(crate) struct Counter {
	/// The files with several names that were counted.
	seen: HashSet<(u64, u64)>,
}

/// What a file with several names is known by again; `None` for one that has
/// only one.
#[cfg(unix)]
fn known_by(about: &Metadata) -> Option<(u64, u64)> {
	use std::os::unix::fs::MetadataExt;
	(about.nlink() > 1).then(|| (about.dev(), about.ino()))
}

/// What a file with several names is known by again. Windows does not say it
/// without opening each, so there such a one counts for every name.
#[cfg(not(unix))]
fn known_by(_: &Metadata) -> Option<(u64, u64)> {
	None
}

impl Counter {
	/// Counts a file, or what is in a folder, but for what has a name to pass
	/// over. Links are not followed: they could lead anywhere, and round in a
	/// circle.
	pub(crate) fn count(&mut self, path: &Path, passed_over: &str) -> Sum {
		let mut sum = Sum::default();
		let mut open = vec![path.to_owned()];
		while let Some(path) = open.pop() {
			let Ok(about) = fs::symlink_metadata(&path) else {
				continue;
			};
			if path.file_name().is_some_and(|name| name == passed_over) {
				continue;
			}
			if about.is_dir() {
				let entries = fs::read_dir(&path).into_iter().flatten();
				open.extend(entries.flatten().map(|entry| entry.path()));
			} else if about.is_file()
				&& known_by(&about).is_none_or(|id| self.seen.insert(id))
			{
				sum.files += 1;
				sum.bytes += about.len();
			}
		}
		sum
	}
}

/// Counts all that lies at a path.
pub(crate) fn sum_of(path: &Path) -> Sum {
	Counter::default().count(path, "")
}

/// What was removed from a copy when its review ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Removed {
	/// The first files and folders of it, from the copy's top.
	pub names: Vec<String>,
	/// How many there were.
	pub count: usize,
	/// How much was in them.
	pub sum: Sum,
	/// Why some or all of it is still there; empty where it is not.
	pub trouble: String,
}

impl Removed {
	/// Adds one that was removed.
	pub(crate) fn add(&mut self, name: String, sum: Sum) {
		self.count += 1;
		self.sum.files += sum.files;
		self.sum.bytes += sum.bytes;
		if self.names.len() < KEPT {
			self.names.push(name);
		}
	}

	/// It in words, to follow others; empty for nothing.
	fn words(&self) -> String {
		let mut words = String::new();
		if self.count > 0 {
			let named: Vec<&str> =
				self.names.iter().take(NAMED).map(String::as_str).collect();
			let more = if self.count > named.len() {
				format!(" and {} more", self.count - named.len())
			} else {
				String::new()
			};
			words = format!(
				"; {} that git ignores removed from the copy ({}{more})",
				size(self.sum.bytes),
				named.join(", ")
			);
		}
		if !self.trouble.is_empty() {
			let what = if self.count > 0 {
				"some could not be"
			} else {
				"nothing was removed from the copy"
			};
			words.push_str(&format!("; {what}: {}", self.trouble));
		}
		words
	}
}

/// What a review holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Holds {
	/// What is in its run's folder.
	pub run: Sum,
	/// What is in its copy; `None` where it has none.
	pub copy: Option<Sum>,
	/// What was removed from that at the end; `None` where nobody tried.
	pub removed: Option<Removed>,
}

impl Holds {
	/// What a run holds now. `home` is the person's own folder.
	pub(crate) fn now(run: &Path, home: Option<&Path>) -> Self {
		let copy = home.and_then(|home| exact::copy_of(run, home));
		Self {
			run: sum_of(run),
			copy: copy.map(|copy| sum_of(&copy)),
			removed: None,
		}
	}

	/// How large all of it is, in bytes.
	pub(crate) fn bytes(&self) -> u64 {
		self.run.bytes + self.copy.map_or(0, |copy| copy.bytes)
	}

	/// It in words, such as `193.5 MB: 128.4 MB in the run's folder, 65.1 MB
	/// in the copy`.
	#[must_use]
	pub fn words(&self) -> String {
		let mut words = size(self.bytes());
		if let Some(copy) = self.copy {
			words.push_str(&format!(
				": {} in the run's folder, {} in the copy",
				size(self.run.bytes),
				size(copy.bytes)
			));
		}
		words
			+ &self
				.removed
				.as_ref()
				.map(Removed::words)
				.unwrap_or_default()
	}

	/// What `run.json` keeps of it.
	pub(crate) fn kept(&self) -> Value {
		let mut kept = json!({"run": self.run.kept()});
		if let Some(copy) = self.copy {
			kept["copy"] = copy.kept();
		}
		if let Some(removed) = &self.removed {
			kept["removed"] = json!({
				"names": removed.names, "count": removed.count,
				"files": removed.sum.files, "bytes": removed.sum.bytes,
				"trouble": removed.trouble,
			});
		}
		kept
	}

	/// Reads it from what `run.json` kept.
	///
	/// # Errors
	/// Which field is wrong.
	pub(crate) fn read(raw: &Object) -> Result<Self, String> {
		let removed = |raw: &Value| {
			let names = raw.get("names").and_then(Value::as_array);
			let names = names.into_iter().flatten().filter_map(Value::as_str);
			let count = raw.get("count").and_then(Value::as_u64);
			let trouble = raw.get("trouble").and_then(Value::as_str);
			Ok::<_, String>(Removed {
				names: names.map(str::to_owned).collect(),
				count: count
					.and_then(|count| usize::try_from(count).ok())
					.ok_or("field 'count' must be a whole number")?,
				sum: Sum::read(raw)?,
				trouble: trouble.unwrap_or_default().to_owned(),
			})
		};
		Ok(Self {
			run: Sum::read(raw.get("run").unwrap_or(&Value::Null))?,
			copy: raw.get("copy").map(Sum::read).transpose()?,
			removed: raw.get("removed").map(removed).transpose()?,
		})
	}

	/// The same as an agent is told.
	pub(crate) fn told(&self) -> Value {
		let mut told_of = self.kept();
		told_of["words"] = self.words().into();
		told_of
	}
}

/// A size as it is shown, by thousands.
pub(crate) fn size(bytes: u64) -> String {
	let mut size = bytes as f64;
	for unit in ["bytes", "KB", "MB"] {
		// What would be shown as 1000 is one of the next unit.
		if size < 999.95 {
			return if unit == "bytes" {
				format!("{bytes} bytes")
			} else {
				format!("{size:.1} {unit}")
			};
		}
		size /= 1000.0;
	}
	format!("{size:.1} GB")
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A size reads the same as elsewhere on a computer.
	#[test]
	fn a_size_has_its_unit() {
		for (bytes, words) in [
			(0, "0 bytes"),
			(999, "999 bytes"),
			(1000, "1.0 KB"),
			(999_960, "1.0 MB"),
			(1_250_000, "1.2 MB"),
			(3_100_000_000, "3.1 GB"),
		] {
			assert_eq!(size(bytes), words);
		}
	}

	/// Cargo gives what it builds two names, and it takes the room of one.
	#[cfg(unix)]
	#[test]
	fn a_file_with_two_names_counts_once() {
		let held = tempfile::tempdir().expect("a folder can be made");
		let file = held.path().join("a");
		fs::write(&file, [0; 700]).expect("written");
		fs::hard_link(&file, held.path().join("b")).expect("linked");
		fs::write(held.path().join("c"), [0; 50]).expect("written");
		std::os::unix::fs::symlink(held.path(), held.path().join("round"))
			.expect("linked");
		let sum = sum_of(held.path());
		assert_eq!((sum.files, sum.bytes), (2, 750));
	}

	/// All that is told can be told again from what was kept.
	#[test]
	fn what_is_held_is_read_as_it_was_kept() {
		let mut removed = Removed::default();
		for name in ["a/", "b", "c", "d", "e"] {
			let (files, bytes) = (2, 2_040_000_000);
			removed.add(name.into(), Sum { files, bytes });
		}
		removed.trouble = "f: in use".into();
		let (files, bytes) = (9, 65_100_000);
		let holds = Holds {
			run: Sum {
				files: 3,
				bytes: 128_400_000,
			},
			copy: Some(Sum { files, bytes }),
			removed: Some(removed),
		};
		let Value::Object(kept) = holds.kept() else {
			panic!("it is an object");
		};
		assert_eq!(Holds::read(&kept), Ok(holds.clone()));
		assert_eq!(
			holds.words(),
			"193.5 MB: 128.4 MB in the run's folder, 65.1 MB in the copy; \
			 10.2 GB that git ignores removed from the copy (a/, b, c and 2 \
			 more); some could not be: f: in use"
		);
	}
}
