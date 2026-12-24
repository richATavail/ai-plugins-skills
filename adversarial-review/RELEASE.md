adversarial-review has an independent agent review a change, or existing code, in Claude Code, and keeps what it finds until each finding is dealt with.

**New in 0.8.0**

- It works on Windows, and needs nothing installed beside Claude Code. Python is no longer needed on any system.
- Reviewers record findings with a tool of the plugin's, and a mistake in one is caught at once. Before, it stopped the report at the end.
- An agent that acts on the findings records and closes them with the same tools, with no command to copy.
- **Changed:** a project's own settings can only choose an editor the plugin knows, by name: Zed, a JetBrains IDE, VS Code, Cursor, VSCodium or Windsurf. Name any other in your own `~/.claude/adversarial-review.toml`.

Reviews you made with 0.7.1 are read as before.

## Install or update

You need nothing from this page. With Claude Code @NEEDS@ or later, run this in a terminal, and then `/reload-plugins` in Claude Code:

```
claude plugin install adversarial-review --marketplace richATavail/ai-plugins-skills
```

If you have it already:

```
claude plugin marketplace update plugins-skills
claude plugin update adversarial-review@plugins-skills
```

Then run `/reload-plugins` in each chat that is open.

`/adversarial-review` starts a review, and `/review-pane` opens the pane. [More about the plugin](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/adversarial-review/README.md)

## Which file is which

`adversarial-review.zip` is the plugin, with its program for macOS, Linux and Windows, each for ARM and for Intel or AMD. Claude Code downloads it by itself. `SHA256SUMS.txt` has its checksum.
