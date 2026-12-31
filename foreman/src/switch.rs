//! Whether the person turned the ledger or the reviews off altogether.
//!
//! Each of the two has a switch of its own, a file `off` in its folder in the
//! person's home: it is off while that is there. The plugin of each goes by it,
//! and works without this program. Claude Code itself refuses to turn a plugin
//! off that another needs, as this one's does both.
//!
//! That is more than `[links]` in the settings, by which only this program
//! leaves one out.
//!
//! A third switch, in the ledger's folder too, is for the notifications by which
//! the ledger's plugin tells the person on their phone that a decision waits. It
//! holds at once, in every chat.

use std::{
	fs, io,
	path::{Path, PathBuf},
};

/// A tool that can be turned off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
	/// The ledger.
	Ledger,
	/// The reviews.
	Reviews,
	/// The ledger's notifications.
	Notifications,
}

impl Tool {
	/// The one that the person calls this.
	#[must_use]
	pub fn named(name: &str) -> Option<Self> {
		match name {
			"ledger" => Some(Self::Ledger),
			"reviews" | "review" => Some(Self::Reviews),
			"notifications" | "notification" => Some(Self::Notifications),
			_ => None,
		}
	}

	/// The name of its plugin.
	const fn plugin(self) -> &'static str {
		match self {
			Self::Ledger | Self::Notifications => "ledger-pane",
			Self::Reviews => "adversarial-review",
		}
	}

	/// Its name in a sentence, with its verb.
	const fn is(self) -> &'static str {
		match self {
			Self::Ledger => "The ledger is",
			Self::Reviews => "The reviews are",
			Self::Notifications => "The notifications are",
		}
	}

	/// That the person turned it off, and how it comes on again.
	#[must_use]
	pub const fn words(self) -> &'static str {
		match self {
			Self::Ledger => {
				"the person turned the ledger off (/ledger on turns it on)"
			}
			Self::Reviews => {
				"the person turned the reviews off, so no work needs one \
				 (/review-pane on turns them on)"
			}
			Self::Notifications => {
				"you turned the notifications off, so your phone does not tell \
				 you of a decision that waits (/foreman notifications on turns \
				 them on)"
			}
		}
	}

	/// Its switch.
	fn file(self, home: &Path) -> PathBuf {
		let name = match self {
			Self::Ledger | Self::Reviews => "off",
			Self::Notifications => "no-notifications",
		};
		home.join(".claude").join(self.plugin()).join(name)
	}

	/// Whether the person turned it off.
	#[must_use]
	pub fn is_off(self, home: &Path) -> bool {
		self.file(home).exists()
	}

	/// Turns it on or off, and gives what to tell the person.
	///
	/// # Errors
	/// That the switch could not be written or taken away.
	pub fn turn(self, home: &Path, is_on: bool) -> io::Result<String> {
		let (it, switch) = (self.is(), self.file(home));
		if !crate::link::has_plugin(home, self.plugin()) {
			return Ok(if self == Self::Notifications {
				"The notifications are the ledger's, which is not installed."
					.into()
			} else {
				format!("{it} not installed.")
			});
		}
		let was_on = !switch.exists();
		if is_on {
			match fs::remove_file(&switch) {
				Err(error) if error.kind() != io::ErrorKind::NotFound => {
					return Err(error);
				}
				_ => {}
			}
		} else {
			fs::create_dir_all(switch.parent().unwrap_or(home))?;
			fs::write(&switch, "")?;
		}
		let to = if is_on { "on" } else { "off" };
		if was_on == is_on {
			return Ok(format!("{it} {to} already."));
		}
		if self == Self::Notifications {
			return Ok(if is_on {
				"The notifications are on: when a decision waits and you are \
				 away, your phone tells you once, where Remote Control is \
				 connected and \"Push when Claude decides\" is on in Claude \
				 Code's /config."
					.into()
			} else {
				"The notifications are off, in all your projects and at once."
					.into()
			});
		}
		let kept = if is_on {
			"What happened while it was off was not recorded."
		} else {
			"All that is recorded stays."
		};
		Ok(format!(
			"{it} {to} from the next session on, and in one that is open after \
			 /reload-plugins. {kept}"
		))
	}
}

#[cfg(test)]
mod tests {
	use tempfile::TempDir;

	use super::*;

	#[test]
	fn a_tool_is_off_while_its_switch_is_there() {
		let home = TempDir::new().expect("a folder is made");
		let home = home.path();
		for (tool, plugin) in [
			(Tool::Ledger, "ledger-pane"),
			(Tool::Reviews, "adversarial-review"),
		] {
			let turn = |is_on| tool.turn(home, is_on).expect("it is turned");
			assert!(turn(false).ends_with("not installed."));
			assert!(!tool.is_off(home));
			let folder = home.join(".claude").join(plugin);
			fs::create_dir_all(&folder).expect("it is made");
			fs::write(folder.join("kept"), "kept").expect("it is written");
			assert!(turn(true).ends_with("on already."));
			assert!(turn(false).contains("/reload-plugins"));
			assert!(tool.is_off(home) && folder.join("off").is_file());
			assert!(turn(false).ends_with("off already."));
			assert!(turn(true).contains("on from the next session"));
			assert!(!tool.is_off(home));
			let kept = fs::read_to_string(folder.join("kept"));
			assert_eq!(kept.expect("it is there"), "kept");
		}
		assert_eq!(Tool::named("foreman"), None);
	}

	#[test]
	fn the_notifications_have_a_switch_beside_that_of_the_ledger() {
		let home = TempDir::new().expect("a folder is made");
		let home = home.path();
		let it = Tool::named("notifications").expect("it has a switch");
		let turn = |is_on| it.turn(home, is_on).expect("it is turned");
		assert!(turn(false).contains("which is not installed"));
		let folder = home.join(".claude/ledger-pane");
		fs::create_dir_all(&folder).expect("it is made");
		fs::write(folder.join("kept"), "kept").expect("it is written");
		assert!(turn(true).ends_with("on already."));
		assert!(turn(false).contains("off, in all your projects"));
		// The ledger's plugin looks for this very file.
		assert!(folder.join("no-notifications").is_file());
		assert!(it.is_off(home) && !Tool::Ledger.is_off(home));
		assert!(turn(true).contains("when a decision waits"));
		assert!(!it.is_off(home));
	}
}
