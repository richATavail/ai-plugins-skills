//! A project's reviews in a terminal of their own: `adversarial-review view`.
//!
//! What is shown and what each key does is kept apart from how it is drawn,
//! and both from the terminal, so that each is tested without the next.

mod code;
mod command;
mod draw;
mod field;
mod looks;
mod new;
mod reviews;
mod run;
mod screen;
mod state;
mod sums;
mod tree;
mod wrap;

pub use looks::palette;
pub use run::run;
pub use screen::{ReviewsScreen, looks_in_force};
