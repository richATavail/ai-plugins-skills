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

Every change goes through the review skill's `runs.py`; never edit
`findings.jsonl` or `report.html` by hand. Each command below is complete:
run it as written, from inside the repository, and add `--root <dir>` for
another one. Do not store the command in a shell variable: zsh does not split
an unquoted variable into words, so `$VAR list` would fail there.

## 1. Listing

`--list`, `--list-pending`, `--list-resolved` or `--list-closed` (alone):
run `python3 -B ${CLAUDE_PLUGIN_ROOT}/skills/adversarial-review/scripts/runs.py list` with the matching flag (`--pending`, `--resolved`,
`--closed`) and show the output as is. A run is **pending** while its
reviewer is running or any finding is `open`, **resolved** when none is,
and **closed** once `close` has marked it; a resolved or closed run may
still hold `deferred` findings, shown in its counts. A run marked `unreadable` has damaged or missing
files: say which and stop; do not repair it.

With a run named as well, show that run's findings instead (id, severity,
status, `file:line`, summary) from its `findings.jsonl`.

## 2. Choose the run

- A path, report, findings file or id: `python3 -B ${CLAUDE_PLUGIN_ROOT}/skills/adversarial-review/scripts/runs.py locate <arg>` gives the run
  directory.
- No argument: `python3 -B ${CLAUDE_PLUGIN_ROOT}/skills/adversarial-review/scripts/runs.py list --pending`. One row: use it. Several: ask which.
  None: say there is nothing pending. Runs from `python3 -B ${CLAUDE_PLUGIN_ROOT}/skills/adversarial-review/scripts/runs.py list --resolved`
  have no open finding and only need closing: offer to close each (§5),
  and offer `--list-closed` for the ones ready to delete.

Read `run.json` and `findings.jsonl` from the run directory, never the HTML.
If `state` is `running`, say the reviewer may still be writing and stop.

## 3. Re-verify before deciding

A finding was true of the tree the review saw (`base_commit` and the code
then). An empty `base_commit` means there was no commit, often because the code
is not in a git repository: there is nothing to compare with, so go by the
files. Anchors rot. For each `open` finding, read the code now:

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

For each decision: `python3 -B ${CLAUDE_PLUGIN_ROOT}/skills/adversarial-review/scripts/runs.py set <run dir> <id> <status> --resolution "<text>"`.
It rewrites `findings.jsonl` and regenerates `report.html`; it refuses a
file with a damaged line, in which case show the error and stop.

Afterwards run `python3 -B ${CLAUDE_PLUGIN_ROOT}/skills/adversarial-review/scripts/runs.py list` once and show the run's new status and counts.

When no finding is `open` (check the status the script printed), close the
run: `python3 -B ${CLAUDE_PLUGIN_ROOT}/skills/adversarial-review/scripts/runs.py close <run dir> --by person --note "<what was done>"`. It
refuses while a finding is `open` and while a `deferred` finding has no
resolution saying where it went; if it refuses, say which findings and go
back to §4 for them. A run is finished only when it is closed.

## 6. Delete

Only a **closed** run can be deleted. When the run is closed (check the
status the script printed, not your memory of it), ask whether to delete it,
naming it and its path, and listing its deferred findings if it has any.
Delete on an explicit yes only:

```bash
python3 -B ${CLAUDE_PLUGIN_ROOT}/skills/adversarial-review/scripts/runs.py delete "<run dir>"
```

The script refuses a run that is not closed or not inside this repository,
and clears `.adversarial-review/current` if it named that run. Never delete
any other run, and never offer deletion without having asked. Do not commit
anything.
