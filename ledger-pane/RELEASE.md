ledger-pane keeps the decisions and tickets waiting on you when you work with AI agents: in a pane inside Claude Code, or in any terminal.

**New in 3.1.4**

- Fixed: an answer given in the terminal view did not reach a waiting Claude Code chat once a subagent had started to work in the background, until the chat's next turn had ended.

**New in 3.1.3**

- Fixed: the plugin recorded nothing, and said that its program was not there, once the folder a chat was in had been deleted, such as a removed worktree.

**New in 3.1.2**

- Fixed: the line at the top of the terminal view counted the whole project inside a topic or a session. It now counts what is open where you are, and says it in words, as the pane does: `12 open decisions · 90 tickets`.

**New in 3.1.1**

- Fixed in the terminal view, on a Mac and Linux: a key pressed just as the window changed its size did nothing until you pressed another.
- Fixed on Windows: the terminal view takes a `view.toml` that PowerShell wrote, as with `ledger-pane view --looks > view.toml`.
- An [example of the view's looks](https://github.com/richATavail/ai-plugins-skills/blob/main/ledger-pane/view.example.toml), with every setting explained.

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
