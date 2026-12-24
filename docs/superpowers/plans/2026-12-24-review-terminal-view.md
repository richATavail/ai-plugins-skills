# Reviews in a terminal of their own, release 0.9.0: build plan

> **For agentic workers:** REQUIRED SUB-SKILL: use superpowers:executing-plans, task by
> task. Steps use checkboxes.

Status: written under the person's leave of 2026-12-23 (D-YCAB) to work through until the
view is complete. Pushing, tagging and releasing wait for them.

**Goal:** `adversarial-review view` shows a project's reviews, decides on findings, and
hands a new review to an open Claude chat.

**Architecture:** the crate gains `view`, whose state (what is shown, what a key does) is
apart from its drawing (Ratatui) and from its running (terminal, files). It uses the
crate's own rules for reading and changing runs. `handoff` passes a picked review through
files in the person's folder; the plugin's hooks answer the roll call and take it.

**Tech stack:** Rust 2024, Ratatui 0.30, `ctrlc`, `jiff`, `regex`; `portable-pty` and
`vt100` for tests; TypeScript hooks.

**Spec:** `docs/superpowers/specs/2026-12-23-review-terminal-view-design.md`. Where the two
disagree, the design wins.

## Global constraints

- Copied from `ledger-pane`'s view, not shared with it.
- What a run, a file's name or a file's text holds is shown as plain text only: nothing a
  terminal acts on.
- Only a file inside the project is read or opened, by `editor::inside`.
- A handed review holds what was picked, never a command, and lies in the person's folder.
- Nothing is decided that the person did not see: a change since makes a key do nothing.
- Every item documented. Rust with tabs, 80 columns. American spelling. No bead IDs in
  code or commits, no commit trailers.
- Checks, program: `cargo fmt -- --check`; `cargo clippy --all-targets -- -D warnings`;
  `cargo test`; `cargo doc --no-deps`. Checks, plugin: those of its `DEVELOPMENT.md`.

## Review focus

1. An agent settles a finding while the person writes about it: nothing is saved, what was
   typed is kept, and it says so. (Tasks 1, 3)
2. A finding's file is gone, a pipe, huge, binary, or outside the project: the view says
   which, and never waits or reads it. (Task 4)
3. Two chats, or a chat and the view, go for one handed review: exactly one has it. (Task 7)
4. A folder or branch named to look like an option or a command: it stays a name. (Tasks 7, 9)
5. The terminal is closed, or the program told to end, in the middle of anything: no file is
   half written, and the terminal is as it was. (Task 5)

---

## Epic 1: Reading and deciding

### Task 1: what the view asks of a run

**Files:** `src/runs.rs`, `src/text.rs` (new), `src/time.rs`; tests in `tests/runs.rs` and
beside the code.

**Produces:**
- `runs::settle_as_read(run: &Path, seen: &Finding, status: &str, resolution: Option<&str>)
  -> Result<Settling, String>`, `enum Settling { Done, Changed }`: under the run's lock, does
  what `set` does if the finding still reads as `seen`.
- `runs::end_stopped(run: &Path, quiet: Duration, now) -> Result<bool, String>`: ends a
  running run as failed if nothing in it changed for `quiet`; `false` where something did.
- `text::{plain, plain_line, clip}` as in `ledger-pane`.
- `time::label(time: SystemTime, now) -> String`: `Dec 23, 10:48 PM` in the person's zone,
  with the year when it is another; `time::began(run_id) -> Option<SystemTime>`.

- [ ] Tests: a finding changed since is left alone; an unchanged one is settled and the
  report made anew; a run that is quiet is ended, one that is not stays; a title with
  escapes is plain; labels.
- [ ] Watch them fail, write the code, watch them pass, all checks, commit.

### Task 2: looks, lines and the field

**Files:** `src/view.rs`, `src/view/{looks,wrap,field}.rs`.

**Produces:** `looks::{Tag, Looks, Layout, Mistake}` with the 21 tags of the design,
`wrap::{width, wrap, flow, cut}`, `field::Field`: as in `ledger-pane`, tests with them.

- [ ] Tests copied and fitted to the tags; built-in look as in the mockups; commit.

### Task 3: the state

**Files:** `src/view/{reviews,state}.rs`.

**Produces:**
- `reviews::{Review, Standing, Reader}`: `Reader::look(&mut self, out: &Path, now) ->
  Option<Vec<Rc<Review>>>` reads only runs whose files changed; `None` when nothing did.
- `state::{State, Place, Row, Act, Done, Seen}`: `State::take(reviews)`, `key`, `click`,
  `click_option`, `wheel`, `paste`, as in `ledger-pane`. Places: `Reviews`,
  `Findings(run)`. Acts: `Settle`, `Close`, `Reopen`, `Delete`, `End`, `Open`, `Quit`.

- [ ] Tests: order and hiding; moving and going up; `1` to `4` and their fields; words needed
  for 2 and 3; no deciding while running or closed; the 0.7 seconds; words kept; close,
  delete and end ask first.
- [ ] Commit.

### Task 4: the code, and drawing

**Files:** `src/view/{code,draw}.rs`.

**Produces:** `code::Code::read(root, file, line) -> Code` (lines, the line, or what is
wrong); `draw::draw(frame, &State, &Looks, &[Mistake]) -> Places`.

- [ ] Tests: each screen of the mockups on the test backend at 112x30, 56x38 and 40x20; the
  code in its three places; a file that is gone, outside, a pipe, binary, over 8 MB, with
  escapes; every tag shows somewhere.
- [ ] Commit.

### Task 5: running it

**Files:** `src/view/run.rs`, `src/main.rs`, `tests/view.rs`.

**Produces:** `adversarial-review view [--looks]`; `view::run(root, settings_at, home)`.

- [ ] Tests in a terminal of the test's own: opens at the project from a folder within it;
  a review being written fills in; deciding writes the run; changed settings show at once;
  quitting, a signal and a closed terminal put things right; no `.adversarial-review`.
- [ ] Commit. Independent review of the epic; fix; commit.

## Epic 2: A new review

### Task 6: what Claude Code allows

- [ ] Try, on copies: which app and what name a plugin can tell of its chat; that a started
  turn waits for one that runs; that a script's session is told from a chat. Write what was
  found in the design.

### Task 7: the handing over

**Files:** `src/handoff.rs`, `src/job.rs`, `tests/handoff.rs`.

**Produces:**
- `handoff::Asked { root, what, base, marks, deep }`, `handoff::Chat { id, app, name,
  is_busy }`.
- For the view: `call(folder, view, root)`, `chats(folder, root) -> Vec<Chat>`,
  `give(folder, chat, &Asked) -> Given`, `Given::{is_taken, take_back}`.
- For the plugin: the job `plugin meet` with `{cwd, chat}` gives `{"review": Asked | null}`.

- [ ] Tests: sixteen takers of one thing; taken back is not taken; another project's call is
  not answered; old files go; another chat's is left; a file that is no JSON is passed over.
- [ ] Commit.

### Task 8: choosing and picking

**Files:** `src/view/{new,tree,state,draw}.rs`, `src/target.rs`.

**Produces:** `new::{Changes, changes(root)}` (branch, base, files with their counts);
`tree::Tree` with `rows`, `mark`, `open`, `selection`; measuring on a thread, 0.3 seconds
after the last mark.

- [ ] Tests: each row says what `target::measure` would do; links, ignored and hidden
  folders; the three choices, and only the third without git; drawing at three widths.
- [ ] Commit.

### Task 9: handing over from the view, and with no chat

**Files:** `src/view/{hand,state,draw,run}.rs`.

**Produces:** the chats as options `1` to `8` and "Another way…"; waiting, taken, lapsed;
`command::{line, start, copy}`.

- [ ] Tests: the view's command says what the pane's would, on the same cases
  (`contract/adversarial-review/commands.json`); waiting ends after 30 seconds; a chat that
  goes meanwhile; `claude` started and the view back after.
- [ ] Commit.

### Task 10: the plugin's part

**Files:** `hooks/{register.tsx,handoff.ts,tree.ts}`, `integration/`, the skill.

- [ ] Tests: no call, no program run; a call of this project is answered; a review is started
  once, after the turn that runs; a backtick is refused; a script does not answer.
- [ ] The skill: `--branch [<base>]`, `--uncommitted`. Commit. Independent review; fix.

## Epic 3: Delivery

### Task 11: `/review-terminal`

**Files:** `src/install.rs`, `src/job.rs`, `hooks/{terminal.ts,register.tsx}`.

- [ ] As `/ledger-terminal`, tests with it. Commit.

### Task 12: 0.9.0

- [ ] Downloads for each system (`downloads.sh`, the workflow), `RELEASE.md`, READMEs,
  `DEVELOPMENT.md`, the skill's `DESIGN.md`, `docs/windows-support.md`, version 0.9.0.
- [ ] Live on this Mac: the view; a review handed to a chat and run; Windows builds compile.
- [ ] What is left for the person: Windows and Zed's window by hand, push, release.
