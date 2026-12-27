//! The page a person reads: a pure function of a run's files, so that it can
//! be made again whenever what became of a finding is recorded.
//!
//! What agents wrote is not to be trusted. It is escaped wherever it stands,
//! and never searched for placeholders.

use std::collections::BTreeMap;

use crate::{
	conclusion::{Outcome, said as said_by, unchecked},
	cost::Cost,
	disk::Holds,
	json,
	pair::{Compared, asked},
	program::Program,
	run::{
		Check, Exact, Exclusion, Facts, Finding, LeftOut, Reading, Run,
		SEVERITIES, Scope,
	},
	second,
};

/// The page the report is poured into. The build is to need no file beside it.
const TEMPLATE: &str = include_str!("report-template.html");

/// How many characters of a commit's hash are shown.
const COMMIT_WIDTH: usize = 12;

/// The longest list of paths left out that is shown without being opened: a
/// folder of pictures would otherwise push all that follows off the page.
const OPEN_LIST: usize = 20;

/// The reason given for a path skipped as a whole. The heading says it too.
pub const GIT_IGNORED: &str = "ignored by git";

/// How many paths the heading of a closed list names.
const NAMED: usize = 3;

/// The longest description of a check that is shown whole.
const SUMMARY_WIDTH: usize = 110;

/// Escapes text for a page, within an element or a quoted attribute.
fn esc(text: &str) -> String {
	let mut escaped = String::with_capacity(text.len());
	for c in text.chars() {
		match c {
			'&' => escaped.push_str("&amp;"),
			'<' => escaped.push_str("&lt;"),
			'>' => escaped.push_str("&gt;"),
			'"' => escaped.push_str("&quot;"),
			'\'' => escaped.push_str("&#x27;"),
			c => escaped.push(c),
		}
	}
	escaped
}

/// Puts something between two others, or gives nothing for nothing.
fn unless_empty(before: &str, body: &str, after: &str) -> String {
	if body.is_empty() {
		return String::new();
	}
	[before, body, after].concat()
}

/// The first characters of a text.
fn start(text: &str, count: usize) -> &str {
	let end = text.char_indices().nth(count);
	&text[..end.map_or(text.len(), |(at, _)| at)]
}

/// Which exact state was reviewed.
fn state(exact: &Exact) -> String {
	let tree = start(&exact.tree, COMMIT_WIDTH);
	if exact.commit.is_empty() {
		return format!("{}, tree {tree}", exact.kind);
	}
	let commit = start(&exact.commit, COMMIT_WIDTH);
	format!("commit {commit}, tree {tree}")
}

/// That the worktree has something else by now; nothing where it does not.
fn moved_on(facts: &Facts) -> String {
	let exact = facts.exact.as_ref();
	let words = exact.map_or("", |exact| &exact.moved_on);
	unless_empty("\n<p><strong>", &esc(words), "</strong></p>")
}

/// The run's facts, as rows of a list of terms.
fn facts(facts: &Facts, cost: Option<&Cost>) -> String {
	let scope = if facts.is_path {
		format!("Existing code at {}", facts.paths.join(", "))
	} else {
		facts.scope.clone()
	};
	let commit = start(&facts.base_commit, COMMIT_WIDTH);
	let state = facts.exact.as_ref().map(state).unwrap_or_default();
	let program = facts.program.as_ref().map(Program::words);
	let program = program.unwrap_or_default();
	let left = facts.left.as_ref().map_or_else(String::new, |left| {
		format!(
			"{}, in the run's folder: {}",
			left.words(),
			left.names.join(", ")
		)
	});
	let holds = facts.holds.as_ref().map(Holds::words).unwrap_or_default();
	let rows = [
		("Review", &*facts.review),
		("Variant", &facts.variant),
		("Mode", &facts.mode),
		("Scope", &scope),
		("Base commit", commit),
		("Reviewed state", &state),
		("Program", &program),
		("Building", facts.building.words()),
		("Reviewer model", &facts.reviewed_with()),
		("Profile", &facts.profile_words()),
		(
			"Started by",
			if facts.is_by_session { "a session" } else { "" },
		),
		("Goal source", &facts.goal_source),
		("Cost", &cost.map(Cost::words).unwrap_or_default()),
		("Time", &cost.map(Cost::time).unwrap_or_default()),
		("Tokens", &cost.map(Cost::tokens).unwrap_or_default()),
		("Left by the reviewers", &left),
		("On disk at its end", &holds),
		("Run", &facts.run_id),
	];
	rows.iter()
		.filter(|(term, value)| {
			let may_lack = [
				"Base commit",
				"Reviewed state",
				"Program",
				"Building",
				"Left by the reviewers",
				"On disk at its end",
				"Profile",
				"Started by",
				"Cost",
				"Time",
				"Tokens",
			];
			!may_lack.contains(term) || !value.is_empty()
		})
		.map(|(term, value)| format!("<dt>{term}</dt><dd>{}</dd>", esc(value)))
		.collect()
}

/// How many findings there are of a severity.
fn count<'a>(
	findings: impl IntoIterator<Item = &'a &'a Finding>,
	severity: &str,
) -> usize {
	let is_so = |finding: &&&Finding| finding.severity == severity;
	findings.into_iter().filter(is_so).count()
}

/// A tile for each severity, also for one that nothing has.
fn counts(live: &[&Finding]) -> String {
	SEVERITIES
		.iter()
		.map(|one| {
			let count = count(live, one);
			format!(r#"<div class="count {one}"><b>{count}</b>{one}</div>"#)
		})
		.collect()
}

/// A table of how many findings each dimension has.
fn dimensions(live: &[&Finding]) -> String {
	if live.is_empty() {
		return r#"<p class="empty">No findings in any dimension.</p>"#.into();
	}
	let mut found: BTreeMap<&str, Vec<&Finding>> = BTreeMap::new();
	for finding in live {
		found.entry(&finding.dimension).or_default().push(finding);
	}
	let head: String = SEVERITIES
		.iter()
		.map(|one| format!("<th>{one}</th>"))
		.collect();
	let rows: String = found
		.iter()
		.map(|(name, found)| {
			let cells: String = SEVERITIES
				.iter()
				.map(|one| format!("<td>{}</td>", count(found, one)))
				.collect();
			let (name, total) = (esc(name), found.len());
			format!("<tr><td>{name}</td>{cells}<td>{total}</td></tr>")
		})
		.collect();
	format!(
		"<table><tr><th>Dimension</th>{head}<th>total</th></tr>{rows}</table>"
	)
}

/// One check. A long description is folded behind its beginning, so that it
/// does not push the findings off the screen.
fn check(check: &Check) -> String {
	let (name, covered) = (esc(&check.name), esc(&check.covered));
	let first = start(&check.covered, SUMMARY_WIDTH);
	if first == check.covered {
		return format!(
			r#"<li>{name} <span class="covered">&mdash; {covered}</span></li>"#
		);
	}
	let cut = esc(first.rsplit_once(' ').map_or(first, |(cut, _)| cut));
	format!(
		"<li><details><summary>{name} \
		 <span class=\"covered\">&mdash; {cut}&hellip;</span></summary>\
		 <p class=\"covered\">{covered}</p></details></li>"
	)
}

/// The checks. They show that a review with no findings did look.
fn checks(checks: &[Check]) -> String {
	if checks.is_empty() {
		return "<p class=\"empty\">No checks were recorded. A review that \
		        records none cannot show it looked.</p>"
			.to_owned();
	}
	let items: String = checks.iter().map(check).collect();
	format!(r#"<ul class="checks">{items}</ul>"#)
}

/// One finding, folded behind its summary.
fn finding(finding: &Finding, facts: &Facts) -> String {
	let place = if !finding.file.is_empty() && finding.line != 0 {
		format!("{}:{}", finding.file, finding.line)
	} else {
		finding.file.clone()
	};
	let severity = finding.severity_told();
	let is_unverified = facts.is_unverified(finding);
	let tags = [
		// The badge has the reviewer's own.
		if severity == finding.severity {
			""
		} else {
			&severity
		},
		&finding.dimension,
		&place,
		&finding.verdict,
		if is_unverified { "not verified" } else { "" },
		if facts.is_asked_for(finding) {
			"found or corrected after it was asked"
		} else {
			""
		},
		&finding.status,
	];
	let tags: Vec<&str> =
		tags.into_iter().filter(|tag| !tag.is_empty()).collect();
	let evidence =
		unless_empty("<dt>Evidence</dt><dd>", &esc(&finding.evidence), "</dd>");
	let also: String = finding
		.also_at
		.iter()
		.map(|place| format!("<li>{}</li>", esc(place)))
		.collect();
	let also = unless_empty(
		r#"<dt>Also at</dt><dd><ul class="also">"#,
		&also,
		"</ul></dd>",
	);
	let resolution = unless_empty(
		"<dt>Resolution</dt><dd>",
		&esc(&finding.resolution),
		"</dd>",
	);
	let command = unless_empty(
		"<dt>Settled by running</dt><dd><code>",
		&esc(&finding.settled_command),
		"</code></dd>",
	);
	let showed = unless_empty(
		"<dt>Which showed</dt><dd>",
		&esc(&finding.settled_showed),
		"</dd>",
	);
	let was: String = finding
		.was
		.iter()
		.map(|one| {
			let place = match (&*one.file, one.line) {
				("", _) => String::new(),
				(file, 0) => format!(", {file}"),
				(file, line) => format!(", {file}:{line}"),
			};
			let older = if one.is_older { ", older" } else { "" };
			let head =
				format!("{}{older}{place}: {}", one.severity, one.summary);
			let scenario = esc(&one.failure_scenario);
			format!("<li>{}<br>{scenario}</li>", esc(&head))
		})
		.collect();
	let was = unless_empty(
		"<dt>Corrected by its reviewer</dt><dd><details><summary>What it \
		 said before</summary><ul class=\"also\">",
		&was,
		"</ul></details></dd>",
	);
	format!(
		"<details class=\"finding sev-{severity}\"><summary>\
		 <span class=\"badge\">{severity}</span>\
		 <span class=\"id\">{id}</span>{summary}\
		 <span class=\"tags\">{tags}</span></summary>\
		 <div class=\"body\"><dl><dt>Failure scenario</dt>\
		 <dd>{scenario}</dd>{evidence}{also}{resolution}{command}{showed}{was}</dl></div></details>",
		severity = finding.severity,
		id = esc(&finding.id),
		summary = esc(&finding.summary),
		tags = esc(&tags.join(" · ")),
		scenario = esc(&finding.failure_scenario),
	)
}

/// A piece of an ID, by which IDs are put in order: `F2` before `F10`.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Piece<'a> {
	/// What is no number.
	Text(&'a str),
	/// A number, of any length: how many digits it has, then these.
	Number(usize, &'a str),
}

/// The pieces of an ID, text and number in turn, beginning with text.
pub(crate) fn order(id: &str) -> impl Ord + '_ {
	let mut pieces = Vec::new();
	let mut rest = id;
	loop {
		let is_digit = |c: char| c.is_ascii_digit();
		let (text, after) =
			rest.split_at(rest.find(is_digit).unwrap_or(rest.len()));
		pieces.push(Piece::Text(text));
		if after.is_empty() {
			return pieces;
		}
		let end = after.find(|c| !is_digit(c)).unwrap_or(after.len());
		let digits = after[..end].trim_start_matches('0');
		pieces.push(Piece::Number(digits.len(), digits));
		rest = &after[end..];
	}
}

/// Where a severity stands among them.
pub(crate) fn rank(severity: &str) -> usize {
	let at = SEVERITIES.iter().position(|one| *one == severity);
	at.unwrap_or(SEVERITIES.len())
}

/// The findings, the most severe first.
fn findings(live: &[&Finding], facts: &Facts) -> String {
	if live.is_empty() {
		return r#"<p class="empty">No findings.</p>"#.to_owned();
	}
	let mut live = live.to_vec();
	live.sort_by(|a, b| {
		(rank(&a.severity), order(&a.id))
			.cmp(&(rank(&b.severity), order(&b.id)))
	});
	live.into_iter().map(|one| finding(one, facts)).collect()
}

/// The findings that are older than the change, which it does not wait for.
fn older(older: &[&Finding], facts: &Facts) -> String {
	if older.is_empty() {
		return String::new();
	}
	format!(
		"<h2>Older than the change</h2><p>These were there before, and count \
		 neither for the numbers above nor for the conclusion. They are \
		 settled like the others before the review is closed.</p>{}",
		findings(older, facts)
	)
}

/// What the reviewers were asked about once they had concluded, and what came
/// of it.
fn looked_at(run: &Run) -> String {
	let Some(look) = &run.facts.look_at else {
		return String::new();
	};
	let places: String = look
		.places
		.iter()
		.map(|place| format!("<li>{}</li>", esc(place)))
		.collect();
	let given = run.conclusions.as_deref().unwrap_or_default();
	let outcomes: String = look
		.outcomes(&run.facts, given)
		.into_iter()
		.map(|(id, before, after)| {
			let who = if id.is_empty() { "The reviewer" } else { id };
			let words = match (before, after) {
				(None, _) => "was not asked, since it never concluded".into(),
				(Some(before), None) => {
					format!("concluded {before}, and did not conclude again")
				}
				(Some(before), Some(after)) => {
					format!(
						"concluded {before}, and after it was asked {after}"
					)
				}
			};
			format!("<p>{}</p>", esc(&format!("{who} {words}.")))
		})
		.collect();
	format!(
		"\n<h2>Asked about after the first conclusion</h2><ul>{places}</ul>\
		 {outcomes}"
	)
}

/// The findings that were refuted, folded, so that a reader can see why.
fn discarded(discarded: &[&Finding], facts: &Facts) -> String {
	let body: String =
		discarded.iter().map(|one| finding(one, facts)).collect();
	let count = discarded.len();
	unless_empty(
		&format!(
			"<h2>Discarded</h2><details>\
			 <summary>{count} refuted or invalid</summary>"
		),
		&body,
		"</details>",
	)
}

/// What the reviewers concluded; nothing for a run from before that was asked.
fn conclusion(run: &Run) -> String {
	let said = run.conclusions.as_deref();
	let Some(outcome) = Outcome::of(&run.facts, &run.findings, said) else {
		return String::new();
	};
	let given: String = outcome
		.given
		.iter()
		.map(|one| {
			let why = esc(&one.why);
			if outcome.given.len() + outcome.missing.len() == 1 {
				return format!("<p>{why}</p>");
			}
			let dimensions = &mut run.facts.dimension_reviewers.iter();
			let dimension = dimensions
				.find(|reviewer| reviewer.id == one.reviewer)
				.map(|reviewer| format!(", {}", reviewer.dimension))
				.unwrap_or_default();
			let who = esc(&format!("{}{dimension}", one.reviewer));
			format!("<p>{who}: {} &mdash; {why}</p>", esc(&said_by(one)))
		})
		.collect();
	format!(
		"\n<h2>Conclusion</h2><p><strong>{}</strong></p>{given}",
		esc(&outcome.title())
	)
}

/// What nobody looked at, and who did not finish; nothing for a run from
/// before that was asked.
fn not_checked(run: &Run) -> String {
	let Some(gaps) = &run.gaps else {
		return String::new();
	};
	let items: String = unchecked(&run.facts, gaps, &run.followed)
		.iter()
		.map(|one| {
			let id =
				unless_empty("<span class=\"id\">", &esc(&one.id), "</span> ");
			let followed =
				one.followed.as_ref().map_or_else(String::new, |followed| {
					let ran = unless_empty(
						" <code>",
						&esc(&followed.command),
						&format!("</code> showed: {}", esc(&followed.showed)),
					);
					let done = esc(&followed.resolution);
					format!("<br>Followed up: {done}{ran}")
				});
			let (what, why) = (esc(&one.what), esc(&one.why));
			format!("<li>{id}{what} &mdash; {why}{followed}</li>")
		})
		.collect();
	let body = if !items.is_empty() {
		format!("<ul>{items}</ul>")
	} else if run.facts.state == "running" {
		return String::new();
	} else {
		"<p class=\"empty\">The reviewer named nothing it left \
		 unchecked.</p>"
			.to_owned()
	};
	format!("\n<h2>Not checked</h2>{body}")
}

/// What became of what an earlier review found; nothing for a first look.
fn earlier(run: &Run) -> String {
	let all = run.earlier.as_deref().unwrap_or_default();
	let gap = unless_empty("<p>", &esc(&run.facts.since_gap), "</p>");
	if all.is_empty() && gap.is_empty() {
		return String::new();
	}
	let items: String = all
		.iter()
		.map(|one| {
			format!(
				"<li><strong>{} ({}): {}</strong> &mdash; {}{}</li>",
				esc(&one.id),
				esc(&one.severity),
				one.words(),
				esc(&one.summary),
				unless_empty(
					" <span class=\"covered\">",
					&esc(&one.why),
					"</span>"
				)
			)
		})
		.collect();
	let mut whose = format!("review {}", run.facts.since);
	if !run.facts.since_other.is_empty() {
		let other = &run.facts.since_other;
		whose = format!("reviews {} and {other} (B-)", run.facts.since);
	}
	let list = if all.is_empty() {
		"<p>Nothing.</p>".to_owned()
	} else {
		let words = esc(&second::words(all));
		format!("<p>{words}</p><ul>{items}</ul>")
	};
	format!("\n<h2>What {} found</h2>{list}{gap}", esc(&whose))
}

/// What this review and the other of its pair found, side by side; nothing for a
/// single one.
fn compared(run: &Run) -> String {
	let Some(other) = &run.other else {
		return match &run.facts.pair {
			Some(pair) => format!(
				"\n<h2>Compared with another review</h2><p>The other, {}, is \
				 not there any more, or cannot be read.</p>",
				esc(&pair.other)
			),
			None => String::new(),
		};
	};
	let found =
		Compared::of(&run.facts, &run.findings, &other.facts, &other.findings);
	let Some(found) = found.filter(|_| other.facts.state == "complete") else {
		return String::new();
	};
	let one = |one: &Finding| {
		let (id, severity) = (esc(&one.id), esc(&one.severity_told()));
		let summary = esc(&one.summary);
		let older = if one.is_older {
			", older than the change"
		} else {
			""
		};
		format!("{id} ({severity}{older}, {}): {summary}", esc(&one.status))
	};
	let list = |title: &str, all: Vec<String>| {
		let items: String =
			all.iter().map(|one| format!("<li>{one}</li>")).collect();
		unless_empty(&format!("<h3>{title}</h3><ul>"), &items, "</ul>")
	};
	let both = found.both.iter().map(|(this, that)| {
		format!("{} &mdash; and there {}", one(this), one(that))
	});
	let only = |all: &[&Finding]| all.iter().map(|it| one(it)).collect();
	let cost = |cost: Option<&Cost>| {
		cost.map_or_else(|| "cost not recorded".to_owned(), Cost::words)
	};
	let [this, that] = found.with.each_ref().map(|with| esc(with));
	let goals = found.goals.as_ref().map_or_else(String::new, |goals| {
		let one = |with: &str, goal: &str| {
			format!("<li>{with} {}</li>", esc(&asked(goal)))
		};
		format!(
			"<ul>{}{}</ul>",
			one(&this, &goals[0]),
			one(&that, &goals[1])
		)
	});
	// Which only one has is not known before somebody compared them.
	let by = if found.is_compared { "Only by" } else { "By" };
	format!(
		"\n<h2>Compared with another review</h2><p><strong>{}</strong></p>\
		 <p>{this}: {}. {that}: {}. {}</p>{goals}{}{}{}",
		esc(&found.words()),
		esc(&cost(run.cost.as_ref())),
		esc(&cost(other.cost.as_ref())),
		esc(&found.seen()),
		list("Found by both", both.collect()),
		list(&format!("{by} {this}"), only(&found.only_this)),
		list(&format!("{by} {that}"), only(&found.only_other)),
	)
}

/// What the writer states of their own checks; nothing where they did not.
fn writer(run: &Run) -> String {
	let items: String = run
		.writer
		.iter()
		.map(|one| {
			let says = if one.passed { "passed" } else { "failed" };
			let command = esc(&one.command);
			let title = format!("<code>{command}</code> {says}");
			if one.output.trim().is_empty() {
				return format!("<li>{title}</li>");
			}
			format!(
				"<li><details><summary>{title}</summary><pre>{}</pre>\
				 </details></li>",
				esc(&one.output)
			)
		})
		.collect();
	unless_empty(
		"\n<h2>The writer&#x27;s own checks</h2><p>As the writer states. The \
		 reviewer was told the commands, and what the failed ones showed.</p>\
		 <ul>",
		&items,
		"</ul>",
	)
}

/// Paths as a list.
fn paths<'a>(paths: impl IntoIterator<Item = &'a String>) -> String {
	let items: String = paths
		.into_iter()
		.map(|path| format!("<li>{}</li>", esc(path)))
		.collect();
	format!("<ul>{items}</ul>")
}

/// How far one reviewer got, naming every file it did not read.
fn reading(reading: &Reading) -> String {
	let name = esc(&reading.reviewer.id);
	let title = if reading.reviewer.is_failed {
		format!("{name} did not finish: its files are unreviewed")
	} else {
		let read = reading.read.len();
		let total = read + reading.unread.len();
		format!("{name}: {read} of {total} files read")
	};
	if reading.unread.is_empty() {
		return format!("<p>{title}</p>");
	}
	let unread = paths(&reading.unread);
	format!(
		"<details open><summary>{title}; not read:</summary>{unread}</details>"
	)
}

/// What git ignores and was skipped for it. The heading of a long list, which
/// is closed, names the first few.
fn git_ignored(items: &[LeftOut]) -> String {
	let count = items.len();
	let mut title = match count {
		0 => return String::new(),
		1 => "1 skipped because git ignores it".to_owned(),
		_ => format!("{count} skipped because git ignores them"),
	};
	if count > OPEN_LIST {
		let first: Vec<String> =
			items[..NAMED].iter().map(|one| esc(&one.path)).collect();
		let (first, more) = (first.join(", "), count - NAMED);
		title += &format!(": {first} and {more} more");
	}
	let entries: String = items
		.iter()
		.map(|item| {
			let path = esc(&item.path);
			if item.reason == GIT_IGNORED {
				format!("<li>{path}</li>")
			} else {
				format!("<li>{path} &mdash; {}</li>", esc(&item.reason))
			}
		})
		.collect();
	folded(count, &title, &entries)
}

/// A list behind its title, open unless it is long.
fn folded(count: usize, title: &str, entries: &str) -> String {
	let open = if count <= OPEN_LIST { " open" } else { "" };
	format!(
		"<details{open}><summary>{title}</summary><ul>{entries}</ul></details>"
	)
}

/// What a review of existing code read, and what it did not.
fn coverage(scope: &Scope, excluded: &[Exclusion]) -> String {
	let readings: String = scope.readings.iter().map(reading).collect();
	let unassigned = scope.unassigned();
	let unassigned = if unassigned.is_empty() {
		String::new()
	} else {
		format!("<h3>Given to no reviewer</h3>{}", paths(unassigned))
	};
	let excluded: String = excluded
		.iter()
		.map(|one| {
			let (path, reason) = (esc(&one.path), esc(&one.reason));
			format!("<li>{path} &mdash; {}: {reason}</li>", one.by)
		})
		.collect();
	let excluded = unless_empty("<h3>Excluded</h3><ul>", &excluded, "</ul>");
	let count = scope.left_out.len();
	let left_out: String = scope
		.left_out
		.iter()
		.map(|one| {
			let (path, reason) = (esc(&one.path), esc(&one.reason));
			format!("<li>{path} &mdash; {reason}</li>")
		})
		.collect();
	let left_out = if count == 0 {
		String::new()
	} else {
		folded(count, &format!("{count} could not be reviewed"), &left_out)
	};
	format!(
		"<h2>Coverage</h2><p>{} of {} files read in full. \
		 Coverage is each reviewer's own account of what it read in full.</p>\
		 {readings}{unassigned}{excluded}{left_out}{}",
		scope.read_count(),
		scope.files.len(),
		git_ignored(&scope.git_ignored),
	)
}

/// Makes the report of a run.
#[must_use]
pub fn page(run: &Run) -> String {
	let (dropped, live): (Vec<&Finding>, Vec<&Finding>) =
		run.findings.iter().partition(|one| one.status == "invalid");
	let (old, live): (Vec<&Finding>, Vec<&Finding>) =
		live.into_iter().partition(|one| one.is_older);
	let part = |name: &str| match name {
		"TITLE" => esc(&format!("Adversarial review {}", run.facts.run_id)),
		"STATE" => esc(&format!("State: {}", run.facts.state)),
		"META" => facts(&run.facts, run.cost.as_ref()),
		"GOAL" => unless_empty(
			"<h2>Goal</h2><blockquote>",
			&esc(&run.facts.goal),
			"</blockquote>",
		),
		"COUNTS" => counts(&live),
		"DIMENSIONS" => dimensions(&live),
		"CHECKS" => checks(&run.checks),
		"FINDINGS" => findings(&live, &run.facts) + &older(&old, &run.facts),
		"DISCARDED" => discarded(&dropped, &run.facts),
		"CONCLUSION" => {
			moved_on(&run.facts)
				+ &conclusion(run)
				+ &looked_at(run)
				+ &earlier(run)
				+ &compared(run)
		}
		"NOT_CHECKED" => not_checked(run) + &writer(run),
		"COVERAGE" => run
			.scope
			.as_ref()
			.map(|scope| coverage(scope, &run.facts.excluded))
			.unwrap_or_default(),
		other => format!("{{{{{other}}}}}"),
	};
	// Only the template is looked through, never what is put in it.
	let mut page = String::new();
	let mut pieces = TEMPLATE.split("{{");
	page.push_str(pieces.next().unwrap_or_default());
	for piece in pieces {
		match piece.split_once("}}") {
			Some((name, after)) => {
				page.push_str(&part(name));
				page.push_str(after);
			}
			None => {
				page.push_str("{{");
				page.push_str(piece);
			}
		}
	}
	json::shown(&page)
}
