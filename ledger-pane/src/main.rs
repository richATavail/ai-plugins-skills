//! The `ledger-pane` program: see [`ledger_pane`].

use std::{
	env,
	ffi::OsString,
	io::{self, Write},
	path::PathBuf,
	process::ExitCode,
};

use ledger_pane::{
	read::Wanted,
	view::{Opening, Tab},
};

/// How the program is used, as `--help` gives it.
const USAGE: &str = "\
ledger-pane: a ledger of the decisions and tickets waiting on you

Usage:
  ledger-pane view [--database <path>]  show the ledger in this terminal
  ledger-pane view --decision <id>      show it at one decision of this project
  ledger-pane view --item <name>        the same with a ticket, as the ledger
                                        names it, such as 'jira SHOP-118'
  ledger-pane view --tab <tab>          show decisions, beads, tickets or threads
  ledger-pane view --topic <name>       show one topic of this project
  ledger-pane view --looks              print the view's looks, to change them
  ledger-pane settings                  print what is set, and by which file
  ledger-pane read --project <folder> [--since <time>] [--id <id>]...
              [--ticket <name>]...      print its decisions as JSON: those that
                                        are open, settled since, or named; and
                                        the tickets that are named
  ledger-pane mcp [--database <path>]   serve the ledger to an agent over MCP
  ledger-pane --version
  ledger-pane --help

The ledger is ~/.claude/ledger-pane/ledger.db unless --database gives another.
The view's looks are in view.toml beside it.
";

/// What a command line asks for.
enum Asked {
	/// To serve the ledger in this file, or in the usual one.
	Serve(Option<PathBuf>),
	/// To show the ledger in this file, or in the usual one; what at; and
	/// whether foreman's view opens it, which says so by an option that is no
	/// part of how people use the program.
	View(Option<PathBuf>, Opening, bool),
	/// To print decisions of the ledger in this file, or in the usual one.
	Read(Option<PathBuf>, Wanted),
	/// The view's looks.
	Looks,
	/// What is set, and by which file.
	Settings,
	/// To do this job for the Claude Code plugin. It is no part of how people
	/// use the program, so [`USAGE`] says nothing of it.
	Plugin(String),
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
	let is_view = match first.to_str() {
		Some("--version" | "-V") => return Ok(Asked::Version),
		Some("--help" | "-h") => return Ok(Asked::Help),
		Some("plugin") => {
			let job = arguments.next().unwrap_or_default();
			return Ok(Asked::Plugin(job.to_string_lossy().into_owned()));
		}
		Some("settings") => return Ok(Asked::Settings),
		Some("read") => return reading(arguments),
		Some("mcp") => false,
		Some("view") => true,
		_ => return Err("Say what to do, such as: ledger-pane view".to_owned()),
	};
	let (mut database, mut at) = (None, Opening::default());
	let mut is_from_foreman = false;
	while let Some(argument) = arguments.next() {
		if is_view && argument == "--looks" {
			return Ok(Asked::Looks);
		}
		if is_view && argument == "--from-foreman" {
			is_from_foreman = true;
			continue;
		}
		if is_view && (argument == "--decision" || argument == "--item") {
			let id = arguments.next().filter(|id| !id.is_empty());
			let id = id.ok_or("--decision needs an ID, such as D-7KQ2.")?;
			at.item = Some(id.to_string_lossy().into_owned());
			continue;
		}
		if is_view && argument == "--tab" {
			let name = arguments.next().unwrap_or_default();
			// The last was called so before.
			let is_old = name.eq_ignore_ascii_case("questions");
			at.tab = Tab::ALL
				.into_iter()
				.find(|tab| name.eq_ignore_ascii_case(tab.word()))
				.or(is_old.then_some(Tab::Questions))
				.ok_or("--tab is all, decisions, beads, tickets or threads.")?;
			continue;
		}
		if is_view && argument == "--topic" {
			let name = arguments.next().filter(|name| !name.is_empty());
			let name = name.ok_or("--topic needs a topic's name.")?;
			at.topic = Some(name.to_string_lossy().into_owned());
			continue;
		}
		if argument != "--database" {
			let argument = argument.to_string_lossy();
			return Err(format!("There is no option {argument}."));
		}
		let path = arguments.next().filter(|path| !path.is_empty());
		database = Some(path.ok_or("--database needs a path.")?.into());
	}
	Ok(if is_view {
		Asked::View(database, at, is_from_foreman)
	} else {
		Asked::Serve(database)
	})
}

/// Reads the rest of a command line that asks for decisions.
fn reading(
	mut arguments: impl Iterator<Item = OsString>,
) -> Result<Asked, String> {
	let (mut database, mut wanted) = (None, Wanted::default());
	while let Some(name) = arguments.next() {
		let name = name.to_string_lossy().into_owned();
		let known = ["--database", "--project", "--since", "--id", "--ticket"];
		if !known.contains(&&*name) {
			return Err(format!("There is no option {name}."));
		}
		let given = arguments.next().filter(|given| !given.is_empty());
		let given = given.ok_or_else(|| format!("{name} needs a value."))?;
		if name == "--database" {
			database = Some(given.into());
			continue;
		}
		let text = given.to_string_lossy().into_owned();
		match &*name {
			"--project" => wanted.project = text,
			"--since" => wanted.since = Some(text),
			"--ticket" => wanted.tickets.push(text),
			_ => wanted.ids.push(text),
		}
	}
	if wanted.project.is_empty() {
		return Err("read needs --project, a folder.".to_owned());
	}
	Ok(Asked::Read(database, wanted))
}

/// What to say when the person's home folder is not known.
const HOMELESS: &str = "Your home folder is not known; give --database.";

/// The folder the Claude Code plugin keeps the ledger in; `None` when the
/// person's home folder is not known.
fn usual_folder() -> Option<PathBuf> {
	let home = env::home_dir().filter(|home| !home.as_os_str().is_empty())?;
	Some(home.join(".claude").join("ledger-pane"))
}

/// The ledger's file: the one given, or the usual one.
fn database_at(given: Option<PathBuf>) -> Result<PathBuf, String> {
	given
		.or_else(|| Some(usual_folder()?.join("ledger.db")))
		.ok_or_else(|| HOMELESS.to_owned())
}

/// The person's settings for the view, wherever the ledger shown is.
fn settings_at() -> Result<PathBuf, String> {
	let folder = usual_folder().ok_or("Your home folder is not known.")?;
	Ok(folder.join("view.toml"))
}

/// Does what the command line asked, or says why not.
fn run(asked: Asked) -> Result<(), String> {
	match asked {
		Asked::Version => {
			println!("ledger-pane {}", env!("CARGO_PKG_VERSION"));
			Ok(())
		}
		Asked::Help => {
			print!("{USAGE}");
			Ok(())
		}
		Asked::Serve(database) => {
			ledger_pane::server::run(database_at(database)?)
				.map_err(|error| error.to_string())
		}
		Asked::View(database, at, is_from_foreman) => ledger_pane::view::run(
			database_at(database)?,
			settings_at()?,
			at,
			is_from_foreman,
		)
		.map_err(|error| format!("{error}.")),
		Asked::Read(database, mut wanted) => {
			wanted.project = ledger_pane::read::project_named(&wanted.project);
			let found =
				ledger_pane::read::decisions(&database_at(database)?, &wanted)
					.map_err(|error| error.to_string())?;
			println!("{found}");
			Ok(())
		}
		Asked::Plugin(job) => ledger_pane::plugin::run(
			&job,
			io::stdin().lock(),
			io::stdout().lock(),
		),
		Asked::Settings => {
			let home = env::home_dir().filter(|it| !it.as_os_str().is_empty());
			let home = home.ok_or("Your home folder is not known.")?;
			print!("{}", ledger_pane::listing::listing(&home).page());
			Ok(())
		}
		Asked::Looks => {
			let settings = settings_at()?;
			let (looks, mistakes) = ledger_pane::view::looks_in_force(
				&settings,
			)
			.map_err(|error| {
				format!("{} could not be read: {error}.", settings.display())
			})?;
			print!("{looks}");
			for mistake in mistakes {
				eprintln!("ledger-pane: {mistake}");
			}
			Ok(())
		}
	}
}

/// Runs the program. Only protocol goes to standard output while it serves,
/// so what is wrong goes to standard error, where clients log it.
fn main() -> ExitCode {
	let asked = asked(env::args_os().skip(1));
	// The plugin's pane shows the reason in a sentence of its own.
	let lead = match asked {
		Ok(Asked::Plugin(_)) => "",
		_ => "ledger-pane: ",
	};
	match asked.and_then(run) {
		Ok(()) => ExitCode::SUCCESS,
		Err(why) => {
			// Its terminal may be closed, which `eprintln` does not bear.
			let _ = writeln!(io::stderr(), "{lead}{why}");
			ExitCode::FAILURE
		}
	}
}
