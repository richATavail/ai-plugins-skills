# Claude Code plugins

| Plugin | What it does |
|---|---|
| [`adversarial-review`](adversarial-review/README.md) | An independent reviewer for a change or for existing code, a skill to work through its findings, and a pane and a terminal view that show them live |
| [`email-guard`](email-guard/README.md) | Refuses agent requests that would send your email address to an unauthenticated URL |
| [`foreman`](foreman/README.md) | **In development.** Shows where the work of a session that coordinates agents stands, in a terminal view, keeps its plan up to date as work lands, and has builds and tests take turns within your computer's memory |
| [`ledger-pane`](ledger-pane/README.md) | A pane of outstanding decisions and tickets from any tracker, kept across sessions and organized by project, topic and session |

`foreman` shows the other two in one terminal view with its own: [a tour of the views](../../docs/tour/README.md) has a
picture of each screen.

## Systems

All are made on macOS.

| Plugin | macOS | Linux | Windows |
|---|---|---|---|
| `adversarial-review` | Works | Its tests pass; not tried by hand | Works: see [its README](adversarial-review/README.md#systems) |
| `email-guard` | Works | Its tests pass; not tried by hand | Works: see [its README](email-guard/README.md#systems) |
| `foreman` | Works; in development | Its tests pass; its jobs were tried by hand from another computer, all else not | Its tests pass; its jobs were tried by hand, its view not yet |
| `ledger-pane` | Works | Its tests pass; not tried by hand | Works: see [its README](ledger-pane/README.md#systems) |

WSL counts as Linux: untested.

## Installing

The plugins are published from the GitHub repository
`richATavail/ai-plugins-skills`, whose root is a marketplace named
`richatavail`. No clone is needed. Install a plugin with one command,
which adds the marketplace the first time:

```bash
claude plugin install ledger-pane --marketplace richATavail/ai-plugins-skills
claude plugin install email-guard --marketplace richATavail/ai-plugins-skills
claude plugin install adversarial-review --marketplace richATavail/ai-plugins-skills
claude plugin install foreman --marketplace richATavail/ai-plugins-skills
```

Inside a Claude Code session the same command is
`/plugin install ledger-pane --marketplace richATavail/ai-plugins-skills`.

`foreman` brings `ledger-pane` and `adversarial-review` with it, so it alone is enough for all three.
Each of the two also works without it, and can be [turned off](foreman/README.md#turning-the-ledger-or-the-reviews-off).

The one-command form needs Claude Code 2.1.292 or later; on an older one,
add the marketplace first and install by name:

```bash
claude plugin marketplace add richATavail/ai-plugins-skills
claude plugin install ledger-pane@richatavail
```

A plugin is installed for your user (every project) unless `-s project` or
`-s local` says otherwise. It loads in the next session, or in the current
one after `/reload-plugins`; `claude plugin list` shows whether it is
enabled and its version. Each plugin's README names anything it needs
beyond Claude Code.

### The marketplace's name

A plugin's install name is `<plugin>@richatavail`. `richatavail` is
the `name` in `.claude-plugin/marketplace.json`, not the repository's name
(`ai-plugins-skills`).

`No marketplace by that name has been added` means the name after the `@`
is not a marketplace this machine knows. Check its spelling; if it is
right, the marketplace has not been added here yet: install with
`--marketplace richATavail/ai-plugins-skills`, or run
`claude plugin marketplace add richATavail/ai-plugins-skills` first.

`Cannot add marketplace "richatavail": its source doesn't match its
extraKnownMarketplaces entry` means this machine's settings already have a
marketplace named `richatavail` that comes from somewhere else, such as a
checkout or an older address of this repository. Claude Code does not replace
it. See where it comes from:

```bash
grep -A 8 '"richatavail"' ~/.claude/settings.json
```

Then remove it and install again. Removing it also uninstalls the plugins
that came from it and deletes their saved options and data where it can:

```bash
claude plugin marketplace remove richatavail
```

If that says `Marketplace 'richatavail' not found`, the entry is only in
the settings file: delete the `richatavail` block under
`extraKnownMarketplaces` in `~/.claude/settings.json`, and install again. If
the file has no such block, the entry may be in settings your organization
manages, which only its administrator can change.

### Its former name

Until December 29, 2026 the marketplace was named `plugins-skills`. If you added it before, **your computer keeps that name, and everything
goes on working**, updates too. Only write `plugins-skills` for `richatavail` in the commands here. `claude plugin list` shows which you have.

You need not change it. If you want to, know that removing the marketplace uninstalls its plugins and deletes the options you set
for them. The ledger, the reviews and foreman's record are not touched, but **without your `retention_days` the ledger deletes
items settled more than 30 days ago.** So:

1. Note what stands under `pluginConfigs` in `~/.claude/settings.json` for these plugins, and end all sessions.
2. Remove the marketplace, and install again:

   ```bash
   claude plugin marketplace remove plugins-skills
   claude plugin install foreman --marketplace richATavail/ai-plugins-skills
   ```

3. Before you start a session, put what you noted back under `pluginConfigs`, with the new name: `ledger-pane@richatavail`.

### Updating

Claude Code does not update this marketplace's plugins on its own unless
you turn that on: in `/plugin`, open the Marketplaces tab, select
`richatavail`, and turn on auto-update. Otherwise update a plugin when
you choose, then run `/reload-plugins` in each chat that is open:

```bash
claude plugin marketplace update richatavail
claude plugin update ledger-pane@richatavail
```

A plugin changes only when its `version` in `plugin.json` does, so an
update brings nothing until a new version is pushed.

## Let Claude help you set them up

Texts to paste into a Claude session in your project. In each, Claude first looks, then asks only what it cannot know, and
changes nothing until you say yes.

| For | Text |
|---|---|
| All of them together, and to see that they work | Below |
| The settings of `foreman`; moving a plan or notes into it; the looks and editors of all terminal views | [`foreman`](foreman/README.md#let-claude-help-you-decide) |
| The settings of `adversarial-review`; a checklist of your own | [`adversarial-review`](adversarial-review/README.md#let-claude-help-you-decide) |
| Your trackers and the view of `ledger-pane` | [`ledger-pane`](ledger-pane/README.md#let-claude-help-you-set-it-up) |

This one is for a computer on which some or none of them are set up, and for when something seems not to work:

```text
Help me set up the plugins ledger-pane, adversarial-review and foreman of the marketplace richatavail so that
they work together, and see that they do. Install, change and start nothing until I say yes to it.

First find out, without asking me:
- Run `claude --version` and `claude plugin list`: which of the three are installed and enabled, and their versions.
- Read the README.md of each that is installed, in the newest version's folder under
  ~/.claude/plugins/cache/*/<plugin>/. Go by what is written there, not by what you remember. Compare the
  versions with those that their README files ask for.
- See whether each one's program is in place and starts, with --version: ~/.claude/ledger-pane/bin/ledger-pane,
  ~/.claude/adversarial-review/bin/adversarial-review and ~/.claude/foreman/bin/foreman. On Windows they end in .exe.
- If foreman's is there, run `~/.claude/foreman/bin/foreman settings` in this project, and look for a NOTE.
- See whether this project uses beads (a folder .beads, and the command bd) or another tracker.

Then tell me in a small table what is there, what is missing or too old, and what each missing part would give me.
Say so if I do not need one of them. ledger-pane and adversarial-review work alone; foreman brings both, and does not load
without them, so one that I do not want beside it is turned off with `/foreman ledger off` or `/foreman reviews off`.

Then ask me which of it I want, and go through that one step at a time:
- If I want foreman, install that alone: the other two come with it.
- What I have to do myself, give me to type, one line at a time, and wait: `claude plugin install …` or
  `claude plugin update …` in a terminal, then /reload-plugins, /ledger-terminal, /review-terminal and
  /foreman-terminal in this chat.
- After each step look again whether it worked, before you go on.
- For the settings of each plugin, tell me which text of its README to paste next. Do not set them here.

At the end:
- Name the commands that open the views, where foreman's has the other two in its tabs, and offer short names for them for
  my shell. Show me the lines; do
  not write into my shell's profile.
- Say in three sentences how I would use them together on this project tomorrow.
- List what is still open.
```

## Developing from a checkout

To change a plugin, add the marketplace from a checkout of this repository
instead of from GitHub:

```bash
claude plugin marketplace add "$(pwd)"
claude plugin install email-guard@richatavail
```

That is for `email-guard`. The others are delivered as zips with a program
inside, which a checkout does not have: the `DEVELOPMENT.md` of
[`ledger-pane`](ledger-pane/DEVELOPMENT.md), of
[`adversarial-review`](adversarial-review/DEVELOPMENT.md) and of [`foreman`](foreman/DEVELOPMENT.md) say how to run them from one.

Because that marketplace is a local folder and the source of `email-guard` is a
path relative to it, Claude Code reads the plugin from the checkout
itself, not from a cached copy: an edit takes effect at the next session
start or after `/reload-plugins`, with no `claude plugin update`. Each
plugin's `DEVELOPMENT.md` gives its checks.

A machine knows one marketplace named `richatavail`, from GitHub or
from a checkout. To switch, remove it first with
`claude plugin marketplace remove richatavail`, then add the other and
install again.

## Changing a plugin

Bump the plugin's `version` in its `.claude-plugin/plugin.json` with every
change pushed: installs from GitHub see a new version only when that
string changes. A new plugin is added by listing it in
`.claude-plugin/marketplace.json`.

For `adversarial-review`, `foreman` and `ledger-pane` that is not enough: a version reaches people
when it is released and the marketplace names its zip, as each `DEVELOPMENT.md` tells.

### After an update of Claude Code

Claude Code may change what it gives to plugins, and one then fails only where somebody uses it. This tries all four with the version
that is installed, in about 20 seconds once it is built. It takes what building the programs takes, Rust and git, and nothing else:

```bash
cd plugin-check
cargo run --release                          # -- --if-new: only if this version has not passed yet
```

It checks each plugin's manifest and runs its tests. Then a short session with Haiku uses them on a made-up project, which costs a
little of your subscription; `-- --no-session` leaves that out. Your own ledger, reviews and foreman's record are not touched. For
what is broken it prints what Claude Code said.

**It can run by itself,** if you want that. It is off until you turn it on for your checkout:

```bash
cargo run --release -- --by-itself on        # or off
```

A chat that starts in this project then tries a version that has not passed yet, in the background. You hear of it only if something
broke, from Claude with your next message, and at most once a day. The entry goes into `.claude/settings.local.json`, which is yours and
not in git. It is written to run on Windows too, but has been tried only on macOS.

The `.claude-plugin/types/` folder is written by Claude Code when it loads the
plugin; git ignores it.
