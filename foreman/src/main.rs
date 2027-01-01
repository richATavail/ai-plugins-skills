//! The `foreman` program: see [`foreman`].

use std::{
	env,
	ffi::OsString,
	io::{self, IsTerminal, Read, Write},
	path::{Path, PathBuf},
	process::ExitCode,
};

use foreman::{
	agent_notes::{self, NoteKind, Writer},
	ask, listing, moving_in,
	piece::Subject,
	plan_page, project,
	runner::{self, Order},
	settings::Settings,
	sharing::{self, Left},
	there,
	trouble::Trouble,
	view, watcher, worker,
};
use serde_json::Value;

/// The exit code of what was not done.
const FAILED: u8 = 1;

/// That of `foreman plugin` where the record is too new for this program, and of
/// nothing else there: the plugin of another version goes by it. Other commands
/// have [`FAILED`] for it too, as a script may go by that.
const TOO_OLD: u8 = 3;

/// How the program is used, as `--help` gives it.
const USAGE: &str = "\
foreman: where the work of a coordinating AI session stands

Usage:
  foreman run [--piece <W-12> | --wave <name>] --as <kind> [options] -- <command>
  foreman wait <number>  watch a job of this project that runs already, for its
                         result
  foreman hand <number> --then <file> | --if-failed <file>
                         hand over a job of this project that runs already, as
                         foreman run does
  foreman stop <number> [<number> ...]
                         a session stops jobs that it ordered or that are of its
                         own work, or takes them out of the line
  foreman view           show the work of this project in this terminal
  foreman view --looks   print the view's looks, to change them
  foreman plan [P-1]     print the plan of this project's work
  foreman plan --markdown  the same as a table for a document
  foreman plan --export    the same as a file, to make it again from
  foreman note [--piece <W-12> | --wave <name>] <text>
                         keep a note on the way, for whoever goes on after you:
                         what is done, what is left, what you found
  foreman note [...] --file <file>   the same from a file; without either, what
                         comes in is taken: foreman note <<'END'
  foreman worker add --pid <n> --piece <W-12> --name <what it does> [options]
                         have foreman watch a program that works for you outside
                         of a chat, such as a claude -p that you left running
  foreman worker         print the workers that are watched, each with how long,
                         its last sign of life and the latest known of it
  foreman worker says [<number>] <text>
                         say what a worker is at. One whose text begins with
                         waiting, as in: waiting for the review, is given longer
                         before it counts as silent
  foreman worker move <number> <W-12>  put it onto a piece, or onto another
  foreman worker forget <number>  watch it no longer; its process is left alone
  foreman notes          print what is owed, the points for pull requests still
                         to come, and the lines for you
  foreman notes <W-12 or wave>  the points for the pull request of that
  foreman notes <W-12> --agents  all that its agents left: what they handed over
                         or wrote on the way, their reports, and the last words
                         of one that was cut off
  foreman notes --export   all notes of this project as text
  foreman notes --import <file>  take such a text in; what is there stays
  foreman cost           print what work cost, by month, by project and by
                         day, where Claude is billed by use
  foreman clean          say what could be deleted of finished work, and how much
                         it is; only the person deletes, in the view: h, then D
  foreman export [<file>] [--logs]  write all that foreman has of this project
                         into one zip, with the jobs' output if wanted; into the
                         home folder where no file is named. Not for git: it may
                         hold a key
  foreman import <file>  take such a file in, for the project of this folder,
                         also on another computer; not where foreman has work of
                         the project already
  foreman computer       the other computers that jobs may run on, and whether
                         each answers
  foreman computer add <name> <ssh name>
                         put foreman on another computer that SSH reaches, after
                         your y, so that jobs can run there: foreman run --on
  foreman computer clean <name> [<folder>...]
                         the folders with your code that foreman has there, with
                         their sizes; deletes those that you name, after your y
  foreman computer remove <name>
                         take it away from there again
  foreman settings       print the settings in force in this project
  foreman settings --export <file> [--with-words]
                         write what you set for all your projects, in foreman and
                         for the reviews, for another computer. Paths, programs,
                         costs, looks and what is for one computer stay; what is
                         in your own words goes only with --with-words
  foreman settings --import <file>
                         take such a file in: it shows what would change, and
                         writes it after your y
  foreman --version
  foreman --help

foreman run runs a command for a piece of work once it is its turn, and gives
its exit code; 124 at its time limit, and 137 at its memory limit. An agent gets
75 after 4 minutes where the job is not over: it goes on by itself, and the agent
hands it over or waits on. That is no result; for a command that itself ends with
75 it gives 1. Without
--piece and --wave it is for the open piece whose worktree foreman is started in,
or, in a reviewer's copy, for what the review is of, but a step of your own never
for a wave. That the command itself changes into another folder does not count.
Anywhere else it is for no piece, and says so: it runs, counts for no step, and
cannot be handed over.
  --as build|quick|full|system|break|measure
                    or a step of your own from the settings that a job does
  --part <name>     which part of the quick or the full checks it is, by the
                    names in the settings
  --gb <n>          how much memory it takes; for break the most it may take
  --cores <n>       how many cores it takes; it waits until they are free
  --alone           it wants the computer to itself
  --minutes <n>     the longest the whole command may take, with what it builds
                    first, once it is its turn
  --why <text>      with break: what is broken, and to see what. A command that
                    finds out itself whether the fault was caught says so in a
                    line of its own: foreman-break: caught, or missed
  --in-copy         with break: you say that your command puts the fault into a
                    copy of its own, never into this folder, which is then not
                    said to perhaps hold it; foreman makes no copy, and does
                    not look
  --anyway          run it though this folder does not have the code of the
                    piece or wave; build, quick, full and system are refused
                    there otherwise, since the result would not count
  --on <name>       it runs on another computer. One that foreman computer
                    lists gets the files of this folder as git knows them, also
                    those not committed, and runs the command there, in a folder
                    with just them; the log and the result come back. With any
                    other name the command runs here, and takes its turn and
                    its memory and cores here like every job, one at a time of
                    each name. Its result counts once it prints which commit was
                    there, whole, in a line of its own: foreman-code: <commit>
  --try             with --on: only to see how that computer does, for no piece
                    and no wave; it counts for nothing, and needs no --as
  --bring <path>    with --on: a file or a folder that the command leaves there,
                    from the project's folder on, is brought here beside the
                    log; the result says where. May be given several times
  --each <file>     in place of a command: one on each line of a file
  --then <file>     hand the job over and end: once it is over, who coordinates
                    gets the result with the notes in this file, which
                    is best written outside the worktree. The exit code 0 says
                    that it was handed over, not that it passed
  --if-failed <file> the same, and the notes come only if it failed; if it
                    passed, who coordinates gets one line that says so. A
                    measurement has no wrong end: its notes come only if it is
                    ended before it is over, or its code is not known

foreman worker add watches a program that no chat tells of: who coordinates is
told when it ends, when it is gone, and when it gave no sign of life for as long
as an agent may. foreman does not limit it, have it wait in line or stop it, and
a program's exit code is known only to whoever started it.
  --pid <n>         its process, which has to run
  --name <text>     what it does, in a few words
  --piece <W-12>    the piece it works on; its folder is then the piece's.
                    Without one it is not on the board, which has pieces alone
  --session <id>    its Claude session: its transcript is a sign of life, and
                    says what it said last
  --log <file>      the file with its output, likewise
  --done <file>     a file that it writes at its very end; once it is there, the
                    worker finished, and gone without it, it did not

The work is recorded in Claude Code, by the plugin of the same name.
";

/// The person's own folder.
fn home() -> Result<PathBuf, String> {
	// One that works for another computer has all in a folder of its own.
	there::served()
		.map(Path::to_owned)
		.or_else(env::home_dir)
		.filter(|home| !home.as_os_str().is_empty())
		.ok_or_else(|| "your home folder is not known".into())
}

/// Does what the plugin asks, by the JSON on standard input.
fn plugin(what: &str) -> Result<String, (u8, String)> {
	let other = |why: String| (FAILED, why);
	let mut given = String::new();
	io::stdin()
		.lock()
		.read_to_string(&mut given)
		.map_err(|error| other(format!("nothing could be read: {error}")))?;
	let given: Value = serde_json::from_str(&given)
		.map_err(|error| other(format!("that is no JSON: {error}")))?;
	ask::answer(&home().map_err(other)?, what, &given)
		.map(|answer| answer.to_string())
		.map_err(|why| match why {
			Trouble::Newer(_) => (TOO_OLD, why.to_string()),
			_ => other(why.to_string()),
		})
}

/// Reads what is to be run.
fn order(words: &[&str]) -> Result<Order, String> {
	let mut order = Order {
		words: words.iter().map(|&word| word.to_owned()).collect(),
		..Order::default()
	};
	let mut words = words.iter();
	while let Some(&word) = words.next() {
		if word == "--" {
			order.command = words.map(|&word| word.to_owned()).collect();
			break;
		}
		if word == "--in-copy" {
			order.is_in_copy = true;
			continue;
		}
		if word == "--anyway" {
			order.is_anyway = true;
			continue;
		}
		if word == "--try" {
			order.is_try = true;
			continue;
		}
		if word == "--alone" {
			order.is_alone = true;
			continue;
		}
		let value = words.next().filter(|value| **value != "--");
		let value = || {
			value
				.map(|&value| value.to_owned())
				.ok_or_else(|| format!("{word} needs a value"))
		};
		let number = || {
			value()?
				.parse()
				.ok()
				.filter(|&number: &u64| number > 0)
				.ok_or_else(|| format!("{word} needs a whole number above 0"))
		};
		match word {
			"--piece" => order.piece = Some(value()?),
			"--wave" => order.wave = Some(value()?),
			"--as" => order.kind = value()?,
			"--part" => order.part = Some(value()?),
			"--gb" => order.gb = Some(number()?),
			"--cores" => order.cores = Some(number()?),
			"--minutes" => order.minutes = Some(number()?),
			"--why" => order.why = Some(value()?),
			"--on" => order.host = Some(value()?),
			"--bring" => order.bring.push(value()?),
			"--each" => order.each = Some(value()?.into()),
			"--then" => order.then = Some(value()?.into()),
			"--if-failed" => order.if_failed = Some(value()?.into()),
			"--there" => order.there = Some(value()?),
			"--wrap" => {
				order.wrap =
					serde_json::from_str(&value()?).map_err(|why| {
						format!("--wrap is not understood: {why}")
					})?;
			}
			"--job" => {
				order.job = i64::try_from(number()?).ok();
			}
			_ => {
				return Err(format!(
					"there is no option {word}; the command goes after --"
				));
			}
		}
	}
	Ok(order)
}

/// Runs a command for a piece of work, and gives its exit code.
fn run_job(words: &[&str]) -> Result<i32, String> {
	let mut own = words.iter().take_while(|word| **word != "--");
	if words.is_empty() || own.any(|word| matches!(*word, "--help" | "-h")) {
		print!("{USAGE}");
		return Ok(0);
	}
	let here = env::current_dir()
		.map_err(|error| format!("this folder cannot be read: {error}"))?;
	runner::run(&home()?, &here, &order(words)?).map_err(|why| why.to_string())
}

/// The number of a job as it was given, and the record.
fn job_named(id: &str) -> Result<(i64, foreman::store::Store), String> {
	let id: i64 = id
		.parse()
		.map_err(|_| "give the number of a job, such as 197".to_owned())?;
	let path = ask::record(&home()?);
	if !path.exists() {
		return Err("nothing is recorded yet".into());
	}
	let store = foreman::store::Store::open(&path);
	Ok((id, store.map_err(|why| why.to_string())?))
}

/// Watches a job that runs already, and gives its exit code.
fn wait(id: &str) -> Result<i32, String> {
	let here = env::current_dir()
		.map_err(|error| format!("this folder cannot be read: {error}"))?;
	let (id, mut store) = job_named(id)?;
	watcher::wait((&home()?, &here), &mut store, id)
		.map_err(|why| why.to_string())
}

/// Does what a key may that is held to this program: see [`there::allowed`].
fn only() -> foreman::trouble::Result<i32> {
	let asked = env::var("SSH_ORIGINAL_COMMAND").unwrap_or_default();
	match there::allowed(&asked)? {
		there::Allowed::Serve => there::serve().map(|()| 0),
		there::Allowed::Receive(project) => there::receive(&project),
	}
}

/// Follows a job on another computer on, whose runner here is gone.
fn take_up(id: &str) -> Result<i32, String> {
	let id = id
		.parse()
		.map_err(|_| "give the number of a job".to_owned())?;
	runner::afar::take_up(&home()?, id).map_err(|why| why.to_string())
}

/// Hands over a job that runs already.
fn hand(id: &str, rest: &[&str]) -> Result<i32, String> {
	let (mut then, mut if_failed) = (None, None);
	for pair in rest.chunks(2) {
		match *pair {
			["--then", file] => then = Some(Path::new(file)),
			["--if-failed", file] => if_failed = Some(Path::new(file)),
			_ => return Err("give --then <file> or --if-failed <file>".into()),
		}
	}
	let here = env::current_dir()
		.map_err(|error| format!("this folder cannot be read: {error}"))?;
	let (id, mut store) = job_named(id)?;
	let at = (&*home()?, &*here);
	foreman::handover::hand(&mut store, at, id, (then, if_failed))
		.map_err(|why| why.to_string())
}

/// Stops jobs for the session that this runs in, each by itself: one that is
/// not to be stopped keeps none of the others from it.
fn stop(first: &str, more: &[&str]) -> Result<String, String> {
	if more.is_empty() {
		return stop_one(first);
	}
	let all = std::iter::once(&first).chain(more);
	let (done, not): (Vec<_>, Vec<_>) =
		all.map(|id| stop_one(id)).partition(Result::is_ok);
	let done: Vec<String> = done.into_iter().filter_map(Result::ok).collect();
	let not: Vec<String> = not.into_iter().filter_map(Result::err).collect();
	if not.is_empty() {
		return Ok(done.join("\n"));
	}
	Err([done, not].concat().join("\n"))
}

/// Stops one job for the session that this runs in.
fn stop_one(id: &str) -> Result<String, String> {
	let (id, mut store) = job_named(id)?;
	let session = env::var("CLAUDE_CODE_SESSION_ID").ok();
	let words = |why: foreman::trouble::Trouble| why.to_string();
	let write = store.write().map_err(words)?;
	let now = foreman::text::Moment::now();
	let said = foreman::stop::ask(&write, id, session.as_deref(), now)
		.map_err(words)?;
	write
		.commit()
		.map_err(|why| format!("it could not be recorded: {why}"))?;
	Ok(said)
}

/// Shows the view until the person quits.
fn show() -> Result<String, String> {
	let here = env::current_dir()
		.map_err(|error| format!("this folder cannot be read: {error}"))?;
	view::run(&home()?, &here)
		.map(|()| String::new())
		.map_err(|error| error.to_string())
}

/// A plan of the project's work, in words or in the form asked for: the latest,
/// or that whose number is given.
fn plan(rest: &[&str]) -> Result<String, String> {
	let words = |why: foreman::trouble::Trouble| why.to_string();
	let mut form = "";
	let mut wanted: Option<u32> = None;
	for &word in rest {
		let number = word.get(..2).filter(|it| it.eq_ignore_ascii_case("P-"));
		let number = number.and_then(|_| word.get(2..)?.parse().ok());
		match word {
			"--markdown" | "--export" if form.is_empty() => form = word,
			_ if number.is_some() && wanted.is_none() => wanted = number,
			_ => {
				return Err(format!(
					"give a plan's number, such as P-1, and --markdown or \
					 --export, not {}",
					foreman::text::line(word)
				));
			}
		}
	}
	let none = || Err("there is no such plan in this project".to_owned());
	let here = env::current_dir()
		.map_err(|error| format!("this folder cannot be read: {error}"))?;
	let (home, project) = (home()?, project::of(&here).map_err(words)?);
	let path = foreman::ask::record(&home);
	if !path.exists() {
		return none();
	}
	let store = foreman::store::Store::open(&path).map_err(words)?;
	let read = store.read();
	let open: Vec<foreman::plan::Kept> = foreman::plan::all_open(read)
		.map_err(words)?
		.into_iter()
		.filter(|it| it.project == project)
		.collect();
	let id = wanted.map(foreman::plan::PlanId);
	let Some(id) = id.or_else(|| open.first().map(|it| it.id)) else {
		return none();
	};
	let found = foreman::plan::load(read, &project, id).map_err(words)?;
	let Some(found) = found else {
		return none();
	};
	let owner = open.iter().find(|it| it.id == id);
	let owner: Vec<String> =
		owner.map(|it| it.owner.clone()).into_iter().collect();
	if wanted.is_none() {
		for it in open.iter().filter(|it| it.id != id) {
			let _ = writeln!(
				io::stderr(),
				"foreman: there is also {0} {1}: foreman plan {0}",
				it.id,
				foreman::text::line(&it.name)
			);
		}
	}
	let (look, troubles) = plan_page::look_at(
		read,
		(&home, &project),
		(found, &owner),
		foreman::text::Moment::now(),
		&mut plan_page::Kept::default(),
	)
	.map_err(words)?;
	// A document is not written from half of what it says.
	if form == "--markdown" && !troubles.is_empty() {
		return Err(troubles.join("; "));
	}
	for trouble in troubles {
		let _ = writeln!(io::stderr(), "foreman: {trouble}");
	}
	let whose = match owner.first() {
		Some(owner) => {
			let whose = plan_page::kept_by(read, owner).map_err(words)?;
			format!("is kept by {whose}")
		}
		None => "is closed".to_owned(),
	};
	let _ = writeln!(io::stderr(), "foreman: {id} {whose}");
	Ok(match form {
		"--markdown" => plan_page::markdown(&look),
		"--export" => foreman::plan::export(&look.plan),
		_ => plan_page::rows(
			&look,
			&plan_page::Wanted {
				all: true,
				target: None,
			},
		),
	})
}

/// A piece or a wave by what the person called it.
fn subject(text: &str) -> Subject {
	foreman::piece::PieceId::read(text).map_or_else(
		|| Subject::Wave(foreman::text::line(text)),
		Subject::Piece,
	)
}

/// The notes of the project's work: all that count, the points for one pull
/// request, or as a text to keep; or takes such a text in.
fn notes(rest: &[&str]) -> Result<String, String> {
	let words = |why: foreman::trouble::Trouble| why.to_string();
	let here = env::current_dir()
		.map_err(|error| format!("this folder cannot be read: {error}"))?;
	let project = project::of(&here).map_err(words)?;
	let path = foreman::ask::record(&home()?);
	if let ["--import", file] = *rest {
		let text = std::fs::read_to_string(file).map_err(|error| {
			format!("{} cannot be read: {error}", foreman::text::line(file))
		})?;
		let mut store = foreman::store::Store::open(&path).map_err(words)?;
		let write = store.write().map_err(words)?;
		let took =
			foreman::notes::import(&write, &project, &text).map_err(words)?;
		write.commit().map_err(|error| error.to_string())?;
		let ended = match took.ended {
			0 => String::new(),
			count => format!(", of which {count} not owed any more"),
		};
		return Ok(format!(
			"taken in: {}; {} were there already{ended}",
			foreman::text::counted(took.new, "note"),
			took.there
		));
	}
	if !path.exists() {
		return Err("no notes are kept in this project".into());
	}
	let store = foreman::store::Store::open(&path).map_err(words)?;
	let read = store.read();
	match *rest {
		[] => {
			let now = foreman::text::Moment::now();
			foreman::notes::page(read, &project, now)
		}
		["--export"] => foreman::notes::export(read, &project),
		[of] if !of.starts_with('-') => {
			let of = subject(of);
			// Beside it: the text goes to a pull request as it is.
			let its = agent_notes::on(read, &project, &of).map_err(words)?;
			if !its.is_empty() {
				let _ = writeln!(
					io::stderr(),
					"foreman: its agents left {} too: foreman notes {} --agents",
					foreman::text::counted(its.len(), "note"),
					rest[0]
				);
			}
			foreman::notes::pr_text(read, &project, &of)
		}
		[of, "--agents"] | ["--agents", of] if !of.starts_with('-') => {
			let now = foreman::text::Moment::now();
			agent_notes::page(read, &project, &subject(of), now)
		}
		_ => {
			return Err("give a piece or a wave, with --agents or without, --export, or --import with a \
			            file"
				.into());
		}
	}
	.map_err(words)
}

/// Keeps a note of an agent on the piece it works on, for whoever goes on with
/// that.
fn note(rest: &[&str]) -> Result<String, String> {
	let words = |why: foreman::trouble::Trouble| why.to_string();
	let (mut piece, mut wave, mut file) = (None, None, None);
	let mut said: Vec<&str> = Vec::new();
	let mut rest = rest.iter();
	while let Some(&word) = rest.next() {
		let place = match word {
			"--piece" => &mut piece,
			"--wave" => &mut wave,
			"--file" => &mut file,
			"--" => {
				said.extend(rest.by_ref());
				break;
			}
			_ if word.starts_with("--") && said.is_empty() => {
				return Err(format!(
					"there is no option {}; words that begin so go after --",
					foreman::text::line(word)
				));
			}
			_ => {
				said.push(word);
				continue;
			}
		};
		let value = rest.next();
		*place = Some(*value.ok_or_else(|| format!("{word} needs a value"))?);
	}
	let here = env::current_dir()
		.map_err(|error| format!("this folder cannot be read: {error}"))?;
	let text = match (file, said.is_empty()) {
		(Some(_), false) => {
			return Err("give the text or --file, not both".into());
		}
		(Some(file), true) => std::fs::read_to_string(here.join(file))
			.map_err(|error| {
				format!("{} cannot be read: {error}", foreman::text::line(file))
			})?,
		(None, false) => said.join(" "),
		(None, true) if io::stdin().is_terminal() => String::new(),
		(None, true) => {
			let mut text = String::new();
			io::stdin()
				.lock()
				.read_to_string(&mut text)
				.map_err(|error| format!("nothing could be read: {error}"))?;
			text
		}
	};
	let text = agent_notes::checked(
		&text,
		"the note",
		"write what is done, what is left and what you found, so that another \
		 agent can go on from it",
	)
	.map_err(words)?;
	let home = home()?;
	let path = ask::record(&home);
	if !path.exists() {
		return Err("nothing is recorded yet".into());
	}
	let mut store = foreman::store::Store::open(&path).map_err(words)?;
	let (project, on) =
		runner::subject_here(&home, &store, &here, (piece, wave))
			.map_err(words)?;
	let by = Writer::at_work(store.read(), &project, &on).map_err(words)?;
	let write = store.write().map_err(words)?;
	let now = foreman::text::Moment::now();
	let it = (NoteKind::Status, &*text);
	agent_notes::keep(&write, &project, (&on, &by), it, now).map_err(words)?;
	write
		.commit()
		.map_err(|why| format!("it could not be recorded: {why}"))?;
	Ok(format!(
		"kept for {on}: whoever goes on with it is given it"
	))
}

/// The settings that are in force here, with what in them was not understood.
fn settings() -> Result<String, String> {
	let here = env::current_dir()
		.map_err(|error| format!("this folder cannot be read: {error}"))?;
	let project = project::of(&here).map_err(|why| why.to_string())?;
	Ok(Settings::of(&home()?, Path::new(&project)).to_toml())
}

/// What stays behind, a line each.
fn staying(left: &[Left]) -> String {
	let lines = left.iter().map(|it| format!("  {}: {}", it.name, it.why));
	let lines: Vec<String> = lines.collect();
	if lines.is_empty() {
		String::new()
	} else {
		format!("\nLeft out:\n{}", lines.join("\n"))
	}
}

/// Writes the person's settings for another computer.
fn export_settings(file: &str, has_words: bool) -> Result<String, String> {
	let (text, count, left) = sharing::export(&home()?, has_words);
	if count == 0 {
		return Err(format!(
			"nothing that you set can go along{}",
			staying(&left)
		));
	}
	// What is there may be somebody's only copy.
	let mut into = std::fs::File::create_new(file)
		.map_err(|why| format!("{file}: {why}"))?;
	into.write_all(text.as_bytes())
		.map_err(|why| format!("{file}: {why}"))?;
	Ok(format!(
		"{} written into {file}{}",
		foreman::text::counted(count, "setting"),
		staying(&left)
	))
}

/// Takes in settings from another computer, once the person said yes.
fn import_settings(file: &str) -> Result<String, String> {
	let home = home()?;
	let text = std::fs::read_to_string(file)
		.map_err(|why| format!("{file}: {why}"))?;
	let (changes, left) = sharing::import(&home, &text)
		.map_err(|why| format!("{file} is not understood: {why}"))?;
	let left = staying(&left);
	if changes.is_empty() {
		return Ok(format!("Nothing to change.{left}"));
	}
	let mut shown = Vec::new();
	for change in &changes {
		shown.push(listing::named(&change.file, &home, &home));
		let lines = listing::lines_of(change);
		shown.extend(lines.iter().map(|it| format!("  {it}")));
	}
	let shown = shown.join("\n");
	if !io::stdin().is_terminal() {
		return Ok(format!(
			"{shown}{left}\nNothing is written: only you say yes to that, in a \
			 terminal."
		));
	}
	println!("{shown}{left}\n\nWrite this? y writes it, all else leaves it.");
	let mut said = String::new();
	io::stdin()
		.read_line(&mut said)
		.map_err(|why| format!("nothing could be read: {why}"))?;
	if said.trim() == "y" {
		listing::make(&changes, &home, &home)
	} else {
		Ok("Left as it is.".into())
	}
}

/// Has the person say yes to something in the terminal. Nobody else can: an
/// agent has none.
fn says_yes(question: &str) -> Result<bool, String> {
	if !(io::stdin().is_terminal() && io::stdout().is_terminal()) {
		return Err(format!(
			"{question}\n\nNothing is done: only the person says yes to that, in \
			 a terminal of their own"
		));
	}
	println!("{question}\n\nDo it? y does it, all else leaves it.");
	let mut said = String::new();
	io::stdin()
		.read_line(&mut said)
		.map_err(|why| format!("nothing could be read: {why}"))?;
	Ok(said.trim() == "y")
}

/// The person's other computers: which there are, one more, one less, or
/// what foreman holds there.
fn computer(rest: &[&str]) -> Result<String, String> {
	let words = |why: foreman::trouble::Trouble| why.to_string();
	let home = home()?;
	match *rest {
		[] => Ok(moving_in::list(&home)),
		["add", name, address, ref rest @ ..] => {
			let (mut folder, mut program) = (None, None);
			for pair in rest.chunks(2) {
				match *pair {
					["--folder", it] => folder = Some(it),
					["--program", it] => program = Some(it),
					_ => return Err("give --folder <path>, if anything".into()),
				}
			}
			let all = (folder, program);
			let it =
				moving_in::look(&home, name, address, all).map_err(words)?;
			if !says_yes(&it.question())? {
				return Ok("Left as it is.".into());
			}
			let hello = it.go(&home).map_err(words)?;
			Ok(format!(
				"{name} answers: {} of memory, {}. Agents use it with foreman \
				 run --on {name}",
				foreman::cleanup::size(hello.room.memory),
				foreman::text::counted(
					usize::try_from(hello.room.cores).unwrap_or(0),
					"core"
				)
			))
		}
		["remove", name] => {
			let it = moving_in::Leaving::look(&home, name).map_err(words)?;
			if !says_yes(&it.question())? {
				return Ok("Left as it is.".into());
			}
			let left = it.go(&home).map_err(words)?;
			let left = left.map_or_else(String::new, |it| format!(". {it}"));
			Ok(format!("{name} is not used any more{left}"))
		}
		["clean", name, ref folders @ ..] => {
			let mut it =
				moving_in::Folders::look(&home, name).map_err(words)?;
			if folders.is_empty() {
				return Ok(it.page());
			}
			if !says_yes(&it.question(folders).map_err(words)?)? {
				return Ok("Left as it is.".into());
			}
			it.go(folders).map_err(words)?;
			Ok("Deleted.".into())
		}
		_ => Err("give foreman computer, foreman computer add <name> <ssh \
		          name>, foreman computer clean <name>, or foreman computer \
		          remove <name>"
			.into()),
	}
}

/// What work cost, by month, by project and by day.
fn cost() -> Result<String, String> {
	let words = |why: foreman::trouble::Trouble| why.to_string();
	let home = home()?;
	let path = ask::record(&home);
	if !path.exists() {
		return Err("nothing is recorded yet".into());
	}
	let store = foreman::store::Store::open(&path).map_err(words)?;
	let settings = Settings::of(&home, Path::new(""));
	let now = foreman::text::Moment::now();
	if foreman::costs::is_billed(store.read(), now).map_err(words)? {
		foreman::spent::read_on(&home, None).map_err(words)?;
	}
	foreman::costs::page(store.read(), &home, &settings, now).map_err(words)
}

/// The record, where there is one, with the project of this folder.
fn record_here() -> Result<(PathBuf, foreman::store::Store, String), String> {
	let here = env::current_dir()
		.map_err(|error| format!("this folder cannot be read: {error}"))?;
	let project = project::of(&here).map_err(|why| why.to_string())?;
	let home = home()?;
	let store = foreman::store::Store::open(&ask::record(&home))
		.map_err(|why| why.to_string())?;
	Ok((home, store, project))
}

/// What could be deleted of finished work. It deletes nothing.
fn clean() -> Result<String, String> {
	let (home, store, project) = record_here()?;
	let now = foreman::text::Moment::now();
	foreman::cleanup::page(store.read(), &home, &project, now)
		.map_err(|why| why.to_string())
}

/// Writes the project into one file.
fn export(rest: &[&str]) -> Result<String, String> {
	let has_logs = rest.contains(&"--logs");
	let files: Vec<&&str> = rest.iter().filter(|it| **it != "--logs").collect();
	let (home, mut store, project) = record_here()?;
	let now = foreman::text::Moment::now();
	let file = match *files {
		[] => foreman::export::usual_file(&home, &project, now),
		[file] if !file.starts_with("--") => PathBuf::from(file),
		_ => return Err("give one file, and --logs if you want them".into()),
	};
	let to = (&*file, has_logs);
	let done = foreman::export::export(&mut store, &home, &project, to, now)
		.map_err(|why| why.to_string())?;
	Ok(format!(
		"{}: {}, {}, {}.\nIt holds what agents wrote and ran, and so perhaps a \
		 key: keep it out of git, and do not send it to others unread.",
		file.display(),
		foreman::text::counted(done.pieces, "piece"),
		foreman::text::counted(done.logs, "log"),
		foreman::cleanup::size(done.bytes)
	))
}

/// Takes a project in from a file, for this folder.
fn import(file: &str) -> Result<String, String> {
	let (home, mut store, project) = record_here()?;
	let file = Path::new(file);
	let done = foreman::export::import(&mut store, &home, &project, file)
		.map_err(|why| why.to_string())?;
	Ok(format!(
		"{} has {} and {} now",
		foreman::text::line(&project),
		foreman::text::counted(done.pieces, "piece"),
		foreman::text::counted(done.logs, "log")
	))
}

/// Watches workers that were started outside of a chat, or says how they do.
fn worker(rest: &[&str]) -> Result<String, String> {
	let words = |why: foreman::trouble::Trouble| why.to_string();
	let number = |text: &str| {
		text.parse::<i64>()
			.map_err(|_| "give the number of a worker, such as 3".to_owned())
	};
	let (home, mut store, project) = record_here()?;
	let here = env::current_dir()
		.map_err(|error| format!("this folder cannot be read: {error}"))?;
	let now = foreman::text::Moment::now();
	if rest.is_empty() {
		let at = (&*home, &*project);
		let all = worker::look(&mut store, at, now).map_err(words)?;
		let all = worker::with_latest(store.read(), at, all).map_err(words)?;
		return Ok(worker::listed(&all, now));
	}
	let write = store.write().map_err(words)?;
	let at = (&*project, &*here);
	let said = match *rest {
		["add", ref options @ ..] => {
			let session = env::var("CLAUDE_CODE_SESSION_ID").ok();
			let named = named_worker(options)?;
			worker::add(&write, at, session.as_deref(), &named, now)
		}
		["says", id, ref said @ ..]
			if !said.is_empty() && id.parse::<i64>().is_ok() =>
		{
			worker::say(&write, at, Some(number(id)?), &said.join(" "), now)
		}
		["says", ref said @ ..] if !said.is_empty() => {
			worker::say(&write, at, None, &said.join(" "), now)
		}
		["move", id, piece] => {
			worker::put(&write, &project, number(id)?, piece, now)
		}
		["forget", id] => worker::forget(&write, &project, number(id)?, now),
		_ => {
			return Err(
				"give add, says, move or forget, or nothing for a list; see \
			            --help"
					.into(),
			);
		}
	}
	.map_err(words)?;
	write
		.commit()
		.map_err(|why| format!("it could not be recorded: {why}"))?;
	Ok(said)
}

/// Reads which worker is to be watched.
fn named_worker(options: &[&str]) -> Result<worker::Named, String> {
	let mut named = worker::Named::default();
	for pair in options.chunks(2) {
		let [option, value] = *pair else {
			return Err(format!("{} needs a value", pair[0]));
		};
		match option {
			"--pid" => {
				let pid = value.parse().ok().filter(|&pid: &u32| pid > 0);
				named.pid = Some(pid.ok_or("--pid needs a process's number")?);
			}
			"--piece" => named.piece = Some(value.to_owned()),
			"--name" => named.name = Some(value.to_owned()),
			"--session" => named.claude = Some(value.to_owned()),
			"--log" => named.log = Some(value.into()),
			"--done" => named.done = Some(value.into()),
			_ => {
				return Err(format!(
					"there is no option {}; see --help",
					foreman::text::line(option)
				));
			}
		}
	}
	Ok(named)
}

/// The looks of the view that are in force.
fn looks() -> Result<String, String> {
	let (looks, mistakes) = view::looks_in_force(&home()?)
		.map_err(|error| format!("view.toml could not be read: {error}"))?;
	for mistake in mistakes {
		eprintln!("{mistake}");
	}
	Ok(looks.trim_end().to_owned())
}

/// Does what the arguments ask, and gives what is to be printed.
fn run(arguments: &[String]) -> Result<String, String> {
	let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
	match *words {
		["--version" | "-V"] => {
			// Beside the answer, which programs read.
			eprintln!(
				"with ledger-pane {} and adversarial-review {}",
				ledger_pane::VERSION,
				adversarial_review::VERSION
			);
			Ok(format!("foreman {}", env!("CARGO_PKG_VERSION")))
		}
		["--help" | "-h"] => Ok(USAGE.trim_end().to_owned()),
		["view"] => show(),
		["stop", first, ref more @ ..] => stop(first, more),
		["view", "--looks"] => looks(),
		["settings"] => settings(),
		["settings", "--export", file] => export_settings(file, false),
		["settings", "--export", file, "--with-words"]
		| ["settings", "--with-words", "--export", file] => {
			export_settings(file, true)
		}
		["settings", "--import", file] => import_settings(file),
		["cost"] => cost(),
		["computer", ref rest @ ..] => computer(rest),
		["clean"] => clean(),
		["worker", ref rest @ ..] => worker(rest),
		["export", ref rest @ ..] => export(rest),
		["import", file] => import(file),
		["plan", ref rest @ ..] => plan(rest),
		["note", ref rest @ ..] => note(rest),
		["notes", ref rest @ ..] => notes(rest),
		_ => Err("this was not understood; see --help".into()),
	}
}

/// Runs the program.
fn main() -> ExitCode {
	let given: Vec<OsString> = env::args_os().skip(1).collect();
	#[cfg(unix)]
	if let Some(first) = given.first()
		&& (first == "begin" || first == "begin-low")
	{
		let code = runner::begin(&given[1..], first == "begin-low");
		return u8::try_from(code).map_or(ExitCode::FAILURE, ExitCode::from);
	}
	let mut arguments = Vec::new();
	for one in given {
		// Another command would run than was asked for.
		let Ok(one) = one.into_string() else {
			let _ = writeln!(io::stderr(), "foreman: an argument is no text");
			return ExitCode::from(2);
		};
		arguments.push(one);
	}
	foreman::fault::watch();
	let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
	let ran = match *words {
		["run", ref rest @ ..] => Some(run_job(rest)),
		["wait", id] => Some(wait(id)),
		["hand", id, ref rest @ ..] => Some(hand(id, rest)),
		["take-up", id] => Some(take_up(id)),
		["there", "run", ref rest @ ..] => Some(
			there::settle()
				.map_err(|why| why.to_string())
				.and_then(|_| run_job(rest)),
		),
		["there", "only"] => Some(only().map_err(|why| why.to_string())),
		["there"] => {
			Some(there::serve().map(|()| 0).map_err(|why| why.to_string()))
		}
		["there", "receive", project] => {
			Some(there::receive(project).map_err(|why| why.to_string()))
		}
		_ => None,
	};
	if let Some(ran) = ran {
		let code = ran.unwrap_or_else(|why| {
			let _ = writeln!(io::stderr(), "foreman: {why}");
			2
		});
		return u8::try_from(code).map_or(ExitCode::FAILURE, ExitCode::from);
	}
	if *words == ["guard"] {
		runner::stand_guard(io::stdin(), io::stdout());
		return ExitCode::SUCCESS;
	}
	let ran = match *words {
		["plugin", what] => plugin(what),
		_ => run(&arguments).map_err(|why| (FAILED, why)),
	};
	match ran {
		Ok(answer) => {
			// Whoever reads it may be gone.
			if !answer.is_empty() {
				let _ = writeln!(io::stdout(), "{answer}");
			}
			ExitCode::SUCCESS
		}
		Err((code, why)) => {
			let _ = writeln!(io::stderr(), "foreman: {why}");
			ExitCode::from(code)
		}
	}
}
