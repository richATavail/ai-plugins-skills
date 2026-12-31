//! What the person asks the agent: put down at once, and answered when it
//! suits the work.
//!
//! Questions have tables of their own. Programs from before them take every
//! item that is no decision for a ticket, and delete old events, by which an
//! answer would be lost and its question wait again.

use rusqlite::{
	Connection, OptionalExtension, Row, ToSql, Transaction, named_params,
};

use super::{Ledger, Result, short_id};
use crate::{
	item::{Question, Speaker, Word},
	project::Project,
	text::{now, storable},
};

/// What the sixth schema added to the fifth; the plugin makes the same. A
/// question is in a topic, null for none, and not in a ledger session. That
/// refers to nothing, since a program from before may delete the topic and
/// would be kept from it.
///
/// `question_words` has all that was said on it, by `place` from 1 on.
/// `answered` is the last place that needs no answer any more, `seen` the last
/// that the person has opened, and `told` the last that the chat `told_to` was
/// given.
pub(super) const QUESTION_TABLES: &str = "
CREATE TABLE questions (
  project TEXT NOT NULL,
  id TEXT NOT NULL,
  topic TEXT,
  is_urgent INTEGER NOT NULL,
  bead TEXT,
  plan_row TEXT,
  answered INTEGER NOT NULL DEFAULT 0,
  seen INTEGER NOT NULL DEFAULT 0,
  told INTEGER NOT NULL DEFAULT 0,
  told_to TEXT,
  created_at TEXT NOT NULL,
  closed_at TEXT,
  PRIMARY KEY (project, id)
);
CREATE TABLE question_words (
  project TEXT NOT NULL,
  question TEXT NOT NULL,
  place INTEGER NOT NULL,
  who TEXT NOT NULL,
  words TEXT NOT NULL,
  is_asking INTEGER NOT NULL DEFAULT 0,
  at TEXT NOT NULL,
  PRIMARY KEY (project, question, place),
  FOREIGN KEY (project, question) REFERENCES questions(project, id)
    ON DELETE CASCADE
);
PRAGMA user_version = 6;
";

/// What the seventh schema added to the sixth: until when the last message of
/// a question is held back from every chat, as the person is changing it. A
/// program from before does not know of that and may give it to its chat, by
/// which the person can change it no more, but loses nothing.
pub(super) const HOLDING: &str = "
ALTER TABLE questions ADD COLUMN held_until TEXT;
PRAGMA user_version = 7;
";

/// What the eighth schema added to the seventh: the Claude chat that the person
/// wrote a question to, by its ID; null where it goes by its topic. A program
/// from before does not know of that and gives it by the topic.
pub(super) const RECEIVER: &str = "
ALTER TABLE questions ADD COLUMN chat TEXT;
PRAGMA user_version = 8;
";

/// The last place of what was said on the row of `questions` around it.
const LAST: &str = "(SELECT MAX(w.place) FROM question_words AS w
  WHERE w.project = questions.project AND w.question = questions.id)";

/// Whether the row of `questions` around it waits for the agent: the person
/// said something that has no answer yet.
const WAITS: &str = "(questions.closed_at IS NULL AND EXISTS (
  SELECT 1 FROM question_words AS w WHERE w.project = questions.project
    AND w.question = questions.id AND w.who = 'person'
    AND w.place > questions.answered))";

/// Whether something of the agent's is there that the person has not opened.
pub(super) const IS_NEW: &str = "EXISTS (
  SELECT 1 FROM question_words AS w WHERE w.project = questions.project
    AND w.question = questions.id AND w.who = 'agent'
    AND w.place > questions.seen)";

/// Whether the last message of the row of `questions` around it is held back.
const IS_HELD: &str = "COALESCE(questions.held_until
  > strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), 0)";

/// Whether the last message on the row of `questions` around it is `:before`,
/// the person's, and was given to no agent yet, so that they can change it.
const IS_CHANGEABLE: &str = "questions.closed_at IS NULL AND EXISTS (
  SELECT 1 FROM question_words AS w WHERE w.project = questions.project
    AND w.question = questions.id AND w.who = 'person' AND w.words = :before
    AND w.place > MAX(questions.told, questions.answered)
    AND NOT EXISTS (SELECT 1 FROM question_words AS later
      WHERE later.project = w.project AND later.question = w.question
        AND later.place > w.place))";

/// The one question that `:project` and `:id` name.
const NAMED: &str = "project = :project AND id = :id";

/// What became of the agent's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
	/// It is there, and nothing more waits.
	Taken,
	/// It is there; but the person had written this meanwhile, which the agent
	/// had not been told, and which still waits.
	More(Vec<String>),
	/// The person has closed the question, and nothing was written.
	Closed,
	/// The ledger does not hold the question.
	Missing,
}

/// Adds words to a question that is there.
fn add(
	transaction: &Transaction<'_>,
	(project, id): (&str, &str),
	who: Speaker,
	words: &str,
	is_asking: bool,
) -> rusqlite::Result<()> {
	transaction
		.execute(
			"INSERT INTO question_words (project, question, place, who, words,
			   is_asking, at)
			 VALUES (:project, :id,
			   (SELECT COALESCE(MAX(place), 0) + 1 FROM question_words
			     WHERE project = :project AND question = :id),
			   :who, :words, :is_asking, :at)",
			named_params! {
				":project": project,
				":id": id,
				":who": who.as_str(),
				":words": storable(words),
				":is_asking": is_asking,
				":at": now(),
			},
		)
		.map(drop)
}

/// Reads a row of [`all`], without what was said on it.
fn question(row: &Row<'_>) -> rusqlite::Result<Question> {
	Ok(Question {
		id: row.get("id")?,
		topic: row.get("topic")?,
		chat: row.get("chat")?,
		said: Vec::new(),
		is_urgent: row.get("is_urgent")?,
		waits: row.get("waits")?,
		is_new: row.get("is_new")?,
		bead: row.get("bead")?,
		plan_row: row.get("plan_row")?,
		told_to: row.get("told_to")?,
		told: row.get("told")?,
		is_told: row.get("is_told")?,
		is_held: row.get("is_held")?,
		created_at: row.get("created_at")?,
		closed_at: row.get("closed_at")?,
	})
}

/// Every question of a project, the newest first, each with all that was said.
/// One whose topic is gone is in none.
pub(super) fn all(
	connection: &Connection,
	project: &str,
) -> rusqlite::Result<Vec<Question>> {
	let mut found: Vec<Question> = connection
		.prepare(&format!(
			"SELECT id, (SELECT topics.id FROM topics
			   WHERE topics.project = questions.project
			     AND topics.id = questions.topic) AS topic,
			   chat, is_urgent, bead, plan_row, told_to, created_at, closed_at,
			   {WAITS} AS waits, {IS_NEW} AS is_new,
			   told, told >= {LAST} AS is_told,
			   {IS_HELD} AS is_held
			 FROM questions WHERE project = ?1
			 ORDER BY created_at DESC, id"
		))?
		.query_map([project], question)?
		.collect::<rusqlite::Result<_>>()?;
	let mut said = connection.prepare(
		"SELECT who, words, is_asking, at FROM question_words
		 WHERE project = ?1 AND question = ?2 ORDER BY place",
	)?;
	for one in &mut found {
		one.said = said
			.query_map([project, &one.id], |row| {
				Ok(Word {
					who: Speaker::named(&row.get::<_, String>(0)?),
					words: row.get(1)?,
					is_asking: row.get(2)?,
					at: row.get(3)?,
				})
			})?
			.collect::<rusqlite::Result<_>>()?;
	}
	Ok(found)
}

impl Ledger {
	/// Puts down a question of the person's in a topic, `None` for none, and
	/// gives its ID.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn put_question(
		&mut self,
		project: &Project,
		topic: Option<&str>,
		words: &str,
		is_urgent: bool,
	) -> Result<String> {
		self.put_question_for(project, (topic, None), words, is_urgent)
	}

	/// The same with the chat that it is for, whichever topic that is in; `None`
	/// where it goes by its topic.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn put_question_for(
		&mut self,
		project: &Project,
		(topic, chat): (Option<&str>, Option<&str>),
		words: &str,
		is_urgent: bool,
	) -> Result<String> {
		let at = now();
		let transaction = self.write()?;
		transaction.execute(
			"INSERT INTO projects (root, remote, first_seen)
			 VALUES (?1, ?2, ?3) ON CONFLICT (root) DO NOTHING",
			(&project.root, project.remote.as_deref().map(storable), &at),
		)?;
		let id = loop {
			let id = short_id('Q');
			let made = transaction.execute(
				"INSERT INTO questions (project, id, topic, is_urgent,
				   created_at, chat)
				 VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT DO NOTHING",
				(&project.root, &id, topic, is_urgent, &at, chat),
			)?;
			if made == 1 {
				break id;
			}
		};
		let key = (project.root.as_str(), id.as_str());
		add(&transaction, key, Speaker::Person, words, false)?;
		transaction.commit()?;
		Ok(id)
	}

	/// Has the person write more on a question, which then waits again, also
	/// where it was closed. An answer that came as they wrote is still new.
	/// Returns whether it is there.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn write_on_question(
		&mut self,
		project: &str,
		id: &str,
		words: &str,
	) -> Result<bool> {
		let transaction = self.write()?;
		let changed = transaction.execute(
			&format!("UPDATE questions SET closed_at = NULL WHERE {NAMED}"),
			named_params! {":project": project, ":id": id},
		)?;
		if changed == 1 {
			add(&transaction, (project, id), Speaker::Person, words, false)?;
			transaction.commit()?;
		}
		Ok(changed == 1)
	}

	/// Has the agent of a chat answer a question, or ask back. It answers what
	/// was told of it; where nobody was told, all that is there. A message that
	/// the person is changing stays theirs, and goes after the answer.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn answer_question(
		&mut self,
		project: &str,
		id: &str,
		chat: &str,
		(words, is_asking): (&str, bool),
	) -> Result<Reply> {
		let transaction = self.write()?;
		let named = named_params! {":project": project, ":id": id};
		// The place of the message that is being changed; 0 where none is.
		let found: Option<(bool, i64)> = transaction
			.query_row(
				&format!(
					"SELECT closed_at IS NOT NULL, CASE
					   WHEN {IS_HELD} AND told > 0 AND {LAST} > told
					   THEN {LAST} ELSE 0 END
					 FROM questions WHERE {NAMED}"
				),
				named,
				|row| Ok((row.get(0)?, row.get(1)?)),
			)
			.optional()?;
		let kept = match found {
			None => return Ok(Reply::Missing),
			Some((true, _)) => return Ok(Reply::Closed),
			Some((false, kept)) => kept,
		};
		transaction.execute(
			&format!(
				"UPDATE questions SET answered = MAX(answered,
				   CASE told WHEN 0 THEN {LAST} ELSE told END) WHERE {NAMED}"
			),
			named,
		)?;
		let more: Vec<String> = transaction
			.prepare(
				"SELECT words FROM question_words
				 WHERE project = :project AND question = :id
				   AND who = 'person' AND place <> :kept
				   AND place > (SELECT answered
				     FROM questions WHERE project = :project AND id = :id)
				 ORDER BY place",
			)?
			.query_map(
				named_params! {
					":project": project, ":id": id, ":kept": kept,
				},
				|row| row.get(0),
			)?
			.collect::<rusqlite::Result<_>>()?;
		add(
			&transaction,
			(project, id),
			Speaker::Agent,
			words,
			is_asking,
		)?;
		if kept > 0 {
			// Over the place 0, as no two may have one at a time.
			for (from, to) in [(kept, 0), (kept + 1, kept), (0, kept + 1)] {
				transaction.execute(
					"UPDATE question_words SET place = ?4
					 WHERE project = ?1 AND question = ?2 AND place = ?3",
					(project, id, from, to),
				)?;
			}
		}
		// It is given those with this answer's result. An answer that took the
		// place of a message is not seen as that was.
		transaction.execute(
			&format!(
				"UPDATE questions SET told_to = :chat,
				   told = CASE :kept WHEN 0 THEN {LAST} ELSE :kept END,
				   seen = CASE :kept WHEN 0 THEN seen
				     ELSE MIN(seen, :kept - 1) END
				 WHERE {NAMED}"
			),
			named_params! {
				":project": project, ":id": id, ":chat": chat, ":kept": kept,
			},
		)?;
		transaction.commit()?;
		Ok(if more.is_empty() {
			Reply::Taken
		} else {
			Reply::More(more)
		})
	}

	/// Changes one question, by what to set of it and on which condition.
	/// Returns whether it did.
	fn change_question(
		&mut self,
		(project, id): (&str, &str),
		set: &str,
		given: &[(&str, &dyn ToSql)],
	) -> Result<bool> {
		let mut all = given.to_vec();
		all.extend([(":project", &project as &dyn ToSql), (":id", &id)]);
		let transaction = self.write()?;
		let changed = transaction.execute(
			&format!("UPDATE questions SET {set} AND {NAMED}"),
			&*all,
		)?;
		transaction.commit()?;
		Ok(changed == 1)
	}

	/// Holds back the last message on a question for two minutes, as the person
	/// is changing it: whoever does so holds it again before that is over, and
	/// it goes out as it is where they are gone. `before` is the message as they
	/// read it. Returns whether it can be changed: it is still that, and no
	/// agent was given it.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn hold_question(
		&mut self,
		project: &str,
		id: &str,
		before: &str,
	) -> Result<bool> {
		let set = format!(
			"held_until = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '+2 minutes')
			 WHERE {IS_CHANGEABLE}"
		);
		self.change_question((project, id), &set, &[(":before", &before)])
	}

	/// Holds a question back no more. Returns whether it was.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn release_question(
		&mut self,
		project: &str,
		id: &str,
	) -> Result<bool> {
		let set = "held_until = NULL WHERE held_until IS NOT NULL";
		self.change_question((project, id), set, &[])
	}

	/// Changes the last message on a question from what it was `before` to other
	/// words, as if the person had written them now, and holds it back no more.
	/// Returns whether it could be changed, as [`hold_question`] does.
	///
	/// [`hold_question`]: Self::hold_question
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn change_question_words(
		&mut self,
		project: &str,
		id: &str,
		before: &str,
		words: &str,
	) -> Result<bool> {
		let transaction = self.write()?;
		let changed = transaction.execute(
			&format!(
				"UPDATE questions SET held_until = NULL
				 WHERE {NAMED} AND {IS_CHANGEABLE}"
			),
			named_params! {
				":project": project, ":id": id, ":before": before,
			},
		)?;
		if changed == 1 {
			transaction.execute(
				"UPDATE question_words SET words = ?3, at = ?4
				 WHERE project = ?1 AND question = ?2 AND place = (
				   SELECT MAX(place) FROM question_words
				   WHERE project = ?1 AND question = ?2)",
				(project, id, storable(words), now()),
			)?;
			transaction.commit()?;
		}
		Ok(changed == 1)
	}

	/// Closes a question for the person, who alone may. Returns whether it was
	/// open.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn close_question(&mut self, project: &str, id: &str) -> Result<bool> {
		let set = "closed_at = :given WHERE closed_at IS NULL";
		self.change_question((project, id), set, &[(":given", &now())])
	}

	/// Marks a question urgent, or takes that back. Returns whether that
	/// changed it. One that becomes urgent counts as told to nobody, so that it
	/// goes to the agent now, also where it was told of it at a pause. How much
	/// that was is kept: an answer under way is to no more than that.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn mark_urgent(
		&mut self,
		project: &str,
		id: &str,
		is_urgent: bool,
	) -> Result<bool> {
		let set = "is_urgent = :given,
			   told_to = CASE WHEN :given THEN NULL ELSE told_to END
			 WHERE is_urgent <> :given";
		self.change_question((project, id), set, &[(":given", &is_urgent)])
	}

	/// Notes the bead that a question became, from when on it waits no more
	/// until the person writes again. Returns whether it had none before.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn give_question_bead(
		&mut self,
		project: &str,
		id: &str,
		bead: &str,
	) -> Result<bool> {
		let set =
			format!("bead = :given, answered = {LAST} WHERE bead IS NULL");
		self.change_question((project, id), &set, &[(":given", &bead)])
	}

	/// Notes that the person has opened a question and seen this many of the
	/// words said on it: one that came since is still new. Returns whether any
	/// of them were.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn see_question(
		&mut self,
		project: &str,
		id: &str,
		read: usize,
	) -> Result<bool> {
		let read = i64::try_from(read).unwrap_or(i64::MAX);
		let set = format!("seen = :given WHERE seen < :given AND {IS_NEW}");
		self.change_question((project, id), &set, &[(":given", &read)])
	}

	/// Has a question that was written to one chat go by its topic. Returns
	/// whether it was.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn free_question(&mut self, project: &str, id: &str) -> Result<bool> {
		let set = "chat = NULL WHERE chat IS NOT NULL";
		self.change_question((project, id), set, &[])
	}

	/// Has the open questions that were written to a chat go to the one that
	/// went on with its work. One that it was given already it goes on to
	/// answer while it is open. Returns how many.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn pass_questions(
		&mut self,
		project: &str,
		from: &str,
		to: &str,
	) -> Result<usize> {
		let transaction = self.write()?;
		let count = transaction.execute(
			"UPDATE questions SET chat = ?3
			 WHERE project = ?1 AND chat = ?2 AND closed_at IS NULL",
			(project, from, to),
		)?;
		transaction.commit()?;
		Ok(count)
	}

	/// The questions of a project that wait for the agent, the oldest first; of
	/// one topic alone, where one is given. One whose last message the person is
	/// changing is not among them.
	///
	/// # Errors
	/// When the file cannot be read.
	pub fn questions_waiting(
		&self,
		project: &str,
		topic: Option<&str>,
	) -> Result<Vec<Question>> {
		let mut found = all(&self.connection, project)?;
		found.retain(|one| {
			one.waits
				&& !one.is_held
				&& (topic.is_none() || one.topic.as_deref() == topic)
		});
		found.reverse();
		Ok(found)
	}

	/// The topic, by ID, of the ledger session that a chat writes to; `None`
	/// for one in no topic, or that has none.
	///
	/// # Errors
	/// When the file cannot be read.
	pub fn topic_of_chat(
		&self,
		project: &str,
		chat: &str,
	) -> Result<Option<String>> {
		let found: Option<Option<String>> = self
			.connection
			.query_row(
				"SELECT sessions.topic FROM session_links AS links
				 JOIN sessions ON sessions.project = links.project
				   AND sessions.id = links.ledger_session
				 WHERE links.project = ?1 AND links.claude_session = ?2",
				(project, chat),
				|row| row.get(0),
			)
			.optional()?;
		Ok(found.flatten())
	}

	/// Has the ledger session of a chat join the topic that another chat's is
	/// in, where it is in none itself: the one was started by the other. Says
	/// whether it did.
	///
	/// # Errors
	/// When the file cannot be read or written.
	pub fn join_topic(
		&mut self,
		project: &str,
		chat: &str,
		of: &str,
	) -> Result<bool> {
		if chat == of || self.topic_of_chat(project, chat)?.is_some() {
			return Ok(false);
		}
		let Some(topic) = self.topic_of_chat(project, of)? else {
			return Ok(false);
		};
		let transaction = self.write()?;
		let count = transaction.execute(
			"UPDATE sessions SET topic = ?3 WHERE project = ?1 AND topic IS NULL
			   AND id = (SELECT ledger_session FROM session_links
				 WHERE project = ?1 AND claude_session = ?2)",
			(project, chat, topic),
		)?;
		transaction.commit()?;
		Ok(count > 0)
	}

	/// What a topic is called; `None` where it is gone.
	///
	/// # Errors
	/// When the file cannot be read.
	pub(crate) fn topic_name(
		&self,
		project: &str,
		id: &str,
	) -> Result<Option<String>> {
		let name = "SELECT name FROM topics WHERE project = ?1 AND id = ?2";
		Ok(self
			.connection
			.query_row(name, (project, id), |row| row.get(0))
			.optional()?)
	}

	/// Gives a chat those of these questions, as they were read, that wait and
	/// of which it was not told yet as they were read, and counts what was
	/// read as told. One that was given to a chat since it was read is left to that:
	/// of several that ask at once, one gets each. So is one that the person is
	/// changing, or has changed since. Returns their IDs.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn tell_questions(
		&mut self,
		project: &str,
		chat: &str,
		read: &[Question],
	) -> Result<Vec<String>> {
		if read.is_empty() {
			return Ok(Vec::new());
		}
		let transaction = self.write()?;
		let mut told = Vec::new();
		for one in read {
			let place = i64::try_from(one.said.len()).unwrap_or(i64::MAX);
			let last = one.said.last().map(|last| &*last.words);
			let changed = transaction.execute(
				&format!(
					"UPDATE questions SET told = :place, told_to = :chat
					 WHERE {NAMED} AND {WAITS} AND told_to IS :told_to
					   AND NOT {IS_HELD} AND (SELECT w.words
					     FROM question_words AS w
					     WHERE w.project = :project AND w.question = :id
					       AND w.place = :place) IS :last
					   AND (told < :place OR told_to IS NOT :chat)"
				),
				named_params! {
					":project": project,
					":id": one.id,
					":chat": chat,
					":told_to": one.told_to,
					":place": place,
					":last": last,
				},
			)?;
			if changed == 1 {
				told.push(one.id.clone());
			}
		}
		transaction.commit()?;
		Ok(told)
	}

	/// The beads that the questions of a project became: where there are none,
	/// [`set_plan_rows`](Self::set_plan_rows) has nothing to do.
	///
	/// # Errors
	/// When the file cannot be read.
	pub fn question_beads(&self, project: &str) -> Result<Vec<String>> {
		Ok(self
			.connection
			.prepare(
				"SELECT DISTINCT bead FROM questions
				 WHERE project = ?1 AND bead IS NOT NULL ORDER BY bead",
			)?
			.query_map([project], |row| row.get(0))?
			.collect::<rusqlite::Result<_>>()?)
	}

	/// Has each question show the row of the plan that has its bead, given as
	/// all beads that have one with what the row is called. One whose bead is
	/// not among them shows none.
	///
	/// # Errors
	/// When the file cannot be written.
	pub fn set_plan_rows(
		&mut self,
		project: &str,
		rows: &[(String, String)],
	) -> Result<()> {
		let mut has = self.connection.prepare(
			"SELECT id, bead, plan_row FROM questions
			 WHERE project = ?1 AND (bead IS NOT NULL OR plan_row IS NOT NULL)",
		)?;
		let changed: Vec<(String, Option<String>)> = has
			.query_map([project], |row| {
				Ok((
					row.get::<_, String>(0)?,
					row.get::<_, Option<String>>(1)?,
					row.get::<_, Option<String>>(2)?,
				))
			})?
			.collect::<rusqlite::Result<Vec<_>>>()?
			.into_iter()
			.filter_map(|(id, bead, before)| {
				let row = rows.iter().find(|(of, _)| Some(of) == bead.as_ref());
				let row = row.map(|(_, row)| row.clone());
				(row != before).then_some((id, row))
			})
			.collect();
		drop(has);
		// A write would make every open pane read the ledger again.
		if changed.is_empty() {
			return Ok(());
		}
		let transaction = self.write()?;
		for (id, row) in changed {
			transaction.execute(
				"UPDATE questions SET plan_row = ?3
				 WHERE project = ?1 AND id = ?2",
				(project, id, row),
			)?;
		}
		transaction.commit()?;
		Ok(())
	}
}
