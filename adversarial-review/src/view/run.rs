//! Running the view in a terminal of its own: giving its screen the turns and
//! what the terminal reports, and leaving the terminal as it was.

use std::{
	io::{self, IsTerminal, stdout},
	mem, panic,
	path::{Path, PathBuf},
	process::{self, Command},
	sync::{
		Arc,
		atomic::{AtomicBool, Ordering},
	},
	thread,
	time::Duration,
};

use ratatui::{
	DefaultTerminal, Terminal,
	backend::CrosstermBackend,
	crossterm::{
		cursor,
		event::{
			DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste,
			EnableMouseCapture,
		},
		execute,
		terminal::{Clear, ClearType, EnterAlternateScreen, enable_raw_mode},
	},
};
use tool_screen::{NOW, Screen, Waiting, Want, is_seen};

use super::screen::ReviewsScreen;

/// How long the view has to end by itself once it is told to.
const LAST: Duration = Duration::from_secs(1);

/// Leaves the terminal to another program until the person ends that, and takes
/// it again. Returns how that went.
fn lend(
	terminal: &mut DefaultTerminal,
	program: &mut Command,
	is_away: &AtomicBool,
) -> io::Result<Result<(), String>> {
	is_away.store(true, Ordering::Relaxed);
	put_back();
	ratatui::try_restore()?;
	let ran = match program.status() {
		Ok(status) if status.success() => Ok(()),
		// What it said went with the screen it said it on.
		Ok(status) => Err(format!(
			"ended with an error ({status}). Start it by itself to see what it \
			 says."
		)),
		Err(error) => Err(format!("could not be started: {error}.")),
	};
	enable_raw_mode()?;
	execute!(
		stdout(),
		EnterAlternateScreen,
		Clear(ClearType::All),
		EnableMouseCapture,
		EnableBracketedPaste
	)?;
	// Anew, as nothing of what it drew is there. To clear this one would ask the
	// terminal where the cursor is, which not every one answers.
	let new = Terminal::new(CrosstermBackend::new(stdout()))?;
	// The old one is not let go in the ordinary way, as at the view's end.
	mem::forget(mem::replace(terminal, new));
	is_away.store(false, Ordering::Relaxed);
	Ok(ran)
}

/// Shows the screen until the person leaves it or `is_ended` says to.
fn go(
	screen: &mut ReviewsScreen,
	terminal: &mut DefaultTerminal,
	is_ended: &AtomicBool,
	is_away: &AtomicBool,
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
				Want::Lend(mut program) => {
					screen.is_back(lend(terminal, &mut program, is_away)?);
					// It was typed for what had the terminal.
					waiting.clear();
					is_new = true;
					break;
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

/// Shows the reviews of the project that `here` is in, in this terminal, until
/// the person quits. `home` is the person's own folder.
///
/// # Errors
/// When this is no terminal, or the terminal fails; it is put back as it was
/// all the same.
pub fn run(
	here: &Path,
	settings_at: PathBuf,
	home: PathBuf,
	is_from_foreman: bool,
) -> io::Result<()> {
	if !io::stdin().is_terminal() || !stdout().is_terminal() {
		return Err(io::Error::other("the view needs a terminal"));
	}
	let mut screen = ReviewsScreen::new(here, settings_at, home, false)?;
	if is_from_foreman {
		screen.comes_from_foreman();
	}
	let is_ended = Arc::new(AtomicBool::new(false));
	let is_away = Arc::new(AtomicBool::new(false));

	let ends = Arc::clone(&is_ended);
	let away = Arc::clone(&is_away);
	// Being told to stop from outside ends it as `q` does. But a review may be
	// waited for just then, or a key that never comes, as its terminal was
	// closed. Where this cannot be arranged the view still works.
	let _ = ctrlc::set_handler(move || {
		ends.store(true, Ordering::Relaxed);
		// Claude Code has the terminal, and is told by itself; the view ends
		// after it.
		if away.load(Ordering::Relaxed) {
			return;
		}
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
		.and_then(|()| go(&mut screen, &mut terminal, &is_ended, &is_away));
	put_back();
	let restored = ratatui::try_restore();
	// All it would do now is to show the cursor again. Where the terminal was
	// closed it cannot, and to say so there would bring the program down, with
	// a review that waits for its chat not taken back.
	mem::forget(terminal);
	shown.and(restored)
}
