foreman is for a Claude Code session that coordinates agents, and for you: it shows where each piece of work stands, and has builds and tests take turns within your computer's memory.

**In development.** This is the first version, and is marked as such: expect changes, and please [report](https://github.com/richATavail/ai-plugins-skills/issues) what goes wrong.

**New in 0.1.1**

- How full each agent's context is, against its own model's window, and how often it was compacted: in the view, and on the session's page. The session gets one message when an agent passes 70% (`full_percent` under `[agents]`), and what each had at its end is kept.
- What is open in the ledger is a box on the board now, with a tab each for all, decisions, beads and tickets, and how many there are. `l` goes to the next tab, and Enter opens the item in the ledger. It takes ledger-pane 3.4.0 or later.
- Once you have it, run `/reload-plugins` in each open chat, and close and reopen each open view: the record gets new columns, and 0.1.0 can't read it after that. Nothing in it is lost.

**New in 0.1.0**

- A terminal view of all work: in development, committed and landed, what waits on you, and the jobs that run. Colors by tag, and a background of any color.
- A page that tells the coordinating session the same, worked out from git, your reviews and your ledger. It gets it again after every compaction, and can compact itself at a moment of its choice.
- `foreman run`: one line for the builds and tests of all projects, with limits. A job that grows without end is stopped with all it started.
- Results that belong to exact code, and show as older once files change.
- You acknowledge finished work, bring it back, or flag it with a line to the session. Nothing is deleted.
- Work goes from a lost session to a new one with `/foreman take`.

## Use it in Claude Code

You need nothing from this page. With Claude Code @NEEDS@ or later, run this in a terminal, and then `/reload-plugins` in Claude Code:

```
claude plugin install foreman --marketplace richATavail/ai-plugins-skills
```

If you have it already:

```
claude plugin marketplace update plugins-skills
claude plugin update foreman@plugins-skills
```

Then run `/reload-plugins` in each chat that is open.

`/foreman-terminal` puts the program in place and shows how to open the view in any terminal. [More about the plugin](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/foreman/README.md)

## The program by itself

The plugin has it for every system already. These are for a computer where you only want to look at a record, or run its command line.

| Computer | Download |
|---|---|
| Mac with Apple silicon (M1 or later) | `foreman-@VERSION@-macos-arm64.tar.gz` |
| Mac with an Intel processor | `foreman-@VERSION@-macos-x86_64.tar.gz` |
| Windows, Intel or AMD | `foreman-@VERSION@-windows-x86_64.zip` |
| Windows, ARM | `foreman-@VERSION@-windows-arm64.zip` |
| Linux, Intel or AMD | `foreman-@VERSION@-linux-x86_64.tar.gz` |
| Linux, ARM | `foreman-@VERSION@-linux-arm64.tar.gz` |

**Mac or Linux.** Change the name in the first line to the one for your computer:

```sh
NAME=foreman-@VERSION@-macos-arm64
curl -LO https://github.com/richATavail/ai-plugins-skills/releases/download/foreman-@VERSION@/$NAME.tar.gz
tar -xzf $NAME.tar.gz
./$NAME/foreman view
```

**Windows**, in PowerShell:

```powershell
$name = "foreman-@VERSION@-windows-x86_64"
Invoke-WebRequest "https://github.com/richATavail/ai-plugins-skills/releases/download/foreman-@VERSION@/$name.zip" -OutFile "$name.zip"
Expand-Archive "$name.zip" .
& ".\$name\foreman.exe" view
```

Move the program to a folder on your `PATH` to run it as `foreman view`. `?` in the view lists its keys.

The programs are not signed. Downloaded with a browser instead, macOS or Windows may refuse to start one, or ask first. `SHA256SUMS.txt` has the checksum of each download.

## Which file is which

`foreman.zip` is the Claude Code plugin with the program for all six kinds of computer. Claude Code downloads it by itself; you don't need it.

It works on macOS. On Linux and Windows its tests pass, but it has not been tried by hand.
