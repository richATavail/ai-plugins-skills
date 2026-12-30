//! Putting foreman on another computer of the person's, and taking it away: one
//! folder there, and one entry in the person's own settings here. Only the
//! person does either, in a terminal; what is there is only brought up to date
//! by itself.

use std::{
	collections::BTreeMap,
	env, fs,
	io::Write,
	path::{Path, PathBuf},
	process::{Command, Output, Stdio},
	time::Duration,
};

use tool_screen::settings::{Origin, change};

use crate::{
	computer::{Computer, Line, Lost},
	git, install,
	settings::Settings,
	store::Store,
	text::line,
	there::{self, Ask, Held, Hello},
	trouble::{Result, Trouble, refused},
	worktrees::on_disk,
};

/// How long it may take to count or delete the folders there.
const COUNTED_WITHIN: Duration = Duration::from_secs(30 * 60);

/// Where foreman goes, from the person's folder there on.
const FOLDER: &str = ".claude/foreman/there";

/// The systems that there is a program for, by what the folders of the plugin
/// call them.
const SYSTEMS: [&str; 6] = [
	"windows-x86_64",
	"windows-arm64",
	"macos-arm64",
	"macos-x86_64",
	"linux-x86_64",
	"linux-arm64",
];

/// A computer that is about to get foreman.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moving {
	/// How it will be known.
	pub computer: Computer,
	/// The folder there, from the person's own on.
	folder: String,
	/// Its system.
	system: &'static str,
	/// The program for it, here.
	program: PathBuf,
}

/// What a command printed, or why it did not do what it was asked.
fn printed(what: &str, ran: std::io::Result<Output>) -> Result<String> {
	let ran = ran.map_err(|error| {
		Trouble::File(format!("{what} could not be run"), error)
	})?;
	if ran.status.success() {
		return Ok(String::from_utf8_lossy(&ran.stdout).into_owned());
	}
	let why = String::from_utf8_lossy(&ran.stderr);
	let why: Vec<&str> =
		why.lines().filter(|it| !it.starts_with("**")).collect();
	refused(format!("{what}: {}", line(&why.join("; "))))
}

/// Has SFTP do these, one after another. One that begins with `-` may fail.
fn sftp(address: &str, steps: &[String]) -> Result<String> {
	let words = Computer::words("sftp");
	let mut command = Command::new(&words[0]);
	command
		.args(&words[1..])
		.args(["-q", "-b", "-", "--", address])
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped());
	let mut child = command.spawn().map_err(|error| {
		Trouble::File("sftp could not be started".into(), error)
	})?;
	if let Some(mut stdin) = child.stdin.take() {
		let _ = writeln!(stdin, "{}", steps.join("\n"));
	}
	printed("sftp", child.wait_with_output())
}

/// What a line of its shell prints there.
fn shell(address: &str, what: &str) -> Result<String> {
	let words = Computer::words("ssh");
	let ran = Command::new(&words[0])
		.args(&words[1..])
		.args(["-T", "--", address, what])
		.stdin(Stdio::null())
		.output();
	printed("ssh", ran)
}

/// Which of the systems a computer has.
fn system_of(address: &str) -> Result<&'static str> {
	// SFTP names a folder of Windows with its drive, whatever its shell is.
	let at = sftp(address, &["pwd".to_owned()])?;
	let said = if at.contains(":/") {
		let asked = "cmd /c echo %PROCESSOR_ARCHITECTURE%";
		format!("windows {}", shell(address, asked)?)
	} else {
		// By a shell that is the same everywhere: the person's own may have a
		// `uname` that is another, as nushell has.
		shell(address, "sh -c 'uname -sm'")?
	};
	let said = said.to_lowercase();
	let name = match &said {
		it if it.starts_with("windows") => "windows",
		it if it.contains("darwin") => "macos",
		it if it.contains("linux") => "linux",
		_ => {
			return refused(format!(
				"its system is not known: {}",
				line(&said)
			));
		}
	};
	let is_arm = said.contains("arm64") || said.contains("aarch64");
	let is_intel = said.contains("amd64") || said.contains("x86_64");
	let processor = match (is_arm, is_intel) {
		(true, _) => "arm64",
		(_, true) => "x86_64",
		_ => {
			return refused(format!(
				"there is no foreman for its processor: {}",
				line(&said)
			));
		}
	};
	let name = format!("{name}-{processor}");
	let found = SYSTEMS.into_iter().find(|it| *it == name);
	found.ok_or_else(|| {
		Trouble::Refused(format!("there is no foreman for {name}"))
	})
}

/// The program for a system, of this very version: beside this one, where the
/// plugin brought both, or in the plugin's folder.
fn program_for(home: &Path, system: &str) -> Option<PathBuf> {
	let name = if system.starts_with("windows") {
		"foreman.exe"
	} else {
		"foreman"
	};
	let mut all = Vec::new();
	if let Ok(own) = env::current_exe()
		&& let Some(beside) = own.parent().and_then(Path::parent)
		&& beside.file_name().is_some_and(|it| it == "programs")
	{
		all.push(beside.to_owned());
	}
	let markets = fs::read_dir(home.join(".claude/plugins/cache"));
	for market in markets.into_iter().flatten().flatten() {
		let version = env!("CARGO_PKG_VERSION");
		all.push(market.path().join("foreman").join(version).join("programs"));
	}
	let mut files = all.iter().map(|it| it.join(system).join(name));
	files.find(|it| it.is_file())
}

/// The system of a program by what it says of itself, as [`SYSTEMS`] has it.
fn system_named(said: &str) -> Option<&'static str> {
	let said = said.replace("aarch64", "arm64");
	SYSTEMS.into_iter().find(|it| *it == said)
}

/// Looks at a computer that is to get foreman: whether it can be reached, and
/// which program it needs. Nothing is changed.
///
/// # Errors
/// Why it cannot.
pub fn look(
	home: &Path,
	name: &str,
	address: &str,
	(folder, program): (Option<&str>, Option<&str>),
) -> Result<Moving> {
	let is_name = !name.is_empty()
		&& !name.starts_with('-')
		&& name
			.chars()
			.all(|it| it.is_ascii_alphanumeric() || "-_".contains(it));
	if !is_name {
		return refused(
			"give it a name of letters and digits, such as windows",
		);
	}
	if !Computer::is_address(address) {
		return refused("give the name that ssh knows it by, such as winbox");
	}
	let settings = Settings::of(home, home);
	if settings.computers.iter().any(|it| it.name == name) {
		return refused(format!(
			"there is a computer {name} already; foreman computer remove {name} \
			 takes it away"
		));
	}
	let folder = folder.unwrap_or(FOLDER).trim_matches('/');
	let is_folder = Computer::is_program(folder)
		&& !folder.contains(['\\', ':'])
		&& folder.split('/').all(|it| !["", ".", ".."].contains(&it));
	if !is_folder {
		return refused(
			"give a folder from your own there on, without spaces, such as \
			 .claude/foreman/there",
		);
	}
	let system = system_of(address).map_err(|why| {
		Trouble::Refused(format!(
			"{address} cannot be used yet. `ssh {address}` has to work without \
			 asking anything, and once by hand, so that it is known: {why}"
		))
	})?;
	let program = match program {
		Some(file) => PathBuf::from(file),
		None => program_for(home, system).ok_or_else(|| {
			Trouble::Refused(format!(
				"the program for {system} is not here: it comes with the \
				 plugin, foreman {}",
				env!("CARGO_PKG_VERSION")
			))
		})?,
	};
	let is_windows = system.starts_with("windows");
	let there = if is_windows {
		format!("{}\\foreman.exe", folder.replace('/', "\\"))
	} else {
		format!("{folder}/foreman")
	};
	if folder != FOLDER {
		// foreman's usual place holds nothing else. Here it may be another tool
		// of this name, which is not to be replaced.
		let listed = sftp(address, &[format!("-ls -1a {folder}")])?;
		let own = ["foreman", "foreman.exe"];
		let lies_there = |it: &String| {
			// Many disks take Foreman for foreman.
			let it = it.to_lowercase();
			own.iter().any(|own| {
				it.strip_prefix(own)
					.is_some_and(|it| ["", ".old", ".new"].contains(&it))
			})
		};
		if let Some(it) =
			names_in(&listed, folder).iter().find(|it| lies_there(it))
		{
			return refused(format!(
				"{folder} on {address} holds {it} already: give another folder. \
				 If it is left of an earlier foreman, delete it there first"
			));
		}
	}
	Ok(Moving {
		computer: Computer {
			name: name.to_owned(),
			ssh: address.to_owned(),
			program: there,
			..Computer::default()
		},
		folder: folder.to_owned(),
		system,
		program,
	})
}

impl Moving {
	/// What the person says yes to.
	#[must_use]
	pub fn question(&self) -> String {
		let size = fs::metadata(&self.program).map_or(0, |it| it.len());
		format!(
			"This puts foreman {} ({}) on {}, which runs {}:\n\
			 \x20 {} in your own folder there. Its record, its logs and copies \
			 of the code of your projects go there too, and nothing else.\n\
			 It adds the computer to ~/.claude/foreman.toml, as {}.\n\
			 From then on every agent that may run commands here can have \
			 foreman run them there, as you. With SSH set up it could already.",
			env!("CARGO_PKG_VERSION"),
			crate::cleanup::size(size),
			self.computer.ssh,
			self.system,
			self.folder,
			self.computer.name
		)
	}

	/// Puts it there, sees that it answers, and names it in the settings.
	///
	/// # Errors
	/// Why it could not be done, and what is left of it.
	pub fn go(&self, home: &Path) -> Result<Hello> {
		let mut steps = Vec::new();
		let mut path = String::new();
		for part in self.folder.split('/') {
			path = if path.is_empty() {
				part.to_owned()
			} else {
				format!("{path}/{part}")
			};
			// It may be there.
			steps.push(format!("-mkdir {path}"));
		}
		sftp(&self.computer.ssh, &steps)?;
		put(&self.computer, &self.program)?;
		let hello = answers(&self.computer)?;
		let sum = there::sum_of(&self.program).map_err(|error| {
			Trouble::File(self.program.display().to_string(), error)
		})?;
		if hello.sum != sum {
			return refused("the program there is not the one that was sent");
		}
		let file = home.join(".claude/foreman.toml");
		let before = match change::read(&file) {
			Ok(text) => Some(text),
			Err(why) if why.kind() == std::io::ErrorKind::NotFound => None,
			Err(why) => {
				return Err(Trouble::File(file.display().to_string(), why));
			}
		};
		let mut after = before.clone().unwrap_or_default();
		for (key, value) in [
			("ssh", &self.computer.ssh),
			("program", &self.computer.program),
		] {
			let path = ["computers", &self.computer.name, key];
			let path = path.map(str::to_owned);
			let value = toml::Value::from(value.as_str());
			after = change::changed(&after, &path, Some(&value))
				.map_err(Trouble::Refused)?;
		}
		change::write(&file, Origin::Own, before.as_deref(), &after)
			.map_err(Trouble::Refused)?;
		Ok(hello)
	}
}

/// Puts the program there in place of the one that is. One that runs goes on as
/// it is, under another name.
fn put(computer: &Computer, program: &Path) -> Result<()> {
	let file = computer.program.replace('\\', "/");
	let from = program.to_string_lossy().replace('"', "");
	let mut steps = vec![
		format!("-rm {file}.old"),
		format!("-rm {file}.new"),
		format!("put \"{from}\" {file}.new"),
	];
	if !file.ends_with(".exe") {
		steps.push(format!("chmod 700 {file}.new"));
	}
	steps.extend([
		format!("-rename {file} {file}.old"),
		format!("rename {file}.new {file}"),
	]);
	sftp(&computer.ssh, &steps).map(|_| ())
}

/// What the program there says of itself.
fn answers(computer: &Computer) -> Result<Hello> {
	let mut line = Line::open(computer)?;
	line.hello(|| true).map_err(|why: Lost| {
		Trouble::Refused(format!(
			"foreman does not answer on {}: {}",
			computer.name,
			why.words()
		))
	})
}

/// Whether the program there has to be replaced before a job is run by it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Wants {
	/// It will do.
	Nothing,
	/// This one is to go there.
	This(PathBuf),
	/// It cannot be used, and why.
	Refusal(String),
}

/// What a program there wants, by what it says of itself.
fn wants(home: &Path, hello: &Hello) -> Wants {
	let own = env!("CARGO_PKG_VERSION");
	let its = line(&hello.version);
	let is_newer = install::is_newer(&hello.version, own);
	let file = system_named(&hello.system)
		.and_then(|system| program_for(home, system));
	if is_newer && hello.form == there::FORM {
		return Wants::Nothing;
	}
	if is_newer {
		return Wants::Refusal(format!(
			"foreman {its} is there, which foreman {own} does not understand: \
			 update the plugin here"
		));
	}
	let Some(file) = file else {
		return if hello.form == there::FORM {
			Wants::Nothing
		} else {
			Wants::Refusal(format!(
				"foreman {its} is there, which is too old, and the program for \
				 it is not here"
			))
		};
	};
	match there::sum_of(&file) {
		Ok(sum) if sum != hello.sum => Wants::This(file),
		_ => Wants::Nothing,
	}
}

/// Brings the program there up to date where it is another than that of this
/// version. Says whether it did: the connection leads to the old one then.
///
/// # Errors
/// That the one there cannot be used.
pub fn keep_up(
	home: &Path,
	computer: &Computer,
	hello: &Hello,
) -> Result<bool> {
	match wants(home, hello) {
		Wants::Nothing => Ok(false),
		Wants::Refusal(why) => refused(format!("{}: {why}", computer.name)),
		Wants::This(file) => {
			put(computer, &file)?;
			Ok(true)
		}
	}
}

/// The computers that the person named, each with whether it answers.
#[must_use]
pub fn list(home: &Path) -> String {
	let all = Settings::of(home, home).computers;
	if all.is_empty() {
		return "No other computer is set up. foreman computer add <name> <ssh \
		        name> does it."
			.into();
	}
	let one = |it: &Computer| {
		let how = if it.is_whole() {
			match answers(it) {
				Ok(hello) => {
					let disk = hello.room.disk.map(|it| {
						format!(", {} free on its disk", on_disk(it))
					});
					format!(
						"foreman {} answers, {} of {} memory free{}",
						line(&hello.version),
						crate::cleanup::size(hello.room.free),
						crate::cleanup::size(hello.room.memory),
						disk.unwrap_or_default()
					)
				}
				Err(why) => why.to_string(),
			}
		} else {
			"is not set up whole".to_owned()
		};
		format!("{} ({}): {how}", it.name, it.ssh)
	};
	all.iter().map(one).collect::<Vec<_>>().join("\n")
}

/// The folders with code that foreman has on another computer.
#[derive(Debug)]
pub struct Folders {
	/// Which.
	computer: Computer,
	/// The connection to it.
	open: Line,
	/// They, with the sizes.
	held: Vec<Held>,
	/// The folder here that each is a copy of, as far as it is known.
	known: BTreeMap<String, String>,
}

impl Folders {
	/// Has them counted on one of the person's.
	///
	/// # Errors
	/// That there is none of this name, or that it does not answer.
	pub fn look(home: &Path, name: &str) -> Result<Self> {
		let mut all = Settings::of(home, home).computers.into_iter();
		let Some(computer) =
			all.find(|it| it.name == name).filter(Computer::is_whole)
		else {
			return refused(format!("there is no computer {}", line(name)));
		};
		let refusal = |why: Lost| {
			Trouble::Refused(format!("{}: {}", computer.name, why.words()))
		};
		let mut open = Line::open(&computer)?;
		let hello = open.hello(|| true).map_err(refusal)?;
		let hello = if keep_up(home, &computer, &hello)? {
			open = Line::open(&computer)?;
			open.hello(|| true).map_err(refusal)?
		} else {
			hello
		};
		if !hello.has_wraps {
			return refused(format!(
				"foreman {} is on {name}, which cannot list its folders: foreman \
				 computer remove {name} takes all of them away, and add puts this \
				 one there",
				line(&hello.version)
			));
		}
		let held = open.ask(&Ask::Folders, COUNTED_WITHIN, || true);
		let held = held.map_err(refusal)?;
		let known = known_here(home, name)?;
		Ok(Self {
			computer,
			open,
			held,
			known,
		})
	}

	/// Of which folder here one is, in words.
	fn of(&self, name: &str) -> String {
		match self.known.get(name) {
			Some(folder) if Path::new(folder).is_dir() => folder.clone(),
			Some(folder) => format!("{folder}, which is gone here"),
			None => "of no folder that foreman knows here".to_owned(),
		}
	}

	/// A line for each of some.
	fn lines<'a>(&self, some: impl Iterator<Item = &'a Held>) -> String {
		some.map(|it| {
			let size = on_disk(it.bytes);
			format!("\n  {:<54} {size:>8}  {}", it.name, self.of(&it.name))
		})
		.collect()
	}

	/// All of them, and how one is deleted.
	#[must_use]
	pub fn page(&self) -> String {
		let name = &self.computer.name;
		if self.held.is_empty() {
			return format!("foreman has no code on {name}.");
		}
		format!(
			"foreman's folders with code on {name}:{}\n\nforeman computer clean \
			 {name} <folder>... deletes those that you name, after your y.",
			self.lines(self.held.iter())
		)
	}

	/// What the person says yes to, for these.
	///
	/// # Errors
	/// That one of them is not there.
	pub fn question(&self, names: &[&str]) -> Result<String> {
		let is_there =
			|name: &&&str| self.held.iter().any(|it| it.name == **name);
		if let Some(none) = names.iter().find(|it| !is_there(it)) {
			return refused(format!(
				"foreman has no folder {} on {}",
				line(none),
				self.computer.name
			));
		}
		let some = self.held.iter();
		let some = some.filter(|it| names.contains(&it.name.as_str()));
		Ok(format!(
			"This deletes on {}, with all that was built in them:{}\nThey are \
			 foreman's copies of your code. What you have here stays, and the \
			 next job there builds from the start.",
			self.computer.name,
			self.lines(some)
		))
	}

	/// Deletes these.
	///
	/// # Errors
	/// Which could not be, and why; those before it are gone.
	pub fn go(&mut self, names: &[&str]) -> Result<()> {
		for name in names {
			let folder = (*name).to_owned();
			self.open
				.ask::<()>(&Ask::Drop { folder }, COUNTED_WITHIN, || true)
				.map_err(|why| {
					Trouble::Refused(format!("{name}: {}", why.words()))
				})?;
		}
		Ok(())
	}
}

/// Which folder here each folder on another computer is a copy of, by the
/// projects that foreman knows and the jobs that ran there.
fn known_here(home: &Path, computer: &str) -> Result<BTreeMap<String, String>> {
	let record = crate::ask::record(home);
	let mut known = BTreeMap::new();
	if !record.exists() {
		return Ok(known);
	}
	let store = Store::open(&record)?;
	let mut asked = store.read().prepare(
		"SELECT DISTINCT project, folder FROM jobs WHERE host = ?1
		 UNION SELECT DISTINCT project, project FROM pieces",
	)?;
	let pairs = asked
		.query_map([computer], |row| Ok((row.get(0)?, row.get(1)?)))?
		.collect::<rusqlite::Result<Vec<(String, String)>>>()?;
	for (project, folder) in pairs {
		known.insert(there::key(&project), project.clone());
		known.insert(there::key_of(&project, &folder), folder);
		if Path::new(&project).is_dir() {
			for tree in git::worktrees(Path::new(&project)) {
				let name = there::key_of(&project, &tree.folder);
				known.insert(name, tree.folder);
			}
		}
	}
	Ok(known)
}

/// The first version whose program deletes there only what foreman made.
const CAREFUL: &str = "0.11.0";

/// A computer that foreman is to be taken from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leaving {
	/// Which.
	computer: Computer,
	/// What the program there says of itself, or why it does not answer.
	hello: std::result::Result<Hello, String>,
}

impl Leaving {
	/// Looks at one of the person's.
	///
	/// # Errors
	/// That there is none of this name, or that a job runs there.
	pub fn look(home: &Path, name: &str) -> Result<Self> {
		let settings = Settings::of(home, home);
		let mut all = settings.computers.into_iter();
		let Some(computer) = all.find(|it| it.name == name) else {
			return refused(format!("there is no computer {}", line(name)));
		};
		let hello = answers(&computer).map_err(|why| why.to_string());
		Ok(Self { computer, hello })
	}

	/// The folder there, as SFTP takes it.
	fn folder(&self) -> String {
		let file = self.computer.program.replace('\\', "/");
		let at = file.rfind('/').unwrap_or(0);
		file[..at].to_owned()
	}

	/// The two folders above that, the inner one first, where it was put into
	/// foreman's usual place. What else is above it is the person's.
	fn above(&self) -> Option<[String; 2]> {
		let folder = self.folder();
		let outer = folder.strip_suffix("/foreman/there")?;
		outer
			.ends_with(".claude")
			.then(|| [format!("{outer}/foreman"), outer.to_owned()])
	}

	/// What the person says yes to.
	#[must_use]
	pub fn question(&self) -> String {
		let Computer { name, ssh, .. } = &self.computer;
		let folder = self.folder();
		let above = self.above().map_or_else(String::new, |[inner, outer]| {
			format!(
				" {inner} and {outer} there go too, if nothing else is in them."
			)
		});
		self.hello.as_ref().map_or_else(
			|why| {
				format!(
					"{why}\nThis takes {name} out of ~/.claude/foreman.toml, and \
					 leaves {folder} on {ssh}: delete that there yourself."
				)
			},
			|_| {
				format!(
					"This deletes {folder} on {ssh}, with foreman, its record, \
					 its logs and its copies of your code there, and takes \
					 {name} out of ~/.claude/foreman.toml. Files that are not \
					 foreman's stay, and the folder with them.{above}"
				)
			},
		)
	}

	/// Does it, and says what is left there that is not foreman's, if anything
	/// is.
	///
	/// # Errors
	/// Why it could not be done.
	pub fn go(&self, home: &Path) -> Result<Option<String>> {
		let mut left = Vec::new();
		let file = home.join(".claude/foreman.toml");
		let failed = |why| Trouble::File(file.display().to_string(), why);
		// Else foreman would be gone there, and the settings name it still.
		without(&change::read(&file).map_err(failed)?, &self.computer.name)?;
		if let Ok(hello) = &self.hello {
			if !keep_up(home, &self.computer, hello)?
				&& install::is_newer(CAREFUL, &hello.version)
			{
				return refused(format!(
					"foreman {} is on {}, which may delete there what is not \
					 foreman's, and the program to put in its place is not \
					 here. Nothing was changed",
					line(&hello.version),
					self.computer.name
				));
			}
			let mut open = Line::open(&self.computer)?;
			open.ask::<()>(&Ask::Clear, crate::computer::SOON * 10, || true)
				.map_err(|why| Trouble::Refused(why.words().to_owned()))?;
			drop(open);
			left = self.empty()?;
		}
		let before = change::read(&file).map_err(failed)?;
		let after = without(&before, &self.computer.name)?;
		change::write(&file, Origin::Own, Some(&before), &after)
			.map_err(Trouble::Refused)?;
		Ok((!left.is_empty()).then(|| {
			let some: Vec<String> =
				left.iter().take(5).map(|it| line(it)).collect();
			let more = match left.len().saturating_sub(5) {
				0 => String::new(),
				more => format!(" and {more} more"),
			};
			format!(
				"{} on {} still holds {}{more}, which foreman left alone",
				self.folder(),
				self.computer.ssh,
				some.join(", ")
			)
		}))
	}

	/// Deletes the program there and the folders that are empty without it, and
	/// gives what else is in its folder.
	fn empty(&self) -> Result<Vec<String>> {
		let program = self.computer.program.replace('\\', "/");
		let folder = self.folder();
		let mut steps =
			vec![format!("-rm {program}.old"), format!("rm {program}")];
		let mut last = vec![format!("rmdir {folder}")];
		// Those that it was put in; SFTP deletes none that holds anything.
		let above = self.above().into_iter().flatten();
		last.extend(above.map(|it| format!("-rmdir {it}")));
		let all = [steps.clone(), last.clone()].concat();
		if sftp(&self.computer.ssh, &all).is_ok() {
			return Ok(Vec::new());
		}
		// Windows may hold the program for a moment after it ended.
		std::thread::sleep(std::time::Duration::from_secs(2));
		steps[1].insert(0, '-');
		steps.push(format!("-ls -1a {folder}"));
		let listed = sftp(&self.computer.ssh, &steps)?;
		let left = names_in(&listed, &folder);
		let own = program.rsplit('/').next().unwrap_or_default();
		if left.iter().any(|it| it == own) {
			return refused(format!(
				"{program} on {} could not be deleted, so {} stays in the \
				 settings. Try it again",
				self.computer.ssh, self.computer.name
			));
		}
		if left.is_empty() {
			sftp(&self.computer.ssh, &last)?;
		}
		Ok(left)
	}
}

/// What is in a folder, by what SFTP lists of it: a path on each line, among
/// the commands that it repeats.
fn names_in(listed: &str, folder: &str) -> Vec<String> {
	let names = listed.lines().filter_map(|it| {
		let name = it.trim_end().strip_prefix(folder)?.strip_prefix('/')?;
		(!matches!(name, "." | "..")).then(|| name.to_owned())
	});
	names.collect()
}

/// The settings without a computer.
fn without(text: &str, name: &str) -> Result<String> {
	let mut after = text.to_owned();
	let all = after.parse::<toml::Table>().unwrap_or_default();
	let its = all.get("computers").and_then(|it| it.get(name));
	// Also what foreman does not know, such as a mistyped one.
	let its = its.and_then(toml::Value::as_table);
	for key in its.into_iter().flat_map(toml::Table::keys) {
		let path = ["computers", name, key].map(str::to_owned);
		let Ok(less) = change::changed(&after, &path, None) else {
			return refused(format!(
				"computers.{name}.{} in ~/.claude/foreman.toml is written in a \
				 way that foreman does not take out: do that by hand, and then \
				 again foreman computer remove {name}. Nothing was changed",
				line(key)
			));
		};
		after = less;
	}
	// An empty table would still name it, whatever is said beside its title.
	let title = format!("[computers.{name}]");
	let is_title = |it: &&str| {
		let own = it.split('#').next().unwrap_or_default();
		let own: String = own.split_whitespace().collect();
		own.replace(['"', '\''], "") == title
	};
	let lines: Vec<&str> = after.split_inclusive('\n').collect();
	let Some(at) = lines.iter().position(is_title) else {
		return Ok(after);
	};
	// Words of the person's under it stay; they may belong to what follows.
	let has_gap = at > 0 && lines[at - 1].trim().is_empty();
	let from = at - usize::from(has_gap);
	Ok([&lines[..from], &lines[at + 1..]].concat().concat())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn names_are_read_from_among_the_commands() {
		let listed = "sftp> -rm a/b/foreman\nsftp> -ls -1a a/b\na/b/.\n\
		              a/b/..\na/b/my notes.txt\r\na/b/.x\n";
		assert_eq!(names_in(listed, "a/b"), ["my notes.txt", ".x"]);
	}

	#[test]
	fn a_computer_is_taken_out_whole() {
		let before = "# Mine.\n[machine]\ncores = 4\n\n[computers.pc]\n\
		              ssh = \"pc\"\nprogram = \"x\"\n\n[links]\nledger = true\n";
		let after = "# Mine.\n[machine]\ncores = 4\n\n[links]\nledger = true\n";
		assert_eq!(without(before, "pc").expect("it can be done"), after);
		// Also with words beside its title, and what foreman does not know.
		let other = before
			.replace("[computers.pc]", "[computers.pc]   # the big one")
			.replace("program = ", "run-in = 1\nprogram = ");
		assert_eq!(without(&other, "pc").expect("it can be done"), after);
		let kept = "[computers.pc]\n# My own words.\nssh = \"pc\"\n";
		let after = without(kept, "pc").expect("it can be done");
		assert_eq!(after, "# My own words.\n");
		let followed = before.replace("[links]", "# Of the links.\n[links]");
		let after = without(&followed, "pc").expect("it can be done");
		assert!(after.contains("cores = 4\n\n# Of the links.\n[links]"));
		let quoted = before.replace("computers.pc", "computers.\"pc\"");
		let after = without(&quoted, "pc").expect("it can be done");
		assert!(!after.contains("computers"), "{after}");
		let deep = format!("{before}[computers.pc.env]\na = 1\n");
		let why = without(&deep, "pc").expect_err("that is left to them");
		assert!(why.to_string().contains("by hand"), "{why}");
	}
}
