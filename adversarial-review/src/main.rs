//! The `adversarial-review` program: see [`adversarial_review`].

use std::{
	env,
	io::{self, Write},
	path::{Path, PathBuf},
	process::ExitCode,
	time::SystemTime,
};

use adversarial_review::{git, job, listing, read, view};

/// How the program is used, as `--help` gives it.
const USAGE: &str = "\
adversarial-review: keeps the runs of an adversarial review

Usage:
  adversarial-review view          show this project's reviews in this terminal
  adversarial-review view --looks  print the view's looks, to change them
  adversarial-review settings      print what is set here, and by which file
  adversarial-review read --project <folder>
                                   print the project's reviews as JSON
  adversarial-review --version
  adversarial-review --help

The view's looks are in ~/.claude/adversarial-review/view.toml.

A review is started and done in Claude Code, by the plugin of the same name,
which runs this program as
  adversarial-review tool <target | run | note | delete>
with a JSON object on standard input.
";

/// The person's own folder, and the settings of the view in it.
fn settings() -> Result<(PathBuf, PathBuf), String> {
	let home = env::home_dir().filter(|home| !home.as_os_str().is_empty());
	let home = home.ok_or("your home folder is not known")?;
	let settings = home.join(".claude/adversarial-review/view.toml");
	Ok((home, settings))
}

/// Prints the looks of the view, and says what in the person's settings was not
/// understood.
fn looks() -> Result<(), String> {
	let (_, settings) = settings()?;
	let (looks, mistakes) =
		view::looks_in_force(&settings).map_err(|error| {
			format!("{} could not be read: {error}", settings.display())
		})?;
	print!("{looks}");
	for mistake in mistakes {
		eprintln!("{mistake}");
	}
	Ok(())
}

/// Shows the view until the person quits. foreman's view says when it opens
/// this one, by an option that is no part of how people use the program.
fn show(is_from_foreman: bool) -> Result<(), String> {
	let (home, settings) = settings()?;
	let here = env::current_dir()
		.map_err(|error| format!("this folder cannot be read: {error}"))?;
	view::run(&here, settings, home, is_from_foreman)
		.map_err(|error| error.to_string())
}

/// Does what the arguments ask, and gives what is to be printed yet.
fn run(arguments: &[String]) -> Result<Option<String>, String> {
	let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
	let answer = match *words {
		["--version" | "-V"] => {
			let version = env!("CARGO_PKG_VERSION");
			return Ok(Some(format!("adversarial-review {version}")));
		}
		["--help" | "-h"] => return Ok(Some(USAGE.trim_end().to_owned())),
		["view"] => return show(false).map(|()| None),
		["view", "--from-foreman"] => return show(true).map(|()| None),
		["view", "--looks"] => return looks().map(|()| None),
		["settings"] => {
			let (home, _) = settings()?;
			let here = env::current_dir().map_err(|error| {
				format!("this folder cannot be read: {error}")
			})?;
			let root = git::root(&here)?.unwrap_or(here);
			let page = listing::listing(&root, &home).page();
			return Ok(Some(page.trim_end().to_owned()));
		}
		["read", "--project", project] => {
			let (home, _) = settings()?;
			let project = Path::new(project);
			read::reviews(project, Some(&home), SystemTime::now())?.answer
		}
		["tool", name] => job::tool(name, io::stdin().lock())?,
		["plugin", name] => job::plugin(name, io::stdin().lock())?,
		_ => return Err("this was not understood; see --help".into()),
	};
	Ok(Some(answer.to_string()))
}

/// Runs the program.
fn main() -> ExitCode {
	let arguments = env::args_os().skip(1);
	let arguments: Vec<String> = arguments
		.map(|one| one.to_string_lossy().into_owned())
		.collect();
	match run(&arguments) {
		Ok(answer) => {
			if let Some(answer) = answer {
				println!("{answer}");
			}
			ExitCode::SUCCESS
		}
		Err(why) => {
			// Its terminal may be closed, which `eprintln` does not bear.
			let _ = writeln!(io::stderr(), "{why}");
			ExitCode::FAILURE
		}
	}
}
