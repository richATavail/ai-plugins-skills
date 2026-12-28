---
name: adversarial-review
description: "Run an independent reviewer over a change, or over existing code at chosen paths: it reads the code, what surrounds it and the governing documents, tries to show where they disagree, and writes findings plus a static HTML report to .adversarial-review/. Works on any code, including code you wrote yourself. Usage: /adversarial-review [--branch [<base>] | --uncommitted | (--staged | --commit <commit> | --tree <tree> | --patch <file>) [--base <base>] | --path <file or folder>... [--exclude <file or folder>]...] [--goal \"<what must be true>\" | --goal-from <tracker id>] [--profile <name>] [--since <run>] [--second <profile>] [--second-goal \"<what must be true>\"] [--look-at \"<place or question>\"]... [--build <command> [--program <path>] | --program [<path> --built-from <commit>] | --no-program] [--no-build] [--no-wovenspec] [deep]"
argument-hint: "[--branch [<base>] | --uncommitted | (--staged | --commit <commit> | --tree <tree> | --patch <file>) [--base <base>] | --path <path>... [--exclude <path>]...] [--goal \"<text>\" | --goal-from <id>] [--profile <name>] [--since <run>] [--second <profile>] [--second-goal \"<what must be true>\"] [--look-at \"<place or question>\"]... [--build <command> [--program <path>] | --program [<path> --built-from <commit>] | --no-program] [--no-build] [--no-wovenspec] [deep]"
disable-model-invocation: true
---

# /adversarial-review

The design is in `${CLAUDE_SKILL_DIR}/DESIGN.md`; read it if anything here
is unclear. This file is how to run the review.

You are the coordinator. You configure the run, launch the reviewer (one
agent, unless `deep` or a large `--path` target calls for more), and render its
report. **You do not review the code yourself, and you do not
describe the code to the reviewer.** The reviewer's value is that it has
not seen your reasoning, so everything that reaches it comes from the brief,
which the program writes, the repository, and the goal exactly as the user
gave it.

The invoking message reads: $ARGUMENTS

Four tools of the plugin keep the run, on every system: `review_target`,
`review_run`, `review_note` (for reviewers) and `review_delete`. Load them before
the first step with `ToolSearch`, query
`select:mcp__adversarial-review__review_target,mcp__adversarial-review__review_run,mcp__adversarial-review__review_delete`.
If they are not there, the user may have turned the reviews off, for which there
is a file `~/.claude/adversarial-review/off`: tell them so, and that
`/review-pane on` and then `/reload-plugins` turn them on, and stop. Stop too, and
say it, where there is no such file, or they say that there is no build for this
computer. Never write a run's files yourself in their place. Where a
tool refuses, it says why: mend that, or show it.

## 1. Read the arguments

Recognized: `deep`, `--no-wovenspec`, `--goal "<text>"`,
`--goal-from <id>`, `--profile <name>`, `--branch [<base>]`, `--uncommitted`, `--staged`,
`--commit <commit>`, `--tree <tree>`, `--patch <file>`, `--base <base>`, `--build <command>`,
`--since <run>`, `--second <profile>`, `--second-goal "<text>"`, `--look-at "<text>"`, `--program [<path>]`, `--built-from <commit>`, `--no-program`, `--no-build`, and `--path <path>`
and `--exclude <path>`, each of the last two and `--look-at` any number of times. Split them as a shell would,
quotes included. Anything else, `--exclude` without `--path`, `--base`
without one of `--staged`, `--commit`, `--tree` and `--patch`, `--tree` without `--base` or `--since`, or more than one
of `--branch`, `--uncommitted`, `--path` and those four: print the usage line from the
description and stop. The word after `--branch` is its base, and the one after `--program` its path, unless it is `deep`
or begins with `--`.

- **`deep`**: run the workflow in §6b instead of the single reviewer. It
  costs several times a base review.
- **`--branch`**: review all since the branch left `<base>`, or left the base
  branch of §2 when none is named: committed, uncommitted and untracked
  changes. The scope is given with it, so §4 does not ask for one.
- **`--uncommitted`**: the same for what is not committed. §4 does not ask for
  a scope.
- **`--staged`, `--commit`, `--tree`, `--patch`**: review an exact state against `--base`: what is
  staged, that commit, that tree, or the base with that patch applied. `scope` in §5 has the same
  names. Without `--base` it is `HEAD`, and for a commit its parent. The reviewer reads a copy
  outside of the project, so that work can go on. §4 does not ask for a scope.
- **`--since <run>`**: a second look, only with one of those four, without `deep`: `since` in §5. The change is
  what came since the state that run reviewed, or, with `--base`, since that; for `--patch` it is what the patch is applied to. The
  reviewer checks off what was found there either way. Tell the user each of `notes`: a merge in the change, or what nobody looks at. Where one
  names a merge, ask before you launch anybody whether to go on or to start again with the `base` it gives.
- **`--second <profile>`**: only with one of those four, and without `deep`. Two reviewers, blind to each other: `second` in §5,
  with that `profile`. The first is chosen as ever. If the user names a model or an effort for the second in so many words, give
  those in its place. It costs a second review.
- **`--second-goal "<text>"`**: the same, with or without `--second`: `goal` in `second`, verbatim, for the second reviewer alone. Without `--second` it
  is done as the first is.
- **`--look-at "<text>"`**: with any scope, up to ten: `look_at` in §5, each verbatim. A place, or a question about one. The reviewer is
  given them only once it has concluded, and may then revise that. Never tell it of them yourself, nor that something is to come. If one
  states that something works or was done, ask the user to put it as a question.
- **`--build`, `--program`, `--built-from`, `--no-program`**: only with one of those four. A program
  that the reviewer may run: `program` in §5, with `--build` as `build`, `--program` as `path`, `--built-from` as
  `built_from`, and `--no-program` as `none` `true`. If the user says in so many words that it is a debug or a release build, add
  `kind`; do not work that out. `--program` without a path asks for the one in their settings: `set` `true`. Without these flags leave `program` out: it is then as their settings have it.
- **`--no-build`**: with any scope: `building` `none` in §5. The reviewer then builds and runs nothing. Not with `--build` or `--program`.
- **`--path`**: review those files and folders as they stand, less what
  `--exclude` names, whether or not anything changed. Read
  `${CLAUDE_SKILL_DIR}/path-review.md` now and follow it: it says which steps
  below it replaces.
- **`--goal-from <id>`**: the repository must have a `.beads/` directory.
  Run `bd show <id>` and take the issue's description verbatim. If there is
  no tracker or the id does not resolve, say so and stop. Do not guess a
  goal.
- **`--profile <name>`**: a set of choices from the settings (§3). With a name that
  is not there, show those that are and stop.
- **`--goal` and `--goal-from` together**: stop and ask which.

The goal is the user's words. Never paraphrase, shorten or improve it.

## 2. Preflight

From the repository root (`git rev-parse --show-toplevel`). Without a
repository there is no change to review: unless `--path` was given, say so, ask
in chat for the files or folders to review, and go on as if they had been given
with `--path`.

1. **Base branch**: the one given with `--branch`; else `git symbolic-ref --short refs/remotes/origin/HEAD`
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
4. **Cleanup.** `review_run` with `{"action": "list"}` gives every run: `id`,
   `age_days`, `status`, `asked` (the first line of its goal, else its scope) and how many
   `findings` have each status. If there are closed runs, show them before the
   questions, with all of these. Then ask which to delete, with "none" as an
   option, and delete each pick with `review_delete`. Delete nothing unasked, and
   carry on with the review whatever the answer. Once §3 has read the
   configuration, pending runs older than `[cleanup].stale_days` are named in one
   line as information only: they have open findings, so they are not offered for
   deletion. With nothing to show, say nothing.

## 3. Settings

`review_run` with `{"action": "settings"}` gives them as they count here: `settings`, the
names of the `efforts`, what is on each of the `checklists`, and in `unknown` each key that does
nothing or names what is not there, with its file. Report
those in one line. If it refuses, a file is wrong: show the message and stop. Read none of
the files yourself. Arguments override what is set.

## 4. Questions

One `AskUserQuestion` call, in this order. Leave out a question the arguments or the
chosen profile already answer, and any question whose key has a configured default when
`defaults.ask` is `false`. Put the configured default first, marked
"(Recommended)". A call holds four questions: where there are five, ask the
fifth in a second call.

1. **Scope**, unless the arguments gave it: "Whole branch against `<base>`" (committed, uncommitted and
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
4. **Effort**: how hard the reviewer thinks, by Claude's own names and no other:
   `defaults.reviewer_effort` first, then those of `medium`, `high`, `xhigh` and `max` that are
   left, up to four. `low` can be typed under Other. More effort finds more, and
   costs more and takes longer; say no more than that.
5. **Verifier model** (`deep` only): the same options. The verifier checks a
   finding against the tree, which is less work than finding it; its effort is
   `defaults.verifier_effort`, which you name with the question.

## 5. Create the run

`review_run` with `action` `start`:

```json
{"action": "start",
 "change": {"scope": "branch | uncommitted | staged | commit | tree | patch", "base": "<BASE, for branch; else what --base gives>", "commit": "<for commit>", "tree": "<for tree>", "patch": "<for patch: the file>", "unit": "<a unit's directory, from the root>", "dimensions": ["<deep: each dimension you run>"]},
 "choices": {"goal": "<the goal, verbatim>", "goal_source": "none | argument | tracker",
  "variant": "generic", "mode": "base | deep", "profile": "<a profile's name>",
  "reviewer_model": "<a key of settings.models>", "reviewer_effort": "low | medium | high | xhigh | max",
  "verifier_model": "<deep: a key of settings.models>", "described": "<the scope in words>"},
 "program": {"build": "<command>", "path": "<path>"},
 "building": "none",
 "since": "<run>",
 "second": {"profile": "<a profile's name>", "goal": "<the second one's goal, verbatim>"},
 "look_at": ["<each --look-at, verbatim>"]}
```

Leave out `building` without `--no-build`, `look_at` without `--look-at`, `goal` for a blind review, `commit`, `tree` and `patch` but for the scope of that name, `unit` for the whole change, and `dimensions`
except for `deep`: there they are the names of those that §6b runs, in the same order, so
that the report can say whose work is missing. Leave out `profile` without one, and each model
and effort that nobody chose: they are then as set. A goal the
user typed in answer to §4 is from `argument`.

It makes the run's directory and files, keeps them out of git, leaves out
`[ignore].paths`, writes the reviewer's brief to `brief.md` there, and gives:

- `run`, the absolute run directory, and `root`, the repository's;
- `costs`: how many agents, with which model at which effort;
- `agents`, whom to launch, or for `deep` `workflow`, what the workflow is given;
- `stat`, the size of the change, and `untracked`, the files in scope that the
  diff does not show;
- `notes`, if there are any: tell the user each;
- `building`, unless it is `null`: tell the user that nothing will be built or run (`none`), or that the reviewer goes by their own lines on building (`as set`);
- for an exact state, `copy`, which the reviewer reads, `tree`, which is the `base` for the next patch of
  a stack, and among the `notes` what is not reviewed. Tell the user that
  Claude Code may ask before the reviewer reads `copy` where `access` says that its folder was not found in the settings files, or only in a project's that this session was not started in: then say how to allow it once for
  all, as `access` has it. Tell them as well of each file that it says has the setting where it does nothing.

An exact state refuses `variant` `wovenspec` where the live files are not in that state: tell the user, and
start it again with `generic`.

With `second` there are two runs: that of the answer, and the one in its `second`. `agents` has the reviewers of both, and each run is
finished by itself in §7.

With `run` `null` there is nothing to review: say so and stop. Nothing was made.

## 6. Launch the reviewer

One `Agent` call for each entry of `agents`, all in one message, with its `description`,
`subagent_type`, `model`, `effort` and `prompt` as they are. Add nothing to a prompt: the brief
it names holds all that the reviewer is to know.

In this harness the call returns at once and the agent runs in the
background; do not wait on it in the same turn. Tell the user the review has
started, with `costs`, and where the run directory is (the pane shows it live), then end
the turn. Do not poll. The agent's completion arrives as a notification;
continue at §7 then. If you no longer have the run directory,
`review_run` with `{"action": "list", "status": "pending"}` lists it, by what was asked.

## 6b. Launch the deep review

Instead of §6. The dimensions, which §5 is given, come from `[deep].dimensions`, or with a
profile that has another checklist than `code`, from that one in `checklists` of §3. They are capped at
`[deep].max_dimensions`; if the cap drops any, say which. §5 refuses one that nothing
says what to look for in: leave it out, and name it.

State `costs` from §5 in one line, and proceed (invoking `deep` is the opt-in).

Call `Workflow` with `scriptPath: ${CLAUDE_SKILL_DIR}/deep-review.workflow.js`
and, as `args`, the `workflow` that §5 gave, as it is.

If it refuses the path, as it may for a file outside the project, read that file and
pass the whole of it, unchanged, as `script` in place of `scriptPath`.

It runs in the background and notifies on completion; do not poll. When it
returns, apply its `verdicts` array as it is:
`review_run` with `{"action": "verdicts", "run": "<run>", "verdicts": [...]}`.

A refuted finding becomes `invalid` and moves to the report's Discarded
section. Tell the user, by name, any dimension in `failedDimensions` and any
id in `unverified`: those are unreviewed or unchecked, not clean. Then
continue at §7, where `failedReviewers` goes into the run too. The run itself keeps which findings no
verdict was applied to, those of a failed reviewer among them.

## 7. Finish

1. `review_run` with `{"action": "finish", "run": "<run>"}`, and `"is_failed": true`
   if the reviewer failed (or, for `deep`, every dimension failed). For `deep`, add the
   workflow's `failedReviewers` as `failed`, unless it is empty.
2. If its `state` is `failed`, say what happened, with `look_at` if there is one, and stop. A review that produced
   no checks and no findings did not run, so that is `failed` too. If the tool
   refuses because of a damaged line, show the error and the file; do not edit the
   reviewer's output to make it pass. The run would then go on for good, so ask the
   user: they mend the line and you finish again, or you finish with `"is_failed": true`,
   which keeps the files as they are.
3. Tell the user, in this order: the conclusion, as `conclusion.words` has it, with
   each `why` in `conclusion.given` as the reviewer wrote it; what was not checked,
   from `not_checked`, each with its `id`; unless `look_at` is `null`, what each reviewer in it concluded `before` it was asked about the places and `after`, or that it did not conclude again, and in `found` which findings came of it; for an exact state the `words` of `moved_on`, unless it is `null`, for a second look the `words` of `earlier`, and each in it that is not `gone`, unless it is `null`, and `since_gap`, unless that is `null`; where `program_replaced` is `true`, that the program was replaced while the reviewer ran it; the `counts` by severity, and the one-line summary of each finding
   in `high`; each finding in `older` with its severity, as one that was there before the change and does not count against it; the `words` and `took` of `cost`, unless it is `null`; the `words` and `names` of `left`, unless it is `null`, as the reviewer's trials in the run's directory; the `words` of `holds`, unless it is `null`, as what the review holds on disk until it is closed; and the `report`, which is a `file://` address. Say which review it
   was: goal-checked or blind. The conclusion is the reviewer's: do not soften it, argue
   with it or add your own. Where `says` in it is `null`, say plainly that there is none and whose
   is missing.
4. End the report with this hand-off, filled in, so whoever acts on the
   findings (the user, or an agent of theirs) closes the run when done. It
   is how a run stops being pending:

   > When the findings have been acted on, record each one and close the
   > run. `fixed` means the code now handles it; `invalid` means the
   > finding's premise is wrong, with the reason; `deferred` needs a
   > resolution saying where it went (a tracker id or a written reason).
   >
   > An agent does it with the tool `mcp__adversarial-review__review_run`
   > (`ToolSearch` finds it), a person with `/adversarial-review-resolve <run id>`:
   >
   > ```json
   > {"action": "set", "run": "<run>", "findings": ["F1", "F2"], "status": "fixed", "resolution": "<what changed>", "command": "<what was run to see it>", "showed": "<what that showed>"}
   > {"action": "close", "run": "<run>", "by": "agent", "note": "<commit or tracker id>"}
   > ```
   >
   > `command` and `showed` go together and may be left out. Add `"severity"` where you
   > hold a finding to be worse or milder than its reviewer did; both are kept.
   > `close` refuses while any finding is `open`, also one that is older than the change: that is
   > mostly `deferred`, with its ticket. Where somebody checks what was not checked, record it with
   > `"gaps": ["N1"]` in place of `findings`, and `resolution` without `status`. Do not delete the run.

   With `--goal-from <id>`, name that id in the suggested `note`.

For two reviews, do 1 to 3 for each run, once both reviewers are done, and then `review_run` with
`{"action": "compare", "run": "<run>"}`. It gives what each found. Read both, say which findings are the same defect, and
send that as `same`: `{"action": "compare", "run": "<run>", "same": [["F1", "F3"]]}`, the first run's ID first, `[]` where none
is. A place alone does not show it. Before you say that only one found something, read `also_at` of the other's findings: what is
said there is a pair too, and one finding may be in several. Then tell the user its `words`, each finding in `both`, `only_this` and `only_other` by its
summary, `seen`, and what each cost. The hand-off of 4 goes with each run: a defect that both found is recorded in both.

Do not fix anything, and do not commit. The findings are the user's to
read. A run is finished when it is closed. Never delete the directory of a run
that has started yourself: closed runs are deleted from the pane, or at the start of the
next review, on the user's choice.
