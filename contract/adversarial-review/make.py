#!/usr/bin/env python3
"""Record what the Python scripts of adversarial-review 0.7.1 answer.

    make.py

Writes `reports.json`, `runs.json` and `targets.json` beside itself. The Rust
program must give the same answers; see README.md. The cases are those of the
scripts' own self-tests. Needs Python 3.12 and git, on a Mac or Linux.
"""

import base64
import json
import os
import shutil
import subprocess
import sys
import tempfile
from datetime import UTC, datetime
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent / "plugins/claude-code/adversarial-review/skills/adversarial-review/scripts"))
sys.dont_write_bytecode = True

import render_report  # noqa: E402
import runs  # noqa: E402
import target  # noqa: E402

OUT = ".adversarial-review"
NOW = datetime(2026, 1, 11, tzinfo=UTC)


def held(data):
	"""A file's contents as the cases hold them."""
	try:
		return data.decode()
	except UnicodeDecodeError:
		return {"base64": base64.b64encode(data).decode()}


def put(folder, files):
	"""Write files given as `held` gives them."""
	for name, body in files.items():
		path = folder / name
		path.parent.mkdir(parents=True, exist_ok=True)
		path.write_bytes(base64.b64decode(body["base64"]) if isinstance(body, dict) else body.encode())


def tried(call):
	"""What a call gives, or why it refuses."""
	try:
		return {"gives": call()}
	except (OSError, ValueError) as error:
		return {"refused": "a file is missing" if isinstance(error, OSError) else str(error)}


def store(name, cases):
	text = json.dumps(cases, indent=1, ensure_ascii=True) + "\n"
	(HERE / name).write_text(text)
	print(f"{name}: {len(cases)}")


# --- reports -----------------------------------------------------------------

RUN = {
	"run_id": "20260101T000000Z-abc1234", "variant": "generic", "review": "blind", "mode": "base",
	"scope": "branch against main", "base_commit": "abc1234", "reviewer_model": "fable",
	"goal_source": "none", "goal": "", "state": "complete",
}
PATH_RUN = RUN | {
	"target": "path", "scope": "existing code", "paths": ["src", "tools/cli.py"],
	"excluded": [{"path": "src/<gen>", "by": "agent", "reason": "<i>made</i>"}],
	"reviewers": [{"id": "P1", "files": "parts/P1.txt"}, {"id": "P2", "files": "parts/P2.txt"}],
}
line = render_report._finding_line
rec = render_report._record
CHECK = rec(name="diff read", covered="all 3 files") + "\n"
READ = rec(reviewer="P1", read=["src/a.py"])
WHY = "ignored by git"
F1 = line("F1", "high", "kept")


def change(findings, checks="", **run):
	return {"run.json": json.dumps(RUN | run), "findings.jsonl": findings, "checks.jsonl": checks}


def existing(coverage=READ, ignored=None, **run):
	files = {
		"run.json": json.dumps(PATH_RUN | run), "findings.jsonl": "", "checks.jsonl": "",
		"parts/P1.txt": "src/a.py\nsrc/<b>.py\n", "parts/P2.txt": "tools/cli.py\n",
		"scope.txt": "src/a.py\nsrc/<b>.py\ntools/cli.py\n", "left_out.jsonl": rec(path=".<h>", reason="hidden folder"),
	}
	if coverage is not None:
		files["coverage.jsonl"] = coverage
	if ignored is not None:
		files["git_ignored.jsonl"] = "".join(rec(path=p, reason=r) + "\n" for p, r in ignored)
	return files


FULL = rec(id="F2", severity="low", dimension="x", summary="s", failure_scenario="f", verdict="confirmed",
	evidence="ran <b>it</b>", also_at=["a.py:3 - same", "b.py:9 - <i>too</i>"], resolution="it's \"so\" & done")
REPORTS = {
	"hostile text is inert": change(line("F1", "high", "<script>x</script>{{CHECKS}} 'q' \"d\" &amp;"), CHECK),
	"an invalid finding is discarded": change(F1 + "\n" + line("F2", "low", "refuted", "invalid"), CHECK),
	"no findings": change("", CHECK),
	"no findings and no checks": change(""),
	"a half-written last line is dropped": change(line("F1", "medium", "whole") + '\n{"id": "F2", "seve'),
	"a damaged middle line": change('{"id": "F1", "seve\n' + line("F2", "low", "ok")),
	"a whole last line that is no JSON": change(F1.replace("kept", r"\d") + "\n"),
	"a missing file": {"run.json": json.dumps(RUN)},
	"long and short checks": change(F1, rec(name="long", covered="word " * 60) + "\n" + rec(name="edge", covered="a" * 110)
		+ "\n" + rec(name="no space", covered="é" * 111) + "\n" + rec(name="short", covered="one file") + "\n"),
	"a goal": change(F1, goal="must reject <b>duplicates</b>", review="goal-checked", goal_source="argument"),
	"a long commit": change(F1, base_commit="a" * 40),
	"evidence and places": change(FULL),
	"places that are no list": change(rec(id="F3", severity="low", dimension="x", summary="s", failure_scenario="f",
		verdict="confirmed", also_at="a.py:3")),
	"a finding with no place": change(rec(id="F4", severity="medium", dimension="x", summary="s", failure_scenario="f",
		verdict="plausible", file="a.py") + "\n"),
	"a severity that is none": change(F1.replace('"high"', '"grave"')),
	"a line number that is none": change(F1.replace('"line": 7', '"line": true')),
	"findings in order": change("\n".join([line(f"P1-F{n}", "low", "s") for n in (10, 2, 1)] + [line("P1-F11", "high", "s"),
		line("F007", "low", "s"), line("a", "low", "s"), line("F7", "medium", "s")])),
	"line ends that are none in JSON": change(json.dumps(json.loads(line("F1", "low", "a\u2028b\u2029c\x85d")), ensure_ascii=False) + "\n" + F1 + "\n"),
	"a last line cut within a character": change({"base64": base64.b64encode(f'{F1}\n{{"id": "'.encode() + b"\xe2").decode()}),
	"bytes that are no text": change({"base64": base64.b64encode(b"\xe2\n" + F1.encode() + b"\n").decode()}),
	"half a surrogate pair": change(F1.replace("kept", r"a\ud800b \ud83d\ude00 \udc00") + "\n"),
	"a run that is no JSON": {"run.json": "{", "findings.jsonl": "", "checks.jsonl": ""},
	"existing code": existing(),
	"none ignored": existing(ignored=[]),
	"some ignored": existing(ignored=[("<d>/", WHY), ("e/", f"{WHY}, except what was picked in it")]),
	"one ignored": existing(ignored=[("e/", WHY)]),
	"many ignored": existing(ignored=[(f"d{n:02}/", WHY) for n in range(21)]),
	"many left out": existing() | {"left_out.jsonl": "".join(rec(path=f"p{n}", reason="binary") + "\n" for n in range(21))},
	"a reviewer missing": existing(reviewers=[{"id": "P1", "files": "parts/P1.txt"}]),
	"claims beyond the list": existing("\n".join((READ, rec(reviewer="P1", read=["src/a.py", "tools/cli.py", "x"]),
		rec(reviewer="P9", read=["src/<b>.py"]), '{"reviewer": "P2", "read": ["tools/c'))),
	"nothing recorded": existing(None),
	"a reviewer failed": existing(reviewers=[{"id": "P1", "files": "parts/P1.txt", "failed": True}, {"id": "P2", "files": "parts/P2.txt"}]),
	"two of one list": existing(rec(reviewer="P1-D2", read=["src/a.py"]), reviewers=[{"id": f"P1-D{n}", "files": "parts/P1.txt"} for n in (1, 2)]),
	"no commit": existing(None, base_commit=""),
	"a list outside the run": existing(reviewers=[{"id": "P1", "files": "../run.json"}]),
	"a list that is no part": existing(reviewers=[{"id": "P1", "files": "parts/P1.txt/x"}]),
	"a target that is none": existing(target="diff"),
	"no paths": existing(paths=[]),
	"no reviewers": existing(reviewers=[]),
	"failed that is no truth": existing(reviewers=[{"id": "P1", "files": "parts/P1.txt", "failed": "true"}]),
	"excluded by none": existing(excluded=[{"path": "a", "by": "x", "reason": "r"}]),
	"a damaged coverage line": existing('{"reviewer": "P1"\n' + READ),
}


def reports():
	template = render_report.TEMPLATE.read_text()
	head = template[: template.index("<main>")]
	cases = []
	for name, files in REPORTS.items():
		with tempfile.TemporaryDirectory() as raw:
			put(Path(raw), files)
			answer = tried(lambda: render_report.render_run(Path(raw)).read_text(encoding="utf-8"))
		if "gives" in answer:
			page = answer["gives"]
			start = page.index("<main>")
			title = head.replace("{{TITLE}}", "Adversarial review 20260101T000000Z-abc1234")
			assert page[:start] == title, name
			answer["gives"] = page[start:]
		cases.append({"case": name, "files": files} | answer)
	store("reports.json", cases)


# --- runs --------------------------------------------------------------------


def run_files(run_id, state, statuses, **more):
	with tempfile.TemporaryDirectory() as raw:
		made = runs._make_run(Path(raw), run_id, state, statuses)
		return {f"{run_id}/{p.name}": held(p.read_bytes()) for p in made.iterdir()} | more


A, B, C, D = (f"2026010{n}T000000Z-{x * 3}" for n, x in ((1, "a"), (2, "b"), (3, "c"), (4, "d")))
verdict = lambda i, refuted, reason="r", kind="plausible": {"id": i, "refuted": refuted, "verdict": kind, "reason": reason}
RUNS = {
	"listing": (run_files(A, "complete", ["open", "fixed"]) | run_files(B, "complete", ["fixed", "deferred"])
		| run_files(C, "running", []) | {f"{D}/x": ""}, [["list"], ["set", A, ["F1"], "invalid", "not reproducible"], ["list"],
		["close", B, "agent", ""], ["set", B, ["F2"], "deferred", "ws-1"], ["close", B, "person", "é"], ["list"]]),
	"verdicts": (run_files(A, "complete", ["open", "open"]), [["verdicts", A, [verdict("F1", True), verdict("F2", False, "k")]],
		["list"], ["verdicts", A, [verdict("F2", True, "x"), verdict("F9", True, "x")]], ["verdicts", A, [verdict("F2", "yes")]],
		["verdicts", A, [verdict("F2", True, "x", "sure")]], ["verdicts", A, [verdict("F2", True, 3)]], ["list"]]),
	"closing": (run_files(A, "complete", ["open", "fixed"]), [["close", A, "agent", ""], ["close", A, "robot", ""],
		["delete", A], ["set", A, ["F1"], "deferred", None], ["close", A, "agent", ""], ["set", A, ["F1"], "deferred", "tracked as ws-123"],
		["close", A, "agent", "done"], ["close", A, "agent", ""], ["set", A, ["F1"], "fixed", "x"], ["list"], ["reopen", A], ["list"],
		["reopen", A], ["close", A, "person", ""], ["delete", A], ["list"]]),
	"several at once": (run_files(A, "complete", ["open", "open"]), [["set", A, ["F1", "F2"], "fixed", None], ["set", A, ["F1", "F2"], "fixed", " "],
		["set", A, ["F1", "F9"], "fixed", "r"], ["set", A, ["F1"], "gone", "r"], ["list"], ["set", A, ["F1", "F2"], "fixed", "fixed in one change"], ["list"]]),
	"a reviewer at work": (run_files(A, "running", []), [["close", A, "agent", ""], ["delete", A]]),
	"odd line ends": (run_files(A, "complete", ["open"]), [["set", A, ["F1"], "fixed", t] for t in ("a\u2028b", "c\x85d", "g \"q\" \\ \t\x01 😀")] + [["list"]]),
	"half a pair in a finding": (run_files(A, "complete", ["open", "open"]) | {f"{A}/findings.jsonl": "".join(
		F1.replace("kept", r"a\ud800b").replace("F1", i) + "\n" for i in ("F1", "F2"))}, [["set", A, ["F2"], "fixed", "x"], ["list"]]),
	"a damaged file": (run_files(A, "complete", ["open", "open"]) | {f"{A}/findings.jsonl": F1 + '\n{"id": "F3", "sev\n'},
		[["set", A, ["F1"], "fixed", None], ["list"]]),
	"an id that is there twice": (run_files(A, "complete", ["open"]) | {f"{A}/findings.jsonl": f"{F1}\n{F1}\n"}, [["set", A, ["F1"], "fixed", None]]),
	"numbers and unknown fields stay": (run_files(A, "complete", ["open"]) | {f"{A}/findings.jsonl": F1[:-1] + ', "x": [1.50, 1e3, null, {"b": 1, "a": 2}]}\n'},
		[["set", A, ["F1"], "fixed", "x"]]),
	"current is cleared": (run_files(A, "complete", []) | run_files(B, "complete", []) | {"current": f"{A}\n"},
		[["close", A, "agent", ""], ["close", B, "agent", ""], ["delete", B], ["delete", A]]),
}


def do(out, step):
	what, *rest = step
	at = lambda name: out / name
	if what == "list":
		return [[s.run_id, s.status, s.review, dict(sorted(s.counts.items()))] for s in runs.list_runs(out, NOW)]
	if what == "set":
		return runs.set_status(at(rest[0]), *rest[1:])
	if what == "verdicts":
		return runs.apply_verdicts(at(rest[0]), rest[1])
	if what == "close":
		return runs.close_run(at(rest[0]), rest[1], rest[2], NOW)
	if what == "reopen":
		return runs.reopen_run(at(rest[0]))
	return runs.delete_run(at(rest[0]), out)


def ran():
	cases = []
	for name, (files, steps) in RUNS.items():
		with tempfile.TemporaryDirectory() as raw:
			out = Path(raw) / OUT
			put(out, files)
			answers = [{"do": step} | tried(lambda: do(out, step)) for step in steps]
			end = {str(p.relative_to(out)): held(p.read_bytes()) for p in sorted(out.rglob("*")) if p.is_file() and p.name != "report.html"}
		cases.append({"case": name, "start": files, "steps": answers, "end": end})
	store("runs.json", cases)


# --- targets -----------------------------------------------------------------

WHO = ["-c", "user.name=t", "-c", "user.email=t@example.invalid"]
INIT = [["init", "-q", "--template="], ["add", "-A"]]
COMMIT = [[*WHO, "commit", "-q", "-m", "x"]]
git = lambda at, *steps: [{"git": [at, *step]} for step in steps]
ask = lambda *paths, cwd="", **more: {"cwd": cwd, "paths": list(paths), **more}
out_ = lambda path, reason: {"path": path, "reason": reason}
NAMES = ["$x.py", "'q'.py", "a b.py", "-dash.py", "é.py", "[a].py"]
UNIX_NAMES = ["*.py", ":(top)y.py"]
LINKS = [{"write": {"l/d/a.py": "1\n", "l/e.py": "1\n", "secret.py": "x\n"}}, {"link": {"l/d/loop": "l/d", "l/d/out.py": "secret.py", "l/d/in.py": "l/e.py", "via": "l"}}]
CONF = {"gen/a.py": "1\n", "gen/deep/b.py": "1\n", "genuine.py": "1\n", "src/c_pb2.py": "1\n", "src/d.py": "1\n", "made/e.py": "1\n"}
CONFIG = ".claude/adversarial-review.toml"
LOCAL = ".claude/adversarial-review.local.toml"
CONFIGURED = {CONFIG: '[ignore]\npaths = ["gen/", "*_pb2.py", "unused"]\n[path]\nbuild_folders = ["made"]\n'}
PLAIN = {"one/x.py": "1\n", "one/.cache/c.py": "1\n", "one/.cache/big/b.py": "1\n", "one/node_modules/m/i.js": "1\n", "two/y.py": "1\n", f"{OUT}/r/report.html": "x\n"}
DIVIDE = {"src/a.py": "1\n", "src/big/b.py": "1\n", "src/big/c.py": "1\n", "lib/c.py": "1\n", "build/d.py": "1\n"}
part = lambda **parts: [{"id": i, "paths": p} for i, p in parts.items()]
TARGETS = {
	"a repository": ([{"write": {".gitignore": "ignored/\n", "src/a.py": "1\n2\n", "src/gone.py": "x\n", "src/logo.png": "\x89PNG\x00\x01",
		"lib/k/one.py": "1", "lib/k/two.py": "1\n", "lib/z.py": "", "target/t.rs": "1\n", "Cargo.toml": ""}}, *git("", *INIT, *COMMIT),
		{"remove": ["src/gone.py"]}, {"write": {"src/new.py": "1\n", "ignored/x.py": "1\n", "target/build/o.rs": "1\n", f"{OUT}/r/report.html": "x\n"}}],
		[ask("src/a.py"), ask("src"), ask("ignored"), ask("."), ask("lib", "lib/k/one.py", exclude=["lib/k"]), ask("target"), ask(".", keep=["target"]),
		ask(".", leave_out=[out_("target", "build output")]), ask("..", cwd="src"), ask("..", cwd="src", leave_out=[out_("target", "output")]),
		ask("target", leave_out=[out_("target", "x")]), ask("src", keep=["target"]), ask("src", leave_out=[out_("src/no", "x")]), ask("src", leave_out=[out_("src/a.py", " ")]),
		ask("../lib/z.py", cwd="src"), ask("nope"), ask("src", exclude=["nope"]), ask("src", exclude=["src"]), ask("src/logo.png"), ask(), ask("")]),
	"no commit yet": ([{"write": {"a.py": "1\n"}}, *git("", *INIT)], [ask("a.py")]),
	"what git ignores": ([{"write": {".gitignore": "node_modules/\n__pycache__/\n*.log\nout/\n", "src/a.py": "1\n", "out/kept.py": "1\n"}}, *git("", *INIT, ["add", "-f", "out/kept.py"]),
		{"write": {"src/x.log": "1\n", "src/deep/__pycache__/m.pyc": "1\n", "logs/1.log": "1\n", "node_modules/m/i.js": "1\n", "node_modules/n/i.js": "1\n", "out/made.py": "1\n", f"{OUT}/r/x.log": "1\n"}}],
		[ask("."), ask("src"), ask("src/a.py"), ask("node_modules"), ask(".", "node_modules", "src/x.log", "logs"), ask(".", "node_modules/m"),
		ask(".", exclude=["src", "logs"]), ask(".", leave_out=[out_("src", "x")])]),
	"names": ([{"write": {f"d/{n}": "1\n" for n in NAMES}}], [ask("d"), ask("d/[a].py")]),
	"names, git": ([{"write": {f"d/{n}": "1\n" for n in NAMES}}, *git("", *INIT)], [ask("d"), ask("d/[a].py")]),
	"names of Unix": ([{"write": {f"d/{n}": "1\n" for n in [*NAMES, *UNIX_NAMES, "two\nlines.py", "u\u2028.py"]}}], [ask("d"), ask("d/*.py")]),
	"names of Unix, git": ([{"write": {f"d/{n}": "1\n" for n in [*NAMES, *UNIX_NAMES, "two\nlines.py", "u\u2028.py"]}}, *git("", *INIT)], [ask("d"), ask("d/*.py")]),
	"links": (LINKS, [ask("d", cwd="l"), ask("d/a.py", cwd="via")]),
	"links, git": ([*LINKS, *git("l", *INIT)], [ask("d", cwd="l"), ask("d/a.py", cwd="via"), ask("d", cwd="l", exclude=["d/in.py"])]),
	"repositories within": ([{"write": {"a.py": "1\n", "sub/b.py": "1\n", "loose/c.py": "1\n"}}, *git("sub", *INIT, *COMMIT), *git("loose", *INIT, *COMMIT), *git("", INIT[0]), {"submodule": "sub"}],
		[ask("."), ask(".", "sub", "loose")]),
	"no repository": ([{"write": PLAIN}, {"write": {"away/z.py": "1\n"}}], [ask("one"), ask("one/.cache"), ask("one", exclude=["one/.cache/big"]), ask("one", "one/.cache/big"),
		ask("../one/x.py", "../two", cwd="away"), ask("../one", cwd="away"), ask("."), ask(".", keep=["one/node_modules"])]),
	"configured": ([{"write": CONF}, {"write": CONFIGURED}], [ask("."), ask("gen", "src")]),
	"configured, git": ([{"write": CONF}, *git("", *INIT), {"write": CONFIGURED}], [ask(".")]),
	"other folder names": ([{"write": PLAIN | {LOCAL: '[path]\nbuild_folders = ["big"]\n'}}], [ask("one", "two")]),
	"a later layer": ([{"write": CONF | CONFIGURED | {LOCAL: '[ignore]\npaths = ["./src"]\n'}}], [ask("gen", "src")]),
	"a pattern of git's": ([{"write": CONF | {LOCAL: '[ignore]\npaths = [":(glob)x"]\n'}}], [ask("src")]),
	"a file that is no TOML": ([{"write": CONF | {LOCAL: "[ignore\n"}}], [ask("src")]),
	"a list that is none": ([{"write": CONF | {LOCAL: "[ignore]\npaths = 3\n"}}], [ask("src")]),
	"patterns": ([{"write": CONF | {LOCAL: '[ignore]\npaths = ["s[!x]c/?.py", "gen/*/b.py", "[g]enuine.py", "made["]\n'}}], [ask(".", keep=["made"])]),
	"the person's own": ([{"write": PLAIN}, {"home": {CONFIG: '[ignore]\npaths = ["one"]\n'}}], [ask("one/x.py", "two")]),
	"divided": ([{"write": DIVIDE}], [ask(".", keep=["build"], parts=part(P1=["src", "lib/c.py", "build/"], P2=["src/big"])), ask(".", keep=["build"], parts=part(P1=["."])),
		ask(".", keep=["build"], parts=part(P1=["src", "build"])), ask(".", keep=["build"], parts=part(P1=[".", "src"], P2=["src"])), ask(".", keep=["build"], parts=part(P1=["."], P2=["nope"])),
		ask(".", keep=["build"], parts=[*part(P1=["."]), {"id": "../x", "paths": ["src"]}]), ask(".", keep=["build"], parts=part(P1=["src"], P2=["src/a.py", "src/big"])), ask(".", parts=part(P1=["."]))]),
	"many files": ([{"write": {f"d/{n:03}.py": "1\n" for n in range(402)}}], [ask("d")]),
}
UNIX = {"names of Unix", "names of Unix, git"}


def build(base, home, ops):
	run = lambda at, *args: subprocess.run(["git", "-C", str(base / at), *args], check=True, capture_output=True)
	for op in ops:
		put(base, op.get("write", {}))
		put(home, op.get("home", {}))
		for name in op.get("remove", []):
			(base / name).unlink()
		for name, to in op.get("link", {}).items():
			(base / name).symlink_to(base / to)
		if "git" in op:
			run(op["git"][0], *op["git"][1:])
		if "submodule" in op:
			head = run(op["submodule"], "rev-parse", "HEAD").stdout.decode().strip()
			run("", "update-index", "--add", "--cacheinfo", f"160000,{head},{op['submodule']}")


def answer(base, home, asked):
	left = tuple(f"{x['path']}={x['reason']}" for x in asked.get("leave_out", []))
	chosen = target.Selection(base / asked["cwd"], tuple(asked["paths"]), tuple(asked.get("exclude", [])), tuple(asked.get("keep", [])), left)
	measured = target.measure(chosen, home)
	if "parts" in asked:
		divided = target.divide(measured, {p["id"]: tuple(p["paths"]) for p in asked["parts"]})
		return {"scope": target._digest(measured), "parts": {k: list(v) for k, v in divided.items()}}
	told = target._describe(measured)
	# Where it is, and which commit, differ each time.
	told["root"] = os.path.relpath(measured.root, base.resolve())
	told["head"] = bool(told["head"])
	if told["is_git"] and told["head"]:
		del told["run_suffix"]
	return json.loads(json.dumps(told))


def targets():
	cases = []
	for name, (ops, asks) in TARGETS.items():
		with tempfile.TemporaryDirectory() as raw:
			base, home = Path(raw).resolve() / "base", Path(raw).resolve() / "home"
			base.mkdir()
			home.mkdir()
			build(base, home, ops)
			answers = [{"ask": one} | tried(lambda: answer(base, home, one)) for one in asks]
			for one in answers:
				if "refused" in one:
					one["refused"] = one["refused"].replace(str(base), "BASE")
		case = {"case": name, "make": ops, "answers": answers}
		cases.append(case | ({"unix": True} if name in UNIX else {}))
	store("targets.json", cases)


if __name__ == "__main__":
	os.environ |= {"GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1"}
	assert shutil.which("git")
	reports()
	ran()
	targets()
