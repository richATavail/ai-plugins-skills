//! Making a bead of a question of the person's, beside the view: `bd` may take
//! a moment.

use std::{path::Path, sync::atomic::AtomicBool, time::Duration};

use super::{screen::open, state::Done};
use crate::{
	item::{BEADS, Question},
	project::Project,
	store::{Ledger, LedgerError, NewTicket, Target, TicketOutcome},
	text::{named_after, now, plain_line},
	tracker::{answer, made_id, new_bead},
};

/// The longest `bd` may take to make one.
const PATIENCE: Duration = Duration::from_secs(30);

/// The question of this ID as the ledger has it now.
fn now_in(
	ledger: &mut Ledger,
	root: &str,
	id: &str,
) -> Result<Option<Question>, LedgerError> {
	let questions = ledger.contents(root)?.questions;
	Ok(questions.into_iter().find(|it| it.id == id))
}

/// Tracks the new bead in the newest ledger session of the question's topic,
/// or in one of its own there, and notes it on the question.
fn record(
	ledger: &mut Ledger,
	project: &Project,
	question: &Question,
	(bead, title): (&str, &str),
) -> Result<bool, LedgerError> {
	let root = &project.root;
	let ticket = NewTicket {
		tracker: BEADS.to_owned(),
		id: bead.to_owned(),
		title: title.to_owned(),
		status: "open".to_owned(),
		is_open: true,
		url: None,
	};
	let sessions = ledger.contents(root)?.sessions;
	let own = sessions.into_iter().find(|it| it.topic == question.topic);
	let target = own.map_or_else(
		|| Target::New {
			topic: question.topic.clone(),
			name: named_after(&now(), title),
		},
		|session| Target::Session(session.id),
	);
	let tracked = ledger.track_ticket(project, None, &ticket)?;
	if matches!(tracked, TicketOutcome::Tracked { .. }) {
		ledger.move_item(root, BEADS, bead, &target)?;
	}
	ledger.give_question_bead(root, &question.id, bead)
}

/// Makes a bead of a question with `bd`, in the question's own project, and
/// says what came of it. The question stays as it was where that fails.
pub(super) fn make_bead(
	database: &Path,
	is_built_in: bool,
	project: &Project,
	id: &str,
) -> Done {
	let root = &project.root;
	let read = || -> Result<Option<Question>, LedgerError> {
		let Some(mut ledger) = open(database, is_built_in)? else {
			return Ok(None);
		};
		now_in(&mut ledger, root, id)
	};
	// Another window may have made one since it was asked for here.
	let question = match read() {
		Ok(Some(question)) => question,
		Ok(None) => {
			return Done::No(format!("{id} is not in the ledger any more."));
		}
		Err(error) => return Done::No(error.to_string()),
	};
	if let Some(bead) = &question.bead {
		let bead = plain_line(bead);
		return Done::No(format!("{id} is bead {bead} already."));
	}
	let (command, title) = new_bead(root, &question);
	// It is not ended with the view: the bead might be there all the same, and
	// the question not say so.
	let made = answer(&command, PATIENCE, &AtomicBool::new(false))
		.and_then(|printed| made_id(&printed));
	let bead = match made {
		Ok(bead) => bead,
		Err(why) => {
			return Done::No(format!("No bead was made of {id}: {why}"));
		}
	};
	let recorded = open(database, is_built_in).and_then(|ledger| {
		ledger.map_or(Ok(false), |mut ledger| {
			record(&mut ledger, project, &question, (&bead, &title))
		})
	});
	match recorded {
		Ok(true) => Done::Yes(format!("{id} is bead {bead} now.")),
		Ok(false) => Done::No(format!(
			"Bead {bead} was made, but {id} has another by now, or is gone."
		)),
		Err(error) => Done::No(format!(
			"Bead {bead} was made, but {id} could not be told so: {error}"
		)),
	}
}
