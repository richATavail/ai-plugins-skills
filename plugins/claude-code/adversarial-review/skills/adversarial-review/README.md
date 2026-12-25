# adversarial-review

An independent review of a change, or of existing code. A coordinator configures the run and
launches **one reviewer agent** that has not seen your reasoning: it reads the
diff, the code around it and the governing documents, tries to show where they
disagree, and writes findings plus a static HTML report. It works on any code,
including code you wrote yourself, and it never fixes anything or commits.

## Use

```
/adversarial-review [--branch [<base>] | --uncommitted | --path <path>... [--exclude <path>]...] [--goal "<what must be true>" | --goal-from <tracker id>] [--profile <name>] [--no-wovenspec] [deep]
```

- **No arguments** asks a few questions: the scope (the whole branch against its
  base, uncommitted changes only, one changed unit, or existing code at a path),
  an optional goal, the reviewer's model, and its effort.
- **`--branch [<base>]`** reviews the whole branch against its base, or against
  the one you name, and **`--uncommitted`** only what is not committed. Neither
  asks for the scope.
- **`--path <path>`** reviews a file or folder as it stands, whether or not it
  changed. See [Reviewing existing code](#reviewing-existing-code).
- **`--goal "<text>"`** makes it a goal-checked review: the reviewer tests the
  code against what must be true, taken verbatim. Without a goal it is a blind
  review against the repository's own documents.
- **`--goal-from <id>`** takes the goal from a
  [Beads](https://github.com/gastownhall/beads) issue (`bd show <id>`).
- **`--profile <name>`** uses a set of choices from your settings, such as `plan`, which
  reviews a plan or a design by a checklist of its own. See
  [Configure](../../README.md#configure).
- **`deep`** runs several reviewers, one per dimension (spec or plan drift, test
  gaps, edge cases and errors, public interface, concurrency and ordering), then
  verifiers that try to refute each finding. It costs several times a base
  review, and says how many agents it will start before it does.
- **`--no-wovenspec`** keeps the generic review in a repository that has a
  `wovenspec.toml`. Without it, and with the `wovenspec_*` MCP tools connected,
  the reviewer also checks the code against the wovenspec graph; if the file is
  there but the tools are not, it says so and runs the generic review.

The reviewer ends with a **conclusion**: `ready`, `ready after` the findings it names,
or `not yet`, and why. It also says **what it did not check**: what it left out, could not
run, or took on trust. Of several reviewers the strictest counts, and if one did not
finish there is no conclusion for the whole. It is an opinion for you to weigh: nothing
goes in, or is kept out, because of it.

The review runs in the background. Each run is written to
`.adversarial-review/<run id>/` in the repository (`findings.jsonl`,
`checks.jsonl`, `not_checked.jsonl`, `conclusions.jsonl`, `run.json` and `report.html`); the folder is added to the
repository's local git exclude. Reports are kept until you delete them.

**Closing a run.** The review's last message says how each finding is recorded
(`fixed`, `invalid` with the reason, or `deferred` with where it went) and the run
closed: an agent that acts on the findings does it with the plugin's tools, and you
with `/adversarial-review-resolve`. A
run is finished only when closed, and `close` refuses while any finding is
open. Closed runs are what gets cleaned up: the next `/adversarial-review`
lists them and asks which to delete, and the pane deletes one on a confirm.
Nothing is deleted without your choice, and nothing deletes a run that is
not closed.
To see past or running reviews, press `r` in the pane (recent runs, by date,
state and goal) or run `/adversarial-review-resolve --list`. Findings are worked through with
[`/adversarial-review-resolve`](../adversarial-review-resolve/README.md), and
shown live by the plugin's pane, `/review-pane`, and in any terminal by
`/review-terminal` (see the [plugin's README](../../README.md)).

## Reviewing existing code

```
/adversarial-review --path src --path tools/cli.py --exclude src/generated
```

Give `--path` and `--exclude` as often as you like, with quotes around a path
that has spaces. The path nearest to a file decides, so you can pick one file
from a folder you exclude. It works outside a git repository, and without git
installed.

Reviewers may read anything in the project, but report only defects in what you
picked or in how other code works with it. Before anything starts you are shown
what will be reviewed, how large it is, what is left out and why, and how many
reviewers will share it; you can start, change it or cancel. A large target is
divided among several reviewers, which costs more.

Dependencies and build output are left out unless you pick them yourself. The
folder names that raise the question are `[path].build_folders` in the
configuration. Here `[ignore].paths` takes plain paths and `*` patterns, not
git's `:(...)` forms.

In a git repository, files and folders that git ignores are skipped too. The
confirmation and the report say how many and name them; pick one with `--path` to
have it reviewed.

The report has a Coverage section: which files each reviewer says it read in
full, and which it did not.

## Configure

`config.toml` in this folder holds the defaults the plugin ships; an update
replaces it, so do not edit it. Your own defaults go in
`~/.claude/adversarial-review.toml`, for every repository. A repository
overrides both key by key in `.claude/adversarial-review.toml` (may be
committed) and `.claude/adversarial-review.local.toml` (personal, never
committed), and arguments override all of them. It sets the models offered, the default
model and effort, profiles, the default scope, the deep dimensions, paths to leave out, extra documents the
reviewer must read, and the editor the pane opens findings in. A repository's files
choose only among the editors the plugin knows (Zed, JetBrains' IDEs, VS Code, Cursor,
VSCodium and Windsurf), by name such as `"code"`; any other goes in your own file.

## Files

- `SKILL.md`: how the coordinator runs a review; `path-review.md`: the steps that
  differ for existing code.
- `reviewer-brief.md`: what the reviewer is told, for a change, for existing code, for a
  plan and with wovenspec. The program fills it, from a copy it carries.
- `DESIGN.md`: why it works this way. Read it before changing behavior.
- `TESTING.md`: what was checked and what only use can confirm.
- `deep-review.workflow.js`: the deep workflow.
- `scripts/`: its test, and one of these files' own words.
