# Reviewing existing code

How to run `/adversarial-review` on chosen files and folders instead of a
change. `SKILL.md` sends you here when `--path` is given, or when the person
picks "Existing code at a path". Do these steps in place of its §2 item 1 and
§4 to §6b; everything else there still applies, with the root from step 1 as
`ROOT`.

You are still the coordinator. You see paths and counts, never the code: do not
open a file under review, for sizing or for anything else.

## 1. Measure

`review_target`, with every path exactly as it was given. Paths start from the folder
the session started in, wherever a shell has gone since; give no `cwd` with them.

```json
{"action": "measure", "code": {"paths": ["src"], "exclude": ["src/gen"]}}
```

If it refuses, show its message and stop; nothing has been created. Otherwise it
gives the root, the files with line counts, totals by folder, the folders
still to be decided (`flagged`), what was left out and why, and what is skipped
because git ignores it (`git_ignored`, a whole folder being one entry). Lists
stop at 400 entries: when `files_listed`, `left_out_listed` or
`git_ignored_listed` is below its total, go by the totals and folders, which are
always complete.

The root is where the run is written and the widest folder reviewers may read.
Name it to the person. Then do §2 items 2 to 4 and §3 of `SKILL.md` with it,
giving the root as `cwd` to `review_run` and `review_delete` **there only**: in every call
with a `code`, a `cwd` would have the person's paths start from another folder.

## 2. Leave out dependencies and build output

Reviewing them wastes the review on code nobody here wrote. `flagged` lists
likely ones by name; it is a hint, since `build` or `target` can hold source.
Look at the other folders in the list too: generated code can have any name.

- Leave out dependencies, build output, caches and generated code. Judge from
  the folder's name, the manifest beside it and the names of the files in it
  (not the contents).
- If that does not settle it, ask the person. Do not guess.
- A folder tracked in git can still be a dependency: vendored code often is.
- What the person picked with `--path` is reviewed, even if it looks generated
  or git ignores it.

Decide on every flagged folder by measuring again with each one in `code`, either
in `leave_out`, as `{"path": "<path>", "reason": "<why>"}`, or in `keep`; these
paths are relative to the root. Repeat until `flagged` is empty. Every later step
takes the same `code`. The ones left out are named in the confirmation and the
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
and the nearest one decides, so `src` for `P1` with `src/big` for `P2` is a valid
split. `review_target` with `action` `divide`, and in `code` also:

```json
{"parts": [{"id": "P1", "paths": ["src", "lib/a.py"]}, {"id": "P2", "paths": ["src/big"]}]}
```

It refuses a division that drops a file or gives it to two parts. Fix the
division, not the scope, until it passes. Keep the `scope` it gives: step 5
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

`review_run` with `action` `start`, as in `SKILL.md` §5 but with `code` in place of
`change`, and no `cwd`: the same `code` as the check that passed, with its `scope`. With `deep`,
`code` also has `dimensions`, how many are run.

It refuses if a file has come or gone since the check. Then nothing was made: show
the message, and go back to step 1.

`described` is one line naming the picks. It gives `run`, `root` and `is_git`; there
is no diff command. The lists of files are in the run's directory: `scope.txt`, all of
them, and `parts/P1.txt` and so on. With `deep` there is a reviewer for every part and
dimension: `P1-D1`, `P1-D2` and so on, `D1` being the first dimension run.

## 6. Launch

Fill the brief as `SKILL.md` §6 says, from the `Path:` sections of
`reviewer-brief.md`, and write it to `brief.md` in the run's directory:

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

- Name every reviewer that failed, or is in the workflow's `failedReviewers`, in
  `failed` when you finish: `["P2"]`. The run is `failed` only if all of them did.
- `finish` also gives `coverage`: how many files were read in full, and of how
  many. Say so in the closing message, after what was not checked. When files were not read, say so plainly,
  and name the parts of any reviewer that failed as unreviewed.
- Say that this was a review of existing code, and name the paths.
