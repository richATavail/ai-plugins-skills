//! What an agent's call asks for, checked.
//!
//! A model writes these inputs. What cannot be taken is refused with what to
//! give instead, never put right silently: the answer would pass for having
//! done what was asked.

use serde_json::{Map, Value};
use url::Url;

use crate::{
	item::{BEADS, GONE, Item, ItemKind, Outcome, Settlement},
	text,
};

/// The arguments of one tool call.
pub type Arguments = Map<String, Value>;

/// Why a call was not carried out, as the agent reads it: a sentence that
/// says what to give instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal(pub String);

/// A refusal in the given words.
fn refuse<T>(words: impl Into<String>) -> Result<T, Refusal> {
	Err(Refusal(words.into()))
}

/// An argument that is there; one given as null counts as left out.
fn given<'a>(input: &'a Arguments, key: &str) -> Option<&'a Value> {
	input.get(key).filter(|value| !value.is_null())
}

/// An argument as trimmed text; `None` for a blank, or anything but text.
fn words(input: &Arguments, key: &str) -> Option<String> {
	given(input, key)
		.and_then(Value::as_str)
		.map(text::trim)
		.filter(|text| !text.is_empty())
		.map(str::to_owned)
}

/// Text that may be left out or empty, both of which are `None`; refused
/// when it is not text.
fn optional_text<'a>(
	input: &'a Arguments,
	key: &str,
) -> Result<Option<&'a str>, Refusal> {
	match given(input, key) {
		None => Ok(None),
		Some(Value::String(text)) => Ok(Some(text.as_str())),
		Some(_) => refuse(format!("{key} must be text.")),
	}
}

/// Where the call comes from, which every tool asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
	/// The folder the agent works in, not yet looked at.
	pub folder: String,
	/// The ledger session an earlier call of the chat returned.
	pub session: Option<String>,
}

impl Origin {
	/// Reads the two arguments all tools share.
	///
	/// # Errors
	/// A missing folder, and either given as something other than text.
	pub fn read(input: &Arguments) -> Result<Self, Refusal> {
		// Not trimmed: a folder's name may end in a space.
		let folder = optional_text(input, "folder")?
			.filter(|folder| !text::trim(folder).is_empty())
			.map(str::to_owned);
		let Some(folder) = folder else {
			return refuse(
				"folder is needed: the absolute path of the folder you are \
				 working in.",
			);
		};
		let session = optional_text(input, "session")?
			.map(text::trim)
			.filter(|text| !text.is_empty())
			.map(str::to_owned);
		Ok(Self { folder, session })
	}
}

/// One call of `record_decision`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecisionRequest {
	/// The person is about to be asked something.
	Open {
		/// The question, in a line.
		title: String,
		/// The choices offered, if any.
		options: Vec<String>,
	},
	/// The question or its choices changed. At least one is given.
	Edit {
		/// The decision.
		id: String,
		/// Its new wording; `None` leaves it.
		title: Option<String>,
		/// Its new choices, replacing the old whole; `None` leaves them.
		options: Option<Vec<String>>,
	},
	/// The person decided, or need not.
	Settle {
		/// The decision.
		id: String,
		/// How it ended.
		settlement: Settlement,
	},
}

/// The choices in a call: the texts of a list, whatever else it holds.
/// `None` when there is no list.
fn options(input: &Arguments) -> Option<Vec<String>> {
	given(input, "options")
		.and_then(Value::as_array)
		.map(|list| {
			list.iter()
				.filter_map(Value::as_str)
				.map(str::to_owned)
				.collect()
		})
}

impl DecisionRequest {
	/// Reads a call.
	///
	/// # Errors
	/// An action not offered, and one without what it needs.
	pub fn read(input: &Arguments) -> Result<Self, Refusal> {
		match input.get("action").and_then(Value::as_str) {
			Some("open") => match words(input, "title") {
				None => refuse("open needs a title."),
				Some(title) => Ok(Self::Open {
					title,
					options: options(input).unwrap_or_default(),
				}),
			},
			Some("edit") => {
				let Some(id) = words(input, "id") else {
					return refuse("edit needs the decision id.");
				};
				match (words(input, "title"), options(input)) {
					(None, None) => {
						refuse("edit needs a new title, new options, or both.")
					}
					(title, options) => Ok(Self::Edit { id, title, options }),
				}
			}
			Some("resolve") => {
				match (words(input, "id"), words(input, "resolution")) {
					(Some(id), words @ Some(_)) => Ok(Self::Settle {
						id,
						settlement: Settlement {
							outcome: Outcome::Resolved,
							words,
						},
					}),
					_ => refuse(
						"resolve needs the decision id and a resolution.",
					),
				}
			}
			Some("drop") => match words(input, "id") {
				None => refuse("drop needs the decision id."),
				Some(id) => Ok(Self::Settle {
					id,
					settlement: Settlement {
						outcome: Outcome::Dropped,
						words: words(input, "reason"),
					},
				}),
			},
			_ => refuse(
				"action must be one of open, edit, resolve, drop. To list \
				 items, call query_ledger.",
			),
		}
	}
}

/// One call of `record_ticket`: `None` for what was not given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketRequest {
	/// The tracker's name, in lowercase, since it is part of the ticket's
	/// identity.
	pub tracker: String,
	/// The ticket's ID there: one word that does not start with `-`, as it
	/// may become a command's argument.
	pub id: String,
	/// Its title, on one line.
	pub title: Option<String>,
	/// Where the tracker shows it: an `https` address, for the same use as
	/// the ID.
	pub url: Option<String>,
	/// The tracker's own word for where it stands, on one line.
	pub status: Option<String>,
	/// Whether it is still to be done.
	pub is_open: Option<bool>,
}

/// Whether text is an `https` address that leads to the host it reads as
/// leading to; see [`is_plain_web`].
pub(crate) fn is_plain_https(address: &str) -> bool {
	let scheme = address.split_once("://").map_or("", |(scheme, _)| scheme);
	scheme.eq_ignore_ascii_case("https") && is_plain_web(address)
}

/// Whether text is an `http` or `https` address that leads to the host it reads
/// as leading to. Nothing may stand before an `@` there, and a backslash is
/// refused because programs differ on whether it ends the host. The parser
/// alone is not enough: it finds a host in `https:///x.test`.
pub(crate) fn is_plain_web(address: &str) -> bool {
	let Some((scheme, rest)) = address.split_once("://") else {
		return false;
	};
	let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
	["http", "https"]
		.iter()
		.any(|it| scheme.eq_ignore_ascii_case(it))
		&& !authority.is_empty()
		&& !authority.contains('@')
		&& !address.contains('\\')
		&& !text::is_unfit(address)
		&& Url::parse(address).is_ok_and(|url| url.has_host())
}

/// Whether text names a tracker as the ledger records it.
pub(crate) fn is_tracker_name(name: &str) -> bool {
	let is_fit = |c: char| {
		c.is_ascii_lowercase() || c.is_ascii_digit() || "_-".contains(c)
	};
	!name.is_empty() && name.chars().all(is_fit)
}

impl TicketRequest {
	/// Reads a call.
	///
	/// # Errors
	/// A tracker, ID or link that may not be kept, and any value of the wrong
	/// type.
	pub fn read(input: &Arguments) -> Result<Self, Refusal> {
		let tracker =
			words(input, "tracker").unwrap_or_default().to_lowercase();
		if !is_tracker_name(&tracker) {
			return refuse(
				"tracker must be a name such as github or jira: letters, \
				 digits, - and _.",
			);
		}
		let Some(id) = words(input, "id") else {
			return refuse(
				"id is needed: the ID the ticket has in its tracker, as text.",
			);
		};
		if id.starts_with('-') || text::is_unfit(&id) {
			return refuse("id must not start with \"-\" or contain spaces.");
		}
		let line = |key: &str| -> Result<Option<String>, Refusal> {
			Ok(optional_text(input, key)?
				.map(text::one_line)
				.filter(|text| !text.is_empty()))
		};
		let title = line("title")?;
		let url = match given(input, "url").map(Value::as_str) {
			None => None,
			Some(Some(address)) => {
				let address = text::trim(address);
				if !address.is_empty() && !is_plain_https(address) {
					return refuse("url must be an https address.");
				}
				Some(address.to_owned()).filter(|text| !text.is_empty())
			}
			Some(None) => return refuse("url must be an https address."),
		};
		let status = line("status")?;
		let is_open = match given(input, "is_open") {
			None => None,
			Some(Value::Bool(is_open)) => Some(*is_open),
			Some(_) => return refuse("is_open must be true or false."),
		};
		Ok(Self {
			tracker,
			id,
			title,
			url,
			status,
			is_open,
		})
	}

	/// The same request with a bead's status and standing each filled in from
	/// the other. In `bd` the status says whether it is done, and a bead is
	/// shown by that word alone, so the two must not part.
	///
	/// # Errors
	/// A status and standing that contradict each other, and a bead said to be
	/// gone: that is the plugin's word for one that `bd` did
	/// not have when asked, after which it is asked about no more.
	pub fn completed(mut self) -> Result<Self, Refusal> {
		if self.tracker != BEADS {
			return Ok(self);
		}
		self.status = self.status.map(|status| status.to_lowercase());
		match (self.status.as_deref(), self.is_open) {
			(Some(GONE), _) => {
				return refuse(
					"A bead's status cannot be gone: give closed for one \
					 that is done or deleted.",
				);
			}
			(None, Some(is_open)) => {
				let word = if is_open { "open" } else { "closed" };
				self.status = Some(word.to_owned());
			}
			(Some(status), None) => self.is_open = Some(status != "closed"),
			(Some(status), Some(is_open))
				if is_open == (status == "closed") =>
			{
				return refuse(
					"status and is_open contradict each other: a bead is \
					 closed when it is done, and only then.",
				);
			}
			_ => {}
		}
		Ok(self)
	}

	/// The status a ticket new to the ledger is given: the word given, or for
	/// a bead without one the word `bd` gives a new one. Another tracker's
	/// word is not guessed at.
	#[must_use]
	pub fn first_status(&self) -> String {
		let usual = if self.tracker == BEADS { "open" } else { "" };
		self.status.clone().unwrap_or_else(|| usual.to_owned())
	}

	/// Whether an item is the ticket this names.
	#[must_use]
	pub fn names(&self, item: &Item) -> bool {
		item.id == self.id
			&& matches!(
				&item.kind,
				ItemKind::Ticket { tracker, .. } if *tracker == self.tracker
			)
	}

	/// Whether it says no more of the ticket than which one it is.
	#[must_use]
	pub const fn says_nothing(&self) -> bool {
		self.title.is_none()
			&& self.url.is_none()
			&& self.status.is_none()
			&& self.is_open.is_none()
	}
}

/// Which items a list is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
	/// Tickets of any tracker, beads among them.
	Ticket,
	/// The tickets of `bd` alone.
	Bead,
	/// Decisions.
	Decision,
	/// Everything.
	All,
}

/// Which standing a list is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
	/// What still waits on someone.
	Open,
	/// What is settled or done.
	Closed,
	/// Both.
	All,
}

/// How much of the project a list covers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
	/// The chat's own ledger session.
	Session,
	/// The topic that session is in.
	OwnTopic,
	/// A topic by its name or ID, not yet looked up.
	Topic(String),
	/// All of it.
	Project,
}

/// One call of `query_ledger`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryRequest {
	/// Items, a line each.
	List {
		/// Which kind.
		kind: Kind,
		/// Which standing.
		status: Standing,
		/// From how much of the project.
		scope: Scope,
		/// The most closed items to list; open ones are never left out.
		limit: usize,
	},
	/// All the ledger holds of one item, by its ID or as a list names it.
	One(String),
}

/// How many closed items a list holds unless told otherwise: enough to see
/// what was lately done.
pub(crate) const DEFAULT_LIMIT: usize = 50;

/// The choice an argument names among those offered, or `default` when it is
/// left out.
fn choice<T: Clone>(
	input: &Arguments,
	key: &str,
	offered: &[(&str, T)],
	default: T,
) -> Result<T, Refusal> {
	let Some(value) = given(input, key) else {
		return Ok(default);
	};
	offered
		.iter()
		.find(|(word, _)| value.as_str() == Some(*word))
		.map(|(_, choice)| choice.clone())
		.ok_or_else(|| {
			let words: Vec<&str> =
				offered.iter().map(|(word, _)| *word).collect();
			Refusal(format!("{key} must be one of {}.", words.join(", ")))
		})
}

/// The largest whole number that JSON's numbers hold exactly, past which a
/// limit means no more than "all".
const LARGEST_WHOLE: f64 = 9_007_199_254_740_992.0;

/// A limit as given: a whole number, 1 or more. JSON has one kind of number,
/// so `5.0` is one.
fn limit(value: &Value) -> Option<usize> {
	if let Some(whole) = value.as_u64() {
		return usize::try_from(whole).ok().filter(|&limit| limit > 0);
	}
	let number = value.as_f64()?;
	if number.fract() != 0.0 || number < 1.0 {
		return None;
	}
	if number >= LARGEST_WHOLE {
		return Some(usize::MAX);
	}
	// Whole and in range, so its text is the number's digits alone.
	format!("{number:.0}").parse().ok()
}

impl QueryRequest {
	/// Reads a call.
	///
	/// # Errors
	/// A value not offered, a topic beside a scope other than its own, and an
	/// ID beside anything else.
	pub fn read(input: &Arguments) -> Result<Self, Refusal> {
		if let Some(id) = given(input, "id") {
			let id = id.as_str().map(text::trim).unwrap_or_default();
			if id.is_empty() {
				return refuse("id must be a decision or ticket ID.");
			}
			let beside: Vec<&str> =
				["kind", "status", "scope", "topic", "limit"]
					.into_iter()
					.filter(|key| given(input, key).is_some())
					.collect();
			return if beside.is_empty() {
				Ok(Self::One(id.to_owned()))
			} else {
				refuse(format!("id goes without {}.", beside.join(", ")))
			};
		}
		let kind = choice(
			input,
			"kind",
			&[
				("ticket", Kind::Ticket),
				("bead", Kind::Bead),
				("decision", Kind::Decision),
				("all", Kind::All),
			],
			Kind::All,
		)?;
		let status = choice(
			input,
			"status",
			&[
				("open", Standing::Open),
				("closed", Standing::Closed),
				("all", Standing::All),
			],
			Standing::Open,
		)?;
		let has_topic = given(input, "topic").is_some();
		let scope = choice(
			input,
			"scope",
			&[
				("session", Scope::Session),
				("topic", Scope::OwnTopic),
				("project", Scope::Project),
			],
			if has_topic {
				Scope::OwnTopic
			} else {
				Scope::Project
			},
		)?;
		let limit = match given(input, "limit") {
			None => DEFAULT_LIMIT,
			Some(value) => limit(value).ok_or_else(|| {
				Refusal("limit must be a whole number, 1 or more.".to_owned())
			})?,
		};
		let scope = if has_topic {
			let Some(topic) = words(input, "topic") else {
				return refuse("topic must be a topic name or ID.");
			};
			if scope != Scope::OwnTopic {
				return refuse("topic goes only with scope \"topic\".");
			}
			Scope::Topic(topic)
		} else {
			scope
		};
		Ok(Self::List {
			kind,
			status,
			scope,
			limit,
		})
	}
}

// The shared cases, in `tests/contract.rs`, cover `DecisionRequest` and
// `TicketRequest`; only what the plugin has not is tested here.
#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;

	/// A call's arguments, from the JSON object a test is written with.
	fn arguments(value: Value) -> Arguments {
		serde_json::from_value(value).expect("the test gives an object")
	}

	/// Reads a query from the JSON a test is written with.
	fn query(value: Value) -> Result<QueryRequest, Refusal> {
		QueryRequest::read(&arguments(value))
	}

	/// The scope a query was read with; panics on a refusal or a lookup.
	fn scope_of(value: Value) -> Scope {
		match query(value) {
			Ok(QueryRequest::List { scope, .. }) => scope,
			other => panic!("not a list: {other:?}"),
		}
	}

	/// An agent asking for nothing in particular wants what is open in the
	/// project: a chat may have no ledger session to ask from.
	#[test]
	fn a_query_with_nothing_given_is_of_what_is_open_here() {
		let expected = QueryRequest::List {
			kind: Kind::All,
			status: Standing::Open,
			scope: Scope::Project,
			limit: 50,
		};
		assert_eq!(query(json!({})), Ok(expected.clone()));
		let blanks = json!({
			"kind": null, "status": null, "scope": null, "topic": null,
			"limit": null, "id": null,
		});
		assert_eq!(query(blanks), Ok(expected));
	}

	/// Naming a topic is asking for it, without also saying so.
	#[test]
	fn a_topic_named_is_the_scope() {
		let parser = Scope::Topic("Parser".to_owned());
		assert_eq!(scope_of(json!({"topic": " Parser "})), parser);
		assert_eq!(
			scope_of(json!({"topic": "Parser", "scope": "topic"})),
			parser
		);
		assert_eq!(scope_of(json!({"scope": "topic"})), Scope::OwnTopic);
		assert!(query(json!({"topic": "Parser", "scope": "project"})).is_err());
		assert!(query(json!({"topic": " "})).is_err());
		assert!(query(json!({"topic": 7})).is_err());
	}

	/// A limit taken for another number would leave items out unsaid.
	#[test]
	fn a_limit_is_a_whole_number_of_one_or_more() {
		for (given, read) in
			[(json!(1), 1), (json!(5.0), 5), (json!(1e300), usize::MAX)]
		{
			match query(json!({"limit": given})) {
				Ok(QueryRequest::List { limit, .. }) => assert_eq!(limit, read),
				other => panic!("not a list: {other:?}"),
			}
		}
		for given in [json!(0), json!(-1), json!(1.5), json!("5")] {
			assert!(query(json!({"limit": given})).is_err(), "{given}");
		}
	}

	/// Defaulted, a word not offered would be answered as if understood.
	#[test]
	fn a_value_not_offered_is_refused_with_those_that_are() {
		assert_eq!(
			query(json!({"kind": "issue"})),
			refuse("kind must be one of ticket, bead, decision, all.")
		);
		assert!(query(json!({"status": 1})).is_err());
		assert!(query(json!({"scope": "all"})).is_err());
	}

	/// What stands beside an ID would be passed over, and the answer be read
	/// as having gone by it.
	#[test]
	fn an_id_goes_alone_but_for_where_the_call_comes_from() {
		assert_eq!(
			query(json!({"id": " D-1 ", "folder": "/x", "session": "S"})),
			Ok(QueryRequest::One("D-1".to_owned()))
		);
		assert_eq!(
			query(json!({"id": "D-1", "kind": "all", "limit": 3})),
			refuse("id goes without kind, limit.")
		);
		assert!(query(json!({"id": ""})).is_err());
		assert!(query(json!({"id": 7})).is_err());
	}

	/// Every tool needs the folder, and an agent that leaves it out must be
	/// told what it is.
	#[test]
	fn a_call_says_where_it_comes_from() {
		let read = |value| Origin::read(&arguments(value));
		let expected = |session: Option<&str>| {
			Ok(Origin {
				folder: "/work".to_owned(),
				session: session.map(str::to_owned),
			})
		};
		assert_eq!(read(json!({"folder": "/work"})), expected(None));
		assert_eq!(
			read(json!({"folder": "/work", "session": ""})),
			expected(None)
		);
		assert_eq!(
			read(json!({"folder": "/work", "session": " S-1 "})),
			expected(Some("S-1"))
		);
		assert!(read(json!({})).is_err_and(|no| no.0.contains("absolute")));
		assert!(read(json!({"folder": 7})).is_err());
		assert!(read(json!({"folder": "/work", "session": 7})).is_err());
	}

	/// The pane shows a bead by its status alone, so a bead said to be done
	/// must not go on reading `open`. Another tracker's words are its own.
	#[test]
	fn a_beads_status_and_standing_are_kept_together() {
		let read = |tracker: &str, status: Value, is_open: Value| {
			let request = TicketRequest::read(&arguments(json!({
				"tracker": tracker, "id": "x-1", "status": status,
				"is_open": is_open,
			})))
			.expect("the request is sound")
			.completed();
			request.map(|request| (request.status, request.is_open))
		};
		let word = |word: &str| Some(word.to_owned());
		assert_eq!(
			read("bd", Value::Null, json!(false)),
			Ok((word("closed"), Some(false)))
		);
		assert_eq!(
			read("bd", json!("Blocked"), Value::Null),
			Ok((word("blocked"), Some(true)))
		);
		assert!(read("bd", json!("gone"), json!(false)).is_err());
		assert!(read("bd", json!("closed"), json!(true)).is_err());
		assert!(read("bd", json!("open"), json!(false)).is_err());
		assert!(read("bd", json!("closed"), json!(false)).is_ok());
		assert!(read("jira", json!("gone"), Value::Null).is_ok());
		assert_eq!(
			read("jira", Value::Null, json!(false)),
			Ok((None, Some(false)))
		);
	}
}
