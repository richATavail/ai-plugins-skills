# Questions from the person to the agent: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** The person puts a question for the agent into the ledger, the agent answers it when it suits the work, and both find it again.

**Architecture:** Two tables of the ledger's, `questions` and `question_words`. The plugin writes it by its own SQL (`store.ts`) and the terminal view by `store.rs`, as for decisions. foreman adds what waits to the message it sends after a landing.

**Tech Stack:** as in the ledger: TypeScript on `claude-code` hooks, Rust with rusqlite.

**Spec:** `docs/superpowers/specs/2026-12-28-questions-for-the-agent-design.md`

## Global Constraints

- Putting one down sends nothing to the chat. An urgent one goes at once, also in the middle of a turn.
- The agent never closes a question, and an answer is no approval.
- The ledger works without foreman and never calls it.
- Questions have tables of their own, by a step of the file's form that only adds (5 to 6). As items they would not do, which was tried with the released 3.6.0: its `read` counts every item that is no decision as a ticket, and every version deletes old events, by which an answer would be lost and its question wait again. The design allows for adding.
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

**Interfaces, produced:** in `ledger-pane/src/item.rs` `Question`, `Word`, `Speaker`; in `store/questions.rs` `put_question`, `write_on_question`, `answer_question` (gives a `Reply`), `close_question`, `mark_urgent`, `give_question_bead`, `see_question`, `questions_waiting`, `tell_questions`, `set_plan_rows`, and `Contents.questions`. The same in `store.ts` but for the last two reads, and `load().questions`. Both are held alike by the cases `question-*` in `contract/ledger-pane/written`.

A question is in a topic, not in a ledger session. Whether it waits is worked out from what was said and up to where that was answered. For the agent, `mcp__ledger-pane__answer_question`: `id`, and `answer`, `ask_back` or `bead`; `query_ledger` lists them with `kind: "question"`, and those that wait beneath a list of everything.

- [x] Tests: it waits, is answered, waits again once the person writes; the agent's try to close is refused with why; **the released program 3.6.0 reads, writes and leaves a file with questions** (tried by hand with the installed program and the released plugin's `store.ts`: read, answer, prune, merge); an answer during a write by another program is not lost.
- [x] They fail; implement in Rust, then in `store.ts`, with one test that writes with one and reads with the other. They pass. Commit.

### Task 2: The tab in the terminal view (A2)

**Files:** Modify `ledger-pane/src/view/{state,draw,screen}.rs`. Test: there and `tests/view.rs`.

- [x] Tests: the tab and its three lines as in the design's picture; `n` from any tab, Enter, `!`, closing; an answer is new until opened; one of more than a day is marked; who will get it is said.
- [x] They fail; implement; they pass. Commit.

### Task 3: The tab in the pane, and the step to a bead (A2)

**Files:** Modify plugin `hooks/{register.tsx,beads.ts,model.ts}`; `ledger-pane/src/view/*` for `p` there, by the `bd` runner of `tracker.rs`.

- [x] Tests: the same acts in the pane; `p` asks, makes one bead and shows it with its status; `bd` missing or failing says so and the question stays; `p` twice makes one.
- [x] They fail; implement; they pass. Commit.

### Task 4: Reaching the agent (A3)

**Files:** Modify plugin `hooks/{register.tsx,capture.ts}`; foreman's `landing.rs`, `link/ledger.rs`, `page.rs`.

An urgent one goes in by `$.prompt.submit`. The others go in after two minutes without a turn and without an agent at work, or with foreman's message after a landing. `tell_questions` notes whom each was told to, so that it is told once, and by one of the two only.

- [x] Tests: nothing is sent when one is put down; an urgent one goes in during a turn; two minutes idle sends all in one, and nothing more after; not while an agent works; two chats, one gets it; a new chat of the topic gets what waited; foreman's landing message has them and the ledger then sends none; the page says how many wait.
- [x] They fail; implement; they pass. Commit.

### Task 5: The plan's row (A4; after Task 5 of the screens)

- [x] Tests: foreman writes the row for a bead in its plan and changes it when the plan does; dropped, it goes; Enter on it in the Ledger tab is at that row, and in the ledger alone it is text; `n` on the board begins one with the selected piece in it.
- [x] They fail; implement in foreman with `set_plan_rows`; they pass. Commit.

### Task 6: To the end

- [x] The design's "What has to be shown to work", line by line, with the test beside each. READMEs and the texts for an agent.

| What has to be shown to work | By |
|---|---|
| Nothing reaches the chat when one is put down | `register.test.tsx`: nothing is sent when one is put down |
| An urgent one does at once, also during a turn | `register.test.tsx`: an urgent one goes in during a turn, alone. That Claude Code lets it into the running turn no test sees: by hand before the release |
| After a compaction, and in a new chat, what waited is told once | `register.test.tsx`: after a compaction …, after a /clear … |
| Of two chats one gets it | `telling.test.ts`, `register.test.tsx`: of two chats …; `questions.rs`: a_chat_takes_what_waits_for_it_once |
| An older program leaves the questions as they are | 3.6.0 run by hand on a file of the new form (A1) |
| A bead only after a yes; without `bd` the question stays | `register.test.tsx`: one becomes a bead after a y, one stays as it is …; `view.rs` |
| The row comes, changes and goes; without foreman nothing is missing | `plan.rs`: a_question_shows_the_row_that_has_its_bead; `tabs.rs`: a_question_is_asked_from_the_board …; the ledger's own tests run without foreman |
