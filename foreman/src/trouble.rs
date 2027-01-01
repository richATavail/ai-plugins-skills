//! Why something was not done, in words for whoever asked.

use std::{fmt, io};

/// Why something was not done.
#[derive(Debug)]
pub enum Trouble {
	/// It was asked for wrongly. The words say what to give instead.
	Refused(String),
	/// Git did not do what it was asked.
	Git(String),
	/// A file or a folder could not be used: what was tried, and why not.
	File(String, io::Error),
	/// The record could not be read or written.
	Record(rusqlite::Error),
	/// The record has this schema, which is newer than this program's. Its
	/// words are those for a shell; a view has `in_view`, and a chat
	/// those that the plugin has for it.
	Newer(i64),
	/// The file given as the record holds something else.
	Foreign,
}

impl From<rusqlite::Error> for Trouble {
	fn from(error: rusqlite::Error) -> Self {
		Self::Record(error)
	}
}

impl fmt::Display for Trouble {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::Refused(why) | Self::Git(why) => f.write_str(why),
			Self::File(what, error) => write!(f, "{what}: {error}"),
			Self::Record(error) => {
				write!(f, "foreman's record could not be used: {error}")
			}
			Self::Newer(version) => write!(
				f,
				"foreman was updated, and this program is too old for its \
				 record, which has schema {version}. Only the person can mend \
				 that: /reload-plugins, typed in any open chat, renews \
				 foreman's program in their home folder. Then do this again"
			),
			Self::Foreign => f.write_str(
				"the file given as foreman's record holds something else; \
				 nothing was changed in it",
			),
		}
	}
}

impl std::error::Error for Trouble {}

impl Trouble {
	/// What is wrong, for the person at a view that is open. Their home folder
	/// may have the new program already, but this view goes on as the old one
	/// until it is closed.
	pub(crate) fn in_view(&self) -> String {
		match self {
			Self::Newer(_) => "foreman was updated, and this view is too old \
			                   for its record. Close this view and open it \
			                   anew"
				.into(),
			other => other.to_string(),
		}
	}
}

/// What doing something comes to.
pub type Result<T> = std::result::Result<T, Trouble>;

/// A refusal, in these words.
pub(crate) fn refused<T>(why: impl Into<String>) -> Result<T> {
	Err(Trouble::Refused(why.into()))
}
