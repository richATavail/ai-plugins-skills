//! What a person set for their reviews, in files that lie one over another.

use std::{
	collections::HashSet,
	fs,
	path::{Path, PathBuf},
};

use toml::{Table, Value};

/// The defaults, which every other file goes over.
const SHIPPED: &str = include_str!("config.toml");

/// What choosing files goes by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
	/// Paths and patterns that are left out, without a `/` at the end.
	pub ignored: Vec<String>,
	/// The names of folders that are likely dependencies or build output.
	pub build_folders: HashSet<String>,
}

/// The files that may set something, the first of least weight: the person's
/// own for every project, the project's, and the person's for this one.
fn files(root: &Path, home: Option<&Path>) -> Vec<PathBuf> {
	let name = |folder: &Path, ending: &str| {
		folder
			.join(".claude")
			.join(format!("adversarial-review{ending}"))
	};
	let mut files: Vec<PathBuf> =
		home.map(|home| name(home, ".toml")).into_iter().collect();
	files.extend([name(root, ".toml"), name(root, ".local.toml")]);
	files
}

/// Reads a list of texts from a table of a file, if it is there.
fn texts(
	config: &Table,
	table: &str,
	key: &str,
) -> Result<Option<Vec<String>>, String> {
	let Some(found) = config.get(table) else {
		return Ok(None);
	};
	let found = found
		.as_table()
		.ok_or_else(|| format!("{table} must be a table"))?;
	let Some(value) = found.get(key) else {
		return Ok(None);
	};
	let items = value.as_array().and_then(|items| {
		let texts = items.iter().map(|item| item.as_str().map(str::to_owned));
		texts.collect::<Option<Vec<_>>>()
	});
	items
		.map(Some)
		.ok_or_else(|| format!("{table}.{key} must list strings"))
}

/// One file that sets something.
pub(crate) struct Layer {
	/// Its path, or that it is the defaults.
	pub(crate) name: String,
	/// What it sets.
	pub(crate) table: Table,
	/// Whether it lies in the project, and may be another person's.
	pub(crate) is_project: bool,
}

/// Reads each file that is there, over the defaults.
pub(crate) fn layers(
	root: &Path,
	home: Option<&Path>,
) -> Result<Vec<Layer>, String> {
	let shipped = SHIPPED
		.parse()
		.map_err(|error| format!("the defaults: {error}"))?;
	let mut layers = vec![Layer {
		name: "the defaults".to_owned(),
		table: shipped,
		is_project: false,
	}];
	let own = home.map(|home| files(root, Some(home))[0].clone());
	for path in files(root, home) {
		if !path.is_file() {
			continue;
		}
		let name = path.display().to_string();
		let text = fs::read_to_string(&path)
			.map_err(|error| format!("{name}: {error}"))?;
		let table = text.parse().map_err(|error: toml::de::Error| {
			// All of it, with the place in the file drawn, is many lines.
			let line = error.span().map_or(1, |at| {
				text[..at.start.min(text.len())].matches('\n').count() + 1
			});
			format!("{name} line {line}: {}", error.message())
		})?;
		layers.push(Layer {
			name,
			table,
			is_project: Some(&path) != own.as_ref(),
		});
	}
	Ok(layers)
}

/// The defaults, and over them what the person's own file sets; that is left out
/// where it cannot be read.
pub(crate) fn own_tables(home: Option<&Path>) -> Vec<Table> {
	let own = home.and_then(|home| {
		let path = files(Path::new(""), Some(home)).swap_remove(0);
		fs::read_to_string(path).ok()?.parse().ok()
	});
	SHIPPED.parse().ok().into_iter().chain(own).collect()
}

/// The entries of `[ignore].paths` as they were written, for git to read.
///
/// # Errors
/// As for [`Settings::read`].
pub(crate) fn ignored(
	root: &Path,
	home: Option<&Path>,
) -> Result<Vec<String>, String> {
	let mut ignored = Vec::new();
	for Layer { name, table, .. } in layers(root, home)? {
		let found = texts(&table, "ignore", "paths")
			.map_err(|why| format!("{name}: {why}"))?;
		ignored = found.unwrap_or(ignored);
	}
	Ok(ignored)
}

impl Settings {
	/// Reads what counts for a project. A later file's list takes the place
	/// of an earlier one's.
	///
	/// # Errors
	/// Which file is wrong and how. It is never passed over: what it leaves
	/// out would then be reviewed.
	pub fn read(root: &Path, home: Option<&Path>) -> Result<Self, String> {
		let (mut ignored, mut folders) = (Vec::new(), Vec::new());
		for Layer { name, table, .. } in layers(root, home)? {
			let of = |section: &str, key: &str| {
				texts(&table, section, key)
					.map_err(|why| format!("{name}: {why}"))
			};
			if let Some(found) = of("ignore", "paths")? {
				ignored = found;
			}
			if let Some(found) = of("path", "build_folders")? {
				folders = found;
			}
		}
		if let Some(form) = ignored.iter().find(|one| one.starts_with(':')) {
			return Err(format!(
				"[ignore].paths: '{form}' is not supported when reviewing \
				 existing code; use a plain path or a pattern with *"
			));
		}
		let plain = ignored.iter().map(|one| {
			let path = one.strip_prefix("./").unwrap_or(one);
			path.trim_end_matches('/').to_owned()
		});
		Ok(Self {
			ignored: plain.filter(|path| !path.is_empty()).collect(),
			build_folders: folders.into_iter().collect(),
		})
	}
}

/// The texts that a project's files and the person's own set for a key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Set {
	/// What the project's files say, which may be another person's.
	pub(crate) by_project: Option<String>,
	/// What the person's own file for every project says.
	pub(crate) by_person: Option<String>,
}

/// Reads a text that a table may set. A file that cannot be read sets nothing
/// here.
pub(crate) fn text(
	root: &Path,
	home: Option<&Path>,
	table: &str,
	key: &str,
) -> Set {
	let read = |path: &PathBuf| {
		let config: Table = fs::read_to_string(path).ok()?.parse().ok()?;
		let value: &Value = config.get(table)?.get(key)?;
		let text = value.as_str()?;
		(!text.trim().is_empty()).then(|| text.to_owned())
	};
	let files = files(root, home);
	let (own, project) = files.split_at(usize::from(home.is_some()));
	Set {
		by_project: project.iter().rev().find_map(read),
		by_person: own.iter().find_map(read),
	}
}
