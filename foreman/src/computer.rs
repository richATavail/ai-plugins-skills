//! Another computer of the person's, as it is reached: over the SSH that is set
//! up already, and nothing else. No port is opened, and no key is kept.

use std::{
	env,
	io::{BufRead, BufReader, Read, Write},
	path::Path,
	process::{Child, ChildStdin, Command, Stdio},
	sync::{
		Arc, Mutex,
		mpsc::{Receiver, RecvTimeoutError, channel},
	},
	thread,
	time::{Duration, Instant},
};

use rusqlite::Connection;
use serde::de::DeserializeOwned;

use crate::{
	git,
	text::{Moment, line},
	there::{self, Ask, Hello, Said},
	trouble::{Result, Trouble, refused},
	worktrees::on_disk,
};

/// What SSH is told each time: to ask nobody anything, to end by itself when
/// the other computer is gone, and to go on only with one that it knows.
const OPTIONS: [&str; 5] = [
	"BatchMode=yes",
	"StrictHostKeyChecking=yes",
	"ConnectTimeout=15",
	"ServerAliveInterval=10",
	"ServerAliveCountMax=3",
];

/// How long an answer may take that needs no work.
pub const SOON: Duration = Duration::from_secs(60);

/// A computer that the person named.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Computer {
	/// What it is called here, `windows`.
	pub name: String,
	/// By what SSH knows it.
	pub ssh: String,
	/// The program there, as its shell takes it.
	pub program: String,
	/// How much of its disk has to be free for a job to start there, in GB,
	/// where the person said so; 0 for no matter how much.
	pub free_disk_gb: Option<u64>,
	/// Whether each worktree has a folder of its own there, and not all of a
	/// project one.
	pub worktree_folders: bool,
	/// The words of a command that each command of a job is run with there,
	/// before its own, such as a container's; see
	/// [`crate::runner::wrap::Wrap`]. None for as it is.
	pub run_in: Vec<String>,
	/// The command that ends there what the job left in that; none for none.
	pub stop_with: Vec<String>,
	/// Whether jobs there give way to all else that runs.
	pub low_priority: bool,
	/// What the person wrote of it that was not understood. No job goes there
	/// with that: it may be what they meant to put around each.
	pub mistakes: Vec<String>,
}

/// How much of the disk there has to be free where nobody said, in GB.
pub const FREE_DISK_GB: u64 = 10;

impl Computer {
	/// Whether a word may be handed to SSH as a computer: it must be read as
	/// nothing else.
	#[must_use]
	pub fn is_address(word: &str) -> bool {
		!word.is_empty()
			&& !word.starts_with('-')
			&& word
				.chars()
				.all(|it| it.is_ascii_alphanumeric() || "@._-".contains(it))
	}

	/// Whether a word names a program there in every shell alike.
	#[must_use]
	pub fn is_program(word: &str) -> bool {
		!word.is_empty()
			&& !word.starts_with('-')
			&& word
				.chars()
				.all(|it| it.is_ascii_alphanumeric() || r":\/._-".contains(it))
	}

	/// Whether it is set up whole.
	#[must_use]
	pub const fn is_whole(&self) -> bool {
		!self.ssh.is_empty() && !self.program.is_empty()
	}

	/// Refuses a job where something set for it was not understood.
	///
	/// # Errors
	/// That it is so, and what.
	pub fn assert_understood(&self) -> Result<()> {
		if self.mistakes.is_empty() {
			return Ok(());
		}
		refused(format!(
			"~/.claude/foreman.toml is not right about {}, so no job goes there: \
			 {}. The person mends that",
			self.name,
			line(&self.mistakes.join("; "))
		))
	}

	/// Refuses a job where the foreman there does not know what the person set:
	/// it would leave that out and not say so.
	///
	/// # Errors
	/// That it is so, and what it does not know.
	pub fn assert_heeded(&self, hello: &Hello) -> Result<()> {
		if hello.has_wraps {
			return Ok(());
		}
		let set = [
			("run_in", !self.run_in.is_empty()),
			("stop_with", !self.stop_with.is_empty()),
			("low_priority", self.low_priority),
			("worktree_folders", self.worktree_folders),
			("free_disk_gb", self.free_disk_gb.is_some_and(|it| it > 0)),
		];
		let set: Vec<&str> =
			set.iter().filter(|it| it.1).map(|it| it.0).collect();
		if set.is_empty() {
			return Ok(());
		}
		refused(format!(
			"foreman {} is on {name}, which does not know {}, as set under \
			 [computers.{name}] in ~/.claude/foreman.toml: nothing was sent. \
			 foreman computer remove {name} and add put this one there",
			line(&hello.version),
			set.join(", "),
			name = self.name,
		))
	}

	/// Refuses a job where too little is free on the disk there.
	///
	/// # Errors
	/// That it is so. One that does not tell is not held up.
	pub fn assert_has_disk(&self, room: there::Room) -> Result<()> {
		let least = self.free_disk_gb.unwrap_or(FREE_DISK_GB);
		match room.disk {
			Some(free) if free < least.saturating_mul(1_000_000_000) => {
				refused(format!(
					"{name} has {} free on its disk, and a job there needs {least} \
					 GB: nothing was sent, and nothing deleted. The person can make \
					 room there, or set another free_disk_gb under \
					 [computers.{name}] in ~/.claude/foreman.toml",
					on_disk(free),
					name = self.name,
				))
			}
			_ => Ok(()),
		}
	}

	/// The words that begin a call of `ssh` or `sftp`.
	pub(crate) fn words(program: &str) -> Vec<String> {
		// The tests have ones that go nowhere.
		let own = cfg!(debug_assertions)
			.then(|| {
				let name = format!("FOREMAN_TEST_{}", program.to_uppercase());
				env::var(name).ok()
			})
			.flatten();
		let mut words = vec![own.unwrap_or_else(|| program.to_owned())];
		for option in OPTIONS {
			words.extend(["-o".to_owned(), option.to_owned()]);
		}
		words
	}

	/// SSH, about to run the program there.
	fn command(&self) -> Command {
		let words = Self::words("ssh");
		let mut command = Command::new(&words[0]);
		command
			.args(&words[1..])
			.arg("-T")
			.arg("--")
			.arg(&self.ssh)
			.arg(format!("{} there", self.program));
		#[cfg(windows)]
		std::os::windows::process::CommandExt::creation_flags(
			&mut command,
			0x0800_0000,
		);
		command
	}

	/// The git that sends a commit of the project at `root` there.
	#[must_use]
	pub fn sending(&self, root: &Path, project: &str, commit: &str) -> Command {
		let program = format!("--receive-pack={} there receive", self.program);
		let to = format!("{}:{project}", self.ssh);
		let what = format!("+{commit}:{}", there::REF);
		let arguments =
			["push", "--quiet", "--no-verify", &program, &to, &what];
		let mut command = git::command(root, &arguments);
		let quoted = |word: &String| format!("'{}'", word.replace('\'', ""));
		let ssh: Vec<String> = Self::words("ssh").iter().map(quoted).collect();
		command
			.env("GIT_SSH_COMMAND", ssh.join(" "))
			.env("GIT_SSH_VARIANT", "ssh")
			.env("GIT_TERMINAL_PROMPT", "0");
		command
	}
}

/// What is known of a computer since foreman last used it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
	/// What it is called here.
	pub name: String,
	/// When it last answered.
	pub at: Option<Moment>,
	/// Since when it does not, and why.
	pub silent: Option<(Moment, String)>,
	/// What there was of it then.
	pub room: there::Room,
}

/// What is known of each computer that was used.
///
/// # Errors
/// That it could not be read.
pub fn seen(read: &Connection) -> Result<Vec<Seen>> {
	let mut asked = read.prepare_cached(
		"SELECT name, seen_at, silent_since, why, memory, free, cores
		 FROM computers ORDER BY name",
	)?;
	let rows = asked.query_map([], |row| {
		let count = |at| {
			let it: i64 = row.get(at)?;
			Ok::<_, rusqlite::Error>(u64::try_from(it).unwrap_or(0))
		};
		let why: Option<String> = row.get(3)?;
		Ok(Seen {
			name: row.get(0)?,
			at: row.get::<_, Option<i64>>(1)?.map(Moment),
			silent: row
				.get::<_, Option<i64>>(2)?
				.map(|at| (Moment(at), why.unwrap_or_default())),
			room: there::Room {
				memory: count(4)?,
				free: count(5)?,
				cores: count(6)?,
				disk: None,
			},
		})
	})?;
	Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Why nothing came of a question.
#[derive(Debug)]
pub enum Lost {
	/// It does not answer, and why as far as it is known.
	Silent(String),
	/// It answered that it will not.
	No(String),
	/// It answered that it cannot now, and did so for as long as it was asked.
	Later(String),
}

impl Lost {
	/// Why, in words.
	#[must_use]
	pub fn words(&self) -> &str {
		match self {
			Self::Silent(why) | Self::No(why) | Self::Later(why) => why,
		}
	}
}

/// A connection to the program there.
#[derive(Debug)]
pub struct Line {
	/// SSH.
	child: Child,
	/// Where questions go.
	stdin: ChildStdin,
	/// Where the answers come from.
	heard: Receiver<Said<serde_json::Value>>,
	/// What SSH, or the program there, said beside them last.
	beside: Arc<Mutex<String>>,
}

impl Drop for Line {
	fn drop(&mut self) {
		let _ = self.child.kill();
		let _ = self.child.wait();
	}
}

impl Line {
	/// Connects. Whether anybody answers is known by the first question.
	///
	/// # Errors
	/// That SSH could not be started.
	pub fn open(computer: &Computer) -> Result<Self> {
		let mut child = computer
			.command()
			.stdin(Stdio::piped())
			.stdout(Stdio::piped())
			.stderr(Stdio::piped())
			.spawn()
			.map_err(|error| {
				Trouble::File("ssh could not be started".into(), error)
			})?;
		let none = || Trouble::Refused("ssh has no output".into());
		let stdin = child.stdin.take().ok_or_else(none)?;
		let stdout = child.stdout.take().ok_or_else(none)?;
		let stderr = child.stderr.take().ok_or_else(none)?;
		let (tell, heard) = channel();
		thread::spawn(move || {
			for said in lines(stdout) {
				if let Some(said) = there::read_answer(&said)
					&& tell.send(said).is_err()
				{
					break;
				}
			}
		});
		let beside = Arc::new(Mutex::new(String::new()));
		let into = Arc::clone(&beside);
		thread::spawn(move || {
			for said in lines(stderr) {
				let said = line(&said);
				// A warning of SSH's on every call explains nothing.
				if !said.is_empty()
					&& !said.starts_with("**")
					&& let Ok(mut into) = into.lock()
				{
					*into = said;
				}
			}
		});
		Ok(Self {
			child,
			stdin,
			heard,
			beside,
		})
	}

	/// Asks something, and waits for the answer; once more where it cannot be
	/// given just now. `goes_on` is asked meanwhile whether to wait any longer.
	///
	/// # Errors
	/// That there is no answer, or that it is no. After no answer the
	/// connection is of no use any more.
	pub fn ask<T: DeserializeOwned>(
		&mut self,
		asked: &Ask,
		within: Duration,
		mut goes_on: impl FnMut() -> bool,
	) -> std::result::Result<T, Lost> {
		let text = serde_json::to_string(asked).unwrap_or_default();
		let say = |line: &mut ChildStdin| {
			let sent = writeln!(line, "{text}");
			let _ = sent.and_then(|()| line.flush());
		};
		say(&mut self.stdin);
		let begun = Instant::now();
		loop {
			match self.heard.recv_timeout(Duration::from_millis(200)) {
				Ok(Said::No(why)) => return Err(Lost::No(line(&why))),
				Ok(Said::Later(why)) => {
					if begun.elapsed() > within || !goes_on() {
						return Err(Lost::Later(line(&why)));
					}
					thread::sleep(Duration::from_millis(500));
					say(&mut self.stdin);
				}
				Ok(Said::Ok(it)) => {
					return serde_json::from_value(it).map_err(|why| {
						Lost::No(format!("its answer is not understood: {why}"))
					});
				}
				Err(RecvTimeoutError::Disconnected) => {
					return Err(Lost::Silent(self.why()));
				}
				Err(RecvTimeoutError::Timeout) => {
					if begun.elapsed() > within || !goes_on() {
						return Err(Lost::Silent("it does not answer".into()));
					}
				}
			}
		}
	}

	/// Asks which program it is.
	///
	/// # Errors
	/// See [`Self::ask`].
	pub fn hello(
		&mut self,
		goes_on: impl FnMut() -> bool,
	) -> std::result::Result<Hello, Lost> {
		self.ask(&Ask::Hello, SOON, goes_on)
	}

	/// Why it ended, by what was said beside.
	fn why(&mut self) -> String {
		let _ = self.child.wait();
		// The other thread may still read what came last.
		thread::sleep(Duration::from_millis(100));
		let said = self.beside.lock().map(|it| it.clone());
		let said = said.unwrap_or_default();
		if said.is_empty() {
			"the connection ended".into()
		} else {
			said
		}
	}
}

/// The lines of some output, whatever is in them.
fn lines(from: impl Read) -> impl Iterator<Item = String> {
	let mut from = BufReader::new(from);
	std::iter::from_fn(move || {
		let mut line = Vec::new();
		let count = from.read_until(b'\n', &mut line).ok()?;
		(count > 0).then(|| String::from_utf8_lossy(&line).into_owned())
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_computer_is_named_by_nothing_that_ssh_or_a_shell_reads_otherwise() {
		for right in ["winbox", "me@192.168.1.4", "pc.local"] {
			assert!(Computer::is_address(right), "{right}");
		}
		for wrong in ["", "-oProxyCommand=x", "a b", "a;b", "a:b", "$x"] {
			assert!(!Computer::is_address(wrong), "{wrong}");
		}
		for right in [r"C:\Users\x\foreman.exe", ".claude/foreman/foreman"] {
			assert!(Computer::is_program(right), "{right}");
		}
		for wrong in ["", "a b", "a;b", "-x", "$(x)", "~/x"] {
			assert!(!Computer::is_program(wrong), "{wrong}");
		}
	}
}
