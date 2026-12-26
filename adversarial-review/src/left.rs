//! What reviewers left in a run's folder: the small projects on which they
//! tried things. They stay with the run, so that a mend can be tried against
//! them.

use std::{fs, path::Path};

use serde_json::{Value, json};

use crate::json::Object;

/// What is the run's own. A file that is being written has a name that begins
/// with one of these.
const OWN: [&str; 18] = [
	"run.json",
	"brief.md",
	"findings.jsonl",
	"checks.jsonl",
	"not_checked.jsonl",
	"conclusions.jsonl",
	"coverage.jsonl",
	"costs.jsonl",
	"left_out.jsonl",
	"earlier.jsonl",
	"rechecks.jsonl",
	"writer_checks.jsonl",
	"git_ignored.jsonl",
	"scope.txt",
	"parts",
	"change.patch",
	"report.html",
	"lock",
];

/// How many files are counted at most.
const MOST: u64 = 10_000;

/// What was left.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Left {
	/// The files and folders of it at the top of the run's folder, by name.
	pub names: Vec<String>,
	/// How many files there are.
	pub files: u64,
	/// How large they are together, in bytes.
	pub bytes: u64,
}

/// Whether a name at the top of a run's folder is of the run's own.
fn is_own(name: &str) -> bool {
	let is_being_written = |own: &&str| {
		name.strip_prefix(*own)
			.is_some_and(|rest| rest.starts_with('.') && rest.ends_with(".tmp"))
	};
	OWN.contains(&name) || OWN.iter().any(is_being_written)
}

impl Left {
	/// Counts a file, or what is in a folder. Links are not followed: they
	/// could lead anywhere, and round in a circle. Says whether there was any.
	fn add(&mut self, path: &Path) -> bool {
		let mut has_any = false;
		let mut open = vec![path.to_owned()];
		while let Some(path) = open.pop() {
			let Ok(about) = fs::symlink_metadata(&path) else {
				continue;
			};
			// Each trial is a repository, by the brief.
			if path.ends_with(".git") {
				continue;
			}
			if about.is_dir() {
				let entries = fs::read_dir(&path).into_iter().flatten();
				open.extend(entries.flatten().map(|entry| entry.path()));
			} else if about.is_file() {
				has_any = true;
				if self.files >= MOST {
					self.files = MOST + 1;
					break;
				}
				self.files += 1;
				self.bytes += about.len();
			}
		}
		has_any
	}

	/// Counts what is in a run's folder and not the run's own; `None` for
	/// nothing.
	pub(crate) fn of(run: &Path) -> Option<Self> {
		let mut left = Self::default();
		for entry in fs::read_dir(run).ok()?.flatten() {
			let name = entry.file_name().to_string_lossy().into_owned();
			if is_own(&name) {
				continue;
			}
			if left.add(&entry.path()) {
				left.names.push(name);
			}
		}
		left.names.sort();
		(left.files > 0).then_some(left)
	}

	/// What `run.json` keeps of it.
	pub(crate) fn kept(&self) -> Value {
		json!({"names": self.names, "files": self.files, "bytes": self.bytes})
	}

	/// Reads it from what `run.json` kept.
	///
	/// # Errors
	/// Which field is wrong.
	pub(crate) fn read(raw: &Object) -> Result<Self, String> {
		let count = |key: &str| {
			raw.get(key)
				.and_then(Value::as_u64)
				.ok_or_else(|| format!("field '{key}' must be a whole number"))
		};
		let names = raw.get("names").and_then(Value::as_array);
		let names = names.into_iter().flatten().filter_map(Value::as_str);
		Ok(Self {
			names: names.map(str::to_owned).collect(),
			files: count("files")?,
			bytes: count("bytes")?,
		})
	}

	/// How much it is, such as `3 files, 1.2 MB`.
	#[must_use]
	pub fn words(&self) -> String {
		let size = size(self.bytes);
		match self.files {
			1 => format!("1 file, {size}"),
			files if files > MOST => {
				format!("more than {MOST} files, more than {size}")
			}
			files => format!("{files} files, {size}"),
		}
	}

	/// The same as an agent is told.
	pub(crate) fn told(&self) -> Value {
		json!({"words": self.words(), "names": self.names})
	}
}

/// A size as it is shown, by thousands.
fn size(bytes: u64) -> String {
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

	/// Past the most that is counted there may be more, which still has a name.
	#[test]
	fn all_that_is_left_is_named() {
		let run = tempfile::tempdir().expect("a folder can be made");
		for name in ["a", "b", "c"] {
			let folder = run.path().join(name);
			fs::create_dir(&folder).expect("it is made");
			for file in 0..=MOST / 2 {
				fs::write(folder.join(file.to_string()), "").expect("written");
			}
		}
		fs::create_dir(run.path().join("empty")).expect("it is made");
		let left = Left::of(run.path()).expect("there is something");
		assert_eq!(left.names, ["a", "b", "c"]);
		assert!(left.words().starts_with("more than 10000 files"));
	}

	/// What is being written is no trial.
	#[test]
	fn the_run_s_own_is_not_left() {
		for name in ["run.json", "run.json.812.tmp", "parts", "lock"] {
			assert!(is_own(name), "{name}");
		}
		for name in ["trials", "run.json.bak", "repro", "report.html2"] {
			assert!(!is_own(name), "{name}");
		}
	}
}
