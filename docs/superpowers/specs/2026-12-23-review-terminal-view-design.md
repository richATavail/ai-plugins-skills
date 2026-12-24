# Reviews in a terminal of their own

Status: approved by the person, 2026-12-23 (D-YCAB). It details release 2 (0.9.0) of
`2026-12-23-adversarial-review-program-design.md`, whose program it adds to.

Mockups: the canvas "Review terminal view" in Claude Design. Chosen there: the code across
the bottom (D-RJ1Q), and deciding by numbers (D-BYKF).

## Intent

A review's findings are seen in Claude Code's own pane, or in a report that can only be
read. A person who works in Zed or another editor has neither beside their code, and
deciding on a finding means asking an agent to record it. This gives them their reviews in
any terminal: to read, to decide, and to start another in a chat that is open.

## Goals

- One command shows the reviews of a project, wherever they were made.
- A finding is read with its code beside it, and decided on with one key and a line of
  words.
- A review is started from the view, and runs in a Claude chat of the person's choice, in
  Zed as well as in Claude Code.
- Someone who knows `ledger-pane view` knows this one: the same keys where they mean the
  same, the mouse, the looks.

## Non-goals

- **Running a review.** Claude does, in a chat. The view hands over and shows.
- **Replacing the pane.** `/review-pane` stays as it is.
- Reviews of several projects at once. The view is of the project it is started in.
- Another agent than Claude. The handing over is made so that one can be added.

## The view

`adversarial-review view`, in any folder of a project. It opens at that project's reviews.
In a terminal of 100 columns or more the list and the details are side by side; in a
narrower one the details open beneath the row. `v` switches between the two, whatever the
width, until the view ends.

**Reviews.** The newest first, each with what was asked (its goal, else its scope), when,
and where it stands: running, how many findings are open, all dealt with, failed, closed.
`s` hides those that are closed. The details give what was reviewed, the checks that were
made, and the findings by severity. A running one fills in as reviewers record.

**A review's findings.** By severity, those that are open; `s` shows those that are dealt
with, by what became of them. Beside the list stand what goes wrong, how it was confirmed,
other places with the same fault, and what can be decided.

**The code** lies across the bottom, the full width: the lines around the finding's, that
one marked. It follows the selection. The wheel over it scrolls through the file.

- It takes a third of the height, and at least seven lines of code. In a terminal of fewer
  than 24 rows, and when stacked, it stands within the finding's details instead, five
  lines of it.
- It is the file as it is now, not as the review saw it. When the file is gone, or shorter
  than the line, it says so.
- Only a file inside the project is read, by the rule that opens an editor.

**Deciding.** `1` Fixed, `2` Not a defect, `3` Later, each also by a click. A field opens
for a line of words:

| Decision | Recorded as | The words |
|---|---|---|
| Fixed | `fixed` | What changed. May be left empty |
| Not a defect | `invalid` | Why. Needed |
| Later | `deferred` | Where it went, such as an issue. Needed |

`4` opens a finding again that was dealt with. Nothing can be decided while the review
runs, or once it is closed.

**Closing.** With nothing open, `c` closes the review; on a closed one it opens it again.
`x` deletes a closed review after `y`.

**A review that stopped by itself**, since its chat was closed, would run for good. When
nothing in it has changed for ten minutes its row says for how long, and `x` ends it as
failed, after `y`. What was found stays.

| Key | Does |
|---|---|
| Arrows, `j` `k`, Page Up and Down, Home, End | Move |
| Enter | Opens a review, or goes into a finding's details when stacked |
| `1` `2` `3`, `4` | Decide on a finding, open it again |
| `o` | Opens the finding's place in the editor, as the pane does |
| `c` | Closes a review, or opens a closed one again |
| `x` | Deletes a closed review, or ends one that stopped |
| `n` | A new review |
| `u`, Backspace | Goes up |
| `s` | Shows or hides what is done |
| `v` | Split or stacked |
| `?`, `q`, Ctrl-C | Lists the keys, quits |

`o` opens an editor here and reopens an item in the ledger's view. The pane's meaning was
kept, since both show the same findings.

**What is as in the ledger's view** (`2026-12-22-ledger-terminal-view-design.md`), and is
copied, not shared: clicks and the wheel; the 0.7 seconds after a change by someone else in
which a key that acts does nothing; words kept that were put aside; looking for changes
each second and reading only then; text from a file shown as plain text only; the terminal
put back in whatever way the program ends.

## A new review

`n` asks what to review:

1. **This branch**, against the branch it left. The details list the files that changed.
2. **What is not committed.**
3. **Files and folders as they stand.** The project's tree opens, to pick (`+`) and leave
   out (`-`) with Space. The rules are the program's own, so what a row says is what will
   be read. The details give the size, and `d` makes it a deep review.

Without a git repository only the third is offered. Then the person chooses who does it.
The chats open in the project are listed with their app, their name and whether they are
at work. The goal and the models are asked in the chat, which confirms before anything
runs, as today.

## Handing a review to a chat

### Approaches

1. **Through files in the person's own folder** (chosen). The plugin in each chat already
   looks at a few files every two seconds. Works in any app, on every system.
2. A local network port that each chat listens on. Quicker by a second, but a plugin
   cannot open one, and a firewall may ask about it.
3. Typing into the chat's terminal. Zed's chat has none.

### How it goes

Everything lies in `~/.claude/adversarial-review/handoff/`, never in the project: a
project's files may come from somebody else, and could then ask for a review by themselves.

1. **The roll call.** While the view is choosing who does it, it keeps a file there that
   names the project. A chat whose plugin sees its own project named answers with a file:
   the app, the chat's name, whether it is at work. Both are renewed every few seconds and
   count for ten. With no view open nothing is written, and a chat only lists that folder.
2. **The handing over.** The view writes what was picked, addressed to one chat.
3. **The taking.** That chat's plugin takes it: the program makes a second file beside it,
   which only one can do, reads the review and deletes both. So it is taken once, and never by a chat
   it is not for.
4. **The start.** The plugin builds the command from what was picked, by the rules of the
   pane, and runs it as the pane does. Claude Code keeps it until the chat's turn has
   ended, and the view says so of a chat that is at work.
5. **It lapses.** After 30 seconds, or on `x`, the view takes it back by the same step. If
   that finds nothing, the chat has it.

- **It holds what was picked, never a command.** A name that holds a backtick or a control
  character is refused, as in the pane.
- Only a chat with a person at it answers: not a script's, and not an agent's.
- Files older than a minute are deleted by whoever sees them.
- When the review begins, it appears in the list, and the view goes to it if the person is
  still waiting there.

### With no chat open

The view says so and shows the command. `1` starts Claude Code with it in this terminal,
and the view comes back when Claude Code ends; `2` copies it. On Windows only a
`claude.exe` is started: a `.cmd` file is read by a shell, which could run part of a file's
name. With no such program there, only copying is offered.

### In the skill

`/adversarial-review` gains `--branch [<base>]` and `--uncommitted`, for the two choices
that had no argument. A scope given so is not asked about again.

### What Claude Code allows

Looked up and tried on 2026-12-23 and 24, with Claude Code 2.1.355 as Zed runs it:

- A plugin can start a command by itself, from a timer. It is run once the chat is idle.
- A Claude chat in Zed is told from a script by `CLAUDE_CODE_ENTRYPOINT`, which is `sdk-ts`,
  and `CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS`, as `ledger-pane` does it; and Zed from
  another editor by `ZED_ENVIRONMENT`. None is documented. Without them a chat is not listed.
- A plugin is not told a chat's name. The list gives the beginning of its first prompt.

Still to be seen in Zed's own window: a review taken there, and its questions answered.

## Its looks

By tags, as in the ledger's view, in `~/.claude/adversarial-review/view.toml`, with
`background`, `layout` and `[colors]`. `adversarial-review view --looks` prints what is in
force. The ten names that both have (`top`, `list`, `detail`, `field`, `keys`, `heading`,
`border`, `selected`, `muted`, `error`) mean the same, so a person can copy those over.
Besides them: `high`, `medium`, `low`, `running`, `done`, `answered` (what went well),
`place` (a file and line), `code`, `cited` (the line in question), `picked`, `excluded`.

No color carries meaning alone: ● open, ✓ fixed, – not a defect, → later, ■ closed, and ▸
at the line in question.

## Getting it

- `/review-terminal` in Claude Code puts the program at
  `~/.claude/adversarial-review/bin/`, says how to start it, and suggests the alias
  `reviews`. The plugin keeps that copy up to date, as `ledger-pane` does.
- The release gains a download for each system.

## The program

The crate gains `view`, drawn with Ratatui, on what it has: reading runs, deciding,
closing, measuring, opening an editor. The view adds no rule about reviews of its own. Its
state is kept apart from its drawing, so that both are tested without a terminal. The
handing over is two jobs, for the view and the plugin alike, with a test in which many try
to take one thing at once.

## Stages

1. **Reading and deciding**: the view without `n`.
2. **A new review**: choosing, picking, handing over, the plugin's part, the skill's
   arguments. It begins with what is to be tried.
3. **Delivery**: `/review-terminal`, downloads, texts, live trials on a Mac, on Windows and
   in Zed, and the release.

## Checking it

- Each screen of the mockups, on Ratatui's test screen, at 112, 56 and 40 columns.
- Another program changing a run while the person types, decides or deletes.
- A finding whose file is gone, outside the project, very long, or no text.
- Two views and three chats: a review is taken once, by the chat it was for; one taken back
  is not taken; a chat that closes between the roll call and the handing over.
- Old handoff files left by a program that was killed.
- On a Mac, on Windows, and in Zed's terminal with a Zed chat beside it.

## Settled while building it

- A review of files in a repository within the project is not handed over: its review
  would be kept there, and never be seen in this view. The view says to start it there.
- A review can be handed over once what was picked is counted, which says whether there is
  anything to review.
- The view goes to the review it handed over, and not to another that begins meanwhile: one
  of a change, or of the same files.
- A number that begins to mean something else, as when a chat opens or closes, does nothing
  for 0.7 seconds.
- `.adversarial-review`, a run and its files are not followed where they are links, and a
  pipe is not read.

## Calls made while writing this

These were not discussed; each can be changed:

- The code moves into the finding below 24 rows, and when stacked.
- "Fixed" needs no words; the other two do.
- `c` both closes a review and opens it again.
- A review with no change for ten minutes can be ended as failed.
- The view goes to a review it handed over once that begins.
- The alias `reviews`.
