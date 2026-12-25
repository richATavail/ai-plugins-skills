# Reviews that a session can start, with an effort and profiles

Status: approved by the person, 2026-12-25 (D-G3P9). Second of eight steps (order: D-Q9YX). The
first, what a review says of itself, is released as 0.10.0.

## Intent

A session that coordinates other agents cannot start a review: the command is only for a person,
and asks its questions. And nobody chooses how hard a reviewer thinks. A trial on 2026-12-25 ran
at medium effort only because its session did, and nothing said so. This gives a session a way in
that takes every choice in the call, under the person's own setting, and makes the effort a
choice that is asked for and recorded.

## Goals

- With the person's leave, a session starts a review, gets its result and closes the run without
  a question. Without it, it is refused and told why.
- Every start says the model, the effort and the number of agents, and the run keeps them.
- A person is asked for the effort right after the model.
- An effort is always called what Claude calls it: `low`, `medium`, `high`, `xhigh`, `max`. No other
  name stands for one, in the settings, the questions, the calls or the reports.
- A set of choices the person makes often can have a name of their own.
- A plan or another text can be reviewed by a checklist made for one.

## Non-goals

- Exact states, one place for all worktrees' runs, cost figures, a program to run: later steps.
- Tying the older `review_run` `start` to a typed command. A resumed or moved chat has no such
  memory and would be refused wrongly, and a session can launch an agent of its own anyway.
  The setting says what the person allows, and is no lock against a session that ignores it.
- `deep` reviews started by a session. They take the Workflow tool, which needs a person's word,
  and cost several times more.
- Launching the agent from the plugin. Its way of starting one takes no effort, and nothing is to
  start by itself.

## Approaches

1. **A tool that makes the run and its whole brief, and answers with the agent to launch**
   (chosen). The session passes that on and words nothing itself.
2. Letting a session use the skill. It would have to fill the brief from text, as now, where a
   word of its own about the code slips in easily, and the skill asks questions.
3. The plugin launches the reviewer. See the non-goals.

## The setting

In the person's own `~/.claude/adversarial-review.toml` only (D-D3K4):

```toml
[agents]
may_start = true                   # in every project; false: in none, whatever is named below
projects = ["~/work/harbor-app"]   # or only in these, with all their worktrees
models = ["opus", "sonnet"]        # which they may ask for; the default one when not set
efforts = ["medium", "high"]       # likewise
```

A worktree counts as the project whose repository it belongs to. In a project's files the table
is ignored, and said to be: such a file may come with a clone. The refusal names the file and
the line to add, and tells the session to ask the person, not to add it.

## The tool `review_start`

A tool of its own, so that a person can allow the others and still be asked for this one.

| Input | |
|---|---|
| `model`, `effort` | Optional, by Claude's names. Left out, the profile's, else the defaults. |
| `profile` | Optional: one by name. |
| `change` or `code` | As for `review_run` `start`, without `dimensions` or `scope`. `code` without `parts` is one part. |
| `goal`, `goal_source` | As now. A goal says what must be true, never what was done; the description says so. |
| `described` | What is reviewed, in a line. |
| `variant` | Needed only where the project has a `wovenspec.toml`: whether its tools are connected is not known to the program. |

It answers with:

```json
{"run": "<folder>", "costs": "1 agent: opus at high effort",
 "agents": [{"description": "Adversarial review", "subagent_type": "general-purpose",
             "model": "opus", "effort": "high", "prompt": "Read <run>/brief.md and follow it."}],
 "then": "<how to finish, settle and close the run>"}
```

The session launches each of `agents` as it stands, waits for them, and goes on with `review_run`.

- **Refused:** without leave; for a model or effort it may not use, also one that a profile brings; `deep`; a folder that is still flagged
  as likely dependencies, naming it, since a wrong guess costs a review; and from within an agent
  of the session, a reviewer among them, so that no review starts another.
- Nothing is made when it is refused, or when there is nothing to review.

## Effort

- `defaults.reviewer_effort`: `low`, `medium`, `high`, `xhigh` or `max`. Shipped: `high`, and `reviewer_model` `opus` (D-D608).
- `defaults.verifier_effort`, for `deep`, is not asked for. Shipped: `medium`, since checking a
  finding is less work than finding it.
- **The question** comes right after the model's: `medium`, `high`, `xhigh` and `max`, the
  configured one first and recommended, any other under "Other". It is left out where the
  configured default counts (`ask = false`) or the profile named sets one.
- One dialog holds four questions. With `deep` and no scope given there are five, so the
  verifier's model is asked in a second one.
- A person's file that names a model and no effort now gets `high`, where it had the chat's. The
  release text says so. To have another, they name it.

## Profiles

```toml
[profiles.plan]            # the only one that is shipped
checklist = "plan"

[profiles.file-format]     # one a person may add
effort = "max"
documents = ["docs/format.md"]
```

A name says what is reviewed, or how, and is the person's to choose. None is shipped that would
only be another word for an effort.

- Keys: `model`, `effort`, `checklist`, `documents` (read besides `[governing].extra_documents`).
  What one leaves out comes from `[defaults]`.
- **`/adversarial-review --profile <name>`** uses one, and does not ask for what it sets.
- `checklist` is `code`, `plan`, or one of the person's or project's own:
  `[checklists.<name>]` with a line for each thing to check.
- A project's files may set profiles for a person, who sees the model and effort before the
  start. For a start by a session, model and effort come only from the shipped file and the
  person's own; from the project's come the checklist and the documents.

**The checklist for plans**

- **unsupported-assumptions**: what the text takes as given and does not show.
- **missing-cases**: what it does not say what happens in.
- **contradictions**: with itself, with the documents that govern it, or with the code as it is.
- **hard-to-undo**: decisions that cannot be taken back later, such as a file format, and
  whether it says so.
- **unclear-steps**: what two people would build differently.

It goes with `--path`, and is refused for a change, which would then go without the checks for
code. With `deep` its five lines are the dimensions. The brief then speaks of a text, and a failure scenario is what goes wrong
for whoever follows it.

## One maker of briefs

Today the coordinator fills the brief's twelve gaps by hand. The program does it for both ways
in: it writes `brief.md` in the run and answers with `agents`, or for `deep` with what the workflow is given.
The text stays in `reviewer-brief.md`; the program carries a copy, and a test holds the two
equal, as with `config.toml`. It finds the governing documents by today's rule: `CLAUDE.md`,
`AGENTS.md`, a `README`, and the folders `docs`, `process`, `specs` and `design`.

Settings are read once too: `review_run` with `action` `settings` gives them as they count here,
with what is on each checklist, and names every key it does not know. A profile that names what is not
there is told too, and refused only when it is asked for: another project may have it. The skill then reads no TOML.

## What the run keeps

`reviewer_effort`, `profile`, `started_by` (`person` or `session`) and `agents`, how many. The
report, the pane and the terminal view show "opus at high effort", and that a session started
it. A run from before shows its model alone.

## How a session learns of it

Not from a skill: its line would stand in every session of everyone, for something that is off
unless allowed. The README has a few lines to put in a project's `CLAUDE.md`, which is also where
the person says *when* a review is wanted.

## Tests

- Each refusal and each layer of the settings, a project's `[agents]` and a worktree among them.
- The brief the program makes from today's text and choices is, to the byte, the one the
  skill's rules give, for a change, existing code, several parts and wovenspec.
- A whole review by `review_start` through the real program, to its closing.
- Before the release: a session that is allowed to does one from start to close with a real
  reviewer, and one that is not is refused. The cost is stated first.

Version 0.11.0.

## Calls made while writing this

- A session that is allowed, with nothing more said, may use the default model and effort alone.
  Any other the person has written down.
- The names: `review_start`, `[agents]`, `[checklists]`.
