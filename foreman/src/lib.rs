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
//! - [`code`] names the exact code in a folder, [`job`] is what the runner ran on
//!   it, and [`outcome`] says which steps are done by that.
//! - [`session`] has the sessions that coordinate, and [`agent`] theirs.
//! - [`approval`] is what the person approved for good, and [`flag`] what they want
//!   to talk about again.
//! - [`state`] brings all of it together, and [`page`] writes it for the
//!   orchestrator.
//! - [`ask`] is how the plugin asks for any of this, and `install` puts a copy
//!   of this program where the person and their agents can start it.
//! - [`mod@view`] shows it all to the person in a terminal.
//! - [`notes`] keeps the points for a pull request, and what is owed.
//! - [`named`] finds the files that a text names, and [`editor`] opens them.
//! - [`runner`] runs a command for a piece, in the turn that [`mod@line`] gives
//!   it.
//! - [`plan`] keeps a plan that is worked through over many waves, and
//!   [`plan_page`] says it in few words. [`release`] says which rows go into a
//!   release, and how far that is.
//! - [`agent_notes`] keeps what agents leave for whoever goes on after them.
//! - [`handover`] has a job go on without the agent that asked for it.
//! - [`stop`] takes a job back.
//! - [`worktrees`] says whose each worktree is and how large, and [`running`]
//!   which Claude sessions run. [`worker`] watches what works outside of a
//!   chat.
//! - [`limits`] keeps how much of the subscription is used, and [`costs`] what
//!   was spent where Claude is billed by use. [`spent`] reads what every chat
//!   on this computer used.
//! - [`link`] reads the ledger, the reviews and the tracker, and [`fault`] keeps
//!   a fault in the first two from taking the rest down. [`switch`] says whether
//!   the person turned one of those off.

pub mod agent;
pub mod agent_notes;
pub mod approval;
pub mod ask;
pub mod background;
pub mod cleanup;
pub mod code;
pub mod computer;
pub mod costs;
pub mod early;
pub mod editor;
pub mod export;
pub mod fault;
pub mod flag;
pub mod flow;
pub mod follow;
pub mod git;
pub mod handover;
pub mod happened;
mod install;
pub mod job;
pub mod kind;
pub mod landing;
pub mod limits;
pub mod line;
pub mod link;
pub mod listing;
pub mod moving_in;
pub mod named;
pub mod notes;
pub mod now;
pub mod outcome;
pub mod page;
pub mod piece;
pub mod plan;
pub mod plan_page;
pub mod project;
pub mod release;
pub mod runner;
pub mod running;
pub mod session;
pub mod settings;
pub mod sharing;
pub mod spent;
pub mod stage;
pub mod state;
pub mod stop;
pub mod store;
pub mod switch;
pub mod text;
pub mod there;
pub mod trouble;
pub mod view;
pub mod waking;
pub mod watcher;
pub mod worker;
pub mod worktrees;
