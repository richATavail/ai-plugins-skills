# foreman: workflows

Approved on December 30, 2026, and built.

## What it is for

A piece goes through steps: it is built, checked, reviewed, mended, checked again. Today the orchestrator starts each of them, and foreman
only records them. In a workflow foreman starts the next step itself. The orchestrator hears of what fails a second time, and of a piece
that is ready to merge.

**Nobody has to be reminded to tell foreman anything,** neither the orchestrator nor an agent. What foreman starts, it knows: the piece,
the worker or job, the beginning, the end and the result.

## How it would look

In your own settings, for each kind of piece that is to go by itself:

```toml
[workflows.code]
steps = ["build", "quick", "review", "full"]

[steps.build]
run = "worker-250k"             # an agent type, started as a worker in the background

[steps.quick]
command = "cargo test --lib"    # a job in foreman's line
if_failed = "build"             # the step that mends it, with what failed as its task

[steps.review]
run = "my-reviewer"
if_failed = "build"
```

On the board:

```
W-12 Refunds          by itself · step 3 of 4
  ✓ build   ✓ quick   ▶ review  my-reviewer, 4 min   · full
W-14 Search           stopped: quick failed twice, the orchestrator has it
```

## How it works

- **Beginning.** The orchestrator starts the piece with a task and says that it goes by its workflow. That is all it has to say.
- **Going on.** When a step passes, foreman starts the next. When one fails, the step named in `if_failed` gets what it found, and then the
  failed one is done again. If it fails a second time, the workflow stops and the orchestrator gets both results.
  Whatever had passed on other code than there is now is done again as well, so that "ready" is true of the code as it is. For that
  foreman keeps with each run the code that it began with. To follow only the mends was tried first, and missed what is changed by hand.
- **The result of a step** is read, not reported: a job's exit code; what adversarial-review recorded for a review; for any other agent a
  last line that says `passed` or `failed`. If that line is missing, the result is unknown, and unknown never counts as passed: the
  orchestrator gets it.
- **The end is a merge that waits.** foreman merges nothing. The orchestrator is told that the piece is ready.
- **It pauses** near a usage limit or a budget, while a worker waits for you, and when you or the orchestrator stop it. It goes on from the
  same step.
- **It needs no open chat for a step that runs,** but something has to look and start the next one: an orchestrating chat or foreman's view.
  With neither open it waits, and goes on when one is.

## What foreman cannot see

Work that is started past it: an agent of the chat that names no piece, or a session started by hand. foreman notices such an agent and can
often tell its piece from the folder it works in. Where it cannot, it shows it as on no piece and says so. That case is not solved by asking
agents to remember, so the design does not count on it.

## Steps of other kinds

What a step does is one of a list: `run` an agent, or a `command`. The list stays open: another kind of step would be one more word there, and
no settings of today would change. foreman would record its beginning, end and result as for any other.

## What it does not do

- Nothing goes by itself unless your own settings say so. A file of the project cannot switch it on.
- No worker gets more rights than your chats have.
- The orchestrator can always take a piece out of its workflow and go on by hand.
