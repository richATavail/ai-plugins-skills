#!/usr/bin/env python3
"""Tries the plugins with the Claude Code that is installed on this computer.

Claude Code may change what it gives to plugins, and a plugin then fails only
where somebody uses it. Run this after an update of Claude Code:

    check-claude-code.py             every check, about a minute
    check-claude-code.py --if-new    only if this version was not checked yet
    check-claude-code.py --no-session   without the session, which uses a
                                     little of your subscription (Haiku)

The session uses copies of the plugins, in a folder of its own that is deleted
at the end, and which are told that your home folder is there. So your ledger,
your reviews and foreman's record are not touched; that is looked at too, at
the end. Of your own it writes only the version
that passed, to ~/.cache/plugins-skills/claude-code-checked.
"""

import argparse
import json
import os
import platform
import re
import shlex
import shutil
import sqlite3
import subprocess
import sys
import tempfile
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
TOP = HERE.parent.parent
CHECKED = Path.home() / ".cache/plugins-skills/claude-code-checked"
WITH_PROGRAM = ("ledger-pane", "adversarial-review", "foreman")
PLUGINS = (*WITH_PROGRAM, "email-guard")
PATIENCE = 240
"""The longest one check may take, in seconds."""
QUESTION = "Does the check of Claude Code reach the ledger?"
REPORT = "The probe was here."
TOOLS = (
    "mcp__ledger-pane__record_decision",
    "mcp__foreman__piece",
    "mcp__foreman__state",
    "mcp__adversarial-review__review_run",
)

Result = tuple[str, str | None]
"""What was checked, and what is wrong with it: None where nothing is."""


def surroundings() -> dict[str, str]:
    """The environment without what a chat of Claude Code that starts this gives to its commands, such as its plugins."""
    return {name: it for name, it in os.environ.items() if not name.startswith("CLAUDE")}


def run(words: list[str], cwd: Path) -> str | None:
    """Runs a command. None if it went well, else the end of what it said."""
    try:
        ran = subprocess.run(
            words,
            cwd=cwd,
            env=surroundings(),
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            timeout=PATIENCE,
            check=False,
        )
    except subprocess.TimeoutExpired:
        return f"not over after {PATIENCE} seconds"
    except OSError as error:
        return str(error)
    return None if ran.returncode == 0 else ran.stdout.strip()[-1500:] or f"exit {ran.returncode}"


def build() -> str:
    """The name of this computer's build in a plugin's folder."""
    systems = {"Darwin": "macos", "Linux": "linux"}
    system = systems.get(platform.system())
    if system is None:
        sys.exit("This check runs on macOS and Linux.")
    return f"{system}-{'arm64' if platform.machine() in ('arm64', 'aarch64') else 'x86_64'}"


def program(name: str) -> Path:
    """The program of a plugin, as cargo builds it."""
    return TOP / name / "target/debug" / name


def copy(work: Path) -> Path:
    """Copies what git has of each plugin, and gives it and its program a home folder of their own.

    A plugin asks Claude Code for the person's home, and Claude Code itself needs the real one for its login. So the
    copy has the one place changed that answers this. Without that place nothing is started.
    """
    plugins = work / "plugins"
    home = work / "home"
    home.mkdir()
    for name in PLUGINS:
        listed = subprocess.check_output(["git", "ls-files", "-z"], cwd=HERE / name, text=True)
        for file in filter(None, listed.split("\0")):
            to = plugins / name / file
            to.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(HERE / name / file, to)
        if name in WITH_PROGRAM:
            stand_in = plugins / name / "programs" / build() / name
            stand_in.parent.mkdir(parents=True)
            real = shlex.quote(str(program(name)))
            stand_in.write_text(f'#!/bin/sh\nexport HOME={shlex.quote(str(home))}\nexec {real} "$@"\n')
            stand_in.chmod(0o755)
            asked = plugins / name / "hooks/program.ts"
            begins = r"(export const homeFrom = \(.*\): string \| undefined => \{\n)"
            text, count = re.subn(
                begins, lambda it: f"{it[1]}  if (true) return {json.dumps(str(home))}\n", asked.read_text()
            )
            if count != 1:
                sys.exit(f"{name}: homeFrom in hooks/program.ts is not as this check knows it, so nothing was started.")
            asked.write_text(text)
    return plugins


def rows(record: Path, question: str) -> list[tuple]:
    """What a record answers, read only."""
    with sqlite3.connect(f"file:{record}?mode=ro", uri=True) as read:
        return read.execute(question).fetchall()


def prompt(project: Path) -> str:
    """What the session is asked to do: each step is one that a plugin has a part in."""
    return f"""This checks plugins of Claude Code. Load the tools {", ".join(TOOLS)} with ToolSearch,
then do exactly this, one step after the other, and nothing else, whatever an answer suggests:
1. Call record_decision with action "open", title "{QUESTION}" and options ["Yes", "No"].
2. Call piece with action "start", name "Probe", kind "chore" and worktree "{project}".
3. Call review_run with action "list".
4. Start one agent with the Agent tool: subagent_type "general-purpose", description "Probe W-01", in the
   foreground, with the prompt "You work on W-01. Use no tool. Answer only: {REPORT}"
5. Call state without any argument.
Then answer: done"""


def session(work: Path, plugins: Path) -> list[Result]:
    """Has a short session use the plugins, and looks at what came of it in their records."""
    project = work / "harbor-app"
    project.mkdir()
    (project / "README.md").write_text("# harbor-app\n")
    as_nobody = ["git", "-c", "user.name=Pat", "-c", "user.email=pat@example.invalid"]
    begin = [["git", "init", "-q", "-b", "main"], ["git", "add", "-A"], [*as_nobody, "commit", "-qm", "Begin"]]
    for words in (*begin, ["git", "switch", "-qc", "probe"]):
        if wrong := run(words, project):
            return [("a session", wrong)]
    log = work / "debug.txt"
    words = ["claude", "-p", "--model", "haiku", "--no-session-persistence", "--strict-mcp-config"]
    # Without the person's settings, the plugins that they installed stay out of it.
    words += ["--setting-sources", "project", "--output-format", "stream-json", "--verbose", "--debug-file", str(log)]
    for name in PLUGINS:
        words += ["--plugin-dir", str(plugins / name)]
    words += ["--allowedTools", "ToolSearch", "Agent", *TOOLS, "--", prompt(project)]
    try:
        ran = subprocess.run(
            words,
            cwd=project,
            env=surroundings(),
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=PATIENCE,
            check=False,
        )
    except subprocess.TimeoutExpired:
        return [("a session", f"not over after {PATIENCE} seconds")]
    (work / "session.jsonl").write_text(ran.stdout)
    if ran.returncode != 0:
        return [("a session", (ran.stderr or ran.stdout).strip()[-1500:])]
    return [(f"a session: {what}", wrong) for what, wrong in found(work, ran.stdout, log)]


def found(work: Path, said: str, log: Path) -> list[Result]:
    """What the session shows of each plugin."""
    called: dict[str, str] = {}
    failed: dict[str, str] = {}
    answered: set[str] = set()
    for line in said.splitlines():
        content = json.loads(line).get("message", {}).get("content", [])
        for part in content if isinstance(content, list) else []:
            if part.get("type") == "tool_use":
                called[part["id"]] = part["name"]
            elif part.get("type") == "tool_result":
                name = called.get(part["tool_use_id"], "?")
                if part.get("is_error"):
                    failed[name] = str(part.get("content"))[:600]
                else:
                    answered.add(name)

    def has(record: str, question: str, wanted: str) -> str | None:
        file = work / "home/.claude" / record
        try:
            return None if rows(file, question) else f"{wanted} is not in {record}"
        except sqlite3.Error as error:
            return f"{record}: {error}"

    results: list[Result] = [
        (tool, None if tool in answered else failed.get(tool, "it was not called, or there is no such tool"))
        for tool in TOOLS
    ]
    decision = f"SELECT 1 FROM items WHERE title = '{QUESTION}'"
    results += [
        ("the ledger keeps a decision", has("ledger-pane/ledger.db", decision, "the decision")),
        ("foreman keeps a piece", has("foreman/foreman.db", "SELECT 1 FROM pieces", "the piece")),
        (
            "foreman follows an agent to its end",
            has("foreman/foreman.db", "SELECT 1 FROM agents WHERE piece = 1 AND ended_at IS NOT NULL", "the agent"),
        ),
        (
            "foreman keeps an agent's report",
            has("foreman/foreman.db", f"SELECT 1 FROM agent_notes WHERE text LIKE '%{REPORT}%'", "the report"),
        ),
    ]
    # Claude Code says there what it did not take of a plugin.
    told = log.read_text(errors="replace").splitlines() if log.exists() else []
    signs = ("hook skipped", "wrong shape", "did not load", "failed to load", "refused")
    lines = [it for it in told if any(name in it for name in PLUGINS) and any(sign in it for sign in signs)]
    # First, since it is the reason of most that fails after it.
    results.insert(0, ("nothing of a plugin was left out", "\n".join(lines[:10]) or None))
    results.append(("your own records were not touched", touched(work)))
    return results


def touched(work: Path) -> str | None:
    """Whether a record of the person's own knows the session's project, which none may."""
    for record in ("ledger-pane/ledger.db", "foreman/foreman.db"):
        file = Path.home() / ".claude" / record
        if file.exists() and rows(file, f"SELECT 1 FROM sessions WHERE project LIKE '%{work.name}%'"):
            return f"~/.claude/{record} has the project {work.name}/harbor-app, which is this check's and not yours"
    return None


def written_types(work: Path) -> tuple[Path | None, str | None]:
    """The types of the plugins' API that this Claude Code brings: it writes them when its skill for plugins loads."""
    words = ["claude", "-p", "--model", "haiku", "--no-session-persistence", "--strict-mcp-config"]
    words += ["--setting-sources", "project", "--allowedTools", "Skill", "--"]
    words += ["Load the skill plugin-authoring with the Skill tool. Do nothing with it. Answer only: done"]
    room = work / "types"
    room.mkdir()
    try:
        ran = subprocess.run(
            words,
            cwd=room,
            env={**surroundings(), "CLAUDE_CODE_TMPDIR": str(room)},
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=PATIENCE,
            check=False,
        )
    except subprocess.TimeoutExpired:
        return None, f"not over after {PATIENCE} seconds"
    file = next(room.rglob("claude-code.d.ts"), None)
    return file, None if file else f"Claude Code wrote no types: {(ran.stdout + ran.stderr).strip()[-500:]}"


def types(work: Path, name: str, api: Path) -> str | None:
    """Checks a plugin against the API's types, by the settings that Claude Code gives a plugin."""
    options = {
        "target": "es2023",
        "lib": ["es2023"],
        "types": [],
        "module": "esnext",
        "moduleResolution": "bundler",
        "strict": True,
        "noUncheckedIndexedAccess": True,
        "noEmit": True,
        "skipLibCheck": True,
        "allowImportingTsExtensions": True,
        "jsx": "react",
        "jsxFactory": "h",
        "jsxFragmentFactory": "Fragment",
    }
    settings = work / f"tsc-{name}/tsconfig.json"
    settings.parent.mkdir()
    settings.write_text(json.dumps({"compilerOptions": options, "include": [str(api), str(HERE / name / "hooks")]}))
    return run(["npx", "--yes", "-p", "typescript@5.6.3", "tsc", "-p", str(settings)], work)


def checks(work: Path, has_session: bool) -> list[Result]:
    """Every check, those side by side that do not depend on each other."""
    for name in WITH_PROGRAM:
        if wrong := run(["cargo", "build", "--quiet"], TOP / name):
            return [(f"building {name}", wrong)]
    plugins = copy(work)
    jobs: list[tuple[str, Callable[[], str | None]]] = []
    for name in PLUGINS:
        folder = HERE / name
        jobs.append((f"{name}: its manifest", lambda it=folder: run(["claude", "plugin", "validate", "."], it)))
        jobs.append((f"{name}: its tests", lambda it=folder: run(["claude", "plugin", "test", "."], it)))
    for name in WITH_PROGRAM:
        files = [str(it) for it in sorted((HERE / name / "integration").glob("*.integration.ts"))]
        jobs.append((f"{name}: with its program", lambda it=files, at=HERE / name: run(["node", "--test", *it], at)))
    with ThreadPoolExecutor(5) as pool:
        used = pool.submit(session, work, plugins) if has_session else None
        told = pool.submit(written_types, work) if has_session else None
        begun = [(what, pool.submit(job)) for what, job in jobs]
        if told:
            api, wrong = told.result()
            if api is None:
                begun.append(("the types of the plugins' API", pool.submit(lambda: wrong)))
            else:
                begun += [(f"{name}: its types", pool.submit(types, work, name, api)) for name in PLUGINS]
        results = [(what, it.result()) for what, it in begun]
        return results + (used.result() if used else [])


def main() -> int:
    """Runs the checks and says what came of them; 1 if anything is wrong."""
    parser = argparse.ArgumentParser(description="Tries the plugins with the Claude Code that is installed here.")
    parser.add_argument("--if-new", action="store_true", help="only if this version was not checked yet")
    parser.add_argument("--no-session", action="store_true", help="without the session, and so without the types")
    parser.add_argument("--keep", action="store_true", help="keep the folder, to look at what the session did")
    given = parser.parse_args()
    version = subprocess.check_output(["claude", "--version"], text=True).split()[0]
    before = CHECKED.read_text().strip() if CHECKED.exists() else None
    if given.if_new and version == before:
        return 0
    print(f"Claude Code {version}, last checked: {before or 'none'}", flush=True)
    work = Path(tempfile.mkdtemp(prefix="claude-code-check-")).resolve()
    try:
        results = checks(work, not given.no_session)
    finally:
        if given.keep:
            print(f"Kept: {work}")
        else:
            shutil.rmtree(work, ignore_errors=True)
    for what, wrong in results:
        print(f"ok      {what}" if wrong is None else f"BROKEN  {what}\n{wrong}\n")
    broken = sum(wrong is not None for _, wrong in results)
    if broken:
        print(f"{broken} of {len(results)} checks failed with Claude Code {version}.")
        return 1
    if given.no_session:
        print("All passed. Without the session this version does not count as checked.")
        return 0
    CHECKED.parent.mkdir(parents=True, exist_ok=True)
    CHECKED.write_text(version + "\n")
    print(f"All {len(results)} checks passed with Claude Code {version}.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
