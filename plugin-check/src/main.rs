//! Tries this repository's plugins with the Claude Code that is installed.
//!
//! Claude Code may change what it gives to plugins, and one then fails only
//! where somebody uses it. This looks at each plugin's manifest and runs its
//! tests, both by Claude Code itself. Then a short real session uses the
//! plugins, and what they recorded of it is looked at.
//!
//! The session has copies of the plugins, which are told that the person's
//! home folder is a temporary one: see [`copies`]. It is for whoever works on
//! the plugins, and takes no more than building them does: Rust, git and
//! Claude Code.

mod by_itself;
mod command;
mod copies;
mod session;

use std::{
	env,
	error::Error,
	fs,
	path::{Path, PathBuf},
	process::ExitCode,
	thread,
};

/// What went wrong before anything could be checked, in words.
type Outcome<T> = Result<T, Box<dyn Error + Send + Sync>>;

/// The plugins that carry a program of their own.
const WITH_PROGRAM: [&str; 3] =
	["ledger-pane", "adversarial-review", "foreman"];
/// All plugins that are tried.
const PLUGINS: [&str; 4] = [
	"ledger-pane",
	"adversarial-review",
	"foreman",
	"email-guard",
];

/// How it is called.
const HELP: &str = "\
Tries the plugins with the Claude Code that is installed on this computer.

  cargo run --release                     every check, in less than a minute
  cargo run --release -- --if-new         only if this version has not passed
  cargo run --release -- --no-session     without the session, which uses a
                                          little of your subscription (Haiku)
  cargo run --release -- --by-itself on   from now on by itself, when a chat
                                          starts in this project, or off again

It never starts by itself until you turn that on, for your own checkout.

Your ledger, your reviews and foreman's record are not touched; that is looked
at too, at the end. Of your own it writes which version passed or failed, to
.cache/plugins-skills in your home folder, and with --by-itself your settings
for this project, .claude/settings.local.json.
";

/// What one check looked at, and what is wrong there.
struct Finding {
	/// What was looked at.
	what: String,
	/// What is wrong; `None` where nothing is.
	wrong: Option<String>,
}

impl Finding {
	/// What came of looking at something.
	fn new(what: impl Into<String>, wrong: Option<String>) -> Self {
		Self {
			what: what.into(),
			wrong,
		}
	}
}

/// The repository's folder.
fn top() -> &'static Path {
	Path::new(env!("CARGO_MANIFEST_DIR"))
		.parent()
		.expect("the crate lies in the repository")
}

/// The person's home folder.
fn home() -> Outcome<PathBuf> {
	env::home_dir().ok_or_else(|| "your home folder is not known".into())
}

/// The version of Claude Code that is installed.
fn version() -> Outcome<String> {
	let said = command::output("claude", &["--version"], top())?;
	let first = said.split_whitespace().next();
	Ok(first.ok_or("claude --version says nothing")?.to_owned())
}

/// Has a session use the plugins, and another if anything was wrong in it. The
/// model may leave out a step now and then; what is broken fails both times.
fn twice(folder: &Path) -> Outcome<Vec<Finding>> {
	let once = |name: &str| {
		let work = folder.join(name);
		fs::create_dir(&work)?;
		session::check(&work, &copies::make(&work)?)
	};
	let first = once("first")?;
	let is_wrong = |it: &Finding| it.wrong.is_some();
	// What reached the person's own records is told, whatever comes after it.
	let is_own = first.last().is_some_and(is_wrong);
	if is_own || !first.iter().any(is_wrong) {
		return Ok(first);
	}
	once("second")
}

/// Runs every check, side by side where they do not depend on each other.
fn check(has_session: bool) -> Outcome<Vec<Finding>> {
	for name in WITH_PROGRAM {
		let wrong =
			command::wrong("cargo", &["build", "--quiet"], &top().join(name));
		if wrong.is_some() {
			return Ok(vec![Finding::new(format!("building {name}"), wrong)]);
		}
	}
	// Kept, to look at what the session did, where a check fails now and then.
	let is_kept = env::var_os("PLUGIN_CHECK_KEEP").is_some();
	let work = tempfile::Builder::new()
		.prefix("plugin-check-")
		.disable_cleanup(is_kept)
		.tempdir()?;
	if is_kept {
		println!("Kept: {}", work.path().display());
	}
	// As the programs write it, without a link on the way.
	let folder = work.path().canonicalize()?;
	thread::scope(|scope| {
		let mut begun = Vec::new();
		for name in PLUGINS {
			for (verb, what) in [("validate", "manifest"), ("test", "tests")] {
				begun.push(scope.spawn(move || {
					let at = top().join("plugins/claude-code").join(name);
					let wrong =
						command::wrong("claude", &["plugin", verb, "."], &at);
					Finding::new(format!("{name}: its {what}"), wrong)
				}));
			}
		}
		let used = has_session.then(|| scope.spawn(|| twice(&folder)));
		let mut found = Vec::new();
		for one in begun {
			found.push(one.join().map_err(|_| "a check broke off")?);
		}
		if let Some(used) = used {
			found.extend(used.join().map_err(|_| "the session broke off")??);
		}
		Ok(found)
	})
}

/// Runs the checks as the person asked for them, and tells what came of it.
fn by_hand(is_if_new: bool, has_session: bool) -> Outcome<ExitCode> {
	let version = version()?;
	let passed = by_itself::Passed::of(&home()?);
	if is_if_new && passed.has_passed(&version) {
		return Ok(ExitCode::SUCCESS);
	}
	println!("Trying the plugins with Claude Code {version} …");
	let found = check(has_session)?;
	for Finding { what, wrong } in &found {
		match wrong {
			None => println!("ok      {what}"),
			Some(wrong) => println!("BROKEN  {what}\n{wrong}\n"),
		}
	}
	let broken = found.iter().filter(|it| it.wrong.is_some()).count();
	if broken > 0 {
		println!("{broken} of {} checks failed.", found.len());
		return Ok(ExitCode::FAILURE);
	}
	if has_session {
		passed.passes(&version)?;
		println!("All {} checks passed.", found.len());
	} else {
		println!("All passed; without the session it does not count.");
	}
	Ok(ExitCode::SUCCESS)
}

/// Does what the words after the program's name ask for.
fn run() -> Outcome<ExitCode> {
	let given: Vec<String> = env::args().skip(1).collect();
	let words: Vec<&str> = given.iter().map(String::as_str).collect();
	match words.as_slice() {
		["--help" | "-h"] => print!("{HELP}"),
		["--by-itself", state @ ("on" | "off")] => {
			println!("{}", by_itself::set(top(), *state == "on")?);
		}
		["--at-start"] => by_itself::start()?,
		all if all
			.iter()
			.all(|it| ["--if-new", "--no-session"].contains(it)) =>
		{
			return by_hand(
				all.contains(&"--if-new"),
				!all.contains(&"--no-session"),
			);
		}
		_ => return Err(format!("it does not know that\n\n{HELP}").into()),
	}
	Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
	// A copy of this program stands in for those of the plugins.
	if let Some(code) = copies::stand_in() {
		return code;
	}
	run().unwrap_or_else(|error| {
		eprintln!("plugin-check: {error}");
		ExitCode::FAILURE
	})
}
