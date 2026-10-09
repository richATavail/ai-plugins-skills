# adversarial-review-pane

A terminal pane in Claude Code that shows the findings of an
[`/adversarial-review`](../../../skills/adversarial-review/README.md) run: live
severity counts, a list of findings and a detail view. It only reads the run
folder (`.adversarial-review/` in the repository) and changes nothing.

## Install

See [`../README.md`](../README.md); the short form:

```bash
claude plugin marketplace add "$(pwd)/plugins/claude-code/adversarial-review-pane"
claude plugin install adversarial-review-pane@adversarial-review-mods -s user
```

Restart Claude Code afterwards.

## Use

Type `/review-pane` while a run exists (or is running) in the repository. The pane
polls the run folder every two seconds, so findings appear as the reviewer
writes them. Give it the keyboard with ctrl+x then tab. The keys:

| Key | Does |
|---|---|
| `n`, `p` | Next or previous finding |
| `h`, `m`, `l` | Limit the list to high, medium or low severity (press again to clear) |
| `o` | Open the selected finding's file and line in your editor |
| `r` | Choose among recent runs |
| `0` to `9` | Pick the latest run, or a numbered run from the chooser |

The editor is Zed's command-line tool if installed, else `idea`, else `code`; the
review skill's `[pane].editor` setting overrides that.

## Files

- `DEVELOPMENT.md`: checking a change and updating the install.
- `hooks/summary.ts`: reading a run folder into the view the pane draws (pure,
  with `summary.test.ts`); `hooks/register.tsx` is the engine wiring.
