# The ledger's and the reviews' screens in foreman

Status: put to the person for approval, 2026-12-28. Two choices in it are the person's: the screens are built in
(D-6WZA), and off means fully off (D-K2XW). The rest is proposed. A second reader checked it against the code; the
calls made on what they found are marked *(call)*.

It changes `2026-12-26-orchestration-plugin-design.md` in one point, see "What this takes back".

## Intent

foreman is where the person manages the work: it holds the plan, and shows what the ledger and the reviews
know of each piece. To do anything in those two, foreman starts another program in its place and waits
until that ends. What was open there, how far it was scrolled and what was typed and not sent is gone then.
Neither can be opened as such: there is a way only through a question or a piece.

The person wants one place for all of it, in one install, with each tool still there by itself. More tools
are to join. wovenspec, which ties specifications to code, is the first; it is not released, and has no
terminal view yet.

## Goals

- The ledger's and the reviews' screens are part of foreman's terminal view, and going between the three
  loses nothing.
- foreman reads both records itself, without starting their programs.
- Installing foreman brings the other two. Each can be turned off, fully.
- Both plugins still work, and are still released, without foreman.
- Any other terminal program can be opened from foreman by a few lines of settings.

## Non-goals

- Taking anything out that foreman shows of the two today: the ledger's box, questions and approvals, a
  piece's reviews and findings all stay as they are.
- Moving what the two do inside Claude Code (tools, commands, panes, recording) into foreman.
- Showing specifications of wovenspec with foreman's pieces. That needs a form agreed on with wovenspec, and is
  designed when it can supply one.
- Keeping the state of a program that foreman only opens by settings.
- Running other programs inside foreman's window, as a terminal in a terminal.

## Anti-goals

It has failed, even if all of it works, when:

- something typed is lost by going to another tab;
- foreman changes the form of a record that is not its own, so that an installed plugin cannot read it;
- turning one tool off, or a fault in one, takes foreman down;
- a cloned project can have foreman run a program;
- the ledger or the review plugin needs foreman to work.

## Approaches

For how far to build in:

1. Installed together, still separate programs. The least work; foreman goes on starting them, and each
   would have to learn to step aside and keep its state.
2. **The screens built in** (chosen, D-6WZA). foreman contains both screens and reads both records. What the
   two do in Claude Code stays in their plugins, which foreman brings along. The price: foreman has to be
   released for a change in either screen to show in it, and two versions of one tool may meet at one record.
3. Everything built in. One plugin, but with the ledger installed as well both would act on the same
   events, and its tools would change their names.

For what off means: **fully off** (chosen, D-K2XW), hidden in foreman only, or a fourth plugin that only
bundles the three.

### What this takes back

The design of December 26 turned down "one app for all three, with a tab for each", as two released programs
would have to be merged before anything new worked, and whoever wanted the ledger alone would get everything. The
first is no longer in the way, as foreman works. The second does not come about: the ledger alone is still to be had.
Its rule that neither plugin has to know of foreman stays.

## What the person sees

One line at the top has a tab for each tool. It is always there.

```
 foreman   Ledger 4   Reviews 1                                    plugins-skills
╭─ Waiting on you ─────────────────────────────────────────────────────────────╮
```

- `]` goes to the next tab and `[` to the one before; a click on a tab goes to it. In a text field both are typed
  like any other character.
- A tab has the number of what is open there for the project. None is shown for nothing.
- All tabs are of the project that foreman shows, and on its list of projects still of the last one. Going to another
  project in foreman takes them along, and back again finds each as it was left. In foreman the Ledger tab goes no
  further up than the project, as foreman has a list of projects itself *(call)*.
- The Reviews tab shows the reviews of all worktrees of the project, as foreman's own page counts them, each with its
  worktree's name. The view alone shows one worktree's, unless it is set otherwise, and goes on so *(call)*.
- Enter on a question or a ticket in foreman goes to the Ledger tab, at that item. Enter on a piece's review goes to
  the Reviews tab with only that piece's reviews, and a key there shows all. A review begun from there is of that
  piece's worktree, and else of the project's own folder *(call)*. Text typed and not sent for another item stays
  with that item.
- Esc goes back a step within a tab, as it does now, and from its start to foreman, where one came from. `q` in the
  Ledger and Reviews tabs goes to foreman; in foreman it quits.
- Quitting foreman with something typed and not sent asks first, and names what it is for. Where answers are held in the
  ledger to be sent together, quitting asks whether to send them, as the ledger's view does now; `q` in the Ledger tab
  does not ask, since nothing is left by it *(call)*.
- With only foreman on, there is no line of tabs, and the view is as it is today.
- Under 24 rows, where space is short, the line of tabs stays and foreman's own content gives up the row.

Each screen keeps its own looks file, and its own keys and help. `ledger-pane view` and `adversarial-review view`
look and work as they do now.

## Parts

### The two screens

Each of the two views now owns the terminal: it starts it, waits for keys, draws over the whole window, and ends the
program. That is parted in two:

- **the screen**: its state; takes one event; looks for news when it is given a turn; draws into a given part of
  the window; and says when it wants to be left, or wants the terminal for another program, as the reviews do to
  start Claude Code;
- **the runner**, which owns the terminal and gives the screen its turns. Each standalone program keeps its own.
  foreman's runner serves all tabs.

Only a runner arranges for signals, panics, the mouse and the terminal's modes, as a program can do each only once.
The present tests of both views have to pass unchanged for the standalone programs.

The shape of a screen is one small Rust trait in a crate of its own in this repository, without any code for
drawing. The three programs use it, and foreman uses the two others, by their folders in this repository; nothing is
published elsewhere *(call)*. A later Rust tool can be built to the trait and then run both alone and in foreman; how one from
another repository gets at it is settled when there is one.

A tab that is not shown gets a turn only to keep its number current; it draws nothing.

A fault in one tool stays with it, as it does now that each is a program of its own. A panic in a built-in screen, or
in reading its record, is caught: its tab says what happened and offers to open it anew, foreman's page names it as
not read, and foreman and the other tabs go on. What was typed in the tab that failed is lost *(call)*.

### Reading the records

foreman uses both tools as Rust libraries, for its state page as well as for the view. The answer of each `read`
command stays as it is, for others and for the case below.

**The code built into foreman never changes the form of the ledger's file, and never makes one.** Today every program
of the ledger takes an older file to its own form when it opens it. The built-in code does not. It works with a file of a
form it knows. Where the file is older or too new, foreman starts the ledger's own program, for reading and for the
screen, as it does today. That one may take the file to its form: it is the version that the person has installed, and
no plugin of theirs is left behind by it *(call)*. The reviews lie in plain files; where the built-in code cannot read one,
their own program is asked likewise.

The program is looked for where it is today, `~/.claude/<name>/bin`. It is there only once the person has put it there with
`/ledger-terminal` or `/review-terminal`. Where it is not, foreman says in one line which plugin to update or which
command to type, and goes on without that tool *(call)*.

foreman is released only from code in which both tools are as in their own latest release; the release checks that.
`foreman --version` says which they are.

### Installing together

foreman's `plugin.json` names both as `dependencies`, by name, without a version. Tried on 2026-12-28 with Claude Code
2.1.358 and three stand-in plugins from a local folder:

| Done | Came of it |
|---|---|
| Installed the one that needs the others | Both came with it, turned on |
| Updated it from a version that needed none | Both were added |
| Turned off one that it needs | Refused by Claude Code |
| Uninstalled one that it needs | Done with a warning; then the one that needs it did not load |
| Turned off the one that needs them | The others stayed on |

A version is not asked for, because Claude Code turns a plugin off whose dependency is of another version. foreman
deals with older ones itself.

Before release this is tried again with the real packages, which are downloaded archives: a new install, and an
update with an older ledger and older reviews in place.

### Turning one off

As Claude Code refuses to turn off a plugin that foreman needs, each of the two gets a switch of its own. It is kept in the
plugin's own settings in the person's home folder, never in a project, and works without foreman.

- `/ledger off` and `/ledger on`; `/review-pane off` and `/review-pane on`. `/foreman ledger off` and
  `/foreman reviews off`, with `on`, set the same switch.
- **Off**, the ledger has no tools, pane or recording, adds nothing to Claude's instructions, and asks nothing. The
  reviews have no tools or pane, and follow no agents; their two skills stay in Claude Code's list, which a
  plugin cannot change, and answer that the reviews are turned off and how to turn them on.
- The command that turns it on stays, and says so when used while off.
- foreman then has no tab for it and reads nothing of it. No piece is said to lack a review while the reviews
  are off, and the page says that they are.
- It is about Claude Code. Other agents that the person connected to the ledger themselves go on recording in it, and
  `ledger-pane view` and `adversarial-review view`, started by hand, still work *(call)*.
- Nothing recorded is deleted. On again, all is there, without what happened in between.
- It holds from the next session, and in an open one after `/reload-plugins`. The command says so.

`[links]` in foreman's settings keeps its meaning: hidden in foreman only. The README tells the two apart.

### Other programs

```toml
[[screens]]
name = "wovenspec"
command = ["wovenspec", "view"]
```

Each entry is a tab. Going to it gives the program the whole window, in the project's folder, until it ends, and
then foreman is back; it starts anew each time. It counts only in the person's own `~/.claude/foreman.toml`. In both files
of a project it is ignored and named as a mistake: either could come with a clone. The command is run as written,
without a shell.

## Order of work

Each step can be used by itself.

1. The two views are parted into screen and runner. Nothing changes for the person.
2. foreman has the tabs, reads both records itself, and falls back where it must.
3. The switches in both plugins, then foreman's `dependencies`.
4. Other programs by settings.

Releases: the ledger and the reviews first, with 1 and 3, each asked about; then foreman 0.5.0 with all four. The READMEs and
the texts for setting up with an AI agent are part of each release.

## What has to be shown to work

- Typed text, scrolling and the selected item survive going through all tabs and back, and to another project and back.
- Keys, the mouse and pasting reach only the tab that is shown, on macOS, Linux and Windows.
- Starting Claude Code from the Reviews tab, and leaving it, gives back foreman with all its tabs.
- A ledger file of an older and of a newer form is left as it is, byte for byte, where the ledger's own program is not
  installed; and where it is, only that one changes it.
- A panic made on purpose in either tool's screen and reader leaves foreman and the other tabs working.
- The Reviews tab and foreman's page count the same reviews, with worktrees that each keep their own.
- foreman's state page says the same of the two as it does today, on a copy of a real record.
- With each off, with both off, and with neither installed, foreman works.
- The built-in libraries change nothing in how foreman reads and writes its own record.
- Its start and its use of memory are measured before and after; a clear rise is put to the person.

## Left to the builder

The names and signatures of the trait; how the numbers in the tabs are kept current; where in each plugin's settings the
switch lies; whether the libraries leave out parts that foreman does not need, such as the ledger's server.
