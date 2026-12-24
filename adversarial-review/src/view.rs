//! A project's reviews in a terminal of their own: `adversarial-review view`.
//!
//! What is shown and what each key does is kept apart from how it is drawn,
//! and both from the terminal, so that each is tested without the next.

mod code;
mod draw;
mod field;
mod looks;
mod reviews;
mod run;
mod state;
mod wrap;

pub use run::{looks_in_force, run};
