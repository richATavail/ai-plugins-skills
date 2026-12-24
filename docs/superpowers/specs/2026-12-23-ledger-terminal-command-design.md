# The terminal view from the plugin, and clear downloads

Status: approved by the person, 2026-12-23 (D-8NT1, D-HRRP, D-6Y6Q).

## Goal

The plugin already brings the whole `ledger-pane` program to the computer, with the
terminal view in it. But it lies deep in Claude Code's cache, at a path that changes with
each version, and nothing says it is there. A person with the plugin should be able to
start the view with one short line that keeps working.

And a release should say by itself how to install from it, with one download for each
system. For 3.0.0 this was done by hand.

## Non-goals

- Homebrew, Scoop, `winget`, crates.io: to be discussed after some use (D-8NT1).
- Changing a person's `PATH` or shell profile. The plugin shows what they could add.
- Signing the programs.
- New features in the view, or a change to the ledger's schema.

## Approaches

1. **A copy at a fixed place, made when asked for and kept up to date** (chosen).
2. Only show the path in the cache. Nothing to copy, but an alias or an editor's setting
   breaks with each update, which is the very trouble.
3. Copy it at every start without being asked. One step less for those who want it, but
   it puts a program in the home folder of people who never will.

## `/ledger-terminal`

It puts the program at `~/.claude/ledger-pane/bin/ledger-pane` (`ledger-pane.exe` on
Windows), beside the ledger, and answers, on a Mac or Linux:

```
The ledger's terminal view is ready (3.1.0). In any terminal:

    ~/.claude/ledger-pane/bin/ledger-pane view

For a short name, run this too, or add it to your shell's profile, such as
~/.zshrc, to have it in every new terminal:

    alias ledger='~/.claude/ledger-pane/bin/ledger-pane'

Then "ledger view" starts it. The plugin keeps this copy up to date.
```

On Windows the two lines are PowerShell's:

```
    & "$env:USERPROFILE\.claude\ledger-pane\bin\ledger-pane.exe" view
    Set-Alias ledger "$env:USERPROFILE\.claude\ledger-pane\bin\ledger-pane.exe"
```

and it names the PowerShell profile. The lines are set in by four spaces: Claude Code draws
the answer as markdown, which would take the backslash out of `\.claude`. The name is not `lp`, which PowerShell keeps for printing.

If the copy cannot be made, the answer says why, and nothing else changes.

## Keeping the copy up to date

- At the start of a session the plugin replaces a copy that is **older** than its own
  program. Where there is no copy it makes none: only the command does.
- **Never with an older one.** Two sessions may run two versions of the plugin, and the
  older must not undo the newer's work. The copy is asked for its version by running it.
  One that does not start, or tells no version, is replaced. One that says nothing within 5
  seconds is left by an update, since Windows may be looking a newer one over before it first
  starts, and replaced when the person asks with the command. (The review found that the
  first rule, to replace that one too, could undo a newer copy.)
- This happens beside the start and does not hold it up. What goes wrong is logged, and
  tried again by the next session.
- The new file is written whole under another name in the same folder and then takes the
  old one's place, so nobody ever starts half a program.
- **Windows does not let a running program be replaced, but lets it be renamed.** The old
  one is moved aside, to `ledger-pane.<token>.old.exe`, and deleted by a later session,
  once nothing runs it. A view or an agent's server that is open goes on with the old one
  until it is started again, on every system.

The program does this itself, as a job `install` for the plugin, since it knows its own
file and version.

After the plugin is uninstalled the copy stays, as the ledger does. The README says which
folder to delete.

## One version

The program takes the plugin's version, `3.1.0`, in place of `0.1.0`. A test fails when
the two differ. This also changes the version an agent sees from the MCP server.

## Releases

GitHub makes, for each tag, what was made by hand for 3.0.0:

- `ledger-pane-<version>-<system>-<processor>`, as `.tar.gz` for macOS and Linux and
  `.zip` for Windows, each a folder of that name with the program, our two licenses and
  `licenses/`.
- `SHA256SUMS.txt`, which now also has the plugin's zip, for the marketplace entry.
- The release's text, from a template in the repository with the version filled in. It is
  a draft, so a person adds what is new before publishing.

`ledger-pane.zip` keeps all six builds: Claude Code downloads the same file everywhere
and cannot choose.

## Checking it

- Tests of the job on all six systems: a first copy, an older one, the same, a newer one,
  a broken one, and none when only updating; on Windows also one that is running.
- Tests of the command's words for each system.
- By hand on a Mac and on Windows: the command, the lines it shows, the view, and an
  update from an older copy while a view is open.
