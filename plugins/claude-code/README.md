# Claude Code plugins

| Plugin | What it does |
|---|---|
| [`adversarial-review`](adversarial-review/README.md) | An independent reviewer for a change or for existing code, a skill to work through its findings, and a pane and a terminal view that show them live |
| [`email-guard`](email-guard/README.md) | Refuses agent requests that would send your email address to an unauthenticated URL |
| [`foreman`](foreman/README.md) | **In development.** Shows where the work of a session that coordinates agents stands, in a terminal view, keeps its plan up to date as work lands, and has builds and tests take turns within your computer's memory |
| [`ledger-pane`](ledger-pane/README.md) | A pane of outstanding decisions and tickets from any tracker, kept across sessions and organized by project, topic and session |

## Systems

All are made on macOS.

| Plugin | macOS | Linux | Windows |
|---|---|---|---|
| `adversarial-review` | Works | Its tests pass; not tried by hand | Works: see [its README](adversarial-review/README.md#systems) |
| `email-guard` | Works | Its tests pass; not tried by hand | Works: see [its README](email-guard/README.md#systems) |
| `foreman` | Works; in development | Its tests pass; not tried by hand | Its tests pass; not tried by hand |
| `ledger-pane` | Works | Its tests pass; not tried by hand | Works: see [its README](ledger-pane/README.md#systems) |

WSL counts as Linux: untested.

## Installing

The plugins are published from the GitHub repository
`richATavail/ai-plugins-skills`, whose root is a marketplace named
`plugins-skills`. No clone is needed. Install a plugin with one command,
which adds the marketplace the first time:

```bash
claude plugin install ledger-pane --marketplace richATavail/ai-plugins-skills
claude plugin install email-guard --marketplace richATavail/ai-plugins-skills
claude plugin install adversarial-review --marketplace richATavail/ai-plugins-skills
claude plugin install foreman --marketplace richATavail/ai-plugins-skills
```

Inside a Claude Code session the same command is
`/plugin install ledger-pane --marketplace richATavail/ai-plugins-skills`.
The one-command form needs Claude Code 2.1.292 or later; on an older one,
add the marketplace first and install by name:

```bash
claude plugin marketplace add richATavail/ai-plugins-skills
claude plugin install ledger-pane@plugins-skills
```

A plugin is installed for your user (every project) unless `-s project` or
`-s local` says otherwise. It loads in the next session, or in the current
one after `/reload-plugins`; `claude plugin list` shows whether it is
enabled and its version. Each plugin's README names anything it needs
beyond Claude Code.

### The marketplace's name

A plugin's install name is `<plugin>@plugins-skills`. `plugins-skills` is
the `name` in `.claude-plugin/marketplace.json`, not the repository's name
(`ai-plugins-skills`), and it is plural: `plugin-skills` names no
marketplace.

`No marketplace by that name has been added` means the name after the `@`
is not a marketplace this machine knows. Check its spelling; if it is
right, the marketplace has not been added here yet: install with
`--marketplace richATavail/ai-plugins-skills`, or run
`claude plugin marketplace add richATavail/ai-plugins-skills` first.

### Updating

Claude Code does not update this marketplace's plugins on its own unless
you turn that on: in `/plugin`, open the Marketplaces tab, select
`plugins-skills`, and turn on auto-update. Otherwise update a plugin when
you choose, then run `/reload-plugins` in each chat that is open:

```bash
claude plugin marketplace update plugins-skills
claude plugin update ledger-pane@plugins-skills
```

A plugin changes only when its `version` in `plugin.json` does, so an
update brings nothing until a new version is pushed.

## Developing from a checkout

To change a plugin, add the marketplace from a checkout of this repository
instead of from GitHub:

```bash
claude plugin marketplace add "$(pwd)"
claude plugin install email-guard@plugins-skills
```

That is for `email-guard`. The other two are delivered as zips with a program
inside, which a checkout does not have: the `DEVELOPMENT.md` of
[`ledger-pane`](ledger-pane/DEVELOPMENT.md) and of
[`adversarial-review`](adversarial-review/DEVELOPMENT.md) say how to run them from one.

Because that marketplace is a local folder and the source of `email-guard` is a
path relative to it, Claude Code reads the plugin from the checkout
itself, not from a cached copy: an edit takes effect at the next session
start or after `/reload-plugins`, with no `claude plugin update`. Each
plugin's `DEVELOPMENT.md` gives its checks.

A machine knows one marketplace named `plugins-skills`, from GitHub or
from a checkout. To switch, remove it first with
`claude plugin marketplace remove plugins-skills`, then add the other and
install again.

## Changing a plugin

Bump the plugin's `version` in its `.claude-plugin/plugin.json` with every
change pushed: installs from GitHub see a new version only when that
string changes. A new plugin is added by listing it in
`.claude-plugin/marketplace.json`.

For `adversarial-review` and `ledger-pane` that is not enough: a version reaches people
when it is released and the marketplace names its zip, as each `DEVELOPMENT.md` tells.

The `.claude-plugin/types/` folder is written by Claude Code when it loads the
plugin; git ignores it.
