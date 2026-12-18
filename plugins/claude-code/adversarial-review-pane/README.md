# adversarial-review-pane

A terminal pane in Claude Code that shows the findings of an
[`/adversarial-review`](../../../skills/adversarial-review/README.md) run: live
severity counts, a list of findings and a detail view. It only reads the run
folder (`.adversarial-review/` in the repository) and changes nothing.

## Install

The pane shows what the `/adversarial-review` skill writes, so install the
skills too ([`../../../skills/README.md`](../../../skills/README.md)). Install
the pane from GitHub, no clone needed:

```bash
claude plugin install adversarial-review-pane --marketplace richATavail/ai-plugins-skills
```

or, inside Claude Code,
`/plugin install adversarial-review-pane --marketplace richATavail/ai-plugins-skills`.
It loads in the next session, or after `/reload-plugins`. Update it with
`claude plugin update adversarial-review-pane@plugins-skills`.

The install name is `adversarial-review-pane@plugins-skills`: the
marketplace is `plugins-skills`, not the repository's name.
[`../README.md`](../README.md) covers older Claude Code, updating, the
`No marketplace by that name` error, and working from a checkout.

## Use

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

The editor is Zed's command-line tool if installed, else `idea`, else `code`; the
review skill's `[pane].editor` setting overrides that.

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

- `DEVELOPMENT.md`: checking a change and updating the install.
- `hooks/summary.ts`: reading a run folder into the view the pane draws (pure,
  with `summary.test.ts`); `hooks/register.tsx` is the engine wiring.
