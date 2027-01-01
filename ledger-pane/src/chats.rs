//! Which Claude chats are open, as far as their ledger plugins say.
//!
//! An answer reaches the chat that asked only while the plugin runs there. Each
//! open chat's plugin writes a small file beside the ledger again and again; a
//! chat whose file is old, or not there, is taken for closed. It may be one
//! with an older plugin, so nothing is done by it without the person.

use std::{
	fs,
	path::Path,
	time::{SystemTime, UNIX_EPOCH},
};

use serde::Deserialize;

/// The folder of the files, beside the ledger.
const FOLDER: &str = "chats";

/// For how long after its last sign a chat counts as open, in milliseconds. The
/// plugin gives one every 30 seconds.
const OPEN_MS: u64 = 100_000;

/// A Claude chat that is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chat {
	/// Its ID, by which it raises what it asks.
	pub id: String,
	/// The ledger session that what it records goes in, which names it for the
	/// person; `None` before it recorded anything.
	pub session: Option<String>,
	/// The chats that went on as this one, whose answers it gets too.
	pub carries: Vec<String>,
	/// Whether it has had a turn. One that nobody used yet is given no
	/// question, nor is one whose plugin is too old to say.
	pub is_used: bool,
	/// When its last turn began, in milliseconds since 1970; 0 where
	/// [`Chat::is_used`] is not so.
	pub used_at: u64,
	/// Whether it has had agents work for it, as one that coordinates has.
	pub leads: bool,
	/// Whether a turn of its is running; `None` where its plugin does not say.
	pub works: Option<bool>,
	/// Since when it still has all it was told, as [`Item::created_at`] is
	/// written; `None` where its plugin does not say.
	///
	/// [`Item::created_at`]: crate::item::Item::created_at
	pub since: Option<String>,
	/// Whether the person uses it. One that works in the background, and that
	/// they have not come to, is given no question and keeps none from the
	/// others. An older plugin does not say, and its chat counts as used.
	pub is_attended: bool,
}

impl Chat {
	/// Whether an answer to what this chat asked reaches it.
	#[must_use]
	pub fn gets_for(&self, raiser: &str) -> bool {
		self.id == raiser || self.carries.iter().any(|it| it == raiser)
	}
}

/// What a chat's file says.
#[derive(Deserialize)]
struct Sign {
	/// The project it is in.
	project: String,
	/// See [`Chat::carries`].
	#[serde(default)]
	carries: Vec<String>,
	/// When its last turn began.
	#[serde(default)]
	used: Option<u64>,
	/// See [`Chat::leads`].
	#[serde(default)]
	leads: bool,
	/// See [`Chat::works`].
	#[serde(default)]
	works: Option<bool>,
	/// See [`Chat::since`].
	#[serde(default)]
	since: Option<String>,
	/// See [`Chat::is_attended`].
	#[serde(default)]
	attended: Option<bool>,
	/// When it was written, in milliseconds since 1970.
	at: u64,
}

/// Whether any chat ever gave a sign beside this ledger. None did where the
/// plugin never ran, as with foreman alone; then nothing says who uses which
/// chat. Where that cannot be told, one may have.
#[must_use]
pub fn ever_signed(database: &Path) -> bool {
	database
		.parent()
		.is_some_and(|it| it.join(FOLDER).try_exists().unwrap_or(true))
}

/// The chats that are open in a project, by the ledger they use, without their
/// ledger sessions. One whose file cannot be read is left out.
#[must_use]
pub fn open_in(database: &Path, project: &str) -> Vec<Chat> {
	let now = SystemTime::now().duration_since(UNIX_EPOCH);
	let now =
		now.map_or(0, |it| u64::try_from(it.as_millis()).unwrap_or(u64::MAX));
	let Some(folder) = database.parent().map(|it| it.join(FOLDER)) else {
		return Vec::new();
	};
	let files = fs::read_dir(folder).into_iter().flatten().flatten();
	let mut chats: Vec<Chat> = files
		.filter_map(|file| {
			let path = file.path();
			if path.extension()? != "json" {
				return None;
			}
			let id = path.file_stem()?.to_str()?.to_owned();
			let text = fs::read_to_string(&path).ok()?;
			let sign: Sign = serde_json::from_str(&text).ok()?;
			// The clock may have been set back since.
			let is_open = now.abs_diff(sign.at) < OPEN_MS;
			(is_open && sign.project == project).then_some(Chat {
				id,
				session: None,
				carries: sign.carries,
				is_used: sign.used.is_some(),
				used_at: sign.used.unwrap_or(0),
				leads: sign.leads,
				works: sign.works,
				since: sign.since,
				is_attended: sign.attended.unwrap_or(true),
			})
		})
		.collect();
	chats.sort_by(|one, other| one.id.cmp(&other.id));
	chats
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_chat_is_open_in_its_project_while_its_sign_is_new() {
		let folder = tempfile::TempDir::new().expect("a folder");
		let database = folder.path().join("ledger.db");
		assert!(open_in(&database, "/work/app").is_empty());
		let chats = folder.path().join(FOLDER);
		fs::create_dir(&chats).expect("it is made");
		let now = SystemTime::now().duration_since(UNIX_EPOCH);
		let now = now.expect("a clock").as_millis();
		let sign = |name: &str, project: &str, at: u128| {
			let text = format!(r#"{{"project":"{project}","at":{at}}}"#);
			fs::write(chats.join(name), text).expect("it is written");
		};
		sign("one.json", "/work/app", now - 60_000);
		sign("else.json", "/work/other", now);
		sign("old.json", "/work/app", now - 200_000);
		sign("half.json.tmp", "/work/app", now);
		fs::write(chats.join("torn.json"), "{").expect("it is written");
		let open = open_in(&database, "/work/app");
		assert_eq!(open.len(), 1);
		assert!(open[0].gets_for("one") && !open[0].gets_for("old"));
	}

	#[test]
	fn a_chat_counts_as_used_unless_its_sign_says_otherwise() {
		let folder = tempfile::TempDir::new().expect("a folder");
		let database = folder.path().join("ledger.db");
		let chats = folder.path().join(FOLDER);
		fs::create_dir(&chats).expect("it is made");
		let now = SystemTime::now().duration_since(UNIX_EPOCH);
		let now = now.expect("a clock").as_millis();
		let is_attended = |more: &str| {
			let text = format!(r#"{{"project":"/work/app","at":{now}{more}}}"#);
			fs::write(chats.join("one.json"), text).expect("it is written");
			open_in(&database, "/work/app")[0].is_attended
		};
		assert!(is_attended(""));
		assert!(is_attended(r#","attended":true"#));
		assert!(!is_attended(r#","attended":false"#));
		// The plugin names its process there, for itself alone.
		assert!(is_attended(r#","attended":true,"process":"4711""#));
		assert!(!is_attended(r#","attended":false,"process":null"#));
	}
}
