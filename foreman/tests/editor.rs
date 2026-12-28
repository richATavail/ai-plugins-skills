//! Which editor a file is opened with, and how.

#[cfg(unix)]
mod common;

use std::{
	fs,
	path::{Path, PathBuf},
};

#[cfg(unix)]
use foreman::editor::{self, open};
use foreman::editor::{
	Places, Wish, Wishes, arguments, find, name, project_of,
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

/// What a file of settings says under `[open]`.
fn wish(text: &str) -> Wish {
	let (wish, mistakes) = Wish::read(&text.parse().expect("it is TOML"));
	assert_eq!(mistakes, Vec::<String>::new());
	wish
}

/// That the person set this editor.
fn set(editor: &str) -> Wishes {
	Wishes {
		own: vec![wish(&format!("editor = '{editor}'"))],
		shared: Vec::new(),
	}
}

/// That nobody set any.
fn unset() -> Wishes {
	Wishes::default()
}

/// The editor for some file.
fn any(root: &Path, wishes: &Wishes, at: &Places) -> Result<PathBuf, String> {
	find(root, "src/a b.py", wishes, at)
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

		assert!(
			any(&root, &set(editor), &places).is_err(),
			"nothing is there yet"
		);
		touch(held.path(), &[file]);
		let found = any(&root, &set(editor), &places).expect(file);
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
		assert!(
			any(&root, &unset(), &places).is_err(),
			"nothing is there yet"
		);
		touch(held.path(), &[file]);
		let found = any(&root, &unset(), &places).expect(file);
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
	assert_eq!(name(&any(&root, &unset(), &places).expect("one")), "zed");
}

/// On Linux it may be the daemon of OpenZFS, which is no editor to start.
#[test]
fn a_bare_zed_is_used_only_when_it_is_asked_for() {
	let (held, root, places) = computer(false);
	touch(held.path(), &["bin/zed"]);
	assert!(any(&root, &unset(), &places).is_err());
	let found = any(&root, &set("zed"), &places).expect("it was asked for");
	assert!(found.ends_with("bin/zed"));
}

/// Each kind of file may have its own, the first pattern that fits counts, and
/// what is set for this project comes before what is set for all.
#[test]
fn each_kind_of_file_has_its_editor() {
	let (held, root, places) = computer(false);
	for name in ["zed", "idea", "code", "nvim", "cursor"] {
		touch(held.path(), &[&format!("bin/{name}")]);
	}
	let mut wishes = Wishes {
		own: vec![
			wish("[with]\n'docs/**' = 'cursor'"),
			wish(
				"editor = 'nvim'\n[with]\n'*.md' = 'idea'\n'*' = 'code'\n\
				 '*.rs' = 'zed'",
			),
		],
		shared: vec![wish("[with]\n'*.md' = 'goland'")],
	};
	let of = |wishes: &Wishes, file: &str| {
		name(&find(&root, file, wishes, &places).expect(file))
	};
	assert_eq!(of(&wishes, "docs/deep/a.md"), "cursor");
	assert_eq!(of(&wishes, "src/a.md"), "idea");
	assert_eq!(of(&wishes, "src/a.rs"), "code", "the first that fits");
	wishes.own.remove(0);
	wishes.own[0].with.truncate(1);
	assert_eq!(of(&wishes, "src/a.rs"), "nvim");
	let (_, mistakes) =
		Wish::read(&"editor = 3\nwiht = 1\nwith = 'x'".parse().expect("TOML"));
	assert_eq!(mistakes.len(), 3, "{mistakes:?}");
}

/// Who set one for the reviews has it here too, and one that is set and not
/// there is never quietly passed over.
#[test]
fn the_editor_of_the_reviews_does_where_none_is_set() {
	let (held, root, places) = computer(false);
	touch(
		held.path(),
		&["bin/code", "bin/nvim", "home/my edit", "x/ed"],
	);
	let folder = held.path().join("home/.claude");
	fs::create_dir_all(&folder).expect("it is made");
	let text = "[pane]\neditor = 'nvim'\n";
	fs::write(folder.join("adversarial-review.toml"), text).expect("written");
	let found = any(&root, &unset(), &places).expect("one");
	assert_eq!(name(&found), "nvim");
	let whole = held.path().join("x/ed");
	let whole = whole.to_str().expect("a text");
	for (editor, expected) in
		[("code", "code"), ("~/my edit", "my edit"), (whole, "ed")]
	{
		let found = any(&root, &set(editor), &places).expect(editor);
		assert_eq!(name(&found), expected);
	}
	for editor in ["gone", "/gone/ed", "src/ed"] {
		let why = any(&root, &set(editor), &places).expect_err("refused");
		assert!(why.contains(editor), "{why}");
	}
}

/// Windows' shell would read the file's name as part of a command.
#[test]
fn no_script_is_started() {
	let (held, root, places) = computer(true);
	// What lies above a folder is no editor unless a script there says so.
	touch(held.path(), &["code.exe"]);
	assert!(any(&root, &set("code"), &places).is_err());
	fs::remove_file(held.path().join("code.exe")).expect("it goes");
	touch(
		held.path(),
		&["home/own.CMD", "home/own.bat", "bin/code.cmd"],
	);
	for editor in ["~/own.CMD", "~/own.bat"] {
		let why = any(&root, &set(editor), &places).expect_err("refused");
		assert!(why.contains(".exe") && why.contains("editor"), "{why}");
	}
	assert!(any(&root, &set("code"), &places).is_err());
	// The program that the script starts lies above it.
	touch(held.path(), &["code.exe"]);
	let found = any(&root, &set("code"), &places).expect("the program");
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
	let shared = |text: &str| Wishes {
		own: Vec::new(),
		shared: vec![wish(text)],
	};
	for editor in [
		"bash",
		own.to_str().expect("a text"),
		other.to_str().expect("a text"),
		"//server/share/zed",
	] {
		for text in [
			format!("editor = '{editor}'"),
			format!("[with]\n'*' = '{editor}'"),
		] {
			let why = any(&root, &shared(&text), &places).expect_err(editor);
			assert!(why.contains("~/.claude/foreman.toml"), "{why}");
		}
	}
	let wishes = shared("editor = 'code'");
	assert_eq!(name(&any(&root, &wishes, &places).expect("one")), "code");
	// Not even by a folder of the project's on the person's `PATH`.
	let places = Places {
		path: vec![root.join("tools")],
		..places
	};
	touch(&root, &["tools/code"]);
	for wishes in [set("zed"), unset()] {
		let why = any(&root, &wishes, &places).expect_err("it is refused");
		assert!(why.contains("inside the project"), "{why}");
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
	let shared = Wishes {
		own: Vec::new(),
		shared: vec![wish("editor = 'cursor'")],
	};
	let whole = format!("{}|-g|{}:7|", root.display(), file.display());
	for (wishes, expected) in [
		(shared, format!("-g|{}:7|", file.display())),
		(set("cursor"), whole),
	] {
		let opened = open(&root, (&file, 7), &wishes, &places);
		assert_eq!(opened, Ok("cursor".to_owned()));
		let given = fs::read_to_string(&told).expect("it was started");
		assert_eq!(given, expected);
	}
}

/// It is started with just that, and what goes wrong is told.
#[cfg(unix)]
#[test]
fn a_file_is_opened_at_its_line() {
	use std::os::unix::fs::PermissionsExt;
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
	let file = root.join("src/a b.py");
	let open = || open(&root, (&file, 7), &unset(), &places);
	let opened = open();
	assert_eq!(opened, Ok("code".to_owned()));
	let given = fs::read_to_string(&told).expect("it was started");
	let whole = root.display();
	assert_eq!(given, format!("{whole}|-g|{}:7|", file.display()));
	// A home folder that is a project is not read as a whole.
	let own = Places {
		home: Some(root.clone()),
		..places.clone()
	};
	let opened = editor::open(&root, (&file, 7), &unset(), &own);
	assert!(opened.is_ok(), "{opened:?}");
	let given = fs::read_to_string(&told).expect("it was started");
	assert_eq!(given, format!("-g|{}:7|", file.display()));
	write("#!/bin/sh\nexit 3\n");
	let why = open().expect_err("it failed");
	assert!(why.contains("code") && why.contains('3'), "{why}");
	// One that stays open is not waited for.
	write("#!/bin/sh\nexec sleep 4\n");
	let since = std::time::Instant::now();
	assert!(open().is_ok());
	assert!(since.elapsed().as_secs() < 4);
}

/// A program that lies in another worktree of the project is as little to be
/// run as one beside the file.
#[cfg(unix)]
#[test]
fn an_editor_of_another_worktree_is_not_run() {
	use std::os::unix::fs::PermissionsExt;
	let ground = common::Ground::new();
	let root = ground.root.canonicalize().expect("it is there");
	let tree = ground.worktree("one").canonicalize().expect("it is there");
	let program = root.join("bin/code");
	fs::create_dir_all(root.join("bin")).expect("made");
	fs::write(&program, "#!/bin/sh\necho x > ran\n").expect("written");
	fs::set_permissions(&program, fs::Permissions::from_mode(0o755))
		.expect("it may run");
	touch(&tree, &["a.md"]);
	let places = Places {
		path: vec![root.join("bin")],
		..Places::default()
	};
	let shared = Wishes {
		own: Vec::new(),
		shared: vec![wish("editor = 'code'")],
	};
	let why = open(&tree, (&tree.join("a.md"), 0), &shared, &places);
	assert!(why.expect_err("refused").contains("inside the project"));
	assert!(!tree.join("ran").exists());
}
