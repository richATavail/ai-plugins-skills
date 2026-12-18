#!/usr/bin/env python3
"""Render an adversarial-review run directory to a static report.html.

Usage:
	render_report.py RUN_DIR
	render_report.py --self-test

Reads `run.json`, `findings.jsonl` and `checks.jsonl` from RUN_DIR and the
page template beside the skill, and writes `RUN_DIR/report.html`. The report
is a pure function of those files, so the resolve skill can regenerate it
after it changes a finding's status.

A reviewer that dies mid-write leaves a half-written last line in a
`.jsonl` file. That one line is dropped and the rest is rendered; a bad
line anywhere else is an error, since it means the file was damaged and
not merely cut short.

Needs Python 3.12 or newer and the standard library only.
"""

import html
import json
import re
import sys
import tempfile
from collections import Counter
from collections.abc import Callable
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

SUMMARY_WIDTH: Final = 110
"""Longest check description shown before the check collapses."""

TEMPLATE: Final = (
	Path(__file__).resolve().parent.parent / "report-template.html"
)
"""The page the report is poured into."""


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


def _parse_lines[T](
	text: str, what: str, build: Callable[[dict[str, object]], T]
) -> tuple[T, ...]:
	"""Build one record per non-blank line of a `.jsonl` file.

	Args:
		text: The file's contents.
		what: The file's name, for error messages.
		build: Turns a decoded object into a record.

	Returns:
		The records in file order. A last line that is not valid JSON is
		dropped as a half-written line.

	Raises:
		ValueError: If any other line is invalid JSON, or `build` rejects
			a line, naming the line.
	"""
	lines = [line for line in text.splitlines() if line.strip()]
	records: list[T] = []
	for number, line in enumerate(lines, start=1):
		try:
			raw = decode_object(line)
		except json.JSONDecodeError as error:
			if number == len(lines):
				break
			raise ValueError(f"{what} line {number}: not valid JSON") from error
		except ValueError as error:
			raise ValueError(f"{what} line {number}: {error}") from error
		try:
			records.append(build(raw))
		except ValueError as error:
			raise ValueError(f"{what} line {number}: {error}") from error
	return tuple(records)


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


def _esc(value: str) -> str:
	"""Escape text for HTML element and attribute content."""
	return html.escape(value, quote=True)


def _meta_html(run: Run) -> str:
	"""Render the run's facts as definition-list rows."""
	rows = (
		("Review", run.review),
		("Variant", run.variant),
		("Mode", run.mode),
		("Scope", run.scope),
		("Base commit", run.base_commit[:COMMIT_WIDTH]),
		("Reviewer model", run.reviewer_model),
		("Goal source", run.goal_source),
		("Run", run.run_id),
	)
	return "".join(f"<dt>{_esc(k)}</dt><dd>{_esc(v)}</dd>" for k, v in rows)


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


def _findings_html(live: tuple[Finding, ...]) -> str:
	"""Render the findings, most severe first."""
	if not live:
		return '<p class="empty">No findings.</p>'
	ordered = sorted(live, key=lambda f: (SEVERITIES.index(f.severity), f.id))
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


def render(
	run: Run,
	findings: tuple[Finding, ...],
	checks: tuple[Check, ...],
	template: str,
) -> str:
	"""Pour a run into the page template.

	Args:
		run: The run's facts.
		findings: Every finding, `invalid` ones included.
		checks: The checks the reviewer ran.
		template: The page, with `{{NAME}}` placeholders.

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
	}
	return re.sub(
		r"\{\{([A-Z]+)\}\}",
		lambda match: values.get(match.group(1), match.group(0)),
		template,
	)


def render_run(run_dir: Path) -> Path:
	"""Write `report.html` for a run directory.

	Args:
		run_dir: A directory holding `run.json`, `findings.jsonl` and
			`checks.jsonl`.

	Returns:
		The path written.

	Raises:
		OSError: If a file cannot be read or the report cannot be written.
		ValueError: If a file's contents are invalid.
	"""
	run = parse_run((run_dir / "run.json").read_text(encoding="utf-8"))
	findings = parse_findings(
		(run_dir / "findings.jsonl").read_text(encoding="utf-8")
	)
	checks = parse_checks(
		(run_dir / "checks.jsonl").read_text(encoding="utf-8")
	)
	page = render(run, findings, checks, TEMPLATE.read_text(encoding="utf-8"))
	target = run_dir / "report.html"
	target.write_text(page, encoding="utf-8")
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
	try:
		target = render_run(Path(argv[0]))
	except (OSError, ValueError) as error:
		sys.stderr.write(f"render_report: {error}\n")
		return 1
	sys.stdout.write(f"{target}\n")
	return 0


if __name__ == "__main__":
	raise SystemExit(main(sys.argv[1:]))
