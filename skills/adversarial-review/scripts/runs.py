#!/usr/bin/env python3
"""List adversarial-review runs, locate one, and change a finding's status.

Usage:
	runs.py list [--pending | --resolved] [--root DIR]
	runs.py locate PATH_OR_ID [--root DIR]
	runs.py set RUN_DIR FINDING_ID STATUS [--resolution TEXT]
	runs.py apply-verdicts RUN_DIR VERDICTS_JSON
	runs.py --self-test

`--root` is the repository to look in and defaults to the current
directory's repository. A run is *pending* while its reviewer is still
running or any finding is `open`, and *resolved* otherwise; a resolved run
can still hold `deferred` findings, which `list` shows beside the status.
A run whose files cannot be read is listed as *unreadable*, never hidden.

`set` rewrites `findings.jsonl` in place and regenerates `report.html`. It
refuses a file with a damaged line rather than drop the line.

Needs Python 3.12 or newer and the standard library only.
"""

import json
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


@dataclass(frozen=True, slots=True)
class Summary:
	"""One run as `list` shows it.

	Attributes:
		run_id: The run directory's name.
		age_days: Whole days since the run started; 0 if unparseable.
		status: `pending`, `resolved` or `unreadable`.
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
		or current directory when it is not inside a git repository.
	"""
	start = root if root is not None else Path.cwd()
	result = subprocess.run(
		["git", "-C", str(start), "rev-parse", "--show-toplevel"],
		capture_output=True,
		text=True,
		check=False,
	)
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
			(run_dir / "findings.jsonl").read_text(encoding="utf-8")
		)
	except (OSError, ValueError):
		return Summary(run_dir.name, age, "unreadable", "", Counter())
	counts = Counter(finding.status for finding in findings)
	is_pending = run.state == "running" or counts["open"] > 0
	status = "pending" if is_pending else "resolved"
	return Summary(run_dir.name, age, status, run.review, counts)


def list_runs(out: Path, now: datetime) -> list[Summary]:
	"""Summarize every run directory under `out`, oldest first."""
	if not out.is_dir():
		return []
	runs = sorted(p for p in out.iterdir() if p.is_dir())
	return [summarize(run_dir, now) for run_dir in runs]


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
	run_dir: Path, finding_id: str, status: str, resolution: str | None
) -> None:
	"""Change one finding's status and regenerate the report.

	Args:
		run_dir: The run directory.
		finding_id: The finding to change.
		status: One of `render_report.STATUSES`.
		resolution: New resolution text, or `None` to leave it.

	Raises:
		OSError: If a file cannot be read or written.
		ValueError: If `status` is not valid, a line of the file is damaged,
			or `finding_id` does not appear exactly once.
	"""
	if status not in render_report.STATUSES:
		raise ValueError(f"status must be one of {render_report.STATUSES}")
	records = _load_records(run_dir)
	hit = _only(records, finding_id)
	hit["status"] = status
	if resolution is not None:
		hit["resolution"] = resolution
	_store_records(run_dir, records)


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
	for number, line in enumerate(text.splitlines(), start=1):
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
	scratch.write_text(text, encoding="utf-8")
	scratch.replace(path)
	render_report.render_run(run_dir)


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
		set_status(run_dir, "F1", "invalid", "not reproducible")
		_expect(summarize(run_dir, now).status == "resolved", "still pending")
		page = (run_dir / "report.html").read_text(encoding="utf-8")
		_expect("not reproducible" in page, "report not regenerated")

		_verdict_cases(out, now)

		# A typo in an id must not silently succeed.
		try:
			set_status(run_dir, "F9", "fixed", None)
		except ValueError:
			pass
		else:
			raise AssertionError("an unknown finding id was accepted")

		# A damaged file must be refused, not rewritten without the damage.
		with (run_dir / "findings.jsonl").open("a", encoding="utf-8") as f:
			f.write('{"id": "F3", "sev\n')
		before = (run_dir / "findings.jsonl").read_text(encoding="utf-8")
		try:
			set_status(run_dir, "F2", "fixed", None)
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
	"""Print the runs, narrowed by `--pending` and/or `--resolved`."""
	want = {"--pending": "pending", "--resolved": "resolved"}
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
	usage = "usage: runs.py list|locate|set|apply-verdicts ... | --self-test\n"
	try:
		rest, root_arg = _option(argv, "--root")
		rest, resolution = _option(rest, "--resolution")
		out = output_dir(Path(root_arg) if root_arg else None)
		now = datetime.now(UTC)
		match rest:
			case ["list", *flags] if set(flags) <= {"--pending", "--resolved"}:
				_print_runs(out, now, flags)
			case ["locate", target]:
				sys.stdout.write(f"{locate(target, out)}\n")
			case ["set", run_dir, finding_id, status]:
				set_status(Path(run_dir), finding_id, status, resolution)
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
