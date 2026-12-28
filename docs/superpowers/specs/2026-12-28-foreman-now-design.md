# Foreman: what the session does now

Approved by the person on 2026-12-28, as decisions D-DDAY and D-WS1G of the
ledger.

## Why

The person looked at foreman to see what was being worked on and could not
tell. Claude Code showed an agent as waiting, foreman showed nothing. The
session's own work was nowhere, nor what it waited for, and nine rows of the
plan said "in progress" though most of them were built.

## What is shown

At the top of the board one line for each session that coordinates work here
and is there, and the same on the state page for the session that asks:

```
Now   N A line Now · working, 12 min
Now   N A line Now · waits for: Watch GitHub's tests for the release (8 min)
      Review the ledger's part · handed in, something of its still runs, 5 min
Now   N A line Now · stopped 16:44, 1 question waits on you
```

- **The row**: those the session said it began last. Where it said nothing,
  the rows of its plan with a ticket in progress. Where there are none, no
  row: its pieces stand in the boxes below anyway.
- **Working or stopped**, and since when.
- **What it waits for**: once it stopped, what Claude Code says still runs in
  the background, by its description, and for how long. Claude Code may be
  wrong about that: it has listed a command for hours that was long over. The
  age tells the person so, and nothing is worked out from the list.
- **Agents that handed in** while something of theirs still runs. They count
  as done everywhere else, as before.

A row that is built says "built, not landed", and the plan counts it apart:
`19 of 24 done, 3 built`. It is no longer "now".

## Where it comes from

| What | From |
| --- | --- |
| working or stopped | the plugin's `turn.start` and `turn.complete` |
| what still runs | `background_tasks` of `classic.Stop` |
| agents with something left | `$.agent.list()`: `waiting`, its task completed |
| the row, and that it is built | the tool `plan`: `begin` and `built` |
| the row, where nothing was said | the status of its tickets |

All of it was seen in a session on Claude Code 2.1.358. It goes along with what
the plugin asks anyway, so no program is started for it.

`begin`, `built` and `done` take several rows at once. `begin` on a row that is
built opens it again. A row whose pieces have all landed is not "built" any
more, but asks whether it is done.

## Approaches

1. Both what the session says and what can be found out: picked. A forgotten
   word costs little, since the ticket still gives the row.
2. Only what can be found out: no row where no ticket is claimed, and built
   only once tickets are closed, which is at the release.
3. Only what the session says: wrong whenever it forgets.

## Left out

- Whose a running command is, the session's or an agent's: Claude Code does
  not say.
- Timers with which a session wakes itself.
