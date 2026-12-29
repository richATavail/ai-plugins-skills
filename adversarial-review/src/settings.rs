//! What a review is done with: the model, the effort, what is checked, and
//! whether a session may start one by itself.
//!
//! The files that set it are those of [`config`](crate::config). A person's
//! own counts for more than a project's in one thing: what a session may
//! spend. A project's files may come with a clone, so for a session they set
//! neither leave, nor model, nor effort.

use std::path::{Path, PathBuf};

use serde_json::{Value as Json, json};
use toml::{Table, Value};
use tool_screen::settings::change::Form;

use crate::{
	brief,
	building::{self, Lines},
	config::{Layer, layers},
	cost::prices_in,
	git,
	json::Object,
	path::{as_stored, real, told},
	place::{self, WORDS},
	program::{self, set_in},
};

/// How hard a model may think, by the names Claude Code has for it.
pub const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// The checklists that the reviewer's brief brings.
const SHIPPED: [&str; 2] = ["code", "plan"];

/// What a reviewer works through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checklist {
	/// The brief's own, for code.
	Code,
	/// The brief's own, for a plan or another text.
	Plan,
	/// One that somebody wrote: each thing's name, and what to look for.
	Own(Vec<(String, String)>),
}

/// What a review is asked to be done with. What is not said is as set.
#[derive(Debug, Clone, Copy, Default)]
pub struct Asked<'a> {
	/// A profile by name.
	pub profile: Option<&'a str>,
	/// A model by its name in the settings.
	pub model: Option<&'a str>,
	/// One of [`EFFORTS`].
	pub effort: Option<&'a str>,
}

/// What a review is done with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chosen {
	/// The profile; empty for none.
	pub profile: String,
	/// For the second of two reviews, the profile whose checklist and
	/// documents it goes by, empty for none; `None` where those are its own.
	pub asked_as: Option<String>,
	/// The model by its name in the settings, and beside it the one it stands
	/// for where that has another name, such as `quick (haiku)`.
	pub model: String,
	/// The model by its name in the settings alone.
	pub key: String,
	/// The same as Claude Code's Agent tool knows it.
	pub agent_model: String,
	/// One of [`EFFORTS`].
	pub effort: String,
	/// What is checked.
	pub checklist: Checklist,
	/// Documents to read besides those that are found.
	pub documents: Vec<String>,
}

/// What the findings of a deep review are verified with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verifier {
	/// The model, named as in [`Chosen::model`].
	pub model: String,
	/// The same as Claude Code's tools know it.
	pub agent_model: String,
	/// One of [`EFFORTS`].
	pub effort: String,
	/// How many findings each verifier is given.
	pub batch: i64,
}

/// Every setting that counts for a project.
#[derive(Debug, Clone)]
pub struct Settings {
	/// By all files.
	all: Table,
	/// By what is shipped and the person's own file.
	own: Table,
	/// Each key that does nothing, with its file.
	unknown: Vec<String>,
	/// The files that were read, the first of least weight.
	files: Vec<String>,
	/// For each value that is no default, the file with the last word on it.
	from: Object,
	/// What the person set to be run in a review of this project.
	program: Option<program::Set>,
	/// What they wrote on building in it.
	building: Option<Lines>,
}

/// What a setting holds.
#[derive(Clone, Copy)]
enum Kind {
	/// Any text.
	Text,
	/// Yes or no.
	Flag,
	/// A number.
	Number,
	/// Some texts.
	Texts,
	/// One of [`WORDS`](place::WORDS).
	Place,
	/// One of [`EFFORTS`].
	Effort,
	/// Some of them.
	Efforts,
	/// Whole paths, or from the home folder.
	Folders,
	/// More settings.
	More,
}

/// What the setting at a place holds; `None` where there is none.
fn kind(place: &[&str]) -> Option<Kind> {
	Some(match place {
		["defaults", "ask"]
		| ["wovenspec", "no_wovenspec"]
		| ["agents", "may_start" | "may_give_checks"] => Kind::Flag,
		["defaults", "reviewer_effort" | "verifier_effort"]
		| ["profiles", _, "effort"] => Kind::Effort,
		["defaults", "scope" | "reviewer_model" | "verifier_model"]
		| ["models", _, "agent_model" | "label" | "note"]
		| ["profiles", _, "model" | "checklist"]
		| ["checklists" | "deep", _, _]
		| ["pane", "editor"] => Kind::Text,
		["deep", "max_dimensions" | "verifier_batch"]
		| ["cleanup", "stale_days"] => Kind::Number,
		["deep", "dimensions"]
		| ["ignore", "paths"]
		| ["governing", "extra_documents"]
		| ["path", "build_folders"]
		| ["profiles", _, "documents"]
		| ["agents", "models"] => Kind::Texts,
		["agents", "efforts"] => Kind::Efforts,
		["agents", "projects"] => Kind::Folders,
		["runs", "place"] => Kind::Place,
		[
			"models" | "defaults" | "deep" | "cleanup" | "ignore" | "governing"
			| "wovenspec" | "pane" | "path" | "profiles" | "checklists"
			| "agents" | "runs",
		]
		| ["models" | "profiles" | "checklists", _]
		| ["deep", "focus"] => Kind::More,
		_ => return None,
	})
}

/// How a person gives the setting at a place; `None` where there is none that a
/// line is enough for.
pub(crate) fn form(place: &[&str]) -> Option<Form> {
	let some = |all: &[&str]| {
		Form::OneOf(all.iter().map(|&it| it.to_owned()).collect())
	};
	Some(match kind(place)? {
		Kind::Text => Form::Text,
		Kind::Flag => Form::Flag,
		Kind::Number => Form::Number,
		Kind::Texts | Kind::Efforts | Kind::Folders => Form::Texts,
		Kind::Place => some(&WORDS),
		Kind::Effort => some(&EFFORTS),
		Kind::More => return None,
	})
}

/// Whether there is a setting at a place, which is no table of more.
pub(crate) fn is_known(place: &[&str]) -> bool {
	kind(place).is_some_and(|it| !matches!(it, Kind::More))
}

/// A list of texts, if it is one.
fn texts(value: &Value) -> Option<Vec<&str>> {
	value.as_array()?.iter().map(Value::as_str).collect()
}

/// The efforts, as a refusal names them.
fn efforts() -> String {
	EFFORTS.join(", ")
}

/// Says what is wrong with a value, if anything.
fn wrong(kind: Kind, value: &Value) -> Option<String> {
	let no_effort = |one: &str| {
		(!EFFORTS.contains(&one)).then(|| {
			format!("there is no effort '{one}'; there are {}", efforts())
		})
	};
	match kind {
		Kind::Text => (!value.is_str()).then(|| "must be a text".into()),
		Kind::Flag => {
			(!value.is_bool()).then(|| "must be true or false".into())
		}
		Kind::Number => {
			(!value.is_integer()).then(|| "must be a whole number".into())
		}
		Kind::More => (!value.is_table()).then(|| "must be a table".into()),
		Kind::Effort => value.as_str().map_or_else(
			|| Some(format!("must be one of {}", efforts())),
			no_effort,
		),
		Kind::Place => {
			let known = value.as_str().is_some_and(|one| WORDS.contains(&one));
			(!known)
				.then(|| format!("must be {}, not {value}", WORDS.join(" or ")))
		}
		Kind::Texts | Kind::Efforts | Kind::Folders => {
			let Some(all) = texts(value) else {
				return Some("must list texts".into());
			};
			match kind {
				Kind::Efforts => all.into_iter().find_map(no_effort),
				Kind::Folders => {
					all.into_iter().find(|one| !is_whole(one)).map(|one| {
						format!("'{one}' must be a whole path or begin with ~/")
					})
				}
				_ => None,
			}
		}
	}
}

/// Whether a folder in the settings does not depend on where one is.
fn is_whole(folder: &str) -> bool {
	folder == "~" || folder.starts_with("~/") || Path::new(folder).is_absolute()
}

/// Looks over a table of a file: what is wrong is refused, and what is not
/// known is added to `unknown`.
fn look(
	table: &Table,
	place: &[&str],
	file: &str,
	unknown: &mut Vec<String>,
) -> Result<(), String> {
	if let ["checklists", name] = place {
		let why = if SHIPPED.contains(name) {
			"is shipped, and cannot be another"
		} else if table.is_empty() {
			"names nothing to check"
		} else {
			""
		};
		if !why.is_empty() {
			return Err(format!("{file}: {} {why}", place.join(".")));
		}
	}
	for (key, value) in table {
		let mut place = place.to_vec();
		place.push(key);
		let name = place.join(".");
		let Some(kind) = kind(&place) else {
			unknown.push(format!("{file}: {name}"));
			continue;
		};
		if let Some(why) = wrong(kind, value) {
			return Err(format!("{file}: {name}: {why}"));
		}
		if let Some(more) = value.as_table() {
			look(more, &place, file, unknown)?;
		}
	}
	Ok(())
}

/// Puts one table over another, key by key.
fn put_over(under: &mut Table, over: &Table) {
	for (key, value) in over {
		if let (Some(Value::Table(under)), Value::Table(over)) =
			(under.get_mut(key), value)
		{
			put_over(under, over);
		} else {
			under.insert(key.clone(), value.clone());
		}
	}
}

/// Notes for each value in a table that it is from this file.
fn note_from<'a>(
	table: &'a Table,
	place: &mut Vec<&'a str>,
	file: &str,
	from: &mut Object,
) {
	for (key, value) in table {
		place.push(key);
		match value {
			Value::Table(more) => note_from(more, place, file, from),
			_ if kind(place).is_some() => {
				from.insert(place.join("."), told(Path::new(file)).into());
			}
			_ => {}
		}
		place.pop();
	}
}

/// What stands at a place.
fn at<'a>(table: &'a Table, place: &[&str]) -> Option<&'a Value> {
	let (last, before) = place.split_last()?;
	let within = before
		.iter()
		.try_fold(table, |table, key| table.get(*key)?.as_table())?;
	within.get(*last)
}

/// The text at a place.
fn text<'a>(table: &'a Table, place: &[&str]) -> Option<&'a str> {
	at(table, place)?.as_str()
}

/// The names of what a table holds, for a refusal: by the alphabet, since a
/// table is in the order of its file or not, by which program this is part of.
fn names(table: &Table, key: &str) -> Vec<String> {
	let held = table.get(key).and_then(Value::as_table);
	let mut names: Vec<String> =
		held.map_or_else(Vec::new, |held| held.keys().cloned().collect());
	names.sort();
	names
}

/// A model as it is told: a project's file may have one's name stand for
/// another, which could cost more.
fn named(name: &str, agent_model: &str) -> String {
	if name == agent_model {
		return name.to_owned();
	}
	format!("{name} ({agent_model})")
}

/// The model of a name.
fn model<'a>(table: &'a Table, name: &str) -> Result<&'a str, String> {
	text(table, &["models", name, "agent_model"]).ok_or_else(|| {
		let models = names(table, "models").join(", ");
		format!("there is no model '{name}'; there are {models}")
	})
}

/// The file that has the last word on what stands at a place.
fn file_of<'a>(files: &'a [(String, Table)], place: &[&str]) -> &'a str {
	let has = |(_, table): &&(String, Table)| at(table, place).is_some();
	files.iter().rev().find(has).map_or("", |(name, _)| name)
}

/// Checks that every model and checklist that is named is there. What only a
/// profile names is added to `unknown`: another project may have it, and it is
/// refused once somebody asks for that profile.
fn check_names(
	all: &Table,
	files: &[(String, Table)],
	unknown: &mut Vec<String>,
) -> Result<(), String> {
	let told = |place: &[&str], why: String| {
		format!("{}: {}: {why}", file_of(files, place), place.join("."))
	};
	for key in ["reviewer_model", "verifier_model"] {
		let place = ["defaults", key];
		if let Some(name) = text(all, &place) {
			model(all, name).map_err(|why| told(&place, why))?;
		}
	}
	let place = ["agents", "models"];
	for name in at(all, &place).and_then(texts).unwrap_or_default() {
		model(all, name).map_err(|why| told(&place, why))?;
	}
	for profile in names(all, "profiles") {
		let place = ["profiles", &profile, "model"];
		let why = text(all, &place).and_then(|name| model(all, name).err());
		unknown.extend(why.map(|why| told(&place, why)));
		let place = ["profiles", &profile, "checklist"];
		let why = text(all, &place).and_then(|name| checklist(all, name).err());
		unknown.extend(why.map(|why| told(&place, why)));
	}
	Ok(())
}

/// A checklist by its name.
fn checklist(table: &Table, name: &str) -> Result<Checklist, String> {
	match name {
		"code" => return Ok(Checklist::Code),
		"plan" => return Ok(Checklist::Plan),
		_ => {}
	}
	let Some(Value::Table(own)) = at(table, &["checklists", name]) else {
		let mut known: Vec<String> = SHIPPED.map(str::to_owned).to_vec();
		known.extend(names(table, "checklists"));
		let known = known.join(", ");
		return Err(format!(
			"there is no checklist '{name}'; there are {known}"
		));
	};
	let lines = own.iter().filter_map(|(name, focus)| {
		focus.as_str().map(|focus| (name.clone(), focus.to_owned()))
	});
	let mut lines: Vec<(String, String)> = lines.collect();
	lines.sort();
	Ok(Checklist::Own(lines))
}

/// What tells a project from others: its repository, which all its worktrees
/// share, or else its folder.
fn identity(folder: &Path) -> PathBuf {
	let asked = ["rev-parse", "--git-common-dir"];
	let shared = git::output(folder, &asked).ok();
	let shared = shared.map(|path| {
		let path = String::from_utf8_lossy(&path);
		folder.join(path.trim_end_matches(['\r', '\n']))
	});
	as_stored(&real(&shared.unwrap_or_else(|| folder.to_owned())))
}

/// A folder in the person's settings as a path.
fn path_of(folder: &str, home: Option<&Path>) -> PathBuf {
	match (folder.strip_prefix('~'), home) {
		(Some(rest), Some(home)) => home.join(rest.trim_start_matches('/')),
		_ => folder.into(),
	}
}

/// That an entry of the person's settings is for a project that is not there,
/// which is most likely misspelled.
fn missing(
	file: &str,
	table: &str,
	project: &str,
	home: Option<&Path>,
) -> Option<String> {
	(!path_of(project, home).is_dir()).then(|| {
		format!("{file}: {table}: the project '{project}', which is not there")
	})
}

/// Whether a folder in the person's settings is of the project at `root`.
fn is_of(folder: &str, root: &Path, home: Option<&Path>) -> bool {
	let folder = path_of(folder, home);
	folder.is_dir() && identity(&folder) == identity(root)
}

impl Settings {
	/// Reads what counts for the project at `root`. `home` is the person's own
	/// folder.
	///
	/// # Errors
	/// Which file is wrong, where and how.
	pub fn read(root: &Path, home: Option<&Path>) -> Result<Self, String> {
		let (mut all, mut own) = (Table::new(), Table::new());
		let (mut unknown, mut files) = (Vec::new(), Vec::new());
		let (mut program, mut building) = (None, None);
		// Every worktree goes by the main checkout's files here.
		let main = place::main_of(root);
		let is_main = main
			.as_ref()
			.is_none_or(|main| *main == as_stored(&real(root)));
		let (kept, kept_in) =
			place::word(main.as_deref().unwrap_or(root), home)?;
		let mut from = Object::new();
		for Layer {
			name,
			mut table,
			is_project,
		} in layers(root, home)?
		{
			if is_project && table.remove("agents").is_some() {
				unknown.push(format!(
					"{name}: agents, which only counts in your own settings file"
				));
			}
			prices_in(&table).map_err(|why| format!("{name}: {why}"))?;
			// They are a list, which goes beside another and not over it, and
			// nothing here goes by them.
			if table.remove("prices").is_some() && is_project {
				unknown.push(format!(
					"{name}: prices, which only count in your own settings file"
				));
			}
			let set = if is_project {
				Vec::new()
			} else {
				set_in(&table)
					.map_err(|why| format!("{name}: programs: {why}"))?
			};
			if table.remove("programs").is_some() && is_project {
				unknown.push(format!(
					"{name}: programs, which only count in your own settings \
					 file"
				));
			}
			for one in set {
				if !is_whole(&one.project) {
					return Err(format!(
						"{name}: programs: the project '{}' must be a whole \
						 path or begin with ~/",
						one.project
					));
				}
				if !is_of(&one.project, root, home) {
					unknown.extend(missing(
						&name,
						"programs",
						&one.project,
						home,
					));
					continue;
				}
				if program.is_none() {
					program = Some(one);
				} else {
					unknown.push(format!(
						"{name}: programs: '{}' for {}, which is of the same \
						 repository as one before it",
						one.said.build, one.project
					));
				}
			}
			let set = if is_project {
				Vec::new()
			} else {
				building::set_in(&table, is_whole)
					.map_err(|why| format!("{name}: building: {why}"))?
			};
			if table.remove("building").is_some() && is_project {
				unknown.push(format!(
					"{name}: building, which only counts in your own settings \
					 file"
				));
			}
			for one in set {
				if !is_whole(&one.project) {
					return Err(format!(
						"{name}: building: the project '{}' must be a whole \
						 path or begin with ~/",
						one.project
					));
				}
				if !is_of(&one.project, root, home) {
					unknown.extend(missing(
						&name,
						"building",
						&one.project,
						home,
					));
					continue;
				}
				if building.is_none() {
					building = Some(one.lines);
				} else {
					unknown.push(format!(
						"{name}: building: a second one for {}, which is of \
						 the same repository as one before it",
						one.project
					));
				}
			}
			look(&table, &[], &name, &mut unknown)?;
			if is_project && !is_main {
				let own = table.remove("runs");
				let own = own.as_ref().and_then(|own| own.get("place"));
				if own.is_some_and(|own| own.as_str() != Some(kept)) {
					unknown.push(format!(
						"{name}: runs.place, which only counts in the main \
						 checkout's files and is {kept}"
					));
				}
			}
			if !files.is_empty() {
				note_from(&table, &mut Vec::new(), &name, &mut from);
			}
			put_over(&mut all, &table);
			if !is_project {
				put_over(&mut own, &table);
			}
			files.push((name, table));
		}
		// It goes by the main checkout's files, whichever were read here.
		if let Some(file) = kept_in {
			from.insert("runs.place".into(), told(&file).into());
		}
		if let Some(Value::Table(runs)) = all.get_mut("runs") {
			runs.insert("place".into(), kept.into());
		}
		check_names(&all, &files, &mut unknown)?;
		Ok(Self {
			all,
			own,
			unknown,
			files: files
				.iter()
				.skip(1)
				.map(|(name, _)| told(Path::new(name)))
				.collect(),
			from,
			program,
			building,
		})
	}

	/// Each key that does nothing, with its file.
	pub(crate) fn unknown(&self) -> &[String] {
		&self.unknown
	}

	/// What the person set to be run in a review of this project.
	pub(crate) const fn program(&self) -> Option<&program::Set> {
		self.program.as_ref()
	}

	/// What they wrote on building in it.
	pub(crate) const fn building(&self) -> Option<&Lines> {
		self.building.as_ref()
	}

	/// All of them, as the skill is told.
	#[must_use]
	pub fn told(&self) -> Json {
		let mut lists = Object::new();
		let named = SHIPPED.map(str::to_owned).into_iter();
		for name in named.chain(names(&self.all, "checklists")) {
			if let Ok(list) = checklist(&self.all, &name) {
				lists.insert(name, brief::names(&list).into());
			}
		}
		json!({
			"settings": self.all,
			"efforts": EFFORTS,
			"checklists": lists,
			"program": self.program.as_ref().map(program::Set::told),
			"building": self.building.as_ref().map(Lines::told),
			"unknown": self.unknown,
			"files": self.files,
			"from": self.from,
		})
	}

	/// What a review is done with that a person starts, or, with
	/// `by_session`, a session.
	///
	/// # Errors
	/// That something of that name is not there.
	pub fn choose(
		&self,
		asked: Asked<'_>,
		by_session: bool,
	) -> Result<Chosen, String> {
		let profile = asked.profile.unwrap_or_default();
		if !profile.is_empty()
			&& at(&self.all, &["profiles", profile]).is_none()
		{
			let known = names(&self.all, "profiles").join(", ");
			return Err(format!(
				"there is no profile '{profile}'; there are {known}"
			));
		}
		// What a session spends goes by nothing that came with the project.
		let spending = if by_session { &self.own } else { &self.all };
		let of = |table, key: &str| text(table, &["profiles", profile, key]);
		let default = |key: &str| text(spending, &["defaults", key]);
		let model = asked
			.model
			.or_else(|| of(spending, "model"))
			.or_else(|| default("reviewer_model"))
			.unwrap_or_default();
		let agent_model = self::model(spending, model)?;
		let effort = asked
			.effort
			.or_else(|| of(spending, "effort"))
			.or_else(|| default("reviewer_effort"))
			.unwrap_or_default();
		if !EFFORTS.contains(&effort) {
			let known = efforts();
			return Err(format!(
				"there is no effort '{effort}'; there are {known}"
			));
		}
		let documents = [
			at(&self.all, &["governing", "extra_documents"]),
			at(&self.all, &["profiles", profile, "documents"]),
		];
		let documents = documents.into_iter().flatten().filter_map(texts);
		Ok(Chosen {
			profile: profile.to_owned(),
			asked_as: None,
			model: named(model, agent_model),
			key: model.to_owned(),
			agent_model: agent_model.to_owned(),
			effort: effort.to_owned(),
			checklist: checklist(
				&self.all,
				of(&self.all, "checklist").unwrap_or("code"),
			)?,
			documents: documents.flatten().map(str::to_owned).collect(),
		})
	}

	/// What to look for in a dimension that somebody named themselves.
	#[must_use]
	pub fn focus(&self, name: &str) -> Option<String> {
		text(&self.all, &["deep", "focus", name]).map(str::to_owned)
	}

	/// What a deep review's findings are verified with; `model` is the one a
	/// person picked.
	///
	/// # Errors
	/// That there is no such model.
	pub fn verifier(&self, model: Option<&str>) -> Result<Verifier, String> {
		let default = |key: &str| text(&self.all, &["defaults", key]);
		let model = model.or_else(|| default("verifier_model"));
		let model = model.unwrap_or_default();
		let agent_model = self::model(&self.all, model)?;
		let batch = at(&self.all, &["deep", "verifier_batch"]);
		Ok(Verifier {
			model: named(model, agent_model),
			agent_model: agent_model.to_owned(),
			effort: default("verifier_effort").unwrap_or("medium").to_owned(),
			batch: batch.and_then(Value::as_integer).unwrap_or(1).max(1),
		})
	}

	/// Whether the wovenspec review is switched off.
	#[must_use]
	pub fn is_without_wovenspec(&self) -> bool {
		let set = at(&self.all, &["wovenspec", "no_wovenspec"]);
		set.and_then(Value::as_bool) == Some(true)
	}

	/// Whether a session may start a review with these in the project at
	/// `root`.
	///
	/// # Errors
	/// Why not, and what the person would have to write where.
	pub fn allow(
		&self,
		chosen: &Chosen,
		root: &Path,
		home: Option<&Path>,
	) -> Result<(), String> {
		let file = "~/.claude/adversarial-review.toml";
		let may_start =
			at(&self.own, &["agents", "may_start"]).and_then(Value::as_bool);
		// Said to be off, it is off, whatever else is written there.
		if !may_start.unwrap_or_else(|| self.is_named(root, home)) {
			return Err(format!(
				"a session may not start a review here. The person can allow \
				 it in {file}, under [agents], with may_start = true, or with \
				 projects = [...] for some projects only. Do not write that \
				 yourself: ask the person, or for them to type \
				 /adversarial-review"
			));
		}
		for (key, asked, default) in [
			("models", &chosen.key, "reviewer_model"),
			("efforts", &chosen.effort, "reviewer_effort"),
		] {
			let allowed = at(&self.own, &["agents", key]).and_then(texts);
			let allowed = allowed.unwrap_or_else(|| {
				text(&self.own, &["defaults", default])
					.into_iter()
					.collect()
			});
			if !allowed.contains(&&**asked) {
				let allowed = allowed.join(", ");
				return Err(format!(
					"a session may not use {asked} for a review, only \
					 {allowed}. The person can allow more in {file}, under \
					 [agents], in {key}"
				));
			}
		}
		Ok(())
	}

	/// Whether a session may pass on what the writer states of their checks.
	///
	/// # Errors
	/// That it may not, and what the person would have to write where.
	pub fn allow_checks(&self) -> Result<(), String> {
		let set = at(&self.own, &["agents", "may_give_checks"]);
		if set.and_then(Value::as_bool) == Some(true) {
			return Ok(());
		}
		Err(
			"a session may not pass on the writer's checks here. The person \
		     can allow it in ~/.claude/adversarial-review.toml, under \
		     [agents], with may_give_checks = true. Do not write that \
		     yourself, and leave out checks"
				.into(),
		)
	}

	/// Whether the person named the project at `root` for sessions.
	fn is_named(&self, root: &Path, home: Option<&Path>) -> bool {
		let named = at(&self.own, &["agents", "projects"]).and_then(texts);
		let named = named.unwrap_or_default();
		named.into_iter().any(|folder| is_of(folder, root, home))
	}
}
