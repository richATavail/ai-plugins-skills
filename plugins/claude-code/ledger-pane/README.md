# ledger-pane

A pane beside the chat listing the outstanding decisions and beads of your
work, kept across sessions and organized as **all projects → project → topic
→ session**, so finding what is still open does not mean scrolling back
through transcripts.

## What it tracks

- **Beads** a session creates with `bd create` or `bd q`, in the main
  conversation or a subagent's. Their title and status come from `bd`, which
  stays their source of truth; the ledger never changes a bead. When `bd`
  does not answer a refresh, the pane says its statuses may be stale until
  one succeeds.
- **Decisions put to you in the question dialog**, recorded as resolved with
  your answer, or open when you left a question unanswered.
- **Decisions raised in prose**, which Claude records with the
  `record_decision` tool the plugin gives it: opened before it asks you,
  resolved or dropped once you answer. It can settle a decision of
  another project by naming that project, as the pane does or by its
  root.
- **Edits to an open decision.** When the question narrows before it is
  settled, Claude rewords it or changes its options with
  `record_decision`'s `edit` action instead of dropping it and opening
  another, so it keeps its `D-` ID. New options replace the old list
  whole. The tool's description and the system prompt tell Claude it can.
  The old wording is kept in the ledger's history, and the decision's
  detail reads `Edited by Claude, Dec 14`. A settled decision cannot be
  edited.

## What Claude can look up

Claude reads the ledger with the `query_ledger` tool, so you can ask it
"which beads are still open in this topic?" It lists beads, decisions or
both, open, closed or both, for this session, its topic, another topic of
the project (by name or `T-` ID) or the whole project. Asked for nothing in
particular, it lists what is open in the session's topic.

A list gives IDs, statuses and titles only, so a large topic does not fill
Claude's context. For the rest, Claude looks up a decision by its `D-` ID with
the same tool, and opens a bead with `bd show`.

- **Open** is an open decision, or a bead not yet closed, in progress and
  blocked ones included. **Closed** is a resolved or dropped decision, or a
  bead closed in `bd` or gone from it.
- Every open item is listed, but only the last 50 closed; Claude can set
  another `limit`, and is told how many there are.
- A decision you answered from the pane that Claude has not settled yet shows
  your answer, so it is not asked again.
- Beads are refreshed from `bd` first. When `bd` does not answer, Claude gets
  the statuses the ledger last saw, with a warning that they may be stale.
- Only beads a ledger session created are listed, and closed items go once
  they are pruned or cleared (see below). `bd` has every bead.
- It changes no decision, topic or bead, and does not reach other projects.

`record_decision` has no `list` action; a call that uses one is told to use
`query_ledger`.

## Projects, topics and sessions

- A **project** is the repository root (shared by its worktrees), or the
  session's folder outside a repository. A session is filed when it is first
  used, in the project it is in then; one that moves (`/cd`, or a desktop
  session taken up from a pre-started spare) files what it records from then
  on in its new project.
- A **topic** is any grouping you choose for related sessions: a feature, a
  subsystem, anything. Topics are flat and only you make or change them.
- A **ledger session** is where a Claude Code session's items are written. It
  belongs to one topic, or to the project's **Unsorted** group. A resumed
  session keeps its ledger session; several Claude Code sessions can share
  one (see `c` below). It is named by the date it began (`e` renames it),
  and keeps its opening prompt whole: open the session and press Enter on
  `▸ Opened with:` to read it.

On the first prompt of an interactive session not yet in a topic (in the
desktop app, once you open it), Claude asks which
topic it belongs to, offering your recent topics; type a new name to make one,
or choose none and add it to a topic later with `t` in the pane. The plugin acts on your
answer; Claude never files a session on its own.

## The pane

`/ledger` opens it, and closes it when it is open. It opens on this session's
topic (or Unsorted), with a breadcrumb such as
`Ledger · All › plugins-skills › ledger tiers`. Click a tier above the one
shown, such as `All` or the project, to go straight there; `u` goes up one
tier at a time.

The pane paints its own background by default, which covers a background
image or transparency set in the terminal. To let the terminal's show
through, set the plugin's `background` option to `transparent`: run
`/plugin`, open ledger-pane from the installed plugins, and edit its options.
`/ledger-background` switches between the two for the current session,
whether the pane is open or not, and leaves the option as it is.

| Tier | Shows |
|---|---|
| All projects | Each project, with its outstanding counts (`2 ? · 3 ●`: two open decisions, three beads) |
| Project | Each topic and Unsorted, with counts |
| Topic or Unsorted | Each ledger session, with its outstanding items beneath it |
| Ledger session | Its items |

Tab (shift+Tab back) or a click onto a row selects it, and the keys act on it;
press it to drill into a tier or to expand an item's detail (a bead shows
`bd show`; a decision its options, outcome and origin). The arrows scroll a
pane longer than its window. Long titles wrap rather than being cut off. Settled
items, finished sessions, archived topics and quiet projects are hidden behind a
count until `s` shows what is done. `↩` marks an item recorded by
another Claude Code session.

### Answering a decision

An open decision with options, expanded, lists them as numbered rows, as the
question dialog does:

```
▸ ? D-A9Z6 SR-M-U12-1: how a suffix match's resolved path reaches the caller
      1: (a) As 3.12 says: the suffix stage returns its path; …
      2: (b) Reword 3.12: the caller derives the path; …
      Something else…
```

Press an option's digit, or click it or Enter on it, and it goes to the
Claude Code session the pane is open in, as your answer, once Claude is
free:

```
From the ledger pane: answering D-A9Z6 in wovenspec › code-spec-changes › S-6VMD "Nov 21", still open.
Question: SR-M-U12-1: how a suffix match's resolved path reaches the caller …
Answer: (b) Reword 3.12: the caller derives the path; …
```

`Something else…` puts the same text in the prompt box with the answer left
empty, for you to write your own or ask about the decision, and send.

Answering does not resolve the decision: Claude reads the answer and decides
whether it settles it, then resolves it with `record_decision`, naming the
project when it is not its own. Until then the decision's detail reads
`Answered (b), Dec 5 · awaiting Claude`, or, for a reply, `Answered with a
reply` with what you wrote beneath it. If Claude edits the decision instead,
say because your reply asked for it to be put another way, the edit
supersedes that answer and the line goes. Other changes you made in the pane
are told to Claude with your next typed prompt, not with an answer.

| Key | On | Does |
|---|---|---|
| `1`–`9` | open decision, expanded | Answer it with that option, sent to Claude (see above) |
| `r` | open decision | Resolve, typing the resolution (optional) |
| `d` | open decision / bead | Drop it / stop tracking it (the bead itself is untouched) |
| `o` | settled decision | Reopen |
| `p` | decision | Promote to a `bd` decision bead, after a `y` to confirm |
| `n` | project (its topics listed) | New topic |
| `t` | session row, or the session shown | `add to topic` for an Unsorted session; `move to topic` for one in a topic, to another or back to Unsorted. Typing a name makes a new topic |
| `e` | topic or session | Rename |
| `m` | item | Hold it to move; then `m` on a session (or an item in one) moves it there, on a topic or Unsorted into a new session there; `x` lets it go |
| `m` | topic, nothing held | Merge into another topic |
| `z` | topic | Archive, or unarchive |
| `c` | an earlier session | Continue it: this session writes there from now on |
| `k` | project, topic or session | Clear it from the ledger, after a `y` (beads in `bd` are untouched) |
| `k` | settled item (closed bead, resolved or dropped decision) | Clear just that item from the ledger, after a `y` |
| `s` | any | Show done / hide done: settled items, finished sessions, archived topics, quiet projects |
| `i` | project or all projects | Every outstanding item, or back to tiers |
| `u` | any but the top | Up one tier |
| `h` | any | List what every shown key does, or hide the list |

Only the keys that apply where you are are shown. Rest the pointer on one
to read what it does beneath the key bar, or press `h` for the whole list.

What you change in the pane is told to Claude with your next prompt.

## Where it keeps things

One SQLite database, `~/.claude/ledger-pane/ledger.db`, shared by every session
on the machine, so parallel sessions see each other's items. It needs the
`sqlite3` command-line shell (macOS ships it). Query it directly:

```bash
sqlite3 -header -column ~/.claude/ledger-pane/ledger.db "
  SELECT t.name AS topic, s.id AS session, i.id, i.kind, i.status, i.title
  FROM items i JOIN sessions s ON s.project = i.project AND s.id = i.ledger_session
  LEFT JOIN topics t ON t.project = s.project AND t.id = s.topic
  WHERE i.settled_at IS NULL"
```

Settled items, and sessions and projects left empty, are pruned after
`retention_days` (default 30); open items and topics are never pruned. The
ledger is a working list, not a record: a decision worth keeping is promoted to
`bd`, and clearing a tier or a settled item deletes the ledger's rows from the
database; beads in `bd` are untouched.

## Install

It needs the `sqlite3` command-line shell, which macOS ships. Beads are
tracked only where `bd` is installed; without it the pane holds decisions
alone. Install from GitHub, no clone needed:

```bash
claude plugin install ledger-pane --marketplace richATavail/ai-plugins-skills
```

or, inside Claude Code,
`/plugin install ledger-pane --marketplace richATavail/ai-plugins-skills`.
It loads in the next session, or after `/reload-plugins`. The install notes
that `retention_days` and `background` are not set; they need not be, and
default to 30 (see [Where it keeps things](#where-it-keeps-things)) and
`opaque` (see [The pane](#the-pane)). Update it with
`claude plugin update ledger-pane@plugins-skills`.

The install name is `ledger-pane@plugins-skills`: the marketplace is
`plugins-skills`, not the repository's name. [`../README.md`](../README.md)
covers older Claude Code, updating, the `No marketplace by that name` error,
and working from a checkout. `DESIGN.md` is the plan it is built to;
`DEVELOPMENT.md` covers checking a change.
