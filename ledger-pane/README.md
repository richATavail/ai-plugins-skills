# ledger-pane

A ledger of what is waiting on you when you work with AI agents: the decisions
they ask you to make, and the tickets you track. This program gives the ledger
to any agent that speaks MCP (the Model Context Protocol), such as Zed's own.

It is the same ledger the [Claude Code plugin](../plugins/claude-code/ledger-pane)
of this name keeps. What an agent records here is shown in the plugin's pane,
and an answer you give there reaches the agent.

**Claude Code needs only the plugin**, not this program.

**It works on macOS. Linux is untested, and Windows is not supported yet**: it
does not understand Windows paths, and the plugin that shows the ledger does not
run there.

## Build it

It takes [Rust](https://rustup.rs) 1.90 or later and a C compiler, which SQLite
needs.

```sh
cargo build --release
```

The program is then `target/release/ledger-pane`.

## Give it to an agent

Add it to your agent's MCP servers with this command:

```sh
/path/to/ledger-pane mcp
```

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

To see what agents record, and to answer it, you need the plugin, version 2.4.0
or later. An older one sends your answer to Claude instead of the agent that
asked.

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
- **When you answer in the pane, the agent sees it the next time it uses the
  ledger.** MCP gives a server no way to start a turn, so if the agent is
  waiting for you, send it a message.
- An agent cannot move or clear anything, or reopen a decision. Only you can, in
  the pane.
- Whether an agent uses the ledger without being asked is up to its model.

## What it leaves alone

- **Your trackers.** It never asks or changes them. A ticket shows the status it
  was last reported with, and the day.
- **An older ledger.** It asks you to open Claude Code with the plugin, which
  makes a copy and upgrades it.

## Working on it

```sh
cargo fmt -- --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo doc --no-deps
```

The rules for what is written, and for what a tool takes, are shared with the
plugin as [cases](../contract/ledger-pane) that both programs' tests run: change
the case first. Some tests run the plugin's own code beside this program, and
need `node` and `sqlite3`; without them they say so and are skipped.
