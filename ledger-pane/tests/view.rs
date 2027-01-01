//! The built program's view, in a terminal of the test's own. The person's
//! home folder is one of the test's too, so that no settings of theirs count.

// Windows' own terminal has to be asked for in other ways, and is tried by
// hand.
#![cfg(unix)]

mod common;

use std::{
	fs,
	io::{Read, Write},
	path::Path,
	process::{Command, Stdio},
	sync::mpsc::{Receiver, channel},
	thread,
	time::{Duration, Instant},
};

use common::{Held, ROOT, project};
use ledger_pane::{
	item::{By, ItemKind, Outcome, Raiser, Said, Settlement},
	project::Project,
	store::{Ledger, NewTicket},
};
use portable_pty::{
	Child, CommandBuilder, MasterPty, PtySize, native_pty_system,
};
use tempfile::TempDir;

/// The longest anything may take to show.
const PATIENCE: Duration = Duration::from_secs(20);

/// Opens the first project, and in it the topic of what is in none.
const INTO: &str = "\r\r";

/// The program showing the view, and the terminal it does so in.
struct Shown {
	/// The program.
	child: Box<dyn Child + Send + Sync>,
	/// What the person types goes in here.
	keys: Box<dyn Write + Send>,
	/// The terminal's own side, held for as long as the program runs.
	master: Box<dyn MasterPty + Send>,
	/// What the program writes, as it comes.
	output: Receiver<Vec<u8>>,
	/// The terminal as all of that has left it.
	screen: vt100::Parser,
	/// All of it, as written.
	written: Vec<u8>,
	/// The person's home folder.
	home: TempDir,
}

impl Shown {
	/// Starts the view on a ledger.
	fn new(database: &Path) -> Self {
		Self::opened(database, &[])
	}

	/// The same with more options.
	fn opened(database: &Path, options: &[&str]) -> Self {
		Self::within(database, options, None)
	}

	/// The same with more options, where programs of the test's own in a folder
	/// are found first.
	fn with_path(database: &Path, options: &[&str], first: &Path) -> Self {
		Self::started(database, options, None, Some(first))
	}

	/// The same, started in a folder; else in the person's home.
	fn within(
		database: &Path,
		options: &[&str],
		folder: Option<&Path>,
	) -> Self {
		Self::started(database, options, folder, None)
	}

	/// Starts the view with all of that.
	fn started(
		database: &Path,
		options: &[&str],
		folder: Option<&Path>,
		first: Option<&Path>,
	) -> Self {
		let home = TempDir::new().expect("a folder can be made");
		let size = PtySize {
			rows: 24,
			cols: 112,
			..PtySize::default()
		};
		let pair = native_pty_system().openpty(size).expect("a terminal");
		let mut command =
			CommandBuilder::new(env!("CARGO_BIN_EXE_ledger-pane"));
		command.args(["view", "--database"]);
		command.arg(database);
		command.args(options);
		command.cwd(folder.unwrap_or(home.path()));
		command.env("HOME", home.path());
		command.env("TERM", "xterm-256color");
		command.env_remove("NO_COLOR");
		// As over a network, where the terminal is asked to copy: the clipboard
		// is the person's.
		command.env("SSH_CONNECTION", "10.0.0.2 50000 10.0.0.1 22");
		if let Some(first) = first {
			let path = std::env::var("PATH").unwrap_or_default();
			command.env("PATH", format!("{}:{path}", first.display()));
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
			screen: vt100::Parser::new(24, 112, 0),
			written: Vec::new(),
			home,
		}
	}

	/// Takes in what the program has written by now, waiting a little for it.
	fn take(&mut self) {
		if let Ok(bytes) = self.output.recv_timeout(Duration::from_millis(50)) {
			self.screen.process(&bytes);
			self.written.extend(bytes);
		}
	}

	/// Waits until the screen is as `is_so` says.
	fn until(&mut self, what: &str, is_so: impl Fn(&vt100::Screen) -> bool) {
		let begun = Instant::now();
		while !is_so(self.screen.screen()) {
			let shown = self.screen.screen().contents();
			assert!(begun.elapsed() < PATIENCE, "not {what}:\n{shown}");
			self.take();
		}
	}

	/// Waits until the screen shows some words.
	fn see(&mut self, words: &str) {
		self.until(words, |screen| screen.contents().contains(words));
	}

	/// Types.
	fn press(&mut self, keys: &str) {
		self.keys.write_all(keys.as_bytes()).expect("it reads");
		self.keys.flush().expect("it reads");
	}

	/// Writes the person's settings.
	fn set(&self, settings: &str) {
		let folder = self.home.path().join(".claude/ledger-pane");
		fs::create_dir_all(&folder).expect("a folder can be made");
		fs::write(folder.join("view.toml"), settings).expect("it is written");
	}

	/// The first place that shows some words, by its line and column.
	fn place_of(&self, words: &str) -> (u16, u16) {
		let screen = self.screen.screen();
		let mut lines = screen.rows(0, screen.size().1).zip(0..);
		let at = lines.find_map(|(line, row)| {
			let before = &line[..line.find(words)?];
			Some((row, u16::try_from(before.chars().count()).ok()?))
		});
		at.unwrap_or_else(|| panic!("no {words}:\n{}", screen.contents()))
	}

	/// Clicks on a place.
	fn click(&mut self, (line, column): (u16, u16)) {
		let at = format!("{};{}", column + 1, line + 1);
		self.press(&format!("\x1b[<0;{at}M\x1b[<0;{at}m"));
	}

	/// Waits for the program to end, and returns whether it did well.
	fn end(&mut self) -> bool {
		let begun = Instant::now();
		loop {
			self.take();
			if let Some(status) = self.child.try_wait().expect("it is a child")
			{
				// What it wrote last may still be on its way.
				while let Ok(bytes) =
					self.output.recv_timeout(Duration::from_millis(200))
				{
					self.screen.process(&bytes);
					self.written.extend(bytes);
				}
				return status.success();
			}
			assert!(begun.elapsed() < PATIENCE, "it goes on");
		}
	}

	/// Whether the terminal is as a program finds it: its own screen shown,
	/// the cursor on it, and neither the mouse nor pastes taken.
	fn is_put_back(&self) -> bool {
		let screen = self.screen.screen();
		!screen.alternate_screen()
			&& !screen.hide_cursor()
			&& !screen.bracketed_paste()
			&& screen.mouse_protocol_mode() == vt100::MouseProtocolMode::None
	}
}

impl Drop for Shown {
	/// A test that fails leaves no program running.
	fn drop(&mut self) {
		let _ = self.child.kill();
	}
}

/// A ledger with one decision, and its ID.
fn asked(held: &Held, title: &str) -> String {
	let options = ["Stripe", "Adyen"].map(str::to_owned);
	held.ledger()
		.open_decision(&project(), None, title, &options)
		.expect("it is written")
		.id
}

/// Opened by foreman's view, it says how to come back there, and does so in
/// each of the ways that one has.
#[test]
fn the_way_back_to_foreman_is_named_and_works() {
	let held = Held::new();
	let id = asked(&held, "Which provider?");
	let options = ["--from-foreman", "--decision", &id];
	for way in ["q", "\x1b", "click"] {
		let mut shown = Shown::opened(&held.path, &options);
		shown.see("esc back to foreman");
		assert!(!shown.screen.screen().contents().contains("q quit"));
		if way == "click" {
			thread::sleep(STILL);
			shown.click(shown.place_of("esc back to foreman"));
		} else {
			shown.press(way);
		}
		assert!(shown.end(), "{way}");
		assert!(shown.is_put_back(), "{way}");
	}
	// Whoever went further goes back a step at a time.
	let mut shown = Shown::opened(&held.path, &["--from-foreman"]);
	shown.see("esc back to foreman");
	shown.press("\r");
	shown.see("All › project");
	shown.see("q back to foreman");
	shown.press("\x1b");
	shown.see("esc back to foreman");
	shown.press("\x1b");
	assert!(shown.end());
	// By itself it leads nowhere else, and Esc does not end it.
	let mut shown = Shown::new(&held.path);
	shown.see("q quit");
	shown.press("\x1b");
	shown.press("?");
	shown.see("any key back");
}

/// The person's whole way: they find the question, answer it, and the agent
/// that asked has the answer.
#[test]
fn an_answer_given_here_reaches_the_ledger() {
	let held = Held::new();
	let id = asked(&held, "Which provider?");
	let mut shown = Shown::new(&held.path);
	// Started in a folder the ledger does not know, it opens at them all, and
	// the trail leads back there.
	shown.see("1 ?  0 ●");
	shown.press("\r");
	shown.see("All › project");
	shown.click(shown.place_of("All"));
	shown.until("at them all", |screen| !screen.contents().contains('›'));
	shown.see("1 ?  0 ●");
	shown.press(INTO);
	shown.see("Adyen");
	shown.press("2");
	shown.see("Saved. The agent sees it");
	shown.see("answered: Adyen");
	shown.press("3");
	shown.see("Reply to");
	shown.press("quick\x1b\rone");
	shown.see("one");
	shown.press("\r");
	shown.see("answered: quick one");
	let raiser = held.ledger().contents(ROOT).expect("it reads").items[0]
		.raiser
		.clone();
	let answers = held.ledger().answers(ROOT, &raiser).expect("it reads");
	assert_eq!(answers[0].id, id);
	assert_eq!(answers[0].said, Said::Reply("quick\none".to_owned()));
	shown.press("q");
	assert!(shown.end() && shown.is_put_back());
}

/// The mouse alone is enough to choose an option.
#[test]
fn an_option_is_answered_with_by_a_click() {
	let held = Held::new();
	asked(&held, "Which provider?");
	let mut shown = Shown::new(&held.path);
	shown.see("1 ?  0 ●");
	shown.press(INTO);
	shown.see("Adyen");
	thread::sleep(STILL);
	shown.click(shown.place_of("Adyen"));
	shown.see("answered: Adyen");
	thread::sleep(STILL);
	shown.click(shown.place_of("Something else"));
	shown.see("Reply to");
	shown.press("\x1b");
	shown.see("r resolve");
	thread::sleep(STILL);
	shown.click(shown.place_of("Stripe"));
	shown.see("answered: Stripe");
	shown.press("q");
	assert!(shown.end() && shown.is_put_back());
}

/// A row opened by a double click may move, and put an option where the row
/// was: the second click must not answer with it.
#[test]
fn a_double_click_answers_nothing() {
	let held = Held::new();
	let titles = (1..=30).map(|n| format!("Question {n:02}?"));
	for title in titles {
		asked(&held, &title);
	}
	let mut shown = Shown::new(&held.path);
	shown.see("30 ?");
	shown.set("layout = \"stacked\"\n");
	shown.press("\ri");
	shown.see("Question 22?");
	shown.until("in one column", |screen| !screen.contents().contains('│'));
	// Opened, this one is moved up by the two lines its details have no room
	// for, and its second option is where it was.
	let place = shown.place_of("Question 22?");
	for _ in 0..3 {
		shown.click(place);
	}
	shown.see("Something else");
	assert_eq!(shown.place_of("Adyen").0, place.0);
	shown.press("?");
	shown.see("Y whole thread");
	assert_eq!(answers(&held), [""; 0]);
}

/// What is said of a click that is not taken.
const REFUSED: &str = "Options just moved. Click again.";

/// Longer than options must have been still, or two clicks of a double one
/// are apart.
const STILL: Duration = Duration::from_millis(900);

/// The person aims at what is on the screen, and by the time of the click a
/// key or the wheel may have put something else there.
#[test]
fn a_click_on_options_that_just_moved_answers_nothing() {
	let held = Held::new();
	let ways: Vec<String> = (1..=40).map(|n| format!("Way {n:02}")).collect();
	for title in ["First?", "Second?"] {
		held.ledger()
			.open_decision(&project(), None, title, &ways)
			.expect("it is written");
	}
	let mut shown = Shown::new(&held.path);
	shown.see("2 ?  0 ●");
	shown.press(INTO);
	shown.see("Way 05");
	thread::sleep(STILL);
	let place = shown.place_of("Way 05");
	// Another decision, with its options in the very same places.
	shown.press("\x1b[B\x1b[B");
	shown.click(place);
	shown.see(REFUSED);
	thread::sleep(STILL);
	let (line, column) = place;
	let wheel = format!("\x1b[<65;{};{}M", column + 1, line + 1);
	shown.press(&wheel.repeat(3));
	shown.click(place);
	shown.see(REFUSED);
	shown.see("Way 08");
	assert_eq!(answers(&held), [""; 0]);
}

/// An agent asks something else just as the person clicks, and the options are
/// not where they were.
#[test]
fn a_click_on_options_an_agent_moved_answers_nothing() {
	let held = Held::new();
	asked(&held, "Which provider?");
	let mut shown = Shown::new(&held.path);
	shown.set("layout = \"stacked\"\n");
	shown.see("1 ?  0 ●");
	shown.press(INTO);
	shown.see("Which provider?");
	shown.until("in one column", |screen| !screen.contents().contains('│'));
	shown.press("\r");
	shown.see("Adyen");
	thread::sleep(STILL);
	asked(&held, "Which bank?");
	shown.see("Which bank?");
	let place = shown.place_of("Adyen");
	shown.click(place);
	shown.see(REFUSED);
	// The second click of a double one is told the same.
	shown.click(place);
	thread::sleep(Duration::from_millis(100));
	shown.take();
	shown.see(REFUSED);
	assert_eq!(answers(&held), [""; 0]);
	// The refusal leaves them where they are, for the click it asks for.
	assert_eq!(shown.place_of("Adyen"), place);
	thread::sleep(STILL);
	shown.click(place);
	shown.see("answered: Adyen");
	assert_eq!(answers(&held), ["Adyen"]);
}

/// The answer itself moves the options, and the ledger may be busy for longer
/// than the two clicks of a double one are apart.
#[test]
fn a_double_click_on_an_option_answers_once() {
	let held = Held::new();
	// With the answer beside it, the title takes a line more.
	let title = "Which of the providers of payments should be the first that \
	             the harbor's new shop is connected to?";
	asked(&held, title);
	let mut shown = Shown::new(&held.path);
	shown.set("layout = \"stacked\"\n");
	shown.see("1 ?  0 ●");
	shown.press(INTO);
	shown.see("Which of the");
	shown.until("in one column", |screen| !screen.contents().contains('│'));
	shown.press("\r");
	shown.see("Adyen");
	thread::sleep(STILL);
	let place = shown.place_of("Adyen");
	let first = shown.place_of("Stripe");
	let busy = held.raw();
	busy.execute_batch("BEGIN IMMEDIATE").expect("it is held");
	shown.click(place);
	thread::sleep(Duration::from_millis(100));
	shown.click(place);
	thread::sleep(Duration::from_millis(700));
	busy.execute_batch("COMMIT").expect("it is let go");
	shown.see("answered: Adyen");
	shown.press("?");
	shown.see("Y whole thread");
	assert_eq!(answers(&held), ["Adyen"]);
	shown.press("?");
	shown.see("Stripe");
	// Which is of note only as the answer did move them.
	assert_ne!(shown.place_of("Stripe"), first);
}

/// Shows a decision beside the list, its options still.
fn beside(held: &Held) -> Shown {
	asked(held, "Which provider?");
	let mut shown = Shown::new(&held.path);
	shown.see("1 ?  0 ●");
	shown.press(INTO);
	shown.see("Adyen");
	thread::sleep(STILL);
	shown
}

/// Beside the list the options stay where they are, and the second click would
/// be for the same one: the agent would be told twice. A hand is not steady.
#[test]
fn a_double_click_is_one_answer_where_nothing_moves() {
	let held = Held::new();
	let mut shown = beside(&held);
	let (line, column) = shown.place_of("Adyen");
	let busy = held.raw();
	busy.execute_batch("BEGIN IMMEDIATE").expect("it is held");
	shown.click((line, column));
	thread::sleep(Duration::from_millis(100));
	shown.click((line, column + 2));
	thread::sleep(Duration::from_millis(700));
	busy.execute_batch("COMMIT").expect("it is let go");
	shown.see("answered: Adyen");
	shown.press("?");
	shown.see("Y whole thread");
	assert_eq!(answers(&held), ["Adyen"]);
}

/// The person corrects themselves at once, on the line next to it, and what
/// they chose last is what counts.
#[test]
fn a_quick_click_on_another_option_counts() {
	let held = Held::new();
	let mut shown = beside(&held);
	let busy = held.raw();
	busy.execute_batch("BEGIN IMMEDIATE").expect("it is held");
	shown.click(shown.place_of("Stripe"));
	thread::sleep(Duration::from_millis(200));
	shown.click(shown.place_of("Adyen"));
	thread::sleep(Duration::from_millis(500));
	busy.execute_batch("COMMIT").expect("it is let go");
	shown.see("answered: Adyen");
	assert_eq!(answers(&held), ["Stripe", "Adyen"]);
}

/// Text is selected by dragging over it, and a press is taken back by letting
/// go elsewhere.
#[test]
fn a_drag_over_an_option_answers_nothing() {
	let held = Held::new();
	let mut shown = beside(&held);
	let (line, column) = shown.place_of("Stripe");
	let (y, x) = (line + 1, column + 1);
	shown.press(&format!("\x1b[<0;{x};{y}M"));
	shown.press(&format!("\x1b[<32;{};{y}M\x1b[<0;{};{y}m", x + 4, x + 4));
	shown.press(&format!("\x1b[<0;{x};{y}M\x1b[<0;{x};{}m", y + 1));
	shown.press("?");
	shown.see("Y whole thread");
	assert_eq!(answers(&held), [""; 0]);
}

/// The keys at the bottom do with a click what they do pressed.
#[test]
fn the_keys_at_the_bottom_can_be_clicked() {
	let held = Held::new();
	let mut shown = beside(&held);
	thread::sleep(STILL);
	shown.click(shown.place_of("r resolve"));
	shown.see("How is");
	shown.press("No");
	shown.see("No");
	thread::sleep(STILL);
	shown.click(shown.place_of("enter send"));
	shown.see("is resolved.");
	thread::sleep(STILL);
	shown.click(shown.place_of("s show done"));
	shown.see("s hide done");
	// Dragged off, it is taken back.
	let (line, column) = shown.place_of("q quit");
	let (y, x) = (line + 1, column + 1);
	shown.press(&format!("\x1b[<0;{x};{y}M\x1b[<0;{x};{}m", y - 1));
	thread::sleep(STILL);
	shown.click(shown.place_of("? help"));
	shown.see("Y whole thread");
	shown.see("any key back");
	thread::sleep(STILL);
	shown.click(shown.place_of("any key back"));
	shown.see("q quit");
	thread::sleep(STILL);
	shown.click(shown.place_of("q quit"));
	assert!(shown.end() && shown.is_put_back());
}

/// The question that a click on "d untrack" puts has its answer in the very
/// same place, and the second click of a double one must not give it.
#[test]
fn a_double_click_on_a_key_is_one_press() {
	let held = Held::new();
	track(&held, "bd", "hb-1");
	let mut shown = Shown::new(&held.path);
	shown.see("0 ?  1 ●");
	shown.press(INTO);
	shown.see("d untrack");
	thread::sleep(STILL);
	let place = shown.place_of("d untrack");
	shown.click(place);
	shown.click(place);
	shown.see("y stop tracking it");
	assert_eq!(shown.place_of("y stop tracking it"), place);
	thread::sleep(STILL);
	let tracked =
		|| held.ledger().contents(ROOT).expect("it reads").items.len();
	assert_eq!(tracked(), 1);
	shown.click(place);
	shown.see("is not tracked any more");
	assert_eq!(tracked(), 0);
}

/// Has the button pressed or let go at a place.
fn button((line, column): (u16, u16), is_down: bool) -> String {
	let end = if is_down { 'M' } else { 'm' };
	format!("\x1b[<0;{};{}{end}", column + 1, line + 1)
}

/// The second click may be slow, long and off the mark, and is still not meant
/// for the key that took the place of the first.
#[test]
fn a_slow_double_click_confirms_nothing() {
	let held = Held::new();
	track(&held, "bd", "hb-1");
	let mut shown = Shown::new(&held.path);
	shown.see("0 ?  1 ●");
	shown.press(INTO);
	shown.see("d untrack");
	thread::sleep(STILL);
	let (line, column) = shown.place_of("d untrack");
	shown.click((line, column));
	thread::sleep(Duration::from_millis(300));
	shown.press(&button((line, column + 5), true));
	thread::sleep(Duration::from_millis(400));
	shown.press(&button((line, column + 5), false));
	shown.see("y stop tracking it");
	// Nor is a drag over its words, to select them.
	thread::sleep(STILL);
	shown.press(&button((line, column), true));
	shown.press(&button((line, column + 9), false));
	shown.press("?");
	shown.see("d untrack");
	let items = held.ledger().contents(ROOT).expect("it reads").items;
	assert_eq!(items.len(), 1);
}

/// While the button is down an agent may put another ticket under the key.
#[test]
fn a_key_let_go_after_a_change_does_nothing() {
	let held = Held::new();
	track(&held, "jira", "P-1");
	track(&held, "jira", "P-2");
	let mut shown = Shown::new(&held.path);
	shown.see("0 ?  2 ●");
	shown.press(INTO);
	shown.see("r done");
	let first = shown.screen.screen().contents();
	let chosen = if first.find("P-2") < first.find("P-1") {
		"P-2"
	} else {
		"P-1"
	};
	thread::sleep(STILL);
	let place = shown.place_of("r done");
	shown.press(&button(place, true));
	held.ledger()
		.mark_ticket(ROOT, "jira", chosen, false)
		.expect("it is written");
	shown.see("Decisions 0   Beads 0   Tickets 1");
	thread::sleep(STILL);
	shown.press(&button(place, false));
	shown.press("?");
	shown.see("Y whole thread");
	let items = held.ledger().contents(ROOT).expect("it reads").items;
	let open = items.iter().filter(|item| item.is_outstanding()).count();
	assert_eq!(open, 1);
}

/// A click on an option long ago has no part in one made now, whatever the
/// keyboard did between them; and one refused as it is let go says so.
#[test]
fn a_click_is_a_second_one_only_soon_after_the_first() {
	let held = Held::new();
	let mut shown = beside(&held);
	shown.click(shown.place_of("Stripe"));
	shown.see("answered: Stripe");
	thread::sleep(STILL);
	shown.press("2");
	shown.see("answered: Adyen");
	shown.click(shown.place_of("Stripe"));
	shown.see("answered: Stripe");
	assert_eq!(answers(&held), ["Stripe", "Adyen", "Stripe"]);

	thread::sleep(STILL);
	let place = shown.place_of("Adyen");
	shown.press(&button(place, true));
	let id = held.ledger().contents(ROOT).expect("it reads").items[0]
		.id
		.clone();
	let title = Some("Which bank?");
	held.ledger()
		.edit_decision(ROOT, &id, title, None, &Raiser::unnamed())
		.expect("it is written");
	shown.see("Which bank?");
	shown.press(&button(place, false));
	shown.see(REFUSED);
	assert_eq!(answers(&held).len(), 3);
}

/// Has the ledger track a ticket.
fn track(held: &Held, tracker: &str, id: &str) {
	let ticket = NewTicket {
		tracker: tracker.to_owned(),
		id: id.to_owned(),
		title: "Round the refunds".to_owned(),
		status: "open".to_owned(),
		is_open: true,
		url: None,
	};
	held.ledger()
		.track_ticket(&project(), None, &ticket)
		.expect("it is written");
}

/// Gives a tracker a command of the person's: a script that notes each ticket
/// it is asked about, and what it prints.
fn tool(shown: &Shown, script: &str) {
	let folder = shown.home.path().join(".claude/ledger-pane");
	fs::create_dir_all(&folder).expect("a folder can be made");
	let script = format!("echo \"$1\" >> asked\n{script}");
	fs::write(shown.home.path().join("tool.sh"), script)
		.expect("it is written");
	let settings = r#"{"jira": {"content": ["sh", "tool.sh", "{id}"]}}"#;
	fs::write(folder.join("trackers.json"), settings).expect("it is written");
}

/// The tickets the script was asked about, in order.
fn asked_about(shown: &Shown) -> Vec<String> {
	let asked = fs::read_to_string(shown.home.path().join("asked"));
	asked
		.unwrap_or_default()
		.lines()
		.map(str::to_owned)
		.collect()
}

/// The ledger holds little of a ticket, and the person wants to read it. The
/// view is theirs meanwhile, and going through a list asks nothing.
#[test]
fn a_ticket_shows_what_its_tracker_says() {
	let held = Held::new();
	for id in ["P-1", "P-2", "P-3", "P-4"] {
		track(&held, "jira", id);
	}
	let mut shown = Shown::new(&held.path);
	tool(
		&shown,
		"sleep 1; printf 'All of %s\\n\\033[2J  * more\\n' \"$1\"",
	);
	shown.see("0 ?  4 ●");
	shown.press(INTO);
	shown.see("Asking jira…");
	shown.press("?");
	shown.see("Y whole thread");
	shown.press("?");
	shown.see("  * more");
	let first = asked_about(&shown);
	assert_eq!(first.len(), 1);
	shown.see(&format!("All of {}", first[0]));
	shown.press(&"\x1b[B".repeat(4));
	shown.see("Asking jira…");
	shown.until("the text", |screen| {
		screen.contents().contains("All of")
			&& !screen.contents().contains(&format!("All of {}", first[0]))
	});
	assert_eq!(asked_about(&shown).len(), 2);
	// Back at the first, its text is there without asking.
	shown.press(&"\x1b[A".repeat(4));
	shown.see(&format!("All of {}", first[0]));
	thread::sleep(Duration::from_millis(600));
	assert_eq!(asked_about(&shown).len(), 2);
}

/// A program that wants a password asks at the terminal itself, where it would
/// draw over the view and take the person's keys.
#[test]
fn a_command_is_kept_from_the_terminal() {
	let held = Held::new();
	track(&held, "jira", "P-1");
	let mut shown = Shown::new(&held.path);
	let script = "if (echo Password: > /dev/tty) 2> /dev/null; \
	              then echo it asked; else echo no terminal; fi";
	tool(&shown, script);
	shown.see("0 ?  1 ●");
	shown.press(INTO);
	shown.see("no terminal");
	assert!(!shown.screen.screen().contents().contains("Password"));
}

/// In one column it is asked for when the person opens the ticket, and a
/// failure is said with what the ledger holds.
#[test]
fn an_opened_ticket_says_why_it_has_no_text() {
	let held = Held::new();
	track(&held, "jira", "P-1");
	let mut shown = Shown::new(&held.path);
	shown.set("layout = \"stacked\"\n");
	tool(&shown, "echo 'log in first' >&2; exit 1");
	shown.see("0 ?  1 ●");
	shown.until("in one column", |screen| !screen.contents().contains('│'));
	shown.press(INTO);
	shown.see("P-1");
	thread::sleep(Duration::from_millis(600));
	assert_eq!(asked_about(&shown), [""; 0]);
	shown.press("\r");
	shown.see("jira: log in first");
	shown.see("Last heard: open");
	assert_eq!(asked_about(&shown), ["P-1"]);
}

/// The key goes before the settings, until the person changes the layout there.
#[test]
fn the_layout_is_switched_while_it_is_open() {
	let held = Held::new();
	let mut shown = beside(&held);
	// Beneath the row, a decision is not named again in its details.
	let beneath = "   │   2  Adyen";
	let is_beneath = |screen: &vt100::Screen| {
		let text = screen.contents();
		text.contains(beneath) && !text.contains("│  D-")
	};
	shown.press("v");
	shown.until("beneath the row", is_beneath);
	shown.set("[colors]\nheading = \"red\"\n");
	thread::sleep(Duration::from_millis(1500));
	shown.take();
	shown.until("beneath the row still", is_beneath);
	shown.set("layout = \"side\"\n");
	shown.see("│  D-");
}

/// Every answer given, the first one first.
fn answers(held: &Held) -> Vec<String> {
	let ledger = held.raw();
	let mut asked = ledger
		.prepare(
			"SELECT detail FROM events
			 WHERE action IN ('answered', 'replied') ORDER BY rowid",
		)
		.expect("it reads");
	let found = asked.query_map([], |row| row.get(0)).expect("it reads");
	found.collect::<Result<_, _>>().expect("it reads")
}

/// Agents write while the person looks on.
#[test]
fn what_another_program_writes_is_shown() {
	let held = Held::new();
	let id = asked(&held, "Which provider?");
	let mut shown = Shown::new(&held.path);
	shown.see("1 ?  0 ●");
	shown.press(INTO);
	shown.see("Which provider?");
	asked(&held, "Keep guest checkout?");
	shown.see("Keep guest checkout?");
	let raiser = Raiser::unnamed();
	let title = Some("Which bank?");
	held.ledger()
		.edit_decision(ROOT, &id, title, None, &raiser)
		.expect("it is written");
	shown.see("Which bank?");
}

/// An item is taken up in one topic and put down in another, and the agent
/// that raised it is told.
#[test]
fn an_item_is_moved_to_another_topic() {
	let held = Held::new();
	let id = asked(&held, "Which provider?");
	held.raw()
		.execute(
			"INSERT INTO topics (project, id, name, created_at, updated_at)
			 VALUES (?1, 'T-0001', 'Storage', '', '')",
			[ROOT],
		)
		.expect("a topic can be made");
	let mut shown = Shown::new(&held.path);
	shown.see("1 ?  0 ●");
	shown.press(INTO);
	// The first topic is entered, and has nothing in it.
	shown.see("Nothing is waiting here.");
	shown.press("u\x1b[B\r");
	shown.see("Adyen");
	shown.press("m");
	shown.see(&format!("Moving {id} \"Which provider?\"."));
	shown.press("u");
	shown.see("m put it here");
	shown.press("\x1b[A");
	thread::sleep(STILL);
	shown.click(shown.place_of("m put it here"));
	shown.see(&format!(
		"{id} is in a new session now, in topic \"Storage\"."
	));
	shown.until("let go", |screen| !screen.contents().contains("Moving"));
	shown.press("\r");
	shown.see("· Which provider?");
	shown.see("Adyen");
	let item = held
		.ledger()
		.contents(ROOT)
		.expect("it reads")
		.items
		.remove(0);
	let told = held
		.ledger()
		.take_changes(ROOT, &item.raiser, || true)
		.expect("it reads");
	let detail = told[0].detail.clone().expect("it says where");
	assert_eq!((told.len(), &*told[0].action), (1, "moved"));
	assert!(detail.starts_with(&item.ledger_session), "{detail}");
	assert!(detail.ends_with("in topic \"Storage\""), "{detail}");
	shown.press("q");
	assert!(shown.end());
}

/// The question may change while the person writes. What they wrote was for
/// the old one, and must be neither saved for the new nor lost.
#[test]
fn a_question_reworded_meanwhile_is_not_settled() {
	let held = Held::new();
	let id = asked(&held, "Delete the copies?");
	let mut shown = Shown::new(&held.path);
	shown.see("1 ?  0 ●");
	shown.press(INTO);
	shown.see("Delete the copies?");
	shown.press("rNo");
	shown.see("No");
	let title = Some("Keep the copies?");
	held.ledger()
		.edit_decision(ROOT, &id, title, None, &Raiser::unnamed())
		.expect("it is written");
	shown.press("\r");
	shown.see("was reworded since you read it");
	assert!(
		held.ledger().contents(ROOT).expect("it reads").items[0]
			.is_outstanding()
	);
	shown.press("\x1b");
	shown.see("r resolve");
	// A key right after the change is taken to be for the old question.
	thread::sleep(Duration::from_millis(800));
	shown.press("r");
	shown.see("How is");
	shown.press("\r");
	shown.see(&format!("{id} is resolved."));
	let items = held.ledger().contents(ROOT).expect("it reads").items;
	let ItemKind::Decision { settlement, .. } = &items[0].kind else {
		panic!("it is a decision");
	};
	let words = settlement.as_ref().and_then(|one| one.words.as_deref());
	assert_eq!(words, Some("No"));
}

/// Colors are tried out with the view open.
#[test]
fn settings_count_as_soon_as_they_are_saved() {
	let held = Held::new();
	asked(&held, "Which provider?");
	let mut shown = Shown::new(&held.path);
	shown.see("Ledger  All");
	let folder = shown.home.path().join(".claude/ledger-pane");
	fs::create_dir_all(&folder).expect("a folder can be made");
	let settings = "[colors]\ntop = \"#123456\"\nbordr = \"red\"\n";
	fs::write(folder.join("view.toml"), settings).expect("it is written");
	shown.see("there is no tag \"bordr\"");
	let is_blue = |screen: &vt100::Screen| {
		let cell = screen.cell(0, 1).map(vt100::Cell::fgcolor);
		cell == Some(vt100::Color::Rgb(0x12, 0x34, 0x56))
	};
	shown.until("colored", is_blue);
}

/// It only shows the ledger: a mistyped path must not become an empty one. One
/// made later is shown when it is there.
#[test]
fn it_makes_no_ledger_and_waits_for_one() {
	let held = Held::new();
	let mut shown = Shown::new(&held.path);
	shown.see("There is no ledger yet.");
	assert!(!held.path.exists());
	asked(&held, "Which provider?");
	shown.see("1 ?  0 ●");
}

/// However it ends, the person goes on in the same terminal.
#[test]
fn the_terminal_is_put_back_however_it_ends() {
	let held = Held::new();
	asked(&held, "Which provider?");
	let stop = |shown: &mut Shown, how: &str| match how {
		"terminated" => {
			let id = shown.child.process_id().expect("it runs").to_string();
			let sent = Command::new("kill").arg(id).status();
			assert!(sent.is_ok_and(|status| status.success()));
		}
		keys => shown.press(keys),
	};
	for how in ["q", "\x03", "terminated"] {
		let mut shown = Shown::new(&held.path);
		shown.see("Ledger  All");
		assert!(!shown.is_put_back());
		stop(&mut shown, how);
		assert!(shown.end(), "{how:?}");
		assert!(shown.is_put_back(), "{how:?}");
	}
}

/// It may be told to end while it waits for another program's write.
#[test]
fn the_terminal_is_put_back_when_it_ends_while_the_ledger_is_busy() {
	let held = Held::new();
	asked(&held, "Which provider?");
	let mut shown = Shown::new(&held.path);
	shown.see("1 ?  0 ●");
	shown.press(INTO);
	shown.see("Adyen");
	let busy = held.raw();
	busy.execute_batch("BEGIN IMMEDIATE")
		.expect("it can be held");
	shown.press("1");
	thread::sleep(Duration::from_millis(300));
	let id = shown.child.process_id().expect("it runs").to_string();
	let sent = Command::new("kill").arg(id).status();
	assert!(sent.is_ok_and(|status| status.success()));
	shown.end();
	assert!(shown.is_put_back());
}

/// Closing an editor's terminal must not leave the program behind it, at work
/// for no one.
#[test]
fn it_ends_when_its_terminal_is_closed() {
	let held = Held::new();
	asked(&held, "Which provider?");
	let home = TempDir::new().expect("a folder can be made");
	let pair = native_pty_system()
		.openpty(PtySize::default())
		.expect("a terminal");
	let mut command = CommandBuilder::new(env!("CARGO_BIN_EXE_ledger-pane"));
	command.args(["view", "--database"]);
	command.arg(&held.path);
	command.cwd(home.path());
	command.env("HOME", home.path());
	let mut child = pair.slave.spawn_command(command).expect("it starts");
	drop(pair.slave);
	// Read here and by no thread, which would hold the terminal open.
	let mut reader = pair.master.try_clone_reader().expect("it is read");
	let (mut written, mut buffer) = (String::new(), [0; 4096]);
	while !written.contains("quit") {
		let count = reader.read(&mut buffer).expect("it is shown");
		written.push_str(&String::from_utf8_lossy(&buffer[..count]));
	}
	drop((reader, pair.master));
	let begun = Instant::now();
	let status = loop {
		if let Some(status) = child.try_wait().expect("it is a child") {
			break status;
		}
		if begun.elapsed() > PATIENCE {
			let _ = child.kill();
			panic!("it goes on without a terminal");
		}
		thread::sleep(Duration::from_millis(50));
	};
	// Not brought down by there being nobody left to tell.
	assert_eq!(status.signal(), None);
}

/// A panel is dragged wider while the person writes.
#[test]
fn it_can_be_resized_with_a_field_open() {
	let held = Held::new();
	asked(&held, "Which provider?");
	let mut shown = Shown::new(&held.path);
	shown.see("1 ?  0 ●");
	shown.press(INTO);
	shown.see("Which provider?");
	shown.press("rAs before");
	shown.see("As before");
	for (rows, cols) in [(6, 20), (5, 19), (40, 60), (24, 112)] {
		let size = PtySize {
			rows,
			cols,
			..PtySize::default()
		};
		shown.master.resize(size).expect("it can be resized");
		shown.screen.screen_mut().set_size(rows, cols);
		thread::sleep(Duration::from_millis(400));
		shown.take();
	}
	shown.press(".");
	shown.see("As before.");
	shown.press("\r");
	shown.see("is resolved.");
}

/// A key and a change of the window's size often come together, and no other
/// key may come after them. One in fifty or so was left lying then, so there
/// are many of them, in several views at once.
#[test]
fn a_key_that_comes_with_a_resize_counts() {
	let held = Held::new();
	asked(&held, "Which provider?");
	let press_all = || {
		let mut shown = Shown::new(&held.path);
		shown.see("1 ?  0 ●");
		for at in 0..400 {
			let is_help = at % 2 == 0;
			let cols = if is_help { 100 } else { 112 };
			let size = PtySize {
				rows: 24,
				cols,
				..PtySize::default()
			};
			shown.screen.screen_mut().set_size(24, cols);
			shown.master.resize(size).expect("it can be resized");
			shown.press("?");
			// Drawn to its end, and nothing left of what was there before.
			let last = if is_help { "any key back" } else { "q quit" };
			shown.until(&format!("as key {at} has it"), |screen| {
				let all = screen.contents();
				all.trim_end().ends_with(last)
					&& all.contains("any key back") == is_help
			});
		}
	};
	thread::scope(|scope| {
		for _ in 0..8 {
			scope.spawn(press_all);
		}
	});
}

/// In a pipe there is no one to press a key.
#[test]
fn without_a_terminal_it_says_so_and_ends() {
	let held = Held::new();
	let output = Command::new(env!("CARGO_BIN_EXE_ledger-pane"))
		.args(["view", "--database"])
		.arg(&held.path)
		.stdin(Stdio::null())
		.output()
		.expect("it runs");
	assert!(!output.status.success() && output.stdout.is_empty());
	let why = String::from_utf8_lossy(&output.stderr);
	assert_eq!(why, "ledger-pane: the view needs a terminal.\n");
}

/// The person starts their settings from what this prints.
#[test]
fn the_looks_in_force_are_printed() {
	let home = TempDir::new().expect("a folder can be made");
	let folder = home.path().join(".claude/ledger-pane");
	fs::create_dir_all(&folder).expect("a folder can be made");
	let settings = folder.join("view.toml");
	let print = || {
		let output = Command::new(env!("CARGO_BIN_EXE_ledger-pane"))
			.args(["view", "--looks"])
			.env("HOME", home.path())
			.env_remove("NO_COLOR")
			.output()
			.expect("it runs");
		assert!(output.status.success());
		let text = |bytes| String::from_utf8(bytes).expect("it is text");
		(text(output.stdout), text(output.stderr))
	};
	let (built_in, _) = print();
	assert!(built_in.contains("decision = { text = \"yellow\", bold = true }"));
	fs::write(&settings, "colors.ticket = \"red\"\nfont = 1\n")
		.expect("written");
	let (changed, wrong) = print();
	assert!(changed.contains("ticket   = { text = \"red\" }"));
	assert_eq!(
		wrong,
		"ledger-pane: view.toml, line 2: there is no setting \"font\"\n"
	);
	fs::write(&settings, &changed).expect("written");
	assert_eq!(print(), (changed, String::new()));
}

/// A decision settled elsewhere is not settled again, and the person is told.
#[test]
fn what_an_agent_settled_first_stands() {
	let held = Held::new();
	let id = asked(&held, "Which provider?");
	let mut shown = Shown::new(&held.path);
	shown.see("1 ?  0 ●");
	shown.press(INTO);
	shown.see("Which provider?");
	shown.press("d");
	shown.see("Why is");
	let settlement = Settlement {
		outcome: Outcome::Resolved,
		words: Some("Stripe".to_owned()),
	};
	Ledger::open(&held.path)
		.and_then(|mut ledger| {
			let raiser = Raiser::unnamed();
			ledger.settle_decision(ROOT, &id, &settlement, By::Agent(&raiser))
		})
		.expect("it is written");
	shown.press("\r");
	shown.see(&format!("{id} is already resolved."));
}

/// The person's whole way through a batch: nothing they answer is seen until
/// they send it, and then all of it is there at once.
#[test]
fn answers_of_a_batch_go_together() {
	let held = Held::new();
	let first = asked(&held, "Which provider?");
	let raiser = held.ledger().contents(ROOT).expect("it reads").items[0]
		.raiser
		.clone();
	for title in ["Which bank?", "Which country?"] {
		held.ledger()
			.open_decision(&project(), Some(&raiser), title, &["A".to_owned()])
			.expect("it is written");
	}
	let mut shown = Shown::new(&held.path);
	shown.see("3 ?  0 ●");
	shown.press("b");
	shown.see("Batch on: what you answer is held");
	shown.press(INTO);
	shown.see("Which provider?");
	shown.press("1");
	shown.see("Batch on: 1 answer held");
	shown.see("1 held, 2 left");
	shown.press("\x1b[B");
	thread::sleep(Duration::from_millis(100));
	shown.press("1");
	shown.see("Batch on: 2 answers held");
	assert!(answers(&held).is_empty());
	shown.press("w");
	shown.see("Took the answer back.");
	shown.see("Batch on: 1 answer held");
	shown.press("1");
	shown.see("Batch on: 2 answers held");
	shown.press("b");
	shown.see("Sent 2 answers. The batch is off.");
	shown.until("without the batch", |screen| {
		!screen.contents().contains("Batch on")
	});
	assert_eq!(answers(&held).len(), 2);
	assert!(!first.is_empty());
	shown.press("q");
	assert!(shown.end() && shown.is_put_back());
}

/// Quitting asks, and what is chosen is done before the view ends.
#[test]
fn a_batch_can_be_sent_on_the_way_out() {
	for (key, sent) in [("q", 0), ("b", 1)] {
		let held = Held::new();
		asked(&held, "Which provider?");
		let raiser = held.ledger().contents(ROOT).expect("it reads").items[0]
			.raiser
			.clone();
		held.ledger()
			.open_decision(&project(), Some(&raiser), "And?", &["A".to_owned()])
			.expect("it is written");
		held.ledger().begin_batch().expect("it is written");
		let mut shown = Shown::new(&held.path);
		shown.see("2 ?  0 ●");
		shown.press(INTO);
		shown.see("Which provider?");
		shown.press("1");
		shown.see("1 answer held");
		shown.press("q");
		shown.see("q keeps");
		shown.press(key);
		assert!(shown.end() && shown.is_put_back());
		assert_eq!(answers(&held).len(), sent);
		let batch = held.ledger().batch().expect("it reads");
		assert_eq!(batch.is_on, sent == 0);
	}
}

/// They would think their answers sent, and find out only at the next start.
#[test]
fn a_view_that_cannot_send_does_not_end() {
	let held = Held::new();
	asked(&held, "Which provider?");
	let raiser = held.ledger().contents(ROOT).expect("it reads").items[0]
		.raiser
		.clone();
	held.ledger()
		.open_decision(&project(), Some(&raiser), "And?", &["A".to_owned()])
		.expect("it is written");
	held.ledger().begin_batch().expect("it is written");
	let mut shown = Shown::new(&held.path);
	shown.see("2 ?  0 ●");
	shown.press(INTO);
	shown.see("Which provider?");
	shown.press("1");
	shown.see("1 answer held");
	shown.press("q");
	shown.see("q keeps");
	let busy = held.raw();
	busy.execute_batch("BEGIN IMMEDIATE")
		.expect("it can be held");
	shown.press("b");
	shown.see("locked");
	busy.execute_batch("ROLLBACK").expect("it is let go");
	assert_eq!(held.ledger().batch().expect("it reads").held, 1);
	shown.press("\x03");
	assert!(shown.end() && shown.is_put_back());
}

/// Told only of what is so, wherever they are: going up is no change of the
/// ledger's, and a decision may go in a project they are not looking at.
#[test]
fn a_held_answer_that_goes_is_told_and_no_other() {
	let held = Held::new();
	let first = asked(&held, "Which provider?");
	let raiser = held.ledger().contents(ROOT).expect("it reads").items[0]
		.raiser
		.clone();
	let mut ledger = held.ledger();
	ledger
		.open_decision(&project(), Some(&raiser), "And?", &["A".to_owned()])
		.expect("it is written");
	ledger.begin_batch().expect("it is written");
	let said = Said::Reply("this".to_owned());
	ledger
		.answer(ROOT, &first, &said, None)
		.expect("it is written");
	let mut shown = Shown::new(&held.path);
	shown.see("1 held, 1 left");
	shown.press(INTO);
	shown.see("Which provider?");
	shown.press("uu");
	shown.until("at them all", |screen| !screen.contents().contains('›'));
	let begun = Instant::now();
	while begun.elapsed() < Duration::from_millis(1500) {
		shown.take();
	}
	let screen = shown.screen.screen().contents();
	assert!(!screen.contains("held no more"), "{screen}");
	// Taken back in another window, it went as they meant.
	ledger.take_back(ROOT, &[&first]).expect("it is written");
	shown.until("without it", |screen| !screen.contents().contains("1 held"));
	let screen = shown.screen.screen().contents();
	assert!(!screen.contains("held no more"), "{screen}");
	ledger
		.answer(ROOT, &first, &said, None)
		.expect("it is written");
	shown.see("1 held, 1 left");
	let settled = Settlement {
		outcome: Outcome::Resolved,
		words: None,
	};
	ledger
		.settle_decision(ROOT, &first, &settled, By::Agent(&raiser))
		.expect("it is written");
	shown.see("is resolved, so your answer to it is held no more.");
}

/// A chat's sign of being open, as its plugin leaves it beside the ledger, and
/// whether the person uses it.
fn sign(held: &Held, chat: &str, is_attended: bool) {
	let chats = held.path.with_file_name("chats");
	fs::create_dir_all(&chats).expect("it is made");
	let now = std::time::SystemTime::now()
		.duration_since(std::time::UNIX_EPOCH)
		.expect("a clock")
		.as_millis();
	let text = format!(
		r#"{{"project":"{ROOT}","at":{now},"attended":{is_attended}}}"#
	);
	fs::write(chats.join(format!("{chat}.json")), text).expect("written");
}

/// An answer to a chat that is closed would wait unseen: the person is told,
/// and can give the question to a chat that is open.
#[test]
fn a_closed_chats_questions_can_be_given_to_an_open_one() {
	let held = Held::new();
	let first = asked(&held, "Which provider?");
	let second = asked(&held, "Which currency?");
	let raw = held.raw();
	raw.execute("UPDATE items SET session_id = 'gone'", [])
		.expect("it is written");
	let session: String = raw
		.query_row("SELECT id FROM sessions LIMIT 1", [], |row| row.get(0))
		.expect("there is one");
	let mut shown = Shown::opened(&held.path, &[]);
	shown.see("2 ?  0 ●");
	shown.press(INTO);
	shown.see("Which provider?");
	shown.see("The Claude chat that asked is not open");
	thread::sleep(Duration::from_secs(1));
	shown.press("1");
	shown.see("Saved, but the Claude chat that asked is not open");
	// None is open yet to give it to.
	shown.press("g");
	shown.see("No Claude chat that you use is open in this project");
	raw.execute(
		"INSERT INTO session_links (claude_session, project, ledger_session,
		   linked_at) VALUES ('alive', ?1, ?2, '2026-12-27')",
		[ROOT, &session],
	)
	.expect("it is written");
	// Nor while the one that is works in the background, until they go there.
	sign(&held, "alive", false);
	thread::sleep(Duration::from_secs(3));
	sign(&held, "alive", true);
	shown.see("g give to an open chat");
	thread::sleep(Duration::from_secs(1));
	shown.press("g");
	shown.see("to which open chat?");
	shown.see(&format!("1 {session}"));
	shown.press("a");
	shown.see("Give all 2 open questions of that chat");
	shown.press("1");
	shown.see("Gave 2 to");
	let owner = |id: &str| -> String {
		raw.query_row(
			"SELECT session_id FROM items WHERE id = ?1",
			[id],
			|row| row.get(0),
		)
		.expect("it is there")
	};
	assert_eq!([owner(&first), owner(&second)], ["alive", "alive"]);
	let waits: String = raw
		.query_row(
			"SELECT session_id FROM events WHERE action = 'answered'
				AND delivered = 0",
			[],
			|row| row.get(0),
		)
		.expect("one waits");
	assert_eq!(waits, "alive");
	shown.until("asked by an open one", |screen| {
		!screen.contents().contains("is not open")
	});
	shown.press("q");
	assert!(shown.end());
}

/// As foreman opens it: at an item, in the list of its topic only.
#[test]
fn it_opens_in_a_topic() {
	let held = Held::new();
	let own = TempDir::new().expect("a folder can be made");
	let folder = fs::canonicalize(own.path()).expect("it is there");
	let there = Project {
		root: folder.to_str().expect("it is text").to_owned(),
		remote: None,
	};
	let ask = |title: &str| {
		let opened = held.ledger().open_decision(&there, None, title, &[]);
		opened.expect("it is written").id
	};
	let id = ask("Which provider?");
	ask("Which currency?");
	let raw = held.raw();
	raw.execute_batch(
		"INSERT INTO topics (project, id, name, created_at, updated_at)
		   SELECT root, 'T-1', 'payments', first_seen, first_seen FROM projects;
		 UPDATE sessions SET topic = 'T-1' WHERE id = (SELECT ledger_session
		   FROM items WHERE title = 'Which provider?');",
	)
	.expect("it is written");
	let options = ["--topic", "payments", "--item", &id, "--tab", "decisions"];
	let mut shown = Shown::within(&held.path, &options, Some(&folder));
	shown.see("payments");
	shown.see("Which provider?");
	assert!(!shown.screen.screen().contents().contains("Which currency?"));
	shown.press("q");
	assert!(shown.end());
	let options = ["--topic", "payments"];
	let mut shown = Shown::within(&held.path, &options, Some(&folder));
	shown.see("› payments");
	shown.press("q");
	assert!(shown.end());
	// From foreman, Esc leads back there from where that led to, and a step at a
	// time from where a click did.
	let options = ["--from-foreman", "--decision", &id];
	let mut shown = Shown::within(&held.path, &options, Some(&folder));
	shown.see("Which provider?");
	shown.see("esc back to foreman");
	shown.press("\x1b");
	assert!(shown.end());
	let mut shown =
		Shown::within(&held.path, &["--from-foreman"], Some(&folder));
	shown.see("esc back to foreman");
	thread::sleep(STILL);
	for _ in 0..2 {
		let at = shown.place_of("payments");
		shown.click(at);
		thread::sleep(STILL);
	}
	shown.see("› payments");
	shown.see("q back to foreman");
	shown.press("\x1b");
	shown.see("esc back to foreman");
	shown.press("\x1b");
	assert!(shown.end());
	let options = ["--topic", "nowhere"];
	let mut shown = Shown::within(&held.path, &options, Some(&folder));
	shown.see("has no topic nowhere");
	shown.press("q");
	assert!(shown.end());
}

/// A file that a question names opens in the person's editor, by a key and by
/// a click on its name; where several may be meant, the person says which. The
/// settings are this view's, and foreman's where it has none.
#[test]
fn a_file_that_a_question_names_opens_in_the_editor() {
	use std::os::unix::fs::PermissionsExt;
	let held = Held::new();
	let work = TempDir::new().expect("a folder can be made");
	let root = work.path().canonicalize().expect("it is there").join("app");
	for name in ["docs/plan.md", "docs/old/rules.md", "docs/rules.md"] {
		let path = root.join(name);
		fs::create_dir_all(path.parent().expect("one")).expect("made");
		fs::write(path, "x").expect("it is written");
	}
	let ran = std::process::Command::new("git")
		.args(["init", "-q"])
		.current_dir(&root)
		.status();
	assert!(ran.expect("git runs").success());
	let of = ledger_pane::project::project_of(root.to_str().expect("a text"))
		.expect("it is a project");
	let title = "Go by docs/plan.md:7 from now on?";
	for title in [title, "Which rules.md counts?"] {
		held.ledger()
			.open_decision(&of, None, title, &[])
			.expect("it is written");
	}
	let mut shown = Shown::within(&held.path, &[], Some(&root));
	let home = shown.home.path().to_owned();
	let told = home.join("told");
	let program = |name: &str| {
		let path = home.join(name);
		let script =
			format!("#!/bin/sh\necho {name} \"$@\" > '{}'\n", told.display());
		fs::write(&path, script).expect("it is written");
		let mode = fs::Permissions::from_mode(0o755);
		fs::set_permissions(&path, mode).expect("it may be run");
	};
	program("one");
	program("two");
	let foreman = home.join(".claude/foreman.toml");
	fs::create_dir_all(foreman.parent().expect("one")).expect("made");
	fs::write(foreman, "[open]\neditor = '~/one'\n").expect("written");
	let read = || fs::read_to_string(&told).expect("it was started");
	shown.see("Unsorted");
	shown.press("\r");
	shown.see("Go by docs");
	let at = shown.place_of("Go by docs");
	shown.click(at);
	shown.see("o open a file");
	thread::sleep(STILL);
	shown.press("o");
	shown.see("docs/plan.md:7 is open in one.");
	let whole = root.join("docs/plan.md");
	assert_eq!(read(), format!("one {}\n", whole.display()));
	shown.set("[open.with]\n'*.md' = '~/two'\n");
	let at = shown.place_of("Which rules.md");
	shown.click(at);
	thread::sleep(STILL);
	shown.press("o");
	shown.see("Which file?");
	shown.see("1 docs/old/rules.md");
	shown.press("2");
	shown.see("docs/rules.md is open in two.");
	assert!(read().ends_with("docs/rules.md\n"));
	// In the details, a click on the name does the same.
	let at = shown.place_of("Go by docs");
	shown.click(at);
	thread::sleep(STILL);
	fs::remove_file(&told).expect("it goes");
	// Where it is on the right, beside the list.
	let beside = |screen: &vt100::Screen| {
		let mut lines = screen.rows(0, 112).enumerate();
		lines.find_map(|(row, line)| {
			let column = line[..line.rfind("docs/plan.md:7")?].chars().count();
			(column > 60).then_some((row, column))
		})
	};
	shown.until("the details", |screen| beside(screen).is_some());
	let (line, column) = beside(shown.screen.screen()).expect("it is there");
	let at = (
		line.try_into().expect("few"),
		column.try_into().expect("few"),
	);
	shown.click(at);
	shown.see("docs/plan.md:7 is open in two.");
	assert!(read().starts_with("two "));
}

/// Whoever runs the view may keep word of its terminal's closing to itself. It
/// ends all the same, and does not look for keys for ever.
#[test]
fn it_ends_with_its_terminal_though_nobody_tells_it() {
	let home = TempDir::new().expect("a folder can be made");
	let ended = home.path().join("ended");
	let pair = native_pty_system()
		.openpty(PtySize::default())
		.expect("a terminal");
	let mut command = CommandBuilder::new("/bin/sh");
	command.args([
		"-c",
		"trap '' HUP; \"$0\" view; echo > \"$1\"",
		env!("CARGO_BIN_EXE_ledger-pane"),
		ended.to_str().expect("text"),
	]);
	command.env("HOME", home.path());
	command.env("TERM", "xterm-256color");
	let mut child = pair.slave.spawn_command(command).expect("it starts");
	drop(pair.slave);
	let mut reader = pair.master.try_clone_reader().expect("it is read");
	// It waits for keys once it has drawn all there is.
	let mut shown = Vec::new();
	while !String::from_utf8_lossy(&shown).contains("ticket.") {
		let mut part = [0; 1024];
		let count = reader.read(&mut part).expect("it draws");
		assert!(count > 0, "it ended");
		shown.extend_from_slice(&part[..count]);
	}
	thread::sleep(Duration::from_millis(600));
	drop(reader);
	drop(pair.master);
	let begun = Instant::now();
	while !ended.exists() {
		assert!(begun.elapsed() < PATIENCE, "it runs on");
		thread::sleep(Duration::from_millis(20));
	}
	let _ = child.wait();
}

/// Gives the view a `bd` of the test's own, found first, that notes how it was
/// called. The view is to be started with [`Shown::with_path`].
fn bd(folder: &Path, script: &str) {
	use std::os::unix::fs::PermissionsExt;
	let path = folder.join("bd");
	let script = format!(
		"#!/bin/sh\nprintf '%s\\n' \"$@\" >> '{}/called'\n{script}\n",
		folder.display()
	);
	fs::write(&path, script).expect("it is written");
	fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
		.expect("it can be run");
}

/// How often such a `bd` was asked to create a bead.
fn created(folder: &Path) -> usize {
	let called = fs::read_to_string(folder.join("called"));
	let called = called.unwrap_or_default();
	called.lines().filter(|line| *line == "create").count()
}

/// A ledger with the tests' project in a folder that is there, where `bd` can
/// be run, and one decision in it.
fn in_a_folder(held: &Held) -> (TempDir, Project) {
	let folder = TempDir::new().expect("a folder can be made");
	let root = folder.path().canonicalize().expect("it is there");
	let project = Project {
		root: root.to_string_lossy().into_owned(),
		remote: None,
	};
	held.ledger()
		.open_decision(&project, None, "Which one?", &[])
		.expect("it is written");
	(folder, project)
}

/// A thought goes down from wherever the person is, is found in its tab, and
/// its answer there too.
#[test]
fn a_question_for_the_agent_is_put_down_answered_and_closed() {
	let held = Held::new();
	asked(&held, "Which provider?");
	let mut shown = Shown::new(&held.path);
	shown.see("1 ?  0 ●");
	shown.press("n");
	shown.see("Go into a project first");
	shown.press("\r");
	shown.see("n ask");
	shown.press("n");
	shown.see("Ask the agent, in no topic");
	shown.press("Why two copies?\r");
	shown.see("is put down. No chat that you use is open in");
	let all = || held.ledger().contents(ROOT).expect("it reads").questions;
	assert_eq!(all().len(), 1);
	let id = all()[0].id.clone();
	shown.press("L");
	shown.see("[Threads 1]");
	shown.see("waits · now");
	shown.see("c close");
	shown.press("!");
	shown.see(&format!("{id} is urgent"));
	assert!(all()[0].is_urgent);
	held.ledger()
		.answer_question(ROOT, &id, "chat", ("One is old.", false))
		.expect("it is written");
	shown.see("[Threads 1, 1 new]");
	shown.see("One is old.");
	assert!(all()[0].is_new);
	shown.press("\r");
	shown.see("[Threads 1]");
	assert!(!all()[0].is_new);
	thread::sleep(Duration::from_secs(1));
	shown.press("rDrop it?\r");
	shown.see(&format!("Written on {id}"));
	assert!(all()[0].waits);
	shown.press("c");
	shown.see(&format!("{id} is closed"));
	assert!(all()[0].closed_at.is_some());
	shown.press("q");
	assert!(shown.end());
}

/// While the person edits what no agent has yet, no chat gets it; left with
/// Esc it goes out as it was, and what a chat was given stays.
#[test]
fn a_message_is_edited_until_an_agent_has_it() {
	let held = Held::new();
	asked(&held, "Which provider?");
	let mut ledger = held.ledger();
	let id = ledger
		.put_question(&common::project(), None, "Wyh?", false)
		.expect("it is written");
	let mut all = || ledger.contents(ROOT).expect("it reads").questions;
	let give = || {
		let mut ledger = held.ledger();
		let waiting = ledger.questions_waiting(ROOT, None).expect("it reads");
		let given = ledger.tell_questions(ROOT, "chat", &waiting);
		given.expect("it is written").len()
	};
	let mut shown = Shown::new(&held.path);
	shown.see("1 ?  0 ●");
	shown.press("\r");
	shown.press("L");
	shown.see("e edit");
	shown.press("e");
	shown.see(&format!("Edit your message on {id}"));
	assert!(all()[0].is_held);
	assert_eq!(give(), 0);
	shown.press("\u{7f}\u{7f}\u{7f}\u{7f}Why?\r");
	shown.see(&format!("Changed {id}."));
	let now = all().remove(0);
	assert_eq!((&*now.said[0].words, now.is_held), ("Why?", false));
	thread::sleep(Duration::from_secs(1));
	shown.press("e");
	shown.see("Edit your message");
	shown.press("\u{1b}");
	shown.see("n ask");
	assert!(!all()[0].is_held);
	thread::sleep(Duration::from_secs(1));
	shown.press("e and how?");
	shown.see("Why? and how?");
	// A program from before knows of no holding back.
	held.raw()
		.execute("UPDATE questions SET told = 1, told_to = 'chat'", [])
		.expect("it is written");
	shown.press("\r");
	shown.see("so it stays as it is.");
	shown.press("\r");
	shown.see(&format!("Written on {id}"));
	assert_eq!(all()[0].said.len(), 2);
	thread::sleep(Duration::from_secs(1));
	shown.press("e");
	shown.see("Edit your message");
	shown.press("\u{3}");
	assert!(shown.end());
	assert!(!all()[0].is_held);
	assert_eq!(give(), 1);
}

/// Over a network the terminal is asked to copy, and it is not said that it
/// did. A message that was broken to fit is whole again.
#[test]
fn a_message_is_copied_whole() {
	let held = Held::new();
	asked(&held, "Which provider?");
	let words = "It is long and so it is broken to fit in the details, where \
	             /tmp/a/very/long/path/that/has/no/room/on/one/line.rs is.";
	held.ledger()
		.put_question(&common::project(), None, words, false)
		.expect("it is written");
	let mut shown = Shown::new(&held.path);
	shown.see("1 ?  0 ●");
	shown.press("\r");
	shown.press("L");
	shown.see("It is long and so");
	let copied = |shown: &mut Shown| {
		shown.see("Given to your terminal to copy.");
		let written = String::from_utf8_lossy(&shown.written).into_owned();
		let start = written.rfind("\u{1b}]52;c;").expect("it is asked");
		let text = &written[start + 7..];
		shown.written.clear();
		text[..text.find('\u{7}').expect("it ends")].to_owned()
	};
	shown.press("y");
	let whole = copied(&mut shown);
	shown.press("j");
	shown.until("the notice gone", |it| !it.contents().contains("Given to"));
	let screen = shown.screen.screen();
	let detail = screen
		.rows(0, 112)
		.zip(1..)
		.filter_map(|(line, row)| {
			let (list, detail) = line.split_once('│')?;
			let wide = list.chars().count() + 1;
			let start = detail.len() - detail.trim_start().len();
			let end = detail.trim_end().chars().count();
			(!detail.trim().is_empty()).then_some((
				row,
				wide + start + 1,
				wide + end,
			))
		})
		.collect::<Vec<_>>();
	let (first, x, _) = detail[1];
	let after = detail.iter().rposition(|it| it.0 < first + 9);
	let last = detail[..=after.expect("some")]
		.windows(2)
		.find(|two| two[0].0 >= first && two[1].0 > two[0].0 + 1)
		.expect("an empty line follows")[0];
	shown.press(&format!(
		"\u{1b}[<0;{x};{first}M\u{1b}[<32;{};{}M\u{1b}[<0;{};{}m",
		last.2, last.0, last.2, last.0
	));
	assert_eq!(copied(&mut shown), whole);
	shown.press("q");
	assert!(shown.end());
}

/// A bead is made once and only after a yes, and the question says how it
/// stands. It is noted on the question also when the view is left meanwhile.
#[test]
fn a_question_becomes_one_bead() {
	let held = Held::new();
	let (folder, project) = in_a_folder(&held);
	let id = held
		.ledger()
		.put_question(&project, None, "Could it\ntake a date?", false)
		.expect("it is written");
	bd(folder.path(), "sleep 1; echo ab-7");
	let options = ["--tab", "threads"];
	let mut shown = Shown::with_path(&held.path, &options, folder.path());
	shown.see("1 thread");
	shown.press("\r");
	shown.see("Could it take a date?");
	shown.see("p make a bead");
	shown.press("p");
	shown.see("Make a bead of");
	shown.press("n");
	shown.see("p make a bead");
	assert_eq!(created(folder.path()), 0);
	shown.press("p");
	shown.see("Make a bead of");
	shown.press("y");
	shown.see("Making a bead of");
	shown.press("p");
	shown.see("is being made");
	shown.press("q");
	assert!(shown.end());
	let contents = held.ledger().contents(&project.root).expect("it reads");
	assert_eq!(contents.questions[0].bead.as_deref(), Some("ab-7"));
	assert!(!contents.questions[0].waits);
	assert_eq!(created(folder.path()), 1);
	let called = fs::read_to_string(folder.path().join("called"));
	let called = called.expect("it was called");
	assert!(
		called.contains("--title=Could it take a date?\n"),
		"{called}"
	);
	assert!(called.contains(&format!("ledger as {id}.")), "{called}");
	let bead = contents.items.iter().find(|item| item.id == "ab-7");
	assert!(bead.is_some_and(ledger_pane::item::Item::is_bead));
	let mut shown = Shown::with_path(&held.path, &options, folder.path());
	shown.see("1 thread");
	shown.press("\r");
	shown.see("a bead · ab-7, open");
}

/// Where `bd` cannot, the question stays as it is, and it can be tried again.
#[test]
fn a_bead_that_cannot_be_made_is_said() {
	let held = Held::new();
	let (folder, project) = in_a_folder(&held);
	held.ledger()
		.put_question(&project, None, "Could it?", false)
		.expect("it is written");
	bd(folder.path(), "echo 'no beads database found' >&2; exit 1");
	let options = ["--tab", "questions"];
	let mut shown = Shown::with_path(&held.path, &options, folder.path());
	shown.see("1 thread");
	shown.press("\r");
	shown.see("Could it?");
	shown.press("py");
	shown.see("no beads database found");
	shown.see("p make a bead");
	let contents = held.ledger().contents(&project.root).expect("it reads");
	assert!(contents.questions[0].waits && contents.items.len() == 1);
	shown.press("q");
	assert!(shown.end());
}
