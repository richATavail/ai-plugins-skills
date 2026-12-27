# adversarial-review

An independent review of a change, or of existing code. A coordinator configures the run and
launches **one reviewer agent** that has not seen your reasoning: it reads the
diff, the code around it and the governing documents, tries to show where they
disagree, and writes findings plus a static HTML report. It works on any code,
including code you wrote yourself, and it never fixes anything or commits.

## Use

```
/adversarial-review [--branch [<base>] | --uncommitted | (--staged | --commit <commit> | --tree <tree> | --patch <file>) [--base <base>] | --path <path>... [--exclude <path>]...] [--goal "<what must be true>" | --goal-from <tracker id>] [--profile <name>] [--since <run>] [--second <profile>] [--second-goal "<what must be true>"] [--look-at "<place or question>"]... [--build <command> [--program <path>] | --program [<path> --built-from <commit>] | --no-program] [--no-build] [--no-wovenspec] [deep]
```

- **No arguments** asks a few questions: the scope (the whole branch against its
  base, uncommitted changes only, one changed unit, or existing code at a path),
  an optional goal, the reviewer's model, and its effort.
- **`--branch [<base>]`** reviews the whole branch against its base, or against
  the one you name, and **`--uncommitted`** only what is not committed. Neither
  asks for the scope.
- **`--staged`**, **`--commit <commit>`**, **`--tree <tree>`** and **`--patch <file>`** review an
  exact state from a copy, while work goes on. See [Reviewing an exact state](#reviewing-an-exact-state).
- **`--since <run>`** is a second look: it reviews what changed since the state that run saw, or since `--base`, and checks off what was
  found there. See [Take a second look](../../README.md#take-a-second-look).
- **`--second <profile>`** has a second reviewer look at the same exact state, blind to the first, and compares what they
  found. **`--second-goal "<text>"`** gives the second one a goal of its own. See
  [Two reviewers](../../README.md#two-reviewers-blind-to-each-other).
- **`--look-at "<place or question>"`**, up to ten times, asks the reviewer about a place once it has concluded. See
  [Ask about places](../../README.md#ask-about-places).
- **`--build <command>`** with `--program <path>` lets the reviewer of an exact state build the program in its
  copy and run it; **`--built-from <commit>`** goes with a program that is there already, and
  **`--no-program`** leaves out the one in your settings, and `--program` alone asks for it where it waits for that. See
  [Let the reviewer run the program](../../README.md#let-the-reviewer-run-the-program).
- **`--no-build`** has the reviewer build and run nothing, as while another build needs the computer. See
  [Say how to build, or not to](../../README.md#say-how-to-build-or-not-to).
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

**Serious defects that are older than the change** are listed apart. They count neither for the numbers nor for the conclusion, but
are settled like the others before the review is closed, for example as `deferred` with a ticket. A reviewer that notices a mistake in a finding of its
own corrects it, and the report keeps what it said before.

**What was not checked has IDs too**, `N1` and so on. Tell Claude when somebody looked at one: it records what came of it, and the report shows that.
Closing a review names those that nobody followed up, and does not wait for them.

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

## Reviewing an exact state

`--branch` and `--uncommitted` read the files as they lie there, so keep them as they are until the
review is over. These read a copy, and you or an agent can go on working:

| | Reviewed | Against, without `--base` |
|---|---|---|
| `--staged` | what is staged | `HEAD` |
| `--commit <commit>` | that commit | its parent |
| `--tree <tree>` | that tree of git's | `--base` is needed |
| `--patch <file>` | the base with that patch applied | `HEAD` |

- **Allow the copies once.** They are outside of the project, in `~/.cache/adversarial-review/`, and Claude
  Code asks, or refuses, before an agent reads there. In your own `~/.claude/settings.json`:

  ```json
  {"permissions": {"additionalDirectories": ["~/.cache/adversarial-review"]}}
  ```

  It has to stand under `permissions`: at the top level of the file it does nothing. A start says whether it found the folder in your settings files.
  Without it, a reviewer that is refused stops and says so; it does not read the live files instead.
- **A copy has what git tracks**, so neither installed dependencies nor build output. The
  reviewer may build in it. It is removed when you close the review.
- **Your files, index, branches and hooks are left alone.**
- At the end you are told if the worktree **has moved on** since, with the files that differ.
  Committing what was staged does not count.
- **For a stack of patches**, start a review for each: every start names the `tree` it reviews, which is
  the `--base` of the next.
- `--base` is taken as it stands. Only for a commit that does not descend from it, it is where the
  two parted.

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
committed; in a linked worktree the main checkout's counts as well), and arguments override all of them. It sets the models offered, the default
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
