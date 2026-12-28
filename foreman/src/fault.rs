//! Keeps a fault in a built-in tool from taking the rest down.
//!
//! The ledger's and the reviews' code runs in this program. Each was a program
//! of its own, whose panic ended only itself, and it stays so: a panic in it is
//! caught, and said where the tool would have been.

use std::{
	cell::{Cell, RefCell},
	panic::{self, AssertUnwindSafe, PanicHookInfo},
	sync::Mutex,
	thread::{self, ThreadId},
};

/// What the last panic of a thread said that was not to be heard: see
/// [`watch_terminal`].
static ELSEWHERE: Mutex<Option<String>> = Mutex::new(None);

thread_local! {
	/// Whether what this thread does now is guarded.
	static IS_GUARDED: Cell<bool> = const { Cell::new(false) };
	/// What the last panic that was caught here said, and where it was.
	static SAID: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// What a panic said, and where it was.
fn words(info: &PanicHookInfo<'_>) -> String {
	let given = info.payload();
	let words = given
		.downcast_ref::<&str>()
		.copied()
		.or_else(|| given.downcast_ref::<String>().map(String::as_str))
		.unwrap_or("it has no words for it");
	let at = info.location().map_or_else(String::new, |at| {
		let file = at.file().replace('\\', "/");
		let file = file.rsplit('/').next().unwrap_or_default();
		format!(" ({file}:{})", at.line())
	});
	format!("{words}{at}")
}

/// Has a panic that is caught say nothing by itself, and leaves every other to
/// what was arranged for it before; with an owner, only one of that thread's.
fn arrange(owner: Option<ThreadId>) {
	let before = panic::take_hook();
	panic::set_hook(Box::new(move |info| {
		if IS_GUARDED.get() {
			SAID.set(Some(words(info)));
		} else if owner.is_none_or(|owner| owner == thread::current().id()) {
			before(info);
		} else if let Ok(mut elsewhere) = ELSEWHERE.lock() {
			*elsewhere = Some(words(info));
		}
	}));
}

/// Has a panic that is caught say nothing by itself, and leaves every other to
/// what was arranged for it before.
pub fn watch() {
	arrange(None);
}

/// The same once this thread took the terminal, which is given back before its
/// own panic is told. One of another thread must do neither while the view goes
/// on: it is kept for [`elsewhere`].
pub fn watch_terminal() {
	arrange(Some(thread::current().id()));
}

/// What the last panic of a thread said that has not the terminal.
#[must_use]
pub fn elsewhere() -> Option<String> {
	ELSEWHERE.lock().ok()?.take()
}

/// Does something that may panic.
///
/// What it was working on may be half done after that, and is not to be used
/// again.
///
/// # Errors
/// That it did, with what the panic said.
pub fn guarded<T>(act: impl FnOnce() -> T) -> Result<T, String> {
	let was = IS_GUARDED.replace(true);
	let came = panic::catch_unwind(AssertUnwindSafe(act));
	IS_GUARDED.set(was);
	came.map_err(|_| {
		let said = SAID.take();
		said.unwrap_or_else(|| "it has no words for it".to_owned())
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_panic_is_told_and_goes_no_further() {
		watch();
		// Other tests may arrange something too, and it still holds.
		watch();
		assert_eq!(guarded(|| 3), Ok(3));
		let said = guarded(|| -> u8 { panic!("no {}", "luck") });
		let said = said.expect_err("it panicked");
		assert!(said.starts_with("no luck (fault.rs:"), "{said}");
		assert!(!IS_GUARDED.get());
		// One within another leaves the outer guarded.
		let outer = guarded(|| -> u8 {
			let _ = guarded(|| -> u8 { panic!("inner") });
			panic!("outer")
		});
		let said = outer.expect_err("it panicked");
		assert!(said.starts_with("outer"), "{said}");
	}
}
