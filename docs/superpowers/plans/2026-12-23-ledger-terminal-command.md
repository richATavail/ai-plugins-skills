# The terminal view from the plugin, and clear downloads: build plan

> **For agentic workers:** REQUIRED SUB-SKILL: use superpowers:subagent-driven-development
> or superpowers:executing-plans, task by task. Steps use checkboxes.

Status: approved by the person, 2026-12-23 (D-6Y6Q).

**Goal:** `/ledger-terminal` gives a person the terminal view at a path that stays, and
GitHub makes each release's downloads and text. Version 3.1.0.

**Architecture:** the Rust program gains a job `install`, which copies the program itself
to a fixed folder. The plugin calls it for the new command, and at a session's start to
replace an older copy. The workflow's `pack` job also makes the single downloads and the
release's text.

**Tech stack:** Rust 2024, TypeScript hooks, Bash, GitHub Actions. No new library.

**Spec:** `docs/superpowers/specs/2026-12-23-ledger-terminal-command-design.md`. Where the
two disagree, the design wins.

## Global constraints

- The ledger's schema stays at version 4.
- `DESIGN.md` and `docs/windows-support.md` are edited before the code they describe.
- The plugin never changes `PATH` or a shell profile, and makes no copy unasked.
- No test writes to the real `~/.claude`. Trials use a home folder of their own.
- `main` does not get the new plugin before the marketplace names its zip.
- Every item documented, private ones too. Rust with tabs, 80 columns. American spelling.
  No bead IDs in code or commits. No commit trailers.
- Commits, pushes, tags and releases each wait for the person's approval. Each epic ends
  with its checks, an independent review, and the person's review.

**Checks:** those of `2026-12-23-ledger-plugin-on-the-program.md`, for plugin and program.

## Review focus

1. A view is open from the copy on Windows while a newer plugin starts: the copy is
   replaced and the view goes on. (Task 2)
2. Two sessions replace the copy at the same moment: one whole program is there after,
   and neither fails. (Task 2)
3. A session with an older plugin starts after a newer one: the copy stays. (Task 2)
4. The copy hangs or is not a program: it is replaced, and the start is not held up.
   (Tasks 2, 3)
5. The home folder has a space in its path: the lines shown still work. (Task 3)

---

# Epic 1: `/ledger-terminal`

### Task 1: one version

**Files:** `ledger-pane/Cargo.toml`, `Cargo.lock`, `tests/plugin.rs`; the plugin's
`.claude-plugin/plugin.json`.

- [ ] Test `the_program_and_the_plugin_have_one_version`: `CARGO_PKG_VERSION` equals
  `version` in `../plugins/claude-code/ledger-pane/.claude-plugin/plugin.json`. It fails
  with `0.1.0` against `3.0.0`.
- [ ] Set both to `3.1.0`. It passes, and `ledger-pane --version` prints
  `ledger-pane 3.1.0`.

### Task 2: the program copies itself

**Files:** create `ledger-pane/src/plugin/install.rs`; modify `src/plugin.rs`, and
`src/tracker.rs` if its runner has to be shared; test `tests/plugin.rs`.

**Produces:** the job `install`, given `{"folder": "<path>", "is_update": <bool>}`.
Answers `{"path": "<path of the copy>", "version": "<the copy's version now>"}`, or
`null` for an update where there is no copy.

- [ ] Tests, each with a folder of its own and first seen failing:
  - no copy, `is_update: false`: the copy is there, runs, and tells this version; on Unix
    its mode is `755`
  - no copy, `is_update: true`: `null`, and the folder is not made
  - a copy telling `ledger-pane 3.0.9`: replaced
  - a copy telling `ledger-pane 99.0.0`: left as it is, and `version` is `99.0.0`
  - a copy that is no program, and one that never ends: replaced
  - two at once over an old copy: both answer, the copy runs, no other file is left but a
    `.old.exe` on Windows
  - Windows alone: the copy is running; it is replaced, the running one goes on, and the
    next run after it ends deletes the `.old.exe`
  - a folder that cannot be written to: a reason in words, and the old copy still there
- [ ] Implement. Write to `ledger-pane.<token>.part` in the same folder, then rename it
  over the copy. Where that fails and a copy is there, rename the copy to
  `ledger-pane.<token>.old.exe` and try again; put it back if the second try fails too.
  Compare versions as three numbers. A `.part` older than an hour is deleted.
- [ ] Document the job in `src/plugin.rs` and in `DESIGN.md` §8.
- [ ] The program's checks pass.

### Task 3: the command and the upkeep

**Files:** `DESIGN.md` §7, §8 and the change log first; then `hooks/program.ts` (the job's
name), create `hooks/terminal.ts` with its test, `hooks/register.tsx`,
`hooks/register.test.tsx`, `integration/`.

**Produces:** `terminalWords(onWindows: boolean, version: string): string` in
`hooks/terminal.ts`: the answer, word for word as in the design.

- [ ] Tests of `terminalWords` for both kinds of system: the design's text exactly, no
  path written out from the home folder, and quotes around what may hold a space.
- [ ] Tests in `register.test.tsx`: `/ledger-terminal` runs `install` with
  `is_update: false` and shows the words; a refusal is shown with its reason; it works
  when the ledger could not be opened; a session's start runs `install` with
  `is_update: true` once, does not wait for it, and shows nothing when it fails.
- [ ] Implement, and register the command with the description
  `Put the ledger's terminal view on this computer and show how to start it`.
- [ ] An integration test runs the real job in a temporary folder.
- [ ] By hand, with a home folder of its own on the Mac, and on Windows: the command; both
  lines it shows, pasted into a new terminal; an update from an older copy with a view
  open.
- [ ] The plugin's checks pass; findings go into `docs/windows-support.md`.

---

# Epic 1b: moving items in the view (D-FWFG)

**Spec:** `docs/superpowers/specs/2026-12-23-ledger-view-moving-design.md`, approved
2026-12-23 (D-2GSE).

### Task 3a: the rule, in both programs

**Files:** `contract/ledger-pane/README.md` and new cases in `written/`;
`ledger-pane/src/store.rs`, `tests/contract.rs`; the plugin's
`integration/contract.integration.ts`.

**Produces:** in Rust, `Store::move_item(project, tracker, id, target: &Target) ->
Result<bool>`, where `Target` is `Session(id)` or `New { topic: Option<id>, name }`. The
case step is `{"do": "move", "tracker", "id", "to": {"session"} or {"topic", "name"}}` and
gives `moved` or `missing`.

- [ ] Write the cases the design lists, with their `end`. The plugin passes them with its
  `moveItem` and `moveItemToNewSession` as they are; Rust fails for want of the step.
- [ ] Implement in one transaction, with the event's words exactly as the plugin's.
- [ ] A test that a session's name is made as the plugin's `namedAfter` makes it, by
  cases shared with it: the day, line breaks, a long title, no words.

### Task 3b: the keys in the view

**Files:** `ledger-pane/src/view/state.rs`, `draw.rs`, `run.rs`; `tests/view.rs`; the
program's README.

- [ ] Tests on the state: each row of the design's table; the hold outlasting tiers; what
  `m` says where it cannot go; `x`; letters in a field; an item that goes while held.
- [ ] Tests on the drawing: the line that names the item, also one too long for the
  window; the keys shown and clicked.
- [ ] Implement. A test in a real terminal moves an item to another topic.
- [ ] By hand on the Mac and on Windows; the README's keys, and what is done only in the
  pane.

---

# Epic 2: downloads and the release

### Task 4: GitHub makes the downloads and the text

**Files:** create `ledger-pane/downloads.sh` and `ledger-pane/RELEASE.md` (the template,
with `@VERSION@`); modify `.github/workflows/ledger-pane.yml`, `DEVELOPMENT.md`.

**Produces:** `downloads.sh <builds> <licenses> <version> <plugin zip> <out folder>`, which
fills the folder with the six archives, `SHA256SUMS.txt` and `notes.md`.

- [ ] Write the template from the text now on the 3.0.0 release, with `/ledger-terminal`
  for those who have the plugin, and without the lines true of 3.0.0 only.
- [ ] Write the script. It fails when a build is missing, when an archive does not unpack
  to a program that can be run, when `notes.md` names a file that is not there, or when
  an `@` mark is left.
- [ ] Run it on the Mac with the builds of 3.0.0. See it fail with one build taken away.
- [ ] The `pack` job runs it and keeps the folder; the `release` job adds all of it to the
  draft, and still runs nothing of the repository's.

### Task 5: what people read

**Files:** both `ledger-pane` READMEs, `plugins/claude-code/README.md`, `DEVELOPMENT.md`.

- [ ] Plugin's README: the terminal view and `/ledger-terminal`; what to delete after
  uninstalling; what the two messages at install mean (the options not set, and "a hook
  may approve or rewrite every tool call").
- [ ] Program's README: get it from the plugin or from the release page first, and build
  it only if you want to; Zed's settings with the path that stays.
- [ ] Every command in them run as written.

### Task 6: the release

- [ ] GitHub passes the commit on all six systems.
- [ ] Ask, then tag `ledger-pane-3.1.0`. Look over the draft: files, sums, text; add what
  is new.
- [ ] Ask, then publish. Name the zip and its SHA-256 in the marketplace on the branch.
- [ ] Update from 3.0.0 in a trial configuration on the Mac; follow the page's commands on
  the Mac and on Windows.
- [ ] Ask, then bring `main` to the branch in one push.

## Not in this plan

- Trying Linux by hand, which the person means to do soon. The texts say it is untried
  until then.
- Homebrew, Scoop, `winget`, crates.io, signing.
- `email-guard` and `adversarial-review` on Windows.
