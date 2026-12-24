# adversarial-review on a program of its own, release 0.8.0: build plan

> **For agentic workers:** REQUIRED SUB-SKILL: use superpowers:subagent-driven-development
> or superpowers:executing-plans, task by task. Steps use checkboxes.

Status: approved by the person, 2026-12-23 (D-BEWA).

**Goal:** `adversarial-review` works on Windows, Linux and macOS from its one install, with
no Python and no Unix shell.

**Architecture:** a Rust crate, `adversarial-review/`, does what three Python scripts and
the skill's shell lines do. The plugin carries six builds and gives Claude four tools; each
call runs the program once, JSON in and JSON out. The pane uses the same program.

**Tech stack:** Rust 2024 (`serde_json` with its order kept, `toml`, `sha2`,
`std::process` for git), TypeScript hooks, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-23-adversarial-review-program-design.md`, release
1 only. Where the two disagree, the design wins. Release 2 gets mockups, a design and a plan
of its own.

## Global constraints

- The files of a run keep their names and format. 0.7.1 can read what 0.8.0 wrote, and the
  other way around.
- **Python is the measure.** A report is the same to the byte. Another answer holds the
  same facts. Where the program means to differ, this plan says so.
- No path, finding or goal ever becomes part of a shell's command line. No editor is
  started through a `.cmd` or `.bat` file.
- What a reviewer or a finding says is untrusted: it is escaped in the report, and opens
  nothing outside the root.
- `DESIGN.md` of the skill and `docs/windows-support.md` are edited before the code they
  describe.
- The Python scripts stay until the person agrees to delete them (Task 13).
- The oldest Claude Code in `engines` passes every test and is not above Zed's.
- Every item documented, private ones too. Rust with tabs, 80 columns. American spelling.
  No bead IDs in code or commits. No commit trailers.
- Commits, pushes, tags and releases each wait for the person's approval. Each epic ends
  with its checks, an independent review, and the person's review.

**Checks, program** (from `adversarial-review/`): `cargo fmt -- --check`; `cargo clippy
--all-targets -- -D warnings`; `cargo test`; `cargo doc --no-deps`.

**Checks, plugin** (from its folder): those of its `DEVELOPMENT.md`.

## Review focus

1. Several reviewers write notes to one run at the same moment: every line is whole and none
   is lost. (Task 5)
2. A finding's file is `..\..\secret`, `C:\x`, `\\server\x` or holds `&`: nothing outside
   the root is read, and nothing is run. (Tasks 6, 8)
3. A file comes or goes between the person's confirmation and the start: the run is not
   made. (Tasks 4, 5)
4. A run whose reviewer died in the middle of a line, or a middle line is damaged: the first
   is rendered, the second refused, by every command. (Tasks 2, 3)
5. A repository in another letter case, or reached through a link, on Windows: one root, and
   the pane finds the run. (Tasks 4, 8)

---

# Epic 1: the program

### Task 1: try the open question, and lay the ground

**Files:** create `adversarial-review/` (`Cargo.toml`, `src/main.rs`, `src/lib.rs`,
`src/job.rs`, `rustfmt.toml`, `.cargo/config.toml`), `contract/adversarial-review/`.

**Produces:** `adversarial-review tool <name>`: a JSON object on standard input, a JSON value
on standard output; a refusal is one line on standard error, exit 1. `--version`.

- [x] Try live: an agent started by a small workflow loads and calls a plugin's tool. Write
  the outcome into the design. If it cannot, `deep` reviewers go on returning their findings
  to the workflow, and `review_run` gains the action `record`, which takes them at once.
- [x] Try live, for release 2: whether the plugin can start `/adversarial-review` by itself
  in a Claude chat in Zed, as its pane does in a terminal. The person looks at the chat;
  what is found goes into the design.
- [x] `contract/adversarial-review/make.py` runs the Python scripts on made-up runs and
  folders and keeps what they answer: `reports.json` (a run's files and
  their report), `runs.json`, `targets.json`. The cases are those of the
  scripts' self-tests. What it wrote is committed, so that the tests need no Python.
- [x] The crate with its strict lints, and a first test: an unknown tool is refused.

### Task 2: a run's files, and the report

**Files:** `src/run.rs` (reading), `src/report.rs`, `report-template.html` (a copy);
`tests/report.rs`. **Port of** `render_report.py`.

**Produces:** `Run::read(dir) -> Result<Run>`, `report::render(&Run) -> String`.

- [x] Tests: each of `reports/`, to the byte; a half-written last line, one cut inside a
  character, a damaged middle line refused with its number; text that is HTML; `parts` that
  name a file outside the run refused.
- [x] Implement. Escape as Python's `html.escape` does, quotes too.
- [x] By hand: the reports of the runs in this repository, by both programs, are the same.

### Task 3: runs

**Files:** `src/runs.rs`; `tests/runs.rs`. **Port of** `runs.py`.

**Produces:** the tool `review_run` with `action` `list`, `find`, `set`, `verdicts`, `close`,
`reopen`; the tool `review_delete`.

| Action | Takes | Gives |
|---|---|---|
| `list` | `cwd`, `status`: `pending`, `resolved`, `closed`, `unreadable`; all without it | Each run: `id`, `status`, `age_days`, `review`, `asked` (goal, else scope), `findings` (how many stand where) |
| `find` | `cwd`, `run`: a path, a report, a findings file or an ID | The same, with `run`, its folder, and the `report`'s address |
| `set` | `run`, `findings` (IDs), `status`, `resolution` | The run as `list` gives it |
| `verdicts` | `run`, `verdicts` | The same |
| `close` | `run`, `by`, `note` | The same |
| `reopen` | `run` | The same |

- [x] Tests: `runs/`, and each refusal of the self-tests, with nothing written then.
- [x] A file is written whole under another name and then takes its place, so that the pane
  never reads half of one. Line ends stay `\n` on Windows.

### Task 4: what to review

**Files:** `src/target.rs`, `src/target/{marks,git,walk}.rs`, `src/config.rs`;
`tests/target.rs`. **Port of** `target.py`.

**Produces:** the tool `review_target`: `{"action": "measure", "cwd", "code": {"paths",
"exclude", "leave_out": [{"path", "reason"}], "keep"}}`, and `"divide"` with `"parts":
[{"id", "paths"}]` in `code` too. It gives what the scripts print, as an object.

- [x] Tests: `targets/`, with and without git, on all six systems. Paths in answers have `/`.
- [x] On Windows besides: `\` in what is given, another letter case, a drive's own root, a
  name that is no valid text, a link where links may be made.
- [x] Implement. `fnmatch`'s rules for `*`, `?` and `[…]`, which also match `/`.

### Task 5: starting, noting, finishing

**Files:** `src/start.rs`, `src/note.rs`, `src/finish.rs`; `tests/review.rs`. New: the
skill's shell lines (§5, §7) and the reviewers' `cat >>`.

**Produces:**

- Every action takes `cwd`, the session's folder; `run` is a folder, a file in it or an ID.
- `review_run` `start`: `{"change": {"scope": "branch"|"uncommitted", "base", "unit"}}` or
  `{"code": {…}}` with the fields of `divide`, the confirmed `scope` and, for `deep`, how
  many `dimensions`; and `"choices"`: `goal`, `goal_source`, `variant`, `mode`,
  `reviewer_model`, `described` (the scope in words). It gives `run` and `root`; for a
  change also `diff_command`, `stat`, `untracked`; or `run: null` when there is nothing to
  review, with nothing made.
- `review_run` `finish`: `{"run", "failed": [reviewer IDs], "is_failed"}`, the last when
  none finished. It gives `state`, `report` (as a `file://` address), `counts`, `coverage`,
  and the `high` findings' summaries.
- `review_note`: `{"run"}` with one of `"finding": {…}`, `"check": {"name", "covered"}` or
  `"read": {"reviewer", "files"}`.

- [x] Tests of `start`: the files are there in the order the pane relies on, `current` last;
  `.git/info/exclude` gets its two lines once, in a worktree too; the diff command names
  commits and holds no `$(`; it gives the same diff in `sh` and in PowerShell.
- [x] Tests of `note`: 20 writers at once, 400 notes, each by a process of its own, and as many whole
  lines are there; a wrong field is named; an ID that is taken is refused; a run that is not running is
  refused, and so is a folder that is no run.
- [x] Tests of `finish`: no checks and no findings is `failed`; a reviewer that failed is
  marked; the counts are the report's.
- [x] Implement. An append is one write to a file opened for appending, under a lock.

### Task 6: opening a file in an editor

**Files:** `src/editor.rs`; `tests/editor.rs`.

**Produces:** the job `open` (`adversarial-review plugin open`), for the pane alone:
`{"root", "file", "line"}`. It gives the editor's name.

- [x] Tests with a made-up editor: the arguments for Zed, the JetBrains IDEs and VS Code's
  family as `editorArgv` has them today; `[pane].editor`; the places each system installs
  them; a `.cmd` or `.bat` refused with what to configure instead.
- [x] Tests of what is opened: only a file that is there, inside the root after links.

---

# Epic 2: the plugin on the program

### Task 7: Claude's tools

**Files:** create `hooks/program.ts`, `hooks/tools.ts`; modify `hooks/register.tsx`,
`.claude-plugin/plugin.json` (`engines`, version); tests beside them; `integration/`.

- [x] `program.ts` as `ledger-pane`'s: which build, the home folder, a failure in words.
- [x] The four tools, with descriptions that say when each is used, loaded when needed.
- [x] Tests: each action reaches the program with its fields; a refusal comes back as the
  program words it; a computer without a build says so.
- [x] An integration test runs one whole review through the real program, with made-up
  notes.

### Task 8: the pane on Windows

**Files:** `hooks/register.tsx`, `hooks/summary.ts`, `hooks/tree.ts`, and their tests.

- [x] Tests with Windows' paths, by the kinds that `ledger-pane` met: strokes, drive
  letters, `USERPROFILE`, another letter case.
- [x] Deleting and opening go through the program. `rm`, `which` and the editor's search
  leave the pane.
- [x] By keys alone (`docs/windows-support.md`): Tab, Enter and typing.

### Task 9: the skills' text

**Files:** both `SKILL.md`, `path-review.md`, `reviewer-brief.md`,
`deep-review.workflow.js` with its test, the skill's `DESIGN.md` and `TESTING.md`.

- [x] No `python3`, `jq`, heredoc or `$(…)` is left. A test looks for them.
- [x] The brief tells a reviewer to record with `review_note`, as each thing is confirmed.
- [x] The words about what to check stay as they are; the diff shows it.
- [x] The hand-off at the end names the tools, for whoever acts on the findings.

---

# Epic 3: delivery

### Task 10: builds and packing

**Files:** create `.github/workflows/adversarial-review.yml`, the plugin's `package.sh`,
`adversarial-review/{licenses.py,notes.sh,RELEASE.md}`; modify
`ledger-pane/README.md`.

- [x] As `ledger-pane`'s, each a file of its own, with its own paths and tag.
- [x] `ledger-pane`'s README names its own releases, and a release of this one is not marked
  as the latest.
- [x] Six systems pass, and packing refuses a missing build or text.
- No download for each system yet, which the design foresaw: until the terminal app
  (0.9.0) the program does nothing for a person by itself.

### Task 11: live, on a Mac and on Windows

- [x] Ask first for a folder on the Windows computer, and for whether Git for Windows may be
  hidden from a trial, so that Claude has PowerShell alone.
- [x] On each: a review of a change; of existing code with two reviewers; `deep`; resolving,
  closing, deleting; the pane. The repository of the trial has planted faults.
- [x] Findings go into `docs/windows-support.md`.

### Task 12: what people read

- [x] The plugin's README (systems, install, going back to 0.7.1), `../README.md`'s table of
  systems, `DEVELOPMENT.md`.

### Task 13: without Python, and the release

- [x] Ask, then delete the three scripts and `make.py`. The answers they gave stay as cases.
- [x] Ask, then tag; look over the draft; ask, then publish; the marketplace names the zip;
  update from 0.7.1 in a trial configuration, also with Zed's Claude Code; ask, then `main`.

## Not in this plan

- The terminal app and its mockups (release 0.9.0).
- An MCP server for other agents. `email-guard` on Windows.
