# The ledger in a terminal of its own: build plan

Status: approved by the person, 2026-12-22.

**Goal:** `ledger-pane view` shows the ledger in any terminal, and what the person
answers there reaches the chat that asked, Claude's included.

**Architecture:** the plugin first learns to send Claude the answers that wait in the
ledger for its chat. The Rust library then gains what the person does, held to the
shared cases. The view is a layer on that library: its state and its looks are pure
and tested without a terminal, and Ratatui draws them.

**Tech stack:** TypeScript hooks (plugin); Rust 2024, `rusqlite`, `ratatui` 0.30 with
`crossterm`, `toml` (program).

**Spec:** `docs/superpowers/specs/2026-12-22-ledger-terminal-view-design.md`. The
ledger's rules: `plugins/claude-code/ledger-pane/DESIGN.md` and
`contract/ledger-pane`. Where this plan and they disagree, they win.

## Global constraints

- No change to the database's schema: version 4.
- `DESIGN.md` and the shared cases are edited before the code they describe.
- An answer is sent to one chat, once, and only while it stands: its decision open,
  and neither reworded nor reopened since.
- Nothing in the ledger reaches the terminal but as plain text.
- No color is named where something is drawn, only a tag.
- Ready for Windows: no path is taken to begin with `/`, and the view runs no command.
- Tests never open `~/.claude/ledger-pane`. Every item documented, private ones too.
  Tabs, 80 columns. American spelling. No bead IDs in code. No commit trailers.
- Each stage ends with its checks, an independent review, and the person's review
  before any commit.

**Checks, plugin** (from its folder): `claude plugin validate .`; `claude plugin test
.`; `npx --yes -p typescript@5.6.3 tsc --noEmit -p .`; `node --test
integration/*.integration.ts`.

**Checks, program** (from `ledger-pane/`): `cargo fmt -- --check`; `cargo clippy
--all-targets -- -D warnings`; `cargo test`; `cargo doc --no-deps`.

## Review focus

1. Two processes of one chat, as when Zed reopens it beside a terminal: the answer is
   sent once. (Task 1)
2. The person answers, then changes their mind before the chat is opened: only the
   last answer is sent. (Task 1)
3. A chat busy with a long turn when three answers come: each gets a turn of its own.
   (Task 2)
4. The ledger changes while the person types a reply: neither the text nor the
   selection moves. (Tasks 6, 8)
5. The view ends by a failure: the terminal is as it was, and says why. (Task 8)

---

# Stage 1: the plugin (ledger-pane 2.5.0)

Branch `ledger-answers`, from `main`. Released before the view.

### Task 1: an answer that waits for Claude

**Files:** `DESIGN.md` §5.5, §5.6, §8.1; `contract/ledger-pane/written/` and its
README; `hooks/store.ts`; `integration/{contract,store}.integration.ts`; the program's
`src/store.rs`, where a case needs it

**Interfaces, produced** in `hooks/store.ts`:

```ts
/** An answer taken to be sent, and what marks it as waiting again. */
export type TakenAnswer = { key: ItemKey; said: SentAnswer; mark: EventMark }
export function takeAnswer(run: Runner, project: string, chats: readonly string[], now: string): Promise<TakenAnswer | null>
export function returnAnswer(run: Runner, mark: EventMark): Promise<void>
```

An answer waits when it is an `answered` or `replied` event by the person, not yet
delivered, on a decision whose `session_id` is one of `chats`. `takeAnswer` gives the
oldest that stands and marks it delivered in the same transaction, with every other
answer to that decision. One that no longer stands is marked and passed over.

- [ ] **Step 1:** Edit `DESIGN.md`. Add the shared cases: an answer for Claude is
  written undelivered, and one for another agent delivered; `take` gives no answers,
  which are not changes.
- [ ] **Step 2:** Write the failing tests:
  - An answer is given once: eight processes taking at the same moment, one gets it.
  - Of two answers to one decision the last is given, and the first never.
  - None is given after an edit, a reopening or a settling.
  - None of another chat's, of another agent's, or that the pane sent itself.
  - Returned, it is given again.
  - `takeNotes` and `readNotes` leave answers out, and leave them undelivered.
  - Clearing the decision leaves nothing to give.
- [ ] **Step 3:** Run them. Expected: FAIL. Implement. Run both programs' checks.
  Expected: pass.

### Task 2: sending it

**Files:** `DESIGN.md` §5.6, §8.4; `hooks/register.tsx`; `hooks/register.test.tsx`

**Interfaces:** consumes task 1, and `answerText`, `answerPlace`, `noteText`,
`ledgerFiles` and `earlierSessions` as they are.

- Every interactive session looks, its pane open or not: once when it starts, then
  every two seconds, reading the ledger only when its files changed.
- `chats` is the session's ID, and those it was carried on from, looked up once.
- One answer is on its way at a time. The next is looked for when the turn that the
  last began has ended.

- [ ] **Step 1:** Edit `DESIGN.md`.
- [ ] **Step 2:** Write the failing tests:
  - An idle session with its pane closed sends an answer, in the words the pane uses,
    with the person's other changes after it.
  - One already waiting when the session starts is sent.
  - Three waiting are sent in three turns, in order; none while a turn runs.
  - One that a hook drops, or that fails, is returned, and is not tried again until
    the ledger changes or the next turn ends: it must not be sent over and over.
  - A session run by a script (`isInteractive` false) sends none.
  - A look that finds nothing changed starts no process.
  - After `/clear` the session looks for its new ID.
- [ ] **Step 3:** Run them. Expected: FAIL. Implement. Run the checks. Expected: pass.

### Task 3: the release

**Files:** `README.md`, `DESIGN.md` (roadmap, change log), `plugin.json` (2.5.0)

- [ ] **Step 1:** README: an answer given elsewhere reaches the Claude chat that
  asked, at once or when it is next opened; Zed shows Claude's reply and not the answer.
- [ ] **Step 2:** Run the checks. Then live, in a terminal: put an answer in a copy of
  a ledger with `sqlite3`, and see an idle session answer it.

**Stage 1 ends:** independent review; the person's review; commit, push and closing
the beads as each is approved.

---

# Stage 2: what the person does (program)

Branch `ledger-view`, from `main` after stage 1.

### Task 4: the person's actions and every project

**Files:** `contract/ledger-pane/written/`, its README; `integration/contract.integration.ts`;
`src/store.rs`, `src/item.rs`; `tests/{contract,rules,shared}.rs`

**Interfaces, produced:**

```rust
pub enum By<'a> { Agent(&'a Raiser), Person }           // who acts
pub enum AnswerOutcome { Saved, NotOpen, Reworded }
impl Ledger {
    pub fn projects(&mut self) -> Result<Vec<ProjectSummary>>;  // root, open decisions, open tickets
    pub fn answer(&mut self, project: &str, id: &str, said: &Said, seen: Option<&str>) -> Result<AnswerOutcome>;
    pub fn settle_decision(&mut self, project: &str, id: &str, settled: &Settlement, by: By<'_>) -> Result<SettleOutcome>;
    pub fn reopen_decision(&mut self, project: &str, id: &str) -> Result<bool>;
    pub fn mark_ticket(&mut self, project: &str, tracker: &str, id: &str, is_open: bool) -> Result<bool>;
    pub fn untrack(&mut self, project: &str, tracker: &str, id: &str) -> Result<bool>;
}
```

`seen` is the decision's `edited_at` as the person read it. What the person does is
told to the item's raiser, whichever agent that is. `Raiser` gains `is_claude`.

- [ ] **Step 1:** Add the cases, run by the plugin first: each action by the person,
  what it writes and to whom it is told. Expected: the plugin passes, the program fails.
- [ ] **Step 2:** Write the failing tests in Rust: an answer to wording changed since is
  refused; a reopened decision's old answer no longer counts; `projects` counts only
  what is outstanding; marking a bead is refused.
- [ ] **Step 3:** In `tests/shared.rs`: an answer the program writes for a Claude chat is
  what the plugin's `takeAnswer` gives.
- [ ] **Step 4:** Implement. Run both programs' checks. Expected: pass.

---

# Stage 3: the view

The same branch.

### Task 5: its looks

**Files:** `src/view.rs`, `src/view/looks.rs`

**Interfaces, produced:**

```rust
pub(crate) enum Area { Top, List, Detail, Field, Keys }
pub(crate) enum Mark { Heading, Border, Selected, Decision, Ticket, Done, Answered, Muted, Error }
pub(crate) struct Looks { /* resolved styles, layout, background */ }
impl Looks {
    pub(crate) fn read(toml: &str, has_color: bool) -> (Self, Vec<Mistake>);
    pub(crate) fn style(&self, area: Area, marks: &[Mark]) -> ratatui::style::Style;
    pub(crate) fn to_toml(&self) -> String;
}
pub(crate) enum Mistake { Unreadable { line: usize }, NoSuchTag { line: usize, given: String }, BadValue { line: usize, tag: String }, NoSuchSetting { line: usize, given: String } }
```

- [ ] **Step 1:** Write the failing tests: no file gives the built-in look, of the
  sixteen colors only; a mark over an area changes only what it sets; `selected` lies
  over every other mark; a color alone is the text's; `opaque` paints and
  `transparent` does not, but for an area with a background of its own; a mistake
  leaves every other setting in force, and names its line; `NO_COLOR` leaves no color
  and a selected row in reverse; `to_toml` read back gives the same looks.
- [ ] **Step 2:** Run them. Expected: FAIL. Implement. Run the checks. Expected: pass.

### Task 6: its state

**Files:** `src/view/state.rs`

**Interfaces, produced:**

```rust
pub(crate) struct State { /* tier, rows, selection by ID, field or question open, notice */ }
pub(crate) enum Input { Key(KeyEvent), Click { row: usize, is_detail: bool }, Wheel { down: bool, is_detail: bool }, Paste(String) }
pub(crate) enum Act { Answer { .. }, Settle { .. }, Reopen { .. }, Mark { .. }, Untrack { .. }, Quit }
impl State {
    pub(crate) fn take(&mut self, held: Held);            // the ledger as read, or why it cannot be
    pub(crate) fn input(&mut self, input: Input) -> Option<Act>;
    pub(crate) fn done(&mut self, outcome: Outcome);      // what an act came to
}
```

- [ ] **Step 1:** Write the failing tests:
  - Each key of the design's table, on each kind of row, and that it does nothing where
    the table gives it no use.
  - What is selected stays so by its ID as the ledger changes; when it goes, the next
    row is.
  - A field keeps its text through a change of the ledger and a refused save. `q` and
    digits are letters there; Alt-Enter and Ctrl-J break the line; a paste goes in whole.
  - Untracking asks first, and only `y` does it.
  - It opens at the folder's project, or at all of them.
  - Hidden by default and shown by `s`: settled items, archived topics, finished sessions.
- [ ] **Step 2:** Run them. Expected: FAIL. Implement. Run the checks. Expected: pass.

### Task 7: drawing it

**Files:** `src/view/draw.rs`, with a test for each screen on Ratatui's `TestBackend`

**Interfaces, produced:** `pub(crate) fn draw(frame: &mut Frame, state: &State, looks:
&Looks) -> Places`, where `Places` says what row is where, for the mouse.

- [ ] **Step 1:** Write the failing tests: look A at 112 by 30, as the design draws it;
  one column at 60 and at 40; every tag drawn where the table says; no style but by a
  tag; a long title, wide characters and escape codes; a list longer than the screen
  keeps the selected row in view; no ledger, an older one and a newer one; a terminal
  too small to draw in.
- [ ] **Step 2:** Run them. Expected: FAIL. Implement. Run the checks. Expected: pass.

### Task 8: running it

**Files:** `src/view/run.rs`, `src/main.rs`, `Cargo.toml`, `tests/view.rs`, `README.md`

**Interfaces:** `ledger-pane view [--database <path>] [--looks]`. The settings are
`view.toml` beside the usual ledger, whatever `--database` says.

- [ ] **Step 1:** Write the failing tests, on the built program in a pseudo-terminal
  (Unix) and on a temporary ledger: it draws, answers with a digit, and the event is
  there; a change by another program shows within two seconds; `q`, Ctrl-C and a
  failure each leave the terminal as it was; it makes no ledger where there is none;
  `--looks` prints settings that read back; without a terminal it says so and ends.
- [ ] **Step 2:** Implement: look at the size and modified time of the ledger's files and
  of `view.toml` each second; open the ledger for each read and write. Run the checks.
- [ ] **Step 3:** README: the view, its keys, its tags with an example, how to open it in
  Zed, JetBrains and VS Code, and the plugin version it needs (2.5.0).

### Task 9: live

- [ ] **Step 1:** Give the person the built program and a copy of their ledger. In a
  terminal, in Zed's terminal, and in a narrow panel: browse, answer a Claude chat and
  Zed's agent, resolve, drop, reopen, change a color while it is open.
- [ ] **Step 2:** Put the results in the design. Only then use the person's own ledger,
  when they say so.

**Stage 3 ends:** independent review; the person's review; commit, push and closing the
beads as each is approved.
