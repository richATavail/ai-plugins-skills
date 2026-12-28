//! Opens a file in the person's editor, at its line, and says which editor that
//! is.
//!
//! The person may set one for each kind of file. A project's files may be
//! another person's, so they only choose among the editors known here. And no
//! editor is started through a `.cmd` or `.bat` file: Windows' shell reads
//! those, and could run part of a file's name.

use std::{
	env,
	ffi::OsString,
	fs,
	path::{Path, PathBuf},
	process::{Command, Stdio},
	thread,
	time::{Duration, Instant},
};

use toml::{Table, Value};

use crate::{
	named::{is_tracked, worktrees, written},
	view::settings_text,
};

/// How long an editor may take to say that it could not start. One that runs
/// on is open.
const PATIENCE: Duration = Duration::from_secs(2);

/// What to do when there is no editor to be found.
const SET_ONE: &str =
	"set `editor` under [open] in ~/.claude/ledger-pane/view.toml";

/// The editors that take a line as `--line 42 file`.
const JETBRAINS: [&str; 9] = [
	"idea",
	"studio",
	"pycharm",
	"webstorm",
	"clion",
	"rustrover",
	"goland",
	"rubymine",
	"phpstorm",
];

/// The editors that take a line as `-g file:42`.
const CODES: [&str; 4] = ["code", "cursor", "codium", "windsurf"];

/// The files by which a folder is known to have a build, by kind.
const BUILDS: [&[&str]; 8] = [
	&[
		"settings.gradle.kts",
		"settings.gradle",
		"build.gradle.kts",
		"build.gradle",
	],
	&["pom.xml"],
	&["Cargo.toml"],
	&["go.work", "go.mod"],
	&["package.json"],
	&["pyproject.toml", "setup.py"],
	&["Gemfile"],
	&["composer.json"],
];

/// Where editors are looked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Places {
	/// The folders of `PATH`.
	pub path: Vec<PathBuf>,
	/// The person's own folder.
	pub home: Option<PathBuf>,
	/// The folders programs are installed in: `Applications` on a Mac, and
	/// those of `ProgramFiles` and `LOCALAPPDATA` on Windows.
	pub programs: Vec<PathBuf>,
	/// Whether this is Windows, where a program's name has an ending.
	pub is_windows: bool,
}

impl Places {
	/// Those of this computer.
	#[must_use]
	pub fn here(home: Option<PathBuf>) -> Self {
		let path = env::var_os("PATH").unwrap_or_default();
		let programs = if cfg!(windows) {
			let set = |name: &str| env::var_os(name).map(PathBuf::from);
			let own = set("LOCALAPPDATA").map(|own| own.join("Programs"));
			let all = [own, set("ProgramFiles"), set("ProgramFiles(x86)")];
			all.into_iter().flatten().collect()
		} else if cfg!(target_os = "macos") {
			let own = home.as_ref().map(|home| home.join("Applications"));
			Some("/Applications".into())
				.into_iter()
				.chain(own)
				.collect()
		} else {
			Vec::new()
		};
		Self {
			path: env::split_paths(&path).collect(),
			home,
			programs,
			is_windows: cfg!(windows),
		}
	}

	/// Finds a program on `PATH` by its name.
	fn on_path(&self, name: &str) -> Option<PathBuf> {
		// A folder such as `.` would be the project's, so only whole paths.
		let folders = self.path.iter().filter(|folder| folder.is_absolute());
		if !self.is_windows {
			return folders
				.map(|folder| folder.join(name))
				.find(|path| path.is_file());
		}
		let bare = name.strip_suffix(".exe").unwrap_or(name);
		let ending = |ending: &str| format!("{bare}{ending}");
		folders.into_iter().find_map(|folder| {
			let program = folder.join(ending(".exe"));
			if program.is_file() {
				return Some(program);
			}
			// VS Code and its like put only a script here. The program lies
			// some folders above it.
			let has_script = [".cmd", ".bat"]
				.iter()
				.any(|script| folder.join(ending(script)).is_file());
			let mut above = folder.ancestors().skip(1).take(4);
			above
				.find_map(|folder| {
					let program = folder.join(ending(".exe"));
					program.is_file().then_some(program)
				})
				.filter(|_| has_script)
		})
	}

	/// Finds a program in the folders they are installed in. The last folder
	/// whose name begins with `folder` is taken, which is the newest version.
	fn installed(&self, folder: &str, program: &str) -> Option<PathBuf> {
		self.programs.iter().find_map(|programs| {
			let entries = fs::read_dir(programs).ok()?.flatten();
			let mut found: Vec<PathBuf> = entries
				.filter(|entry| {
					entry.file_name().to_string_lossy().starts_with(folder)
				})
				.map(|entry| entry.path().join(program))
				.filter(|path| path.is_file())
				.collect();
			found.sort();
			found.pop()
		})
	}

	/// Finds Zed where it is installed. On `PATH` only by a name that is
	/// surely its own: `zed` may be the daemon of OpenZFS on Linux.
	fn zed(&self) -> Option<PathBuf> {
		if self.is_windows {
			return self
				.installed("Zed", "bin/zed.exe")
				.or_else(|| self.on_path("zed"));
		}
		let own = self.home.as_ref().map(|home| home.join(".local/bin/zed"));
		self.installed("Zed.app", "Contents/MacOS/cli")
			.or_else(|| own.filter(|path| path.is_file()))
			.or_else(|| self.on_path("zeditor"))
	}

	/// Finds one of JetBrains' kind of IDE where it is installed: `idea`, or
	/// `studio`, which is Android Studio.
	fn installed_ide(&self, name: &str) -> Option<PathBuf> {
		let (within, folder) = match name {
			"idea" => ("JetBrains", "IntelliJ IDEA"),
			"studio" => ("Android", "Android Studio"),
			_ => return None,
		};
		if !self.is_windows {
			return self.installed(folder, &format!("Contents/MacOS/{name}"));
		}
		// Each maker has a folder of its own for all its programs.
		let program = format!("bin/{name}64.exe");
		let programs = self.programs.iter().map(|one| one.join(within));
		let makers = Self {
			programs: programs.collect(),
			..Self::default()
		};
		makers
			.installed(folder, &program)
			.or_else(|| self.installed(folder, &program))
	}

	/// Finds VS Code where it is installed.
	fn installed_code(&self) -> Option<PathBuf> {
		if self.is_windows {
			self.installed("Microsoft VS Code", "Code.exe")
		} else {
			let program = "Contents/Resources/app/bin/code";
			self.installed("Visual Studio Code", program)
		}
	}

	/// Finds an editor by its bare name: on `PATH`, else where it is installed,
	/// as a Mac's programs mostly are not on `PATH`.
	fn named(&self, name: &str) -> Option<PathBuf> {
		let installed = || match name {
			"code" => self.installed_code(),
			_ => self.installed_ide(name),
		};
		let zed = (name == "zed").then(|| self.zed()).flatten();
		zed.or_else(|| self.on_path(name)).or_else(installed)
	}

	/// The first of the usual editors that there is: Zed, IntelliJ IDEA, then
	/// VS Code.
	fn usual(&self) -> Option<PathBuf> {
		self.zed()
			.or_else(|| self.named("idea"))
			.or_else(|| self.named("code"))
	}
}

/// Whether an editor's name is one known here, and no path.
fn is_known(editor: &str) -> bool {
	["zed", "zeditor"]
		.iter()
		.chain(&JETBRAINS)
		.chain(&CODES)
		.any(|known| *known == editor)
}

/// Whether a file's path is like a pattern: `*` stands for any part of a name,
/// `**` for any folders, and a pattern that ends in `/` for all in that folder.
/// Everything else is taken as written.
fn is_like(pattern: &str, file: &str) -> bool {
	let is_name = |pattern: &str, name: &str| {
		let pattern: Vec<char> = pattern.chars().collect();
		let name: Vec<char> = name.chars().collect();
		fits(&pattern, &name, |it| *it == '*', |one, other| one == other)
	};
	let whole = if pattern.ends_with('/') {
		format!("{pattern}**")
	} else {
		pattern.to_owned()
	};
	let parts: Vec<&str> = whole.split('/').collect();
	let names: Vec<&str> = file.split('/').collect();
	fits(
		&parts,
		&names,
		|it| *it == "**",
		|one, name| is_name(one, name),
	)
}

/// Whether some things are like the parts of a pattern, of which some stand for
/// any number of them. Only the last of those that was met is ever tried with
/// more: the pattern may be another person's, and to try them all with all
/// could take longer than anybody waits.
fn fits<P, N>(
	pattern: &[P],
	names: &[N],
	is_any: impl Fn(&P) -> bool,
	is_one: impl Fn(&P, &N) -> bool,
) -> bool {
	let (mut part, mut at) = (0, 0);
	// Where the last that stands for any is, and up to where it goes.
	let mut any: Option<(usize, usize)> = None;
	while at < names.len() {
		match pattern.get(part) {
			Some(one) if is_any(one) => {
				any = Some((part, at));
				part += 1;
			}
			Some(one) if is_one(one, &names[at]) => {
				part += 1;
				at += 1;
			}
			_ => {
				let Some((last, to)) = any else {
					return false;
				};
				any = Some((last, to + 1));
				(part, at) = (last + 1, to + 1);
			}
		}
	}
	pattern[part..].iter().all(is_any)
}

/// What one file of settings says of editors, under `[open]`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wish {
	/// Those for some files only, by pattern, as they stand in the file.
	pub with: Vec<(String, String)>,
	/// The one for every other.
	pub editor: Option<String>,
}

impl Wish {
	/// Reads an `[open]` table. With it comes what in it is not understood.
	#[must_use]
	pub fn read(table: &Table) -> (Self, Vec<String>) {
		let (mut wish, mut mistakes) = (Self::default(), Vec::new());
		let named = |value: &Value| {
			let name = value.as_str().map(str::trim)?;
			(!name.is_empty()).then(|| name.to_owned())
		};
		for (key, value) in table {
			match (key.as_str(), value) {
				("editor", value) => match named(value) {
					Some(editor) => wish.editor = Some(editor),
					None => mistakes
						.push("open.editor has to name an editor".to_owned()),
				},
				("with", Value::Table(with)) => {
					for (pattern, value) in with {
						match named(value) {
							Some(editor) => {
								wish.with.push((pattern.clone(), editor));
							}
							None => mistakes.push(format!(
								"open.with.{pattern:?} has to name an editor"
							)),
						}
					}
				}
				("with", _) => mistakes.push(
					"[open.with] has to be a table of patterns".to_owned(),
				),
				_ => mistakes.push(format!("there is no open.{key}")),
			}
		}
		(wish, mistakes)
	}

	/// The editor it has for a file by pattern. A pattern without a folder is
	/// for a file's name, wherever it lies.
	fn by_pattern(&self, file: &str) -> Option<&str> {
		let name = file.rsplit('/').next().unwrap_or(file);
		let mut with = self.with.iter();
		let fits = |pattern: &str| {
			let of = if pattern.contains('/') { file } else { name };
			is_like(pattern, of)
		};
		with.find(|(pattern, _)| fits(pattern))
			.map(|(_, editor)| editor.as_str())
	}
}

/// All that is said of editors, by whoever may say it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wishes {
	/// The person's own, that for this project first.
	pub own: Vec<Wish>,
	/// Those of files that the project shares.
	pub shared: Vec<Wish>,
}

impl Wishes {
	/// The editor that is wished for a file, and whether by the person: what
	/// they set counts before what the project does, and one for some files
	/// before the one for all.
	fn of(&self, file: &str) -> Option<(&str, bool)> {
		[(&self.own, true), (&self.shared, false)]
			.into_iter()
			.find_map(|(all, is_own)| {
				let mut every = all.iter();
				let editor = all
					.iter()
					.find_map(|wish| wish.by_pattern(file))
					.or_else(|| every.find_map(|it| it.editor.as_deref()))?;
				Some((editor, is_own))
			})
	}
}

/// What a file of settings says under `[open]`; nothing where it is not there or
/// not understood, which the view that it is for tells.
fn wish_in(path: &Path) -> Wish {
	let table = settings_text(path).ok().and_then(|it| it.parse().ok());
	table
		.and_then(|table: Table| {
			Some(Wish::read(table.get("open")?.as_table()?).0)
		})
		.unwrap_or_default()
}

impl Wishes {
	/// Those for a project: what the person set for this view, and beneath it
	/// what they and the project set for foreman, so that a file opens the
	/// same way in both.
	#[must_use]
	pub fn of_project(view: &Path, home: Option<&Path>, root: &Path) -> Self {
		let own = home.map(|home| home.join(".claude/foreman.toml"));
		let local = root.join(".claude/foreman.local.toml");
		let project = root.join(".claude/foreman.toml");
		let mut wishes = Self {
			own: vec![wish_in(view)],
			shared: Vec::new(),
		};
		// It is the person's only as long as no repository brings it.
		if is_tracked(&local) {
			wishes.shared.push(wish_in(&local));
		} else {
			wishes.own.push(wish_in(&local));
		}
		// Of a person whose home folder is the project it is one file.
		if own.as_ref() != Some(&project) {
			wishes.shared.push(wish_in(&project));
		}
		wishes.own.extend(own.map(|own| wish_in(&own)));
		wishes
	}
}

/// The editor that the person set for the reviews, which they likely want here
/// too.
fn of_reviews(home: Option<&PathBuf>) -> Option<String> {
	let path = home?.join(".claude/adversarial-review.toml");
	let config: Table = fs::read_to_string(path).ok()?.parse().ok()?;
	let editor = config.get("pane")?.get("editor")?.as_str()?.trim();
	(!editor.is_empty()).then(|| editor.to_owned())
}

/// A path with every link in it followed.
fn real(path: &Path) -> PathBuf {
	path.canonicalize()
		.map_or_else(|_| path.to_owned(), |it| written(&it).into())
}

/// Finds the editor for a file of a project, named from the project's folder
/// on: the one that is set, or else a usual one.
///
/// # Errors
/// Why the one that is set cannot be used, or that there is none.
pub fn find(
	root: &Path,
	file: &str,
	wishes: &Wishes,
	places: &Places,
) -> Result<PathBuf, String> {
	let set = match wishes.of(file) {
		Some((editor, is_own)) if is_own || is_known(editor) => {
			Some(editor.to_owned())
		}
		Some((editor, _)) => {
			return Err(format!(
				"the project names the editor '{editor}', which only you may; \
				 {SET_ONE}"
			));
		}
		None => of_reviews(places.home.as_ref()),
	};
	let found = match &set {
		Some(set) => set_one(set, places)?,
		None => places
			.usual()
			.ok_or_else(|| format!("no editor was found: {SET_ONE}"))?,
	};
	// Such as by a folder of the project's on `PATH`.
	if real(&found).starts_with(real(root)) {
		let name = name(&found);
		return Err(format!("the editor '{name}' lies inside the project"));
	}
	Ok(found)
}

/// Finds the editor that somebody set, by its name or path.
///
/// # Errors
/// That it is not there, or is a script.
fn set_one(set: &str, places: &Places) -> Result<PathBuf, String> {
	let is_bare = !set.contains(['/', '\\']);
	let own = set.strip_prefix("~/").zip(places.home.as_ref());
	let found = match own {
		Some((rest, home)) => Some(home.join(rest)),
		None if is_bare => places.named(set),
		None => Some(PathBuf::from(set)),
	};
	let found = found
		.filter(|path| path.is_absolute() && path.is_file())
		.ok_or_else(|| format!("the editor '{set}' was not found"))?;
	let ending = found.extension().unwrap_or_default().to_ascii_lowercase();
	if ending == "cmd" || ending == "bat" {
		return Err(format!(
			"'{set}' is a script, which is not started with a file's name; \
			 {SET_ONE} to the editor's .exe"
		));
	}
	Ok(found)
}

/// The name of an editor by the program that starts it.
#[must_use]
pub fn name(editor: &Path) -> String {
	let path = written(editor).replace('\\', "/");
	if path.contains("Zed.app/") {
		return "zed".to_owned();
	}
	let last = path.rsplit('/').next().unwrap_or_default().to_lowercase();
	let name = last.strip_suffix(".exe").unwrap_or(&last);
	match name.strip_suffix("64") {
		Some(short) if JETBRAINS.contains(&short) => short.to_owned(),
		_ if name == "zeditor" => "zed".to_owned(),
		_ => name.to_owned(),
	}
}

/// What to give an editor so that it opens a file at a line, 0 for none, within
/// its project: that opens first where it is not open yet. An editor that is not
/// known here gets the file alone.
#[must_use]
pub fn arguments(
	editor: &Path,
	project: Option<&Path>,
	(file, line): (&Path, u64),
) -> Vec<OsString> {
	let name = name(editor);
	let plain = file.as_os_str().to_owned();
	let mut at_line = plain.clone();
	at_line.push(format!(":{line}"));
	let project = project.map(|it| it.as_os_str().to_owned());
	let place = if name == "zed" {
		vec![if line == 0 { plain } else { at_line }]
	} else if JETBRAINS.contains(&&*name) {
		// A project and a file are only known to go together with a line.
		if line == 0 && project.is_none() {
			vec![plain]
		} else {
			vec!["--line".into(), line.max(1).to_string().into(), plain]
		}
	} else if CODES.contains(&&*name) {
		if line == 0 {
			vec![plain]
		} else {
			vec!["-g".into(), at_line]
		}
	} else {
		return vec![plain];
	};
	project.into_iter().chain(place).collect()
}

/// The folder that an editor opens as the project of a file, which lies in this
/// checkout or worktree. That is the checkout; but JetBrains' IDEs read the
/// build of the very folder they are given, so for them it is the one that the
/// file belongs to: the nearest that was opened in such an IDE before, else the
/// outermost with a build of the same kind as the nearest one.
#[must_use]
pub fn project_of(editor: &Path, checkout: &Path, file: &Path) -> PathBuf {
	let within = || {
		file.ancestors()
			.skip(1)
			.take_while(|folder| folder.starts_with(checkout))
	};
	let has = |folder: &Path, kind: &[&str]| {
		kind.iter().any(|name| folder.join(name).is_file())
	};
	if !JETBRAINS.contains(&&*name(editor)) {
		return checkout.to_owned();
	}
	let opened = within().find(|folder| folder.join(".idea").is_dir());
	let built = || {
		let kind = within()
			.find_map(|folder| BUILDS.iter().find(|kind| has(folder, kind)))?;
		within().filter(|folder| has(folder, kind)).last()
	};
	opened.or_else(built).unwrap_or(checkout).to_owned()
}

/// Opens a file, which is known to lie in this folder of the project, in the
/// person's editor, and gives the editor's name.
///
/// # Errors
/// Why nothing was opened.
pub fn open(
	folder: &Path,
	(file, line): (&Path, u64),
	wishes: &Wishes,
	places: &Places,
) -> Result<String, String> {
	let within = file.strip_prefix(folder).unwrap_or(file);
	let editor = find(folder, &written(within), wishes, places)?;
	let name = name(&editor);
	// The project's other worktrees are as much another person's.
	let program = real(&editor);
	if worktrees(folder).iter().any(|it| program.starts_with(it)) {
		return Err(format!("the editor '{name}' lies inside the project"));
	}
	let project = project_of(&editor, folder, file);
	// Whose project is their home folder wants no IDE to read all of it.
	let is_home = |it: &Path| {
		places
			.home
			.as_ref()
			.is_some_and(|home| real(home) == real(it))
	};
	// And where the project chose the editor, it could choose one that runs what
	// a project says as soon as its folder is open: it gets the file alone.
	let is_own = wishes.of(&written(within)).is_none_or(|(_, is_own)| is_own);
	let project = Some(&*project).filter(|it| is_own && !is_home(it));
	let mut command = Command::new(&editor);
	command
		.args(arguments(&editor, project, (file, line)))
		.current_dir(folder)
		// Set inside VS Code's own programs, it would make another of its
		// kind run the file instead of showing it.
		.env_remove("ELECTRON_RUN_AS_NODE")
		.stdin(Stdio::null())
		.stdout(Stdio::null())
		.stderr(Stdio::null());
	apart(&mut command);
	let mut child = command
		.spawn()
		.map_err(|error| format!("{name} could not be started: {error}"))?;
	let since = Instant::now();
	while since.elapsed() < PATIENCE {
		match child.try_wait() {
			Ok(Some(status)) if status.success() => return Ok(name),
			Ok(Some(status)) => return Err(format!("{name} ended: {status}")),
			Ok(None) => thread::sleep(Duration::from_millis(20)),
			Err(_) => break,
		}
	}
	Ok(name)
}

/// Has a program live on when this one's caller ends all it started.
#[cfg(unix)]
fn apart(command: &mut Command) {
	use std::os::unix::process::CommandExt;
	command.process_group(0);
}

/// Has a program live on when this one's caller ends all it started.
#[cfg(windows)]
fn apart(command: &mut Command) {
	use std::os::windows::process::CommandExt;
	/// `CREATE_NEW_PROCESS_GROUP` and `CREATE_NO_WINDOW`.
	const APART: u32 = 0x0000_0200 | 0x0800_0000;
	command.creation_flags(APART);
}
