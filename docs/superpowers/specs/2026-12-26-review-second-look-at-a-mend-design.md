# A second look at the mend alone

Status: built, 2026-12-26; released in 0.18.0. Second of six steps from the first day's use (plan: D-1T3W, releases: D-FVP2). It goes on
from `2026-12-26-review-second-look-design.md`.

## Intent

`since` takes all that came after the reviewed state as the change. Where the main branch was merged in between, that was 59 files and 6,648 new lines
for a mend of 10 files and 539. So the second look was started without `since`, and nobody checked off the earlier findings. After two
blind reviews the findings of one of them alone could be handed over.

## Goals

- `since` can be given with `base`: the change is measured from there, and the earlier findings are checked off all the same.
- Without `base`, whoever starts it is told of a merge in the change, and how much came by it.
- After two blind reviews the findings of both are handed over.
- What nobody looks at is said, at the start and in the report.

## Non-goals

- Finding out by itself which part of a change is the mend.
- Another meaning for `since` with a `commit` alone: that stays all since the earlier state.
- A mend given as a patch. Its `base` is what it is applied to, so it is compared with the earlier state, as today. A mend that is
  staged or committed can be looked at alone.

## Approaches

1. **`base` beside `since`** (chosen). It means what it means without `since`, and all of the exact state holds: the copy, the patch, that a commit
   is measured from where it left its base.
2. Leaving merged files out by itself. A mend may touch a file that a merge touched too, and a conflict that was resolved wrongly would vanish.
3. Taking `commit` with `since` as that commit's own change. It would change what recorded calls mean, and a mend is often several commits.

## A start

- **With `base`**, for `staged`, `commit` and `tree`: the base is that. `notes` says how much lies between the earlier state and the base,
  as "Between the state that <run> saw and this base are 57 files and 6109 changed lines, which this review does not look at". Nothing is said where there is nothing.
- **Without `base`**, `notes` names the merges since the earlier review on the branch's own line, how much each brought, and the call that leaves them out: `base` with the
  last merge. It adds that a mend made before that merge would then not be looked at either.
- **How merges are found:** a run now keeps `head` in `exact`: the commit, or for `staged`, and for a tree that the worktree holds, the commit
  checked out, and for a patch the one it is applied to. From there on the commit that holds the earlier state is looked for, since what was staged may be
  committed by now. The merges are those on the way back to it, by first parents where that leads there. A merge of the
  mend's own branch is named too, since nothing tells it from one of others' work. One that is staged and not committed yet counts too.
- **Where nothing came after the last merge** no base leaves it out, and the commit before it is offered for review. For a patch it is said that it has to be staged or committed.
- **If no commit holds the earlier state**, as after a rebase, the change may hold what others did as well, and that is said.
- **What lies between**, reviewed work that was dropped included, is worked out file by file from the four states and not from the history, since a base may lie on another line.
- **Not known** is said too: for a run from before this version that was not of a commit, and for a tree that the worktree does not hold.

## The two of a pair

- Where the earlier run is one of two, the findings of the other are handed over as well, their IDs with `B-` before them. Each has
  its own answer. Where somebody compared the two, one that is the same defect says so ("held to be the same defect as F1"). Neither is left out: the
  scenarios differ.
- What both had taken over from the same run before them is handed over once.
- A partner that is not complete, or is gone, is told in `notes`, and the second look goes by the one run.
- `run.json` keeps the partner in `since_other` beside `since`, which stays the run that was named.

## The reviewer

- The brief has a second wording for a change that does not start at the earlier state: the defects were found in another state, may lie outside of
  the change, and are to be checked in the code as it is now.
- That a reviewer of the same state found some of them (`B-`) is said without a name of a run.
- `ready` is refused while a high one of either list is not gone, as today.

## The report

It says from which run, or which two, the list is, and what lay between and was not looked at. The terminal view's details have the same line.

## Tests

- A mend after a merge: with `base` the patch holds the mend alone and the brief every earlier finding; without, the note has the merge, its size and the
  `base` to give.
- Each of the three scopes with `base`; a patch as before; a `base` that is the earlier state gives no note of a gap.
- A merge that is staged; two merges; a rebase; a run without `head`; a tree that the worktree does not hold.
- A pair: both lists, the same defect named, what both took over once, a partner that is running, one that is gone; the next look takes `E-B-F1`.
- `ready` beside a high `B-` finding that is not gone is refused.
- Runs and briefs without any of this are as before.
