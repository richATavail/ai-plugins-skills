# Reviewing existing code

How to run `/adversarial-review` on chosen files and folders instead of a
change. `SKILL.md` sends you here when `--path` is given, or when the person
picks "Existing code at a path". Do these steps in place of its §2 item 1 and
§4 to §6b; everything else there still applies, with the root from step 1 as
`ROOT`.

You are still the coordinator. You see paths and counts, never the code: do not
open a file under review, for sizing or for anything else.

`TARGET` stands for `python3 -B ${CLAUDE_SKILL_DIR}/scripts/target.py`. Give it
every path as its own argument in single quotes, with `'\''` for a quote inside
it, so that no character in a name is read by the shell. Write a path that
starts with a dash as `./-name`.

## 1. Measure

```bash
TARGET measure --cwd '<session directory>' --path '<path>' ... --exclude '<path>' ...
```

If it fails, show its message and stop; nothing has been created. Otherwise it
prints the root, the files with line counts, totals by folder, the folders
still to be decided (`flagged`), what was left out and why, and what is skipped
because git ignores it (`git_ignored`, a whole folder being one entry). Lists
stop at 400 entries: when `files_listed`, `left_out_listed` or
`git_ignored_listed` is below its total, go by the totals and folders, which are
always complete.

The root is where the run is written and the widest folder reviewers may read.
Name it to the person. Then do §2 items 2 to 4 and §3 of `SKILL.md` with it,
passing `--root '<root>'` to `runs.py list` and `runs.py delete`.

## 2. Leave out dependencies and build output

Reviewing them wastes the review on code nobody here wrote. `flagged` lists
likely ones by name; it is a hint, since `build` or `target` can hold source.
Look at the other folders in the list too: generated code can have any name.

- Leave out dependencies, build output, caches and generated code. Judge from
  the folder's name, the manifest beside it and the names of the files in it
  (`ls`, not the contents).
- If that does not settle it, ask the person. Do not guess.
- A folder tracked in git can still be a dependency: vendored code often is.
- What the person picked with `--path` is reviewed, even if it looks generated
  or git ignores it.

Decide on every flagged folder by running `measure` again with, for each,
`--leave-out '<path>=<reason>'` or `--keep '<path>'`; these paths are relative
to the root. Repeat until `flagged` is empty. Every later `TARGET` command takes
the same options. The ones left out are named in the confirmation and the
report.

## 3. Decide on the reviewers

From the counts and names alone:

- Use one reviewer when it can read every file in full with room left to follow
  callers and tests.
- Otherwise split along folder or module lines, keeping closely related files
  together, in as few parts as will do.
- A single file is never split.
- With `deep`, every part gets a reviewer per dimension, so split only when the
  target needs it.

Check the division, even for one part. A part's paths are relative to the root,
and the nearest one decides, so `P1=src` with `P2=src/big` is a valid split:

```bash
TARGET divide <the options of step 2> --part 'P1=<path>' --part 'P1=<path>' --part 'P2=<path>'
```

It refuses a division that drops a file or gives it to two parts. Fix the
division, not the scope, until it passes. Keep the `scope` it prints: step 5
uses it to make sure that what is reviewed is what the person confirmed.

## 4. Ask and confirm

One `AskUserQuestion` call, with the goal, reviewer model and verifier model
questions of `SKILL.md` §4 where they still apply, and last:

**Confirm**: the question text holds the facts, one to a line, since the person
may see nothing else: what was picked; what is excluded, by whom and why; every whole
folder in `left_out` (hidden, a link, a submodule or another repository) by name
and reason, and the files there as a count with reasons; what git ignores, when
`git_ignored` has entries; the files and lines; how many reviewers, and which
folders each takes. Give what git ignores a line of its own, with the first few
entries as listed and a count of the rest from `git_ignored_total`: "Skipped
because git ignores them: node_modules/, dist/ and 3 more. Pick one with --path
to review it." Keep an entry's "except what was picked in it" where it has one.
For `deep` add `then <ceil(findings /
verifier_batch)> verifiers once findings exist`. The options:

- **Start the review**
- **Change the selection**: launch nothing. Say that they can tell you in chat
  what to change, and you start again at step 1 with it; or, if they made the
  selection in the pane (`/review-pane`), that it is still there to change and
  start again. Then end the turn.
- **Cancel**: stop. Nothing has been created.

When `defaults.ask` is `false`, state the same facts and go on.

## 5. Create the run

As in `SKILL.md` §5, with these differences, and in this order: make the run
directory and its empty files, write the file lists, then `run.json`, and only
then `current`.

- `RUN_ID` is the timestamp, a dash and the `run_suffix` that `measure` printed.
- Create an empty `coverage.jsonl` beside the other two files.
- Skip the `info/exclude` lines when `is_git` is false.
- There is no diff command. Instead write the file lists, with the same options
  as the check that passed:

  ```bash
  TARGET divide <the options of step 2> --part ... --scope <scope> --write "$RUN_DIR"
  ```

  It refuses if a file has come or gone since the check. Then remove the run
  directory you just made, show the message, and go back to step 1.

`run.json` has the fields of §5 and these. `scope` is one line naming the
picks, `base_commit` is `head` from `measure` (an empty string without one), and
`paths` and `excluded` are copied from `measure`:

```json
{"target": "path", "paths": ["src"],
 "excluded": [{"path": "src/gen", "by": "person", "reason": "..."}],
 "reviewers": [{"id": "P1", "files": "parts/P1.txt"}]}
```

With `deep`, `reviewers` has one entry for every part and dimension: `P1-D1`,
`P1-D2` and so on, `D1` being the first dimension run. Each names its part's
list. `divide` also wrote `scope.txt`, `left_out.jsonl` and
`git_ignored.jsonl`, which the report reads; leave them as they are.

## 6. Launch

Fill the brief as `SKILL.md` §6 says, from the `Path:` sections of
`reviewer-brief.md`, and write it to `$RUN_DIR/brief.md`:

| Placeholder | Value |
|---|---|
| `{{SUBJECT}}` | `code` |
| `{{UNDER_REVIEW}}` | `# Path: UNDER_REVIEW` |
| `{{REPOSITORY_NOTE}}` | `# Path: REPOSITORY_NOTE in a git repository`, or `... elsewhere` when `is_git` is false |
| `{{SCOPE}}` | one sentence naming the picks and exclusions, and the totals |
| `{{CHECKS}}` | `# Path: CHECKS` |
| `{{COVERAGE_SECTION}}` | `# Path: COVERAGE_SECTION`, with a blank line before and after |
| `{{WOVENSPEC_SECTION}}` | for the wovenspec variant, `# Change and Path: WOVENSPEC_SECTION` and then `# Path: added to WOVENSPEC_SECTION` |

The rest are as in §6. Check that no `{{` is left in the file.

**Base review.** One `Agent` call for each part, all in one message, each as in
§6 (`general-purpose`, the chosen `agent_model`). The prompt is
`# Path: REVIEWER_PROMPT`, filled, and nothing else. `{{PART}}` is `P1`, `P2`
and so on. `{{ID_RULE}}` is empty for one part; for several it is: "Number your
findings P1-F1, P1-F2, ... so they cannot collide with the other reviewers'."

**`deep`.** The `Workflow` call of §6b, with `parts` in place of `brief`, and
the dimensions' focus taken from `# Path: CHECKS`:

```json
{"runDir": "...", "repoRoot": "<root>", "parts": ["P1", "P2"], "isGit": true,
 "dimensions": [{"name": "...", "focus": "..."}], "reviewerModel": "...", "verifierModel": "...", "verifierBatch": 1}
```

Then tell the person as §6 does. If the session's directory is not the root or
inside it, add that the pane cannot show this run, and give the run directory.

## 7. Finish

Wait until every reviewer has returned: finishing on the first would report the
others' files as unread. Then follow `SKILL.md` §7, with these differences:

- A reviewer that failed, or is named in the workflow's `failedReviewers`, gets
  `"failed": true` in `run.json`. The run is `failed` only if all of them did.
- `render_report.py` also prints `coverage: N of M files read in full`. Give
  that line in the closing message. When files were not read, say so plainly,
  and name the parts of any reviewer that failed as unreviewed.
- Say that this was a review of existing code, and name the paths.
