//! The kinds of work, and the results that a piece of each should have: those
//! that foreman knows, and those that a person or a project adds.

use std::borrow::Cow;

/// The most characters that the name of an own kind or step may have.
const LONGEST: usize = 24;

/// Whether an own kind or step may be called so: it is shown on cards, and
/// given as a word to a command.
#[must_use]
pub fn is_name(name: &str) -> bool {
	!name.starts_with('-')
		&& (1..=LONGEST).contains(&name.len())
		&& name
			.chars()
			.all(|it| it.is_ascii_alphanumeric() || matches!(it, '-' | '_'))
}

/// What sort of work a piece is.
#[derive(Debug, Clone, PartialEq, Eq)]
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
	/// One that the settings name.
	Own(String),
}

impl Kind {
	/// Every kind that foreman knows by itself.
	pub const ALL: [Self; 5] = [
		Self::Code,
		Self::Data,
		Self::Platform,
		Self::Spec,
		Self::Chore,
	];

	/// Its name, as it is given and stored.
	#[must_use]
	pub fn name(&self) -> &str {
		match self {
			Self::Code => "code",
			Self::Data => "data",
			Self::Platform => "platform",
			Self::Spec => "spec",
			Self::Chore => "chore",
			Self::Own(name) => name,
		}
	}

	/// The kind that is stored so.
	#[must_use]
	pub fn stored(name: &str) -> Self {
		Self::named(name).unwrap_or_else(|| Self::Own(name.to_owned()))
	}

	/// The kind with this name that foreman knows by itself.
	#[must_use]
	pub fn named(name: &str) -> Option<Self> {
		Self::ALL.into_iter().find(|kind| kind.name() == name)
	}

	/// The steps of this kind, where the person set no others. An own one that
	/// is not in the settings any more needs what code does.
	#[must_use]
	pub const fn usual_steps(&self) -> &'static [Step] {
		match self {
			Self::Code | Self::Own(_) => {
				&[Step::Quick, Step::Review, Step::Full]
			}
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
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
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
	/// One that the settings name.
	Own(String),
}

impl Step {
	/// Every step that foreman knows by itself, in the order they are shown.
	pub const ALL: [Self; 5] = [
		Self::Quick,
		Self::Review,
		Self::SecondReview,
		Self::System,
		Self::Full,
	];

	/// Its name, as it is given and stored.
	#[must_use]
	pub fn name(&self) -> &str {
		match self {
			Self::Quick => "quick",
			Self::Review => "review",
			Self::SecondReview => "second_review",
			Self::System => "system",
			Self::Full => "full",
			Self::Own(name) => name,
		}
	}

	/// What a person reads for it.
	#[must_use]
	pub fn title(&self) -> Cow<'_, str> {
		Cow::Borrowed(match self {
			Self::Quick => "quick checks",
			Self::Review => "review",
			Self::SecondReview => "second review",
			Self::System => "other system",
			Self::Full => "full checks",
			Self::Own(name) => return Cow::Owned(name.replace('_', " ")),
		})
	}

	/// Whether it is one that the settings name.
	#[must_use]
	pub const fn is_own(&self) -> bool {
		matches!(self, Self::Own(_))
	}

	/// The step that is stored so.
	#[must_use]
	pub fn stored(name: &str) -> Self {
		Self::named(name).unwrap_or_else(|| Self::Own(name.to_owned()))
	}

	/// The step with this name that foreman knows by itself.
	#[must_use]
	pub fn named(name: &str) -> Option<Self> {
		Self::ALL.into_iter().find(|step| step.name() == name)
	}
}

/// How it is seen that an own step was done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DoneBy {
	/// The session says so, and names the report.
	Report,
	/// An agent of this type worked on the piece and reported.
	Agent(String),
	/// A job that was run as this step passed.
	Job,
}

/// A step that the settings add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnStep {
	/// How it is seen that it was done.
	pub done_by: DoneBy,
	/// Whether it still counts once the code changes.
	pub lasts: bool,
}

/// What does a step of a workflow. More may come, so the settings name which it
/// is, and a word that is not known there is a mistake.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Doer {
	/// An agent of this type, as a worker in the background.
	Agent(String),
	/// A command, as a job in foreman's line.
	Command(String),
}

impl Doer {
	/// The word that names it in the settings.
	#[must_use]
	pub const fn word(&self) -> &'static str {
		match self {
			Self::Agent(_) => "run",
			Self::Command(_) => "command",
		}
	}

	/// What the settings have after that word: the type, or the command.
	#[must_use]
	pub fn what(&self) -> &str {
		match self {
			Self::Agent(what) | Self::Command(what) => what,
		}
	}
}

/// How foreman does a step of a workflow by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doing {
	/// What does it.
	pub doer: Doer,
	/// The step that mends what this one finds.
	pub if_failed: Option<String>,
	/// The checks that its command is, where the step's own name does not say
	/// so: `full`, or `full docs` for a part of them.
	pub counts_as: Option<String>,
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
