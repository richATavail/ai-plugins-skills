//! What the integration tests share: a ledger of their own, and a way to look
//! into it past the crate. No test opens the person's.

// Each test file is a crate of its own, and none uses all of this.
#![allow(dead_code)]

use std::path::PathBuf;

use ledger_pane::{project::Project, store::Ledger};
use rusqlite::Connection;
use tempfile::TempDir;

/// The project every test's items are in.
pub const ROOT: &str = "/work/project";

/// A ledger's file in a folder of its own, gone when the test ends.
pub struct Held {
	/// The folder, kept while the test runs.
	_folder: TempDir,
	/// Where the ledger is, or is to be.
	pub path: PathBuf,
}

impl Held {
	/// A place for a ledger, with none there yet, nor the folder it goes in.
	pub fn new() -> Self {
		let folder = TempDir::new().expect("a folder can be made");
		let path = folder.path().join("ledger-pane/ledger.db");
		Self {
			_folder: folder,
			path,
		}
	}

	/// Opens the ledger as the program does.
	pub fn ledger(&self) -> Ledger {
		Ledger::open(&self.path).expect("the ledger opens")
	}

	/// Opens the file as any other program would.
	pub fn raw(&self) -> Connection {
		Connection::open(&self.path).expect("the file opens")
	}
}

/// The tests' project, as the crate is given it.
pub fn project() -> Project {
	Project {
		root: ROOT.to_owned(),
		remote: None,
	}
}
