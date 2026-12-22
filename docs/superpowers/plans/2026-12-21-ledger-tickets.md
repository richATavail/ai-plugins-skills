# Ledger Tickets (Stage 1) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The Claude plugin tracks tickets from any tracker, with commands the person configures to refresh and read them, and beads work exactly as they do now.

**Architecture:** The `bead` kind becomes `ticket`, identified by project, tracker and ID; a bead is a ticket whose tracker is `bd`. Two new pure modules check what `record_ticket` is given (`tickets.ts`) and read the person's tracker settings (`trackers.ts`). `store.ts` keeps all SQL, `beads.ts` all knowledge of `bd`, `register.tsx` the wiring.

**Tech Stack:** TypeScript, the Claude Code mods API, `sqlite3`, `bd`.

**Spec:** `docs/superpowers/specs/2026-12-21-ledger-tickets-and-agents-design.md`, stage 1 only.

## Global Constraints

- Paths are relative to `plugins/claude-code/ledger-pane/`.
- Only `store.ts` holds SQL. Only `beads.ts` knows `bd`. No code names `gh`, `glab` or any other tracker's tool; they appear only in the README's examples and in test data.
- Modules other than `register.tsx` import nothing from Claude Code at run time, since other tools will be built from them.
- `DESIGN.md` is authoritative: each task edits its sections first, then the code.
- User text never becomes SQL (`literal`). Tracker commands run as argument lists, never through a shell.
- No bead identifiers in code comments. American spelling. Tests and declarations carry a comment saying why, as their neighbors do.
- **No commit until the person has reviewed the whole epic and approved.** No commit trailers.

## Checks

Every "run the checks" step means these four, started together in one call. Expected: all pass.

```bash
claude plugin validate . &
claude plugin test . &
npx --yes -p typescript@5.6.3 tsc --noEmit -p . &
node --test integration/*.integration.ts &
wait
```

While working on one module, `claude plugin test .` alone takes about 30 seconds.

## Review Focus

- A ticket title or command output holding terminal escape codes: shown as plain text, never acted on by the terminal (Task 3).
- One tracker hanging: a refresh gives up on it after one 15-second limit, not one per ticket (Task 3).
- Two trackers with the same ID in one project: selecting, expanding, moving or clearing one never touches the other (Tasks 1 and 2).
- A settings file that is missing, empty or not JSON: beads and decisions still work; a missing file is not an error (Task 3).
- An ID containing the text `{url}`: placeholders are filled once and never expanded again (Task 3).

---

### Task 1: Beads become tickets in the database, with nothing visible changed

**Files:**
- Modify: `types/index.d.ts`, `hooks/store.ts`, `hooks/model.ts`, `hooks/tiers.ts`, `hooks/query.ts`, `hooks/register.tsx`, their tests, `DESIGN.md` (§2.1, §3, §8.1, §8.2, §10, §11), `DEVELOPMENT.md`
- Create: `integration/harness.ts`, `integration/migrations.integration.ts`, `integration/tiers.integration.ts`, `integration/items.integration.ts`
- Remove, once its tests have moved: `integration/store.integration.ts` (**ask the person before deleting it**)

**Interfaces — produces:**

```ts
// types/index.d.ts
type ItemCommon = { …; tracker: string }            // '' for a decision, 'bd' for a bead
type TicketItem = ItemCommon & {
  kind: 'ticket'
  status: string            // the tracker's word; '' when none was reported
  url: string | null
  reportedAt: string        // when the status was last reported
  checkedAt: string | null  // when a command last asked, whether or not it succeeded
}
type Item = DecisionItem | TicketItem
type ItemKey = { project: string; tracker: string; id: string }
type RowKey = … | { row: 'item'; project: string; tracker: string; id: string }

// hooks/model.ts
isOutstanding(item: Item): boolean                  // settledAt === null, for both kinds
isSameItem(a: ItemKey, b: ItemKey): boolean

// hooks/store.ts
SCHEMA_VERSION = 4
type TicketState = { id: string; title: string | null; status: string; isOpen: boolean }
type NewTicket = { tracker: string; id: string; title: string; status: string; isOpen: boolean; url: string | null; source: Source }
trackTicket(run, key: SessionKey, ticket: NewTicket, actor: Actor, sessionId: string, now: string): Promise<void>
refreshTickets(run, project: string, tracker: string, states: TicketState[], now: string): Promise<void>
trackedTickets(run, project: string, tracker: string): Promise<string[]>   // every one not 'gone'
type Actor = 'agent' | 'person' | 'tracker'
```

`trackTicket`, `refreshTickets` and `trackedTickets` replace `trackBead`, `refreshBeads` and `trackedBeads`. A bead `bd` no longer finds is passed as `{ id, title: null, status: 'gone', isOpen: false }`; `closed` is the only other `bd` status that is not open.

- [ ] **Step 1: Split the integration tests** so they run in parallel. Move `fresh`, `ready`, `link`, `itemsOf`, `decision` and the constants to `harness.ts`; put schema and migration tests in `migrations`, topic, session, clear and prune tests in `tiers`, the rest in `items`. Count tests before and after: the numbers must match. Run them; expected: all pass, in well under the 3 minutes one file takes.
- [ ] **Step 2: Update the `DESIGN.md` sections** listed above from the spec.
- [ ] **Step 3: Write the failing migration tests.** Record a version 3 database as SQL, as `FIRST_SCHEMA` does, holding: an open and a closed bead, a `closed` bead whose `settled_at` is null, an open decision with an `answered` event, a promoted decision, an undelivered event by the person, and an event by `bd`. After `open`:

```ts
// every row is kept; beads gain their tracker, decisions an empty one
assert.deepEqual(byId('ws-a1'), { …, kind: 'ticket', tracker: 'bd', url: null, reportedAt: <its updated_at>, checkedAt: null })
assert.equal(byId('D-AAAA').tracker, '')
assert.equal(isOutstanding(closedBeadWithNoSettledAt), false)   // settled_at filled from updated_at
assert.deepEqual(answeredDecision.answer, { kind: 'option', option: 'SQLite', at: NOW })
assert.equal((await takeNotes(run, 's1')).length, 1)            // still waiting, once
// event rows keep their seq and order; actor 'bd' reads 'tracker'
```

Also: versions 1 and 2 still migrate all the way; two opens racing over version 3 both succeed.

- [ ] **Step 4: Write the failing version-rule tests.**

```ts
// a newer database that says version 4 can still use it is opened
user_version = 5, oldest_reader = 4  → open resolves, user_version stays 5
user_version = 5, oldest_reader = 5  → rejects /the database has schema 5; this plugin reads 4/
// a kind this version does not know is left out of load, never read as a decision
INSERT … kind 'milestone'            → load(run).items lacks it
```

- [ ] **Step 5: Write the failing identity tests.** With `trackTicket`, add `jira` `X-1` and `azure` `X-1` to one project. Both load; `clearItem`, `moveItem` and `untrack` on one leave the other's row and events; tracking `jira` `X-1` again changes nothing.
- [ ] **Step 6: Run the integration tests.** Expected: the new ones FAIL.
- [ ] **Step 7: Implement the schema.** `items` gains `tracker TEXT NOT NULL DEFAULT ''`, `url TEXT`, `reported_at TEXT`, `checked_at TEXT`, primary key `(project, tracker, id)`, and loses the `CHECK` on `kind`. `events` gains `tracker TEXT NOT NULL DEFAULT ''` and loses the `CHECK` on `actor`; both are rebuilt by copy, `seq` included. A one-row table `compatibility (oldest_reader INTEGER NOT NULL)` holds 4. `load` selects only kinds `decision` and `ticket`.
- [ ] **Step 8: Make `open` migrate one version at a time**, each step in its own transaction ending in its `user_version`, reading the version again after each. When a step fails and the version has moved on, another session did it: continue. When it has not, throw.
- [ ] **Step 9: Carry the tracker everywhere an item is named.** Every SQL match on an item's ID also matches `tracker`, in `items` and `events`. Every comparison of an item's project and ID in `register.tsx` and `tiers.ts` uses `isSameItem`. The list of these is what `grep -n "\.id === " hooks/*.ts hooks/*.tsx` finds. Rename `Counts.beads` to `Counts.tickets`.
- [ ] **Step 10: Keep what a person and Claude see as it was.** A `bd` ticket still reads `bead` in `query_ledger`'s lines, rows look the same, and `bd` capture, refresh, `bd show` and promotion are unchanged. Existing assertions on visible text in `hooks/*.test.ts(x)` must pass **unedited**; only fixtures and SQL script matches may change.
- [ ] **Step 11: Run the checks.**

### Task 2: Record, list and settle tickets from any tracker

**Files:**
- Create: `hooks/tickets.ts`, `hooks/tickets.test.ts`
- Modify: `hooks/store.ts`, `hooks/query.ts`, `hooks/model.ts`, `hooks/tiers.ts`, `hooks/register.tsx`, their tests, `integration/items.integration.ts`, `DESIGN.md` (§3, §4, §5.2 to §5.4, §7, §9)

**Interfaces:**
- Consumes: Task 1's types and store functions.
- Produces:

```ts
// hooks/tickets.ts, pure
type TicketRequest = { tracker: string; id: string; title: string | null; url: string | null; status: string | null; isOpen: boolean | null }
TICKET_SCHEMA                                      // tracker and id required
ticketRequest(input: Readonly<Record<string, unknown>>): TicketRequest | { refusal: string }
ticketDetail(item: TicketItem): string             // title, link, then status and date, a line each

// hooks/store.ts; false when the project has no such ticket
type TicketChange = { title?: string; url?: string; status?: string; isOpen?: boolean }
updateTicket(run, key: ItemKey, change: TicketChange, actor: Actor, sessionId: string, now: string): Promise<boolean>

// hooks/model.ts
rowLabel(item: Item, isCarried: boolean, liveTrackers: ReadonlySet<string>): string
statusText(item: TicketItem, isLive: boolean): string
```

- [ ] **Step 1: Update the `DESIGN.md` sections.**
- [ ] **Step 2: Write the failing `ticketRequest` tests.**

```ts
expect(ticketRequest({ tracker: 'Jira', id: 'PROJ-41', title: 'Fix\nlogin' })).toEqual({ tracker: 'jira', id: 'PROJ-41', title: 'Fix login', url: null, status: null, isOpen: null })
expect(ticketRequest({ id: 'X-1' })).toEqual({ refusal: 'tracker must be a name such as github or jira: letters, digits, - and _.' })
expect(ticketRequest({ tracker: 'jira', id: '-rf' })).toEqual({ refusal: 'id must not start with "-" or contain spaces.' })
expect(ticketRequest({ tracker: 'jira', id: 'a b' })).toEqual({ refusal: 'id must not start with "-" or contain spaces.' })
expect(ticketRequest({ tracker: 'jira', id: 'X-1', url: 'http://x.test/1' })).toEqual({ refusal: 'url must be an https address.' })
expect(ticketRequest({ tracker: 'jira', id: 'X-1', is_open: 'no' })).toEqual({ refusal: 'is_open must be true or false.' })
```

Control characters in `id` or `url` are refused as spaces are; in `title` and `status` they are removed.

- [ ] **Step 3: Write the failing display tests**, for a ticket reported Dec 21:

```ts
rowLabel(bead in_progress, false, live)              // '● ps-rff Let Claude query [in_progress]'
rowLabel(jira 'In Progress', false, new Set())       // '● jira PROJ-41 Fix login [In Progress, as of Dec 21]'
rowLabel(github 'OPEN', false, new Set(['github']))  // '● github owner/repo#12 Fix the parser [OPEN]' when checkedAt equals reportedAt
rowLabel(jira with status '', false, new Set())      // '● jira PROJ-41 Fix login'
```

`as of` is left out only when the tracker is live and `checkedAt === reportedAt`. It never appears for `bd`.

- [ ] **Step 4: Write the failing `query_ledger` tests.** `kind` accepts `ticket`; `bead` means tickets of `bd`. Lines and headings:

```
Topic "Parser" (tickets only): 2 open
ws-a  bead  in_progress  Bead ws-a
jira PROJ-41  ticket  open  Fix login (In Progress, as of Dec 21)
```

`id: 'PROJ-41'` answers that line, its link and its session; if several trackers have the ID, each in turn. A bead's ID is still refused with the `bd show` command.

- [ ] **Step 5: Write the failing `record_ticket` tests** in `register.test.tsx`, and `updateTicket`'s in the integration file:
  - New ticket: `{ result: 'Tracking jira PROJ-41.' }`, filed in this session's ledger session, open unless `is_open` is false.
  - New without a title: denied, `title is needed: jira PROJ-41 is not tracked yet.`
  - Already tracked: `{ result: 'Updated jira PROJ-41.' }`; fields not given are unchanged, and it stays in its session. `status` or `is_open` moves `reportedAt`; `title` or `url` alone does not.
  - Tracker `bd`: title and status come from `bd`, whatever was given. One `bd` does not find is denied, `bd has no bead ws-zz.`; when `bd` does not answer, denied with its reason.
  - Database unavailable: denied, as `record_decision` is.
- [ ] **Step 6: Write the failing pane tests.** An open `jira` ticket offers `r` labeled `done`; pressing it settles the ticket and Claude hears of it with the next prompt; a settled one offers `o`. A bead offers neither. Expanding a `jira` ticket shows `ticketDetail`; expanding a bead still runs `bd show`.
- [ ] **Step 7: Run `claude plugin test .`** Expected: the new tests FAIL.
- [ ] **Step 8: Implement**, registering `record_ticket` beside `record_decision` with this description: `Records a ticket (issue, work item) in the person's ledger pane, or updates one already there: any tracker, such as github, gitlab, jira or azure. Include the repository in a GitHub or GitLab id (owner/repo#12), and the url when there is one. Beads created with bd in the shell are recorded on their own.` Changes by the person use the actions `resolved` and `reopened`. `liveTrackers` is an empty set until Task 3.
- [ ] **Step 9: Add to `PROMPT_SECTION`**, before the sentence on `query_ledger`: `When you create or close a ticket in a tracker other than bd, record it with mcp__ledger-pane__record_ticket.`
- [ ] **Step 10: Make the wording neutral.** `Raised in S-3PZ8 "Oct 22", Oct 22` replaces the text naming a Claude Code session; `Edited, Oct 23` replaces `Edited by Claude, Oct 23`. Texts saying beads in `bd` are untouched say `tickets in their trackers are untouched`. Update the assertions on these texts, and only these.
- [ ] **Step 11: Run the checks.**

### Task 3: Commands the person configures

**Files:**
- Create: `hooks/trackers.ts`, `hooks/trackers.test.ts`
- Modify: `hooks/register.tsx`, `hooks/register.test.tsx`, `hooks/store.ts`, `hooks/model.ts`, `types/index.d.ts` (state), `integration/items.integration.ts`, `.claude-plugin/plugin.json`, `DESIGN.md` (§5.3, §9, §10, §11)

**Interfaces:**
- Consumes: `TicketItem`, `TicketState`, `refreshTickets`, `ticketDetail`, `rowLabel`'s `liveTrackers`.
- Produces:

```ts
// hooks/trackers.ts, pure: it is given the settings' text and does not know where it came from
type StatusCommand = { run: string[]; title: string | null; state: string; closed: string[] }
type TrackerCommands = { links: string[]; status: StatusCommand | null; content: string[] | null }
type TrackerSettings = { trackers: ReadonlyMap<string, TrackerCommands>; problems: string[] }
parseTrackers(text: string): TrackerSettings
commandFor(argv: readonly string[], ticket: { id: string; url: string | null }, links: readonly string[]): { argv: string[] } | { failure: string }
readStatus(ran: CommandResult, status: StatusCommand, id: string): TicketState | { failure: string }
ticketsToCheck(items: readonly Item[], project: string, settings: TrackerSettings, now: string): TicketItem[]
plainText(text: string): string   // drops escape sequences and control characters, keeps \n and \t

// hooks/store.ts: a check that failed; status, reportedAt and standing are left alone
markChecked(run, keys: ItemKey[], now: string): Promise<void>
```

- [ ] **Step 1: Update the `DESIGN.md` sections.**
- [ ] **Step 2: Write the failing `parseTrackers` tests** with the spec's `gitlab` example, which parses with no problems. One bad entry is left out with a problem naming it, and the others are kept:

| Entry | Problem |
|---|---|
| not JSON | `the tracker settings are not valid JSON` (no trackers) |
| `bd` | `bd: built in, and cannot be redefined` |
| `run` or `content` empty or not a list of text | `gitlab: status.run must be a list of text` (or `content`) |
| a command using `{url}` with no `links` | `gitlab: links is needed, since a command uses {url}` |
| `state` or `closed` missing | `gitlab: status needs state and closed` |

- [ ] **Step 3: Write the failing `commandFor` tests.**

```ts
expect(commandFor(['t', '--id={id}', '{url}'], { id: 'a{url}b', url: 'https://x.test/1' }, ['https://x.test/'])).toEqual({ argv: ['t', '--id=a{url}b', 'https://x.test/1'] })
expect(commandFor(['t', '{url}'], { id: 'a', url: null }, ['https://x.test/'])).toEqual({ failure: 'this ticket has no link' })
expect(commandFor(['t', '{url}'], { id: 'a', url: 'https://y.test/1' }, ['https://x.test/'])).toEqual({ failure: 'its link does not start with an address in links' })
```

Links are compared after `new URL(url).href`, so `https://x.test@y.test/` does not match `https://x.test/`.

- [ ] **Step 4: Write the failing `readStatus`, `ticketsToCheck` and `plainText` tests.**
  - `{"title":"T","state":"CLOSED"}` with `closed: ['closed']` gives `{ title: 'T', status: 'CLOSED', isOpen: false }`: states compare without regard to case. A nonzero exit fails with the first line of standard error; output that is not a JSON object fails with `the command did not print a JSON object`; a missing state fails with `the output has no "state"`.
  - `ticketsToCheck`: only this project's open tickets whose tracker has a status command; none checked in the last five minutes; never-checked first, then longest ago; 20 at most.
  - `plainText('\u001b[31mred\u001b[0m\u0007\n\tx')` is `'red\n\tx'`.
- [ ] **Step 5: Write the failing wiring tests** in `register.test.tsx`, with the stand-in answering a made-up tool `trk`:
  - Opening the pane draws it first, then runs `trk` for an open ticket and shows its new status.
  - `query_ledger` waits for the refresh; with `kind: 'decision'` nothing runs.
  - A failure keeps the status and shows `as of`; the ticket is never closed or marked gone.
  - Six tickets, `trk` never answering: at most four calls are made, and `query_ledger` still answers.
  - Expanding runs the content command and shows its output through `plainText`; a failure shows the reason, then `ticketDetail`.
  - Commands run in the person's home folder, not the project's.
  - No settings file: no message. A bad one: the pane shows `Tracker settings: <problem>`, and beads are still refreshed.
  - `trackers_file` set: that file is read, with a leading `~/` expanded.
  - A live tracker's ticket offers neither `r` nor `o`.
- [ ] **Step 6: Run `claude plugin test .`** Expected: the new tests FAIL.
- [ ] **Step 7: Implement `trackers.ts` and `markChecked`.** Fill both placeholders in one pass over each argument.
- [ ] **Step 8: Implement the wiring.** Add the option `trackers_file` (type `file`, not required) to `plugin.json`. Read the file with `$.fs.read` at each refresh and each expand, checking its signature and how it reports a missing file in `.claude-plugin/types/`. Default: `~/.claude/ledger-pane/trackers.json`. Refresh four at a time with a 15-second limit each; once a tracker's command cannot start or times out, skip its remaining tickets for that refresh. Show titles through `plainText` too.
- [ ] **Step 9: Run the checks.** Then `grep -nE "\b(gh|glab)\b" hooks/*.ts hooks/*.tsx | grep -v test` must print nothing.

### Task 4: Document it, and check it live

**Files:** `README.md`, `DEVELOPMENT.md`, `DESIGN.md` (§14, §15), `.claude-plugin/plugin.json`, `../README.md` if it describes the plugin

- [ ] **Step 1: `plugin.json`:** version `2.0.0`; the description says tickets rather than beads.
- [ ] **Step 2: `README.md`:** tickets from any tracker and `record_ticket`; the pane's rows, `r` and `o`; the tracker settings, with entries to copy for GitHub and GitLab, labeled as examples to keep up to date yourself; the safety rules and their limit, from the spec; what a session still running 1.0.0 does after the upgrade; its SQL example, checked against version 4.
- [ ] **Step 3: `DEVELOPMENT.md`:** the new files, the checks run together, and the rule for `oldest_reader`: raise it only when an older version would misread the database. **`DESIGN.md`:** matrix rows and a change-log entry.
- [ ] **Step 4: Try the migration on a copy of the real database.** Copy it with `sqlite3 ~/.claude/ledger-pane/ledger.db ".backup <scratchpad>/ledger.db"`, open the copy through `store.ts`, and compare counts of items by kind and status, events, topics, sessions and links with the original. All must match, with `bead` read as `ticket`.
- [ ] **Step 5: Back up the real database the same way, tell the person, and ask before `/reload-plugins`:** loading the new version migrates it, and 1.0.0 cannot open it again.
- [ ] **Step 6: Check live.** Create a bead and expand it. Have Claude record a real public GitHub issue; with the README's `gh` entry, see its status refresh and expand it; without the entry, see `as of`. Mark a `jira` ticket done and reopen it. If `glab` is not installed, the README says its entry is untested.
- [ ] **Step 7: Run the checks, then stop and present the epic for review.** Commits, closing beads and pushing each wait for approval. Tasks 1 to 3 change the same files, so one commit for the epic is proposed.
