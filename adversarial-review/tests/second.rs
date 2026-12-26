//! A second look at what changed since a review, and what the writer's own
//! checks said.

mod common;

use std::{
	fs,
	path::{Path, PathBuf},
};

use common::git;
use serde_json::{Value, json};
use tempfile::TempDir;

/// The leave that a person gives sessions here.
const LEAVE: &str = "[agents]\nmay_start = true\n";

/// A repository with something staged, and a home folder.
struct Project {
	/// Holds both, until the test is over.
	held: TempDir,
}

impl Project {
	/// One whose person's settings are these.
	fn new(settings: &str) -> Self {
		let held = tempfile::tempdir().expect("a folder can be made");
		let project = Self { held };
		project.write("home/.claude/adversarial-review.toml", settings);
		project.write("p/a.py", "1\n");
		let root = project.root();
		git(&root, &["init", "-q", "-b", "main", "--template="]);
		git(&root, &["config", "user.name", "t"]);
		git(&root, &["config", "user.email", "t@example.invalid"]);
		git(&root, &["config", "core.autocrlf", "false"]);
		git(&root, &["add", "-A"]);
		git(&root, &["commit", "-q", "-m", "x"]);
		project.stage("2\n");
		project
	}

	/// The project's root.
	fn root(&self) -> PathBuf {
		self.held.path().join("p")
	}

	/// Writes a file.
	fn write(&self, name: &str, text: &str) {
		let path = self.held.path().join(name);
		fs::create_dir_all(path.parent().expect("a folder")).expect("made");
		fs::write(&path, text).expect("it is written");
	}

	/// Changes the file and stages that; gives the tree.
	fn stage(&self, text: &str) -> String {
		self.write("p/a.py", text);
		git(&self.root(), &["add", "-A"]);
		git(&self.root(), &["write-tree"]).trim().to_owned()
	}

	/// Has one of Claude's tools do something here.
	fn tool(&self, name: &str, mut given: Value) -> Result<Value, String> {
		given["cwd"] = json!(self.root());
		let home = self.held.path().join("home");
		common::job(&home, ["tool", name], &given)
	}

	/// Asks for a review of what is staged, with more given.
	fn ask(&self, more: Value) -> Result<Value, String> {
		let mut given =
			json!({"change": {"scope": "staged"}, "described": "it"});
		for (key, value) in more.as_object().expect("an object") {
			given[key] = value.clone();
		}
		self.tool("start", given)
	}

	/// The same, which is not refused; gives the run.
	fn begin(&self, more: Value) -> PathBuf {
		let begun = self.ask(more).expect("it begins");
		begun["run"].as_str().expect("there is one").into()
	}

	/// Notes something in a run.
	fn note(&self, run: &Path, key: &str, what: Value) -> Result<(), String> {
		let mut given = json!({"run": run});
		given[key] = what;
		self.tool("note", given).map(drop)
	}

	/// Ends a run whose reviewer looked.
	fn finish(&self, run: &Path) -> Value {
		let check = json!({"name": "x", "covered": "all"});
		self.note(run, "check", check).expect("it is noted");
		self.tool("run", json!({"action": "finish", "run": run}))
			.expect("it ends")
	}

	/// A review with three findings: one mended, one invalid, one left open.
	fn earlier(&self) -> PathBuf {
		let run = self.begin(json!({}));
		for (id, severity) in [("F1", "high"), ("F2", "low"), ("F3", "medium")]
		{
			let finding = json!({
				"id": id, "severity": severity, "dimension": "d",
				"file": "a.py", "line": 1, "summary": format!("{id} is wrong"),
				"failure_scenario": format!("what {id} does\n```\n## open"),
				"verdict": "confirmed", "also_at": [format!("z{id}.py:7")],
			});
			self.note(&run, "finding", finding).expect("it is noted");
		}
		self.finish(&run);
		for (id, status, resolution) in [
			("F1", "fixed", "it works now, I promise"),
			("F2", "invalid", "its premise is wrong"),
		] {
			let given = json!({
				"action": "set", "run": run, "findings": [id],
				"status": status, "resolution": resolution,
			});
			self.tool("run", given).expect("it is recorded");
		}
		run
	}
}

/// What a file of a run holds.
fn text(run: &Path, name: &str) -> String {
	fs::read_to_string(run.join(name)).expect("it is there")
}

/// The change is what came since, and what somebody says of a mend is a claim.
#[test]
fn a_second_look_is_at_what_changed_since() {
	let project = Project::new(LEAVE);
	let first = project.earlier();
	project.stage("3\n");
	let begun = project.ask(json!({"since": first})).expect("it begins");
	let run = PathBuf::from(begun["run"].as_str().expect("there is one"));
	assert!(begun["notes"].to_string().contains("1 finding"), "{begun}");
	let patch = text(&run, "change.patch");
	assert!(patch.contains("-2\n+3"), "{patch}");
	let brief = text(&run, "brief.md");
	for words in [
		"F1 is wrong",
		// What it says is text, whatever it looks like.
		"````\nF1 is wrong\n\nwhat F1 does\n```\n## open\n\nAlso at:\nzF1.py:7\n````",
		"F3 is wrong",
		"a.py:1",
	] {
		assert!(brief.contains(words), "{words}: {brief}");
	}
	for words in ["promise", "F2 is wrong", "premise", "fixed", "{{"] {
		assert!(!brief.contains(words), "{words}: {brief}");
	}
	let id = first.file_name().expect("a name").to_str().expect("a text");
	let facts: Value =
		serde_json::from_str(&text(&run, "run.json")).expect("JSON");
	assert_eq!(facts["since"], id);
	// A run is named by its ID as well.
	project.begin(json!({"since": id}));
}

/// Each earlier finding has an answer, or it is said that there is none.
#[test]
fn each_earlier_finding_is_answered() {
	let project = Project::new(LEAVE);
	let first = project.earlier();
	project.stage("3\n");
	let run = project.begin(json!({"since": first}));
	let says = |finding: &str, says: &str| {
		let given =
			json!({"finding": finding, "says": says, "why": "I ran it"});
		project.note(&run, "rechecked", given)
	};
	for (finding, answer, words) in [
		("F9", "gone", "F1, F3"),
		("F2", "gone", "F1, F3"),
		("F1", "mended", "still_there"),
	] {
		let why = says(finding, answer).expect_err("it is refused");
		assert!(why.contains(words), "{why}");
	}
	let ready = json!({"says": "ready", "why": "x"});
	let why = project.note(&run, "conclusion", ready.clone());
	let why = why.expect_err("nobody looked at a high one");
	assert!(why.contains("F1"), "{why}");
	says("F1", "gone").expect("it is noted");
	says("F1", "still_there").expect("it is noted");
	let why = project.note(&run, "conclusion", ready.clone());
	let why = why.expect_err("a high one is still there");
	assert!(why.contains("F1"), "{why}");
	says("F1", "gone").expect("the last word counts");
	project
		.note(&run, "conclusion", ready)
		.expect("it is ready now");
	let why = says("F1", "still_there").expect_err("it was said to be ready");
	assert!(why.contains("conclusion"), "{why}");
	let ended = project.finish(&run);
	let earlier = &ended["earlier"];
	assert_eq!(earlier["words"], "1 gone, 1 unanswered (F3)");
	assert_eq!(earlier["findings"][0]["says"], "gone");
	assert_eq!(earlier["findings"][0]["why"], "I ran it");
	assert_eq!(earlier["findings"][1]["says"], Value::Null);
	let page = text(&run, "report.html");
	assert!(page.contains("1 gone, 1 unanswered (F3)"), "{page}");
	assert!(page.contains("F3 is wrong"), "{page}");
	assert_eq!(ended["left"], Value::Null, "the lists are the run's own");
}

/// What the last look left open is not lost by looking again.
#[test]
fn what_was_not_answered_is_asked_again() {
	let project = Project::new(LEAVE);
	let first = project.earlier();
	project.stage("3\n");
	let second = project.begin(json!({"since": first}));
	let gone = json!({"finding": "F1", "says": "gone", "why": "I ran it"});
	project
		.note(&second, "rechecked", gone)
		.expect("it is noted");
	project.finish(&second);
	project.stage("4\n");
	let third = project.ask(json!({"since": second})).expect("it begins");
	assert!(third["notes"].to_string().contains("E-F3"), "{third}");
	let run = PathBuf::from(third["run"].as_str().expect("there is one"));
	let brief = text(&run, "brief.md");
	assert!(brief.contains("### E-F3"), "{brief}");
	assert!(!brief.contains("F1 is wrong"), "{brief}");
	let gone = json!({"finding": "E-F3", "says": "gone", "why": "I ran it"});
	project.note(&run, "rechecked", gone).expect("it is noted");
}

/// Each scope has its own way to the state; what it is compared with is what
/// the earlier review saw.
#[test]
fn every_scope_has_a_second_look() {
	let project = Project::new(LEAVE);
	let first = project.earlier();
	let tree = project.stage("3\n");
	// Made anew against the same commit as the one before.
	let patch = git(&project.root(), &["diff", "--cached", "HEAD"]);
	project.write("mended.patch", &patch);
	git(&project.root(), &["commit", "-q", "-m", "y"]);
	let patch = project.held.path().join("mended.patch");
	for change in [
		json!({"scope": "commit", "commit": "HEAD"}),
		json!({"scope": "tree", "tree": tree}),
		json!({"scope": "patch", "patch": patch, "base": "HEAD~1"}),
	] {
		let given = json!({"since": first, "change": change});
		let run = project.begin(given);
		let patch = text(&run, "change.patch");
		assert!(patch.contains("-2\n+3"), "{change}: {patch}");
	}
}

/// Commits all there is, and gives the commit.
fn commit(project: &Project) -> String {
	git(&project.root(), &["add", "-A"]);
	git(&project.root(), &["commit", "-q", "-m", "x"]);
	head(project)
}

/// The commit that is checked out.
fn head(project: &Project) -> String {
	let head = git(&project.root(), &["rev-parse", "HEAD"]);
	head.trim().to_owned()
}

/// Has the main branch get a new file of ten lines, and merges that with
/// `how`.
fn merge(project: &Project, name: &str, how: &[&str]) {
	let root = project.root();
	git(&root, &["checkout", "-q", "main"]);
	project.write(&format!("p/{name}"), &"theirs\n".repeat(10));
	commit(project);
	git(&root, &["checkout", "-q", "work"]);
	let mut asked = vec!["merge", "-q", "--no-edit", "main"];
	asked.extend(how);
	git(&root, &asked);
}

/// A review of a commit on a branch of its own, with three findings.
fn on_a_branch() -> (Project, PathBuf) {
	let project = Project::new(LEAVE);
	git(&project.root(), &["checkout", "-q", "-b", "work"]);
	let first = project.earlier();
	commit(&project);
	(project, first)
}

/// What a start says besides.
fn notes(begun: &Value) -> String {
	begun["notes"].to_string()
}

/// A merge between a review and the mend is not looked at again, the mend is,
/// and the earlier findings are checked off all the same.
#[test]
fn a_mend_is_looked_at_alone() {
	let (project, first) = on_a_branch();
	merge(&project, "theirs.py", &[]);
	let merged = head(&project);
	let tree = project.stage("3\n");
	for (change, is_committed) in [
		(json!({"scope": "staged", "base": merged}), false),
		(
			json!({"scope": "tree", "tree": tree, "base": merged}),
			false,
		),
		(
			json!({"scope": "commit", "commit": "HEAD", "base": merged}),
			true,
		),
	] {
		if is_committed {
			commit(&project);
		}
		let given = json!({"since": first, "change": change});
		let begun = project.ask(given).expect("it begins");
		let run = PathBuf::from(begun["run"].as_str().expect("there is one"));
		let patch = text(&run, "change.patch");
		assert!(patch.contains("-2\n+3"), "{change}: {patch}");
		assert!(!patch.contains("theirs"), "{change}: {patch}");
		let brief = text(&run, "brief.md");
		assert!(brief.contains("### F1") && brief.contains("### F3"));
		assert!(brief.contains("saw another state"), "{brief}");
		assert!(!brief.contains("saw the state that this change"), "{brief}");
		assert!(!brief.contains("{{"), "{brief}");
		let gap = "1 file and 10 changed lines, which this review does not";
		assert!(notes(&begun).contains(gap), "{begun}");
		assert!(!notes(&begun).contains("merge"), "{begun}");
		let ended = project.finish(&run);
		assert!(ended["since_gap"].to_string().contains(gap), "{ended}");
		assert!(text(&run, "report.html").contains(gap));
	}
}

/// Nothing is said to be left out where nothing is.
#[test]
fn a_base_may_leave_nothing_out() {
	let (project, first) = on_a_branch();
	project.stage("3\n");
	// What was reviewed was staged then, and is committed now.
	for (base, is_from_there) in [("HEAD", true), ("HEAD~1", false)] {
		let change = json!({"scope": "staged", "base": base});
		let begun = project.ask(json!({"since": first, "change": change}));
		let begun = begun.expect("it begins");
		assert!(!notes(&begun).contains("does not look at"), "{begun}");
		let run = PathBuf::from(begun["run"].as_str().expect("there is one"));
		let brief = text(&run, "brief.md");
		let is = brief.contains("saw the state that this change");
		assert_eq!(is, is_from_there, "{base}: {brief}");
	}
}

/// Whoever starts it learns what a merge brought, before it costs anything.
#[test]
fn merges_in_the_change_are_told() {
	let (project, first) = on_a_branch();
	project.stage("3\n");
	let begun = project.ask(json!({"since": first})).expect("it begins");
	assert!(!notes(&begun).contains("merge"), "{begun}");
	commit(&project);
	merge(&project, "one.py", &[]);
	let one = head(&project);
	merge(&project, "two.py", &[]);
	let two = head(&project);
	project.stage("4\n");
	let begun = project.ask(json!({"since": first})).expect("it begins");
	let said = notes(&begun);
	for words in [
		"2 merges",
		&format!("{} brought 1 file and 10 changed lines", &one[..12]),
		&format!("{} brought 1 file and 10 changed lines", &two[..12]),
		&format!("base {two}"),
		"made before",
	] {
		assert!(said.contains(words), "{words}: {said}");
	}
}

/// One that is not committed yet is in what is staged as well.
#[test]
fn a_merge_that_is_only_staged_is_told() {
	let (project, first) = on_a_branch();
	merge(&project, "one.py", &["--no-commit", "--no-ff"]);
	let begun = project.ask(json!({"since": first})).expect("it begins");
	let said = notes(&begun);
	assert!(said.contains("not committed yet"), "{said}");
	assert!(said.contains("1 file and 10 changed lines"), "{said}");
}

/// A branch that was put on another place brings what others did with no merge.
#[test]
fn a_rewritten_branch_is_told() {
	let (project, _) = on_a_branch();
	let change = json!({"scope": "commit", "commit": "HEAD"});
	let first = project.begin(json!({"change": change}));
	project.finish(&first);
	let root = project.root();
	git(&root, &["checkout", "-q", "main"]);
	project.write("p/theirs.py", "1\n");
	commit(&project);
	git(&root, &["checkout", "-q", "work"]);
	git(&root, &["rebase", "-q", "main"]);
	let given = json!({"since": first, "change": change});
	let begun = project.ask(given).expect("it begins");
	assert!(notes(&begun).contains("rebase"), "{begun}");
}

/// What cannot be known is not passed over.
#[test]
fn it_is_told_where_merges_are_not_known() {
	let (project, first) = on_a_branch();
	let tree = project.stage("3\n");
	project.stage("4\n");
	let change = json!({"scope": "tree", "tree": tree});
	let given = json!({"since": first, "change": change});
	let begun = project.ask(given).expect("it begins");
	assert!(notes(&begun).contains("is not known"), "{begun}");
	// As a run from before that was kept, whose state no commit holds.
	let (project, _) = on_a_branch();
	project.stage("7\n");
	let first = project.begin(json!({}));
	project.finish(&first);
	forget_head(&first);
	project.stage("8\n");
	let begun = project.ask(json!({"since": first})).expect("it begins");
	assert!(notes(&begun).contains("is not known"), "{begun}");
}

/// Has the main branch get a file of others' work, and stays there.
fn others(project: &Project, name: &str, lines: usize) {
	git(&project.root(), &["checkout", "-q", "main"]);
	project.write(&format!("p/{name}"), &"theirs\n".repeat(lines));
	commit(project);
}

/// Goes back to the branch that is reviewed.
fn back(project: &Project) {
	git(&project.root(), &["checkout", "-q", "work"]);
}

/// The base may be on another line, where the reviewed branch's own work is
/// not: all of that is looked at once more, and only the rest is not.
#[test]
fn a_base_on_another_line_leaves_out_what_is_new_there() {
	let (project, _) = on_a_branch();
	project.write("p/feat.py", &"ours\n".repeat(50));
	commit(&project);
	let change = json!({"scope": "commit", "commit": "HEAD", "base": "main"});
	let first = project.begin(json!({"change": change}));
	project.finish(&first);
	merge(&project, "theirs.py", &[]);
	project.write("p/feat.py", &"ours\n".repeat(51));
	commit(&project);
	for base in ["main", "main^{tree}"] {
		let change = json!({"scope": "commit", "commit": "HEAD", "base": base});
		let begun = project.ask(json!({"since": first, "change": change}));
		let begun = begun.expect("it begins");
		let said = notes(&begun);
		assert!(said.contains("are 1 file and 10 changed lines"), "{said}");
	}
}

/// One older than the earlier state leaves nothing out, however it is named.
#[test]
fn an_older_base_leaves_nothing_out() {
	let project = Project::new(LEAVE);
	for text in ["2\n", "3\n"] {
		project.stage(text);
		commit(&project);
	}
	project.stage("4\n");
	let first = project.begin(json!({}));
	project.finish(&first);
	project.stage("5\n");
	for is_old in [false, true] {
		if is_old {
			forget_head(&first);
		}
		for base in ["HEAD", "HEAD~1", "HEAD~2", "HEAD~2^{tree}"] {
			let change = json!({"scope": "staged", "base": base});
			let given = json!({"since": first, "change": change});
			let begun = project.ask(given).expect("it begins");
			let said = notes(&begun);
			assert!(!said.contains("does not look at"), "{base}: {said}");
		}
	}
}

/// Makes a run one of a version that did not keep its commit.
fn forget_head(run: &Path) {
	let mut kept: Value =
		serde_json::from_str(&text(run, "run.json")).expect("JSON");
	let exact = kept["exact"].as_object_mut().expect("an object");
	exact.remove("head").expect("it is kept now");
	fs::write(run.join("run.json"), kept.to_string()).expect("written");
}

/// Where nothing is left to review, it is not to pass for reviewed.
#[test]
fn a_base_that_leaves_nothing_says_what_was_not_seen() {
	let (project, first) = on_a_branch();
	project.stage("3\n");
	commit(&project);
	merge(&project, "theirs.py", &[]);
	let change = json!({"scope": "commit", "commit": "HEAD"});
	let given = json!({"since": first, "change": change});
	let begun = project.ask(given).expect("it begins");
	let said = notes(&begun);
	assert!(
		said.contains("brought 1 file and 10 changed lines"),
		"{said}"
	);
	// The merge is the last there is, so what came before it is offered.
	let mend = git(&project.root(), &["rev-parse", "HEAD~1"]);
	assert!(said.contains(&format!("commit {}", mend.trim())), "{said}");
	assert!(!said.contains("with base"), "{said}");
	let change = json!({"scope": "commit", "commit": mend.trim()});
	let alone = project.begin(json!({"since": first, "change": change}));
	assert!(!text(&alone, "change.patch").contains("theirs"));

	let change = json!({"scope": "staged", "base": "HEAD"});
	let given = json!({"since": first, "change": change});
	let begun = project.ask(given).expect("it is asked");
	assert_eq!(begun["run"], Value::Null);
	assert!(notes(&begun).contains("2 files and"), "{begun}");
}

/// What was staged when it was reviewed is below no commit that a rebase takes
/// away, and others' work comes all the same.
#[test]
fn a_rebase_after_a_review_of_what_was_staged_is_told() {
	let (project, first) = on_a_branch();
	others(&project, "theirs.py", 70);
	back(&project);
	git(&project.root(), &["rebase", "-q", "main"]);
	project.stage("3\n");
	let begun = project.ask(json!({"since": first})).expect("it begins");
	let said = notes(&begun);
	assert!(
		said.contains("rebase") && said.contains("2 commits are"),
		"{said}"
	);
}

/// The mend may be in the commit with what was reviewed, and a merge come after.
#[test]
fn a_merge_after_an_amended_commit_is_told_too() {
	let (project, _) = on_a_branch();
	let change = json!({"scope": "commit", "commit": "HEAD"});
	let first = project.begin(json!({"change": change}));
	project.finish(&first);
	project.stage("3\n");
	git(&project.root(), &["commit", "-q", "--amend", "--no-edit"]);
	merge(&project, "theirs.py", &[]);
	let merged = head(&project);
	let given = json!({"since": first, "change": change});
	let begun = project.ask(given).expect("it begins");
	let said = notes(&begun);
	let words = format!("{} brought 1 file and 10 changed", &merged[..12]);
	assert!(said.contains(&words), "{said}");
	assert!(said.contains("may hold the mend as well"), "{said}");
	assert!(
		said.contains("2 files and 12 changed lines in all"),
		"{said}"
	);
}

/// Work that goes on as usual gives no cause for a word.
#[test]
fn usual_work_is_not_remarked_on() {
	let (project, first) = on_a_branch();
	project.stage("3\n");
	commit(&project);
	project.stage("4\n");
	let begun = project.ask(json!({"since": first})).expect("it begins");
	let said = notes(&begun);
	assert!(
		!said.contains("merge") && !said.contains("rebase"),
		"{said}"
	);
	// A run from before knows its commit by what that holds.
	forget_head(&first);
	let begun = project.ask(json!({"since": first})).expect("it begins");
	assert!(!notes(&begun).contains("merge"), "{begun}");
}

/// The reviewed branch may be the one that is merged: what is told is others'
/// work, and no merge that was there before.
#[test]
fn a_merge_into_another_branch_is_measured_from_the_reviewed_one() {
	let (project, first) = on_a_branch();
	let root = project.root();
	others(&project, "one.py", 30);
	git(&root, &["checkout", "-q", "-b", "side", "HEAD~1"]);
	project.write("p/two.py", &"theirs\n".repeat(40));
	commit(&project);
	git(&root, &["checkout", "-q", "main"]);
	git(&root, &["merge", "-q", "--no-edit", "side"]);
	git(&root, &["merge", "-q", "--no-edit", "work"]);
	let merged = head(&project);
	project.stage("3\n");
	let begun = project.ask(json!({"since": first})).expect("it begins");
	let said = notes(&begun);
	assert!(said.contains("1 merge made"), "{said}");
	assert!(!said.contains("nothing"), "{said}");
	let words = format!("{} brought 2 files and 70 changed", &merged[..12]);
	assert!(said.contains(&words), "{said}");
	assert!(
		said.contains("3 files and 72 changed lines in all"),
		"{said}"
	);
}

/// Puts work on a branch that leaves from here, and merges it into `into`.
fn pull(project: &Project, name: &str, into: &str) {
	let root = project.root();
	git(&root, &["checkout", "-q", "-b", name]);
	project.write(&format!("p/{name}.py"), &"theirs\n".repeat(70));
	commit(project);
	git(&root, &["checkout", "-q", into]);
	git(&root, &["merge", "-q", "--no-ff", "--no-edit", name]);
}

/// Nothing tells a branch with the mend from one with others' work, so every
/// merge is named, whenever its branch began.
#[test]
fn what_began_after_the_review_is_told_too() {
	let (project, first) = on_a_branch();
	let root = project.root();
	let brought =
		|id: &str| format!("{} brought 1 file and 70 changed lines", &id[..12]);
	pull(&project, "one", "work");
	let one = head(&project);
	project.stage("3\n");
	let begun = project.ask(json!({"since": first})).expect("it begins");
	assert!(notes(&begun).contains(&brought(&one)), "{begun}");
	commit(&project);

	// The branch goes into another, which then takes one more.
	others(&project, "own.py", 70);
	git(&root, &["merge", "-q", "--no-edit", "work"]);
	let into = head(&project);
	pull(&project, "two", "main");
	let two = head(&project);
	project.stage("4\n");
	let begun = project.ask(json!({"since": first})).expect("it begins");
	let said = notes(&begun);
	assert!(said.contains("3 merges"), "{said}");
	for merge in [&one, &into, &two] {
		assert!(said.contains(&brought(merge)), "{merge}: {said}");
	}
	let change = json!({"scope": "staged", "base": two});
	assert!(said.contains(&format!("base {two}")), "{said}");
	let alone = project.begin(json!({"since": first, "change": change}));
	assert!(!text(&alone, "change.patch").contains("theirs"));
	commit(&project);

	// And that is taken back.
	back(&project);
	git(&root, &["merge", "-q", "--no-ff", "--no-edit", "main"]);
	project.stage("5\n");
	let begun = project.ask(json!({"since": first})).expect("it begins");
	let said = notes(&begun);
	assert!(said.contains("2 merges"), "{said}");
	assert!(!said.contains("nothing"), "{said}");
}

/// One commit may be others' work as well, where none holds what was reviewed.
#[test]
fn a_commit_beneath_what_was_staged_is_told() {
	let project = Project::new(LEAVE);
	let first = project.earlier();
	git(&project.root(), &["reset", "-q", "--hard"]);
	project.write("p/theirs.py", &"theirs\n".repeat(70));
	commit(&project);
	project.stage("3\n");
	let begun = project.ask(json!({"since": first})).expect("it begins");
	assert!(notes(&begun).contains("1 commit is new"), "{begun}");
}

/// What was reviewed and is gone is in no patch, whoever took it away.
#[test]
fn reviewed_work_that_was_dropped_is_told() {
	let (project, first) = on_a_branch();
	merge(&project, "theirs.py", &[]);
	// As a merge has it that took the other side.
	project.stage("1\n");
	git(&project.root(), &["commit", "-q", "--amend", "--no-edit"]);
	project.write("p/new.py", "1\n");
	git(&project.root(), &["add", "-A"]);
	for base in ["HEAD", "main"] {
		let change = json!({"scope": "staged", "base": base});
		let given = json!({"since": first, "change": change});
		let begun = project.ask(given).expect("it begins");
		let said = notes(&begun);
		assert!(said.contains("2 files and 12 changed lines"), "{said}");
	}
}

/// What came in and is as the earlier review saw it by now is no gap.
#[test]
fn what_was_undone_since_is_no_gap() {
	let (project, first) = on_a_branch();
	merge(&project, "theirs.py", &[]);
	let merged = head(&project);
	git(&project.root(), &["rm", "-q", "theirs.py"]);
	project.stage("3\n");
	let change = json!({"scope": "staged", "base": merged});
	let given = json!({"since": first, "change": change});
	let begun = project.ask(given).expect("it begins");
	assert!(!notes(&begun).contains("does not look at"), "{begun}");
}

/// A patch has no base to leave a merge out with.
#[test]
fn a_patch_is_not_told_of_a_base() {
	let (project, first) = on_a_branch();
	merge(&project, "theirs.py", &[]);
	project.stage("3\n");
	let patch = git(&project.root(), &["diff", "--cached", "HEAD"]);
	project.write("mend.patch", &patch);
	project.stage("9\n");
	let patch = project.held.path().join("mend.patch");
	let change = json!({"scope": "patch", "patch": patch, "base": "HEAD"});
	let given = json!({"since": first, "change": change});
	let begun = project.ask(given).expect("it begins");
	let said = notes(&begun);
	assert!(
		said.contains("brought 1 file and 10 changed lines"),
		"{said}"
	);
	assert!(!said.contains("with base"), "{said}");
	assert!(said.contains("staged"), "{said}");
}

/// What is being merged is in what is staged whatever the base, and may be of
/// several branches.
#[test]
fn whatever_is_being_merged_is_told() {
	let (project, first) = on_a_branch();
	let root = project.root();
	for (name, lines) in [("one", 10), ("two", 500)] {
		git(&root, &["checkout", "-q", "-b", name, "main"]);
		project.write(&format!("p/{name}.py"), &"theirs\n".repeat(lines));
		commit(&project);
	}
	back(&project);
	git(
		&root,
		&["commit", "-q", "--amend", "-m", "z", "--allow-empty"],
	);
	git(&root, &["merge", "-q", "--no-commit", "one", "two"]);
	for change in [
		json!({"scope": "staged"}),
		json!({"scope": "staged", "base": "HEAD"}),
	] {
		let begun = project.ask(json!({"since": first, "change": change}));
		let said = notes(&begun.expect("it begins"));
		assert!(said.contains("not committed yet"), "{said}");
		assert!(said.contains("1 file and 10 changed lines"), "{said}");
		assert!(said.contains("1 file and 500 changed lines"), "{said}");
		assert!(said.contains("made in the merge itself"), "{said}");
	}
	let change = json!({"scope": "staged", "unit": "a.py"});
	project.stage("3\n");
	let begun = project.ask(json!({"since": first, "change": change}));
	let said = notes(&begun.expect("it begins"));
	assert!(
		!said.contains("unknown") && said.contains("nothing"),
		"{said}"
	);
}

/// In a clone with a part of the history nothing can be told from its end.
#[test]
fn a_shallow_history_is_not_taken_for_a_rewritten_one() {
	let (project, _) = on_a_branch();
	let change = json!({"scope": "commit", "commit": "HEAD"});
	let first = project.begin(json!({"change": change}));
	project.finish(&first);
	for text in ["3\n", "4\n"] {
		project.stage(text);
		commit(&project);
	}
	let shallow = format!("{}\n", head(&project));
	project.write("p/.git/shallow", &shallow);
	let given = json!({"since": first, "change": change});
	let begun = project.ask(given).expect("it begins");
	let said = notes(&begun);
	assert!(said.contains("is not known"), "{said}");
	assert!(!said.contains("rewritten"), "{said}");
}

/// The IDs of earlier findings are not free for others, and where a run of an
/// older version has one so, no answer is to count for two.
#[test]
fn no_two_earlier_findings_have_one_id() {
	let project = Project::new(LEAVE);
	let first = project.earlier();
	project.stage("3\n");
	let second = project.begin(json!({"since": first}));
	let finding = |id: &str| {
		json!({
			"id": id, "severity": "high", "dimension": "d", "file": "a.py",
			"line": 1, "summary": "s", "failure_scenario": "f",
			"verdict": "confirmed",
		})
	};
	for id in ["E-F1", "B-F1"] {
		let why = project.note(&second, "finding", finding(id));
		assert!(why.expect_err("it is refused").contains("F1, F2"), "{id}");
	}
	let line = format!("{}\n", finding("E-F1"));
	let line = line.replacen('{', "{\"status\":\"open\",", 1);
	fs::write(second.join("findings.jsonl"), line).expect("written");
	project.finish(&second);
	project.stage("4\n");
	let third = project.begin(json!({"since": second}));
	let list = text(&third, "earlier.jsonl");
	let ids: Vec<Value> = list
		.lines()
		.map(|line| serde_json::from_str::<Value>(line).expect("JSON"))
		.map(|one| one["id"].clone())
		.collect();
	assert_eq!(ids, ["E-F1", "E-F3", "E-F1-2"]);
}

/// Of a partner too it is said what is left out, and one that saw another
/// state is no partner.
#[test]
fn a_partner_is_looked_at_as_closely() {
	let project = Project::new(LEAVE_TWO);
	let (one, other) = two(&project, json!({}));
	project.finish(&one);
	project.finish(&other);
	let given = json!({
		"action": "set", "run": other, "findings": ["F1"],
		"status": "invalid", "resolution": "it is not so",
	});
	project.tool("run", given).expect("it is recorded");
	project.stage("3\n");
	let begun = project.ask(json!({"since": one})).expect("it begins");
	let name = other.file_name().expect("a name").to_string_lossy();
	let left_out = format!("1 finding of {name} is left out");
	assert!(notes(&begun).contains(&left_out), "{begun}");
	let tree = git(&project.root(), &["rev-parse", "HEAD^{tree}"]);
	let mut kept: Value =
		serde_json::from_str(&text(&other, "run.json")).expect("JSON");
	kept["exact"]["tree"] = json!(tree.trim());
	fs::write(other.join("run.json"), kept.to_string()).expect("written");
	let begun = project.ask(json!({"since": one})).expect("it begins");
	assert!(notes(&begun).contains("another state"), "{begun}");
}

/// Two reviews of what is staged, each with a finding; the second's runs last.
fn two(project: &Project, more: Value) -> (PathBuf, PathBuf) {
	let mut given = json!({"second": {"effort": "medium"}});
	for (key, value) in more.as_object().expect("an object") {
		given[key] = value.clone();
	}
	let begun = project.ask(given).expect("they begin");
	let run = |of: &Value| PathBuf::from(of["run"].as_str().expect("a run"));
	let (one, other) = (run(&begun), run(&begun["second"]));
	for (run, whose) in [(&one, "own"), (&other, "their")] {
		for id in ["F1", "F2"] {
			let finding = json!({
				"id": id, "severity": "high", "dimension": "d",
				"file": "a.py", "line": 1,
				"summary": format!("{whose} {id}"),
				"failure_scenario": "it fails", "verdict": "confirmed",
			});
			project.note(run, "finding", finding).expect("it is noted");
		}
	}
	(one, other)
}

/// The settings with which two may be started.
const LEAVE_TWO: &str =
	"[agents]\nmay_start = true\nefforts = [\"high\", \"medium\"]\n";

/// What either of two found is checked off, and `ready` waits for all of it.
#[test]
fn what_both_of_a_pair_found_is_handed_over() {
	let project = Project::new(LEAVE_TWO);
	let (one, other) = two(&project, json!({}));
	project.finish(&one);
	project.stage("3\n");
	let begun = project.ask(json!({"since": one})).expect("it begins");
	let id = |run: &Path| {
		let name = run.file_name().expect("a name");
		name.to_str().expect("a text").to_owned()
	};
	assert!(
		notes(&begun).contains(&id(&other)),
		"it is not over: {begun}"
	);
	let run = PathBuf::from(begun["run"].as_str().expect("there is one"));
	assert!(!text(&run, "brief.md").contains("### B-"));

	project.finish(&other);
	let same = json!([["F2", "F1"]]);
	let compared = json!({"action": "compare", "run": one, "same": same});
	project.tool("run", compared).expect("they are compared");
	let run = project.begin(json!({"since": one}));
	let brief = text(&run, "brief.md");
	for words in ["### F1", "### F2", "### B-F1", "### B-F2", "their F2"] {
		assert!(brief.contains(words), "{words}: {brief}");
	}
	assert!(!brief.contains(&id(&other)), "{brief}");
	let of_same = brief.split("### B-F1").nth(1).expect("it is there");
	let (of_same, rest) = of_same.split_once("### B-F2").expect("so is that");
	assert!(of_same.contains("same defect as F2"), "{of_same}");
	assert!(!rest.contains("same defect as"), "{rest}");
	let kept: Value =
		serde_json::from_str(&text(&run, "run.json")).expect("JSON");
	assert_eq!(kept["since"], id(&one));
	assert_eq!(kept["since_other"], id(&other));

	for finding in ["F1", "F2", "B-F1"] {
		let gone = json!({"finding": finding, "says": "gone", "why": "ran"});
		project.note(&run, "rechecked", gone).expect("it is noted");
	}
	let ready = json!({"says": "ready", "why": "x"});
	let why = project.note(&run, "conclusion", ready);
	assert!(why.expect_err("one is left").contains("B-F2"));
	project.finish(&run);
	assert!(text(&run, "report.html").contains(&id(&other)));
	project.stage("4\n");
	let third = project.begin(json!({"since": run}));
	let brief = text(&third, "brief.md");
	assert!(brief.contains("### E-B-F2"), "{brief}");
	assert!(!brief.contains("### E-B-F1"), "{brief}");
}

/// What both had to look at again is on the list once, and by either's word.
#[test]
fn what_both_took_over_is_handed_over_once() {
	let project = Project::new(LEAVE_TWO);
	let first = project.earlier();
	project.stage("3\n");
	let (one, other) = two(&project, json!({"since": first}));
	// One holds F1 to be gone and the other does not; neither says of F3.
	for (run, says) in [(&one, "gone"), (&other, "still_there")] {
		let said = json!({"finding": "F1", "says": says, "why": "I ran it"});
		project.note(run, "rechecked", said).expect("it is noted");
		project.finish(run);
	}
	project.stage("4\n");
	let begun = project.ask(json!({"since": one})).expect("it begins");
	let run = PathBuf::from(begun["run"].as_str().expect("there is one"));
	let brief = text(&run, "brief.md");
	assert!(brief.contains("### E-F3"), "{brief}");
	assert!(brief.contains("### B-E-F1"), "{brief}");
	assert!(!brief.contains("### B-E-F3"), "{brief}");
	assert!(notes(&begun).contains("E-F3, B-E-F1"), "{begun}");
	fs::remove_dir_all(&other).expect("it is removed");
	let begun = project.ask(json!({"since": one})).expect("it begins");
	assert!(notes(&begun).contains("is not there"), "{begun}");
}

/// Only a second look has anything to recheck.
#[test]
fn a_first_look_rechecks_nothing() {
	let project = Project::new(LEAVE);
	let run = project.begin(json!({}));
	let given = json!({"finding": "F1", "says": "gone", "why": "x"});
	let why = project.note(&run, "rechecked", given);
	assert!(why.expect_err("it is refused").contains("second look"));
	assert_eq!(project.finish(&run)["earlier"], Value::Null);
	assert!(!text(&run, "brief.md").contains("earlier review"));
}

/// It is only what it says it is with a state that was kept.
#[test]
fn a_second_look_needs_what_the_first_one_saw() {
	let project = Project::new(LEAVE);
	let refused = |given: Value, words: &str| {
		let why = project.ask(given).expect_err("it is refused");
		assert!(why.contains(words), "{words}: {why}");
	};
	let running = project.begin(json!({}));
	refused(json!({"since": running}), "not complete");
	refused(
		json!({"since": "20200101T000000Z-aaa"}),
		"20200101T000000Z-aaa",
	);
	let live = json!({"change": {"scope": "uncommitted"}});
	let live = project.begin(live);
	project.finish(&live);
	refused(json!({"since": live}), "exact state");
	let first = project.earlier();
	let change = json!({"scope": "uncommitted"});
	refused(json!({"since": first, "change": change}), "exact state");
	// Nothing changed since.
	let begun = project.ask(json!({"since": first})).expect("it is asked");
	assert_eq!(begun["run"], Value::Null);
	let facts =
		text(&first, "run.json").replace("\"tree\": \"", "\"tree\": \"0");
	fs::write(first.join("run.json"), facts).expect("written");
	project.stage("4\n");
	refused(json!({"since": first}), "no longer in the repository");
}

/// One reviewer answers for the list, by a person's command too.
#[test]
fn a_person_asks_for_a_second_look() {
	let project = Project::new("");
	let start = |more: Value, mode: &str, dimensions: Value| {
		let mut given = json!({
			"action": "start",
			"change": {"scope": "staged", "dimensions": dimensions},
			"choices": {
				"goal_source": "none", "variant": "generic", "mode": mode,
				"described": "it",
			},
		});
		for (key, value) in more.as_object().expect("an object") {
			given[key] = value.clone();
		}
		project.tool("run", given)
	};
	let first = start(json!({}), "base", json!([])).expect("it begins");
	let first = PathBuf::from(first["run"].as_str().expect("one"));
	project.finish(&first);
	project.stage("3\n");
	let since = json!({"since": first});
	let why = start(since.clone(), "deep", json!(["test-gaps"]));
	assert!(why.expect_err("it is refused").contains("deep"));
	let run = start(since, "base", json!([])).expect("it begins");
	// It found nothing, so there is nothing to check off.
	let run = PathBuf::from(run["run"].as_str().expect("one"));
	assert!(!text(&run, "brief.md").contains("rechecked"));
}

/// What the writer says of their own work reaches the reviewer only where it
/// speaks against it, and only where the person allowed it.
#[test]
fn a_reviewer_sees_which_checks_failed() {
	let checks = json!({"checks": [
		{"command": "make test", "passed": true, "output": "all 40 pass"},
		{"command": "make `lint`", "passed": false, "output": format!(
			"early{}late", "x".repeat(5000)
		)},
	]});
	let project = Project::new(LEAVE);
	let why = project.ask(checks.clone()).expect_err("it is refused");
	assert!(why.contains("may_give_checks"), "{why}");

	let project = Project::new(&format!("{LEAVE}may_give_checks = true\n"));
	let run = project.begin(checks);
	let brief = text(&run, "brief.md");
	for words in ["make test", "make `lint`", "late", "cut", "states"] {
		assert!(brief.contains(words), "{words}: {brief}");
	}
	for words in ["all 40 pass", "early", "passed", "{{"] {
		assert!(!brief.contains(words), "{words}: {brief}");
	}
	let ended = project.finish(&run);
	assert_eq!(ended["left"], Value::Null, "they are the run's own");
	let page = text(&run, "report.html");
	for words in ["all 40 pass", "early", "The writer"] {
		assert!(page.contains(words), "{words}");
	}
	for wrong in [
		json!({"checks": [{"command": " ", "passed": true}]}),
		json!({"checks": [{"command": "x"}]}),
	] {
		project.ask(wrong).expect_err("it is refused");
	}
}
