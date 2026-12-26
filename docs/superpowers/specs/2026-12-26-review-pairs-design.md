# Two reviewers, blind to each other, and their comparison

Status: built, and approved by the person for release, 2026-12-26 (D-Y0TK). Last of eight steps (order: D-Q9YX).

## Intent

In five pieces of work each of two reviewers found something real that the other did not. Two are too costly for
everything, and right for the few changes that can lose data or fix a file format for good.

## Goals

- One start gives two runs of the same exact state, each with its own model, effort and folder, and the same brief.
- Neither reviewer is told of the other, and it is checked afterwards whether one came across the other.
- A comparison: found by both, only by A, only by B, what became of each, and what each review cost.

## Non-goals

- More than two, a deep review, or live files. Those would not see the same thing.
- Matching findings by the program. Whether two texts are one defect is for whoever read both.
- Holding them apart by force. An agent can read what its user can.

## Approaches

1. **Two whole runs that name each other** (chosen). Each has its report, its conclusion and its findings to be settled, as
   every run; the comparison is read from both.
2. One run with two reviewers, as `deep` has. Each could read the other's findings in the one file, and the first
   conclusion would color the second.
3. Watching every tool call of the two. The plugin answers for its own five tools only, and says so to whoever installs it.

## Starting

- `second` in `review_start` and `review_run` start: `profile`, `model`, `effort`, at least one of them; the first is chosen as
  ever. For a person `--second <profile>`.
- Only for an exact state, and not for `deep`. Both are checked against the person's leave before anything is made.
- Both runs must be of one tree: if what is staged changes in between, both are taken away and the start is refused.
- The answer is that of a start, with both agents in `agents`, both costs in `costs`, and the second run in `second`.
- The checklist and the documents of both are the first one's, so that what differs is who reviewed. Where the second's own would
  have been others, `asked_as` says whose they were, so that nobody puts what they found down to its profile.
- `run.json` of each has `pair` with the other's ID. The briefs say nothing of it.

## Afterwards

- **Whether one saw the other:** when an agent stops, Claude Code tells the plugin where its transcript is
  (`SubagentStop`). The program looks in it for the name of the other run, and keeps `seen` as `true` or `false`. It goes by
  that name alone and not by the transcript's form. It would miss a reviewer that read the other's files
  without their folder ever being named, and what an agent is asked after its review does not count, so the words are "did not come across", and where it was not looked at that is said.
- **`review_run` with `compare`** and one of the runs, once both are complete: gives the findings of both, and in `maybe`
  the pairs that are in one file within ten lines of each other. Each finding comes with its `also_at`: a real pair was counted as "only
  by one" where the other had the same defect in such a line. With `same`, a list of pairs of IDs, it keeps which are the same
  defect; an empty list says that none is. A finding may be in several pairs, where one review says as two what is one in the other;
  that counts as one defect. Said again, it takes the earlier one's place.
- The comparison is kept in both runs. The report and the terminal view's details show it for both: what was found by both, by only one, with severity
  and what became of it, and the cost of each. A report is made anew when a finding of either is settled.
- **Each run is settled by itself.** A defect that both found is recorded in both.
- The table of costs counts both, each for its own model.

## Tests

- Two runs, one tree, briefs that are the same but for the run's own folder and copy, and nothing in either that names the other.
- Refusals: live files, `deep`, a model without leave with nothing made, `second` with nothing in it.
- `compare`: refused for a single review and while one is running; pairs by place; unknown IDs; kept and shown on both sides,
  and settled findings show in the other's report.
- `seen`: a transcript with the other's name, one without, and none.

Version 0.17.0.
