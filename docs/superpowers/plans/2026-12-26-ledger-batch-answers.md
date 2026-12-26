# Answers in a batch (ledger-pane 3.2.0): build plan

> **For agentic workers:** REQUIRED SUB-SKILL: use superpowers:subagent-driven-development
> or superpowers:executing-plans, task by task. Steps use checkboxes.

Status: approved by the person, 2026-12-26 (D-Y84D), to be built in one session with a fresh reviewer after each epic.

**Goal:** the person can hold their answers and have each agent get its own in one message, and no answer is lost
when Claude Code will not take it.

**Architecture:** held answers are rows of a new table that nothing else reads. Both programs hold, take back and send
by the same rules, which the shared cases fix. Sending moves rows into `events` as ordinary waiting answers; the plugin
in each chat takes all that wait for it and submits one prompt.

**Tech stack:** Rust 2024, `rusqlite`, Ratatui; TypeScript hooks of Claude Code; SQL in both.

**Spec:** `docs/superpowers/specs/2026-12-26-ledger-batch-answers-design.md`. Where this plan and the design disagree,
the design wins.

## Global constraints

- Schema 5 only adds; `oldest_reader` stays 4. 3.1.4 of plugin and program go on using the same ledger.
- `DESIGN.md`, the READMEs' rules and the shared cases are edited before the code they describe.
- User text never becomes SQL: values travel as one JSON literal (plugin) or as parameters (program).
- Nothing an agent reads (`query_ledger`, the MCP tools, a prompt) shows or hints at a held answer.
- No test or trial opens the real ledger. Trials have a home and ledger of their own.
- Tests make whole paths from a temporary folder: `/some/path` is none on Windows.
- Every item documented, private ones too. Rust with tabs, 80 columns. American spelling. No bead IDs in code or
  commits, no commit trailers.
- Commits, pushes, tags and releases each wait for the person's approval. Each epic ends with its checks, broken-version
  checks (each new rule taken out once, and a test must notice), an independent review, and the person's review.

**Checks, plugin** (from its folder, side by side): `claude plugin validate .`; `claude plugin test .` with Claude Code
2.1.348, the one Zed brings, and the present one; `npx --yes -p typescript@5.6.3 tsc --noEmit -p .`;
`node --test integration/*.integration.ts`.
**Checks, program:** `cargo fmt -- --check`; `cargo clippy --all-targets -- -D warnings`; `cargo test --no-fail-fast`;
`cargo doc --no-deps` with `RUSTDOCFLAGS="-D warnings"`; `cargo xwin check --tests` for both Windows targets.

## Review focus

1. Two windows press `b`, or one answers while the other leaves the mode: each answer is sent once, and none stays held
   with the mode off.
2. The last question is answered in the moment in which Claude raises another: nothing goes before the turn is over.
3. The process ends between taking several answers and their prompt going in: all wait again, not only the first.
4. A held reply of many lines, with quotes, escape sequences or a line `Answer: `: it arrives whole and cannot pass for
   another answer of the message.
5. A 3.1.4 plugin or view beside 3.2.0: no held answer is shown or sent by it, and neither refuses the ledger.

Each has its test in the task named with it below.

---

## Epic A: the rules and the ledger

### Task 1: rules, cases and schema 5

**Files:** `plugins/claude-code/ledger-pane/DESIGN.md` (4.4, 5.3, 5.4, 5.6, 8.1, 8.2, 8.4, 13);
`contract/ledger-pane/README.md` and new cases in `written/`; `ledger-pane/src/store.rs`; `hooks/store.ts`;
`integration/migrations.integration.ts`, `integration/schemas.ts`; `ledger-pane/tests/opening.rs`.

**Produces:** schema 5, the same text in both programs:

```sql
CREATE TABLE held_answers (
  project TEXT NOT NULL,
  tracker TEXT NOT NULL DEFAULT '',
  item_id TEXT NOT NULL,
  receiver TEXT NOT NULL,              -- the chat it goes to
  action TEXT NOT NULL,                -- 'answered' or 'replied'
  detail TEXT NOT NULL,
  read_edit TEXT,                      -- when the question had last been reworded, as the person read it
  is_from_pane INTEGER NOT NULL DEFAULT 0,
  at TEXT NOT NULL,
  PRIMARY KEY (project, tracker, item_id)
);
CREATE TABLE batch (is_on INTEGER NOT NULL);
INSERT INTO batch (is_on) VALUES (0);
```

- [ ] Edit the design's sections and the cases' README: steps `batch` (`is_on`), `hold`, `take_back`, `leave`, and `send_complete`
  (a chat that is idle looks), with what each `gives`. `end` may name `held`.
- [ ] Write the cases: `held-answer-is-not-told`, `held-answer-replaced`, `held-answer-taken-back`, `batch-left-sends-all`,
  `last-answer-sends-the-set`, `sent-answer-counts-as-answered`, `ticket-does-not-count`, `held-then-reworded`,
  `held-then-settled`, `other-agent-gets-its-set-at-once`, `pane-answers-another-chat`.
- [ ] Failing tests: a ledger of schema 4 is upgraded by the plugin, after its copy, with every row kept; the program
  upgrades it too; twenty at once end with one `batch` row; one of schema 3 is still refused by the program.
- [ ] **The program takes the step from 4 to 5 itself.** Today it refuses an older ledger and sends the person to
  Claude Code, which someone who uses it with Zed alone may not have. The step only adds, so 3.1.4 can still open the
  result. The program makes the usual copy first (`plugin/copy.rs`, `keep`).
- [ ] Run the checks of both.

### Task 2: the program's rules

**Files:** `ledger-pane/src/store.rs`, `src/item.rs`, `tests/contract.rs`, `tests/shared.rs`, `tests/server.rs`.

**Produces:**

- `AnswerOutcome::Held`, given by the present `Ledger::answer` when the mode is on. The switch is read in the
  transaction that writes, so an answer is either held or sent, never both (review focus 1).
- `Ledger::set_batch(&mut self) -> Result<()>`, `Ledger::leave_batch(&mut self) -> Result<usize>` (sends all that
  stands and turns the mode off, in one transaction; how many went),
  `Ledger::take_back(&mut self, project: &str, ids: &[&str]) -> Result<usize>`.
- `Item::held: Option<HeldAnswer>`, with `HeldAnswer { said: Said, at: String, is_current: bool }`; `Contents::batch: Batch`
  with `Batch { is_on: bool, held: usize }`, over all projects.
- For a question an agent other than Claude raised, `answer` sends the whole set when it was the last.

- [ ] Make the contract runner know the new steps; see the cases fail; write the rules; see them pass.
- [ ] Tests of its own: two connections, one leaving the mode while the other answers, a hundred times over; the MCP
  tools' replies hold nothing of a held answer; moving, untracking and clearing an item with one.

### Task 3: the plugin's rules

**Files:** `hooks/store.ts`, `types/index.d.ts`, `integration/contract.integration.ts`, `integration/store.integration.ts`.

**Produces:**

- `giveAnswer(run, key, answer, receiver, now, seen, isFromPane): Promise<'held' | 'saved' | 'refused'>`, in place of
  `logAnswer`: `saved` writes a *waiting* answer for Claude's own chats, a delivered one for other agents as now.
- `setBatch(run)`, `leaveBatch(run): Promise<number>`, `takeBack(run, keys): Promise<number>`.
- `sendComplete(run, chats): Promise<number>`: moves each set that is complete and has an answer for one of `chats`.
- `takeAnswers(run, chats): Promise<TakenAnswer[]>` and `returnAnswers(run, marks)`, in place of the ones for a single answer.
- `readdress(run, from, to, keys)`: gives held answers `is_from_pane`, and the waiting ones named, the new chat's ID.
- `load` gives `DecisionItem.held` and the ledger's `batch`.

- [ ] Failing cases and tests, then the rules. Among them hostile text (focus 4) and a 3.1.4 `store.ts` from the
  released zip on a schema 5 ledger with held answers: its `load`, `takeAnswer` and `query` see none (focus 5).

**Epic A is done when** every case holds in both programs and the checks pass. Nothing can be seen of it yet.

## Epic B: how answers reach Claude

### Task 4: one message, and none lost

**Files:** `hooks/register.tsx` (`answerWith`, `submitAnswer`, `sendWaiting`, `look`, `leaveWaiting`, `session.end`),
`hooks/model.ts`, their tests.

**Consumes:** task 3. **Produces:** `answersText(answers: readonly { item: DecisionItem; place: string; said: string }[]): string`, which for one
answer gives today's text to the letter.

- [ ] Tests for the text: one; three, numbered, as in the design; a reply with a line `Answer: ` or `2. D-…` keeps its
  lines indented beneath its own number (focus 4). The system prompt's section names both forms.
- [ ] Tests for sending: three that wait go in one prompt; with the mode on nothing goes; the last of a set goes only
  when the turn is over (focus 2); a subagent's turns change nothing; a refused prompt leaves all waiting, and all go after the
  next turn; `session.end` leaves all waiting (focus 3).
- [ ] A press in the pane writes first and is then sent by the same way as any that waits, at once, not at the next look.
- [ ] The toast for a refused one, in the design's words.
- [ ] After a `/clear`, held and waiting answers given in this pane go to the new chat, those from the view do not.

### Task 5: the reminder

**Files:** `hooks/register.tsx` (`turn.complete`), `hooks/model.ts`, tests.

- [ ] Tests: after a message with several answers, the open ones that Claude's last words do not name are named in one
  prompt, not `asUser`; none for a single answer, an interrupted turn, a reworded question, or a second time; and it goes
  before no answer that waits.
- [ ] Write it.

**Epic B is done when** its checks pass and a live try shows three answers from the view arriving as one message.

## Epic C: what the person sees

### Task 6: the terminal view

**Files:** `ledger-pane/src/view/state.rs`, `draw.rs`, `run.rs`, `looks.rs`; `tests/view.rs`; `ledger-pane/README.md`, `view.example.toml`.

**Consumes:** task 2. **Produces:** `Act::Batch(bool)`, `Act::TakeBack(String, Vec<String>)`, a `Mode` for quitting with answers held.

- [ ] Tests, then code: `b` on and off with how many went; the first line at every tier; `✎` rows with the answer, and
  `n held, m left` on rows above; the old answer of a reworded question; `w` on a decision, and on a row above after a `y`;
  quitting with answers held (`b`, `q`, Esc), Ctrl-C at once; `b` and `w` are typed in a field; a narrow window.
- [ ] The guard against keys on what has just changed (`SURPRISE`) holds for `b` and `w` too.

### Task 7: the pane

**Files:** `hooks/register.tsx`, `hooks/tiers.ts`, `hooks/model.ts`, tests; the plugin's `README.md`.

**Consumes:** tasks 3 and 4.

- [ ] Tests, then code: the same as task 6 by the pane's buttons and hotkeys; `Something else…` opens the field for
  Claude's questions while the mode is on; the note at a session's start while the mode is on.
- [ ] On a surface without a text field a reply cannot be held: the row is not drawn while the mode is on.

**Epic C is done when** its checks pass and the person has used both on a trial ledger.

## Epic D: trials and release

### Task 8: live trials

On trial homes, two or more sessions side by side, each about a minute:

- [ ] Three questions, mode on, three answers in the view: one message after the third, all three settled.
- [ ] The same half in the view and half in the pane; leaving with `b` while one is unanswered.
- [ ] A subagent at work meanwhile; Claude raising a fourth question while the third is answered.
- [ ] Esc, then an answer in the pane: it waits, and goes after the next turn.
- [ ] `consent` with the prompt submitted inside the press's handler, after Esc. It goes in only if that works; the
  finding goes into DESIGN.md 13 either way.
- [ ] `/clear` with held answers. 3.1.4 beside 3.2.0 on one ledger. The view in Zed's terminal, by the person.

### Task 9: release 3.2.0

- [ ] Versions, `RELEASE.md` (with: restart open views, reload sessions), change log, README pictures if the person wants them.
- [ ] Review of the whole branch, GitHub's six systems, tag, draft, marketplace entry, installs, `main`, as for 3.1.4.
