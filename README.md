# plugins-skills

Skills and plugins for AI coding agents, kept in one place. Today that is
Claude Code and an independent code-review workflow.

| Folder | Holds | See |
|---|---|---|
| `skills/` | Skills: a folder with a `SKILL.md` that an agent loads on request | [`skills/README.md`](skills/README.md) |
| `plugins/` | Plugins, one folder per host they run in | [`plugins/claude-code/README.md`](plugins/claude-code/README.md) |

The review workflow is a pair of skills (`adversarial-review` and
`adversarial-review-resolve`) and a terminal pane plugin that shows a run's
findings as they arrive (`adversarial-review-pane`). The skills work on their
own; the pane only reads what they write.

A skill is not a kind of plugin: a plugin is a package for a host, and a skill is
one thing a host can load. They sit side by side here for that reason.

## Optional wovenspec integration

In a repository that has a `wovenspec.toml` and the `wovenspec_*` MCP tools
connected, the review also checks the code against that project's wovenspec
graph. wovenspec is a separate project that has not been released yet; without
that file the integration never runs, and `--no-wovenspec` turns it off where it
would. Nothing else here depends on it.

## License

Dual-licensed under either of [MIT](LICENSE-MIT) or
[Apache-2.0](LICENSE-APACHE), at your option.
