//! Jobs on another computer. That is a folder here, reached by a script in
//! place of SSH, which can be cut as a network is.
#![cfg(unix)]

mod common;

use std::{
	fs,
	os::unix::fs::PermissionsExt,
	path::{Path, PathBuf},
	process::{Child, Command, Output, Stdio},
	thread,
	time::{Duration, Instant},
};

use common::{ALONE, Ground, commit, git};
use foreman::{
	ask,
	job::{EndedBy, Job, RanOn},
};
use serde_json::{Value, json};

/// The script in place of SSH. The last word is what the other computer's shell
/// is to run; git reads all that comes as its own, and the program is not to
/// mind a greeting. `FOREMAN_TEST_LOGIN` names another shell to try all of this
/// with, such as nushell's; like that one, none here takes a bare `uname -s`.
const SSH: &str = "#!/bin/sh
if [ -e 'FAR/cut' ]; then
	echo 'ssh: connect to host pc: Host is down' >&2
	exit 255
fi
for last; do :; done
unset CLAUDECODE FOREMAN_JOB
export HOME='FAR/home'
cd 'FAR/home'
echo \"$$\" >> 'FAR/lines'
case \"$last\" in *receive*) ;; *) echo Welcome;; esac
case \"$last\" in
	uname*) echo 'The `uname` command does not have flag `-s`.' >&2; exit 1;;
esac
if [ -n \"$FOREMAN_TEST_LOGIN\" ]; then
	exec \"$FOREMAN_TEST_LOGIN\" -c \"$last\"
fi
exec sh -c \"exec $last\"
";

/// The same in place of SFTP, for the few things that are asked of it.
const SFTP: &str = "#!/bin/sh
cd 'FAR/home' || exit 1
while read -r what one other; do
	may=
	case $what in -*) may=1; what=${what#-};; esac
	eval \"set -- $one $other\"
	case $what in
		'') continue;;
		pwd) echo \"Remote working directory: $PWD\";;
		ls) ls \"$1\" \"$2\" | while read -r it; do echo \"$2/$it\"; done;;
		mkdir) mkdir \"$1\";;
		rmdir) rmdir \"$1\";;
		rm) rm \"$1\";;
		rename) mv \"$1\" \"$2\";;
		put) cp \"$1\" \"$2\";;
		chmod) chmod \"$1\" \"$2\";;
		*) echo \"no $what\" >&2; exit 1;;
	esac 2>&1 || [ -n \"$may\" ] || exit 1
done
";

/// A project with a piece, and another computer.
struct Yard {
	/// The project.
	ground: Ground,
	/// The piece's worktree.
	tree: PathBuf,
	/// What stands for the other computer.
	far: tempfile::TempDir,
}

impl Yard {
	/// One whose piece has a commit.
	fn new() -> Self {
		let ground = Ground::new();
		let tree = ground.worktree("side");
		commit(&tree, "a.txt", "a\n");
		let far = tempfile::Builder::new()
			.prefix("far")
			.tempdir()
			.expect("it is made");
		let there = far.path().join("own");
		fs::create_dir(&there).expect("it is made");
		let program = there.join("foreman");
		let own = env!("CARGO_BIN_EXE_foreman");
		if fs::hard_link(own, &program).is_err() {
			fs::copy(own, &program).expect("it is copied");
		}
		fs::create_dir(far.path().join("home")).expect("it is made");
		// What else runs here must not decide how a test goes.
		fs::create_dir(there.join(".claude")).expect("it is made");
		fs::write(there.join(".claude/foreman.toml"), ALONE).expect("written");
		let place = far.path().to_str().expect("it is text");
		for (name, script) in [("ssh", SSH), ("sftp", SFTP)] {
			let file = far.path().join(name);
			fs::write(&file, script.replace("FAR", place)).expect("written");
			fs::set_permissions(&file, fs::Permissions::from_mode(0o755))
				.expect("it may be run");
		}
		let yard = Self { ground, tree, far };
		let settings = format!(
			"{ALONE}\n[computers.pc]\nssh = \"pc\"\nprogram = \"{}\"\n\
			 free_disk_gb = 0\n",
			program.display()
		);
		fs::write(yard.home().join(".claude/foreman.toml"), settings)
			.expect("it is written");
		yard.tool(
			"piece",
			json!({"action": "start", "name": "Side",
				"worktree": yard.tree}),
		);
		yard
	}

	/// The person's folder.
	fn home(&self) -> PathBuf {
		self.ground.folder.join("home")
	}

	/// Calls one of Claude's tools.
	fn tool(&self, tool: &str, input: Value) -> String {
		let given = json!({"session": "one", "folder": self.ground.root,
			"tool": tool, "input": input});
		let said = ask::answer(&self.home(), "tool", &given);
		said.expect("it is done")["text"].to_string()
	}

	/// The program, about to do something in a folder.
	fn foreman(&self, folder: &Path, words: &[&str]) -> Command {
		let mut command = Command::new(env!("CARGO_BIN_EXE_foreman"));
		command
			.env_remove("FOREMAN_JOB")
			.env_remove("CLAUDECODE")
			.env_remove("CLAUDE_CODE_SESSION_ID")
			.env("HOME", self.home())
			.env("FOREMAN_TEST_SSH", self.mark("ssh"))
			.env("FOREMAN_TEST_SFTP", self.mark("sftp"))
			.current_dir(folder)
			.args(words)
			.stdin(Stdio::null())
			.stdout(Stdio::piped())
			.stderr(Stdio::piped());
		command
	}

	/// A line of the shell, about to be run there.
	fn there(&self, line: &str, options: &[&str]) -> Command {
		let mut words = vec!["run", "--piece", "W-01", "--as", "system"];
		words.extend(["--on", "pc"]);
		words.extend(options);
		words.extend(["--", "sh", "-c", line]);
		self.foreman(&self.tree, &words)
	}

	/// Has a job stopped by its session.
	fn stop(&self, id: i64) {
		let (code, text) = done(
			self.foreman(&self.tree, &["stop", &id.to_string()])
				.env("CLAUDE_CODE_SESSION_ID", "one"),
		);
		assert_eq!(code, 0, "{text}");
	}

	/// The jobs, first to last.
	fn jobs(&self) -> Vec<Job> {
		let store = self.ground.store();
		let ids: Vec<i64> = store
			.read()
			.prepare("SELECT id FROM jobs ORDER BY id")
			.and_then(|mut asked| {
				asked.query_map([], |row| row.get(0))?.collect()
			})
			.expect("they are read");
		ids.into_iter()
			.map(|id| foreman::job::find(store.read(), id).expect("it reads"))
			.collect()
	}

	/// What a job printed.
	fn log(&self, job: usize) -> String {
		let log = self.jobs()[job].log.clone().expect("it has one");
		fs::read_to_string(log).expect("it reads")
	}

	/// Cuts every connection, and lets none come about any more.
	fn cut(&self) {
		fs::write(self.mark("cut"), "").expect("it is written");
		let lines = fs::read_to_string(self.mark("lines"));
		for pid in lines.unwrap_or_default().lines() {
			let _ = Command::new("kill").args(["-9", pid]).output();
		}
		// Some shells stay beside what they run, which has the connection then.
		let served = format!("{} there$", self.mark("own/foreman").display());
		let _ = Command::new("pkill").args(["-9", "-f", &served]).output();
		let _ = fs::remove_file(self.mark("lines"));
	}

	/// Lets them come about again.
	fn mend(&self) {
		let _ = fs::remove_file(self.mark("cut"));
	}

	/// The record there.
	fn far_record(&self) -> rusqlite::Connection {
		let file = self.mark("own/.claude/foreman/foreman.db");
		rusqlite::Connection::open(file).expect("it opens")
	}

	/// Whether nothing is in the home folder there but what some shells put
	/// there themselves.
	fn is_home_bare(&self) -> bool {
		let home = fs::read_dir(self.mark("home")).expect("it reads");
		let mut names = home.flatten().map(|it| it.file_name());
		names.all(|it| it == ".config" || it == ".local" || it == ".cache")
	}

	/// A file of the test's on the other computer.
	fn mark(&self, name: &str) -> PathBuf {
		self.far.path().join(name)
	}
}

impl Drop for Yard {
	/// Ends what a test that failed left running there: no connection does.
	fn drop(&mut self) {
		let own = self.far.path().join("own/foreman");
		let _ = Command::new("pkill").arg("-f").arg(own).output();
	}
}

/// Waits until something is so.
fn until(what: &str, mut is_so: impl FnMut() -> bool) {
	let begun = Instant::now();
	while !is_so() {
		assert!(begun.elapsed() < Duration::from_secs(150), "never {what}");
		thread::sleep(Duration::from_millis(100));
	}
}

/// How a command ends, and what it printed.
fn told(output: &Output) -> (i32, String) {
	let text = [&output.stdout, &output.stderr]
		.map(|it| String::from_utf8_lossy(it).into_owned())
		.concat();
	(output.status.code().unwrap_or(-1), text)
}

/// The same of one that is run now.
fn done(command: &mut Command) -> (i32, String) {
	told(&command.output().expect("it runs"))
}

/// The same of one that was started.
fn ends(child: Child) -> (i32, String) {
	told(&child.wait_with_output().expect("it ends"))
}

/// The files that are there are those of the folder here, also what is not
/// committed; the result counts for just that code, and a build's folder there
/// stays.
#[test]
fn a_job_there_has_the_code_of_here_and_counts_for_it() {
	let yard = Yard::new();
	commit(&yard.tree, ".gitignore", "built\n");
	fs::write(yard.tree.join("a.txt"), "changed\n").expect("written");
	fs::write(yard.tree.join("new.txt"), "unknown\n").expect("written");
	let line = "pwd; cat a.txt; ls; mkdir -p built; echo x >> built/count; \
	            echo oops >> left; echo to stderr >&2; \
	            printf '\\033[31mred\\033[0m\\n'; exit 3";
	let (code, text) = done(&mut yard.there(line, &[]));
	assert_eq!(code, 3, "{text}");
	assert!(text.contains("git does not know it: new.txt"), "{text}");
	assert!(text.contains("on pc failed with exit code 3"), "{text}");
	let log = yard.log(0);
	for words in ["changed\n", "to stderr\n", "red\n", "on pc, with the files"]
	{
		assert!(log.contains(words), "no {words}: {log}");
	}
	assert!(!log.contains('\x1b') && !log.contains("\nnew.txt"), "{log}");
	assert!(log.contains("/own/code/"), "{log}");
	let tree = foreman::code::tree(&yard.tree).expect("it is known").tree;
	let job = &yard.jobs()[0];
	assert!(
		matches!(&job.code, RanOn::Known(it) if it.tree == tree),
		"{job:?}"
	);
	assert_eq!((&*job.host, job.exit), ("pc", Some(3)));

	// Again with other code: what the first left is gone, what it built is not.
	fs::write(yard.tree.join("a.txt"), "once more\n").expect("written");
	let line = "cat a.txt built/count; test ! -e left";
	let (code, text) = done(&mut yard.there(line, &[]));
	assert_eq!(code, 0, "{text}");
	assert!(text.contains("on pc passed"), "{text}");
	let page = yard.tool("state", json!({}));
	assert!(!page.contains("code not confirmed"), "{page}");
	assert!(page.contains("jobs run on pc too"), "{page}");
	// It is a commit without a past there, and tells of nobody.
	let folders = fs::read_dir(yard.mark("own/code")).expect("it reads");
	let folder = folders.flatten().next().expect("it is there").path();
	let all = git(&folder, &["log", "--all", "--format=%an: %s"]);
	assert_eq!(all, "foreman: foreman");
	assert!(
		yard.is_home_bare(),
		"nothing goes into the home folder there"
	);
}

/// A job goes on while the connection is cut, and what it printed meanwhile is
/// had in the end, each line once.
#[test]
fn a_job_there_outlives_the_connection() {
	let yard = Yard::new();
	let line = format!(
		"echo one; touch {}; while [ ! -e {} ]; do sleep 0.1; done; \
		 echo two; touch {}",
		yard.mark("began").display(),
		yard.mark("go").display(),
		yard.mark("over").display()
	);
	let child = yard.there(&line, &[]).spawn().expect("it starts");
	until("it began", || yard.mark("began").exists());
	yard.cut();
	let silent = || {
		let store = yard.ground.store();
		let asked = "SELECT why FROM computers WHERE silent_since IS NOT NULL";
		store
			.read()
			.query_row(asked, [], |row| row.get::<_, String>(0))
			.ok()
	};
	until("it is known why", || {
		silent().is_some_and(|it| it.contains("Host is down"))
	});
	let page = yard.tool("state", json!({}));
	assert!(page.contains("no answer from there since"), "{page}");
	fs::write(yard.mark("go"), "").expect("it is written");
	until("it is over there", || yard.mark("over").exists());
	assert!(yard.jobs()[0].ended_at.is_none());
	yard.mend();
	let (code, text) = ends(child);
	assert_eq!(code, 0, "{text}");
	assert_eq!(silent(), None);
	let log = yard.log(0);
	assert_eq!(log.matches("one\n").count(), 1, "{log}");
	assert_eq!(log.matches("two\n").count(), 1, "{log}");
}

/// Stopping one ends all of it there, also when that is asked while the other
/// computer does not answer.
#[test]
fn a_job_there_is_stopped_once_it_answers() {
	let yard = Yard::new();
	for is_cut in [false, true] {
		let pid = yard.mark(&format!("pid-{is_cut}"));
		let line = format!("sleep 77 & echo $! > {}; wait", pid.display());
		let child = yard.there(&line, &[]).spawn().expect("it starts");
		until("it began", || {
			fs::read_to_string(&pid).is_ok_and(|it| it.ends_with('\n'))
		});
		if is_cut {
			yard.cut();
		}
		let id = yard.jobs().last().expect("it is there").id.to_string();
		let (code, text) = done(
			yard.foreman(&yard.tree, &["stop", &id])
				.env("CLAUDE_CODE_SESSION_ID", "one"),
		);
		assert_eq!(code, 0, "{text}");
		let lives = || {
			let pid = fs::read_to_string(&pid).expect("it reads");
			let mut asked = Command::new("kill");
			asked.args(["-0", pid.trim()]).stderr(Stdio::null());
			asked.status().is_ok_and(|it| it.success())
		};
		if is_cut {
			thread::sleep(Duration::from_secs(2));
			assert!(lives() && yard.jobs()[1].ended_at.is_none());
			yard.mend();
		}
		let (code, text) = ends(child);
		assert_eq!(code, 143, "{text}");
		assert!(text.contains("stopped by a Claude session"), "{text}");
		until("its process is gone", || !lives());
	}
}

/// When the runner here is gone, as after a restart, the next use of foreman
/// has another one ask after the job.
#[test]
fn a_job_there_is_found_again_after_a_restart_here() {
	let yard = Yard::new();
	let line = format!(
		"echo one; touch {}; while [ ! -e {} ]; do sleep 0.1; done; echo two",
		yard.mark("began").display(),
		yard.mark("go").display()
	);
	fs::write(yard.tree.join("notes.md"), "Go on.").expect("it is written");
	let (code, text) = done(&mut yard.there(&line, &["--then", "notes.md"]));
	assert_eq!(code, 0, "{text}");
	until("it began", || yard.mark("began").exists());
	let runner = yard.jobs()[0].runner.clone().expect("it has one");
	let pid = runner.split(':').next().expect("it is a number").to_owned();
	let killed = Command::new("kill").args(["-9", &pid]).status();
	assert!(killed.is_ok_and(|it| it.success()));
	let wait = yard
		.foreman(&yard.tree, &["wait", "1"])
		.spawn()
		.expect("it starts");
	until("another runner has it", || {
		yard.jobs()[0].runner.as_ref() != Some(&runner)
	});
	fs::write(yard.mark("go"), "").expect("it is written");
	let (code, text) = ends(wait);
	assert_eq!(code, 0, "{text}");
	let job = &yard.jobs()[0];
	assert_eq!((job.exit, job.ended_by), (Some(0), None), "{job:?}");
	assert!(matches!(job.code, RanOn::Known(_)), "{job:?}");
	let log = yard.log(0);
	assert!(log.contains("one\ntwo\n"), "{log}");
}

/// One that somebody watched goes on as well when all of foreman here is gone:
/// its result is had, and who coordinates is told of it.
#[test]
fn a_job_there_that_was_watched_is_not_stopped_by_a_restart_here() {
	let yard = Yard::new();
	let line = format!(
		"touch {}; while [ ! -e {} ]; do sleep 0.1; done; echo two",
		yard.mark("began").display(),
		yard.mark("go").display()
	);
	let mut child = yard.there(&line, &[]).spawn().expect("it starts");
	until("it began", || yard.mark("began").exists());
	let runner = yard.jobs()[0].runner.clone().expect("it has one");
	// While that lives nobody else takes the job over.
	let (code, text) = done(&mut yard.foreman(&yard.tree, &["take-up", "1"]));
	assert_eq!(code, 0, "{text}");
	assert_eq!(yard.jobs()[0].runner.as_ref(), Some(&runner));
	// First who watches is held, so that the runner's end is not told by it.
	let watcher = child.id().to_string();
	let pid = runner.split(':').next().expect("it is a number");
	for words in [["-STOP", &watcher], ["-9", pid], ["-9", &watcher]] {
		let sent = Command::new("kill").args(words).status();
		assert!(sent.is_ok_and(|it| it.success()));
	}
	child.wait().expect("it ends");
	let wait = yard
		.foreman(&yard.tree, &["wait", "1"])
		.spawn()
		.expect("it starts");
	until("another runner has it", || {
		yard.jobs()[0].runner.as_ref() != Some(&runner)
	});
	thread::sleep(Duration::from_secs(2));
	fs::write(yard.mark("go"), "").expect("it is written");
	let (code, text) = ends(wait);
	assert_eq!(code, 0, "{text}");
	let job = &yard.jobs()[0];
	assert_eq!((job.exit, job.ended_by), (Some(0), None), "{job:?}");
	let store = yard.ground.store();
	let asked = "SELECT COUNT(*) FROM handoffs WHERE job = 1";
	let count: i64 = store
		.read()
		.query_row(asked, [], |row| row.get(0))
		.expect("it reads");
	assert_eq!(count, 1, "who coordinates is told");
}

/// As this computer shuts down it tells all that runs here to end, each when it
/// comes to that: the job there goes on. An interrupt by the person ends it at
/// once.
#[test]
fn a_job_there_goes_on_when_all_here_is_told_to_end() {
	let yard = Yard::new();
	let line = format!(
		"touch {}; while [ ! -e {} ]; do sleep 0.1; done; echo two",
		yard.mark("began").display(),
		yard.mark("go").display()
	);
	let mut child = yard.there(&line, &[]).spawn().expect("it starts");
	until("it began", || yard.mark("began").exists());
	let runner = yard.jobs()[0].runner.clone().expect("it has one");
	let pid = runner.split(':').next().expect("it is a number");
	let watcher = child.id().to_string();
	for pid in [&*watcher, pid] {
		let sent = Command::new("kill").args(["-TERM", pid]).status();
		assert!(sent.is_ok_and(|it| it.success()));
		thread::sleep(Duration::from_millis(1500));
	}
	let _ = child.kill();
	child.wait().expect("it ends");
	assert_eq!(yard.jobs()[0].stop_asked_at, None);
	let wait = yard
		.foreman(&yard.tree, &["wait", "1"])
		.spawn()
		.expect("it starts");
	until("another runner has it", || {
		yard.jobs()[0].runner.as_ref() != Some(&runner)
	});
	thread::sleep(Duration::from_secs(1));
	fs::write(yard.mark("go"), "").expect("it is written");
	let (code, text) = ends(wait);
	assert_eq!(code, 0, "{text}");

	fs::remove_file(yard.mark("go")).expect("it is there");
	fs::remove_file(yard.mark("began")).expect("it is there");
	let child = yard.there(&line, &[]).spawn().expect("it starts");
	until("it began", || yard.mark("began").exists());
	let begun = Instant::now();
	let pid = child.id().to_string();
	let sent = Command::new("kill").args(["-INT", &pid]).status();
	assert!(sent.is_ok_and(|it| it.success()));
	let (code, text) = ends(child);
	assert_eq!(code, 143, "{text}");
	assert!(begun.elapsed() < Duration::from_secs(15), "at once");
}

/// It runs in the folder that it was ordered in, as it does here. One that git
/// knows no file of is not there, which is said.
#[test]
fn a_job_there_runs_in_the_same_folder_of_the_project() {
	let yard = Yard::new();
	let deep = yard.tree.join("sub/deep er");
	fs::create_dir_all(&deep).expect("it is made");
	commit(&yard.tree, "sub/deep er/b.txt", "b\n");
	let words = ["run", "--piece", "W-01", "--as", "system", "--on", "pc"];
	let mut words = words.to_vec();
	words.extend(["--bring", "sub/deep er/c", "--", "sh", "-c"]);
	words.push("cat b.txt; cat ../../a.txt; echo c > c");
	let (code, text) = done(&mut yard.foreman(&deep, &words));
	assert_eq!(code, 0, "{text}");
	assert!(yard.log(0).contains("b\na\n"), "{}", yard.log(0));
	assert!(text.contains("sub/deep er/c in "), "{text}");
	let empty = yard.tree.join("empty");
	fs::create_dir(&empty).expect("it is made");
	let (code, text) = done(&mut yard.foreman(&empty, &words));
	assert_ne!(code, 0, "{text}");
	assert!(text.contains("git sends no folder without files"), "{text}");
}

/// A system whose own line ends are others gets the files to the byte all the
/// same.
#[test]
fn the_files_there_have_the_line_ends_of_here() {
	let yard = Yard::new();
	commit(&yard.tree, ".gitattributes", "* text=auto\n");
	fs::write(yard.mark("home/.gitconfig"), "[core]\n\teol = crlf\n")
		.expect("it is written");
	let line = "test \"$(od -An -c a.txt | tr -d ' ')\" = 'a\\n'";
	let (code, text) = done(&mut yard.there(line, &[]));
	assert_eq!(code, 0, "{text}");
	// Also in a folder that was made without that, or not to the end.
	let folders = fs::read_dir(yard.mark("own/code")).expect("it reads");
	let folder = folders.flatten().next().expect("it is there").path();
	for set in ["core.eol", "foreman.made"] {
		git(&folder, &["config", "--unset", set]);
	}
	fs::write(folder.join("a.txt"), "a\r\n").expect("it is written");
	git(&folder, &["add", "a.txt"]);
	let (code, text) = done(&mut yard.there(line, &[]));
	assert_eq!(code, 0, "{text}");
}

/// A record that is in use there for longer than anybody waits for it ends no
/// job.
#[test]
fn a_busy_record_there_ends_no_job() {
	let yard = Yard::new();
	let (code, text) = done(&mut yard.there("true", &[]));
	assert_eq!(code, 0, "{text}");
	let store = yard.far_record();
	store.execute_batch("BEGIN EXCLUSIVE").expect("it is held");
	let child = yard.there("cat a.txt", &[]).spawn().expect("it starts");
	thread::sleep(Duration::from_secs(25));
	assert!(yard.jobs()[1].ended_at.is_none(), "{:?}", yard.jobs()[1]);
	store.execute_batch("COMMIT").expect("it is let go");
	let (code, text) = ends(child);
	assert_eq!(code, 0, "{text}");
}

/// What the program there answers to these questions, one after the other.
fn answers(yard: &Yard, asked: &[Value]) -> Vec<String> {
	answers_after(yard, asked, |_| ())
}

/// The same, where something is done first that needs its process.
fn answers_after(
	yard: &Yard,
	asked: &[Value],
	first: impl FnOnce(u32),
) -> Vec<String> {
	use std::io::Write;
	let mut child = Command::new(yard.mark("own/foreman"))
		.arg("there")
		// These tests may run in a job of foreman's themselves.
		.env_remove("FOREMAN_JOB")
		.env("HOME", yard.mark("home"))
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.spawn()
		.expect("it starts");
	first(child.id());
	let mut stdin = child.stdin.take().expect("it is written to");
	for it in asked {
		writeln!(stdin, "{it}").expect("it is written");
	}
	drop(stdin);
	let (_, text) = ends(child);
	text.lines().map(str::to_owned).collect()
}

/// A job runs with the code that was sent for it or not at all, and one whose
/// runner never came about is begun by the next that asks for it.
#[test]
fn a_job_is_begun_there_with_its_own_code_and_begun_again() {
	let yard = Yard::new();
	let (code, text) = done(&mut yard.there("true", &[]));
	assert_eq!(code, 0, "{text}");
	let folders = fs::read_dir(yard.mark("own/code")).expect("it reads");
	let folder = folders.flatten().next().expect("it is there").path();
	let project = folder.file_name().expect("it has one").to_string_lossy();
	let commit = git(&folder, &["rev-parse", "HEAD"]);
	let start = |token: &str, commit: &str| {
		json!({"ask": "start", "token": token, "project": project,
			"commit": commit, "folder": "", "subject": "x", "kind": "system",
			"minutes": 5, "command": ["touch", yard.mark(token)],
			"each": []})
	};
	let said = answers(&yard, &[start("one", &"0".repeat(40))]);
	assert!(said[0].contains("no longer the code"), "{said:?}");
	for (wrong, folder) in [("two", "../.."), ("three", ".git")] {
		let mut asked = start(wrong, &commit);
		asked["folder"] = folder.into();
		let said = answers(&yard, &[asked]);
		assert!(said[0].contains("\"no\""), "{said:?}");
	}
	// As a connection leaves it that is cut in the middle of the question.
	let record = yard.far_record();
	let place = |token: &str, runner: &str| {
		let asked =
			"INSERT INTO jobs (project, wave, kind, command, folder, host,
				expects, is_alone, most_seconds, asked_at, waits_seen_at,
				runner, cores, token)
			 SELECT project, wave, kind, 'touch', folder, host, expects,
				is_alone, most_seconds, asked_at, waits_seen_at,
				?1, cores, ?2 FROM jobs LIMIT 1";
		let done = record.execute(asked, [runner, token]);
		done.expect("it is written");
	};
	place("four", "999999:1");
	let code = json!({"ask": "code", "project": project, "commit": commit});
	let said = answers(&yard, &[start("four", &commit), code]);
	assert!(said[0].contains("\"ok\""), "{said:?}");
	until("it is done", || yard.mark("four").exists());
	// As the program there leaves it itself, where the record was busy.
	let said = answers_after(&yard, &[start("five", &commit)], |pid| {
		use foreman::runner::processes;
		let name = processes::name(pid).expect("it runs");
		place("five", &format!("{name} {}", processes::boot()));
	});
	assert!(said[0].contains("\"ok\""), "{said:?}");
	until("it is done", || yard.mark("five").exists());
}

/// Where the disk there is too full nothing is sent, and it is said why.
#[test]
fn a_job_needs_room_on_the_disk_there() {
	let yard = Yard::new();
	let own = yard.home().join(".claude/foreman.toml");
	let set = fs::read_to_string(&own).expect("it reads");
	let least = |gb: &str| {
		let set = set.replace("free_disk_gb = 0", gb);
		fs::write(&own, set).expect("it is written");
	};
	least("free_disk_gb = 9000000");
	let (code, text) = done(&mut yard.there("true", &[]));
	assert_ne!(code, 0, "{text}");
	let text: Vec<&str> = text.split_whitespace().collect();
	let text = text.join(" ");
	assert!(text.contains("a job there needs 9000000 GB"), "{text}");
	assert!(text.contains("free_disk_gb under [computers.pc]"), "{text}");
	assert!(!yard.mark("own/code").exists(), "nothing was sent");
	least("free_disk_gb = -1");
	let settings = ["settings"];
	let (_, text) = done(&mut yard.foreman(&yard.tree, &settings));
	assert!(text.contains("free_disk_gb = 10\n"), "{text}");
	assert!(text.contains("has to be a whole number"), "{text}");
	least("free_disk_gb = 0");
	let (code, text) = done(&mut yard.there("true", &[]));
	assert_eq!(code, 0, "{text}");
	let (_, text) = done(&mut yard.foreman(&yard.tree, &["computer"]));
	assert!(text.contains(" free on its disk"), "{text}");
}

/// Where the person set it, each worktree has a folder of its own there, so that
/// none undoes what another built, and the person deletes one when it is of no
/// use any more.
#[test]
fn a_worktree_has_a_folder_of_its_own_there() {
	let yard = Yard::new();
	let own = yard.home().join(".claude/foreman.toml");
	let set = fs::read_to_string(&own).expect("it reads");
	let (code, text) = done(&mut yard.there("echo shared > built", &[]));
	assert_eq!(code, 0, "{text}");
	fs::write(&own, format!("{set}worktree_folders = true\n"))
		.expect("it is written");
	let other = yard.ground.worktree("other");
	commit(&other, ".gitignore", "built\n");
	commit(&yard.tree, ".gitignore", "built\n");
	let run = |tree: &Path, line: &str| {
		let words = ["run", "--anyway", "--piece", "W-01", "--as", "system"];
		let mut words = words.to_vec();
		words.extend(["--on", "pc", "--bring", "built", "--", "sh", "-c"]);
		words.push(line);
		done(&mut yard.foreman(tree, &words))
	};
	let build = "test ! -e built && pwd > built";
	for tree in [&yard.tree, &other, &yard.ground.root] {
		let (code, text) = run(tree, build);
		assert_eq!(code, 0, "{text}");
		assert!(text.contains("/built"), "{text}");
	}
	// Each finds its own again, and brings that.
	let (code, text) = run(&yard.tree, "grep -q side built");
	assert_eq!(code, 0, "{text}");
	assert!(!text.contains("was not brought"), "{text}");
	let folders = || {
		let all = fs::read_dir(yard.mark("own/code")).expect("it reads");
		let names = all.flatten().map(|it| it.file_name());
		let mut names: Vec<String> =
			names.filter_map(|it| it.into_string().ok()).collect();
		names.sort();
		names
	};
	let all = folders();
	assert_eq!(all.len(), 3, "{all:?}");
	let its = all
		.iter()
		.find(|it| it.contains("-treeside-"))
		.expect("one is");

	git(
		&yard.ground.root,
		&["worktree", "remove", "--force", "tree other"],
	);
	let clean = ["computer", "clean", "pc"];
	let (code, text) = done(&mut yard.foreman(&yard.tree, &clean));
	assert_eq!(code, 0, "{text}");
	for name in &all {
		assert!(text.contains(name.as_str()), "{text}");
	}
	assert_eq!(text.matches("which is gone here").count(), 1, "{text}");
	assert!(!text.contains("no folder that foreman knows"), "{text}");
	let one = ["computer", "clean", "pc", its];
	let (code, text) = done(&mut yard.foreman(&yard.tree, &one));
	assert_eq!(code, 1, "{text}");
	assert!(text.contains("only the person says yes to that"), "{text}");
	let text = in_terminal(&yard, &one, "no");
	assert!(text.contains("Left as it is"), "{text}");
	assert_eq!(folders(), all);
	let text = in_terminal(&yard, &["computer", "clean", "pc", "x"], "y");
	assert!(text.contains("no folder x on pc"), "{text}");

	// Not while a job is in it.
	let line = format!(
		"touch {}; while [ ! -e {} ]; do sleep 0.1; done",
		yard.mark("began").display(),
		yard.mark("go").display()
	);
	let child = yard.there(&line, &[]).spawn().expect("it starts");
	until("it began", || yard.mark("began").exists());
	let text = in_terminal(&yard, &one, "y");
	assert!(text.contains("still, or waits"), "{text}");
	assert_eq!(folders(), all);
	fs::write(yard.mark("go"), "").expect("it is written");
	let (code, text) = ends(child);
	assert_eq!(code, 0, "{text}");
	let text = in_terminal(&yard, &one, "y");
	assert!(text.contains("Deleted."), "{text}");
	assert_eq!(folders().len(), 2);
	// The next job makes it anew.
	let (code, text) = run(&yard.tree, build);
	assert_eq!(code, 0, "{text}");
	assert_eq!(folders(), all);
}

/// What stands for a container's command: it has a program elsewhere do the
/// work, which is no child of it, and ends that only when it is asked to.
const BOX: &str = "#!/bin/sh
cd 'FAR/box' || exit 9
what=$1 id=$2
if [ \"$what\" = kill ]; then
	[ -e \"$id.pid\" ] || exit 1
	pid=$(cat \"$id.pid\")
	pkill -P \"$pid\"; kill \"$pid\"
	echo \"$id\" >> killed
	exit
fi
printf '%s' \"$3\" > \"$id.folder\"
echo \"$4 $5\" >> limits
echo \"$id\" >> names
shift 5
{
	printf 'exec env IN_BOX=yes'
	for word; do
		printf \" '%s'\" \"$(printf '%s' \"$word\" | sed \"s/'/'\\\\\\\\''/g\")\"
	done
} > \"$id.args\"
: > \"$id.job\"
while [ ! -e \"$id.exit\" ]; do sleep 0.05; done
cat \"$id.out\"
code=$(cat \"$id.exit\")
rm -f \"$id\".*
exit \"$code\"
";

/// The program that does it.
const BOXES: &str = "cd 'FAR/box' || exit 9
while [ -d 'FAR/box' ] && [ ! -e over ]; do
	for job in *.job; do
		[ -e \"$job\" ] || continue
		id=${job%.job}
		rm \"$job\"
		(
			dir=$PWD
			cd \"$(cat \"$id.folder\")\" || exit
			sh \"$dir/$id.args\" > \"$dir/$id.out\" 2>&1 &
			echo $! > \"$dir/$id.pid\"
			wait $!
			code=$?
			rm -f \"$dir/$id.pid\"
			echo $code > \"$dir/$id.exit\"
		) &
	done
	sleep 0.05
done
";

/// Where the person set that, each command runs within another one, such as a
/// container's, and what goes on in that is ended with the job.
#[test]
fn a_job_runs_there_in_what_the_person_set() {
	let yard = Yard::new();
	let place = yard.far.path().to_str().expect("it is text");
	fs::create_dir(yard.mark("box")).expect("it is made");
	let program = yard.mark("box/box");
	fs::write(&program, BOX.replace("FAR", place)).expect("it is written");
	fs::set_permissions(&program, fs::Permissions::from_mode(0o755))
		.expect("it may be run");
	let mut boxes = Command::new("sh")
		.args(["-c", &BOXES.replace("FAR", place)])
		.stdout(Stdio::null())
		.stderr(Stdio::null())
		.spawn()
		.expect("it starts");
	let own = yard.home().join(".claude/foreman.toml");
	let set = fs::read_to_string(&own).expect("it reads");
	let program = program.display();
	fs::write(
		&own,
		format!(
			"{set}run_in = [\"{program}\", \"run\", \"{{id}}\", \
			 \"{{folder}}\", \"{{gb}}\", \"{{cores}}\"]\n\
			 stop_with = [\"{program}\", \"kill\", \"{{id}}\"]\n"
		),
	)
	.expect("it is written");
	let words = ["--gb", "3", "--cores", "2"];
	let line = "echo \"in a box: $IN_BOX\"; cat a.txt; exit 4";
	let (code, text) = done(&mut yard.there(line, &words));
	assert_eq!(code, 4, "{text}");
	assert!(
		yard.log(0).contains("in a box: yes\na\n"),
		"{}",
		yard.log(0)
	);
	let limits = fs::read_to_string(yard.mark("box/limits")).expect("reads");
	assert_eq!(limits, "3 2\n");
	// Without a word on it, by what a job is reckoned with, and not by what the
	// container's own command held the last time.
	let list = yard.ground.folder.join("list");
	fs::write(&list, "echo $IN_BOX > one\ncat one\n").expect("written");
	let list = list.to_str().expect("it is text");
	let each = ["run", "--as", "system", "--on", "pc", "--each", list];
	let (code, text) = done(&mut yard.foreman(&yard.tree, &each));
	assert_eq!(code, 0, "{text}");
	assert!(yard.log(1).contains("cat one\nyes\n"), "{}", yard.log(1));
	let limits = fs::read_to_string(yard.mark("box/limits")).expect("reads");
	assert!(limits.lines().skip(1).all(|it| it.starts_with("8 ")));
	// Each command's box has a name of its own.
	let names = fs::read_to_string(yard.mark("box/names")).expect("reads");
	let each: std::collections::BTreeSet<&str> = names.lines().collect();
	assert_eq!((each.len(), names.lines().count()), (3, 3), "{names}");
	let page = yard.tool("state", json!({}));
	assert!(page.contains("within the person's"), "{page}");

	// One that is stopped goes on nowhere, nor one whose runner is gone.
	let beats = |name: &str| {
		let beat = yard.mark(name);
		format!("while :; do echo x >> {}; sleep 0.1; done", beat.display())
	};
	let is_still = |name: &str| {
		let size = || fs::metadata(yard.mark(name)).map_or(0, |it| it.len());
		let before = size();
		thread::sleep(Duration::from_millis(600));
		size() == before
	};
	let child = yard.there(&beats("one"), &[]).spawn().expect("it starts");
	until("it began", || yard.mark("one").exists());
	assert!(!is_still("one"));
	yard.stop(3);
	let (code, text) = ends(child);
	assert_eq!(code, 143, "{text}");
	assert!(is_still("one"), "it goes on in its box");
	let child = yard.there(&beats("two"), &[]).spawn().expect("it starts");
	until("it began", || yard.mark("two").exists());
	let runner: String = yard
		.far_record()
		.query_row(
			"SELECT runner FROM jobs WHERE ended_at IS NULL",
			[],
			|row| row.get(0),
		)
		.expect("it has one");
	let pid = runner.split(':').next().expect("it begins with that");
	let killed = Command::new("kill").args(["-9", pid]).status();
	assert!(killed.expect("it runs").success());
	until("it is ended by the guard", || is_still("two"));
	let _ = ends(child);
	fs::write(yard.mark("box/over"), "").expect("it is written");
	boxes.wait().expect("it ends");
}

/// What the person wrote and foreman does not understand may be what they meant
/// to put around each job, so none goes there without it, nor here instead.
#[test]
fn no_job_goes_where_the_settings_are_not_right() {
	let yard = Yard::new();
	let own = yard.home().join(".claude/foreman.toml");
	let set = fs::read_to_string(&own).expect("it reads");
	for (more, why) in [
		("run_in = \"box run\"", "run_in has to be a list of texts"),
		("run-in = [\"box\"]", "there is no computers.pc.run-in"),
		("free_disk_gb", "is not understood, near line"),
	] {
		fs::write(&own, format!("{set}{more}\n")).expect("it is written");
		let (code, text) = done(&mut yard.there("true", &[]));
		assert_eq!(code, 2, "{more}: {text}");
		let text: Vec<&str> = text.split_whitespace().collect();
		assert!(text.join(" ").contains(why), "{more}: {text:?}");
	}
	// Nor where the whole of a computer is not understood, or stands in the
	// project's folder.
	for wrong in ["[[computers.pc]]", "[computer.pc]", "[computers.\"p c\"]"] {
		let set = set.replace("[computers.pc]", wrong);
		fs::write(&own, set).expect("it is written");
		let (code, text) = done(&mut yard.there("true", &[]));
		assert_eq!(code, 2, "{wrong}: {text}");
		assert!(text.contains("foreman knows no computer pc"), "{text}");
	}
	fs::write(&own, &set).expect("it is written");
	let folder = yard.ground.root.join(".claude");
	fs::create_dir_all(&folder).expect("it is made");
	let local = folder.join("foreman.local.toml");
	fs::write(&local, "[computers.pc]\nrun_in = [\"box\"]\n")
		.expect("it is written");
	let (code, text) = done(&mut yard.there("true", &[]));
	assert_eq!(code, 2, "{text}");
	assert!(text.contains("a project may not name"), "{text}");
	fs::remove_file(&local).expect("it is deleted");
	assert!(yard.jobs().is_empty());
	assert!(!yard.mark("own/code").exists(), "nothing was sent");
	// A mere name is one that the person gave to no computer, and it is said
	// where the job runs.
	let words = ["run", "--piece", "W-01", "--as", "system", "--on", "mac"];
	let mut words = words.to_vec();
	words.extend(["--", "true"]);
	let (code, text) = done(&mut yard.foreman(&yard.tree, &words));
	assert_eq!(code, 0, "{text}");
	assert!(
		text.contains("no computer mac, so this runs here"),
		"{text}"
	);
}

/// A foreman there that is older does what it can, and what it does not know is
/// not left out without a word.
#[test]
fn an_older_foreman_there_is_told_nothing_that_it_would_leave_out() {
	let yard = Yard::new();
	let own = yard.home().join(".claude/foreman.toml");
	// It says of itself what one before 0.10.0 did.
	let real = yard.mark("own/foreman");
	let older = yard.mark("older");
	let script = format!(
		"#!/bin/sh\n[ $# = 1 ] || exec '{0}' \"$@\"\n'{0}' \"$@\" | \
		 while IFS= read -r line; do printf '%s\\n' \"$line\" | \
		 sed 's/,\"has_wraps\":true//; s/,\"code\":\"[^\"]*\"//'; done\n",
		real.display()
	);
	fs::write(&older, script).expect("it is written");
	fs::set_permissions(&older, fs::Permissions::from_mode(0o755))
		.expect("it may be run");
	let set = fs::read_to_string(&own).expect("it reads");
	let set = set.replace(
		real.to_str().expect("it is text"),
		older.to_str().expect("it is text"),
	);
	fs::write(&own, &set).expect("it is written");
	let line = "echo x > built";
	let (code, text) = done(&mut yard.there(line, &["--bring", "built"]));
	assert_eq!(code, 0, "{text}");
	assert!(!text.contains("was not brought"), "{text}");
	for (more, what) in [
		("low_priority = true", "low_priority"),
		("worktree_folders = true", "worktree_folders"),
		("stop_with = [\"true\"]", "stop_with"),
		("run_in = [\"env\"]", "run_in"),
		("", "free_disk_gb"),
	] {
		let set = if more.is_empty() {
			set.replace("free_disk_gb = 0", "free_disk_gb = 1")
		} else {
			format!("{set}{more}\n")
		};
		fs::write(&own, set).expect("it is written");
		let (code, text) = done(&mut yard.there("true", &[]));
		assert_ne!(code, 0, "{what}: {text}");
		let text: Vec<&str> = text.split_whitespace().collect();
		let told = format!("which does not know {what}, as set");
		assert!(text.join(" ").contains(&told), "{text:?}");
	}
	fs::write(&own, &set).expect("it is written");
	let clean = ["computer", "clean", "pc"];
	let (code, text) = done(&mut yard.foreman(&yard.tree, &clean));
	assert_ne!(code, 0, "{text}");
	assert!(text.contains("cannot list its folders"), "{text}");
}

/// Jobs give way there to all else where the person set that.
#[test]
fn a_job_has_a_low_priority_there() {
	let yard = Yard::new();
	let own = yard.home().join(".claude/foreman.toml");
	let set = fs::read_to_string(&own).expect("it reads");
	let nice = || {
		let line = "sh -c 'ps -o nice= -p $$'";
		let (code, text) = done(&mut yard.there(line, &[]));
		assert_eq!(code, 0, "{text}");
		let log = yard.log(yard.jobs().len() - 1);
		let last = log.lines().last().expect("it says something");
		last.trim().parse::<i32>().expect("it is a number")
	};
	let before = nice();
	fs::write(&own, format!("{set}low_priority = true\n")).expect("written");
	// It goes no lower than 19. The program nice goes to 20 on macOS, so where
	// these tests run with that already, it stays as it is.
	assert_eq!(nice(), (before + 10).min(19).max(before));
}

/// Another computer can be tried without a piece, for nothing that counts.
#[test]
fn a_computer_is_tried_without_a_piece() {
	let yard = Yard::new();
	let run = |words: &[&str]| {
		let mut all = vec!["run"];
		all.extend(words);
		all.extend(["--", "sh", "-c", "cat a.txt; exit 6"]);
		done(&mut yard.foreman(&yard.tree, &all))
	};
	let (code, text) = run(&["--try", "--on", "pc"]);
	assert_eq!(code, 6, "{text}");
	assert!(text.contains("a try, for no piece on pc is done"), "{text}");
	assert!(yard.log(0).contains("a\n"), "{}", yard.log(0));
	let page = yard.tool("state", json!({}));
	assert!(!page.contains("a try"), "{page}");
	// Whoever ordered it takes it back, and no other session.
	let words = ["run", "--try", "--on", "pc", "--", "sleep", "60"];
	let child = yard
		.foreman(&yard.tree, &words)
		.env("CLAUDE_CODE_SESSION_ID", "two")
		.spawn()
		.expect("it starts");
	until("it runs there", || {
		yard.jobs().get(1).is_some_and(|it| it.began_at.is_some())
	});
	// Of the same command in line a session hears only what it could stop.
	let same: Vec<_> = ["one", "three", "three"]
		.into_iter()
		.zip(3_usize..)
		.map(|(session, count)| {
			let child = yard
				.foreman(&yard.tree, &words)
				.env("CLAUDE_CODE_SESSION_ID", session)
				.spawn()
				.expect("it starts");
			until("it waits", || yard.jobs().len() == count);
			child
		})
		.collect();
	for (session, ids) in [("one", &["3"][..]), ("three", &["4", "5"])] {
		let words = [&["stop"], ids].concat();
		let mut stop = yard.foreman(&yard.tree, &words);
		let (code, text) = done(stop.env("CLAUDE_CODE_SESSION_ID", session));
		assert_eq!(code, 0, "{text}");
	}
	let texts: Vec<String> = same.into_iter().map(|it| ends(it).1).collect();
	assert!(!texts[0].contains("in line already"), "{}", texts[0]);
	assert!(!texts[1].contains("in line already"), "{}", texts[1]);
	assert!(
		texts[2].contains("1 job in line already: 4."),
		"{}",
		texts[2]
	);
	let stop = |session| {
		let mut stop = yard.foreman(&yard.tree, &["stop", "2"]);
		done(stop.env("CLAUDE_CODE_SESSION_ID", session))
	};
	let (code, text) = stop("one");
	assert_ne!(code, 0, "{text}");
	assert!(text.contains("another session's work"), "{text}");
	let (code, text) = stop("two");
	assert_eq!(code, 0, "{text}");
	assert_eq!(ends(child).0, 143);
	for wrong in [
		&["--try"][..],
		&["--try", "--on", "elsewhere"],
		&["--try", "--on", "pc", "--piece", "W-01"],
	] {
		let (code, text) = run(wrong);
		assert_eq!(code, 2, "{text}");
		assert!(text.contains("--try is for"), "{text}");
	}
}

/// A job for no piece goes there and comes back too, also where its runner here
/// was gone meanwhile.
#[test]
fn a_job_for_no_piece_runs_there_and_is_found_again() {
	let yard = Yard::new();
	let root = yard.ground.root.clone();
	let line = format!(
		"touch {}; while [ ! -e {} ]; do sleep 0.1; done; cat first.txt",
		yard.mark("began").display(),
		yard.mark("go").display()
	);
	let words = [
		"run", "--as", "build", "--on", "pc", "--", "sh", "-c", &line,
	];
	let mut child = yard.foreman(&root, &words).spawn().expect("it starts");
	until("it began", || yard.mark("began").exists());
	let runner = yard.jobs()[0].runner.clone().expect("it has one");
	let watcher = child.id().to_string();
	let pid = runner.split(':').next().expect("it is a number");
	for words in [["-STOP", &watcher], ["-9", pid], ["-9", &watcher]] {
		let sent = Command::new("kill").args(words).status();
		assert!(sent.is_ok_and(|it| it.success()));
	}
	child.wait().expect("it ends");
	let wait = yard.foreman(&root, &["wait", "1"]).spawn().expect("starts");
	until("another runner has it", || {
		yard.jobs()[0].runner.as_ref() != Some(&runner)
	});
	fs::write(yard.mark("go"), "").expect("it is written");
	let (code, text) = ends(wait);
	assert_eq!(code, 0, "{text}");
	assert!(text.contains("foreman: build on pc passed"), "{text}");
	let job = &yard.jobs()[0];
	assert_eq!((&job.subject, job.exit), (&None, Some(0)), "{job:?}");
	assert!(yard.log(0).ends_with("1\n"), "{}", yard.log(0));
	// What it is for is told there in words.
	let of: String = yard
		.far_record()
		.query_row("SELECT wave FROM jobs", [], |row| row.get(0))
		.expect("it reads");
	assert_eq!(of, "no piece");
}

/// Several commands are one job there, and those that failed are named.
#[test]
fn a_list_of_commands_runs_there() {
	let yard = Yard::new();
	let list = yard.ground.folder.join("list");
	let lines = "echo of the first\necho no; false\ncat a.txt\n";
	fs::write(&list, lines).expect("written");
	let list = list.to_str().expect("it is text");
	let (code, text) = done(&mut yard.foreman(
		&yard.tree,
		&["run", "--as", "system", "--on", "pc", "--each", list],
	));
	assert_eq!(code, 1, "{text}");
	assert!(text.contains("failed: echo no; false (exit 1)"), "{text}");
	assert!(text.contains("2 of 3 passed"), "{text}");
	assert_eq!(yard.jobs()[0].steps, 3);
	// What one printed stays whole when the next is named.
	let log = yard.log(0);
	let whole = "== echo of the first\nof the first\n\n== echo no; false\nno\n\n\
	             == cat a.txt\na\n";
	assert!(log.contains(whole), "{log}");
}

/// What a job leaves there is brought beside its log, and nothing from outside
/// of the project's folder.
#[test]
fn what_a_job_leaves_is_brought_back() {
	let yard = Yard::new();
	let line = format!(
		"mkdir -p out/deep; seq 1 100000 > out/deep/long.txt; : > out/empty; \
		 echo secret > {0}; ln -s {0} out-link; exit 4",
		yard.mark("secret").display()
	);
	let mut words = vec!["--bring", "out", "--bring", "out-link"];
	words.extend(["--bring", "none.txt"]);
	let (code, text) = done(&mut yard.there(&line, &words));
	assert_eq!(code, 4, "{text}");
	let into = yard.home().join(".claude/foreman/logs/1-files");
	assert!(text.contains(&format!("out in {}", into.join("out").display())));
	let long = fs::read_to_string(into.join("out/deep/long.txt"));
	assert_eq!(long.expect("it is there").lines().count(), 100_000);
	assert!(into.join("out/empty").exists());
	assert!(text.contains("out-link was not brought: that leads out"));
	assert!(text.contains("none.txt was not brought"), "{text}");
	assert!(!into.join("out-link").exists());
	for wrong in ["../x", "/etc/passwd", "a\\b", ""] {
		let (code, text) = done(&mut yard.there("true", &["--bring", wrong]));
		assert_eq!(code, 2, "{wrong}: {text}");
	}
}

/// One that is not set up whole runs nothing. That a project names one makes no
/// computer of it.
#[test]
fn only_the_person_names_a_computer() {
	let yard = Yard::new();
	let own = yard.home().join(".claude/foreman.toml");
	let set = fs::read_to_string(&own).expect("it reads");
	fs::write(&own, format!("{ALONE}\n[computers.pc]\nssh = \"pc\"\n"))
		.expect("it is written");
	let (code, text) = done(&mut yard.there("true", &[]));
	assert_eq!(code, 2, "{text}");
	assert!(text.contains("pc is not set up whole"), "{text}");
	fs::write(&own, ALONE).expect("it is written");
	fs::create_dir_all(yard.ground.root.join(".claude")).expect("made");
	fs::write(yard.ground.root.join(".claude/foreman.toml"), &set)
		.expect("it is written");
	// The name is a mere word then, and the command runs here.
	let (code, text) = done(&mut yard.there("exit 5", &[]));
	assert_eq!(code, 5, "{text}");
	assert!(text.contains("on which code is not known"), "{text}");
	assert!(!yard.mark("lines").exists(), "nobody connected");
	let (_, text) = done(&mut yard.foreman(&yard.ground.root, &["settings"]));
	assert!(text.contains("a project may not name computers"), "{text}");
}

/// One computer has two lines of jobs where it is added under two names, each
/// with a folder of its own there, and one is taken away without the other.
#[test]
fn a_computer_of_two_names_has_two_lines_of_jobs() {
	let yard = Yard::new();
	let own = yard.home().join(".claude/foreman.toml");
	let program = env!("CARGO_BIN_EXE_foreman");
	let mut add = vec!["computer", "add", "small", "pc", "--folder", "small"];
	add.extend(["--program", program]);
	let text = in_terminal(&yard, &add, "y");
	assert!(text.contains("small answers: "), "{text}");
	let set = fs::read_to_string(&own).expect("it reads");
	fs::write(&own, format!("{}\nfree_disk_gb = 0\n", set.trim_end()))
		.expect("it is written");
	// What else runs here must not decide how this goes.
	let there = yard.mark("home/small");
	fs::create_dir(there.join(".claude")).expect("it is made");
	fs::write(there.join(".claude/foreman.toml"), ALONE).expect("written");

	let on = |name: &str, line: &str| {
		let words = ["run", "--piece", "W-01", "--as", "system", "--on", name];
		let mut words = words.to_vec();
		words.extend(["--gb", "1", "--cores", "1", "--", "sh", "-c", line]);
		yard.foreman(&yard.tree, &words)
	};
	// Each ends only once the other has begun.
	let line = |own: &str, other: &str| {
		let [own, other] = [own, other].map(|it| yard.mark(it));
		format!(
			"touch {}; i=0; while [ ! -e {} ]; do sleep 0.1; i=$((i+1)); \
			 [ $i -lt 600 ] || exit 9; done",
			own.display(),
			other.display()
		)
	};
	let one = on("pc", &line("one", "two")).spawn().expect("it starts");
	let two = on("small", &line("two", "one")).spawn().expect("it starts");
	for child in [one, two] {
		let (code, text) = ends(child);
		assert_eq!(code, 0, "{text}");
	}

	let text = in_terminal(&yard, &["computer", "remove", "small"], "y");
	assert!(text.contains("small is not used any more"), "{text}");
	assert!(!there.join("foreman").exists() && !there.join("code").exists());
	let (code, text) = done(&mut on("pc", "cat a.txt"));
	assert_eq!(code, 0, "{text}");
}

/// Does something in a terminal, where the person says this, and gives what
/// was shown.
fn in_terminal(yard: &Yard, words: &[&str], says: &str) -> String {
	use portable_pty::{CommandBuilder, PtySize, native_pty_system};
	use std::io::{Read, Write};
	let size = PtySize {
		rows: 50,
		cols: 100,
		..PtySize::default()
	};
	let pair = native_pty_system().openpty(size).expect("it opens");
	let mut command = CommandBuilder::new(env!("CARGO_BIN_EXE_foreman"));
	command.args(words);
	command.cwd(&yard.tree);
	command.env("HOME", yard.home());
	command.env("FOREMAN_TEST_SSH", yard.mark("ssh"));
	command.env("FOREMAN_TEST_SFTP", yard.mark("sftp"));
	let mut child = pair.slave.spawn_command(command).expect("it starts");
	drop(pair.slave);
	let mut reader = pair.master.try_clone_reader().expect("it reads");
	let mut keys = pair.master.take_writer().expect("it is written to");
	writeln!(keys, "{says}").expect("it is written");
	let mut shown = Vec::new();
	let mut some = [0; 4096];
	while let Ok(count @ 1..) = reader.read(&mut some) {
		shown.extend_from_slice(&some[..count]);
	}
	child.wait().expect("it ends");
	String::from_utf8_lossy(&shown).into_owned()
}

/// The person puts foreman on another computer, a job runs there, and the
/// person takes it away again. An agent can do neither.
#[test]
fn a_computer_is_added_and_removed_by_the_person_alone() {
	let yard = Yard::new();
	let own = yard.home().join(".claude/foreman.toml");
	let before = format!("# Mine.\n{ALONE}");
	fs::write(&own, &before).expect("it is written");
	let program = env!("CARGO_BIN_EXE_foreman");
	let add = ["computer", "add", "pc", "pc", "--program", program];
	let home = yard.mark("home");
	let is_bare = || yard.is_home_bare();

	let (code, text) = done(&mut yard.foreman(&yard.tree, &add));
	assert_eq!(code, 1, "{text}");
	assert!(text.contains("only the person says yes to that"), "{text}");
	let text = in_terminal(&yard, &add, "no");
	assert!(text.contains("Left as it is"), "{text}");
	assert!(is_bare() && fs::read_to_string(&own).expect("reads") == before);

	let text = in_terminal(&yard, &add, "y");
	assert!(text.contains("pc answers: "), "{text}");
	let set = fs::read_to_string(&own).expect("it reads");
	assert!(set.starts_with(&before), "{set}");
	assert!(set.contains("[computers.pc]\nssh = \"pc\"\n"), "{set}");
	assert!(set.contains(".claude/foreman/there/foreman"), "{set}");
	let (code, text) = done(&mut yard.foreman(&yard.tree, &["computer"]));
	assert_eq!(code, 0, "{text}");
	assert!(text.contains("pc (pc): foreman "), "{text}");
	// However full the disk is; it goes with the rest at the end.
	let more = "free_disk_gb = 0\nworktree_folders = true";
	fs::write(&own, format!("{}\n{more}\n", set.trim_end()))
		.expect("it is written");
	// What else runs here must not decide how this goes.
	let there = home.join(".claude/foreman/there");
	fs::create_dir_all(there.join(".claude")).expect("it is made");
	fs::write(there.join(".claude/foreman.toml"), ALONE).expect("written");
	let (code, text) = done(&mut yard.there("cat a.txt; pwd", &[]));
	assert_eq!(code, 0, "{text}");
	assert!(yard.log(0).contains("/home/.claude/foreman/there/code/"));

	// That is not foreman's, and would stay.
	fs::remove_file(there.join(".claude/foreman.toml")).expect("it is there");
	let remove = ["computer", "remove", "pc"];
	let (code, _) = done(&mut yard.foreman(&yard.tree, &remove));
	assert_eq!(code, 1);
	let text = in_terminal(&yard, &remove, "y");
	assert!(text.contains("pc is not used any more"), "{text}");
	let text: Vec<&str> = text.split_whitespace().collect();
	assert!(text.join(" ").contains(".claude there go too"), "{text:?}");
	assert!(!there.exists(), "all of it is gone there");
	assert!(
		is_bare(),
		"the folders above it too, which held nothing else"
	);
	assert_eq!(fs::read_to_string(&own).expect("it reads"), before);
}

/// Another tool may have the name of foreman, and is not put aside for it.
#[test]
fn a_program_of_the_same_name_is_not_replaced() {
	let yard = Yard::new();
	fs::write(yard.home().join(".claude/foreman.toml"), ALONE)
		.expect("it is written");
	let program = env!("CARGO_BIN_EXE_foreman");
	let own = yard.mark("home").join("bin/Foreman");
	fs::create_dir_all(own.parent().expect("it is in one")).expect("made");
	fs::write(&own, "mine").expect("it is written");
	let add = ["computer", "add", "pc", "pc", "--program", program];
	let into = [&add[..], &["--folder", "bin"]].concat();
	let text = in_terminal(&yard, &into, "y");
	assert!(text.contains("holds Foreman already"), "{text}");
	assert_eq!(fs::read_to_string(&own).expect("it reads"), "mine");
}

/// What is not foreman's stays there, and does not keep the computer in the
/// settings; a program that is still there does.
#[test]
fn a_computer_is_removed_though_its_folder_holds_files_of_others() {
	let yard = Yard::new();
	let own = yard.home().join(".claude/foreman.toml");
	fs::write(&own, ALONE).expect("it is written");
	let program = env!("CARGO_BIN_EXE_foreman");
	let add = ["computer", "add", "pc", "pc", "--program", program];
	let text = in_terminal(&yard, &add, "y");
	assert!(text.contains("pc answers: "), "{text}");
	let set = fs::read_to_string(&own).expect("it reads");
	let there = yard.mark("home").join(".claude/foreman/there");
	fs::write(there.join("my notes.txt"), "mine").expect("it is written");
	fs::write(there.join("b.sh"), "mine").expect("it is written");
	// Folders of the names that foreman's have there, one of them a repository.
	let others = ["code/my-own-repo", "code/app-20261230", ".claude"];
	for folder in others {
		fs::create_dir_all(there.join(folder)).expect("it is made");
		fs::write(there.join(folder).join("a.txt"), "mine").expect("written");
	}
	git(&there.join(others[1]), &["init", "-q"]);

	// No file can be deleted from a folder that may not be changed.
	let may = |mode| {
		fs::set_permissions(&there, fs::Permissions::from_mode(mode))
			.expect("it is set");
	};
	let remove = ["computer", "remove", "pc"];
	may(0o555);
	let text = in_terminal(&yard, &remove, "y");
	may(0o755);
	assert!(!text.contains("not used any more"), "{text}");
	assert_eq!(fs::read_to_string(&own).expect("it reads"), set, "{text}");

	let text = in_terminal(&yard, &remove, "y");
	let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
	assert!(text.contains("Files that are not foreman's stay"), "{text}");
	assert!(text.contains("pc is not used any more"), "{text}");
	assert!(
		text.contains("still holds .claude, b.sh, code, my"),
		"{text}"
	);
	for folder in others {
		assert!(there.join(folder).join("a.txt").exists(), "{folder}");
	}
	assert!(!there.join(".claude/foreman").exists());
	assert!(!there.join("foreman").exists());
	assert!(there.join("my notes.txt").exists() && there.join("b.sh").exists());
	assert_eq!(fs::read_to_string(&own).expect("it reads"), ALONE);
}

/// Its runner here is gone, and it cannot be asked after any more, as when the
/// person took its computer out of the settings. Why it was to end is known all
/// the same, where somebody said so.
#[test]
fn a_job_there_that_is_taken_up_in_vain_keeps_why_it_was_stopped() {
	let yard = Yard::new();
	let mut store = yard.ground.store();
	let cases = [
		("NULL", "NULL", EndedBy::CutOff),
		("7", "'session'", EndedBy::Session),
		("7", "'low'", EndedBy::Low),
		("7", "NULL", EndedBy::Person),
	];
	for (id, (asked, by, kept)) in (1_i64..).zip(cases) {
		let write = store.write().expect("it writes");
		let insert = format!(
			"INSERT INTO jobs (id, project, piece, kind, command, folder, host,
				expects, is_alone, most_seconds, asked_at, began_at, runner,
				token, stop_asked_at, ended_by)
			 VALUES (?1, ?2, 1, 'system', 'x', '/', 'gone', 1, 0, 60, 1, 1,
				'999999999:1 x', 't', {asked}, {by})"
		);
		write
			.execute(&insert, rusqlite::params![id, yard.ground.project()])
			.expect("it is there");
		write.commit().expect("it is kept");
		let words = ["take-up", &id.to_string()];
		let (_, text) = done(&mut yard.foreman(&yard.tree, &words));
		assert!(text.contains("is not in your settings any more"), "{text}");
		let job = foreman::job::find(store.read(), id).expect("a job");
		assert!(job.ended_at.is_some(), "{job:?}");
		assert_eq!(job.ended_by, Some(kept), "{asked}, {by}");
	}
}
