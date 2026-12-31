//! The program's view in a terminal of the test's own, as a person has it.
#![allow(dead_code, reason = "each test file uses some of it")]

use std::{
	env, fs,
	io::{Read, Write},
	path::{Path, PathBuf},
	sync::mpsc::{Receiver, channel},
	thread,
	time::{Duration, Instant},
};

use portable_pty::{
	Child, CommandBuilder, MasterPty, PtySize, native_pty_system,
};

use crate::common::Ground;

/// The longest anything may take to show.
pub const PATIENCE: Duration = Duration::from_secs(15);

/// The program showing the view, and the terminal it does so in.
pub struct Shown {
	/// The program.
	pub child: Box<dyn Child + Send + Sync>,
	/// What the person types goes in here.
	pub keys: Box<dyn Write + Send>,
	/// The terminal's own side.
	pub master: Box<dyn MasterPty + Send>,
	/// What the program writes, as it comes.
	pub output: Receiver<Vec<u8>>,
	/// The terminal as all of that has left it.
	pub screen: vt100::Parser,
	/// All that it wrote.
	written: Vec<u8>,
}

impl Shown {
	/// Starts the view of a ground's project in a window of this size. With a
	/// folder of programs those are found first.
	pub fn of(
		ground: &Ground,
		(cols, rows): (u16, u16),
		programs: Option<&Path>,
	) -> Self {
		let size = PtySize {
			rows,
			cols,
			..PtySize::default()
		};
		let pair = native_pty_system().openpty(size).expect("a terminal");
		let mut command = CommandBuilder::new(env!("CARGO_BIN_EXE_foreman"));
		command.env_remove("FOREMAN_JOB");
		command.arg("view");
		command.cwd(&ground.root);
		command.env("HOME", ground.folder.join("home"));
		command.env("TERM", "xterm-256color");
		// As over a network, where the terminal is asked to copy: the clipboard
		// is the person's.
		command.env("SSH_CONNECTION", "10.0.0.2 50000 10.0.0.1 22");
		command.env_remove("NO_COLOR");
		if let Some(programs) = programs {
			let path = env::var("PATH").unwrap_or_default();
			command.env("PATH", format!("{}:{path}", programs.display()));
		}
		let child = pair.slave.spawn_command(command).expect("it starts");
		drop(pair.slave);
		let mut reader = pair.master.try_clone_reader().expect("it is read");
		let (sender, output) = channel();
		thread::spawn(move || {
			let mut buffer = [0; 4096];
			while let Ok(count @ 1..) = reader.read(&mut buffer) {
				if sender.send(buffer[..count].to_vec()).is_err() {
					break;
				}
			}
		});
		Self {
			child,
			keys: pair.master.take_writer().expect("it can be typed to"),
			master: pair.master,
			output,
			screen: vt100::Parser::new(rows, cols, 0),
			written: Vec::new(),
		}
	}

	/// Takes in what the program has written by now, waiting a little for it.
	pub fn take(&mut self) {
		if let Ok(bytes) = self.output.recv_timeout(Duration::from_millis(40)) {
			self.screen.process(&bytes);
			self.written.extend(&bytes);
		}
	}

	/// Takes in all that comes until nothing does for a moment.
	pub fn settle(&mut self) {
		while let Ok(bytes) =
			self.output.recv_timeout(Duration::from_millis(60))
		{
			self.screen.process(&bytes);
			self.written.extend(&bytes);
		}
	}

	/// What is on the screen.
	pub fn text(&self) -> String {
		self.screen.screen().contents()
	}

	/// Waits until the screen is as `is_so` says.
	pub fn until(
		&mut self,
		what: &str,
		is_so: impl Fn(&str) -> bool,
	) -> String {
		let begun = Instant::now();
		loop {
			let mut text = self.text();
			if is_so(&text) {
				// The rest of a drawing may still be on its way.
				self.settle();
				text = self.text();
				if is_so(&text) {
					return text;
				}
			}
			assert!(begun.elapsed() < PATIENCE, "never {what}:\n{text}");
			self.take();
		}
	}

	/// Waits until this is shown, and gives the screen.
	pub fn see(&mut self, words: &str) -> String {
		self.until(words, |text| text.contains(words))
	}

	/// Waits until this is not shown any more.
	pub fn lose(&mut self, words: &str) -> String {
		self.until(&format!("without {words}"), |text| !text.contains(words))
	}

	/// Where some words begin on the screen, as a terminal counts: the column,
	/// and the row.
	pub fn place_of(&self, words: &str) -> (usize, usize) {
		let screen = self.screen.screen();
		let mut lines = screen.rows(0, screen.size().1).zip(1..);
		let at = lines.find_map(|(line, row): (String, usize)| {
			let before = &line[..line.find(words)?];
			Some((before.chars().count() + 1, row))
		});
		at.unwrap_or_else(|| panic!("no {words}:\n{}", self.text()))
	}

	/// Clicks on some words, once they are shown.
	pub fn click(&mut self, words: &str) {
		self.see(words);
		let (column, row) = self.place_of(words);
		let at = format!("{column};{row}");
		self.press(&format!("\x1b[<0;{at}M\x1b[<0;{at}m"));
	}

	/// Drags over some words that are shown.
	pub fn drag(&mut self, words: &str) {
		let (from, row) = self.place_of(words);
		let to = from + words.chars().count() - 1;
		self.press(&format!("\x1b[<0;{from};{row}M\x1b[<32;{to};{row}M"));
		self.press(&format!("\x1b[<0;{to};{row}m"));
	}

	/// How often the terminal was asked to copy, and what last, in the 64
	/// characters in which it is told.
	pub fn copied(&self) -> (usize, String) {
		let written = String::from_utf8_lossy(&self.written);
		let all: Vec<&str> = written.split("\x1b]52;c;").skip(1).collect();
		let last = all.last().and_then(|it| it.split('\x07').next());
		(all.len(), last.unwrap_or_default().to_owned())
	}

	/// Waits until the keys at the foot have stood long enough to be clicked.
	pub fn rest(&mut self) {
		thread::sleep(Duration::from_millis(700));
		self.settle();
	}

	/// Clicks on a key at the foot, and waits for what comes of it.
	pub fn click_key(&mut self, key: &str, wanted: &str) -> String {
		self.rest();
		self.click(key);
		self.see(wanted)
	}

	/// Presses a key that acts on what is selected until something is there. On a
	/// slow computer the list may have changed just before: the view asks to
	/// press it again then, as a person would.
	pub fn press_for(&mut self, key: &str, wanted: &str) -> String {
		self.press(key);
		loop {
			let text = self.until(wanted, |text| {
				text.contains(wanted) || text.contains("press it again")
			});
			if text.contains(wanted) {
				return text;
			}
			std::thread::sleep(Duration::from_millis(1500));
			// That may have been said to an earlier key.
			self.settle();
			if self.text().contains(wanted) {
				continue;
			}
			self.press(key);
		}
	}

	/// Presses keys.
	pub fn press(&mut self, keys: &str) {
		self.keys.write_all(keys.as_bytes()).expect("it is typed");
		self.keys.flush().expect("it is typed");
	}

	/// Keeps the screen as text, where somebody wants to look at it.
	pub fn keep(&self, name: &str) {
		if let Ok(folder) = env::var("FOREMAN_TEST_SCREENS") {
			let path = PathBuf::from(folder).join(format!("{name}.txt"));
			fs::write(path, self.text()).expect("it is kept");
		}
	}

	/// Quits, and has the program end well and give the terminal back.
	pub fn quit(&mut self) {
		self.press("q");
		self.ends();
	}

	/// Waits for the program's end, which is to be a good one.
	pub fn ends(&mut self) {
		let begun = Instant::now();
		while begun.elapsed() < PATIENCE {
			self.take();
			if let Some(status) = self.child.try_wait().expect("it is asked") {
				assert!(status.success(), "{status:?}");
				for _ in 0..5 {
					self.take();
				}
				assert!(!self.screen.screen().alternate_screen());
				return;
			}
		}
		panic!("it did not end");
	}
}

impl Drop for Shown {
	fn drop(&mut self) {
		let _ = self.child.kill();
		let _ = self.child.wait();
	}
}
