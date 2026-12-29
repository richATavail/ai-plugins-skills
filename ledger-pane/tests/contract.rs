//! The ledger's rules as the shared cases give them, in
//! `contract/ledger-pane` at the top of the repository: what each action
//! writes, and what each tool takes. The Claude Code plugin's tests run the
//! same cases, which is what keeps the two programs alike.

mod common;

use std::{collections::HashMap, fs, path::PathBuf, thread};

use common::{Held, ROOT};
use ledger_pane::{
	input::{Arguments, DecisionRequest, TicketRequest},
	item::{By, ItemKind, Outcome, Question, Raiser, Said, Settlement},
	project::Project,
	store::{
		AnswerOutcome, EditOutcome, Ledger, NewTicket, Reply, SettleOutcome,
		Target, TicketChange, TicketOutcome,
	},
	tracker::{fill, read_settings},
};
use rusqlite::{Connection, types::ValueRef};
use serde_json::{Map, Value, json};

/// Every case of a folder, by its file's name.
fn cases(folder: &str) -> Vec<(String, Value)> {
	let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
		.join("../contract/ledger-pane")
		.join(folder);
	let mut found: Vec<(String, Value)> = fs::read_dir(&path)
		.expect("the shared cases are beside the crate")
		.map(|entry| entry.expect("the folder lists").path())
		.filter(|path| path.extension().is_some_and(|kind| kind == "json"))
		.map(|path| {
			let text = fs::read_to_string(&path).expect("the case reads");
			let name = path.file_stem().expect("it has a name");
			let case = serde_json::from_str(&text).expect("the case is JSON");
			(name.to_string_lossy().into_owned(), case)
		})
		.collect();
	assert!(!found.is_empty(), "no cases in {}", path.display());
	found.sort_by(|(a, _), (b, _)| a.cmp(b));
	found
}

/// A field that a case must have as text.
fn text<'a>(from: &'a Value, field: &str) -> &'a str {
	from[field]
		.as_str()
		.unwrap_or_else(|| panic!("no text {field} in {from}"))
}

/// A field that may be null or left out.
fn maybe(from: &Value, field: &str) -> Option<String> {
	from[field].as_str().map(str::to_owned)
}

/// The list in a field, empty when it is left out.
fn list<'a>(from: &'a Value, field: &str) -> &'a [Value] {
	from[field].as_array().map_or(&[], Vec::as_slice)
}

/// When everything a case starts with was written.
const EARLIER: &str = "2026-10-22T12:00:00.000Z";

/// Inserts a row given as JSON; a list is kept as its text.
fn insert(raw: &Connection, table: &str, row: &Map<String, Value>) {
	let columns: Vec<&str> = row.keys().map(String::as_str).collect();
	let marks = vec!["?"; columns.len()].join(", ");
	let values = row.values().map(|value| match value {
		Value::Null => None,
		Value::String(text) => Some(text.clone()),
		other => Some(other.to_string()),
	});
	raw.execute(
		&format!(
			"INSERT INTO {table} ({}) VALUES ({marks})",
			columns.join(", ")
		),
		rusqlite::params_from_iter(values),
	)
	.expect("the case's row can be written");
}

/// One JSON object with another's fields over it.
fn over(base: Value, given: &Value) -> Map<String, Value> {
	let mut all = base.as_object().expect("the base is an object").clone();
	all.extend(given.as_object().expect("a row is an object").clone());
	all
}

/// Takes a field standing for whether some time is set.
fn is_set(row: &mut Map<String, Value>, field: &str) -> bool {
	row.remove(field) == Some(Value::Bool(true))
}

/// Puts in what a case starts from, past the crate.
fn begin(raw: &Connection, start: &Value) {
	raw.execute(
		"INSERT INTO projects (root, first_seen) VALUES (?1, ?2)",
		(ROOT, EARLIER),
	)
	.expect("the project can be written");
	for given in list(start, "topics") {
		let row = json!({
			"project": ROOT, "created_at": EARLIER, "updated_at": EARLIER,
		});
		insert(raw, "topics", &over(row, given));
	}
	for session in list(start, "sessions") {
		let row = json!({
			"project": ROOT, "id": text(session, "id"), "name": "Oct 22",
			"topic": session["topic"],
			"name_source": "date", "created_at": EARLIER,
			"updated_at": EARLIER,
		});
		insert(raw, "sessions", row.as_object().expect("an object"));
		let row = json!({
			"claude_session": text(session, "raiser"), "project": ROOT,
			"ledger_session": text(session, "id"), "linked_at": EARLIER,
		});
		insert(raw, "session_links", row.as_object().expect("an object"));
	}
	for given in list(start, "items") {
		let mut row = over(
			json!({
				"project": ROOT, "source": "tool", "created_at": EARLIER,
				"updated_at": EARLIER,
			}),
			given,
		);
		if is_set(&mut row, "is_settled") {
			row.insert("settled_at".to_owned(), json!(EARLIER));
		}
		if given["kind"] == "ticket" {
			row.insert("reported_at".to_owned(), json!(EARLIER));
		}
		insert(raw, "items", &row);
	}
	for given in list(start, "events") {
		let mut row = over(json!({"project": ROOT, "at": EARLIER}), given);
		let delivered = i32::from(is_set(&mut row, "delivered"));
		row.insert("delivered".to_owned(), json!(delivered));
		insert(raw, "events", &row);
	}
}

/// Does one step as the chat `raiser` does, and returns what it gives, in the
/// words of the cases. `ids` holds the names steps gave to IDs.
fn act(
	ledger: &mut Ledger,
	step: &Value,
	raiser: &Raiser,
	ids: &mut HashMap<String, String>,
	before: &mut Vec<Question>,
) -> Value {
	let project = Project {
		root: ROOT.to_owned(),
		remote: None,
	};
	let named = step["id"].as_str().unwrap_or_default();
	let id = ids.get(named).cloned().unwrap_or_else(|| named.to_owned());
	let options = step["options"].as_array().map(|list| {
		list.iter()
			.map(|one| one.as_str().expect("an option is text").to_owned())
			.collect::<Vec<_>>()
	});
	let by = if step["person"] == true {
		By::Person
	} else {
		By::Agent(raiser)
	};
	let changed = |is_changed| json!({"kind": if is_changed { "changed" } else { "same" }});
	match text(step, "do") {
		"ask" => {
			let made = ledger
				.put_question(
					&project,
					step["topic"].as_str(),
					text(step, "words"),
					step["is_urgent"] == true,
				)
				.expect("it is written");
			ids.insert(text(step, "as").to_owned(), made);
			json!({"kind": "asked"})
		}
		"write" => {
			let is_there = ledger
				.write_on_question(ROOT, &id, text(step, "words"))
				.expect("it is written");
			json!({"kind": if is_there { "written" } else { "missing" }})
		}
		"hold" => changed(
			ledger
				.hold_question(ROOT, &id, text(step, "before"))
				.expect("it is written"),
		),
		"release" => {
			changed(ledger.release_question(ROOT, &id).expect("it is written"))
		}
		"change" => {
			let (before, words) = (text(step, "before"), text(step, "words"));
			let is_changed =
				ledger.change_question_words(ROOT, &id, before, words);
			changed(is_changed.expect("it is written"))
		}
		"respond" => {
			let words = (text(step, "words"), step["is_asking"] == true);
			let reply = ledger
				.answer_question(ROOT, &id, raiser.as_str(), words)
				.expect("it is written");
			match reply {
				Reply::Taken => json!({"kind": "taken"}),
				Reply::More(words) => json!({"kind": "more", "words": words}),
				Reply::Closed => json!({"kind": "closed"}),
				Reply::Missing => json!({"kind": "missing"}),
			}
		}
		"read_questions" => {
			*before = ledger.contents(ROOT).expect("it reads").questions;
			json!({"kind": "read"})
		}
		"tell" => {
			let wanted: Vec<&String> = list(step, "ids")
				.iter()
				.map(|one| &ids[one.as_str().expect("an ID is text")])
				.collect();
			let mut read = if step["is_read_before"] == true {
				before.clone()
			} else {
				ledger.contents(ROOT).expect("it reads").questions
			};
			read.retain(|one| wanted.contains(&&one.id));
			let told = ledger
				.tell_questions(ROOT, raiser.as_str(), &read)
				.expect("it is written");
			json!({"kind": "told", "count": told.len()})
		}
		"close" => {
			changed(ledger.close_question(ROOT, &id).expect("it is written"))
		}
		"urgent" => changed(
			ledger
				.mark_urgent(ROOT, &id, step["is_urgent"] == true)
				.expect("it is written"),
		),
		"bead" => changed(
			ledger
				.give_question_bead(ROOT, &id, text(step, "bead"))
				.expect("it is written"),
		),
		"see" => {
			// As many words as there are, where a case gives none.
			let all = ledger.contents(ROOT).expect("it reads").questions;
			let all = all.iter().find(|one| one.id == id);
			let all = all.map_or(0, |one| one.said.len());
			let read = step["read"].as_u64().map_or(all, |read| {
				usize::try_from(read).expect("it is small")
			});
			changed(
				ledger.see_question(ROOT, &id, read).expect("it is written"),
			)
		}
		"open" => {
			let recorded = ledger
				.open_decision(
					&project,
					Some(raiser),
					text(step, "title"),
					&options.expect("open gives options"),
				)
				.expect("it is written");
			assert_eq!(recorded.begun, None);
			ids.insert(text(step, "as").to_owned(), recorded.id);
			json!({"kind": "opened"})
		}
		"edit" => {
			let title = maybe(step, "title");
			let outcome = ledger
				.edit_decision(
					ROOT,
					&id,
					title.as_deref(),
					options.as_deref(),
					raiser,
				)
				.expect("it is written");
			let kind = match outcome {
				EditOutcome::Edited => "edited",
				EditOutcome::Unchanged => "unchanged",
				EditOutcome::Settled => "settled",
				EditOutcome::Missing => "missing",
				EditOutcome::Unfamiliar => "unfamiliar",
			};
			json!({"kind": kind})
		}
		"settle" => {
			let settlement = Settlement {
				outcome: match text(step, "status") {
					"resolved" => Outcome::Resolved,
					"dropped" => Outcome::Dropped,
					other => panic!("no outcome {other}"),
				},
				words: maybe(step, "resolution"),
			};
			let outcome = ledger
				.settle_decision(ROOT, &id, &settlement, by)
				.expect("it is written");
			match outcome {
				SettleOutcome::Settled => json!({"kind": "settled"}),
				SettleOutcome::Missing => json!({"kind": "missing"}),
				SettleOutcome::Unfamiliar => json!({"kind": "unfamiliar"}),
				SettleOutcome::Reworded => json!({"kind": "reworded"}),
				SettleOutcome::Already(standing) => json!({
					"kind": "already",
					"status": standing.outcome.as_str(),
					"resolution": standing.words,
				}),
			}
		}
		"track" => {
			let ticket = NewTicket {
				tracker: text(step, "tracker").to_owned(),
				id,
				title: text(step, "title").to_owned(),
				status: text(step, "status").to_owned(),
				is_open: step["is_open"] == true,
				url: maybe(step, "url"),
			};
			let outcome = ledger
				.track_ticket(&project, Some(raiser), &ticket)
				.expect("it is written");
			match outcome {
				TicketOutcome::Tracked { begun } => {
					assert_eq!(begun, None);
					json!({"kind": "tracked"})
				}
				TicketOutcome::Already => json!({"kind": "already"}),
			}
		}
		"update" => {
			let change = TicketChange {
				title: maybe(step, "title"),
				url: maybe(step, "url"),
				status: maybe(step, "status"),
				is_open: step["is_open"].as_bool(),
			};
			let tracker = text(step, "tracker");
			let is_there = ledger
				.update_ticket(ROOT, tracker, &id, &change, by)
				.expect("it is written");
			json!({"kind": if is_there { "updated" } else { "missing" }})
		}
		"answer" => {
			let words = text(step, "text").to_owned();
			let said = match text(step, "kind") {
				"option" => Said::Option(words),
				_ => Said::Reply(words),
			};
			let held = ledger.contents(ROOT).expect("it reads").items;
			let seen = held.iter().find(|item| item.id == id);
			let seen = seen.and_then(|item| match &item.kind {
				ItemKind::Decision { edited_at, .. } => edited_at.as_deref(),
				ItemKind::Ticket { .. } => None,
			});
			let seen = seen.filter(|_| step["is_read"] == true);
			let outcome = ledger
				.answer(ROOT, &id, &said, seen)
				.expect("it is written");
			let kind = match outcome {
				AnswerOutcome::Saved => "saved",
				AnswerOutcome::Held => "held",
				AnswerOutcome::NotOpen | AnswerOutcome::Reworded => "refused",
			};
			json!({"kind": kind})
		}
		"batch" => {
			ledger.begin_batch().expect("it is written");
			json!({"kind": "on"})
		}
		"leave" => {
			let count = ledger.leave_batch().expect("it is written");
			json!({"kind": "sent", "count": count})
		}
		"take_back" => {
			let ids: Vec<&str> = list(step, "ids")
				.iter()
				.map(|id| id.as_str().expect("an ID is text"))
				.collect();
			let count = ledger.take_back(ROOT, &ids).expect("it is written");
			json!({"kind": "taken", "count": count})
		}
		"reopen" => {
			let is_done =
				ledger.reopen_decision(ROOT, &id).expect("it is written");
			json!({"kind": if is_done { "reopened" } else { "missing" }})
		}
		"mark" => {
			let is_there = ledger
				.mark_ticket(
					ROOT,
					text(step, "tracker"),
					&id,
					step["is_open"] == true,
				)
				.expect("it is written");
			json!({"kind": if is_there { "updated" } else { "missing" }})
		}
		"untrack" => {
			let is_done = ledger
				.untrack(ROOT, text(step, "tracker"), &id)
				.expect("it is written");
			json!({"kind": if is_done { "untracked" } else { "missing" }})
		}
		"move" => {
			let to = &step["to"];
			let target = match to["session"].as_str() {
				Some(session) => Target::Session(session.to_owned()),
				None => Target::New {
					topic: maybe(to, "topic"),
					name: text(to, "name").to_owned(),
				},
			};
			let session = ledger
				.move_item(ROOT, text(step, "tracker"), &id, &target)
				.expect("it is written");
			if let (Some(session), Some(name)) = (&session, step["as"].as_str())
			{
				ids.insert(name.to_owned(), session.clone());
			}
			json!({"kind": if session.is_some() { "moved" } else { "missing" }})
		}
		"answers" => ledger
			.answers(ROOT, raiser)
			.expect("it reads")
			.into_iter()
			.map(|answer| {
				let kind = match answer.said {
					Said::Option(_) => "option",
					Said::Reply(_) => "reply",
				};
				let text = answer.said.text();
				json!({"id": answer.id, "kind": kind, "text": text})
			})
			.collect(),
		"take" => ledger
			.take_changes(ROOT, raiser, || true)
			.expect("it is written")
			.into_iter()
			.map(|change| {
				json!({
					"id": change.id, "action": change.action,
					"detail": change.detail,
				})
			})
			.collect(),
		other => panic!("no step does {other}"),
	}
}

/// The rows of a query, each as the case would write it.
fn rows(raw: &Connection, sql: &str) -> Vec<Value> {
	let mut statement = raw.prepare(sql).expect("the query is sound");
	let columns: Vec<String> =
		statement.column_names().map(str::to_owned).collect();
	let mut found = statement.query([]).expect("the ledger answers");
	let mut all = Vec::new();
	while let Some(row) = found.next().expect("the ledger answers") {
		let fields = columns.iter().enumerate().map(|(at, column)| {
			let value = match row.get_ref(at).expect("the column is there") {
				ValueRef::Null => Value::Null,
				ValueRef::Integer(whole)
					if column.starts_with("is_") || column == "delivered" =>
				{
					json!(whole == 1)
				}
				ValueRef::Integer(whole) => json!(whole),
				other => json!(other.as_str().expect("the ledger holds text")),
			};
			(column.clone(), value)
		});
		all.push(fields.collect::<Map<_, _>>().into());
	}
	all
}

/// Holds what the ledger has to what a case expects, in the fields it gives.
/// A step's name for an ID may stand at the start of any text.
fn compare(
	case: &str,
	found: &[Value],
	expected: &[Value],
	ids: &HashMap<String, String>,
) {
	assert_eq!(found.len(), expected.len(), "{case}: rows in {found:#?}");
	for (found, expected) in found.iter().zip(expected) {
		for (field, value) in expected.as_object().expect("a row") {
			let value = match value {
				// Compared as the text kept, since both programs tell by it
				// whether an edit changes anything.
				Value::Array(_) => json!(value.to_string()),
				Value::String(text) if text.starts_with('$') => {
					let name = text.split(' ').next().unwrap_or(text);
					let id = ids.get(name).map_or(name, String::as_str);
					json!(text.replacen(name, id, 1))
				}
				_ => value.clone(),
			};
			assert_eq!(found[field], value, "{case}: {field}");
		}
	}
}

/// Runs one case of what is written on a ledger of its own.
fn hold(name: &str, case: &Value) {
	let held = Held::new();
	let mut ledger = held.ledger();
	begin(&held.raw(), &case["start"]);
	let mut ids = HashMap::new();
	let mut before = Vec::new();
	for (at, step) in list(case, "steps").iter().enumerate() {
		let by = step["by"].as_str().unwrap_or("S-0001");
		let session = list(&case["start"], "sessions")
			.iter()
			.find(|session| session["id"] == by)
			.unwrap_or_else(|| panic!("{name}: no session {by}"));
		let raiser = Raiser::claude(text(session, "raiser"));
		let gives = act(&mut ledger, step, &raiser, &mut ids, &mut before);
		assert_eq!(gives, step["gives"], "{name}: step {}", at + 1);
	}
	let raw = held.raw();
	let items = rows(
		&raw,
		"SELECT *, settled_at IS NOT NULL AS is_settled,
		   reported_at IS NOT NULL AS is_reported,
		   COALESCE(reported_at <> '2026-10-22T12:00:00.000Z', 0)
		     AS is_reported_anew,
		   checked_at IS NOT NULL AS is_checked,
		   updated_at <> '2026-10-22T12:00:00.000Z' AS is_updated,
		   created_at <> '2026-10-22T12:00:00.000Z' AS is_created_anew
		 FROM items ORDER BY tracker, id",
	);
	compare(name, &items, list(&case["end"], "items"), &ids);
	let events = rows(&raw, "SELECT * FROM events ORDER BY seq");
	let expected = list(&case["end"], "events");
	compare(name, &events, expected, &ids);
	if case["end"]["held"].is_array() {
		let contents = ledger.contents(ROOT).expect("it reads");
		let mut answers =
			rows(&raw, "SELECT * FROM held_answers ORDER BY rowid");
		for answer in &mut answers {
			let item = contents
				.items
				.iter()
				.find(|item| answer["item_id"] == item.id.as_str());
			let stands = item.and_then(|item| match &item.kind {
				ItemKind::Decision { held, .. } => held.as_ref(),
				ItemKind::Ticket { .. } => None,
			});
			answer["stands"] = json!(stands.map(|held| held.stands));
		}
		compare(name, &answers, list(&case["end"], "held"), &ids);
		let standing = answers.iter().filter(|one| one["stands"] == true);
		assert_eq!(contents.batch.held as usize, standing.count(), "{name}");
		assert_eq!(contents.batch.is_on, case["end"]["is_on"], "{name}");
	}
	if case["end"]["questions"].is_array() {
		let mut read = ledger.contents(ROOT).expect("it reads").questions;
		// Two that are put down in one moment have no order of their own.
		let expected = list(&case["end"], "questions");
		let place = |one: &Question| {
			let is_it = |row: &Value| ids[text(row, "id")] == one.id;
			expected.iter().position(is_it)
		};
		read.sort_by_key(place);
		let found: Vec<Value> = read
			.iter()
			.map(|one| {
				let said = one.said.iter();
				json!({
					"id": one.id, "topic": one.topic,
					"is_urgent": one.is_urgent, "waits": one.waits,
					"is_new": one.is_new, "asks_again": one.asks_again(),
					"is_closed": one.closed_at.is_some(), "bead": one.bead,
					"told_to": one.told_to, "is_told": one.is_told,
					"is_held": one.is_held,
					"said": said
						.map(|it| {
							json!([it.who.as_str(), it.words, it.is_asking])
						})
						.collect::<Value>()
						.to_string(),
				})
			})
			.collect();
		compare(name, &found, expected, &ids);
	}
	if case["end"]["sessions"].is_array() {
		let sessions = rows(
			&raw,
			"SELECT *, topic_asked_at IS NOT NULL AS is_asked
			 FROM sessions ORDER BY rowid",
		);
		compare(name, &sessions, list(&case["end"], "sessions"), &ids);
	}
}

/// Each rule for what is written; the `why` of a case says what it holds the
/// ledger to. Each waits on the disk, so they run side by side.
#[test]
fn every_written_case_holds() {
	let cases = cases("written");
	thread::scope(|scope| {
		for (name, case) in &cases {
			scope.spawn(move || hold(name, case));
		}
	});
}

/// What a tool's input is read as, in the words of the cases; `None` when it
/// is refused.
fn read(tool: &str, input: &Arguments) -> Option<Value> {
	match tool {
		"record_ticket" => TicketRequest::read(input).ok().map(|read| {
			json!({
				"tracker": read.tracker, "id": read.id, "title": read.title,
				"url": read.url, "status": read.status,
				"is_open": read.is_open,
			})
		}),
		"record_decision" => {
			DecisionRequest::read(input).ok().map(|read| match read {
				DecisionRequest::Open { title, options } => json!({
					"action": "open", "title": title, "options": options,
				}),
				DecisionRequest::Edit { id, title, options } => json!({
					"action": "edit", "id": id, "title": title,
					"options": options,
				}),
				DecisionRequest::Settle { id, settlement } => {
					match settlement.outcome {
						Outcome::Resolved => json!({
							"action": "resolve", "id": id,
							"resolution": settlement.words,
						}),
						Outcome::Dropped => json!({
							"action": "drop", "id": id,
							"reason": settlement.words,
						}),
					}
				}
			})
		}
		other => panic!("nothing reads {other}"),
	}
}

/// What one program refuses the other must not write, and what both take
/// they must read alike.
#[test]
fn every_accepted_case_holds() {
	for (tool, cases) in cases("accepted") {
		for case in cases.as_array().expect("the cases are a list") {
			let input = case["input"].as_object().expect("an object");
			let expected =
				(case["refused"] != true).then(|| case["reads"].clone());
			assert_eq!(read(&tool, input), expected, "{tool}: {input:?}");
		}
	}
}

/// Which of the person's settings hold up. A repository or a ticket must not
/// get either program to run what the person did not mean.
#[test]
fn every_tracker_setting_holds_up_or_not() {
	let all: HashMap<_, _> = cases("trackers").into_iter().collect();
	for case in all["settings"].as_array().expect("a list") {
		let read = read_settings(&case["settings"].to_string());
		let kept: Map<String, Value> = read
			.unwrap_or_default()
			.into_iter()
			.filter_map(|(name, one)| Some((name, json!(one.ok()?.content))))
			.collect();
		assert_eq!(Value::Object(kept), case["kept"], "{case}");
	}
}

/// What a command is filled in with for a ticket.
#[test]
fn every_command_is_filled_in_or_refused() {
	let texts = |value: &Value| -> Vec<String> {
		let all = value.as_array().expect("a list").iter();
		all.map(|one| one.as_str().expect("text").to_owned())
			.collect()
	};
	let all: HashMap<_, _> = cases("trackers").into_iter().collect();
	for case in all["commands"].as_array().expect("a list") {
		let filled = fill(
			&texts(&case["run"]),
			text(case, "id"),
			case["url"].as_str(),
			&texts(&case["links"]),
		);
		let gives = (case["refused"] != true).then(|| texts(&case["gives"]));
		assert_eq!(filled.ok(), gives, "{case}");
	}
}
