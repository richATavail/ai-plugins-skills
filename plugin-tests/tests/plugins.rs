//! Each file of tests in `integration/` of a plugin.
//!
//! They start the plugins' programs, so those have to be built first:
//! `check.sh` does so.

use std::path::Path;

/// Runs a file of a plugin's tests.
fn check(plugin: &str, name: &str) {
	let plugins =
		Path::new(env!("CARGO_MANIFEST_DIR")).join("../plugins/claude-code");
	let file = format!("{plugin}/integration/{name}.integration.ts");
	plugin_tests::check(&plugins.join(file));
}

/// A test for each file, so that they run side by side.
macro_rules! files {
	($($test:ident: $plugin:literal, $name:literal;)*) => {
		$(#[test]
		fn $test() {
			check($plugin, $name);
		})*

		/// The files that there is a test for.
		const FILES: &[(&str, &str)] = &[$(($plugin, $name)),*];
	};
}

files! {
	foreman: "foreman", "foreman";
	ledger_backups: "ledger-pane", "backups";
	ledger_batch: "ledger-pane", "batch";
	ledger_contract: "ledger-pane", "contract";
	ledger_migrations: "ledger-pane", "migrations";
	ledger_store: "ledger-pane", "store";
	ledger_terminal: "ledger-pane", "terminal";
	ledger_tiers: "ledger-pane", "tiers";
	ledger_whereabouts: "ledger-pane", "whereabouts";
	reviews: "adversarial-review", "review";
	reviews_words: "adversarial-review", "words";
	reviews_workflow: "adversarial-review", "workflow";
}

/// A new file would otherwise not be run, and nobody would notice.
#[test]
fn every_file_is_run() {
	let plugins =
		Path::new(env!("CARGO_MANIFEST_DIR")).join("../plugins/claude-code");
	let mut found = 0;
	for plugin in plugins.read_dir().expect("the plugins are here") {
		let plugin = plugin.expect("it can be read");
		let Ok(files) = plugin.path().join("integration").read_dir() else {
			continue;
		};
		let plugin = plugin.file_name();
		for file in files {
			let file = file.expect("it can be read").file_name();
			let file = file.to_string_lossy();
			if let Some(name) = file.strip_suffix(".integration.ts") {
				let is_run =
					FILES.iter().any(|it| plugin == it.0 && name == it.1);
				assert!(is_run, "{plugin:?} {name}");
				found += 1;
			}
		}
	}
	assert_eq!(found, FILES.len());
}
