//! Exact code, and which steps a piece's results do.

mod common;

use std::fs;

use common::{Ground, commit, git};
use foreman::{
	code::{self, Code, Compared},
	job::{EndedBy, Job, JobKind, RanOn},
	kind::{Kind, Step},
	link::reviews::{Findings, Review},
	outcome::{Evidence, Hold, StepState},
	piece::{Piece, PieceId},
	text::Moment,
};

/// A job of a kind that ended well on some code.
fn passed(kind: JobKind, part: Option<&str>, code: &Code) -> Job {
	Job {
		busy: None,
		id: 1,
		project: String::new(),
		subject: None,
		kind,
		part: part.map(str::to_owned),
		why: None,
		command: "test".into(),
		folder: String::new(),
		host: String::new(),
		expects: 0,
		is_guess: false,
		is_alone: false,
		is_in_copy: false,
		most_bytes: None,
		most_seconds: 60,
		asked_at: Moment(0),
		waits_seen_at: None,
		began_at: Some(Moment(1)),
		ended_at: Some(Moment(2)),
		runner: None,
		watcher: None,
		process: None,
		held: 0,
		peak: 0,
		ran_ms: 1,
		cpu_ms: 0,
		steps: 1,
		steps_done: 0,
		cores: 0,
		stop_asked_at: None,
		exit: Some(0),
		ended_by: None,
		code: RanOn::Known(code.clone()),
		failed: Vec::new(),
		log: None,
	}
}

/// A complete review of a tree.
fn review(id: &str, tree: Option<&str>) -> Review {
	Review {
		id: id.into(),
		worktree: String::new(),
		branch: None,
		tree: tree.map(str::to_owned),
		base: Some("main".into()),
		paths: Vec::new(),
		since: None,
		pair: None,
		is_closed: false,
		state: "complete".into(),
		conclusion: None,
		findings: Findings::default(),
		model: None,
		cost_usd: None,
		began_at: 0,
	}
}

#[test]
fn a_folders_tree_is_that_of_its_files_and_nothing_of_it_is_touched() {
	let ground = Ground::new();
	let root = &ground.root;
	fs::write(root.join(".gitignore"), "ignored\n").expect("it is written");
	commit(root, "a.txt", "a");
	let clean = code::tree(root).expect("it is told");
	assert_eq!(clean.tree, git(root, &["rev-parse", "HEAD^{tree}"]));
	assert_eq!(clean.commit, Some(git(root, &["rev-parse", "HEAD"])));
	// One change staged and another not, a file git does not know, and one it
	// is not to know.
	fs::write(root.join("a.txt"), "staged").expect("it is written");
	git(root, &["add", "a.txt"]);
	fs::write(root.join("a.txt"), "on disk").expect("it is written");
	fs::write(root.join("new é.txt"), "new").expect("it is written");
	fs::write(root.join("ignored"), "x").expect("it is written");
	let before = git(root, &["status", "--porcelain", "-z"]);
	let staged = git(root, &["diff", "--cached"]);
	let code = code::tree(root).expect("it is told");
	assert_ne!(code.tree, clean.tree);
	let names: Vec<_> = code.untracked.keys().cloned().collect();
	assert_eq!(names, ["new é.txt"]);
	assert_eq!(git(root, &["status", "--porcelain", "-z"]), before);
	assert_eq!(git(root, &["diff", "--cached"]), staged);
	assert_eq!(
		code::compare(root, &clean, &code),
		Compared::Older(vec!["a.txt".into()])
	);
}

/// To look at an agent's work in an editor must not look like work of theirs.
#[test]
fn what_an_editor_makes_is_no_change() {
	let ground = Ground::new();
	let root = &ground.root;
	let write = |name: &str| {
		let path = root.join(name);
		fs::create_dir_all(path.parent().expect("a folder")).expect("made");
		fs::write(path, "x").expect("it is written");
	};
	for name in ["Cargo.toml", "app/settings.gradle.kts"] {
		write(name);
	}
	commit(root, "a.txt", "a");
	for name in [
		".idea/workspace.xml",
		"app/.idea/modules/a.iml",
		"app/.gradle/8.9/checksums.lock",
		"app/.kotlin/sessions/a",
		"app/local.properties",
		"app/gradlew",
		"app/gradlew.bat",
		"app/gradle/wrapper/gradle-wrapper.jar",
		"app/gradle/wrapper/gradle-wrapper.properties",
		"app/gradle/gradle-daemon-jvm.properties",
		"Cargo.lock",
		"target/CACHEDIR.TAG",
		"target/debug/a b.d",
	] {
		write(name);
	}
	let before = code::tree(root).expect("it is told");
	assert_eq!(foreman::git::loose(root).expect("told"), []);
	fs::write(root.join(".idea/workspace.xml"), "y").expect("written");
	let after = code::tree(root).expect("it is told");
	assert_eq!(code::compare(root, &before, &after), Compared::Same);
	// What only has such a name, or belongs to a build that is new, is work.
	let work = [
		".idea/runConfigurations/a.xml",
		"docs/local.properties",
		"docs/target/a.md",
		"gradle/libs.versions.toml",
		"new/Cargo.lock",
		"new/Cargo.toml",
		"other/.gradle/init.gradle",
		"other/gradlew",
	];
	for name in work {
		write(name);
	}
	fs::write(root.join("Cargo.toml"), "y").expect("written");
	let loose = foreman::git::loose(root).expect("told");
	let names: Vec<&str> = loose.iter().map(|it| &*it.name).collect();
	assert_eq!(names[0], "Cargo.toml");
	assert_eq!(names[1..], work);
	let count = foreman::git::changes(root).expect("told");
	assert_eq!((count.known, count.unknown), (1, 8));
}

#[test]
fn a_clone_elsewhere_with_a_detached_commit_has_the_same_code() {
	let ground = Ground::new();
	let last = commit(&ground.root, "a.txt", "a");
	let clone = ground.folder.join("gate clone");
	let (from, to) = (ground.root.to_str(), clone.to_str());
	let (from, to) = (from.expect("text"), to.expect("text"));
	git(&ground.folder, &["clone", "-q", from, to]);
	git(&clone, &["checkout", "-q", "--detach", &last]);
	fs::write(clone.join("fetched.bin"), "x").expect("it is written");
	let there = code::tree(&clone).expect("it is told");
	let here = code::of_commit(&ground.root, &last).expect("it is there");
	assert_eq!(there.untracked.len(), 1);
	assert_eq!(code::compare(&ground.root, &there, &here), Compared::Same);
}

#[test]
fn a_file_that_git_did_not_know_counts_once_it_is_committed() {
	let ground = Ground::new();
	let root = &ground.root;
	fs::write(root.join("new.txt"), "1").expect("it is written");
	let then = code::tree(root).expect("it is told");
	let as_it_was = commit(root, "new.txt", "1");
	let now = code::of_commit(root, &as_it_was).expect("it is there");
	assert_eq!(code::compare(root, &then, &now), Compared::Same);
	let otherwise = commit(root, "new.txt", "2");
	let now = code::of_commit(root, &otherwise).expect("it is there");
	let older = Compared::Older(vec!["new.txt".into()]);
	assert_eq!(code::compare(root, &then, &now), older);
	// The same where it is changed and still not known to git.
	git(root, &["reset", "-q", "--hard", "HEAD~2"]);
	fs::write(root.join("new.txt"), "3").expect("it is written");
	let now = code::tree(root).expect("it is told");
	assert_eq!(code::compare(root, &then, &now), older);
}

#[test]
fn code_that_git_no_longer_has_cannot_be_compared() {
	let ground = Ground::new();
	let now = code::tree(&ground.root).expect("it is told");
	let gone = Code {
		tree: "1234567890123456789012345678901234567890".into(),
		..Code::default()
	};
	assert_eq!(code::compare(&ground.root, &gone, &now), Compared::Unknown);
}

/// Two states of a project's code, the later with one file changed.
fn two_states(ground: &Ground) -> (Code, Code) {
	let first = commit(&ground.root, "a.txt", "1");
	let second = commit(&ground.root, "a.txt", "2");
	let code = |commit: &str| code::of_commit(&ground.root, commit);
	(code(&first).expect("it is"), code(&second).expect("it is"))
}

#[test]
fn a_result_of_earlier_code_is_older_until_it_is_said_to_hold() {
	let ground = Ground::new();
	let (then, now) = two_states(&ground);
	let ended = [passed(JobKind::Quick, None, &then)];
	let hold = |tree: &str| Hold {
		step: Step::Quick,
		part: String::new(),
		tree: tree.into(),
		why: "only a comment".into(),
		at: Moment(0),
	};
	let seen = |code: &Code, holds: &[Hold], ignore: &[String]| {
		Evidence {
			root: &ground.root,
			code: Some(code),
			base: "main",
			main: &[],
			ended: &ended,
			open: &[],
			reviews: &[],
			holds,
			folder: None,
			quick_ignore: ignore,
			quick_parts: &[],
			own_steps: &std::collections::BTreeMap::new(),
			reports: &[],
			agents: &[],
		}
		.step(&Step::Quick, &[])
		.state
	};
	let look = |code: &Code, holds: &[Hold]| seen(code, holds, &[]);
	assert_eq!(look(&then, &[]), StepState::Passed);
	let older = |holds| StepState::Older {
		files: vec!["a.txt".into()],
		holds,
		ran_in: None,
	};
	assert_eq!(look(&now, &[]), older(None));
	let held = older(Some("only a comment".into()));
	assert_eq!(look(&now, &[hold(&now.tree)]), held);
	// The person's settings may say it for good, of the files they name.
	let let_out = seen(&now, &[], &["*.txt".to_owned()]);
	assert!(matches!(let_out, StepState::Older { holds: Some(_), .. }));
	assert_eq!(seen(&now, &[], &["docs/".to_owned()]), older(None));
	// Said for other code, it says nothing of this.
	assert_eq!(look(&now, &[hold("other")]), older(None));
}

#[test]
fn a_job_does_a_step_only_when_it_passed_on_known_code() {
	let ground = Ground::new();
	let (_, now) = two_states(&ground);
	let good = passed(JobKind::Quick, None, &now);
	let look = |job: Job| {
		Evidence {
			root: &ground.root,
			code: Some(&now),
			base: "main",
			main: &[],
			ended: &[job],
			open: &[],
			reviews: &[],
			holds: &[],
			folder: None,
			quick_ignore: &[],
			quick_parts: &[],
			own_steps: &std::collections::BTreeMap::new(),
			reports: &[],
			agents: &[],
		}
		.step(&Step::Quick, &[])
		.state
	};
	assert_eq!(look(good.clone()), StepState::Passed);
	let failed = Job {
		exit: Some(1),
		..good.clone()
	};
	assert!(
		matches!(look(failed), StepState::Failed(why) if why.contains('1'))
	);
	let ended = Job {
		ended_by: Some(EndedBy::Memory),
		..good.clone()
	};
	assert!(matches!(look(ended), StepState::Failed(_)));
	for code in [RanOn::Changed, RanOn::Unconfirmed, RanOn::None] {
		let job = Job {
			code,
			..good.clone()
		};
		assert!(matches!(look(job), StepState::Unknown(_)));
	}
	let other = passed(JobKind::Build, None, &now);
	assert_eq!(look(other), StepState::Missing);
}

#[test]
fn full_checks_may_be_done_part_by_part() {
	let ground = Ground::new();
	let (then, now) = two_states(&ground);
	let parts = ["docs", "tests"].map(str::to_owned);
	let look = |ended: &[Job]| {
		Evidence {
			root: &ground.root,
			code: Some(&now),
			base: "main",
			main: &[],
			ended,
			open: &[],
			reviews: &[],
			holds: &[],
			folder: None,
			quick_ignore: &[],
			quick_parts: &[],
			own_steps: &std::collections::BTreeMap::new(),
			reports: &[],
			agents: &[],
		}
		.step(&Step::Full, &parts)
	};
	assert_eq!(look(&[]).state, StepState::Missing);
	let docs = passed(JobKind::Full, Some("docs"), &now);
	let tests = passed(JobKind::Full, Some("tests"), &now);
	let old_tests = passed(JobKind::Full, Some("tests"), &then);
	let one = look(std::slice::from_ref(&docs));
	assert_eq!(one.state, StepState::Missing);
	assert_eq!(one.parts[0].1, StepState::Passed);
	assert_eq!(look(&[docs.clone(), tests]).state, StepState::Passed);
	let mixed = look(&[docs, old_tests]).state;
	assert!(matches!(mixed, StepState::Older { .. }));
	// One run of everything does for all of them.
	let all = look(&[passed(JobKind::Full, None, &now)]);
	assert_eq!(all.state, StepState::Passed);
	assert!(all.parts.is_empty());
}

#[test]
fn a_review_does_the_step_by_what_it_looked_at() {
	let ground = Ground::new();
	let (then, now) = two_states(&ground);
	let look = |reviews: &[Review], step: Step| {
		Evidence {
			root: &ground.root,
			code: Some(&now),
			base: "main",
			main: &[],
			ended: &[],
			open: &[],
			reviews,
			holds: &[],
			folder: None,
			quick_ignore: &[],
			quick_parts: &[],
			own_steps: &std::collections::BTreeMap::new(),
			reports: &[],
			agents: &[],
		}
		.step(&step, &[])
		.state
	};
	let first = review("1", Some(&now.tree));
	assert_eq!(
		look(std::slice::from_ref(&first), Step::Review),
		StepState::Passed
	);
	let live = look(&[review("1", None)], Step::Review);
	assert_eq!(live, StepState::Unknown("of code not recorded"));
	let some = Review {
		paths: vec!["docs".into()],
		..first.clone()
	};
	let partial = look(std::slice::from_ref(&some), Step::Review);
	assert_eq!(partial, StepState::Unknown("of some paths only"));
	// What the settings leave out counts only where the change has any of it.
	let without = |out: &str| Review {
		paths: vec![":(top)".into(), format!(":(top,exclude){out}")],
		base: Some(then.tree.clone()),
		..first.clone()
	};
	let changed = foreman::git::text(
		&ground.root,
		&["diff", "--name-only", "-z", &then.tree, &now.tree],
	)
	.expect("they differ");
	let changed = changed.split('\0').next().expect("a file");
	let left_out = look(&[without(changed)], Step::Review);
	assert_eq!(
		left_out,
		StepState::Unknown("of all but some files that it left out")
	);
	let of_nothing = look(&[without(".beads/*.jsonl")], Step::Review);
	assert_ne!(
		of_nothing,
		StepState::Unknown("of all but some files that it left out")
	);
	assert_ne!(of_nothing, StepState::Unknown("of some paths only"));
	// One of the last commit alone leaves out what the branch had before.
	let tree = ground.worktree("side");
	let earlier = commit(&tree, "of-its-own.txt", "x");
	let last = Review {
		base: Some(earlier),
		..first.clone()
	};
	let partial = look(std::slice::from_ref(&last), Step::Review);
	assert_eq!(partial, StepState::Unknown("of a part of the change only"));
	// A look at the mend carries on a whole one, and not one of some paths.
	let mend = Review {
		since: Some("1".into()),
		..review("2", Some(&now.tree))
	};
	let whole = review("1", Some(&then.tree));
	assert_eq!(
		look(&[mend.clone(), whole], Step::Review),
		StepState::Passed
	);
	let of_part = Review {
		tree: Some(then.tree.clone()),
		..some
	};
	assert!(matches!(
		look(&[mend.clone(), of_part], Step::Review),
		StepState::Unknown(_)
	));
	assert!(matches!(look(&[mend], Step::Review), StepState::Unknown(_)));
	// Two make a second review only as a pair.
	let other = review("2", Some(&now.tree));
	let two = [other.clone(), first.clone()];
	assert_eq!(look(&two, Step::SecondReview), StepState::Missing);
	let pair = [
		Review {
			pair: Some("1".into()),
			..other
		},
		Review {
			pair: Some("2".into()),
			..first
		},
	];
	assert_eq!(look(&pair, Step::SecondReview), StepState::Passed);
}

#[test]
fn a_piece_in_a_wave_has_the_waves_full_checks() {
	let ground = Ground::new();
	let (then, now) = two_states(&ground);
	let own = [passed(JobKind::Quick, None, &now)];
	let waves = [passed(JobKind::Full, None, &then)];
	let own_steps = std::collections::BTreeMap::new();
	let evidence = |code, ended| Evidence {
		root: &ground.root,
		code: Some(code),
		base: "main",
		main: &[],
		ended,
		open: &[],
		reviews: &[],
		holds: &[],
		folder: None,
		quick_ignore: &[],
		quick_parts: &[],
		own_steps: &own_steps,
		reports: &[],
		agents: &[],
	};
	let piece = Piece {
		id: PieceId(1),
		session: String::new(),
		name: String::new(),
		kind: Kind::Code,
		branch: String::new(),
		worktree: None,
		base: String::new(),
		wave: Some("12".into()),
		rank: 1,
		created_at: Moment(0),
		dropped: None,
		last_commit: None,
		landed: None,
		retired_at: None,
		cleaned_at: None,
		tickets: Vec::new(),
		sections: Vec::new(),
		read: Vec::new(),
		waits_for: Vec::new(),
		rows: Vec::new(),
		left_out: vec![(Step::Review, "too small".into())],
	};
	let lines = evidence(&now, &own).steps(
		&piece,
		Kind::Code.usual_steps(),
		&[],
		Some(&evidence(&then, &waves)),
	);
	let states: Vec<_> = lines.into_iter().map(|line| line.state).collect();
	let left_out = StepState::LeftOut("too small".into());
	assert_eq!(states, [StepState::Passed, left_out, StepState::Passed]);
}

/// Whoever waits is told for what.
#[test]
fn a_waiting_job_says_for_what() {
	let code = Code::default();
	let settings = foreman::settings::Settings {
		share: Some(10 << 30),
		cores: Some(4),
		..foreman::settings::Settings::default()
	};
	let job = |began: bool, gb: u64, cores: u64, is_alone: bool| Job {
		began_at: began.then_some(Moment(1)),
		ended_at: None,
		expects: gb << 30,
		cores,
		is_alone,
		..passed(JobKind::Build, None, &code)
	};
	let words = |waits: &Job, runs: &[Job]| {
		foreman::line::waits_for(waits, runs, &settings)
	};
	let small = job(false, 2, 2, false);
	assert_eq!(
		words(&small, &[job(true, 9, 3, false)]),
		"for 2 GB, 1 free and 2 cores, 1 free"
	);
	assert_eq!(
		words(&small, &[job(true, 1, 3, false)]),
		"for 2 cores, 1 free"
	);
	assert_eq!(
		words(&small, &[job(true, 1, 1, true)]),
		"for build, which runs alone"
	);
	assert_eq!(
		words(&job(false, 1, 1, true), &[job(true, 1, 1, false)]),
		"to be alone, for 1 job to end"
	);
	assert!(words(&small, &[job(true, 1, 1, false)]).contains("behind"));
}

/// A job that others hold up says what it waits for and what it needs, and no
/// second figure: with what is kept for foreman's own jobs, a session could work
/// out how much the others hold. So the whole line is compared.
#[test]
fn a_job_that_others_hold_up_says_what_it_needs() {
	let code = Code::default();
	let settings = foreman::settings::Settings {
		share: Some(64 << 30),
		cores: Some(12),
		..foreman::settings::Settings::default()
	};
	let job = |busy: Option<&str>, gb: u64, cores: u64| Job {
		began_at: busy.is_none().then_some(Moment(1)),
		ended_at: None,
		busy: busy.map(str::to_owned),
		expects: gb << 30,
		cores,
		..passed(JobKind::Build, None, &code)
	};
	let words = |waits: &Job, runs: &[Job]| {
		foreman::line::waits_for(waits, runs, &settings)
	};
	// What runs has a need, cores, and a use of them that is known.
	let runs = [
		Job {
			ran_ms: 1000,
			cpu_ms: 9000,
			..job(None, 7, 3)
		},
		job(None, 5, 1),
	];
	for (busy, line) in [
		("memory", "for memory that other programs hold: needs 5 GB"),
		("cores", "for cores that other programs use: needs 6 cores"),
		(
			"memory and cores",
			"for memory and cores that other programs use: needs 5 GB and \
			 6 cores",
		),
	] {
		let waits = job(Some(busy), 5, 6);
		assert_eq!(words(&waits, &runs), line);
		assert_eq!(words(&waits, &[]), line);
	}
}

/// The 8 GB that are taken where nothing is known may be far off, so the line
/// says it and how to mend it. The record cannot tell them from a `--gb 8`.
#[test]
fn a_need_that_is_only_guessed_is_said_to_be() {
	let code = Code::default();
	let settings = foreman::settings::Settings {
		share: Some(64 << 30),
		cores: Some(12),
		..foreman::settings::Settings::default()
	};
	let needs = |busy: &str, gb: u64, most_bytes: Option<u64>| {
		let waits = Job {
			began_at: None,
			ended_at: None,
			busy: Some(busy.into()),
			expects: gb << 30,
			cores: 6,
			most_bytes,
			..passed(JobKind::Build, None, &code)
		};
		let said = foreman::line::waits_for(&waits, &[], &settings);
		said.split_once(": ").expect("it has both").1.to_owned()
	};
	let guess = "needs 8 GB (foreman's guess unless --gb said so; --gb tells \
	             better)";
	assert_eq!(needs("memory", 8, None), guess);
	let both = needs("memory and cores", 8, None);
	assert_eq!(both, format!("{guess} and 6 cores"));
	assert_eq!(needs("memory", 5, None), "needs 5 GB");
	assert_eq!(needs("cores", 8, None), "needs 6 cores");
	// A `break` job is held to its 8 GB.
	assert_eq!(needs("memory", 8, Some(8 << 30)), "needs 8 GB");
}

/// A need that is no whole number of GB is rounded up: with less free the job
/// would not begin. Where that makes it as much as the guess, it stands alone.
#[test]
fn a_need_is_rounded_up_and_never_told_twice() {
	let code = Code::default();
	let waits = Job {
		began_at: None,
		ended_at: None,
		busy: Some("memory".into()),
		expects: 8 << 30,
		is_guess: true,
		..passed(JobKind::Build, None, &code)
	};
	// The jobs share so many quarters of a GB, and a guess waits for a sixth.
	for (quarters, need) in [(45, "2 GB of 8 GB"), (180, "8 GB")] {
		let settings = foreman::settings::Settings {
			share: Some(quarters << 28),
			..foreman::settings::Settings::default()
		};
		assert_eq!(
			foreman::line::waits_for(&waits, &[], &settings),
			format!(
				"for memory that other programs hold: needs {need} (foreman's \
				 guess unless --gb said so; --gb tells better)"
			)
		);
	}
}

/// What held the memory stands at the end of the log, where nothing but
/// foreman writes last. A program's words elsewhere in it are not believed, and
/// where the line is missing the plain words do.
#[test]
fn what_held_the_memory_is_read_from_the_end_of_the_log() {
	let folder = tempfile::tempdir().expect("a folder is made");
	let log = folder.path().join("log");
	let code = Code {
		tree: String::new(),
		commit: None,
		untracked: std::collections::BTreeMap::new(),
	};
	let how = |by: EndedBy| {
		Job {
			exit: Some(137),
			ended_by: Some(by),
			log: Some(log.display().to_string()),
			..passed(JobKind::Break, None, &code)
		}
		.how()
	};
	let (memory, share) = (EndedBy::Memory, EndedBy::Share);
	assert_eq!(how(memory), memory.words(), "there is no log");
	for by in [memory, share] {
		let told = format!("{}: rustc held 5.9 GB", by.words());
		fs::write(&log, format!("one\n\nforeman: {told}\n\n")).expect("so");
		assert_eq!(how(by), told);
		fs::write(&log, format!("foreman: {told}\nmore\n")).expect("so");
		assert_eq!(how(by), by.words(), "something came after it");
	}
	let other = format!("foreman: {}: rustc held 1 GB\n", memory.words());
	fs::write(&log, other).expect("it is written");
	assert_eq!(how(share), share.words(), "it is of another end");
	let low = EndedBy::Low;
	let own = format!("foreman: {}: rustc held 1 GB\n", low.words());
	fs::write(&log, own).expect("it is written");
	assert_eq!(how(low), low.words(), "nothing is written for that");
}

/// One under a name that is no computer's runs here, and so waits for the same
/// as all others; and for whoever has its name.
#[test]
fn a_waiting_job_under_another_name_says_for_what() {
	let code = Code::default();
	let settings = foreman::settings::Settings {
		share: Some(10 << 30),
		cores: Some(4),
		..foreman::settings::Settings::default()
	};
	let job = |began: bool, gb: u64, host: &str, process: Option<&str>| Job {
		began_at: began.then_some(Moment(1)),
		ended_at: None,
		expects: gb << 30,
		host: host.to_owned(),
		process: process.map(str::to_owned),
		..passed(JobKind::Build, None, &code)
	};
	let words = |waits: &Job, runs: &Job| {
		foreman::line::waits_for(waits, std::slice::from_ref(runs), &settings)
	};
	let here = job(false, 2, "", None);
	let named = job(false, 2, "ci", Some(""));
	let sent = job(false, 2, "pc", None);
	let large = |host, process| job(true, 9, host, process);
	let room = "for 2 GB, 1 free";
	assert_eq!(words(&named, &large("", Some("x"))), room);
	assert_eq!(words(&named, &large("cd", Some("x"))), room);
	assert_eq!(words(&here, &large("ci", Some("x"))), room);
	let its = "for the job that is there";
	assert_eq!(words(&named, &large("ci", Some("x"))), its);
	assert_eq!(words(&sent, &large("pc", None)), its);
	// What is sent away is in nobody's way here, and the other way round.
	assert_eq!(words(&named, &large("pc", None)), "for its turn");
	assert_eq!(words(&sent, &large("ci", Some("x"))), "for its turn");
}
