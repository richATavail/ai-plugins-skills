# Skills

A skill is a folder with a `SKILL.md` that Claude Code loads when it is asked
for, by name or as a slash command.

| Skill | What it does |
|---|---|
| [`adversarial-review`](adversarial-review/README.md) | Runs an independent reviewer over a change and writes findings plus an HTML report |
| [`adversarial-review-resolve`](adversarial-review-resolve/README.md) | Works through a review's findings: re-checks each against the current code and records the outcome |

## Installing

Claude Code finds a user-level skill at `~/.claude/skills/<name>/`. These skills
refer to their own scripts by that path
(`~/.claude/skills/adversarial-review/scripts/...`), so each must be installed
under its own name there. Link them from a checkout of this repository:

```bash
ln -s "$(pwd)/skills/adversarial-review"         ~/.claude/skills/adversarial-review
ln -s "$(pwd)/skills/adversarial-review-resolve" ~/.claude/skills/adversarial-review-resolve
```

The two skills are slash-only (`disable-model-invocation`): the agent does not
choose to run them, so a list of the skills the model can use will not show them.
Start a new session and type `/adversarial-review`.
