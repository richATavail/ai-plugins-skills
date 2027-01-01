# ledger-pane

A ledger of what is waiting on you when you work with AI agents: the decisions
they ask you to make, and the tickets you track. This program gives the ledger
to any agent that speaks MCP (the Model Context Protocol), such as Zed's own.

It is the same ledger the [Claude Code plugin](../plugins/claude-code/ledger-pane)
of this name keeps. What an agent records here is shown in the plugin's pane,
and an answer you give there reaches the agent.

![Zed View](./readme-assets/zed.jpg)

**Claude Code needs only the plugin**, which carries a build of this program for itself.

**It works on macOS and Windows 11.** Its tests pass on Linux, where it has not been
tried by hand.

It does three things:

- [`ledger-pane view`](#see-it-in-a-terminal) shows the ledger in any terminal, to
  browse and answer.
- [`ledger-pane mcp`](#give-it-to-an-agent) serves it to an agent.
- `ledger-pane read --project <folder>` prints a project's decisions as JSON, for other
  programs: those that are open, with `--since <time>` those settled since, and with
  `--id <id>` any that you name, the open tickets, and how many decisions, beads and tickets are open. It changes nothing.

## Get it

- **With the Claude Code plugin** you have it already: run `/ledger-terminal` in Claude
  Code. It puts the program at `~/.claude/ledger-pane/bin/`, keeps it up to date, and says
  how to start it.
- **Without it**, download the one for your computer from the
  [newest of its releases](https://github.com/richATavail/ai-plugins-skills/releases?q=ledger-pane), which
  says how, for each system. It is a single program, with nothing else to install.
- **Or build it** from this folder. It takes [Rust](https://rustup.rs) 1.90 or later and a C
  compiler, which SQLite needs. `cargo build --release` makes `target/release/ledger-pane`.

Below, `ledger-pane` stands for wherever you have it.

## See it in a terminal

```sh
ledger-pane view
```

It opens at the project of the folder you are in, with its topics and how much waits
in each. Enter opens one, and `i` shows what is in them all. In a wide terminal the details are beside the list; in a narrow one, as in an
editor's side panel, they open beneath the row. To have it beside your work, run it in
your editor's own terminal: Zed, VS Code and the JetBrains IDEs each have one.

| Key | Does |
|---|---|
| Arrows, `j` `k`, Page Up and Down, Home, End | Move |
| Enter | Opens a project, topic or session, or goes into an item's details |
| `1` to `9` | Answers the decision with that option. The last number, `Something else…`, opens a field for a reply |
| Click | Selects a row, and opens it when it is selected already. On one of a decision's options, answers with that option, once the options have been still for a moment. On a name in the line at the top, goes up to it. On a key in the line at the bottom, does what the key does; `1-9 answer` shows the options where they are not on the screen, and they are clicked themselves |
| `r` | Resolves the decision, or marks the ticket done |
| `d` | Drops the decision, or stops tracking the ticket after a `y` |
| `o` | Opens [a link](#links-to-files-and-web-pages) of the decision or ticket, or a file that it names. Of what is done, opens the item itself again |
| `m` | Takes up the selected decision or ticket, to be moved. Go to where it belongs, and `m` puts it there: into the session you are on, or the session of the item you are on; on a topic or Unsorted, into a new session made for it. It stays in its project |
| `x` | Lets go of what `m` took up, which then stays where it was |
| `b` | Begins a batch: what you answer is held, and no agent sees it. Pressed again, it sends all of it, in every project |
| `w` | Takes back the answer held to the selected decision, or, on a project, topic or session, all those in it, after a `y` |
| `g` | Gives the selected decision, or all of its chat's, to an open chat of the project that you use, with the answers that wait. It is there when the Claude chat that asked is closed |
| Esc | Goes back a step: out of the details, then up; back to foreman where that opened the view |
| `u`, Backspace | Goes up at once |
| `>`, `<` | Goes to the next tab, or the one before: all, decisions, beads, or other tickets |
| `s` | Shows or hides what is done |
| `i` | Shows a project's topics only, or what is in them too |
| `v` | Puts the details beside the list, or beneath the row, until you quit or change `layout` in `view.toml` |
| Dragging, `y` | Copies [what you mark](#copy-text), or the whole message |
| `Y` | Copies a whole thread |
| `?` | Lists the keys |
| `q`, Ctrl-C | Quits. With text marked, Ctrl-C copies that and does not quit |

**Some things are done only in the Claude Code plugin's pane:** moving a whole session to
another topic, making, renaming, merging, archiving and clearing topics, and promoting a decision to a
bead.

In a field, Enter sends, and Alt-Enter or Ctrl-J begins a new line. Esc puts what you
typed aside, and it is there again when you come back to that field. While a field
is open, only it and the keys in the line at the bottom take clicks.

| Key in a field | What it does |
|---|---|
| A click | Puts the cursor there |
| Option, Alt or Ctrl with ← → | Goes a word back or on |
| The same with Backspace, or Ctrl-W | Deletes the word before the cursor; with Delete, the one after it |
| ↑ ↓ | Goes a line up or down, as the lines are shown |
| Ctrl-A, Ctrl-E, Home, End | Goes to the start or the end of the line |
| Ctrl-U, Ctrl-K | Deletes to the start or the end of the line |
| Shift with any of the arrow keys, Home or End; dragging | Marks text. What you type or paste next replaces it |
| Ctrl-C, Ctrl-X | Copies what is marked, or cuts it out. With nothing marked, Ctrl-C quits |
| Ctrl-Z | Takes back the last change, and then the one before it |

Pasting is your terminal's own: Cmd-V on a Mac, mostly Ctrl-Shift-V or Ctrl-V elsewhere.

Your terminal may keep some of these for itself: macOS, for one, uses Ctrl with an arrow to change spaces, so use Option there.

**Answer several questions in a batch.** An agent acts on your first answer while you are
still at the third. Press `b`, and answer as usual: the line at the top counts what is
held, `✎` marks each such decision, and answering one again replaces what you said. Each agent
gets its answers together: when you press `b` again, or by itself once none of its
own questions is left. The batch stays on until you turn it off. It is the same one in Claude Code's pane, and is kept
when you quit, which asks what to do with answers still held.

**An answer goes to the agent that asked.** Claude Code needs the plugin, version 2.5.0
or later: the chat that asked gets the answer at once if it is running, and otherwise
when you next open it. Any other agent gets it the next time it uses the ledger.

A chat keeps the plugin it began with. After you update it, run `/reload-plugins` in a
chat that is open, or close it and open it again; until then it does not see answers
given here.

### Copy text

Drag over text to mark it: it is copied when you let go. Only what is in that part of the window is marked, not the list
beside it, nor the line drawn at the left of the details beneath a row. In the details a double click copies a word, and a third click the line. `y` copies the newest message of a
thread, or all of a decision or ticket, also what has no room in the window. `Y` copies the whole thread, each message
under who wrote it and when, and a click on `copy` beside a message copies that one. A line that was only broken to fit is one line
again when you paste it.

It works over SSH as well: there the view asks your terminal to copy. Not every terminal does, and none says whether it
did, so the view does not claim it. In iTerm2, for one, allow it in the settings under General, Selection.

foreman's view and the one of the reviews do all of this the same way.

### Ask the agent something for later

A question that is not urgent need not break into what the agent is doing. On the tab **Threads**, `n` puts one
down, from any other tab of a project too. It goes to the agent with the next message its chat gets, and stays here with the answer
until you close it.

```
 ? Q-4KD2  Why do we keep two copies of the settings reader?   waits · 2 h
 ! Q-8MW1  Is the Windows build signed?                        urgent · now
 ✓ Q-1TR7  Could the export take a date?                       answered · ps-c1x, open
```

- **When Claude gets it:** along with the next message its chat gets, or once that has been idle for two minutes,
  whether or not its agents work. An urgent one goes to it within seconds, also while it works: begin the question with `!`, or press `!` on it.
- **Which chat:** one that is open in the question's topic. Of several, the one whose agents work for it, else the one you
  used last. With none open, the next one there. The field and each question say who gets it, and
  whether that chat works now; Tab in the field changes the topic.
- **Not a session in the background** (`claude --bg`) that you have not come to, such as a worker that another chat started:
  it gets questions only once you have typed something in it or recalled an earlier message there, written to it from your phone or from Slack, opened it in
  an app, or answered a question that Claude put to you there, and cannot answer one before.
  The answer to a decision that such a session asked still goes to it.
- **To write to one chat,** pick that chat in [foreman's view](../plugins/claude-code/foreman/README.md#several-chats-in-one-project)
  (`T`) and press `n`: it goes to that one, whatever topic it is in. If that chat is closed, the thread waits until it is open again,
  or `g` on the thread has it go by its topic. When the chat's work goes to another in foreman, so do its threads, but one that it
  was given already it still answers while it is open. A chat with a ledger-pane before 3.11 does not know of this, and may take a
  thread that is for another: type `/reload-plugins` in it first.
- **Enter** shows all that was said. `r` replies, and so does a click on
  `r reply` beneath the answer: the question waits again, and all that is said stays together as one thread. A long one
  opens at its newest message. `c` closes it, which only you can do.
- **`e`** edits your last message, as long as no agent has it. It is held back from the moment you press `e`; Enter sends
  the new text, and Esc leaves it as it was. If an agent got it just before, it stays as it is, and what you typed becomes
  a reply. If the window closes meanwhile, the message goes out as it was after two minutes at most.
- **`!`** makes it urgent, or stops that. The line of keys says which of the two it does.
- **`p`** makes a bead of it with `bd`, after a `y`. The question then shows the bead and how it stands, and with
  foreman the row of the plan that has it.
- An answer is no approval of anything, and says `new` until you have opened it.
- **What Claude gets when you reply:** the new messages only, as long as its chat still has the rest. After a compaction,
  or in another chat, it gets the whole thread.

This takes the Claude Code plugin. Other agents do not get these questions.

**A ticket shows its full text** when you open it, or stay on it with the details beside
the list. For a bead that is what `bd show` prints. For any other tracker, name the
command that prints a ticket in `~/.claude/ledger-pane/trackers.json`, the file the
Claude Code plugin uses too:

```json
{
  "github": {
    "links": ["https://github.com/"],
    "content": ["gh", "issue", "view", "{url}"]
  }
}
```

`{url}` is the ticket's link, used only when it is under one of `links`, and `{id}` its
ID. The command runs in your home folder, without a shell. Without one, a ticket shows
what the ledger holds. The view only reads: `Last heard` is what the plugin or an agent
last recorded, and beads are closed and reopened with `bd`. It never makes a ledger.

### Links to files and web pages

Write `[the design](docs/links.md:40)` or `[the issue](https://example.com/7)`, and only the words show, as a link in
their sentence. Claude writes them this way too. Web addresses, and names of files that are there, are links by themselves.

```
 The new page follows the design⧉ and settles what
                      ┌────────────────────────────────┐
                      │ docs/links.md:40               │
                      │ opens in zed · ⧉ copies it     │
                      └────────────────────────────────┘
```

- **A click** opens a file in your editor, at its line, and a web page in your browser. Over SSH, away from your browser,
  the address is copied instead.
- **A click on `⧉`** copies the address, or the file's whole path.
- **The mouse on a link** shows where it leads, in a box beneath it. Your terminal has to report the mouse's movements.
- **`o`** opens a link of what is selected, and asks which if there are several.
- **In an option** a click on a link opens it; one beside it answers. In the list, where a click selects, a link is only its words.

What `y` copies and what an agent reads is the text as it was written.

**Where a link leads is not hidden.** Only `http` and `https` addresses and files of the project or a worktree of it are
links; anything else stays as it was written. If the words read like an address of another site, the true one is shown
behind them.

A word is a file only if it is there; if a short name fits several, you are asked which.

Without a setting it opens in Zed, IntelliJ IDEA or VS Code, whichever is there. To choose, also by kind of file, write
into `~/.claude/ledger-pane/view.toml`:

```toml
[open]
editor = "zed"            # a name on your PATH, or a whole path

[open.with]               # the first pattern that fits counts
"*.md" = "~/bin/my-markdown"
"*.rs" = "zed"
"*.kt" = "studio"         # Android Studio; "idea" is IntelliJ IDEA
```

Zed, VS Code and its like, the JetBrains IDEs and Android Studio open the file within its project, which opens first if
it is not open yet: the checkout or worktree that the file lies in, or for a JetBrains IDE and Android Studio the folder
in it whose build the file belongs to. Those two ask once per folder whether you trust it. An editor that only the
project's own settings chose gets the file alone.

If you use the plugin foreman, set it in `~/.claude/foreman.toml` instead, where it is for both.

### Make it look as you like

Every part has a tag, and you give tags their colors in
`~/.claude/ledger-pane/view.toml`. A change shows at once in an open view.
With the plugin foreman you [pick them from a list](../plugins/claude-code/foreman/README.md#colors) instead, and see each before
it is written.

```toml
background = "transparent"   # or "opaque", or any color: "blue", "#16181d"
layout = "auto"              # or "side" or "stacked"

[colors]
decision = "bright-yellow"
selected = { text = "black", background = "magenta", bold = true }
detail   = { background = "#1e1e2e" }
muted    = { dim = false, text = "#8f97a5" }
```

[`view.example.toml`](view.example.toml) has every setting, with what each colors: copy it
there to start from. `ledger-pane view --looks` prints the settings in force, complete. `ledger-pane settings` prints
everything that is set for the ledger, and by which file.

| Tag | What it is on |
|---|---|
| `top`, `list`, `detail`, `field`, `keys` | The areas: the line at the top, the list, the details, a field or question, and the line of keys |
| `heading` | Names of projects and topics, and an option's number |
| `border` | The line between the parts |
| `decision`, `ticket` | The mark and ID of one that is open |
| `done` | What is settled |
| `answered` | An answer that waits for its agent |
| `muted` | Days, counts and other small print |
| `error` | What went wrong |
| `link` | A link that a click opens |
| `selected` | The selected row, over all the others |

A color is one of your terminal's sixteen (`black`, `red`, `green`, `yellow`, `blue`,
`magenta`, `cyan`, `white`, and each with `bright-` before it) or `#rrggbb`. A tag takes
`text`, `background`, `bold`, `dim`, `italic`, `underline` and `reverse`; a color alone is
the text's. What you leave out keeps its built-in look, which uses the sixteen only and
so follows your terminal's theme. With `NO_COLOR` set no color is used. The font is your
terminal's.

## Give it to an agent

Add it to your agent's MCP servers with this command:

```sh
/path/to/ledger-pane mcp
```

Give the whole path. With the plugin, that is `.claude/ledger-pane/bin/ledger-pane` in your
home folder once you have run `/ledger-terminal`, and it stays the same when the plugin is
updated.

For Zed, add this to its `settings.json`:

```json
"context_servers": {
  "ledger-pane-server": {
    "command": "/path/to/ledger-pane",
    "args": ["mcp"]
  }
}
```

**It has been tried with Zed's own agent, on a Mac.** OpenCode, JetBrains IDEs
and VS Code are untried.

| Option | Meaning | Default |
|---|---|---|
| `--database <path>` | The ledger's file | `~/.claude/ledger-pane/ledger.db` |

What agents record is shown in the view above and in the plugin's pane. The pane needs
version 2.4.0 or later of the plugin: an older one sends your answer to Claude instead of
the agent that asked.

### Zed gives the server to every agent you run in it

Zed passes its MCP servers on to outside agents, such as Claude or Codex, as
well as to its own. They should then have the ledger with nothing more to set up,
though only Claude has been seen to.

**Claude with the plugin should not use this server.** It would have each ledger
tool twice, the plugin's and this server's. What it records through this server
is taken for another agent's, so your answer is not sent to it at once: it sees
the answer only when it next calls the server.

To hide the server from Claude, add this to `~/.claude/settings.json`:

```json
"permissions": {
  "deny": ["mcp__ledger-pane-server"]
}
```

- The part after `mcp__` is the server's name in Zed's settings. If you give it
  another name there, change it here too.
- The rule holds for every Claude Code session, and hides only a server of that
  name. The plugin's tools, and Zed's own agent, are not affected.
- Claude without the plugin has only this server's tools. Leave the rule out.

## What an agent can do

| Tool | Does |
|---|---|
| `record_decision` | Records a decision it asks you to make, rewords it, and settles it once you answer |
| `record_ticket` | Records a ticket of any tracker, or what became of one |
| `query_ledger` | Lists what the ledger holds for the project, or all it holds of one item |

- Every call names the **folder** the agent works in. The ledger files the item
  under the repository that folder is in.
- An agent's first recording begins a **ledger session** for its chat, whose ID
  it gives in later calls.
- **When you answer, in the view or the pane, the agent sees it the next time it uses the
  ledger.** MCP gives a server no way to start a turn, so if the agent is
  waiting for you, send it a message.
- An agent cannot move or clear anything, or reopen a decision. Only you can: move and
  reopen in the view or the pane, and clear in the pane.
- Whether an agent uses the ledger without being asked is up to its model.

## What it leaves alone

- **Your trackers.** It never asks or changes them. A ticket shows the status it
  was last reported with, and the day.
- **A ledger from before version 2.0 of the plugin.** It asks you to open Claude Code
  with the plugin, which makes a copy and upgrades it. A later one it upgrades itself,
  after a copy beside it, `ledger-v4-<day>.db`. The plugin deletes that copy after a while; without
  the plugin it stays, and you can delete it.

## Working on it

```sh
cargo fmt -- --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo doc --no-deps
```

The rules for what is written, and for what a tool takes, are shared with the
plugin as [cases](../contract/ledger-pane) that both programs' tests run: change
the case first. That the plugin's own code and this program can use one ledger is
tried in [`plugin-tests/`](../plugin-tests/README.md).
