//! The copy of the program that a person starts, made by the job the plugin
//! uses.

mod common;

use std::{
	env::consts::EXE_SUFFIX,
	fs,
	path::{Path, PathBuf},
	process::Command,
	thread,
	time::Duration,
};

use common::job;
use serde_json::{Value, json};
use tempfile::TempDir;

/// This program's version.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// A home folder, and where the copy goes in it.
fn home() -> (TempDir, PathBuf) {
	let home = TempDir::new().expect("a folder can be made");
	let folder = home.path().join(".claude/adversarial-review/bin");
	let copy = folder.join(format!("adversarial-review{EXE_SUFFIX}"));
	(home, copy)
}

/// Has the program copy itself to where `copy` is to be.
fn install(copy: &Path, is_update: bool) -> Result<Value, String> {
	let folder = copy.parent().expect("it is in a folder");
	job(
		folder,
		["plugin", "install"],
		&json!({"folder": folder, "is_update": is_update}),
	)
}

/// What a copy at `copy` is told of as, at a version.
fn at(copy: &Path, version: &str) -> Result<Value, String> {
	let path = copy.to_string_lossy().replace('\\', "/");
	Ok(json!({"path": path, "version": version}))
}

/// What a copy says of itself, run as a person runs it.
fn told_by(copy: &Path) -> String {
	let output = Command::new(copy).arg("--version").output();
	let output = output.expect("the copy starts");
	String::from_utf8(output.stdout).expect("it is text")
}

/// What is in the copy's folder but the copy.
fn left_beside(copy: &Path) -> Vec<String> {
	let folder = copy.parent().expect("it is in a folder");
	fs::read_dir(folder)
		.expect("the folder reads")
		.map(|entry| entry.expect("it reads").path())
		.filter(|path| path != copy)
		.map(|path| path.display().to_string())
		.collect()
}

/// Puts something else where the copy goes.
fn put(copy: &Path, text: &str) {
	fs::create_dir_all(copy.parent().expect("it is in a folder"))
		.expect("the folder is made");
	fs::write(copy, text).expect("it is written");
	#[cfg(unix)]
	{
		use std::os::unix::fs::PermissionsExt;
		fs::set_permissions(copy, fs::Permissions::from_mode(0o755))
			.expect("it may be run");
	}
}

#[test]
fn the_program_copies_itself() {
	let (_home, copy) = home();
	assert_eq!(install(&copy, false), at(&copy, VERSION));
	assert_eq!(
		told_by(&copy).trim_end(),
		format!("adversarial-review {VERSION}")
	);
	assert_eq!(left_beside(&copy), [""; 0]);
	#[cfg(unix)]
	{
		use std::os::unix::fs::PermissionsExt;
		let mode = fs::metadata(&copy).expect("it is there").permissions();
		assert_eq!(mode.mode() & 0o777, 0o755);
	}
	assert_eq!(install(&copy, false), at(&copy, VERSION), "a second time");
}

/// The plugin asks at each start, and most people never wanted a copy.
#[test]
fn an_update_makes_no_first_copy() {
	let (_home, copy) = home();
	assert_eq!(install(&copy, true), Ok(Value::Null));
	assert!(!copy.parent().expect("it is in a folder").exists());
}

#[test]
fn what_is_no_program_is_replaced() {
	let (_home, copy) = home();
	put(&copy, "no program");
	assert_eq!(install(&copy, true), at(&copy, VERSION));
	assert_eq!(
		told_by(&copy).trim_end(),
		format!("adversarial-review {VERSION}")
	);
}

/// Two sessions may run two versions of the plugin.
#[cfg(unix)]
#[test]
fn an_older_copy_is_replaced_and_a_newer_one_is_not() {
	let (_home, copy) = home();
	put(&copy, "#!/bin/sh\necho adversarial-review 0.8.9\n");
	assert_eq!(install(&copy, true), at(&copy, VERSION));
	assert_eq!(
		told_by(&copy).trim_end(),
		format!("adversarial-review {VERSION}")
	);

	put(&copy, "#!/bin/sh\necho adversarial-review 99.0.0\n");
	for is_update in [true, false] {
		assert_eq!(install(&copy, is_update), at(&copy, "99.0.0"));
	}
	assert_eq!(told_by(&copy).trim_end(), "adversarial-review 99.0.0");
}

/// Windows may look a program over for longer than anyone waits before it
/// first starts, so one that says nothing may be a newer one. Only a person
/// who asks for the copy has it replaced.
#[cfg(unix)]
#[test]
fn a_copy_that_says_nothing_is_replaced_only_when_asked_for() {
	let (_home, copy) = home();
	let silent = "#!/bin/sh\nexec sleep 60\n";
	put(&copy, silent);
	assert_eq!(install(&copy, true), Ok(Value::Null));
	assert_eq!(fs::read_to_string(&copy).expect("it reads"), silent);
	assert_eq!(install(&copy, false), at(&copy, VERSION));
	assert_eq!(
		told_by(&copy).trim_end(),
		format!("adversarial-review {VERSION}")
	);
}

/// A session with a newer plugin may start while this one asks the old copy.
#[cfg(unix)]
#[test]
fn a_newer_copy_that_comes_meanwhile_stays() {
	let (_home, copy) = home();
	put(&copy, "#!/bin/sh\nsleep 2\necho adversarial-review 0.8.9\n");
	thread::scope(|scope| {
		let slow = scope.spawn(|| install(&copy, true));
		thread::sleep(Duration::from_millis(1_000));
		let newer = copy.with_file_name("newer");
		put(&newer, "#!/bin/sh\necho adversarial-review 99.0.0\n");
		fs::rename(&newer, &copy).expect("it takes the name");
		assert_eq!(slow.join().expect("it ends"), at(&copy, "99.0.0"));
	});
	assert_eq!(told_by(&copy).trim_end(), "adversarial-review 99.0.0");
	assert_eq!(left_beside(&copy), [""; 0]);
}

/// On Windows the old copy is moved aside before the new one takes its name,
/// and a computer may be turned off between the two.
#[test]
fn a_copy_lost_half_way_is_made_again() {
	let (_home, copy) = home();
	let aside =
		copy.with_file_name(format!("adversarial-review.1a.old{EXE_SUFFIX}"));
	put(&aside, "the old one");
	assert_eq!(install(&copy, true), at(&copy, VERSION));
	install(&copy, true).expect("the copy is looked at");
	assert_eq!(left_beside(&copy), [""; 0]);
}

/// Several chats start together after an update.
#[test]
fn sessions_that_update_together_leave_one_whole_copy() {
	let (_home, copy) = home();
	put(&copy, "no program");
	thread::scope(|scope| {
		let started: Vec<_> = (0..4)
			.map(|_| scope.spawn(|| install(&copy, true)))
			.collect();
		for one in started {
			let given = one.join().expect("it ends");
			assert_eq!(given, at(&copy, VERSION));
		}
	});
	assert_eq!(
		told_by(&copy).trim_end(),
		format!("adversarial-review {VERSION}")
	);
	// One of them may have looked while another's file was still in use.
	assert_eq!(install(&copy, true), at(&copy, VERSION));
	assert_eq!(left_beside(&copy), [""; 0]);
}

/// What a program that was stopped half way left there goes in time, and
/// what is not the program's own stays.
#[test]
fn old_leftovers_are_deleted() {
	let (_home, copy) = home();
	install(&copy, false).expect("the copy is made");
	let beside = |name: &str| copy.with_file_name(name);
	for name in [
		"adversarial-review.1a.part",
		"adversarial-review.2b.part",
		"notes.part",
	] {
		fs::write(beside(name), "").expect("it is written");
	}
	let long_ago = std::time::SystemTime::now() - Duration::from_secs(7200);
	for name in ["adversarial-review.1a.part", "notes.part"] {
		fs::File::options()
			.write(true)
			.open(beside(name))
			.and_then(|file| file.set_modified(long_ago))
			.expect("it is made older");
	}
	install(&copy, true).expect("the copy is looked at");
	assert!(!beside("adversarial-review.1a.part").exists());
	assert!(
		beside("adversarial-review.2b.part").exists(),
		"it may be in use"
	);
	assert!(beside("notes.part").exists(), "it is somebody's own");
}

/// The person is told why, and keeps what they had.
#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_written_to_is_told_of() {
	use std::os::unix::fs::PermissionsExt;
	let (_home, copy) = home();
	put(&copy, "#!/bin/sh\necho adversarial-review 0.8.9\n");
	let folder = copy.parent().expect("it is in a folder");
	let closed = |mode| {
		fs::set_permissions(folder, fs::Permissions::from_mode(mode))
			.expect("the folder is closed or opened");
	};
	closed(0o555);
	let given = install(&copy, false);
	closed(0o755);
	let why = given.expect_err("nothing can be written there");
	assert!(why.starts_with("the program could not be copied"), "{why}");
	assert_eq!(told_by(&copy).trim_end(), "adversarial-review 0.8.9");
}
