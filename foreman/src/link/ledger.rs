//! Decisions, from the ledger.

use std::path::{Path, PathBuf};

use jiff::Timestamp;
use ledger_pane::{
	read::{Wanted, decisions_as_it_is, project_named},
	store::Ledger,
	telling,
};
use serde::{Deserialize, Deserializer, de::Error as _};
use serde_json::json;

use super::{FORMAT, Link, Own, ask, read_or_ask};
use crate::text::Moment;

/// Reads a time as the ledger writes it, `2026-12-22T15:00:00.000Z`.
fn moment<'de, D: Deserializer<'de>>(from: D) -> Result<Moment, D::Error> {
	let text = String::deserialize(from)?;
	let at: Timestamp = text.parse().map_err(D::Error::custom)?;
	Ok(Moment(at.as_millisecond()))
}

/// The same where an older ledger does not tell it.
fn moment_if_told<'de, D: Deserializer<'de>>(
	from: D,
) -> Result<Option<Moment>, D::Error> {
	let text = Option::<String>::deserialize(from)?;
	let at = text.map(|it| it.parse::<Timestamp>()).transpose();
	let at = at.map_err(D::Error::custom)?;
	Ok(at.map(|at| Moment(at.as_millisecond())))
}

/// Who gave an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
	/// The person, in the ledger's pane or view.
	Ledger,
	/// The person, in the question dialog of their chat.
	Dialog,
	/// Nobody: the dialog closed by itself while they were away.
	Nobody,
}

/// An answer to a decision.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Answer {
	/// The words that were chosen or written.
	pub words: String,
	/// When.
	#[serde(deserialize_with = "moment")]
	pub at: Moment,
	/// By whom.
	pub by: By,
}

/// How a decision was settled.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Settled {
	/// `resolved` or `dropped`.
	pub outcome: String,
	/// The words it was settled with.
	pub words: Option<String>,
	/// When.
	#[serde(deserialize_with = "moment")]
	pub at: Moment,
}

/// A decision that was put to the person.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Decision {
	/// Its ID, `D-7KQ2`.
	pub id: String,
	/// The question.
	pub title: String,
	/// The choices that were offered.
	#[serde(default)]
	pub options: Vec<String>,
	/// When it was raised.
	#[serde(deserialize_with = "moment")]
	pub raised_at: Moment,
	/// The Claude session that raised it.
	pub raised_by_session: String,
	/// The topic of that session in the ledger, where it has one.
	#[serde(default)]
	pub topic: Option<String>,
	/// The person's own answer; `None` where they gave none here, also where
	/// Claude settled it from what was said in the chat.
	pub answer: Option<Answer>,
	/// How it was settled.
	pub settled: Option<Settled>,
}

/// Where an answer came from, as it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
	/// The person gave it themselves.
	Person,
	/// Claude recorded it from the chat.
	Claude,
	/// Nobody answered.
	Nobody,
}

impl Source {
	/// What is shown for it.
	#[must_use]
	pub const fn words(self) -> &'static str {
		match self {
			Self::Person => "by the person",
			Self::Claude => "recorded by Claude",
			Self::Nobody => "nobody answered",
		}
	}
}

impl Decision {
	/// Whether it still waits for the person.
	#[must_use]
	pub const fn waits(&self) -> bool {
		self.settled.is_none() && self.answer.is_none()
	}

	/// Whether something was decided: it was settled and not dropped, and not
	/// by the dialog closing by itself.
	#[must_use]
	pub fn is_decided(&self) -> bool {
		self.settled
			.as_ref()
			.is_some_and(|it| it.outcome == "resolved")
			&& self.answer.as_ref().is_none_or(|it| it.by != By::Nobody)
	}

	/// The answer in the person's own words where there are any, else in
	/// those it was settled with; `None` while it is not settled.
	#[must_use]
	pub fn outcome(&self) -> Option<(&str, Source)> {
		let settled = self.settled.as_ref()?;
		Some(match &self.answer {
			Some(answer) if answer.by == By::Nobody => {
				(&answer.words, Source::Nobody)
			}
			Some(answer) => (&answer.words, Source::Person),
			None => (
				settled.words.as_deref().unwrap_or(&settled.outcome),
				Source::Claude,
			),
		})
	}
}

/// How much is open in the ledger.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub struct Open {
	/// Decisions.
	pub decisions: usize,
	/// Tickets of `bd`.
	pub beads: usize,
	/// Tickets of any other tracker.
	pub tickets: usize,
}

/// A ticket that is open.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Ticket {
	/// What the ledger calls it: `jira PROJ-41`, and a bead by its ID alone.
	pub name: String,
	/// Its title.
	pub title: String,
	/// Its tracker's own word for where it stands.
	pub status: Option<String>,
	/// Whether it is one of `bd`.
	pub is_bead: bool,
	/// The topic it is in, where it is in one.
	#[serde(default)]
	pub topic: Option<String>,
	/// The session that tracked it.
	#[serde(default)]
	pub raised_by_session: Option<String>,
	/// When.
	#[serde(default, deserialize_with = "moment_if_told")]
	pub tracked_at: Option<Moment>,
}

/// A ticket that was asked for by a name, open or not.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Named {
	/// The name by which it was asked for.
	pub asked: String,
	/// What the ledger calls it.
	pub name: String,
	/// Its ID in its tracker.
	pub id: String,
	/// Its link.
	pub url: Option<String>,
	/// Whether it is one of `bd`.
	pub is_bead: bool,
	/// Whether it is open.
	pub is_open: bool,
	/// When somebody last told how it stands.
	#[serde(deserialize_with = "moment")]
	pub seen_at: Moment,
}

/// A Claude session as the ledger has it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Chat {
	/// Claude's own ID of it.
	pub id: String,
	/// The topic it is in, where it is in one.
	pub topic: Option<String>,
}

/// A question of the person's that waits for the agent.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Asked {
	/// Its ID, `Q-4KD2`.
	pub id: String,
	/// The question itself.
	pub words: String,
	/// The topic it is in, where it is in one.
	pub topic: Option<String>,
	/// Whether it goes to the agent at once.
	pub is_urgent: bool,
}

/// What the ledger has of a project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Found {
	/// The decisions that were asked for.
	pub decisions: Vec<Decision>,
	/// Its open tickets, the newest first.
	#[serde(default)]
	pub tickets: Vec<Ticket>,
	/// How much is open; `None` from a ledger that does not tell yet.
	pub open: Option<Open>,
	/// The sessions it knows in the project, with their topics; `None` from a
	/// ledger that does not tell yet, nor of a ticket's topic.
	pub chats: Option<Vec<Chat>>,
	/// The tickets that were asked for by name; `None` from a ledger that does
	/// not tell of them yet.
	pub named_tickets: Option<Vec<Named>>,
	/// The person's questions that wait for the agent, the oldest first; none
	/// from a ledger that has no questions yet.
	#[serde(default)]
	pub questions: Vec<Asked>,
}

/// Takes the person's questions that wait for a chat, in the words it is told
/// them with, and has the ledger note that it was. `None` where there are
/// none, and where they cannot be had now: the ledger's own plugin gives them
/// to the chat once it is idle.
#[must_use]
pub fn take_questions(
	home: &Path,
	project: &str,
	chat: &str,
) -> Option<String> {
	let project = project_named(project);
	let taken = telling::take(&database(home), &project, chat).ok()?;
	(!taken.is_empty()).then(|| telling::words(&taken))
}

/// Has the person's questions that were written to one chat go to the one that
/// has its work now. Where the ledger cannot be reached they stay with the
/// first, and the person can have them go by their topic.
pub fn pass_questions(home: &Path, project: &str, (from, to): (&str, &str)) {
	let project = project_named(project);
	if let Ok(Some(mut ledger)) = Ledger::open_as_it_is(&database(home)) {
		let _ = ledger.pass_questions(&project, from, to);
	}
}

/// Has a chat that foreman started join the topic of the ledger that another is
/// in, so that its questions stand where the person looks. One that is in a
/// topic stays there. Where the ledger cannot be reached, all is left as it is.
pub fn join_topic(home: &Path, project: &str, (chat, of): (&str, &str)) {
	let project = project_named(project);
	if let Ok(Some(mut ledger)) = Ledger::open_as_it_is(&database(home)) {
		let _ = ledger.join_topic(&project, chat, of);
	}
}

/// Has the person's questions that became beads show the row of the plan each
/// is in: `rows` gives, for these beads, what each row is called, or `None`
/// where that is not known now, and then all is left as it is. So it is where
/// the ledger cannot be reached: the next look tries again.
pub fn show_plan_rows(
	home: &Path,
	project: &str,
	rows: impl FnOnce(&[String]) -> Option<Vec<(String, String)>>,
) {
	let project = project_named(project);
	let Ok(Some(mut ledger)) = Ledger::open_as_it_is(&database(home)) else {
		return;
	};
	let beads = ledger.question_beads(&project).unwrap_or_default();
	if beads.is_empty() {
		return;
	}
	if let Some(rows) = rows(&beads) {
		let _ = ledger.set_plan_rows(&project, &rows);
	}
}

/// Reads a project's open decisions, those settled since a moment, and those
/// named.
#[must_use]
pub fn read(
	home: &Path,
	project: &str,
	since: Moment,
	named: &[String],
) -> Link<Found> {
	read_with(home, project, since, named, &[])
}

/// The same with the tickets of these names, closed ones too. A ledger that
/// cannot tell of them gives the rest all the same.
#[must_use]
pub fn read_with(
	home: &Path,
	project: &str,
	since: Moment,
	named: &[String],
	tickets: &[String],
) -> Link<Found> {
	let since = Timestamp::from_millisecond(since.0)
		.map(|at| format!("{at:.3}"))
		.unwrap_or_default();
	let own = || {
		let wanted = Wanted {
			project: project_named(project),
			since: Some(since.clone()),
			ids: named.to_vec(),
			tickets: tickets.to_vec(),
		};
		match decisions_as_it_is(&database(home), &wanted) {
			Ok(Some(answer)) => Ok(Own::Answer(answer)),
			// There is none yet, unless its own program knows better.
			Ok(None) => {
				let none = json!({
					"format": FORMAT, "decisions": [], "tickets": [],
					"open": {"decisions": 0, "beads": 0, "tickets": 0},
					"chats": [], "named_tickets": [],
				});
				Ok(Own::Perhaps(none))
			}
			Err(error) if error.is_of_other_form() => Ok(Own::Other),
			Err(error) => {
				Err(error.to_string().trim_end_matches('.').to_owned())
			}
		}
	};
	let arguments = |tickets: &[String]| {
		let mut all = vec!["read", "--project", project, "--since", &since];
		all.extend(named.iter().flat_map(|id| ["--id", id]));
		all.extend(tickets.iter().flat_map(|name| ["--ticket", name]));
		all.into_iter().map(str::to_owned).collect::<Vec<_>>()
	};
	let asked = arguments(tickets);
	let asked: Vec<&str> = asked.iter().map(String::as_str).collect();
	match read_or_ask(home, "ledger-pane", own, &asked) {
		Link::Failed(why) if why.contains("no option --ticket") => {
			let asked = arguments(&[]);
			let asked: Vec<&str> = asked.iter().map(String::as_str).collect();
			ask(home, "ledger-pane", &asked)
		}
		found => found,
	}
}

/// Where the ledger lies.
#[must_use]
pub fn database(home: &Path) -> PathBuf {
	home.join(".claude/ledger-pane/ledger.db")
}
