//! Opening a web page in the person's browser.

use std::{
	env,
	process::{Command, Stdio},
	thread,
	time::{Duration, Instant},
};

use url::Url;

use crate::input::is_plain_web;

/// How long it is waited whether the program that opens it fails.
const PATIENCE: Duration = Duration::from_millis(1500);

/// The program of this system that opens an address, with what comes before
/// that.
const fn opener() -> (&'static str, &'static [&'static str]) {
	if cfg!(target_os = "macos") {
		("/usr/bin/open", &[])
	} else if cfg!(windows) {
		("rundll32.exe", &["url.dll,FileProtocolHandler"])
	} else {
		("xdg-open", &[])
	}
}

/// Opens an address in the browser of this computer. No shell reads it.
///
/// # Errors
/// Why there is no page to be seen: the person sits at another computer, or no
/// browser could be started.
pub(crate) fn open(address: &str) -> Result<(), String> {
	let is_set = |name| env::var_os(name).is_some_and(|it| !it.is_empty());
	if is_set("SSH_CONNECTION") || is_set("SSH_TTY") {
		return Err("this runs over SSH, away from your browser".to_owned());
	}
	let url = Url::parse(address).ok().filter(|_| is_plain_web(address));
	let Some(url) = url else {
		return Err("it is no address of a web page".to_owned());
	};
	let (program, before) = opener();
	let mut child = Command::new(program)
		.args(before)
		.arg(url.as_str())
		.stdin(Stdio::null())
		.stdout(Stdio::null())
		.stderr(Stdio::null())
		.spawn()
		.map_err(|error| format!("{program} could not be started: {error}"))?;
	let since = Instant::now();
	while since.elapsed() < PATIENCE {
		match child.try_wait() {
			Ok(Some(status)) if !status.success() => {
				return Err(format!("{program} ended: {status}"));
			}
			Ok(None) => thread::sleep(Duration::from_millis(20)),
			_ => break,
		}
	}
	Ok(())
}
