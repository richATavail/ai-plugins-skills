//! What the tests share: the cases that hold what the Python scripts gave.

// Each test file is a crate of its own, and none uses all of this.
#![allow(dead_code)]

use std::{
	env, fs,
	io::Write,
	path::{Path, PathBuf},
	process::{Command, Stdio},
};

use base64::{Engine, prelude::BASE64_STANDARD};
use serde_json::{Map, Value};

/// The top of the repository. Tests built on one computer to be run on another
/// are told where its files are there.
pub fn repository() -> PathBuf {
	env::var_os("REVIEW_REPOSITORY").map_or_else(
		|| Path::new(env!("CARGO_MANIFEST_DIR")).join(".."),
		PathBuf::from,
	)
}

/// The program under test; as for [`repository`], a test may be told where.
fn program() -> PathBuf {
	env::var_os("REVIEW_PROGRAM").map_or_else(
		|| env!("CARGO_BIN_EXE_adversarial-review").into(),
		PathBuf::from,
	)
}

/// The cases in a file of `contract/adversarial-review`.
pub fn cases(name: &str) -> Vec<Value> {
	let path = repository().join("contract/adversarial-review").join(name);
	let text = fs::read_to_string(path).expect("the cases are there");
	let cases: Vec<Value> = serde_json::from_str(&text).expect("it is JSON");
	assert!(!cases.is_empty(), "no cases in {name}");
	cases
}

/// A file's bytes, as a case holds them: text, or else in base64.
pub fn bytes(held: &Value) -> Vec<u8> {
	match held {
		Value::String(text) => text.clone().into_bytes(),
		other => {
			let code = other["base64"].as_str().expect("base64");
			BASE64_STANDARD.decode(code).expect("it is base64")
		}
	}
}

/// Writes a case's files into a folder.
pub fn put(folder: &Path, files: &Map<String, Value>) {
	for (name, held) in files {
		let path = folder.join(name);
		let above = path.parent().expect("it is in a folder");
		fs::create_dir_all(above).expect("the folder can be made");
		fs::write(&path, bytes(held)).expect("the file can be written");
	}
}

/// The words of a refusal that both programs must name: the file and line, or
/// the field, or the path. How each puts it is its own.
pub fn must_name(refusal: &str) -> Vec<String> {
	let line = refusal
		.split_once(": ")
		.map(|(place, _)| place.to_owned())
		.filter(|place| place.contains(" line ") || place.contains(".json"));
	// The rest of a malformed verdict is shown as Python writes an object.
	let is_shown = refusal.starts_with("malformed");
	let quoted = refusal
		.split('\'')
		.skip(1)
		.step_by(2)
		.take(usize::from(!is_shown))
		.map(str::to_owned);
	line.into_iter().chain(quoted).collect()
}

/// Runs git in a folder, with no settings of the computer's.
pub fn git(folder: &Path, arguments: &[&str]) -> String {
	let ran = Command::new("git")
		.arg("-C")
		.arg(folder)
		.args(arguments)
		.env(
			"GIT_CONFIG_GLOBAL",
			if cfg!(windows) { "NUL" } else { "/dev/null" },
		)
		.env("GIT_CONFIG_NOSYSTEM", "1")
		.output()
		.expect("git runs");
	let why = String::from_utf8_lossy(&ran.stderr);
	assert!(ran.status.success(), "git {arguments:?}: {why}");
	String::from_utf8(ran.stdout).expect("it is text")
}

/// Has the program do a job, in a home folder of the test's own.
pub fn job(
	home: &Path,
	words: [&str; 2],
	given: &Value,
) -> Result<Value, String> {
	job_with(home, words, given, None)
}

/// The same with the folder that Claude Code keeps its own settings in, where a
/// person moved that.
pub fn job_with(
	home: &Path,
	words: [&str; 2],
	given: &Value,
	config: Option<&Path>,
) -> Result<Value, String> {
	let mut command = Command::new(program());
	// The tests may run in a session of a person who did.
	command.env_remove("CLAUDE_CONFIG_DIR");
	if let Some(config) = config {
		command.env("CLAUDE_CONFIG_DIR", config);
	}
	let mut child = command
		.args(words)
		.env("HOME", home)
		.env("USERPROFILE", home)
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.expect("the program starts");
	let mut stdin = child.stdin.take().expect("it reads");
	let sent = stdin.write_all(given.to_string().as_bytes());
	drop((stdin, sent));
	let ended = child.wait_with_output().expect("it ends");
	if ended.status.success() {
		return Ok(serde_json::from_slice(&ended.stdout).expect("it is JSON"));
	}
	let why = String::from_utf8(ended.stderr).expect("it is text");
	assert_eq!(why.trim_end().lines().count(), 1, "{why}");
	Err(why.trim_end().to_owned())
}

/// A path with every link in it followed, as the program tells paths.
pub fn real(path: &Path) -> PathBuf {
	let real = path.canonicalize().expect("it is there");
	let text = real.to_str().expect("a text");
	text.strip_prefix(r"\\?\").unwrap_or(text).into()
}

/// What `adversarial-review read` prints for the project of a folder.
pub fn read(home: &Path, project: &Path) -> Vec<Value> {
	let output = Command::new(program())
		.args(["read", "--project"])
		.arg(project)
		.env_remove("CLAUDE_CONFIG_DIR")
		.env("HOME", home)
		.env("USERPROFILE", home)
		.output()
		.expect("it runs");
	let why = String::from_utf8_lossy(&output.stderr).into_owned();
	assert!(output.status.success(), "{why}");
	let found: Value =
		serde_json::from_slice(&output.stdout).expect("it is JSON");
	assert_eq!(found["format"], 1);
	found["reviews"].as_array().expect("a list").clone()
}
