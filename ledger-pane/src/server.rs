//! The ledger as MCP tools, over standard input and output.
//!
//! A thin layer: a call's arguments are read, the ledger is opened, the rules
//! in [`store`](crate::store) are applied, and [`reply`] words
//! the answer. Nothing is kept from one call to the next, so it matters
//! neither how many of these a client runs nor whether one stays up.
//!
//! What cannot be done is answered as a tool's error, which the agent reads,
//! and not as the protocol's, which a client may keep to itself. Each tool's
//! description says all there is to know, since a client need not show a
//! server's instructions. None holds a sample ID: models have copied one.

use std::{path::PathBuf, sync::Arc};

use rmcp::{
	ErrorData, RoleServer, ServerHandler, ServiceExt,
	model::{
		CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock,
		Implementation, ListToolsResult, PaginatedRequestParams,
		ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
	},
	service::RequestContext,
	transport::stdio,
};
use serde_json::{Value, json};

use crate::{
	input::{
		Arguments, DEFAULT_LIMIT, DecisionRequest, Origin, QueryRequest,
		Refusal, TicketRequest,
	},
	item::{By, Raiser, Waiting},
	project::{Project, project_of},
	reply::{self, Asker},
	store::{Ledger, LedgerError, NewTicket, TicketChange, TicketOutcome},
};

/// The three tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Which {
	/// Records, rewords and settles decisions.
	Decision,
	/// Records tickets and what becomes of them.
	Ticket,
	/// Reads both back.
	Query,
}

impl Which {
	/// Every tool, in the order they are listed.
	const ALL: [Self; 3] = [Self::Decision, Self::Ticket, Self::Query];

	/// The name an agent calls it by, as in the Claude Code plugin.
	const fn name(self) -> &'static str {
		match self {
			Self::Decision => "record_decision",
			Self::Ticket => "record_ticket",
			Self::Query => "query_ledger",
		}
	}

	/// What it is for and when to use it.
	const fn description(self) -> &'static str {
		match self {
			Self::Decision => {
				"Records a decision the person is asked to make, so they can \
				 see in their ledger what is waiting on them. Whenever you \
				 ask the person to choose between options, call this with \
				 action \"open\" before asking; \"edit\" it if the question \
				 or its options change; call it with \"resolve\" once they \
				 answer, or \"drop\" when the question no longer applies. \
				 They may also answer in the ledger: any ledger call that \
				 gives your session then returns the answer."
			}
			Self::Ticket => {
				"Records a ticket (issue, work item) of any tracker in the \
				 person's ledger, or updates one already there. Call it \
				 whenever you create, close or change a ticket, in whatever \
				 tracker. It changes nothing in the tracker itself."
			}
			Self::Query => {
				"Lists the decisions and tickets the person's ledger holds \
				 for this project, open ones unless asked otherwise, as IDs \
				 and titles; give an id alone to read all it holds of one. \
				 Use it when the person asks what is open, undecided or left \
				 to do, and when you pick up earlier work. It lists only \
				 what was recorded in the ledger."
			}
		}
	}

	/// What a client may tell the person of it: none of them reaches beyond
	/// the ledger or destroys anything there. Asking what it holds changes no
	/// item; that the asker was told of the person's changes is noted, which
	/// is nothing to ask the person's leave for.
	fn annotations(self) -> ToolAnnotations {
		ToolAnnotations::new()
			.read_only(self == Self::Query)
			.destructive(false)
			.open_world(false)
	}

	/// The arguments that only this tool takes, as JSON schemas, and which of
	/// them it cannot do without.
	fn arguments(self) -> (Value, &'static [&'static str]) {
		match self {
			Self::Decision => (
				json!({
					"action": {
						"type": "string",
						"enum": ["open", "edit", "resolve", "drop"],
					},
					"title": {
						"type": "string",
						"description": "open: the decision, in a short line; \
							edit: its new wording. Here and in the options a \
							file or a page may be a link, \
							[the design](docs/a.md:40): the person sees the \
							words, and a click opens it",
					},
					"options": {
						"type": "array",
						"items": {"type": "string"},
						"description": "open: the choices offered, if any; \
							edit: the new choices, which replace the old list \
							whole",
					},
					"id": {
						"type": "string",
						"description": "edit, resolve, drop: the decision ID \
							that open returned",
					},
					"resolution": {
						"type": "string",
						"description": "resolve: what the person decided",
					},
					"reason": {
						"type": "string",
						"description": "drop: why the decision no longer \
							applies",
					},
				}),
				&["action"],
			),
			Self::Ticket => (
				json!({
					"tracker": {
						"type": "string",
						"description": "the tracker the ticket is in, by \
							name: github, gitlab, jira, azure, …",
					},
					"id": {
						"type": "string",
						"description": "the ticket's ID in that tracker; for \
							GitHub and GitLab with its repository, as \
							owner/repo#number",
					},
					"title": {
						"type": "string",
						"description": "the ticket's title; needed the first \
							time it is recorded",
					},
					"url": {
						"type": "string",
						"description": "the https address the tracker shows \
							it at",
					},
					"status": {
						"type": "string",
						"description": "its status in the tracker's own word, \
							such as In Progress",
					},
					"is_open": {
						"type": "boolean",
						"description": "whether it is still to be done; false \
							once it is closed. A new ticket is open unless \
							this is false",
					},
				}),
				&["tracker", "id"],
			),
			Self::Query => (
				json!({
					"kind": {
						"type": "string",
						"enum": ["ticket", "bead", "decision", "all"],
						"description": "which items to list: tickets of any \
							tracker, beads (the tickets of bd) alone, or \
							decisions; all by default",
					},
					"status": {
						"type": "string",
						"enum": ["open", "closed", "all"],
						"description": "open (the default): what still waits \
							on someone; closed: decisions resolved or dropped \
							and tickets done; all: both",
					},
					"scope": {
						"type": "string",
						"enum": ["session", "topic", "project"],
						"description": "the whole project (the default), \
							this chat's ledger session, or the topic that \
							is in; the last two need session",
					},
					"topic": {
						"type": "string",
						"description": "a topic of this project, by its name \
							or ID, to list in place of the whole project",
					},
					"limit": {
						"type": "integer",
						"minimum": 1,
						"description": format!("how many closed items to \
							list, the last closed first; {DEFAULT_LIMIT} by \
							default. Open items are always all listed"),
					},
					"id": {
						"type": "string",
						"description": "a decision's or ticket's ID, as a \
							list gives it, to read all the ledger holds of \
							it; give none of the others with it but folder \
							and session",
					},
				}),
				&[],
			),
		}
	}

	/// The tool as a client lists it.
	fn tool(self) -> Tool {
		let (mut properties, needed) = self.arguments();
		properties["folder"] = json!({
			"type": "string",
			"description": "the absolute path of the folder you are working \
				in, by which the project is known",
		});
		properties["session"] = json!({
			"type": "string",
			"description": "the ledger session an earlier ledger call of this \
				chat returned. Give it whenever you have one: only then are \
				you told what the person answered or changed in the ledger. \
				Leave it out until one is returned; never make one up",
		});
		let required: Vec<&str> =
			needed.iter().copied().chain(["folder"]).collect();
		let mut schema = Arguments::new();
		schema.insert("type".to_owned(), json!("object"));
		schema.insert("properties".to_owned(), properties);
		schema.insert("required".to_owned(), json!(required));
		Tool::new(self.name(), self.description(), Arc::new(schema))
			.with_annotations(self.annotations())
	}
}

impl From<LedgerError> for Refusal {
	/// Tells the agent why the ledger could not be used, and what the person
	/// can do about it.
	fn from(error: LedgerError) -> Self {
		Self(error.to_string())
	}
}

/// Carries out a call of `record_decision`.
fn decide(
	ledger: &mut Ledger,
	project: &Project,
	asker: &Asker,
	arguments: &Arguments,
) -> Result<String, Refusal> {
	let raiser = asker.raiser.clone().unwrap_or_else(Raiser::unnamed);
	let root = &project.root;
	match DecisionRequest::read(arguments)? {
		DecisionRequest::Open { title, options } => ledger
			.open_decision(project, asker.raiser.as_ref(), &title, &options)
			.map(|recorded| reply::opened(&recorded))
			.map_err(Refusal::from),
		DecisionRequest::Edit { id, title, options } => {
			let outcome = ledger.edit_decision(
				root,
				&id,
				title.as_deref(),
				options.as_deref(),
				&raiser,
			)?;
			reply::edited(&id, outcome)
		}
		DecisionRequest::Settle { id, settlement } => {
			let outcome = ledger.settle_decision(
				root,
				&id,
				&settlement,
				By::Agent(&raiser),
			)?;
			reply::settled(&id, &settlement, &outcome)
		}
	}
}

/// Carries out a call of `record_ticket`: what is given changes a ticket the
/// project has, and one it has not is recorded.
fn ticket(
	ledger: &mut Ledger,
	project: &Project,
	asker: &Asker,
	arguments: &Arguments,
) -> Result<String, Refusal> {
	let request = TicketRequest::read(arguments)?.completed()?;
	let raiser = asker.raiser.clone().unwrap_or_else(Raiser::unnamed);
	let change = TicketChange {
		title: request.title.clone(),
		url: request.url.clone(),
		status: request.status.clone(),
		is_open: request.is_open,
	};
	let update = |ledger: &mut Ledger| {
		ledger.update_ticket(
			&project.root,
			&request.tracker,
			&request.id,
			&change,
			By::Agent(&raiser),
		)
	};
	if request.says_nothing() {
		let contents = ledger.contents(&project.root)?;
		let is_there = contents.items.iter().any(|item| request.names(item));
		return Err(if is_there {
			reply::nothing_to_update()
		} else {
			reply::untitled(&request)
		});
	}
	if update(ledger)? {
		return Ok(reply::updated(&request));
	}
	let Some(title) = request.title.clone() else {
		return Err(reply::untitled(&request));
	};
	let is_open = request.is_open.unwrap_or(true);
	let new = NewTicket {
		tracker: request.tracker.clone(),
		id: request.id.clone(),
		title,
		status: request.first_status(),
		is_open,
		url: request.url.clone(),
	};
	let outcome = ledger.track_ticket(project, asker.raiser.as_ref(), &new)?;
	match outcome {
		TicketOutcome::Tracked { begun } => {
			Ok(reply::tracked(&request, begun.as_deref()))
		}
		// Someone else recorded it since the update found nothing.
		TicketOutcome::Already if update(ledger)? => {
			Ok(reply::updated(&request))
		}
		TicketOutcome::Already => Err(reply::not_recorded(&request)),
	}
}

/// Carries out a call of `query_ledger`.
fn look(
	ledger: &mut Ledger,
	project: &Project,
	asker: &Asker,
	arguments: &Arguments,
) -> Result<String, Refusal> {
	let request = QueryRequest::read(arguments)?;
	let contents = ledger.contents(&project.root)?;
	reply::query(&request, &contents, asker)
}

/// Carries out one call, on a ledger opened for it. `is_awaited` says whether
/// the client still waits for the answer.
fn serve(
	which: Which,
	arguments: &Arguments,
	database: &std::path::Path,
	is_awaited: impl Fn() -> bool,
) -> Result<String, Refusal> {
	let origin = Origin::read(arguments)?;
	let project = project_of(&origin.folder)?;
	let mut ledger = Ledger::open(database)?;
	let mut asker = Asker::default();
	let mut done = None;
	if let Some(given) = &origin.session {
		let raiser = Raiser::chat(given);
		asker.session = ledger.session_of(&project.root, &raiser)?;
		if asker.session.is_none() {
			done = Some(Err(reply::no_session(given)));
		}
		asker.raiser = Some(raiser);
	}
	let done = done.unwrap_or_else(|| match which {
		Which::Decision => decide(&mut ledger, &project, &asker, arguments),
		Which::Ticket => ticket(&mut ledger, &project, &asker, arguments),
		Which::Query => look(&mut ledger, &project, &asker, arguments),
	});
	// Looked for after the call, which may have settled what was answered,
	// and also for a chat whose ledger session the person has cleared.
	let waiting = match &asker.raiser {
		None => Waiting::default(),
		Some(raiser) => ledger.waiting(&project.root, raiser, is_awaited),
	};
	match done {
		Ok(answer) => Ok(reply::with_waiting(answer, &waiting)),
		Err(Refusal(why)) => Err(Refusal(reply::with_waiting(why, &waiting))),
	}
}

/// The server, which knows only where the ledger is.
#[derive(Debug, Clone)]
struct LedgerServer {
	/// The ledger's file.
	database: PathBuf,
}

impl ServerHandler for LedgerServer {
	fn get_info(&self) -> ServerConfig {
		let tools = ServerCapabilities::builder().enable_tools().build();
		ServerConfig::new(tools).with_server_info(Implementation::new(
			env!("CARGO_PKG_NAME"),
			env!("CARGO_PKG_VERSION"),
		))
	}

	async fn list_tools(
		&self,
		_request: Option<PaginatedRequestParams>,
		_context: RequestContext<RoleServer>,
	) -> Result<ListToolsResult, ErrorData> {
		let tools = Which::ALL.into_iter().map(Which::tool).collect();
		Ok(ListToolsResult::with_all_items(tools))
	}

	async fn call_tool(
		&self,
		request: CallToolRequestParams,
		context: RequestContext<RoleServer>,
	) -> Result<CallToolResponse, ErrorData> {
		let Some(which) = Which::ALL
			.into_iter()
			.find(|one| one.name() == request.name)
		else {
			let why = format!("There is no tool {}.", request.name);
			return Err(ErrorData::invalid_params(why, None));
		};
		let arguments = request.arguments.unwrap_or_default();
		let database = self.database.clone();
		// It waits on the disk, on git, and at times on another program.
		let served = tokio::task::spawn_blocking(move || {
			// A call the client gives up on is not answered, and must not
			// use up what is told only once.
			serve(which, &arguments, &database, || !context.ct.is_cancelled())
		})
		.await
		.map_err(|error| ErrorData::internal_error(error.to_string(), None))?;
		Ok(match served {
			Ok(text) => CallToolResult::success(vec![ContentBlock::text(text)]),
			Err(Refusal(why)) => {
				CallToolResult::error(vec![ContentBlock::text(why)])
			}
		}
		.into())
	}
}

/// Serves the ledger at `database` over standard input and output, until the
/// input closes.
///
/// # Errors
/// When the client's first messages are not MCP, or the streams fail.
pub fn run(database: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
	let runtime = tokio::runtime::Builder::new_current_thread()
		.enable_all()
		.build()?;
	runtime.block_on(async {
		let server = LedgerServer { database };
		server.serve(stdio()).await?.waiting().await?;
		Ok(())
	})
}

// `tests/server.rs` drives the tools through the built program.
#[cfg(test)]
mod tests {
	use super::*;

	/// Models have given a sample ID back as if it were a real one, and the
	/// folder is what says which project a call is about.
	#[test]
	fn the_tools_give_no_sample_id_and_ask_for_the_folder() {
		let sample =
			regex::Regex::new(r"\b[DST]-\w{4}\b").expect("it is sound");
		for which in Which::ALL {
			let tool = which.tool();
			let text = serde_json::to_string(&tool).expect("it is JSON");
			assert!(!sample.is_match(&text), "{text}");
			let required = tool.input_schema["required"].to_string();
			assert!(required.contains("folder"), "{required}");
		}
	}
}
