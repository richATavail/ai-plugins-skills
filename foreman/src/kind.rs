//! The kinds of work, and the results that a piece of each should have.

use serde::Serialize;

/// What sort of work a piece is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
	/// Code in general.
	Code,
	/// Stored data and file formats, where a mistake lasts.
	Data,
	/// What behaves otherwise on another system.
	Platform,
	/// A specification alone.
	Spec,
	/// Small work that is fully specified.
	Chore,
}

impl Kind {
	/// Every kind.
	pub const ALL: [Self; 5] = [
		Self::Code,
		Self::Data,
		Self::Platform,
		Self::Spec,
		Self::Chore,
	];

	/// Its name, as it is given and stored.
	#[must_use]
	pub const fn name(self) -> &'static str {
		match self {
			Self::Code => "code",
			Self::Data => "data",
			Self::Platform => "platform",
			Self::Spec => "spec",
			Self::Chore => "chore",
		}
	}

	/// The kind with this name.
	#[must_use]
	pub fn named(name: &str) -> Option<Self> {
		Self::ALL.into_iter().find(|kind| kind.name() == name)
	}

	/// The steps of this kind, where the person set no others.
	#[must_use]
	pub const fn usual_steps(self) -> &'static [Step] {
		match self {
			Self::Code => &[Step::Quick, Step::Review, Step::Full],
			Self::Data => {
				&[Step::Quick, Step::Review, Step::SecondReview, Step::Full]
			}
			Self::Platform => {
				&[Step::Quick, Step::Review, Step::System, Step::Full]
			}
			Self::Spec => &[Step::Review],
			Self::Chore => &[Step::Quick, Step::Full],
		}
	}
}

/// A result that a piece should have before it lands.
#[derive(
	Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Step {
	/// The tests and checks of what the piece touches.
	Quick,
	/// An independent review.
	Review,
	/// A second one, blind to the first.
	SecondReview,
	/// A run on another system.
	System,
	/// Every check of the project, which a wave has for all its pieces.
	Full,
}

impl Step {
	/// Every step, in the order they are shown.
	pub const ALL: [Self; 5] = [
		Self::Quick,
		Self::Review,
		Self::SecondReview,
		Self::System,
		Self::Full,
	];

	/// Its name, as it is given and stored.
	#[must_use]
	pub const fn name(self) -> &'static str {
		match self {
			Self::Quick => "quick",
			Self::Review => "review",
			Self::SecondReview => "second_review",
			Self::System => "system",
			Self::Full => "full",
		}
	}

	/// What a person reads for it.
	#[must_use]
	pub const fn title(self) -> &'static str {
		match self {
			Self::Quick => "quick checks",
			Self::Review => "review",
			Self::SecondReview => "second review",
			Self::System => "other system",
			Self::Full => "full checks",
		}
	}

	/// The step with this name.
	#[must_use]
	pub fn named(name: &str) -> Option<Self> {
		Self::ALL.into_iter().find(|step| step.name() == name)
	}
}

/// Names in a refusal: `code, data or chore`.
pub(crate) fn any_of<'a>(names: impl Iterator<Item = &'a str>) -> String {
	let names: Vec<&str> = names.collect();
	match names.split_last() {
		Some((last, [])) => (*last).to_owned(),
		Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
		None => String::new(),
	}
}
