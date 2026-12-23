#!/usr/bin/env python3
"""Render an adversarial-review run directory to a static report.html.

Usage:
	render_report.py RUN_DIR
	render_report.py --self-test

Reads `run.json`, `findings.jsonl` and `checks.jsonl` from RUN_DIR and the
page template beside the skill, and writes `RUN_DIR/report.html`. For a review
of existing code it also reads `scope.txt`, `left_out.jsonl`,
`git_ignored.jsonl`, the file lists in `parts/` and what the reviewers recorded
in `coverage.jsonl`, and prints how many files were read after the report's
path. The report is a pure function of those files, so the resolve skill can
regenerate it after it changes a finding's status.

A reviewer that dies mid-write leaves a half-written last line in a
`.jsonl` file, without the newline that ends a whole one. That line is dropped
and the rest is rendered; any other bad line is an error, since dropping it
could hide a finding.

Needs Python 3.12 or newer and the standard library only.
"""

import contextlib
import html
import io
import json
import re
import sys
import tempfile
from collections import Counter
from collections.abc import Callable, Iterable, Mapping
from dataclasses import dataclass
from pathlib import Path
from typing import Final, cast

SEVERITIES: Final = ("high", "medium", "low")
"""Finding severities, most severe first, which is the display order."""

STATUSES: Final = ("open", "fixed", "deferred", "invalid")
"""Statuses a finding may carry."""

VERDICTS: Final = ("confirmed", "plausible")
"""Verdicts a finding may carry."""

STATES: Final = ("running", "complete", "failed")
"""States a run may be in."""

COMMIT_WIDTH: Final = 12
"""How many characters of a commit hash the report shows."""

OPEN_LIST: Final = 20
"""Longest list of paths left out that is shown without being opened: a
folder of images would otherwise push everything after it off the page."""

GIT_IGNORED: Final = "ignored by git"
"""The reason `target.py` gives for a path skipped as a whole."""

NAMED: Final = 3
"""How many paths the heading of a closed list names."""

SUMMARY_WIDTH: Final = 110
"""Longest check description shown before the check collapses."""

TEMPLATE: Final = (
	Path(__file__).resolve().parent.parent / "report-template.html"
)
"""The page the report is poured into."""


TARGETS: Final = ("change", "path")
"""What a run reviews: a diff, or existing code at chosen paths."""

DECIDERS: Final = ("person", "agent", "config")
"""Who can have kept a path out of a review."""

PART_FILE: Final = re.compile(r"parts/P[1-9][0-9]*\.txt")
"""A reviewer's file list. `run.json` names it, and the report reads it, so
nothing outside the run's own `parts` folder is accepted."""


@dataclass(frozen=True, slots=True)
class Exclusion:
	"""A path kept out of a review of existing code.

	Attributes:
		path: The path, or the configured pattern.
		by: One of `DECIDERS`.
		reason: Why.
	"""

	path: str
	by: str
	reason: str


@dataclass(frozen=True, slots=True)
class Reviewer:
	"""One reviewer of existing code and what it was given.

	Attributes:
		id: Such as `P1`, or `P1-D2` for one dimension of a deep review.
		files: Its file list, relative to the run directory.
		is_failed: Whether it did not finish.
	"""

	id: str
	files: str
	is_failed: bool


@dataclass(frozen=True, slots=True)
class Coverage:
	"""Files a reviewer says it read, from a `coverage.jsonl` line.

	Attributes:
		reviewer: The reviewer's id.
		read: The files it read in full.
	"""

	reviewer: str
	read: tuple[str, ...]


@dataclass(frozen=True, slots=True)
class Reading:
	"""How much of its list one reviewer read.

	Attributes:
		reviewer: The reviewer.
		read: Files on its list that it recorded; none if it failed, since
			nothing says what it would have reported on them.
		unread: The rest of its list.
	"""

	reviewer: Reviewer
	read: tuple[str, ...]
	unread: tuple[str, ...]


@dataclass(frozen=True, slots=True)
class LeftOut:
	"""A path that was not reviewed.

	From a line of `left_out.jsonl` or `git_ignored.jsonl`.

	Attributes:
		path: The file, or a whole folder.
		reason: Why.
	"""

	path: str
	reason: str


@dataclass(frozen=True, slots=True)
class Scope:
	"""What a review of existing code set out to read, and what it read.

	Attributes:
		files: Every file of the target. The total comes from here and not
			from the reviewers' lists, so that a reviewer missing from
			`run.json` shows as a gap instead of a smaller target.
		left_out: What could not be reviewed.
		git_ignored: What was skipped because git ignores it; empty too for
			a run recorded before these were.
		readings: How far each reviewer got.
	"""

	files: tuple[str, ...]
	left_out: tuple[LeftOut, ...]
	git_ignored: tuple[LeftOut, ...]
	readings: tuple[Reading, ...]

	def read_count(self) -> int:
		"""How many of the files at least one reviewer read."""
		read = {path for reading in self.readings for path in reading.read}
		return len(read.intersection(self.files))

	def unassigned(self) -> tuple[str, ...]:
		"""The files that are on no reviewer's list."""
		given = {
			path
			for reading in self.readings
			for path in reading.read + reading.unread
		}
		return tuple(path for path in self.files if path not in given)


@dataclass(frozen=True, slots=True)
class Run:
	"""The facts about one review run, from `run.json`.

	Attributes:
		run_id: The run directory's name.
		variant: `generic` or `wovenspec`.
		review: `goal-checked` when a goal was given, else `blind`.
		mode: `base` or `deep`.
		scope: Human-readable description of what was reviewed.
		base_commit: The commit the scope is measured from.
		reviewer_model: The model that did the review.
		goal_source: `none`, `argument` or `tracker`.
		goal: The goal as the user gave it, verbatim; empty for a blind
			review.
		state: `running`, `complete` or `failed`.
		target: One of `TARGETS`.
		paths: What was picked for review; empty for a change.
		excluded: What was kept out, for a review of existing code.
		reviewers: Who read which files, for a review of existing code.
	"""

	run_id: str
	variant: str
	review: str
	mode: str
	scope: str
	base_commit: str
	reviewer_model: str
	goal_source: str
	goal: str
	state: str
	target: str = "change"
	paths: tuple[str, ...] = ()
	excluded: tuple[Exclusion, ...] = ()
	reviewers: tuple[Reviewer, ...] = ()


@dataclass(frozen=True, slots=True)
class Finding:
	"""One defect the reviewer reported, from a `findings.jsonl` line.

	Attributes:
		id: Run-unique identifier.
		severity: One of `SEVERITIES`.
		dimension: The check that produced it.
		file: Repository-relative path, or empty when it has no anchor.
		line: 1-based line, or 0 when it has no anchor.
		summary: One sentence naming the defect.
		failure_scenario: The input or state, and the wrong result.
		verdict: One of `VERDICTS`.
		status: One of `STATUSES`.
		resolution: Free text, filled once the status leaves `open`.
		evidence: What the reviewer ran or read to confirm it, and what it
			saw; empty when the trace through the code is the evidence.
		also_at: Other places with the same defect, one `file:line - note`
			string each.
	"""

	id: str
	severity: str
	dimension: str
	file: str
	line: int
	summary: str
	failure_scenario: str
	verdict: str
	status: str
	resolution: str
	evidence: str = ""
	also_at: tuple[str, ...] = ()


@dataclass(frozen=True, slots=True)
class Check:
	"""One check the reviewer ran, from a `checks.jsonl` line.

	Attributes:
		name: What was checked.
		covered: What it covered, so an empty result can be told from a
			check that never looked.
	"""

	name: str
	covered: str


def _text(raw: dict[str, object], key: str, default: str | None = None) -> str:
	"""Read a string field.

	Args:
		raw: The decoded JSON object.
		key: The field name.
		default: Value when the field is absent; `None` makes it required.

	Returns:
		The field's value.

	Raises:
		ValueError: If the field is absent without a default, or is not a
			string.
	"""
	value = raw.get(key, default)
	if not isinstance(value, str):
		raise ValueError(f"field {key!r} must be a string")
	return value


def _text_list(raw: dict[str, object], key: str) -> tuple[str, ...]:
	"""Read an optional list of strings.

	Args:
		raw: The decoded JSON object.
		key: The field name.

	Returns:
		The strings, or an empty tuple when the field is absent.

	Raises:
		ValueError: If the field is present but is not a list of strings.
	"""
	value = raw.get(key, [])
	if not isinstance(value, list):
		raise ValueError(f"field {key!r} must be a list of strings")
	items: list[str] = []
	for item in cast("list[object]", value):
		if not isinstance(item, str):
			raise ValueError(f"field {key!r} must be a list of strings")
		items.append(item)
	return tuple(items)


def _choice(
	raw: dict[str, object],
	key: str,
	allowed: tuple[str, ...],
	default: str | None = None,
) -> str:
	"""Read a string field restricted to a fixed vocabulary.

	Args:
		raw: The decoded JSON object.
		key: The field name.
		allowed: The accepted values.
		default: Value when the field is absent; `None` makes it required.

	Returns:
		The field's value.

	Raises:
		ValueError: If the field is not a string or not in `allowed`.
	"""
	value = _text(raw, key, default)
	if value not in allowed:
		raise ValueError(
			f"field {key!r} must be one of {allowed}, got {value!r}"
		)
	return value


def decode_object(text: str) -> dict[str, object]:
	"""Decode one JSON object.

	Args:
		text: JSON text.

	Returns:
		The decoded object.

	Raises:
		json.JSONDecodeError: If `text` is not valid JSON.
		ValueError: If it decodes to something other than an object.
	"""
	raw: object = json.loads(text)
	if not isinstance(raw, dict):
		raise ValueError("expected a JSON object")
	return cast("dict[str, object]", raw)


def _objects(raw: dict[str, object], key: str) -> tuple[dict[str, object], ...]:
	"""Read an optional list of objects.

	Raises:
		ValueError: If the field is not a list of objects.
	"""
	value = raw.get(key, [])
	items = cast("list[object]", value) if isinstance(value, list) else [None]
	if not all(isinstance(item, dict) for item in items):
		raise ValueError(f"field {key!r} must be a list of objects")
	return tuple(cast("list[dict[str, object]]", items))


def _exclusion(raw: dict[str, object]) -> Exclusion:
	"""Build an `Exclusion` from its object in `run.json`."""
	return Exclusion(
		path=_text(raw, "path"),
		by=_choice(raw, "by", DECIDERS),
		reason=_text(raw, "reason"),
	)


def _reviewer(raw: dict[str, object]) -> Reviewer:
	"""Build a `Reviewer` from its object in `run.json`.

	Raises:
		ValueError: If its file list is not one of the run's own, or
			`failed` is not a boolean.
	"""
	files = _text(raw, "files")
	if not PART_FILE.fullmatch(files):
		raise ValueError(f"field 'files' must be parts/P<n>.txt, not {files!r}")
	is_failed = raw.get("failed", False)
	if not isinstance(is_failed, bool):
		raise ValueError("field 'failed' must be true or false")
	return Reviewer(id=_text(raw, "id"), files=files, is_failed=is_failed)


def _coverage(raw: dict[str, object]) -> Coverage:
	"""Build a `Coverage` from a decoded line."""
	return Coverage(
		reviewer=_text(raw, "reviewer"), read=_text_list(raw, "read")
	)


def _parse_lines[T](
	text: str, what: str, build: Callable[[dict[str, object]], T]
) -> tuple[T, ...]:
	"""Build one record per non-blank line of a `.jsonl` file.

	Args:
		text: The file's contents.
		what: The file's name, for error messages.
		build: Turns a decoded object into a record.

	Returns:
		The records in file order. A last line that is not valid JSON and
		has no newline after it is dropped as half-written.

	Raises:
		ValueError: If any other line is invalid JSON, or `build` rejects
			a line, naming the line.
	"""
	# Not `splitlines`: it also splits at characters that JSON allows in text.
	lines = [line for line in text.split("\n") if line.strip()]
	is_cut = not text.endswith("\n")
	records: list[T] = []
	for number, line in enumerate(lines, start=1):
		try:
			raw = decode_object(line)
		except json.JSONDecodeError as error:
			if is_cut and number == len(lines):
				break
			raise ValueError(f"{what} line {number}: not valid JSON") from error
		except ValueError as error:
			raise ValueError(f"{what} line {number}: {error}") from error
		try:
			records.append(build(raw))
		except ValueError as error:
			raise ValueError(f"{what} line {number}: {error}") from error
	return tuple(records)


def read_jsonl(path: Path) -> str:
	"""Read a `.jsonl` file that a reviewer may have been cut off writing.

	Args:
		path: The file.

	Returns:
		Its text, without a last line that ends in the middle of a character.

	Raises:
		OSError: If the file cannot be read.
		ValueError: If it is not UTF-8 anywhere else.
	"""
	data = path.read_bytes()
	try:
		return data.decode("utf-8")
	except UnicodeDecodeError as error:
		whole = data.rfind(b"\n") + 1
		if error.start < whole:
			raise ValueError(f"{path.name}: not valid UTF-8") from error
		return data[:whole].decode("utf-8")


def _finding(raw: dict[str, object]) -> Finding:
	"""Build a `Finding` from a decoded line.

	Args:
		raw: The decoded JSON object.

	Returns:
		The finding.

	Raises:
		ValueError: If a field is missing, mistyped or outside its
			vocabulary.
	"""
	line = raw.get("line", 0)
	if not isinstance(line, int) or isinstance(line, bool):
		raise ValueError("field 'line' must be an integer")
	return Finding(
		id=_text(raw, "id"),
		severity=_choice(raw, "severity", SEVERITIES),
		dimension=_text(raw, "dimension"),
		file=_text(raw, "file", ""),
		line=line,
		summary=_text(raw, "summary"),
		failure_scenario=_text(raw, "failure_scenario"),
		verdict=_choice(raw, "verdict", VERDICTS),
		status=_choice(raw, "status", STATUSES, "open"),
		resolution=_text(raw, "resolution", ""),
		evidence=_text(raw, "evidence", ""),
		also_at=_text_list(raw, "also_at"),
	)


def _check(raw: dict[str, object]) -> Check:
	"""Build a `Check` from a decoded line.

	Args:
		raw: The decoded JSON object.

	Returns:
		The check.

	Raises:
		ValueError: If a field is missing or not a string.
	"""
	return Check(name=_text(raw, "name"), covered=_text(raw, "covered"))


def parse_run(text: str) -> Run:
	"""Parse the contents of `run.json`.

	Args:
		text: The file's contents.

	Returns:
		The run.

	Raises:
		ValueError: If it is not a JSON object, or a field is missing,
			mistyped or outside its vocabulary.
	"""
	try:
		raw = decode_object(text)
	except json.JSONDecodeError as error:
		raise ValueError("run.json: not valid JSON") from error
	target = _choice(raw, "target", TARGETS, "change")
	paths = _text_list(raw, "paths")
	if target == "path" and not paths:
		raise ValueError("field 'paths' must name what was reviewed")
	reviewers = tuple(map(_reviewer, _objects(raw, "reviewers")))
	if target == "path" and not reviewers:
		raise ValueError("field 'reviewers' must name who reviewed it")
	return Run(
		run_id=_text(raw, "run_id"),
		variant=_choice(raw, "variant", ("generic", "wovenspec")),
		review=_choice(raw, "review", ("goal-checked", "blind")),
		mode=_choice(raw, "mode", ("base", "deep")),
		scope=_text(raw, "scope"),
		base_commit=_text(raw, "base_commit"),
		reviewer_model=_text(raw, "reviewer_model"),
		goal_source=_choice(
			raw, "goal_source", ("none", "argument", "tracker")
		),
		goal=_text(raw, "goal", ""),
		state=_choice(raw, "state", STATES),
		target=target,
		paths=paths,
		excluded=tuple(map(_exclusion, _objects(raw, "excluded"))),
		reviewers=reviewers,
	)


def parse_findings(text: str) -> tuple[Finding, ...]:
	"""Parse the contents of `findings.jsonl`.

	Args:
		text: The file's contents.

	Returns:
		The findings in file order.

	Raises:
		ValueError: If a line other than a half-written last one is bad.
	"""
	return _parse_lines(text, "findings.jsonl", _finding)


def parse_checks(text: str) -> tuple[Check, ...]:
	"""Parse the contents of `checks.jsonl`.

	Args:
		text: The file's contents.

	Returns:
		The checks in file order.

	Raises:
		ValueError: If a line other than a half-written last one is bad.
	"""
	return _parse_lines(text, "checks.jsonl", _check)


def parse_coverage(text: str) -> tuple[Coverage, ...]:
	"""Parse the contents of `coverage.jsonl`.

	Args:
		text: The file's contents.

	Returns:
		The records in file order.

	Raises:
		ValueError: If a line other than a half-written last one is bad.
	"""
	return _parse_lines(text, "coverage.jsonl", _coverage)


def match_coverage(
	reviewers: tuple[Reviewer, ...],
	assigned: Mapping[str, tuple[str, ...]],
	records: tuple[Coverage, ...],
) -> tuple[Reading, ...]:
	"""Compare what each reviewer recorded with what it was given.

	Args:
		reviewers: The run's reviewers.
		assigned: The files on each list, by the list's name.
		records: What was recorded, by any reviewer.

	Returns:
		One entry per reviewer. A path that is not on the reviewer's own
		list counts for nothing.
	"""
	readings: list[Reading] = []
	for reviewer in reviewers:
		claimed = {
			path
			for record in records
			if record.reviewer == reviewer.id and not reviewer.is_failed
			for path in record.read
		}
		files = assigned[reviewer.files]
		readings.append(
			Reading(
				reviewer=reviewer,
				read=tuple(f for f in files if f in claimed),
				unread=tuple(f for f in files if f not in claimed),
			)
		)
	return tuple(readings)


def _esc(value: str) -> str:
	"""Escape text for HTML element and attribute content."""
	return html.escape(value, quote=True)


def _meta_html(run: Run) -> str:
	"""Render the run's facts as definition-list rows."""
	is_path = run.target == "path"
	scope = f"Existing code at {', '.join(run.paths)}" if is_path else run.scope
	rows = (
		("Review", run.review),
		("Variant", run.variant),
		("Mode", run.mode),
		("Scope", scope),
		("Base commit", run.base_commit[:COMMIT_WIDTH]),
		("Reviewer model", run.reviewer_model),
		("Goal source", run.goal_source),
		("Run", run.run_id),
	)
	return "".join(
		f"<dt>{_esc(k)}</dt><dd>{_esc(v)}</dd>"
		for k, v in rows
		if v or k != "Base commit"
	)


def _counts_html(live: tuple[Finding, ...]) -> str:
	"""Render one tile per severity, zero counts included."""
	tally = Counter(finding.severity for finding in live)
	return "".join(
		f'<div class="count {sev}"><b>{tally[sev]}</b>{sev}</div>'
		for sev in SEVERITIES
	)


def _dimensions_html(live: tuple[Finding, ...]) -> str:
	"""Render the severity counts of each dimension as a table."""
	if not live:
		return '<p class="empty">No findings in any dimension.</p>'
	by_dimension: dict[str, Counter[str]] = {}
	for finding in live:
		by_dimension.setdefault(finding.dimension, Counter())[
			finding.severity
		] += 1
	head = "".join(f"<th>{sev}</th>" for sev in SEVERITIES)
	rows = "".join(
		f"<tr><td>{_esc(name)}</td>"
		+ "".join(f"<td>{tally[sev]}</td>" for sev in SEVERITIES)
		+ f"<td>{tally.total()}</td></tr>"
		for name, tally in sorted(by_dimension.items())
	)
	return (
		f"<table><tr><th>Dimension</th>{head}<th>total</th></tr>{rows}</table>"
	)


def _check_html(check: Check) -> str:
	"""Render one check; a long description collapses behind its start."""
	if len(check.covered) <= SUMMARY_WIDTH:
		return (
			f"<li>{_esc(check.name)} "
			f'<span class="covered">&mdash; {_esc(check.covered)}</span></li>'
		)
	cut = check.covered[:SUMMARY_WIDTH].rsplit(" ", 1)[0]
	return (
		f"<li><details><summary>{_esc(check.name)} "
		f'<span class="covered">&mdash; {_esc(cut)}&hellip;</span></summary>'
		f'<p class="covered">{_esc(check.covered)}</p></details></li>'
	)


def _goal_html(run: Run) -> str:
	"""Render the goal the review was checked against, or nothing."""
	if not run.goal:
		return ""
	return f"<h2>Goal</h2><blockquote>{_esc(run.goal)}</blockquote>"


def _checks_html(checks: tuple[Check, ...]) -> str:
	"""Render the checks list, which must show work even with no findings."""
	if not checks:
		return (
			'<p class="empty">No checks were recorded. A review that '
			"records none cannot show it looked.</p>"
		)
	items = "".join(_check_html(c) for c in checks)
	return f'<ul class="checks">{items}</ul>'


def _finding_html(finding: Finding) -> str:
	"""Render one finding as an expandable block."""
	anchor = (
		f"{finding.file}:{finding.line}"
		if finding.file and finding.line
		else finding.file
	)
	tags = " · ".join(
		part
		for part in (finding.dimension, anchor, finding.verdict, finding.status)
		if part
	)
	resolution = (
		f"<dt>Resolution</dt><dd>{_esc(finding.resolution)}</dd>"
		if finding.resolution
		else ""
	)
	evidence = (
		f"<dt>Evidence</dt><dd>{_esc(finding.evidence)}</dd>"
		if finding.evidence
		else ""
	)
	also = "".join(f"<li>{_esc(place)}</li>" for place in finding.also_at)
	also_at = (
		f'<dt>Also at</dt><dd><ul class="also">{also}</ul></dd>' if also else ""
	)
	return (
		f'<details class="finding sev-{finding.severity}"><summary>'
		f'<span class="badge">{finding.severity}</span>'
		f'<span class="id">{_esc(finding.id)}</span>{_esc(finding.summary)}'
		f'<span class="tags">{_esc(tags)}</span></summary>'
		f'<div class="body"><dl><dt>Failure scenario</dt>'
		f"<dd>{_esc(finding.failure_scenario)}</dd>{evidence}{also_at}"
		f"{resolution}</dl></div></details>"
	)


def _id_order(ident: str) -> list[tuple[int, str]]:
	"""Sort key that puts `F2` before `F10`, and `P2-F1` before `P10-F1`."""
	return [
		(int(part), "") if part.isdecimal() else (-1, part)
		for part in re.split(r"([0-9]+)", ident)
	]


def _findings_html(live: tuple[Finding, ...]) -> str:
	"""Render the findings, most severe first."""
	if not live:
		return '<p class="empty">No findings.</p>'
	ordered = sorted(
		live, key=lambda f: (SEVERITIES.index(f.severity), _id_order(f.id))
	)
	return "".join(_finding_html(finding) for finding in ordered)


def _discarded_html(discarded: tuple[Finding, ...]) -> str:
	"""Render refuted findings under a collapsed heading, or nothing."""
	if not discarded:
		return ""
	body = "".join(_finding_html(finding) for finding in discarded)
	return (
		"<h2>Discarded</h2><details>"
		f"<summary>{len(discarded)} refuted or invalid</summary>"
		f"{body}</details>"
	)


def _paths_html(paths: Iterable[str]) -> str:
	"""Render paths as a list."""
	return f"<ul>{''.join(f'<li>{_esc(path)}</li>' for path in paths)}</ul>"


def _reading_html(reading: Reading) -> str:
	"""Render one reviewer's coverage, naming every file it did not read."""
	name = _esc(reading.reviewer.id)
	if reading.reviewer.is_failed:
		title = f"{name} did not finish: its files are unreviewed"
	else:
		total = len(reading.read) + len(reading.unread)
		title = f"{name}: {len(reading.read)} of {total} files read"
	if not reading.unread:
		return f"<p>{title}</p>"
	return (
		f"<details open><summary>{title}; not read:</summary>"
		f"{_paths_html(reading.unread)}</details>"
	)


def _git_ignored_html(items: tuple[LeftOut, ...]) -> str:
	"""Render what was skipped because git ignores it, or nothing.

	A long list is closed, so its heading names the first few.
	"""
	if not items:
		return ""
	is_open = len(items) <= OPEN_LIST
	title = f"{len(items)} skipped because git ignores them"
	if len(items) == 1:
		title = "1 skipped because git ignores it"
	if not is_open:
		first = ", ".join(_esc(item.path) for item in items[:NAMED])
		title += f": {first} and {len(items) - NAMED} more"
	# The heading gives the plain reason; only a different one is repeated.
	entries = "".join(
		f"<li>{_esc(item.path)}"
		+ (
			""
			if item.reason == GIT_IGNORED
			else f" &mdash; {_esc(item.reason)}"
		)
		+ "</li>"
		for item in items
	)
	return (
		f"<details{' open' if is_open else ''}><summary>{title}</summary>"
		f"<ul>{entries}</ul></details>"
	)


def _coverage_html(run: Run, scope: Scope | None) -> str:
	"""Render what a review of existing code read, or nothing for a change."""
	if scope is None:
		return ""
	unassigned = scope.unassigned()
	left_out = "".join(
		f"<li>{_esc(item.path)} &mdash; {_esc(item.reason)}</li>"
		for item in scope.left_out
	)
	excluded = "".join(
		f"<li>{_esc(e.path)} &mdash; {e.by}: {_esc(e.reason)}</li>"
		for e in run.excluded
	)
	return (
		f"<h2>Coverage</h2><p>{scope.read_count()} of {len(scope.files)} files "
		"read in full. "
		"Coverage is each reviewer's own account of what it read in full.</p>"
		+ "".join(_reading_html(reading) for reading in scope.readings)
		+ (
			f"<h3>Given to no reviewer</h3>{_paths_html(unassigned)}"
			if unassigned
			else ""
		)
		+ (f"<h3>Excluded</h3><ul>{excluded}</ul>" if excluded else "")
		+ (
			f"<details{' open' if len(scope.left_out) <= OPEN_LIST else ''}>"
			f"<summary>{len(scope.left_out)} could not be reviewed</summary>"
			f"<ul>{left_out}</ul></details>"
			if left_out
			else ""
		)
		+ _git_ignored_html(scope.git_ignored)
	)


def render(
	run: Run,
	findings: tuple[Finding, ...],
	checks: tuple[Check, ...],
	template: str,
	scope: Scope | None = None,
) -> str:
	"""Pour a run into the page template.

	Args:
		run: The run's facts.
		findings: Every finding, `invalid` ones included.
		checks: The checks the reviewer ran.
		template: The page, with `{{NAME}}` placeholders.
		scope: What was read, for a review of existing code.

	Returns:
		The finished HTML. Placeholders are substituted in one pass, so
		text a finding contains is never mistaken for a placeholder.
	"""
	live = tuple(f for f in findings if f.status != "invalid")
	discarded = tuple(f for f in findings if f.status == "invalid")
	values = {
		"TITLE": _esc(f"Adversarial review {run.run_id}"),
		"STATE": _esc(f"State: {run.state}"),
		"META": _meta_html(run),
		"GOAL": _goal_html(run),
		"COUNTS": _counts_html(live),
		"DIMENSIONS": _dimensions_html(live),
		"CHECKS": _checks_html(checks),
		"FINDINGS": _findings_html(live),
		"DISCARDED": _discarded_html(discarded),
		"COVERAGE": _coverage_html(run, scope),
	}
	return re.sub(
		r"\{\{([A-Z]+)\}\}",
		lambda match: values.get(match.group(1), match.group(0)),
		template,
	)


def _left_out(raw: dict[str, object]) -> LeftOut:
	"""Build a `LeftOut` from a decoded line."""
	return LeftOut(path=_text(raw, "path"), reason=_text(raw, "reason"))


def _read_scope(run_dir: Path, run: Run) -> Scope | None:
	"""Read what a review of existing code covered; `None` for a change.

	Raises:
		OSError: If a file list, or the list of what was left out, cannot be
			read.
		ValueError: If a `.jsonl` file is damaged.
	"""
	if run.target != "path":
		return None
	path = run_dir / "coverage.jsonl"
	text = read_jsonl(path) if path.is_file() else ""
	assigned = {
		name: tuple((run_dir / name).read_text(encoding="utf-8").splitlines())
		for name in {reviewer.files for reviewer in run.reviewers}
	}
	left_out = (run_dir / "left_out.jsonl").read_text(encoding="utf-8")
	path = run_dir / "git_ignored.jsonl"
	# Runs recorded before ignored files were have no such list.
	ignored = path.read_text(encoding="utf-8") if path.is_file() else ""
	return Scope(
		files=tuple(
			(run_dir / "scope.txt").read_text(encoding="utf-8").splitlines()
		),
		left_out=_parse_lines(left_out, "left_out.jsonl", _left_out),
		git_ignored=_parse_lines(ignored, "git_ignored.jsonl", _left_out),
		readings=match_coverage(run.reviewers, assigned, parse_coverage(text)),
	)


def render_run(run_dir: Path) -> Path:
	"""Write `report.html` for a run directory.

	Args:
		run_dir: A directory holding `run.json`, `findings.jsonl` and
			`checks.jsonl`, and for a review of existing code
			`scope.txt`, `left_out.jsonl` and the lists in `parts/`. A
			missing `coverage.jsonl` means that nothing was read, and a
			missing `git_ignored.jsonl` that the run is older than it.

	Returns:
		The path written.

	Raises:
		OSError: If a file cannot be read or the report cannot be written.
		ValueError: If a file's contents are invalid.
	"""
	run = parse_run((run_dir / "run.json").read_text(encoding="utf-8"))
	findings = parse_findings(read_jsonl(run_dir / "findings.jsonl"))
	checks = parse_checks(read_jsonl(run_dir / "checks.jsonl"))
	page = render(
		run,
		findings,
		checks,
		TEMPLATE.read_text(encoding="utf-8"),
		_read_scope(run_dir, run),
	)
	target = run_dir / "report.html"
	# Written beside it first, so that a failure leaves the last report whole.
	# JSON text can hold half of a surrogate pair, which has no UTF-8 form.
	scratch = run_dir / "report.html.tmp"
	scratch.write_text(page, encoding="utf-8", errors="backslashreplace")
	scratch.replace(target)
	return target


def _expect(condition: bool, message: str) -> None:
	"""Fail a self-test case; unlike `assert`, it survives `python -O`."""
	if not condition:
		raise AssertionError(message)


def _record(**fields: object) -> str:
	"""Encode one `.jsonl` line for the self-test fixtures."""
	return json.dumps(fields)


_RUN_JSON = json.dumps(
	{
		"run_id": "20260101T000000Z-abc1234",
		"variant": "generic",
		"review": "blind",
		"mode": "base",
		"scope": "branch against main",
		"base_commit": "abc1234",
		"reviewer_model": "fable",
		"goal_source": "none",
		"goal": "",
		"state": "complete",
	}
)
"""A valid `run.json` for the self-test."""


def _finding_line(
	ident: str, severity: str, summary: str, status: str = "open"
) -> str:
	"""Encode a finding line for the self-test fixtures."""
	return _record(
		id=ident,
		severity=severity,
		dimension="edge-cases-and-errors",
		file="src/a.py",
		line=7,
		summary=summary,
		failure_scenario="empty input returns the wrong result",
		verdict="confirmed",
		status=status,
	)


def _presentation_cases(template: str) -> None:
	"""Self-test cases for how the report is laid out."""
	finding = parse_findings(_finding_line("F1", "high", "kept"))
	long_check = Check(name="long", covered="word " * 60)
	short_check = Check(name="short", covered="one file")
	base = json.loads(_RUN_JSON)

	# The findings are what the reader came for, so they come before the
	# checks that back them.
	page = render(parse_run(_RUN_JSON), finding, (short_check,), template)
	_expect(
		page.index("<h2>Findings</h2>") < page.index("<h2>Checks run</h2>"),
		"checks come before findings",
	)

	# A check written as a paragraph must not push the findings off screen;
	# a short one needs no folding.
	page = render(
		parse_run(_RUN_JSON), finding, (long_check, short_check), template
	)
	_expect("<details><summary>long" in page, "long check not collapsed")
	_expect("<li>short" in page, "short check was collapsed")

	# A goal-checked report must show the goal, escaped, or the reader
	# cannot tell what it was checked against.
	base["goal"] = "must reject <b>duplicates</b>"
	page = render(parse_run(json.dumps(base)), finding, (), template)
	_expect("&lt;b&gt;duplicates" in page, "goal missing or unescaped")
	_expect("<h2>Goal</h2>" in page, "goal heading missing")
	page = render(parse_run(_RUN_JSON), finding, (), template)
	_expect("<h2>Goal</h2>" not in page, "blind review shows a goal heading")

	# A full hash makes the header scroll sideways; twelve are unambiguous.
	base["base_commit"] = "a" * 40
	page = render(parse_run(json.dumps(base)), finding, (), template)
	_expect("a" * 13 not in page, "commit hash not shortened")


def _detail_cases(template: str) -> None:
	"""Self-test cases for a finding's optional evidence and places."""
	run = parse_run(_RUN_JSON)
	plain = parse_findings(_finding_line("F1", "high", "kept"))
	page = render(run, plain, (), template)
	_expect("<dt>Evidence</dt>" not in page, "empty evidence was drawn")
	_expect("<dt>Also at</dt>" not in page, "empty place list was drawn")

	full = parse_findings(
		_record(
			id="F2",
			severity="low",
			dimension="x",
			summary="s",
			failure_scenario="f",
			verdict="confirmed",
			evidence="ran <b>it</b>",
			also_at=["a.py:3 - same", "b.py:9 - <i>too</i>"],
		)
	)
	page = render(run, full, (), template)
	_expect(
		"ran &lt;b&gt;it&lt;/b&gt;" in page, "evidence missing or unescaped"
	)
	_expect("<li>a.py:3 - same</li>" in page, "place missing")
	_expect("&lt;i&gt;too" in page, "place text unescaped")

	# A place list of the wrong shape is damage, not something to skip.
	try:
		parse_findings(
			_record(
				id="F3",
				severity="low",
				dimension="x",
				summary="s",
				failure_scenario="f",
				verdict="confirmed",
				also_at="a.py:3",
			)
		)
	except ValueError:
		return
	raise AssertionError("a string where a list belongs was accepted")


def _path_run(**changes: object) -> str:
	"""Encode the `run.json` of a review of existing code."""
	meta = json.loads(_RUN_JSON)
	meta |= {
		"target": "path",
		"scope": "existing code",
		"paths": ["src", "tools/cli.py"],
		"excluded": [
			{"path": "src/<gen>", "by": "agent", "reason": "<i>made</i>"}
		],
		"reviewers": [
			{"id": "P1", "files": "parts/P1.txt"},
			{"id": "P2", "files": "parts/P2.txt"},
		],
	}
	return json.dumps(meta | changes)


def _coverage_cases() -> None:
	"""Self-test cases for a review of existing code."""
	with tempfile.TemporaryDirectory() as raw_dir:
		run_dir = Path(raw_dir)
		(run_dir / "parts").mkdir()

		def page(run: str, coverage: str | None) -> str:
			"""Render a run whose reviewers recorded `coverage`."""
			files = {
				"run.json": run,
				"findings.jsonl": "",
				"checks.jsonl": "",
				"parts/P1.txt": "src/a.py\nsrc/<b>.py\n",
				"parts/P2.txt": "tools/cli.py\n",
				"scope.txt": "src/a.py\nsrc/<b>.py\ntools/cli.py\n",
				"left_out.jsonl": _record(path=".<h>", reason="hidden folder"),
			}
			for name, text in files.items():
				(run_dir / name).write_text(text, encoding="utf-8")
			(run_dir / "coverage.jsonl").unlink(missing_ok=True)
			if coverage is not None:
				(run_dir / "coverage.jsonl").write_text(
					coverage, encoding="utf-8"
				)
			return render_run(run_dir).read_text(encoding="utf-8")

		# A file no one recorded reading must be named: a partly read target
		# that looks clean is the failure this section exists to prevent.
		first = _record(reviewer="P1", read=["src/a.py"])
		got = page(_path_run(), first)
		_expect(
			"<dt>Scope</dt><dd>Existing code at src, tools/cli.py</dd>" in got,
			"the header does not name the target",
		)
		_expect("1 of 3 files read in full" in got, "the total is wrong")
		_expect("P1: 1 of 2 files read" in got, "a reviewer's count is wrong")
		_expect("P2: 0 of 1 files read" in got, "a silent reviewer is hidden")
		_expect("<li>src/&lt;b&gt;.py</li>" in got, "unread or unescaped")
		_expect("<li>src/a.py</li>" not in got, "a read file is listed unread")
		_expect("src/&lt;gen&gt;" in got, "an exclusion is missing")
		_expect(
			"agent: &lt;i&gt;made" in got, "who excluded it and why is missing"
		)
		_expect("reviewer's own account" in got, "coverage is overstated")
		_expect(
			"<li>.&lt;h&gt; &mdash; hidden folder</li>" in got,
			"a folder that was left out is not named",
		)

		# A run recorded before ignored files were has no list of them, and
		# must render without a claim either way.
		_expect("git ignores" not in got, "ignored files without a record")
		ignored = run_dir / "git_ignored.jsonl"
		ignored.write_text("", encoding="utf-8")
		_expect(
			"git ignores" not in page(_path_run(), first),
			"no ignored files, yet mentioned",
		)
		why = "ignored by git"
		ignored.write_text(
			_record(path="<d>/", reason=why)
			+ "\n"
			+ _record(path="e/", reason=f"{why}, except what was picked in it")
			+ "\n",
			encoding="utf-8",
		)
		got = page(_path_run(), first)
		_expect(
			"<details open><summary>2 skipped because git ignores them"
			"</summary><ul><li>&lt;d&gt;/</li><li>e/ &mdash; ignored by git, "
			"except what was picked in it</li></ul>" in got,
			"what git ignores is not named",
		)
		_expect("1 could not be reviewed" in got, "ignored files miscounted")

		ignored.write_text(
			_record(path="e/", reason=why) + "\n", encoding="utf-8"
		)
		_expect(
			"1 skipped because git ignores it<" in page(_path_run(), first),
			"one ignored path is misworded",
		)

		# A long list is closed, so its first names go on the line that shows.
		names = [f"d{n:02}/" for n in range(OPEN_LIST + 1)]
		ignored.write_text(
			"".join(_record(path=n, reason=why) + "\n" for n in names),
			encoding="utf-8",
		)
		_expect(
			"<details><summary>21 skipped because git ignores them: "
			"d00/, d01/, d02/ and 18 more</summary>"
			in page(_path_run(), first),
			"a long list hides every name",
		)
		ignored.unlink()

		# A reviewer missing from the record must not shrink the target.
		alone = [{"id": "P1", "files": "parts/P1.txt"}]
		got = page(_path_run(reviewers=alone), first)
		_expect("1 of 3 files read in full" in got, "the target shrank")
		_expect(
			"Given to no reviewer" in got and "<li>tools/cli.py</li>" in got,
			"an unassigned file is not named",
		)

		# Claims beyond the assigned list, repeats and strangers add nothing.
		inflated = "\n".join(
			(
				first,
				_record(reviewer="P1", read=["src/a.py", "tools/cli.py", "x"]),
				_record(reviewer="P9", read=["src/<b>.py"]),
				'{"reviewer": "P2", "read": ["tools/c',
			)
		)
		got = page(_path_run(), inflated)
		_expect("1 of 3 files read in full" in got, "a claim raised the count")

		# The closing message is written from this line.
		out = io.StringIO()
		with contextlib.redirect_stdout(out):
			main([str(run_dir)])
		_expect(
			out.getvalue().endswith("\ncoverage: 1 of 3 files read in full\n"),
			"the count is not printed",
		)

		got = page(_path_run(), None)
		_expect("0 of 3 files read in full" in got, "no record, yet covered")

		# What a reviewer read before failing was never reported on.
		failed = [
			{"id": "P1", "files": "parts/P1.txt", "failed": True},
			{"id": "P2", "files": "parts/P2.txt"},
		]
		got = page(_path_run(reviewers=failed), first)
		_expect(
			"P1 did not finish: its files are unreviewed" in got,
			"a failed reviewer is not named",
		)
		_expect("0 of 3 files read in full" in got, "a failure counted as read")

		# Two reviewers of one list, as in a deep review, count a file once.
		deep = [{"id": f"P1-D{n}", "files": "parts/P1.txt"} for n in (1, 2)]
		both = _record(reviewer="P1-D2", read=["src/a.py"])
		got = page(_path_run(reviewers=deep), both)
		_expect("1 of 3 files read in full" in got, "files counted twice")
		_expect("P1-D1: 0 of 2 files read" in got, "a dimension's gap hidden")

		_expect("<dt>Base commit</dt>" in got, "the commit row is missing")
		got = page(_path_run(base_commit=""), None)
		_expect("<dt>Base commit</dt>" not in got, "an empty commit is shown")

		# A review of a change says nothing about coverage.
		got = page(_RUN_JSON, None)
		_expect("Coverage" not in got, "a diff review shows coverage")
		_expect(
			"<dt>Scope</dt><dd>branch against main</dd>"
			"<dt>Base commit</dt><dd>abc1234</dd>" in got,
			"a diff review's header changed",
		)

		damaged = (
			({"reviewers": [{"id": "P1", "files": "../run.json"}]}, "parts/"),
			(
				{"reviewers": [{"id": "P1", "files": "parts/P1.txt/x"}]},
				"parts/",
			),
			({"target": "diff"}, "target"),
			({"paths": []}, "paths"),
			({"reviewers": []}, "reviewers"),
			(
				{
					"reviewers": [
						{"id": "P1", "files": "parts/P1.txt", "failed": "true"}
					]
				},
				"failed",
			),
			({"excluded": [{"path": "a", "by": "x", "reason": "r"}]}, "by"),
		)
		for change, word in damaged:
			try:
				page(_path_run(**change), None)
			except ValueError as error:
				_expect(word in str(error), f"{word} is not named: {error}")
			else:
				raise AssertionError(f"accepted a bad run: {change}")
		try:
			page(_path_run(), '{"reviewer": "P1"\n' + first)
		except ValueError as error:
			_expect("coverage.jsonl line 1" in str(error), "bad line not named")
		else:
			raise AssertionError("a damaged coverage line was accepted")


def _damage_cases() -> None:
	"""Self-test cases for run files that are cut short or damaged."""
	whole = _finding_line("F1", "high", "kept")
	escape = whole.replace("kept", r"\d")

	# A complete last line that is not JSON is a finding someone recorded:
	# dropping it could turn the report into "No findings".
	try:
		parse_findings(escape + "\n")
	except ValueError as error:
		_expect("line 1" in str(error), "the bad last line is not named")
	else:
		raise AssertionError("a complete bad last line was dropped")
	_expect(not parse_findings(escape[:-5]), "a cut last line was kept")

	# These end a line for Python but are ordinary text inside JSON.
	for char in "\u2028\u2029\x85":
		text = whole.replace("kept", f"a{char}b")
		raw = json.dumps(json.loads(text), ensure_ascii=False)
		_expect(len(parse_findings(f"{raw}\n{whole}\n")) > 1, "a line split")

	with tempfile.TemporaryDirectory() as raw_dir:
		run_dir = Path(raw_dir)
		findings = run_dir / "findings.jsonl"
		(run_dir / "run.json").write_text(_RUN_JSON, encoding="utf-8")
		(run_dir / "checks.jsonl").write_text("", encoding="utf-8")

		# A reviewer can die in the middle of a character, not only of a line.
		findings.write_bytes(f'{whole}\n{{"id": "'.encode() + b"\xe2")
		page = render_run(run_dir).read_text(encoding="utf-8")
		_expect("kept" in page, "a cut character lost the whole findings")

		# Anywhere else it is damage, and the person needs to know where.
		findings.write_bytes(b"\xe2\n" + whole.encode() + b"\n")
		try:
			render_run(run_dir)
		except ValueError as error:
			_expect("findings.jsonl" in str(error), "the file is not named")
		else:
			raise AssertionError("undecodable bytes were accepted")
		_expect(
			(run_dir / "report.html").read_text(encoding="utf-8") == page,
			"a failed render changed the report",
		)

		# JSON can hold half a character pair, which no file can.
		findings.write_text(
			whole.replace("kept", r"a\ud800b") + "\n", encoding="utf-8"
		)
		page = render_run(run_dir).read_text(encoding="utf-8")
		_expect(r"a\ud800b" in page, "a lone surrogate is not shown")
		_expect(
			sorted(path.name for path in run_dir.iterdir())
			== ["checks.jsonl", "findings.jsonl", "report.html", "run.json"],
			"a scratch file was left behind",
		)


def _order_cases(template: str) -> None:
	"""Self-test cases for the findings' order and what each one shows."""
	run = parse_run(_RUN_JSON)
	lines = [_finding_line(f"P1-F{n}", "low", "s") for n in (10, 2, 1)]
	lines.append(_finding_line("P1-F11", "high", "s"))
	page = render(run, parse_findings("\n".join(lines)), (), template)
	shown = re.findall(r'class="id">([^<]+)<', page)
	_expect(
		shown == ["P1-F11", "P1-F1", "P1-F2", "P1-F10"],
		f"findings are out of order: {shown}",
	)
	_expect(
		"<tr><td>edge-cases-and-errors</td>"
		"<td>1</td><td>0</td><td>3</td><td>4</td></tr>" in page,
		"the table by dimension is wrong",
	)
	_expect(
		"<dd>empty input returns the wrong result</dd>" in page,
		"the failure scenario is missing",
	)
	_expect("src/a.py:7" in page, "the place is missing")


def _self_test() -> int:
	"""Run the built-in cases.

	Returns:
		0 when every case passes; a failing case raises.
	"""
	template = TEMPLATE.read_text(encoding="utf-8")
	run = parse_run(_RUN_JSON)
	checks = parse_checks(
		_record(name="diff read", covered="all 3 files") + "\n"
	)

	# Finding text is untrusted: markup in it must reach the page inert,
	# and a placeholder-shaped string must not be substituted again.
	hostile = parse_findings(
		_finding_line("F1", "high", "<script>x</script>{{CHECKS}}")
	)
	page = render(run, hostile, checks, template)
	_expect("<script>x</script>" not in page, "finding markup was not escaped")
	_expect("&lt;script&gt;" in page, "escaped markup is missing")
	_expect(
		"{{CHECKS}}" in page, "placeholder text in a finding was substituted"
	)

	# An invalid finding is a refuted one: it leaves the counts and sits
	# under the collapsed Discarded heading, so the reader can see why.
	mixed = parse_findings(
		_finding_line("F1", "high", "kept")
		+ "\n"
		+ _finding_line("F2", "low", "refuted", "invalid")
	)
	page = render(run, mixed, checks, template)
	_expect('<div class="count high"><b>1</b>' in page, "high count is not 1")
	_expect(
		'<div class="count low"><b>0</b>' in page, "refuted finding counted"
	)
	_expect("1 refuted or invalid" in page, "Discarded section is missing")

	# No findings is a claim; the report must show the checks that back it.
	page = render(run, (), checks, template)
	_expect("No findings." in page, "empty findings not stated")
	_expect("diff read" in page, "checks missing from an empty report")

	# A reviewer killed mid-write leaves a cut-off last line; the earlier
	# findings must survive it.
	cut = _finding_line("F1", "medium", "whole") + '\n{"id": "F2", "seve'
	_expect(len(parse_findings(cut)) == 1, "half-written last line not dropped")

	# The same damage anywhere else means the file was corrupted, and
	# silently rendering around it would hide findings.
	damaged = '{"id": "F1", "seve\n' + _finding_line("F2", "low", "ok")
	try:
		parse_findings(damaged)
	except ValueError as error:
		_expect("line 1" in str(error), "error does not name the bad line")
	else:
		raise AssertionError("a damaged middle line was accepted")

	# A directory with a missing file must fail, not render as empty.
	with tempfile.TemporaryDirectory() as raw_dir:
		run_dir = Path(raw_dir)
		(run_dir / "run.json").write_text(_RUN_JSON, encoding="utf-8")
		try:
			render_run(run_dir)
		except OSError:
			pass
		else:
			raise AssertionError("a missing findings.jsonl was accepted")

	_presentation_cases(template)
	_detail_cases(template)
	_coverage_cases()
	_damage_cases()
	_order_cases(template)
	sys.stdout.write("self-test passed\n")
	return 0


def main(argv: list[str]) -> int:
	"""Command-line entry point.

	Args:
		argv: The arguments after the program name.

	Returns:
		0 on success, 1 on an unreadable or invalid run, 2 on bad usage.
	"""
	if argv == ["--self-test"]:
		return _self_test()
	if len(argv) != 1:
		sys.stderr.write("usage: render_report.py RUN_DIR | --self-test\n")
		return 2
	run_dir = Path(argv[0])
	try:
		target = render_run(run_dir)
		run = parse_run((run_dir / "run.json").read_text(encoding="utf-8"))
		scope = _read_scope(run_dir, run)
	except (OSError, ValueError) as error:
		sys.stderr.write(f"render_report: {error}\n")
		return 1
	sys.stdout.write(f"{target}\n")
	if scope is not None:
		sys.stdout.write(
			f"coverage: {scope.read_count()} of {len(scope.files)} "
			"files read in full\n"
		)
	return 0


if __name__ == "__main__":
	raise SystemExit(main(sys.argv[1:]))
