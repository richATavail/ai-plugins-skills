//! The state of a project's work, as plain data: what the orchestrator's page
//! and the person's view are both made from.
//!
//! To look is also to notice: a piece that git shows as landed is recorded so,
//! and what is to be done after a landing becomes due.

use std::{
	cell::LazyCell,
	collections::{BTreeSet, HashMap},
	path::{Path, PathBuf},
	thread,
};

use rusqlite::Connection;

use crate::{
	agent::{self, Agent},
	agent_notes,
	approval::{self, Approval},
	code::{self, Code},
	flag::{self, Flag},
	flow::Flow,
	follow::{self, Due, FollowUp, Note},
	git,
	job::{self, Job},
	landing::{self, Lacking},
	link::{
		Link,
		ledger::{self, Decision},
		reviews::{self, Review},
	},
	notes::{self, Kept},
	outcome::{self, Evidence, StepLine},
	piece::{self, Piece, PieceId, Subject, Wave, Which},
	session::{self, Session},
	settings::Settings,
	stage::{Grounds, Stage, Standing},
	store::Store,
	text::{Moment, lasting},
	trouble::Result,
	worker::{self, WorkerLook},
};

/// Who looks, and at what.
#[derive(Debug, Clone)]
pub struct Asker {
	/// The person's own folder.
	pub home: PathBuf,
	/// The project.
	pub project: String,
	/// The session that asks; `None` for the person's view.
	pub session: Option<String>,
	/// When.
	pub now: Moment,
}

/// A piece with all that is known of it.
#[derive(Debug, Clone, PartialEq)]
pub struct PieceLook {
	/// The piece.
	pub piece: Piece,
	/// Where it stands.
	pub standing: Standing,
	/// The agents at work on it.
	pub agents: Vec<Agent>,
	/// How its steps stand.
	pub steps: Vec<StepLine>,
	/// Its reviews, the newest first.
	pub reviews: Vec<Review>,
	/// How many of its commits are not in its wave.
	pub not_in_wave: usize,
	/// What it landed without.
	pub lacking: Option<Lacking>,
	/// Whether its folder may still hold a fault put in to try something.
	pub may_hold_a_fault: bool,
}

impl PieceLook {
	/// How many findings of its reviews are not dealt with.
	#[must_use]
	pub fn open_findings(&self) -> usize {
		self.reviews.iter().map(|review| review.findings.open).sum()
	}
}

/// A wave with all that is known of it.
#[derive(Debug, Clone, PartialEq)]
pub struct WaveLook {
	/// The wave.
	pub wave: Wave,
	/// Where it stands.
	pub standing: Standing,
	/// How its full checks stand.
	pub full: StepLine,
	/// How its quick checks stand, where any were run on it.
	pub quick: Option<StepLine>,
	/// What it landed without.
	pub lacking: Option<Lacking>,
}

/// A question that waits for the person, or for Claude to settle it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
	/// The decision.
	pub decision: Decision,
	/// The pieces it holds up.
	pub holds: Vec<PieceId>,
}

/// The state of a project's work.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
	/// When it was looked at.
	pub now: Moment,
	/// The project.
	pub project: String,
	/// The session that asked.
	pub session: Option<Session>,
	/// The project's sessions.
	pub sessions: Vec<Session>,
	/// What each session does that is there and coordinates work.
	pub now_on: Vec<crate::now::Now>,
	/// The plan of the work, where there is one.
	pub plan: Option<crate::plan::Look>,
	/// The jobs under way that nobody waits for, by their numbers.
	pub handed: Vec<i64>,
	/// The jobs in line whose command has ended, by their numbers: a place is
	/// kept for a while for whoever comes back with the same.
	pub left_line: Vec<i64>,
	/// When each job that runs last printed something, by its number.
	pub printed: HashMap<i64, Moment>,
	/// What is known of the other computers that jobs ran on.
	pub computers: Vec<crate::computer::Seen>,
	/// How much of the limits of the subscription is used.
	pub limits: Vec<crate::limits::Limit>,
	/// What work cost, where Claude is billed by use.
	pub costs: Option<crate::costs::Costs>,
	/// Whether the agents of the one that asked are followed: they are while it
	/// coordinates work.
	pub is_followed: bool,
	/// The sessions whose work the one that asked has by now, also by way of
	/// others.
	pub formers: Vec<String>,
	/// The pieces that are not finished, in the order of work.
	pub open: Vec<PieceLook>,
	/// Those that are, the newest first, unless the person retired them and
	/// has no flag on them.
	pub finished: Vec<PieceLook>,
	/// How many are finished in all.
	pub done: usize,
	/// The waves that are not finished, or have finished pieces to show.
	pub waves: Vec<WaveLook>,
	/// All jobs of this computer that run or wait.
	pub jobs: Vec<Job>,
	/// All agents that have not ended.
	pub agents: Vec<Agent>,
	/// The workers that were started outside a chat and are watched.
	pub workers: Vec<WorkerLook>,
	/// The pieces that go, or went, through their steps by themselves.
	pub flows: Vec<Flow>,
	/// Those that ended with work left lying.
	pub unfinished: Vec<Agent>,
	/// The open pieces on which nobody is at work, though an agent left notes
	/// for the next, with what the newest of these is.
	pub left: Vec<(PieceId, String)>,
	/// What is to be done now.
	pub due: Vec<FollowUp>,
	/// What is to be done later.
	pub later: Vec<FollowUp>,
	/// The questions that are not settled.
	pub questions: Vec<Question>,
	/// Settled decisions that something still refers to, or that were settled
	/// since the last compaction.
	pub settled: Vec<Decision>,
	/// The standing approvals.
	pub approvals: Vec<Approval>,
	/// The decisions whose standing approval the person ended.
	pub ended: Vec<String>,
	/// The open flags.
	pub flags: Vec<Flag>,
	/// The notes.
	pub notes: Vec<Note>,
	/// What is still owed, whoever noted it.
	pub owed: Vec<Kept>,
	/// The points for pull requests of what has not landed.
	pub pr_points: Vec<Kept>,
	/// What is in force.
	pub settings: Settings,
	/// How much is open in the ledger, where that tells.
	pub counts: Option<ledger::Open>,
	/// The ledger's open tickets.
	pub tickets: Vec<ledger::Ticket>,
	/// The person's questions that wait for the agent, of the work here and of
	/// no topic.
	pub asked: Vec<ledger::Asked>,
	/// Which of the questions and tickets are of the work here.
	pub scope: Scope,
	/// The ledger's topic of each session that is in one, where that tells.
	pub topics: HashMap<String, String>,
	/// Why a part is missing, a line for each.
	pub troubles: Vec<String>,
	/// Whether the reviews could not be read this time.
	pub are_reviews_failing: bool,
	/// How many reviews are at work or have findings that wait, where they
	/// were read.
	pub open_reviews: Option<usize>,
}

/// After how many seconds without output it is said of a job.
const SILENT_AFTER: u64 = 5 * 60;

impl State {
	/// What a job in line waits for, in words.
	#[must_use]
	pub fn waits_for(&self, job: &Job) -> String {
		if self.left_line.contains(&job.id) {
			return "but its command has ended: its place is kept for up to 15 \
			        minutes, for the same command"
				.into();
		}
		crate::line::waits_for(job, &self.jobs, &self.settings)
	}

	/// That a job printed nothing for a while, `no output for 16 min`. Many are
	/// quiet for long and well; whoever knows the command can judge it.
	#[must_use]
	pub fn silence(&self, job: &Job) -> Option<String> {
		let mut there = self.computers.iter();
		if job.began_at.is_some()
			&& let Some(it) = there.find(|it| it.name == job.host)
			&& let Some((since, _)) = &it.silent
		{
			let stops = if job.stop_asked_at.is_some() {
				", is stopped once it does"
			} else {
				""
			};
			let since = since.label(self.now);
			return Some(format!("no answer from there since {since}{stops}"));
		}
		let since = self.now.seconds_since(*self.printed.get(&job.id)?);
		(since >= SILENT_AFTER)
			.then(|| format!("no output for {}", lasting(since)))
	}

	/// The piece that a reviewer looks at: the task it was given names its
	/// review.
	#[must_use]
	pub fn reviewed_by(&self, agent: &Agent) -> Option<PieceId> {
		let is_its = |look: &&PieceLook| {
			look.reviews.iter().any(|it| agent.task.contains(&it.id))
		};
		self.open.iter().find(is_its).map(|look| look.piece.id)
	}

	/// The commit on the main branch, or the last of its own, of a finished
	/// piece.
	#[must_use]
	pub fn wave(&self, name: &str) -> Option<&WaveLook> {
		self.waves.iter().find(|look| look.wave.name == name)
	}

	/// The workers from outside a chat that are watched on a piece, or, for
	/// `None`, on none.
	pub fn workers_on(
		&self,
		piece: Option<PieceId>,
	) -> impl Iterator<Item = &WorkerLook> {
		self.workers
			.iter()
			.filter(move |it| it.worker.piece == piece)
	}

	/// How far a piece is that goes through its steps by itself.
	#[must_use]
	pub fn flow(&self, piece: PieceId) -> Option<&Flow> {
		self.flows.iter().find(|it| it.piece == piece)
	}

	/// Whether a session is gone, or not known.
	#[must_use]
	pub fn is_gone(&self, id: &str) -> bool {
		self.sessions
			.iter()
			.find(|session| session.id == id)
			.is_none_or(|session| session.is_gone(self.now))
	}

	/// Whether a session's Claude Code runs, but nothing is heard of it.
	#[must_use]
	pub fn is_silent(&self, id: &str) -> bool {
		let mut all = self.sessions.iter();
		all.any(|session| session.id == id && session.is_silent(self.now))
	}
}

/// Whether the code of a piece is its own work, and not only what it began at
/// or was brought up to date with. A new file that git does not know is no
/// part of the code, and so makes it nobody's own.
fn has_own_code(
	grounds: &Grounds,
	piece: &Piece,
	standing: &Standing,
	code: &Code,
) -> bool {
	matches!(standing.stage, Stage::Landed(_))
		|| !grounds
			.main
			.iter()
			.chain([&piece.base])
			.filter_map(|commit| code::of_commit(&grounds.root, commit))
			.any(|other| other.tree == code.tree)
}

/// The reviews that are of a piece: of its branch or folder, or of the same
/// code, where that is its own work and was not reviewed on the branch of
/// another of the `open` pieces, as when it stands on that.
fn reviews_of<'a>(
	all: &[Review],
	grounds: &Grounds,
	(piece, standing, code): (&Piece, &Standing, Option<&Code>),
	open: impl IntoIterator<Item = &'a Piece>,
) -> Vec<Review> {
	let folder = standing.worktree.as_deref().map(crate::project::written);
	let others: Vec<&str> = open
		.into_iter()
		.filter(|other| other.id != piece.id && !other.is_finished())
		.map(|other| other.branch.as_str())
		.collect();
	// Asked of git only where a review has that code.
	let is_own = LazyCell::new(|| {
		code.is_some_and(|code| has_own_code(grounds, piece, standing, code))
	});
	let branch = piece.branch.as_str();
	let is_its = |review: &&Review| {
		let is_same_code = review.tree.is_some()
			&& review.tree.as_deref() == code.map(|code| code.tree.as_str())
			&& review
				.branch
				.as_deref()
				.is_none_or(|of| !others.contains(&of))
			&& *is_own;
		// Where the branch is known, it says more than the folder, in which
		// another may have been checked out since.
		match &review.branch {
			Some(of) => of == branch || is_same_code,
			None => folder.as_ref() == Some(&review.worktree) || is_same_code,
		}
	};
	let mut its: Vec<Review> = all.iter().filter(is_its).cloned().collect();
	its.sort_by(|one, other| other.id.cmp(&one.id));
	its
}

/// The code of a piece or a wave now: what is in its folder where that has
/// changes, else what its last commit has.
fn code_of(root: &Path, standing: &Standing) -> Option<Code> {
	match (&standing.worktree, &standing.tip) {
		(Some(folder), _) if standing.changes > 0 => code::tree(folder).ok(),
		(_, Some(tip)) => code::of_commit(root, tip),
		_ => None,
	}
}

/// Whose questions and tickets are of the work at hand: a project's ledger
/// holds those of every session there ever was, and old ones are easily taken
/// for the ones that matter now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scope {
	/// The sessions that coordinate, and those whose work they have by now;
	/// none where nobody does, and then everything counts.
	pub sessions: Vec<String>,
	/// The topics they are in; `None` where the ledger does not tell.
	pub topics: Option<Vec<String>>,
	/// Whether the ledger tells the topics of tickets.
	pub has_tickets: bool,
	/// Whether it is the work of one chat alone: what another asked is not of
	/// it then, though it were in the same topic.
	pub is_one_chat: bool,
	/// Until when what the chats raised whose work it took over is of it, by
	/// their IDs.
	pub until: Vec<(String, Moment)>,
}

impl Scope {
	/// Whether it leaves anything out.
	#[must_use]
	pub const fn is_known(&self) -> bool {
		!self.sessions.is_empty() && self.topics.is_some()
	}

	/// Whether something in this topic, raised by this session, belongs to it.
	fn has(&self, topic: Option<&String>, by: Option<&String>) -> bool {
		by.is_some_and(|by| self.sessions.contains(by))
			|| topic.is_some_and(|topic| {
				self.topics.as_ref().is_some_and(|all| all.contains(topic))
			})
	}

	/// Whether a chat whose work was taken over raised something at this time for
	/// itself: it had given its work away by then, and goes on.
	fn is_later(&self, by: &str, at: Moment) -> bool {
		self.until.iter().any(|(id, until)| id == by && at > *until)
	}

	/// Whether a question is of the work here, or holds a piece of it up.
	#[must_use]
	pub fn has_question(&self, question: &Question) -> bool {
		let decision = &question.decision;
		let topic = decision.topic.as_ref().filter(|_| !self.is_one_chat);
		let by = &decision.raised_by_session;
		let by = (!self.is_later(by, decision.raised_at)).then_some(by);
		!question.holds.is_empty() || self.has(topic, by)
	}

	/// The same of a ticket; all are where the ledger does not tell.
	#[must_use]
	pub fn has_ticket(&self, ticket: &ledger::Ticket) -> bool {
		let by = ticket.raised_by_session.as_ref().filter(|by| {
			!ticket.tracked_at.is_some_and(|at| self.is_later(by, at))
		});
		!self.has_tickets || self.has(ticket.topic.as_ref(), by)
	}

	/// Finds the topics of these sessions. A ledger that does not tell them has
	/// them only by what the sessions asked, of late or long ago.
	fn of(
		asker: &Asker,
		sessions: Vec<String>,
		found: &ledger::Found,
		now: Moment,
	) -> Self {
		/// How far back is looked for what a session asked: 90 days.
		const BACK_MS: i64 = 90 * 24 * 3_600_000;
		let has_tickets = found.chats.is_some();
		let topics = if let Some(chats) = &found.chats {
			let of = chats.iter().filter(|it| sessions.contains(&it.id));
			Some(of.filter_map(|it| it.topic.clone()).collect())
		} else if sessions.is_empty()
			|| found.decisions.iter().all(|it| it.settled.is_some())
		{
			None
		} else {
			let by = |all: &[Decision]| -> Option<Vec<String>> {
				let newest = |id: &String| {
					all.iter()
						.filter(|it| it.raised_by_session == *id)
						.max_by_key(|it| it.raised_at.0)
				};
				let own: Vec<_> = sessions.iter().filter_map(newest).collect();
				let topics = own.iter().filter_map(|it| it.topic.clone());
				(!own.is_empty()).then(|| topics.collect())
			};
			by(&found.decisions).or_else(|| {
				let since = Moment(now.0 - BACK_MS);
				let read =
					ledger::read(&asker.home, &asker.project, since, &[]);
				by(&read.read()?.decisions)
			})
		};
		Self {
			is_one_chat: false,
			sessions,
			topics,
			has_tickets,
			until: Vec::new(),
		}
	}
}

/// What was read from the other tools.
struct Links {
	/// The ledger's decisions.
	ledger: Link<ledger::Found>,
	/// The reviews.
	reviews: Link<Vec<Review>>,
}

/// Reads the other tools, at the same time.
fn links(
	asker: &Asker,
	settings: &Settings,
	since: Moment,
	named: &[String],
) -> Links {
	thread::scope(|scope| {
		let ledger = scope.spawn(|| {
			if settings.reads_ledger {
				ledger::read(&asker.home, &asker.project, since, named)
			} else {
				Link::Off
			}
		});
		let reviews = if settings.reads_reviews {
			reviews::read(&asker.home, &asker.project)
		} else {
			Link::Off
		};
		let gave_up = || Link::Failed("it could not be read".into());
		Links {
			ledger: ledger.join().unwrap_or_else(|_| gave_up()),
			reviews,
		}
	})
}

/// Something with its standing and its code.
type Stood<T> = (T, Standing, Option<Code>);

/// Works out where many things stand at the same time, as git is asked of each
/// several times.
fn stood<T: Send + Sync>(
	root: &Path,
	all: Vec<T>,
	stand: impl Fn(&T) -> Standing + Sync,
) -> Vec<Stood<T>> {
	/// How many are asked about at once.
	const AT_ONCE: usize = 8;
	let mut done = Vec::with_capacity(all.len());
	let mut all = all.into_iter().peekable();
	while all.peek().is_some() {
		let some: Vec<T> = all.by_ref().take(AT_ONCE).collect();
		let told: Vec<_> = thread::scope(|scope| {
			let asked: Vec<_> = some
				.iter()
				.map(|one| {
					let stand = &stand;
					scope.spawn(move || {
						let standing = stand(one);
						let code = code_of(root, &standing);
						(standing, code)
					})
				})
				.collect();
			asked
				.into_iter()
				.map(|one| one.join().expect("looking does not panic"))
				.collect()
		});
		done.extend(
			some.into_iter()
				.zip(told)
				.map(|(one, (standing, code))| (one, standing, code)),
		);
	}
	done
}

/// Records what git shows as landed and the record does not know yet, with
/// what is to be done after it and a line on its reviews.
fn record_landings(
	store: &mut Store,
	asker: &Asker,
	settings: &Settings,
	grounds: &Grounds,
	pieces: &[Stood<Piece>],
	waves: &[Stood<Wave>],
	reviews: &[Review],
) -> Result<bool> {
	let mut landings = Vec::new();
	for (piece, standing, code) in pieces {
		if let (Stage::Landed(landing), None) = (&standing.stage, &piece.landed)
		{
			let its = reviews_of(
				reviews,
				grounds,
				(piece, standing, code.as_ref()),
				pieces.iter().map(|(piece, ..)| piece),
			);
			landings.push((
				Subject::Piece(piece.id),
				piece.session.as_str(),
				piece.wave.is_none(),
				landing,
				standing.tip.as_deref(),
				its,
			));
		}
	}
	for (wave, standing, _) in waves {
		if let (Stage::Landed(landing), None) = (&standing.stage, &wave.landed)
		{
			landings.push((
				Subject::Wave(wave.name.clone()),
				wave.session.as_str(),
				true,
				landing,
				standing.tip.as_deref(),
				Vec::new(),
			));
		}
	}
	let seen = own_commits(pieces, waves);
	if landings.is_empty() && seen.is_empty() {
		return Ok(false);
	}
	let is_new = !landings.is_empty();
	let project = &asker.project;
	let write = store.write()?;
	for (subject, commit) in seen {
		piece::saw(&write, project, &subject, commit)?;
	}
	for (subject, session, has_follow_ups, landing, tip, its) in landings {
		if !piece::land(&write, project, &subject, landing, tip)? {
			continue;
		}
		if has_follow_ups {
			after_landing(
				&write, project, session, &subject, settings, asker.now,
			)?;
		}
		if let Subject::Piece(id) = subject {
			keep_reviews(&write, project, id, &its)?;
			let left = pieces.iter().find(|(piece, ..)| piece.id == id);
			if let Some((_, standing, _)) = left
				&& standing.changes > 0
				&& let Some(folder) = &standing.worktree
			{
				let what = format!(
					"{id} landed, and {} in {} not committed: see whether \
					 anything of it is still wanted",
					match standing.changes {
						1 => "1 file is".to_owned(),
						count => format!("{count} files are"),
					},
					folder.display()
				);
				follow::add(
					&write,
					(project, session),
					Some(id),
					&what,
					&Due::Now,
					asker.now,
				)?;
			}
		}
	}
	write.commit()?;
	Ok(is_new)
}

/// The last commits of open work that the record has not seen. One that
/// several pieces are at is the work of none in particular: a piece may only
/// have been brought up to another that it goes on from.
fn own_commits<'a>(
	pieces: &'a [Stood<Piece>],
	waves: &'a [Stood<Wave>],
) -> Vec<(Subject, &'a str)> {
	let mut seen = Vec::new();
	for (piece, standing, _) in pieces {
		let is_shared = |tip: &String| {
			pieces.iter().any(|(other, stands, _)| {
				other.id != piece.id
					&& !other.is_finished()
					&& stands.tip.as_ref() == Some(tip)
			})
		};
		if let Some(tip) = &standing.own_tip
			&& !piece.is_finished()
			&& piece.last_commit.as_ref() != Some(tip)
			&& !is_shared(tip)
		{
			seen.push((Subject::Piece(piece.id), tip.as_str()));
		}
	}
	for (wave, standing, _) in waves {
		if let Some(tip) = &standing.own_tip
			&& wave.landed.is_none()
			&& wave.dropped.is_none()
			&& wave.last_commit.as_ref() != Some(tip)
		{
			seen.push((Subject::Wave(wave.name.clone()), tip.as_str()));
		}
	}
	seen
}

/// Adds what the person has set to be done after every landing.
pub(crate) fn after_landing(
	write: &Connection,
	project: &str,
	session: &str,
	subject: &Subject,
	settings: &Settings,
	now: Moment,
) -> Result<()> {
	let piece = subject.parts().0;
	for what in &settings.after_landing {
		let what = format!("{subject} landed: {what}");
		follow::add(write, (project, session), piece, &what, &Due::Now, now)?;
	}
	Ok(())
}

/// Keeps a line on each review of a piece that landed: by default a review goes
/// with its worktree.
fn keep_reviews(
	write: &Connection,
	project: &str,
	piece: PieceId,
	reviews: &[Review],
) -> Result<()> {
	for review in reviews {
		let facts = serde_json::to_string(review).unwrap_or_default();
		write.execute(
			"INSERT OR REPLACE INTO reviews_kept (project, piece, review, facts)
			 VALUES (?1, ?2, ?3, ?4)",
			rusqlite::params![project, piece.0, review.id, facts],
		)?;
	}
	Ok(())
}

/// The reviews that were kept with a piece, the newest first.
fn kept_reviews(
	read: &Connection,
	project: &str,
	piece: PieceId,
) -> Result<Vec<Review>> {
	let mut asked = read.prepare_cached(
		"SELECT facts FROM reviews_kept WHERE project = ?1 AND piece = ?2
		 ORDER BY review DESC",
	)?;
	let rows = asked.query_map(rusqlite::params![project, piece.0], |row| {
		row.get::<_, String>(0)
	})?;
	let mut reviews = Vec::new();
	for row in rows {
		reviews.extend(serde_json::from_str::<Review>(&row?).ok());
	}
	Ok(reviews)
}

/// The tables and links that the pieces are judged by.
struct Judge<'a> {
	/// The record.
	read: &'a Connection,
	/// The project.
	project: &'a str,
	/// The main checkout, with the tips of the main branch.
	grounds: &'a Grounds,
	/// What is in force.
	settings: &'a Settings,
	/// The pieces that are open.
	pieces: &'a [Piece],
	/// All reviews there are.
	reviews: &'a [Review],
	/// All jobs that run or wait.
	open: &'a [Job],
}

impl Judge<'_> {
	/// The jobs of a piece or wave that are open.
	fn open_of(&self, subject: &Subject) -> Vec<Job> {
		self.open
			.iter()
			.filter(|job| {
				job.project == self.project
					&& job.subject.as_ref() == Some(subject)
			})
			.cloned()
			.collect()
	}

	/// A wave with how its full checks stand.
	fn wave(&self, (wave, standing, code): Stood<Wave>) -> Result<WaveLook> {
		let subject = Subject::Wave(wave.name.clone());
		let evidence = Evidence {
			root: &self.grounds.root,
			code: code.as_ref(),
			base: &wave.base,
			main: &self.grounds.main,
			ended: &job::ended(self.read, self.project, &subject)?,
			open: &self.open_of(&subject),
			reviews: &[],
			holds: &outcome::holds(self.read, self.project, &subject)?,
			folder: standing.worktree.as_deref(),
			quick_ignore: &self.settings.quick_ignore,
			quick_parts: &self.settings.quick_parts,
			own_steps: &self.settings.own_steps,
			reports: &[],
			agents: &[],
		};
		let full =
			evidence.step(&crate::kind::Step::Full, &self.settings.full_parts);
		let quick = evidence.step(&crate::kind::Step::Quick, &[]);
		Ok(WaveLook {
			wave,
			standing,
			full,
			lacking: landing::of(self.read, self.project, &subject)?,
			quick: (quick.state != outcome::StepState::Missing)
				.then_some(quick),
		})
	}

	/// A piece with how its steps stand.
	fn piece(
		&self,
		(piece, standing, code): Stood<Piece>,
		agents: Vec<Agent>,
		waves: &[WaveLook],
	) -> Result<PieceLook> {
		let subject = Subject::Piece(piece.id);
		let mut its = reviews_of(
			self.reviews,
			self.grounds,
			(&piece, &standing, code.as_ref()),
			self.pieces,
		);
		for kept in kept_reviews(self.read, self.project, piece.id)? {
			if !its.iter().any(|review| review.id == kept.id) {
				its.push(kept);
			}
		}
		let evidence = Evidence {
			root: &self.grounds.root,
			code: code.as_ref(),
			base: &piece.base,
			main: &self.grounds.main,
			ended: &job::ended(self.read, self.project, &subject)?,
			open: &self.open_of(&subject),
			reviews: &its,
			holds: &outcome::holds(self.read, self.project, &subject)?,
			folder: standing.worktree.as_deref(),
			quick_ignore: &self.settings.quick_ignore,
			quick_parts: &self.settings.quick_parts,
			own_steps: &self.settings.own_steps,
			reports: &outcome::reports(self.read, self.project, piece.id)?,
			agents: &agents,
		};
		let mut steps = evidence.steps(
			&piece,
			self.settings.steps_of(&piece.kind),
			&self.settings.full_parts,
			None,
		);
		// What it passed is known no more, which is not that it did not.
		if piece.cleaned_at.is_some() {
			steps.clear();
		}
		let wave = piece
			.wave
			.as_ref()
			.and_then(|name| waves.iter().find(|look| look.wave.name == *name));
		let not_in_wave = match (wave, &standing.tip) {
			(Some(wave), Some(tip)) if !piece.is_finished() => wave
				.standing
				.tip
				.as_ref()
				.map_or(0, |wave| git::ahead(&self.grounds.root, wave, tip)),
			_ => 0,
		};
		if let Some(wave) = wave {
			for line in &mut steps {
				if matches!(line.state, outcome::StepState::LeftOut(_)) {
					continue;
				}
				if line.step == crate::kind::Step::Full {
					*line = wave.full.clone();
				}
				// What passes with all of it in the wave passes with it.
				if line.step == crate::kind::Step::Quick
					&& not_in_wave == 0
					&& standing.changes == 0
					&& let Some(quick) = &wave.quick
					&& quick.state == outcome::StepState::Passed
				{
					*line = quick.clone();
				}
			}
		}
		let may_hold_a_fault = match &standing.worktree {
			Some(folder) if !piece.is_finished() => {
				let folder = crate::project::written(folder);
				let on_disk = (standing.changes > 0).then_some(code.as_ref());
				outcome::may_hold_a_fault(
					self.read,
					&folder,
					on_disk.unwrap_or(code.as_ref()),
				)?
			}
			_ => false,
		};
		Ok(PieceLook {
			piece,
			standing,
			agents,
			steps,
			reviews: its,
			not_in_wave,
			lacking: landing::of(self.read, self.project, &subject)?,
			may_hold_a_fault,
		})
	}
}

/// Of which finished work all is looked up, which takes asking git. Of the rest
/// only what the record has is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whole {
	/// Of none, and nothing of the plan: only what git and the record show.
	Landings,
	/// Of none.
	None,
	/// Of this piece.
	One(PieceId),
	/// Of all that the person has not retired.
	All,
}

/// What was looked up of finished work, for whoever looks again and again: it
/// changes only with what the record or the reviews have of it.
#[derive(Debug, Default)]
pub struct Memory {
	/// The pieces, each with all that it was made from.
	pieces: HashMap<PieceId, (String, PieceLook)>,
	/// The waves.
	waves: HashMap<String, (String, WaveLook)>,
	/// The project's beads.
	pub(crate) kept: crate::plan_page::Kept,
}

impl Judge<'_> {
	/// What the results of something are made from, as one text to compare.
	fn grounds_of(&self, subject: &Subject) -> Result<String> {
		let ended = job::ended(self.read, self.project, subject)?;
		let ended: Vec<i64> = ended.iter().map(|job| job.id).collect();
		let holds = outcome::holds(self.read, self.project, subject)?;
		let set = (
			&self.settings.steps,
			&self.settings.full_parts,
			&self.settings.quick_parts,
			&self.settings.own_steps,
		);
		let reports = match subject {
			Subject::Piece(id) => {
				outcome::reports(self.read, self.project, *id)?
			}
			Subject::Wave(_) => Vec::new(),
		};
		let lacks = landing::of(self.read, self.project, subject)?;
		Ok(format!("{ended:?} {holds:?} {set:?} {lacks:?} {reports:?}"))
	}

	/// A wave that is finished. It is looked up whole too where a piece in it is
	/// looked at, which goes by the wave's results.
	fn finished_wave(
		&self,
		wave: Wave,
		grounds: &Grounds,
		(whole, is_used): (Whole, bool),
		memory: &mut Memory,
	) -> Result<WaveLook> {
		let is_shown = whole == Whole::All && wave.retired_at.is_none();
		if !is_shown && !is_used {
			let known = (&wave.landed, &wave.dropped, &wave.last_commit);
			return Ok(WaveLook {
				standing: Standing::finished(known),
				full: StepLine::whole(
					crate::kind::Step::Full,
					outcome::StepState::Missing,
				),
				quick: None,
				lacking: None,
				wave,
			});
		}
		let subject = Subject::Wave(wave.name.clone());
		let made_from = format!("{wave:?} {}", self.grounds_of(&subject)?);
		if let Some((before, look)) = memory.waves.get(&wave.name)
			&& *before == made_from
		{
			return Ok(look.clone());
		}
		let standing = grounds.wave(&wave, Moment::now());
		let code = code_of(&self.grounds.root, &standing);
		let look = self.wave((wave, standing, code))?;
		memory
			.waves
			.insert(look.wave.name.clone(), (made_from, look.clone()));
		Ok(look)
	}

	/// The pieces that are finished, in the order they are given.
	fn finished(
		&self,
		pieces: Vec<Piece>,
		grounds: &Grounds,
		waves: &[WaveLook],
		whole: Whole,
		memory: &mut Memory,
	) -> Result<Vec<PieceLook>> {
		let ids: Vec<PieceId> = pieces.iter().map(|piece| piece.id).collect();
		let mut looks: HashMap<PieceId, PieceLook> = HashMap::new();
		let mut anew = Vec::new();
		let mut made_from: HashMap<PieceId, String> = HashMap::new();
		for piece in pieces {
			if whole != Whole::All && whole != Whole::One(piece.id) {
				let known = (&piece.landed, &piece.dropped, &piece.last_commit);
				looks.insert(
					piece.id,
					PieceLook {
						standing: Standing::finished(known),
						reviews: kept_reviews(
							self.read,
							self.project,
							piece.id,
						)?,
						piece,
						agents: Vec::new(),
						steps: Vec::new(),
						not_in_wave: 0,
						lacking: None,
						may_hold_a_fault: false,
					},
				);
				continue;
			}
			let before = memory.pieces.get(&piece.id);
			let is_its = |review: &&Review| {
				review.branch.as_ref() == Some(&piece.branch)
					|| piece.worktree.as_ref() == Some(&review.worktree)
					|| before.is_some_and(|(_, look)| {
						look.reviews.iter().any(|it| it.id == review.id)
					})
			};
			let reviews: Vec<&Review> =
				self.reviews.iter().filter(is_its).collect();
			let full = piece.wave.as_ref().and_then(|name| {
				waves.iter().find(|look| look.wave.name == *name)
			});
			let now = format!(
				"{piece:?} {reviews:?} {:?} {}",
				full.map(|look| (&look.full, &look.quick)),
				self.grounds_of(&Subject::Piece(piece.id))?
			);
			match before {
				Some((before, look)) if *before == now => {
					looks.insert(piece.id, look.clone());
				}
				_ => {
					made_from.insert(piece.id, now);
					anew.push(piece);
				}
			}
		}
		let stands = |piece: &Piece| grounds.piece(piece, false, Moment::now());
		for stood in stood(&self.grounds.root, anew, stands) {
			let id = stood.0.id;
			let look = self.piece(stood, Vec::new(), waves)?;
			let from = made_from.remove(&id).unwrap_or_default();
			memory.pieces.insert(id, (from, look.clone()));
			looks.insert(id, look);
		}
		Ok(ids.iter().filter_map(|id| looks.remove(id)).collect())
	}
}

impl Judge<'_> {
	/// What each landing lacked that nobody has judged yet, in words, and the
	/// reviews of it. Of a piece only where the reviews could be read: it is
	/// judged once, and one that is there would be missing for good.
	fn landings(
		&self,
		grounds: &Grounds,
		waves: &[WaveLook],
		has_reviews: bool,
		memory: &mut Memory,
	) -> Result<Vec<Judged>> {
		let mut all = Vec::new();
		for (id, subject) in landing::unjudged(self.read, self.project)? {
			let judged = match subject {
				Subject::Piece(_) if !has_reviews => continue,
				Subject::Piece(piece_id) => {
					let piece = piece::find(self.read, self.project, piece_id)?;
					let is_in_wave = piece.wave.is_some();
					let one = Whole::One(piece_id);
					let looks = self.finished(
						vec![piece],
						grounds,
						waves,
						one,
						memory,
					)?;
					let Some(look) = looks.into_iter().next() else {
						continue;
					};
					Judged {
						id,
						lacks: landing::lacking(&look.steps, is_in_wave),
						reviews: Some((piece_id, look.reviews)),
					}
				}
				Subject::Wave(name) => {
					let wave =
						piece::find_wave(self.read, self.project, &name)?;
					let used = (Whole::None, true);
					let look =
						self.finished_wave(wave, grounds, used, memory)?;
					Judged {
						id,
						lacks: landing::lacking(&[look.full], false),
						reviews: None,
					}
				}
			};
			all.push(judged);
		}
		Ok(all)
	}
}

/// A landing that was judged.
struct Judged {
	/// Its number.
	id: i64,
	/// What it lacked, in words.
	lacks: String,
	/// Its piece, where it is one's, and the reviews of that, to be kept.
	reviews: Option<(PieceId, Vec<Review>)>,
}

/// The finished waves that a look goes by: those with a piece that is open, that
/// is asked for, or whose landing nobody has judged yet.
fn waves_used(
	read: &Connection,
	project: &str,
	open: &[Stood<Piece>],
	whole: Whole,
) -> Result<BTreeSet<String>> {
	let mut all: BTreeSet<String> = open
		.iter()
		.filter_map(|(piece, ..)| piece.wave.clone())
		.collect();
	let asked = match whole {
		Whole::One(id) => Some(id),
		_ => None,
	};
	let landed = landing::unjudged(read, project)?;
	let landed = landed.into_iter().filter_map(|(_, it)| it.parts().0);
	for id in landed.chain(asked) {
		// One that is not there is told of elsewhere.
		all.extend(piece::find(read, project, id).ok().and_then(|it| it.wave));
	}
	Ok(all)
}

/// Keeps of which open pieces the files are as committed after the last `break`
/// job in their worktree. Only a look sees that somebody took a fault out by
/// hand, and the next work there would hide it again.
fn keep_whole(
	store: &mut Store,
	pieces: &[Stood<Piece>],
	now: Moment,
) -> Result<()> {
	let mut whole = Vec::new();
	for (piece, standing, _) in pieces {
		// Only where there seem to be no changes, which spares a look at git.
		if let Some(folder) = &standing.worktree
			&& standing.changes == 0
		{
			let folder = crate::project::written(folder);
			let found = outcome::whole_since(store.read(), &folder, now)?;
			whole.extend(found.map(|what| (&piece.session, what)));
		}
	}
	if whole.is_empty() {
		return Ok(());
	}
	let write = store.write()?;
	for (session, what) in whole {
		// Two looks may see it at once.
		write.execute(
			"INSERT OR IGNORE INTO told (session, what) VALUES (?1, ?2)",
			[session, &what],
		)?;
	}
	write.commit()?;
	Ok(())
}

/// Looks at a project's work.
///
/// # Errors
/// That the record could not be read or written.
pub fn look(
	store: &mut Store,
	asker: &Asker,
	whole: Whole,
	memory: &mut Memory,
) -> Result<State> {
	let (project, now) = (&asker.project, asker.now);
	let root = Path::new(project);
	let settings = Settings::of(&asker.home, root);
	let me = match &asker.session {
		Some(id) => session::find(store.read(), id)?,
		None => None,
	};
	let since = me
		.as_ref()
		.and_then(|me| me.compacted_at)
		.or_else(|| me.as_ref().map(|me| me.began_at))
		.unwrap_or(now);
	let named = referred(store.read(), project)?;
	let grounds = Grounds::of(project);
	let sessions = session::all(store.read(), &asker.home, project, now)?;
	let agents = agent::open(store.read(), project)?;
	let workers = worker::look(store, (&asker.home, project), now)?;
	let is_there = |agent: &&Agent| {
		sessions
			.iter()
			.any(|it| it.id == agent.session && !it.is_gone(now))
	};
	let at_work: Vec<PieceId> = agents
		.iter()
		.filter(is_there)
		.filter_map(|agent| agent.piece)
		.chain(workers.iter().filter_map(|it| it.piece))
		.collect();
	let flags = flag::open(store.read(), project)?;
	let open_waves = |store: &Store| -> Result<Vec<Wave>> {
		let mut all = piece::waves(store.read(), project)?;
		all.retain(|wave| wave.landed.is_none() && wave.dropped.is_none());
		Ok(all)
	};
	let stand_all = |pieces: Vec<Piece>, waves: Vec<Wave>| {
		let pieces = stood(root, pieces, |piece: &Piece| {
			grounds.piece(piece, at_work.contains(&piece.id), now)
		});
		(
			pieces,
			stood(root, waves, |wave: &Wave| grounds.wave(wave, now)),
		)
	};
	let pieces = piece::all(store.read(), project, Which::Open)?;
	let waves = open_waves(store)?;
	let (links, (mut stood_pieces, mut stood_waves)) = thread::scope(|scope| {
		let links = scope.spawn(|| links(asker, &settings, since, &named));
		let stood = stand_all(pieces, waves);
		(links.join().expect("reading does not panic"), stood)
	});
	let reviews = links.reviews.read().cloned().unwrap_or_default();
	if record_landings(
		store,
		asker,
		&settings,
		&grounds,
		&stood_pieces,
		&stood_waves,
		&reviews,
	)? {
		let pieces = piece::all(store.read(), project, Which::Open)?;
		let waves = open_waves(store)?;
		(stood_pieces, stood_waves) = stand_all(pieces, waves);
	}
	keep_whole(store, &stood_pieces, now)?;
	let whose = (&*asker.home, &**project);
	let workers = worker::with_latest(store.read(), whose, workers)?;
	let jobs = job::open(store.read())?;
	let open_pieces: Vec<Piece> = stood_pieces
		.iter()
		.map(|(piece, ..)| piece.clone())
		.collect();
	let judge = Judge {
		read: store.read(),
		project,
		grounds: &grounds,
		settings: &settings,
		pieces: &open_pieces,
		reviews: &reviews,
		open: &jobs,
	};
	let mut waves = stood_waves
		.into_iter()
		.map(|wave| judge.wave(wave))
		.collect::<Result<Vec<_>>>()?;
	// Before the pieces, of which some may still be open in a wave that landed.
	let used = waves_used(store.read(), project, &stood_pieces, whole)?;
	for wave in piece::waves(store.read(), project)? {
		if wave.landed.is_some() || wave.dropped.is_some() {
			let is_used = used.contains(&wave.name);
			waves.push(judge.finished_wave(
				wave,
				&grounds,
				(whole, is_used),
				memory,
			)?);
		}
	}
	let mut open = Vec::new();
	for stood in stood_pieces {
		let its = agents
			.iter()
			.filter(is_there)
			.filter(|agent| agent.piece == Some(stood.0.id))
			.cloned()
			.collect();
		open.push(judge.piece(stood, its, &waves)?);
	}
	let mut pieces = piece::all(store.read(), project, Which::Finished)?;
	let done = pieces.len();
	pieces.retain(|piece| {
		piece.retired_at.is_none()
			|| flags.iter().any(|flag| flag.piece == piece.id)
			|| whole == Whole::One(piece.id)
	});
	let finished = judge.finished(pieces, &grounds, &waves, whole, memory)?;
	let has_reviews =
		!matches!(links.reviews, Link::Failed(_) | Link::NeedsUpdate);
	let landings = judge.landings(&grounds, &waves, has_reviews, memory)?;
	if !landings.is_empty() {
		let write = store.write()?;
		for it in landings {
			landing::judged(&write, it.id, &it.lacks)?;
			// They may not have been known yet when it landed.
			if let Some((piece, its)) = it.reviews {
				keep_reviews(&write, project, piece, &its)?;
			}
		}
		write.commit()?;
	}
	let formers = match &me {
		Some(me) => session::formers(store.read(), &me.id)?,
		None => Vec::new(),
	};
	let mut at_hand: Vec<String> = me.iter().map(|it| it.id.clone()).collect();
	at_hand.extend(formers.iter().cloned());
	if me.is_none() {
		for one in &sessions {
			if session::orchestrates(store.read(), &one.id)? {
				at_hand.push(one.id.clone());
				at_hand.extend(session::formers(store.read(), &one.id)?);
			}
		}
	}
	let whose = (&*asker.home, &*asker.project);
	// Not of those whose work went on: what they began since is their own. Who
	// asks for nothing whole does not go by it, and it takes the tracker.
	let mut mine: Vec<String> = at_hand
		.iter()
		.filter(|id| !formers.contains(id) || me.is_none())
		.cloned()
		.collect();
	// The person's view shows the plan that was made last, and not that of
	// whichever chat was heard of last, which changes with every sign of life.
	if me.is_none() {
		let plans = crate::plan::all_open(store.read())?;
		mine.sort_by_key(|id| {
			let is_its = |it: &crate::plan::Kept| {
				it.owner == *id && it.project == asker.project
			};
			plans.iter().position(is_its).unwrap_or(usize::MAX)
		});
	}
	let planned = if whole == Whole::Landings {
		None
	} else {
		crate::plan_page::look(
			store.read(),
			whose,
			&mine,
			now,
			&mut memory.kept,
		)?
	};
	if whole != Whole::Landings && settings.reads_ledger {
		let kept = &mut memory.kept;
		crate::plan_page::show_on_questions(store.read(), whose, now, kept);
	}
	let (plan, mut plan_troubles) = planned.unzip();
	if let (Some(plan), Some(all)) = (&plan, &mut plan_troubles) {
		let id = plan.plan.id;
		all.extend(crate::plan_page::not_shown(store.read(), project, id)?);
	}
	let from_ledger = links.ledger.read().cloned().unwrap_or_default();
	let scope = Scope::of(asker, at_hand, &from_ledger, now);
	let topics = from_ledger.chats.iter().flatten();
	let topics = topics
		.filter_map(|it| Some((it.id.clone(), it.topic.clone()?)))
		.collect();
	let ledger::Found {
		decisions,
		tickets,
		open: counts,
		questions: mut asked,
		..
	} = from_ledger;
	asked.retain(|one| {
		let topic = one.topic.as_ref();
		!scope.is_known() || topic.is_none() || scope.has(topic, None)
	});
	let (due, later) = follow_ups(store.read(), project, &decisions, now)?;
	let holds = |id: &str| -> Vec<PieceId> {
		open.iter()
			.filter(|look| look.piece.waits_for.iter().any(|it| it == id))
			.map(|look| look.piece.id)
			.collect()
	};
	let (settled, unsettled): (Vec<_>, Vec<_>) =
		decisions.into_iter().partition(|it| it.settled.is_some());
	let mut troubles = settings.mistakes.clone();
	troubles.extend(plan_troubles.into_iter().flatten());
	troubles.extend(links.ledger.trouble("the ledger is", "/ledger-terminal"));
	troubles
		.extend(links.reviews.trouble("the reviews are", "/review-terminal"));
	let now_on = if whole == Whole::Landings {
		Vec::new()
	} else {
		let known = (plan.as_ref(), &*agents, &*workers);
		crate::now::all(store.read(), project, &sessions, known, now)?
	};
	let every = piece::all(store.read(), project, Which::All)?;
	let mut approvals = approval::standing(store.read(), project)?;
	for one in &mut approvals {
		one.weigh(&every, plan.as_ref());
	}
	let mut left = Vec::new();
	for look in open.iter().filter(|it| it.agents.is_empty()) {
		let id = look.piece.id;
		let on = Subject::Piece(id);
		let notes = agent_notes::on(store.read(), project, &on)?;
		if let Some(newest) = agent_notes::standing(&notes, &[]).first() {
			left.push((id, newest.head(now)));
		}
	}
	Ok(State {
		now,
		left,
		now_on,
		project: project.clone(),
		handed: crate::handover::under_way(store.read())?,
		left_line: crate::line::left(&jobs),
		computers: crate::computer::seen(store.read())?,
		printed: jobs
			.iter()
			.filter_map(|job| Some((job.id, job.printed_at()?)))
			.collect(),
		plan,
		limits: crate::limits::known(&asker.home, now),
		costs: crate::costs::known(store.read(), &asker.home, project, now)?,
		is_followed: match &me {
			Some(me) => session::orchestrates(store.read(), &me.id)?,
			None => true,
		},
		formers,
		session: me,
		sessions,
		questions: unsettled
			.into_iter()
			.map(|decision| Question {
				holds: holds(&decision.id),
				decision,
			})
			.collect(),
		open,
		finished,
		done,
		waves,
		jobs,
		agents,
		workers,
		flows: crate::flow::all(store.read(), project)?,
		unfinished: agent::unfinished(store.read(), project)?,
		due,
		later,
		settled,
		approvals,
		ended: approval::ended(store.read(), project)?,
		flags,
		notes: follow::notes(store.read(), project)?,
		owed: notes::owed(store.read(), project)?,
		pr_points: notes::open_points(store.read(), project)?,
		settings,
		counts,
		tickets,
		asked,
		scope,
		topics,
		troubles,
		are_reviews_failing: matches!(links.reviews, Link::Failed(_)),
		open_reviews: links
			.reviews
			.read()
			.map(|all| all.iter().filter(|it| it.is_open()).count()),
	})
}

/// The decisions that open work refers to, by their IDs.
fn referred(read: &Connection, project: &str) -> Result<Vec<String>> {
	let mut ids: Vec<String> = piece::all(read, project, Which::Open)?
		.into_iter()
		.flat_map(|piece| piece.waits_for)
		.collect();
	for follow_up in follow::open(read, project)? {
		if let Due::Settled(id) = follow_up.due {
			ids.push(id);
		}
	}
	ids.sort();
	ids.dedup();
	Ok(ids)
}

/// What is to be done now, and what later.
fn follow_ups(
	read: &Connection,
	project: &str,
	decisions: &[Decision],
	now: Moment,
) -> Result<(Vec<FollowUp>, Vec<FollowUp>)> {
	let mut landed: HashMap<String, bool> = HashMap::new();
	for piece in piece::all(read, project, Which::Finished)? {
		landed.insert(piece.id.to_string(), piece.landed.is_some());
	}
	let waves = piece::waves(read, project)?;
	let has_landed = |subject: &Subject| match subject {
		Subject::Piece(id) => landed.get(&id.to_string()) == Some(&true),
		Subject::Wave(name) => waves
			.iter()
			.any(|wave| wave.name == *name && wave.landed.is_some()),
	};
	let is_settled =
		|id: &str| decisions.iter().any(|it| it.id == id && it.is_decided());
	let all = follow::open(read, project)?;
	Ok(all
		.into_iter()
		.partition(|it| follow::is_due(&it.due, now, has_landed, is_settled)))
}
