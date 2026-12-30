//! Pieces and waves, and where they stand, on real repositories.

mod common;

use std::fs;

use common::{Ground, commit, git};
use foreman::{
	follow::{self, Due},
	kind::{Kind, Step},
	piece::{self, Given, Landing, PieceId, Subject, Which},
	stage::{Grounds, Stage, Unseen},
	store::Store,
	text::Moment,
	trouble::Result,
};

/// When everything in these tests happens.
const NOW: Moment = Moment(1_798_000_000_000);

/// A piece with a name, on a branch.
fn on(branch: &str) -> Given {
	Given {
		name: Some(format!("the {branch}")),
		branch: Some(branch.into()),
		..Given::default()
	}
}

/// Starts a piece as the session `one`.
fn start(ground: &Ground, store: &mut Store, given: &Given) -> Result<PieceId> {
	let write = store.write()?;
	let project = ground.project();
	let id = piece::start(&write, (&project, "one"), given, NOW)?;
	write.commit()?;
	Ok(id)
}

/// Where a piece stands now, with nobody at work on it.
fn stage(ground: &Ground, store: &Store, id: PieceId) -> Stage {
	let project = ground.project();
	let piece = piece::find(store.read(), &project, id).expect("it is there");
	Grounds::of(&project).piece(&piece, false, NOW).stage
}

#[test]
fn a_piece_goes_from_a_bare_branch_to_landed() {
	let ground = Ground::new();
	let mut store = ground.store();
	let tree = ground.worktree("side");
	let id = start(&ground, &mut store, &on("side")).expect("it starts");
	assert_eq!(id, PieceId(1));
	// All of a branch without commits is in the main one, and has not landed.
	assert_eq!(stage(&ground, &store, id), Stage::InDevelopment);
	fs::write(tree.join("a.txt"), "half").expect("it is written");
	assert_eq!(stage(&ground, &store, id), Stage::InDevelopment);
	commit(&tree, "a.txt", "whole");
	assert_eq!(stage(&ground, &store, id), Stage::Committed);
	let project = ground.project();
	let piece = piece::find(store.read(), &project, id).expect("it is there");
	let at_work = Grounds::of(&project).piece(&piece, true, NOW);
	assert_eq!(at_work.stage, Stage::InDevelopment);
	assert_eq!((at_work.commits, at_work.changes), (1, 0));
	git(
		&ground.root,
		&["merge", "-q", "--no-ff", "-m", "bring", "side"],
	);
	let merge = git(&ground.root, &["rev-parse", "HEAD"]);
	let landed = Landing {
		at: NOW,
		commit: merge,
		is_told: false,
	};
	assert_eq!(stage(&ground, &store, id), Stage::Landed(landed));
	// More work on it, and it is under way again until that is in as well.
	fs::write(tree.join("a.txt"), "more").expect("it is written");
	assert_eq!(stage(&ground, &store, id), Stage::InDevelopment);
}

#[test]
fn a_squashed_branch_is_not_taken_for_landed() {
	let ground = Ground::new();
	let mut store = ground.store();
	let tree = ground.worktree("side");
	let id = start(&ground, &mut store, &on("side")).expect("it starts");
	commit(&tree, "a.txt", "a");
	commit(&tree, "b.txt", "b");
	git(&ground.root, &["merge", "-q", "--squash", "side"]);
	git(&ground.root, &["commit", "-q", "-m", "side, squashed"]);
	assert_eq!(stage(&ground, &store, id), Stage::Committed);
}

#[test]
fn a_branch_with_history_began_where_it_left_the_main_one() {
	let ground = Ground::new();
	let mut store = ground.store();
	let parted = git(&ground.root, &["rev-parse", "HEAD"]);
	let tree = ground.worktree("old");
	commit(&tree, "a.txt", "a");
	commit(&tree, "b.txt", "b");
	commit(&ground.root, "c.txt", "c");
	let given = Given {
		name: Some("old work".into()),
		worktree: Some(tree.to_string_lossy().into_owned()),
		..Given::default()
	};
	let id = start(&ground, &mut store, &given).expect("it starts");
	let project = ground.project();
	let piece = piece::find(store.read(), &project, id).expect("it is there");
	assert_eq!((&*piece.branch, &piece.base), ("old", &parted));
	let standing = Grounds::of(&project).piece(&piece, false, NOW);
	assert_eq!((standing.commits, standing.behind), (2, 1));
	assert_eq!(standing.stage, Stage::Committed);
}

#[test]
fn a_piece_whose_worktree_or_branch_is_gone_says_so_and_harms_no_other() {
	let ground = Ground::new();
	let mut store = ground.store();
	let [lost, renamed, well] = ["lost", "renamed", "well"].map(|branch| {
		let tree = ground.worktree(branch);
		commit(&tree, &format!("{branch}.txt"), "x");
		let given = Given {
			worktree: Some(tree.to_string_lossy().into_owned()),
			..on(branch)
		};
		start(&ground, &mut store, &given).expect("it starts")
	});
	fs::remove_dir_all(ground.folder.join("tree lost")).expect("it is gone");
	git(&ground.root, &["branch", "-m", "renamed", "other"]);
	let project = ground.project();
	let grounds = Grounds::of(&project);
	let look = |id| {
		let piece = piece::find(store.read(), &project, id).expect("it is");
		grounds.piece(&piece, false, NOW)
	};
	assert_eq!(look(lost).unseen, Some(Unseen::WorktreeGone));
	assert_eq!(look(lost).stage, Stage::Committed);
	assert_eq!(look(renamed).unseen, Some(Unseen::BranchGone));
	assert_eq!(look(renamed).stage, Stage::InDevelopment);
	assert_eq!(look(well).unseen, None);
	assert_eq!(look(well).stage, Stage::Committed);
}

#[test]
fn what_a_piece_is_started_with_is_kept_and_can_be_changed() {
	let ground = Ground::new();
	let mut store = ground.store();
	for branch in ["one", "two", "wave"] {
		ground.worktree(branch);
	}
	let project = ground.project();
	let write = store.write().expect("it writes");
	piece::start_wave(&write, (&project, "s"), ("12", "wave"), None, NOW)
		.expect("it starts");
	write.commit().expect("it is kept");
	let given = Given {
		kind: Some("data".into()),
		wave: Some("12".into()),
		tickets: Some(vec!["ha-1".into(), "ha-2".into()]),
		waits_for: Some(vec!["D-7KQ2".into()]),
		left_out: Some(vec![("second_review".into(), "no data yet".into())]),
		name: Some("two\nlines \u{1b}[31mred".into()),
		..on("one")
	};
	let one = start(&ground, &mut store, &given).expect("it starts");
	let two = Given {
		before: Some(one),
		..on("two")
	};
	let two = start(&ground, &mut store, &two).expect("it starts");
	let write = store.write().expect("it writes");
	let change = Given {
		waits_for: Some(vec![]),
		wave: Some(String::new()),
		..Given::default()
	};
	let before = piece::find(&write, &project, one).expect("it is there");
	assert_eq!(before.name, "two lines red");
	assert_eq!(before.kind, Kind::Data);
	assert_eq!(before.tickets, ["ha-1", "ha-2"]);
	assert_eq!(before.wave.as_deref(), Some("12"));
	let left_out = [(Step::SecondReview, "no data yet".to_owned())];
	assert_eq!(before.left_out, left_out);
	piece::change(&write, &project, one, &change, foreman::text::Moment::now())
		.expect("it changes");
	let after = piece::find(&write, &project, one).expect("it is there");
	assert!(after.waits_for.is_empty() && after.wave.is_none());
	assert_eq!(after.tickets, ["ha-1", "ha-2"]);
	let order: Vec<_> = piece::all(&write, &project, Which::Open)
		.expect("they are read")
		.iter()
		.map(|piece| piece.id)
		.collect();
	assert_eq!(order, [two, one]);
}

#[test]
fn a_piece_that_cannot_be_is_refused_with_what_to_give() {
	let ground = Ground::new();
	let mut store = ground.store();
	ground.worktree("side");
	let cases = [
		(Given::default(), "a name"),
		(on("nowhere"), "no branch nowhere"),
		(on("main"), "branch of its own"),
		(
			Given {
				branch: None,
				..on("side")
			},
			"branch or worktree",
		),
		(
			Given {
				kind: Some("art".into()),
				..on("side")
			},
			"code, data, platform, spec or chore",
		),
		(
			Given {
				wave: Some("9".into()),
				..on("side")
			},
			"start_wave",
		),
		(
			Given {
				left_out: Some(vec![("review".into(), " ".into())]),
				..on("side")
			},
			"say why review",
		),
	];
	for (given, expected) in cases {
		let why =
			start(&ground, &mut store, &given).expect_err("it is refused");
		let why = why.to_string();
		assert!(why.contains(expected), "{expected:?} is not in {why:?}");
	}
	let none = piece::all(store.read(), &ground.project(), Which::All);
	assert!(none.expect("they are read").is_empty());
	start(&ground, &mut store, &on("side")).expect("it starts");
	let why = start(&ground, &mut store, &on("side")).expect_err("it is taken");
	assert!(why.to_string().contains("W-01 is on the branch side"));
}

#[test]
fn a_follow_up_is_due_once_what_it_waits_for_has_happened() {
	let ground = Ground::new();
	let mut store = ground.store();
	ground.worktree("side");
	let id = start(&ground, &mut store, &on("side")).expect("it starts");
	let project = ground.project();
	let write = store.write().expect("it writes");
	let whose = (&*project, "one");
	let landed = Due::Landed(Subject::Piece(id));
	for due in [Due::Now, landed.clone(), Due::Settled("D-1".into())] {
		follow::add(&write, whose, None, "do it", &due, NOW).expect("added");
	}
	let nothing = Due::Landed(Subject::Piece(PieceId(9)));
	assert!(follow::add(&write, whose, None, "x", &nothing, NOW).is_err());
	let open = follow::open(&write, &project).expect("they are read");
	assert_eq!(open.len(), 3);
	assert_eq!(open[1].due, landed);
	let due = |has: bool| -> Vec<bool> {
		open.iter()
			.map(|it| {
				follow::is_due(&it.due, Moment::now(), |_| has, |_| false)
			})
			.collect()
	};
	assert_eq!(due(false), [true, false, false]);
	assert_eq!(due(true), [true, true, false]);
	follow::end(&write, &project, open[0].id, follow::End::Done, NOW)
		.expect("it ends");
	assert!(
		follow::end(&write, &project, open[0].id, follow::End::Done, NOW)
			.is_err()
	);
	assert_eq!(follow::open(&write, &project).expect("read").len(), 2);
}

#[test]
fn a_dropped_piece_keeps_its_reason_and_its_last_commit() {
	let ground = Ground::new();
	let mut store = ground.store();
	let tree = ground.worktree("side");
	let last = commit(&tree, "a.txt", "a");
	let id = start(&ground, &mut store, &on("side")).expect("it starts");
	let project = ground.project();
	let write = store.write().expect("it writes");
	let subject = Subject::Piece(id);
	assert!(piece::drop(&write, &project, &subject, " ", NOW).is_err());
	piece::drop(&write, &project, &subject, "not needed", NOW).expect("so");
	assert!(piece::drop(&write, &project, &subject, "again", NOW).is_err());
	write.commit().expect("it is kept");
	let piece = piece::find(store.read(), &project, id).expect("it is there");
	assert_eq!(piece.last_commit, Some(last));
	assert!(matches!(
		stage(&ground, &store, id),
		Stage::Dropped(dropped) if dropped.why == "not needed"
	));
}
