# The ledger's and the reviews' screens in foreman: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** foreman's terminal view has a tab for the ledger and one for the reviews, which keep their state, and foreman reads both records itself.

**Architecture:** Each of the two views is parted into a screen (state, news, events, drawing into an area) and a runner (the terminal). A small crate `tool-screen` holds the trait and the queue of events. foreman depends on both programs as libraries by path, and its runner serves all tabs.

**Tech Stack:** Rust 2024, 1.90; Ratatui 0.30.2, crossterm 0.29, rusqlite 0.44 (bundled); the plugins in TypeScript on `claude-code` hooks.

**Spec:** `docs/superpowers/specs/2026-12-28-foreman-screens-design.md`

## Global Constraints

- `ledger-pane view` and `adversarial-review view` look and work as now; `tests/view.rs` of both passes unchanged.
- The code built into foreman never changes the form of the ledger's file, and never makes one.
- A panic in one tool's screen or reader leaves foreman and the other tabs going.
- A cloned project cannot have foreman run a program: `[[screens]]` counts only in `~/.claude/foreman.toml`.
- Neither plugin needs foreman. Nothing recorded is deleted by turning a tool off.
- Only a runner sets signal and panic hooks, the mouse and the terminal's modes.
- `[links]` in foreman's settings keeps its meaning.
- Tabs and 80 columns, every item documented, `unsafe_code = "forbid"`, clippy without warnings, American spelling, no ticket IDs in code or commits, no trailers in commits.
- Nothing is pushed, tagged or released before the whole block is done.

## Found while planning

Cargo builds a shared dependency once, with every feature that any part asks for. So foreman gets three things it does not have now, each with a check in Task 3:

- `serde_json/preserve_order`: JSON objects keep the order of insertion instead of the alphabet's.
- `crossterm/use-dev-tty`: on macOS and Linux keys are read another way.
- `rmcp` and `tokio`, for the ledger's server, unless that is a feature of the ledger that foreman leaves out. It becomes one, on by default.

A caught panic still runs the panic hook, which gives the terminal back. The hook has to know that a guard is at work.

## Review Focus

1. A click or a key typed just as the tab changes: it reaches only the tab that was drawn when it was made (Task 4).
2. The ledger's file is upgraded by its plugin while foreman is open: the tab goes over to the ledger's own program with a line that says so, and typed text is not lost without a word (Task 5).
3. The window gets smaller than a tool's smallest while text is being typed: the text is still there when it is large again (Task 2).
4. The person's `foreman view` was started in a folder that is deleted later: tabs say so and nothing panics (Task 4).
5. Quitting with a draft for an item in another project than the one shown: it is named, with its project (Task 6).

## Files

| File | |
|---|---|
| `tool-screen/{Cargo.toml,src/lib.rs}` | new: the trait `Screen`, `Want`, and `Waiting`, the queue of events with its rules |
| `ledger-pane/src/view/run.rs` → `screen.rs`, `run.rs` | `Running` becomes the screen; `run.rs` keeps the runner |
| `adversarial-review/src/view/run.rs` → `screen.rs`, `run.rs` | the same |
| `ledger-pane/src/store.rs` | `Ledger::open_as_it_is` |
| `foreman/src/view/tabs.rs` | new: which tabs there are, which is shown, the line at the top |
| `foreman/src/view/guard.rs` | new: catching a panic |
| `foreman/src/link/{ledger,reviews}.rs` | read by library, else by program |
| `foreman/src/switch.rs` | new: whether a tool is turned off |
| both plugins' `hooks/register.tsx`, `hooks/switch.ts` | off and on |

---

### Task 1: The crate with the trait

**Files:** Create `tool-screen/Cargo.toml`, `tool-screen/src/lib.rs`, `tool-screen/check.sh`.

**Interfaces, produced:**

```rust
pub trait Screen {
	/// Looks for news. One that is not shown keeps only its number current.
	fn turn(&mut self, is_shown: bool) -> bool;          // whether to draw
	fn take(&mut self, event: Event) -> Want;
	fn draw(&mut self, frame: &mut Frame<'_>, area: Rect) -> bool; // draw again at once
	fn patience(&self) -> Duration;                      // until its next turn
	fn is_writing(&self) -> bool;
	fn unsent(&self) -> Vec<Unsent>;                     // drafts
	fn open_count(&self) -> Option<usize>;
	fn is_back(&mut self, came: Result<(), String>);     // after Want::Lend
}
pub struct Unsent { pub project: String, pub of: String }
pub enum Want { Stay, Pause, Leave, Lend(Box<Command>) }
pub struct Waiting(VecDeque<Event>);
impl Waiting {
	pub fn gather(&mut self, patience: Duration) -> io::Result<()>;
	pub fn next(&mut self, is_drawn: bool, is_writing: bool) -> io::Result<Option<Event>>;
	pub fn clear(&mut self);
}
```

`Want::Pause` means: draw before the next event is taken, as after a notice. `next` holds a click back until all is drawn, and on Windows turns the Enter keys of a paste into line breaks, by the code both views have now (`is_click`, `has_press`, `is_enter`, `breaking`, `gather`).

- [ ] Tests: `a_click_waits_until_all_is_drawn`; `a_paste_of_keys_sends_nothing` (its Windows rule taken as an argument, so that every system runs it); `keys_come_in_their_order`.
- [ ] Run `cargo test` there: they fail. Implement. They pass; `./check.sh` passes.
- [ ] Commit.

### Task 2: Both views as screens

**Files:** Modify both `src/view/run.rs`, `src/view.rs`, `src/view/draw.rs`, `Cargo.toml`; create both `src/view/screen.rs`. Test: `src/view/screen.rs` of each.

**Interfaces, produced:**

```rust
// ledger_pane::view
pub struct LedgerScreen;
impl LedgerScreen {
	pub fn new(database: PathBuf, settings_at: PathBuf, project: Option<String>, is_built_in: bool) -> Self;
	pub fn show(&mut self, item: &str, topic: Option<&str>);
	pub fn at_project(&mut self, root: &str);
}
// adversarial_review::view
pub struct ReviewsScreen;
impl ReviewsScreen {
	pub fn new(root: &Path, settings_at: PathBuf, home: PathBuf, is_built_in: bool) -> io::Result<Self>;
	pub fn show_only(&mut self, reviews: Option<Vec<String>>, begins_in: Option<&Path>);
}
```

Both implement `Screen`. `draw` takes `area` in place of `frame.area()` (`ledger-pane/src/view/draw.rs:1274`, `adversarial-review/src/view/draw.rs:2253`). Starting Claude Code becomes `Want::Lend`. `is_built_in` has the ledger go no further up than the project, `q` leave without asking, and the reviews span all worktrees with their names; it includes what `--from-foreman` does.

- [ ] Tests in each crate, drawing into a buffer: `it_draws_only_within_its_area` (area with an offset; every cell outside is untouched, and a click on a key at the foot hits it there); `what_is_typed_outlives_a_window_too_small`; `built_in_it_ends_at_the_project`; for the reviews `one_piece_reviews_only_and_all_again`.
- [ ] They fail. Part `Running`, moving code and not changing it. They pass.
- [ ] Both `tests/view.rs`, unchanged: they pass. `git diff --stat` shows no line of them.
- [ ] The full checks of both crates. Commit each crate by itself.

### Task 3: foreman reads with the libraries

**Files:** Modify `foreman/Cargo.toml`, `foreman/src/link.rs`, `link/ledger.rs`, `link/reviews.rs`, `ledger-pane/Cargo.toml` (feature `server`, default), `ledger-pane/src/{lib,main,store,read}.rs`, `adversarial-review/src/read.rs`. Test: `foreman/tests/reading.rs`, `ledger-pane/tests/opening.rs`.

**Interfaces:**

```rust
// ledger_pane::store: opens a ledger of a form it knows, and changes nothing
pub fn open_as_it_is(path: &Path) -> Result<AsItIs>;
pub enum AsItIs { Open(Ledger), None, OtherForm }
// ledger_pane::read, adversarial_review::read: the same JSON as the command prints
pub fn answer(...) -> Result<Value>;
```

`link::ledger::read_with` and `link::reviews::read` keep their signatures. They use the library, and `ask` as now for `OtherForm`, or for a review that cannot be read.

- [ ] Tests: `an_older_and_a_newer_ledger_stay_byte_for_byte` (without the ledger's program: `Link::Missing`, and the file's bytes and those beside it are the same); `the_ledgers_program_is_asked_for_another_form`; `library_and_program_say_the_same` (both JSON values equal on a made record); `a_panic_in_a_reader_is_a_failed_link`.
- [ ] Tests for what Cargo joins: `the_record_and_the_page_are_as_before` (a fixed record gives the page and `plan --export` that are kept as text files from before the change).
- [ ] They fail; implement; they pass. The state page on a copy of the real record, before and after: `diff` is empty but for times.
- [ ] Measure `foreman plugin tick` and the program's size before and after, ten runs each. A clear rise goes to the person before going on.
- [ ] Commit.

### Task 4: Tabs

**Files:** Create `foreman/src/view/tabs.rs`, `guard.rs`. Modify `view/run.rs`, `view/screens.rs`, `view/paint.rs`, `view/control.rs`. Test: `tabs.rs`, `foreman/tests/tabs.rs`.

**Interfaces:**

```rust
pub(crate) enum At { Foreman, Ledger, Reviews, Other(usize) }
pub(crate) struct Tabs { /* the screens by project, and which is shown */ }
impl Tabs {
	pub(crate) fn go(&mut self, at: At);
	pub(crate) fn line(&self, wide: u16) -> Row;         // None shown with foreman alone
	pub(crate) fn unsent(&self) -> Vec<Unsent>;
}
pub(crate) fn guarded<T>(act: impl FnOnce() -> T) -> Result<T, String>;  // the panic's words
```

A screen is made when its tab is first shown, and kept by project. foreman's own view stays as it is and becomes the first tab without implementing the trait: its runner is the one that serves all.

- [ ] Tests in `tabs.rs`, with a stand-in screen: `only_the_shown_tab_gets_keys_and_draws`; `brackets_are_typed_in_a_text_field`; `another_project_and_back_finds_it_as_it_was`; `a_panic_leaves_the_others` (in `turn`, `take` and `draw`; the panic hook does not give the terminal back); `foreman_alone_has_no_line`.
- [ ] Tests in `tests/tabs.rs`, in a terminal: a draft in the ledger, `]` twice, `[` twice, the draft is there; a click on a tab; the board at 80 by 23 still shows its lanes; the project's folder is deleted while open.
- [ ] They fail; implement; they pass. `tests/view.rs` of foreman: only what says how the ledger is opened may change.
- [ ] Commit.

### Task 5: Ways between the tabs, and the fallback

**Files:** Modify `foreman/src/view/{run,control,tabs}.rs`. Test: `foreman/tests/tabs.rs`.

- [ ] Tests: Enter on a question is at that item, and Esc from there is back at the board; Enter on a review shows that piece's only, and the key for all shows all; a review begun there is of the piece's worktree; starting Claude Code (a stand-in) and leaving it gives back all tabs; a ledger of another form opens its own program and the tab says why; the form changes while a draft is typed: a line names the draft before the tab goes over, and its text can still be copied.
- [ ] They fail; implement with `Want::Lend` and `Act::Answer`/`Act::Reviews`; they pass. Commit.

### Task 6: Quitting with something unsent

- [ ] Tests: `q` in foreman with a draft asks and names item and project; a second look at `n` keeps all; held answers ask whether to send them; `q` in the Ledger tab asks nothing.
- [ ] They fail; implement in `Control::key` for `Act::Quit` with `Tabs::unsent`; they pass. Commit.

### Task 7: Turning a tool off

**Files:** Create `hooks/switch.ts` in both plugins; modify their `register.tsx`, `tools.ts`; create `foreman/src/switch.rs`; modify foreman's `ask.rs`, `state.rs`, `page.rs`, `register.ts`. Tests beside each.

The switch is a file `~/.claude/<name>/off`: its being there means off. It is not in the settings files, which the person writes by hand and a program should not rewrite *(call)*.

- [ ] Plugin tests, for each: off, no tool, pane or instruction is registered and no hook acts; the command that turns it on is there and says so; on again gives all back after a reload; the text names `/reload-plugins`.
- [ ] foreman's tests: `foreman_sets_the_same_switch`; with the reviews off no piece lacks a review, and the page says that they are off; with each, both and neither there the view opens.
- [ ] They fail; implement; they pass. The two skills of the reviews say that they are off. Commit each part.

### Task 8: Installed together

- [ ] `dependencies: ["ledger-pane", "adversarial-review"]` in foreman's `plugin.json`; `claude plugin validate`.
- [ ] `foreman --version` names both versions. `foreman/same-as-released.sh` fails where `ledger-pane/`, `adversarial-review/` or `tool-screen/` differ from their latest tags; the workflow runs it for a tag. The workflows of all three watch the folders they are built from.
- [ ] Try with packages from a local folder and a `CLAUDE_CONFIG_DIR` of its own: new install; update over ledger 3.6.0 and reviews 0.21.0.
- [ ] Commit.

### Task 9: Other programs by settings

- [x] Tests: `[[screens]]` of the person makes a tab, and its program (a stand-in) gets the window in the project's folder; the same in both files of a project is ignored and named; the command goes without a shell (`"; touch x"` is an argument); a name twice, or none, is a mistake that is named.
- [x] They fail; implement; they pass. Commit.

### Task 10: What has to be shown to work

- [x] Go through that section of the design, line by line, and write beside each which test shows it:
  - Typed text, scrolling, the selected item: `tests/tabs.rs` `what_is_typed_survives_all_the_tabs…`; to another
    project and back: `view/tabs.rs` `another_project_and_back_finds_it_as_it_was` (each screen is kept whole).
  - Keys, mouse, pasting: `only_the_shown_tab_gets_keys_and_draws`, `the_mouse_is_for_the_tab_that_is_shown`, and the
    pastes in the first test. macOS here, Linux in the workflow; Windows by hand, still to do.
  - Claude Code from the Reviews tab: `a_question_leads_to_the_ledger_and_a_review_to_the_pieces_own`.
  - Ledgers of another form: `tests/reading.rs` `an_older_and_a_newer_ledger_stay_byte_for_byte`,
    `the_ledgers_program_is_asked_for_another_form`; `tests/tabs.rs` `a_ledger_of_another_form_goes_to_its_own_program`.
  - Panics: `a_panic_leaves_the_others`, `link.rs` `a_panic_in_a_reader_is_a_failed_link`, `tests/faults.rs`.
  - The same reviews counted, with worktrees: `the_reviews_of_all_worktrees_are_read_without_their_program`, and
    `[Reviews 2]` in `tests/tabs.rs`.
  - The state page on a copy of a real record: compared by hand on Dec 28, the same.
  - Off, both off, not installed: `a_tool_that_is_turned_off_has_no_tab`,
    `what_the_person_turned_off_is_left_out_whatever_is_set`, `foreman_alone_has_no_line`, `tests/asks.rs`.
  - foreman's own record: its tests of before, unchanged.
  - Measured: start 0.74 s before and after; the view's memory 13.8 to 16 MB; the program 6.7 to 8.3 MB.
- [ ] By hand: `foreman view` on a copy of the real record, all tabs, mouse and paste. Windows on the test machine after asking the person.
- [ ] READMEs of all three, the texts for setting up with an agent, `RELEASE.md`.
