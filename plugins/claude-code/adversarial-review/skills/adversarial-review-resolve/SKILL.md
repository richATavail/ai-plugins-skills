---
name: adversarial-review-resolve
description: "Work through the findings of an /adversarial-review run: re-check each against the current code, record fixed, invalid or deferred, close the run once nothing is open, and delete a closed run. Also lists runs on disk. Usage: /adversarial-review-resolve [<run dir> | <report.html> | <findings.jsonl> | <run id>] or --list | --list-pending | --list-resolved | --list-closed"
argument-hint: "[<run> | --list | --list-pending | --list-resolved | --list-closed]"
disable-model-invocation: true
---

# /adversarial-review-resolve

The design is in `${CLAUDE_PLUGIN_ROOT}/skills/adversarial-review/DESIGN.md` §7. Runs
are written by `/adversarial-review`. In this version the skill records
decisions; it does not edit source. A finding is marked `fixed` after the
user, or a session of theirs, has fixed it.

The invoking message reads: $ARGUMENTS

Every change goes through the plugin's tools, `review_run` and `review_delete`; never
edit `findings.jsonl` or `report.html` by hand. Load them first with `ToolSearch`,
query `select:mcp__adversarial-review__review_run,mcp__adversarial-review__review_delete`.
If they are not there, the user may have turned the reviews off, for which there
is a file `~/.claude/adversarial-review/off`: tell them so, and that
`/review-pane on` and then `/reload-plugins` turn them on, and stop.
They go by the session's directory; for another project give its folder as `cwd`.

## 1. Listing

`--list`, `--list-pending`, `--list-resolved` or `--list-closed` (alone):
`review_run` with `{"action": "list"}`, and with the last three also `"status":
"pending"`, `"resolved"` or `"closed"`. Show the runs as a table: id, age in days,
status, review, and how many findings have each status; and `branch`, with "(removed)" where
`is_worktree_gone`, if the runs have one: they are then those of all the repository's worktrees. A run is **pending** while its
reviewer is running or any finding is `open`, **resolved** when none is,
and **closed** once `close` has marked it; a resolved or closed run may
still hold `deferred` findings, shown in its counts. A run marked `unreadable` has damaged or missing
files: say which and stop; do not repair it.

With a run named as well, show that run's findings instead (id, severity,
status, `file:line`, summary) from its `findings.jsonl`.

## 2. Choose the run

- A path, report, findings file or id: `review_run` with `{"action": "find", "run":
  "<it>"}` gives the run's directory as `run`.
- No argument: list the pending ones as in §1. One: use it. Several: ask which.
  None: say there is nothing pending. Resolved runs have no open finding and only
  need closing: offer to close each (§5), and offer `--list-closed` for the ones
  ready to delete.

Read `run.json` and `findings.jsonl` from the run directory, never the HTML.
If `state` is `running`, say the reviewer may still be writing and stop.
Otherwise begin with what `find` gives as `conclusion` and `not_checked`, in a line or two.

## 3. Re-verify before deciding

A finding was true of the tree the review saw (`base_commit` and the code
then). An empty `base_commit` means there was no commit, often because the code
is not in a git repository: there is nothing to compare with, so go by the
files. Where `find` gave a `root`, the files are there and not in this session's folder: with
`is_worktree_gone` that is the main checkout, where the change may have been merged or not, so say
which you find. Anchors rot. For each `open` finding, read the code now:

- Open `file` near `line`. If the code moved, find it by the symbol or text
  the finding names.
- Decide whether `failure_scenario` still follows from the code as it is
  now: **still present**, **gone** (changed so the scenario no longer
  holds; say what changed), or **cannot tell**.
- Do not argue with the finding. If you disagree with it, say what you
  checked and leave the verdict to the user.

Show the results as one table: id, severity, summary, your verdict, and the
evidence in a few words. Do not change any status yet.

## 4. Decide with the user

Ask, grouped by verdict so the user answers per group and not per finding
(`AskUserQuestion`, at most four findings per call; if more, work in
rounds). Options for each finding:

- **Fixed**: the code now handles it. For a "gone" verdict this is the
  expected answer. Record what changed as the resolution.
- **Invalid**: the finding is wrong or intended. Ask for the reason; it is
  the resolution.
- **Deferred**: real, but not now. Ask for the reason.
- **Leave open**.

For each **deferred** finding, if the repository has a tracker (a `.beads/`
directory, so `bd`), offer to create an entry and wait for the answer. The
entry must stand alone: title, the failure scenario, the anchor, and where
the report lives. Create nothing unasked.

## 5. Record

For each decision: `review_run` with

```json
{"action": "set", "run": "<run>", "findings": ["F1"], "status": "fixed", "resolution": "<text>"}
```

Where a command showed that a finding is dealt with, yours or the user's, add it as
`command`, with what it printed, in short, as `showed`. Where the user holds a finding to be worse
or milder than its reviewer did, add that as `severity`; it stands beside the reviewer's. Do
not ask for either.

It records the finding and makes `report.html` anew; it refuses a file with a
damaged line, in which case show the error and stop. It gives the run's new status
and counts: show them once all are recorded.

Where the user, or you at their word, looked at something that was not checked, record that too: `{"action":
"set", "run": "<run>", "gaps": ["N1"], "resolution": "<what was done, or where it went>"}`, with `command` and `showed` as
above. The IDs are in `not_checked`. Do not ask for each.

A finding with `older` was there before the change. Settle it like the others, mostly as `deferred` with a tracker entry.

When no finding is `open` (check the counts it gave, not your memory), close the
run: `{"action": "close", "run": "<run>", "by": "person", "note": "<what was done>"}`. It
refuses while a finding is `open` and while a `deferred` finding has no
resolution saying where it went; if it refuses, say which findings and go
back to §4 for them. Tell the user
what it gives in `not_followed_up`, unless that is `null`, and in `unreadable`, if it is there. A run is finished only when it is closed.

## 6. Delete

Only a **closed** run can be deleted. When the run is closed (check the
status `close` gave, not your memory of it), ask whether to delete it,
naming it and its path, and listing its deferred findings if it has any.
Delete on an explicit yes only, with `review_delete` and `{"run": "<run>"}`.

It refuses a run that is not closed or not inside this project,
and clears `.adversarial-review/current` if it named that run. Never delete
any other run, and never offer deletion without having asked. Do not commit
anything.
