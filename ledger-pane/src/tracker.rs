//! Asking a tracker for the text of one of its tickets: `bd` for a bead, and
//! for any other the command the person configured in `trackers.json`.
//!
//! A ticket's ID and link may be anyone's, and the command is the person's, run
//! with their logins. So a command is run as a list of arguments, without a
//! shell of its own; it comes from the person's own file only; and what may be
//! filled into it is what the shared cases in `contract/ledger-pane/trackers`
//! say, which the Claude Code plugin is held to as well.

use std::{
	collections::HashMap,
	fs,
	io::{self, Read},
	path::{Path, PathBuf},
	process::{Command, ExitStatus, Stdio},
	sync::{
		Arc, LazyLock, Mutex, PoisonError,
		atomic::{AtomicBool, Ordering},
	},
	thread,
	time::{Duration, Instant},
};

#[cfg(unix)]
use process_wrap::std::ProcessSession;
use process_wrap::std::{ChildWrapper, CommandWrap};
#[cfg(windows)]
use process_wrap::std::{CreationFlags, JobObject};
use regex::{Captures, Regex};
use serde_json::{Map, Value};
use url::Url;

use crate::{
	input::{is_plain_https, is_tracker_name},
	item::{BEADS, Speaker},
	text::{clip, is_unfit, plain, plain_line, trim},
};

/// The longest a command may take.
const PATIENCE: Duration = Duration::from_secs(15);

/// How long what a command printed is waited for once it has ended. Something
/// it started may go on and hold its output open.
const LAST_WORDS: Duration = Duration::from_millis(500);

/// The most that is read of what a command prints, in bytes.
const READ_MOST: usize = 1 << 20;

/// The most that is kept of a ticket's text, in characters.
const TEXT_MOST: usize = 50_000;

/// The most that is kept of a reason, in characters.
const REASON_MOST: usize = 500;

/// What the person configured of one tracker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commands {
	/// The `https` addresses that a ticket's link must be under to be used.
	pub links: Vec<String>,
	/// The arguments of the command that prints a ticket's text, in which `{id}`
	/// and `{url}` are filled in.
	pub content: Option<Vec<String>>,
}

/// The person's settings: each tracker's commands, or what is wrong with them.
pub type Settings = HashMap<String, Result<Commands, String>>;

/// Placeholders in a command's arguments.
static PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| {
	Regex::new(r"\{(id|url)\}").expect("the pattern is a constant")
});

/// An option of a shell's that a command's text follows: a cluster with a `c`
/// in it, or `fish`'s long forms.
static TAKES_TEXT: LazyLock<Regex> = LazyLock::new(|| {
	Regex::new(r"^(?i-u)-(?:[a-z]*c|-(?:init-)?command(?:=|$))")
		.expect("the pattern is a constant")
});

/// An option of a shell's that takes a value.
static TAKES_VALUE: LazyLock<Regex> = LazyLock::new(|| {
	Regex::new(r"^(?i-u)[-+][a-z]*o[a-z]*$").expect("the pattern is a constant")
});

/// Whether an argument has something to be filled in.
fn is_filled(argument: &str) -> bool {
	PLACEHOLDER.is_match(argument)
}

/// The shells whose command text is told from the arguments after it.
const SHELLS: [&str; 6] = ["sh", "bash", "zsh", "dash", "ksh", "fish"];

/// Programs of Windows' that read all that follows them as code, or may.
const READS_ALL: [&str; 4] = ["cmd", "powershell", "pwsh", "wsl"];

/// Whether an argument names one of these programs, by itself or by its path,
/// which on Windows may have other strokes and an ending.
fn is_one_of(programs: &[&str], argument: &str) -> bool {
	let name = argument.rsplit(['/', '\\']).next().unwrap_or_default();
	let name = name.to_lowercase();
	programs.contains(&name.strip_suffix(".exe").unwrap_or(&name))
}

/// Whether a command would fill something in after a program that would read
/// it as code, whatever comes between.
fn is_filled_after_windows_shell(run: &[String]) -> bool {
	// Windows runs a batch file through `cmd`.
	let is_batch = |one: &str| {
		let one = one.to_lowercase();
		one.ends_with(".cmd") || one.ends_with(".bat")
	};
	run.iter()
		.skip_while(|one| !is_one_of(&READS_ALL, one) && !is_batch(one))
		.any(|one| is_filled(one))
}

/// Whether a command would put an ID or a link inside the text that a shell
/// reads as code: `X;touch${IFS}f` is a fit ID and would run. A shell is
/// looked for among all the arguments, since another program may start it.
/// What comes after the text reaches the shell as arguments, and may be filled.
fn is_code_filled(run: &[String]) -> bool {
	let Some(shell) = run.iter().position(|one| is_one_of(&SHELLS, one)) else {
		return false;
	};
	let is_text_filled = |option: usize| {
		let mut at = option;
		while let Some(one) =
			run.get(at).filter(|one| one.starts_with(['-', '+']))
		{
			if is_filled(one) {
				return true;
			}
			at += if TAKES_VALUE.is_match(one) { 2 } else { 1 };
		}
		run.get(at).is_some_and(|one| is_filled(one))
	};
	(shell + 1..run.len())
		.any(|at| TAKES_TEXT.is_match(&run[at]) && is_text_filled(at))
}

/// A list of text; `None` for anything else.
fn texts(value: &Value) -> Option<Vec<String>> {
	let all = value.as_array()?.iter();
	all.map(|one| one.as_str().map(str::to_owned)).collect()
}

/// A list of arguments that names a program.
fn command(value: &Value) -> Option<Vec<String>> {
	texts(value).filter(|run| run.first().is_some_and(|one| !one.is_empty()))
}

/// Reads one tracker's entry, or says what is wrong with it. The status command
/// is the plugin's to run, but an entry it leaves out is left out here too.
fn commands(entry: &Value) -> Result<Commands, String> {
	let given = |from: &Map<String, Value>, field: &str| {
		from.get(field).filter(|value| !value.is_null()).cloned()
	};
	let entry = entry.as_object().ok_or("must be an object")?;
	let mut runs = Vec::new();
	if let Some(status) = given(entry, "status") {
		let status = status.as_object().ok_or("status must be an object")?;
		let field = |name| given(status, name).unwrap_or_default();
		runs.push(
			command(&field("run"))
				.ok_or("status.run must be a list of text")?,
		);
		if field("state").as_str().is_none_or(str::is_empty)
			|| texts(&field("closed")).is_none()
		{
			return Err("status needs state and closed".to_owned());
		}
		if !field("title").is_null() && !field("title").is_string() {
			return Err("status.title must be text".to_owned());
		}
	}
	let content = given(entry, "content")
		.map(|run| command(&run).ok_or("content must be a list of text"))
		.transpose()?;
	runs.extend(content.clone());
	let links = given(entry, "links")
		.map_or(Some(Vec::new()), |links| texts(&links))
		.filter(|links| links.iter().all(|link| is_plain_https(link)))
		.ok_or("links must be https addresses")?;
	if runs.iter().any(|run| is_filled(&run[0])) {
		return Err("the program cannot be a placeholder".to_owned());
	}
	if runs.iter().any(|run| is_code_filled(run)) {
		return Err("a placeholder cannot be inside a shell's command text; \
		            pass it as an argument"
			.to_owned());
	}
	if runs.iter().any(|run| is_filled_after_windows_shell(run)) {
		return Err("a placeholder cannot come after cmd, powershell, pwsh, \
		            wsl or a .cmd or .bat file, which may read it as code"
			.to_owned());
	}
	if links.is_empty()
		&& runs.iter().flatten().any(|one| one.contains("{url}"))
	{
		return Err("links is needed, since a command uses {url}".to_owned());
	}
	Ok(Commands { links, content })
}

/// Reads the person's settings, a JSON object with an entry for each tracker.
///
/// # Errors
/// When the text is not such an object. What is wrong with one entry is in its
/// place, and costs the others nothing.
pub fn read_settings(text: &str) -> Result<Settings, String> {
	let read: Value = serde_json::from_str(text)
		.map_err(|error| format!("it is not valid JSON: {error}"))?;
	let entries = read
		.as_object()
		.ok_or("it must be an object naming each tracker")?;
	let mut settings = Settings::new();
	for (name, entry) in entries {
		// In lowercase, as a ticket's tracker is recorded.
		let name = trim(name).to_lowercase();
		let is_known = matches!(settings.get(&name), Some(Ok(_)));
		if name != BEADS && is_tracker_name(&name) && !is_known {
			settings.insert(name, commands(entry));
		}
	}
	Ok(settings)
}

/// Whether a link is under an address of the person's: of the same origin, its
/// path the address's or beneath it, by whole segments. Under an address with a
/// query, the path is the same and the query begins with the address's, by
/// whole fields. Both are compared parsed: as text `https://x.test@evil.test/`
/// starts with `https://x.test`.
fn is_under(url: &Url, address: &str) -> bool {
	let Ok(address) = Url::parse(address) else {
		return false;
	};
	let path = url.path().to_lowercase();
	// A server may read `/acme/..%2fother` as `/other`.
	let is_unclear = path.contains("%2f") || path.contains("%5c");
	if url.origin() != address.origin() || (address.path() != "/" && is_unclear)
	{
		return false;
	}
	let query = url.query().unwrap_or_default();
	match address.query().filter(|query| !query.is_empty()) {
		Some(needed) => {
			url.path() == address.path()
				&& query.strip_prefix(needed).is_some_and(|rest| {
					rest.is_empty() || rest.starts_with('&')
				})
		}
		None => {
			let folder = address.path();
			let folder = folder.strip_suffix('/').unwrap_or(folder);
			url.path() == address.path()
				|| url
					.path()
					.strip_prefix(folder)
					.is_some_and(|rest| rest.starts_with('/'))
		}
	}
}

/// Whether an ID may be a command's argument: one word, and no option.
fn is_plain_id(id: &str) -> bool {
	!id.is_empty() && !id.starts_with('-') && !is_unfit(id)
}

/// Fills a ticket's ID and link into a command's arguments, each in one pass, so
/// that a placeholder's text within an ID stays as it is.
///
/// # Errors
/// Why it must not be run. The ID and the link were checked when they were
/// recorded, but the ledger may hold older ones. An ID must besides not pass
/// for an address, which would get past `links`, nor for `@name`, which some
/// programs read as a file.
pub fn fill(
	run: &[String],
	id: &str,
	url: Option<&str>,
	links: &[String],
) -> Result<Vec<String>, String> {
	let uses = |placeholder| run.iter().any(|one| one.contains(placeholder));
	if run.first().is_none_or(|program| is_filled(program)) {
		return Err("the program cannot be a placeholder".to_owned());
	}
	if uses("{id}")
		&& (!is_plain_id(id) || id.contains("://") || id.starts_with('@'))
	{
		return Err("its ID cannot be used in a command".to_owned());
	}
	let mut link = String::new();
	if uses("{url}") {
		let url = url.ok_or("this ticket has no link")?;
		link = Some(url)
			.filter(|url| is_plain_https(url))
			.and_then(|url| Url::parse(url).ok())
			.filter(|url| links.iter().any(|one| is_under(url, one)))
			.ok_or("its link does not start with an address in links")?
			.into();
	}
	let value = |found: &Captures<'_>| {
		if &found[1] == "id" {
			id.to_owned()
		} else {
			link.clone()
		}
	};
	let filled = run.iter().map(|one| PLACEHOLDER.replace_all(one, value));
	Ok(filled.map(String::from).collect())
}

/// A ticket whose text is asked for.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Ticket {
	/// Its project's folder.
	pub(crate) root: String,
	/// Its tracker's name.
	pub(crate) tracker: String,
	/// Its ID there.
	pub(crate) id: String,
	/// Where the tracker shows it.
	pub(crate) url: Option<String>,
}

/// A command ready to be run.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Question {
	/// The program and its arguments.
	pub(crate) run: Vec<String>,
	/// The folder it is run in.
	pub(crate) folder: PathBuf,
}

/// The command that prints a ticket's text, with the person's settings in the
/// file at `settings`; `None` when there is none for its tracker.
///
/// # Errors
/// Why there is one that must not be run.
pub(crate) fn question(
	ticket: &Ticket,
	settings: &Path,
	home: Option<&Path>,
) -> Result<Option<Question>, String> {
	if ticket.tracker == BEADS {
		if !is_plain_id(&ticket.id) {
			return Err("its ID cannot be used in a command".to_owned());
		}
		let run = ["bd", "show", &ticket.id].map(str::to_owned).to_vec();
		let folder = PathBuf::from(&ticket.root);
		return Ok(Some(Question { run, folder }));
	}
	let text = match fs::read_to_string(settings) {
		Ok(text) => text,
		Err(error) if error.kind() == io::ErrorKind::NotFound => {
			return Ok(None);
		}
		Err(error) => {
			return Err(format!("trackers.json could not be read: {error}"));
		}
	};
	let in_file = |why| format!("trackers.json: {why}");
	let mut all = read_settings(&text).map_err(in_file)?;
	let Some(commands) = all.remove(&ticket.tracker) else {
		return Ok(None);
	};
	let commands = commands.map_err(in_file)?;
	let Some(run) = commands.content else {
		return Ok(None);
	};
	let run = fill(&run, &ticket.id, ticket.url.as_deref(), &commands.links)?;
	// Not in the project's folder, where a repository could put something for
	// the command to pick up.
	let folder = home.ok_or("your home folder is not known")?.to_owned();
	Ok(Some(Question { run, folder }))
}

/// The longest title a new bead is given, in characters.
const TITLE_MOST: usize = 200;

/// The command that makes a bead of a question of the person's in a project,
/// and the bead's title: the question on one line, all that was said on it
/// being the description.
pub(crate) fn new_bead(
	root: &str,
	of: &crate::item::Question,
) -> (Question, String) {
	let first = of.said.first().map_or("", |one| &one.words);
	let title = clip(&plain_line(first), TITLE_MOST);
	let said = of.said.iter().map(|one| match one.who {
		Speaker::Person => plain(&one.words),
		Speaker::Agent => format!("The agent: {}", plain(&one.words)),
	});
	let origin = format!("Asked in the session ledger as {}.", of.id);
	let description: Vec<String> = said.chain([origin]).collect();
	let run = [
		"bd".to_owned(),
		"create".to_owned(),
		"--type=task".to_owned(),
		format!("--title={title}"),
		format!("--description={}", description.join("\n\n")),
		"--silent".to_owned(),
	];
	let folder = PathBuf::from(root);
	let run = run.to_vec();
	(Question { run, folder }, title)
}

/// The ID of the bead that such a command says it made.
///
/// # Errors
/// That it says something else.
pub(crate) fn made_id(printed: &Printed) -> Result<String, String> {
	let id = trim(&printed.text);
	if is_plain_id(id) && id.split_whitespace().count() == 1 {
		Ok(id.to_owned())
	} else {
		Err(format!("bd said {}", reason(id)))
	}
}

/// A ticket's text, as plain text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Printed {
	/// The text.
	pub(crate) text: String,
	/// Whether more of it was left out.
	pub(crate) is_cut: bool,
}

/// What a command has printed so far, and whether that was all.
#[derive(Default)]
struct Heard {
	/// The bytes, up to [`READ_MOST`].
	bytes: Vec<u8>,
	/// Whether there were more.
	is_cut: bool,
	/// Whether the output has ended.
	is_all: bool,
}

/// Reads an output to its end on a thread of its own, keeping its beginning. A
/// command whose output is not read would wait for ever.
fn hear(mut from: impl Read + Send + 'static) -> Arc<Mutex<Heard>> {
	let heard = Arc::new(Mutex::new(Heard::default()));
	let shared = Arc::clone(&heard);
	thread::spawn(move || {
		let mut buffer = [0; 8192];
		loop {
			let read = from.read(&mut buffer);
			let mut heard =
				shared.lock().unwrap_or_else(PoisonError::into_inner);
			match read {
				Ok(count @ 1..) => {
					let room = READ_MOST - heard.bytes.len();
					heard.is_cut |= count > room;
					heard.bytes.extend(&buffer[..count.min(room)]);
				}
				Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
				_ => {
					heard.is_all = true;
					break;
				}
			}
		}
	});
	heard
}

/// The text of a reason, on one line that is not too long.
fn reason(text: &str) -> String {
	plain_line(text).chars().take(REASON_MOST).collect()
}

/// The program to start: one given by a path that is not whole is looked for
/// from the folder the command runs in, as Unix does. Windows would look from
/// the view's own, which may be a project's.
fn program_at(program: &str, folder: &Path) -> PathBuf {
	let path = Path::new(program);
	if path.components().count() > 1 || program.starts_with('.') {
		folder.join(path)
	} else {
		path.to_owned()
	}
}

/// Starts a command away from the terminal the view is in. Its output is read,
/// but a program may also ask for a password at the terminal itself, and would
/// draw over the view and take the person's keys.
#[cfg(unix)]
fn start(command: Command) -> io::Result<Box<dyn ChildWrapper>> {
	CommandWrap::from(command).wrap(ProcessSession).spawn()
}

/// Starts a command away from the console the view is in; see the other.
#[cfg(windows)]
fn start(command: Command) -> io::Result<Box<dyn ChildWrapper>> {
	/// `CREATE_NO_WINDOW`: a console of its own, which is not shown.
	const OWN_CONSOLE: u32 = 0x0800_0000;
	// Given to the command itself, the job would overwrite it.
	CommandWrap::from(command)
		.wrap(CreationFlags(OWN_CONSOLE))
		.wrap(JobObject)
		.spawn()
}

/// How the command ended, if it has.
#[cfg(unix)]
fn ended(child: &mut dyn ChildWrapper) -> io::Result<Option<ExitStatus>> {
	child.try_wait()
}

/// How the command ended, if it has. The job is not asked: it ends only with
/// everything the command left running, such as a server.
#[cfg(windows)]
fn ended(child: &mut dyn ChildWrapper) -> io::Result<Option<ExitStatus>> {
	child.inner_mut().try_wait()
}

/// Runs a command and gives what it printed. Once `is_ended` says so the
/// command is ended too, with all it started.
///
/// # Errors
/// Why there is nothing: it could not be started, took longer than `patience`,
/// failed, or printed nothing.
pub(crate) fn answer(
	question: &Question,
	patience: Duration,
	is_ended: &AtomicBool,
) -> Result<Printed, String> {
	let Question { run, folder } = question;
	let program = reason(&run[0]);
	if !folder.is_dir() {
		return Err(format!(
			"{} is not there",
			reason(&folder.to_string_lossy())
		));
	}
	let mut command = Command::new(program_at(&run[0], folder));
	command
		.args(&run[1..])
		.current_dir(folder)
		.env("NO_COLOR", "1")
		.stdin(Stdio::null())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped());
	let mut child = start(command).map_err(|error| match error.kind() {
		io::ErrorKind::NotFound => format!("{program} was not found"),
		_ => format!("{program} could not be started: {error}"),
	})?;
	let begun = Instant::now();
	let printed = child.stdout().take().map(hear).unwrap_or_default();
	let failed = child.stderr().take().map(hear).unwrap_or_default();
	let status = loop {
		match ended(child.as_mut()) {
			Ok(Some(status)) => break status,
			Ok(None)
				if begun.elapsed() < patience
					&& !is_ended.load(Ordering::Relaxed) =>
			{
				thread::sleep(Duration::from_millis(10));
			}
			_ => {
				let _ = child.kill();
				let _ = child.wait();
				let seconds = patience.as_secs();
				return Err(format!(
					"{program} did not answer within {seconds} seconds"
				));
			}
		}
	};
	let ended = Instant::now();
	let text_of = |heard: &Mutex<Heard>| {
		loop {
			let heard = heard.lock().unwrap_or_else(PoisonError::into_inner);
			if heard.is_all || ended.elapsed() >= LAST_WORDS {
				let text = plain(&String::from_utf8_lossy(&heard.bytes));
				return (text, heard.is_cut);
			}
			drop(heard);
			thread::sleep(Duration::from_millis(5));
		}
	};
	if !status.success() {
		let (failed, _) = text_of(&failed);
		let why = reason(trim(&failed).lines().next().unwrap_or_default());
		return Err(if why.is_empty() {
			format!("{program} failed: {status}")
		} else {
			why
		});
	}
	let (text, is_cut) = text_of(&printed);
	let text = text
		.trim_end()
		.trim_start_matches('\n')
		.replace('\t', "    ");
	if text.trim().is_empty() {
		return Err(format!("{program} printed nothing"));
	}
	let kept: String = text.chars().take(TEXT_MOST).collect();
	let is_cut = is_cut || kept.len() < text.len();
	Ok(Printed { text: kept, is_cut })
}

/// Asks a question, for as long as a command may take; see [`answer`].
///
/// # Errors
/// Why there is no answer.
pub(crate) fn ask(
	question: &Question,
	is_ended: &AtomicBool,
) -> Result<Printed, String> {
	answer(question, PATIENCE, is_ended)
}

#[cfg(test)]
mod tests {
	use tempfile::TempDir;

	use super::*;

	/// A ticket of a tracker's.
	fn ticket(tracker: &str, id: &str) -> Ticket {
		Ticket {
			root: "/work/app".to_owned(),
			tracker: tracker.to_owned(),
			id: id.to_owned(),
			url: Some("https://x.test/1".to_owned()),
		}
	}

	/// A bead is asked about where its database is, and any other ticket away
	/// from the project.
	#[test]
	fn each_tracker_is_asked_in_its_own_way() {
		let home = TempDir::new().expect("a folder can be made");
		let settings = home.path().join("trackers.json");
		let ask = |ticket: &Ticket| {
			let asked = question(ticket, &settings, Some(home.path()))?;
			Ok::<_, String>(asked.map(|one| (one.run.join(" "), one.folder)))
		};
		let bead = Some(("bd show ab-1".to_owned(), "/work/app".into()));
		assert_eq!(ask(&ticket(BEADS, "ab-1")), Ok(bead));
		assert!(ask(&ticket(BEADS, "--help")).is_err());
		// No file is no settings.
		assert_eq!(ask(&ticket("github", "1")), Ok(None));
		let source = r#"{"github": {"links": ["https://x.test/"],
			"content": ["tool", "{url}"]}, "jira": {}, "bad": {"content": 1}}"#;
		fs::write(&settings, source).expect("it is written");
		let run = ("tool https://x.test/1".to_owned(), home.path().into());
		assert_eq!(ask(&ticket("github", "1")), Ok(Some(run)));
		assert_eq!(ask(&ticket("jira", "1")), Ok(None));
		assert_eq!(ask(&ticket("other", "1")), Ok(None));
		let why = "trackers.json: content must be a list of text";
		assert_eq!(ask(&ticket("bad", "1")), Err(why.to_owned()));
		fs::write(&settings, "{").expect("it is written");
		assert!(ask(&ticket("github", "1")).is_err());
	}

	/// On Windows a shell has an ending, and a path other strokes.
	#[test]
	fn a_shell_is_known_on_windows_too() {
		for shell in [r"C:\bin\Sh.exe", "bash.EXE", "/bin/zsh"] {
			assert!(is_one_of(&SHELLS, shell), "{shell}");
		}
		assert!(!is_one_of(&SHELLS, "show"));
	}

	/// What a shell's script comes to, given two seconds at most.
	#[cfg(unix)]
	fn printed(script: &str) -> Result<Printed, String> {
		let run = ["sh", "-c", script].map(str::to_owned).to_vec();
		let folder = PathBuf::from("/");
		let question = Question { run, folder };
		answer(&question, Duration::from_secs(2), &AtomicBool::new(false))
	}

	/// The text of a ticket may be anyone's.
	#[cfg(unix)]
	#[test]
	fn a_text_is_plain_and_not_endless() {
		let text = |script| printed(script).map(|one| (one.text, one.is_cut));
		assert_eq!(
			text(r"printf '\n  a\033[31mb\033]0;x\007\r\n\tc\n\n'"),
			Ok(("  ab\n    c".to_owned(), false))
		);
		let long = text("yes | head -c 3000000").expect("it prints");
		assert_eq!((long.0.chars().count(), long.1), (TEXT_MOST, true));
		// Not through a pipe kept open by something left running.
		let begun = Instant::now();
		assert_eq!(text("sleep 5 & echo done"), Ok(("done".to_owned(), false)));
		assert!(begun.elapsed() < Duration::from_secs(2));
	}

	/// The person is told why there is no text.
	#[cfg(unix)]
	#[test]
	fn what_goes_wrong_is_said() {
		let why = |script| printed(script).expect_err("it fails");
		assert_eq!(why("echo 'no login' >&2; echo x; exit 4"), "no login");
		assert!(why("exit 4").starts_with("sh failed"));
		assert_eq!(why("echo"), "sh printed nothing");
		assert_eq!(why("sleep 9"), "sh did not answer within 2 seconds");
		let missing = |program: &str, folder: &str| {
			let run = vec![program.to_owned()];
			let question = Question {
				run,
				folder: folder.into(),
			};
			ask(&question, &AtomicBool::new(false)).expect_err("it fails")
		};
		assert_eq!(missing("no-such-tool", "/"), "no-such-tool was not found");
		assert_eq!(missing("sh", "/no/such"), "/no/such is not there");
	}

	/// A tracker's program may color what it prints unless it is told not to,
	/// and is not to find a program of a project's.
	#[cfg(unix)]
	#[test]
	fn a_command_is_told_to_be_plain_and_runs_from_its_folder() {
		let text = printed("echo $NO_COLOR; pwd").expect("it prints").text;
		assert_eq!(text, "1\n/");
		let at = |program| program_at(program, Path::new("/home"));
		assert_eq!(at("gh"), Path::new("gh"));
		assert_eq!(at("bin/gh"), Path::new("/home/bin/gh"));
		assert_eq!(at("./gh"), Path::new("/home/./gh"));
		assert_eq!(at("/bin/gh"), Path::new("/bin/gh"));
	}

	/// A command often starts others, as a pipe does, and none may go on when
	/// it took too long or the view has ended.
	#[cfg(unix)]
	#[test]
	fn a_command_is_ended_with_all_it_started() {
		let home = TempDir::new().expect("a folder can be made");
		let ends = |patience: Duration| {
			let script = "sleep 41 & echo $! > started; sleep 42 | cat";
			let run = ["sh", "-c", script].map(str::to_owned).to_vec();
			let question = Question {
				run,
				folder: home.path().into(),
			};
			let begun = Instant::now();
			let is_ended = Arc::new(AtomicBool::new(false));
			let told = Arc::clone(&is_ended);
			let ending = thread::spawn(move || {
				thread::sleep(Duration::from_millis(600));
				told.store(patience == PATIENCE, Ordering::Relaxed);
			});
			assert!(answer(&question, patience, &is_ended).is_err());
			ending.join().expect("it ends");
			assert!(begun.elapsed() < Duration::from_secs(3));
			let started = fs::read_to_string(home.path().join("started"));
			let started = started.expect("it began");
			let is_there = || {
				let find = ["-0", started.trim()];
				let found = Command::new("kill").args(find).output();
				found.expect("it runs").status.success()
			};
			// One that was ended is listed until the system takes note of it,
			// which takes a moment on a busy computer.
			let until = Instant::now() + Duration::from_secs(5);
			while is_there() && Instant::now() < until {
				thread::sleep(Duration::from_millis(20));
			}
			!is_there()
		};
		assert!(ends(Duration::from_secs(1)));
		assert!(ends(PATIENCE));
	}
}
