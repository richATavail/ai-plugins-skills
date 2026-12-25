# What a review says of itself: its conclusion, its gaps, and how findings were settled

Status: approved by the person, 2026-12-25 (D-PVPX). First of eight steps toward reviews that a
session can start and track (order: D-Q9YX).

## Intent

A finished run lists findings and checks. It does not say whether the reviewed code can go in,
nor what nobody looked at, and those are read first. This adds both to every review, started
by a person as today, so that the later steps have something for a session to act on.

## Goals

- Each reviewer says what it did not check, and gives a conclusion.
- Whoever acts on a finding can record their own severity, and what they ran and saw.
- A reviewer that failed, and a finding no verifier reached, stay visible in the report.
- Old runs still read, close and delete as before.

## Non-goals

- Starting a review by a session, effort, profiles: the next step.
- A verdict for each patch of a stack: each patch becomes a run of its own, once an exact
  state can be the target.
- Entering a severity or a command in the terminal view or the pane. Both show them; Claude's
  tool records them.

## Approaches

1. **Lines and fields of their own, checked by the program** (chosen). Each can be shown,
   counted and refused when wrong.
2. Free text at the end of a review. Less to build, but nothing can check that a named finding
   exists, and a session would have to interpret it.
3. The conclusion worked out from the severities alone. It would say nothing new.

## What a reviewer did not check

`review_note` takes a fourth kind of note, written to `not_checked.jsonl`:

```json
{"run": "<run>", "not_checked": {"what": "reinstalling under a running program", "kind": "could_not_run", "why": "needs Windows"}}
```

| `kind` | Means |
|---|---|
| `left_out` | It could have been looked at, and was not. |
| `could_not_run` | It needed something the reviewer did not have. |
| `taken_on_trust` | A statement in the code, a comment or a commit was believed, not tested. |

All three fields are needed. The brief asks for gaps that could hide a defect, and says not to
invent one: the program demands no line. An empty file reads "The reviewer named nothing it left
unchecked". A run from before has no such file and its report says nothing of gaps, as one from
before 0.7.1 says nothing of what git ignored: its report stays, byte for byte, what it was.

A run with gaps and neither checks nor findings still ends as `failed`: gaps do not show
that anybody looked.

## The conclusion

Not called a verdict: a finding's `verdict` already means how sure its reviewer is. A fifth
kind of note, written to `conclusions.jsonl`:

```json
{"run": "<run>", "conclusion": {"reviewer": "P1", "says": "ready_after", "after": ["F1", "F3"], "why": "Both lose data on a normal path."}}
```

| `says` | Shown as | Rules |
|---|---|---|
| `ready` | ready | no `after` |
| `ready_after` | ready after F1, F3 | `after` names at least one finding, each in the run |
| `not_yet` | not yet | no `after` |

- `why` is always needed, in a sentence or two.
- `reviewer` is needed where the run has several, and must be one of them.
- With one reviewer, `ready` is refused while the run has a `high` finding.
- A reviewer may give another, and its last one counts, since it may find something later. A
  finding is never refused because of a conclusion.

**For the whole run**, the strictest of the reviewers' conclusions counts: `not_yet`, then
`ready_after` with all their findings together, then `ready`. A `high` finding that nobody named
is added, unless it is `invalid`, which makes a `ready` into `ready_after`. Where a reviewer failed or gave none, the
run has no conclusion, and says whose is missing: a part nobody judged is not ready. A run from
before has no `conclusions.jsonl`, and nothing is said of a conclusion.

**It is not rewritten afterwards.** Each finding it names is shown with where it stands now,
such as "ready after F1 (fixed), F3 (open)". The words are the reviewer's; whether they are met
is for the reader.

## Who reviewed a change in `deep`

Today a dimension whose reviewer failed, and a finding no verifier answered, are said in chat
and are missing from the report.

- `start` takes `change.dimensions`, the names of the dimensions run. `run.json` gets
  `dimension_reviewers`: `[{"id": "D1", "dimension": "test-gaps"}]`. It is a key of its own because
  `reviewers` requires a list of files, and an older copy of the program would refuse the run.
- `finish` accepts these IDs in `failed`, and the report lists them under the gaps.
- Applying a verdict marks its finding `verified`; in a deep run that keeps these marks
  (`marks_verified` in `run.json`), a finding without one is shown as "not verified". The
  first design had `finish` take a list, which the independent review showed to miss what a
  reviewer recorded before it failed, and to go stale.
- `start` refuses a deep review of a change without `dimensions`: with nobody named, the last
  of several reviewers would speak for all. One already running from before takes no conclusion.
- The workflow tells each reviewer its name, for its conclusion.

## How a finding was settled

`review_run` `set` takes three more fields, all optional:

| Given | Kept in the finding as |
|---|---|
| `severity`: `high`, `medium` or `low` | `own_severity` |
| `command`: what was run | `settled_command` |
| `showed`: what it showed | `settled_showed` |

- `command` and `showed` go together: one alone is refused.
- They apply to every finding named, as the resolution does. A new resolution without them
  takes the earlier ones away, since they spoke for the last. So does opening it again.
- `severity` may be given with status `open`: disagreeing is not settling.
- Counts, order and filters keep to the reviewer's severity, so that a report does not change
  under its reader. Where the two differ, both show: "high, rated low since".
- A closed run takes none of it, as today.

## Where it is shown

- **Report:** the conclusion and then the gaps come right after the goal, before the counts. A
  finding shows both severities, the command and what it showed.
- **Pane and terminal view:** the conclusion and the number of gaps in the review's head; the
  reasons and the gaps themselves in the terminal view's details, and in the pane by `c`. A
  narrow terminal shows no details of a review, so there it is the head alone. While a review
  runs, the conclusion is left out.
- **Tools:** `finish` and `find` give `conclusion` and `not_checked`; `list` gives the
  conclusion's words.
- **The closing message** of `/adversarial-review` begins with the conclusion and names the gaps.
- `find` still answers when one of the new files is damaged, and says which line is.
- Everything here is written by agents: it is escaped in the report, and cleaned of control
  characters in the terminal view. The pane hands it to Claude Code as it does the rest.

## Documents

`DESIGN.md` §5.3, §5.4, §5.5, §6, §7.1, §8 and §9.1, and its status line, which still says that
nothing is built. The brief, both skills, the README and `RELEASE.md`. Version 0.10.0.

## Tests

- Every rule above is a test seen to fail first, in the program's tests.
- Runs from before: one without the new files reads, settles, closes and deletes, and its report
  is unchanged. The tests that hold reports to those of the Python version stay as they are.
- A line cut off while it was written is passed over in the new files too.
- The integration tests carry a whole review of each kind through the real program, and hold the
  brief's and the skills' examples to the tools' schemas.
- The workflow's test covers a failed dimension, and the program's a finding nobody verified.
- One real review with a real reviewer before the release, its cost stated first.

## Calls made while writing this

- The word "conclusion", the three `kind`s, and that no gap is demanded.
- `ready` is refused beside a `high` finding only with one reviewer. With several, who found
  what cannot be told in time, so the rule for the whole run covers it.
- Counts stay with the reviewer's severity.
