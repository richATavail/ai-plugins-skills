# adversarial-review on a program of its own

Status: approved by the person, 2026-12-23 (D-MHF1, D-E48C, D-WMST).

## Goal

- `adversarial-review` works on Windows, Linux and macOS from its one install, with
  nothing else to set up.
- A person can read and act on findings in any terminal, without Claude Code.
- Runs made by today's version stay readable, and the review itself stays as it is.

## What stands in the way

| Today | Trouble |
|---|---|
| Three scripts, about 4,000 lines with their tests, that need Python 3.12 | Windows often has no Python. The one Apple's tools bring is 3.9, so a Mac may fail too |
| The skill makes a run with `mkdir`, `printf`, `grep`, `date`, `$(…)` | PowerShell, which is all Claude has on Windows without Git for Windows, runs none of it as written |
| Reviewers append findings with `cat >> … <<'JSON'` | The same; and what PowerShell appends may not be UTF-8 |
| `jq` for the counts | On few computers |
| The pane: `HOME`, paths that begin with `/`, `rm`, `which`, Zed's path on a Mac | Wrong or missing on Windows |

## Non-goals

- Changing what reviewers check, the brief's words about it, or the report's looks.
- Running a review without an AI agent, or with one other than Claude. The program is
  made so that this can be added (see Later).
- Sharing code with `ledger-pane`. What is alike is copied and may then differ.

## Approaches to how Claude reaches the program

1. **Tools the plugin gives Claude** (chosen). The arguments are JSON, so no shell
   reads a path or a finding's text on any system. `ledger-pane` does it so, and a
   separate agent, as a reviewer is, was seen to load and call such a tool (2026-12-23).
2. The plugin's `bin/` folder. Documented for the Bash tool only, and says nothing of a
   different file for each system.
3. The program's path in the skill's text. Each system needs another, and each shell
   other quotes. Findings hold code, with every quote there is.

An agent that a workflow starts, as `deep` does, was seen to load and call such a tool too
(Claude Code 2.1.357, 2026-12-23).

## Release 1 (0.8.0): the program

A Rust crate at the top of the repository, `adversarial-review/`, does what the scripts
and the skill's shell lines do. The plugin carries six builds of it, in a zip from a
GitHub release, as `ledger-pane` does.

### Claude's tools

| Tool | Does | In place of |
|---|---|---|
| `review_target` | Measures what was picked, and checks a division among reviewers | `target.py` |
| `review_run` | Starts a run, finishes it with its report and counts, lists runs, finds one, records what became of findings, applies verdicts, closes and reopens | The skill's shell lines, `runs.py`, `render_report.py`, `jq` |
| `review_note` | Adds a reviewer's finding, check, or files read, to a run | `cat >>` |
| `review_delete` | Deletes a closed run | `runs.py delete` |

- They are loaded when needed, so that a session without a review does not carry their
  descriptions.
- `review_note` refuses a note with a missing or wrong field, and says which, while the
  reviewer can still mend it. Today a bad line stops the report at the end. It writes
  only into a run that is `running`, and one line at a time, whole, however many
  reviewers write at once.
- `review_run` gives the diff command with the commits already in it, so that there is
  nothing in it for a shell to work out.
- Deleting is a tool of its own so that a person can allow the others and still be
  asked for this one. The skill asks before it, as now.

The rules stay: only a closed run is deleted; `close` refuses while a finding is open or
a deferred one has no reason; a damaged file is refused, never dropped.

### The files

`.adversarial-review/<run>/` keeps its files and their format. A run made by 0.7.1 can be
listed, resolved, closed and rendered by 0.8.0, and the other way around.

One file is new, an empty `lock`. Whoever changes a run holds it for that moment, so that
two agents who record something at once do not undo each other. Readers never wait for it.

### The pane

It stays as it is to look at. Beneath it:

- paths and the home folder are handled as `ledger-pane` does on Windows
  (`docs/windows-support.md`);
- deleting a run, and opening a file in an editor, go through the program;
- the program finds the editor: the one configured, else Zed, IntelliJ IDEA or VS Code
  where each system installs them. **It starts none through a `.cmd` or `.bat` file.** The
  file's name comes from a finding, and Windows' shell could run part of it.

A project's files, `.local.toml` too, may be another person's. They choose only among the
editors the program knows, by name. Any other program is named in the person's own
`~/.claude/adversarial-review.toml`. Until 0.7.1 the project's files could name any.

In the diff command, a quote in a path becomes `?`, once for each byte of it, which stands
for any one byte to git. No other way of writing it is read alike by a Unix shell and PowerShell.

### Moving from Python without changing the review

- The Python scripts are the measure until the end. The same runs and folders go through
  both, and every report and every answer must be the same, to the byte for a report.
- What their self-tests check becomes tests of the program, on all six systems.
- The scripts are deleted in the last step, once the person has agreed to it.

## Release 2 (0.9.0): the terminal app

`/review-terminal` puts the program at `~/.claude/adversarial-review/bin/` and says how to
start it, as `/ledger-terminal` does, with the same care for updates. Without Claude Code
it is downloaded from the release.

`adversarial-review view`, in a project:

- **Runs**, the newest first, with where each stands. The one being written fills in as
  reviewers work.
- **Findings** of a run by severity, each with its scenario, evidence and the code around
  its line. `o` opens the place in an editor.
- **Deciding:** a finding is marked fixed, invalid or deferred, with a reason where the
  rules ask for one; then the run is closed, reopened or deleted.
- **A new review:** of the changes, or of files and folders picked and excluded in the
  project's tree. It is handed to a Claude chat (below). The view itself runs no review.

**Handing a review to an open chat.** The person may work in Zed, with a Claude chat open
and the view in a terminal beside it. Starting a review in the view should then feel as it
does in Claude Code's own pane:

- The view lists the Claude chats that are open in the project and have the plugin, in Zed,
  in Claude Code or elsewhere. With one, it goes there; with several, the person chooses.
- The plugin in that chat takes it up within a few seconds and starts the review there, as
  if the command had been typed. Claude asks for the goal and the models, and has the
  person confirm, in the chat's own form. Nothing is started that they have not confirmed.
- The view says that it waits, and then shows the run as it fills.
- **It lapses.** One that no chat has taken up within 30 seconds is withdrawn, and the view
  says so. A review never starts later by surprise, nor twice.
- It holds what was picked, never a command: the plugin builds that, by the pane's rules,
  so that another program's file cannot have a chat run something else.
- With no chat open, the view shows the command, to paste, and offers to start `claude`
  with it in this terminal.

Tried on 2026-12-23 with the Claude Code that Zed brings (2.1.355), started as Zed starts
it: a plugin's timer ran a skill's command that only a person may call, and its arguments
came through with their quotes and spaces. Still to be seen in Zed's own window.

It is drawn with **Ratatui**, and looks and behaves as `ledger-pane view` does: the same
keys where they mean the same, the mouse, side by side or stacked.

**Colors go by tags**, as there. Every part has a name, such as a severity, a status, the
code's line in question or the selected row, and a person gives it colors and style in
`~/.claude/adversarial-review/view.toml`. A change shows at once in an open view.

**Mockups come first, in Claude Design**, as for the ledger's view: the runs, a run's
findings beside their detail and stacked, deciding on a finding, picking files, and
handing a review to a chat, each wide and narrow. The person chooses from them. What they
choose goes into a design of the view's own, and only then is it built.

## Releases on GitHub

- Its own workflow, tag (`adversarial-review-<version>`) and text. A download for each
  system comes with 0.9.0; until then the program does nothing for a person by itself.
- **`releases/latest` then no longer means `ledger-pane`**, whose README links there. Its
  README names its own releases before the first of these is published.
- `engines` asks for the oldest Claude Code that passes the tests, and not above the one
  that Zed brings.

## Later

- An MCP server, so that other agents (Zed's, Codex) can review and record findings. The
  tools above are made of jobs that take and give JSON, so a server can offer the same.
- `email-guard` on Windows.

## Checking it

- Tests of the program on six systems; the plugin's own; the workflow's.
- Both programs over the same runs, as above.
- By hand on a Mac and on Windows, there once with PowerShell only: a review of a change,
  one of existing code with two reviewers, a `deep` one, resolving, closing, deleting, the
  pane.
- An independent review of each epic.
