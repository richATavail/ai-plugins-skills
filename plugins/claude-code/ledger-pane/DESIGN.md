# ledger-pane: plan

## Preface

This is the plan for `ledger-pane`, a Claude Code plugin that keeps the
beads and decisions a session produces in a pane beside the chat. It is
written to be read cold: §1 says what the plugin is, §2 to §5 are the
behavior, §6 is storage, §7 the structure, §8 how it is checked, §9 the
repository work that came first, §10 the questions settled by trial
before any code was written. Work is not
tracked in a tracker; this document is the record.

## 1. Introduction

**What it is.** A user-level plugin that draws one pane listing the
outstanding items of the project the session is in: decisions waiting on
the person, and beads created or touched in it. The person resolves,
drops and promotes items from the pane; Claude records them as they come
up.

**The problem.** A long session raises decisions and creates beads in
prose and tool output. Finding the ones still open means scrolling the
transcript, and they are lost entirely when the session ends or compacts.

**What it is not.** A record. The ledger is a working list. A decision
that should outlive its usefulness in the list is promoted to `bd` (§4),
where it is reviewable; the ledger is not the place durable knowledge
lives.

## 2. What it tracks

Every item belongs to one project (§6.2) and is one of two kinds.

| Kind | Statuses | Where its truth lives |
|---|---|---|
| `decision` | `open`, `resolved`, `dropped` | The ledger |
| `bead` | whatever `bd` reports, cached; or `gone`, the ledger's own, for a bead `bd` no longer finds | `bd`; the ledger holds the ID and a cached title and status |

A decision carries a title, the options offered (if any), the resolution
(once resolved), where it was captured (§3), and the session that raised
it. Its ID is short and unique within the project, `D-` and four base32
characters (`D-7KQ2`), so IDs from different sessions never collide and
Claude and the person can both name one.

A bead's title and status are refreshed from `bd show --json`, run in the
project root, at session start, when the pane opens, and after each `bd`
command the hook sees. The ledger never edits a bead.

## 3. How items are captured

Three sources, each independent of the others. Every capture hook calls
`next(e)` unconditionally and swallows its own failures into the debug
log: a broken ledger must never block, alter or fail a tool call.

### 3.1 Beads, from the shell

A `tool.call` hook on `Bash` reacts to commands that run `bd create`,
`bd q`, `bd update`, `bd close` or `bd reopen`, in the main loop and in
every subagent's (each call carries the loop's `agentId`). It awaits the
result and reads IDs from the command's output, never its arguments: `bd`
accepts an unambiguous ID prefix (`bd update probe-1` updates
`probe-1z1`), so an argument may not be the ID.

- `create` / `q`: the new ID, from whichever of the three forms `bd`
  printed: `✓ Created issue: <id> — <title>` (the default), the bare ID
  alone on the output (`bd q`, `--silent`), or the `id` field of the
  object `--json` prints. A child bead's ID is dotted (`ws-weet.13`).
  Adds a `bead` item.
- `update` / `close` / `reopen`: every ID of the project's prefix
  (`bd config get issue_prefix`) the output names (`✓ Updated issue:`,
  `✓ Closed`, `↻ Reopened`); those already tracked are refreshed from
  `bd`, the rest ignored.

Beads the session did not create or touch are not added. A remote
workflow agent has no local loop, so its calls are not seen; a parallel
session in the same project captures its own, and they reach this one
through the shared database (§6.3).

`bd show --json <ids…>` answers with an array of the IDs it found and
leaves out the ones it did not, so a refresh that names a bead deleted
since is not an error: the missing bead is marked `gone`.

### 3.2 Decisions, from the question dialog

A `tool.call` hook on `AskUserQuestion` awaits the result. Each question
answered becomes a `resolved` decision whose resolution is the option
picked (or the "Other" text). A question dismissed unanswered becomes an
`open` decision.

### 3.3 Decisions, from Claude

The plugin registers a tool, `record_decision`, that Claude calls:

| Action | Input | Effect |
|---|---|---|
| `open` | `title`, optional `options` | Adds an `open` decision; returns its ID |
| `resolve` | `id`, `resolution` | Marks it `resolved` |
| `drop` | `id`, optional `reason` | Marks it `dropped` |
| `list` | none | Returns the project's open decisions |

`list` lets Claude re-read the outstanding decisions after compaction
rather than reconstruct them from memory.

A `prompt.compose` hook adds one short section to the system prompt:
open a decision when asking the person to choose something not asked
through the question dialog, and resolve it when they answer. This source
is only as reliable as Claude's adherence to that line; §3.1 and §3.2 do
not depend on it.

## 4. The pane

`/ledger` opens and closes the pane. It does not open unasked.

**Layout.** One list, in two groups:

1. **Outstanding**: open decisions, then beads not closed; newest first.
2. **Settled**: resolved and dropped decisions, closed beads; folded into
   a count until expanded.

Each row shows the ID, the title, and for an item from an earlier session
a dim "carried over" mark.

**Views.** The default is this project's outstanding items. `s` toggles
the settled group; `a` toggles all projects, each row then prefixed by
the project's folder name.

**Actions** on the selected row (`↑`/`↓` to select):

| Key | Decision | Bead |
|---|---|---|
| `r` | Resolve, with an optional one-line resolution typed in the pane | |
| `d` | Drop | Stop tracking (removes it from the ledger only) |
| `o` | Reopen | |
| `p` | Promote: `bd create --type=decision` with the title, options and resolution, after a confirmation row; the decision then links to the new bead's ID | |

No key writes to a bead. Closing a bead goes through `bd` and the
person's usual approval.

**Claude hears about the person's changes.** Every change made in the
pane is logged as an event (§6.1) not yet delivered. At the next
`prompt.submit`, the hook attaches the undelivered events as context
("since your last turn the person resolved D-7KQ2: …") and marks them
delivered, so Claude does not act on a list that has moved on.

## 5. Lifetime across sessions

Items are kept per project across sessions (§6). At session start the
plugin refreshes the project's tracked beads from `bd` and prunes settled
items older than the retention period (a plugin option, 90 days by
default). Open items are never pruned; the person drops them.

## 6. Storage

### 6.1 SQLite

One database, `~/.claude/ledger-pane/ledger.db`, outside the plugin
folder so the repository never holds the person's data.

**Why SQLite rather than the plugin store.** The plugin store is one JSON
file whose behavior under two sessions writing at once is not
documented, and the person routinely runs sessions in parallel. SQLite in
WAL mode with a busy timeout serializes writers correctly. It is also
queryable from a shell without the pane, and scopes by project with a
column rather than by key encoding. Size was not the reason: a few
hundred bytes an item fits thousands in the store's 4 MiB.

**Access.** A hooks module has no Node and no native modules, so every
read and write runs `/usr/bin/sqlite3 -bail -json <db>` through
`$.process.run`, with the SQL on standard input. User text never becomes
SQL: each statement's values travel as one JSON string literal (its
single quotes doubled), unpacked with `json_extract`. The schema version
is the database's `user_version`; the plugin migrates on open.

If `sqlite3` is missing or the database cannot be opened, capture does
nothing and the pane says why.

**Schema (v1).**

```sql
CREATE TABLE projects (
  root      TEXT PRIMARY KEY,   -- repository root, else session root
  remote    TEXT,               -- origin URL when known; kept for a moved checkout
  first_seen TEXT NOT NULL
);
CREATE TABLE items (
  project    TEXT NOT NULL REFERENCES projects(root),
  id         TEXT NOT NULL,     -- D-XXXX for a decision, the bead ID for a bead
  kind       TEXT NOT NULL CHECK (kind IN ('decision', 'bead')),
  title      TEXT NOT NULL,
  status     TEXT NOT NULL,
  options    TEXT,              -- JSON array, decisions only
  resolution TEXT,
  source     TEXT NOT NULL,     -- shell | question | tool | pane
  promoted_to TEXT,             -- bead ID once promoted
  session_id TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  settled_at TEXT,
  PRIMARY KEY (project, id)
);
CREATE TABLE events (
  seq        INTEGER PRIMARY KEY,
  project    TEXT NOT NULL,
  item_id    TEXT NOT NULL,
  at         TEXT NOT NULL,
  actor      TEXT NOT NULL,     -- agent | person | bd
  action     TEXT NOT NULL,
  detail     TEXT,
  delivered  INTEGER NOT NULL DEFAULT 0
);
```

### 6.2 Project identity

A project is the repository root `$.session.repo()` returns, which for a
worktree is the main checkout's, so every worktree of a repository shares
one ledger. Outside a repository it is `$.session.root()`. The origin URL
is kept alongside so a moved checkout can later be re-linked.

### 6.3 Drawing

`ui.render` draws from an in-memory copy held in `$.state`, never from
the database directly. A render hook may await, and time spent in `$`
calls does not count against its budget, so reading the database while
drawing would work; it is not done because a pane is drawn again on
every resize and state change, and a `sqlite3` process per draw buys
nothing a cached copy does not. Reading the copy from `$.state`
subscribes the pane, so a write redraws it with no explicit invalidate.
The copy is reloaded at session start, after each write, when the pane
opens, and when a turn ends (which picks up writes from parallel
sessions).

## 7. Structure

```
ledger-pane/
  .claude-plugin/plugin.json
  hooks/hooks.json
  hooks/register.tsx      the hooks, the command, the tool, and the pane's drawing
  hooks/store.ts          the only module that touches SQLite
  hooks/capture.ts        parsing bd commands and output, question results
  hooks/model.ts          pure: filtering, grouping, ordering for the pane
  hooks/*.test.ts(x)      the plugin's own tests, sqlite3 and bd stood in for
  integration/            store.ts against a real sqlite3, under node --test
  types/index.d.ts        the items and the $.state contract
  README.md, DEVELOPMENT.md
```

## 8. Checking it

- `claude plugin validate` and `tsc -p` on the plugin folder.
- `claude plugin test` over recorded inputs: `bd create` / `update` /
  `close` output, an answered and a dismissed question, the
  `record_decision` cycle, and `model.ts` views.
- `store.ts` against a throwaway database in the scratch directory: the
  schema, the quoting of hostile text (quotes, newlines, `;`), and two
  writers at once.
- A live session: create a bead, answer a dialog question, have Claude
  open and resolve a decision, resolve one from the pane and see Claude
  told of it, then start a second session in the same project and see
  the open items carried over.

## 9. Before building: the repository

The ledger is built in its final home, so the repository is restructured
first. Each step that moves folders or edits `~/.claude/settings.json`
is shown and approved before it runs; nothing is deleted without asking.

1. **One marketplace for this repository.** Move
   `adversarial-review-pane/.claude-plugin/marketplace.json` to
   `.claude-plugin/marketplace.json` at the repository root, listing each
   plugin with a relative source (`./plugins/claude-code/<name>`).
   Update `plugins/claude-code/README.md`: it currently says each plugin
   is its own marketplace and that edits need a version bump. The current
   Claude Code reads a directory marketplace's relative-path plugins from
   the folder itself, so an edit needs only `/reload-plugins`. Verify
   that on this build before rewriting the README.
2. **Bring in `email-guard`.** Copy `~/.claude/mods/email-guard` to
   `plugins/claude-code/email-guard`, scan it for secrets, email
   addresses and local paths and clear what is found, add a README, and
   list it in the marketplace.
3. **Point the wovenspec plugins at the wovenspec repository.** Both are
   already committed under `wovenspec/plugins/claude-code/`, and those
   copies are newer than the ones in `~/.claude/mods` (their `DESIGN.md`
   and `DEVELOPMENT.md` are later edits). What Claude Code loads today is
   the older `~/.claude/mods` copy. Give the wovenspec repository its own
   marketplace for its plugins, on a wovenspec branch of its own, not
   mixed into unrelated work.
4. **Settings.** In `~/.claude/settings.json`, replace the
   `adversarial-review-mods` and `wovenspec-mods` marketplaces with the
   two repository marketplaces, and remove `CLAUDE_CODE_PLUGIN_DIRS`.
   Reinstall from the new marketplaces and confirm with
   `claude plugin list`.
5. **Retire `~/.claude/mods`.** Once every plugin loads from its
   repository, ask before deleting the old copies.

## 10. Settled by trial

Each was checked against a real run before any code was written.

- **`bd`'s output.** Recorded from `bd` 1.2.2 in a throwaway database:
  the forms §3.1 parses, ID-prefix matching, dotted child IDs, and
  `show --json` leaving out IDs it cannot find. `capture.ts`'s tests use
  these recordings as fixtures.
- **Subagent calls.** A probe plugin on `tool.call` for `Bash`, run under
  `claude -p` with a subagent, saw both calls: the main loop's with no
  `agentId`, the subagent's with its own, each with the command's
  output.
- **Drawing.** Settled from the API's own documentation: render hooks
  may await, and `$` calls are off the hook's budget (§6.3).
