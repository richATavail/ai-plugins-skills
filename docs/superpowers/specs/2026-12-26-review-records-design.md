# What a reviewer records

Status: built, 2026-12-26; released in 0.19.0. Fifth of six steps from the first day's use (plan: D-1T3W, releases: D-FVP2, places to look at: D-4MC9).
It goes on from `2026-12-25-review-what-a-run-says-design.md`.

## Intent

Five small gaps that each cost handwork. A reviewer saw that a line number was wrong and could say so only in another line, where no view
connects the two. Serious defects older than the change were recorded as its own, and turned into tickets by hand. "Not checked" named the
next test twice, and nothing says whether anybody wrote it. A coordinator could not pass on where a change is delicate. And a reviewer's last
line said "4 medium, 4 low" where its run held 3 and 5.

## A finding that is corrected

- `review_note` `finding` takes `replaces: true`: the finding of that ID takes the place of the one before. Without it an ID that is taken is refused
  as today, since a slip would wipe out another finding; the refusal names `replaces`.
- **Until the review is over**, and not only until the reviewer concludes, as was asked: places to look at come after a first conclusion (below), and
  a later conclusion takes an earlier one's place anyway. Refused is a correction of a finding that somebody settled meanwhile.
- One that is made `high` after the reviewer said `ready` counts as any high finding that comes late: it is added to what has to be dealt with.
- The line in `findings.jsonl` is written anew, with what it was before in `was`, the oldest first. Older versions of the program pass over that.
  The report shows the earlier wording folded under the finding, and the terminal view's details say that it was corrected.

## A defect that is older than the change

- A finding can have `older: true`: it was there before the change and has nothing to do with it. For every review of a change, live ones too,
  whose brief said nothing of older defects so far. Refused for existing code, where all is old.
- **Only a serious one**, `high` or `medium`, that the reviewer meets on its way. It is not to look for them, and leaves out the rest as today.
- **It does not count for the change:** not for the counts by severity, nor for the conclusion. `ready` can stand beside it, and `after` may not name it. One that was named and is then corrected to be older stays named until its reviewer concludes again. A report, the pane, the terminal view and
  `finish` list it apart, as "Older than the change", with a count of its own.
- **It has to be settled like any other** before closing, for most as `deferred` with the ticket. Otherwise it would be lost.
- A second look does not hand it over, and says how many it left out. A comparison has it. The table of costs counts it as found.
- `conclusion.rs` and `summary.ts` have one rule, with new cases in `conclusions.json`.
- An older program takes it for a finding of the change, and is then stricter than need be.

## What was not checked, and what became of it

- Each line of `not_checked.jsonl` is known by its place: `N1`, `N2` and so on. The lines are only ever added to, so runs from before have them too.
- `set` takes `gaps: ["N1"]` in place of `findings`, with `resolution`, which is needed, and `command` with `showed` if something was run. There is no status: a gap is followed up or
  it is not. The last word counts. It is kept in `followed_up.jsonl`.
- `finish` and `find` give each gap its ID, and `find` what became of it. The report and the terminal view show it beside the gap.
- `close` does not refuse. It answers with those that nobody followed up, by ID and in words, so that whoever closes can pass them on.
- What nobody checked because a reviewer of a `deep` review failed has no ID: that dimension is to be reviewed.

## Places to look at

Decided: only after the first conclusion (D-4MC9). In the brief they would steer, and "the writer finds these four functions weakest" is the writer's reasoning,
which DESIGN 5.1 keeps out.

- A start takes `look_at`, up to ten texts: places and questions. For a person `--look-at "<text>"`, any number of times. The tool text says that they ask and
  never state that something is right, wrong or done.
- **Where they are kept:** not in the run's folder, where the reviewer reads, but in the file beside the runs that holds the partner. That is called
  `aside-<run id>.json` from now on; it was in no release. The finish takes them into `run.json`.
- **The answer to a reviewer's first conclusion** gives them, with the words: whoever started the review asks about these places; they are no
  hint that something is wrong there, nor all there is; look, record what is found as ever, and conclude again.
- Each of several reviewers gets them once, and both of two blind ones. With `since` they go together.
- **What came of it is told:** the report and `finish` have the places and each reviewer's conclusion before and after, or that it did not
  conclude again. Findings that came after are marked, so that it shows whether asking was worth it.
- The start says that there are places to come, and `then` that the reviewer is not to be told of them.

## Counts

- The answer to a conclusion has `counts`, those of the reviewer's own findings with older ones apart, and `line`, such as "1 high, 3 medium, 5 low, 1 older".
- The brief has the reviewer read that answer, and give the line as its last word in place of a count by hand.

## Steps

1. Corrections and counts. 2. Older defects. 3. Gaps followed up. 4. Places to look at. 5. Documents and review.

## Tests

- `replaces`: the place and the severity change and `was` has both; an unknown ID; one that was settled; two reviewers at once; what a verifier made of it.
- `older`: each place that counts; `ready` beside a high one; `after` that names it; existing code; closing; a second look; the same cases in the pane and the program.
- Gaps: IDs in a run from before; an unknown one; without words; a closed run; what `close` answers.
- `look_at`: nothing of it in the run's folder, the brief or the start's prompt before the first conclusion; given once to each; no second conclusion; both of a pair; more than ten, an empty one.
- `counts` for one, for several by their prefix, and after a correction.
- Runs, briefs and answers without any of it as before, but for the two sentences of the brief on older defects and on the last line.
