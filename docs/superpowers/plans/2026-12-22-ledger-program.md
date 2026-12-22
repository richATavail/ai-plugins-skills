# Ledger program, stages 1 and 2: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Agents other than Claude record to and read the person's ledger through a Rust MCP server, and answers given in Claude Code's pane reach the agent that asked.

**Architecture:** Stage 1 changes the TypeScript plugin so that items raised through the server are answered to their own agent, and adds JSON cases that pin the ledger's rules. Stage 2 adds a Rust crate whose library holds those rules, checked by the same cases, with a thin MCP server over it. Both open the same SQLite file directly.

**Tech stack:** TypeScript (Claude Code hooks module, `sqlite3`); Rust 2024, `rmcp` 3, `rusqlite` (bundled), `tokio`, `serde_json`, `clap`, `jiff`, `regex`, `getrandom`, `thiserror`.

**Spec:** `docs/superpowers/specs/2026-12-22-ledger-mcp-server-design.md`. For the ledger's rules, `plugins/claude-code/ledger-pane/DESIGN.md`.

**Not in this plan:** stage 3 (packages, setup guide) and stage 4 (the plugin onto the program). Each gets its own plan once stage 2 has been used.

## Global constraints

- No change to the database's schema: version 4, `oldest_reader` 4.
- An item raised through the server has `session_id` = `mcp:` + its first ledger session's ID, and that ID's row in `session_links.claude_session` is the same text.
- Every write is one `BEGIN IMMEDIATE` transaction with a 5-second busy timeout. Text never becomes SQL.
- Times are `YYYY-MM-DDTHH:MM:SS.mmmZ`. `options` is compact JSON. NUL becomes U+FFFD. Both programs compare these as text.
- No tool moves, clears, files or reopens anything.
- No special handling for weaker models.
- An event of a server call that gives no `session` has `session_id` `mcp:`, with nothing after it.
- Tool descriptions hold no sample ID.
- Tests never open `~/.claude/ledger-pane`.
- `DESIGN.md` is edited before the code it describes. American spelling. No bead IDs in code or comments. No commit trailers.
- Rust: `unsafe_code = "forbid"`, `missing_docs = "deny"`, tabs, 80 columns, as in wovenspec's `rustfmt.toml`; every private item documented too.
- Each stage ends with its checks, an independent review, and the person's review before any commit.

## Review focus

What the spec implies and is most likely to bite, each pinned to a task:

1. The person reopens a decision they had answered: the agent must not be told the old answer again. (Task 2)
2. The person clears a whole project while an agent's chat is open: its next call must say what happened and how to go on. (Tasks 3, 8)
3. Claude queries the topic and sees another agent's answered decision: it must not settle it. (Task 4)
4. An agent gives the ledger session it saw in a query, which is Claude's: refused, and nothing written. (Task 7)
5. The plugin upgrades or creates the database while the server runs: the next call works or says why. (Task 6)

---

# Stage 1: the plugin (ledger-pane 2.4.0)

Worktree on a branch `ledger-agents`. Checks, together, from the plugin folder: `claude plugin validate .`; `claude plugin test .`; `npx --yes -p typescript@5.6.3 tsc --noEmit -p .` (one known TS2339); `node --test integration/*.integration.ts`.

### Task 1: the shared cases

**Files:**
- Create: `contract/ledger-pane/README.md`, `contract/ledger-pane/written/*.json`, `contract/ledger-pane/accepted/{record_decision,record_ticket}.json`
- Create: `plugins/claude-code/ledger-pane/integration/contract.integration.ts`
- Modify: every `from './x'` in `hooks/` to `from './x.ts'` (`.tsx` files import `.ts` ones); `tsconfig.json`
- Modify: `DEVELOPMENT.md`

**Interfaces (the format, which task 5 reads in Rust):**

```jsonc
// written/<name>.json
{
  "why": "one sentence",
  "start": {                       // rows put in as they are; any may be left out
    "sessions": [{ "id": "S-0001", "topic": null, "raiser": "mcp:S-0001" }],
    "topics":   [{ "id": "T-0001", "name": "Parser", "archived": false }],
    "items":    [{ "id": "D-0001", "...": "columns of items" }],
    "events":   [{ "item_id": "D-0001", "actor": "person", "action": "answered", "detail": "SQLite" }]
  },
  "steps": [
    { "do": "open", "as": "$d", "session": "S-0001", "title": "Which store?", "options": ["SQLite"], "gives": { "kind": "opened" } },
    { "do": "settle", "id": "$d", "status": "resolved", "resolution": "SQLite", "gives": { "kind": "settled" } }
  ],
  "end": { "items": [{ "id": "$d", "status": "resolved", "resolution": "SQLite", "is_settled": true }],
           "events": [{ "item_id": "$d", "actor": "agent", "action": "opened", "detail": null }] }
}
// accepted/<tool>.json
[{ "input": { "tracker": "Jira", "id": " P-1 " }, "reads": { "tracker": "jira", "id": "P-1" } },
 { "input": { "tracker": "jira", "id": "-x" }, "refused": true }]
```

`do` is one of `open`, `edit`, `settle`, `track`, `update`, `answers`, `take`. The project is `/work/project`. Times are not compared, only whether one is set. `$name` stands for an ID a step made.

- [ ] **Step 1:** Add to `tsconfig.json`: `"compilerOptions": { "allowImportingTsExtensions": true, "noEmit": true }`. Change the imports. Run the four checks. Expected: 275 and 76 pass, only the known type error. (Tried on 2026-12-22; it works in all three.)
- [ ] **Step 2:** Write the cases for today's rules: open; edit (made, unchanged, settled, missing); settle (first, already, missing); track (new, already there); update (status, standing only, title and link); an ID in two trackers; hostile text in each text field. `accepted`: every refusal in `ticketRequest` and `toolRequest`, and one accepted input for each action, leaving out `project`, which the server has not.
- [ ] **Step 3:** Write `contract.integration.ts`: one test for each file, named by it, running `written` through `store.ts` on a fresh database and `accepted` through `ticketRequest` and `toolRequest`. An unknown `do` or column fails.
- [ ] **Step 4:** Run it. Expected: all pass. Then change one rule in a scratch copy (drop `AND status = 'open'` in `settleDecision`). Expected: the settle case fails.

### Task 2: answers that still stand

**Files:** `DESIGN.md` §5.6, §6.6, §8.1; `hooks/store.ts` (`load`, `prune`); `integration/store.integration.ts`, `integration/tiers.integration.ts`; `contract/ledger-pane/written/`

**Interfaces:** Produces the rule for a decision's `answer`: the latest `answered` or `replied` event after the latest `edited` **or `reopened`** one, while the decision is open.

- [ ] **Step 1:** Edit `DESIGN.md`.
- [ ] **Step 2:** Write the failing tests:
  - `an answer from before a reopening no longer counts`: answer, settle, reopen; `item.answer` is `null`; answer again, and it is the new one.
  - `pruning keeps an open decision's latest answer`: an answer and an older one, both past the cutoff; after `prune`, `item.answer` is the latest and one event is left. A settled decision's go as before.
  - A case each in `contract` for the reopened one (`answers` gives `[]`).
- [ ] **Step 3:** Run them. Expected: FAIL.
- [ ] **Step 4:** Change `load`'s subquery to `x.action IN ('edited', 'reopened')`, and `prune`'s event deletion to spare, for each open decision, its last `answered` or `replied` event.
- [ ] **Step 5:** Run the four checks. Expected: pass.

### Task 3: telling the agent that raised it

**Files:** `DESIGN.md` §5.5, §6.5, §8.1; `hooks/store.ts`; `hooks/model.ts`; `hooks/register.tsx`; tests beside each; `types/index.d.ts` (the comment on `sessionId`)

**Interfaces:**
- Produces in `hooks/model.ts`: `isRaisedElsewhere(item: Item): boolean`, true when `item.sessionId` starts with `mcp:`; `toldTo(item: Item, sessionId: string): string`, the raiser for such an item, else `sessionId`.
- `store.clearItem` and `store.clearTier` keep their signatures.

- [ ] **Step 1:** Edit `DESIGN.md`.
- [ ] **Step 2:** Write the failing tests:
  - Plugin: with an item whose `session_id` is `mcp:S-0009`, each of resolve, drop, reopen, promote, untrack, done, reopen of a ticket, and both moves writes `"sessionId":"mcp:S-0009"`; with Claude's own item, `"sessionId":"s1"`. Renaming or filing its session writes `s1`.
  - Integration, `clearItem`: a decision raised by `mcp:S-0009`, answered then resolved with `SQLite`, never told, then cleared: `takeNotes('mcp:S-0009')` gives one note, action `cleared`, detail `resolved: SQLite`. One already told gives detail `item`.
  - Integration, `clearTier` on a session, a topic and a project holding items of `mcp:S-0009`, `mcp:S-0010` and `s1`: one `cleared` note for each `mcp:` raiser, its detail naming its items and what they had not been told; the clearing session gets its note as now.
- [ ] **Step 3:** Run them. Expected: FAIL.
- [ ] **Step 4:** Implement. `register.tsx` passes `toldTo(item, sessionId)` at the eight item calls. In `clearItem` and `clearTier`, gather what each raiser is to be told into a `TEMP` table before the deletes and write the events from it after them, in the same transaction: clearing a project deletes every event it has.
- [ ] **Step 5:** Run the four checks. Expected: pass.

### Task 4: answering another agent's decision in the pane

**Files:** `DESIGN.md` §5.3, §5.6; `hooks/register.tsx` (`answerWith`, `draftReply`, the option rows); `hooks/model.ts` (`answerLine`); `hooks/query.ts`; tests beside each

**Interfaces:** Consumes `isRaisedElsewhere`. State: `replying: ItemKey | null` in `types/index.d.ts`, treated as the other prompts are (`closePrompts`, `isPrompting`).

- [ ] **Step 1:** Edit `DESIGN.md`.
- [ ] **Step 2:** Write the failing tests:
  - Pressing an option of a `mcp:` decision writes the `answered` event, submits no prompt, and toasts `Saved. The agent sees it the next time it uses the ledger; send it a message if it is waiting.` Claude's own still submits.
  - `Something else…` on it opens an `Input` keyed `reply`; submitting text writes a `replied` event and fills no prompt; empty text writes nothing. On a surface with no `Input` the row is not drawn.
  - Its detail reads `Answered (b), Dec 5 · awaiting the agent that raised it`.
  - `query_ledger` lists it as `(answered in the pane: SQLite; awaiting the agent that raised it)`, and in full as `Answered in the pane, Dec 5, awaiting the agent that raised it: SQLite`. Claude's own texts are unchanged.
- [ ] **Step 3:** Run them. Expected: FAIL.
- [ ] **Step 4:** Implement.
- [ ] **Step 5:** `README.md`: a short section, "Decisions from other agents". `plugin.json` 2.4.0. `DESIGN.md` §14, §15. Run the four checks. Expected: pass.

**Stage 1 ends:** independent review; the person's review; commit; the person tries `claude --plugin-dir <worktree's plugin folder>` with a decision of `mcp:` put into a copy of a ledger; push and release only when approved.

---

# Stage 2: the program

New worktree on a branch `ledger-program`, from `main` after stage 1. Checks, from `ledger-pane/`: `cargo fmt -- --check`; `cargo clippy --all-targets -- -D warnings`; `cargo test`; `cargo doc --no-deps`.

```
ledger-pane/
  Cargo.toml  rustfmt.toml  README.md
  src/lib.rs        contents only
  src/main.rs       the command line
  src/text.rs       text, IDs and times as the plugin writes them
  src/project.rs    the project a folder is in
  src/input.rs      what each tool takes
  src/store.rs      all SQL
  src/reply.rs      what each tool answers
  src/server.rs     MCP, and nothing else
  tests/contract.rs tests/shared.rs tests/server.rs tests/common/mod.rs
```

### Task 5: the crate, its text rules and its input

**Files:** `Cargo.toml`, `rustfmt.toml`, `src/{lib,text,input}.rs`, `tests/contract.rs` (accepted cases), `.gitignore` (`/ledger-pane/target`)

**Interfaces, produced:**

```rust
// text.rs
pub(crate) fn now() -> String;                       // 2026-12-22T15:00:00.000Z
pub(crate) fn day_label(iso: &str) -> String;        // "Dec 22", in the person's time zone
pub(crate) fn one_line(text: &str) -> String;        // as tickets.ts `cleaned`
pub(crate) fn storable(text: &str) -> String;        // NUL to U+FFFD
pub(crate) fn short_id(prefix: char) -> String;      // "D-7KQ2", Crockford base32
// input.rs
pub enum DecisionRequest { Open { title, options }, Edit { id, title, options }, Settle { id, settlement } }
pub struct TicketRequest { pub tracker: String, pub id: String, pub title: Option<String>, pub url: Option<String>, pub status: Option<String>, pub is_open: Option<bool> }
pub struct QueryRequest { pub kind: Kind, pub status: Standing, pub scope: Scope, pub limit: usize, pub id: Option<String> }
pub struct Refusal(pub String);                      // what to give instead
```

Each request has `fn read(input: &serde_json::Map<String, Value>) -> Result<Self, Refusal>`.

- [ ] **Step 1:** Write `tests/contract.rs` for `accepted/*.json`, and unit tests for `QueryRequest`: the defaults (all, open, project, 50); `topic` implies its scope; `limit` 0, negative or a fraction is refused; a value not offered is refused; `id` with anything else is refused.
- [ ] **Step 2:** Run `cargo test`. Expected: FAIL.
- [ ] **Step 3:** Implement. JavaScript's `\s` includes U+FEFF; `isPlainId` refuses `\p{Cf}`; both are in the cases.
- [ ] **Step 4:** Run the four Rust checks. Expected: pass.

### Task 6: opening the ledger

**Files:** `src/store.rs`, `tests/common/mod.rs`, `tests/shared.rs`

**Interfaces, produced:**

```rust
pub struct Ledger { /* one connection, closed when dropped */ }
impl Ledger { pub fn open(path: &Path) -> Result<Self, OpenError>; }
pub enum OpenError { Older(i64), Newer(i64), Unusable(rusqlite::Error) }
```

- [ ] **Step 1:** Write the failing tests: none there makes one, folder included, in WAL mode, version 4, with its `compatibility` row; version 3 gives `Older(3)` and the file is unchanged to the byte; version 5 with `oldest_reader` 4 opens, with 5 gives `Newer(5)`; a file that is no database gives `Unusable`; two processes opening none at once both succeed.
- [ ] **Step 2:** In `tests/shared.rs`, run `node` on `store.ts`'s `open`, and compare `sqlite_master` of the two databases, white space aside. Expected: the same tables and indexes. The test is skipped, saying so, when `node` or `sqlite3` is missing.
- [ ] **Step 3:** Run them. Expected: FAIL. Implement. Run the checks. Expected: pass.

### Task 7: the rules

**Files:** `src/store.rs`, `src/project.rs`, `tests/contract.rs` (written cases), `tests/shared.rs`

**Interfaces, produced:**

```rust
// project.rs
pub struct Project { pub root: String, pub remote: Option<String> }
pub fn project_of(folder: &str) -> Result<Project, Refusal>;
// store.rs; `chat` is None for a chat's first recording
pub struct Chat { pub handle: String, pub ledger_session: String }
impl Ledger {
    pub fn chat(&self, project: &str, given: &str) -> Result<Option<Chat>>;
    pub fn open_decision(&mut self, project: &Project, chat: Option<&Chat>, title: &str, options: &[String]) -> Result<(String, Chat)>;
    pub fn edit_decision(&mut self, project: &str, id: &str, title: Option<&str>, options: Option<&[String]>, raiser: &str) -> Result<EditOutcome>;
    pub fn settle_decision(&mut self, project: &str, id: &str, settlement: &Settlement, raiser: &str) -> Result<SettleOutcome>;
    pub fn record_ticket(&mut self, project: &Project, chat: Option<&Chat>, request: &TicketRequest) -> Result<TicketOutcome>;
    pub fn items(&self, project: &str) -> Result<Vec<Item>>;
    pub fn waiting(&mut self, project: &str, handle: &str) -> Result<Waiting>;   // answers, every time; changes, once
}
```

- [ ] **Step 1:** Run the `written` cases in `tests/contract.rs`. Expected: FAIL.
- [ ] **Step 2:** Write the failing tests for what the plugin has not:
  - A first recording writes project, session, link and item, or none of them when the item is refused.
  - `chat` finds a handle whose session the person had Claude continue into another; gives none for a Claude session's ID and for another project's.
  - Settling and editing without a chat begin none.
  - Twelve processes settling one decision: one settled, eleven told what stands.
- [ ] **Step 3:** Write the failing tests for `project_of`: a subfolder; a worktree gives its main checkout; outside a repository the real path, links resolved; a relative path, a missing folder and a file are refused; a `.git` above and no `git` to run is refused.
- [ ] **Step 4:** In `tests/shared.rs`: the plugin's store and this one write to one database in turn, then eight processes of each at once. Expected: every write there, `integrity_check` `ok`, and each reads the other's items the same.
- [ ] **Step 5:** Implement. Run the checks. Expected: pass.

### Task 8: the replies

**Files:** `src/reply.rs`, with its unit tests

**Interfaces, produced:** `pub fn decision(..)`, `ticket(..)`, `query(..)`, `refusal(..) -> String`, each taking what tasks 5 and 7 give, and `pub fn with_waiting(reply: String, waiting: &Waiting) -> String`.

The texts are those of `DESIGN.md` §4.3 to §4.5, with these of its own:

```
Opened D-7KQ2. Resolve it with this id once the person answers.
This chat's ledger session is S-3PZ8: give it as session in later ledger calls of this chat.

Answered in the ledger: D-7KQ2 "Which store?": SQLite. Resolve it if this settles it.
Since your last call, the person dropped D-M41C (Keep the flat layout?).

The ledger holds nothing open for this project. It lists only what was recorded in it.
There is no ledger session S-9999 for this chat. Leave session out to begin one.
D-7KQ2 is already resolved: SQLite. Only the person can reopen it.
The ledger has schema 3; this program needs 4. Open Claude Code with the ledger-pane plugin once, which upgrades it.
```

- [ ] **Step 1:** Write a failing test for each text, for a list of each kind and scope, for a title with line breaks and escape codes, for a bead's day, and for a cleared session's refusal carrying what was waiting.
- [ ] **Step 2:** Run. Expected: FAIL. Implement. Run the checks. Expected: pass.

### Task 9: the server

**Files:** `src/server.rs`, `src/main.rs`, `tests/server.rs`, `README.md`, `plugins/claude-code/ledger-pane/DESIGN.md` (§8.1 says who else writes)

**Interfaces:** `ledger-pane mcp [--database <path>]`; `ledger-pane --version`. Tools `record_decision`, `record_ticket`, `query_ledger`, their descriptions from the trial, `folder` required in each schema.

- [ ] **Step 1:** Write the failing tests, driving the built program over its standard input and output on a temporary database:
  - `server/discover` and a call under 2026-07-28; `initialize` and a call under 2025-11-25 and 2024-11-05.
  - Open without a session, then settle with the one given, then a query that lists nothing open.
  - An `answered` event put in between calls: told on each reply until settled, on a refusal too, then no more.
  - A call without `folder` is refused as a tool error, not a protocol one.
  - No schema or description holds an ID such as `D-` and four characters.
  - The input closing ends the program within a second. Nothing but protocol goes to standard output.
- [ ] **Step 2:** Run. Expected: FAIL. Implement: each call opens the ledger, acts, and closes it. Run the checks. Expected: pass.
- [ ] **Step 3:** `README.md`: what it is, building it, `ledger-pane mcp`, the plugin version it needs (2.4.0), that it never upgrades a ledger.

### Task 10: live

- [ ] **Step 1:** Give the person the entry for Zed and for OpenCode, naming the built program and a **copy** of the ledger. In each: record a decision, answer it in a pane on that copy, see the agent told, settle it, query. Two chats at once in one IDE.
- [ ] **Step 2:** With the server set up in Zed, start a Claude chat there and see whether it has each tool twice. Write down what is found, and how the setup guide should avoid it.
- [ ] **Step 3:** Put the results in the spec. Only then use the person's own ledger, when they say so.

**Stage 2 ends:** independent review; the person's review; commit, push and closing the beads as each is approved.
