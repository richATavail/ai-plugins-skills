# Questions from the person to the agent: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The person puts a question for the agent into the ledger, the agent answers it when it suits the work, and both find it again.

**Architecture:** A new kind of item, `question`, in the ledger's `items`, with what is said as `events`. The plugin writes it by its own SQL (`store.ts`) and the terminal view by `store.rs`, as for decisions. foreman adds what waits to the message it sends after a landing.

**Tech Stack:** as in the ledger: TypeScript on `claude-code` hooks, Rust with rusqlite.

**Spec:** `docs/superpowers/specs/2026-12-28-questions-for-the-agent-design.md`

## Global Constraints

- Putting one down sends nothing to the chat. An urgent one goes at once, also in the middle of a turn.
- The agent never closes a question, and an answer is no approval.
- The ledger works without foreman and never calls it.
- The file's form does not change: `items.kind` and `events.action` are free text, and readers leave out a kind they do not know (`ledger-pane/src/store.rs:1809`). Task 1 proves it with the released 3.6.0; if it does not hold, stop and ask.
- A bead is made only after a yes.
- No other kind's lists, counts or `read` answer change, but for new fields.
- Style and commits as in the plan of the screens.

## Review Focus

1. The person writes more on a question while the agent answers it: it waits again, and the answer stays (Task 1).
2. Two chats open in one topic: one gets it, and the other after the first is closed (Task 4).
3. The chat is compacted between being told and answering: what waits is told again on the page, not as a new message (Task 4).
4. A question of many lines, or with a terminal's control characters: shown whole and harmless in both views (Task 2).
5. `bd` fails half way through making the bead: the question stays as it was, and no second bead comes of trying again (Task 3).

---

### Task 1: In the record (plan row A1)

**Files:** Modify `ledger-pane/src/{item,store,read,input,reply}.rs`, plugin `hooks/{store,model,query}.ts` and the tool's schema. Test: `ledger-pane/tests/questions.rs`, `hooks/store.test.ts`.

**Interfaces, produced:**

```rust
pub struct Question { pub is_urgent: bool, pub asks_again: bool, pub said: Vec<Said>, pub bead: Option<String>, pub plan_row: Option<String>, pub is_new: bool, .. }
impl Ledger {
	pub fn put_question(&mut self, project: &str, topic: Option<&str>, words: &str, is_urgent: bool) -> Result<String>; // Q-XXXX
	pub fn say_on_question(&mut self, project: &str, id: &str, who: Actor, words: &str) -> Result<()>;
	pub fn close_question(&mut self, project: &str, id: &str) -> Result<()>;   // the person alone
	pub fn mark_urgent(&mut self, project: &str, id: &str, is_urgent: bool) -> Result<()>;
	pub fn questions_waiting(&self, project: &str, topic: Option<&str>) -> Result<Vec<Question>>;
	pub fn set_plan_rows(&mut self, project: &str, rows: &[(String, String)]) -> Result<()>; // bead, row
}
```

Status is `open` until the person closes it. Whether it waits is worked out from the last thing said. For the agent, `mcp__ledger-pane__answer_question`: `id`, and `answer`, `ask_back` or `bead`; `query_ledger` lists them with `kind: "question"`.

- [ ] Tests: it waits, is answered, waits again once the person writes; the agent's try to close is refused with why; **the released program 3.6.0 reads, writes and leaves a file with questions** (its binary from the release, kept outside the repository; skipped with a word where it is missing); an answer during a write by another program is not lost.
- [ ] They fail; implement in Rust, then in `store.ts`, with one test that writes with one and reads with the other. They pass. Commit.

### Task 2: The tab in the terminal view (A2)

**Files:** Modify `ledger-pane/src/view/{state,draw,screen}.rs`. Test: there and `tests/view.rs`.

- [ ] Tests: the tab and its three lines as in the design's picture; `n` from any tab, Enter, `!`, closing; an answer is new until opened; one of more than a day is marked; who will get it is said.
- [ ] They fail; implement; they pass. Commit.

### Task 3: The tab in the pane, and the step to a bead (A2)

**Files:** Modify plugin `hooks/{register.tsx,beads.ts,model.ts}`; `ledger-pane/src/view/*` for `p` there, by the `bd` runner of `tracker.rs`.

- [ ] Tests: the same acts in the pane; `p` asks, makes one bead and shows it with its status; `bd` missing or failing says so and the question stays; `p` twice makes one.
- [ ] They fail; implement; they pass. Commit.

### Task 4: Reaching the agent (A3)

**Files:** Modify plugin `hooks/{register.tsx,capture.ts}`; foreman's `landing.rs`, `link/ledger.rs`, `page.rs`.

An urgent one goes in by `$.prompt.submit`. The others go in after two minutes without a turn and without an agent at work, or with foreman's message after a landing. Told is an event with the session's ID, so that it is told once, and by one of the two only.

- [ ] Tests: nothing is sent when one is put down; an urgent one goes in during a turn; two minutes idle sends all in one, and nothing more after; not while an agent works; two chats, one gets it; a new chat of the topic gets what waited; foreman's landing message has them and the ledger then sends none; the page says how many wait.
- [ ] They fail; implement; they pass. Commit.

### Task 5: The plan's row (A4; after Task 5 of the screens)

- [ ] Tests: foreman writes the row for a bead in its plan and changes it when the plan does; dropped, it goes; Enter on it in the Ledger tab is at that row, and in the ledger alone it is text; `n` on the board begins one with the selected piece in it.
- [ ] They fail; implement in foreman with `set_plan_rows`; they pass. Commit.

### Task 6: To the end

- [ ] The design's "What has to be shown to work", line by line, with the test beside each. READMEs and the texts for an agent.
