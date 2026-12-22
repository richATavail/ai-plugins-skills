# ledger-pane: Claude queries beads and decisions

## Intent

Claude can list a topic's open decisions and nothing else. To see a topic's
beads, or anything settled, it must write SQL against `ledger.db`. One
read-only tool should answer for both kinds, so an agent can pick up a
topic's state, for example after compaction or in a new session.

## Goals

- A tool, `query_ledger`, that lists beads, decisions or both, by status and
  by session, topic or project, including a topic other than the session's.
- The list is an index: IDs, statuses and titles. Whatever an agent needs in
  full it looks up by ID: a decision with this tool, a bead with `bd show`.
  A large topic (the biggest in use holds 494 items) must not fill an agent's
  context.
- It replaces `record_decision`'s `list` action: one tool writes, one reads.
- The system prompt section, README and `DESIGN.md` name it.

## Non-goals

- Items already pruned or cleared, and beads no ledger session captured. The
  ledger is a working list (`DESIGN.md` §1); the person accepts this.
- Querying another project, or the Unsorted group by name.
- Changing a decision, a topic or anything in `bd`. The only item data written
  is the ledger's cached copy of bead titles and statuses. Like any first use,
  a call also links the session if it is not linked yet.

## Approaches

1. **A new `query_ledger` tool, replacing `list`** (chosen by the person):
   one way to ask. It costs a second tool definition in every session.
2. A new tool, keeping `list`: two overlapping queries that can drift apart.
3. Extending `list`: least context, but beads would be found under a tool
   named `record_decision`.

## Input

Every input is optional. A value outside the table is refused, naming the
allowed values.

| Input | Values | Default |
|---|---|---|
| `kind` | `bead`, `decision`, `all` | `all` |
| `status` | `open`, `closed`, `all` | `open` |
| `scope` | `session`, `topic`, `project` | `topic` |
| `topic` | a topic's name or `T-` ID, in this project | the session's topic |
| `limit` | a whole number, 1 or more: how many closed items to list | 50 |
| `id` | a decision's ID, in this project: that decision in full | none |

- **Open** is what the pane calls outstanding: an open decision, or a bead
  neither `closed` nor `gone`. **Closed** is everything else.
- `topic` matches an ID first, then a name without regard to case. Archived
  topics match. An unknown one is refused with the active topics' names.
- `topic` with `scope` `session` or `project` is refused as contradictory.
- `limit` never leaves out an open item. The closed ones listed are the most
  recently closed.
- `id` goes alone; any other input beside it is refused. A tracked bead's ID
  is refused with the `bd show` command to run, and an unknown one as unknown.
- With no `topic`, a session in no topic is answered for itself alone.

## Output

```
Topic "ledger-pane-improvements": 1 open, 1 closed
D-674P  decision  open  Which tool? (answered in the pane: New tool; not yet settled)
ps-zit  bead  closed  Make breadcrumb segments clickable [S-ZS6G]
```

- The first line names the scope and counts only the statuses asked for, zero
  included. When `kind` is not `all` it says `(beads only)` or
  `(decisions only)`.
  When closed items are left out it says how many are shown:
  `372 closed (the last 50 closed shown; limit sets how many)`.
- Then one line per item: ID, kind, exact status, title, and its ledger
  session's ID when that is not this one. Line breaks become spaces.
- An open decision the person has answered from the pane says so, with the
  answer cut to 80 characters, so an agent does not ask again.
- Open items come first; within each group decisions precede beads. Open ones
  run newest first, closed ones most recently closed first.

A decision looked up by `id`:

```
D-674P  decision  open  Which tool?
Options:
- New tool
- Extend list
Answered in the pane, Dec 21, not yet settled: New tool
Raised in S-3GCB "Dec 21", Dec 21
```

It gives the options, the answer awaiting Claude or the outcome, where and
when it was raised, when Claude last edited it, and the bead it was promoted
to, each only when there is one.

## Freshness

When beads are asked for, the project's tracked beads are refreshed from `bd`
before answering. If that fails, the answer still comes, from the cache, with
a last line saying bead statuses may be stale and why. If the ledger itself
cannot be read, the call is refused rather than answered from memory.

## Compatibility

Removing `list` breaks any caller that uses it, so the plugin's version goes
from `0.5.0` to `1.0.0` (the person's decision). A call that still uses `list`
is refused with a message naming `query_ledger`. The database is unchanged.

## Left to the builder

Helper names inside the new module, and test fixtures.
