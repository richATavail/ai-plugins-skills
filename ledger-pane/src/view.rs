//! The ledger in a terminal of its own: `ledger-pane view`.
//!
//! What is shown and what each key does is kept apart from how it is drawn,
//! and both from the terminal, so that each is tested without the next.

mod ask;
mod draw;
mod field;
mod looks;
mod run;
mod state;
mod wrap;

pub(crate) use run::settings as settings_text;
pub use run::{Opening, looks_in_force, run};
pub use state::Tab;
