# ledger-pane

A pane beside the chat listing a project's outstanding decisions and beads,
kept across sessions, so finding what is still open does not mean scrolling
back through the transcript.

## What it tracks

- **Beads** a session creates with `bd create` or `bd q`, in the main
  conversation or a subagent's. Their title and status come from `bd`, which
  stays their source of truth; the ledger never changes a bead.
- **Decisions put to you in the question dialog**, recorded as resolved with
  your answer, or open when you left a question unanswered.
- **Decisions raised in prose**, which Claude records with the
  `record_decision` tool the plugin gives it: opened before it asks you,
  resolved or dropped once you answer.

Items belong to the project the session is in: the repository root, shared by
its worktrees, or the session's folder outside a repository.

## The pane

`/ledger` opens it, and closes it when it is open. Outstanding items come
first, decisions before beads; settled ones are folded into a count. `↩` marks
an item recorded in an earlier session.

Select a row, then:

| Key | Decision | Bead |
|---|---|---|
| `r` | Resolve, typing the resolution (optional) | |
| `d` | Drop | Stop tracking it (the bead itself is untouched) |
| `o` | Reopen a resolved or dropped one | |
| `p` | Promote to a `bd` decision bead, after a `y` to confirm | |
| `s` | Show or hide settled items | |
| `a` | Show every project, or this one | |

What you change in the pane is told to Claude with your next prompt.

## Where it keeps things

One SQLite database, `~/.claude/ledger-pane/ledger.db`, shared by every session
on the machine, so parallel sessions in one project see each other's items. It
needs the `sqlite3` command-line shell (macOS ships it). Query it directly:

```bash
sqlite3 -header -column ~/.claude/ledger-pane/ledger.db \
  "SELECT id, kind, status, title FROM items WHERE settled_at IS NULL"
```

Settled items are pruned after `retention_days` (default 90); open items are
never pruned. The ledger is a working list, not a record: a decision worth
keeping is promoted to `bd`.

## Install

See [`../README.md`](../README.md). `DESIGN.md` is the plan it was built to;
`DEVELOPMENT.md` covers checking a change.
