//! Keeps a fault in a built-in tool from taking the rest down.
//!
//! The ledger's and the reviews' code runs in this program. Each was a program
//! of its own, whose panic ended only itself, and it stays so: a panic in it is
//! caught, and said where the tool would have been.

use std::{
	cell::{Cell, RefCell},
	panic::{self, AssertUnwindSafe},
};

thread_local! {
	/// Whether what this thread does now is guarded.
	static IS_GUARDED: Cell<bool> = const { Cell::new(false) };
	/// What the last panic that was caught here said, and where it was.
	static SAID: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Has a panic that is caught say nothing by itself, and leaves every other to
/// what was arranged for it before. To be called again after something else was
/// arranged, as by whoever takes the terminal.
pub fn watch() {
	let before = panic::take_hook();
	panic::set_hook(Box::new(move |info| {
		if !IS_GUARDED.get() {
			before(info);
			return;
		}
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
		SAID.set(Some(format!("{words}{at}")));
	}));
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
