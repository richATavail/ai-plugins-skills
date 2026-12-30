# foreman: kinds and steps of your own

Approved on December 30, 2026: the first of the three ways, and a tracked file may add kinds and steps. Built on
December 30, for the release after 0.11.1.

## What it is for

A piece of work goes through steps before it lands. How many it needs follows from what a mistake would cost: a typing error in a
readme needs none, a change of a file format needs several. foreman knows five kinds of work and five steps, and neither can be added
to. The project wovenspec has steps that foreman does not know, so its session keeps a table of them by hand, and forgets it when it is
compacted.

Wanted by that session, in its order:

- kinds of work that the project names itself, with the steps each needs;
- three more steps: a design before the code, a fresh look at a mend, and a try by a newcomer who knows only the public documents;
- a step marked as done, with where its report is;
- the page names what a piece lacks, also when the next step begins without it;
- a reason for leaving a step out.

The last is there already (`leave_out`), and so is the question at a landing about what was lacking. Both would hold for own steps too.

## How it would look

In `.claude/foreman.toml` of the project:

```toml
[steps.design]
done_by = "report"              # the session names the report, which has to exist
lasts = true                    # still counts once the code changes

[steps.newcomer]
done_by = "agent"               # an agent of this type worked on the piece and reported
agent = "newcomer"

[steps.fuzz]
done_by = "job"                 # foreman run --as fuzz passed

[kinds]
format = ["design", "quick", "review", "second_review", "newcomer", "full"]
```

A piece is then begun with the kind `format`. On the state page and in the view:

```
W-14  Storage keys, version 2    format
      ✓ design  said: docs/keys.md     ✓ quick     ● review running
      · second review   · newcomer   · full checks
```

As the review begins without the design, the session is told: "W-14 has no design yet, which comes before the review."

## Three ways to build it

1. **Steps of your own, each with how it is seen to be done (recommended).** As above. Whatever foreman can see for itself, an agent's
   report or a job's result, it does not ask about. Only what it cannot see is said by the session, and is shown as said. It fits other projects
   than wovenspec, and is the most work.
2. **Only the three steps that wovenspec named, built in, and kinds of your own.** Less to build and to explain. The next project with
   a fourth step has the same wish again.
3. **A list of reminders for each kind, without results.** The page would name the steps and nobody could say which are done. That is the
   table by hand, in another place.

## Rules, with 1

- **What was only said never looks like what was seen.** It has the word "said" and names its report. A report is a file of the project, a
  review, or a decision in the ledger. One that is not there is refused.
- **A result gets old as those of today do:** once the code changes, unless the step has `lasts = true`. That of an agent is of the code that it began
  with, and only one that ended well and reported has done its step. A second look by the same agent is not seen: Claude Code passes on one report.
- **The order is that of the list.** When a job, a review, an agent of such a type or a merge into the wave begins a step while an earlier one is
  lacking, the session is told once. Nothing is refused or held up, as everywhere in foreman.
- **A tracked file can add kinds and steps, and never take one away** from what you set yourself. That is so today, and a clone could
  otherwise switch off your reviews.
- **An own step cannot have the name of a built-in one.** A kind that names a step which does not exist is told as a mistake in the
  settings, and the rest of it holds.
- **A piece whose kind is no longer in the settings** keeps its name, is shown with "kind not known here", and needs what `code` needs.
- The fresh look at a mend needs no step of its own where it is a review: one that carries on an earlier review counts as `review`
  today. Where an agent does it, it is a step with `done_by = "agent"`.

## Not in it

- foreman does not guess the risk of a piece. The session picks the kind, and you see it.
- No step is ever a condition for landing.
- Steps after a landing are another wish (ps-q85h.5).

## What it touches

The settings and their screen, the state page, the view's rows of steps, the tool `piece` (an action `did` with step and report), the
record (one new table, in the version of it that is not released yet), the export, the cleanup and the readme. An agent's type is recorded
since today's change, which the step by an agent needs.
