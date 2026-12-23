# The Claude Code plugin on the ledger's program

Status: approved by the person, 2026-12-23 (D-WCQR). It carries out "Moving the plugin
onto the program" of `2026-12-22-ledger-mcp-server-design.md`, with Windows added
(D-X3BE), and in another order than was meant there: the person chose the first of
the approaches below (D-E9EK, 2026-12-23).

## Goal

- The plugin works on Windows as it does on a Mac, from one install and with nothing
  else to set up.
- It needs no `sqlite3` and no other command of the system's but `git`, and `bd` where
  the person has it.
- In the end the ledger's rules are written once, in Rust.

## Non-goals

- New features, or a change to the ledger's schema.
- Drawing the pane in Rust. Claude Code draws it, from the plugin's own code.
- `adversarial-review` on Windows, which is a plugin of its own.

## What stands in the way on Windows

| The plugin uses | On Windows | Instead |
|---|---|---|
| `sqlite3` | Not there | The program |
| `grep` through transcripts, for what a chat was carried on from | Not there | The program |
| `mkdir` | Not there | The program |
| `ls`, `rm` | Not there | Claude Code's own `$.fs`, on every system |
| `mv`, `cmp`, `chmod`, for the copy made before an upgrade | Not there | The program |
| `HOME` | Not set, or set by a Unix shell to a folder of its own | `USERPROFILE` |
| Project paths that begin with `/` | `C:/work/app` from git, `C:\work\app` from Claude Code | One spelling, git's |

`git` is on the `PATH`, and `bd` where the person has it. What this work teaches for the
other plugins is kept in `docs/windows-support.md`.

## What was tried

- **The program stands in for `sqlite3`.** The plugin sends SQL on standard input and
  reads JSON. A throwaway program of 40 lines, on the same SQLite the server uses, did
  that in its place: 122 of the 123 storage tests it was given passed unchanged. The
  one that failed sets itself up with `.restore`, a command of the `sqlite3` shell's
  that the plugin never uses. One more was not run: it holds an interactive `sqlite3`
  open, which the plugin never does either. Both tests need another way to set up.
- **The program runs on Windows.** Its tests pass there, last on 2026-12-23, the MCP
  server recorded a decision, and the view answered it. Clicks, the text of tickets and
  the limit on a command's time were tried there by hand.
- **A plugin can start it there** (2026-12-23, a throwaway plugin loaded for one session
  of Claude Code 2.1.357). It started from the plugin's own folder, by a path with either
  stroke, with `.exe` or without. The first start took 3.3 s, most likely while Windows
  looked the new file over, and later ones about 60 ms. That was an unsigned build made
  on the same machine; one that was downloaded has not been tried.
- **Text goes through it whole**: a decision titled with accents, Japanese and a check
  mark was recorded and read back the same.
- **A plugin's `$.fs` writes, reads and looks at files there**, and makes the folders.
- **Its size:** 6.2 MB for an ARM Mac, 2.8 MB compressed, with the server and the view.
  Six builds would make a download of about 17 MB.
- A compiled program inside a plugin installs, runs and is replaced by an update, on a
  Mac (2026-12-22).

## Approaches

1. **The program first runs the SQL, and the rules move after** (chosen). The plugin
   keeps its rules and its SQL, and runs the program instead of `sqlite3` and `grep`,
   and Claude Code's own `$.fs` instead of `mkdir` and the like. Windows works after
   that step. The rules then move over one group at a time, each held by the
   shared cases, and what they replace is deleted.
2. **The rules move at once**, as was meant before. Two copies end sooner, but Windows
   waits for all of it, and the first release changes both how the plugin is delivered
   and every line that writes.
3. **Windows only**: the program there and `sqlite3` on a Mac. The Mac's way of
   installing would not change, but there would be two ways to test for good.

The first was chosen because its first step is the riskiest part, delivering a program
inside the plugin, with the least else changed. The rules stay in two places somewhat
longer, which the shared cases hold together as they do now.

## Step 1: the program inside the plugin

**`ledger-pane plugin <job>`**, for the plugin alone and not described to people. Each
job reads JSON on standard input and writes JSON.

| Job | In place of |
|---|---|
| `sql` | `sqlite3 -bail -json`: runs a script on a database, making its folder first where there is none, and gives the last rows |
| `chats` | `grep` through transcripts |
| `copy` | `mv -n`, `cmp` and `chmod`: makes the copy kept from before an upgrade, readable by the person alone, under the first name free that day, and never over another file |

- **Other files are Claude Code's to handle.** Listing and deleting old copies go
  through `$.fs` on every system, so that there is one way to test. Making the ledger's
  folder does not, since `$.fs` makes one only by writing a file into it. Nor does
  making a copy: `$.fs.rename` replaces what is in its place, which could be the only
  way back to an older ledger, and it sets no permissions.
- **A project has one name.** Every path is kept as git writes it, by the rule the
  program has already (`written`, `windows_path`), and shared cases hold the plugin to
  the same. On Windows the plugin has the program tell a session's project once, by a
  fourth job, `project`: a folder opens there in any letter case, and only the system
  knows its true name.
- **The home folder is the program's too.** On Windows that is `USERPROFILE` before
  `HOME`, as Rust has it: a Unix shell there may set `HOME` to another
  folder, and the pane and the view would then show two ledgers.
- **A tracker's command is guarded as in the program**, which knows a shell by its
  Windows path too (`C:\bin\Sh.exe`). Neither knows `cmd` and `powershell` yet, and both
  read their arguments as code, so an ID or a link is never filled in after one.
- **The SQL is the plugin's own**, sent as now with every value as JSON.
- **The first start may be slow**, so what waits for it waits at least 15 s, as for
  `sqlite3` today.

**The right build.** The plugin holds one build for each system and processor and
picks by itself, by what `$.session.machine()` says of the system and the processor. A
shell script, meant for this before, cannot run on Windows. For a
computer with no build the pane says so and which there are. The builds are in
`programs/`, not `bin/`, which Claude Code puts on the path of the commands it runs.

**An older Claude Code** may lack `$.fs.remove` or `$.session.machine()`. The plugin's
manifest names the oldest it was tried with (`engines`), and stays off on one older.

| | ARM | Intel or AMD |
|---|---|---|
| macOS | yes | yes |
| Linux | yes | yes |
| Windows | yes | yes |

**Delivery** is as decided (D-7ARE): a zip on a GitHub release, named with its checksum
in the marketplace. The builds are made by a GitHub workflow, one machine for each
system, from the tagged commit. The Linux and Windows ones need no
library of the system's.

**`main` never holds the new plugin without its zip.** Until the marketplace names the
zip, a new install takes the plugin's folder from `main`, where there are no builds. So
the release is made from a tag on the branch, and `main` gets the code and the
marketplace's new entry in one push.

**The Mac's ledger is untouched.** The schema does not change, so version 2.5.0 can be
installed again at any time.

## Step 2: the rules move

A group at a time: decisions, tickets, sessions and topics, clearing and moving, then
upgrades. For each, the program gains a job, the shared cases run the plugin through
it, and the TypeScript for it goes. The view gains the same actions, which it lacks
today: topics, moving, renaming and clearing.

## Step 3: trackers

`bd` and the person's own status commands move last, so that the view can refresh
tickets too. On Windows many such commands are `.cmd` files, which have to be started
in another way.

## Still to try

1. **That our own zip, from a GitHub release, installs** on a Mac, on Linux and on
   Windows, with the programs still allowed to run. It takes a release, which waits for
   the person's approval, and so comes with the first version made this way.
2. **Whether Windows stops a program that was downloaded.** It is not signed. Claude Code
   downloads it, not a browser, so the usual warning may not come. Smart App Control, on
   some new installs of Windows 11, may refuse it; it is off on the machine at hand.

Neither holds up building: `--plugin-dir` runs the plugin from a folder until then.

## Checking it

- The plugin's storage tests and the shared cases, run through the program instead of
  `sqlite3`, on a Mac and on Windows.
- Text that is not English, and line breaks, through standard input on Windows.
- A path with spaces, another drive, a shared folder, and a linked working tree.
- An older plugin and this one on one ledger at once, on a Mac.
- Live on Windows: record, answer in the pane, answer in the view, settle, `/clear`,
  and a chat opened again.

## Calls made while writing this

These were not discussed; each can be changed:

- The jobs are the plugin's alone. They may change with each version, since the two are
  shipped together.
- The version is 3.0.0 when the program is first inside: it installs in another way.
- The plugin's `ledger-pane` is not put on the person's path. Whoever wants the view
  installs the program, until there is a better way.
