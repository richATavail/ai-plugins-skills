# adversarial-review

An independent review of a change, or of existing code, in Claude Code, and the
tools to act on it:

- [`/adversarial-review`](skills/adversarial-review/README.md) launches one
  reviewer agent that has not seen your reasoning. It reads the diff, the code
  around it and the governing documents, tries to show where they disagree,
  and writes findings plus an HTML report to `.adversarial-review/` in the
  repository. With `--path` it reviews files and folders as they stand, with no
  change needed, in or out of a git repository.
- [`/adversarial-review-resolve`](skills/adversarial-review-resolve/README.md)
  works through a run's findings, records each as fixed, invalid or deferred,
  and closes the run.
- `/review-pane` opens a pane beside the chat with a run's live severity
  counts, its findings and their detail. It only reads the run folder, and it
  opens only when you type the command.

The skills are also named with the plugin's prefix,
`/adversarial-review:adversarial-review` and
`/adversarial-review:adversarial-review-resolve`, which reach them if another
command takes the short name.

## Install

Install from GitHub, no clone needed:

```bash
claude plugin install adversarial-review --marketplace richATavail/ai-plugins-skills
```

or, inside Claude Code,
`/plugin install adversarial-review --marketplace richATavail/ai-plugins-skills`.
It loads in the next session, or after `/reload-plugins`. The scripts the
skills run need `python3`. Update it with
`claude plugin update adversarial-review@plugins-skills`.

The install name is `adversarial-review@plugins-skills`: the marketplace is
`plugins-skills`, not the repository's name. [`../README.md`](../README.md)
covers older Claude Code, updating, the `No marketplace by that name` error,
and working from a checkout.

## Configure

Settings are read in layers, each overriding the one before it key by key:

1. `skills/adversarial-review/config.toml`, the defaults the plugin ships. Do
   not edit it: an update replaces it.
2. `~/.claude/adversarial-review.toml`: your own defaults, for every
   repository. It takes the same keys as the shipped file.
3. `<repo>/.claude/adversarial-review.toml`: a project's defaults, which may be
   committed.
4. `<repo>/.claude/adversarial-review.local.toml`: personal overrides for one
   clone, never committed.
5. The command's arguments.

They set the models offered, the default scope, the `deep` dimensions, paths to
leave out, extra documents the reviewer must read, and the editor the pane
opens findings in (`[pane].editor`).

## The pane

Type `/review-pane` while a run exists (or is running) in the repository. The pane
polls the run folder every two seconds, so findings appear as the reviewer
writes them. Give it the keyboard with ctrl+x then tab. The keys:

| Key | Does |
|---|---|
| `n`, `p` | Next or previous finding |
| `h`, `m`, `l` | Limit the list to high, medium or low severity (press again to clear) |
| `o` | Open the selected finding's file and line in your editor |
| `r` | Open the list of recent reviews (press again to close) |
| `x` | Delete the run on screen, when it is closed (asks first: `y` deletes, `x` cancels) |
| `0` to `9` | Pick the latest run, or a numbered run from the chooser |

The editor is Zed's command-line tool if installed, else `idea`, else `code`;
`[pane].editor` in any configuration layer overrides that.

## Finding a past, resolved or running review

The pane shows one run at a time, the latest by default. Press `r` for the
eight most recent, one row each:

```
1: Oct 9, 3:11 AM · 1 open · The goal of this review is to review the updat… ◂
2: Oct 8, 9:00 PM · resolved · branch chore/linux-gate-fixes against main
```

A row gives when the run started (your local time), where it stands (`running`,
`N open`, `deferred` or `resolved`) and what it was asked: its goal, else its
scope. `◂` marks the one on screen. Press its number to open it, or `0` for the
latest. The pane header says "Press r to switch" whenever more than one run exists.

A run shows `closed` once `runs.py close` has marked it (see the review skill's
README). Only a closed run can be deleted from the pane: `x` appears next to the
keys then, asks you to confirm, and removes just that run's folder. The pane
never closes a run itself.

To list every run, including older ones, with the same states, use
`/adversarial-review-resolve --list` (or `--list-pending`, `--list-resolved`).
That is a command typed at the Claude Code prompt, not a pane key.

## Files

- `skills/adversarial-review/`: the review skill. Its `DESIGN.md` is the plan
  the plugin is built to; `TESTING.md` says what was checked.
- `skills/adversarial-review-resolve/`: the resolve skill.
- `hooks/summary.ts`: reading a run folder into the view the pane draws (pure,
  with `summary.test.ts`); `hooks/register.tsx` is the engine wiring.
- `DEVELOPMENT.md`: checking a change.
