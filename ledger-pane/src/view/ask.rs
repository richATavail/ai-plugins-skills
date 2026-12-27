//! Asking trackers for the text of the ticket the person is at, while the view
//! goes on.

use std::{
	collections::{HashMap, HashSet},
	path::{Path, PathBuf},
	rc::Rc,
	sync::{
		Arc,
		atomic::{AtomicBool, Ordering},
		mpsc::{Receiver, Sender, channel},
	},
	thread::{self, JoinHandle},
	time::{Duration, Instant},
};

use crate::tracker::{Printed, Ticket, ask, question};

/// How long a ticket is selected beside its details before it is asked about,
/// so that going through a list starts no commands.
const REST: Duration = Duration::from_millis(300);

/// How long a text is not asked for again.
const KEPT: Duration = Duration::from_secs(60);

/// How many commands may be running.
const RUNNING_MOST: usize = 3;

/// What is known of a ticket's text.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Told {
	/// It has been asked for.
	Asking,
	/// The text.
	Text(Printed),
	/// Why there is none.
	Failed(String),
}

/// The person's stay at one ticket.
struct Visit {
	/// The ticket.
	ticket: Ticket,
	/// Since when.
	since: Instant,
	/// Whether what is to be asked for it has been.
	is_done: bool,
}

/// Asks, and keeps what it was told.
pub(super) struct Asker {
	/// Where the person's settings of trackers are.
	settings: PathBuf,
	/// The person's home folder.
	home: Option<PathBuf>,
	/// Where an answer is sent.
	sender: Sender<(Ticket, Told)>,
	/// Where the answers arrive.
	answers: Receiver<(Ticket, Told)>,
	/// The tickets being asked about.
	asking: HashSet<Ticket>,
	/// What was told of each, and when.
	told: HashMap<Ticket, (Rc<Told>, Instant)>,
	/// Where the person is; `None` at anything but a ticket.
	visit: Option<Visit>,
	/// Whether the view is ending, and the commands with it.
	is_ended: Arc<AtomicBool>,
	/// The threads that wait for the commands.
	threads: Vec<JoinHandle<()>>,
}

impl Drop for Asker {
	/// No command goes on without the view.
	fn drop(&mut self) {
		self.is_ended.store(true, Ordering::Relaxed);
		for thread in self.threads.drain(..) {
			let _ = thread.join();
		}
	}
}

impl Asker {
	/// One that has asked nothing yet. Its commands end once `is_ended` is set,
	/// which it sets itself when it is dropped.
	pub(super) fn new(
		settings: PathBuf,
		home: Option<PathBuf>,
		is_ended: Arc<AtomicBool>,
	) -> Self {
		let (sender, answers) = channel();
		Self {
			settings,
			home,
			sender,
			answers,
			asking: HashSet::new(),
			told: HashMap::new(),
			visit: None,
			is_ended,
			threads: Vec::new(),
		}
	}

	/// Whether something may come of the next look soon.
	pub(super) fn is_waiting(&self) -> bool {
		!self.asking.is_empty()
			|| self.visit.as_ref().is_some_and(|visit| !visit.is_done)
	}

	/// Takes the answers there are, asks for the text of the ticket shown when
	/// it is time to, and returns what is known of it. With the ticket comes
	/// whether the person opened it, and does not only pass by.
	pub(super) fn look(
		&mut self,
		shown: Option<(Ticket, bool)>,
	) -> Option<Rc<Told>> {
		while let Ok((ticket, told)) = self.answers.try_recv() {
			self.asking.remove(&ticket);
			self.told.insert(ticket, (Rc::new(told), Instant::now()));
		}
		let Some((ticket, is_opened)) = shown else {
			self.visit = None;
			return None;
		};
		let is_same = self
			.visit
			.as_ref()
			.is_some_and(|visit| visit.ticket == ticket);
		if !is_same {
			self.told.retain(|one, (_, when)| {
				*one == ticket || when.elapsed() < KEPT
			});
			self.visit = Some(Visit {
				ticket: ticket.clone(),
				since: Instant::now(),
				is_done: false,
			});
		}
		let is_due = self.visit.as_ref().is_some_and(|visit| {
			!visit.is_done && (is_opened || visit.since.elapsed() >= REST)
		});
		if is_due
			&& (self.is_known(&ticket) || self.start(&ticket))
			&& let Some(visit) = &mut self.visit
		{
			visit.is_done = true;
		}
		let told = self.told.get(&ticket).map(|(told, _)| Rc::clone(told));
		// An old text stays until the new one is there; a reason does not, or
		// it would seem to be the answer again.
		let is_queued =
			is_due && self.visit.as_ref().is_some_and(|visit| !visit.is_done);
		if is_queued || self.asking.contains(&ticket) {
			return told
				.filter(|told| matches!(**told, Told::Text(_)))
				.or_else(|| Some(Rc::new(Told::Asking)));
		}
		told
	}

	/// Whether a ticket need not be asked about.
	fn is_known(&self, ticket: &Ticket) -> bool {
		self.asking.contains(ticket)
			|| self.told.get(ticket).is_some_and(|(told, when)| {
				matches!(**told, Told::Text(_)) && when.elapsed() < KEPT
			})
	}

	/// Asks about a ticket. Returns whether that is done with: not while as many
	/// commands are running as may.
	fn start(&mut self, ticket: &Ticket) -> bool {
		if self.asking.len() >= RUNNING_MOST {
			return false;
		}
		let home = self.home.as_deref().map(Path::new);
		match question(ticket, &self.settings, home) {
			// The person may have taken the command out since.
			Ok(None) => {
				self.told.remove(ticket);
			}
			Ok(Some(question)) => {
				self.asking.insert(ticket.clone());
				let (sender, ticket) = (self.sender.clone(), ticket.clone());
				let is_ended = Arc::clone(&self.is_ended);
				self.threads.retain(|thread| !thread.is_finished());
				self.threads.push(thread::spawn(move || {
					let told = ask(&question, &is_ended)
						.map_or_else(Told::Failed, Told::Text);
					// The view may have ended meanwhile.
					let _ = sender.send((ticket, told));
				}));
			}
			Err(why) => {
				let told = (Rc::new(Told::Failed(why)), Instant::now());
				self.told.insert(ticket.clone(), told);
			}
		}
		true
	}
}

#[cfg(all(test, unix))]
mod tests {
	use std::fs;

	use tempfile::TempDir;

	use super::*;

	/// An asker whose tracker runs this script, with its folder.
	fn asker(script: &str) -> (TempDir, Asker) {
		let home = TempDir::new().expect("a folder can be made");
		let at = |name: &str| home.path().join(name);
		fs::write(at("tool.sh"), script).expect("it is written");
		let settings = r#"{"jira": {"content": ["sh", "tool.sh", "{id}"]}}"#;
		fs::write(at("trackers.json"), settings).expect("it is written");
		let folder = Some(home.path().to_owned());
		let is_ended = Arc::new(AtomicBool::new(false));
		let asker = Asker::new(at("trackers.json"), folder, is_ended);
		(home, asker)
	}

	/// A ticket of that tracker's.
	fn ticket(id: &str) -> Ticket {
		Ticket {
			root: "/work/app".to_owned(),
			tracker: "jira".to_owned(),
			id: id.to_owned(),
			url: None,
		}
	}

	/// The text now known of a ticket, looked for until there is one.
	fn text(asker: &mut Asker, ticket: &Ticket, is_opened: bool) -> String {
		loop {
			let told = asker.look(Some((ticket.clone(), is_opened)));
			match told.as_deref() {
				Some(Told::Text(printed)) => return printed.text.clone(),
				Some(Told::Failed(why)) => panic!("{why}"),
				_ => thread::sleep(Duration::from_millis(10)),
			}
		}
	}

	/// A list of hundreds may be gone through with a key held down.
	#[test]
	fn tickets_passed_by_are_not_asked_about() {
		let (home, mut asker) = asker("echo \"$1\" | tee -a asked");
		for n in 0..5 {
			let passed = Some((ticket(&n.to_string()), false));
			assert_eq!(asker.look(passed), None);
			thread::sleep(REST / 4);
		}
		assert_eq!(text(&mut asker, &ticket("last"), false), "last");
		let asked = fs::read_to_string(home.path().join("asked"));
		assert_eq!(asked.expect("it was asked"), "last\n");
	}

	/// The person is told that a ticket waits its turn.
	#[test]
	fn only_so_many_commands_run_at_once() {
		let (home, mut asker) = asker("echo >> asked; sleep 1; echo \"$1\"");
		for n in 0..5 {
			let told = asker.look(Some((ticket(&n.to_string()), true)));
			assert_eq!(told.as_deref(), Some(&Told::Asking), "{n}");
		}
		assert_eq!(asker.asking.len(), 3);
		thread::sleep(Duration::from_millis(500));
		let asked = fs::read_to_string(home.path().join("asked"));
		assert_eq!(asked.expect("they ask").len(), 3);
		let last = ticket("4");
		assert_eq!(text(&mut asker, &last, true), last.id);
	}

	/// The old text is better than none while the new one is on its way.
	#[test]
	fn an_old_text_stays_until_the_new_one_is_there() {
		let (home, mut asker) = asker("sleep 0.3; cat text");
		let write = |text| fs::write(home.path().join("text"), text);
		write("old").expect("it is written");
		let one = ticket("1");
		assert_eq!(text(&mut asker, &one, true), "old");
		write("new").expect("it is written");
		asker.look(None);
		assert_eq!(text(&mut asker, &one, true), "old");
		assert!(asker.asking.is_empty());
		for (_, when) in asker.told.values_mut() {
			*when = when.checked_sub(KEPT).expect("the clock goes back");
		}
		asker.look(None);
		assert_eq!(text(&mut asker, &one, true), "old");
		assert_eq!(asker.asking.len(), 1);
		// However busy the computer is.
		let begun = Instant::now();
		while text(&mut asker, &one, true) != "new" {
			assert!(begun.elapsed() < Duration::from_secs(20), "it stays");
			thread::sleep(Duration::from_millis(50));
		}
	}

	/// Nobody would read what they print, or stop them.
	#[test]
	fn no_command_outlives_the_view() {
		let (home, mut asker) = asker("echo $$ > started; sleep 43 | cat");
		asker.look(Some((ticket("1"), true)));
		thread::sleep(Duration::from_millis(500));
		let begun = Instant::now();
		drop(asker);
		assert!(begun.elapsed() < Duration::from_secs(1));
		let started = fs::read_to_string(home.path().join("started"));
		let started = started.expect("it began");
		let found = std::process::Command::new("pgrep")
			.args(["-g", started.trim()])
			.output();
		assert!(found.expect("it runs").stdout.is_empty());
	}
}
