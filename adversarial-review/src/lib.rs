//! What an adversarial review keeps: which files it is to read, what its
//! reviewers found, and what became of each finding.
//!
//! A review is done by AI agents. This crate does the rest, for the Claude
//! Code plugin of the same name: everything lies in plain files under
//! `.adversarial-review/` in the project, one folder for each run.
//!
//! - [`json`] reads and writes those files as they have always been.
//! - [`run`] is what a run's files hold.
//! - [`report`] makes the page a person reads.
//! - [`runs`] lists the runs, and records what became of findings.
//! - [`place`] is where a repository's runs are kept.
//! - [`start`] begins a run, [`note`] adds to it what a reviewer found, and
//!   [`finish`] ends it.
//! - [`editor`] opens a file for the person.
//! - [`handoff`] passes a review from the view to a Claude chat.
//! - `install` puts a copy of this program where the person can start it.
//! - [`job`] is how the plugin asks for any of this.
//! - [`conclusion`] is what the reviewers say of the whole.
//! - [`brief`] is what a reviewer is told.
//! - [`cost`] is what a review cost.
//! - [`second`] is what an earlier review found, for a second look, `between` what
//!   lies between the two, and
//!   [`writer`] what the writer of a change checked.
//! - [`pair`] is two reviews of one state, and their comparison.
//! - [`program`] is what a reviewer may run, and [`left`] what it left of that.
//! - [`building`] is what it may build, and how.
//! - [`disk`] is what a review holds on disk.
//! - [`exact`] finds a state that is to be reviewed, and copies it out.
//! - `launch` starts a review and says whom to launch for it.
//! - [`target`] works out which files a review is to read.
//! - [`config`] is what a person set for it, and [`settings`] what a review
//!   is done with by that; [`listing`] shows a person what holds and why.
//! - [`view`] shows the runs of a project in a terminal.
//! - [`git`] asks git where a project begins.
//!
//! The answers must be those of the Python scripts this took the place of.
//! What they gave is kept as cases in `contract/adversarial-review`, at the
//! top of the repository.

mod access;
mod between;
pub mod brief;
pub mod building;
pub mod conclusion;
pub mod config;
pub mod cost;
pub mod disk;
pub mod editor;
pub mod exact;
pub mod finish;
pub mod gaps;
pub mod git;
pub mod handoff;
mod install;
pub mod job;
pub mod json;
mod launch;
pub mod left;
pub mod listing;
pub mod look;
pub mod note;
pub mod pair;
mod path;
pub mod place;
pub mod program;
pub mod read;
pub mod report;
pub mod run;
pub mod runs;
pub mod second;
pub mod settings;
pub mod start;
pub mod target;
mod text;
mod time;
pub mod view;
pub mod writer;

/// The version of this program, for one that it is a part of.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
