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
