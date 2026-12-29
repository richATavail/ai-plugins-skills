//! The ledger in a terminal of its own: `ledger-pane view`.
//!
//! What is shown and what each key does is kept apart from how it is drawn,
//! and both from the terminal, so that each is tested without the next.

mod ask;
mod draw;
mod field;
mod looks;
mod making;
mod run;
mod screen;
mod state;
mod wrap;

pub use looks::palette;
pub use run::{Opening, run};
pub(crate) use screen::settings as settings_text;
pub use screen::{LedgerScreen, looks_in_force};
pub use state::Tab;
