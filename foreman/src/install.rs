//! A copy of this program at a path that stays, for the person to start.
//!
//! The plugin brings the program in a folder of Claude Code's whose path
//! changes with each version. A copy is made when the person asks for one,
//! and from then on replaced by each newer version of the plugin. It may be
//! running, as somebody's view or a job's runner, while that is done.

use std::{
	env::{self, consts::EXE_SUFFIX},
	fs,
	io::{self, Read},
	path::{Path, PathBuf},
	process::{self, Command, Stdio},
	sync::atomic::{AtomicU32, Ordering},
	thread,
	time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// The program's name, without what Windows adds.
const NAME: &str = "foreman";

/// A name of a few letters that no other copy being made has.
fn token() -> String {
	static COUNT: AtomicU32 = AtomicU32::new(0);
	let count = COUNT.fetch_add(1, Ordering::Relaxed);
	let now = SystemTime::now().duration_since(UNIX_EPOCH);
	let now = now.map_or(0, |since| since.as_nanos());
	format!("{:x}x{now:x}x{count:x}", process::id())
}

/// This program's version.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// How long a copy is given to say its version.
const PATIENCE: Duration = Duration::from_secs(5);

/// How old an unfinished copy is once nobody can be at work on it.
const ABANDONED: Duration = Duration::from_secs(60 * 60);

/// How often the copy's name is tried for. Others may be after it at the
/// same moment, and on Windows a file in use is in the way for a while.
const TRIES: u32 = if cfg!(windows) { 20 } else { 1 };

/// How long to wait between two tries.
const PAUSE: Duration = Duration::from_millis(50);

/// The copy as it is now.
pub(crate) struct Copy {
	/// Its file.
	pub(crate) path: PathBuf,
	/// The version it tells.
	pub(crate) version: String,
}

/// What stands where the copy goes.
enum Found {
	/// Nothing.
	Nothing,
	/// A copy as new as this program or newer, and the version it tells.
	Good(String),
	/// An older copy, or what is no copy at all.
	Bad,
	/// One that did not say its version in time.
	Silent,
}

/// Sees that `folder` has a copy of this program, or of a newer one.
///
/// With `is_update` nobody asked for it: none is made where there is none, and
/// one that says nothing is left, since Windows may be looking a newer one
/// over before it first starts. Nothing is given for either.
///
/// # Errors
/// Why there is no such copy. One that was there before still is.
pub(crate) fn keep(
	folder: &Path,
	is_update: bool,
) -> Result<Option<Copy>, String> {
	let path = folder.join(format!("{NAME}{EXE_SUFFIX}"));
	let is_lost = clear(folder, &path);
	let failed =
		|error: io::Error| format!("the program could not be copied: {error}");
	let mut part = None;
	// Asked again once the new one is ready, since a session with a newer
	// plugin may have put its own there while the old copy was asked.
	loop {
		match find(&path, folder) {
			Found::Good(version) => return Ok(Some(Copy { path, version })),
			Found::Silent if is_update => return Ok(None),
			Found::Nothing if is_update && !is_lost => return Ok(None),
			_ => {}
		}
		let Some(Part(ready)) = &part else {
			fs::create_dir_all(folder).map_err(failed)?;
			let new = part.insert(Part(beside(folder, ".part")));
			env::current_exe()
				.and_then(|this| copy_of(&this, &new.0))
				.and_then(|_| let_run(&new.0))
				.map_err(failed)?;
			continue;
		};
		place(ready, &path).map_err(failed)?;
		let version = VERSION.to_owned();
		return Ok(Some(Copy { path, version }));
	}
}

/// A copy being made, which goes when this does, unless it got its name.
struct Part(PathBuf);

impl Drop for Part {
	fn drop(&mut self) {
		let _ = fs::remove_file(&self.0);
	}
}

/// Makes a file with what another has, and with the date of now. A copy by the
/// system may keep the date of the one copied: unfinished, it would then pass
/// for abandoned, and go while it is made, once somebody else clears up.
fn copy_of(from: &Path, to: &Path) -> io::Result<()> {
	let mut from = fs::File::open(from)?;
	io::copy(&mut from, &mut fs::File::create_new(to)?)?;
	Ok(())
}

/// A path in the folder that nobody else will use, ending in `ending`.
fn beside(folder: &Path, ending: &str) -> PathBuf {
	folder.join(format!("{NAME}.{}{ending}", token()))
}

/// Lets everybody run a file, as a program is, whatever the one it was made
/// from allows.
#[cfg(unix)]
fn let_run(path: &Path) -> io::Result<()> {
	use std::os::unix::fs::PermissionsExt;
	fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

/// Windows tells a program by its name alone.
#[cfg(not(unix))]
#[expect(clippy::unnecessary_wraps, reason = "the other can fail")]
fn let_run(_: &Path) -> io::Result<()> {
	Ok(())
}

/// Looks at what stands at `path`, by asking it for its version.
fn find(path: &Path, folder: &Path) -> Found {
	if fs::symlink_metadata(path).is_err() {
		return Found::Nothing;
	}
	let asked = Instant::now();
	let Some(told) = version_of(path, folder) else {
		return if asked.elapsed() < PATIENCE {
			Found::Bad
		} else {
			Found::Silent
		};
	};
	match told.strip_prefix(NAME).map(str::trim) {
		Some(version) if parts(version) >= parts(VERSION) => {
			Found::Good(version.to_owned())
		}
		_ => Found::Bad,
	}
}

/// What a program says to `--version`; `None` when it fails, or says nothing in
/// time.
fn version_of(program: &Path, folder: &Path) -> Option<String> {
	let mut child = Command::new(program)
		.arg("--version")
		.current_dir(folder)
		.stdin(Stdio::null())
		.stdout(Stdio::piped())
		.stderr(Stdio::null())
		.spawn()
		.ok()?;
	let begun = Instant::now();
	loop {
		match child.try_wait() {
			Ok(Some(status)) if status.success() => break,
			Ok(None) if begun.elapsed() < PATIENCE => {
				thread::sleep(Duration::from_millis(10));
			}
			Ok(Some(_)) => return None,
			_ => {
				let _ = child.kill();
				let _ = child.wait();
				return None;
			}
		}
	}
	// A line fits into what is kept for it, so the program could end first. It
	// may have left another running that has the same output.
	let mut said = [0; 200];
	let count = child.stdout.take()?.read(&mut said).ok()?;
	Some(String::from_utf8_lossy(&said[..count]).into_owned())
}

/// The version of the program that stands where this one was started from, once
/// that is a newer one, as after an update of the plugin: this one goes on as
/// it is until it is started again.
pub(crate) fn newer() -> Option<String> {
	let path = env::current_exe().ok()?;
	newer_at(&path)
}

/// The newest version of the plugin that Claude Code has beside the one that
/// this program is of, where that is a newer one: a chat goes on with the old
/// one until the person loads its plugins anew. Claude Code has each version in
/// a folder of its name. One that lacks the program for here is not whole yet.
pub(crate) fn newer_plugin() -> Option<String> {
	newer_beside(&env::current_exe().ok()?)
}

/// What [`newer_plugin`] gives for the program at `path`.
fn newer_beside(path: &Path) -> Option<String> {
	let own = path.ancestors().find(|it| {
		it.file_name().is_some_and(|name| name == VERSION)
			&& it.join(".claude-plugin/plugin.json").is_file()
	})?;
	let within = path.strip_prefix(own).ok()?;
	let beside = fs::read_dir(own.parent()?).ok()?.flatten();
	let versions = beside
		.filter(|it| it.path().join(within).is_file())
		.filter_map(|it| it.file_name().into_string().ok());
	versions
		.filter(|it| is_newer(it, VERSION))
		.max_by_key(|it| parts(it))
}

/// Whether a version is newer than another.
pub(crate) fn is_newer(one: &str, other: &str) -> bool {
	matches!((parts(one), parts(other)), (Some(one), Some(other)) if one > other)
}

/// The version of the program at `path`, where it is newer than this one.
fn newer_at(path: &Path) -> Option<String> {
	// Linux says so of a program whose file was replaced.
	let path = path.to_str()?;
	let path = Path::new(path.strip_suffix(" (deleted)").unwrap_or(path));
	let told = version_of(path, path.parent()?)?;
	let version = told.strip_prefix(NAME)?.trim();
	(parts(version)? > parts(VERSION)?).then(|| version.to_owned())
}

/// A version's three numbers, by which two are compared.
fn parts(version: &str) -> Option<[u64; 3]> {
	let numbers: Result<Vec<u64>, _> =
		version.split('.').map(str::parse).collect();
	numbers.ok()?.try_into().ok()
}

/// Gives a finished file the copy's name, in place of what has it.
///
/// Windows does not let a running program be replaced, but lets it be
/// renamed. It is then moved aside, for [`clear`] to delete once it ended.
fn place(part: &Path, copy: &Path) -> io::Result<()> {
	let mut tries = 1;
	loop {
		let Err(error) = fs::rename(part, copy) else {
			return Ok(());
		};
		if tries >= TRIES {
			return Err(error);
		}
		tries += 1;
		let folder = copy.parent().unwrap_or(Path::new(""));
		let aside = beside(folder, &format!(".old{EXE_SUFFIX}"));
		if fs::rename(copy, &aside).is_ok() {
			let Err(error) = fs::rename(part, copy) else {
				return Ok(());
			};
			// Better the old one than none, unless another came first.
			if !copy.exists() && fs::rename(&aside, copy).is_err() {
				return Err(error);
			}
		}
		thread::sleep(PAUSE);
	}
}

/// Deletes what earlier runs left in the folder: programs that were moved
/// aside, unless they still run, and copies that were never finished. Gives
/// whether the copy at `copy` was lost: a program was moved aside, and nothing
/// took its place. That one stays until something has.
fn clear(folder: &Path, copy: &Path) -> bool {
	let Ok(entries) = fs::read_dir(folder) else {
		return false;
	};
	let is_there = fs::symlink_metadata(copy).is_ok();
	let mut is_lost = false;
	for entry in entries.flatten() {
		let name = entry.file_name();
		let Some(kind) = name.to_str().and_then(leftover) else {
			continue;
		};
		let is_over = match kind {
			Leftover::Old => {
				is_lost |= !is_there;
				is_there
			}
			Leftover::Part => entry
				.metadata()
				.and_then(|it| it.modified())
				.is_ok_and(|at| {
					at.elapsed().is_ok_and(|since| since > ABANDONED)
				}),
		};
		if is_over {
			// One that runs cannot be deleted, and a later run will try.
			let _ = fs::remove_file(entry.path());
		}
	}
	is_lost
}

/// What a file of this program's own making is.
enum Leftover {
	/// A copy that was moved aside.
	Old,
	/// A copy that is being made, or was given up.
	Part,
}

/// Which leftover a file's name tells of; `None` for any other file.
fn leftover(name: &str) -> Option<Leftover> {
	let rest = name.strip_prefix(NAME)?.strip_prefix('.')?;
	let (token, ending) = rest.split_once('.')?;
	let is_token = !token.is_empty()
		&& token.bytes().all(|byte| byte.is_ascii_alphanumeric());
	match ending {
		_ if !is_token => None,
		"part" => Some(Leftover::Part),
		_ if ending.strip_suffix(EXE_SUFFIX) == Some("old") => {
			Some(Leftover::Old)
		}
		_ => None,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A program is older than any copy that is being made of it; two chats
	/// that started together took each other's away.
	#[test]
	fn a_copy_of_an_old_program_is_not_abandoned() {
		let folder = tempfile::tempdir().expect("a folder can be made");
		let old = folder.path().join("old");
		fs::write(&old, "a program").expect("it is written");
		let long_ago = std::time::SystemTime::now() - ABANDONED * 2;
		fs::File::options()
			.write(true)
			.open(&old)
			.and_then(|file| file.set_modified(long_ago))
			.expect("it is made old");
		let part = beside(folder.path(), ".part");
		copy_of(&old, &part).expect("it is copied");
		clear(folder.path(), &folder.path().join(NAME));
		assert_eq!(fs::read(&part).expect("it is there"), b"a program");
	}

	/// As text, 3.10.0 would come before 3.9.0.
	#[test]
	fn versions_are_compared_as_numbers() {
		assert!(parts("3.10.0") > parts("3.9.9"));
		assert!(parts("4.0.0") > parts("3.99.0"));
		for none in ["", "3.1", "3.1.0.0", "3.1.x", "3.1.0-beta"] {
			assert_eq!(parts(none), None, "{none}");
		}
	}

	/// The folder is the person's, who may keep something in it.
	#[test]
	fn only_its_own_files_are_leftovers() {
		let old = format!("foreman.1a2b.old{EXE_SUFFIX}");
		assert!(matches!(leftover(&old), Some(Leftover::Old)));
		let part = "foreman.1a2b.part";
		assert!(matches!(leftover(part), Some(Leftover::Part)));
		for other in [
			"foreman",
			"foreman.exe",
			"foreman.old",
			"foreman.my-own.part",
			"foreman..part",
			"notes.1a2b.part",
		] {
			assert!(leftover(other).is_none(), "{other}");
		}
	}

	/// A chat that goes on over an update is told of it.
	#[test]
	fn a_newer_version_of_the_plugin_beside_this_one_is_known() {
		let cache = tempfile::tempdir().expect("a folder is made");
		let program = "programs/here/foreman";
		let add = |version: &str, is_whole: bool| {
			let folder = cache.path().join(version);
			for file in [".claude-plugin/plugin.json", program] {
				if is_whole || file != program {
					let file = folder.join(file);
					let above = file.parent().expect("it is in a folder");
					fs::create_dir_all(above).expect("it is made");
					fs::write(file, "").expect("it is written");
				}
			}
			folder.join(program)
		};
		let own = add(VERSION, true);
		add("0.1.0", true);
		add("notes", true);
		assert_eq!(newer_beside(&own), None);
		add("900.10.0", false);
		assert_eq!(newer_beside(&own), None, "it is not whole yet");
		add("900.9.0", true);
		add("900.10.0", true);
		assert_eq!(newer_beside(&own).as_deref(), Some("900.10.0"));
		// One that somebody built stands in no version's folder.
		let other = cache.path().join("target/foreman");
		assert_eq!(newer_beside(&other), None);
	}

	/// A view that stayed open over an update tells of it.
	#[cfg(unix)]
	#[test]
	fn a_newer_program_in_its_place_is_known() {
		let held = tempfile::tempdir().expect("a folder can be made");
		let copy = held.path().join("foreman");
		let says = |version: &str| {
			let text = format!("#!/bin/sh\necho {version}\n");
			fs::write(&copy, text).expect("it is written");
			let_run(&copy).expect("it may run");
			newer_at(&copy)
		};
		assert_eq!(says("foreman 99.0.0"), Some("99.0.0".to_owned()));
		assert_eq!(says(&format!("foreman {VERSION}")), None);
		assert_eq!(says("foreman 0.1.0"), None);
		assert_eq!(says("other 99.0.0"), None);
		assert_eq!(newer_at(&held.path().join("gone")), None);
		let gone = format!("{} (deleted)", copy.display());
		says("foreman 99.0.0");
		assert!(newer_at(Path::new(&gone)).is_some(), "Linux says it so");
	}

	/// Someone's view may be open from the copy while it is replaced.
	#[cfg(windows)]
	#[test]
	fn a_running_program_is_replaced_and_goes_on() {
		use std::process::{Command, Stdio};
		let held = tempfile::tempdir().expect("a folder can be made");
		let copy = held.path().join("foreman.exe");
		let system = env::var("SystemRoot").expect("Windows says where it is");
		let ping = Path::new(&system).join("System32").join("ping.exe");
		fs::copy(ping, &copy).expect("it is copied");
		let mut running = Command::new(&copy)
			.args(["-n", "60", "127.0.0.1"])
			.stdout(Stdio::null())
			.spawn()
			.expect("it starts");
		let part = held.path().join("foreman.1a.part");
		fs::write(&part, "new").expect("it is written");

		place(&part, &copy).expect("it takes the name");
		assert_eq!(fs::read(&copy).expect("it reads"), b"new");
		assert_eq!(running.try_wait().expect("it can be asked"), None);
		let count = || fs::read_dir(held.path()).expect("it reads").count();
		clear(held.path(), &copy);
		assert_eq!(count(), 2, "the running one cannot be deleted");

		running.kill().expect("it is stopped");
		running.wait().expect("it ends");
		clear(held.path(), &copy);
		assert_eq!(count(), 1);
	}
}
