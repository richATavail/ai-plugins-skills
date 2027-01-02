//! The agents that a session started, as Claude Code tells of them.

use std::{
	fs,
	path::{Path, PathBuf},
};

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::{
	agent_notes, happened,
	piece::{self, PieceId, Which},
	session::Context,
	settings::Settings,
	text::{Moment, line, tokens},
	trouble::Result,
	watcher,
	worker::{self, Transcripts},
};

/// An agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agent {
	/// Claude's ID of it, by which it is sent messages.
	pub id: String,
	/// The session that started it.
	pub session: String,
	/// The piece it works on.
	pub piece: Option<PieceId>,
	/// What it was called when it was started.
	pub title: String,
	/// What it was told to do.
	pub task: String,
	/// Its model.
	pub model: Option<String>,
	/// When it began.
	pub began_at: Moment,
	/// When it last gave a sign of life.
	pub seen_at: Moment,
	/// Since when it waits for its own background work.
	pub waits_since: Option<Moment>,
	/// When it ended.
	pub ended_at: Option<Moment>,
	/// When it handed in a report.
	pub reported_at: Option<Moment>,
	/// Whether it ended with work left lying.
	pub is_unfinished: bool,
	/// Since when something of its still runs, though it handed in.
	pub left_since: Option<Moment>,
	/// The file with all it said and did.
	pub transcript: Option<String>,
	/// How full its context is, or was at its end; `None` until it is told.
	pub context: Option<Context>,
	/// How often it was compacted.
	pub compactions: u32,
	/// The size at which it compacts by itself, where that is known to be less
	/// than its model's window.
	pub compacts_at: Option<u64>,
	/// What its session wants kept when it does.
	pub keep: Option<String>,
	/// What it has cost so far, where Claude is billed by use.
	pub cost: Option<crate::costs::Cost>,
	/// Its type, by the name that it was started with.
	pub kind: Option<String>,
}

/// The columns that [`agent_of`] reads.
const AGENT: &str = "id, session, piece, title, task, model, began_at, seen_at,
	waits_since, ended_at, reported_at, is_unfinished, transcript, tokens,
	window, compactions, compacts_at, keep, cost, left_since, kind";

/// An agent from a row of [`AGENT`].
fn agent_of(row: &Row<'_>) -> rusqlite::Result<Agent> {
	let moment = |at| {
		Ok::<_, rusqlite::Error>(row.get::<_, Option<i64>>(at)?.map(Moment))
	};
	Ok(Agent {
		id: row.get(0)?,
		session: row.get(1)?,
		piece: row.get::<_, Option<u32>>(2)?.map(PieceId),
		title: row.get(3)?,
		task: row.get(4)?,
		model: row.get(5)?,
		began_at: Moment(row.get(6)?),
		seen_at: Moment(row.get(7)?),
		waits_since: moment(8)?,
		ended_at: moment(9)?,
		reported_at: moment(10)?,
		is_unfinished: row.get(11)?,
		transcript: row.get(12)?,
		context: row
			.get::<_, Option<i64>>(13)?
			.zip(row.get::<_, Option<i64>>(14)?)
			.map(|(tokens, window)| Context {
				tokens: tokens.unsigned_abs(),
				window: window.unsigned_abs(),
			}),
		compactions: row.get(15)?,
		compacts_at: row.get::<_, Option<i64>>(16)?.map(i64::unsigned_abs),
		keep: row.get(17)?,
		cost: row.get::<_, Option<i64>>(18)?.map(crate::costs::Cost),
		left_since: moment(19)?,
		kind: row.get(20)?,
	})
}

/// Whether a type of agent is the one meant. One that a plugin brings is named
/// with the plugin or without.
fn is_type(kind: &str, meant: &str) -> bool {
	kind == meant || kind.rsplit(':').next() == Some(meant)
}

impl Agent {
	/// Whether it is of this type.
	#[must_use]
	pub fn is_a(&self, kind: &str) -> bool {
		self.kind.as_ref().is_some_and(|it| is_type(it, kind))
	}

	/// That it waits, in words: once it did so for five minutes, all it knows
	/// has to be loaded again when it goes on.
	#[must_use]
	pub fn waits_words(&self, now: Moment) -> Option<String> {
		let since = now.seconds_since(self.waits_since?);
		let size = self.context.map(|it| crate::text::tokens(it.tokens));
		Some(match size {
			Some(size) if since > crate::handover::COLD_AFTER => {
				format!("waiting, cold: {size} to load again")
			}
			_ => "waiting".into(),
		})
	}

	/// What became of one that ended with files not committed: it handed its
	/// work in, or was cut off.
	#[must_use]
	pub const fn left_words(&self) -> &'static str {
		if self.reported_at.is_some() {
			"handed in, not committed"
		} else {
			"ended, unfinished"
		}
	}

	/// How often it was compacted, `compacted 3×`; `None` where it never was.
	#[must_use]
	pub fn compacted(&self) -> Option<String> {
		let count = self.compactions;
		(count > 0).then(|| format!("compacted {count}×"))
	}

	/// How much its context may hold before it compacts, where that is known to
	/// be less than its model's window.
	fn room(&self) -> Option<u64> {
		let window = self.context?.window;
		self.compacts_at.filter(|&at| at > 0 && at < window)
	}

	/// How full it is in percent: of what it holds before it compacts, or of
	/// its model's window where nothing less is known.
	#[must_use]
	pub fn percent(&self) -> Option<u64> {
		let Context { tokens, window } = self.context?;
		let window = self.room().unwrap_or(window);
		Some(Context { tokens, window }.percent())
	}

	/// How full it is, in words: `88k, compacts at 117k`, or `144k of 200k`.
	#[must_use]
	pub fn size(&self) -> Option<String> {
		let Context {
			tokens: held,
			window,
		} = self.context?;
		Some(match self.room() {
			Some(at) => format!("{}, compacts at {}", tokens(held), tokens(at)),
			None => format!("{} of {}", tokens(held), tokens(window)),
		})
	}

	/// Whether it is as full as this many percent.
	#[must_use]
	pub fn is_full(&self, percent: u64) -> bool {
		self.percent().is_some_and(|it| it >= percent)
	}
}

/// Notes that an agent was compacted, and at which size. Once it fills up
/// again, it is reminded again. Where it was much smaller than expected, there
/// is a limit that nothing told of, and from then on that size counts.
///
/// # Errors
/// That it could not be written.
pub fn compacted(
	write: &Connection,
	project: &str,
	(id, before): (&str, Option<u64>),
	now: Moment,
) -> Result<()> {
	let Some(agent) = find(write, id)? else {
		return Ok(());
	};
	let window = agent.context.map(|it| it.window);
	let expected = agent.compacts_at.or(window).unwrap_or(0);
	let seen = before.filter(|&it| it > 0 && it * 5 < expected * 4);
	goes_on(write, id)?;
	write.execute(
		"UPDATE agents SET compactions = compactions + 1, full_told_at = NULL,
			tokens = NULL, seen_at = ?2, silence_told_at = NULL,
			compacts_at = COALESCE(?3, compacts_at) WHERE id = ?1",
		params![id, now.0, seen.map(signed)],
	)?;
	let piece = (agent.piece, None);
	happened::note(write, project, piece, now, "agent compacted", &agent.title)
}

/// The agents at work whose contexts have become as full as the settings say,
/// each once until it is compacted: they count as reminded of their notes by
/// this. Left out are those that keep none, as they work on no piece or are of
/// a type without notes; those without a task here, which were found at work
/// and so were never told that a reminder may come; and for now those that
/// wait, whom nothing reaches.
///
/// # Errors
/// That the record could not be read or written.
pub fn filled(
	write: &Connection,
	(project, session): (&str, &str),
	settings: &Settings,
	now: Moment,
) -> Result<Vec<Agent>> {
	let mut asked = write.prepare(&format!(
		"SELECT {AGENT} FROM agents WHERE project = ?1 AND session = ?2
			AND ended_at IS NULL AND full_told_at IS NULL
			AND piece IS NOT NULL AND task <> '' AND waits_since IS NULL"
	))?;
	let rows = asked.query_map([project, session], agent_of)?;
	let mut all = rows.collect::<rusqlite::Result<Vec<_>>>()?;
	all.retain(|agent| agent.is_full(settings.full_percent));
	let mut full = Vec::new();
	for agent in all {
		if is_apart(write, &agent.id, &settings.without_notes)? {
			continue;
		}
		write.execute(
			"UPDATE agents SET full_told_at = ?2 WHERE id = ?1",
			params![agent.id, now.0],
		)?;
		full.push(agent);
	}
	Ok(full)
}

/// How often an agent is compacted before its session is told. Once or twice is
/// usual in a long task; after that, much of what it knew at first is gone.
const MANY_COMPACTIONS: u32 = 3;

/// The agents at work that were compacted that often or more, and of which
/// their session was not told yet. They count as told by this, also where one
/// is compacted again, or ends and is woken.
///
/// # Errors
/// That the record could not be read or written.
pub fn often_compacted(
	write: &Connection,
	(project, session): (&str, &str),
) -> Result<Vec<Agent>> {
	let mut asked = write.prepare(&format!(
		"SELECT {AGENT} FROM agents WHERE project = ?1 AND session = ?2
			AND ended_at IS NULL AND compactions >= ?3 ORDER BY began_at, id"
	))?;
	let whose = params![project, session, MANY_COMPACTIONS];
	let rows = asked.query_map(whose, agent_of)?;
	let all = rows.collect::<rusqlite::Result<Vec<_>>>()?;
	let mut untold = Vec::new();
	for agent in all {
		let is_first = write.execute(
			"INSERT OR IGNORE INTO told (session, what) VALUES (?1, ?2)",
			[session, &format!("often compacted {}", agent.id)],
		)?;
		if is_first > 0 {
			untold.push(agent);
		}
	}
	Ok(untold)
}

/// Notes how full an agent's context is.
///
/// # Errors
/// That it could not be written.
pub fn has_size(write: &Connection, id: &str, size: Context) -> Result<()> {
	write.execute(
		"UPDATE agents SET tokens = ?2, window = ?3 WHERE id = ?1",
		params![id, signed(size.tokens), signed(size.window)],
	)?;
	Ok(())
}

/// A size as the record holds it.
fn signed(number: u64) -> i64 {
	i64::try_from(number).unwrap_or(i64::MAX)
}

/// Keeps what an agent's session wants kept when it compacts.
///
/// # Errors
/// That it could not be written.
pub fn keep(write: &Connection, id: &str, words: &str) -> Result<()> {
	write.execute("UPDATE agents SET keep = ?2 WHERE id = ?1", [id, words])?;
	Ok(())
}

/// The size at which an agent of this type compacts, where the type says so:
/// one of this plugin's workers by its name, `foreman:worker-120k`, and one of
/// the person's own by `autoCompactWindow` in its file. Claude Code compacts
/// `reserve` tokens before that.
#[must_use]
pub fn limit_of(
	kind: &str,
	folders: &[PathBuf],
	reserve: Option<u64>,
) -> Option<u64> {
	if let Some(size) = kind.strip_prefix("foreman:worker-") {
		return Some(size.strip_suffix('k')?.parse::<u64>().ok()? * 1000);
	}
	let files = folders.iter().flat_map(|folder| files_in(folder, 3));
	let window = files.into_iter().find_map(|file| {
		let text = fs::read_to_string(&file).ok()?;
		let head = text.trim_start().strip_prefix("---")?;
		let (head, _) = head.split_once("\n---")?;
		let field = |name: &str| {
			let mut lines = head.lines();
			let value = lines.find_map(|line| {
				line.strip_prefix(name)?.trim_start().strip_prefix(':')
			})?;
			let value = value.split(" #").next().unwrap_or(value);
			Some(value.trim().trim_matches(['"', '\'']).to_owned())
		};
		let is_it = field("name").as_deref() == Some(kind);
		is_it.then(|| field("autoCompactWindow")?.parse::<u64>().ok())
	})??;
	// Claude Code takes nothing less.
	let reserve = reserve.filter(|_| window >= 100_000)?;
	Some(window.saturating_sub(reserve))
}

/// The agent files in a folder and those in it, so many deep.
fn files_in(folder: &Path, depth: usize) -> Vec<PathBuf> {
	let mut all = Vec::new();
	let mut entries: Vec<PathBuf> = fs::read_dir(folder)
		.into_iter()
		.flatten()
		.flatten()
		.map(|it| it.path())
		.collect();
	entries.sort();
	for path in entries {
		if path.is_dir() && depth > 0 {
			all.extend(files_in(&path, depth - 1));
		} else if path.extension().is_some_and(|it| it == "md") {
			all.push(path);
		}
	}
	all
}

/// What an agent was started with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Began {
	/// Claude's ID of it.
	pub id: String,
	/// What it is called.
	pub title: String,
	/// What it is told to do.
	pub task: String,
	/// Its model.
	pub model: Option<String>,
	/// The agent that started it, where that was no session itself.
	pub parent: Option<String>,
	/// The folder it works in.
	pub folder: Option<String>,
	/// The size at which one of its type compacts, where its type says.
	pub compacts_at: Option<u64>,
	/// Its type, by the name that it was started with.
	pub kind: Option<String>,
}

/// The same as [`is_of`], of an agent that is known.
///
/// # Errors
/// That the record could not be read.
pub fn is_apart(read: &Connection, id: &str, kinds: &[String]) -> Result<bool> {
	let known = read
		.query_row(
			"SELECT kind, parent FROM agents WHERE id = ?1",
			[id],
			|row| Ok((row.get(0)?, row.get(1)?)),
		)
		.optional()?;
	let (kind, parent): (Option<String>, Option<String>) =
		known.unwrap_or_default();
	is_of(read, (kind.as_deref(), parent.as_deref()), kinds)
}

/// Whether an agent is of one of these types, or was started by one that is.
///
/// # Errors
/// That the record could not be read.
pub fn is_of(
	read: &Connection,
	(kind, parent): (Option<&str>, Option<&str>),
	kinds: &[String],
) -> Result<bool> {
	let is_one = |kind: &str| kinds.iter().any(|it| is_type(kind, it));
	if kinds.is_empty() {
		return Ok(false);
	}
	if kind.is_some_and(is_one) {
		return Ok(true);
	}
	let Some(parent) = parent else {
		return Ok(false);
	};
	let above = read
		.query_row("SELECT kind FROM agents WHERE id = ?1", [parent], |row| {
			row.get::<_, Option<String>>(0)
		})
		.optional()?;
	Ok(above.flatten().as_deref().is_some_and(is_one))
}

/// A text as paths in it are compared: on Windows either stroke parts the names
/// in a path, and the case of a letter makes no other folder.
fn as_compared(text: &str, is_windows: bool) -> String {
	if is_windows {
		text.replace('\\', "/").to_lowercase()
	} else {
		text.to_owned()
	}
}

/// Whether a text names a folder or something in it, and not one whose name
/// only begins the same.
fn names(text: &str, folder: &str) -> bool {
	text.match_indices(folder).any(|(at, _)| {
		let next = text[at + folder.len()..].chars().next();
		next.is_none_or(|next| {
			!(next.is_alphanumeric() || matches!(next, '-' | '_' | '.'))
				|| (next == '.'
					&& text[at + folder.len() + 1..]
						.chars()
						.next()
						.is_none_or(char::is_whitespace))
		})
	})
}

/// Whether an agent with this task reviews, or checks what a review found. It
/// is known by the words that adversarial-review gives it, which nobody else
/// tells an agent.
pub(crate) fn is_of_review(task: &str) -> bool {
	task.lines().any(|line| {
		let told = line
			.strip_prefix("Read ")
			.and_then(|it| it.split_once("/brief.md"))
			.filter(|(_, after)| {
				let after = after.strip_prefix('`').unwrap_or(after);
				after.starts_with(" and follow it")
			})
			.map(|(run, _)| run)
			.or_else(|| {
				line.strip_prefix("The findings are of the review in `")
			});
		told.is_some_and(|run| run.contains("/.adversarial-review/"))
	})
}

/// The piece that an agent works on, or is about to: the one named in its task, else the one
/// whose folder is named there, else its parent's. A reviewer, and whom it
/// starts, works on none, whatever is named: it is to judge the piece without
/// what its agents left, and its report settles none of their notes.
///
/// # Errors
/// That the record could not be read.
pub fn piece_for(
	read: &Connection,
	project: &str,
	began: &Began,
) -> Result<Option<PieceId>> {
	let parent: Option<(Option<u32>, String)> = match &began.parent {
		Some(parent) => read
			.query_row(
				"SELECT piece, task FROM agents WHERE id = ?1",
				[parent],
				|row| Ok((row.get(0)?, row.get(1)?)),
			)
			.optional()?,
		None => None,
	};
	if is_of_review(&began.task)
		|| parent.as_ref().is_some_and(|(_, task)| is_of_review(task))
	{
		return Ok(None);
	}
	let open = piece::all(read, project, Which::Open)?;
	// A finished one may be named too, as what the work comes after.
	let named = PieceId::all_in(&began.title)
		.chain(PieceId::all_in(&began.task))
		.find(|id| open.iter().any(|it| it.id == *id));
	if named.is_some() {
		return Ok(named);
	}
	let works_in = began
		.folder
		.as_ref()
		.and_then(|folder| crate::project::real(Path::new(folder)).ok());
	let is_in = |piece: &&piece::Piece| {
		piece.worktree.is_some() && piece.worktree == works_in
	};
	let task = as_compared(&began.task, cfg!(windows));
	// Of two folders, one in the other, the inner says more.
	let in_folder = open.iter().find(is_in).or_else(|| {
		open.iter()
			.filter(|piece| {
				piece.worktree.as_ref().is_some_and(|folder| {
					names(&task, &as_compared(folder, cfg!(windows)))
				})
			})
			.max_by_key(|piece| piece.worktree.as_ref().map(String::len))
	});
	if let Some(piece) = in_folder {
		return Ok(Some(piece.id));
	}
	Ok(parent.and_then(|(piece, _)| piece).map(PieceId))
}

/// Whether an agent was woken by nothing but the notice of Claude Code that
/// something ended which it had started in the background. Several may come at
/// once; with any other word between them somebody gave it something.
fn is_own_notice(task: &str) -> bool {
	const END: &str = "</task-notification>";
	task.trim().strip_suffix(END).is_some_and(|notices| {
		notices
			.split(END)
			.all(|it| it.trim_start().starts_with("<task-notification>"))
	})
}

/// Records that an agent began, or was woken. How it ended last is forgotten
/// then, but not where only its own background work woke it: it was given
/// nothing by that, and [`fallen_silent`] goes by it.
///
/// # Errors
/// That it could not be written.
pub fn began(
	write: &Connection,
	(project, session): (&str, &str),
	began: &Began,
	now: Moment,
) -> Result<()> {
	let piece = piece_for(write, project, began)?;
	let title = line(&began.title);
	let is_known = find(write, &began.id)?.is_some();
	// One that is woken again after its end begins anew.
	write.execute(
		"INSERT INTO agents (id, project, session, piece, title, task, model,
			began_at, seen_at, compacts_at, kind, parent)
		 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, ?9, ?10, ?11)
		 ON CONFLICT (id) DO UPDATE SET seen_at = ?8, waits_since = NULL,
			ended_at = NULL, silence_told_at = NULL, is_unfinished = 0,
			left_since = NULL,
			ended_how = CASE WHEN ?12 THEN ended_how END",
		params![
			began.id,
			project,
			session,
			piece.map(|it| it.0),
			title,
			began.task,
			began.model,
			now.0,
			began.compacts_at.map(signed),
			began.kind.as_deref().map(line),
			began.parent,
			is_own_notice(&began.task)
		],
	)?;
	let model = began.model.as_deref().unwrap_or("an agent");
	happened::note(
		write,
		project,
		(piece, None),
		now,
		if is_known {
			"agent woke"
		} else {
			"agent began"
		},
		&format!("{model}: {title}"),
	)
}

/// Keeps the code that an agent began with, unless some is kept: one that is
/// woken has seen that first.
///
/// # Errors
/// That it could not be written.
pub fn begins_with(write: &Connection, id: &str, tree: &str) -> Result<()> {
	write.execute(
		"UPDATE agents SET began_tree = COALESCE(began_tree, ?2)
		 WHERE id = ?1",
		[id, tree],
	)?;
	Ok(())
}

/// The code that an agent began with, where that was kept.
///
/// # Errors
/// That it could not be read.
pub fn began_with(read: &Connection, id: &str) -> Result<Option<String>> {
	Ok(read
		.query_row("SELECT began_tree FROM agents WHERE id = ?1", [id], |row| {
			row.get(0)
		})
		.optional()?
		.flatten())
}

/// Has an agent that [`over_by_silence`] took for over count as at work again,
/// since it gives a sign after all. An end that was told stays.
fn goes_on(write: &Connection, id: &str) -> Result<()> {
	write.execute(
		"UPDATE agents SET ended_at = NULL, silence_told_at = NULL,
			is_unfinished = 0
		 WHERE id = ?1 AND silence_told_at >= ended_at",
		[id],
	)?;
	Ok(())
}

/// Records that an agent that had ended works again. By what is not known, so
/// it may have been given something; one that was still at work was not.
///
/// # Errors
/// That it could not be written.
pub fn woke(write: &Connection, id: &str, now: Moment) -> Result<()> {
	goes_on(write, id)?;
	write.execute(
		"UPDATE agents SET seen_at = ?2, waits_since = NULL, ended_at = NULL,
			silence_told_at = NULL, is_unfinished = 0, left_since = NULL,
			ended_how = CASE WHEN ended_at IS NULL THEN ended_how END
		 WHERE id = ?1",
		params![id, now.0],
	)?;
	Ok(())
}

/// Records signs of life. An agent that acts no longer waits.
///
/// # Errors
/// That it could not be written.
pub fn seen(write: &Connection, ids: &[String], now: Moment) -> Result<()> {
	for id in ids {
		goes_on(write, id)?;
		write.execute(
			"UPDATE agents SET seen_at = ?2, waits_since = NULL,
				silence_told_at = NULL
			 WHERE id = ?1 AND ended_at IS NULL",
			params![id, now.0],
		)?;
	}
	Ok(())
}

/// Records that an agent waits for its own background work.
///
/// # Errors
/// That it could not be written.
pub fn waits(write: &Connection, id: &str, now: Moment) -> Result<()> {
	goes_on(write, id)?;
	write.execute(
		"UPDATE agents SET seen_at = ?2, silence_told_at = NULL,
			waits_since = COALESCE(waits_since, ?2)
		 WHERE id = ?1 AND ended_at IS NULL",
		params![id, now.0],
	)?;
	Ok(())
}

/// Records whether something still runs of an agent that handed in.
///
/// # Errors
/// That it could not be written.
pub fn leaves(
	write: &Connection,
	id: &str,
	is_running: bool,
	now: Moment,
) -> Result<()> {
	write.execute(
		"UPDATE agents SET left_since =
			CASE WHEN ?2 THEN COALESCE(left_since, ?3) END
		 WHERE id = ?1 AND ended_at IS NOT NULL",
		params![id, is_running, now.0],
	)?;
	Ok(())
}

/// Forgets what still ran of a session's agents, but for these.
///
/// # Errors
/// That it could not be written.
pub fn forget_left(
	write: &Connection,
	session: &str,
	but: &[String],
) -> Result<()> {
	let mut asked = write.prepare(
		"SELECT id FROM agents WHERE session = ?1 AND left_since IS NOT NULL",
	)?;
	let left = asked
		.query_map([session], |row| row.get::<_, String>(0))?
		.collect::<rusqlite::Result<Vec<_>>>()?;
	for id in left.iter().filter(|id| !but.contains(id)) {
		write.execute(
			"UPDATE agents SET left_since = NULL WHERE id = ?1",
			[id],
		)?;
	}
	Ok(())
}

/// A project's agents that handed in while something of theirs still runs, the
/// oldest first.
///
/// # Errors
/// That they could not be read.
pub fn with_left(read: &Connection, project: &str) -> Result<Vec<Agent>> {
	let mut asked = read.prepare_cached(&format!(
		"SELECT {AGENT} FROM agents WHERE project = ?1
			AND left_since IS NOT NULL ORDER BY left_since, id"
	))?;
	let rows = asked.query_map([project], agent_of)?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Records that an agent ended. `has_left_work` says that its piece has
/// changes nobody committed, or a job of its was cut off.
///
/// # Errors
/// That it could not be written.
pub fn ended(
	write: &Connection,
	project: &str,
	id: &str,
	(how, has_reported): (&str, bool),
	has_left_work: bool,
	now: Moment,
) -> Result<()> {
	let Some(agent) = find(write, id)? else {
		return Ok(());
	};
	write.execute(
		"UPDATE agents SET seen_at = ?2, ended_at = ?2, ended_how = ?3,
			waits_since = NULL, is_unfinished = ?5,
			reported_at = CASE WHEN ?4 THEN ?2 ELSE reported_at END
		 WHERE id = ?1",
		params![id, now.0, how, has_reported, has_left_work],
	)?;
	let left = match (has_left_work, how == "completed" && has_reported) {
		(false, _) => "",
		(true, true) => ", with files not committed",
		(true, false) => ", unfinished",
	};
	let compacted = agent.compacted();
	let compacted = compacted.map_or_else(String::new, |it| format!(", {it}"));
	let size = agent
		.size()
		.map_or_else(String::new, |it| format!(", {it}"));
	happened::note(
		write,
		project,
		(agent.piece, None),
		now,
		"agent ended",
		&format!("{}: {how}{left}{size}{compacted}", agent.title),
	)
}

/// Records where the file lies with all that an agent said and did.
///
/// # Errors
/// That it could not be written.
pub fn has_transcript(write: &Connection, id: &str, path: &str) -> Result<()> {
	write.execute(
		"UPDATE agents SET transcript = ?2 WHERE id = ?1",
		[id, path],
	)?;
	Ok(())
}

/// One agent, where the record knows it.
///
/// # Errors
/// That it could not be read.
pub fn find(read: &Connection, id: &str) -> Result<Option<Agent>> {
	Ok(read
		.query_row(
			&format!("SELECT {AGENT} FROM agents WHERE id = ?1"),
			[id],
			agent_of,
		)
		.optional()?)
}

/// A project's agents that have not ended, the oldest first.
///
/// # Errors
/// That they could not be read.
pub fn open(read: &Connection, project: &str) -> Result<Vec<Agent>> {
	let mut asked = read.prepare_cached(&format!(
		"SELECT {AGENT} FROM agents WHERE project = ?1 AND ended_at IS NULL
		 ORDER BY began_at, id"
	))?;
	let rows = asked.query_map([project], agent_of)?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// How an agent ended that went with its session.
pub const WITH_SESSION: &str = "with its session";

/// A session's agents that went with it, or were at work when it was last heard
/// of, the oldest first.
///
/// # Errors
/// That they could not be read.
pub fn left_by(read: &Connection, session: &str) -> Result<Vec<Agent>> {
	let mut asked = read.prepare_cached(&format!(
		"SELECT {AGENT} FROM agents WHERE session = ?1
			AND (ended_at IS NULL OR ended_how = ?2)
		 ORDER BY began_at, id"
	))?;
	let rows = asked.query_map([session, WITH_SESSION], agent_of)?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Whether an agent was at work on a piece at a moment, as far as is known.
///
/// # Errors
/// That it could not be read.
pub fn was_on(
	read: &Connection,
	project: &str,
	piece: PieceId,
	at: Moment,
) -> Result<bool> {
	Ok(read.query_row(
		"SELECT EXISTS (SELECT 1 FROM agents WHERE project = ?1
			AND piece = ?2 AND began_at <= ?3
			AND (ended_at IS NULL OR ended_at >= ?3))",
		params![project, piece.0, at.0],
		|row| row.get(0),
	)?)
}

/// Whether an agent is over that ran this job, was at work at the moment that
/// this ended, and has handed in since: its session heard from it what it made
/// of that. Its transcript has to tell that it ran it and was at work, for
/// another may have been on the piece, and one that is woken began long before.
///
/// # Errors
/// That the record could not be read.
pub(crate) fn has_reported_since(
	read: &Connection,
	(home, transcripts): (&Path, &mut Transcripts),
	id: &str,
	(job, at): (i64, Moment),
) -> Result<bool> {
	let has_handed_in: bool = read.query_row(
		"SELECT EXISTS (SELECT 1 FROM agents WHERE id = ?1
			AND ended_at IS NOT NULL AND ended_how = 'completed'
			AND reported_at >= ?2)",
		params![id, at.0],
		|row| row.get(0),
	)?;
	if !has_handed_in {
		return Ok(false);
	}
	let text = said_by(read, (home, transcripts), id)?;
	Ok(text.is_some_and(|it| {
		watcher::has_let_go(it, job) && worker::went_on(it, at, true)
	}))
}

/// Whether it is certain that an agent ran this job: its transcript says so.
///
/// # Errors
/// That the record could not be read.
pub(crate) fn has_run(
	read: &Connection,
	at: (&Path, &mut Transcripts),
	id: &str,
	job: i64,
) -> Result<bool> {
	let text = said_by(read, at, id)?;
	Ok(text.is_some_and(|it| watcher::has_let_go(it, job)))
}

/// All that an agent said and did, where that can be read.
fn said_by<'a>(
	read: &Connection,
	(home, transcripts): (&Path, &'a mut Transcripts),
	id: &str,
) -> Result<Option<&'a str>> {
	let known: Option<(String, Option<String>)> = read
		.query_row(
			"SELECT session, transcript FROM agents WHERE id = ?1",
			[id],
			|row| Ok((row.get(0)?, row.get(1)?)),
		)
		.optional()?;
	let file = known.and_then(|(session, told)| {
		told.map(PathBuf::from)
			.or_else(|| agent_notes::transcript_of(home, &session, id))
	});
	Ok(file.and_then(|it| transcripts.read(it)))
}

/// Whether any agent of a session was at work at some time between two moments,
/// as far as is known.
///
/// # Errors
/// That it could not be read.
pub(crate) fn was_any_of(
	read: &Connection,
	session: &str,
	times: (Moment, Moment),
) -> Result<bool> {
	may_have_been_on(read, session, None, times)
}

/// Whether an agent of a session was at work at some moment of a span that may
/// have been on this piece: on it, or on none that is known, as where its task
/// named none. Each project numbers its pieces for itself, so it comes with the
/// piece. Without a piece any agent of the session counts.
///
/// # Errors
/// That it could not be read.
pub(crate) fn may_have_been_on(
	read: &Connection,
	session: &str,
	on: Option<(&str, PieceId)>,
	(from, to): (Moment, Moment),
) -> Result<bool> {
	let (project, piece) = on.unzip();
	Ok(read.query_row(
		"SELECT EXISTS (SELECT 1 FROM agents WHERE session = ?1
			AND began_at <= ?3 AND (ended_at IS NULL OR ended_at >= ?2)
			AND (?4 IS NULL OR piece IS NULL
				OR (piece = ?4 AND project = ?5)))",
		params![session, from.0, to.0, piece.map(|it| it.0), project],
		|row| row.get(0),
	)?)
}

/// Whether any agent was at work in a project at a moment, on a piece or not.
///
/// # Errors
/// That it could not be read.
pub fn was_any(read: &Connection, project: &str, at: Moment) -> Result<bool> {
	Ok(read.query_row(
		"SELECT EXISTS (SELECT 1 FROM agents WHERE project = ?1
			AND began_at <= ?2 AND (ended_at IS NULL OR ended_at >= ?2))",
		params![project, at.0],
		|row| row.get(0),
	)?)
}

/// The agents of a project's open pieces that ended with work left lying, and
/// after which no other was started on the same piece.
///
/// # Errors
/// That they could not be read.
pub fn unfinished(read: &Connection, project: &str) -> Result<Vec<Agent>> {
	let mut asked = read.prepare_cached(&format!(
		"SELECT {AGENT} FROM agents AS it WHERE project = ?1
			AND ended_at IS NOT NULL AND is_unfinished
			AND NOT EXISTS (SELECT 1 FROM agents AS later
				WHERE later.project = it.project AND later.piece = it.piece
				AND later.began_at > it.began_at)
		 ORDER BY ended_at"
	))?;
	let rows = asked.query_map([project], agent_of)?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The agents of a session that have given no sign of life for too long, and
/// of which it was not told yet: those that handed in and that only their own
/// background work woke since, or all others. One with a job at work or in line
/// on its piece is not silent.
///
/// # Errors
/// That they could not be read.
pub fn fallen_silent(
	read: &Connection,
	(project, session): (&str, &str),
	settings: &Settings,
	has_handed_in: bool,
	now: Moment,
) -> Result<Vec<Agent>> {
	let mut asked = read.prepare(&format!(
		"SELECT {AGENT} FROM agents AS it WHERE project = ?1 AND session = ?2
			AND ended_at IS NULL AND silence_told_at IS NULL
			AND (ended_how IS 'completed' AND reported_at IS NOT NULL) = ?3
			AND NOT EXISTS (SELECT 1 FROM jobs WHERE jobs.project = it.project
				AND jobs.piece = it.piece AND jobs.ended_at IS NULL)"
	))?;
	let whose = params![project, session, has_handed_in];
	let rows = asked.query_map(whose, agent_of)?;
	let mut silent = rows.collect::<rusqlite::Result<Vec<_>>>()?;
	silent.retain(|agent| {
		let most = if agent.waits_since.is_some() {
			settings.waiting_minutes
		} else {
			settings.silent_minutes
		};
		now.seconds_since(agent.seen_at) >= most * 60
	});
	Ok(silent)
}

/// Records that an agent is over again that had handed in: its own background
/// work woke it, and it says nothing more. Without this it would count as at
/// work for good, as no end of it may be told. A sign of it takes this back.
///
/// # Errors
/// That it could not be written.
pub fn over_by_silence(
	write: &Connection,
	project: &str,
	id: &str,
	has_left_work: bool,
	now: Moment,
) -> Result<()> {
	ended(write, project, id, ("completed", false), has_left_work, now)?;
	write.execute(
		"UPDATE agents SET silence_told_at = ended_at WHERE id = ?1",
		[id],
	)?;
	Ok(())
}

/// The agents that have [`fallen_silent`] and were given something. They count
/// as told by this.
///
/// # Errors
/// That they could not be read or written.
pub fn silent(
	write: &Connection,
	(project, session): (&str, &str),
	settings: &Settings,
	now: Moment,
) -> Result<Vec<Agent>> {
	let whose = (project, session);
	let silent = fallen_silent(write, whose, settings, false, now)?;
	for agent in &silent {
		write.execute(
			"UPDATE agents SET silence_told_at = ?2 WHERE id = ?1",
			params![agent.id, now.0],
		)?;
		happened::note(
			write,
			project,
			(agent.piece, None),
			now,
			"agent silent",
			&agent.title,
		)?;
	}
	Ok(silent)
}

/// The agents of a session whose report nothing was recorded after: no job, no
/// commit, no review, note or follow-up on its piece. `recorded_at` gives when
/// the last commit of a piece was made, or a review of it begun.
///
/// # Errors
/// That they could not be read.
pub fn half_done(
	read: &Connection,
	(project, session): (&str, &str),
	recorded_at: impl Fn(PieceId) -> Option<Moment>,
) -> Result<Vec<Agent>> {
	let mut asked = read.prepare(&format!(
		"SELECT {AGENT} FROM agents AS it WHERE project = ?1 AND session = ?2
			AND reported_at IS NOT NULL AND piece IS NOT NULL
			AND EXISTS (SELECT 1 FROM pieces WHERE pieces.project = it.project
				AND number = it.piece AND landed_at IS NULL
				AND dropped_at IS NULL)
			AND NOT EXISTS (SELECT 1 FROM agents AS later
				WHERE later.project = it.project AND later.piece = it.piece
				AND later.id <> it.id AND later.began_at >= it.reported_at)
			AND NOT EXISTS (SELECT 1 FROM jobs WHERE jobs.project = it.project
				AND jobs.piece = it.piece AND asked_at >= it.reported_at)
			AND NOT EXISTS (SELECT 1 FROM follow_ups AS f
				WHERE f.project = it.project AND f.piece = it.piece
				AND created_at >= it.reported_at)
			AND NOT EXISTS (SELECT 1 FROM happened AS h
				WHERE h.project = it.project AND h.piece = it.piece
				AND at >= it.reported_at
				AND what IN ('note', 'holds', 'changed', 'PR point'))
		 ORDER BY reported_at"
	))?;
	let rows = asked.query_map([project, session], agent_of)?;
	let mut half = rows.collect::<rusqlite::Result<Vec<_>>>()?;
	half.retain(|agent| {
		let committed = agent.piece.and_then(&recorded_at);
		// Git gives the second alone.
		let after = |at: Moment| {
			agent.reported_at.is_some_and(|told| at.0 + 999 >= told.0)
		};
		!committed.is_some_and(after)
	});
	Ok(half)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_folder_is_known_however_windows_writes_it() {
		let folder = as_compared("C:/Work/tree abc", true);
		let is_named = |text| names(&as_compared(text, true), &folder);
		assert!(is_named(r"Work in C:\Work\tree abc."));
		assert!(is_named(r"See c:\work\Tree ABC\src\lib.rs"));
		assert!(!is_named(r"Work in C:\Work\tree abcd."));
		// Elsewhere a stroke or a letter makes another folder.
		let text = as_compared("Work in /Work/a", false);
		assert!(!names(&text, &as_compared("/work/a", false)));
	}
}
