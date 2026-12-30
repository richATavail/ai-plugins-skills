//! The work in a terminal: `foreman view`.
//!
//! What is shown is told apart from how it is drawn, and both from the
//! terminal: `found` looks, `screens` tells what a screen holds, `paint`
//! draws it, `control` knows what each key does, and `run` has the
//! terminal. `tabs` has the screens of the tools that are a part of this view.

mod changing;
mod control;
mod field;
mod found;
mod giving;
mod load;
mod looks;
mod paint;
mod painting;
mod run;
mod screens;
mod sets;
mod shown;
mod spending;
mod tabs;
mod trees;
mod wrap;

pub use run::{looks_in_force, run};
