# Adversarial Review of Existing Code Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let a person run `/adversarial-review` on chosen files and folders with no diff, from the command line or by picking them in the review pane.

**Architecture:** A new script, `target.py`, turns picks and exclusions into a file list and divides it among reviewers. The skill, brief, deep workflow and report learn a second kind of review, `path`, beside the diff review. The pane then gains a tree that builds the same command a person could type.

**Tech Stack:** Python 3.12+ standard library, Markdown skills, a Claude Code Workflow script, TypeScript with the Claude Code plugin API.

**Spec:** `docs/superpowers/specs/2026-12-22-adversarial-review-path-design.md`

## Global Constraints

- Paths below are relative to `plugins/claude-code/adversarial-review/`; `S/` means `skills/adversarial-review/`.
- Work in the worktree `.claude/worktrees/adversarial-review-path`, branch `worktree-adversarial-review-path`. Run `bd` from the main checkout only.
- Python: standard library only, tabs, 80 columns, strict typing, Google docstrings, tests in `--self-test` as in `runs.py`. No `print` of a traceback for a user's mistake: message on stderr, exit 1.
- A diff review's brief, run directory, finding ids and report stay as they are. The one change is that the scope question lists one changed unit, not two, plus "Existing code at a path".
- Runs written before this change still render, list, close and show in the pane.
- Skills run scripts with `python3 -B` through `${CLAUDE_SKILL_DIR}` or `${CLAUDE_PLUGIN_ROOT}`.
- American spelling. No bead identifiers or plan references in code or docs. Every test says why it matters.
- **No commit until the person has reviewed the whole epic and approved.** Then one commit per task, with no trailers.
- **Nothing merges to `main` until both epics have landed.** Work stays on the branch.

The gate, run from the plugin folder at the end of every task:

```bash
claude plugin validate . && claude plugin test .
npx --yes -p typescript@5.6.3 tsc --noEmit -p .
for s in target runs render_report; do python3 -B skills/adversarial-review/scripts/$s.py --self-test; done
ruff check --line-length 80 --ignore EXE001,TRY004,W191,D206 skills/adversarial-review/scripts
ruff format --check --line-length 80 --config "format.indent-style='tab'" skills/adversarial-review/scripts
npx --yes pyright skills/adversarial-review/scripts
```

`tsc` needs generated types that a new worktree lacks; `DEVELOPMENT.md` gives the way around it. Run the gate once before Task 1 and record any failure that is already there.

## Review Focus

- A file name with a space, quote, `$` or leading dash: reviewed under its exact name, never run or split (Tasks 1, 7).
- A flagged folder nobody decided on: the division is refused, so it cannot vanish silently (Task 2).
- A reviewer that claims to have read files not on its list, or whose last coverage line is cut off: neither raises the count (Task 3).
- A folder link that loops, or a pick reached through a link such as `/tmp`: the listing ends, and paths are still relative to the root (Task 1).
- A selection built, then a file deleted before starting: a clear message and no run directory (Task 5).

---

# Epic 1: The command

### Task 1: Measure a target

**Files:**
- Create: `S/scripts/target.py`
- Modify: `S/config.toml`

**Interfaces:**
- Produces, on the command line:

```
target.py measure --cwd DIR --path P [--path P]... [--exclude P]...
                  [--leave-out P=REASON]... [--keep P]...
```

  `--cwd` is the session's directory, which relative paths start from. `--leave-out` and `--keep` carry the primary agent's decision on a flagged folder. Output is one JSON object:

```json
{"root": "/abs", "is_git": true, "head": "<full hash or empty>", "run_suffix": "f5e4ee9",
 "paths": ["src"], "excluded": [{"path": "src/gen", "by": "person", "reason": "excluded by the person"}],
 "files": [{"path": "src/a.py", "lines": 120}],
 "directories": [{"path": "src", "files": 1, "lines": 120}],
 "total": {"files": 1, "lines": 120},
 "flagged": [{"path": "src/build", "reason": "named build"}],
 "left_out": [{"path": "src/logo.png", "reason": "binary"}]}
```

- Produces, for Task 2: `Selection` (frozen dataclass: `cwd: Path`, `paths`, `excludes`, `keeps: tuple[str, ...]`, `leave_outs: tuple[tuple[str, str], ...]`), `Measurement` (the JSON's fields, typed), `measure(selection: Selection) -> Measurement`, and `TargetError(ValueError)` for every message meant for the person.
- `config.toml` gains:

```toml
[path]
# Folder names that usually hold dependencies, build output or caches. A
# review of existing code flags them for a decision; it does not drop them.
build_folders = ["node_modules", "bower_components", "vendor", "third_party",
	"venv", ".venv", "target", "build", "dist", "out", "bin", "obj",
	"__pycache__", ".gradle", ".next", ".tox", "coverage", "Pods", "DerivedData"]
```

**Rules the tests pin:**
- Root: the git top level of the deepest folder containing every pick; else `--cwd` if it contains every pick; else that deepest folder. All paths are resolved first.
- `run_suffix`: the short head; `nocommit` in a repository without commits; `nogit` otherwise. `head` is empty in the last two.
- Files in a repository: `git ls-files -z --cached --others --exclude-standard`. A picked path that is git-ignored, or for which git lists nothing, is walked on disk instead. Without git, or without the `git` program, everything is walked. A walk skips hidden folders unless picked, and never follows a link to a folder.
- The nearest of pick, exclusion, keep and leave-out decides for a file. The same path both picked and excluded is an error.
- A folder named in `build_folders` and not itself picked, kept, excluded or left out is flagged; its files are in neither `files` nor `total`. If a manifest (`package.json`, `Cargo.toml`, `pom.xml`, `build.gradle`, `build.gradle.kts`, `pyproject.toml`, `go.mod`, `Podfile`) stands beside it, the reason names it: `named target, beside Cargo.toml`.
- `[ignore].paths` and `[path].build_folders` are read with `tomllib` from the four configuration layers in `S/SKILL.md` §3, later layers winning. An ignore entry without wildcards covers that path and all beneath it; one with them is matched by `fnmatch.fnmatchcase` against the whole relative path, where `*` crosses `/` as in git. An entry starting with `:` is an error that names it.
- `left_out` reasons, exactly: `binary` (a NUL in the first 8,000 bytes), `submodule`, `missing from disk`, `link outside the root`, `link to a folder`, `unsupported name` (contains a line break). `.adversarial-review/` is skipped without a mention.
- Lines are newline bytes, plus one for an unterminated last line.

- [ ] **Step 1: Write `_self_test` with these cases**, each in a temporary directory, using real `git init` repositories with `user.name` and `user.email` set by `-c`:

```python
_expect(_paths(measure(pick("src/a.py"))) == ["src/a.py"], ...)          # one file
_expect(_paths(measure(pick("src"))) == ["src/a.py", "src/new.py"], ...) # untracked in, git-ignored out
_expect(_paths(measure(pick("ignored"))) == ["ignored/x.py"], ...)       # the person's own pick wins
_expect(_paths(measure(pick("src", "lib/k/one.py", exclude=["lib/k"]))) ...)  # nearest mark wins
_expect(m.flagged[0].reason == "named target, beside Cargo.toml", ...)
_expect(_paths(measure(pick("."), keep=["target"])) ...)                 # keep brings its files in
_expect(measure(pick("plain/x.py")).run_suffix == "nogit", ...)
```

  Also: a binary, a file deleted but tracked, a submodule entry, a looping folder link, a link outside the root, names `a b.py`, `it's.py`, `$x.py` and `-dash.py`; each of the three root cases; a pick through a symlinked parent; `PATH` without `git`; an ignore entry of each form giving the same result with and without git; and `TargetError` for a missing path, a path both picked and excluded, and a selection that leaves nothing.
- [ ] **Step 2:** Run `python3 -B skills/adversarial-review/scripts/target.py --self-test`. Expected: a failure on the first case.
- [ ] **Step 3:** Implement `measure` and the `measure` command. Pass paths to git after `--` with `GIT_LITERAL_PATHSPECS=1`.
- [ ] **Step 4:** Run it again. Expected: `self-test passed`. Then run the gate.

### Task 2: Divide a target

**Files:** Modify `S/scripts/target.py`.

**Interfaces:**
- Consumes: Task 1's `Selection`, `measure`, `TargetError`.
- Produces:

```
target.py divide <the same selection options> --part P1=src/a --part P1=src/b --part P2=lib [--write RUN_DIR]
```

  Without `--write` it only checks. Both print `{"parts": [{"id": "P1", "files": 12, "lines": 3400}]}`. With it, `RUN_DIR/parts/P1.txt` holds one relative path per line, and `RUN_DIR/scope.txt` every file. Library form: `divide(measurement: Measurement, parts: Mapping[str, tuple[str, ...]]) -> dict[str, tuple[str, ...]]`.

**Rules the tests pin:** ids match `P[1-9][0-9]*`; a part's entry may be a folder or a file, and the nearest entry decides, so `P1=src` with `P2=src/big` is valid; `P1=.` takes everything; an entry matching no file is an error.

- [ ] **Step 1: Write the failing cases**: the nearest-entry split above; a file in no part, with the message `not in any part: lib/c.py`; the same entry in two parts, `in more than one part: src`; an undecided folder, `decide on these first: build`; a check that writes nothing; and written lists whose union equals `scope.txt`.
- [ ] **Step 2:** Run the self-test. Expected: failure.
- [ ] **Step 3:** Implement `divide` and its command. Validate everything before the first write.
- [ ] **Step 4:** Run the self-test and the gate. Expected: pass.

### Task 3: Record and report a path review

**Files:** Modify `S/scripts/render_report.py`, `S/report-template.html` (styles only, if needed), `S/scripts/runs.py`.

**Interfaces:**
- Consumes: `parts/<id>.txt` from Task 2.
- Produces: `run.json` fields `target` (`change` when absent, or `path`), `paths: [str]`, `excluded: [{path, by, reason}]` with `by` one of `person`, `agent`, `config`, and `reviewers: [{id, files, failed?}]`, `files` being `parts/P1.txt`. A `coverage.jsonl` line is `{"reviewer": "P1", "read": ["src/a.py"]}`. With `deep`, reviewer ids are `P1-D1`, and each names its part's list.

**Rules the tests pin:**
- For `path`, the header row `Scope` reads `Existing code at src, tools/cli.py`, and a Coverage section follows the findings. For `change`, neither appears.
- Coverage shows `11 of 12 files read` per reviewer and the unread ones by name, then the exclusions with who and why, then the sentence `Coverage is each reviewer's own account of what it read in full.` A failed reviewer reads `did not finish: its files are unreviewed`.
- Only paths on the reviewer's own list count, once each. A missing `coverage.jsonl` means nothing was read. A half-written last line is dropped; a bad line elsewhere is an error, as for findings.
- `files` must match `parts/P[1-9][0-9]*\.txt`; anything else is an error, since the report would read a path taken from a file.
- An empty `base_commit` drops its row.
- `runs.py` works when `git` is not installed: `output_dir` treats `FileNotFoundError` as "not a repository".

- [ ] **Step 1: Write the failing cases** for each rule above, in both self-tests. Include HTML in a path (`<b>.py`), which must be escaped, and a run without any new field, whose page must equal the one rendered before this task (keep the expected HTML's Scope and Base commit rows as literals).
- [ ] **Step 2:** Run both self-tests. Expected: failure.
- [ ] **Step 3:** Implement. Add `Coverage` (frozen dataclass: `reviewer: str`, `read: tuple[str, ...]`) and `parse_coverage(text: str) -> tuple[Coverage, ...]` beside `parse_checks`; `render_run` reads the lists and passes them to `render`.
- [ ] **Step 4:** Run the gate. Expected: pass.

### Task 4: Brief and deep workflow for existing code

**Files:**
- Modify: `S/reviewer-brief.md`, `S/deep-review.workflow.js`
- Create: `S/scripts/deep_review_test.mjs`

**Interfaces:**
- Produces, in the brief: shared text with `{{UNDER_REVIEW}}`, `{{WHAT_GOVERNS_TITLE}}`, `{{CHECKS}}` and `{{COVERAGE_SECTION}}` in place of the change-specific passages. Below the end marker stand the source texts, headed `## Change: under review`, `## Path: under review`, `## Change: checks`, `## Path: checks`, `## Path: coverage`, `## Change: wovenspec` and `## Path: wovenspec`.
- For a path review the filled brief is saved once as `RUN_DIR/brief.md`, and each reviewer's prompt is only:

```
Read {{RUN_DIR}}/brief.md and follow it. You are reviewer {{ID}} of {{COUNT}}.
Your files are listed in {{RUN_DIR}}/parts/{{PART}}.txt, one per line, relative to {{ROOT}}.
{{ID_RULE}}
```

  `ID_RULE` is empty for one reviewer, and `Number your findings P2-F1, P2-F2, ...` in a split.
- Workflow args: `parts: [{id, brief}]` (optional; `brief` is the prompt above) and `isGit: boolean` (optional, default true). Without `parts`, `brief` is used as today. Reviewers are every part with every dimension. Finding prefixes are `D1` without parts or with one, `P1-D1` with several; the coverage id is always `P1-D1` when `parts` is given. `failedDimensions` stays, and `failedReviewers: [string]` is added.

**What the path texts must say:**
- The code is existing code, reviewed as it stands; it may not have changed recently, and there is no diff.
- Read every file on your list in full. Read anything else under the root that helps.
- Report a defect only in the target, or in how the target and other code work together. In a split, only when it belongs to a file on your list: for a defect between two files, the one that needs to change, or yours if that one is outside the target.
- The five checks, reworded: `test-gaps` is behavior no test pins; `public-interface` is a contract that callers rely on and the code breaks, or that is ambiguous enough to be misused.
- Append to `coverage.jsonl` after each file or small group read in full, never ahead of reading. A file only skimmed is not recorded.
- Without git: say so, and give no git command.

- [ ] **Step 1:** Fill the present brief for a sample diff review and save it in the scratchpad as the reference.
- [ ] **Step 2: Write `deep_review_test.mjs`**, which loads the workflow with stub `agent`, `pipeline`, `parallel` and `log`, and asserts: without `parts`, prompts equal those of the present script; two parts and two dimensions start four reviewers with prefixes `P1-D1` to `P2-D2`; one part keeps `D1`; `isGit: false` leaves the words "git repository" out of the verifier's prompt; a reviewer returning null appears in `failedReviewers` as `P2-D1`.
- [ ] **Step 3:** Run `node skills/adversarial-review/scripts/deep_review_test.mjs`. Expected: failure.
- [ ] **Step 4:** Restructure the brief, write the path texts and change the workflow.
- [ ] **Step 5:** Run the test. Expected: pass. Fill the new brief for the same sample diff review. Expected: `diff` against the reference prints nothing.

### Task 5: The skill, end to end

**Files:** Modify `S/SKILL.md`, `skills/adversarial-review-resolve/SKILL.md`, `S/DESIGN.md`, `S/README.md`, `S/TESTING.md`, `README.md`, `DEVELOPMENT.md` (add the two new checks), `.claude-plugin/plugin.json` (`0.6.0`).

**Interfaces:** Consumes every command and field above. Produces the argument form the pane builds: `--path P` and `--exclude P`, repeatable, POSIX shell quoting, plus `deep`.

**What `SKILL.md` must say, in run order:**
1. **Arguments.** Read them with shell quoting rules. `--exclude` without `--path` stops with the usage line. Always pass paths to scripts individually quoted.
2. **Preflight.** With no repository, a run without `--path` asks only for the path. Look for closed runs under the root `target.py` reports.
3. **Scope question** without `--path`: branch, uncommitted, the most-changed unit, "Existing code at a path". Picking the last without a path asks once in chat.
4. **Measure**, then settle `flagged`: the design's guidance on build and dependency folders, word for word. Rerun with `--leave-out` and `--keep` until none is left. Ask the person when unsure.
5. **Decide on reviewers** by the design's four guidelines, from counts and names only, never opening the code. Check with `divide`.
6. **Questions** in one `AskUserQuestion` call: goal, reviewer model, verifier model for `deep`, and the confirmation with the facts the design lists and the choices Start the review, Change the selection, Cancel. "Change" launches nothing and says the pane still holds the selection. `ask = false` states the facts and proceeds.
7. **Create the run** only now: the id is the timestamp plus `run_suffix`; skip the git exclude without git; `divide --write`; also create an empty `coverage.jsonl`; write `run.json` with the new fields. If anything has disappeared since measuring, remove the new run directory, say so and stop.
8. **Launch** all reviewers in one message with the chosen model. Finish only when every one has returned.
9. **Finish.** A reviewer that failed gets `failed: true`; the run is `failed` only if all did. The closing message gives the unread count and names unreviewed parts. If the session's directory is not under the root, it says the pane cannot show the run.

The resolve skill says that an empty `base_commit` means there is no commit to compare with, so read the files as they are.

- [ ] **Step 1:** Write the skill and documentation changes. Bring `DESIGN.md` into line with the spec in its own structure, as the durable description.
- [ ] **Step 2:** Walk the skill text by hand for `--path 'a b' --exclude 'a b/gen' deep`, running each script command as written. Expected: every placeholder has a source.
- [ ] **Step 3:** Run the gate.
- [ ] **Step 4: By use**, in a session that loads this worktree's plugin with the installed copy disabled. The person types the commands, since only a person can start this skill: one file; a small folder; a folder split in two; a plain folder outside git; `deep` on a small folder; then a diff review. Use a cheap model. Check the confirmation, coverage and closing message each time. Record the results in `TESTING.md`, including what was not tried.

---

# Epic 2: The pane picker

### Task 6: Trial of starting the skill from a plugin

**Files:** none kept; build in the scratchpad.

- [ ] **Step 1:** Make a throwaway plugin with a skill marked `disable-model-invocation: true` that repeats its `$ARGUMENTS`, and a pane holding two buttons and 60 rows of buttons. One button calls `$.command.run({ command, args })`, the other `$.prompt.fill({ text })`.
- [ ] **Step 2:** The person loads it with `claude --plugin-dir` and reports: does the first button start the skill with its arguments intact, `'a b'` included? Does it need the plugin's prefixed name? Does an `AskUserQuestion` from the skill take the keyboard while the pane is open? Does the pane scroll through 60 rows, and does the focus follow?
- [ ] **Step 3:** Write the answers into the spec's "To prove first" paragraph and into Tasks 7 and 8 before building them. If the skill cannot be started, Start fills the prompt box. If the pane does not scroll, Task 8 pages with `n` and `p`.

### Task 7: The tree's logic

**Files:** Create `hooks/tree.ts`, `hooks/tree.test.ts`. Modify `hooks/summary.ts`, `hooks/summary.test.ts`, `types/index.d.ts`.

**Interfaces:**
- Produces:

```ts
export type Mark = 'picked' | 'excluded'
export type Marks = Record<string, Mark>            // keys relative to the root; '' is the root
export type Entry = { path: string; isFolder: boolean; note: string }
export type Row = { entry: Entry; depth: number; isOpen: boolean; own: Mark | null; effective: Mark | null }
export function cycleMark(marks: Marks, path: string): Marks
export function effectiveMark(marks: Marks, path: string): Mark | null
export function treeRows(listing: Record<string, Entry[]>, open: string[], marks: Marks): Row[]
export function markCounts(marks: Marks): { picked: number; excluded: number }
export function reviewArgs(marks: Marks, deep: boolean, root: string, cwd: string): { args: string } | { refusal: string }
export function parseBuildFolders(toml: string): string[] | null
export function offersNewReview(view: RunView | null): boolean
```

- `RunView` gains `target: string`, from `run.json`, `change` when absent.

- [ ] **Step 1: Write the failing tests**

```ts
// unset, picked, excluded, unset
expect(cycleMark({}, 'src')).toEqual({ src: 'picked' })
expect(cycleMark({ src: 'picked' }, 'src')).toEqual({ src: 'excluded' })
expect(cycleMark({ src: 'excluded' }, 'src')).toEqual({})
expect(effectiveMark({ src: 'picked', 'src/gen': 'excluded' }, 'src/gen/a.ts')).toBe('excluded')
expect(effectiveMark({ src: 'picked' }, 'srcs/a.ts')).toBe(null)
expect(reviewArgs({ src: 'picked', 'src/gen': 'excluded' }, true, '/r', '/r')).toEqual({ args: '--path src --exclude src/gen deep' })
expect(reviewArgs({ "it's a": 'picked' }, false, '/r', '/r')).toEqual({ args: `--path 'it'\\''s a'` })
expect(reviewArgs({ '-x': 'picked' }, false, '/r', '/r')).toEqual({ args: '--path ./-x' })
expect(reviewArgs({ lib: 'picked' }, false, '/r', '/r/src')).toEqual({ args: '--path ../lib' })
expect(reviewArgs({ '': 'picked' }, false, '/r', '/r')).toEqual({ args: '--path .' })
expect(reviewArgs({ src: 'excluded' }, false, '/r', '/r')).toEqual({ refusal: 'Pick at least one file or folder.' })
```

  Also: an exclusion outside every pick is left out of the arguments, while every pick is sent; a path with a backtick or control character is refused by name, since skill text can run commands written in backticks; `treeRows` shows children only of open folders, folders first, then by name; `parseBuildFolders` reads a list over several lines; `offersNewReview` is true for null, `complete` and `failed`, false for `running`.
- [ ] **Step 2:** Run `claude plugin test .`. Expected: failure.
- [ ] **Step 3:** Implement. Everything here is pure; reading disk belongs to `register.tsx`.
- [ ] **Step 4:** Run the gate. Expected: pass.

### Task 8: The new-review screen

**Files:** Modify `hooks/register.tsx`, `types/index.d.ts`, `README.md`, `S/DESIGN.md` §8, `S/TESTING.md`, `.claude-plugin/plugin.json` (`0.7.0`).

**Interfaces:** Consumes Task 7's functions and Task 6's answers. Adds one state key, `builder: { step: 'closed' | 'choose' | 'tree'; marks: Marks; open: string[]; listing: Record<string, Entry[]>; deep: boolean }`.

**Changed after review:** the types in `types/index.d.ts` and the behavior in `S/DESIGN.md` §8.1 supersede the shapes and keys below where they differ.

**Trial results (Task 6):** `$.command.run` starts the skill, arguments intact, under its full name `adversarial-review:adversarial-review`. Questions work with the pane open. The pane scrolls by itself, so every row is drawn and there is no paging.

**Behavior:**
- With no runs, the pane opens on the choice between Changes and Existing code. With an ended run on screen, `w: new review` opens it, and `w` again returns to the run. Neither shows while a run is active.
- Changes runs `/adversarial-review` with no arguments. Existing code opens the tree at the git top level, or the session's directory without one.
- A row is a button that cycles its mark; a folder has a second button that opens it. A folder is read with `$.fs.list` when opened. Notes: `likely dependencies or build output` for names from the configuration layers, `git-ignored` from `git check-ignore -z --stdin`. `.git` and `.adversarial-review` are not shown.
- `s` starts, `e` edits the command, `d` toggles deep, `c` clears. The findings keys are off while the builder shows.
- `e` with a draft in the box leaves it alone and says `Your prompt has a draft; send or clear it first.` A fill the engine refuses says `The prompt box is busy; try again.`
- Marks stay until `c`, or until a run appears that was not there when the review was started and whose `target` is `path`. The pane then shows that run.
- A folder that cannot be read shows a note on its row, and the rest of the tree still works.

- [ ] **Step 1:** Implement the state, handlers and screen. `$` goes only to top-level functions, which the validator enforces.
- [ ] **Step 2:** Run the gate. Expected: pass.
- [ ] **Step 3: By use**, with the person: the pane in a project with no runs; pick, exclude, start, answer the questions, and watch the pane switch to the run; "Change the selection" and find the marks intact; edit the command with and without a draft; a project outside git; a narrow pane; the existing findings keys afterward.
- [ ] **Step 4:** Update the documents, and record in `TESTING.md` what was seen and what was not tried.
