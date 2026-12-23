# Adversarial review of existing code at a path

Status: approved 2026-12-22. The command is built; the pane picker is not. It extends
`plugins/claude-code/adversarial-review/skills/adversarial-review/DESIGN.md`,
which stays the authority for everything not mentioned here.

## Intent

`/adversarial-review` reviews only changes: every scope is a diff, and an empty
diff stops the run. A person should also be able to point it at a file or
directory and have the code there reviewed as it stands, changed or not.

## Goals

- Review chosen files and directories with no diff, branch or edit needed.
- The person can pick several targets and exclude folders or files within them.
- Build output and dependencies are left out on purpose, and visibly.
- A review can be built and started from the pane, with the transcript asking the
  remaining questions and confirming the selection.
- Work on code that is not in a git repository, or where git is not installed.
- Reviewers read anywhere under the review's root for context, while the findings
  stay about the target.
- The primary agent sizes the target and decides whether one reviewer or
  several should read it.
- The report shows which files were not read.

## Non-goals

- Diff reviews without git: a diff needs a repository, so those still do.
- A change to what a diff review tells its reviewer or how it runs.
- Fixing findings.

**It has failed if** a partly read directory is reported as clean, or if
reviewers wander off and report defects unrelated to the target.

## Approaches

1. **Extend the command with `--path` (chosen).** One set of run, report, pane
   and resolve steps serves both kinds of review. The cost is a second wording
   for part of the brief.
2. **A separate skill.** Simpler to read alone, but it copies the run
   lifecycle and reporting rules, and the copies would drift.
3. **Diff against git's empty tree.** The fewest edits, but it presents old
   code as a new change, and the reviewer would judge it as one.

For large targets, a fixed size limit and a single reviewer with partial
coverage were also considered. The person chose to have the primary agent
decide from the measured size.

For starting a review from the pane, three ways were considered: filling the
prompt with the full command, running it at once, and saving the selection to a
file. The person chose to combine the first two. A saved selection was dropped
because it hides what will be reviewed and an old one could be reused.

## Invocation

```
/adversarial-review --path <file or directory>... [--exclude <file or directory>...] [--goal "<text>" | --goal-from <id>] [--no-wovenspec] [deep]
```

`--path` and `--exclude` may each be given several times. `--exclude` needs at
least one `--path`. When a path is under both, the more specific one wins, so a
file can be picked from an excluded folder. `--path` skips the scope question. A
relative path is taken from the session's
directory. The run stops with a message, before a run directory is made, when
a path is missing, when the same path is both picked and excluded, or when
nothing reviewable is left.

Without `--path`, the scope question gains "Existing code at a path", and the
skill asks for the path if it is picked. The question holds four options, so it
lists one changed unit instead of two. A path typed under "Other" still means
the changes within that path, as today. Outside a git repository there is
nothing to diff, so the skill asks only for the path.

## The root, with and without git

Every run has a root: the folder reviewers may read for context, that finding
paths are relative to, and that holds `.adversarial-review/`. For a path review
it comes from the target, in this order:

1. The git repository that contains every target.
2. Otherwise the session's directory, if every target is inside it.
3. Otherwise the deepest folder that contains every target.

The skill names the root before it starts. The pane looks upward from the
session's directory, so in the third case, or for a target in another
repository, it does not show the run; the skill says so and gives the report's
path.

Without git:

- The run id ends in `nogit` instead of a commit, a form the pane and the
  scripts already accept.
- `base_commit` is empty and the report omits that row. The resolve skill
  checks findings against the files as they now are.
- The step that adds the output folder to git's local exclude is skipped.
- The brief says there is no repository and gives no git commands.
- Configuration, governing documents and `--goal-from` work as they do now,
  looked up from the root.

## Sizing the target

A new script, `scripts/target.py`, uses only Python's standard library, plus
git for the file list when the target is in a repository. It does not depend on
platform tools. It has
two jobs:

- **Measure**: print each file in scope with its line count, totals by
  directory, and an overall total. It also names what it left out and why.
- **Divide**: given named parts, each a list of files or directories, write one
  file list per part into the run directory, once the person has confirmed. It
  can check a division without writing it. It refuses if any file is in no
  part or in more than one, so a split cannot silently drop a file.

Files are taken as they are on disk. In a repository, the scope is the tracked
files and the untracked files that are not git-ignored. Without git, it is every
file under the targets except hidden folders; a `.gitignore` is not interpreted.

### Build and dependency folders

The skill tells the primary agent to leave these out on purpose. The script
helps by flagging likely ones, by name (`node_modules`, `venv`, `target`,
`build`, `dist`, `vendor` and similar, from a list in `config.toml` that the pane
also reads) and by the manifest beside them, without
counting their lines. It does not remove them: `build` or `target` can hold
source. The skill's guidance is:

- Leave out dependencies, build output, caches and generated code. Judge from
  the folder's name, the manifest beside it and the file names in it.
- If that does not settle it, ask the person. Do not guess.
- Tracked folders are flagged too, since vendored code is often committed.
- The person's own choice wins. A folder they named with `--path` is reviewed
  even if it looks generated or is git-ignored.
- Name every folder left out, with the reason, before launching and in the
  report.

Always left out are `[ignore].paths`, which must match the same files with and
without git, binary files, submodules, tracked files missing from disk, links
that lead outside the root, and `.adversarial-review/` itself.

## Deciding on reviewers

The primary agent chooses from the script's output alone. It does not open the
code, which keeps it independent of the review. The skill gives guidance, not a
threshold:

- Use one reviewer when it can read every file in full with room left to
  follow callers and tests.
- Otherwise split along directory or module lines, keeping closely related
  files together, in as few parts as will do.
- A single file is never split.
- With `deep`, each part gets a reviewer per dimension, so split only when the
  target needs it.

The skill measures the target and checks a division before it asks its questions, so that one set of
questions in the transcript covers what is left: the goal, the reviewer model,
the verifier model for `deep`, and a confirmation. An argument still skips the
question it answers. The confirmation states the picks, the exclusions with
their reasons, the files and lines, and the number of reviewers with how the
files are divided; for `deep` it adds the verifier formula. Its choices are:

- **Start the review.**
- **Change the selection.** Nothing is launched. The person changes it in the
  pane, which still holds it, or says in the transcript what to change.
- **Cancel.**

Every path review is confirmed, however it was started. With `ask = false` the
same facts are stated and the review proceeds.

All reviewers in a run use the one reviewer model chosen for the run. A split
never changes the model.

## Building a review in the pane

`/review-pane` offers a new review whenever no run is active: as its opening
screen when there are no runs, and on a key when the run on screen has ended.
While a run is active it is not offered. The first choice is:

- **Changes**: runs `/adversarial-review` as it is today, and the transcript
  asks for the scope.
- **Existing code**: opens the project tree.

```
Choose what to review          2 picked · 1 excluded
 [+] ▾ src/
 [-]     generated/
 [ ] ▸ docs/
 [ ] ▸ node_modules/           likely dependencies
 [ ] ▾ tools/
 [+]     cli.py

 s: start   e: edit command   d: deep off   c: clear
```

- Enter on a row cycles it through picked, excluded and unset; `o`, or a separate
  button, opens and closes the folder. Anything inside a marked folder follows it
  unless marked differently, the same rule as the command's.
- The tree starts at the root for the session's directory, reads a folder when
  it is opened, and scrolls when it is longer than the pane.
- Likely build and dependency folders, git-ignored entries and repositories
  inside the project are labeled, not hidden. Picking a folder above them does
  not mark them; each can be picked itself.
- **Start** runs the full command, as if typed. The transcript then asks its
  questions and confirms.
- **Edit command** puts the same command in the prompt box, for the person to
  add a goal or change a path before sending. A draft already in the box is
  kept, and the pane says why it did not write.
- The selection is kept until its review is launched or the person clears it,
  so "Change the selection" returns to it. It is not saved to disk.
- When the run starts, the pane shows it, as it does for any run.

The pane never decides what is reviewed: it only builds a command that could
have been typed. Paths are quoted so that spaces and shell characters survive.

**What a trial showed** (2026-12-22, a throwaway plugin). A pane can run a skill
that only a person may start: the command appears in the transcript as if typed,
its quoted arguments arrive unchanged, and a question the skill asks can be
answered with the pane open. A pane scrolls through 60 rows by arrow keys and
mouse wheel, so the tree needs no paging. Claude Code lists the skill by its full
name only, so the pane uses that: `/adversarial-review:adversarial-review`.

## What a reviewer is told

The brief's reporting rules are shared. The parts that speak of a change get a
second wording for path reviews:

- **The code under review** replaces "The change": the target, the reviewer's
  own file list, and the whole target's list. There is no diff command.
- **What to check** keeps the five dimension names, worded for existing code.
  For example, `test-gaps` is behavior no test pins, not behavior the change
  adds.
- **The wovenspec section** speaks of the items in the target instead of
  changed items.

Rules added for path reviews:

- Read anything under the root that helps: callers, callees, tests,
  documents.
- Report a defect only if it is in the target, or in how the target and other
  code work together. Leave out unrelated defects elsewhere.
- In a split review, report a defect only if it belongs to a file on your own
  list. For a defect between two files, that is the file that needs to change.
  If that file is outside the target, the reviewer whose file it interacts with
  reports it.

## Records and report

`run.json` gains:

| Field | Meaning |
|---|---|
| `target` | `change` or `path`. Absent in older runs, which means `change`. |
| `paths` | The targets, relative to the root; path reviews only. |
| `excluded` | One `{path, by, reason}` per exclusion, `by` being `person`, `agent` or `config`; path reviews only. |
| `reviewers` | One `{id, files}` per reviewer, `files` naming its list in the run directory, and `failed: true` when it did not return; path reviews only. |

`base_commit` is `HEAD` for a path review in a repository, and empty without
one. It records where the tree stood; uncommitted edits are reviewed too.

Beside the parts' lists, `scope.txt` holds every file of the target, and
`left_out.jsonl` one `{path, reason}` for each file or folder that could not be
reviewed. The script writes them, and only if the files are still the ones the
person confirmed.

A new `coverage.jsonl` holds the files each reviewer read in full, appended as
it goes: `{"reviewer": "P1", "read": ["src/a.py"]}`. The report compares it
with the whole scope, so a reviewer that dies, or was never started, leaves its
files marked as not read. Coverage is the reviewer's own account, and the report says so.

In a split review, finding ids carry the part: `P1-F1`, or `P1-D2-F1` with
`deep`. Unsplit reviews keep today's ids.

The report's header says "Existing code at" and the targets. A Coverage section
gives files read out of files assigned, lists those not read, by reviewer, and
lists what was excluded, by whom and why, and what could not be reviewed. The
closing message repeats that count.

If some reviewers fail, the run completes with the results of the others, and
the failed parts are named as unreviewed. If all fail, the run is `failed`.

Diff reviews get none of these sections, and older runs still render.

## What changes

| File | Change |
|---|---|
| `SKILL.md` | `--path`, the root, running without git, the scope option, leaving out build and dependency folders, sizing, splitting, launching and finishing several reviewers |
| `reviewer-brief.md` | The path wording beside the change wording |
| `scripts/target.py` | New: measure and divide, with `--self-test` |
| `scripts/render_report.py` | The new fields, coverage and header |
| `scripts/runs.py` | Work when git is not installed; today it stops with an error |
| `config.toml` | The list of likely build and dependency folder names |
| `hooks/tree.ts` and its tests (new), `hooks/register.tsx`, `hooks/summary.ts` and its tests, `types/index.d.ts` | The new-review screen, the tree and the command it builds |
| `deep-review.workflow.js` | Reviewers per part and dimension; verifiers no longer told that the root is a git repository when it is not |
| Resolve skill | Handle a run with no base commit |
| `DESIGN.md`, `TESTING.md`, both READMEs, `plugin.json` | Documentation and a version bump |

From reading the code, the pane should accept the new run records unchanged;
tests are to confirm it, with and without git.

## Order of work

1. **The command**: everything except the pane picker. Useful on its own.
2. **The pane picker**: the trial above, then the new-review screen and tree.

## Testing

- `target.py --self-test`: a file, a directory, untracked, ignored, binary and
  missing files, several targets, nested picks and exclusions, flagged folders,
  an empty target, a plain folder, git not installed, each of the
  three root cases, and a division that omits or repeats a file.
- `render_report.py --self-test`: full and partial coverage, a reviewer with no
  coverage lines, an empty base commit, and an older run with none of the new fields.
- `runs.py --self-test`: listing and closing a run with git not installed.
- `claude plugin test`: marking and inheritance in the tree, the command built
  from a selection (spaces and quotes included), and when a new review is offered.
- By use: start, edit and change a selection from the pane; one file, a small directory, a split directory, a plain folder outside
  git, and `deep`, plus a
  diff review to confirm that it behaves as before.

## Calls made while writing

These were not discussed, and are open to correction:

- The more specific of a pick and an exclusion wins.
- Every path review is confirmed in the transcript, not only those from the pane.
- `deep` is a toggle in the pane; the goal and models are asked in the transcript.
- The script flags build and dependency folders; the primary agent decides.
- Without git, how the root is chosen.
- The scope question lists one changed unit instead of two.
- Coverage comes from files recorded as read, not from files a reviewer admits
  to skipping.
- One brief file with two wordings, so the reporting rules exist once.

## Left to the builder

The script's exact arguments and output format, and the wording of the brief.
