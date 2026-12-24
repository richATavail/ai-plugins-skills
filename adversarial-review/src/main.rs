//! The `adversarial-review` program: see [`adversarial_review`].

use std::{env, io, process::ExitCode};

use adversarial_review::job;

/// How the program is used, as `--help` gives it.
const USAGE: &str = "\
adversarial-review: keeps the runs of an adversarial review

It works for the Claude Code plugin of the same name, which runs it as
  adversarial-review tool <target | run | note | delete>
with a JSON object on standard input.

Usage:
  adversarial-review --version
  adversarial-review --help
";

/// Does what the arguments ask, and gives what is to be printed.
fn run(arguments: &[String]) -> Result<String, String> {
	let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
	let answer = match *words {
		["--version" | "-V"] => {
			return Ok(format!(
				"adversarial-review {}",
				env!("CARGO_PKG_VERSION")
			));
		}
		["--help" | "-h"] => return Ok(USAGE.trim_end().to_owned()),
		["tool", name] => job::tool(name, io::stdin().lock())?,
		["plugin", name] => job::plugin(name, io::stdin().lock())?,
		_ => return Err("this was not understood; see --help".into()),
	};
	Ok(answer.to_string())
}

/// Runs the program.
fn main() -> ExitCode {
	let arguments = env::args_os().skip(1);
	let arguments: Vec<String> = arguments
		.map(|one| one.to_string_lossy().into_owned())
		.collect();
	match run(&arguments) {
		Ok(answer) => {
			println!("{answer}");
			ExitCode::SUCCESS
		}
		Err(why) => {
			eprintln!("{why}");
			ExitCode::FAILURE
		}
	}
}
