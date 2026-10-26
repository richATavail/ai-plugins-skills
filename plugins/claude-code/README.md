# Claude Code plugins

| Plugin | What it does |
|---|---|
| [`adversarial-review-pane`](adversarial-review-pane/README.md) | A terminal pane that shows an `/adversarial-review` run's findings live |
| [`email-guard`](email-guard/README.md) | Refuses agent requests that would send your email address to an unauthenticated URL |
| [`ledger-pane`](ledger-pane/README.md) | A pane of outstanding decisions and beads, kept across sessions and organized by project, topic and session |

## Installing

The repository root is one local marketplace, `plugins-skills`, declared in
`.claude-plugin/marketplace.json`; each plugin is listed there by its path
relative to the root. From a checkout of this repository, register the
marketplace once, then install each plugin you want:

```bash
claude plugin marketplace add "$(pwd)"
claude plugin install adversarial-review-pane@plugins-skills -s user
```

Restart Claude Code afterwards; `claude plugin list` shows whether it is
enabled and the folder it is read from.

## Changing a plugin

Because the marketplace is a local folder and each plugin's source is a
relative path, Claude Code reads a plugin from this checkout itself, not from
a cached copy. An edit takes effect at the next session start or after
`/reload-plugins`, with no version bump and no `claude plugin update`. Each
plugin's `DEVELOPMENT.md` gives its checks.

A new plugin is added by listing it in `.claude-plugin/marketplace.json` and
installing it as above.

The `.claude-plugin/types/` folder is written by Claude Code when it loads the
plugin; git ignores it.
