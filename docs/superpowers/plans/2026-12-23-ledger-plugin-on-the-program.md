# The Claude Code plugin on the ledger's program, step 1: build plan

> **For agentic workers:** REQUIRED SUB-SKILL: use superpowers:subagent-driven-development
> or superpowers:executing-plans, task by task. Steps use checkboxes.

Status: approved by the person, 2026-12-23 (D-0JCZ).

**Goal:** the `ledger-pane` plugin works on Windows as on a Mac, from its one install,
with no `sqlite3` or Unix command.

**Architecture:** the Rust program gains three jobs for the plugin alone (`sql`, `copy`,
`chats`). The plugin keeps its rules and its SQL and calls the program where it now runs
`sqlite3`, `grep`, `mv` and the like. GitHub builds the program for six kinds of
computer, and the plugin is delivered with all six inside a zip.

**Tech stack:** Rust 2024, `rusqlite` with its own SQLite, `serde_json`; TypeScript hooks;
GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-23-ledger-plugin-on-the-program-design.md`,
step 1 only. Steps 2 and 3 get plans of their own. Where this plan and the design
disagree, the design wins.

## Global constraints

- The schema stays at version 4. Version 2.5.0 must be able to use the same ledger at
  the same time, and be installed again.
- `DESIGN.md`, the shared cases and `docs/windows-support.md` are edited before the code
  they describe. A finding on Windows goes into `docs/windows-support.md` when it is made.
- User text never becomes SQL: values travel as one JSON literal, as now.
- No test opens `~/.claude/ledger-pane`, and no trial session on the Mac runs while the
  installed `ledger-pane` is on: it writes to the real ledger.
- `main` does not get the new plugin before the marketplace names its zip.
- Every item documented, private ones too. Rust with tabs, 80 columns. American
  spelling. No bead IDs in code or commits. No commit trailers.
- Commits, pushes, tags and releases each wait for the person's approval. Each epic ends
  with its checks, an independent review, and the person's review.

**Checks, plugin** (from its folder): `claude plugin validate .`; `claude plugin test .`;
`npx --yes -p typescript@5.6.3 tsc --noEmit -p .`; `node --test integration/*.integration.ts`.

**Checks, program** (from `ledger-pane/`): `cargo fmt -- --check`; `cargo clippy
--all-targets -- -D warnings`; `cargo test`; `cargo doc --no-deps`.

## Review focus

1. Two sessions upgrade one ledger at the same moment: one copy, whole, and neither
   replaces the other's. (Task 2)
2. A Unix shell on Windows sets `HOME` to another folder: the pane and the view still
   show one ledger. (Task 5)
3. One folder reached as `c:\work\app`, `C:\work\app` and `C:/work/app`: one project.
   (Tasks 4, 5; other letter case live, Task 9)
4. A computer with no build, or a program that will not start: the pane says why and the
   session goes on. (Task 5)
5. A tracker's command on Windows that goes through `cmd` or `powershell`: an ID is never
   read as code. (Task 4)

---

# Epic 1: the plugin runs on the program

Tried on the Mac with `--plugin-dir`. Nothing is released.

### Task 1: the `sql` job

**Files:** create `ledger-pane/src/plugin.rs`, `ledger-pane/tests/plugin.rs`; modify
`ledger-pane/src/lib.rs`, `ledger-pane/src/main.rs`.

**Interfaces.** Produces the command `ledger-pane plugin <job>`: one JSON object on
standard input, one JSON value on standard output, exit 0. A failure prints its reason
alone on standard error, without the `ledger-pane: ` lead since the pane shows it, and
exits 1. In Rust: `pub fn run(job: &str, input: impl Read, output: impl Write) ->
Result<(), String>`.

`sql` takes `{"database": "<path>", "sql": "<script>"}` and gives the rows of the last
statement that returned any, `[]` when none did.

- [x] Write the failing tests in `tests/plugin.rs`, running the built program:
  - `the_last_rows_are_given`: `SELECT 1 AS a; SELECT 2 AS b, NULL AS c, 1.5 AS d, 'é' AS e;`
    gives `[{"b":2,"c":null,"d":1.5,"e":"é"}]`; `CREATE TABLE t (x);` gives `[]`.
  - `the_first_failure_ends_the_script`: a transaction that inserts one
    key twice exits 1, says `UNIQUE constraint failed`, and leaves no row.
  - `foreign_keys_are_on`: a row naming a missing parent is refused.
  - `it_waits_for_another_writer`: with a write lock held for 1 s, the script succeeds.
  - `the_folder_is_made`: a database two missing folders down opens.
  - `a_job_it_does_not_know_and_input_that_is_not_json_are_refused`: exit 1, a sentence,
    no panic.
- [x] Run `cargo test --test plugin`; expect failures for the unknown command `plugin`.
- [x] Implement `run` and `fn sql(database: &Path, script: &str) -> Result<Value, String>`
  with `rusqlite::Batch`; wait 5 s for a lock, `foreign_keys` on. A blob is an error,
  since the plugin stores none. `plugin` is left out of `--help`.
- [x] Run the program's checks; expect all to pass.

### Task 2: the `copy` job

**Files:** modify `ledger-pane/src/plugin.rs`, `ledger-pane/tests/plugin.rs`.

**Interfaces.** Takes `{"database": "<path>", "version": 3, "day": "2026-12-21"}`; `day` is
the person's own, which the plugin knows. Makes the copy beside the database and gives
`{"name": "ledger-v3-2026-12-21.db"}`; `-2` to `-20` for further ones that day. While it is
made it is called `<name>.<token>.part`, `<token>` of `[0-9a-z]+`: the names
`backups.ts` reads and deletes by.

- [x] Write the failing tests:
  - `a_copy_is_whole_and_of_the_version_asked_for`: rows equal, `user_version` 3, no
    `.part` left.
  - `a_copy_is_the_persons_alone` (Unix): mode `0600`, and already so while it is a part.
  - `sessions_at_once_leave_one_copy`: eight programs at once give one name and one file.
  - `another_ledgers_copy_is_kept`: a different file under the name is unchanged and the
    copy is `-2`; so too a folder under the name.
  - `a_ledger_upgraded_meanwhile_is_refused`: version 4 where 3 was asked: exit 1, no file.
  - `twenty_a_day_and_no_more`: exit 1, `there are 20 copies from today already`.
  - `a_day_that_is_no_day_is_refused`: `../x` as `day` writes nothing.
- [x] Run them; expect `no job copy`.
- [x] Implement `fn copy(database: &Path, version: i64, day: &str) -> Result<String, String>`:
  create the part empty with mode `0600`, `VACUUM INTO` it, check `integrity_check` and
  the version, then name it with `fs::hard_link`, which refuses a name that is taken, and
  remove the part. A name taken by the same bytes is that copy. On a disk without hard
  links, claim the name with `create_new` and rename over the claim. Any failure removes
  the part and gives the first reason.
- [x] Run the program's checks; expect all to pass.

### Task 3: the `chats` job

**Files:** modify `ledger-pane/src/plugin.rs`, `ledger-pane/tests/plugin.rs`.

**Interfaces.** Takes `{"folder": "<Claude's folder>/projects", "type": "derived-from",
"chats": ["<id>"], "is_first_only": true}` and gives `{"<id>": ["<line>", …]}`: the lines
holding `"type":"<type>"` in every `<id>.jsonl` at any depth. What a line means stays the
plugin's to judge.

- [x] Write the failing tests: `lines_are_found_in_every_folder`,
  `only_the_first_of_a_file_when_asked`, `a_projects_folder_that_is_a_link_is_entered`,
  `a_folder_that_cannot_be_read_hides_no_other` (Unix), `an_id_is_a_name_and_no_pattern`
  (`*` finds nothing), `a_line_that_is_not_text_is_passed_over`.
- [x] Run them; expect `no job chats`.
- [x] Implement `fn chats(...) -> Map<String, Value>`: one walk for all the IDs, links
  below the top not followed, files read line by line.
- [x] Time it on the person's real transcripts, reading only, against the `grep` it
  replaces; expect well inside the 2 s limit. Say the numbers in the review.

### Task 4: one spelling for a path, and shells known on Windows

**Files:** create `contract/ledger-pane/paths/windows.json`,
`plugins/claude-code/ledger-pane/hooks/paths.ts`, `hooks/paths.test.ts`; modify
`contract/ledger-pane/README.md`, `contract/ledger-pane/trackers/commands.json`,
`ledger-pane/src/project.rs`, `ledger-pane/src/tracker.rs`, `hooks/trackers.ts`,
`integration/contract.integration.ts`.

**Interfaces.** Produces, in `paths.ts`:
`windowsPath(path: string): string`; `isWholePath(path: string): boolean`, true of
`/work`, `C:/work`, `C:\work` and `//server/share`, false of `C:work` and `--show-toplevel`.

- [x] Move the ten pairs of `a_windows_path_is_written_as_git_prints_it` into
  `windows.json` as `[{"given", "written"}]`, and run them from both programs. The plugin's
  run fails: no `paths.ts`.
- [x] Implement `windowsPath` by the same rule as `windows_path` in `project.rs`.
- [x] Add to `settings.json`, where a shell is refused, none `kept`: `["C:\\bin\\Sh.exe","-c","x {id}"]`,
  `["cmd","/c","x","{id}"]`, `["CMD.EXE","/k","{url}"]`, `["powershell","-File","x.ps1","{id}"]`,
  `["pwsh","-c","x {id}"]`; and one that is: `["cmd","/c","x"]`. Both programs' runs fail.
- [x] In both programs refuse a placeholder anywhere after `cmd`, `powershell`, `pwsh`,
  `wsl` or a `.cmd` or `.bat` file, which Windows runs through `cmd`, and give the plugin's `isShell` the program's rule for `\` and `.exe`.
- [x] Run both programs' checks; expect all to pass.

### Task 5: the plugin's SQL goes through the program

**Files:** create `hooks/program.ts`, `hooks/program.test.ts`; modify `hooks/register.tsx`
(`runSqlOn`, `start`, `projectAt`, `makeLink`, `settingsPath`), `hooks/store.ts` (`PRELUDE`
and `rows`), `hooks/whereabouts.ts` (`repositoryAt`), `hooks/register.test.tsx`,
`integration/harness.ts`, `integration/store.integration.ts`,
`integration/backups.integration.ts`, `ledger-pane/tests/shared.rs`,
`.claude-plugin/plugin.json`, `.gitignore`, `DESIGN.md`.

**Interfaces.** Consumes tasks 1 and 4. Produces, in `program.ts`:

```ts
/** The builds there are, as `programs/<name>/ledger-pane`, with `.exe` on Windows. */
export const BUILDS = ['macos-arm64', 'macos-x86_64', 'linux-arm64', 'linux-x86_64', 'windows-arm64', 'windows-x86_64'] as const
export type Machine = { sysname: string; machine: string }
/** The build for a machine, by its path in the plugin's folder; null when there is none. */
export const buildFor = (machine: Machine): string | null
/** Runs one job; rejects with the program's own reason. */
export type Program = (job: 'sql' | 'copy' | 'chats', input: unknown) => Promise<unknown>
/** The person's home folder, or undefined. */
export const homeFrom = (isWindows: boolean, env: { HOME?: string; USERPROFILE?: string }): string | undefined
```

- [x] Refresh `.claude-plugin/types` by loading the plugin once in a Claude Code 2.1.357
  session with the installed plugins off; `tsc` then knows `$.session.machine()`.
- [x] Capture beads from the `PowerShell` tool as from `Bash`, and from `bd.exe`: on
  Windows Claude has both tools.
- [x] Write the failing tests:
  - `buildFor`: `Darwin`/`arm64`, `Linux`/`aarch64` and `Windows_NT`/`x86_64` give
    `programs/macos-arm64/ledger-pane`, `programs/linux-arm64/ledger-pane`,
    `programs/windows-x86_64/ledger-pane.exe`; `FreeBSD`/`x86_64` gives null.
  - `homeFrom`: on Windows `USERPROFILE` wins over `HOME`, and `HOME` serves alone;
    elsewhere only `HOME` counts.
  - `register.test.tsx`: with no build the pane says `There is no build of the ledger's
    program for FreeBSD x86_64. There are builds for macOS, Linux and Windows, each for
    ARM and Intel or AMD.`, and a prompt and a tool call go through; a program that will
    not start is named in the pane; on Windows a root of `c:\work\app` is recorded as
    `C:/work/app`; a `trackers_file` of `D:\t.json` is read there and `~\t.json` in the
    home folder.
- [x] Implement. Send `{database, sql}`; drop `PRELUDE`; `rows` takes the parsed array.
  The stand-in in `register.test.tsx` answers the program where it answered `sqlite3`.
  Keep the 15 s limit, which covers a slow first start.
- [x] Point `harness.ts` and `shared.rs` at the built program: `LEDGER_PANE_PROGRAM`, else
  `ledger-pane/target/debug/ledger-pane`, with a sentence saying to build it when it is
  not there. Set up the `.restore` test by copying the closed files, and hold the reader of
  `store.integration.ts` open with Node's own `node:sqlite`.
- [x] Add `an older plugin and this one write one ledger at once`: twenty writers through
  the `sqlite3` shell and twenty through the program, forty rows after. Skipped where
  there is no `sqlite3`.
- [x] In `plugin.json` add `"engines": {"claude-code": ">=2.1.357"}`; ignore `programs/` in git.
- [x] Run all checks of both; expect all to pass.

### Task 6: copies and carried-on chats go through the program

**Files:** modify `hooks/backups.ts`, `hooks/whereabouts.ts`, `hooks/register.tsx`, their
tests and `integration/backups.integration.ts`, `integration/whereabouts.integration.ts`,
`DESIGN.md`, `DEVELOPMENT.md`.

**Interfaces.** Consumes tasks 2, 3 and 5. `BackupTools` becomes
`{ program: Program; database: (path: string) => LedgerFile; list: (folder: string) =>
Promise<{ name: string; kind: string }[]>; remove: (path: string) => Promise<void> }`.
`earlierSessions` and `endedAs` take a `Program` where they took a `CommandRunner`.

- [x] Change the integration tests to the new tools first. Those on racing, naming,
  comparing and permissions go, since task 2 holds them now; all on expiry stay. Add: a
  folder named as a copy is neither listed nor removed; a copy already gone when it is
  removed is no failure; one that cannot be removed is reported and the rest still go.
- [x] Implement `keepCopy(tools, folder, version, at): Promise<string>` as one `copy` job;
  delete `settle`, `isSame`, `mustRun`, `namesIn` and `LedgerFile.copyTo`.
- [x] Ask for all of `endedAs`'s chats in one `chats` job.
- [x] Search `hooks/` for `sqlite3`, `mkdir`, `'ls'`, `'mv'`, `'rm'`, `cmp`, `chmod` and
  `grep`; expect no command left but `git`, `bd` and the person's own.
- [x] Try it live on the Mac: `--plugin-dir`, a home folder of its own, and a build put in
  `programs/`. Record, answer in the pane, settle, `/clear`, open a chat again, and
  upgrade a version 3 ledger.
- [x] Run all checks; independent review of the whole epic; stop for the person.

---

# Epic 2: the builds, and Windows

Needs the branch pushed, which is asked for first.

### Task 7: builds and tests for six computers

**Files:** create `.github/workflows/ledger-pane.yml`, `ledger-pane/.cargo/config.toml`.

- [x] On a push that touches the program, the plugin or `contract/`, on each machine:
  build for release, run the program's tests and the plugin's integration tests (Node 24)
  through that build, and keep the build. The workflow's token may only read.

  | Build | Runner | Target |
  |---|---|---|
  | `macos-arm64` | `macos-15` | `aarch64-apple-darwin` |
  | `macos-x86_64` | `macos-15-intel` | `x86_64-apple-darwin` |
  | `linux-arm64` | `ubuntu-24.04-arm` | `aarch64-unknown-linux-musl` |
  | `linux-x86_64` | `ubuntu-24.04` | `x86_64-unknown-linux-musl` |
  | `windows-arm64` | `windows-11-arm` | `aarch64-pc-windows-msvc` |
  | `windows-x86_64` | `windows-2025` | `x86_64-pc-windows-msvc` |

- [x] In `config.toml` set `+crt-static` for both Windows targets, and
  `MACOSX_DEPLOYMENT_TARGET` to `11.0`. Check with `ldd`, `otool -L` and `dumpbin
  /dependents` that a build needs nothing beyond the system's own; fail the run otherwise.
- [x] Skip on Windows only tests of links and of Unix permissions, each saying why.
- [x] Push, and expect six green runs. This is the first run on Linux and on ARM Windows:
  record in `docs/windows-support.md` what it shows.

### Task 8: the zip

**Files:** create `plugins/claude-code/ledger-pane/package.sh`; modify the workflow.

- [x] After the six, one Linux job runs `package.sh <builds> <out.zip>`: the plugin's
  tracked files without its tests and `integration/`, and the builds in `programs/`, each made
  executable, which GitHub's own keeping of files undoes. It prints the zip's SHA-256.
- [x] The job fails unless the zip holds all six builds, `plugin.json` is at its top, and
  `ledger-pane --version` runs from the unpacked Linux one.
- [x] On a tag `ledger-pane-<version>` that equals `plugin.json`'s version, it makes a
  **draft** release with the zip. Not `ledger-pane--v<version>`: Claude Code looks for tags of
  that form, and the tagged folder has no builds. Only this job may write.

### Task 9: live on Windows

- [x] On the Windows machine, inside `ledger-pane-build` only, unpack the zip and run
  `claude --plugin-dir` on it with `HOME` cleared. Expect each to work: the pane opens;
  record; answer in the pane; answer in the view; settle; `/clear`; open a chat again; a
  title with accents, Japanese and a line break; a bead's text.
- [x] Open one project from a folder typed in another letter case, from a linked working
  tree, from a path with a space, from another drive where there is one, and outside
  any repository. Expect one project each, the view and the pane agreeing.
- [x] See that a bead made through each of Claude's two command tools is recorded, and what
  becomes of a `bd` that is a `.cmd` file.
- [x] `bd` 1.2.2, on that machine, does not know `--include-ephemeral`, so no bead was
  recorded: ask again without it (D-H1AW).
- [x] A folder in another letter case was a second project: have the program tell a
  session's project on Windows, by a job `project`.
- [ ] See that no console window flashes while the plugin works.
- [x] Put each result in `docs/windows-support.md`, what failed too. Independent review of the
  epic; stop for the person.

---

# Epic 3: release 3.0.0

Every step that others can see is asked for by itself.

### Task 10: what people read

**Files:** `plugins/claude-code/ledger-pane/README.md` (Install, Systems, going back),
`DEVELOPMENT.md`, `DESIGN.md`, `plugins/claude-code/README.md`, `README.md`,
`ledger-pane/README.md`, `plugin.json` (`3.0.0`).

- [x] Say which systems work and how each is known, the Claude Code needed, and that
  `sqlite3` is needed only to query the ledger by hand. Going back to 2.5.0 is a checkout
  of its commit, with the ledger left as it is.
- [x] List the licenses of the crates in the program, for the zip.
- [x] A checkout no longer runs the plugin by itself: say how to build the program into
  `programs/` and start `claude --plugin-dir`.

### Task 10a: the pane by its keys alone (D-80R3)

- [x] Tab onto a row and Enter acts on that row, whatever keys are drawn above it.
- [x] What is typed after `r`, `e`, `n` or `Something else…` goes into the field that opens.
- [x] Each has a test that fails without it, and both were tried live on a Mac and on Windows.

### Task 11: the release

- [ ] On that commit, on the Mac, run `claude plugin validate .`, `claude plugin test .` and
  `tsc`: GitHub runs none of the three, since it has no Claude Code.
- [ ] Ask, then tag the branch's commit and push the tag. Expect a draft release.
- [ ] Ask, then publish it.
- [ ] On the branch, change the marketplace's entry to
  `{"source": "archive", "url": "<the release's zip>", "sha256": "<its SHA-256>"}`.
- [ ] Before `main` changes, install from a marketplace folder with that entry, in a home
  folder of its own on the Mac, and on Windows if the person allows an install there.
  Expect the pane to work, and on Windows no block of the downloaded program. This
  settles both items of the design's "Still to try".
- [ ] Ask, then bring `main` to the branch in one push, and update the person's own plugin.
- [ ] If the zip is wrong after that: put the marketplace's old entry and the plugin's folder
  as at 2.5.1 (`5aa5381`) back on `main`. The ledger needs nothing.

## Not in this plan

The rules moving to Rust, and trackers through `.cmd` files (steps 2 and 3 of the design);
`email-guard` and `adversarial-review` on Windows; signing the builds; the MCP server's
own packages.
