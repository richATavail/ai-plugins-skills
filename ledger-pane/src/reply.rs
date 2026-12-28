//! What an agent is answered, in words.
//!
//! The texts are those the Claude Code plugin gives Claude, where the two say
//! the same thing. They hold titles that anyone may have written, so each is
//! shown on one line and without what a terminal acts on.

use serde::Deserialize;

use crate::{
	input::{Kind, QueryRequest, Refusal, Scope, Standing, TicketRequest},
	item::{
		Answer, Change, Contents, GONE, Item, ItemKind, Raiser, Settlement,
		Topic, Waiting, name,
	},
	store::{EditOutcome, Recorded, SettleOutcome},
	text::{clip, day_label, plain, plain_line},
};

/// An answer, or the refusal that stands in its place.
type Reply = Result<String, Refusal>;

/// Text as `"text"`, on one line.
fn quoted(text: &str) -> String {
	serde_json::Value::from(plain_line(text)).to_string()
}

/// Text of the person's or an agent's within an answer: its breaks kept, and
/// each line after the first set in, so that none passes for the answer's own.
fn set_in(text: &str) -> String {
	plain(text).replace('\n', "\n  ")
}

/// Text ending as a sentence does.
fn ended(text: String) -> String {
	if text.ends_with(['.', '!', '?']) {
		text
	} else {
		text + "."
	}
}

/// What a chat is told of the ledger session begun for it; empty when none
/// was.
fn begun(session: Option<&str>) -> String {
	session.map_or_else(String::new, |session| {
		format!(
			"\nThis chat's ledger session is {session}: give it as session \
			 in later ledger calls of this chat."
		)
	})
}

/// The answer to a decision recorded.
pub(crate) fn opened(recorded: &Recorded) -> String {
	format!(
		"Opened {}. Resolve it with this id once the person answers.{}",
		recorded.id,
		begun(recorded.begun.as_deref())
	)
}

/// The refusal of a decision the project does not have.
fn no_decision<T>(id: &str) -> Result<T, Refusal> {
	Err(Refusal(format!(
		"No decision {} in this project.",
		plain_line(id)
	)))
}

/// The refusal of a decision that a newer version keeps open in a way of its
/// own.
fn unfamiliar<T>(id: &str) -> Result<T, Refusal> {
	Err(Refusal(format!(
		"{id} has a status this version of ledger-pane does not know, so it \
		 was left as it is. The person can settle it in the pane."
	)))
}

/// The answer to an edit.
pub(crate) fn edited(id: &str, outcome: EditOutcome) -> Reply {
	match outcome {
		EditOutcome::Edited => Ok(format!("Edited {id}; it keeps its id.")),
		EditOutcome::Unchanged => {
			Err(Refusal(format!("That edit leaves {id} as it is.")))
		}
		EditOutcome::Settled => Err(Refusal(format!(
			"{id} is settled; only an open decision can be edited. Only the \
			 person can reopen it."
		))),
		EditOutcome::Unfamiliar => unfamiliar(id),
		EditOutcome::Missing => no_decision(id),
	}
}

/// A decision's outcome with its words, `resolved: SQLite`.
fn outcome(settlement: &Settlement) -> String {
	let word = settlement.outcome.as_str();
	settlement.words.as_ref().map_or_else(
		|| word.to_owned(),
		|words| format!("{word}: {}", set_in(words)),
	)
}

/// The first letter made a capital, for a word of the ledger's that begins a
/// sentence.
fn capital(text: &str) -> String {
	let mut characters = text.chars();
	characters.next().map_or_else(String::new, |first| {
		first.to_uppercase().chain(characters).collect()
	})
}

/// The answer to settling a decision `asked` for thus.
pub(crate) fn settled(
	id: &str,
	asked: &Settlement,
	result: &SettleOutcome,
) -> Reply {
	match result {
		SettleOutcome::Settled => {
			Ok(format!("{} {id}.", capital(asked.outcome.as_str())))
		}
		SettleOutcome::Already(standing) => Err(Refusal(format!(
			"{} Only the person can reopen it.",
			ended(format!("{id} is already {}", outcome(standing)))
		))),
		SettleOutcome::Reworded => {
			Err(Refusal(format!("{id} was reworded since it was read.")))
		}
		SettleOutcome::Unfamiliar => unfamiliar(id),
		SettleOutcome::Missing => no_decision(id),
	}
}

/// The answer to a ticket new to the ledger.
pub(crate) fn tracked(
	request: &TicketRequest,
	session: Option<&str>,
) -> String {
	let ticket = name(&request.tracker, &request.id);
	format!("Tracking {ticket}.{}", begun(session))
}

/// The answer to a ticket changed.
pub(crate) fn updated(request: &TicketRequest) -> String {
	format!("Updated {}.", name(&request.tracker, &request.id))
}

/// The refusal of a call that names a ticket the ledger has and says nothing
/// of it.
pub(crate) fn nothing_to_update() -> Refusal {
	Refusal(
		"Nothing to update: give a title, url, status or is_open.".to_owned(),
	)
}

/// The refusal of a ticket that was neither new nor there to change.
pub(crate) fn not_recorded(request: &TicketRequest) -> Refusal {
	Refusal(format!(
		"{} was not recorded: it changed in the ledger meanwhile, or is \
		 there as something this version does not know. Try once more, and \
		 tell the person if that fails.",
		name(&request.tracker, &request.id)
	))
}

/// The refusal of a ticket new to the ledger and given no title.
pub(crate) fn untitled(request: &TicketRequest) -> Refusal {
	Refusal(format!(
		"title is needed: {} is not tracked yet.",
		name(&request.tracker, &request.id)
	))
}

/// The refusal of a ledger session that no agent's chat of this project began:
/// it is Claude's, another project's, cleared, or made up.
pub(crate) fn no_session(given: &str) -> Refusal {
	Refusal(format!(
		"There is no ledger session {} for this chat in this project. Leave \
		 session out to begin one.",
		plain_line(given)
	))
}

/// Who is asking what the ledger holds.
#[derive(Debug, Clone, Default)]
pub(crate) struct Asker {
	/// The chat; `None` for one that gave no ledger session.
	pub raiser: Option<Raiser>,
	/// The ledger session its items go to.
	pub session: Option<String>,
}

/// How much of an answer given in the pane a list's line carries; asked for by
/// ID, a decision comes with all of it.
const ANSWER_WIDTH: usize = 80;

/// What an answer in the pane waits on: the agent asking, when it raised the
/// decision, or whichever did.
fn awaited(item: &Item, asker: &Asker) -> &'static str {
	match &asker.raiser {
		Some(raiser) if *raiser == item.raiser => "not yet settled",
		Some(_) => "awaiting the agent that raised it",
		// It may be the asker's own, which has not said who it is.
		None => "for the agent that raised it to settle",
	}
}

/// What every answer names an item by: its name, kind, status and title.
///
/// A bead's status is `bd`'s word. Any other ticket's word need not say
/// whether it is done, so that is said first and the word follows the title.
/// No tracker is asked, so either comes with the day it was reported.
fn heading(item: &Item) -> String {
	let title = plain_line(&item.title);
	let (kind, status, reported) = match &item.kind {
		ItemKind::Decision { settlement, .. } => (
			"decision",
			settlement
				.as_ref()
				.map_or("open", |settled| settled.outcome.as_str())
				.to_owned(),
			String::new(),
		),
		ItemKind::Ticket {
			status,
			reported_at,
			..
		} => {
			let day = day_label(reported_at);
			let status = plain_line(status);
			if item.is_bead() {
				("bead", status, format!(" (as of {day})"))
			} else {
				let standing = if item.is_outstanding() {
					"open"
				} else {
					"closed"
				};
				let reported = if status.is_empty() {
					String::new()
				} else {
					format!(" ({status}, as of {day})")
				};
				("ticket", standing.to_owned(), reported)
			}
		}
	};
	format!("{}  {kind}  {status}  {title}{reported}", item.name())
}

/// An item's line in a list. It names the item's ledger session when that is
/// not the asker's.
fn line(item: &Item, asker: &Asker) -> String {
	let answered = match &item.kind {
		ItemKind::Decision {
			answer: Some(answer),
			..
		} => format!(
			" (answered in the pane: {}; {})",
			clip(&plain_line(answer.said.text()), ANSWER_WIDTH),
			awaited(item, asker)
		),
		_ => String::new(),
	};
	let place = if asker.session.as_ref() == Some(&item.ledger_session) {
		String::new()
	} else {
		format!(" [{}]", item.ledger_session)
	};
	format!("{}{answered}{place}", heading(item))
}

/// What a list covers: the words for it, and the ledger sessions in it.
struct Coverage<'a> {
	/// As a heading begins: `This project`.
	label: String,
	/// The IDs of the ledger sessions; `None` for every one.
	sessions: Option<Vec<&'a str>>,
}

/// The topic that `given` names, by its ID or else its name in any case.
fn topic_named<'a>(given: &str, contents: &'a Contents) -> Option<&'a Topic> {
	let topics = &contents.topics;
	topics.iter().find(|topic| topic.id == given).or_else(|| {
		topics
			.iter()
			.find(|topic| topic.name.to_lowercase() == given.to_lowercase())
	})
}

/// Finds what a list covers.
fn coverage<'a>(
	scope: &Scope,
	contents: &'a Contents,
	asker: &'a Asker,
) -> Result<Coverage<'a>, Refusal> {
	let own = || {
		asker.session.as_deref().ok_or_else(|| {
			Refusal(
				"That scope needs session: the ledger session an earlier \
				 call of this chat returned. Leave scope out for the whole \
				 project."
					.to_owned(),
			)
		})
	};
	let of_topic = |topic: &Topic| Coverage {
		label: format!("Topic {}", quoted(&topic.name)),
		sessions: Some(
			contents
				.sessions
				.iter()
				.filter(|session| session.topic.as_ref() == Some(&topic.id))
				.map(|session| session.id.as_str())
				.collect(),
		),
	};
	match scope {
		Scope::Project => Ok(Coverage {
			label: "This project".to_owned(),
			sessions: None,
		}),
		Scope::Session => Ok(Coverage {
			label: "This session".to_owned(),
			sessions: Some(vec![own()?]),
		}),
		Scope::OwnTopic => {
			let own = own()?;
			let topic = contents
				.sessions
				.iter()
				.find(|session| session.id == own)
				.and_then(|session| session.topic.as_deref())
				.and_then(|id| topic_named(id, contents));
			Ok(topic.map_or_else(
				|| Coverage {
					label: "This session (in no topic)".to_owned(),
					sessions: Some(vec![own]),
				},
				of_topic,
			))
		}
		Scope::Topic(given) => {
			topic_named(given, contents).map(of_topic).ok_or_else(|| {
				let active: Vec<String> = contents
					.topics
					.iter()
					.filter(|topic| !topic.is_archived)
					.map(|topic| plain_line(&topic.name))
					.collect();
				let offer = if active.is_empty() {
					"It has no active topics.".to_owned()
				} else {
					format!("Its topics: {}.", active.join(", "))
				};
				Refusal(format!(
					"No topic {} in this project. {offer}",
					quoted(given)
				))
			})
		}
	}
}

/// The items of a list: what a query asked for beyond how much it covers.
struct Wanted {
	/// Which kind.
	kind: Kind,
	/// Which standing.
	status: Standing,
	/// The most closed items to give.
	limit: usize,
}

/// Whether an item is a decision, and not a ticket.
const fn is_decision(item: &Item) -> bool {
	matches!(item.kind, ItemKind::Decision { .. })
}

/// Decisions before tickets, each kind in the order given.
fn by_kind<'a>(items: &[&'a Item]) -> Vec<&'a Item> {
	let (decisions, tickets): (Vec<&Item>, Vec<&Item>) =
		items.iter().copied().partition(|item| is_decision(item));
	[decisions, tickets].concat()
}

/// A list: a heading that says what is covered and counts what was asked for,
/// then an item to a line. Open ones come first and are all given, newest
/// first; closed ones up to the limit, the last closed first. Decisions come
/// before tickets in each.
///
/// ```text
/// Topic "Parser": 1 open, 1 closed
/// D-7KQ2  decision  open  Which store?
/// ws-k2  bead  closed  Add the schema (as of Dec 21) [S-3PZ8]
/// ```
fn list(
	wanted: &Wanted,
	coverage: &Coverage<'_>,
	contents: &Contents,
	asker: &Asker,
) -> String {
	let items: Vec<&Item> = contents
		.items
		.iter()
		.filter(|item| {
			coverage.sessions.as_ref().is_none_or(|sessions| {
				sessions.contains(&item.ledger_session.as_str())
			}) && match wanted.kind {
				Kind::All => true,
				Kind::Decision => is_decision(item),
				Kind::Ticket => !is_decision(item),
				Kind::Bead => item.is_bead(),
			}
		})
		.collect();
	let (open, mut closed): (Vec<&Item>, Vec<&Item>) =
		items.into_iter().partition(|item| item.is_outstanding());
	let is_open_asked = wanted.status != Standing::Closed;
	let is_closed_asked = wanted.status != Standing::Open;
	closed.sort_by(|a, b| b.settled_at.cmp(&a.settled_at));
	// Cut before the kinds are parted, or many decisions would crowd out
	// every ticket.
	let shown = &closed[..closed.len().min(wanted.limit)];

	let only = match wanted.kind {
		Kind::All => "",
		Kind::Decision => " (decisions only)",
		Kind::Ticket => " (tickets only)",
		Kind::Bead => " (beads only)",
	};
	let mut counts = Vec::new();
	let mut listed: Vec<&Item> = Vec::new();
	if is_open_asked {
		counts.push(format!("{} open", open.len()));
		listed.extend(by_kind(&open));
	}
	if is_closed_asked {
		let cut = if shown.len() < closed.len() {
			format!(
				" (the last {} closed shown; limit sets how many)",
				shown.len()
			)
		} else {
			String::new()
		};
		counts.push(format!("{} closed{cut}", closed.len()));
		listed.extend(by_kind(shown));
	}
	let heading = format!("{}{only}: {}", coverage.label, counts.join(", "));
	if listed.is_empty() {
		// An agent would take it that nothing is left to do.
		return format!(
			"{heading}. The ledger lists only what was recorded \
			 in it."
		);
	}
	let lines = listed.into_iter().map(|item| line(item, asker));
	std::iter::once(heading)
		.chain(lines)
		.collect::<Vec<_>>()
		.join("\n")
}

/// Where an item was recorded and when: `S-3PZ8 "Oct 22", Oct 22`.
fn origin(item: &Item, contents: &Contents) -> String {
	let place = contents
		.sessions
		.iter()
		.find(|session| session.id == item.ledger_session)
		.map_or_else(
			|| item.ledger_session.clone(),
			|session| format!("{} {}", session.id, quoted(&session.name)),
		);
	format!("{place}, {}", day_label(&item.created_at))
}

/// Text under a line of its own, its breaks kept.
fn answer_line(answer: &Answer, awaited: &str) -> String {
	format!(
		"Answered in the pane, {}, {awaited}: {}",
		day_label(&answer.at),
		set_in(answer.said.text())
	)
}

/// All that the ledger holds of an item. `Err` holds the sentence that sends
/// the agent to `bd` for a bead, of which the ledger has only the title and
/// status.
fn whole(item: &Item, contents: &Contents, asker: &Asker) -> Reply {
	let mut lines = vec![heading(item)];
	match &item.kind {
		ItemKind::Decision {
			options,
			settlement,
			answer,
			// Not the agent's to know of until it is sent.
			held: _,
			edited_at,
			promoted_to,
		} => {
			if !options.is_empty() {
				lines.push("Options:".to_owned());
				lines.extend(
					options
						.iter()
						.map(|option| format!("- {}", plain_line(option))),
				);
			}
			if let Some(answer) = answer {
				lines.push(answer_line(answer, awaited(item, asker)));
			}
			if let Some(settlement) = settlement {
				lines.push(capital(&outcome(settlement)));
			}
			lines.push(format!("Raised in {}", origin(item, contents)));
			if let Some(at) = edited_at {
				lines.push(format!("Edited, {}", day_label(at)));
			}
			if let Some(bead) = promoted_to {
				lines.push(format!("Promoted to {bead}"));
			}
		}
		ItemKind::Ticket { status, url, .. } => {
			if item.is_bead() {
				if status != GONE {
					return Err(Refusal(format!(
						"{0} is a bead; run bd show {0}.",
						item.id
					)));
				}
				lines.push(format!(
					"bd did not have it when last asked. If it was restored \
					 since, bd show {} opens it.",
					item.id
				));
			}
			if let Some(url) = url {
				lines.push(format!("Link: {url}"));
			}
			lines.push(format!("Recorded in {}", origin(item, contents)));
		}
	}
	Ok(lines.join("\n"))
}

/// The answer to one item asked for by its ID, or as a list names it. Several
/// trackers may have the ID, and then each one's answer is given: taking one
/// would hide the rest.
fn one(id: &str, contents: &Contents, asker: &Asker) -> Reply {
	let found: Vec<Reply> = contents
		.items
		.iter()
		.filter(|item| item.id == id || item.name() == id)
		.map(|item| whole(item, contents, asker))
		.collect();
	if found.is_empty() {
		return Err(Refusal(format!(
			"No decision or ticket {} in this project.",
			plain_line(id)
		)));
	}
	let is_any_held = found.iter().any(Result::is_ok);
	let text = found
		.into_iter()
		.map(|one| one.unwrap_or_else(|pointer| pointer.0))
		.collect::<Vec<_>>()
		.join("\n\n");
	if is_any_held {
		Ok(text)
	} else {
		Err(Refusal(text))
	}
}

/// The answer to a query of what a project's ledger holds.
pub(crate) fn query(
	request: &QueryRequest,
	contents: &Contents,
	asker: &Asker,
) -> Reply {
	match request {
		QueryRequest::One(id) => one(id, contents, asker),
		QueryRequest::List {
			kind,
			status,
			scope,
			limit,
		} => {
			let coverage = coverage(scope, contents, asker)?;
			let wanted = Wanted {
				kind: *kind,
				status: *status,
				limit: *limit,
			};
			Ok(list(&wanted, &coverage, contents, asker))
		}
	}
}

/// What the plugin leaves an agent when the person clears items of its, as
/// the event's detail holds it.
#[derive(Deserialize)]
struct Cleared {
	/// What was cleared: `item`, `session`, `topic` or `project`.
	tier: String,
	/// The agent's items that went with it.
	items: Vec<ClearedItem>,
}

/// One item that a clear took.
#[derive(Deserialize)]
struct ClearedItem {
	/// Its tracker; empty for a decision.
	tracker: String,
	/// Its ID.
	id: String,
	/// Its title.
	title: String,
	/// What the person had said of it that the agent was not told.
	untold: Option<Untold>,
}

/// What the person had said of a decision before clearing it.
#[derive(Deserialize)]
struct Untold {
	/// The event's word for it: `resolved`, `dropped`, `answered` or
	/// `replied`.
	action: String,
	/// The words with it.
	detail: Option<String>,
}

/// How a clear names an item that went, with what the agent had not heard:
/// `D-7KQ2 (Which store?), which they had resolved: SQLite`.
fn cleared_item(item: &ClearedItem) -> String {
	let named = format!(
		"{} ({})",
		name(&item.tracker, &item.id),
		plain_line(&item.title)
	);
	item.untold.as_ref().map_or_else(
		|| named.clone(),
		|untold| {
			let verb = match untold.action.as_str() {
				"replied" => "answered",
				other => other,
			};
			let words =
				untold.detail.as_ref().map_or_else(String::new, |text| {
					format!(": {}", plain_line(text))
				});
			format!("{named}, which they had {verb}{words}")
		},
	)
}

/// What the person did, as a sentence goes on after "the person".
fn deed(change: &Change) -> String {
	let what = format!(
		"{} ({})",
		name(&change.tracker, &change.id),
		plain_line(&change.title)
	);
	let detail = change.detail.as_deref().map(plain_line).unwrap_or_default();
	match change.action.as_str() {
		// A ticket is not decided, as a decision is.
		"resolved" if !change.tracker.is_empty() => {
			format!("marked {what} as done")
		}
		"resolved" if !detail.is_empty() => {
			format!("resolved {what}: {detail}")
		}
		"promoted" => format!("promoted {what} to bead {detail}"),
		"untracked" => format!("stopped tracking {what}"),
		"moved" => format!("moved {what} to ledger session {detail}"),
		"cleared" => {
			let found: Option<Cleared> = change
				.detail
				.as_deref()
				.and_then(|detail| serde_json::from_str(detail).ok());
			let Some(cleared) = found else {
				return format!("cleared {what} from the ledger");
			};
			let items: Vec<String> =
				cleared.items.iter().map(cleared_item).collect();
			let items = items.join("; ");
			if cleared.tier == "item" {
				format!("cleared from the ledger {items}")
			} else {
				format!(
					"cleared the {} {} from the ledger, and with it {items}",
					plain_line(&cleared.tier),
					quoted(&change.title)
				)
			}
		}
		action => format!("{action} {what}"),
	}
}

/// An answer or refusal followed by what waits for the chat: the person's
/// answers to its decisions, and what else they did to its items.
pub(crate) fn with_waiting(reply: String, waiting: &Waiting) -> String {
	let mut told: Vec<String> = waiting
		.answers
		.iter()
		.map(|answer| {
			let said = format!(
				"Answered in the ledger: {} {}: {}",
				answer.id,
				quoted(&answer.title),
				set_in(answer.said.text())
			);
			format!("{} Resolve it if this settles it.", ended(said))
		})
		.collect();
	match waiting.changes.as_slice() {
		[] => {}
		[only] => told.push(ended(format!(
			"Since your last call, the person {}",
			deed(only)
		))),
		several => {
			told.push(
				"Since your last call, the person changed the ledger:"
					.to_owned(),
			);
			told.extend(
				several.iter().map(|change| format!("- {}", deed(change))),
			);
		}
	}
	if waiting.is_partial {
		told.push(
			"What else the person did in the ledger could not be read \
			 just now. Call query_ledger again to be told."
				.to_owned(),
		);
	}
	if told.is_empty() {
		reply
	} else {
		format!("{reply}\n\n{}", told.join("\n"))
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::item::{Batch, Outcome, Said, Session, WaitingAnswer};

	/// Noon on December 21, so that the day is the same in nearly every time
	/// zone.
	const AT: &str = "2026-12-21T12:00:00.000Z";

	/// An open decision of the chat of ledger session `S-0001`.
	fn decision(id: &str) -> Item {
		Item {
			id: id.to_owned(),
			ledger_session: "S-0001".to_owned(),
			title: format!("Title of {id}"),
			raiser: Raiser::chat("S-0001"),
			created_at: AT.to_owned(),
			settled_at: None,
			kind: ItemKind::Decision {
				held: None,
				options: Vec::new(),
				settlement: None,
				answer: None,
				edited_at: None,
				promoted_to: None,
			},
		}
	}

	/// The same decision, resolved at some time.
	fn done(id: &str, at: &str) -> Item {
		let mut item = decision(id);
		item.settled_at = Some(at.to_owned());
		if let ItemKind::Decision { settlement, .. } = &mut item.kind {
			*settlement = Some(resolved(Some("SQLite")));
		}
		item
	}

	/// A ticket in ledger session `S-0002`.
	fn ticket(tracker: &str, id: &str, status: &str) -> Item {
		Item {
			ledger_session: "S-0002".to_owned(),
			title: "Fix\nlogin".to_owned(),
			kind: ItemKind::Ticket {
				tracker: tracker.to_owned(),
				status: status.to_owned(),
				url: Some("https://x.test/1".to_owned()),
				reported_at: AT.to_owned(),
			},
			..decision(id)
		}
	}

	/// An outcome in the words given.
	fn resolved(words: Option<&str>) -> Settlement {
		Settlement {
			outcome: Outcome::Resolved,
			words: words.map(str::to_owned),
		}
	}

	/// A ledger of those items, the second session in the topic `Parser`.
	fn holding(items: Vec<Item>) -> Contents {
		let session = |id: &str, topic: Option<&str>| Session {
			id: id.to_owned(),
			name: "Dec 21".to_owned(),
			topic: topic.map(str::to_owned),
		};
		Contents {
			questions: Vec::new(),
			batch: Batch::default(),
			items,
			topics: vec![
				Topic {
					id: "T-0001".to_owned(),
					name: "Parser".to_owned(),
					is_archived: false,
				},
				Topic {
					id: "T-0002".to_owned(),
					name: "Old".to_owned(),
					is_archived: true,
				},
			],
			sessions: vec![
				session("S-0001", None),
				session("S-0002", Some("T-0001")),
			],
		}
	}

	/// The chat of ledger session `S-0001`.
	fn asker() -> Asker {
		Asker {
			raiser: Some(Raiser::chat("S-0001")),
			session: Some("S-0001".to_owned()),
		}
	}

	/// A list of everything in some scope, as the first chat is answered.
	fn all(contents: &Contents, scope: Scope, limit: usize) -> Reply {
		let request = QueryRequest::List {
			kind: Kind::All,
			status: Standing::All,
			scope,
			limit,
		};
		query(&request, contents, &asker())
	}

	/// Words refused with.
	fn no<T>(words: &str) -> Result<T, Refusal> {
		Err(Refusal(words.to_owned()))
	}

	/// A chat must learn its ledger session once, or each call would begin
	/// another; told of it again, a model may think it changed.
	#[test]
	fn a_first_recording_says_which_ledger_session_it_began() {
		let recorded = |begun: Option<&str>| Recorded {
			id: "D-1".to_owned(),
			begun: begun.map(str::to_owned),
		};
		let later =
			"Opened D-1. Resolve it with this id once the person answers.";
		assert_eq!(opened(&recorded(None)), later);
		assert_eq!(
			opened(&recorded(Some("S-1"))),
			format!(
				"{later}\nThis chat's ledger session is S-1: give it as \
				 session in later ledger calls of this chat."
			)
		);
	}

	/// Refused without what stands, an agent would go on with its own answer.
	#[test]
	fn a_decision_settled_before_is_refused_with_its_outcome() {
		let mine = resolved(Some("JSON"));
		let said =
			|standing| settled("D-1", &mine, &SettleOutcome::Already(standing));
		let how = "Only the person can reopen it.";
		assert_eq!(
			said(resolved(Some("SQLite"))),
			no(&format!("D-1 is already resolved: SQLite. {how}"))
		);
		assert_eq!(
			said(resolved(Some("Yes!"))),
			no(&format!("D-1 is already resolved: Yes! {how}"))
		);
		assert_eq!(
			said(Settlement {
				outcome: Outcome::Dropped,
				words: None
			}),
			no(&format!("D-1 is already dropped. {how}"))
		);
		assert_eq!(
			settled("D-1", &mine, &SettleOutcome::Settled),
			Ok("Resolved D-1.".to_owned())
		);
		assert_eq!(
			settled("D-1", &mine, &SettleOutcome::Missing),
			no("No decision D-1 in this project.")
		);
	}

	/// Each way an edit fails says why, so that an agent neither believes it
	/// made nor tries again what cannot succeed.
	#[test]
	fn an_edit_that_cannot_be_made_says_why() {
		assert!(edited("D-1", EditOutcome::Edited).is_ok());
		for (outcome, why) in [
			(EditOutcome::Unchanged, "as it is"),
			(EditOutcome::Settled, "Only the person can reopen it"),
			(EditOutcome::Missing, "No decision D-1"),
		] {
			let refused = edited("D-1", outcome).expect_err("it failed");
			assert!(refused.0.contains(why), "{}", refused.0);
		}
	}

	/// One line for each item, in the order a person picking up work wants,
	/// whatever a title holds.
	#[test]
	fn a_list_gives_open_items_first_and_decisions_before_tickets() {
		let contents = holding(vec![
			ticket("jira", "PROJ-1", "In Progress"),
			done("D-3", "2026-12-20"),
			decision("D-1"),
			done("D-2", "2026-12-21"),
			ticket("bd", "ws-1", "blocked"),
		]);
		assert_eq!(
			all(&contents, Scope::Project, 50),
			Ok([
				"This project: 3 open, 2 closed",
				"D-1  decision  open  Title of D-1",
				"jira PROJ-1  ticket  open  Fix login (In Progress, as of Dec \
				 21) [S-0002]",
				"ws-1  bead  blocked  Fix login (as of Dec 21) [S-0002]",
				"D-2  decision  resolved  Title of D-2",
				"D-3  decision  resolved  Title of D-3",
			]
			.join("\n"))
		);
	}

	/// A cut list that did not say so would pass for the whole.
	#[test]
	fn a_list_cut_short_says_so() {
		let contents =
			holding(vec![done("D-1", "2026-12-20"), done("D-2", "2026-12-21")]);
		let said = all(&contents, Scope::Project, 1).expect("it lists");
		assert!(said.starts_with(
			"This project: 0 open, 2 closed (the last 1 closed shown; limit \
			 sets how many)\nD-2"
		));
		assert!(!said.contains("D-1"));
	}

	/// An empty answer reads as nothing being left to do, which the ledger
	/// cannot know.
	#[test]
	fn an_empty_list_says_what_it_goes_by() {
		let request = QueryRequest::List {
			kind: Kind::Bead,
			status: Standing::Open,
			scope: Scope::Project,
			limit: 50,
		};
		let contents = holding(vec![decision("D-1")]);
		assert_eq!(
			query(&request, &contents, &asker()),
			Ok("This project (beads only): 0 open. The ledger lists only \
			    what was recorded in it."
				.to_owned())
		);
	}

	/// Each scope is a part of the project; one that cannot be found is
	/// refused, since an empty list would read as nothing being open.
	#[test]
	fn a_scope_covers_its_own_ledger_sessions() {
		let contents =
			holding(vec![decision("D-1"), ticket("jira", "PROJ-1", "")]);
		let first = |scope| {
			all(&contents, scope, 50)
				.map(|said| said.lines().map(str::to_owned).collect::<Vec<_>>())
		};
		let session = first(Scope::Session).expect("it lists");
		assert_eq!(session[0], "This session: 1 open, 0 closed");
		assert!(session[1].starts_with("D-1"));
		let own = first(Scope::OwnTopic).expect("it lists");
		assert!(own[0].starts_with("This session (in no topic): 1 open"));
		for given in ["T-0001", "parser"] {
			let topic = first(Scope::Topic(given.to_owned()));
			let topic = topic.expect("it lists");
			assert_eq!(topic[0], "Topic \"Parser\": 1 open, 0 closed");
			assert_eq!(
				topic[1],
				"jira PROJ-1  ticket  open  Fix login \
				 [S-0002]"
			);
		}
		assert_eq!(
			first(Scope::Topic("Lexer".to_owned())),
			no("No topic \"Lexer\" in this project. Its topics: Parser.")
		);
	}

	/// Without a ledger session there is no "this session" to answer for.
	#[test]
	fn a_scope_of_the_chats_own_needs_its_ledger_session() {
		for scope in [Scope::Session, Scope::OwnTopic] {
			let request = QueryRequest::List {
				kind: Kind::All,
				status: Standing::Open,
				scope,
				limit: 50,
			};
			let refused =
				query(&request, &holding(Vec::new()), &Asker::default())
					.expect_err("it has no session");
			assert!(refused.0.contains("needs session"), "{}", refused.0);
		}
	}

	/// Only the agent that raised a decision may take the answer for its own
	/// to settle.
	#[test]
	fn an_answer_says_whom_it_awaits() {
		let mut item = decision("D-1");
		if let ItemKind::Decision {
			answer, options, ..
		} = &mut item.kind
		{
			options.push("SQLite".to_owned());
			*answer = Some(Answer {
				said: Said::Reply(format!("no:\n{}", "x".repeat(200))),
				at: AT.to_owned(),
			});
		}
		let contents = holding(vec![item]);
		let mine = all(&contents, Scope::Project, 50).expect("it lists");
		assert!(mine.contains("(answered in the pane: no: xxx"));
		assert!(mine.ends_with("x…; not yet settled)"));
		let request = QueryRequest::One("D-1".to_owned());
		let whole = query(&request, &contents, &asker()).expect("it is held");
		assert!(whole.contains("\n- SQLite\n"));
		assert!(whole.contains(&format!(
			"Answered in the pane, Dec 21, not yet settled: no:\n  {}\n",
			"x".repeat(200)
		)));
		let theirs = query(&request, &contents, &Asker::default());
		assert!(
			theirs
				.expect("it is held")
				.contains("for the agent that raised it to settle")
		);
	}

	/// The list leaves out what this must give.
	#[test]
	fn an_item_asked_for_by_id_comes_whole() {
		let mut item = done("D-1", AT);
		if let ItemKind::Decision {
			edited_at,
			promoted_to,
			..
		} = &mut item.kind
		{
			*edited_at = Some(AT.to_owned());
			*promoted_to = Some("ws-9".to_owned());
		}
		let contents = holding(vec![
			item,
			ticket("jira", "X-1", "Done"),
			ticket("bd", "X-1", "open"),
			ticket("bd", "X-2", "open"),
			ticket("bd", "X-3", GONE),
		]);
		let ask = |id: &str| {
			query(&QueryRequest::One(id.to_owned()), &contents, &asker())
		};
		assert_eq!(
			ask("D-1"),
			Ok("D-1  decision  resolved  Title of D-1\nResolved: SQLite\n\
			    Raised in S-0001 \"Dec 21\", Dec 21\nEdited, Dec 21\n\
			    Promoted to ws-9"
				.to_owned())
		);
		let jira = "jira X-1  ticket  open  Fix login (Done, as of Dec 21)\n\
			Link: https://x.test/1\nRecorded in S-0002 \"Dec 21\", Dec 21";
		assert_eq!(ask("jira X-1"), Ok(jira.to_owned()));
		assert_eq!(
			ask("X-1"),
			Ok(format!("{jira}\n\nX-1 is a bead; run bd show X-1."))
		);
		assert_eq!(ask("X-2"), no("X-2 is a bead; run bd show X-2."));
		assert!(ask("X-3").is_ok_and(|said| said.contains("last asked")));
		assert_eq!(
			ask("D-9"),
			no("No decision or ticket D-9 in this project.")
		);
	}

	/// A change of the person's to an item of the chat's.
	fn change(tracker: &str, action: &str, detail: Option<&str>) -> Change {
		Change {
			tracker: tracker.to_owned(),
			id: "X-1".to_owned(),
			title: "Which\nstore?".to_owned(),
			action: action.to_owned(),
			detail: detail.map(str::to_owned),
		}
	}

	/// What follows a reply when these changes wait.
	fn told(changes: Vec<Change>) -> String {
		let waiting = Waiting {
			changes,
			..Waiting::default()
		};
		with_waiting("Done.".to_owned(), &waiting)
			.strip_prefix("Done.\n\n")
			.expect("something was told")
			.to_owned()
	}

	/// The agent acts on this, so it must be whole and say what is asked of
	/// it; and a call with nothing waiting is answered with nothing more.
	#[test]
	fn an_answer_follows_whatever_was_asked() {
		let answer = |said| Waiting {
			answers: vec![WaitingAnswer {
				id: "D-1".to_owned(),
				title: "Which \"store\"?".to_owned(),
				said,
			}],
			..Waiting::default()
		};
		let reply = || "Done.".to_owned();
		assert_eq!(with_waiting(reply(), &Waiting::default()), "Done.");
		let option = answer(Said::Option("SQLite".to_owned()));
		assert_eq!(
			with_waiting(reply(), &option),
			"Done.\n\nAnswered in the ledger: D-1 \"Which \\\"store\\\"?\": \
			 SQLite. Resolve it if this settles it."
		);
		let reply_given = answer(Said::Reply("Why?\nSay more".to_owned()));
		assert!(
			with_waiting(reply(), &reply_given)
				.contains(": Why?\n  Say more. Resolve it")
		);
	}

	/// Each thing the person can do to an agent's item reads as what it was.
	#[test]
	fn a_change_is_told_in_words() {
		for (made, words) in [
			(
				change("", "resolved", Some("Yes")),
				"resolved X-1 (Which store?): Yes.",
			),
			(change("", "resolved", None), "resolved X-1 (Which store?)."),
			(
				change("jira", "resolved", None),
				"marked jira X-1 (Which store?) as done.",
			),
			(change("", "dropped", None), "dropped X-1 (Which store?)."),
			(change("", "reopened", None), "reopened X-1 (Which store?)."),
			(
				change("jira", "untracked", None),
				"stopped tracking jira X-1 (Which store?).",
			),
			(
				change("", "promoted", Some("ws-1")),
				"promoted X-1 (Which store?) to bead ws-1.",
			),
			(
				change("", "unheard-of", None),
				"unheard-of X-1 (Which store?).",
			),
		] {
			let expected = format!("Since your last call, the person {words}");
			assert_eq!(told(vec![made]), expected);
		}
		assert_eq!(
			told(vec![
				change("", "dropped", None),
				change("", "reopened", None),
			]),
			"Since your last call, the person changed the ledger:\n\
			 - dropped X-1 (Which store?)\n- reopened X-1 (Which store?)"
		);
	}

	/// The items are gone from the ledger, so this is the agent's last word
	/// of them, with any outcome it had not heard.
	#[test]
	fn a_clear_names_what_went_and_what_was_untold() {
		let session = r#"{"tier": "session", "items": [
			{"tracker": "", "id": "D-1", "title": "Which?",
			 "untold": {"action": "replied", "detail": "neither"}},
			{"tracker": "", "id": "D-2", "title": "Drop?",
			 "untold": {"action": "dropped", "detail": null}},
			{"tracker": "jira", "id": "P-1", "title": "Fix", "untold": null}]}"#;
		assert_eq!(
			told(vec![change("", "cleared", Some(session))]),
			"Since your last call, the person cleared the session \"Which \
			 store?\" from the ledger, and with it D-1 (Which?), which they \
			 had answered: neither; D-2 (Drop?), which they had dropped; \
			 jira P-1 (Fix)."
		);
		let item = r#"{"tier": "item", "items": [
			{"tracker": "", "id": "X-1", "title": "Which?",
			 "untold": {"action": "resolved", "detail": "SQLite"}}]}"#;
		assert_eq!(
			told(vec![change("", "cleared", Some(item))]),
			"Since your last call, the person cleared from the ledger X-1 \
			 (Which?), which they had resolved: SQLite."
		);
		assert_eq!(
			told(vec![change("", "cleared", Some("other"))]),
			"Since your last call, the person cleared X-1 (Which store?) \
			 from the ledger."
		);
	}
}
