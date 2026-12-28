//! What a panic does while the view has the terminal. By itself, as a program
//! has only one hook for all its panics.

use std::{
	panic,
	sync::atomic::{AtomicUsize, Ordering},
	thread,
};

use foreman::fault;

/// How often the terminal was given back.
static GIVEN_BACK: AtomicUsize = AtomicUsize::new(0);

#[test]
fn only_a_panic_that_ends_the_view_gives_the_terminal_back() {
	fault::watch();
	// As Ratatui does when the terminal is taken.
	panic::set_hook(Box::new(|_| {
		GIVEN_BACK.fetch_add(1, Ordering::Relaxed);
	}));
	fault::watch_terminal();
	let said = fault::guarded(|| -> u8 { panic!("in a tool") });
	assert!(said.expect_err("it panicked").starts_with("in a tool ("));
	assert_eq!(GIVEN_BACK.load(Ordering::Relaxed), 0);
	// One that works beside the view: the view goes on, or says it itself.
	let beside = thread::spawn(|| panic!("beside")).join();
	assert!(beside.is_err());
	assert_eq!(GIVEN_BACK.load(Ordering::Relaxed), 0);
	let said = fault::elsewhere().expect("it is kept");
	assert!(said.starts_with("beside (faults.rs:"), "{said}");
	assert_eq!(fault::elsewhere(), None);
	// The view's own.
	let own = panic::catch_unwind(|| panic!("in the view"));
	assert!(own.is_err());
	assert_eq!(GIVEN_BACK.load(Ordering::Relaxed), 1);
}
