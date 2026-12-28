//! Running the view in a terminal of its own: giving its screen the turns and
//! what the terminal reports, and leaving the terminal as it was.

use std::{
	env,
	io::{self, IsTerminal, stdout},
	mem, panic,
	path::{Path, PathBuf},
	process,
	sync::{
		Arc,
		atomic::{AtomicBool, Ordering},
	},
	thread,
	time::Duration,
};

use ratatui::{
	DefaultTerminal,
	crossterm::{
		cursor,
		event::{
			DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste,
			EnableMouseCapture,
		},
		execute,
	},
};
use tool_screen::{NOW, Screen, Waiting, Want, is_seen};

use super::{
	screen::{LedgerScreen, has_project},
	state::Tab,
};
use crate::project::project_of;

/// How long the view has to end by itself once it is told to.
const LAST: Duration = Duration::from_secs(1);

/// Shows the screen until the person leaves it or `is_ended` says to.
fn go(
	screen: &mut LedgerScreen,
	terminal: &mut DefaultTerminal,
	is_ended: &AtomicBool,
) -> io::Result<()> {
	let mut is_new = true;
	let mut waiting = Waiting::default();
	while !is_ended.load(Ordering::Relaxed) {
		is_new |= screen.turn(true);
		if is_new {
			is_new = false;
			terminal.draw(|frame| is_new = screen.draw(frame, frame.area()))?;
		}
		if waiting.is_empty() {
			// Even when there is more to draw at once, a key gets its turn.
			let until = if is_new { NOW } else { screen.patience() };
			waiting.gather(until)?;
		}
		// All there is by now, before drawing: a held key and the wheel come
		// faster than a slow terminal draws.
		while let Some(event) = waiting.next(!is_new, screen.is_writing())? {
			is_new |= is_seen(&event);
			match screen.take(event) {
				Want::Stay => {}
				Want::Pause => break,
				Want::Leave => return Ok(()),
				Want::Lend(_) => {
					screen.is_back(Err("it has nothing to start".to_owned()));
				}
			}
		}
	}
	Ok(())
}

/// Turns off what Ratatui does not know was turned on, and shows the cursor,
/// which it does only when it ends in the ordinary way. It fails only where
/// there is no terminal left to put right.
fn put_back() {
	let _ = execute!(
		stdout(),
		DisableMouseCapture,
		DisableBracketedPaste,
		cursor::Show
	);
}

/// What the view opens at.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Opening {
	/// An item, by its name in the ledger.
	pub item: Option<String>,
	/// The tab.
	pub tab: Tab,
	/// The name of a topic of the project.
	pub topic: Option<String>,
}

/// Shows the ledger in this terminal until the person quits. It opens at the
/// project of the folder it is started in when the ledger has that one, and
/// else at them all. It never makes a ledger.
///
/// # Errors
/// When this is no terminal, or the terminal fails; it is put back as it was
/// all the same.
pub fn run(
	database: PathBuf,
	settings_at: PathBuf,
	Opening { item, tab, topic }: Opening,
	is_from_foreman: bool,
) -> io::Result<()> {
	if !io::stdin().is_terminal() || !stdout().is_terminal() {
		return Err(io::Error::other("the view needs a terminal"));
	}
	let here = env::current_dir().ok();
	let here = here.as_deref().and_then(Path::to_str);
	let here = here.and_then(|folder| project_of(folder).ok());
	let project = here.map(|project| project.root);
	let project = project.filter(|root| has_project(&database, root));
	let mut screen = LedgerScreen::new(database, settings_at, project, false);
	if is_from_foreman {
		screen.comes_from_foreman();
	}
	screen.pick(tab);
	match (item, topic) {
		(Some(id), topic) => screen.show(&id, topic.as_deref()),
		(None, Some(topic)) => screen.show_topic(&topic),
		(None, None) => {}
	}

	let is_ended = screen.ends();
	let ends = Arc::clone(&is_ended);
	// Being told to stop from outside ends it as `q` does. But the ledger may
	// be waited for just then, or a key that never comes, as its terminal was
	// closed. Where this cannot be arranged the view still works.
	let _ = ctrlc::set_handler(move || {
		ends.store(true, Ordering::Relaxed);
		thread::sleep(LAST);
		put_back();
		let _ = ratatui::try_restore();
		process::exit(1);
	});
	// Ratatui puts its own hook before this one.
	let hook = panic::take_hook();
	panic::set_hook(Box::new(move |info| {
		put_back();
		hook(info);
	}));
	let mut terminal = ratatui::try_init()?;
	let shown = execute!(stdout(), EnableMouseCapture, EnableBracketedPaste)
		.and_then(|()| go(&mut screen, &mut terminal, &is_ended));
	put_back();
	let restored = ratatui::try_restore();
	// All it would do now is to show the cursor again. Where the terminal was
	// closed it cannot, and to say so there would bring the program down.
	mem::forget(terminal);
	shown.and(restored)
}
