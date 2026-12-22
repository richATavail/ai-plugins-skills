---
name: adversarial-review
description: "Run an independent reviewer over a change, or over existing code at chosen paths: it reads the code, what surrounds it and the governing documents, tries to show where they disagree, and writes findings plus a static HTML report to .adversarial-review/. Works on any code, including code you wrote yourself. Usage: /adversarial-review [--path <file or folder>]... [--exclude <file or folder>]... [--goal \"<what must be true>\" | --goal-from <tracker id>] [--no-wovenspec] [deep]"
argument-hint: "[--path <path>]... [--exclude <path>]... [--goal \"<text>\" | --goal-from <id>] [--no-wovenspec] [deep]"
disable-model-invocation: true
---

# /adversarial-review

The design is in `${CLAUDE_SKILL_DIR}/DESIGN.md`; read it if anything here
is unclear. This file is how to run the review.

You are the coordinator. You configure the run, launch the reviewer (one
agent, unless `deep` or a large `--path` target calls for more), and render its
report. **You do not review the code yourself, and you do not
describe the code to the reviewer.** The reviewer's value is that it has
not seen your reasoning, so everything that reaches it comes from this
file, `reviewer-brief.md`, the repository, and the goal exactly as the user
gave it.

The invoking message reads: $ARGUMENTS

## 1. Read the arguments

Recognized: `deep`, `--no-wovenspec`, `--goal "<text>"`,
`--goal-from <id>`, and `--path <path>` and `--exclude <path>`, each any
number of times. Split them as a shell would, quotes included. Anything else,
or `--exclude` without `--path`: print the usage line from the description and
stop.

- **`deep`**: run the workflow in §6b instead of the single reviewer. It
  costs several times a base review.
- **`--path`**: review those files and folders as they stand, less what
  `--exclude` names, whether or not anything changed. Read
  `${CLAUDE_SKILL_DIR}/path-review.md` now and follow it: it says which steps
  below it replaces.
- **`--goal-from <id>`**: the repository must have a `.beads/` directory.
  Run `bd show <id>` and take the issue's description verbatim. If there is
  no tracker or the id does not resolve, say so and stop. Do not guess a
  goal.
- **`--goal` and `--goal-from` together**: stop and ask which.

The goal is the user's words. Never paraphrase, shorten or improve it.

## 2. Preflight

From the repository root (`git rev-parse --show-toplevel`). Without a
repository there is no change to review: unless `--path` was given, say so, ask
in chat for the files or folders to review, and go on as if they had been given
with `--path`.

1. **Base branch**: `git symbolic-ref --short refs/remotes/origin/HEAD`
   without the `origin/` prefix; if that fails, `main`, then `master`.
2. **Variant.** The wovenspec variant runs only when all three hold:
   `wovenspec.toml` exists at the root, `--no-wovenspec` was not given
   and `[wovenspec].no_wovenspec` is not true, and the `wovenspec_*` MCP
   tools are connected (look for them with `ToolSearch`, query
   `wovenspec`). If the file exists but the tools are absent, say so in one
   line and run the generic variant; never fall silently into the weaker
   review. Record `variant: wovenspec` or `variant: generic`.
3. **Stack**, for the scope question: the nearest ancestor manifest of each
   changed file (`Cargo.toml`, `build.gradle(.kts)`, `pom.xml`,
   `package.json`, `pyproject.toml`) gives the unit.
4. **Cleanup.** Run `python3 -B ${CLAUDE_SKILL_DIR}/scripts/runs.py list --closed`
   (and `--pending` for the information below). If there are closed runs,
   show them before the questions: id, age, the goal from `run.json` (else
   its `scope`), and its finding counts. Then ask which to delete, with
   "none" as an option, and delete each pick with
   `runs.py delete <run dir>`. Delete nothing unasked, and carry on with the
   review whatever the answer. Once §3 has read the configuration, pending
   runs older than `[cleanup].stale_days` are named in one line as
   information only: they have open findings, so
   they are not offered for deletion. With nothing to show, say nothing.

## 3. Configuration

Read these in order; a later file overrides an earlier one key by key, and
a file that does not exist is skipped:

1. `${CLAUDE_SKILL_DIR}/config.toml`: the defaults the plugin ships. Never
   edit it: an update replaces it.
2. `~/.claude/adversarial-review.toml`: the person's own defaults, for every
   repository.
3. `<root>/.claude/adversarial-review.toml`
4. `<root>/.claude/adversarial-review.local.toml`

Report any key you do not recognize and ignore it. Arguments override all
four.

## 4. Questions

One `AskUserQuestion` call. Leave out a question the arguments already
answer, and any question whose key has a configured default when
`defaults.ask` is `false`. Put the configured default first, marked
"(Recommended)".

1. **Scope**: "Whole branch against `<base>`" (committed, uncommitted and
   untracked changes), "Uncommitted changes only", the most-changed unit
   from §2, and "Existing code at a path" (reviewed whether or not it
   changed). A path typed under "Other" is a unit: the changes within it. If
   they pick "Existing code at a path", ask in chat for the paths, and go on
   with `path-review.md` as if they had been given with `--path`.
2. **Goal**: two options, "None (blind review)" and "Describe the goal in
   the Other field", the second's description saying to type what must be
   true, not what was done. Text typed under Other is the goal: take it
   verbatim and go on, with no confirmation question. Only if they pick the
   second option without typing anything, ask once in chat.
3. **Reviewer model**: one option per entry in `[models]`, labeled with its
   `label` and described by its `note`.
4. **Verifier model** (`deep` only): the same options. The verifier checks a
   finding against the tree, which is cheaper than finding it, so the
   configured default is a tier below the reviewer's.

## 5. Create the run

From the root, with `ROOT` the repository root:

```bash
RUN_ID="$(date -u +%Y%m%dT%H%M%SZ)-$(git rev-parse --short HEAD)"
RUN_DIR="$ROOT/.adversarial-review/$RUN_ID"
mkdir -p "$RUN_DIR"
: > "$RUN_DIR/findings.jsonl"
: > "$RUN_DIR/checks.jsonl"
printf '%s\n' "$RUN_ID" > "$ROOT/.adversarial-review/current"
EXCLUDE="$(git rev-parse --git-path info/exclude)"
mkdir -p "$(dirname "$EXCLUDE")"
for entry in '.adversarial-review/' '.claude/adversarial-review.local.toml'; do
	grep -qxF "$entry" "$EXCLUDE" 2>/dev/null || printf '%s\n' "$entry" >> "$EXCLUDE"
done
```

The empty `.jsonl` files are deliberate: the renderer treats a missing file
as an error and an empty one as a review that found nothing.

**Diff command** by scope, with `[ignore].paths` appended as
`':(exclude)<path>'` pathspecs and a unit's directory as its pathspec:

- Branch: `git diff $(git merge-base <BASE> HEAD) -- <pathspecs>`
- Uncommitted: `git diff HEAD -- <pathspecs>`

Run it once yourself with `--stat`. If it is empty and `git status --short`
shows no untracked files in scope, say there is nothing to review and stop
(remove the run directory you just made). Otherwise write
`$RUN_DIR/run.json`, with `base_commit` the merge-base for the branch scope
and `HEAD` otherwise:

```json
{"run_id": "...", "variant": "generic", "review": "goal-checked | blind",
 "mode": "base | deep", "scope": "...", "base_commit": "...",
 "reviewer_model": "<config key>", "goal_source": "none | argument | tracker",
 "goal": "<the goal, verbatim; \"\" for a blind review>", "state": "running"}
```

## 6. Launch the reviewer

Fill `${CLAUDE_SKILL_DIR}/reviewer-brief.md`:

| Placeholder | Value |
|---|---|
| `{{SUBJECT}}` | `change` |
| `{{UNDER_REVIEW}}`, `{{CHECKS}}` | the sections `# Change: UNDER_REVIEW` and `# Change: CHECKS` |
| `{{COVERAGE_SECTION}}` | empty |
| `{{RUN_DIR}}` | the absolute run directory |
| `{{ROOT}}` | the absolute repository root |
| `{{SCOPE}}` | one sentence: branch `X` against `<BASE>`, uncommitted changes, or unit `U`; plus the `--stat` output |
| `{{DIFF_COMMAND}}` | the command from §5 |
| `{{GOAL_SECTION}}` | with a goal: the instruction to test the code against it, including the edge cases it implies, then the goal verbatim in a fenced block. Blind: "No goal was given. This is a blind review: judge the code on its own merits and against the governing documents." |
| `{{GOVERNING_SECTION}}` | the paths of what exists, to be read: `CLAUDE.md`, `AGENTS.md`, `README`, any `docs/`, `process/`, `specs/` or design directory, plus `[governing].extra_documents`. If none exist, say so |
| `{{WOVENSPEC_SECTION}}` | the section `# Change and Path: WOVENSPEC_SECTION` for the wovenspec variant; empty for the generic one |
| `{{IGNORE_SECTION}}` | the `[ignore].paths`, as paths the reviewer must not report on; empty if none |

The brief is the text above the marker line in that file. The sections below
the marker fill its placeholders, and hold placeholders of their own: fill those
too. Send only the filled brief, never the marker, a `# ` heading line from
below it, or a section you did not use.

Launch **one** `Agent` call: `subagent_type: general-purpose`, `model` the
`agent_model` of the chosen entry, the filled brief as the prompt,
description "Adversarial review". Add nothing else to the prompt.

In this harness the call returns at once and the agent runs in the
background; do not wait on it in the same turn. Tell the user the review has
started and where the run directory is (the pane shows it live), then end
the turn. Do not poll. The agent's completion arrives as a notification;
continue at §7 then, with the run directory from `$RUN_DIR`/`run.json`
(re-read the path from `.adversarial-review/current` if the variables are
gone).

## 6b. Launch the deep review

Instead of §6. Dimensions come from `[deep].dimensions`, capped at
`[deep].max_dimensions`; if the cap drops any, say which. Each dimension's
focus text is the matching bullet in `reviewer-brief.md`'s `# Change: CHECKS`,
or `[deep.focus].<name>` when the project defines its own; a dimension with
neither is skipped and named.

State the cost before starting, in one line, and proceed (invoking `deep` is
the opt-in): `<N> reviewers, then <ceil(findings / verifier_batch)>
verifiers once findings exist`.

Call `Workflow` with `scriptPath: ${CLAUDE_SKILL_DIR}/deep-review.workflow.js`
and `args`:

```json
{"runDir": "<abs run dir>", "repoRoot": "<abs repository root>", "brief": "<the filled brief, as in §6>",
 "dimensions": [{"name": "...", "focus": "..."}],
 "reviewerModel": "<agent_model>", "verifierModel": "<agent_model>",
 "verifierBatch": 1}
```

It runs in the background and notifies on completion; do not poll. When it
returns, write its `verdicts` array to `$RUN_DIR/verdicts.json` and apply it:

```bash
python3 -B ${CLAUDE_SKILL_DIR}/scripts/runs.py \
	apply-verdicts "$RUN_DIR" "$RUN_DIR/verdicts.json"
```

A refuted finding becomes `invalid` and moves to the report's Discarded
section. Tell the user, by name, any dimension in `failedDimensions` and any
id in `unverified`: those are unreviewed or unchecked, not clean. Then
continue at §7.

## 7. Finish

1. If the reviewer failed (or, for `deep`, every dimension failed), or both
   `.jsonl` files are still empty, set
   `state` to `failed` in `run.json`, say what happened, and stop. A review
   that produced no checks did not run.
2. Otherwise set `state` to `complete` and render:
   `python3 -I -B ${CLAUDE_SKILL_DIR}/scripts/render_report.py "$RUN_DIR"`.
   If it reports a bad line, show the error and the file; do not edit the
   reviewer's output to make it pass.
3. Tell the user: the report as a `file://` path, the counts by severity
   (`jq -s 'group_by(.severity) | map({(.[0].severity): length}) | add'
   findings.jsonl`), and the one-line summary of each `high` finding. Say
   which review it was: goal-checked or blind.

4. End the report with this hand-off, filled in, so whoever acts on the
   findings (the user, or an agent of theirs) closes the run when done. It
   is how a run stops being pending:

   > When the findings have been acted on, record each one and close the
   > run. `fixed` means the code now handles it; `invalid` means the
   > finding's premise is wrong, with the reason; `deferred` needs a
   > resolution saying where it went (a tracker id or a written reason).
   >
   > ```bash
   > python3 -B ${CLAUDE_SKILL_DIR}/scripts/runs.py set "$RUN_DIR" F1,F2 fixed --resolution "<what changed>"
   > python3 -B ${CLAUDE_SKILL_DIR}/scripts/runs.py close "$RUN_DIR" --by agent --note "<commit or tracker id>"
   > ```
   >
   > `close` refuses while any finding is `open`. Do not delete the run.

   With `--goal-from <id>`, name that id in the suggested `--note`.

Do not fix anything, and do not commit. The findings are the user's to
read. A run is finished when it is closed. Never delete the directory of a run
that has started yourself: closed runs are deleted from the pane, or at the start of the
next review, on the user's choice.
