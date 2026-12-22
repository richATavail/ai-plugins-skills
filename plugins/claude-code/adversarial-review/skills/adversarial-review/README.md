# adversarial-review

An independent review of a change. A coordinator configures the run and
launches **one reviewer agent** that has not seen your reasoning: it reads the
diff, the code around it and the governing documents, tries to show where they
disagree, and writes findings plus a static HTML report. It works on any code,
including code you wrote yourself, and it never fixes anything or commits.

## Use

```
/adversarial-review [--goal "<what must be true>" | --goal-from <tracker id>] [--no-wovenspec] [deep]
```

- **No arguments** asks a few questions: the scope (the whole branch against its
  base, uncommitted changes only, or one changed unit), an optional goal, and
  the reviewer's model.
- **`--goal "<text>"`** makes it a goal-checked review: the reviewer tests the
  code against what must be true, taken verbatim. Without a goal it is a blind
  review against the repository's own documents.
- **`--goal-from <id>`** takes the goal from a
  [Beads](https://github.com/gastownhall/beads) issue (`bd show <id>`).
- **`deep`** runs several reviewers, one per dimension (spec or plan drift, test
  gaps, edge cases and errors, public interface, concurrency and ordering), then
  verifiers that try to refute each finding. It costs several times a base
  review, and says how many agents it will start before it does.
- **`--no-wovenspec`** keeps the generic review in a repository that has a
  `wovenspec.toml`. Without it, and with the `wovenspec_*` MCP tools connected,
  the reviewer also checks the code against the wovenspec graph; if the file is
  there but the tools are not, it says so and runs the generic review.

The review runs in the background. Each run is written to
`.adversarial-review/<run id>/` in the repository (`findings.jsonl`,
`checks.jsonl`, `run.json` and `report.html`); the folder is added to the
repository's local git exclude. Reports are kept until you delete them.

**Closing a run.** The report ends with the commands to record each finding
(`fixed`, `invalid` with the reason, or `deferred` with where it went) and to
close the run. Whoever acts on the findings, you or an agent, runs them; a
run is finished only when closed, and `close` refuses while any finding is
open. Closed runs are what gets cleaned up: the next `/adversarial-review`
lists them and asks which to delete, and the pane deletes one on a confirm.
Nothing is deleted without your choice, and nothing deletes a run that is
not closed.
To see past or running reviews, press `r` in the pane (recent runs, by date,
state and goal) or run `/adversarial-review-resolve --list`. Findings are worked through with
[`/adversarial-review-resolve`](../adversarial-review-resolve/README.md), and
shown live by the plugin's pane, `/review-pane` (see the
[plugin's README](../../README.md)).

## Configure

`config.toml` in this folder holds the defaults the plugin ships; an update
replaces it, so do not edit it. Your own defaults go in
`~/.claude/adversarial-review.toml`, for every repository. A repository
overrides both key by key in `.claude/adversarial-review.toml` (may be
committed) and `.claude/adversarial-review.local.toml` (personal, never
committed), and arguments override all of them. It sets the models offered,
the default scope, the deep dimensions, paths to leave out, extra documents the
reviewer must read, and the editor the pane opens findings in.

## Files

- `SKILL.md`: how the coordinator runs a review.
- `reviewer-brief.md`: what the reviewer is told, including the wovenspec section.
- `DESIGN.md`: why it works this way. Read it before changing behavior.
- `TESTING.md`: what was checked and what only use can confirm.
- `deep-review.workflow.js`, `scripts/`, `report-template.html`: the deep
  workflow, the run and report scripts, and the report's template.
