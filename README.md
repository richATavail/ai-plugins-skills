# ai-plugins-skills

Skills and plugins for AI coding agents, kept in one place. Today that is
Claude Code, with an independent code-review workflow, a ledger of decisions and
tickets, and a foreman for sessions that coordinate agents.

| Folder | Holds | See |
|---|---|---|
| `plugins/` | Plugins, one folder per host they run in | [`plugins/claude-code/README.md`](plugins/claude-code/README.md) |

Every plugin installs from this repository's GitHub marketplace with one
command and no clone.

**These are made on macOS. `ledger-pane` and `adversarial-review` work on Windows too, and
Linux is untested by hand. `foreman` is new and in development.**
[Which systems each plugin works on](plugins/claude-code/README.md#systems) says more.

The review workflow is one plugin, `adversarial-review`: a pair of skills
(`/adversarial-review` and `/adversarial-review-resolve`) and a terminal pane
that shows a run's findings as they arrive (`/review-pane`). The same can be
seen and settled in any terminal, beside any editor (`/review-terminal`). Once you allow
it, a Claude session that coordinates other work can start reviews too. A review can be
followed by a second look at what changed since, or be done by two reviewers who don't know
of each other, and each says what it cost.
[Its README](plugins/claude-code/adversarial-review/README.md) tells how. A skill is one
thing a host can load, and a plugin is the package that delivers it, so the
skills ship inside the plugin with the pane that reads what they write.

`foreman` is for a Claude session that coordinates agents, and for the person whose
work it is. It works out from git, the reviews and the ledger where each piece of work
stands, and shows it in a terminal view. It keeps the plan of work that takes many
rounds, and updates it when something lands. Builds and tests take turns through it,
within the computer's memory, and a long one can be handed over so that no agent has to
wait for it. [Its README](plugins/claude-code/foreman/README.md) tells how.

`ledger-pane` keeps the decisions Claude asks you for and the tickets of any tracker, across
sessions, in a pane and in any terminal. [Its README](plugins/claude-code/ledger-pane/README.md)
tells how. The three work alone, and show each other's work where they are together.
[A tour of the views](docs/tour/README.md) has a picture of each screen, with what it is good for:

![foreman's view: a question that waits, then the work in development, committed and landed, then the jobs](docs/tour/board.svg)

**You need not work out the settings by yourself:** there are
[texts to paste](plugins/claude-code/README.md#let-claude-help-you-set-them-up) with which Claude looks at your project
and helps you set them up.

## Optional wovenspec integration

In a repository that has a `wovenspec.toml` and the `wovenspec_*` MCP tools
connected, the review also checks the code against that project's wovenspec
graph. wovenspec is a separate project that has not been released yet; without
that file the integration never runs, and `--no-wovenspec` turns it off where it
would. Nothing else here depends on it.

## License

Dual-licensed under either of [MIT](LICENSE-MIT) or
[Apache-2.0](LICENSE-APACHE), at your option.
