//! The ledger of what is waiting on a person working with AI agents: the
//! decisions they are asked to make, and the tickets they track.
//!
//! The ledger is one `SQLite` file that every tool on the machine opens
//! directly, the Claude Code plugin of the same name among them. This crate
//! holds the rules for what is written there, and serves them to agents over
//! MCP, the Model Context Protocol.
//!
//! - [`input`] checks what an agent sent.
//! - [`project`] finds the project a folder belongs to.
//! - [`store`] reads and writes the file; it alone speaks SQL.
//! - [`item`] is what the store gives back.
//! - [`chats`] tells which Claude chats are open.
//! - `reply` words the answer an agent reads.
//! - `server` is the thin MCP layer over all of these.
//! - [`plugin`] does for the plugin what it cannot do by itself.
//! - [`links`] finds the links in a text.
//! - [`named`] finds the files that a text names, and [`editor`] opens them.
//! - [`listing`] shows a person what is set, and where.
//! - [`view`] shows the ledger to the person, in a terminal.
//!
//! The rules are shared with the plugin as JSON cases, in
//! `contract/ledger-pane` at the top of the repository, which both programs'
//! tests run.

mod browser;
pub mod chats;
pub mod editor;
pub mod input;
pub mod item;
pub mod links;
pub mod listing;
pub mod named;
pub mod plugin;
pub mod project;
pub mod read;
#[cfg(feature = "server")]
pub mod reply;
#[cfg(feature = "server")]
pub mod server;
pub mod store;
pub mod telling;
mod text;
pub mod tracker;
pub mod view;

/// The version of this program, for one that it is a part of.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
