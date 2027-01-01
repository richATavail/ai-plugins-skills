//! What the view shows, looked up away from the person's keys: asking git of
//! every piece takes a while, and a key must never wait for it.

use std::{
	collections::HashMap,
	fs,
	path::{Path, PathBuf},
	sync::mpsc::{
		Receiver, RecvTimeoutError, Sender, TryRecvError, channel, sync_channel,
	},
	thread,
	time::{Duration, Instant},
};

use rusqlite::{Connection, OptionalExtension, params};
use tool_screen::settings::Listing;

use super::{
	control::Round,
	load::{Load, Scale},
	painting,
	shown::{self, Alone},
	trees::{Looking, Seen},
};
use crate::{
	agent_notes::{self, AgentNote},
	cleanup::{self, Age},
	costs, flow,
	happened::{self, Event},
	install,
	job::{self, Job},
	line,
	link::{
		Link,
		tickets::{self, Ticket},
	},
	listing,
	piece::{self, Piece, PieceId, Subject, Which},
	plan::{self, Listed, Look, Plan, PlanId},
	plan_page,
	runner::processes,
	session::{self, Session},
	settings::GB,
	spent::{
		self, Progress,
		sums::{self, Spending},
	},
	state::{self, Asker, Memory, State, Whole},
	store::Store,
	text::Moment,
	trouble::Result,
};

/// For how long the files of chats are read at once while their cost is shown,
/// and for how long while the board is.
const READS: [Duration; 2] =
	[Duration::from_secs(1), Duration::from_millis(200)];

/// How often it is looked by itself.
const EVERY: Duration = Duration::from_secs(2);

/// The longest pause after a look that took long, unless that took longer
/// itself: a computer that was busy for a moment is not to leave the person with
/// an old page.
const AT_MOST: Duration = Duration::from_secs(6);

/// How long to pause after a look that took so long: where looking takes long, it
/// is done less often.
fn pause_after(took: Duration) -> Duration {
	EVERY.max((took * 5).min(AT_MOST)).max(took)
}

/// When it is looked again while somebody waits for what is asked beside it.
const SOON: Duration = Duration::from_millis(300);

/// For how long the titles of tickets are taken as they were.
const TICKETS_FOR: Duration = Duration::from_secs(60);

/// How long the use of the cores is measured before it is first shown.
const MEASURED: Duration = Duration::from_millis(300);

/// How many events are shown.
const EVENTS: usize = 300;

/// A session with how much of its work is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Working {
	/// The session.
	pub(crate) session: Session,
	/// How many pieces and waves of its are open.
	pub(crate) open: usize,
	/// Whether it coordinates work.
	pub(crate) has_work: bool,
	/// What else of its is open, by which it does though it has no piece.
	pub(crate) other: Vec<String>,
}

/// Another project with a record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Project {
	/// Its folder.
	pub(crate) root: String,
	/// How many of its pieces are open.
	pub(crate) open: usize,
	/// How many finished ones the person has not acknowledged.
	pub(crate) finished: usize,
}

/// All that the view shows.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Found {
	/// The state of the project's work.
	pub(crate) state: State,
	/// The same of one chat alone, once that is wanted.
	pub(crate) of_chat: Option<Box<Self>>,
	/// The chat that this is of alone; `None` where it is of all.
	pub(crate) alone: Option<Alone>,
	/// The names of the chats that coordinate work, by ID, where there are
	/// several.
	pub(crate) names: HashMap<String, String>,
	/// How many more open plans the project has than the one at hand.
	pub(crate) other_plans: usize,
	/// The session whose plan is looked at.
	pub(crate) planner: Option<String>,
	/// What the person retired, the newest first.
	pub(crate) retired: Vec<Piece>,
	/// What happened, the newest first.
	pub(crate) events: Vec<Event>,
	/// The sessions, those heard of last first.
	pub(crate) sessions: Vec<Working>,
	/// Every project there is a record of.
	pub(crate) projects: Vec<Project>,
	/// How long running jobs took the last time, in seconds.
	pub(crate) usual: HashMap<i64, u64>,
	/// When the person last left the view of this project.
	pub(crate) left_at: Option<Moment>,
	/// The jobs that ended of the piece that is shown, and of its wave, the
	/// newest first.
	pub(crate) ended: Vec<Job>,
	/// What the agents of the piece that is shown left, the newest first.
	pub(crate) agent_notes: Vec<AgentNote>,
	/// The piece of which these are.
	pub(crate) shows: Option<PieceId>,
	/// Titles of the tickets of the piece that is shown.
	pub(crate) tickets: Vec<Ticket>,
	/// The plan that the person looks at: the one they picked, else that of the
	/// work at hand.
	pub(crate) plan: Option<Look>,
	/// Every plan of the project, once their list is wanted, each open one with
	/// how many of its rows are done, of how many.
	pub(crate) plans: Option<Vec<OnePlan>>,
	/// Everything on each row of that plan, by its number.
	pub(crate) plan_rows: HashMap<u32, String>,
	/// How much memory the jobs may share, in bytes.
	pub(crate) share: u64,
	/// What can be deleted of finished work, once that is asked for.
	pub(crate) cleanup: Option<cleanup::Look>,
	/// How large the record is, and all logs, in bytes.
	pub(crate) sizes: (u64, u64),
	/// What the computer is busy with, once that is asked for and measured.
	pub(crate) load: Option<Load>,
	/// What was used in the month that is wanted, or why that is not known;
	/// `None` until it is asked for.
	pub(crate) spending: Option<std::result::Result<Spending, String>>,
	/// The version of a newer foreman that stands in this one's place, once
	/// the help is open.
	pub(crate) newer: Option<String>,
	/// The worktrees, once they are asked for.
	pub(crate) trees: Seen,
	/// The settings of the three tools, while they are shown.
	pub(crate) settings: Vec<Listing>,
	/// The files with the looks of the three tools, where those are shown.
	pub(crate) looks: Vec<painting::Look>,
}

/// A plan in the list of the project's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OnePlan {
	/// It.
	pub(crate) plan: Listed,
	/// What its session is called; `None` for one that is not known any more.
	pub(crate) session: Option<String>,
	/// How many of its rows are done, of how many; only of an open one.
	pub(crate) progress: Option<(usize, usize)>,
}

/// What the view wants to see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Wanted {
	/// The project.
	pub(crate) project: String,
	/// The piece that is shown whole.
	pub(crate) piece: Option<PieceId>,
	/// The chat whose work is to be shown alone.
	pub(crate) chat: Option<String>,
	/// The plan that the person picked.
	pub(crate) plan: Option<PlanId>,
	/// Whether the list of the project's plans is shown.
	pub(crate) lists_plans: bool,
	/// For work finished how long ago it is wanted what can be deleted.
	pub(crate) cleans: Option<Age>,
	/// Whether it is wanted what the computer is busy with.
	pub(crate) weighs: bool,
	/// What was used in which month is wanted, by how many that lies before
	/// this one; `None` where it is not shown.
	pub(crate) spends: Option<u32>,
	/// Whether it is wanted if a newer foreman stands in this one's place.
	pub(crate) helps: bool,
	/// Which look at the worktrees is wanted; `None` where they are not
	/// shown.
	pub(crate) trees: Option<Round>,
	/// Whether the settings are shown.
	pub(crate) sets: bool,
	/// Whether the looks are.
	pub(crate) paints: bool,
}

/// What looking came to: of what was wanted, or why there is nothing.
pub(crate) type Told = (Wanted, std::result::Result<Found, String>);

/// The next answer that is of what is wanted now; none where there is none yet.
///
/// Another came late, for what was shown before: it may have nothing for the
/// page that is open now, which would be empty until the next one comes, and
/// what is pressed meanwhile would do nothing.
pub(crate) fn next_of(
	told: &Receiver<Told>,
	wanted: &Wanted,
) -> std::result::Result<std::result::Result<Found, String>, TryRecvError> {
	loop {
		let (of, found) = told.try_recv()?;
		if of == *wanted {
			return Ok(found);
		}
	}
}

/// The projects of the record.
pub(crate) fn projects(read: &Connection) -> Result<Vec<Project>> {
	let mut asked = read.prepare(
		"SELECT project, SUM(landed_at IS NULL AND dropped_at IS NULL),
			SUM((landed_at IS NOT NULL OR dropped_at IS NOT NULL)
				AND retired_at IS NULL)
		 FROM pieces GROUP BY project ORDER BY MAX(created_at) DESC",
	)?;
	let rows = asked.query_map([], |row| {
		let count = |at| {
			Ok::<_, rusqlite::Error>(
				usize::try_from(row.get::<_, i64>(at)?).unwrap_or(0),
			)
		};
		Ok(Project {
			root: row.get(0)?,
			open: count(1)?,
			finished: count(2)?,
		})
	})?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The size of a folder's files, in bytes.
fn size_of(folder: &Path) -> u64 {
	let entries = fs::read_dir(folder).into_iter().flatten().flatten();
	let sizes = entries
		.filter_map(|it| it.metadata().ok())
		.map(|it| it.len());
	sizes.sum()
}

/// Notes when the person left the view of a project.
///
/// # Errors
/// That it could not be written.
pub(crate) fn leave(store: &mut Store, project: &str) -> Result<()> {
	let write = store.write()?;
	write.execute(
		"INSERT OR REPLACE INTO looks (project, left_at) VALUES (?1, ?2)",
		params![project, Moment::now().0],
	)?;
	write.commit()?;
	Ok(())
}

/// One plan as it stands, whichever session's.
fn look_at(
	read: &Connection,
	whose: (&Path, &str),
	plan: Plan,
	now: Moment,
	known: &mut Memory,
) -> Result<Look> {
	let all = plan::all_open(read)?;
	let its = all
		.iter()
		.find(|it| it.project == whose.1 && it.id == plan.id);
	let owner: Vec<String> =
		its.map(|it| it.owner.clone()).into_iter().collect();
	let of = (plan, &*owner);
	let looked = plan_page::look_at(read, whose, of, now, &mut known.kept)?;
	Ok(looked.0)
}

/// Every plan of a project, for their list.
fn all_plans(
	read: &Connection,
	whose: (&Path, &str),
	state: &State,
	now: Moment,
	known: &mut Memory,
) -> Result<Vec<OnePlan>> {
	let mut all = Vec::new();
	for plan in plan::all_of(read, whose.1)? {
		let mut progress = None;
		if plan.closed_at.is_none() {
			let here = state.plan.as_ref();
			progress = match here.filter(|it| it.plan.id == plan.id) {
				Some(look) => Some(plan_page::progress(look)),
				None => plan::load(read, whose.1, plan.id)?
					.map(|it| look_at(read, whose, it, now, known))
					.transpose()?
					.map(|look| plan_page::progress(&look)),
			};
		}
		let session = session::find(read, &plan.owner)?;
		all.push(OnePlan {
			session: session.map(|it| it.called()),
			progress,
			plan,
		});
	}
	Ok(all)
}

/// Starts what comes next on the pieces that go by themselves, beside all else:
/// to begin a step may take seconds, and the view goes on meanwhile. What goes
/// wrong stands on the piece.
fn tend(home: &Path, record: &Path, project: &str) -> thread::JoinHandle<()> {
	let (home, record) = (home.to_owned(), record.to_owned());
	let project = project.to_owned();
	thread::spawn(move || {
		let Ok(mut store) = Store::open(&record) else {
			return;
		};
		let at = (&*home, &*project);
		// The next look tries again.
		let _ = crate::worker::own::tend(&mut store, at, Moment::now());
		// That may have taken a while.
		let _ = crate::flow::tend(&mut store, at, Moment::now());
	})
}

/// Looks once.
fn look(
	home: &Path,
	record: &Path,
	wanted: &Wanted,
	tickets: Vec<Ticket>,
	memory: u64,
	known: &mut Memory,
) -> Result<Found> {
	let mut store = Store::open(record)?;
	let now = Moment::now();
	line::tidy(&mut store, now)?;
	let project = &wanted.project;
	let asker = Asker {
		home: home.to_owned(),
		project: project.clone(),
		session: None,
		now,
	};
	let state = state::look(&mut store, &asker, Whole::All, known)?;
	let read = store.read();
	let mut retired = piece::all(read, project, Which::Finished)?;
	retired.retain(|piece| piece.retired_at.is_some());
	let mut sessions = Vec::new();
	for session in session::all(read, home, project, now)? {
		sessions.push(Working {
			open: session::open_work(read, &session.id)?,
			has_work: session::orchestrates(read, &session.id)?,
			other: session::other_work(read, &session.id)?,
			session,
		});
	}
	let mut usual = HashMap::new();
	for job in &state.jobs {
		let last = line::usual(read, &job.project, &job.command, &job.host)?;
		if let Some(last) = last {
			usual.insert(job.id, last.seconds);
		}
	}
	let left_at = read
		.query_row(
			"SELECT left_at FROM looks WHERE project = ?1",
			[project],
			|row| row.get(0).map(Moment),
		)
		.optional()?;
	let mut ended = Vec::new();
	let mut notes = Vec::new();
	if let Some(id) = wanted.piece {
		notes = agent_notes::on(read, project, &Subject::Piece(id))?;
		ended = job::ended(read, project, &Subject::Piece(id))?;
		if let Some(wave) = piece::find(read, project, id)?.wave {
			ended.extend(job::ended(read, project, &Subject::Wave(wave))?);
		}
	}
	let whose = (home, &**project);
	let mut of_one = None;
	if let Some(chat) = &wanted.chat {
		let mut its = vec![chat.clone()];
		its.extend(session::formers(read, chat)?);
		let own = &its[..1];
		let plan = match &state.plan {
			Some(look) if owner_of(read, project, look)? == its[0] => {
				Some(look.clone())
			}
			_ => plan_page::look(read, whose, own, now, &mut known.kept)?
				.map(|it| it.0),
		};
		let mut until = Vec::new();
		for id in &its[1..] {
			until.extend(
				session::given_at(read, id)?.map(|at| (id.clone(), at)),
			);
		}
		of_one = Some((its, until, plan));
	}
	let at_hand = match &of_one {
		Some((_, _, plan)) => plan,
		None => &state.plan,
	};
	let picked = match wanted.plan {
		Some(id) if at_hand.as_ref().is_none_or(|it| it.plan.id != id) => {
			plan::load(read, project, id)?
		}
		_ => None,
	};
	let picked = picked
		.map(|it| look_at(read, (home, project), it, now, known))
		.transpose()?;
	let shown = picked.or_else(|| at_hand.clone());
	let planner = shown
		.as_ref()
		.map(|look| owner_of(read, project, look))
		.transpose()?;
	let mut plans = None;
	if wanted.lists_plans {
		plans = Some(all_plans(read, (home, project), &state, now, known)?);
	}
	let mut plan_rows = HashMap::new();
	if let Some(look) = &shown {
		for it in &look.rows {
			let number = it.row.number;
			let text = crate::plan_page::row(
				read,
				(project, look.plan.id),
				look,
				&look.plan.fixed(&it.row),
				state.now,
			)?;
			plan_rows.insert(number, text);
		}
	}
	let logs = record.with_file_name("logs");
	let cleanup = wanted
		.cleans
		.map(|age| cleanup::look(read, home, project, age, now))
		.transpose()?;
	let mut found = Found {
		of_chat: None,
		alone: None,
		names: shown::names(&sessions),
		planner,
		other_plans: plan::all_open(read)?
			.iter()
			.filter(|it| it.project == *project)
			.count()
			.saturating_sub(1),
		cleanup,
		load: None,
		spending: None,
		newer: None,
		trees: Seen::default(),
		settings: if wanted.sets {
			listing::all(home, Path::new(project))
		} else {
			Vec::new()
		},
		looks: if wanted.paints {
			painting::read(home)
		} else {
			Vec::new()
		},
		retired,
		events: happened::last(read, project, None, EVENTS)?,
		sessions,
		projects: projects(read)?,
		usual,
		left_at,
		ended,
		agent_notes: notes,
		shows: wanted.piece,
		tickets,
		plan: shown,
		plans,
		plan_rows,
		share: state.settings.share.unwrap_or(memory),
		sizes: (
			fs::metadata(record).map_or(0, |it| it.len()),
			size_of(&logs),
		),
		state,
	};
	if let (Some(chat), Some((its, until, plan))) = (&wanted.chat, of_one) {
		let of_chat = shown::alone(&found, (chat, its, until), plan);
		found.of_chat = Some(Box::new(of_chat));
	}
	Ok(found)
}

/// The session that has the plan now; none where it is closed.
fn owner_of(read: &Connection, project: &str, look: &Look) -> Result<String> {
	let all = plan::all_open(read)?;
	let its = all
		.into_iter()
		.find(|it| it.project == project && it.id == look.plan.id);
	Ok(its.map(|it| it.owner).unwrap_or_default())
}

impl Found {
	/// What the board shows: the work of one chat, where the person picked one
	/// and it is known, or else that of all.
	pub(crate) fn on_board(&self) -> &Self {
		self.of_chat.as_deref().unwrap_or(self)
	}

	/// The name of the chat that coordinates something, where there are several.
	pub(crate) fn chat_of(&self, session: &str) -> Option<&str> {
		self.names.get(session).map(String::as_str)
	}
}

/// The titles of a piece's tickets, asked for anew now and then.
#[derive(Default)]
struct Tickets {
	/// Of which piece, and when.
	of: Option<(Wanted, Instant)>,
	/// They.
	all: Vec<Ticket>,
}

impl Tickets {
	/// Those of the piece that is wanted.
	fn of(&mut self, record: &Path, wanted: &Wanted) -> Vec<Ticket> {
		let Some(id) = wanted.piece else {
			return Vec::new();
		};
		let is_known = self
			.of
			.as_ref()
			.is_some_and(|(of, at)| of == wanted && at.elapsed() < TICKETS_FOR);
		if !is_known {
			let ids = Store::open(record)
				.and_then(|store| {
					piece::find(store.read(), &wanted.project, id)
				})
				.map(|piece| piece.tickets)
				.unwrap_or_default();
			let root = Path::new(&wanted.project);
			self.all = match tickets::read(root, &ids) {
				Link::Read(all) => all,
				_ => Vec::new(),
			};
			self.of = Some((wanted.clone(), Instant::now()));
		}
		self.all.clone()
	}
}

/// Reads on in the files of chats where what they cost is shown: on its own
/// screen, and on the board where Claude is billed by use.
fn read_chats(home: &Path, record: &Path, wanted: &Wanted) -> Result<Progress> {
	let most = if wanted.spends.is_some() {
		READS[0]
	} else {
		let store = Store::open(record)?;
		if !costs::is_billed(store.read(), Moment::now())? {
			return Ok(Progress {
				is_done: true,
				..Progress::default()
			});
		}
		READS[1]
	};
	spent::read_on(home, Some(most))
}

/// What was used in the month that is wanted.
fn spending(
	home: &Path,
	record: &Path,
	wanted: &Wanted,
	progress: Progress,
) -> Option<Result<Spending>> {
	let at = (wanted.spends?, Moment::now());
	let of = |store: Store| {
		sums::spending(store.read(), home, &wanted.project, at, progress)
	};
	Some(Store::open(record).and_then(of))
}

/// Looks again and again until nobody listens. What is sent to it is what to
/// look at from then on, and has it look at once.
///
/// It looks no further ahead than one page that nobody took yet: while another
/// program has the terminal none is, and that may be so for a day.
pub(crate) fn follow(
	home: PathBuf,
	record: PathBuf,
	first: Wanted,
) -> (Sender<Wanted>, Receiver<Told>) {
	let (ask, asked) = channel::<Wanted>();
	let (tell, told) = sync_channel(1);
	thread::spawn(move || {
		let memory = processes::memory().map_or(16 * GB, |total| total / 4 * 3);
		let mut wanted = first;
		let mut tickets = Tickets::default();
		let mut known = Memory::default();
		let mut scale: Option<Scale> = None;
		let mut newer: Option<Option<String>> = None;
		let mut looking: Option<Looking> = None;
		let mut tending: Option<thread::JoinHandle<()>> = None;
		loop {
			let begun = Instant::now();
			let titles = tickets.of(&record, &wanted);
			let chats = read_chats(&home, &record, &wanted);
			let mut found =
				look(&home, &record, &wanted, titles, memory, &mut known)
					.map_err(|why| why.to_string());
			if let Ok(found) = &found
				&& tending.as_ref().is_none_or(thread::JoinHandle::is_finished)
				&& found
					.state
					.flows
					.iter()
					.any(|it| it.state == flow::State::Goes)
			{
				tending = Some(tend(&home, &record, &wanted.project));
			}
			if !wanted.weighs {
				scale = None;
			} else if let Ok(found) = &mut found {
				let jobs = &found.state.jobs;
				if scale.is_none() {
					scale = Scale::new();
					if let Some(scale) = &mut scale {
						// What uses the cores shows only over some time.
						scale.look(&home, jobs);
						thread::sleep(MEASURED);
					}
				}
				found.load = scale.as_mut().map(|it| it.look(&home, jobs));
			}
			let is_reading = chats.as_ref().is_ok_and(|it| !it.is_done);
			if let Ok(found) = &mut found {
				found.spending = match chats {
					Ok(at) => spending(&home, &record, &wanted, at),
					Err(why) => wanted.spends.map(|_| Err(why)),
				}
				.map(|it| it.map_err(|why| why.to_string()));
			}
			if !wanted.helps {
				newer = None;
			} else if let Ok(found) = &mut found {
				// Asked once each time that the help is opened.
				found
					.newer
					.clone_from(newer.get_or_insert_with(install::newer));
			}
			// To let go of one ends it.
			let before = looking
				.as_ref()
				.and_then(|it| it.shown_at(&wanted.project))
				.unwrap_or_default();
			looking = looking.filter(|it| {
				wanted.trees.is_some_and(|at| it.is_of(&wanted.project, at))
			});
			if let Some(round) = wanted.trees {
				let looking = looking.get_or_insert_with(|| {
					let project = wanted.project.clone();
					let record = record.clone();
					Looking::new(home.clone(), record, project, round, before)
				});
				if let Ok(found) = &mut found {
					found.trees = looking.seen();
				}
			}
			if tell.send((wanted.clone(), found)).is_err() {
				return;
			}
			let is_asking = looking.as_ref().is_some_and(Looking::is_asking);
			let pause = if is_asking || is_reading {
				SOON
			} else {
				pause_after(begun.elapsed())
			};
			match asked.recv_timeout(pause) {
				Ok(next) => {
					let next = asked.try_iter().last().unwrap_or(next);
					if next.project != wanted.project {
						known = Memory::default();
					}
					wanted = next;
				}
				Err(RecvTimeoutError::Timeout) => {}
				Err(RecvTimeoutError::Disconnected) => return,
			}
		}
	});
	(ask, told)
}

#[cfg(test)]
mod tests {
	use std::iter;

	use super::*;

	/// How long a first page may take on a computer that is busy.
	const PATIENCE: Duration = Duration::from_secs(30);

	/// What the page of the board of a project asks for, as most pages do but
	/// for one thing.
	fn board(project: &str) -> Wanted {
		Wanted {
			project: project.to_owned(),
			piece: None,
			chat: None,
			plan: None,
			lists_plans: false,
			cleans: None,
			weighs: false,
			spends: None,
			helps: false,
			trees: None,
			sets: false,
			paints: false,
		}
	}

	/// One slow look does not have the page stand still for minutes.
	#[test]
	fn a_slow_look_is_followed_by_a_longer_pause_within_bounds() {
		let after = |ms| pause_after(Duration::from_millis(ms));
		assert_eq!(after(0), EVERY);
		assert_eq!(after(800), Duration::from_secs(4));
		assert_eq!(after(4_000), AT_MOST);
		assert_eq!(after(20_000), Duration::from_secs(20));
	}

	/// What was found for the board, or for a piece, does not take the place of
	/// the page that was opened meanwhile.
	#[test]
	fn a_late_answer_does_not_empty_the_page_that_is_open() {
		let board = board("/app");
		let piece = Wanted {
			piece: Some(PieceId(4)),
			..board.clone()
		};
		let settings = Wanted {
			sets: true,
			..board.clone()
		};
		let (tell, told) = channel();
		for (wanted, is) in
			[(&board, "board"), (&settings, "sets"), (&piece, "piece")]
		{
			tell.send((wanted.clone(), Err(is.to_owned())))
				.expect("it is heard");
		}
		let next = |wanted| next_of(&told, wanted).map(|it| it.err());
		assert_eq!(next(&settings), Ok(Some("sets".to_owned())));
		assert_eq!(next(&board), Err(TryRecvError::Empty));
		drop(tell);
		assert_eq!(next(&board), Err(TryRecvError::Disconnected));
	}

	/// While another program has the terminal nobody takes a page, and that may
	/// be so for days: each page that waited would be held all that time.
	#[test]
	fn no_pages_pile_up_while_nobody_takes_them() {
		let home = tempfile::tempdir().expect("it is made");
		let wanted = board(&home.path().join("app").display().to_string());
		let record = home.path().join("foreman.db");
		let (ask, told) =
			follow(home.path().to_owned(), record, wanted.clone());
		// Each has it look at once, where it looks at all.
		for _ in 0..30 {
			ask.send(wanted.clone()).expect("it listens");
			thread::sleep(Duration::from_millis(50));
		}
		drop(told.recv_timeout(PATIENCE).expect("it looked"));
		// Shorter than the pause after a look, so that no later one counts.
		let further = iter::from_fn(|| told.recv_timeout(EVERY / 4).ok());
		// The one that waited, the one it held, and one for what was asked.
		let count = 1 + further.count();
		assert!(count <= 3, "{count} pages");
	}
}
