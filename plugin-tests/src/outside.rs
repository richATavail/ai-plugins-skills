//! What lies outside the engine: files, programs, a database. Asked in JSON, by
//! `testing.js`.

use std::{
	cell::RefCell,
	collections::BTreeMap,
	env, fs,
	io::{self, Write},
	path::{Path, PathBuf},
	process::{Command, Stdio},
	sync::{Mutex, PoisonError, mpsc::Sender},
	thread,
	time::{Duration, UNIX_EPOCH},
};

use rusqlite::Connection;
use serde_json::{Value, json};
use url::Url;

/// How long a program that a test started may take.
pub const PATIENCE: Duration = Duration::from_secs(120);

/// Held while a program is started. A Mac makes a pipe first and only then keeps
/// it from other programs; one started in between would hold it open too, and
/// whoever reads from it would wait for an end that does not come.
static STARTING: Mutex<()> = Mutex::new(());

/// Why something could not be done, with the system's name for it.
struct Why {
	/// In words.
	words: String,
	/// `ENOENT` where something is not there.
	code: Option<&'static str>,
}

impl From<io::Error> for Why {
	fn from(why: io::Error) -> Self {
		let code = match why.kind() {
			io::ErrorKind::NotFound => Some("ENOENT"),
			io::ErrorKind::AlreadyExists => Some("EEXIST"),
			io::ErrorKind::PermissionDenied => Some("EACCES"),
			_ => None,
		};
		let words = code
			.map_or_else(|| why.to_string(), |code| format!("{code}: {why}"));
		Self { words, code }
	}
}

impl From<String> for Why {
	fn from(words: String) -> Self {
		Self { words, code: None }
	}
}

impl From<rusqlite::Error> for Why {
	fn from(why: rusqlite::Error) -> Self {
		why.to_string().into()
	}
}

/// The answer to a request, or why there is none, as the engine reads it.
fn told(gave: Result<Value, Why>) -> String {
	match gave {
		Ok(gave) => json!({ "gave": gave }),
		Err(why) => json!({ "failed": why.words, "code": why.code }),
	}
	.to_string()
}

/// What of the surroundings outlasts a request.
pub struct Outside {
	/// Where it is told how a program that was started went.
	ended: Sender<(u32, String)>,
	/// Databases that are held open.
	held: RefCell<Vec<Option<Connection>>>,
}

impl Outside {
	/// One that tells there how programs went.
	pub fn new(ended: Sender<(u32, String)>) -> Self {
		Self {
			ended,
			held: RefCell::default(),
		}
	}

	/// Answers a request.
	pub fn answer(&self, what: &str, input: &str) -> String {
		let input: Value = serde_json::from_str(input).unwrap_or_default();
		told(match what {
			"hold" => self.hold(&input),
			"let_go" => {
				let at = input.as_u64().and_then(|at| usize::try_from(at).ok());
				let mut held = self.held.borrow_mut();
				if let Some(held) = at.and_then(|at| held.get_mut(at)) {
					*held = None;
				}
				Ok(Value::Null)
			}
			"run" => program(&input),
			_ => plain(what, &input),
		})
	}

	/// Starts a program beside the test.
	pub fn start(&self, id: u32, input: String) {
		let ended = self.ended.clone();
		thread::spawn(move || {
			let input: Value = serde_json::from_str(&input).unwrap_or_default();
			let _ = ended.send((id, told(program(&input))));
		});
	}

	/// Opens a database, does something in it, and keeps it open.
	fn hold(&self, input: &Value) -> Result<Value, Why> {
		let connection = Connection::open(path(input, "path"))?;
		connection.execute_batch(text(input, "sql"))?;
		let mut held = self.held.borrow_mut();
		held.push(Some(connection));
		Ok(json!(held.len() - 1))
	}
}

/// A field that is a text; empty where it is none.
fn text<'a>(input: &'a Value, name: &str) -> &'a str {
	input[name].as_str().unwrap_or_default()
}

/// A field that is a path.
fn path(input: &Value, name: &str) -> PathBuf {
	PathBuf::from(text(input, name))
}

/// Answers a request that nothing remains of.
fn plain(what: &str, input: &Value) -> Result<Value, Why> {
	let one = input.as_str().unwrap_or_default();
	Ok(match what {
		"exists" => json!(Path::new(one).exists()),
		"make_folder" if input["recursive"] == true => {
			fs::create_dir_all(path(input, "path"))?;
			Value::Null
		}
		"make_folder" => {
			fs::create_dir(path(input, "path"))?;
			Value::Null
		}
		"temporary" => {
			let begin = Path::new(one);
			let folder = begin.parent().unwrap_or(Path::new("."));
			let name = begin.file_name().unwrap_or_default();
			let made = tempfile::Builder::new()
				.prefix(name)
				.disable_cleanup(true)
				.tempdir_in(folder)?;
			json!(made.path().to_string_lossy())
		}
		"temporary_folder" => json!(env::temp_dir().to_string_lossy()),
		"read" => json!(fs::read_to_string(one)?),
		"write" => {
			fs::write(path(input, "path"), text(input, "text"))?;
			Value::Null
		}
		"real" => json!(real(Path::new(one))?),
		"copy" => {
			fs::copy(path(input, "from"), path(input, "to"))?;
			Value::Null
		}
		"remove" => remove(input)?,
		"link" => {
			link(&path(input, "to"), &path(input, "at"))?;
			Value::Null
		}
		"about" => {
			let about = fs::metadata(one)?;
			let changed = about.modified()?.duration_since(UNIX_EPOCH);
			let changed = changed.unwrap_or_default().as_secs_f64() * 1000.0;
			json!({ "size": about.len(), "mtimeMs": changed })
		}
		"list" => list(Path::new(one))?,
		"join" => {
			let parts = input.as_array().into_iter().flatten();
			let parts: Vec<&str> = parts.filter_map(Value::as_str).collect();
			json!(joined(&parts))
		}
		"path_of" => {
			let address = Url::parse(one).map_err(|why| why.to_string())?;
			let path = address
				.to_file_path()
				.map_err(|()| format!("{one} is no file"))?;
			json!(path.to_string_lossy())
		}
		"address" => address(input)?,
		"environment" => json!(
			env::vars_os()
				.map(|(name, value)| (
					name.to_string_lossy().into_owned(),
					value.to_string_lossy().into_owned()
				))
				.collect::<BTreeMap<_, _>>()
		),
		"platform" => json!(match env::consts::OS {
			"macos" => "darwin",
			"windows" => "win32",
			other => other,
		}),
		_ => return Err(format!("nothing is known of `{what}`").into()),
	})
}

/// The parts of a path as one, without `.` and `..` in it.
fn joined(parts: &[&str]) -> String {
	let mut path = PathBuf::new();
	let whole = parts.join(std::path::MAIN_SEPARATOR_STR);
	for part in Path::new(&whole).components() {
		match part {
			std::path::Component::CurDir => {}
			std::path::Component::ParentDir if path.file_name().is_some() => {
				path.pop();
			}
			part => path.push(part),
		}
	}
	path.to_string_lossy().into_owned()
}

/// Where a path leads without links, written as people do: Rust gives those of
/// Windows with a `\\?\` in front.
pub fn real(path: &Path) -> io::Result<String> {
	let found = path.canonicalize()?.to_string_lossy().into_owned();
	Ok(found
		.strip_prefix(r"\\?\")
		.map_or(found.clone(), str::to_owned))
}

/// Removes a file, or a folder with all in it.
fn remove(input: &Value) -> io::Result<Value> {
	let path = path(input, "path");
	let about = fs::symlink_metadata(&path);
	let done = match about {
		Err(why) => Err(why),
		Ok(about) if about.is_dir() && input["recursive"] == true => {
			fs::remove_dir_all(&path)
		}
		Ok(_) => fs::remove_file(&path),
	};
	match done {
		Err(why)
			if input["force"] == true
				&& why.kind() == io::ErrorKind::NotFound =>
		{
			Ok(Value::Null)
		}
		done => done.map(|()| Value::Null),
	}
}

/// What is in a folder, by name.
fn list(folder: &Path) -> io::Result<Value> {
	let mut all = Vec::new();
	for entry in fs::read_dir(folder)? {
		let entry = entry?;
		let kind = entry.file_type()?;
		let kind = if kind.is_file() {
			"file"
		} else if kind.is_dir() {
			"folder"
		} else {
			"other"
		};
		all.push((entry.file_name().to_string_lossy().into_owned(), kind));
	}
	all.sort_unstable();
	let all = all
		.iter()
		.map(|(name, kind)| json!({ "name": name, "kind": kind }));
	Ok(all.collect())
}

/// Makes a link to a folder or file.
#[cfg(unix)]
fn link(to: &Path, at: &Path) -> io::Result<()> {
	std::os::unix::fs::symlink(to, at)
}

/// Makes a link to a folder or file.
#[cfg(windows)]
fn link(to: &Path, at: &Path) -> io::Result<()> {
	if to.is_dir() {
		std::os::windows::fs::symlink_dir(to, at)
	} else {
		std::os::windows::fs::symlink_file(to, at)
	}
}

/// The parts of an address that the plugins ask for.
fn address(input: &Value) -> Result<Value, Why> {
	let base = input["base"].as_str().map(Url::parse).transpose();
	let base = base.map_err(|why| why.to_string())?;
	let address = Url::options()
		.base_url(base.as_ref())
		.parse(text(input, "text"))
		.map_err(|why| why.to_string())?;
	let after = |sign: char, part: Option<&str>| {
		part.filter(|it| !it.is_empty())
			.map_or_else(String::new, |it| format!("{sign}{it}"))
	};
	let host = address.host_str().unwrap_or_default();
	let port = address.port().map_or_else(String::new, |it| it.to_string());
	Ok(json!({
		"href": address.as_str(),
		"origin": address.origin().ascii_serialization(),
		"protocol": format!("{}:", address.scheme()),
		"username": address.username(),
		"password": address.password().unwrap_or_default(),
		"host": if port.is_empty() { host.to_owned() } else { format!("{host}:{port}") },
		"hostname": host,
		"port": port,
		"pathname": address.path(),
		"search": after('?', address.query()),
		"hash": after('#', address.fragment()),
	}))
}

/// Runs a program to its end.
fn program(input: &Value) -> Result<Value, Why> {
	let argv: Vec<&str> = input["argv"]
		.as_array()
		.into_iter()
		.flatten()
		.filter_map(Value::as_str)
		.collect();
	let (file, args) =
		argv.split_first().ok_or_else(|| "no program".to_owned())?;
	let mut command = Command::new(file);
	command
		.args(args)
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped());
	if let Some(folder) = input["cwd"].as_str() {
		command.current_dir(folder);
	}
	if let Some(all) = input["env"].as_object() {
		let all = all
			.iter()
			.filter_map(|(name, value)| Some((name, value.as_str()?)));
		command.env_clear().envs(all);
	}
	let mut child = {
		let _one = STARTING.lock().unwrap_or_else(PoisonError::into_inner);
		command.spawn()?
	};
	let given = text(input, "input").to_owned();
	let read = child.stdin.take();
	// Beside it, since it may print before it has read all.
	let gives = thread::spawn(move || {
		// One that ends without reading it is judged by how it ended.
		read.map(|mut read| read.write_all(given.as_bytes()))
	});
	let ran = child.wait_with_output()?;
	let _ = gives.join();
	Ok(json!({
		"code": ran.status.code().unwrap_or(-1),
		"stdout": String::from_utf8_lossy(&ran.stdout),
		"stderr": String::from_utf8_lossy(&ran.stderr),
	}))
}

#[cfg(all(test, unix))]
mod tests {
	use std::time::Instant;

	use super::*;

	/// A program that reads to the end of its input must not wait for another
	/// that was started at the same moment.
	#[test]
	fn programs_do_not_hold_each_others_input() {
		thread::scope(|scope| {
			for _ in 0..40 {
				scope.spawn(|| {
					program(&json!({ "argv": ["sleep", "2"] })).is_ok()
				});
			}
			let readers: Vec<_> = (0..40)
				.map(|_| {
					scope.spawn(|| {
						let begun = Instant::now();
						let ran =
							program(&json!({ "argv": ["cat"], "input": "x" }));
						assert!(ran.is_ok_and(|it| it["stdout"] == "x"));
						begun.elapsed()
					})
				})
				.collect();
			for reader in readers {
				let took = reader.join().expect("it ends");
				assert!(took < Duration::from_millis(1500), "{took:?}");
			}
		});
	}
}
