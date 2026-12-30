# foreman: waking after a usage reset

Approved by the person on Dec 30 (D-RVHT), to go out with the links.

## Why

A long-running session stops when a usage limit is reached, or shortly before
it on purpose. Claude Code goes on by itself only where the limit cut it off
and the reset is less than 24 hours away, and a friend of the person's saw it
fail to. The person wants to be certain that work goes on after the reset, and
that nothing is lost on the way over it.

## What it does

- **Before the limit:** the message that a limit is nearly used, which foreman
  sends once already, asks the session to leave its next steps with
  `follow_up`, due when that limit starts anew, and to begin nothing long.
- **A reminder can be due at a time,** `when: {at: "2026-12-31T13:00"}`, or when
  a limit starts anew, `when: {reset: "week"}` or `"5 hours"`. The moment is taken
  from what Claude Code says of the limit when the reminder is kept.
- **A session that the limit cut off is woken without having left anything,**
  where it coordinates: a turn that ended by `rate_limit` is noted with the
  limit that was full.
- **After the reset** the session gets one prompt: that the limit starts anew,
  what was left for then, which subagents were cut off, by name and ID, with
  the advice to go on with them where they were, and to call `state` first.
- **The board and the state page say** "wakes Dec 31, 13:00", and a key in the
  view calls it off.

## Rules

- **Once, and never beside Claude Code's own waiting:** foreman waits two
  minutes after the reset, and does not wake a session that has begun a turn
  since. The reminders themselves are still told.
- **The reset has to have happened:** where the limits are still said to be
  full, it waits and looks again.
- **Only the session itself:** a prompt goes to the chat that left it. A closed
  chat gets it when it is opened, and one that took over its work gets it.
- **The computer asleep:** it is given when it wakes.
- **`[subscription] wake = false`** in one's own settings turns the waking of sessions
  that were cut off off. What a session left for a time is told all the same.
  A tracked file cannot set it.

## How it is kept

Being cut off is a follow-up like any other, which foreman adds by itself, due when
the limit starts anew. So the board, the key that calls it off, a handover and the
export work as they are, and the record gets no new column. A turn that begins
after it ends it.

`rate_limit` is also what Claude Code says where too much was asked at once, which
passes by itself. Only where a limit is known to be 80% used or more is it taken for
that limit.

## Not in it

- Starting a chat that is closed: that comes with workers in the background.
- Deciding whether what is left of a limit is enough.
