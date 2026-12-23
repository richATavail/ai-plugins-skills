#!/usr/bin/env python3
"""List adversarial-review runs, change findings, and close or delete a run.

Usage:
	runs.py list [--pending | --resolved | --closed] [--root DIR]
	runs.py locate PATH_OR_ID [--root DIR]
	runs.py set RUN_DIR ID[,ID...] STATUS [--resolution TEXT]
	runs.py apply-verdicts RUN_DIR VERDICTS_JSON
	runs.py close RUN_DIR [--by agent|person] [--note TEXT]
	runs.py reopen RUN_DIR
	runs.py delete RUN_DIR [--root DIR]
	runs.py --self-test

`--root` is the repository to look in and defaults to the current
directory's repository. A run is *pending* while its reviewer is still
running or any finding is `open`, *resolved* when none is, and *closed*
once `close` has marked it; a resolved run can still hold `deferred`
findings, which `list` shows beside the status. A run whose files cannot
be read is listed as *unreadable*, never hidden. Closed runs are listed
last.

`set` rewrites `findings.jsonl` in place and regenerates `report.html`. It
refuses a file with a damaged line rather than drop the line, a closed run,
and a list of several ids without a resolution, so a batch is never a way to
resolve findings unexamined.

`close` is the declaration that every finding has been dealt with. It
refuses while the reviewer is running, while any finding is `open`, and
while a `deferred` finding has no resolution saying where it went (a
tracker id or a written reason). `delete` removes a closed run only.

Needs Python 3.12 or newer and the standard library only.
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
from collections import Counter
from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path
from typing import cast

import render_report

OUTPUT_DIR = ".adversarial-review"
"""Where runs live, relative to the repository root."""

CLOSERS = ("agent", "person")
"""Who may be recorded as having closed a run."""


@dataclass(frozen=True, slots=True)
class Summary:
	"""One run as `list` shows it.

	Attributes:
		run_id: The run directory's name.
		age_days: Whole days since the run started; 0 if unparseable.
		status: `pending`, `resolved`, `closed` or `unreadable`.
		review: `goal-checked` or `blind`; empty when unreadable.
		counts: Findings per status, keyed by `render_report.STATUSES`.
	"""

	run_id: str
	age_days: int
	status: str
	review: str
	counts: Counter[str]


def output_dir(root: Path | None) -> Path:
	"""Find the directory that holds the runs.

	Args:
		root: A repository to look in, or `None` for the current one.

	Returns:
		`<repository root>/.adversarial-review`, falling back to the given
		or current directory when it is not inside a git repository or
		git is not installed.
	"""
	start = root if root is not None else Path.cwd()
	try:
		result = subprocess.run(
			["git", "-C", str(start), "rev-parse", "--show-toplevel"],
			capture_output=True,
			text=True,
			check=False,
		)
	except FileNotFoundError:
		return start / OUTPUT_DIR
	top = Path(result.stdout.strip()) if result.returncode == 0 else start
	return top / OUTPUT_DIR


def _age_days(run_id: str, now: datetime) -> int:
	"""Whole days between a run id's timestamp and `now`; 0 if unparseable."""
	try:
		started = datetime.strptime(run_id.split("-")[0], "%Y%m%dT%H%M%SZ")
	except ValueError:
		return 0
	return max(0, (now - started.replace(tzinfo=UTC)).days)


def summarize(run_dir: Path, now: datetime) -> Summary:
	"""Summarize one run directory.

	Args:
		run_dir: A directory under `.adversarial-review/`.
		now: The current time, so ages are testable.

	Returns:
		The summary. Unreadable files give status `unreadable`.
	"""
	age = _age_days(run_dir.name, now)
	try:
		run = render_report.parse_run(
			(run_dir / "run.json").read_text(encoding="utf-8")
		)
		findings = render_report.parse_findings(
			render_report.read_jsonl(run_dir / "findings.jsonl")
		)
	except (OSError, ValueError):
		return Summary(run_dir.name, age, "unreadable", "", Counter())
	counts = Counter(finding.status for finding in findings)
	is_pending = run.state == "running" or counts["open"] > 0
	status = "pending" if is_pending else "resolved"
	if _is_closed(run_dir):
		status = "closed"
	return Summary(run_dir.name, age, status, run.review, counts)


def _is_closed(run_dir: Path) -> bool:
	"""Whether `run.json` carries the marker that `close` writes."""
	meta = render_report.decode_object(
		(run_dir / "run.json").read_text(encoding="utf-8")
	)
	return isinstance(meta.get("closed"), dict)


def list_runs(out: Path, now: datetime) -> list[Summary]:
	"""Summarize every run directory under `out`, oldest first, closed last."""
	if not out.is_dir():
		return []
	runs = sorted(p for p in out.iterdir() if p.is_dir())
	summaries = [summarize(run_dir, now) for run_dir in runs]
	return sorted(summaries, key=lambda summary: summary.status == "closed")


def _format(summary: Summary) -> str:
	"""Render a summary as one table row."""
	tally = " ".join(
		f"{status}={summary.counts[status]}"
		for status in render_report.STATUSES
	)
	return (
		f"{summary.run_id:<30} {summary.age_days:>3}d "
		f"{summary.status:<10} {summary.review:<12} {tally}"
	)


def locate(target: str, out: Path) -> Path:
	"""Resolve a run directory, report, findings file or run id.

	Args:
		target: Any of the four.
		out: The `.adversarial-review` directory, for resolving an id.

	Returns:
		The run directory.

	Raises:
		ValueError: If nothing with a `run.json` is found.
	"""
	path = Path(target)
	candidates = (
		path,
		path.parent if path.is_file() else path,
		out / target,
	)
	for candidate in candidates:
		if (candidate / "run.json").is_file():
			return candidate
	raise ValueError(f"no run found for {target!r}")


def set_status(
	run_dir: Path,
	finding_ids: list[str],
	status: str,
	resolution: str | None,
) -> None:
	"""Change findings' status and regenerate the report.

	Nothing is written unless every id is accepted.

	Args:
		run_dir: The run directory.
		finding_ids: The findings to change.
		status: One of `render_report.STATUSES`.
		resolution: New resolution text, or `None` to leave it. Required
			when more than one finding is given.

	Raises:
		OSError: If a file cannot be read or written.
		ValueError: If `status` is not valid, the run is closed, several
			ids come without a resolution, a line of the file is damaged,
			or an id does not appear exactly once.
	"""
	if status not in render_report.STATUSES:
		raise ValueError(f"status must be one of {render_report.STATUSES}")
	if len(finding_ids) > 1 and not (resolution or "").strip():
		raise ValueError("several findings need a --resolution")
	if _is_closed(run_dir):
		raise ValueError("the run is closed; reopen it to change a finding")
	records = _load_records(run_dir)
	hits = [_only(records, finding_id) for finding_id in finding_ids]
	for hit in hits:
		hit["status"] = status
		if resolution is not None:
			hit["resolution"] = resolution
	_store_records(run_dir, records)


def close_run(run_dir: Path, by: str, note: str, now: datetime) -> None:
	"""Mark a run closed: every finding has been dealt with.

	Args:
		run_dir: The run directory.
		by: `agent` or `person`, who is closing it.
		note: Free text for the record, such as the commit or tracker id.
		now: The current time, recorded as when it closed.

	Raises:
		OSError: If a file cannot be read or written.
		ValueError: If `by` is not valid, the run is already closed or its
			reviewer is running, a finding is `open`, or a `deferred`
			finding has no resolution. Nothing is written then.
	"""
	if by not in CLOSERS:
		raise ValueError(f"--by must be one of {CLOSERS}")
	text = (run_dir / "run.json").read_text(encoding="utf-8")
	run = render_report.parse_run(text)
	meta = render_report.decode_object(text)
	if "closed" in meta:
		raise ValueError("the run is already closed")
	if run.state == "running":
		raise ValueError("the reviewer is still running")
	records = _load_records(run_dir)
	still_open = [r["id"] for r in records if r.get("status", "open") == "open"]
	if still_open:
		raise ValueError(f"findings still open: {still_open}")
	unplaced = [
		r["id"]
		for r in records
		if r.get("status") == "deferred"
		and not str(r.get("resolution", "")).strip()
	]
	if unplaced:
		raise ValueError(
			"deferred findings need a resolution saying where they went: "
			f"{unplaced}"
		)
	meta["closed"] = {
		"at": now.strftime("%Y-%m-%dT%H:%M:%SZ"),
		"by": by,
		"note": note,
	}
	_store_meta(run_dir, meta)


def reopen_run(run_dir: Path) -> None:
	"""Remove a run's closed marker so its findings can change again.

	Raises:
		OSError: If a file cannot be read or written.
		ValueError: If the run is not closed.
	"""
	meta = render_report.decode_object(
		(run_dir / "run.json").read_text(encoding="utf-8")
	)
	if "closed" not in meta:
		raise ValueError("the run is not closed")
	del meta["closed"]
	_store_meta(run_dir, meta)


def delete_run(run_dir: Path, out: Path) -> None:
	"""Remove a closed run, and `current` if it names the run.

	Args:
		run_dir: The run directory.
		out: The `.adversarial-review` directory the run must sit directly in.

	Raises:
		OSError: If something cannot be removed.
		ValueError: If the run is not directly inside `out`, or is not
			closed.
	"""
	if run_dir.resolve().parent != out.resolve() or run_dir.is_symlink():
		raise ValueError(f"{run_dir} is not a run of this repository")
	if not _is_closed(run_dir):
		raise ValueError("only a closed run can be deleted")
	current = out / "current"
	if (
		current.is_file()
		and current.read_text(encoding="utf-8").strip() == run_dir.name
	):
		current.unlink()
	shutil.rmtree(run_dir)


def apply_verdicts(run_dir: Path, verdicts: list[dict[str, object]]) -> None:
	"""Record verifier verdicts and regenerate the report.

	A refuted finding becomes `invalid`, with the verifier's reason as its
	resolution, so it leaves the counts and sits under the report's
	Discarded heading. An unrefuted one keeps its status and takes the
	verifier's verdict.

	Args:
		run_dir: The run directory.
		verdicts: One object per verified finding, with `id`, `refuted`,
			`verdict` and `reason`.

	Raises:
		OSError: If a file cannot be read or written.
		ValueError: If a verdict is malformed or names an unknown finding,
			or a line of the file is damaged. Nothing is written then.
	"""
	records = _load_records(run_dir)
	for verdict in verdicts:
		finding_id = verdict.get("id")
		refuted = verdict.get("refuted")
		kind = verdict.get("verdict")
		reason = verdict.get("reason")
		if not isinstance(finding_id, str) or not isinstance(refuted, bool):
			raise ValueError(f"malformed verdict: {verdict!r}")
		if kind not in render_report.VERDICTS or not isinstance(reason, str):
			raise ValueError(f"malformed verdict: {verdict!r}")
		hit = _only(records, finding_id)
		hit["verdict"] = kind
		if refuted:
			hit["status"] = "invalid"
			hit["resolution"] = f"Refuted by verifier: {reason}"
	_store_records(run_dir, records)


def _load_records(run_dir: Path) -> list[dict[str, object]]:
	"""Read `findings.jsonl` as raw objects, refusing a damaged file."""
	text = (run_dir / "findings.jsonl").read_text(encoding="utf-8")
	records: list[dict[str, object]] = []
	# Not `splitlines`: it also splits at characters that JSON allows in text.
	for number, line in enumerate(text.split("\n"), start=1):
		if not line.strip():
			continue
		try:
			records.append(render_report.decode_object(line))
		except ValueError as error:
			raise ValueError(
				f"findings.jsonl line {number}: {error}"
			) from error
	return records


def _only(
	records: list[dict[str, object]], finding_id: str
) -> dict[str, object]:
	"""Return the one record with this id, or raise."""
	hits = [r for r in records if r.get("id") == finding_id]
	if len(hits) != 1:
		raise ValueError(f"{finding_id!r} appears {len(hits)} times, not once")
	return hits[0]


def _store_records(run_dir: Path, records: list[dict[str, object]]) -> None:
	"""Write the records back atomically and regenerate the report."""
	path = run_dir / "findings.jsonl"
	text = "".join(json.dumps(r, ensure_ascii=False) + "\n" for r in records)
	scratch = path.with_suffix(".jsonl.tmp")
	# Half of a surrogate pair is written as the JSON escape it came from.
	scratch.write_text(text, encoding="utf-8", errors="backslashreplace")
	scratch.replace(path)
	render_report.render_run(run_dir)


def _store_meta(run_dir: Path, meta: dict[str, object]) -> None:
	"""Write `run.json` back atomically."""
	path = run_dir / "run.json"
	scratch = path.with_suffix(".json.tmp")
	scratch.write_text(
		json.dumps(meta, ensure_ascii=False) + "\n", encoding="utf-8"
	)
	scratch.replace(path)


def _expect(condition: bool, message: str) -> None:
	"""Fail a self-test case; unlike `assert`, it survives `python -O`."""
	if not condition:
		raise AssertionError(message)


def _make_run(out: Path, run_id: str, state: str, statuses: list[str]) -> Path:
	"""Create a run directory for the self-test."""
	run_dir = out / run_id
	run_dir.mkdir(parents=True)
	meta = {
		"run_id": run_id,
		"variant": "generic",
		"review": "blind",
		"mode": "base",
		"scope": "s",
		"base_commit": "abc",
		"reviewer_model": "fable",
		"goal_source": "none",
		"state": state,
	}
	(run_dir / "run.json").write_text(json.dumps(meta), encoding="utf-8")
	findings = [
		{
			"id": f"F{n}",
			"severity": "low",
			"dimension": "d",
			"summary": "s",
			"failure_scenario": "f",
			"verdict": "confirmed",
			"status": status,
		}
		for n, status in enumerate(statuses, start=1)
	]
	body = "".join(json.dumps(f) + "\n" for f in findings)
	(run_dir / "findings.jsonl").write_text(body, encoding="utf-8")
	(run_dir / "checks.jsonl").write_text("", encoding="utf-8")
	return run_dir


AGE_DAYS = 10
"""Days between the self-test run $1 and its clock."""


def _verdict_cases(out: Path, now: datetime) -> None:
	"""Self-test cases for `apply_verdicts`."""
	# A refuted finding must leave the live counts and say why; an
	# unrefuted one must keep its status and take the verifier's verdict.
	fresh = _make_run(out, "20260105T000000Z-eee", "complete", ["open", "open"])
	apply_verdicts(
		fresh,
		[
			{
				"id": "F1",
				"refuted": True,
				"verdict": "plausible",
				"reason": "r",
			},
			{
				"id": "F2",
				"refuted": False,
				"verdict": "plausible",
				"reason": "k",
			},
		],
	)
	summary = summarize(fresh, now)
	_expect(summary.counts["invalid"] == 1, "refuted finding not invalid")
	_expect(summary.counts["open"] == 1, "unrefuted finding lost its status")

	# A verdict naming an unknown finding must write nothing at all,
	# or a typo would leave the run half-updated.
	before_fresh = (fresh / "findings.jsonl").read_text(encoding="utf-8")
	try:
		apply_verdicts(
			fresh,
			[
				{
					"id": "F2",
					"refuted": True,
					"verdict": "plausible",
					"reason": "x",
				},
				{
					"id": "F9",
					"refuted": True,
					"verdict": "plausible",
					"reason": "x",
				},
			],
		)
	except ValueError:
		pass
	else:
		raise AssertionError("a verdict for an unknown finding was accepted")
	_expect(
		(fresh / "findings.jsonl").read_text(encoding="utf-8") == before_fresh,
		"a rejected batch of verdicts still wrote",
	)


def _refused(call: object, message: str) -> None:
	"""Fail a self-test case unless `call` raises `ValueError`."""
	try:
		call()  # type: ignore[operator]
	except ValueError:
		return
	raise AssertionError(message)


def _lifecycle_cases(out: Path, now: datetime) -> None:
	"""Self-test cases for `close_run`, `reopen_run` and `delete_run`."""
	later = datetime(2026, 1, 12, tzinfo=UTC)
	live = _make_run(out, "20260106T000000Z-fff", "complete", ["open", "fixed"])
	_refused(
		lambda: close_run(live, "agent", "", later),
		"closed with an open finding",
	)
	_expect(not _is_closed(live), "a refused close still wrote")
	_refused(
		lambda: close_run(live, "robot", "", later),
		"an unknown closer was accepted",
	)
	_refused(lambda: delete_run(live, out), "an unclosed run was deleted")

	# Several findings in one call must carry a resolution, and must be
	# all-or-nothing.
	many = _make_run(out, "20260107T000000Z-ggg", "complete", ["open", "open"])
	_refused(
		lambda: set_status(many, ["F1", "F2"], "fixed", None),
		"a batch needed no resolution",
	)
	_refused(
		lambda: set_status(many, ["F1", "F9"], "fixed", "r"),
		"a batch with a bad id was accepted",
	)
	_expect(
		summarize(many, now).counts["open"] == 2, "a refused batch still wrote"
	)
	set_status(many, ["F1", "F2"], "fixed", "fixed in one change")
	_expect(summarize(many, now).counts["fixed"] == 2, "a batch did not apply")

	# A deferred finding closes the run only when it says where it went.
	set_status(live, ["F1"], "deferred", None)
	_refused(
		lambda: close_run(live, "agent", "", later),
		"deferred with no resolution closed",
	)
	set_status(live, ["F1"], "deferred", "tracked as ws-123")
	close_run(live, "agent", "done", later)
	_expect(
		summarize(live, now).status == "closed", "closed run not listed closed"
	)
	_refused(lambda: close_run(live, "agent", "", later), "a run closed twice")
	_refused(
		lambda: set_status(live, ["F1"], "fixed", "x"), "a closed run changed"
	)
	_expect(
		list_runs(out, now)[-1].status == "closed",
		"closed runs not listed last",
	)

	reopen_run(live)
	_expect(summarize(live, now).status == "resolved", "reopen left it closed")
	_refused(lambda: reopen_run(live), "an open run was reopened")

	# A running reviewer is never closed over.
	busy = _make_run(out, "20260108T000000Z-hhh", "running", [])
	_refused(
		lambda: close_run(busy, "agent", "", later), "a running run closed"
	)

	# Delete takes only a closed run directly inside the output directory,
	# and clears `current` when it named that run.
	close_run(live, "person", "", later)
	(out / "current").write_text(live.name + "\n", encoding="utf-8")
	delete_run(live, out)
	_expect(not live.exists(), "the run was not removed")
	_expect(not (out / "current").exists(), "current was left dangling")
	close_run(many, "agent", "", later)
	(out / "current").write_text("another-run\n", encoding="utf-8")
	elsewhere = out.parent / "elsewhere"
	elsewhere.mkdir()
	(elsewhere / "run.json").write_text(
		(many / "run.json").read_text(encoding="utf-8"), encoding="utf-8"
	)
	_refused(
		lambda: delete_run(elsewhere, out),
		"a folder outside the output was deleted",
	)
	delete_run(many, out)
	_expect((out / "current").exists(), "current of another run was removed")


def _separator_cases(out: Path, now: datetime) -> None:
	"""Self-test cases for text that Python, but not JSON, splits into lines."""
	run_dir = _make_run(out, "20260110T000000Z-sep", "complete", ["open"])
	# `set` writes these characters as they are, so the next one reads them.
	for text in ("a\u2028b", "c\x85d", "e\ud800f", "g"):
		set_status(run_dir, ["F1"], "fixed", text)
	_expect(summarize(run_dir, now).counts["fixed"] == 1, "a line was split")


def _no_git_cases(out: Path, now: datetime) -> None:
	"""Self-test cases for a machine without the git program."""
	run_dir = _make_run(out, "20260109T000000Z-nogit", "complete", ["fixed"])
	search = os.environ["PATH"]
	os.environ["PATH"] = str(out)
	try:
		_expect(output_dir(out.parent) == out, "runs not found without git")
		close_run(run_dir, "agent", "", now)
	finally:
		os.environ["PATH"] = search
	_expect(_is_closed(run_dir), "a run was not closed without git")


def _self_test() -> int:
	"""Run the built-in cases.

	Returns:
		0 when every case passes; a failing case raises.
	"""
	now = datetime(2026, 1, 11, tzinfo=UTC)
	with tempfile.TemporaryDirectory() as raw:
		out = Path(raw) / OUTPUT_DIR
		_make_run(out, "20260101T000000Z-aaa", "complete", ["open", "fixed"])
		_make_run(
			out, "20260102T000000Z-bbb", "complete", ["fixed", "deferred"]
		)
		_make_run(out, "20260103T000000Z-ccc", "running", [])
		(out / "20260104T000000Z-ddd").mkdir()

		# Pending means an open finding or a reviewer still running; a
		# resolved run may keep deferred findings; an unreadable run is
		# shown rather than hidden, since hiding it could hide findings.
		got = {s.run_id[-3:]: s for s in list_runs(out, now)}
		_expect(got["aaa"].status == "pending", "open finding not pending")
		_expect(
			got["bbb"].status == "resolved", "no open findings not resolved"
		)
		_expect(got["bbb"].counts["deferred"] == 1, "deferred count lost")
		_expect(got["ccc"].status == "pending", "running run not pending")
		_expect(got["ddd"].status == "unreadable", "bad run not flagged")
		_expect(got["aaa"].age_days == AGE_DAYS, "age is wrong")

		# Every form a user might name a run by must reach the same
		# directory, because the report is what they have in hand.
		run_dir = out / "20260101T000000Z-aaa"
		for form in (str(run_dir), str(run_dir / "report.html"), run_dir.name):
			(run_dir / "report.html").touch()
			_expect(locate(form, out) == run_dir, f"cannot locate by {form}")

		# Resolving the last open finding is what makes a run deletable,
		# and the report must change with it.
		set_status(run_dir, ["F1"], "invalid", "not reproducible")
		_expect(summarize(run_dir, now).status == "resolved", "still pending")
		page = (run_dir / "report.html").read_text(encoding="utf-8")
		_expect("not reproducible" in page, "report not regenerated")

		_verdict_cases(out, now)
		_lifecycle_cases(out, now)
		_separator_cases(out, now)
		_no_git_cases(out, now)

		# A typo in an id must not silently succeed.
		try:
			set_status(run_dir, ["F9"], "fixed", None)
		except ValueError:
			pass
		else:
			raise AssertionError("an unknown finding id was accepted")

		# A damaged file must be refused, not rewritten without the damage.
		with (run_dir / "findings.jsonl").open("a", encoding="utf-8") as f:
			f.write('{"id": "F3", "sev\n')
		before = (run_dir / "findings.jsonl").read_text(encoding="utf-8")
		try:
			set_status(run_dir, ["F2"], "fixed", None)
		except ValueError:
			pass
		else:
			raise AssertionError("a damaged file was rewritten")
		after = (run_dir / "findings.jsonl").read_text(encoding="utf-8")
		_expect(before == after, "damaged file was modified")
	sys.stdout.write("self-test passed\n")
	return 0


def _read_verdicts(path: Path) -> list[dict[str, object]]:
	"""Read a verdicts file.

	Args:
		path: A JSON file holding a list of verdict objects.

	Returns:
		The verdicts.

	Raises:
		OSError: If the file cannot be read.
		ValueError: If it is not a JSON list of objects.
	"""
	loaded: object = json.loads(path.read_text(encoding="utf-8"))
	if not isinstance(loaded, list):
		raise ValueError("verdicts file must hold a JSON list")
	items = cast("list[object]", loaded)
	if not all(isinstance(item, dict) for item in items):
		raise ValueError("every verdict must be a JSON object")
	return cast("list[dict[str, object]]", items)


def _option(args: list[str], flag: str) -> tuple[list[str], str | None]:
	"""Remove `flag VALUE` from `args`.

	Args:
		args: Arguments.
		flag: The flag to take.

	Returns:
		The remaining arguments and the flag's value, or `None` if absent.

	Raises:
		ValueError: If the flag has no value after it.
	"""
	if flag not in args:
		return args, None
	index = args.index(flag)
	if index + 1 >= len(args):
		raise ValueError(f"{flag} needs a value")
	return args[:index] + args[index + 2 :], args[index + 1]


def _print_runs(out: Path, now: datetime, flags: list[str]) -> None:
	"""Print the runs, narrowed by any of the status flags."""
	want = {
		"--pending": "pending",
		"--resolved": "resolved",
		"--closed": "closed",
	}
	wanted = {want[flag] for flag in flags}
	for summary in list_runs(out, now):
		if not wanted or summary.status in wanted:
			sys.stdout.write(_format(summary) + "\n")


def main(argv: list[str]) -> int:
	"""Command-line entry point.

	Args:
		argv: The arguments after the program name.

	Returns:
		0 on success, 1 on a failure, 2 on bad usage.
	"""
	if argv == ["--self-test"]:
		return _self_test()
	usage = (
		"usage: runs.py list|locate|set|apply-verdicts|close|reopen|delete"
		" ... | --self-test\n"
	)
	try:
		rest, root_arg = _option(argv, "--root")
		rest, resolution = _option(rest, "--resolution")
		rest, by = _option(rest, "--by")
		rest, note = _option(rest, "--note")
		out = output_dir(Path(root_arg) if root_arg else None)
		now = datetime.now(UTC)
		match rest:
			case ["list", *flags] if set(flags) <= {
				"--pending",
				"--resolved",
				"--closed",
			}:
				_print_runs(out, now, flags)
			case ["locate", target]:
				sys.stdout.write(f"{locate(target, out)}\n")
			case ["set", run_dir, finding_ids, status]:
				set_status(
					Path(run_dir), finding_ids.split(","), status, resolution
				)
			case ["close", run_dir]:
				close_run(Path(run_dir), by or "agent", note or "", now)
			case ["reopen", run_dir]:
				reopen_run(Path(run_dir))
			case ["delete", run_dir]:
				delete_run(Path(run_dir), out)
			case ["apply-verdicts", run_dir, verdicts_file]:
				apply_verdicts(
					Path(run_dir), _read_verdicts(Path(verdicts_file))
				)
			case _:
				sys.stderr.write(usage)
				return 2
	except (OSError, ValueError) as error:
		sys.stderr.write(f"runs: {error}\n")
		return 1
	return 0


if __name__ == "__main__":
	raise SystemExit(main(sys.argv[1:]))
