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
	job::{Job, RanOn},
};
use serde_json::{Value, json};

/// The script in place of SSH. The last word is what the other computer's shell
/// is to run; git reads all that comes as its own, and the program is not to
/// mind a greeting.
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
			"{ALONE}\n[computers.pc]\nssh = \"pc\"\nprogram = \"{}\"\n",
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
		let _ = fs::remove_file(self.mark("lines"));
	}

	/// Lets them come about again.
	fn mend(&self) {
		let _ = fs::remove_file(self.mark("cut"));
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
	// Nothing was written into the home folder there.
	let home = fs::read_dir(yard.mark("home")).expect("it reads");
	assert_eq!(home.count(), 0);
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
		assert!(text.contains("stopped by the session"), "{text}");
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

/// Several commands are one job there, and those that failed are named.
#[test]
fn a_list_of_commands_runs_there() {
	let yard = Yard::new();
	let list = yard.ground.folder.join("list");
	fs::write(&list, "true\necho no; false\ncat a.txt\n").expect("written");
	let list = list.to_str().expect("it is text");
	let (code, text) = done(&mut yard.foreman(
		&yard.tree,
		&["run", "--as", "system", "--on", "pc", "--each", list],
	));
	assert_eq!(code, 1, "{text}");
	assert!(text.contains("failed: echo no; false (exit 1)"), "{text}");
	assert!(text.contains("2 of 3 passed"), "{text}");
	assert_eq!(yard.jobs()[0].steps, 3);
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
	let is_bare = || fs::read_dir(&home).expect("it reads").count() == 0;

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
	// What else runs here must not decide how this goes.
	let there = home.join(".claude/foreman/there");
	fs::create_dir_all(there.join(".claude")).expect("it is made");
	fs::write(there.join(".claude/foreman.toml"), ALONE).expect("written");
	let (code, text) = done(&mut yard.there("cat a.txt; pwd", &[]));
	assert_eq!(code, 0, "{text}");
	assert!(yard.log(0).contains("/home/.claude/foreman/there/code/"));

	let remove = ["computer", "remove", "pc"];
	let (code, _) = done(&mut yard.foreman(&yard.tree, &remove));
	assert_eq!(code, 1);
	let text = in_terminal(&yard, &remove, "y");
	assert!(text.contains("pc is not used any more"), "{text}");
	assert!(!there.exists(), "all of it is gone there");
	assert_eq!(fs::read_to_string(&own).expect("it reads"), before);
}
