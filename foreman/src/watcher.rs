//! Who watches a job. Every job has a runner of its own from the start, which
//! belongs to nobody, and `foreman run` only takes its place in line and watches
//! it.
//!
//! What an agent knows is kept ready for it for five minutes. So to an agent
//! `foreman run` comes back before that, with a code that is no success, and the
//! agent hands the job over or watches it for another while. A person's terminal
//! waits to the end. Should whoever watches be ended, the job ends with it.

use std::{
	env, fs,
	path::Path,
	process::{Command, Stdio},
	sync::{
		Arc, OnceLock,
		atomic::{AtomicBool, Ordering},
	},
	thread,
	time::{Duration, Instant},
};

use rusqlite::{Connection, params};
use serde_json::Value;

use crate::{
	handover,
	job::{self, EndedBy, Job},
	line,
	runner::{self, processes},
	settings::Settings,
	store::Store,
	text::{Moment, lasting, line},
	there,
	trouble::{Result, Trouble, refused},
};

/// The exit code that says that a job is not over: the usual one for what is to
/// be tried again later.
pub const NOT_OVER: i32 = 75;

/// How long the runner that does a job may need until it has it. A busy computer
/// may be slow to start it.
const TAKEN_WITHIN: Duration = Duration::from_secs(60);

/// The longest between two looks at a job.
const LOOK: Duration = Duration::from_millis(250);

/// How often it is seen to that the runner is still there.
const TIDY: Duration = Duration::from_secs(5);

/// For how long the runner has to end a job once nobody watches it any more.
const ENDS_WITHIN: Duration = Duration::from_secs(30);

/// For how long a record that is out of reach is tried again.
const TRIED: Duration = Duration::from_secs(15 * 60);

/// Written in place of whoever watches, by who was told to end.
const GONE: &str = "gone";

/// The same, where it was an interrupt: the person wants the job to end.
const INTERRUPTED: &str = "interrupted";

/// Whether this process was interrupted, as by ctrl-c in a terminal. Windows
/// does not tell that from the end of the terminal, so there it stays unset.
static IS_INTERRUPTED: OnceLock<Arc<AtomicBool>> = OnceLock::new();

/// Set once somebody told this process to end.
static IS_TOLD: AtomicBool = AtomicBool::new(false);

/// Has this process take note of being told to end, in place of ending.
pub fn heed() {
	static SET: OnceLock<()> = OnceLock::new();
	SET.get_or_init(|| {
		// Without it, being told to end ends the runner, and the guard the job.
		let _ = ctrlc::set_handler(|| IS_TOLD.store(true, Ordering::Relaxed));
		// After that, which it goes on to call.
		#[cfg(unix)]
		{
			use signal_hook::{consts::SIGINT, flag};
			let is_set = IS_INTERRUPTED.get_or_init(Arc::default);
			let _ = flag::register(SIGINT, Arc::clone(is_set));
		}
	});
}

/// Whether whoever watched a job was interrupted.
#[must_use]
pub fn is_interrupted(watcher: Option<&str>) -> bool {
	watcher == Some(INTERRUPTED)
}

/// Whether this process was told to end.
#[must_use]
pub fn is_told() -> bool {
	IS_TOLD.load(Ordering::Relaxed)
}

/// Whether whoever watched a job is gone, and did not let go of it before.
#[must_use]
pub fn is_gone(watcher: Option<&str>) -> bool {
	watcher.is_some_and(|it| !processes::alive(&[it]).contains(it))
}

/// Whether Claude Code runs this command: it says so in its variables.
#[must_use]
pub fn is_agent() -> bool {
	["CLAUDECODE", "CLAUDE_CODE_SESSION_ID"]
		.iter()
		.any(|name| env::var_os(name).is_some_and(|it| !it.is_empty()))
}

/// For how long whoever runs this may watch a job; `None` for a person, who may
/// to the end.
#[must_use]
pub fn may_watch(settings: &Settings) -> Option<Duration> {
	(is_agent() && settings.watch_seconds > 0)
		.then(|| Duration::from_secs(settings.watch_seconds))
}

/// The words of a run without those that hand it over, for the runner that does
/// it.
fn words_for(words: &[String], id: i64) -> Vec<String> {
	let mut all = vec!["run".to_owned(), "--job".into(), id.to_string()];
	let mut words = words.iter();
	while let Some(word) = words.next() {
		match word.as_str() {
			"--" => {
				all.push(word.clone());
				all.extend(words.by_ref().cloned());
			}
			"--then" | "--if-failed" => {
				words.next();
			}
			_ => all.push(word.clone()),
		}
	}
	all
}

/// A runner that was started, as far as it can be followed.
pub(crate) struct Started {
	/// Its process; `None` on Windows, which starts it for foreman.
	#[cfg(unix)]
	child: Box<dyn process_wrap::std::ChildWrapper>,
}

impl Started {
	/// Whether it is known to be over.
	fn is_over(&mut self) -> bool {
		#[cfg(unix)]
		return self.child.try_wait().is_ok_and(|it| it.is_some());
		#[cfg(windows)]
		false
	}
}

/// Starts a runner that belongs to nobody: it goes on when the agent, the
/// terminal or Claude Code that it was started from ends.
#[cfg(unix)]
pub(crate) fn detached(
	here: &Path,
	words: &[String],
) -> std::io::Result<Started> {
	let mut command = Command::new(env::current_exe()?);
	if there::served().is_some() {
		command.arg(there::WORD);
	}
	command
		.args(words)
		.current_dir(here)
		.stdin(Stdio::null())
		.stdout(Stdio::null())
		.stderr(Stdio::null());
	let child = process_wrap::std::CommandWrap::from(command)
		.wrap(process_wrap::std::ProcessSession)
		.spawn()?;
	Ok(Started { child })
}

/// The same on Windows, where a process gets every handle that its starter
/// could pass on. The output that an agent reads is one, so that its command
/// would only seem to end with the job. One that the shell starts gets none.
#[cfg(windows)]
pub(crate) fn detached(
	here: &Path,
	words: &[String],
) -> std::io::Result<Started> {
	use std::os::windows::process::CommandExt;
	/// `CREATE_NO_WINDOW`: a console of its own, which is not shown.
	const OWN_CONSOLE: u32 = 0x0800_0000;
	// SSH ends all that was started from it once the connection is cut, however
	// it was started. What Windows starts itself, for whoever asks, is none of
	// that; it has the variables that the person has when they sign in.
	let by_windows = "$ErrorActionPreference = 'Stop'; \
		$it = @{ CommandLine = '\"' + $env:FOREMAN_HANDS_TO + '\" ' + \
		$env:FOREMAN_HANDS_WORDS; \
		CurrentDirectory = [Environment]::CurrentDirectory }; \
		$done = Invoke-CimMethod -ClassName Win32_Process \
		-MethodName Create -Arguments $it; \
		if ($done.ReturnValue -ne 0) \
		{ throw \"Windows did not start it: $($done.ReturnValue)\" }";
	// By variables, so that nothing in them is read as a script; and the job is
	// not to find them, nor what the shell adds to its own. Without a command of
	// the shell's: to load its modules takes as long as all the rest.
	let script = "$ErrorActionPreference = 'Stop'; \
		$it = [Diagnostics.ProcessStartInfo]::new(); \
		$it.FileName = $env:FOREMAN_HANDS_TO; \
		$it.Arguments = $env:FOREMAN_HANDS_WORDS; \
		$it.WorkingDirectory = [Environment]::CurrentDirectory; \
		$it.UseShellExecute = $true; $it.WindowStyle = 'Hidden'; \
		$env:PSModulePath = $env:FOREMAN_HANDS_MODULES; \
		$env:FOREMAN_HANDS_TO = $null; $env:FOREMAN_HANDS_WORDS = $null; \
		$env:FOREMAN_HANDS_MODULES = $null; \
		[void][Diagnostics.Process]::Start($it)";
	let mut words: Vec<String> = words.iter().map(|it| quoted(it)).collect();
	let mut script = script;
	if there::served().is_some() {
		words.insert(0, there::WORD.to_owned());
		script = by_windows;
	}
	let done = Command::new("powershell.exe")
		.args(["-NoProfile", "-NonInteractive", "-Command", script])
		.env("FOREMAN_HANDS_TO", env::current_exe()?)
		.env("FOREMAN_HANDS_WORDS", words.join(" "))
		.env(
			"FOREMAN_HANDS_MODULES",
			env::var_os("PSModulePath").unwrap_or_default(),
		)
		.current_dir(here)
		.stdin(Stdio::null())
		.creation_flags(OWN_CONSOLE)
		.output()?;
	if done.status.success() {
		Ok(Started {})
	} else {
		let said = String::from_utf8_lossy(&done.stderr);
		Err(std::io::Error::other(line(&said)))
	}
}

/// A word as Windows programs read it from a line of several: in quotes, with
/// those within it and the backslashes before one written so that they stay.
#[cfg(any(windows, test))]
fn quoted(word: &str) -> String {
	let mut all = String::from("\"");
	let mut slashes = 0;
	for letter in word.chars() {
		if letter == '\\' {
			slashes += 1;
			continue;
		}
		let before = if letter == '"' {
			slashes * 2 + 1
		} else {
			slashes
		};
		all.extend(std::iter::repeat_n('\\', before));
		slashes = 0;
		all.push(letter);
	}
	all.extend(std::iter::repeat_n('\\', slashes * 2));
	all.push('"');
	all
}

/// The file in which a runner says why it does not do a job.
fn refusal(home: &Path, id: i64) -> std::path::PathBuf {
	home.join(format!(".claude/foreman/logs/refused-{id}.txt"))
}

/// The file with the commands of a job, one on each line, for its runner: the
/// list that whoever ordered it gave may be one that is read only once.
#[must_use]
pub fn list_of(home: &Path, id: i64) -> std::path::PathBuf {
	home.join(format!(".claude/foreman/logs/commands-{id}.txt"))
}

/// Says why a job is not done, for who ordered it.
pub fn refuse(home: &Path, id: i64, why: &str) {
	let _ = fs::write(refusal(home, id), why);
}

/// Has a runner of its own do a job that is in line, and returns once that has
/// it.
///
/// # Errors
/// That it was refused, and is out of the line again.
pub fn start(
	(home, here): (&Path, &Path),
	store: &mut Store,
	id: i64,
	words: &[String],
) -> Result<()> {
	let said = refusal(home, id);
	let own = job::find(store.read(), id)?.runner;
	let _ = fs::remove_file(&said);
	let started = fs::create_dir_all(home.join(".claude/foreman/logs"))
		.and_then(|()| detached(here, &words_for(words, id)));
	let mut why = String::new();
	match started {
		Err(error) => why = error.to_string(),
		Ok(mut runner) => {
			let begun = Instant::now();
			let mut pause = Duration::from_millis(5);
			while begun.elapsed() < TAKEN_WITHIN {
				// First: a short job may be over by now.
				let is_over = runner.is_over();
				let job = job::find(store.read(), id)?;
				if job.runner != own || job.ended_at.is_some() {
					return Ok(());
				}
				why = fs::read_to_string(&said).unwrap_or_default();
				if is_over || !why.is_empty() {
					break;
				}
				thread::sleep(pause);
				pause = (pause * 2).min(Duration::from_millis(100));
			}
		}
	}
	let _ = fs::remove_file(&said);
	let _ = fs::remove_file(list_of(home, id));
	// From here on a runner that comes late is turned away; one that came just
	// now has it.
	let write = store.write()?;
	let now = Moment::now();
	let count = write.execute(
		&format!(
			"UPDATE jobs SET ended_at = ?2, ended_by = {}
			 WHERE id = ?1 AND ended_at IS NULL AND runner IS ?4",
			job::KEPT_REASON
		),
		params![id, now.0, EndedBy::GivenUp.name(), own],
	)?;
	if count > 0 {
		write.execute(
			"UPDATE handoffs SET told_at = ?2 WHERE job = ?1",
			[id, now.0],
		)?;
	}
	write.commit()?;
	if count == 0 {
		return Ok(());
	}
	refused(if why.is_empty() {
		"the job did not run: its runner did not begin".to_owned()
	} else {
		why
	})
}

/// What came of a job that is over, as whoever ordered it reads it: the end of
/// its log where it did not pass, and one line.
fn result(read: &Connection, job: &Job) -> Result<String> {
	let said: Option<String> = read.query_row(
		"SELECT said FROM jobs WHERE id = ?1",
		[job.id],
		|row| row.get(0),
	)?;
	let mut text = String::new();
	if !job.has_passed()
		&& let Some(log) = &job.log
	{
		let end = runner::last_lines(Path::new(log));
		if !end.is_empty() {
			text = end + "\n";
		}
	}
	Ok(text
		+ &said.unwrap_or_else(|| {
			format!("foreman: {}: {}", line(&job.title()), job.how())
		}))
}

/// The exit code that a job which is over gives whoever ordered it: its own,
/// but never the one that says that it is not over.
const fn code_of(job: &Job) -> i32 {
	match (job.exit, job.ended_by) {
		(Some(NOT_OVER), _) => 1,
		(Some(exit), _) => exit,
		(None, Some(_)) => 143,
		(None, None) => 1,
	}
}

/// How whoever ran a job is told that it was let go, after its number and how it
/// stands.
const LET_GO: &str = ", and goes on by itself.";

/// Whether the transcript of an agent has that it was let go from this job, which
/// it ran by that: as the result of a tool, and not as something it was told.
/// Somebody who only asked for the result reads other words.
pub(crate) fn has_let_go(transcript: &str, id: i64) -> bool {
	let begins = format!("foreman: job {id}, ");
	let is_it = |text: &str| {
		text.lines()
			.any(|it| it.starts_with(&begins) && it.contains(LET_GO))
	};
	transcript
		.lines()
		// Most of it is read no further than this.
		.filter(|it| it.contains(&begins))
		.filter_map(|it| serde_json::from_str::<Value>(it).ok())
		.any(|entry| {
			let parts = entry["message"]["content"].as_array();
			// Only the result of a tool has any.
			let mut results =
				parts.into_iter().flatten().map(|it| &it["content"]);
			results.any(|it| {
				let mut texts = it
					.as_array()
					.into_iter()
					.flatten()
					.filter_map(|it| it["text"].as_str());
				it.as_str().is_some_and(is_it) || texts.any(is_it)
			})
		})
}

/// What whoever watched is told of a job that is not over in time. `is_own` where
/// they ran it.
fn not_yet(
	read: &Connection,
	job: &Job,
	(most, is_own): (Duration, bool),
) -> Result<String> {
	let id = job.id;
	let how = if job.began_at.is_some() {
		let usual = line::usual(read, &job.project, &job.command, &job.host)?;
		let usual = usual.map_or_else(String::new, |it| {
			format!(" (the last time it took {})", lasting(it.seconds))
		});
		// Rounded: after the four minutes that were waited it ran for a moment
		// less, and is not to be said to have run for three.
		let ran = job.ran_ms / 1000;
		let ran = if ran >= 60 { ran + 30 } else { ran };
		format!("has run for {}{usual}", lasting(ran))
	} else {
		"still waits in line".to_owned()
	};
	let goes_on = if is_own {
		LET_GO
	} else {
		", and still goes on by itself."
	};
	let title = line(&job.title());
	let after = lasting(most.as_secs());
	let head = format!(
		"foreman: job {id}, {title}, {how}{goes_on} This is no result, and the \
		 exit code {NOT_OVER} says so. Do not run it again."
	);
	// Nobody coordinates it, so nobody would be given notes or its end.
	if job.subject.is_none() {
		return Ok(format!(
			"{head}\nIt is for no piece, and nobody else hears of its end: \
			 foreman wait {id} gives the result, or comes back like this after \
			 {after}. Call it again then. Take the result from there and not \
			 from its log: foreman cannot see who reads a log."
		));
	}
	Ok(format!(
		"{head}\n\
		 - An agent that can end now does: write what the job is for, what \
		 counts as passed and what comes next into a file, run foreman hand \
		 {id} --then <file>, or --if-failed <file> where nothing follows if it \
		 passes, and end with your report.\n\
		 - Whoever needs the result to go on, as a reviewer does: foreman wait \
		 {id}, which gives it, or comes back like this after {after}. Call it \
		 again then. Take the result from there and not from its log: foreman \
		 cannot see who reads a log.\n\
		 - Who coordinates goes on with other work or ends the turn, and is \
		 told once job {id} is over, unless somebody has asked for the result \
		 by then."
	))
}

/// Lets go of a job that is not over: it goes on by itself, and whoever
/// coordinates what it is for is told of its end unless somebody asks for the
/// result. Says whether it is let go: it may be over by now.
fn let_go(store: &mut Store, id: i64, is_own: bool) -> Result<bool> {
	let write = store.write()?;
	let job = job::find(&write, id)?;
	if job.ended_at.is_some() {
		return Ok(false);
	}
	if is_own {
		handover::keep(&write, &job, None, Moment::now())?;
		write.execute("UPDATE jobs SET watcher = NULL WHERE id = ?1", [id])?;
		write.commit()?;
	}
	Ok(true)
}

/// How a job is watched.
#[derive(Debug, Clone, Copy)]
pub struct Watching<'a> {
	/// The person's folder.
	pub home: &'a Path,
	/// Its number.
	pub id: i64,
	/// Whether it ends when whoever watches it is ended: so it does with who
	/// ordered it, and not with others.
	pub is_own: bool,
	/// For how long, where not to its end.
	pub most: Option<Duration>,
	/// What there is to share.
	pub settings: &'a Settings,
}

/// Watches a job, prints what came of it, and gives its exit code; or
/// [`NOT_OVER`] where it is not over in time. A record that is out of reach for
/// a while is tried again.
///
/// # Errors
/// That the job is not there, or was not done.
pub fn watch(store: &mut Store, how: &Watching) -> Result<i32> {
	heed();
	if let Ok(job) = job::find(store.read(), how.id) {
		if !job.host.is_empty() && job.is_here() {
			eprintln!(
				"foreman: foreman knows no computer {}, so this runs here, and \
				 counts as run there.",
				line(&job.host)
			);
		}
		// Several may be at work, and each is to know its own.
		eprintln!(
			"foreman: job {}, {}.{}",
			how.id,
			line(&job.title()),
			if how.most.is_some() {
				" With a pipe after this command its exit code is lost."
			} else {
				""
			}
		);
	}
	let mut watch = Watch {
		begun: Instant::now(),
		tidied: Instant::now(),
		told: None,
		has_said: false,
		has_begun: false,
		pause: Duration::from_millis(10),
	};
	let mut failing: Option<Instant> = None;
	loop {
		match watch.look(store, how) {
			Ok(Some(code)) => return Ok(code),
			Ok(None) => failing = None,
			Err(Trouble::Record(_))
				if failing.get_or_insert_with(Instant::now).elapsed()
					< TRIED => {}
			Err(error) => return Err(error),
		}
		thread::sleep(watch.pause);
		watch.pause = (watch.pause * 2).min(LOOK);
	}
}

/// A job that is being watched.
struct Watch {
	/// Since when.
	begun: Instant,
	/// When it was last seen to that its runner is there.
	tidied: Instant,
	/// When this process was told to end, and passed that on.
	told: Option<Instant>,
	/// Whether it was said that the job waits.
	has_said: bool,
	/// Whether it was seen that it began.
	has_begun: bool,
	/// How long until the next look.
	pause: Duration,
}

impl Watch {
	/// Looks at the job once. Gives the exit code once there is one.
	fn look(
		&mut self,
		store: &mut Store,
		how: &Watching,
	) -> Result<Option<i32>> {
		let id = how.id;
		let job = job::find(store.read(), id)?;
		if job.ended_at.is_some() {
			return finish(store, &job).map(Some);
		}
		if is_told() && self.told.is_none() {
			if !how.is_own {
				return Ok(Some(143));
			}
			let is_set = IS_INTERRUPTED.get();
			let word = if is_set.is_some_and(|it| it.load(Ordering::Relaxed)) {
				INTERRUPTED
			} else {
				GONE
			};
			// Where it cannot be written, the runner sees it by the end of this
			// process.
			let _ = store.write().map(|write| {
				let set = "UPDATE jobs SET watcher = ?2
					WHERE id = ?1 AND watcher IS NOT NULL";
				let _ = write.execute(set, params![id, word]);
				let _ = write.commit();
			});
			self.told = Some(Instant::now());
			return Ok(None);
		}
		if let Some(told) = self.told {
			if job.began_at.is_none() && is_gone(job.runner.as_deref()) {
				println!(
					"told to end while it waited; its place in line is kept"
				);
				return Ok(Some(143));
			}
			return Ok((told.elapsed() > ENDS_WITHIN).then_some(143));
		}
		if how.is_own && job.watcher.is_none() {
			println!(
				"foreman: job {id} was handed over meanwhile, and goes on by \
				 itself. This is no result."
			);
			return Ok(Some(NOT_OVER));
		}
		if self.tidied.elapsed() > TIDY {
			self.tidied = Instant::now();
			line::tidy(store, Moment::now())?;
			if job.began_at.is_none() && is_gone(job.runner.as_deref()) {
				return self.unmanned(store, how);
			}
		}
		if job.began_at.is_some() && !self.has_begun {
			self.has_begun = true;
			if let Some(lack) = &job.busy {
				eprintln!(
					"foreman: job {id} waited long enough for {}, and began \
					 anyway.",
					line::used_by_others(lack)
				);
			}
		}
		if !self.has_said
			&& job.began_at.is_none()
			&& self.begun.elapsed() > Duration::from_secs(1)
		{
			self.has_said = true;
			let jobs = job::open(store.read())?;
			eprintln!(
				"foreman: job {id} waits {}. It begins by itself; foreman \
				 stop {id} takes it back.{}",
				line::waits_for(&job, &jobs, how.settings),
				if job.is_alone {
					""
				} else {
					" One that is known to be short, by --minutes or by its \
					 last run, goes ahead where that delays nobody."
				}
			);
		}
		if let Some(most) = how.most.filter(|it| self.begun.elapsed() >= *it)
			&& let_go(store, id, how.is_own)?
		{
			// As it stands now.
			let job = job::find(store.read(), id)?;
			println!("{}", not_yet(store.read(), &job, (most, how.is_own))?);
			return Ok(Some(NOT_OVER));
		}
		Ok(None)
	}

	/// What becomes of a job in line whose runner is gone: nobody does it. It
	/// may have been given up, or stopped, in this very moment.
	fn unmanned(
		&self,
		store: &mut Store,
		how: &Watching,
	) -> Result<Option<i32>> {
		let write = store.write()?;
		let job = job::find(&write, how.id)?;
		if job.ended_at.is_some() || !is_gone(job.runner.as_deref()) {
			return Ok(None);
		}
		write.execute(
			&format!(
				"UPDATE jobs SET ended_at = ?2, ended_by = {} WHERE id = ?1",
				job::KEPT_REASON
			),
			params![how.id, Moment::now().0, EndedBy::GivenUp.name()],
		)?;
		write.commit()?;
		let said = refusal(how.home, how.id);
		let why = fs::read_to_string(&said).unwrap_or_default();
		let _ = fs::remove_file(&said);
		refused(if why.is_empty() {
			"the job did not run: its runner is gone".to_owned()
		} else {
			why
		})
	}
}

/// Prints what came of a job that is over, and gives its exit code.
fn finish(store: &mut Store, job: &Job) -> Result<i32> {
	let text = result(store.read(), job)?;
	handover::is_heard(store, job, Moment::now())?;
	// Whoever reads it may be gone.
	let mut out = std::io::stdout().lock();
	let _ = std::io::Write::write_all(&mut out, format!("{text}\n").as_bytes());
	Ok(code_of(job))
}

/// Watches a job of this folder's project that somebody ordered before, for its
/// result.
///
/// # Errors
/// That there is none such.
pub fn wait(
	(home, here): (&Path, &Path),
	store: &mut Store,
	id: i64,
) -> Result<i32> {
	let job = job::find(store.read(), id)?;
	runner::assert_of_here(home, here, &job)?;
	let settings = Settings::of(home, Path::new(&job.project));
	line::tidy(store, Moment::now())?;
	watch(
		store,
		&Watching {
			home,
			id,
			is_own: false,
			most: may_watch(&settings),
			settings: &settings,
		},
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_runner_gets_all_but_what_hands_over() {
		let words =
			["--as", "full", "--then", "n.md", "--", "x", "--then", "y"];
		let words: Vec<String> = words.map(str::to_owned).into();
		assert_eq!(
			words_for(&words, 7),
			[
				"run", "--job", "7", "--as", "full", "--", "x", "--then", "y"
			]
		);
	}

	#[test]
	fn words_stay_as_they_are_on_windows() {
		for (word, line) in [
			("a b", r#""a b""#),
			(r"C:\a b\", r#""C:\a b\\""#),
			(r#"say "x""#, r#""say \"x\"""#),
			(r#"a\"b"#, r#""a\\\"b""#),
			("", r#""""#),
		] {
			assert_eq!(quoted(word), line);
		}
	}

	/// A record with two jobs in line whose runner is gone. The person stopped
	/// the first.
	fn left_in_line(home: &Path) -> Store {
		let mut store = Store::open(&home.join("x.db")).expect("it opens");
		let write = store.write().expect("it is written");
		write
			.execute_batch(
				"INSERT INTO jobs (id, project, kind, command, folder, expects,
					is_alone, most_seconds, asked_at, runner, stop_asked_at)
				 VALUES (1, 'p', 'build', 'x', '/', 1, 0, 1, 1, '1:1 x', 7),
					(2, 'p', 'build', 'x', '/', 1, 0, 1, 1, '1:1 x', NULL)",
			)
			.expect("they are there");
		write.commit().expect("it is kept");
		store
	}

	/// Why each of the two ended.
	fn reasons(store: &Store) -> [Option<EndedBy>; 2] {
		[1, 2].map(|id| job::find(store.read(), id).expect("a job").ended_by)
	}

	/// What the two are to have ended for.
	const KEPT: [Option<EndedBy>; 2] =
		[Some(EndedBy::Person), Some(EndedBy::GivenUp)];

	#[test]
	fn a_runner_that_does_not_start_leaves_the_persons_stop() {
		let home = tempfile::tempdir().expect("a folder is made");
		let mut store = left_in_line(home.path());
		// Nothing can be started in a folder that is not there.
		let here = home.path().join("gone");
		for id in [1, 2] {
			let done = start((home.path(), &here), &mut store, id, &[]);
			assert!(done.is_err(), "it did not start");
		}
		assert_eq!(reasons(&store), KEPT);
	}

	#[test]
	fn a_place_without_a_runner_leaves_the_persons_stop() {
		let home = tempfile::tempdir().expect("a folder is made");
		let mut store = left_in_line(home.path());
		let now = Instant::now();
		let watch = Watch {
			begun: now,
			tidied: now,
			told: None,
			has_said: false,
			has_begun: false,
			pause: LOOK,
		};
		let settings = Settings::default();
		for id in [1, 2] {
			let how = Watching {
				home: home.path(),
				id,
				is_own: true,
				most: None,
				settings: &settings,
			};
			assert!(watch.unmanned(&mut store, &how).is_err(), "nobody did it");
		}
		assert_eq!(reasons(&store), KEPT);
	}
}
