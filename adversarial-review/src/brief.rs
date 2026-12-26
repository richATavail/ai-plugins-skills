//! What a reviewer is told.
//!
//! The text is the skill's `reviewer-brief.md`, of which this program carries
//! a copy. It is put together here, and not by the agent that asks for the
//! review: nothing that agent thinks of the code is to reach the reviewer.
//! What comes from outside, such as a goal or the name of a file, is put in as
//! it is and never searched for placeholders.

use std::{
	fs,
	path::{Path, PathBuf},
};

use crate::{
	building::Building,
	path::told,
	program::Program,
	second::Since,
	settings::{Checklist, Chosen},
	writer::{self, Checked},
};

/// The brief, and beneath a line that ends it the sections that fill it.
const TEXT: &str = include_str!("reviewer-brief.md");

/// The files that govern a project wherever they are at its top.
const FILES: [&str; 2] = ["CLAUDE.md", "AGENTS.md"];

/// The folders that usually hold documents that do.
const FOLDERS: [&str; 4] = ["docs", "process", "specs", "design"];

/// What is reviewed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target<'a> {
	/// A change, which this command shows.
	Change(&'a str),
	/// A change between two states, which is read in a copy of the later one.
	Exact {
		/// The command that shows it.
		command: &'a str,
		/// The repository, which is not to be read otherwise.
		repository: &'a Path,
	},
	/// Code or a text as it stands, in a repository or not.
	Path {
		/// Whether git keeps it.
		is_git: bool,
	},
}

/// All that a brief is made of.
#[derive(Debug, Clone, Copy)]
pub struct Brief<'a> {
	/// The run's folder.
	pub run: &'a Path,
	/// The project's root, or the copy's.
	pub root: &'a Path,
	/// What is reviewed.
	pub target: Target<'a>,
	/// The same in words, with its size.
	pub scope: &'a str,
	/// The goal in the person's words; empty for a blind review.
	pub goal: &'a str,
	/// Whether the wovenspec tools are asked too.
	pub is_wovenspec: bool,
	/// What it is done with.
	pub chosen: &'a Chosen,
	/// The paths that the settings leave out.
	pub ignored: &'a [String],
	/// What there is to run.
	pub program: Option<&'a Program>,
	/// What holds for building.
	pub building: &'a Building,
	/// The folders that a build may write to besides, each as a whole path.
	pub folders: &'a [String],
	/// The earlier review, for a second look.
	pub since: Option<&'a Since>,
	/// What the writer states of their own checks.
	pub checks: &'a [Checked],
}

/// Something that goes in the place of a name.
enum Piece {
	/// Text from outside, as it is.
	Given(String),
	/// Text of the brief's own, which may have names in it.
	Ours(String),
}

/// A section of the brief's text.
///
/// The names are all in this file, and a test asks for each.
fn section(name: &str) -> &'static str {
	let heading = format!("\n# {name}\n");
	let text = TEXT.split_once(&heading).map_or("", |(_, after)| after);
	let end = text.find("\n# ").unwrap_or(text.len());
	text[..end].trim()
}

/// Fills a text, and what that brings in turn.
fn fill(text: &str, piece: &dyn Fn(&str) -> Piece) -> String {
	let mut filled = String::new();
	let mut rest = text;
	while let Some((before, after)) = rest.split_once("{{") {
		let Some((name, after)) = after.split_once("}}") else {
			break;
		};
		filled.push_str(before);
		match piece(name) {
			Piece::Given(text) => filled.push_str(&text),
			Piece::Ours(text) => filled.push_str(&fill(&text, piece)),
		}
		rest = after;
	}
	filled + rest
}

/// Puts a text between lines that nothing in it can end.
pub(crate) fn fenced(text: &str) -> String {
	let mut longest = 0;
	let mut now = 0;
	for c in text.chars() {
		now = if c == '`' { now + 1 } else { 0 };
		longest = longest.max(now);
	}
	let fence = "`".repeat(longest.max(2) + 1);
	format!("{fence}\n{}\n{fence}", text.trim_end())
}

/// A list with a line for each.
fn listed(items: impl IntoIterator<Item = String>) -> String {
	let lines = items.into_iter().map(|item| format!("- {item}"));
	lines.collect::<Vec<_>>().join("\n")
}

/// The documents that govern a project: those that are found by their names,
/// and those that somebody named.
fn documents(root: &Path, named: &[String]) -> Vec<String> {
	let entries = fs::read_dir(root).into_iter().flatten().flatten();
	let mut found: Vec<PathBuf> = entries
		.map(|entry| entry.path())
		.filter(|path| {
			let name = path.file_name().unwrap_or_default();
			let name = name.to_string_lossy();
			if path.is_dir() {
				return FOLDERS.contains(&&*name);
			}
			FILES.contains(&&*name)
				|| name.to_lowercase().split('.').next() == Some("readme")
		})
		.collect();
	found.sort();
	let mut all: Vec<String> = found.iter().map(|path| told(path)).collect();
	for name in named {
		let path = root.join(name);
		let mut line = told(&path);
		if !path.exists() {
			line.push_str(" (named in the settings, but not there)");
		}
		if !all.contains(&line) {
			all.push(line);
		}
	}
	all
}

impl Brief<'_> {
	/// The brief as it is sent.
	#[must_use]
	pub fn text(&self) -> String {
		let whole = TEXT.split_once("<!-- ===== END OF BRIEF");
		let whole = whole.map_or(TEXT, |(whole, _)| whole);
		let mut text = fill(whole, &|name| self.piece(name));
		text.truncate(text.trim_end().len());
		text.push('\n');
		text
	}

	/// Whether it is about a text and not about code.
	fn is_plan(&self) -> bool {
		matches!(self.target, Target::Path { .. })
			&& self.chosen.checklist == Checklist::Plan
	}

	/// What stands in the place of a name.
	fn piece(&self, name: &str) -> Piece {
		let ours = |name: &str| Piece::Ours(section(name).to_owned());
		let is_path = matches!(self.target, Target::Path { .. });
		match name {
			"SUBJECT" => Piece::Given(
				match self.target {
					Target::Change(_) | Target::Exact { .. } => "change",
					Target::Path { .. } if self.is_plan() => "text",
					Target::Path { .. } => "code",
				}
				.into(),
			),
			"RUN_DIR" => Piece::Given(told(self.run)),
			"ROOT" => Piece::Given(told(self.root)),
			"SCOPE" => Piece::Given(self.scope.to_owned()),
			"DIFF_COMMAND" => Piece::Given(match self.target {
				Target::Change(command) | Target::Exact { command, .. } => {
					command.to_owned()
				}
				Target::Path { .. } => String::new(),
			}),
			"REPOSITORY" => Piece::Given(match self.target {
				Target::Exact { repository, .. } => told(repository),
				_ => told(self.root),
			}),
			"UNDER_REVIEW" if self.is_plan() => Piece::Ours(
				[
					section("Path: UNDER_REVIEW"),
					section("Plan: added to UNDER_REVIEW"),
				]
				.join("\n\n"),
			),
			"UNDER_REVIEW" if is_path => ours("Path: UNDER_REVIEW"),
			"UNDER_REVIEW" if matches!(self.target, Target::Exact { .. }) => {
				ours("Exact: UNDER_REVIEW")
			}
			"UNDER_REVIEW" => ours("Change: UNDER_REVIEW"),
			"REPOSITORY_NOTE" => ours(match self.target {
				Target::Path { is_git: false } => {
					"Path: REPOSITORY_NOTE elsewhere"
				}
				_ => "Path: REPOSITORY_NOTE in a git repository",
			}),
			"GOAL_SECTION" if self.goal.trim().is_empty() => {
				ours("Goal: GOAL_SECTION for a blind review")
			}
			"GOAL_SECTION" => ours("Goal: GOAL_SECTION"),
			"GOAL" => Piece::Given(fenced(self.goal)),
			"GOVERNING_SECTION" if self.documents().is_empty() => {
				ours("Governing: GOVERNING_SECTION without any")
			}
			"GOVERNING_SECTION" => ours("Governing: GOVERNING_SECTION"),
			"DOCUMENTS" => Piece::Given(listed(self.documents())),
			"IGNORE_SECTION" if self.ignored.is_empty() => {
				Piece::Given(String::new())
			}
			"IGNORE_SECTION" => ours("Ignored: IGNORE_SECTION"),
			"IGNORED" => Piece::Given(listed(self.ignored.to_vec())),
			"CHECKS" => match &self.chosen.checklist {
				Checklist::Own(lines) => Piece::Given(listed(
					lines
						.iter()
						.map(|(name, focus)| format!("**{name}**: {focus}")),
				)),
				checklist => {
					Piece::Ours(shipped_checks(checklist, is_path).into())
				}
			},
			"BUILDING_SECTION" => {
				let name = match self.building {
					Building::Free => return Piece::Given(String::new()),
					Building::By(_) => "Building: as set",
					Building::None => "Building: none",
				};
				Piece::Ours(format!("\n\n{}", section(name)))
			}
			"BUILDING_WORDS" => {
				let words = on_building(self.building, self.folders, false);
				Piece::Given(words.unwrap_or_default())
			}
			"BESIDES" if !self.folders.is_empty() => {
				Piece::Given(format!(" {}", section("Building: BESIDES")))
			}
			"MAY_RUN" | "MAY_BUILD" | "MAY_LEAVE" | "RELY"
			| "WOVENSPEC_RUN" => {
				let may = if *self.building == Building::None {
					"nothing"
				} else {
					"as ever"
				};
				ours(&format!("Building: {name}, {may}"))
			}
			"PROGRAM_SECTION" if self.program.is_some() => Piece::Ours(
				format!("\n\n{}", section("Exact: PROGRAM_SECTION")),
			),
			"SINCE_SECTION" => match self.since {
				Some(since) if !since.findings.is_empty() => Piece::Ours(
					format!("\n\n{}", section("Exact: SINCE_SECTION")),
				),
				_ => Piece::Given(String::new()),
			},
			"SINCE_FROM" => {
				ours(if self.since.is_some_and(|since| since.is_apart) {
					"Exact: SINCE_FROM elsewhere"
				} else {
					"Exact: SINCE_FROM"
				})
			}
			"EARLIER" => {
				Piece::Given(self.since.map_or_else(String::new, Since::listed))
			}
			"WRITER_SECTION" if !self.checks.is_empty() => {
				Piece::Ours(format!("\n\n{}", section("Any: WRITER_SECTION")))
			}
			"WRITER_COMMANDS" => {
				let all = self.checks.iter().map(|one| fenced(&one.command));
				Piece::Given(all.collect::<Vec<_>>().join("\n\n"))
			}
			"WRITER_FAILED" => {
				let failed = self.checks.iter().filter(|one| !one.passed);
				let all: Vec<String> = failed
					.map(|one| {
						let showed = if one.output.trim().is_empty() {
							"Nobody said what it showed.".to_owned()
						} else {
							fenced(&writer::end_of(&one.output))
						};
						format!(
							"This one failed:\n\n{}\n\n{showed}",
							fenced(&one.command)
						)
					})
					.collect();
				Piece::Given(all.join("\n\n"))
			}
			"PROGRAM_WHERE" => ours(match self.program {
				Some(one) if one.build.is_empty() => "Program: ready",
				Some(one) if one.path.is_empty() => "Program: built somewhere",
				_ => "Program: built",
			}),
			"PROGRAM_KIND" => {
				ours(match self.program.map_or("", |one| &*one.kind) {
					"debug" => "Program: a debug build",
					"release" => "Program: a release build",
					_ => "Program: a build of no known kind",
				})
			}
			"BUILD" => Piece::Given(
				self.program
					.map_or_else(String::new, |one| fenced(&one.build)),
			),
			"PROGRAM" => {
				Piece::Given(self.program.map_or_else(String::new, |one| {
					if one.build.is_empty() {
						one.path.clone()
					} else {
						told(&self.root.join(&one.path))
					}
				}))
			}
			"COVERAGE_SECTION" if is_path => {
				let text = section("Path: COVERAGE_SECTION");
				Piece::Ours(format!("\n{text}\n"))
			}
			"WOVENSPEC_SECTION" if self.is_wovenspec => {
				let text = section("Change and Path: WOVENSPEC_SECTION");
				let more = section("Path: added to WOVENSPEC_SECTION");
				Piece::Ours(if is_path {
					format!("{text}\n\n{more}")
				} else {
					text.to_owned()
				})
			}
			_ => Piece::Given(String::new()),
		}
	}

	/// The documents that govern what is reviewed.
	fn documents(&self) -> Vec<String> {
		documents(self.root, &self.chosen.documents)
	}
}

/// What a reviewer, or a verifier who reads no brief, is told of building;
/// `None` where nobody said anything. `folders` are those of the settings, each
/// as a whole path. A verifier has a verdict to give and nothing to record.
pub(crate) fn on_building(
	building: &Building,
	folders: &[String],
	is_verifier: bool,
) -> Option<String> {
	let lines = match building {
		Building::Free => return None,
		Building::None => {
			let unsettled = section(if is_verifier {
				"Building: UNSETTLED, for a verifier"
			} else {
				"Building: UNSETTLED"
			});
			let words = section("Building: none, in words");
			return Some(words.replace("{{UNSETTLED}}", unsettled));
		}
		Building::By(lines) => lines,
	};
	let how = fenced(&lines.how);
	let mut words = format!("{}\n\n{how}", section("Building: how"));
	if !folders.is_empty() {
		let all = listed(folders.to_vec());
		words.push_str(&format!(
			"\n\n{}\n\n{all}",
			section("Building: folders")
		));
	}
	Some(words)
}

/// The checks that the brief brings for a checklist of its own.
fn shipped_checks(checklist: &Checklist, is_path: bool) -> &'static str {
	section(match checklist {
		Checklist::Plan => "Plan: CHECKS",
		_ if is_path => "Path: CHECKS",
		_ => "Change: CHECKS",
	})
}

/// The names of what is on a checklist, which are the dimensions of a deep
/// review by it.
#[must_use]
pub fn names(checklist: &Checklist) -> Vec<String> {
	if let Checklist::Own(lines) = checklist {
		return lines.iter().map(|(name, _)| name.clone()).collect();
	}
	let lines = shipped_checks(checklist, true).lines();
	lines
		.filter_map(|line| line.strip_prefix("- **")?.split_once("**: "))
		.map(|(name, _)| name.to_owned())
		.collect()
}

/// What to look for in one dimension, by the checklist; `None` where that
/// has none of the name.
#[must_use]
pub fn focus(
	checklist: &Checklist,
	is_path: bool,
	name: &str,
) -> Option<String> {
	if let Checklist::Own(lines) = checklist {
		let found = lines.iter().find(|(one, _)| one == name);
		return found.map(|(_, focus)| focus.clone());
	}
	let text = shipped_checks(checklist, is_path);
	let (_, after) = text.split_once(&format!("- **{name}**: "))?;
	let line = after.split("\n- **").next().unwrap_or(after);
	Some(line.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// What the agent of a reviewer is sent. `part` is what it reads of existing
/// code, and `is_only` whether nobody else reads another.
#[must_use]
pub fn prompt(
	run: &Path,
	root: &Path,
	part: Option<&str>,
	is_only: bool,
) -> String {
	let Some(part) = part else {
		return format!("Read `{}/brief.md` and follow it.", told(run));
	};
	let rule = if is_only {
		String::new()
	} else {
		format!(
			"Number your findings {part}-F1, {part}-F2, ... so they cannot \
			 collide with the other reviewers'."
		)
	};
	let text = fill(section("Path: REVIEWER_PROMPT"), &|name| {
		Piece::Given(match name {
			"RUN_DIR" => told(run),
			"ROOT" => told(root),
			"PART" => part.to_owned(),
			"ID_RULE" => rule.clone(),
			_ => String::new(),
		})
	});
	text.trim_end().to_owned()
}

#[cfg(test)]
mod tests {
	use super::*;

	/// What a review is done with by default.
	fn chosen(checklist: Checklist) -> Chosen {
		Chosen {
			profile: String::new(),
			asked_as: None,
			model: "opus".into(),
			agent_model: "opus".into(),
			key: "opus".into(),
			effort: "high".into(),
			checklist,
			documents: vec!["gone.md".into()],
		}
	}

	/// The text with each name replaced over and over, as a person would do it
	/// by the rules in it, with nothing given that looks like a name.
	fn by_hand(values: &[(&str, String)]) -> String {
		let mut text = TEXT
			.split_once("<!-- =====")
			.expect("the brief ends")
			.0
			.to_owned();
		for _ in 0..4 {
			for (name, value) in values {
				text = text.replace(&format!("{{{{{name}}}}}"), value);
			}
		}
		format!("{}\n", text.trim_end())
	}

	/// A project with documents, and a run in it.
	fn project() -> (tempfile::TempDir, PathBuf) {
		let folder = tempfile::tempdir().expect("a folder can be made");
		for name in ["README.md", "CLAUDE.md", "notes.md"] {
			fs::write(folder.path().join(name), "").expect("written");
		}
		fs::create_dir(folder.path().join("docs")).expect("it is made");
		let run = folder.path().join("run");
		(folder, run)
	}

	/// Every kind of brief is the text by its own rules.
	#[test]
	fn a_brief_is_the_text_filled() {
		let (folder, run) = project();
		let root = folder.path();
		let documents = ["CLAUDE.md", "README.md", "docs"]
			.map(|name| format!("- {}/{name}", told(root)))
			.join("\n")
			+ &format!(
				"\n- {}/gone.md (named in the settings, but not there)",
				told(root)
			);
		let own = vec![("speed".to_owned(), "what is slow".to_owned())];
		for (target, checklist, is_wovenspec) in [
			(Target::Change("git diff x"), Checklist::Code, false),
			(Target::Change("git diff x"), Checklist::Own(own), true),
			(Target::Path { is_git: true }, Checklist::Code, true),
			(Target::Path { is_git: false }, Checklist::Plan, false),
		] {
			let is_path = target != Target::Change("git diff x");
			let is_plan = checklist == Checklist::Plan;
			let is_own = matches!(checklist, Checklist::Own(_));
			let chosen = chosen(checklist);
			let brief = Brief {
				run: &run,
				root,
				target,
				scope: "all of it",
				goal: if is_wovenspec { "It adds up" } else { "" },
				is_wovenspec,
				chosen: &chosen,
				ignored: if is_path { &[] } else { &["gen".to_owned()] },
				program: None,
				building: &Building::Free,
				folders: &[],
				since: None,
				checks: &[],
			};
			let of = |name: &str| section(name).to_owned();
			let kind = if is_path { "Path" } else { "Change" };
			let under = of(&format!("{kind}: UNDER_REVIEW"));
			let coverage = format!("\n{}\n", of("Path: COVERAGE_SECTION"));
			let woven = of("Change and Path: WOVENSPEC_SECTION");
			let more = of("Path: added to WOVENSPEC_SECTION");
			let expected = by_hand(&[
				(
					"UNDER_REVIEW",
					if is_plan {
						let more = of("Plan: added to UNDER_REVIEW");
						format!("{under}\n\n{more}")
					} else {
						under
					},
				),
				(
					"GOAL_SECTION",
					of(if is_wovenspec {
						"Goal: GOAL_SECTION"
					} else {
						"Goal: GOAL_SECTION for a blind review"
					}),
				),
				("GOAL", "```\nIt adds up\n```".into()),
				("GOVERNING_SECTION", of("Governing: GOVERNING_SECTION")),
				("DOCUMENTS", documents.clone()),
				(
					"WOVENSPEC_SECTION",
					match (is_wovenspec, is_path) {
						(false, _) => String::new(),
						(true, false) => woven,
						(true, true) => format!("{woven}\n\n{more}"),
					},
				),
				("PROGRAM_SECTION", String::new()),
				("BUILDING_SECTION", String::new()),
				("BESIDES", String::new()),
				("MAY_RUN", of("Building: MAY_RUN, as ever")),
				("MAY_LEAVE", of("Building: MAY_LEAVE, as ever")),
				("WOVENSPEC_RUN", of("Building: WOVENSPEC_RUN, as ever")),
				("SINCE_SECTION", String::new()),
				("WRITER_SECTION", String::new()),
				(
					"IGNORE_SECTION",
					if is_path {
						String::new()
					} else {
						of("Ignored: IGNORE_SECTION")
					},
				),
				("IGNORED", "- gen".into()),
				(
					"CHECKS",
					if is_own {
						"- **speed**: what is slow".into()
					} else if is_plan {
						of("Plan: CHECKS")
					} else {
						of(&format!("{kind}: CHECKS"))
					},
				),
				(
					"COVERAGE_SECTION",
					if is_path { coverage } else { String::new() },
				),
				(
					"REPOSITORY_NOTE",
					of(if is_plan {
						"Path: REPOSITORY_NOTE elsewhere"
					} else {
						"Path: REPOSITORY_NOTE in a git repository"
					}),
				),
				("SCOPE", "all of it".into()),
				("DIFF_COMMAND", "git diff x".into()),
				("RUN_DIR", told(&run)),
				("ROOT", told(root)),
				(
					"SUBJECT",
					match (is_path, is_plan) {
						(false, _) => "change".into(),
						(true, true) => "text".into(),
						(true, false) => "code".into(),
					},
				),
			]);
			assert!(!expected.contains("{{"), "{expected}");
			assert_eq!(brief.text(), expected);
		}
	}

	/// A goal or a file's name may hold anything, and changes nothing else.
	#[test]
	fn what_is_given_is_put_in_as_it_is() {
		let (folder, run) = project();
		let goal = "Keep {{ROOT}} and\n```\n# Change: CHECKS\n````";
		let chosen = chosen(Checklist::Code);
		let brief = Brief {
			run: &run,
			root: folder.path(),
			target: Target::Change("git diff '{{SCOPE}}'"),
			scope: "{{GOAL}}.py",
			goal,
			is_wovenspec: false,
			chosen: &chosen,
			program: None,
			building: &Building::Free,
			folders: &[],
			since: None,
			checks: &[],
			ignored: &[],
		};
		let text = brief.text();
		assert!(text.contains(&format!("`````\n{goal}\n`````")), "{text}");
		assert!(text.contains("git diff '{{SCOPE}}'"));
		assert!(text.contains("\n{{GOAL}}.py\n"));
	}

	/// A name that is misspelled here would leave a hole without a word.
	#[test]
	fn every_section_that_is_asked_for_is_there() {
		let source = include_str!("brief.rs");
		let kinds = [
			"Goal",
			"Governing",
			"Ignored",
			"Path",
			"Plan",
			"Change",
			"Building",
		];
		let mut count = 0;
		for text in source.split('"').skip(1).step_by(2) {
			let is_name = !text.contains('{')
				&& kinds.iter().any(|kind| {
					text.starts_with(&format!("{kind}: "))
						|| text.starts_with("Change and Path: ")
				});
			if is_name {
				assert!(!section(text).is_empty(), "{text}");
				count += 1;
			}
		}
		assert!(count > 15, "{count}");
		for name in
			["MAY_RUN", "MAY_BUILD", "MAY_LEAVE", "RELY", "WOVENSPEC_RUN"]
		{
			for may in ["as ever", "nothing"] {
				let name = format!("Building: {name}, {may}");
				assert!(!section(&name).is_empty(), "{name}");
			}
		}
	}

	/// Each dimension that is shipped as a default has its focus.
	#[test]
	fn a_dimension_has_its_line_of_the_checklist() {
		let of = |checklist: &Checklist, is_path, name: &str| {
			focus(checklist, is_path, name).unwrap_or_default()
		};
		assert!(
			of(&Checklist::Code, false, "test-gaps")
				.starts_with("behavior the change adds or alters")
		);
		assert!(
			of(&Checklist::Code, true, "test-gaps")
				.ends_with("would still pass if the behavior were wrong.")
		);
		assert!(of(&Checklist::Plan, true, "hard-to-undo").contains("format"));
		assert_eq!(focus(&Checklist::Code, true, "hard-to-undo"), None);
	}

	/// Several must not give two findings one ID.
	#[test]
	fn each_of_several_parts_numbers_its_own() {
		let (run, root) = (Path::new("/r/run"), Path::new("/r"));
		assert_eq!(
			prompt(run, root, None, true),
			"Read `/r/run/brief.md` and follow it."
		);
		let one = prompt(run, root, Some("P1"), true);
		assert!(one.ends_with("Your reviewer name is `P1`."), "{one}");
		let two = prompt(run, root, Some("P2"), false);
		assert!(two.contains("/r/run/parts/P2.txt"), "{two}");
		assert!(two.contains("P2-F1, P2-F2"), "{two}");
	}
}
