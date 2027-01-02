//! The runner with real processes, some of which misbehave on purpose. Each of
//! those has a limit of its own besides, by which it ends itself.

mod common;

use std::{
	env, fs,
	io::{BufRead, BufReader, Read},
	path::{Path, PathBuf},
	process::{Child, Command, Output, Stdio},
	thread,
	time::{Duration, Instant},
};

use common::{Ground, commit, git};
use foreman::{
	ask,
	job::{EndedBy, Job, RanOn},
	runner::processes,
};
use serde_json::{Value, json};

/// What [`naughty`] is to do.
const ACT: &str = "FOREMAN_TEST_ACT";

/// The longest that anything here goes on by itself.
const LONGEST: Duration = Duration::from_secs(90);

/// No test, but the program that the others run: this very file, started with
/// what it is to do.
#[test]
#[ignore = "the other tests run it"]
fn naughty() {
	let Ok(act) = env::var(ACT) else {
		return;
	};
	let mut words = act.split(' ');
	let what = words.next().unwrap_or_default();
	let number = words.next().and_then(|it| it.parse().ok()).unwrap_or(0);
	let until = Instant::now() + LONGEST;
	match what {
		// Holds more and more, up to so many MB.
		"grow" => {
			let mut held: Vec<Vec<u8>> = Vec::new();
			while held.len() * 32 < number && Instant::now() < until {
				held.push(vec![7; 32 * 1024 * 1024]);
				thread::sleep(Duration::from_millis(30));
			}
			while Instant::now() < until {
				thread::sleep(Duration::from_millis(100));
			}
			assert!(held.iter().all(|it| it[0] == 7));
		}
		// Keeps so many cores busy for three seconds.
		"burn" => {
			let over = Instant::now() + Duration::from_secs(3);
			thread::scope(|scope| {
				for _ in 0..number {
					scope.spawn(|| {
						while Instant::now() < over {
							std::hint::spin_loop();
						}
					});
				}
			});
		}
		// Does nothing for so many seconds.
		"rest" => thread::sleep(Duration::from_secs(number as u64)),
		// Starts another that does the same with one less, and waits.
		"nest" => {
			let act = if number > 0 {
				format!("nest {}", number - 1)
			} else {
				"stay".into()
			};
			let mut child = myself(&act).spawn().expect("it starts");
			child.wait().expect("it ends");
		}
		// Prints its arguments' count, and fails with a code.
		"fail" => {
			for line in 0..60 {
				println!("line {line}");
			}
			std::process::exit(i32::try_from(number).unwrap_or(1));
		}
		_ => {
			while Instant::now() < until {
				thread::sleep(Duration::from_millis(50));
			}
		}
	}
}

/// The words that start [`naughty`].
fn naughty_words() -> Vec<String> {
	let own = env::current_exe().expect("this is a program");
	let own = own.to_str().expect("it is text").to_owned();
	let rest = ["--exact", "naughty", "--ignored", "--nocapture"];
	[vec![own], rest.map(str::to_owned).to_vec()].concat()
}

/// [`naughty`], about to do something.
fn myself(act: &str) -> Command {
	let words = naughty_words();
	let mut command = Command::new(&words[0]);
	command.args(&words[1..]).env(ACT, act);
	command
}

/// A project with a piece in a worktree, and a home.
struct Yard {
	/// The project.
	ground: Ground,
	/// The piece's worktree.
	tree: PathBuf,
}

impl Yard {
	/// One with a commit on its piece.
	fn new() -> Self {
		let ground = Ground::new();
		let tree = ground.worktree("side");
		commit(&tree, "a.txt", "a");
		let yard = Self { ground, tree };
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
		let said = said.expect("it is done");
		said["text"].as_str().expect("it is text").to_owned()
	}

	/// The runner, about to run something in a folder.
	fn runner(&self, folder: &Path, act: &str, words: &[&str]) -> Command {
		let mut command = Command::new(env!("CARGO_BIN_EXE_foreman"));
		command
			// These tests may run in a job of foreman's themselves.
			.env_remove("FOREMAN_JOB")
			// And be started by an agent, who may only watch for a while.
			.env_remove("CLAUDECODE")
			.env_remove("CLAUDE_CODE_SESSION_ID")
			.arg("run")
			.args(words)
			.current_dir(folder)
			.env("HOME", self.home())
			.env("USERPROFILE", self.home())
			.env(ACT, act)
			.stdin(Stdio::null())
			.stdout(Stdio::piped())
			.stderr(Stdio::piped());
		command
	}

	/// Has [`naughty`] do something for the piece, with these options.
	fn act(&self, act: &str, options: &[&str]) -> Command {
		let naughty = naughty_words();
		let mut words = vec!["--piece", "W-01"];
		words.extend(options);
		words.push("--");
		words.extend(naughty.iter().map(String::as_str));
		self.runner(&self.tree, act, &words)
	}

	/// The runner, asked for something by an agent.
	fn by_agent(&self, words: &[&str]) -> (i32, String) {
		let mut command = Command::new(env!("CARGO_BIN_EXE_foreman"));
		command
			.env_remove("FOREMAN_JOB")
			.env("CLAUDECODE", "1")
			.env("CLAUDE_CODE_SESSION_ID", "one")
			.env("HOME", self.home())
			.env("USERPROFILE", self.home())
			.current_dir(&self.tree)
			.args(words);
		done(&mut command)
	}

	/// The number of the process that runs a job, which is not the one that
	/// ordered it.
	fn runs(&self, job: usize) -> u32 {
		let runner = self.jobs()[job].runner.clone().expect("it has one");
		let pid = runner.split(':').next().and_then(|it| it.parse().ok());
		pid.expect("it is a number")
	}

	/// What the session is told when it is asked what is new.
	fn news(&self) -> String {
		let ask = |what: &str, more: Value| {
			let mut given = json!({"session": "one",
				"folder": self.ground.root});
			for (key, value) in more.as_object().expect("an object") {
				given[key] = value.clone();
			}
			foreman::ask::answer(&self.home(), what, &given).expect("told")
		};
		let told = ask("tick", json!({}));
		for one in told["over"].as_array().into_iter().flatten() {
			// Until it is said that the session has it, it comes again.
			assert_eq!(ask("tick", json!({}))["over"], told["over"]);
			ask("told", json!({"ids": one["ids"]}));
		}
		format!("{}{}", told["news"], told["over"])
	}

	/// The jobs there are, the first that came first.
	fn jobs(&self) -> Vec<Job> {
		let store = self.ground.store();
		let count: i64 = store
			.read()
			.query_row("SELECT COUNT(*) FROM jobs", [], |row| row.get(0))
			.expect("it counts");
		(1..=count)
			.map(|id| foreman::job::find(store.read(), id).expect("a job"))
			.collect()
	}

	/// Waits until the jobs are as they should be.
	fn until(&self, what: &str, is_so: impl Fn(&[Job]) -> bool) -> Vec<Job> {
		// On a slow computer a job takes half a minute to hold what it is to.
		let until = Instant::now() + Duration::from_secs(50);
		loop {
			let jobs = self.jobs();
			if is_so(&jobs) {
				return jobs;
			}
			assert!(Instant::now() < until, "never {what}: {jobs:#?}");
			thread::sleep(Duration::from_millis(50));
		}
	}

	/// Changes the record past the program.
	fn sql(&self, script: &str) {
		let mut store = self.ground.store();
		let write = store.write().expect("it writes");
		write.execute_batch(script).expect("it is done");
		write.commit().expect("it is kept");
	}
}

/// What a run printed.
fn said(output: &Output) -> String {
	let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
	text(&output.stdout) + &text(&output.stderr)
}

/// Starts a run and waits for its end.
fn done(command: &mut Command) -> (i32, String) {
	let output = command.output().expect("it runs");
	(output.status.code().unwrap_or(-1), said(&output))
}

/// How many processes of these tests' program do what this one test had one do.
/// So no other test may use the same words, or what it left counts here: those
/// after the number only tell them apart.
fn still_there(act: &str) -> usize {
	those_there(act).len()
}

/// What [`still_there`] counts, each with how long its processors worked: one
/// that never ran is told apart by that.
fn those_there(act: &str) -> Vec<String> {
	use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
	let mut system = System::new().expect("it tells of processes");
	system.refresh_processes_specifics(
		ProcessesToUpdate::All,
		true,
		ProcessRefreshKind::nothing()
			.with_environ(UpdateKind::Always)
			.with_cmd(UpdateKind::Always)
			.with_cpu()
			.without_tasks(),
	);
	let wanted = format!("{ACT}={act}");
	system
		.processes()
		.values()
		// The runner has the same words, after its own.
		.filter(|it| it.cmd().get(2).is_some_and(|word| word == "naughty"))
		.filter(|it| {
			it.environ().iter().any(|one| one.to_str() == Some(&wanted))
		})
		.map(|it| {
			format!(
				"{} of {:?}, {:?}, worked {} ms",
				it.pid(),
				it.parent(),
				it.status(),
				it.accumulated_cpu_time()
			)
		})
		.collect()
}

/// Waits until the job itself runs: it is in the record before it may begin.
fn begins(act: &str) {
	let until = Instant::now() + Duration::from_secs(15);
	while still_there(act) == 0 {
		assert!(Instant::now() < until, "it does not begin");
		thread::sleep(Duration::from_millis(50));
	}
}

/// Waits until none of these is left.
fn is_gone(act: &str) -> bool {
	let until = Instant::now() + Duration::from_secs(8);
	while Instant::now() < until {
		if still_there(act) == 0 {
			return true;
		}
		thread::sleep(Duration::from_millis(100));
	}
	false
}

#[test]
fn a_command_gets_its_words_as_they_are_and_gives_its_code_back() {
	let yard = Yard::new();
	let words = ["--piece", "W-1", "--as", "quick", "--", "git", "log"];
	let format = "--format=tformat:two words 'and' \"more\" $HOME ; *";
	let words = [&words[..], &["-1", format]].concat();
	let (code, text) = done(&mut yard.runner(&yard.tree, "", &words));
	assert_eq!(code, 0, "{text}");
	let lines: Vec<&str> = text.lines().collect();
	assert_eq!(lines.len(), 2, "{text}");
	assert!(text.contains("foreman: quick checks of W-01 passed"));
	// Which one it is, for whoever has several beside each other.
	assert!(lines.contains(&"foreman: job 1, quick checks, W-01."));
	let job = yard.jobs().remove(0);
	assert!(job.has_passed());
	let log = fs::read_to_string(job.log.as_ref().expect("a log"));
	assert_eq!(
		log.expect("it reads").trim(),
		"two words 'and' \"more\" $HOME ; *"
	);
	let RanOn::Known(code) = job.code else {
		panic!("its code is known: {:?}", job.code);
	};
	assert_eq!(code.tree, git(&yard.tree, &["rev-parse", "HEAD^{tree}"]));
	// And so the step is done, until the code changes.
	let page = yard.tool("state", json!({}));
	assert!(!page.contains("quick checks"), "{page}");
	commit(&yard.tree, "b.txt", "b");
	let page = yard.tool("state", json!({}));
	assert!(page.contains("quick checks older by 1 file"), "{page}");
}

#[test]
fn a_failure_shows_the_end_of_what_was_printed() {
	let yard = Yard::new();
	let (code, text) = done(&mut yard.act("fail 7", &["--as", "quick"]));
	assert_eq!(code, 7, "{text}");
	assert!(
		text.contains("line 59") && !text.contains("line 15\n"),
		"{text}"
	);
	assert!(text.contains("failed with exit code 7"), "{text}");
	assert!(
		yard.tool("state", json!({}))
			.contains("quick checks failed")
	);
	let words = ["--piece", "W-1", "--as", "build", "--", "no-such-program"];
	let (code, text) = done(&mut yard.runner(&yard.tree, "", &words));
	assert_eq!(code, 127, "{text}");
}

#[test]
fn what_is_asked_wrongly_is_refused_and_runs_nothing() {
	let yard = Yard::new();
	for (words, why) in [
		(&["--piece", "W-1", "--as", "break", "--", "x"][..], "--why"),
		(
			&["--piece", "W-9", "--as", "build", "--", "x"],
			"no piece W-09",
		),
		(
			&["--piece", "W-1", "--wave", "w", "--as", "build", "--", "x"],
			"not both",
		),
		(
			&["--piece", "W-1", "--as", "dance", "--", "x"],
			"--as build",
		),
		(&["--piece", "W-1", "--as", "build"], "after --"),
		(&["--piece", "W-1", "--as", "build", "x"], "no option x"),
		(
			&["--piece", "W-1", "--as", "build", "--gb", "0", "--", "x"],
			"--gb",
		),
		(
			&[
				"--piece", "W-1", "--as", "full", "--part", "docs", "--", "x",
			],
			"no part docs",
		),
	] {
		let (code, text) = done(&mut yard.runner(&yard.tree, "", words));
		assert_eq!(code, 2, "{words:?}: {text}");
		assert!(text.contains(why), "{words:?}: {text}");
	}
	let words = ["--piece", "W-1", "--as", "build", "--", "x"];
	let mut within = yard.runner(&yard.tree, "", &words);
	let (code, text) = done(within.env(processes::MARK, "1-a"));
	assert!(code == 2 && text.contains("within a job"), "{text}");
	assert!(yard.jobs().is_empty());
}

#[test]
fn a_job_that_grows_is_ended_at_its_limit() {
	let yard = Yard::new();
	let act = "grow 1600";
	fs::write(yard.tree.join("a.txt"), "the fault").expect("it is written");
	let options = ["--as", "break", "--why", "no bound", "--gb", "1"];
	let (code, text) = done(&mut yard.act(act, &options));
	assert_eq!(code, 137, "{text}");
	let job = yard.jobs().remove(0);
	assert_names_the_test(&job, &text);
	assert!(is_gone(act));
	let gb = 1 << 30;
	assert!(job.peak > gb && job.peak < gb + gb / 2, "{}", job.peak);
	assert_eq!(job.ended_by, Some(EndedBy::Memory));
	// Its folder may hold the fault until something else ran there.
	let page = yard.tool("state", json!({}));
	assert!(page.contains("may still hold a fault"), "{page}");
	let words = ["--piece", "W-1", "--as", "build", "--", "git", "status"];
	done(&mut yard.runner(&yard.tree, "", &words));
	let page = yard.tool("state", json!({}));
	assert!(!page.contains("may still hold a fault"), "{page}");
}

/// That what is said of a job which ended at a limit of memory names the test
/// program that held it, wherever that is read, and no build.
fn assert_names_the_test(job: &Job, text: &str) {
	let by = job.ended_by.expect("it did not end by itself");
	let how = job.how();
	let begin = format!("{}: runner-", by.words());
	assert!(how.starts_with(&begin) && how.contains(" held "), "{how}");
	assert!(!how.contains("build"), "{how}");
	let line = format!("foreman: {how}");
	assert!(text.lines().any(|it| it == line), "{line}\n{text}");
	let log = job.log.as_ref().expect("it has a log");
	let log = fs::read_to_string(log).expect("it is there");
	assert_eq!(log.lines().last(), Some(line.as_str()));
}

/// A build that is ended at a limit of memory has run no test, so nobody is to
/// take it for a fault that ran away. What is a build itself is not told to
/// have one before it, but a deliberate fault is, whichever limit it was.
#[test]
fn a_build_that_is_ended_for_its_memory_is_said_to_be_one() {
	let name = if cfg!(windows) { "rustc.exe" } else { "rustc" };
	let end = "; mostly compilers and linkers, so the build and no test, as it \
	           seems: fewer build jobs may help";
	let before = ", or an ordinary build before it";
	for (options, end) in [
		("--as break --why bound", format!("{end}{before}")),
		("--as build", end.to_owned()),
	] {
		let yard = Yard::new();
		share_one_gb(&yard);
		// This very program, by the name of a compiler.
		let compiler = yard.ground.folder.join(name);
		let own = env::current_exe().expect("this is a program");
		fs::copy(own, &compiler).expect("it is copied");
		let mut command = naughty_words();
		command[0] = compiler.to_str().expect("it is text").to_owned();
		let mut words = vec!["--piece", "W-01"];
		words.extend(options.split(' '));
		words.push("--");
		words.extend(command.iter().map(String::as_str));
		let run = &mut yard.runner(&yard.tree, "grow 1600", &words);
		let (code, text) = done(run);
		assert_eq!(code, 137, "{text}");
		let how = yard.jobs()[0].how();
		assert!(text.contains(&how), "{text}");
		let begin = format!("{}: {name} held ", EndedBy::Share.words());
		assert!(how.starts_with(&begin), "{how}");
		assert!(how.ends_with(&end), "{how}");
	}
}

/// A limit ends one of several commands, and the next one held nothing.
#[test]
fn only_the_command_that_held_the_memory_is_blamed_for_it() {
	let yard = Yard::new();
	let own = env::current_exe().expect("this is a program");
	let grows = format!("\"{}\" --exact naughty --ignored", own.display());
	fs::write(
		yard.ground.folder.join("faults.txt"),
		format!("{grows}\nexit 3\n"),
	)
	.expect("it is written");
	let options = "--piece W-01 --as break --why bound --gb 1 --each";
	let mut words: Vec<&str> = options.split(' ').collect();
	words.push("../faults.txt");
	let run = &mut yard.runner(&yard.tree, "grow 1600", &words);
	let (code, text) = done(run);
	assert_eq!(code, 1, "{text}");
	let failed: Vec<&str> = text
		.lines()
		.filter(|it| it.starts_with("failed: "))
		.collect();
	assert_eq!(failed.len(), 2, "{text}");
	let begin = format!("failed: {grows} (ended at its memory limit: runner-");
	assert!(failed[0].starts_with(&begin), "{text}");
	assert_eq!(failed[1], "failed: exit 3 (exit 3)");
	let said = "foreman: ended at its memory limit: ";
	assert_eq!(text.matches(said).count(), 1, "{text}");
	assert_eq!(
		yard.jobs()[0].how(),
		"something failed: see whether by what \
		was broken (exit 1)"
	);
}

#[test]
fn at_its_time_limit_all_that_a_job_started_is_ended() {
	let yard = Yard::new();
	yard.sql("SELECT 1");
	let act = "nest 2";
	let mut run = yard
		.act(act, &["--as", "build", "--minutes", "1"])
		.spawn()
		.expect("it starts");
	let jobs = yard.until("runs", |jobs| {
		jobs.first().is_some_and(|job| job.process.is_some())
	});
	assert!(jobs[0].began_at.is_some());
	let until = Instant::now() + Duration::from_secs(10);
	while still_there("stay") == 0 && Instant::now() < until {
		thread::sleep(Duration::from_millis(50));
	}
	// The person's stop takes the same way as a limit does.
	yard.sql("UPDATE jobs SET stop_asked_at = 1");
	assert_eq!(run.wait().expect("it ends").code(), Some(143));
	for act in ["nest 2", "nest 1", "nest 0"] {
		assert!(is_gone(act), "{act}");
	}
	assert_eq!(yard.jobs()[0].ended_by, Some(EndedBy::Person));
	// The session is told of it once.
	let tick = json!({"session": "one", "folder": yard.ground.root});
	let news = || {
		ask::answer(&yard.home(), "tick", &tick).expect("it asks")["news"]
			.to_string()
	};
	assert!(news().contains("The person stopped a job: build of W-01"));
	assert_eq!(news(), "[]");
}

/// Ends a process with no chance to do anything.
fn kill(child: &mut Child) {
	child.kill().expect("it is ended");
	child.wait().expect("it is gone");
}

#[test]
fn a_job_does_not_outlive_a_runner_that_was_killed() {
	let yard = Yard::new();
	let act = "stay killed";
	let mut run = yard
		.act(act, &["--as", "build"])
		.spawn()
		.expect("it starts");
	yard.until("runs", |jobs| {
		jobs.first().is_some_and(|job| job.process.is_some())
	});
	begins(act);
	signal("-KILL", yard.runs(0));
	// The guard does so at once, and who watched says it.
	assert!(is_gone(act));
	assert_eq!(run.wait().expect("it ends").code(), Some(143));
	assert_eq!(yard.jobs()[0].ended_by, Some(EndedBy::CutOff));
}

/// Nor whoever ordered it, unless it was let go: an agent that is stopped leaves
/// nothing running.
#[test]
fn a_job_does_not_outlive_who_watches_it() {
	let yard = Yard::new();
	let act = "stay watched";
	let mut run = yard
		.act(act, &["--as", "build"])
		.spawn()
		.expect("it starts");
	begins(act);
	kill(&mut run);
	assert!(is_gone(act));
	yard.until("is over", |jobs| jobs[0].ended_at.is_some());
	assert_eq!(yard.jobs()[0].ended_by, Some(EndedBy::CutOff));
}

#[cfg(unix)]
#[test]
fn a_runner_that_is_told_to_end_ends_its_job() {
	let yard = Yard::new();
	let act = "stay told";
	let mut run = yard
		.act(act, &["--as", "build"])
		.spawn()
		.expect("it starts");
	yard.until("runs", |jobs| {
		jobs.first().is_some_and(|job| job.process.is_some())
	});
	signal("-TERM", run.id());
	assert_eq!(run.wait().expect("it ends").code(), Some(143));
	assert!(is_gone(act));
	assert_eq!(yard.jobs()[0].ended_by, Some(EndedBy::CutOff));
}

/// Sends a process a signal; on Windows it is ended, whatever the signal.
fn signal(name: &str, pid: u32) {
	let pid = pid.to_string();
	let sent = if cfg!(windows) {
		Command::new("taskkill").args(["/F", "/PID", &pid]).status()
	} else {
		Command::new("kill").args([name, &pid]).status()
	};
	assert!(sent.expect("it runs").success());
}

/// What puts itself in the background would hold memory that nobody measures.
#[cfg(unix)]
#[test]
fn a_server_is_ended_with_its_job_unless_the_person_lets_it() {
	let yard = Yard::new();
	if Command::new("perl").arg("-v").output().is_err() {
		return;
	}
	// Its parent is still there when it is first looked at.
	let script = "use POSIX; if (!fork) { setsid; sleep 12; exit } sleep 1;";
	let words = |kind, more: &[&'static str]| {
		let mut words = vec!["--piece", "W-1", "--as", kind];
		words.extend(more);
		words.extend(["--", "perl", "-e", script]);
		words
	};
	let run = |words: &[&str]| done(&mut yard.runner(&yard.tree, "", words));
	let (code, text) = run(&words("build", &[]));
	assert_eq!(code, 0, "{text}");
	assert!(!text.contains("still runs"), "{text}");
	fs::write(
		yard.home().join(".claude/foreman.toml"),
		"[machine]\nwait_minutes = 0\nleaves_running = [\"perl\", \"perl5.34\"]\n",
	)
	.expect("it is written");
	let (_, text) = run(&words("build", &[]));
	assert!(
		text.contains("1 process it started still runs: perl"),
		"{text}"
	);
	// But never one of a job that breaks something.
	let (_, text) = run(&words("break", &["--why", "a server"]));
	assert!(!text.contains("still runs"), "{text}");
}

/// Two that fit in memory still wait for each other's cores.
#[test]
fn a_job_waits_until_the_cores_it_takes_are_free() {
	let yard = Yard::new();
	fs::create_dir_all(yard.home().join(".claude")).expect("it is made");
	let text = "[machine]\nwait_minutes = 0\ncores = 4\n";
	fs::write(yard.home().join(".claude/foreman.toml"), text)
		.expect("it is written");
	let mut one = yard
		.act(
			"stay cores",
			&["--as", "build", "--gb", "1", "--cores", "3"],
		)
		.spawn()
		.expect("it starts");
	yard.until("runs", |jobs| {
		jobs.first().is_some_and(|job| job.process.is_some())
	});
	let quick = |cores: &str| {
		let words = [
			"--piece", "W-1", "--as", "quick", "--gb", "1", "--cores", cores,
			"--", "git", "status",
		];
		yard.runner(&yard.tree, "", &words)
			.spawn()
			.expect("it starts")
	};
	let mut fits = quick("1");
	assert_eq!(fits.wait().expect("it ends").code(), Some(0));
	let mut waits = quick("2");
	yard.until("waits", |jobs| jobs.len() == 3);
	thread::sleep(Duration::from_millis(2500));
	assert_eq!(yard.jobs()[2].began_at, None);
	yard.sql("UPDATE jobs SET stop_asked_at = 1 WHERE id = 1");
	one.wait().expect("it ends");
	assert_eq!(waits.wait().expect("it ends").code(), Some(0));
}

/// It waits for what something else uses, says so without a name, and holds
/// nobody up.
#[test]
fn a_job_waits_while_the_computer_is_really_full() {
	let yard = Yard::new();
	// More than any computer has free, though foreman's share would allow it.
	let text = "[machine]\nwait_minutes = 9\nshare_gb = 200000\n";
	fs::write(yard.home().join(".claude/foreman.toml"), text)
		.expect("it is written");
	let run = |gb: &str| {
		let words = [
			"--piece", "W-1", "--as", "quick", "--gb", gb, "--", "git",
			"status",
		];
		let mut ran = yard.runner(&yard.tree, "", &words);
		ran.stderr(Stdio::piped()).stdout(Stdio::piped());
		ran.spawn().expect("it starts")
	};
	let large = run("100000");
	yard.until("waits for others", |jobs| {
		jobs.first().is_some_and(|job| job.busy.is_some())
	});
	assert_eq!(yard.jobs()[0].busy.as_deref(), Some("memory"));
	let small = run("1").wait_with_output().expect("it ends");
	assert_eq!(small.status.code(), Some(0), "{}", said(&small));
	let page = yard.tool("state", json!({}));
	let words = "for memory that other programs hold: needs 100000 GB";
	assert!(page.contains(words), "{page}");
	thread::sleep(Duration::from_millis(1500));
	assert_eq!(yard.jobs()[0].began_at, None);
	yard.sql("UPDATE jobs SET stop_asked_at = 1 WHERE id = 1");
	let large = large.wait_with_output().expect("it ends");
	assert!(said(&large).contains(words), "{}", said(&large));
}

/// While macOS calls memory critical and little is free, a job would be ended
/// for it, so none starts, also where none is to wait. With much free neither
/// is so. One that is ended tells nobody which programs hold memory, or how
/// much: that is the person's to see. A file stands for macOS.
#[cfg(target_os = "macos")]
#[test]
fn a_job_waits_while_it_would_be_ended_for_want_of_memory() {
	let yard = Yard::new();
	let text = "[machine]\nwait_minutes = 0\n";
	fs::write(yard.home().join(".claude/foreman.toml"), text)
		.expect("it is written");
	let level = yard.ground.folder.join("level");
	let says = |what: &str| fs::write(&level, what).expect("it is written");
	// Critical, and a tenth is free.
	says("4 10");
	let run = yard
		.act("grow 600", &["--as", "build", "--gb", "1"])
		.env("FOREMAN_TEST_LEVEL", &level)
		.spawn()
		.expect("it starts");
	yard.until("waits", |jobs| {
		jobs.first().is_some_and(|job| job.busy.is_some())
	});
	// Longer than the first look at the line.
	thread::sleep(Duration::from_millis(2500));
	assert_eq!(yard.jobs()[0].began_at, None);
	let words = "for memory to come free: macOS says that it is short";
	let page = yard.tool("state", json!({}));
	assert!(page.contains(words), "{page}");
	says("4 50");
	let jobs = yard.until("holds", |jobs| jobs[0].held > 400 << 20);
	assert_eq!(jobs[0].busy, None);
	// More than one look, each of which would end it.
	thread::sleep(Duration::from_millis(1500));
	assert_eq!(yard.jobs()[0].ended_by, None);
	says("4 10");
	let ran = run.wait_with_output().expect("it ends");
	let text = said(&ran);
	assert_eq!(ran.status.code(), Some(137), "{text}");
	assert!(text.contains(words), "{text}");
	assert!(!text.contains("began anyway"), "{text}");
	let job = &yard.jobs()[0];
	assert_eq!(job.ended_by, Some(EndedBy::Low));
	assert_eq!(job.how(), EndedBy::Low.words());
	// Right behind it comes what is told of every job, as how long it ran.
	let words = format!("{} · ", EndedBy::Low.words());
	assert!(text.contains(&words) && !text.contains(" held "), "{text}");
	let log = job.log.as_ref().expect("it has one");
	let log = fs::read_to_string(log).expect("it is there");
	assert!(!log.contains("foreman: "), "{log}");
}

/// A shortage is seen by every runner at the same moment, and only one job is to
/// end for it: the one that breaks something, though the other holds more.
#[cfg(target_os = "macos")]
#[test]
fn of_two_jobs_only_one_is_ended_for_want_of_memory() {
	let yard = Yard::new();
	let level = yard.ground.folder.join("level");
	let says = |what: &str| fs::write(&level, what).expect("it is written");
	// As usual, and half is free.
	says("1 50");
	let start = |act: &str, options: &[&str]| {
		yard.act(act, options)
			.env("FOREMAN_TEST_LEVEL", &level)
			.spawn()
			.expect("it starts")
	};
	let breaks = ["--as", "break", "--why", "a fault", "--gb", "1"];
	let mut build = start("grow 900", &["--as", "build", "--gb", "1"]);
	let mut fault = start("grow 601", &breaks);
	let holds = |jobs: &[Job]| {
		jobs.len() == 2 && jobs.iter().all(|job| job.held > 590 << 20)
	};
	yard.until("holds", holds);
	// Critical, and a tenth is free.
	says("4 10");
	assert_eq!(fault.wait().expect("it ends").code(), Some(137));
	// Many more looks, within the time that the computer has to recover.
	thread::sleep(Duration::from_secs(4));
	let jobs = yard.jobs();
	let is_fault = |job: &&Job| job.why.is_some();
	let ended = jobs.iter().find(is_fault).expect("it is there");
	assert_eq!(ended.ended_by, Some(EndedBy::Low));
	let other = jobs.iter().find(|job| !is_fault(job)).expect("it is there");
	assert_eq!((other.ended_at, other.stop_asked_at), (None, None));
	yard.sql("UPDATE jobs SET stop_asked_at = 1 WHERE ended_at IS NULL");
	assert_eq!(build.wait().expect("it ends").code(), Some(143));
}

/// Who is to end cannot be settled then, and waiting for it would let the
/// computer run full.
#[cfg(target_os = "macos")]
#[test]
fn a_job_is_ended_for_want_of_memory_though_the_record_is_out_of_reach() {
	let yard = Yard::new();
	let level = yard.ground.folder.join("level");
	let says = |what: &str| fs::write(&level, what).expect("it is written");
	says("1 50");
	let act = "grow 1501 low";
	let mut run = yard
		.act(act, &["--as", "build", "--gb", "1"])
		.env("FOREMAN_TEST_LEVEL", &level)
		.spawn()
		.expect("it starts");
	yard.until("holds", |jobs| {
		jobs.first().is_some_and(|job| job.held > 1100 << 20)
	});
	let mut store = yard.ground.store();
	let held = store.write().expect("it is held");
	says("4 10");
	let begun = Instant::now();
	while still_there(act) > 0 {
		// Long before it would end by itself.
		assert!(begun.elapsed() < Duration::from_secs(30));
		thread::sleep(Duration::from_millis(100));
	}
	drop(held);
	assert_eq!(run.wait().expect("it ends").code(), Some(137));
	assert_eq!(yard.jobs()[0].ended_by, Some(EndedBy::Low));
}

/// One that ends at its own limit anyway must not claim to be the one that ends
/// for want of memory: nobody else would be ended for ten seconds. Its first look
/// has to find both at once, and so comes only after the job has grown, which
/// takes a slow computer longer.
#[cfg(target_os = "macos")]
#[test]
fn a_job_that_ends_at_its_limit_makes_no_claim_in_a_shortage() {
	let has_grown = |slow: &str| {
		let yard = Yard::new();
		let level = yard.ground.folder.join("level");
		let says = |what: &str| fs::write(&level, what).expect("it is written");
		says("1 50");
		let breaks = ["--as", "break", "--why", "a fault", "--gb", "1"];
		let mut run = yard
			.act("grow 1501", &breaks)
			.env("FOREMAN_TEST_LEVEL", &level)
			.env("FOREMAN_TEST_SLOW", slow)
			.spawn()
			.expect("it starts");
		yard.until("begins", |jobs| {
			jobs.first().is_some_and(|job| job.began_at.is_some())
		});
		says("4 10");
		assert_eq!(run.wait().expect("it ends").code(), Some(137));
		let job = yard.jobs().remove(0);
		if job.peak <= 1 << 30 {
			return false;
		}
		assert_eq!(job.ended_by, Some(EndedBy::Memory));
		assert_eq!(job.stop_asked_at, None, "it made a claim");
		true
	};
	// Was it below its limit at that look, that shows nothing.
	assert!(
		["6000", "20000", "45000"].into_iter().any(has_grown),
		"it never grew enough"
	);
}

/// What a job used is what the same command is taken to need the next time.
#[test]
fn the_cores_that_a_job_had_are_measured() {
	let yard = Yard::new();
	let run = || {
		let ran = yard.act("burn 2", &["--as", "build"]).output();
		assert_eq!(ran.expect("it runs").status.code(), Some(0));
	};
	run();
	run();
	let jobs = yard.jobs();
	let (cpu, ran) = (jobs[0].cpu_ms, jobs[0].ran_ms);
	// A busy computer may give it less than it could use, and never more.
	assert!(cpu > 200 && cpu <= ran * 5 / 2, "{cpu} ms in {ran} ms");
	assert_eq!(jobs[0].cores, 0);
	assert_eq!(jobs[1].cores, foreman::line::cores_of(cpu, ran));
}

/// A shell line that starts 200 programs one after another, each busy for some
/// milliseconds and so mostly gone between two looks, and then prints what the
/// shell knows of their time.
#[cfg(unix)]
const MANY_SHORT: &str = "i=0; while [ $i -lt 200 ]; do sh -c 'n=0; \
	while [ $n -lt 8000 ]; do n=$((n+1)); done'; i=$((i+1)); done; times";

/// What each `times` in a log said, in milliseconds: the time of the shell's
/// own, and that of its children.
#[cfg(unix)]
fn times_in(log: &Path) -> Vec<(u64, u64)> {
	let both = |line: &str| {
		let mut words = line.split(' ').map(|word| {
			let (minutes, seconds) = word.strip_suffix('s')?.split_once('m')?;
			let minutes: f64 = minutes.parse().ok()?;
			let seconds: f64 = seconds.parse().ok()?;
			Some(Duration::from_secs_f64(minutes * 60.0 + seconds))
		});
		let (user, system) = (words.next()??, words.next()??);
		u64::try_from((user + system).as_millis()).ok()
	};
	let text = fs::read_to_string(log).expect("it is there");
	let lines: Vec<u64> = text.lines().filter_map(both).collect();
	let pairs = lines.as_chunks::<2>().0.iter();
	pairs.map(|&[own, children]| (own, children)).collect()
}

/// A program that comes and goes between two looks is in none of them, and a
/// job of many such, such as a test suite, would count with hardly a core.
#[cfg(unix)]
#[test]
fn programs_too_short_to_be_seen_count_with_the_cores_they_had() {
	let yard = Yard::new();
	let words = [
		"--piece", "W-01", "--as", "build", "--", "sh", "-c", MANY_SHORT,
	];
	let (code, text) = done(&mut yard.runner(&yard.tree, "", &words));
	assert_eq!(code, 0, "{text}");
	let jobs = yard.jobs();
	let said = times_in(Path::new(jobs[0].log.as_deref().expect("it has one")));
	let [(_, children)] = said[..] else {
		panic!("`times` was said once: {said:?}");
	};
	// Less would prove nothing. The shell's figure and not the time that
	// passed, since a busy computer gives a job less.
	assert!(children >= 500, "only {children} ms");
	let cpu = jobs[0].cpu_ms;
	assert!(cpu >= children * 9 / 10, "{cpu} ms of {children} ms");
}

/// Each command of a job has its time once: none is lost when the next begins,
/// and none counts twice.
#[cfg(unix)]
#[test]
fn two_commands_of_a_job_are_added_up_once() {
	let yard = Yard::new();
	let lines = format!("{MANY_SHORT}\n{MANY_SHORT}\n");
	fs::write(yard.ground.folder.join("two.txt"), lines).expect("written");
	let words = ["--piece", "W-01", "--as", "build", "--each", "../two.txt"];
	let (code, text) = done(&mut yard.runner(&yard.tree, "", &words));
	assert_eq!(code, 0, "{text}");
	let jobs = yard.jobs();
	let said = times_in(Path::new(jobs[0].log.as_deref().expect("it has one")));
	assert_eq!(said.len(), 2, "{said:?}");
	let children: u64 = said.iter().map(|it| it.1).sum();
	let all: u64 = said.iter().map(|it| it.0 + it.1).sum();
	let cpu = jobs[0].cpu_ms;
	assert!(cpu >= children * 9 / 10, "{cpu} ms of {children} ms");
	assert!(cpu <= all * 11 / 10, "{cpu} ms of {all} ms");
}

/// What was let go of is waited for by nobody, so the system never adds its
/// time to that of the command: only the looks have it.
#[cfg(unix)]
#[test]
fn a_program_that_nobody_waits_for_counts_with_the_cores_it_had() {
	const LET_GO: &str = "(sh -c 'n=0; while [ $n -lt 1000000 ]; do \
		n=$((n+1)); done; times; : > ../over' &); \
		while ! [ -e ../over ]; do sleep 0.1; done";
	let yard = Yard::new();
	let words = ["--piece", "W-01", "--as", "build", "--", "sh", "-c", LET_GO];
	let (code, text) = done(&mut yard.runner(&yard.tree, "", &words));
	assert_eq!(code, 0, "{text}");
	let jobs = yard.jobs();
	let said = times_in(Path::new(jobs[0].log.as_deref().expect("it has one")));
	let [(own, _)] = said[..] else {
		panic!("`times` was said once: {said:?}");
	};
	assert!(own >= 500, "only {own} ms");
	// What it did after the last look at it is in none.
	let cpu = jobs[0].cpu_ms;
	assert!(cpu >= own / 2, "{cpu} ms of {own} ms");
}

/// Writes the person's share of memory.
fn share(yard: &Yard, gb: u32) {
	fs::create_dir_all(yard.home().join(".claude")).expect("it is made");
	let text = format!("[machine]\nwait_minutes = 0\nshare_gb = {gb}\n");
	fs::write(yard.home().join(".claude/foreman.toml"), text)
		.expect("it is written");
}

#[test]
fn a_job_is_held_to_the_share_though_the_record_is_out_of_reach() {
	let yard = Yard::new();
	share(&yard, 1);
	let act = "grow 1501 share";
	let mut run = yard
		.act(act, &["--as", "build", "--gb", "1"])
		.spawn()
		.expect("it starts");
	yard.until("runs", |jobs| {
		jobs.first().is_some_and(|job| job.process.is_some())
	});
	let mut store = yard.ground.store();
	let held = store.write().expect("it is held");
	// Ended while nobody can write; what came of it is written after.
	let begun = Instant::now();
	while still_there(act) > 0 {
		// Before it would end by itself, however slow the computer is.
		assert!(begun.elapsed() < LONGEST - Duration::from_secs(3));
		thread::sleep(Duration::from_millis(100));
	}
	println!("ended after {:?}", begun.elapsed());
	drop(held);
	// That it was the runner that ended it, and for what.
	assert_eq!(run.wait().expect("it ends").code(), Some(137));
	assert_eq!(yard.jobs()[0].ended_by, Some(EndedBy::Share));
}

#[test]
fn nothing_runs_on_however_early_its_runner_is_killed() {
	let yard = Yard::new();
	let act = "stay early";
	for wait in [0, 5, 10, 20, 40, 80, 120, 200] {
		let mut run = yard
			.act(act, &["--as", "build"])
			.spawn()
			.expect("it starts");
		thread::sleep(Duration::from_millis(wait));
		kill(&mut run);
		assert!(
			is_gone(act),
			"killed after {wait} ms, and left: {:?}",
			those_there(act)
		);
		// The place in line that is kept would be taken by the next.
		yard.sql("UPDATE jobs SET ended_at = 1 WHERE ended_at IS NULL");
	}
}

/// The guard is ended too, and the next use of the program finds the job by
/// what the record has.
#[cfg(unix)]
#[test]
fn a_job_is_ended_by_the_record_where_its_guard_is_gone_as_well() {
	let yard = Yard::new();
	let act = "stay unguarded";
	fs::write(
		yard.tree.join("each.txt"),
		format!("true\n{}\n", naughty_words().join(" ")),
	)
	.expect("it is written");
	let words = ["--piece", "W-1", "--as", "build", "--each", "each.txt"];
	let mut run = yard
		.runner(&yard.tree, act, &words)
		.spawn()
		.expect("it starts");
	let until = Instant::now() + Duration::from_secs(10);
	while still_there(act) == 0 && Instant::now() < until {
		thread::sleep(Duration::from_millis(50));
	}
	yard.until("is named", |jobs| {
		jobs[0]
			.process
			.as_ref()
			.is_some_and(|it| it.split(' ').count() > 3)
	});
	let runner = yard.runs(0);
	let parent = runner.to_string();
	let found = Command::new("pgrep")
		.args(["-P", &parent, "-f", "foreman guard"])
		.output()
		.expect("it runs");
	let guard = String::from_utf8_lossy(&found.stdout).trim().to_owned();
	signal("-KILL", guard.parse().expect("the guard's number"));
	// Who watches would see to it as well.
	signal("-STOP", run.id());
	signal("-KILL", runner);
	assert!(still_there(act) > 0);
	yard.tool("state", json!({}));
	assert!(is_gone(act));
	kill(&mut run);
}

/// Stopped and not ended, a runner measures nothing, and nobody sees it gone.
/// Who only watches may be stopped, as with Ctrl-Z.
#[cfg(unix)]
#[test]
fn a_job_does_not_go_on_under_a_runner_that_was_stopped() {
	let yard = Yard::new();
	let act = "stay stopped";
	let mut run = yard
		.act(act, &["--as", "build"])
		.spawn()
		.expect("it starts");
	yard.until("runs", |jobs| jobs.first().is_some_and(|job| job.held > 0));
	signal("-STOP", run.id());
	thread::sleep(Duration::from_secs(3));
	assert!(yard.jobs()[0].ended_at.is_none() && still_there(act) > 0);
	let runner = yard.runs(0);
	signal("-STOP", runner);
	let until = Instant::now() + Duration::from_secs(20);
	while still_there(act) > 0 {
		assert!(Instant::now() < until, "it goes on");
		thread::sleep(Duration::from_millis(200));
	}
	signal("-CONT", runner);
	signal("-CONT", run.id());
	assert_eq!(run.wait().expect("it ends").code(), Some(143));
	assert_eq!(yard.jobs()[0].ended_by, Some(EndedBy::CutOff));
}

/// A busy computer may take long to tell of its processes. That is no reason to
/// end what runs well, and to call it failed.
#[test]
fn a_job_goes_on_while_its_runner_is_slow() {
	let yard = Yard::new();
	let mut run = yard.act("rest 11", &["--as", "build"]);
	let (code, said) = done(run.env("FOREMAN_TEST_SLOW", "10000"));
	let job = yard.jobs().remove(0);
	assert_eq!((code, job.ended_by), (0, None), "{said}");
	// Only a few seconds of so long a look are counted.
	let ended = job.ended_at.expect("it is over").0;
	let lasted = ended - job.began_at.expect("it began").0;
	let left_out = lasted - i64::try_from(job.ran_ms).expect("a length");
	assert!(left_out > 4_000, "{job:#?}");
}

#[test]
fn a_locked_record_holds_a_job_back_and_costs_no_result() {
	let yard = Yard::new();
	let words = ["--piece", "W-1", "--as", "quick", "--", "git", "status"];
	let mut store = yard.ground.store();
	let mut run = yard
		.runner(&yard.tree, "", &words)
		.spawn()
		.expect("it starts");
	yard.until("begins", |jobs| {
		jobs.first().is_some_and(|job| job.began_at.is_some())
	});
	// Longer than anything waits for a turn to write.
	let held = store.write().expect("it is held");
	thread::sleep(Duration::from_secs(7));
	drop(held);
	assert_eq!(run.wait().expect("it ends").code(), Some(0));
	let job = yard.jobs().remove(0);
	assert!(job.has_passed() && job.process.is_some(), "{job:#?}");
}

#[test]
fn the_session_is_told_too_when_the_person_stops_a_waves_job() {
	let yard = Yard::new();
	yard.tool(
		"piece",
		json!({"action": "start_wave", "name": "12",
		"branch": "side"}),
	);
	yard.sql(&format!(
		"INSERT INTO jobs (project, wave, kind, command, folder, expects,
			is_alone, most_seconds, asked_at, began_at, ended_at, ended_by)
		 VALUES ('{}', '12', 'full', 'x', '/', 1, 0, 60, 1, 1, 2, 'person')",
		yard.ground.project()
	));
	let tick = json!({"session": "one", "folder": yard.ground.root});
	let told = ask::answer(&yard.home(), "tick", &tick).expect("it asks");
	let news = told["news"].to_string();
	assert!(news.contains("full checks of wave 12"), "{news}");
}

/// It is told once the job is over, and not when its stop is asked for: until
/// then it may still end well by itself.
#[test]
fn a_stop_by_the_person_is_told_once_the_job_is_over() {
	let yard = Yard::new();
	yard.sql(&format!(
		"INSERT INTO jobs (project, piece, kind, command, folder, expects,
			is_alone, most_seconds, asked_at, began_at, runner)
		 VALUES ('{}', 1, 'full', 'x', '/', 1, 0, 60, 1, 1, '{}')",
		yard.ground.project(),
		foreman::runner::processes::own().expect("it has a name")
	));
	let mut store = yard.ground.store();
	let write = store.write().expect("it writes");
	foreman::stop::by_person(&write, 1, foreman::text::Moment::now())
		.expect("it is asked");
	write.commit().expect("it is kept");
	drop(store);
	let news = yard.news();
	assert!(!news.contains("The person stopped"), "{news}");
	yard.sql("UPDATE jobs SET ended_at = 2, ended_by = 'person'");
	let news = yard.news();
	assert!(news.contains("The person stopped a job"), "{news}");
	let news = yard.news();
	assert!(!news.contains("The person stopped"), "{news}");
}

/// What is measured is no check: it counts for no step, and fails none.
#[test]
fn a_measurement_is_done_whatever_it_ends_with() {
	let yard = Yard::new();
	let (code, said) = done(&mut yard.act("fail 7", &["--as", "measure"]));
	assert!(
		code == 7 && said.contains("is done with exit code 7"),
		"{said}"
	);
	let page = yard.tool("state", json!({"piece": "W-1"}));
	assert!(page.contains("measurement: done (exit 7)"), "{page}");
	let page = yard.tool("state", json!({}));
	assert!(page.contains("no quick checks yet"), "{page}");
}

/// A fault that was put into the folder is told of until every check passes on
/// the same files. That they build, or that it was tried twice, says nothing.
#[test]
fn a_fault_is_told_of_until_all_checks_pass_with_the_same_files() {
	let yard = Yard::new();
	fs::write(yard.tree.join("a.txt"), "the fault").expect("it is written");
	let tells = || {
		let page = yard.tool("state", json!({}));
		page.contains("may still hold a fault")
	};
	let run = |act: &str, options: &[&str]| {
		done(&mut yard.act(act, options));
	};
	run("fail 0", &["--as", "build"]);
	run("fail 0", &["--as", "quick"]);
	run("fail 1", &["--as", "break", "--why", "unit tests see it"]);
	assert!(tells());
	run(
		"fail 1",
		&["--as", "break", "--why", "the system test sees it"],
	);
	assert!(tells());
	// All pass, so what was caught is not here: it was put into a copy.
	run("fail 0", &["--as", "full"]);
	run("fail 1", &["--as", "break", "--why", "once more"]);
	assert!(!tells());
	// One that no check catches may well be here.
	run("fail 0", &["--as", "break", "--why", "nobody sees it"]);
	assert!(tells());
}

/// A reason may be given with any job. Only one that breaks something is noted
/// as a fault that was put in.
#[test]
fn a_reason_makes_no_job_a_fault() {
	let yard = Yard::new();
	let noted = || {
		rusqlite::Connection::open(yard.ground.record())
			.expect("it opens")
			.query_row(
				"SELECT COUNT(*) FROM happened WHERE what = 'broke'",
				[],
				|row| row.get::<_, i64>(0),
			)
			.expect("it counts")
	};
	done(&mut yard.act("fail 0", &["--as", "quick", "--why", "once more"]));
	assert_eq!(noted(), 0);
	assert_eq!(yard.jobs()[0].why.as_deref(), Some("once more"));
	done(&mut yard.act("fail 1", &["--as", "break", "--why", "a fault"]));
	assert_eq!(noted(), 1);
}

/// Whether a fault was caught, the command may say itself, whatever its exit
/// code.
#[test]
fn a_command_says_whether_the_fault_was_caught() {
	let yard = Yard::new();
	for (says, exit, told) in [
		("caught", 0, "the fault was caught, as its log says"),
		("missed", 1, "the fault was not caught, as its log says"),
		("nothing", 0, "not caught, unless its log says so"),
	] {
		let line = format!("echo foreman-break: {says}; exit {exit}");
		let words = ["run", "--as", "break", "--why", "a fault", "--"];
		let mut words = words.to_vec();
		words.extend(["sh", "-c", &line]);
		let (code, text) = done(&mut yard.runner(&yard.tree, "", &words[1..]));
		assert_eq!(code, exit, "{text}");
		assert!(text.contains(told), "{text}");
	}
}

/// Checks of a whole wave are shown, and do for the pieces that are in it.
#[test]
fn quick_checks_of_a_wave_do_for_what_is_in_it() {
	let yard = Yard::new();
	let wave = yard.ground.worktree("wave");
	let start = json!({"action": "start_wave", "name": "1227",
		"branch": "wave", "worktree": wave});
	yard.tool("piece", start);
	yard.tool(
		"piece",
		json!({"action": "change", "piece": "W-01", "wave": "1227"}),
	);
	commit(&yard.tree, "own.txt", "x");
	let page = || yard.tool("state", json!({}));
	assert!(page().contains("no quick checks yet"), "{}", page());
	git(&wave, &["merge", "-q", "--no-ff", "-m", "bring", "side"]);
	let run = |act: &str| {
		let mut command = yard.act(act, &["--as", "quick"]);
		// Of the wave in place of the piece.
		let words: Vec<_> =
			command.get_args().skip(3).map(ToOwned::to_owned).collect();
		let mut of_wave = Command::new(command.get_program());
		of_wave.env_remove("FOREMAN_JOB");
		for (name, value) in command.get_envs() {
			if let Some(value) = value {
				of_wave.env(name, value);
			}
		}
		of_wave.args(["run", "--wave", "1227"]).args(words);
		command = of_wave;
		command.current_dir(&wave);
		done(&mut command)
	};
	let (code, said) = run("fail 3");
	assert_eq!(code, 3, "{said}");
	assert!(
		page().contains("quick checks failed: exit code 3"),
		"{}",
		page()
	);
	commit(&wave, "mend.txt", "x");
	assert!(
		page().contains("exit code 3, before 1 file changed: not run again"),
		"{}",
		page()
	);
	let (code, said) = run("fail 0");
	assert_eq!(code, 0, "{said}");
	assert!(page().contains("quick checks current"), "{}", page());
	assert!(!page().contains("no quick checks yet"), "{}", page());
	// What could not be started checked nothing.
	let (code, said) = run("fail 126");
	assert_eq!(code, 126, "{said}");
	assert!(page().contains("could not be started"), "{}", page());
}

/// Nobody waits for a job that was handed over: who asked is let go at once, and
/// who coordinates is told once, with the notes, when all of them are over.
#[test]
fn a_job_that_is_handed_over_goes_on_by_itself() {
	let yard = Yard::new();
	let notes = yard.ground.folder.join("notes.md");
	let given =
		|notes: &str| ["--as", "build", "--then", notes].map(String::from);
	let hand = |act: &str, options: &[String]| {
		let options: Vec<&str> = options.iter().map(String::as_str).collect();
		done(&mut yard.act(act, &options))
	};
	// Without notes what the agent knows would be lost.
	let (code, said) = hand("burn 1", &given("../notes.md"));
	assert!(code == 2 && said.contains("cannot be read"), "{said}");
	fs::write(&notes, " \n").expect("it is written");
	let (code, said) = hand("burn 1", &given("../notes.md"));
	assert!(code == 2 && said.contains("is empty"), "{said}");
	assert!(yard.jobs().is_empty());
	fs::write(&notes, "If it passed, mend the second bound.").expect("written");
	// This one does not end by itself: who waited for it would wait on.
	let act = "stay handed";
	let (code, said) = hand(act, &given("../notes.md"));
	assert!(yard.jobs()[0].ended_at.is_none(), "it was waited for");
	assert!(
		code == 0 && said.contains("has this job now, as job 1"),
		"{said}"
	);
	let page = || yard.tool("state", json!({})).to_string();
	assert!(
		page().contains("1 job handed over, under way"),
		"{}",
		page()
	);
	let tick = || yard.news();
	assert!(!tick().contains("handed over"));
	yard.until("runs", |jobs| jobs[0].process.is_some());
	yard.sql("UPDATE jobs SET stop_asked_at = 1 WHERE id = 1");
	yard.until("is over", |jobs| jobs[0].ended_at.is_some());
	let news = tick();
	assert!(news.contains("handed over for W-01 is over"), "{news}");
	assert!(
		news.contains("Job 1: build, stopped by the person"),
		"{news}"
	);
	assert!(news.contains("mend the second bound"), "{news}");
	assert!(news.contains("branch side at"), "{news}");
	assert!(!tick().contains("handed over"), "it is told once");
	assert!(!page().contains("handed over"), "{}", page());
	assert!(is_gone(act));
	// The notes stay with the piece.
	let on = foreman::piece::Subject::Piece(foreman::piece::PieceId(1));
	let store = yard.ground.store();
	let kept =
		foreman::agent_notes::on(store.read(), &yard.ground.project(), &on)
			.expect("they are read");
	assert_eq!(kept.len(), 1);
	let head = kept[0].head(kept[0].at);
	assert!(head.starts_with("handover · the session · "), "{head}");
}

/// Where nothing follows if it passed, nobody is asked for.
#[test]
fn a_fresh_agent_is_asked_for_only_if_it_failed() {
	let yard = Yard::new();
	fs::write(yard.ground.folder.join("notes.md"), "Mend what it names.")
		.expect("it is written");
	let hand = |act: &str| {
		let words = ["--as", "build", "--if-failed", "../notes.md"];
		let (code, said) = done(&mut yard.act(act, &words));
		assert_eq!(code, 0, "{said}");
	};
	let news = |count: usize| {
		yard.until("are over", |jobs| {
			jobs.len() == count && jobs.iter().all(|it| it.ended_at.is_some())
		});
		yard.news()
	};
	hand("burn 0");
	let good = news(1);
	assert!(good.contains("none is needed"), "{good}");
	assert!(!good.contains("Mend what it names"), "{good}");
	hand("fail 3");
	let bad = news(2);
	assert!(bad.contains("Job 2: build, exit 3"), "{bad}");
	assert!(bad.contains("Mend what it names"), "{bad}");
	// What is wrong with an order is said at once, by who gave it.
	let words = ["--as", "dance", "--if-failed", "../notes.md"];
	assert_eq!(done(&mut yard.act("burn 0", &words)).0, 2);
	assert_eq!(yard.jobs().len(), 2);
}

/// What a job is for where nobody says so: the piece whose worktree the folder
/// is, and no other, however alike the code is.
#[test]
fn a_job_that_names_no_piece_is_for_that_of_its_worktree() {
	let yard = Yard::new();
	let run = |folder: &Path| {
		let words = ["--as", "build", "--", "git", "status"];
		let (code, said) = done(&mut yard.runner(folder, "", &words));
		assert_eq!(code, 0, "{said}");
		let last = yard.jobs().pop().expect("it is there");
		(last.subject.map(|it| it.to_string()), said)
	};
	let within = yard.tree.join("within");
	fs::create_dir(&within).expect("it is made");
	for folder in [&yard.tree, &within] {
		let (of, said) = run(folder);
		assert_eq!(of.as_deref(), Some("W-01"), "{said}");
		assert!(!said.contains("is for no piece"), "{said}");
	}
	// A clone at its commit has its code, and is not where it is worked on.
	let copy = yard.ground.folder.join("a copy");
	let copy_words = copy.to_str().expect("it is text");
	let root = yard.ground.project();
	git(&yard.ground.folder, &["clone", "-q", &root, copy_words]);
	git(&copy, &["checkout", "-q", "origin/side"]);
	for folder in [&copy, &yard.ground.root] {
		let (of, said) = run(folder);
		assert_eq!(of, None, "{said}");
		assert!(said.contains("is for no piece"), "{said}");
		assert!(said.contains("--piece"), "{said}");
		assert!(said.contains("build passed"), "{said}");
	}
	let own = foreman::project::of(&copy).expect("it is a project");
	assert_eq!(yard.jobs()[2].project, own);
	// Two pieces of one folder: the one whose branch is checked out there. Until
	// the second is known, the folder is no longer that of the first.
	let second = ["switch", "-q", "-c", "second"];
	git(&yard.tree, &second);
	assert_eq!(run(&yard.tree).0, None);
	yard.tool(
		"piece",
		json!({"action": "start", "name": "Second", "worktree": yard.tree}),
	);
	let pieces = "SELECT COUNT(DISTINCT worktree) FROM pieces";
	let store = yard.ground.store();
	let folders: i64 = store
		.read()
		.query_row(pieces, [], |row| row.get(0))
		.expect("it counts");
	assert_eq!(folders, 1, "both have this folder");
	assert_eq!(run(&yard.tree).0.as_deref(), Some("W-02"));
	git(&yard.tree, &["switch", "-q", "side"]);
	assert_eq!(run(&yard.tree).0.as_deref(), Some("W-01"));
	git(&yard.tree, &["switch", "-q", "--detach"]);
	assert_eq!(run(&yard.tree).0, None);
	// That of one that is finished is nobody's.
	yard.sql("UPDATE pieces SET dropped_at = 1, dropped_why = 'x'");
	git(&yard.tree, &["switch", "-q", "side"]);
	assert_eq!(run(&yard.tree).0, None);
}

/// The state page finds a piece where its branch is checked out, whatever folder
/// was said as it began, and a job there is the piece's too.
#[test]
fn a_job_is_for_the_piece_whose_branch_is_checked_out_there() {
	let yard = Yard::new();
	let lone = yard.ground.worktree("lone");
	yard.tool(
		"piece",
		json!({"action": "start", "name": "Lone", "branch": "lone"}),
	);
	let moved = yard.ground.folder.join("moved");
	let [from, to] = [&yard.tree, &moved].map(|it| it.to_str().expect("text"));
	git(&yard.ground.root, &["worktree", "move", from, to]);
	for (folder, id) in [(&lone, "W-02"), (&moved, "W-01")] {
		let words = ["--as", "quick", "--", "git", "--version"];
		let (code, said) = done(&mut yard.runner(folder, "", &words));
		assert_eq!(code, 0, "{said}");
		let last = yard.jobs().pop().expect("it is there");
		let of = last.subject.map(|it| it.to_string());
		assert_eq!(of.as_deref(), Some(id), "{said}");
		let page = yard.tool("state", json!({"piece": id}));
		let real = foreman::project::real(folder).expect("it is there");
		assert!(page.contains(&real), "{page}");
		assert!(page.contains("quick checks: passed"), "{page}");
	}
}

/// A piece without a commit has the code of the main branch: a job there is not
/// its, and is not refused for it. However many such pieces there are.
#[test]
fn a_job_in_the_main_checkout_is_not_for_a_piece_without_a_commit() {
	let yard = Yard::new();
	for name in ["fresh", "other"] {
		let tree = yard.ground.worktree(name);
		yard.tool(
			"piece",
			json!({"action": "start", "name": name, "worktree": tree}),
		);
		fs::write(tree.join("new.txt"), name).expect("it is written");
		for kind in ["quick", "measure"] {
			let words = ["--as", kind, "--", "git", "--version"];
			let root = &yard.ground.root;
			let (code, said) = done(&mut yard.runner(root, "", &words));
			assert_eq!(code, 0, "{said}");
			assert!(!said.contains("W-0"), "{said}");
		}
	}
	let jobs = yard.jobs();
	assert_eq!(jobs.len(), 4);
	assert!(jobs.iter().all(|it| it.subject.is_none()));
	let page = yard.tool("state", json!({"piece": "W-02"}));
	assert!(!page.contains("quick checks: passed"), "{page}");
	assert!(!page.contains("measurement:"), "{page}");
}

/// Nobody coordinates a job for no piece: its notes would reach nobody, so they
/// are refused, and who is let go of it is not told that somebody is.
#[test]
fn a_job_for_no_piece_is_handed_to_nobody() {
	let yard = Yard::new();
	watch_for(&yard, 1);
	let root = yard.ground.root.clone();
	fs::write(yard.ground.folder.join("notes.md"), "Judge it.").expect("so");
	for how in ["--then", "--if-failed"] {
		let words = ["--as", "build", how, "../notes.md", "--", "git", "log"];
		let (code, said) = done(&mut yard.runner(&root, "", &words));
		assert_eq!(code, 2, "{said}");
		assert!(said.contains("--piece"), "{said}");
	}
	assert!(yard.jobs().is_empty(), "nothing ran");
	let act = "stay for none";
	let naughty = naughty_words();
	let mut words = vec!["--as", "measure", "--"];
	words.extend(naughty.iter().map(String::as_str));
	let mut run = yard.runner(&root, act, &words);
	let (code, said) = done(run.env("CLAUDECODE", "1"));
	assert!(code == 75 && said.contains("foreman wait 1"), "{said}");
	assert!(!said.contains("foreman hand"), "{said}");
	assert!(!said.contains("is told"), "{said}");
	let (code, said) = yard.by_agent(&["hand", "1", "--then", "../notes.md"]);
	assert_eq!(code, 2, "{said}");
	assert!(said.contains("no piece"), "{said}");
	assert!(still_there(act) > 0, "it goes on");
	yard.sql("UPDATE jobs SET stop_asked_at = 1 WHERE id = 1");
	assert!(is_gone(act));
}

/// adversarial-review's copies are plain folders in no repository, with the
/// folder of their run named beside them.
#[cfg(unix)]
#[test]
fn a_job_in_a_reviewers_copy_is_for_what_is_reviewed() {
	use std::os::unix::fs::PermissionsExt;
	let yard = Yard::new();
	let root = yard.ground.project();
	let copy = |run: &str| {
		let out = Path::new(&root).join(".adversarial-review");
		fs::create_dir_all(&out).expect("it is made");
		let beside = yard.home().join(".cache/adversarial-review").join(run);
		let copy = beside.join("a copy/src");
		fs::create_dir_all(&copy).expect("it is made");
		let run = out.join(run);
		fs::write(beside.join("run.txt"), run.to_str().expect("text"))
			.expect("it is written");
		copy
	};
	let review = |id: &str, branch: &str| {
		json!({"id": id, "worktree": yard.tree, "branch": branch,
			"tree": "f00", "since": null, "pair": null, "state": "running",
			"conclusion": null, "model": null, "cost_usd": null,
			"began_at": 1, "findings":
				{"open": 0, "fixed": 0, "deferred": 0, "invalid": 0}})
	};
	let answer = json!({"format": 1, "reviews":
		[review("r-side", "side"), review("r-else", "else")]});
	let bin = yard.home().join(".claude/adversarial-review/bin");
	fs::create_dir_all(&bin).expect("it is made");
	let program = bin.join("adversarial-review");
	fs::write(&program, format!("#!/bin/sh\ncat <<'END'\n{answer}\nEND\n"))
		.expect("it is written");
	fs::set_permissions(&program, fs::Permissions::from_mode(0o755))
		.expect("it may run");
	let run = |folder: &Path, more: &[&str]| {
		let words = ["--as", "build", "--", "git", "--version"];
		let words = [more, &words].concat();
		let ran = yard.runner(folder, "", &words).output().expect("it runs");
		let said = String::from_utf8_lossy(&ran.stderr).into_owned();
		(ran.status.code(), said)
	};
	let its = copy("r-side");
	let its_line = |id: u32| {
		(
			Some(0),
			format!("foreman: job {id}, review's build, W-01.\n"),
		)
	};
	assert_eq!(run(&its, &[]), its_line(1));
	assert_eq!(run(&its, &["--piece", "W-1"]), its_line(2));
	let jobs = yard.jobs();
	assert_eq!(jobs.len(), 2);
	assert!(jobs.iter().all(|job| {
		job.project == root
			&& job.subject.as_ref().map(ToString::to_string).as_deref()
				== Some("W-01")
	}));
	// It is not taken for the writer's, wherever it is named.
	for job in &jobs {
		assert_eq!(job.title(), "review's build, W-01");
	}
	let whole = yard.tool("state", json!({"piece": "W-01"}));
	assert!(whole.contains("review's build: passed"), "{whole}");
	// The writer's own is named as before.
	assert_eq!(run(&yard.tree, &["--piece", "W-1"]).0, Some(0));
	let last = yard.jobs().pop().expect("it is there");
	assert_eq!(last.title(), "build, W-01");
	// One of something else is for no piece, and runs all the same.
	let (code, said) = run(&copy("r-else"), &[]);
	assert_eq!(code, Some(0), "{said}");
	assert!(said.contains("is for no piece"), "{said}");
	let last = yard.jobs().pop().expect("it is there");
	assert_eq!((last.subject, last.project), (None, root.clone()));
	// Of a wave, a build is the wave's. A step of pieces is none of a wave's,
	// which nobody named, so it is for none; where it is named, it is refused.
	git(&yard.ground.root, &["branch", "else"]);
	yard.tool(
		"piece",
		json!({"action": "start_wave", "name": "9", "branch": "else"}),
	);
	let settings = Path::new(&root).join(".claude");
	fs::create_dir_all(&settings).expect("it is made");
	let text = "[steps.lint]\ndone_by = \"job\"\n";
	fs::write(settings.join("foreman.toml"), text).expect("it is written");
	let its = copy("r-else");
	assert_eq!(run(&its, &[]).0, Some(0));
	let last = yard.jobs().pop().expect("it is there");
	assert_eq!(last.title(), "review's build, 9");
	let lint = |more: &[&str]| {
		let words = ["--as", "lint", "--", "git", "--version"];
		done(&mut yard.runner(&its, "", &[more, &words].concat()))
	};
	let (code, said) = lint(&[]);
	assert_eq!(code, 0, "{said}");
	assert!(said.contains("is for no piece"), "{said}");
	// Which would be refused.
	assert!(!said.contains("--wave"), "{said}");
	let jobs = yard.jobs();
	let last = jobs.last().expect("it is there");
	assert_eq!((&last.subject, &last.project), (&None, &root));
	let (code, said) = lint(&["--wave", "9"]);
	assert!(code == 2 && said.contains("is a step of a piece"), "{said}");
	fs::write(its.join("notes.md"), "Judge it.").expect("so");
	let (code, said) = lint(&["--then", "notes.md"]);
	assert!(code == 2 && said.contains("notes go to who"), "{said}");
	assert!(!said.contains("--wave"), "{said}");
	assert_eq!(yard.jobs().len(), jobs.len(), "nothing ran");
}

#[test]
fn how_it_is_used_is_told_after_run_too() {
	let yard = Yard::new();
	for words in [&["--help"][..], &["--as", "quick", "-h"], &[]] {
		let ran = yard.runner(&yard.tree, "", words).output();
		let ran = ran.expect("it runs");
		assert_eq!(ran.status.code(), Some(0));
		assert!(String::from_utf8_lossy(&ran.stdout).contains("--as build"));
	}
}

/// After a restart a number is another's, who has nothing to do with the job.
#[test]
fn what_the_record_has_from_before_a_restart_ends_nothing() {
	let yard = Yard::new();
	let act = "stay restarted";
	let mut other = myself(act).spawn().expect("it starts");
	let name = processes::name(other.id()).expect("it is there");
	let pid = other.id();
	let put = |boot: &str| {
		yard.sql(&format!(
			"INSERT INTO jobs (project, piece, kind, command, folder, expects,
				is_alone, most_seconds, asked_at, began_at, runner, process)
			 VALUES ('{}', 1, 'build', 'x', '/', 1, 0, 60, 1, 1, '999999999:1 {boot}',
				'{boot} mark {} {name}')",
			yard.ground.project(),
			pid
		));
		yard.tool("state", json!({}));
	};
	put("1000000000");
	assert_eq!(yard.jobs()[0].ended_by, Some(EndedBy::CutOff));
	assert_eq!(other.try_wait().expect("it is asked"), None);
	// Of this start of the computer it is the job's own.
	put(&processes::boot());
	let job = yard.jobs().remove(1);
	assert_eq!(job.ended_by, Some(EndedBy::CutOff), "{job:#?}");
	let until = Instant::now() + Duration::from_secs(8);
	while other.try_wait().expect("it is asked").is_none() {
		assert!(Instant::now() < until, "it goes on");
		thread::sleep(Duration::from_millis(50));
	}
}

#[test]
fn what_a_dead_job_held_ends_no_other() {
	let yard = Yard::new();
	share(&yard, 2);
	yard.sql(&format!(
		"INSERT INTO jobs (project, piece, kind, command, folder, expects,
			is_alone, most_seconds, asked_at, began_at, runner, held)
		 VALUES ('{}', 1, 'build', 'x', '/', 1, 0, 60, 1, 1, '999999999:1 x', 1)",
		yard.ground.project()
	));
	let act = "grow 400";
	let mut run = yard
		.act(act, &["--as", "build", "--gb", "1"])
		.spawn()
		.expect("it starts");
	let jobs =
		yard.until("holds", |jobs| jobs.iter().any(|job| job.held > 300 << 20));
	let id = jobs.last().expect("it is there").id;
	// As it is when a runner was killed and nobody looked since.
	yard.sql(&format!(
		"UPDATE jobs SET ended_at = NULL, held = {} WHERE id <> {id}",
		2_u64 << 30
	));
	thread::sleep(Duration::from_secs(3));
	assert!(
		yard.jobs()
			.iter()
			.any(|job| job.id == id && job.ended_at.is_none())
	);
	yard.sql("UPDATE jobs SET stop_asked_at = 1");
	assert_eq!(run.wait().expect("it ends").code(), Some(143));
}

#[test]
fn a_part_that_failed_since_is_not_hidden_by_a_run_of_everything() {
	let yard = Yard::new();
	let run = |more: &[&str]| {
		let words = [&["--piece", "W-1", "--as", "full"][..], more].concat();
		done(&mut yard.runner(&yard.tree, "", &words))
	};
	assert_eq!(run(&["--", "git", "status"]).0, 0);
	fs::write(
		yard.home().join(".claude/foreman.toml"),
		"[machine]\nwait_minutes = 0\n[full]\nparts = [\"docs\", \"unit\"]\n",
	)
	.expect("it is written");
	let page = || yard.tool("state", json!({}));
	assert!(!page().contains("full checks"), "{}", page());
	assert_ne!(run(&["--part", "docs", "--", "git", "no-such"]).0, 0);
	assert!(page().contains("full checks (docs) failed"), "{}", page());
	assert_eq!(run(&["--part", "docs", "--", "git", "status"]).0, 0);
	assert!(!page().contains("full checks"), "{}", page());
}

#[test]
fn a_link_that_leads_nowhere_costs_other_files_nothing() {
	let yard = Yard::new();
	fs::write(yard.tree.join("new.txt"), "new").expect("it is written");
	#[cfg(unix)]
	std::os::unix::fs::symlink("nowhere", yard.tree.join("link"))
		.expect("it is made");
	let code = foreman::code::tree(&yard.tree).expect("git tells");
	let names: Vec<_> = code.untracked.keys().collect();
	assert_eq!(names, ["new.txt"]);
}

#[test]
fn many_commands_are_one_job_that_names_those_that_failed() {
	let yard = Yard::new();
	let mut lines = vec!["# each bound left out".to_owned(), String::new()];
	for at in 0..60 {
		lines.push(match at {
			7 => "exit 3".into(),
			41 => "git no-such-command".into(),
			_ => format!("echo number {at}"),
		});
	}
	fs::write(yard.ground.folder.join("faults.txt"), lines.join("\n"))
		.expect("it is written");
	let words = [
		"--piece",
		"W-1",
		"--as",
		"break",
		"--why",
		"bounds",
		"--each",
		"../faults.txt",
	];
	let (code, text) = done(&mut yard.runner(&yard.tree, "", &words));
	assert_eq!(code, 1, "{text}");
	assert!(text.contains("58 of 60 passed"), "{text}");
	assert!(text.contains("failed: exit 3 (exit 3)"), "{text}");
	assert!(
		text.contains("failed: git no-such-command (exit 1)"),
		"{text}"
	);
	let jobs = yard.jobs();
	assert_eq!((jobs[0].steps, jobs[0].steps_done), (60, 60));
	assert_eq!((jobs.len(), jobs[0].failed.len()), (1, 2));
}

#[test]
fn a_result_counts_for_no_code_if_files_changed_meanwhile() {
	let yard = Yard::new();
	let words = [
		"--piece", "W-1", "--as", "quick", "--", "git", "mv", "a.txt", "b.txt",
	];
	let (code, text) = done(&mut yard.runner(&yard.tree, "", &words));
	assert_eq!(code, 0, "{text}");
	assert_eq!(yard.jobs()[0].code, RanOn::Changed);
	let page = yard.tool("state", json!({}));
	assert!(page.contains("files changed while it ran"), "{page}");
}

#[test]
fn a_run_on_another_computer_counts_once_it_says_which_code_it_had() {
	let yard = Yard::new();
	let on = ["--piece", "W-1", "--as", "system", "--on", "winbox", "--"];
	let words = [&on[..], &["git", "status"]].concat();
	done(&mut yard.runner(&yard.tree, "", &words));
	assert_eq!(yard.jobs()[0].code, RanOn::Unconfirmed);
	let format = "--format=tformat:foreman-code: %H";
	let words = [&on[..], &["git", "log", "-1", format]].concat();
	done(&mut yard.runner(&yard.tree, "", &words));
	assert!(matches!(yard.jobs()[1].code, RanOn::Known(_)));
}

#[test]
fn a_clone_elsewhere_runs_for_a_piece_of_where_it_came_from() {
	let yard = Yard::new();
	let clone = yard.ground.folder.join("clone");
	let from = yard.ground.root.to_str().expect("text").to_owned();
	let to = clone.to_str().expect("text").to_owned();
	git(
		&yard.ground.folder,
		&["clone", "-q", "-b", "side", &from, &to],
	);
	let words = ["--piece", "W-1", "--as", "quick", "--", "git", "status"];
	let (code, text) = done(&mut yard.runner(&clone, "", &words));
	assert_eq!(code, 0, "{text}");
	let page = yard.tool("state", json!({}));
	assert!(!page.contains("quick checks"), "{page}");
}

#[test]
fn jobs_take_turns_and_a_place_is_kept_for_who_comes_back() {
	let yard = Yard::new();
	let first = "stay first";
	let mut one = yard
		.act(first, &["--as", "build", "--alone"])
		.spawn()
		.expect("it starts");
	yard.until("runs", |jobs| {
		jobs.first().is_some_and(|job| job.process.is_some())
	});
	let words = ["--piece", "W-1", "--as", "quick", "--", "git", "status"];
	let wait = || yard.runner(&yard.tree, "", &words).spawn().expect("starts");
	let mut two = wait();
	let jobs = yard.until("waits", |jobs| jobs.len() == 2);
	assert_eq!(jobs[1].began_at, None);
	// Who ordered it stands for its runner until that has it.
	let has_runner = |job: &Job, ordered: &Child| {
		let ordered = format!("{}:", ordered.id());
		job.runner
			.as_ref()
			.is_some_and(|it| !it.starts_with(&ordered))
	};
	let jobs = yard.until("has its runner", |jobs| has_runner(&jobs[1], &two));
	let first_runner = jobs[1].runner.clone();
	kill(&mut two);
	let page = yard.tool("state", json!({}));
	assert!(page.contains("but its command has ended"), "{page}");
	// Another session's job comes after it, whoever is there now.
	let other = ["--piece", "W-1", "--as", "build", "--", "git", "status"];
	let mut three = yard
		.runner(&yard.tree, "", &other)
		.spawn()
		.expect("it starts");
	yard.until("waits too", |jobs| jobs.len() == 3);
	let again = yard
		.runner(&yard.tree, "", &words)
		.stderr(Stdio::piped())
		.spawn()
		.expect("starts");
	yard.until("is back", |jobs| {
		jobs.len() == 3
			&& jobs[1].runner != first_runner
			&& has_runner(&jobs[1], &again)
			&& jobs[1].ended_at.is_none()
	});
	thread::sleep(Duration::from_secs(2));
	assert_eq!(yard.jobs().len(), 3, "it took its place again");
	yard.sql("UPDATE jobs SET stop_asked_at = 1 WHERE id = 1");
	one.wait().expect("it ends");
	let again = again.wait_with_output().expect("it ends");
	let said = String::from_utf8_lossy(&again.stderr);
	assert_eq!(again.status.code(), Some(0), "{said}");
	assert_eq!(said.matches("foreman: job 2 waits ").count(), 1, "{said}");
	assert_eq!(three.wait().expect("it ends").code(), Some(0));
	let jobs = yard.jobs();
	assert!(jobs[1].has_passed() && jobs[2].has_passed(), "{jobs:#?}");
}

/// Two jobs are the same work only in the same worktree, whatever they are for:
/// another has other code, as a reviewer's copy has, so its job neither takes the
/// place of this one nor is named as one too many.
fn two_folders_are_two_works(yard: &Yard, named: &[&str], own: &Path) {
	let mut first = yard
		.act("stay first", &["--as", "build", "--alone"])
		.spawn()
		.expect("it starts");
	yard.until("runs", |jobs| {
		jobs.first().is_some_and(|job| job.process.is_some())
	});
	// At the same commit, as such a copy may be.
	let other = yard.ground.folder.join("copy");
	let path = other.to_str().expect("it is text");
	git(own, &["worktree", "add", "-q", "--detach", path]);
	let wait = |folder: &Path| {
		let end = ["--as", "quick", "--", "git", "status"];
		let words = [named, &end].concat();
		let mut run = yard.runner(folder, "", &words);
		let before = yard.jobs().len();
		let run = run.env("CLAUDE_CODE_SESSION_ID", "one").spawn();
		let run = run.expect("it starts");
		// Who ordered it stands for its runner until that has it.
		let own = format!("{}:", run.id());
		yard.until("waits with its runner", |jobs| {
			let runner = jobs.last().and_then(|it| it.runner.as_ref());
			jobs.len() > before
				&& runner.is_some_and(|it| !it.starts_with(&own))
		});
		run
	};
	let mut lost = wait(own);
	let elsewhere = wait(&other);
	let again = wait(own);
	kill(&mut lost);
	let late = wait(&other);
	let jobs = yard.jobs();
	let real = foreman::project::real(own).expect("it is there");
	assert_eq!(jobs[1].folder, real, "its place is not taken");
	yard.sql("UPDATE jobs SET stop_asked_at = 1 WHERE id IN (1, 2)");
	first.wait().expect("it ends");
	let said = [elsewhere, again, late].map(|it| {
		let ended = it.wait_with_output().expect("it ends");
		assert_eq!(ended.status.code(), Some(0));
		said(&ended)
	});
	let same = "same command for the same work";
	assert!(!said[0].contains(same), "{}", said[0]);
	assert!(said[1].contains("already: 2."), "{}", said[1]);
	assert!(said[2].contains("already: 3."), "{}", said[2]);
}

#[test]
fn jobs_for_no_piece_in_two_folders_are_not_the_same_work() {
	let yard = Yard::new();
	two_folders_are_two_works(&yard, &[], &yard.ground.root);
}

#[test]
fn jobs_for_a_piece_in_two_folders_are_not_the_same_work() {
	let yard = Yard::new();
	two_folders_are_two_works(&yard, &["--piece", "W-1"], &yard.tree);
}

#[test]
fn jobs_for_a_wave_in_two_folders_are_not_the_same_work() {
	let yard = Yard::new();
	let wave = yard.ground.worktree("wave");
	commit(&wave, "wave.txt", "x");
	let start = json!({"action": "start_wave", "name": "1227",
		"branch": "wave", "worktree": wave});
	yard.tool("piece", start);
	two_folders_are_two_works(&yard, &["--wave", "1227"], &wave);
}

/// A session takes back a job of its own work, in line or running, and nobody
/// else's; and is told once of a full run in line that newer commits overtook.
#[test]
fn a_session_stops_a_job_of_its_own() {
	let yard = Yard::new();
	let stop = |id: &str, session: Option<&str>| {
		let mut command = yard.runner(&yard.tree, "", &[]);
		let mut stop = Command::new(command.get_program());
		stop.args(["stop", id]).current_dir(&yard.tree);
		stop.env("HOME", yard.home())
			.env("USERPROFILE", yard.home());
		stop.env_remove("CLAUDE_CODE_SESSION_ID");
		if let Some(session) = session {
			stop.env("CLAUDE_CODE_SESSION_ID", session);
		}
		command.stdin(Stdio::null());
		done(&mut stop)
	};
	let mut one = yard
		.act("stay first", &["--as", "build", "--alone"])
		.spawn()
		.expect("it starts");
	yard.until("runs", |jobs| {
		jobs.first().is_some_and(|job| job.process.is_some())
	});
	let words = ["--piece", "W-1", "--as", "full", "--", "git", "status"];
	let mut two = yard
		.runner(&yard.tree, "", &words)
		.spawn()
		.expect("it starts");
	yard.until("waits", |jobs| jobs.len() == 2);
	let page = yard.tool("state", json!({}));
	assert!(page.contains("job 2, full checks"), "{page}");
	for (session, why) in [
		(None, "only a Claude session"),
		(Some("other"), "another session's work"),
	] {
		let (code, said) = stop("2", session);
		assert!(code != 0 && said.contains(why), "{said}");
	}
	let clone = yard.ground.folder.join("clone");
	let from = yard.tree.to_str().expect("it is text");
	let to = clone.to_str().expect("it is text");
	git(&yard.ground.root, &["clone", "-q", from, to]);
	yard.sql(&format!("UPDATE jobs SET folder = '{to}' WHERE id = 2"));
	assert!(!yard.news().contains("newer commits"));
	commit(&yard.tree, "b.txt", "b");
	assert!(
		yard.news()
			.contains("side has newer commits than its folder")
	);
	assert!(!yard.news().contains("newer commits"), "it is told once");
	let (code, said) = stop("2", Some("one"));
	assert!(code == 0 && said.contains("out of the line"), "{said}");
	assert_eq!(two.wait().expect("it ends").code(), Some(143));
	let (code, said) = stop("1", Some("one"));
	assert!(code == 0 && said.contains("is being stopped"), "{said}");
	assert_eq!(one.wait().expect("it ends").code(), Some(143));
	let jobs = yard.jobs();
	assert_eq!(jobs[0].ended_by, Some(EndedBy::Session));
	assert_eq!(jobs[1].ended_by, Some(EndedBy::Session));
	assert!(jobs[1].began_at.is_none());
	assert!(!yard.news().contains("The person stopped"));
	assert!(stop("2", Some("one")).1.contains("is over already"));
}

/// Whoever ordered a job takes it back though another session coordinates the
/// piece, as with a worker of it; so does whoever coordinates that worker. Nobody
/// else does. Several go at once, and one that cannot be stopped keeps none.
#[test]
fn whoever_ordered_a_job_stops_it_too() {
	let yard = Yard::new();
	let stop = |ids: &[&str], session: &str| {
		let mut stop = Command::new(env!("CARGO_BIN_EXE_foreman"));
		stop.env_remove("FOREMAN_JOB")
			.arg("stop")
			.args(ids)
			.current_dir(&yard.tree)
			.env("HOME", yard.home())
			.env("USERPROFILE", yard.home())
			.env("CLAUDE_CODE_SESSION_ID", session);
		done(&mut stop)
	};
	let mut first = yard
		.act("stay first", &["--as", "build", "--alone"])
		.spawn()
		.expect("it starts");
	yard.until("runs", |jobs| {
		jobs.first().is_some_and(|job| job.process.is_some())
	});
	let words = ["--piece", "W-1", "--as", "measure", "--", "git", "status"];
	let mut waiting: Vec<Child> = (2..=4)
		.map(|count| {
			let one = yard
				.runner(&yard.tree, "", &words)
				.env("CLAUDE_CODE_SESSION_ID", "worker")
				.spawn()
				.expect("it starts");
			yard.until("waits", |jobs| jobs.len() == count);
			one
		})
		.collect();
	yard.sql(
		"INSERT INTO workers (project, session, name, process, claude,
			began_at, seen_at)
		 SELECT project, 'boss', 'w', 'p', 'worker', 1, 1 FROM jobs WHERE id = 1",
	);
	let (code, text) = stop(&["2", "3"], "other");
	assert_eq!(code, 1, "{text}");
	assert!(text.contains("x on the job with the number 2"), "{text}");
	assert!(text.contains("x on the job with the number 3"), "{text}");
	// One of them is of nobody that it knows.
	let (code, text) = stop(&["2", "99", "3"], "worker");
	assert_eq!(code, 1, "{text}");
	assert_eq!(text.matches("out of the line").count(), 2, "{text}");
	assert!(text.contains("99"), "{text}");
	let (code, text) = stop(&["4"], "boss");
	assert!(code == 0 && text.contains("out of the line"), "{text}");
	let last = waiting.pop().expect("there are three");
	for mut one in waiting {
		assert_eq!(one.wait().expect("it ends").code(), Some(143));
	}
	// It was said that the same waits twice already.
	let output = last.wait_with_output().expect("it ends");
	assert_eq!(output.status.code(), Some(143));
	let text = said(&output);
	assert!(text.contains("as 2 jobs in line already: 2, 3."), "{text}");
	assert!(text.contains("foreman stop 2 3"), "{text}");
	assert_eq!(stop(&["1"], "one").0, 0);
	assert_eq!(first.wait().expect("it ends").code(), Some(143));
}

/// Where a project names its quick checks, one that names none of them does for
/// none, and full ones say what this code lacks. Nothing is refused for it.
#[test]
fn full_checks_say_which_quick_ones_are_lacking() {
	let yard = Yard::new();
	let run = |more: &[&str]| {
		let end = ["--", "git", "status"];
		let words = [&["--piece", "W-1", "--as"][..], more, &end].concat();
		done(&mut yard.runner(&yard.tree, "", &words))
	};
	let (code, said) = run(&["full"]);
	assert!(code == 0 && said.contains("no quick checks yet"), "{said}");
	assert_eq!(run(&["quick"]).0, 0);
	assert!(!run(&["full"]).1.contains("before these full checks"));
	assert_eq!(run(&["quick", "--part", "lint"]).0, 2);
	let settings = yard.home().join(".claude/foreman.toml");
	fs::create_dir_all(settings.parent().expect("so")).expect("it is made");
	fs::write(
		settings,
		"[machine]\nwait_minutes = 0\n[quick]\nparts = [\"lint\", \"scans\"]\n",
	)
	.expect("it is written");
	let (code, said) = run(&["quick"]);
	assert!(code == 0 && said.contains("this names no part"), "{said}");
	assert_eq!(run(&["quick", "--part", "lint"]).0, 0);
	let (code, said) = run(&["full"]);
	assert!(code == 0, "{said}");
	assert!(said.contains("no quick checks (scans) yet"), "{said}");
	let page = yard.tool("state", json!({}));
	assert!(page.contains("no quick checks (scans) yet"), "{page}");
	assert_eq!(run(&["quick", "--part", "scans"]).0, 0);
	assert!(!run(&["full"]).1.contains("before these full checks"));
}

#[test]
fn a_kept_place_is_given_up_after_a_while() {
	let yard = Yard::new();
	yard.sql(&format!(
		"INSERT INTO jobs (project, piece, kind, command, folder, expects,
			is_alone, most_seconds, asked_at, waits_seen_at, runner)
		 VALUES ('{}', 1, 'build', 'x', '/', 1, 1, 60, 1, 1, '1:1')",
		yard.ground.project()
	));
	yard.tool("state", json!({}));
	assert_eq!(yard.jobs()[0].ended_by, Some(EndedBy::GivenUp));
}

/// Has all jobs together hold no more than 1 GB, and none wait for what else
/// the computer does.
fn share_one_gb(yard: &Yard) {
	fs::create_dir_all(yard.home().join(".claude")).expect("it is made");
	fs::write(
		yard.home().join(".claude/foreman.toml"),
		"[machine]\nwait_minutes = 0\nshare_gb = 1\n",
	)
	.expect("it is written");
}

#[test]
fn together_over_the_share_the_one_furthest_over_is_ended() {
	let yard = Yard::new();
	share_one_gb(&yard);
	// Said to hold little, and to be over soon enough to go first.
	let act = "grow 1500";
	let (code, text) =
		done(&mut yard.act(act, &["--as", "build", "--gb", "1"]));
	assert_eq!(code, 137, "{text}");
	assert!(
		text.contains("more memory than there is to share"),
		"{text}"
	);
	assert_names_the_test(&yard.jobs()[0], &text);
	assert!(is_gone(act));
}

/// Nobody waits for a job that was handed over: its message comes although the
/// last open work was given up meanwhile, and says for which code it counts.
#[test]
fn the_message_comes_and_says_what_the_result_is_worth() {
	let yard = Yard::new();
	fs::write(yard.ground.folder.join("notes.md"), "Judge it.").expect("so");
	let given = ["--as", "quick", "--if-failed", "../notes.md"];
	let (code, said) = done(&mut yard.act("burn 1", &given));
	assert_eq!(code, 0, "{said}");
	yard.until("runs", |jobs| jobs[0].process.is_some());
	fs::write(yard.tree.join("a.txt"), "other").expect("it is written");
	yard.tool(
		"piece",
		json!({"action": "drop", "piece": "W-01", "why": "no"}),
	);
	yard.until("is over", |jobs| jobs[0].ended_at.is_some());
	let news = yard.news();
	assert!(news.contains("it counts for no code"), "{news}");
	assert!(news.contains("Judge it."), "{news}");
	assert!(!yard.news().contains("Judge it."), "it is told once");
}

/// A check that a fault makes fail is what `break` is run for: only one that
/// fails to is worth a look.
#[test]
fn a_fault_that_is_caught_asks_for_nobody() {
	for (act, is_wanted) in [("fail 3", false), ("fail 0", true)] {
		let yard = Yard::new();
		fs::write(yard.ground.folder.join("notes.md"), "Judge it.")
			.expect("so");
		let given =
			["--as", "break", "--why", "a", "--if-failed", "../notes.md"];
		let (code, said) = done(&mut yard.act(act, &given));
		assert_eq!(code, 0, "{said}");
		yard.until("is over", |jobs| jobs[0].ended_at.is_some());
		let news = yard.news();
		assert_eq!(news.contains("Judge it."), is_wanted, "{act}: {news}");
	}
}

/// One that comes after its agent was told that nobody took the job over does
/// nothing: the agent runs it itself by then.
#[test]
fn a_runner_that_comes_too_late_is_turned_away() {
	let yard = Yard::new();
	yard.sql(&format!(
		"INSERT INTO jobs (project, piece, kind, command, folder, expects,
			is_alone, most_seconds, asked_at, ended_at)
		 VALUES ('{}', 1, 'quick', 'x', '/', 1, 0, 60, 1, 2)",
		yard.ground.project()
	));
	let (code, said) =
		done(&mut yard.act("burn 1", &["--job", "1", "--as", "quick"]));
	assert!(code == 2 && said.contains("no longer waits"), "{said}");
	assert!(yard.jobs()[0].began_at.is_none());
}

/// An agent is let go before all it knows would have to be loaded again. The job
/// goes on, and it asks for the result, or hands the job over.
#[test]
fn an_agent_is_let_go_of_a_job_that_takes_long() {
	let yard = Yard::new();
	watch_for(&yard, 2);
	let run = |act: &str| {
		let mut command = yard.act(act, &["--as", "quick"]);
		done(command.env("CLAUDECODE", "1"))
	};
	// One that is over in time is as ever.
	assert_eq!(run("burn 0").0, 0);
	let act = "stay let go";
	let (code, said) = run(act);
	assert!(code == 75 && said.contains("This is no result"), "{said}");
	assert!(said.contains("foreman wait 2"), "{said}");
	assert!(still_there(act) > 0);
	// Nobody handed it over, and it is not said that somebody did.
	let page = || yard.tool("state", json!({}));
	assert!(!page().contains("handed over"), "{}", page());
	let (code, said) = yard.by_agent(&["wait", "2"]);
	assert!(code == 75 && said.contains("has run for"), "{said}");
	assert!(!yard.news().contains("nobody waited"), "it is not over");
	let (code, said) = yard.by_agent(&["hand", "2"]);
	assert!(code == 2 && said.contains("say what comes next"), "{said}");
	fs::write(yard.ground.folder.join("notes.md"), "Judge it.").expect("so");
	let hand = ["hand", "2", "--then", "../notes.md"];
	let (code, said) = yard.by_agent(&hand);
	assert!(code == 0 && said.contains("as job 2 of W-01"), "{said}");
	assert!(page().contains("1 job handed over"), "{}", page());
	yard.sql("UPDATE jobs SET stop_asked_at = 1 WHERE id = 2");
	yard.until("is over", |jobs| jobs[1].ended_at.is_some());
	let news = yard.news();
	assert!(news.contains("Judge it."), "{news}");
	assert!(!news.contains("There are no notes"), "{news}");
	let (code, said) = yard.by_agent(&hand);
	assert!(code == 2 && said.contains("is over already"), "{said}");
	assert!(yard.by_agent(&["wait", "9"]).0 == 2);
}

/// The result of a job that was let go comes to who asks for it, and else to who
/// coordinates: once the agent that ran it is gone.
#[test]
fn the_end_of_a_job_that_was_let_go_is_heard_by_somebody() {
	let yard = Yard::new();
	watch_for(&yard, 1);
	yard.sql(
		"INSERT INTO agents (id, project, session, piece, title, task,
			began_at, seen_at)
		 SELECT 'a1', project, 'one', 1, 'Mend it', 'x', 1, 1 FROM pieces",
	);
	let run = |over: usize| {
		let mut command = yard.act("burn 1", &["--as", "quick"]);
		// As an agent of that session has it, which is how it is known as one.
		command.env("CLAUDE_CODE_SESSION_ID", "one");
		let (code, said) = done(command.env("CLAUDECODE", "1"));
		assert_eq!(code, 75, "{said}");
		yard.until("is over", |jobs| jobs[over].ended_at.is_some());
	};
	run(0);
	assert!(!yard.news().contains("job 1"), "its agent may ask");
	let (code, said) = yard.by_agent(&["wait", "1"]);
	assert!(code == 0 && said.contains("quick checks of W-01 passed"));
	run(1);
	// It ended just before that.
	yard.sql(
		"UPDATE agents SET ended_at =
			(SELECT ended_at - 1 FROM jobs WHERE id = 2)",
	);
	let news = yard.news();
	assert!(news.contains("or an agent of it started is over"), "{news}");
	assert!(
		news.contains("no notes on job 2: this session, or an"),
		"{news}"
	);
	assert!(news.contains("On the piece then: Mend it."), "{news}");
	assert!(!news.contains("job 1"), "somebody had its result: {news}");
	assert!(
		!yard.news().contains("or an agent of it"),
		"it is told once"
	);
}

/// What a reviewer left running is not the writer's, and went into its findings;
/// and once the piece landed, only what failed since is worth a word.
#[test]
fn a_job_that_nothing_can_follow_from_is_not_told_of() {
	let yard = Yard::new();
	watch_for(&yard, 1);
	yard.sql(
		"INSERT INTO agents (id, project, session, piece, title, task,
			began_at, seen_at)
		 SELECT 'a1', project, 'one', 1, 'Mend it', 'x', 1, 1 FROM pieces",
	);
	let left = |over: usize| {
		let mut command = yard.act("burn 1", &["--as", "quick"]);
		assert_eq!(done(command.env("CLAUDECODE", "1")).0, 75);
		yard.until("is over", |jobs| jobs[over].ended_at.is_some());
	};
	left(0);
	yard.sql("UPDATE agents SET ended_at = 9999999999999");
	yard.sql("UPDATE jobs SET folder = '/h/.cache/adversarial-review/r/app'");
	assert!(!yard.news().contains("nobody waited"), "it is a review's");

	left(1);
	let land = |at: i64| {
		yard.sql(&format!(
			"UPDATE pieces SET landed_at = {at}, landed_commit = 'abc'"
		));
	};
	land(9_999_999_999_999);
	assert!(!yard.news().contains("nobody waited"), "it landed since");
	left(2);
	land(1);
	assert!(!yard.news().contains("nobody waited"), "it passed");
	left(3);
	yard.sql("UPDATE jobs SET exit = 1 WHERE id = 4");
	let log = yard.jobs()[3].log.clone().expect("it has one");
	fs::write(log, "").expect("it is emptied");
	let news = yard.news();
	assert!(news.contains("nobody waited for"), "{news}");
	assert!(news.contains("it printed nothing"), "{news}");
}

/// A session that watches a job in the background may hand it over from beside
/// that.
#[test]
fn a_job_that_is_watched_can_be_handed_over() {
	let yard = Yard::new();
	let act = "stay beside";
	let mut run = yard
		.act(act, &["--as", "build"])
		.spawn()
		.expect("it starts");
	begins(act);
	fs::write(yard.ground.folder.join("notes.md"), "Judge it.").expect("so");
	let (code, said) =
		yard.by_agent(&["hand", "1", "--if-failed", "../notes.md"]);
	assert_eq!(code, 0, "{said}");
	assert_eq!(run.wait().expect("it ends").code(), Some(75));
	thread::sleep(Duration::from_secs(2));
	assert!(yard.jobs()[0].ended_at.is_none(), "it goes on");
	yard.sql("UPDATE jobs SET stop_asked_at = 1 WHERE id = 1");
	assert!(is_gone(act));
}

/// What the person looks at in their own terminal is not taken for heard by the
/// session, nor what another session's agent looks at.
#[test]
fn a_result_that_the_person_saw_is_told_to_the_session_too() {
	let yard = Yard::new();
	watch_for(&yard, 1);
	let mut run = yard.act("burn 1", &["--as", "quick"]);
	assert_eq!(done(run.env("CLAUDECODE", "1")).0, 75);
	yard.until("is over", |jobs| jobs[0].ended_at.is_some());
	let wait = |session: Option<&str>| {
		let mut command = Command::new(env!("CARGO_BIN_EXE_foreman"));
		command
			.env_remove("CLAUDECODE")
			.env_remove("CLAUDE_CODE_SESSION_ID")
			.env("HOME", yard.home())
			.env("USERPROFILE", yard.home())
			.current_dir(&yard.tree)
			.args(["wait", "1"]);
		if let Some(session) = session {
			command.env("CLAUDE_CODE_SESSION_ID", session);
		}
		done(&mut command)
	};
	assert_eq!(wait(None).0, 0);
	assert_eq!(wait(Some("other")).0, 0);
	assert!(yard.news().contains("nobody waited for"));
}

/// A number that was mistaken shows nothing of another project, and tells no
/// other session; nor is a job of one named to a session.
#[test]
fn a_job_of_another_project_stays_with_that() {
	let yard = Yard::new();
	yard.sql(
		"INSERT INTO jobs (project, piece, kind, command, folder, expects,
			is_alone, most_seconds, asked_at, began_at, ended_at, exit, said)
		 VALUES ('/else', 1, 'quick', 'secret', '/', 1, 0, 60, 1, 1, 2, 0,
			'secret')",
	);
	fs::write(yard.ground.folder.join("notes.md"), "Judge it.").expect("so");
	for words in [&["wait", "1"][..], &["hand", "1", "--then", "../notes.md"]] {
		let (code, said) = yard.by_agent(words);
		assert_eq!(code, 2, "{said}");
		assert!(said.contains("job 1 is of another project"), "{said}");
		assert!(!said.contains("secret") && !said.contains("else"), "{said}");
	}
	let own = processes::own().expect("it is named");
	yard.sql(&format!(
		"UPDATE jobs SET ended_at = NULL, runner = '{own}', is_alone = 1"
	));
	let page = yard.tool("state", json!({}));
	assert!(page.contains("1 job of other projects"), "{page}");
	assert!(!page.contains("else") && !page.contains("job 1,"), "{page}");
	let mut run = yard.act("burn 0", &["--as", "quick"]);
	let mut run = run.spawn().expect("it starts");
	// However long the computer takes to begin.
	let mut said = String::new();
	let mut lines = BufReader::new(run.stderr.take().expect("it is there"));
	while !said.contains("for a job of another project") {
		let count = lines.read_line(&mut said).expect("it reads");
		assert!(count > 0, "it never waited: {said}");
	}
	yard.sql("UPDATE jobs SET ended_at = 3 WHERE id = 1");
	lines.read_to_string(&mut said).expect("it reads");
	assert!(run.wait().expect("it ends").success(), "{said}");
	assert!(!said.contains("W-01, which runs alone"), "{said}");
}

/// The code that says that a job is not over is never that of one that is.
#[test]
fn a_command_that_ends_with_75_is_over() {
	let yard = Yard::new();
	let (code, said) = done(&mut yard.act("fail 75", &["--as", "quick"]));
	assert_eq!(code, 1, "{said}");
	assert!(said.contains("failed with exit code 75"), "{said}");
	assert_eq!(yard.jobs()[0].exit, Some(75));
}

/// Whoever orders a job reads its list, and the runner is another process.
#[cfg(unix)]
#[test]
fn a_list_of_commands_may_be_read_only_once() {
	use std::io::Write;
	let yard = Yard::new();
	let words = ["--piece", "W-1", "--as", "quick", "--each", "/dev/stdin"];
	let mut run = yard
		.runner(&yard.tree, "", &words)
		.stdin(Stdio::piped())
		.spawn()
		.expect("it starts");
	let mut to = run.stdin.take().expect("it is piped");
	to.write_all(b"true\necho two\n").expect("it is written");
	drop(to);
	let done = run.wait_with_output().expect("it ends");
	assert_eq!(done.status.code(), Some(0), "{}", said(&done));
	assert_eq!(yard.jobs()[0].steps, 2);
	let logs = yard.home().join(".claude/foreman/logs");
	let left = fs::read_dir(logs).expect("it is there").count();
	assert_eq!(left, 1, "only the log");
}

/// Writes for how long an agent may watch a job.
fn watch_for(yard: &Yard, seconds: u64) {
	fs::create_dir_all(yard.home().join(".claude")).expect("it is made");
	let text = format!(
		"[machine]\nwait_minutes = 0\n[agents]\nwatch_seconds = {seconds}\n"
	);
	fs::write(yard.home().join(".claude/foreman.toml"), text)
		.expect("it is written");
}

/// A record that is busy for a while does not cost a waiting job its place.
#[test]
fn a_job_waits_on_though_the_record_is_busy() {
	let yard = Yard::new();
	let first = yard
		.act("burn 3", &["--as", "quick", "--alone"])
		.spawn()
		.expect("it runs");
	yard.until("runs", |jobs| {
		jobs.first().is_some_and(|it| it.process.is_some())
	});
	let mut second = yard.act("fail 0", &["--as", "build"]);
	let second = second
		.stdout(std::process::Stdio::piped())
		.spawn()
		.expect("it runs");
	yard.until("waits", |jobs| jobs.len() == 2);
	let mut store = yard.ground.store();
	let write = store.write().expect("it is free");
	std::thread::sleep(Duration::from_millis(6500));
	drop(write);
	for one in [first, second] {
		let ended = one.wait_with_output().expect("it ends");
		assert!(ended.status.success(), "{ended:?}");
	}
}

/// Who goes on with the notes of a job that is over: the agent that is on the
/// piece, a fresh one, or the session itself where no agent is known to have
/// handed the job over.
#[test]
fn the_notes_go_to_who_is_at_work() {
	let yard = Yard::new();
	fs::write(yard.ground.folder.join("notes.md"), "Judge it.").expect("so");
	let news = |count: usize| {
		let given = ["--as", "build", "--then", "../notes.md"];
		let (code, said) = done(&mut yard.act("burn 0", &given));
		assert_eq!(code, 0, "{said}");
		yard.until("are over", |jobs| {
			jobs.len() == count && jobs.iter().all(|it| it.ended_at.is_some())
		});
	};
	let agent = |id: &str| {
		yard.sql(&format!(
			"INSERT INTO agents (id, project, session, piece, title, task,
				began_at, seen_at)
			 SELECT '{id}', project, 'one', 1, 'Mend {id}', 'x', 1, 1
			 FROM pieces"
		));
	};
	news(1);
	let own = yard.news();
	assert!(own.contains("go on yourself: no agent was"), "{own}");
	assert!(!own.contains("start a fresh agent"), "{own}");
	assert!(!own.contains("agent that did so"), "{own}");
	agent("a1");
	news(2);
	let busy = yard.news();
	assert!(busy.contains("Mend a1"), "{busy}");
	assert!(busy.contains("last heard of "), "{busy}");
	assert!(busy.contains("start no other agent beside it"), "{busy}");
	assert!(
		busy.contains("If it has ended since, start a fresh"),
		"{busy}"
	);
	assert!(busy.contains("Judge it."), "{busy}");
	news(3);
	yard.sql("UPDATE agents SET ended_at = 9999999999999");
	let ended = yard.news();
	assert!(ended.contains("start a fresh agent"), "{ended}");
	assert!(!ended.contains("go on yourself"), "{ended}");
}

/// What another computer ran counts only where it says for which commit, and
/// whoever asked is told how it does.
#[test]
fn a_job_elsewhere_says_how_its_code_is_told() {
	let yard = Yard::new();
	fs::write(yard.ground.folder.join("notes.md"), "Judge it.").expect("so");
	let on = ["--as", "build", "--on", "other"];
	let (_, said) = done(&mut yard.act("burn 0", &on));
	assert!(said.contains("foreman-code:"), "{said}");
	let handed = [&on[..], &["--then", "../notes.md"]].concat();
	let (code, said) = done(&mut yard.act("burn 0", &handed));
	assert!(code == 0 && said.contains("foreman-code:"), "{said}");
	assert!(!said.contains("Change nothing"), "{said}");
	yard.until("is over", |jobs| {
		jobs.len() == 2 && jobs[1].ended_at.is_some()
	});
	let news = yard.news();
	assert!(news.contains("foreman-code:"), "{news}");
}

/// A repository within the project's folder is a project of its own: who runs
/// something there is told which one has the piece.
#[test]
fn a_repository_within_another_names_the_one_with_the_piece() {
	let yard = Yard::new();
	let inner = yard.ground.root.join("inner");
	fs::create_dir_all(&inner).expect("it is made");
	common::git(&inner, &["init", "-q"]);
	let run = |id: &str| {
		let words = ["--piece", id, "--as", "build", "--", "git", "status"];
		done(&mut yard.runner(&inner, "", &words))
	};
	let (code, said) = run("W-01");
	assert_eq!(code, 2, "{said}");
	assert!(said.contains("inner has no piece W-01"), "{said}");
	let root = yard.ground.project();
	assert!(
		said.contains(&format!("within {root}, which has")),
		"{said}"
	);
	let (code, said) = run("W-07");
	assert!(code == 2 && said.contains("has no piece W-07"), "{said}");
	assert!(!said.contains("which has it"), "{said}");
}

/// That a job prints nothing for long is said, by the age of its log.
#[test]
fn a_job_that_prints_nothing_says_for_how_long() {
	let yard = Yard::new();
	let mut run = yard
		.act("stay quiet", &["--as", "build"])
		.stdout(std::process::Stdio::null())
		.spawn()
		.expect("it starts");
	let jobs = yard.until("runs", |jobs| {
		jobs.first().is_some_and(|it| it.process.is_some())
	});
	let page = || yard.tool("state", json!({}));
	assert!(!page().contains("no output for"), "{}", page());
	let log = jobs[0].log.as_ref().expect("it has a log");
	let then = std::time::SystemTime::now() - Duration::from_secs(16 * 60 + 5);
	fs::File::options()
		.append(true)
		.open(log)
		.and_then(|file| file.set_modified(then))
		.expect("it is set");
	assert!(page().contains("no output for 16 min"), "{}", page());
	yard.sql("UPDATE jobs SET stop_asked_at = 1 WHERE id = 1");
	run.wait().expect("it ends");
	assert!(is_gone("stay quiet"));
}

/// Of a fault that is put into a copy the session can say so: the folder is not
/// said to hold it, while one that was put there before still may be.
#[test]
fn a_fault_in_a_copy_is_said_to_be_there() {
	let yard = Yard::new();
	let run = |act: &str, words: &[&str]| done(&mut yard.act(act, words));
	let page = || yard.tool("state", json!({}));
	fs::write(yard.tree.join("a.txt"), "being worked on").expect("written");
	let copy = ["--as", "break", "--why", "tests see it", "--in-copy"];
	run("fail 1", &copy);
	assert!(!page().contains("may still hold a fault"), "{}", page());
	let whole = yard.tool("state", json!({"piece": "W-01"}));
	assert!(
		whole.contains("in a copy, by its session's word"),
		"{whole}"
	);
	run("fail 1", &["--as", "break", "--why", "here"]);
	run("fail 1", &copy);
	assert!(page().contains("may still hold a fault"), "{}", page());
	let (code, said) = run("fail 1", &["--as", "quick", "--in-copy"]);
	assert!(code == 2 && said.contains("is for break"), "{said}");
}

/// What lands with a check that failed or was not run lands all the same. The
/// session is asked why, once, and what it says stays with the piece.
#[test]
fn a_landing_without_a_check_asks_why_once() {
	let yard = Yard::new();
	yard.tool("state", json!({}));
	assert!(!yard.news().contains("Landed"));
	done(&mut yard.act("fail 3", &["--as", "full"]));
	let root = &yard.ground.root;
	git(root, &["merge", "-q", "--no-ff", "-m", "bring", "side"]);
	yard.tool("state", json!({}));
	let asked = yard.news();
	assert!(asked.contains("W-01 with "), "{asked}");
	assert!(asked.contains("full checks failed: exit code 3"), "{asked}");
	assert!(asked.contains("no review,"), "{asked}");
	assert!(!yard.news().contains("Landed"), "it is asked once");
	let piece = || yard.tool("state", json!({"piece": "W-01"}));
	assert!(piece().contains("no reason was given"), "{}", piece());
	yard.tool(
		"piece",
		json!({"action": "explain", "piece": "W-01",
			"why": "That test fails on the main branch too"}),
	);
	assert!(piece().contains("why: That test fails on"), "{}", piece());
	assert!(!yard.news().contains("Landed"));
	let given = json!({"session": "one", "folder": root, "tool": "piece",
		"input": {"action": "explain", "piece": "W-09", "why": "x"}});
	let said = ask::answer(&yard.home(), "tool", &given);
	assert!(said.is_err());
}

/// A job in a folder without the code of its piece is refused before it takes
/// its time, and says where to run it; whoever means other code can say so, and
/// is then told where the result is from.
#[test]
fn a_job_in_a_folder_with_other_code_is_refused() {
	let yard = Yard::new();
	let root = yard.ground.root.clone();
	let run = |folder: &Path, words: &[&str]| {
		let words = [words, &["--", "git", "--version"]].concat();
		done(&mut yard.runner(folder, "", &words))
	};
	let quick = ["--piece", "W-01", "--as", "quick"];
	let (code, said) = run(&root, &quick);
	assert_eq!(code, 2, "{said}");
	let tree =
		foreman::project::written(&yard.tree.canonicalize().expect("there"));
	assert!(said.contains(&format!("Run foreman in {tree}")), "{said}");
	assert_eq!(yard.jobs().len(), 0);
	// Nothing is handed over for later either.
	let notes = yard.ground.folder.join("notes.md");
	fs::write(&notes, "Judge it.").expect("so");
	let notes = notes.to_str().expect("a text");
	let (code, said) = run(&root, &[&quick[..], &["--then", notes]].concat());
	assert_eq!(code, 2, "{said}");
	// Another folder at the piece's commit has its code, and so does the wave's
	// once the piece is in it.
	let other = yard.ground.folder.join("other");
	let at = other.to_str().expect("a text");
	git(&root, &["worktree", "add", "-q", "--detach", at, "side"]);
	assert_eq!(run(&other, &quick).0, 0);
	let wave = yard.ground.worktree("wave");
	assert_eq!(run(&wave, &quick).0, 2);
	git(&wave, &["merge", "-q", "--no-ff", "-m", "bring", "side"]);
	assert_eq!(run(&wave, &quick).0, 0);
	// To measure other code may be the point, and another computer has its own.
	for more in [
		&["--piece", "W-01", "--as", "measure"][..],
		&["--piece", "W-01", "--as", "system", "--on", "far"],
	] {
		assert_eq!(run(&root, more).0, 0);
	}
	// A piece without a commit is where the main branch is; its changes are
	// not.
	let fresh = yard.ground.worktree("fresh");
	yard.tool(
		"piece",
		json!({"action": "start", "name": "Fresh", "worktree": fresh}),
	);
	let quick = ["--piece", "W-02", "--as", "quick"];
	assert_eq!(run(&root, &quick).0, 0);
	fs::write(fresh.join("new.txt"), "x").expect("it is written");
	let (code, said) = run(&root, &quick);
	assert_eq!(code, 2, "{said}");
	assert_eq!(run(&fresh, &quick).0, 0);
	git(&fresh, &["add", "new.txt"]);
	let (code, said) = run(&root, &[&quick[..], &["--anyway"]].concat());
	assert_eq!(code, 0, "{said}");
	let page = yard.tool("state", json!({"piece": "W-02"}));
	let from = format!("quick checks ran in {}", yard.ground.project());
	assert!(page.contains(&from), "{page}");
	assert!(page.contains("where 1 file is other than here"), "{page}");
}

/// An agent writes down where it is without knowing its piece, and who wrote it
/// is said only where that is known.
#[test]
fn an_agent_keeps_a_note_on_its_piece() {
	let yard = Yard::new();
	let note = |folder: &Path, words: &[&str], comes_in: &str| {
		let mut command = Command::new(env!("CARGO_BIN_EXE_foreman"));
		command
			.arg("note")
			.args(words)
			.current_dir(folder)
			.env("HOME", yard.home())
			.env("USERPROFILE", yard.home())
			.stdin(Stdio::piped())
			.stdout(Stdio::piped())
			.stderr(Stdio::piped());
		let mut child = command.spawn().expect("it starts");
		let mut input = child.stdin.take().expect("it is there");
		let _ = std::io::Write::write_all(&mut input, comes_in.as_bytes());
		drop(input);
		let output = child.wait_with_output().expect("it ends");
		(output.status.success(), said(&output))
	};
	let began = |id: &str, title: &str| {
		let told = json!({"session": "one", "folder": yard.ground.root,
			"told": [{"what": "began", "id": id, "title": title,
				"task": "W-01"}]});
		ask::answer(&yard.home(), "agents", &told).expect("it is told");
	};
	let (is_kept, text) = note(&yard.tree, &["Nobody", "works."], "");
	assert!(is_kept && text.contains("kept for W-01"), "{text}");
	began("a1", "Mend it");
	assert!(note(&yard.tree, &[], "# Left\n- the 'second' bound\n").0);
	began("a2", "Look");
	fs::write(yard.ground.folder.join("n.md"), "From a file.").expect("made");
	let file = ["--piece", "W-01", "--file", "../n.md"];
	assert!(note(&yard.ground.root, &file, "").0);
	// The main checkout is no piece's, whatever has the same code: there it has
	// to be named.
	yard.tool(
		"piece",
		json!({"action": "start", "name": "Fresh",
			"worktree": yard.ground.worktree("fresh")}),
	);
	let (is_kept, text) = note(&yard.ground.root, &["On", "what?"], "");
	assert!(!is_kept && text.contains("--piece"), "{text}");
	for (words, comes_in, why) in [
		(&[][..], " \n", "is empty"),
		(&["--file", "gone.md"], "", "cannot be read"),
		(&["--file", "../n.md", "too"], "", "not both"),
		(&["--pice", "W-01", "x"], "", "no option --pice"),
		(&["--piece", "W-77", "x"], "", "W-77"),
		(&[], &*"x".repeat(25 * 1024), "longer than 24 KB"),
	] {
		let (is_kept, text) = note(&yard.tree, words, comes_in);
		assert!(!is_kept && text.contains(why), "{why}: {text}");
	}
	let store = yard.ground.store();
	let on = foreman::piece::Subject::Piece(foreman::piece::PieceId(1));
	let project = yard.ground.project();
	let notes = foreman::agent_notes::on(store.read(), &project, &on);
	let notes: Vec<_> = notes
		.expect("they are read")
		.into_iter()
		.map(|it| (it.by.name.clone().unwrap_or_default(), it.gist()))
		.collect();
	let expected = [
		("one of \"Mend it\", \"Look\"", "From a file."),
		("Mend it", "Left the 'second' bound"),
		("the session", "Nobody works."),
	];
	let expected = expected.map(|(by, text)| (by.into(), text.into()));
	assert_eq!(notes, expected);
}

/// A job that began though others still use what it needs says so to whoever
/// watches it, by what it is: its result may be slow or late for that.
#[test]
fn a_job_that_began_anyway_says_what_it_waited_for() {
	let yard = Yard::new();
	let mut run = yard
		.act("rest 4", &["--as", "build"])
		.spawn()
		.expect("it starts");
	yard.until("begins", |jobs| {
		jobs.first().is_some_and(|job| job.began_at.is_some())
	});
	// As the line leaves it once the patience is over.
	yard.sql("UPDATE jobs SET busy = 'memory'");
	let (code, text) = yard.by_agent(&["wait", "1"]);
	assert_eq!(code, 0, "{text}");
	let words = "foreman: job 1 waited long enough for memory that other \
	             programs hold, and began anyway.";
	assert!(text.contains(words), "{text}");
	run.wait().expect("it ends");
}

/// Its command runs here, so it has the computer as little to itself as any
/// other. What it is called only has those of one name take turns.
#[test]
fn a_job_under_another_name_takes_turns_with_all_that_run_here() {
	let yard = Yard::new();
	watch_for(&yard, 1);
	fs::write(yard.ground.folder.join("notes.md"), "Judge it.").expect("so");
	let start = |act: &str, options: &[&str]| {
		let all = [&["--as", "build", "--gb", "1"], options].concat();
		yard.act(act, &all).spawn().expect("it starts")
	};
	let mut all = vec![start("stay ci", &["--on", "ci"])];
	begins("stay ci");
	all.push(start("stay again", &["--on", "ci"]));
	// By this the record says while it waits that it will run here.
	yard.until("is in line", |jobs| {
		jobs.get(1)
			.is_some_and(|it| it.process.as_deref() == Some(""))
	});
	all.push(start("stay alone", &["--alone"]));
	yard.until("waits too", |jobs| jobs.len() == 3);
	thread::sleep(Duration::from_millis(2500));
	let jobs = yard.jobs();
	let began = [0, 1, 2].map(|at| jobs[at].began_at.is_some());
	assert_eq!(began, [true, false, false]);
	assert_eq!(jobs[2].process, None, "it was given no name");

	// A computer that gets this name meanwhile changes nothing for these.
	let own = yard.home().join(".claude/foreman.toml");
	let set = fs::read_to_string(&own).expect("it reads");
	fs::write(&own, format!("{set}[computers.ci]\nssh = \"ci\"\n"))
		.expect("it is written");
	let (code, text) = yard.by_agent(&["wait", "1"]);
	assert_eq!(code, 75, "{text}");
	assert!(text.contains("so this runs here"), "{text}");
	let (code, text) = yard.by_agent(&["hand", "2", "--then", "../notes.md"]);
	assert!(code == 0 && text.contains("foreman-code:"), "{text}");

	yard.sql("UPDATE jobs SET stop_asked_at = 1");
	for mut it in all {
		it.wait().expect("it ends");
	}
	yard.until("are over", |jobs| {
		jobs.iter().all(|it| it.ended_at.is_some())
	});
}

/// What else uses the computer is in its way as in that of any other job.
#[test]
fn a_job_under_another_name_waits_while_the_computer_is_really_full() {
	let yard = Yard::new();
	fs::create_dir_all(yard.home().join(".claude")).expect("it is made");
	let text = "[machine]\nwait_minutes = 9\nshare_gb = 200000\n";
	fs::write(yard.home().join(".claude/foreman.toml"), text)
		.expect("it is written");
	let words = [
		"--piece", "W-1", "--as", "quick", "--gb", "100000", "--on", "ci",
		"--", "git", "status",
	];
	let mut run = yard
		.runner(&yard.tree, "", &words)
		.spawn()
		.expect("it starts");
	let jobs = yard.until("waits for others, or is over", |jobs| {
		jobs.first()
			.is_some_and(|it| it.busy.is_some() || it.ended_at.is_some())
	});
	assert_eq!(jobs[0].busy.as_deref(), Some("memory"));
	assert_eq!(jobs[0].began_at, None);
	yard.sql("UPDATE jobs SET stop_asked_at = 1");
	run.wait().expect("it ends");
}

/// Where it runs was settled as it joined the line, and it counts by that. A
/// computer that got its name since then does not take it away.
#[test]
fn a_job_that_counts_here_runs_here_whatever_the_settings_say_since() {
	let yard = Yard::new();
	yard.sql(&format!(
		"INSERT INTO jobs (project, piece, kind, command, folder, host,
			expects, is_alone, most_seconds, asked_at, process)
		 VALUES ('{}', 1, 'quick', 'x', '/', 'ci', 1, 0, 60, 1, '')",
		yard.ground.project()
	));
	let own = yard.home().join(".claude/foreman.toml");
	let set = fs::read_to_string(&own).unwrap_or_default();
	fs::create_dir_all(yard.home().join(".claude")).expect("it is made");
	let more = "[computers.ci]\nssh = \"ci\"\nprogram = \"x\"\n";
	fs::write(&own, format!("{set}{more}")).expect("it is written");
	let words = [
		"--job",
		"1",
		"--piece",
		"W-01",
		"--as",
		"quick",
		"--on",
		"ci",
		"--",
		"git",
		"--version",
	];
	let mut runs = yard.runner(&yard.tree, "", &words);
	// Nothing outside is to be asked, should it want to go there.
	let none = yard.home().join("none");
	runs.env("FOREMAN_TEST_SSH", &none)
		.env("FOREMAN_TEST_SFTP", &none);
	let (code, said) = done(&mut runs);
	assert_eq!(code, 0, "{said}");
	let job = &yard.jobs()[0];
	assert!(job.process.as_ref().is_some_and(|it| !it.is_empty()));
}

/// What counts for another computer, and was not held to the room here, does
/// not run here where that one's name is gone from the settings since.
#[test]
fn a_job_for_a_computer_that_the_settings_lost_does_not_run_here() {
	let yard = Yard::new();
	yard.sql(&format!(
		"INSERT INTO jobs (project, piece, kind, command, folder, host,
			expects, is_alone, most_seconds, asked_at)
		 VALUES ('{}', 1, 'quick', 'x', '/', 'ci', 1, 0, 60, 1)",
		yard.ground.project()
	));
	let words = [
		"--job",
		"1",
		"--piece",
		"W-01",
		"--as",
		"quick",
		"--on",
		"ci",
		"--",
		"git",
		"--version",
	];
	let (code, said) = done(&mut yard.runner(&yard.tree, "", &words));
	assert_ne!(code, 0, "{said}");
	assert!(
		said.contains("ci is not in your settings any more"),
		"{said}"
	);
	let job = &yard.jobs()[0];
	assert_eq!(job.process, None, "nothing of it ran here");
	assert!(job.ended_at.is_some() && !job.has_passed(), "{job:#?}");
}

/// Whoever had something run has to know that it did not run, also where the
/// record became too new only once the job was ordered: what its runner says
/// then reaches them by a file.
#[test]
fn a_command_that_a_newer_record_keeps_from_running_is_told_of_as_not_run() {
	let yard = Yard::new();
	yard.ground.is_newer(99);
	let words = ["--piece", "W-01", "--as", "build"];
	let command = ["--", "git", "init", "-q", "made"];
	let run = |more: &[&str]| {
		let all = [&words[..], more, &command].concat();
		done(&mut yard.runner(&yard.tree, "", &all))
	};
	let is_told = |said: &str| {
		said.contains("the command was not run: foreman was updated")
			&& said.contains("any open chat")
	};
	let (code, said) = run(&[]);
	assert!(code == 2 && is_told(&said), "{code}: {said}");
	let logs = yard.home().join(".claude/foreman/logs");
	fs::create_dir_all(&logs).expect("it is made");
	let (code, said) = run(&["--job", "7"]);
	assert!(code == 2 && is_told(&said), "{code}: {said}");
	let left = fs::read_to_string(logs.join("refused-7.txt"));
	let left = left.expect("the runner says why");
	assert!(is_told(&left), "{left}");
	assert!(!yard.tree.join("made").exists());
}
