# adversarial-review

An independent review of a change, or of existing code, in Claude Code, and the
tools to act on it:

- [`/adversarial-review`](skills/adversarial-review/README.md) launches one
  reviewer agent that has not seen your reasoning. It reads the diff, the code
  around it and the governing documents, tries to show where they disagree,
  and writes findings plus an HTML report to `.adversarial-review/` in the
  repository. With `--path` it reviews files and folders as they stand, with no
  change needed, in or out of a git repository.
- [`/adversarial-review-resolve`](skills/adversarial-review-resolve/README.md)
  works through a run's findings, records each as fixed, invalid or deferred,
  and closes the run.
- `/review-pane` opens a pane beside the chat. In it you can start a review,
  picking files and folders from the project's tree, and follow a run's live
  severity counts, findings and their detail. It opens only when you type the
  command.

The skills are also named with the plugin's prefix,
`/adversarial-review:adversarial-review` and
`/adversarial-review:adversarial-review-resolve`, which reach them if another
command takes the short name.

## Install

Install from GitHub, no clone needed:

```bash
claude plugin install adversarial-review --marketplace richATavail/ai-plugins-skills
```

or, inside Claude Code,
`/plugin install adversarial-review --marketplace richATavail/ai-plugins-skills`.
It loads in the next session, or after `/reload-plugins`. It needs Claude Code
2.1.348 or later and nothing else. To update it:

```bash
claude plugin marketplace update plugins-skills
claude plugin update adversarial-review@plugins-skills
```

The install name is `adversarial-review@plugins-skills`: the marketplace is
`plugins-skills`, not the repository's name. [`../README.md`](../README.md)
covers older Claude Code, updating, the `No marketplace by that name` error,
and working from a checkout.

### Systems

| System | |
|---|---|
| macOS 11 or later, Apple silicon or Intel | Works |
| Windows 11, Intel or AMD | Works, also where Claude has only PowerShell |
| Windows, ARM | Its tests pass; not tried by hand |
| Linux, Intel or AMD, or ARM | Its tests pass; not tried by hand |

To review a change takes git; to review existing code does not. The plugin carries a
program of its own for each system, which keeps the runs. It sends
nothing anywhere. For a project on a Windows shared folder (`\\server\share`) the pane
shows no reviews, since Claude Code lets no plugin read one.

### Going back

Version 0.7.1 was the last with Python scripts, and works on macOS and Linux with
Python 3.12. It and this one read each other's runs. To go back:

```bash
claude plugin marketplace remove plugins-skills
git clone https://github.com/richATavail/ai-plugins-skills && cd ai-plugins-skills
git checkout f462f93
claude plugin marketplace add "$(pwd)"
claude plugin install adversarial-review@plugins-skills
```

## Claude's tools

A review and what follows it use four tools of the plugin's, which Claude loads when
it needs them:

| Tool | Does |
|---|---|
| `review_target` | Says what a review of existing code would cover; changes nothing |
| `review_run` | Starts and finishes runs, records what became of findings, closes runs |
| `review_note` | Adds a reviewer's finding or check to its run |
| `review_delete` | Deletes a closed run |

They write only to `.adversarial-review/` in the project, and two lines to the
repository's own `.git/info/exclude`, so that git passes over the runs.

## Configure

Settings are read in layers, each overriding the one before it key by key:

1. `skills/adversarial-review/config.toml`, the defaults the plugin ships. Do
   not edit it: an update replaces it.
2. `~/.claude/adversarial-review.toml`: your own defaults, for every
   repository. It takes the same keys as the shipped file.
3. `<repo>/.claude/adversarial-review.toml`: a project's defaults, which may be
   committed.
4. `<repo>/.claude/adversarial-review.local.toml`: personal overrides for one
   clone, never committed.
5. The command's arguments.

They set the models offered, the default scope, the `deep` dimensions, paths to
leave out, extra documents the reviewer must read, and the editor the pane
opens findings in (`[pane].editor`).

## The pane

Type `/review-pane`. With no review in the project it offers a new one;
otherwise it shows the latest run. The pane
polls the run folder every two seconds, so findings appear as the reviewer
writes them. Give it the keyboard with ctrl+x then tab. The keys:

| Key | Does |
|---|---|
| `n`, `p` | Next or previous finding |
| `h`, `m`, `l` | Limit the list to high, medium or low severity (press again to clear) |
| `o` | Open the selected finding's file and line in your editor |
| `r` | Open the list of recent reviews (press again to close) |
| `w` | Start a new review, unless one is running (see below) |
| `x` | Delete the run on screen, when it is closed (asks first: `y` deletes, `x` cancels) |
| `0` to `9` | Pick the latest run, or a numbered run from the chooser |

The editor is Zed if it is installed, else IntelliJ IDEA, else VS Code. Set another in
your own `~/.claude/adversarial-review.toml`:

```toml
[pane]
editor = "C:\\Tools\\my-editor.exe"
```

A project's files can choose only among Zed, JetBrains' IDEs, VS Code, Cursor, VSCodium
and Windsurf, by name such as `"idea"`, since they may come from somebody else. On
Windows an editor's `.exe` is started, never a `.cmd` or `.bat` file.

### Starting a review from the pane

Press `w` (or just open the pane, when there are no runs) and choose:

- **changes** (`b`): starts `/adversarial-review`, which asks in the conversation what
  to compare.
- **files and folders, as they stand** (`f`): opens the project's tree.

```
Choose what to review: 2 picked · 1 excluded
[ ] whole project
[ ]   node_modules/ ▸ open (build output or dependencies?)
[+]   src/ ▾ close
[-]     generated/ ▸ open
 +      main.ts
[ ]   tools/ ▾ close
[+]     cli.py
```

Move with the arrow keys or the mouse. Enter on a name picks it, then excludes
it, then clears it. `o` opens or closes the folder you are on, as does clicking
`▸ open`. Brackets hold a mark you set, and
a mark without them comes from a folder above.

Picking a folder does not bring in likely build output and dependencies, files git
ignores, repositories inside it, or, outside git, hidden folders. They stay
unmarked in the tree; pick one yourself to have it reviewed. Paths your
configuration ignores are left out too, though the tree does not show that.

Before a review starts, the confirmation names what is skipped because git
ignores it, and the report's Coverage section does so afterward.

| Key | Does |
|---|---|
| `o` | Open or close the highlighted folder |
| `s` | Start the review: the conversation asks for the goal and models, and to confirm |
| `e` | Put the command in your prompt instead, to add a `--goal` or change a path |
| `d` | Turn the `deep` review on or off |
| `c` | Clear the selection |
| `w` | Go back |

The selection stays until its review starts, so you can return to it if you
choose "Change the selection". It is not saved when the session ends.

## Finding a past, resolved or running review

The pane shows one run at a time, the latest by default. Press `r` for the
eight most recent, one row each:

```
1: Oct 9, 3:11 AM · 1 open · The goal of this review is to review the updat… ◂
2: Oct 8, 9:00 PM · resolved · branch chore/linux-gate-fixes against main
```

A row gives when the run started (your local time), where it stands (`running`,
`N open`, `deferred` or `resolved`) and what it was asked: its goal, else its
scope. `◂` marks the one on screen. Press its number to open it, or `0` for the
latest. The pane header says "Press r to switch" whenever more than one run exists.

A run shows `closed` once it has been closed (see the review skill's README). Only a closed run can be deleted from the pane: `x` appears next to the
keys then, asks you to confirm, and removes just that run's folder. The pane
never closes a run itself.

To list every run, including older ones, with the same states, use
`/adversarial-review-resolve --list` (or `--list-pending`, `--list-resolved`).
That is a command typed at the Claude Code prompt, not a pane key.

## Files

- `skills/adversarial-review/`: the review skill. Its `DESIGN.md` is the plan
  the plugin is built to; `TESTING.md` says what was checked.
- `skills/adversarial-review-resolve/`: the resolve skill.
- `hooks/summary.ts`: reading a run folder into the view the pane draws;
  `hooks/tree.ts`: the new-review tree and the command it builds. Both are pure,
  with tests beside them. `hooks/register.tsx` is the engine wiring, and
  `hooks/register.test.tsx` presses the screens. `hooks/tools.ts` describes Claude's
  tools.
- [`adversarial-review/`](https://github.com/richATavail/ai-plugins-skills/tree/main/adversarial-review)
  at the top of the repository: the program's source.
- `DEVELOPMENT.md`: checking a change.
