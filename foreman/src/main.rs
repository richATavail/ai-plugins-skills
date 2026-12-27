//! The `foreman` program: see [`foreman`].

use std::{
	env,
	io::{self, Read, Write},
	path::PathBuf,
	process::ExitCode,
};

use foreman::ask;
use serde_json::Value;

/// How the program is used, as `--help` gives it.
const USAGE: &str = "\
foreman: where the work of a coordinating AI session stands

Usage:
  foreman --version
  foreman --help

The work is recorded in Claude Code, by the plugin of the same name.
";

/// The person's own folder.
fn home() -> Result<PathBuf, String> {
	env::home_dir()
		.filter(|home| !home.as_os_str().is_empty())
		.ok_or_else(|| "your home folder is not known".into())
}

/// Does what the plugin asks, by the JSON on standard input.
fn plugin(what: &str) -> Result<String, String> {
	let mut given = String::new();
	io::stdin()
		.lock()
		.read_to_string(&mut given)
		.map_err(|error| format!("nothing could be read: {error}"))?;
	let given: Value = serde_json::from_str(&given)
		.map_err(|error| format!("that is no JSON: {error}"))?;
	ask::answer(&home()?, what, &given)
		.map(|answer| answer.to_string())
		.map_err(|why| why.to_string())
}

/// Does what the arguments ask, and gives what is to be printed.
fn run(arguments: &[String]) -> Result<String, String> {
	let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
	match *words {
		["--version" | "-V"] => {
			Ok(format!("foreman {}", env!("CARGO_PKG_VERSION")))
		}
		["--help" | "-h"] => Ok(USAGE.trim_end().to_owned()),
		["plugin", what] => plugin(what),
		_ => Err("this was not understood; see --help".into()),
	}
}

/// Runs the program.
fn main() -> ExitCode {
	let arguments: Vec<String> = env::args_os()
		.skip(1)
		.map(|one| one.to_string_lossy().into_owned())
		.collect();
	match run(&arguments) {
		Ok(answer) => {
			// Whoever reads it may be gone.
			let _ = writeln!(io::stdout(), "{answer}");
			ExitCode::SUCCESS
		}
		Err(why) => {
			let _ = writeln!(io::stderr(), "foreman: {why}");
			ExitCode::FAILURE
		}
	}
}
