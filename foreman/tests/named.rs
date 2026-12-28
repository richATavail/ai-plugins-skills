//! Which files a text names.

mod common;

use std::{
	fs,
	path::{Path, PathBuf},
};

use common::{Ground, commit};
use foreman::named::{Folders, meant, places};

/// A project with some files, and a worktree that has one more.
fn project() -> (Ground, PathBuf, PathBuf) {
	let ground = Ground::new();
	// As the record writes them: Windows has a longer form that nobody uses.
	let real = |folder: &Path| -> PathBuf {
		foreman::project::real(folder).expect("it is there").into()
	};
	let root = real(&ground.root);
	for file in [
		"docs/plan.md",
		"docs/old/plan.md",
		"docs/a word.md",
		"src/deep/find.rs",
		"src/[slug].tsx",
		"Makefile",
	] {
		let folder = root.join(file);
		fs::create_dir_all(folder.parent().expect("one")).expect("made");
		commit(&root, file, "x");
	}
	let tree = real(&ground.worktree("one"));
	commit(&tree, "src/new.rs", "x");
	(ground, root, tree)
}

/// What some text names, as it is shown, when it is about these folders.
fn named(root: &Path, about: &[PathBuf], text: &str) -> Vec<String> {
	let folders = Folders::of(root, about);
	let found = places(&[text], &folders);
	found.iter().map(foreman::named::Place::shown).collect()
}

#[test]
fn a_file_is_found_however_it_is_written() {
	let (_ground, root, _) = project();
	let whole = root.join("docs/plan.md");
	let whole = whole.to_str().expect("a text");
	for (text, expected) in [
		("see docs/plan.md.", "docs/plan.md"),
		("(docs/plan.md, \u{a7}3)", "docs/plan.md"),
		("[the plan](docs/plan.md#goals)", "docs/plan.md"),
		("**`./docs/plan.md`**:", "docs/plan.md"),
		(whole, "docs/plan.md"),
		("at src/deep/find.rs:12:5: error", "src/deep/find.rs:12"),
		("src/deep/find.rs:12-20", "src/deep/find.rs:12"),
		("src/deep/find.rs#L7-L9", "src/deep/find.rs:7"),
		("src/deep/find.rs:look_up", "src/deep/find.rs"),
		("deep/find.rs", "src/deep/find.rs"),
		("find.rs:3 and find.rs", "src/deep/find.rs:3"),
		("src/[slug].tsx", "src/[slug].tsx"),
		("the Makefile", "Makefile"),
		("docs/a word.md", "docs/a word.md"),
		("see `docs/a word.md:4` there", "docs/a word.md:4"),
	] {
		assert_eq!(named(&root, &[], text), [expected], "{text}");
	}
}

/// Whoever wraps a text may cut a path in two, and each half is then on the
/// screen by itself.
#[test]
fn a_path_that_was_cut_at_a_lines_end_is_whole_again() {
	let (_ground, root, _) = project();
	fs::create_dir_all(root.join("docs/long-name")).expect("made");
	commit(&root, "docs/long-name/a-b.md", "x");
	let text = "It is in (docs/long-\n    name/a-b.md). And so\non.";
	assert_eq!(named(&root, &[], text), ["docs/long-name/a-b.md"]);
	let folders = Folders::of(&root, &[]);
	for (half, count) in [
		("(docs/long-", 1),
		("name/a-b.md).", 1),
		("and/or", 0),
		("so", 0),
	] {
		let found = foreman::named::meant(half, &[text], &folders);
		assert_eq!(found.len(), count, "{half}");
	}
}

/// Of a word that is no file nothing is made, and nothing outside is found.
#[test]
fn what_is_not_there_or_outside_is_no_file() {
	let (ground, root, _) = project();
	fs::write(ground.folder.join("secret.txt"), "x").expect("written");
	let secret = ground.folder.join("secret.txt");
	for text in [
		"Java/Kotlin stated/omitted e.g. 0.4.0 W-02 docs src/deep",
		"../secret.txt docs/../../secret.txt",
		secret.to_str().expect("a text"),
		r"\\server\x.md //server/x.md C:\x.md https://x.y/docs/plan.md",
		"docs/plan.md\0 / . .. :12 #L3 : ``",
		"makefile2 akefile",
	] {
		assert_eq!(named(&root, &[], text), Vec::<String>::new(), "{text}");
	}
	#[cfg(unix)]
	{
		let link = root.join("link.txt");
		std::os::unix::fs::symlink(&secret, link).expect("it is made");
		assert_eq!(named(&root, &[], "link.txt"), Vec::<String>::new());
	}
}

/// A short name of several files leaves the choice, and a whole path does not.
#[test]
fn a_short_name_of_several_files_gives_them_all() {
	let (_ground, root, _) = project();
	let all = ["docs/old/plan.md", "docs/plan.md"];
	assert_eq!(named(&root, &[], "plan.md"), all);
	assert_eq!(named(&root, &[], "docs/plan.md"), ["docs/plan.md"]);
}

/// The worktree of the piece comes first, then the project, then the others.
#[test]
fn the_worktree_that_the_text_is_about_comes_first() {
	let (_ground, root, tree) = project();
	let of = |about: &[PathBuf], text: &str| {
		let found = places(&[text], &Folders::of(&root, about));
		found.into_iter().map(|it| it.folder).collect::<Vec<_>>()
	};
	let about = std::slice::from_ref(&tree);
	assert_eq!(of(about, "docs/plan.md"), vec![tree.clone()]);
	assert_eq!(of(&[], "docs/plan.md"), vec![root.clone()]);
	assert_eq!(of(&[], "src/new.rs"), vec![tree.clone()]);
	assert_eq!(of(about, "new.rs"), vec![tree.clone()]);
	// A file that is not committed yet is one too.
	fs::write(tree.join("src/fresh.rs"), "x").expect("written");
	assert_eq!(of(about, "fresh.rs"), vec![tree]);
}

/// Only a half of a path is taken for the whole, and a short name leads to all
/// that go by it.
#[test]
fn a_word_is_no_more_than_it_says() {
	let (_ground, root, _) = project();
	let folders = Folders::of(&root, &[]);
	let of = |word: &str| {
		let text = "read / write docs/old/plan.md";
		let found = meant(word, &[text], &folders);
		found
			.iter()
			.map(foreman::named::Place::shown)
			.collect::<Vec<_>>()
	};
	let nothing: Vec<String> = Vec::new();
	assert_eq!(of("/"), nothing);
	assert_eq!(of("ocs/ol"), nothing);
	assert_eq!(of("docs/old/"), ["docs/old/plan.md"]);
	for number in 0..12 {
		let folder = root.join(format!("n{number}"));
		fs::create_dir_all(&folder).expect("made");
		fs::write(folder.join("mod.rs"), "x").expect("written");
	}
	assert_eq!(named(&root, &[], "mod.rs").len(), 12);
}
