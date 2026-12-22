# query_ledger Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give Claude one read-only tool, `query_ledger`, that lists the ledger's beads and decisions by status and topic, replacing `record_decision`'s `list`.

**Architecture:** A new pure module, `hooks/query.ts`, checks the input and composes the answer. `hooks/register.tsx` registers the tool, refreshes beads, reloads the ledger and calls it. No schema change.

**Tech Stack:** TypeScript, the Claude Code hooks API, `sqlite3`, `bd`.

**Spec:** `docs/superpowers/specs/2026-12-21-ledger-query-design.md`

## Global Constraints

- All paths below are relative to `plugins/claude-code/ledger-pane/`.
- `query.ts` is pure; only `store.ts` holds SQL and only `beads.ts` knows `bd`.
- The plugin's version goes from `0.5.0` to `1.0.0`: removing `list` is a breaking change.
- No bead identifiers in code comments. American spelling.
- Tests and declarations carry a comment saying why, as their neighbors do.
- **No commit until the person has reviewed the working tree and approved.** Both tasks ship as one commit, since the first alone changes nothing a user can see.

## Changed after review

The person changed the design once Tasks 1 and 2 were built: lists carry IDs and titles only, closed items are capped by `limit`, an answer given in the pane is shown, and `id` returns one decision in full. The spec holds the present design. Where Task 1's expected texts show options, outcomes or session names on a list line, the spec and `hooks/query.test.ts` supersede them. `queryRequest` returns `ListQuery | { id: string } | { refusal }`, and `decisionAnswer(ledger, current, id)` answers the second.

## Review Focus

- `bd` missing or timing out: cached items plus a warning, never an empty list (Task 2).
- The database failing after session start: a refusal, never old state shown as current (Task 2).
- A title or outcome containing line breaks: still one line per item (Task 1).
- A same-named topic in another project: never matched, and its items never listed (Task 1).
- A call still using `record_decision` `list`: a refusal naming `query_ledger` (Task 2).

---

### Task 1: Check a query and compose its answer

**Files:**
- Create: `hooks/query.ts`
- Test: `hooks/query.test.ts` (own `session`, `topic`, `decision` and `bead` fixtures, shaped as in `hooks/model.test.ts`)

**Interfaces:**
- Consumes: `isOutstanding(item: Item): boolean` from `./model`; `Ledger` (`{ items, topics, sessions }`) from `./store`; `SessionKey` from `../types`.
- Produces:

```ts
export type LedgerQuery = {
  kind: 'bead' | 'decision' | 'all'
  status: 'open' | 'closed' | 'all'
  scope: 'session' | 'topic' | 'project'
  topic: string | null // as given; null for the session's own
}
export const QUERY_SCHEMA // JSON schema of the four inputs, none required
export const queryRequest: (input: Readonly<Record<string, unknown>>) => LedgerQuery | { refusal: string }
export const queryAnswer: (
  ledger: Ledger, current: SessionKey, query: LedgerQuery, staleBecause: string | null,
) => { text: string } | { refusal: string }
```

- [ ] **Step 1: Write the failing `queryRequest` tests**

```ts
expect(queryRequest({})).toEqual({ kind: 'all', status: 'open', scope: 'topic', topic: null })
expect(queryRequest({ kind: 'bead', status: 'all', topic: ' Parser ' })).toEqual({ kind: 'bead', status: 'all', scope: 'topic', topic: 'Parser' })
expect(queryRequest({ kind: 'epic' })).toEqual({ refusal: 'kind must be one of bead, decision, all.' })
expect(queryRequest({ status: 5 })).toEqual({ refusal: 'status must be one of open, closed, all.' })
expect(queryRequest({ scope: 'all' })).toEqual({ refusal: 'scope must be one of session, topic, project.' })
expect(queryRequest({ topic: '' })).toEqual({ refusal: 'topic must be a topic name or ID.' })
expect(queryRequest({ topic: 'Parser', scope: 'project' })).toEqual({ refusal: 'topic goes only with scope "topic".' })
```

- [ ] **Step 2: Write the failing `queryAnswer` tests**

Fixture: current session `S-0001` in topic `T-1` "Parser"; `S-0002` also in `T-1`; `S-0003` in no topic; `S-0004` in archived `T-2` "Old". Another project has its own "Parser" topic holding an open bead. Items, in this load order: bead `ws-a` `in_progress` (S-0001); decision `D-AAAA` open, options `a`, `b` (S-0001); bead `ws-b` `closed` (S-0002); bead `ws-c` `gone` (S-0001); decision `D-BBBB` resolved, resolution `"use\nSQLite"` (S-0001); bead `ws-d` `open` (S-0003); bead `ws-e` `open` (S-0004). Titles are `Decision <id>` and `Bead <id>`; session names `Session <id>`.

Default query with `status: 'all'`, exact text:

```
Topic "Parser": 2 open, 3 closed
D-AAAA  decision  open  Decision D-AAAA (options: a; b)
ws-a  bead  in_progress  Bead ws-a
D-BBBB  decision  resolved  Decision D-BBBB (outcome: use SQLite)
ws-b  bead  closed  Bead ws-b [S-0002 "Session S-0002"]
ws-c  bead  gone  Bead ws-c
```

The other cases assert:
- `status: 'open'` heads with `Topic "Parser": 2 open` and lists `D-AAAA`, `ws-a`; `'closed'` heads with `Topic "Parser": 3 closed` and lists the other three.
- `kind: 'bead'`, open: `Topic "Parser" (beads only): 1 open`. `kind: 'decision'`: `(decisions only)`.
- `topic: 'pARSER'` and `topic: 'T-1'` answer the same as the default.
- `topic: 'Old'` lists `ws-e`.
- `topic: 'Nope'` → `{ refusal: 'No topic "Nope" in this project. Its topics: Parser.' }`; with no active topics → `'No topic "Nope" in this project. It has no active topics.'`
- `scope: 'session'` heads with `This session:` and leaves out `ws-b`; `scope: 'project'` heads with `This project:` and includes `ws-d` and `ws-e` but nothing of the other project.
- From `S-0003`, the default heads with `This session (in no topic): 1 open` and lists only `ws-d`.
- An empty ledger with the current session answers exactly `This session (in no topic): 0 open`.
- `staleBecause: 'timed out'` adds the last line `Warning: bead statuses may be stale: timed out`.

- [ ] **Step 3: Run `claude plugin test .`** Expected: FAIL, `./query` not found.
- [ ] **Step 4: Implement `hooks/query.ts`** to the interfaces above. Collapse each run of whitespace in titles, options, outcomes and session names to one space. `QUERY_SCHEMA`'s descriptions state each default and define open and closed as the spec does.
- [ ] **Step 5: Run `claude plugin test .`** Expected: PASS.

### Task 2: Register the tool, retire `list`, and document it

**Files:**
- Modify: `hooks/register.tsx`, `hooks/model.ts`, `.claude-plugin/plugin.json`, `README.md`, `DESIGN.md`, `DEVELOPMENT.md`
- Test: `hooks/register.test.tsx`, `hooks/model.test.ts`

**Interfaces:**
- Consumes: Task 1's `QUERY_SCHEMA`, `queryRequest`, `queryAnswer`.
- Produces: the tool `mcp__ledger-pane__query_ledger`. In `register.tsx`:

```ts
// null once the beads are fresh (or none is tracked), else why they are not
async function refreshTracked($: EngineInterface, project: string): Promise<string | null>
// whether the state now holds what the database does
async function reload($: EngineInterface): Promise<boolean>
async function serveQuery($: EngineInterface, input: Readonly<Record<string, unknown>>): Promise<{ result: string } | { deny: string }>
```

- [ ] **Step 1: Write the failing tests in `register.test.tsx`**

Add `callQuery`, like `callLedger`, for the new tool name. Stand in one tracked bead `ws-a`: `trackedBeads`' script answers `[{"id":"ws-a"}]`, and `load`'s items script answers its full row.
- `bd` answering: the result contains `ws-a`; one `bd list` ran, before the last items load; a refresh script was sent to `sqlite3`.
- `bd` printing `Error: timed out`: the result still contains `ws-a` and ends with `Warning: bead statuses may be stale: bd list exited 0 without a list`.
- `{ kind: 'decision' }`: `calls.bd` stays empty.
- `{ kind: 'epic' }`: denied with Task 1's refusal, and `calls.bd` stays empty.
- The items load failing after a good start: `deny` matches `/could not be read/`.
- The database failing from the start: `deny` matches `/unavailable/`. Move the existing broken-database assertion from `{ action: 'list' }` to `callQuery($, {})`, and keep one for `record_decision` using `{ action: 'open', title: 'x' }`.

- [ ] **Step 2: Change the `model.test.ts` tests**

Remove the `decisionList` test, whose cases Task 1 now covers. Add:

```ts
expect(toolRequest({ action: 'list' })).toEqual({ refusal: 'action must be one of open, edit, resolve, drop. To list items, call query_ledger.' })
expect(TOOL_SCHEMA.properties.action.enum).not.toContain('list')
expect(PROMPT_SECTION).toContain('mcp__ledger-pane__query_ledger')
```

- [ ] **Step 3: Run `claude plugin test .`** Expected: the new assertions FAIL.
- [ ] **Step 4: Remove `list` from `model.ts` and `register.tsx`**: the enum value, the `scope` input, `ListScope`, the request variant, its parsing, `decisionList`, and the `serveTool` case. Use the refusal above for every unknown action. Drop "list the open ones" from the tool's description.
- [ ] **Step 5: Replace `PROMPT_SECTION`'s sentence about `list`** with: `To see what the ledger holds, for example after compaction, call mcp__ledger-pane__query_ledger: it lists beads and decisions, open ones in this session's topic by default, or closed ones, another topic, this session or the whole project.`
- [ ] **Step 6: Implement `serveQuery`** in this order: `ensureCurrent` (refuse as `serveTool` does when null); `queryRequest`; `refreshTracked` unless `kind` is `decision`; `reload`, refusing with `The ledger could not be read: <errorAtom's message>.` when false; `queryAnswer`. Existing callers of `refreshTracked` and `reload` ignore the new return values.
- [ ] **Step 7: Register the tool** beside `record_decision`, with `isDeferred: false`, its own `tool.call` hook, and this description: `Lists what the person's decision ledger holds: the beads and decisions captured in this session's topic, another topic, this session or the whole project, by status. Read-only. Beads it did not capture, and closed items since pruned or cleared, are not listed; bd has every bead.`
- [ ] **Step 8: Update the documents.**
  - `plugin.json`: version `1.0.0`.
  - `README.md`: under "What it tracks", what Claude can query and the limits. In "Where it keeps things", keep the SQL for the person's own use.
  - `DESIGN.md`: §4.3 loses `list`; a new §4.4 gives the tool's inputs, output, freshness and refusals from the spec; §7 gains a row and an example; §10's file list gains `query.ts`; §11 replaces "each `list` scope"; the matrix row "`record_decision` `list` scopes" becomes "`query_ledger`"; §15 gains a 2026-12-21 entry, which says `list` is removed, what replaces it, and that this makes the version `1.0.0`.
  - `DEVELOPMENT.md`: a layout row for `query.ts`, and both tools in `register.tsx`'s row.
- [ ] **Step 9: Run every check**, from the plugin folder:

```bash
claude plugin validate .
claude plugin test .
npx --yes -p typescript@5.6.3 tsc --noEmit -p .
node --test integration/store.integration.ts
```

Expected: all pass. `grep -rn "decisionList\|ListScope" hooks` prints nothing.

- [ ] **Step 10: Check it live** after `/reload-plugins`: query this topic with `status` `open`, `closed` and `all`, and compare the item IDs with a read-only SQL query of the same topic. Query a topic that does not exist and see the refusal.
- [ ] **Step 11: Stop and present the changes for review.** Commit, close the bead and push only as each is approved.
