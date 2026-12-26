//! What reviewers left in a run's folder: the small projects on which they
//! tried things. They stay with the run, so that a mend can be tried against
//! them.

use std::{fs, path::Path};

use serde_json::{Value, json};

use crate::{
	disk::{Counter, size},
	json::Object,
};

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

/// How many files a program from before 0.18.0 counted at most.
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
	/// Whether there may be more of both: it was counted no further than
	/// 10,000 files.
	pub is_cut: bool,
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
	/// Counts what is in a run's folder and not the run's own; `None` for
	/// nothing.
	pub(crate) fn of(run: &Path) -> Option<Self> {
		let mut left = Self::default();
		let mut counter = Counter::default();
		for entry in fs::read_dir(run).ok()?.flatten() {
			let name = entry.file_name().to_string_lossy().into_owned();
			if is_own(&name) {
				continue;
			}
			// Each trial is a repository, by the brief.
			let sum = counter.count(&entry.path(), ".git");
			if sum.files > 0 {
				left.names.push(name);
				left.files += sum.files;
				left.bytes += sum.bytes;
			}
		}
		left.names.sort();
		(left.files > 0).then_some(left)
	}

	/// What `run.json` keeps of it.
	pub(crate) fn kept(&self) -> Value {
		json!({
			"names": self.names, "files": self.files, "bytes": self.bytes,
			"is_whole": !self.is_cut,
		})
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
		let files = count("files")?;
		Ok(Self {
			names: names.map(str::to_owned).collect(),
			files,
			bytes: count("bytes")?,
			is_cut: files > MOST && raw.get("is_whole") != Some(&true.into()),
		})
	}

	/// How much it is, such as `3 files, 1.2 MB`.
	#[must_use]
	pub fn words(&self) -> String {
		let size = size(self.bytes);
		match self.files {
			1 => format!("1 file, {size}"),
			_ if self.is_cut => {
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

#[cfg(test)]
mod tests {
	use super::*;

	/// However many files there are, all count: 10 GB once passed for 500 KB.
	#[test]
	fn all_that_is_left_is_counted() {
		let run = tempfile::tempdir().expect("a folder can be made");
		for name in ["a", "b", "c"] {
			let folder = run.path().join(name);
			fs::create_dir(&folder).expect("it is made");
			for file in 0..=MOST / 2 {
				fs::write(folder.join(file.to_string()), "1").expect("written");
			}
		}
		fs::create_dir(run.path().join("empty")).expect("it is made");
		let left = Left::of(run.path()).expect("there is something");
		assert_eq!(left.names, ["a", "b", "c"]);
		assert_eq!(left.words(), "15003 files, 15.0 KB");
		let Value::Object(kept) = left.kept() else {
			panic!("it is an object");
		};
		assert_eq!(Left::read(&kept), Ok(left));
	}

	/// A run from before that was counted no further than some most.
	#[test]
	fn an_old_count_is_told_as_it_was() {
		let kept = r#"{"names": ["a"], "files": 10001, "bytes": 583900}"#;
		let kept = crate::json::object(kept).expect("it is JSON");
		let left = Left::read(&kept).expect("it is read");
		assert_eq!(left.words(), "more than 10000 files, more than 583.9 KB");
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
