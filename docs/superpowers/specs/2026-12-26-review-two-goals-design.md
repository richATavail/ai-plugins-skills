# Two goals for one state, and comparing any two reviews

Status: built, 2026-12-26; released in 0.19.0. Fourth of six steps from the first day's use (plan: D-1T3W, releases: D-FVP2). It goes on
from `2026-12-26-review-pairs-design.md`.

## Intent

A change of 5,224 lines was reviewed twice by one model, once for the correctness of its rule and once for what a user meets. Of 17
findings only one was the same. `second` gives both the same goal, and `compare` refuses two reviews that were not started together, so both
starts and the comparison were done by hand. And in the first blind pair the second reviewer saw the other's name in the `run.json`
of its own folder.

## Goals

- `second` can have a goal of its own, also with the first one's model and effort.
- `compare` takes any two finished reviews of one state.
- While a reviewer is at work, nothing in its own run's folder says that it has a partner.

## Non-goals

- More than two in one start, or in one comparison. Three reviews are compared two at a time.
- Hiding the other run as such. Runs lie beside each other, and an agent can read what its user can. It is still looked at afterward whether one came across the other.
- Matching findings by the program.

## Approaches to the partner's name

1. **A file beside the runs until a review is over** (chosen): `.adversarial-review/aside-<run id>.json`. At its finish a run takes its own into
   `run.json`, where it is read as before.
2. The name in the first run alone, as was asked. The first reviewer can then still see it.
3. Beside the copy, with the program's mark. That goes with closing, and a run without a home folder would lose it.

## A goal of its own

- `second` takes `goal`, in `review_start` and `review_run` `start`; for a person `--second-goal "<text>"`, with or without `--second <profile>`. An empty
  text makes the second one blind while the first has a goal. Left out, both have the first one's, as today.
- With `goal` alone the second is done with the first one's model and effort. With a profile, a model or an effort the rest is as today.
- A goal says what must be true and never what was done (DESIGN 5.1), for the second as for the first. Neither brief mentions the other.
- Both go by the first one's checklist and documents, and both need the person's leave.

## Comparing any two

- `compare` takes `with`, another run by its folder or ID. Without it the partner is meant, as today.
- **Both must be complete, of an exact state, and of one**: the same tree, the same tree to compare with, and the same paths. Else it is refused and says what differs. Model, effort,
  goal and profile may differ; they are what is compared.
- With `same` the two become partners in both `run.json` files, with `joined: true`, and reports, the terminal view and a second look treat them as
  such. Without `same` nothing is written.
- **A run keeps one partner.** Where either has another already, `compare` still tells, and refuses only `same`, naming that one. Nothing kept is ever
  overwritten by another pair. A partner that failed or is gone, and was never compared, gives way, and so does one that has another by now. Both runs are held while it is written, so that
  two comparisons at once cannot take the same one, and neither is changed if one cannot be.
- **Two in different folders**, as of worktrees that keep their own, are told of and not kept: a run names its partner by its ID alone.
- **A second look is not compared with the review it goes by**, whose findings it was given, nor with one that this one went by.
- That these two were not started as a pair is said in place of whether one saw the other: "They were not started together, so nobody looked whether one saw the other."

## While they are at work

- `pair-<run id>.json` holds what `pair` holds: the other's ID, and `seen` once it was looked at. `asked_as` of the second lies there too, since it speaks of a first one. Whoever reads
  a run's facts reads them from there while it is at work, so the comparison, the views and the look into the transcript go on as they do.
- At the finish, also of a failed one, they go into `run.json` and the file goes. A finish that is cut off in between finds either again.
- A report that is made while a run is at work, as when a finding is settled early, says nothing of a partner.
- Deleting a run takes its file along, and so does a start that failed. A file whose run is gone does nothing.
- The pane reads `run.json` alone, so it says whose profile the second was asked by only once that is over.
- Runs of 0.17.0 and 0.18.0 that have `pair` in `run.json` from the start are read as ever. An older program that meets a new one at work takes it for a
  single review; if it ends that, the file stays and is read from there.

## What is shown

- With goals that differ, the comparison, the report and the terminal view's details give each one's goal, since a defect found by only one may be
  outside of what the other was asked.
- Two of the same model and effort are told apart by their runs, as today.

## Tests

- A second goal reaches the second brief alone; with it alone model and effort are the first one's; an empty one is blind; leave is asked for both.
- While both are at work neither run's folder has the other's name in any file; after the first finish still not the second's; after both, both `run.json` have it.
- `seen` before and after a finish; a failed one of a pair; a run that is deleted; a finish repeated after it was cut off.
- `compare` with `with`: each refusal by what differs; a base given as a commit and as its tree; `same` kept in both; a third one is told and not kept; a closed run.
- A second look after two that were joined hands over both.
- Reports and details with two goals; pairs from 0.17.0 as before.
