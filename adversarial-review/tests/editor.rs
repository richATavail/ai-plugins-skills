//! Opening a file that a finding names.

mod common;

use std::{
	fs,
	path::{Path, PathBuf},
};

use adversarial_review::editor::{
	Places, arguments, find, inside, name, project_of,
};
use tempfile::TempDir;

/// Makes files with nothing in them.
fn touch(folder: &Path, names: &[&str]) {
	for name in names {
		let path = folder.join(name);
		fs::create_dir_all(path.parent().expect("a folder")).expect("made");
		fs::write(path, "").expect("it is written");
	}
}

/// A project, and beside it a home folder, programs and a folder of `PATH`.
fn computer(is_windows: bool) -> (TempDir, PathBuf, Places) {
	let held = tempfile::tempdir().expect("a folder can be made");
	let at = held.path().canonicalize().expect("it is there");
	let root = at.join("project");
	touch(&root, &["src/a b.py"]);
	let places = Places {
		path: vec![".".into(), at.join("bin")],
		home: Some(at.join("home")),
		programs: vec![at.join("programs")],
		is_windows,
	};
	(held, root, places)
}

/// Sets the person's editor.
fn set(places: &Places, editor: &str) {
	let folder = places.home.as_ref().expect("a home").join(".claude");
	fs::create_dir_all(&folder).expect("a folder can be made");
	let text = format!("[pane]\neditor = '{editor}'\n");
	fs::write(folder.join("adversarial-review.toml"), text).expect("written");
}

/// Each has its own way to be given a project, a file and a line.
#[test]
fn an_editor_gets_the_project_file_and_line_its_own_way() {
	let (project, file) = (Path::new("/r"), Path::new("/r/a b.py"));
	for (editor, line, expected) in [
		(
			"/x/Zed.app/Contents/MacOS/cli",
			42,
			vec!["/r", "/r/a b.py:42"],
		),
		("/x/zeditor", 42, vec!["/r", "/r/a b.py:42"]),
		("/x/zed", 0, vec!["/r", "/r/a b.py"]),
		("/x/idea", 42, vec!["/r", "--line", "42", "/r/a b.py"]),
		("/x/idea", 0, vec!["/r", "--line", "1", "/r/a b.py"]),
		("/x/idea64.exe", 42, vec!["/r", "--line", "42", "/r/a b.py"]),
		("/x/studio", 42, vec!["/r", "--line", "42", "/r/a b.py"]),
		(
			"/x/studio64.exe",
			42,
			vec!["/r", "--line", "42", "/r/a b.py"],
		),
		("/x/code", 42, vec!["/r", "-g", "/r/a b.py:42"]),
		("/x/Code.exe", 42, vec!["/r", "-g", "/r/a b.py:42"]),
		("/x/Cursor.exe", 0, vec!["/r", "/r/a b.py"]),
		("/x/nvim", 42, vec!["/r/a b.py"]),
	] {
		let given = arguments(Path::new(editor), Some(project), (file, line));
		assert_eq!(given, expected, "{editor}");
	}
	let alone = |line| arguments(Path::new("/x/idea"), None, (file, line));
	assert_eq!(alone(0), ["/r/a b.py"]);
	assert_eq!(alone(42), ["--line", "42", "/r/a b.py"]);
	assert_eq!(name(Path::new("/x/Zed.app/Contents/MacOS/cli")), "zed");
	assert_eq!(name(Path::new("/x/idea64.exe")), "idea");
	assert_eq!(name(Path::new("/x/studio64.exe")), "studio");
}

/// An IDE reads the build of the folder it is given, and other editors the
/// whole checkout.
#[test]
fn a_file_opens_within_its_project() {
	let (_held, root, _) = computer(false);
	touch(
		&root,
		&[
			"package.json",
			"README.md",
			"android/settings.gradle.kts",
			"android/app/build.gradle.kts",
			"android/app/src/A.kt",
			"android/build-logic/settings.gradle.kts",
			"android/build-logic/B.kt",
			"docs/a.md",
			"service/pom.xml",
			"service/core/pom.xml",
			"service/core/C.java",
			"service/core/tool/Cargo.toml",
			"service/core/tool/d.rs",
		],
	);
	let of = |editor: &str, file: &str| {
		project_of(Path::new(editor), &root, &root.join(file))
	};
	for (file, expected) in [
		("android/app/src/A.kt", "android"),
		("android/build-logic/B.kt", "android"),
		("service/core/C.java", "service"),
		("service/core/tool/d.rs", "service/core/tool"),
		("docs/a.md", ""),
	] {
		for editor in ["/x/idea", "/x/studio", "/x/idea64.exe"] {
			assert_eq!(of(editor, file), root.join(expected), "{file}");
		}
		for editor in ["/x/zed", "/x/code", "/x/nvim"] {
			assert_eq!(of(editor, file), root, "{file}");
		}
	}
	// What the person opened there before is what they want again.
	fs::create_dir_all(root.join("service/core/.idea")).expect("made");
	let core = root.join("service/core");
	assert_eq!(of("/x/idea", "service/core/tool/d.rs"), core);
	// And nothing above the checkout is looked at.
	touch(root.parent().expect("a folder"), &["pom.xml"]);
	touch(&root, &["x.java"]);
	assert_eq!(of("/x/idea", "x.java"), root);
}

/// A Mac's programs are mostly not on `PATH`, and yet known by their names.
#[test]
fn an_editor_that_is_set_is_found_where_it_is_installed() {
	for (is_windows, file, editor) in [
		(
			false,
			"programs/Android Studio.app/Contents/MacOS/studio",
			"studio",
		),
		(
			false,
			"programs/IntelliJ IDEA CE.app/Contents/MacOS/idea",
			"idea",
		),
		(
			false,
			"programs/Visual Studio Code.app/Contents/Resources/app/bin/code",
			"code",
		),
		(
			true,
			"programs/Android/Android Studio/bin/studio64.exe",
			"studio",
		),
		(true, "programs/Android Studio/bin/studio64.exe", "studio"),
	] {
		let (held, root, places) = computer(is_windows);
		set(&places, editor);
		assert!(find(&root, &places).is_err(), "nothing is there yet");
		touch(held.path(), &[file]);
		let found = find(&root, &places).expect(file);
		assert!(found.ends_with(file), "{}", found.display());
		assert_eq!(name(&found), editor);
	}
}

/// The usual editors, where each system puts them.
#[test]
fn an_editor_is_found_where_it_is_installed() {
	for (is_windows, file, expected) in [
		(false, "programs/Zed.app/Contents/MacOS/cli", "zed"),
		(
			false,
			"programs/IntelliJ IDEA.app/Contents/MacOS/idea",
			"idea",
		),
		(false, "bin/zeditor", "zed"),
		(false, "bin/idea", "idea"),
		(false, "bin/code", "code"),
		(true, "programs/Zed/bin/zed.exe", "zed"),
		(
			true,
			"programs/JetBrains/IntelliJ IDEA 2026.2/bin/idea64.exe",
			"idea",
		),
		(true, "programs/Microsoft VS Code/Code.exe", "code"),
		(true, "bin/zed.exe", "zed"),
		(false, "home/.local/bin/zed", "zed"),
	] {
		let (held, root, places) = computer(is_windows);
		assert!(find(&root, &places).is_err(), "nothing is there yet");
		touch(held.path(), &[file]);
		let found = find(&root, &places).expect(file);
		assert_eq!(name(&found), expected, "{file}");
	}
	let (held, root, places) = computer(false);
	touch(
		held.path(),
		&[
			"bin/code",
			"bin/idea",
			"programs/Zed.app/Contents/MacOS/cli",
		],
	);
	assert_eq!(name(&find(&root, &places).expect("one")), "zed");
}

/// On Linux it may be the daemon of OpenZFS, which is no editor to start.
#[test]
fn a_bare_zed_is_used_only_when_it_is_asked_for() {
	let (held, root, places) = computer(false);
	touch(held.path(), &["bin/zed"]);
	assert!(find(&root, &places).is_err());
	set(&places, "zed");
	let found = find(&root, &places).expect("it was asked for");
	assert!(found.ends_with("bin/zed"));
	// And then the editor itself is taken where there is one.
	touch(held.path(), &["home/.local/bin/zed"]);
	let found = find(&root, &places).expect("it was asked for");
	assert!(found.ends_with(".local/bin/zed"));
}

/// The person's own choice comes first, and is never quietly passed over.
#[test]
fn the_editor_that_is_set_is_used() {
	let (held, root, places) = computer(false);
	touch(
		held.path(),
		&["bin/zed", "bin/nvim", "home/my edit", "x/ed"],
	);
	for (editor, expected) in [("nvim", "nvim"), ("~/my edit", "my edit")] {
		set(&places, editor);
		assert_eq!(name(&find(&root, &places).expect(editor)), expected);
	}
	let whole = held.path().join("x/ed");
	set(&places, whole.to_str().expect("a text"));
	assert_eq!(name(&find(&root, &places).expect("ed")), "ed");
	for editor in ["gone", "/gone/ed", "src/ed"] {
		set(&places, editor);
		let why = find(&root, &places).expect_err("it is refused");
		assert!(why.contains(editor), "{why}");
	}
}

/// Windows' shell would read the file's name as part of a command.
#[test]
fn no_script_is_started() {
	let (held, root, places) = computer(true);
	// What lies above a folder is no editor unless a script there says so.
	touch(held.path(), &["code.exe"]);
	set(&places, "code");
	assert!(find(&root, &places).is_err());
	fs::remove_file(held.path().join("code.exe")).expect("it goes");
	touch(
		held.path(),
		&["home/own.CMD", "home/own.bat", "bin/code.cmd"],
	);
	for editor in ["~/own.CMD", "~/own.bat"] {
		set(&places, editor);
		let why = find(&root, &places).expect_err("it is refused");
		assert!(why.contains(".exe") && why.contains("editor"), "{why}");
	}
	set(&places, "code");
	assert!(find(&root, &places).is_err());
	// The program that the script starts lies above it.
	touch(held.path(), &["code.exe"]);
	let found = find(&root, &places).expect("the program");
	assert!(found.ends_with("code.exe"), "{}", found.display());
}

/// A project may be another person's, and its files name an editor too: it
/// may choose among the editors known here, and nothing else.
#[test]
fn a_project_cannot_have_a_program_of_its_choice_started() {
	let (held, root, places) = computer(false);
	touch(&root, &["tools/zed"]);
	touch(held.path(), &["bin/bash", "bin/code", "bin/zed"]);
	let own = root.join("tools/zed");
	let other = held.path().join("bin/zed");
	fs::create_dir(root.join(".claude")).expect("a folder can be made");
	for ending in ["", ".local"] {
		let path = format!(".claude/adversarial-review{ending}.toml");
		let path = root.join(path);
		let set = |editor: &str| {
			let text = format!("[pane]\neditor = '{editor}'\n");
			fs::write(&path, text).expect("it is written");
		};
		for editor in [
			"bash",
			own.to_str().expect("a text"),
			other.to_str().expect("a text"),
			"//server/share/zed",
		] {
			set(editor);
			let why = find(&root, &places).expect_err(editor);
			assert!(why.contains("~/.claude/"), "{why}");
		}
		set("code");
		assert_eq!(name(&find(&root, &places).expect("code")), "code");
	}
	// Not even by a folder of the project's on the person's `PATH`.
	let places = Places {
		path: vec![root.join("tools")],
		..places
	};
	fs::remove_dir_all(root.join(".claude")).expect("it goes");
	set(&places, "zed");
	let why = find(&root, &places).expect_err("it is refused");
	assert!(why.contains("inside the project"), "{why}");
}

/// The name is an agent's, and could be anything.
#[test]
fn only_a_file_of_the_project_is_opened() {
	let (held, root, _) = computer(false);
	touch(held.path(), &["secret", "project2/x"]);
	let whole = root.join("src/a b.py");
	let whole = whole.to_str().expect("a text");
	for file in ["src/a b.py", "./src/../src/a b.py", whole] {
		let found = inside(&root, file).expect(file);
		assert!(found.ends_with("a b.py"));
	}
	let secret = held.path().join("secret");
	for file in [
		"",
		"src",
		"gone.py",
		"../secret",
		"../project2/x",
		"src/../../secret",
		r"..\secret",
		r"C:\x",
		r"\\server\x",
		"//server/x",
		"src/a b.py\0",
		"src/a b.py & calc",
		secret.to_str().expect("a text"),
	] {
		assert!(inside(&root, file).is_err(), "{file}");
	}
	// Told by the words alone, without asking the disk or another computer.
	for file in ["../gone", "//server/gone", "src/../../gone"] {
		let why = inside(&root, file).expect_err("it is refused");
		assert!(why.contains("outside"), "{why}");
	}
	#[cfg(unix)]
	{
		// The project itself may be reached through one.
		let way = held.path().join("way");
		std::os::unix::fs::symlink(&root, &way).expect("a link is made");
		let whole = way.join("src/a b.py");
		assert!(inside(&way, whole.to_str().expect("a text")).is_ok());
		let link = root.join("link");
		std::os::unix::fs::symlink(&secret, link).expect("a link is made");
		assert!(inside(&root, "link").is_err());
	}
}

/// A project may be another person's. Were its folder opened in an editor that
/// it chose itself, that could run what the project says.
#[cfg(unix)]
#[test]
fn an_editor_that_the_project_chose_gets_the_file_alone() {
	use std::os::unix::fs::PermissionsExt;
	let (held, root, places) = computer(false);
	let told = held.path().join("told");
	touch(held.path(), &["bin/cursor"]);
	let program = held.path().join("bin/cursor");
	let script =
		format!("#!/bin/sh\nprintf '%s|' \"$@\" > '{}'\n", told.display());
	fs::write(&program, script).expect("it is written");
	fs::set_permissions(&program, fs::Permissions::from_mode(0o755))
		.expect("it may run");
	let file = root.join("src/a b.py");
	let own = root.join(".claude");
	fs::create_dir_all(&own).expect("it is made");
	let text = "[pane]\neditor = 'cursor'\n";
	fs::write(own.join("adversarial-review.toml"), text).expect("written");
	let alone = format!("-g|{}:7|", file.display());
	let given = || {
		let opened =
			adversarial_review::editor::open(&root, "src/a b.py", 7, &places);
		assert_eq!(opened, Ok("cursor".to_owned()));
		fs::read_to_string(&told).expect("it was started")
	};
	assert_eq!(given(), alone);
	set(&places, "zed");
	assert_eq!(given(), alone);
	set(&places, "cursor");
	assert_eq!(given(), format!("{}|{alone}", root.display()));
}

/// What lies in the project may have come with a clone, in any worktree of it.
#[cfg(unix)]
#[test]
fn an_editor_of_the_projects_is_not_used() {
	let (held, root, places) = computer(false);
	touch(&root, &["tools/code"]);
	common::git(&root, &["init", "-q"]);
	common::git(&root, &["add", "-A"]);
	common::git(&root, &["config", "user.name", "t"]);
	common::git(&root, &["config", "user.email", "t@example.invalid"]);
	common::git(&root, &["commit", "-q", "-m", "x"]);
	let tree = held
		.path()
		.canonicalize()
		.expect("it is there")
		.join("tree");
	let path = tree.to_str().expect("a text");
	common::git(&root, &["worktree", "add", "-q", "--detach", path]);
	let places = Places {
		path: vec![root.join("tools")],
		..places
	};
	for folder in [&root, &tree] {
		let why = find(folder, &places).expect_err("it is refused");
		assert!(why.contains("inside the project"), "{why}");
	}
}

/// It is started with just that, and what goes wrong is told.
#[cfg(unix)]
#[test]
fn a_file_is_opened_at_its_line() {
	use std::os::unix::fs::PermissionsExt;

	use adversarial_review::editor::open;
	let (held, root, places) = computer(false);
	let editor = held.path().join("bin/code");
	let write = |script: &str| {
		touch(held.path(), &["bin/code"]);
		// Written by another program: a file that a test has open to write
		// could not be started while a second test starts something.
		fs::write(&editor, script).expect("it is written");
		let mode = fs::Permissions::from_mode(0o755);
		fs::set_permissions(&editor, mode).expect("it may be run");
	};
	let told = held.path().join("told");
	let told_at = told.display();
	write(&format!("#!/bin/sh\nprintf '%s|' \"$@\" > '{told_at}'\n"));
	let opened = open(&root, "src/a b.py", 7, &places);
	assert_eq!(opened, Ok("code".to_owned()));
	let given = fs::read_to_string(&told).expect("it was started");
	let file = root.join("src/a b.py");
	let whole = root.display();
	assert_eq!(given, format!("{whole}|-g|{}:7|", file.display()));
	write("#!/bin/sh\nexit 3\n");
	let why = open(&root, "src/a b.py", 7, &places).expect_err("it failed");
	assert!(why.contains("code") && why.contains('3'), "{why}");
	// One that stays open is not waited for.
	write("#!/bin/sh\nexec sleep 4\n");
	let since = std::time::Instant::now();
	assert!(open(&root, "src/a b.py", 7, &places).is_ok());
	assert!(since.elapsed().as_secs() < 4);
}
