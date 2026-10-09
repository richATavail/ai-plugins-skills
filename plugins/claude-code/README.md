# Claude Code plugins

| Plugin | What it does |
|---|---|
| [`adversarial-review-pane`](adversarial-review-pane/README.md) | A terminal pane that shows an `/adversarial-review` run's findings live |

## Installing

Each plugin folder is its own local marketplace. From a checkout of this
repository, register the plugin's folder and install it:

```bash
claude plugin marketplace add "$(pwd)/plugins/claude-code/adversarial-review-pane"
claude plugin install adversarial-review-pane@adversarial-review-mods -s user
```

Restart Claude Code afterwards; `claude plugin list` shows whether it is
enabled.

## Changing a plugin

Claude Code runs a cached copy of an installed plugin, keyed by the version in
its `.claude-plugin/plugin.json`, so an edit shows up only after the version is
bumped and the plugin updated. Each plugin's `DEVELOPMENT.md` gives the steps.
The `.claude-plugin/types/` folder is written by Claude Code when it loads the
plugin; git ignores it.
