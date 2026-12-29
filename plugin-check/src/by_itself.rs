//! The check as a chat starts it, where the person turned that on.

use std::{
	fs::{self, File, TryLockError},
	path::{Path, PathBuf},
	time::Duration,
};

use serde_json::{Map, Value, json};

use crate::{Outcome, check, home, top, version};

/// How long a version that failed is left alone.
const A_DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// The word by which the check's own entry in the settings is known.
const AT_START: &str = "--at-start";
/// How much is told of one failure, in characters.
const MOST: usize = 500;

/// Which version of Claude Code passed last, and which failed.
pub(crate) struct Passed {
	/// Where it is kept.
	folder: PathBuf,
}

impl Passed {
	/// That of the person with this home folder.
	pub(crate) fn of(home: &Path) -> Self {
		Self {
			folder: home.join(".cache/plugins-skills"),
		}
	}

	/// The file with the version that passed.
	fn passed(&self) -> PathBuf {
		self.folder.join("claude-code-checked")
	}

	/// The file with the version that failed when it was tried by itself.
	fn failed(&self) -> PathBuf {
		self.folder.join("claude-code-failed")
	}

	/// Whether a file names this version.
	fn names(file: &Path, version: &str) -> bool {
		fs::read_to_string(file).is_ok_and(|it| it.trim() == version)
	}

	/// Whether this version passed.
	pub(crate) fn has_passed(&self, version: &str) -> bool {
		Self::names(&self.passed(), version)
	}

	/// Keeps that this version passed.
	pub(crate) fn passes(&self, version: &str) -> Outcome<()> {
		fs::create_dir_all(&self.folder)?;
		Ok(fs::write(self.passed(), format!("{version}\n"))?)
	}

	/// Whether a chat that starts is to try this version: not one that passed,
	/// nor one that failed within a day.
	fn is_due(&self, version: &str) -> bool {
		if self.has_passed(version) {
			return false;
		}
		let failed = self.failed();
		let is_fresh = || {
			let changed = fs::metadata(&failed).and_then(|it| it.modified());
			changed.is_ok_and(|it| it.elapsed().is_ok_and(|age| age < A_DAY))
		};
		!(Self::names(&failed, version) && is_fresh())
	}
}

/// Has every new chat in a project start the check, or no longer, and says
/// which. Only the person's own settings for the project are changed, which git
/// ignores, and nothing else in them.
pub(crate) fn set(project: &Path, is_on: bool) -> Outcome<&'static str> {
	let file = project.join(".claude/settings.local.json");
	let mut settings: Map<String, Value> = if file.exists() {
		serde_json::from_str(&fs::read_to_string(&file)?)
			.map_err(|error| format!("{}: {error}", file.display()))?
	} else {
		Map::new()
	};
	change(&mut settings, is_on, project).ok_or_else(|| {
		format!("{}: hooks are not as expected", file.display())
	})?;
	fs::create_dir_all(project.join(".claude"))?;
	let text = serde_json::to_string_pretty(&settings)?;
	fs::write(file, text + "\n")?;
	Ok(if is_on {
		"On: a chat that starts in this project tries a version of Claude Code \
		 that has not passed yet."
	} else {
		"Off: it runs only when you start it."
	})
}

/// Puts the check's entry into settings, or takes it out. `None` where they
/// have another form than Claude Code's.
fn change(
	settings: &mut Map<String, Value>,
	is_on: bool,
	project: &Path,
) -> Option<()> {
	let hooks = settings.entry("hooks").or_insert_with(|| json!({}));
	let hooks = hooks.as_object_mut()?;
	let starts = hooks.entry("SessionStart").or_insert_with(|| json!([]));
	let starts = starts.as_array_mut()?;
	starts.retain(|entry| {
		let mut all = entry["hooks"].as_array().into_iter().flatten();
		!all.any(|it| {
			let words = it["args"].as_array();
			words.is_some_and(|it| it.iter().any(|word| word == AT_START))
		})
	});
	if is_on {
		let crate_file = project.join("plugin-check/Cargo.toml");
		// By cargo, so that it is always built from what the checkout has.
		starts.push(json!({"matcher": "startup|resume", "hooks": [{
			"type": "command",
			"command": "cargo",
			"args": ["run", "--quiet", "--release", "--manifest-path",
				crate_file, "--", AT_START],
			"async": true,
			"timeout": 900,
		}]}));
	}
	if starts.is_empty() {
		hooks.shift_remove("SessionStart");
	}
	if hooks.is_empty() {
		settings.shift_remove("hooks");
	}
	Some(())
}

/// The check beside a chat that starts. It prints nothing, but for what broke:
/// Claude gets that with the person's next message.
pub(crate) fn start() -> Outcome<()> {
	let version = version()?;
	let passed = Passed::of(&home()?);
	if !passed.is_due(&version) {
		return Ok(());
	}
	fs::create_dir_all(&passed.folder)?;
	let lock = File::create(passed.folder.join("claude-code-check.lock"))?;
	match lock.try_lock() {
		Ok(()) => {}
		// Another chat does it.
		Err(TryLockError::WouldBlock) => return Ok(()),
		Err(TryLockError::Error(error)) => return Err(error.into()),
	}
	let broken: Vec<String> = match check(true) {
		Ok(found) => found
			.into_iter()
			.filter_map(|it| {
				let wrong: String = it.wrong?.chars().take(MOST).collect();
				Some(format!("- {}: {wrong}", it.what))
			})
			.collect(),
		Err(error) => vec![format!("- the check could not run: {error}")],
	};
	if broken.is_empty() {
		return passed.passes(&version);
	}
	fs::write(passed.failed(), format!("{version}\n"))?;
	println!("{}", told(&version, &broken));
	Ok(())
}

/// What Claude is told of what broke, as Claude Code takes it from a hook.
fn told(version: &str, broken: &[String]) -> Value {
	let words = format!(
		"The plugins of this project were tried with Claude Code {version}, \
		 which is new here. Checks that failed: {}. Tell the person so in \
		 plain words, with what it means for them. It may also be the network \
		 or a used up limit, so run `cargo run --release` in {} once more \
		 before you call a plugin broken. Mend nothing unasked.\n{}",
		broken.len(),
		top().join("plugin-check").display(),
		broken[..broken.len().min(8)].join("\n")
	);
	json!({"hookSpecificOutput": {
		"hookEventName": "SessionStart", "additionalContext": words,
	}})
}

#[cfg(test)]
mod tests {
	use std::time::SystemTime;

	use super::*;

	#[test]
	fn it_is_turned_on_and_off_and_nothing_else_is_changed() {
		let folder = tempfile::tempdir().expect("a folder");
		let file = folder.path().join(".claude/settings.local.json");
		let read = || -> Value {
			let text = fs::read_to_string(&file).expect("it is there");
			serde_json::from_str(&text).expect("it is JSON")
		};
		set(folder.path(), true).expect("it is on");
		set(folder.path(), true).expect("it is on");
		let starts = &read()["hooks"]["SessionStart"];
		assert_eq!(starts.as_array().map(Vec::len), Some(1));
		assert_eq!(starts[0]["hooks"][0]["async"], true);
		set(folder.path(), false).expect("it is off");
		assert_eq!(read(), json!({}));
		let own = json!({"model": "x", "hooks": {"Stop": [], "SessionStart":
			[{"hooks": [{"type": "command", "command": "echo"}]}]}, "a": 1});
		fs::write(&file, own.to_string()).expect("it is written");
		set(folder.path(), true).expect("it is on");
		let starts = &read()["hooks"]["SessionStart"];
		assert_eq!(starts.as_array().map(Vec::len), Some(2));
		set(folder.path(), false).expect("it is off");
		assert_eq!(read(), own);
		// What it does not understand stays as it is.
		for odd in ["{", "{\"hooks\": 1}"] {
			fs::write(&file, odd).expect("it is written");
			assert!(set(folder.path(), true).is_err());
			assert_eq!(fs::read_to_string(&file).expect("there"), odd);
		}
	}

	#[test]
	fn a_version_is_tried_until_it_passes_and_once_a_day() {
		let home = tempfile::tempdir().expect("a folder");
		let passed = Passed::of(home.path());
		assert!(passed.is_due("1.0"));
		passed.passes("1.0").expect("it is kept");
		assert!(!passed.is_due("1.0") && passed.is_due("1.1"));
		fs::write(passed.failed(), "1.1\n").expect("it is kept");
		assert!(!passed.is_due("1.1") && passed.is_due("1.2"));
		let file = File::options().write(true).open(passed.failed());
		let before = SystemTime::now() - A_DAY * 2;
		file.and_then(|it| it.set_modified(before))
			.expect("it ages");
		assert!(passed.is_due("1.1"));
	}
}
