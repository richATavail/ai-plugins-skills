ledger-pane keeps the decisions and tickets waiting on you when you work with AI agents: in a pane inside Claude Code, or in any terminal.

**New in 3.1.0**

- `/ledger-terminal` in Claude Code gives you the terminal view, at a path that stays, and keeps it up to date.
- The terminal view moves decisions and tickets: `m` takes one up, `m` puts it down where it belongs, `x` lets it go.
- The program has the plugin's version now. It called itself 0.1.0 before.
- Fixed on Windows: two sessions that start at the same moment no longer get in each other's way while an old ledger is upgraded.

## Use it in Claude Code

You need nothing from this page. With Claude Code @NEEDS@ or later, run this in a terminal, and then `/reload-plugins` in Claude Code:

```
claude plugin install ledger-pane --marketplace richATavail/ai-plugins-skills
```

If you have it already:

```
claude plugin marketplace update plugins-skills
claude plugin update ledger-pane@plugins-skills
```

Then run `/reload-plugins` in each chat that is open.

`/ledger` opens the pane, and `/ledger-terminal` shows how to open the ledger in any terminal. [More about the plugin](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/ledger-pane/README.md)

## Use it without Claude Code

Download the one for your computer. It is a single program, with nothing else to install. It shows an empty ledger until [an agent is connected to it](https://github.com/richATavail/ai-plugins-skills/blob/main/ledger-pane/README.md#give-it-to-an-agent) and records something.

| Computer | Download |
|---|---|
| Mac with Apple silicon (M1 or later) | `ledger-pane-@VERSION@-macos-arm64.tar.gz` |
| Mac with an Intel processor | `ledger-pane-@VERSION@-macos-x86_64.tar.gz` |
| Windows, Intel or AMD | `ledger-pane-@VERSION@-windows-x86_64.zip` |
| Windows, ARM | `ledger-pane-@VERSION@-windows-arm64.zip` |
| Linux, Intel or AMD | `ledger-pane-@VERSION@-linux-x86_64.tar.gz` |
| Linux, ARM | `ledger-pane-@VERSION@-linux-arm64.tar.gz` |

**Mac or Linux.** Change the name in the first line to the one for your computer:

```sh
NAME=ledger-pane-@VERSION@-macos-arm64
curl -LO https://github.com/richATavail/ai-plugins-skills/releases/download/ledger-pane-@VERSION@/$NAME.tar.gz
tar -xzf $NAME.tar.gz
./$NAME/ledger-pane view
```

**Windows**, in PowerShell:

```powershell
$name = "ledger-pane-@VERSION@-windows-x86_64"
Invoke-WebRequest "https://github.com/richATavail/ai-plugins-skills/releases/download/ledger-pane-@VERSION@/$name.zip" -OutFile "$name.zip"
Expand-Archive "$name.zip" .
& ".\$name\ledger-pane.exe" view
```

Move the program to a folder on your `PATH` to run it as `ledger-pane view`. `?` in the view lists its keys. [More about the program, and how to give it to an agent such as Zed's](https://github.com/richATavail/ai-plugins-skills/blob/main/ledger-pane/README.md)

The programs are not signed. Downloaded with a browser instead, macOS or Windows may refuse to start one, or ask first. `SHA256SUMS.txt` has the checksum of each download.

## Which file is which

`ledger-pane.zip` is the Claude Code plugin with the program for all six kinds of computer. Claude Code downloads it by itself; you don't need it.

It works on macOS and Windows 11. On Linux its tests pass, but it has not been tried by hand.
