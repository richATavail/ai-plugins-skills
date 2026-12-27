//! What a coordinating AI session has under way, and where each piece of it
//! stands.
//!
//! The session that coordinates other agents forgets with every compaction,
//! and the person it works for cannot see into it. This crate keeps what both
//! need in one record on disk, for the Claude Code plugin of the same name.
//!
//! - [`store`] is the record's file, [`trouble`] why something was not done.
//! - [`project`] says which project a folder is of, and [`git`] asks git.
//! - [`text`] writes names, times and lengths.
//! - [`piece`] has the pieces of work and their waves, [`kind`] what each kind
//!   of them should have, and [`stage`] works out where one stands.
//! - [`follow`] is what is to be done later, and [`happened`] what was.
//! - [`settings`] is what a person set.

pub mod follow;
pub mod git;
pub mod happened;
pub mod kind;
pub mod piece;
pub mod project;
pub mod settings;
pub mod stage;
pub mod store;
pub mod text;
pub mod trouble;
