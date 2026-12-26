# What reviews cost, and what they bring

Status: approved by the person, 2026-12-25 (D-3P31). Fifth of eight steps (order: D-Q9YX). The
fourth, one place for a repository's reviews, is released as 0.13.0.

## Intent

"Are these reviews worth their money?" took a script over more than a gigabyte of session logs to
answer. Claude Code knows what each agent used at the moment it ends. This keeps that with the review, and
sets what reviews cost beside what they found, by model and by profile.

Worked out by hand from this project's transcripts on 2026-12-26, at list prices: two reviews of about 2,000
changed lines each, by Opus at high, cost $2.15 and $2.17, took 6 minutes and found 10 and 7 real
defects. Reviews of a few lines cost $0.14 to $0.51.

## Goals

- Each review says what it cost: tokens written to the cache, read from it, other input and
  output, by model, and the price of that at list prices.
- Each says how long it took.
- The terminal view has a table by model and effort, and one by profile: reviews, real findings,
  false ones, cost and time.
- Prices are settings with a date, so that an old review keeps the price of its day.
- What is not known is said to be, and never shown as nothing.

## Non-goals

- What anybody is billed. A subscription, a discount or another platform is not known here.
- What the coordinating session itself uses: starting, reading and acting on the findings.
- Working out reviews from before from their transcripts. They show "not recorded".
- A limit on what may be spent.

## Approaches

1. **What Claude Code tells the plugin when an agent's turn ends** (`turn.complete`: four token counts, the
   model, the duration) (chosen). It is part of the plugin interface, and nothing has to be searched.
2. Reading the agents' transcripts. They tell more, such as each request by itself, but their
   form is Claude Code's own affair and has no promise to stay.
3. Asking the reviewer. It does not know.

## Which agent is of which review

An agent is of a review when its prompt names the run's folder, which the plugin sees as it starts, or when it
calls `review_note` for the run. The second holds also after the plugin was loaded again. The
prompts of a deep review's verifiers do not name the run yet, and get a line that does.

The agents of a workflow are seen in the same way, as Claude Code's own description of its events says
(`agent.spawn`, `workflow`). It is to be seen once with a real deep review.

## What the run keeps

`costs.jsonl`, a line each time a turn of an agent ends, since one that waits for something has several:

```json
{"agent": "a1b2", "role": "reviewer", "model": "claude-opus-5-6", "input": 38, "cache_write": 207051,
 "cache_read": 2465439, "output": 30883, "ms": 359000, "at": "2026-12-26T01:39:53Z"}
```

- **Tokens are kept and never a price**, so that a price mended later counts for all.
- `role` is `reviewer`, `verifier`, or `helper` for an agent that one of them started.
- A line with `"what": "began"` is kept as an agent starts, and `cut_off` when its turn is. An agent that began and
  never ended, one that was cut off, and a review that failed each make the cost one that is known in part.
- The plugin hands each to the program, which writes it. If the review is over by then its report is
  made again.
- **How long it took** is from its start to the end of its last agent, but for one asked something after the
  review was over; the agents' own time is
  told beside it where there were several.
- A review whose chat was closed has what had ended by then, and says that it is not all. One case is not seen: a
  reviewer whose first turn ended, and which is lost in a later one, in a review that is ended as complete.

## Prices

Shipped in `config.toml`, from Anthropic's price list as of 2026-12-26, in dollars for a million tokens:

```toml
[[prices]]
model = "claude-opus-5-6"
since = 2026-12-26
input = 4.0
cache_write = 5.0
cache_read = 0.2
output = 20.0
```

- For a review the entries count whose `model` is the model's id, with or without a date or a variant at its end
  (`-20261101`, `[1m]`), and of those the last whose `since` is not after its day; for a day before all of them,
  the first. No other likeness counts: a model that comes later would else have the price of an older one, and
  nobody would notice.
- The person adds entries in their own file. They go beside the shipped ones, and before one of the same
  model and day. In a project's files they do not count, since they may come with a clone.
- `cache_write` is the price for 5 minutes. All 84 agents of this project so far wrote only such.
- **Haiku 5.5** costs five times as much for a request whose prompt is over 100,000 tokens, and a sum does
  not tell requests apart. Its price is the lower one, and shown as "at least".
- A model without an entry shows its tokens and "no price".
- Every price is said to be by list prices. Fast mode and the like cost more and are not seen.

## Where it is shown

- **The report, the pane and the terminal view's details:** `$2.15 at list prices · 6 min`; in the report
  the tokens as well, by model.
- **`review_run` `finish`** answers with `cost`, so that a session can tell it. The
  agent may still be ending then; what it says is what is known.
- **The terminal view, `$`:** a table over all reviews of the project, and with one place for a
  repository over those of all worktrees.

```
 What reviews cost       harbor-app · 14 reviews since Dec 25 · at list prices

  By model              reviews   real   high  med  low   false  open    cost   each   time each
  opus at high                6     31      4   14   13       1     2   $6.86  $1.14       4 min
  sonnet at medium            5     11      3    5    3       0     0   $0.87  $0.17       1 min
  opus (before 0.11.0)        3      9      …                          not recorded

  By profile
  plan                        2      …
```

- **Real** is a finding that was fixed or put off, **false** one that is invalid, refuted ones among them.
  One that is open counts for neither. The severity is that of whoever acted on it, else the
  reviewer's.
- Where some reviews of a row have no cost, that is said with how many it is of: `$6.86 of 5`.
- Failed reviews count with their cost, since that was spent.

## Tests

- Prices: a name with a date, a model that comes later, the day before and after a change, one's own beside the shipped, a project's, no
  entry, Haiku.
- Sums against figures worked out by hand, with two models in one review, several turns of one agent, a chat
  that was closed, and a review from before.
- The plugin: an agent known by its prompt, by its note, after a reload, and one of no review, whose
  turn's end is not passed on.
- Reviews from before are shown as they were, to the byte, but for "not recorded" in the table.
- Before the release: a review by a real reviewer, whose recorded tokens are compared with its transcript, one by
  one. The cost is stated first.

Version 0.14.0.

## Calls made while writing this

- The table counts findings and not their worth. One that prevents a loss of data counts as one.
- Deleting a review takes its figures along. Whoever wants the sums keeps the reviews.
