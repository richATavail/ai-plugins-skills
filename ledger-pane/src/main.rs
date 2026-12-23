//! The `ledger-pane` program: see [`ledger_pane`].

use std::{env, ffi::OsString, path::PathBuf, process::ExitCode};

/// How the program is used, as `--help` gives it.
const USAGE: &str = "\
ledger-pane: a ledger of the decisions and tickets waiting on you

Usage:
  ledger-pane mcp [--database <path>]   serve the ledger to an agent over MCP
  ledger-pane --version
  ledger-pane --help

The ledger is ~/.claude/ledger-pane/ledger.db unless --database gives another.
";

/// What a command line asks for.
enum Asked {
	/// To serve the ledger in this file, or in the usual one.
	Serve(Option<PathBuf>),
	/// The version.
	Version,
	/// How it is used.
	Help,
}

/// Reads the command line; `Err` holds what is wrong with it.
fn asked(
	arguments: impl IntoIterator<Item = OsString>,
) -> Result<Asked, String> {
	let mut arguments = arguments.into_iter();
	let first = arguments.next().unwrap_or_default();
	match first.to_str() {
		Some("--version" | "-V") => return Ok(Asked::Version),
		Some("--help" | "-h") => return Ok(Asked::Help),
		Some("mcp") => {}
		_ => return Err("Say what to do, such as: ledger-pane mcp".to_owned()),
	}
	let mut database = None;
	while let Some(argument) = arguments.next() {
		if argument != "--database" {
			let argument = argument.to_string_lossy();
			return Err(format!("There is no option {argument}."));
		}
		let path = arguments.next().filter(|path| !path.is_empty());
		database = Some(path.ok_or("--database needs a path.")?.into());
	}
	Ok(Asked::Serve(database))
}

/// Where the Claude Code plugin keeps the ledger; `None` when the person's
/// home folder is not known.
fn usual_database() -> Option<PathBuf> {
	let home = env::home_dir().filter(|home| !home.as_os_str().is_empty())?;
	Some(home.join(".claude/ledger-pane/ledger.db"))
}

/// Does what the command line asks, or says what is wrong with it.
fn run() -> Result<(), String> {
	match asked(env::args_os().skip(1))? {
		Asked::Version => {
			println!("ledger-pane {}", env!("CARGO_PKG_VERSION"));
			Ok(())
		}
		Asked::Help => {
			print!("{USAGE}");
			Ok(())
		}
		Asked::Serve(database) => {
			let database = database
				.or_else(usual_database)
				.ok_or("Your home folder is not known; give --database.")?;
			ledger_pane::server::run(database)
				.map_err(|error| error.to_string())
		}
	}
}

/// Runs the program. Only protocol goes to standard output while it serves,
/// so what is wrong goes to standard error, where clients log it.
fn main() -> ExitCode {
	match run() {
		Ok(()) => ExitCode::SUCCESS,
		Err(why) => {
			eprintln!("ledger-pane: {why}");
			ExitCode::FAILURE
		}
	}
}
