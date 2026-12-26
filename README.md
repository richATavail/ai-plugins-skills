# plugins-skills

Skills and plugins for AI coding agents, kept in one place. Today that is
Claude Code and an independent code-review workflow.

| Folder | Holds | See |
|---|---|---|
| `plugins/` | Plugins, one folder per host they run in | [`plugins/claude-code/README.md`](plugins/claude-code/README.md) |

Every plugin installs from this repository's GitHub marketplace with one
command and no clone.

**These are made and used on macOS. `ledger-pane` and `adversarial-review` work on
Windows too; the others are not made for it, and Linux is untested by hand.**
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

## Optional wovenspec integration

In a repository that has a `wovenspec.toml` and the `wovenspec_*` MCP tools
connected, the review also checks the code against that project's wovenspec
graph. wovenspec is a separate project that has not been released yet; without
that file the integration never runs, and `--no-wovenspec` turns it off where it
would. Nothing else here depends on it.

## License

Dual-licensed under either of [MIT](LICENSE-MIT) or
[Apache-2.0](LICENSE-APACHE), at your option.
