# A second look, and the writer's own checks

Status: written and built in the night of 2026-12-26 on the person's word to work through steps 6 to 8 alone;
waiting for their review. Seventh of eight steps (order: D-Q9YX; the writer's checks: D-Z2CB).

## Intent

Several pieces changed after their review, once by a serious mend, and nobody looked at that again but by a whole
new review. And once a check of the writer's failed that both reviewers could not see, since they only read.

## Goals

- "Review what changed since run X": a fresh reviewer, the change since the state that X reviewed, and X's findings as a
  list to check off.
- For each of those: gone, still there, or cannot tell, with why; and named when nobody said.
- A session may pass on which checks the writer ran. The reviewer sees the commands and what failed; that others
  passed stands only in the report. Off until the person allows it.

## Non-goals

- Changing run X. Its findings are settled there by whoever acts on them.
- Proving what the writer states.
- A deep second look. One reviewer answers for the list; with one for each dimension nobody would.

## Approaches

1. **A review of an exact state whose base is X's tree** (chosen). All of step 3 holds as it is: the copy, the patch, that
   the worktree moved on.
2. Going on with X's reviewer. It is not fresh any more, and would defend what it said.

## A second look

- `since` beside `change` in `review_start` and in `review_run` start, and `--since <run>` for a person, with one of the
  four exact scopes. The change is then measured from the tree that X reviewed, so `base` is refused beside it, but for a
  patch: that is applied to its base as ever, and what comes of it is compared with X's tree.
- **A row of looks loses nothing:** if X was a second look itself, what it did not find gone is on the list too, with `E-` before
  the ID.
- **Refused** when X did not record an exact state, is not complete, or its state is no longer in the repository: git
  removes what nothing refers to after some weeks.
- **The reviewer gets X's findings without what became of them:** ID, severity, all places, summary and failure scenario. How
  somebody says a defect was mended is a claim that it works (DESIGN 5.1). Those marked invalid are left out, and the
  start says how many: their premise was wrong.
- It records for each `rechecked`: `gone`, `still_there` or `cannot_tell`, and why. One that is still there it
  also records as a finding of its own, so that this run can be settled by itself.
- `earlier.jsonl` holds the list, `rechecks.jsonl` the answers, `run.json` `since` with X's ID. The later answer to one
  finding counts. `ready` and a high one that is not gone exclude each other, whichever comes first.
- The report has a section for it, first after the conclusion; so have the terminal view's details, and the end answers
  with `earlier`. What nobody answered on is said to be unanswered.

## The writer's checks

- `checks` in `review_start`: for each `command`, whether it `passed`, and its `output`.
- **Off by default:** refused unless the person's own file has `may_give_checks = true` under `[agents]`.
- **In the brief:** every command, and for those that failed the end of their output, marked as the writer's statement; and that
  nothing is said of the others on purpose. In the report: all of them.
- `writer_checks.jsonl` in the run's folder holds them. The brief does not name that file; a reviewer that
  went looking could read there what passed. That is a limit, and not a wall.

## Tests

- The base is X's tree; the list is without invalid ones and without any resolution or status.
- Each refusal; a recheck of a finding that is not on the list, and in a run that is no second look.
- A later answer counts, and a missing one is told, in the report and at the end.
- Checks: refused without leave; a passing one is in the brief by its command alone, and in the report as passed; a long
  output is cut at its start, and says so.
- Briefs and runs without either are the same as before.

Version 0.16.0.
