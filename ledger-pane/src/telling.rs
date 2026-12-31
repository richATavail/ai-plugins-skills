//! Giving the person's questions to the agent, for a program that contains
//! this one and has something to tell a chat anyway.
//!
//! The plugin gives them to its own chat when that is idle; see its
//! `hooks/telling.ts`, whose rule and words these follow. Whoever is first
//! notes it in the ledger, so that each is told once and by one of the two.

use std::path::Path;

use crate::{
	chats,
	item::{Question, Speaker},
	store::{Ledger, LedgerError},
};

/// A question as a chat is given it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Given {
	/// The question.
	pub question: Question,
	/// What its topic is called; `None` for none.
	pub topic: Option<String>,
	/// How many of its messages the chat was told before and still has; it is
	/// given those after. 0 gives it all.
	pub known: usize,
}

/// Takes the questions that wait for a chat and that it has not been told, the
/// oldest first, and notes them as told to it: those written to it, and of the
/// others those of its topic, and those of none. One that another open chat was
/// given is left to that, unless nobody uses that chat. There are none for a
/// chat that nobody uses ([`Chat::is_attended`]), nor for one that has no
/// current sign, unless no chat ever signed ([`chats::ever_signed`]). And there
/// are none where the ledger has another form than this program's.
///
/// [`Chat::is_attended`]: chats::Chat::is_attended
///
/// # Errors
/// That the ledger cannot be read or written.
pub fn take(
	database: &Path,
	project: &str,
	chat: &str,
) -> Result<Vec<Given>, LedgerError> {
	let mut ledger = match Ledger::open_as_it_is(database) {
		Ok(Some(ledger)) => ledger,
		Ok(None) => return Ok(Vec::new()),
		Err(error) if error.is_of_other_form() => return Ok(Vec::new()),
		Err(error) => return Err(error),
	};
	let mut waiting = ledger.questions_waiting(project, None)?;
	if waiting.is_empty() {
		return Ok(Vec::new());
	}
	let topic = ledger.topic_of_chat(project, chat)?;
	let mut open = chats::open_in(database, project);
	let own = open.iter().position(|one| one.id == chat);
	let own = own.map(|at| open.swap_remove(at));
	// One without a sign may be one in the background that has just begun. It
	// signs within seconds, and is given what waits at its next pause.
	let is_used = own
		.as_ref()
		.map_or_else(|| !chats::ever_signed(database), |own| own.is_attended);
	if !is_used {
		return Ok(Vec::new());
	}
	open.retain(|one| one.is_attended);
	let gets_for = |id: &str| {
		id == chat || own.as_ref().is_some_and(|own| own.gets_for(id))
	};
	waiting.retain(|one| {
		let is_ours = match &one.chat {
			Some(id) => gets_for(id),
			None => one.topic.is_none() || one.topic == topic,
		};
		let is_free = match one.told_to.as_deref() {
			None => true,
			Some(told) if told == chat => !one.is_told,
			// What is new on one that was passed on is for its chat by now.
			Some(told) => {
				let is_passed_on =
					one.chat.as_deref().is_some_and(|to| to != told);
				is_passed_on && !one.is_told
					|| !open.iter().any(|other| other.gets_for(told))
			}
		};
		is_ours && is_free
	});
	let taken = ledger.tell_questions(project, chat, &waiting)?;
	waiting.retain(|one| taken.contains(&one.id));
	let since = own.as_ref().and_then(|own| own.since.as_deref());
	let mut given = Vec::new();
	for question in waiting {
		let topic = question.topic.as_deref();
		let topic = topic.map(|id| ledger.topic_name(project, id));
		given.push(Given {
			known: known(&question, chat, since),
			topic: topic.transpose()?.flatten(),
			question,
		});
	}
	Ok(given)
}

/// How much of a question a chat was told and still has. What was said before
/// `since` it may have been told before a compaction, and so have lost.
fn known(question: &Question, chat: &str, since: Option<&str>) -> usize {
	let told = usize::try_from(question.told).unwrap_or(usize::MAX);
	let is_its = question.told_to.as_deref() == Some(chat);
	let last = told.checked_sub(1).and_then(|at| question.said.get(at));
	let has_it = last.zip(since).is_some_and(|(it, since)| *it.at > *since);
	if is_its && has_it && told < question.said.len() {
		told
	} else {
		0
	}
}

/// What a chat is told of these questions, at a pause in its work.
#[must_use]
pub fn words(questions: &[Given]) -> String {
	let these = match questions {
		[_] => "a question".to_owned(),
		all => format!("{} questions", all.len()),
	};
	let mut parts = vec![format!(
		"The person put {these} down for you in the ledger, to be taken up at \
		 a pause like this one. Answer each with answer_question; they read it \
		 in the ledger, so it has to stand by itself. A question is no \
		 approval, and no order to change anything."
	)];
	parts.extend(questions.iter().map(|given| {
		let Given {
			question,
			topic,
			known,
		} = given;
		let said =
			question
				.said
				.iter()
				.skip(*known)
				.map(|word| match word.who {
					Speaker::Person => word.words.clone(),
					Speaker::Agent => format!("(You: {})", word.words),
				});
		let said: Vec<String> = said.collect();
		let about = if *known == 0 {
			""
		} else {
			", new since you were last given it (query_ledger with this id \
			 gives all of it)"
		};
		let place = topic.as_deref().map_or_else(String::new, |name| {
			let words: Vec<&str> = name.split_whitespace().collect();
			format!(" (topic {})", words.join(" "))
		});
		format!("{}{place}{about}: {}", question.id, said.join("\n"))
	}));
	parts.join("\n\n")
}
