# foreman: background workers that belong to the project

Approved on December 30, 2026: the person left the choice to the session, which took what it had recommended.

## What it is for

Today a worker hangs on the chat that started it. A subagent ends with its chat; a session started by hand goes on, but foreman knows of
it only if somebody says so, and of its piece only if they say that too. A worker that foreman starts itself belongs to the project: the
orchestrator can be restarted, compacted or replaced (`/foreman take`) while it works, and nobody has to report it, since foreman knows
its piece, its beginning and its end from the start. Workflows build on this.

## How it would look

The orchestrator calls foreman's new tool `worker` with a piece, a task and, if it likes, a type and a model. On the board and under
"Now":

```
W-12 Refunds                                      in work
  ▶ worker  Build the refund page                 12 min
W-14 Search                                       waits for you
  ! worker  asks: may it run "cargo add tantivy"?  4 min
W-15 Reports                                      in work
  ✓ worker  done after 31 min: 14 tests pass, not committed
```

On such a line, a key opens the worker in a terminal of its own (`claude attach`), where a question is answered as in any chat; another
stops it. The orchestrator is told once when a worker is done, fails, or waits for the person.

## What a trial showed (Claude Code 2.1.358)

- It works: a session started with `claude --bg` in a piece's worktree loads the plugins, answers with foreman's tools, and is in foreman's
  record by itself. `claude agents --json` says whether it works, is done, was stopped, failed, or waits, and for what.
- It starts only where the project is trusted. A worktree of a trusted project is.
- **ledger-pane stops every one of them at once**, by asking which topic the session belongs to. That is a fault of today, for background
  sessions that people start themselves too.
- foreman's own worker types are not known yet when such a session starts. They can be handed over on the command line instead.
- A session that is done takes another message and goes on where it was, but its process has to be stopped first. Otherwise Claude Code
  starts a copy. One in the middle of its work cannot be reached.
- Not tried: a worker cut off by a usage limit, one across a restart of the computer, Windows and Linux.

## How it works

- **Starting.** `worker` with `start` starts the session in the piece's worktree, under the piece's name, with the worker type and what
  earlier agents left there, as subagents get it today. The answer has its number. If Claude Code refuses, or the session dies in its
  first seconds, the answer says so: `claude --bg` itself reports success even then.
- **Watching.** foreman reads `claude agents --json` while a view or an orchestrating chat is open, and catches up when one opens again.
- **Talking to it.** `tell` gives it another message. If it is at work, the message is kept until it is done, and the answer says so.
- **At the end** foreman keeps its last words as its report and stops its idle process. The conversation stays and can be opened again.
- **After a restart of the computer** it is shown as stopped, and `tell` has it go on.
- **On no piece.** `start` needs a piece, so that these are always on the board.
- **ledger-pane** asks no topic question in a background session; `/ledger` still sets one. A worker that foreman started joins the topic
  of the chat that started it, so that its questions stand where you look. It joins no other.

## What it does not do

- It answers no permission, trust or other question for you, and never gives a worker more rights than you set.
- It starts nothing until you switch it on in your own settings. A file of the project cannot switch it on.
- It starts none above a share of the usage limits that you set, 90% unless you say otherwise.
- It does not replace subagents: short work inside the chat stays there.

## What a worker may do without asking

Nobody watches it, so this was the choice to make. The first was taken:

1. **As your chats do.** It has the permission mode and rules of your own settings. Where it has to ask, it waits, and the
   board says so. Nothing new to set up or to trust.
2. **A mode set for workers alone** in foreman's settings, such as one that may edit files without asking. Fewer waits, and more happens
   unseen.
3. **Only what the orchestrator lists for each worker.** Narrowest, but the orchestrator would then hand out rights, and forget some.

## Order of the work

1. ledger-pane asks no topic question in background sessions.
2. The record, `worker` with `start`, `tell` and `stop`, and the watching.
3. The board, the keys, the news to the orchestrator, the settings.
4. README, setup prompt, pictures; a live trial on macOS, and the tests on Windows and Linux.
