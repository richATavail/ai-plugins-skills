//! Steps that were begun while an earlier one was lacking.
//!
//! The settings give an order only where they add steps of their own: a design
//! is of use before the code, and hardly after it. Nothing is held up by it; the
//! session is told once of each step that is lacking.

use crate::{
	kind::{Kind, Step},
	outcome::{StepLine, StepState},
	settings::Settings,
	state::PieceLook,
};

/// What of a piece has begun that its steps do not show by themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Begun {
	/// Nothing else.
	Nothing,
	/// A review of it, which cannot be seen yet.
	Review,
	/// It was merged into its wave.
	Merge,
}

/// Whether the steps of this kind have an order that is watched.
#[must_use]
pub fn has_order(settings: &Settings, kind: &Kind) -> bool {
	settings.steps_of(kind).iter().any(Step::is_own)
}

/// Whether something was done for a step.
const fn is_begun(line: &StepLine) -> bool {
	!matches!(line.state, StepState::Missing | StepState::LeftOut(_))
}

/// The steps that a piece lacks though a later one was begun, each by its name
/// and with what is to be told of it. Of quick checks that are lacking a session
/// hears otherwise, whatever the order.
#[must_use]
pub fn lacking(look: &PieceLook, begun: Begun) -> Vec<(String, String)> {
	let steps = &look.steps;
	if !steps.iter().any(|it| it.step.is_own()) {
		return Vec::new();
	}
	let last = steps.iter().position(|it| it.step == Step::Full);
	let last = last.unwrap_or(steps.len());
	let mut all = Vec::new();
	for (at, line) in steps.iter().enumerate() {
		if line.state != StepState::Missing || line.step == Step::Quick {
			continue;
		}
		let is_reviewed =
			|it: &StepLine| begun == Begun::Review && it.step == Step::Review;
		if is_reviewed(line) {
			continue;
		}
		let mut later = steps[at + 1..].iter();
		let later = later.find(|it| is_begun(it) || is_reviewed(it));
		let before = match later {
			Some(later) => {
				format!("which comes before its {}", later.step.title())
			}
			None if begun == Begun::Merge && at < last => {
				"and is merged into its wave".to_owned()
			}
			None => continue,
		};
		let title = line.step.title();
		all.push((
			line.step.name().to_owned(),
			format!("{} has no {title} yet, {before}", look.piece.id),
		));
	}
	all
}
