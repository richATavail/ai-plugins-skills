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

use serde::de::DeserializeOwned;

use crate::{
	git,
	text::line,
	there::{self, Ask, Hello, Said},
	trouble::{Result, Trouble},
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
}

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

	/// The words that begin a call of SSH.
	fn ssh_words() -> Vec<String> {
		// The tests have one that goes nowhere.
		let program = cfg!(debug_assertions)
			.then(|| env::var("FOREMAN_TEST_SSH").ok())
			.flatten();
		let mut words = vec![program.unwrap_or_else(|| "ssh".into())];
		for option in OPTIONS {
			words.extend(["-o".to_owned(), option.to_owned()]);
		}
		words
	}

	/// SSH, about to run the program there.
	fn command(&self) -> Command {
		let words = Self::ssh_words();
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
		let ssh: Vec<String> = Self::ssh_words().iter().map(quoted).collect();
		command
			.env("GIT_SSH_COMMAND", ssh.join(" "))
			.env("GIT_SSH_VARIANT", "ssh")
			.env("GIT_TERMINAL_PROMPT", "0");
		command
	}
}

/// Why nothing came of a question.
#[derive(Debug)]
pub enum Lost {
	/// It does not answer, and why as far as it is known.
	Silent(String),
	/// It answered that it will not.
	No(String),
}

impl Lost {
	/// Why, in words.
	#[must_use]
	pub fn words(&self) -> &str {
		match self {
			Self::Silent(why) | Self::No(why) => why,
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

	/// Asks something, and waits for the answer. `goes_on` is asked meanwhile
	/// whether to wait any longer.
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
		let sent = writeln!(self.stdin, "{text}");
		let _ = sent.and_then(|()| self.stdin.flush());
		let begun = Instant::now();
		loop {
			match self.heard.recv_timeout(Duration::from_millis(200)) {
				Ok(Said::No(why)) => return Err(Lost::No(line(&why))),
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
	/// See [`Self::ask`]; also that it is one that this one does not
	/// understand.
	pub fn hello(
		&mut self,
		goes_on: impl FnMut() -> bool,
	) -> std::result::Result<Hello, Lost> {
		let hello: Hello = self.ask(&Ask::Hello, SOON, goes_on)?;
		if hello.form == there::FORM {
			Ok(hello)
		} else {
			Err(Lost::No(format!(
				"foreman {} is there, which does not understand foreman {}",
				line(&hello.version),
				env!("CARGO_PKG_VERSION")
			)))
		}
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
