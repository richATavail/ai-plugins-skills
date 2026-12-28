//! What other programs read of the ledger, run as they run it.

mod common;

use std::process::Command;

use common::{Held, ROOT, project};
use ledger_pane::{
	item::{By, Outcome, Raiser, Said, Settlement},
	read::{Wanted, decisions},
};
use serde_json::{Value, json};

/// What `ledger-pane read` prints for the tests' project, or why it fails.
fn read(held: &Held, more: &[&str]) -> Result<Vec<Value>, String> {
	let output = Command::new(env!("CARGO_BIN_EXE_ledger-pane"))
		.args(["read", "--project", ROOT, "--database"])
		.arg(&held.path)
		.args(more)
		.output()
		.expect("it runs");
	if !output.status.success() {
		return Err(String::from_utf8_lossy(&output.stderr).into_owned());
	}
	let found: Value =
		serde_json::from_slice(&output.stdout).expect("it is JSON");
	assert_eq!(found["format"], 1);
	Ok(found["decisions"].as_array().expect("a list").clone())
}

/// Raises a decision as a Claude session, and gives its ID.
fn raise(held: &Held, title: &str) -> String {
	let chat = Raiser::claude("chat");
	let options = ["Yes".to_owned(), "No".to_owned()];
	let raised =
		held.ledger()
			.open_decision(&project(), Some(&chat), title, &options);
	let id = raised.expect("it is raised").id;
	// The program raises only for other agents; the plugin does for Claude.
	held.raw()
		.execute("UPDATE items SET session_id = 'chat' WHERE id = ?1", [&id])
		.expect("it is Claude's");
	id
}

/// Has an agent settle a decision.
fn settle(held: &Held, id: &str, words: &str) {
	let settled = Settlement {
		outcome: Outcome::Resolved,
		words: Some(words.to_owned()),
	};
	let by = Raiser::claude("chat");
	held.ledger()
		.settle_decision(ROOT, id, &settled, By::Agent(&by))
		.expect("it is settled");
}

/// The person answers in the ledger.
fn answer(held: &Held, id: &str, words: &str) {
	held.ledger()
		.answer(ROOT, id, &Said::Reply(words.to_owned()), None)
		.expect("it is answered");
}

/// Who answered a decision and with which words, once it is settled or not.
fn answered(held: &Held, id: &str) -> Value {
	let found = read(held, &["--id", id]).expect("it reads");
	let one = found.iter().find(|one| one["id"] == *id).expect("found");
	json!([one["answer"]["by"], one["answer"]["words"]])
}

#[test]
fn there_is_nothing_where_there_is_no_ledger_and_none_is_made() {
	let held = Held::new();
	assert_eq!(read(&held, &[]), Ok(Vec::new()));
	assert!(!held.path.exists());
}

#[test]
fn the_persons_own_words_are_told_from_an_agents() {
	let held = Held::new();
	let id = raise(&held, "May I?");
	let open = read(&held, &[]).expect("it reads");
	assert_eq!(open[0]["title"], "May I?");
	assert_eq!(open[0]["options"], json!(["Yes", "No"]));
	assert_eq!(open[0]["raised_by_session"], "chat");
	assert_eq!([&open[0]["answer"], &open[0]["settled"]], [&Value::Null; 2]);
	answer(&held, &id, "only on Tuesdays");
	assert_eq!(answered(&held, &id), json!(["ledger", "only on Tuesdays"]));
	// Settled in other words, it keeps the person's.
	settle(&held, &id, "yes, always");
	assert_eq!(answered(&held, &id), json!(["ledger", "only on Tuesdays"]));
	// Without an answer of theirs there is none, whatever the agent says.
	let other = raise(&held, "And this?");
	settle(&held, &other, "They said yes");
	assert_eq!(answered(&held, &other), json!([null, null]));
}

#[test]
fn an_answer_to_another_wording_counts_for_nothing() {
	let held = Held::new();
	let id = raise(&held, "Delete the copies?");
	answer(&held, &id, "Yes");
	let chat = Raiser::claude("chat");
	held.ledger()
		.edit_decision(ROOT, &id, Some("Delete it all?"), None, &chat)
		.expect("it is reworded");
	assert_eq!(answered(&held, &id), json!([null, null]));
	settle(&held, &id, "Yes");
	assert_eq!(answered(&held, &id), json!([null, null]));
	// Nor one from before the person opened it again.
	let id = raise(&held, "Install it?");
	answer(&held, &id, "Yes");
	settle(&held, &id, "Yes");
	held.ledger()
		.reopen_decision(ROOT, &id)
		.expect("it is open again");
	settle(&held, &id, "Yes");
	assert_eq!(answered(&held, &id), json!([null, null]));
}

#[test]
fn an_answer_in_a_batch_is_the_persons_until_it_is_sent() {
	let held = Held::new();
	let id = raise(&held, "May I?");
	held.ledger().begin_batch().expect("it begins");
	answer(&held, &id, "not yet decided");
	let shown = format!("{:?}", read(&held, &[]).expect("it reads"));
	assert!(!shown.contains("not yet decided"), "{shown}");
	held.ledger().leave_batch().expect("it is sent");
	assert_eq!(answered(&held, &id), json!(["ledger", "not yet decided"]));
}

#[test]
fn a_dialogs_answer_is_the_persons_unless_it_closed_by_itself() {
	let held = Held::new();
	// So that there is a project and a session to put them in.
	raise(&held, "Another?");
	let put = |id: &str, source: &str, settled: &str| {
		held.raw()
			.execute(
				"INSERT INTO items (project, id, ledger_session, kind, title,
				   status, options, resolution, source, session_id, created_at,
				   updated_at, settled_at)
				 SELECT project, ?1, ledger_session, 'decision', 'Which?',
				   'resolved', '[]', 'This one', ?2, 'chat', ?3, ?4, ?4
				 FROM items LIMIT 1",
				[id, source, "2026-12-26T10:00:00.000Z", settled],
			)
			.expect("it is put in");
	};
	let at = "2026-12-26T10:00:00.000Z";
	put("D-DIAL", "question", at);
	put("D-AWAY", "timeout", at);
	// Left unanswered in the dialog, and settled by an agent later.
	put("D-LATE", "question", "2026-12-26T11:00:00.000Z");
	assert_eq!(answered(&held, "D-DIAL"), json!(["dialog", "This one"]));
	assert_eq!(answered(&held, "D-AWAY"), json!(["nobody", "This one"]));
	assert_eq!(answered(&held, "D-LATE"), json!([null, null]));
	// Settled ones come by their time or by their name.
	assert_eq!(read(&held, &[]).expect("it reads").len(), 1);
	let since = ["--since", "2026-12-26T10:30:00.000Z"];
	assert_eq!(read(&held, &since).expect("it reads").len(), 2);
}

/// How much is open, by what it is. What another project has is not counted.
#[test]
fn what_is_open_is_counted_by_its_kind() {
	let held = Held::new();
	let done = raise(&held, "Done?");
	settle(&held, &done, "Yes");
	raise(&held, "First?");
	answer(
		&held,
		&raise(&held, "Answered, and not settled yet?"),
		"Yes",
	);
	let project = project();
	let elsewhere = ledger_pane::project::Project {
		root: "/work/another".into(),
		..project.clone()
	};
	for (project, tracker, id, status) in [
		(&project, "bd", "ps-1", "open"),
		(&project, "bd", "ps-2", "open"),
		(&project, "bd", "ps-3", "open"),
		(&project, "github", "o/r#1", "open"),
		(&project, "jira", "PROJ-4", "open"),
		(&elsewhere, "jira", "PROJ-5", "open"),
	] {
		let ticket = ledger_pane::store::NewTicket {
			tracker: tracker.into(),
			id: id.into(),
			title: "Something".into(),
			status: status.into(),
			is_open: true,
			url: None,
		};
		held.ledger()
			.track_ticket(project, None, &ticket)
			.expect("it is recorded");
	}
	held.raw()
		.execute("UPDATE items SET settled_at = 'x' WHERE id = 'ps-3'", [])
		.expect("it is closed");
	let output = Command::new(env!("CARGO_BIN_EXE_ledger-pane"))
		.args(["read", "--project", ROOT, "--database"])
		.arg(&held.path)
		.output()
		.expect("it runs");
	let found: Value =
		serde_json::from_slice(&output.stdout).expect("it is JSON");
	let open = json!({"decisions": 2, "beads": 2, "tickets": 2});
	assert_eq!(found["open"], open);
	// Which topic a chat is in, for who shows only the work at hand.
	held.raw()
		.execute_batch(
			"INSERT INTO topics (project, id, name, created_at, updated_at)
			   SELECT root, 'T-1', 'payments', first_seen, first_seen
			   FROM projects;
			 UPDATE sessions SET topic = 'T-1';
			 INSERT INTO session_links (claude_session, project,
			   ledger_session, linked_at)
			   SELECT 'chat', project, id, '2026-12-27' FROM sessions
			   WHERE project = '/work/project'
			   ORDER BY id LIMIT 1;",
		)
		.expect("it is written");
	let wanted = ledger_pane::read::Wanted {
		project: ROOT.to_owned(),
		..ledger_pane::read::Wanted::default()
	};
	let now =
		ledger_pane::read::decisions(&held.path, &wanted).expect("it reads");
	assert!(now["tickets"][0]["topic"] == "payments");
	assert!(now["tickets"][0]["raised_by_session"].is_string());
	let chats = now["chats"].as_array().expect("a list");
	let own = chats.iter().find(|it| it["id"] == "chat");
	let own = own.expect("the chat is there");
	assert_eq!(own["topic"], "payments");
	assert!(own["ledger_session"].is_string());
	let tickets = found["tickets"].as_array().expect("a list");
	let names: Vec<&str> = tickets
		.iter()
		.filter_map(|it| it["name"].as_str())
		.collect();
	for name in ["ps-1", "ps-2", "github o/r#1", "jira PROJ-4"] {
		assert!(names.contains(&name), "{names:?}");
	}
	assert_eq!(names.len(), 4);
	let bead = tickets.iter().find(|it| it["name"] == "ps-1");
	assert_eq!(bead.expect("it is there")["is_bead"], true);
}

#[test]
fn a_folder_is_found_by_a_path_from_here_too() {
	let held = Held::new();
	let folder = tempfile::tempdir().expect("a folder can be made");
	let root = folder.path().canonicalize().expect("it is there");
	let project =
		ledger_pane::project::project_of(root.to_str().expect("it is text"));
	let project = project.expect("it is a project");
	held.ledger()
		.open_decision(&project, None, "Here?", &[])
		.expect("it is raised");
	let output = Command::new(env!("CARGO_BIN_EXE_ledger-pane"))
		.args(["read", "--project", ".", "--database"])
		.arg(&held.path)
		.current_dir(&root)
		.output()
		.expect("it runs");
	assert!(String::from_utf8_lossy(&output.stdout).contains("Here?"));
}

#[test]
fn what_is_asked_wrongly_is_refused() {
	let held = Held::new();
	for wrong in [&["--idd", "x"][..], &["--id"], &["--project", ""]] {
		assert!(read(&held, wrong).is_err(), "{wrong:?}");
	}
}

/// A ticket that is named is given though it is closed, with when somebody last
/// told how it stands; and a name that two have is nobody's.
#[test]
fn a_named_ticket_is_given_though_it_is_closed() {
	let held = Held::new();
	raise(&held, "So that there is a session?");
	held.raw()
		.execute_batch(
			"INSERT INTO items (project, tracker, id, ledger_session, kind,
			   title, status, url, source, session_id, created_at, updated_at,
			   settled_at, reported_at, checked_at)
			 SELECT project, t.a, t.b, ledger_session, 'ticket', 'It', t.c, t.d,
			   'x', 'chat', '2026-12-01', '2026-12-02', t.e, t.f, t.g
			 FROM items JOIN (
			   SELECT 'jira' AS a, 'P-1' AS b, 'Done' AS c, NULL AS d,
			     '2026-12-05' AS e, NULL AS f, '2026-12-04' AS g
			   UNION ALL SELECT 'github', 'o/r#1', 'OPEN',
			     'https://github.com/o/r/issues/1', NULL, '2026-12-03',
			     '2026-12-06'
			   UNION ALL SELECT 'gitlab', 'o/r#1', 'opened', NULL, NULL,
			     '2026-12-07', NULL) AS t;",
		)
		.expect("it is written");
	let ask = |names: &[&str]| {
		let wanted = ledger_pane::read::Wanted {
			project: ROOT.to_owned(),
			tickets: names.iter().map(|&it| it.to_owned()).collect(),
			..ledger_pane::read::Wanted::default()
		};
		ledger_pane::read::decisions(&held.path, &wanted).expect("it reads")
			["named_tickets"]
			.as_array()
			.expect("a list")
			.clone()
	};
	let found = ask(&["P-1"]);
	assert_eq!(found[0]["name"], "jira P-1");
	assert_eq!(found[0]["asked"], "P-1");
	assert_eq!(found[0]["is_open"], false);
	assert_eq!(found[0]["seen_at"], "2026-12-05");
	let url = "https://github.com/o/r/issues/1";
	for name in ["github o/r#1", url] {
		let found = ask(&[name]);
		assert_eq!(found[0]["name"], "github o/r#1");
		assert_eq!(found[0]["is_open"], true);
		assert_eq!(found[0]["seen_at"], "2026-12-06");
	}
	assert_eq!(ask(&["gitlab o/r#1"])[0]["seen_at"], "2026-12-07");
	assert!(ask(&["o/r#1", "P-9"]).is_empty());
	assert!(read(&held, &["--ticket", "P-1"]).is_ok());
}

/// What waits for the agent is told by its topic's name; what is answered is
/// not told of any more.
#[test]
fn the_questions_that_wait_are_told() {
	let held = Held::new();
	let mut ledger = held.ledger();
	let mut ask = |topic, words| {
		ledger
			.put_question(&project(), topic, words, topic.is_some())
			.expect("it is written")
	};
	let ids = [ask(None, "Why?"), ask(Some("T-0001"), "Which?")];
	let topic = "INSERT INTO topics (project, id, name, created_at, updated_at)
		VALUES (?1, 'T-0001', 'Parser', '', '')";
	held.raw().execute(topic, [ROOT]).expect("it is written");
	let waiting = || {
		let wanted = Wanted {
			project: ROOT.to_owned(),
			..Wanted::default()
		};
		let found = decisions(&held.path, &wanted).expect("it reads");
		let mut found = found["questions"].as_array().expect("a list").clone();
		found.sort_by_key(|one| one["words"] == "Which?");
		found
	};
	let found = waiting();
	assert_eq!(found.len(), 2);
	assert_eq!(
		[&found[0]["topic"], &found[1]["topic"]],
		[&Value::Null, &json!("Parser")]
	);
	assert_eq!(found[1]["is_urgent"], true);
	held.ledger()
		.answer_question(ROOT, &ids[0], "one", ("So.", false))
		.expect("it is answered");
	assert_eq!(waiting().len(), 1);
}
