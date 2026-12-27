# The terminal view of foreman

Status: the board was chosen by the person on 2026-12-26 (D-7BW9). The other screens follow its style
and are built before the person has judged them, as agreed (D-4DKF); they judge the running view.

It details "The person's view" of `2026-12-26-orchestration-plugin-design.md`. Mockups: the canvas
"Foreman terminal view" in Claude Design. They fix the look; the data in them is made up.

## The board

Boxes with rounded lines, from top to bottom: what waits on the person with what is flagged; three
lanes, In development, Committed and Landed; jobs; the orchestrator's line; the keys. A box's title
stands in its upper line, a count or a hint at the right of it.

A card has up to four lines: the name with its ID; who works on it and for how long, or its commits;
its steps with their marks; the one thing most worth knowing, such as an open finding.

| Mark | A step is |
|---|---|
| `✓` | Done, by a result of the present code |
| `◑` | Done, by a result of older code |
| `▸` | Under way |
| `✗` | Failed |
| `·` | Without a result |
| `–` | Left out, with a reason |

A wave stands in the lanes as a line above its pieces' cards. Lanes that hold more than they show scroll
with the selection, and say how many are above and below.

## Room

| Window | Shown |
|---|---|
| 100 columns or more | Lanes side by side |
| Fewer | Every box stacked, over the full width; the whole scrolls |
| Fewer than 24 rows | What waits in one line, jobs in one line, cards of three lines |
| Fewer than 40 columns or 8 rows | That the window is too small |

`v` switches between side by side and stacked until the view ends; `layout` in `view.toml` sets it.

## Other screens

- **A piece** (Enter): Steps, Now, Waiting on you, Open findings, What happened, Next with notes and the talk of
  a flag. Tab goes from box to box. Enter opens a step's log or the finding's review, or answers in the ledger.
- **Flagging** (`f`): a field over the jobs' box. Enter sends, Alt-Enter begins a line, Esc puts what is typed aside.
- **History** (`h`): what the person retired, one line each, with the commit that brought it.
- **Sessions** (`p`): gone ones with open work first; `t` gives the work of the selected one to another.
- **What happened** (`s`): the project's events, the newest first, with the standing approvals above them. `e` ends one.
- **Projects** (`P`): those with a record.
- Asking first (`y`): stopping a job, `A`, ending an approval, taking work from a session that is not gone.

## Theming

`~/.claude/foreman/view.toml`, with the words and rules of the ledger's and the reviews': `background` is
"transparent", "opaque" or any color; `layout`; and `[colors]` by tag, each with `text`, `background`, `bold`, `dim`,
`italic`, `underline`, `reverse`. A change shows at once in an open view. A wrong name costs only itself and is named.
`NO_COLOR` is respected. `foreman view --looks` prints what is in force.

Areas: `top`, `board`, `detail`, `field`, `keys`. Marks, a later one over an earlier: `border`, `heading`, `muted`,
`told`, `developing`, `committed`, `landed`, `passed`, `older`, `missing`, `running`, `breaking`, `waiting`, `flagged`,
`failed`, `selected`.

Defaults are the terminal's own sixteen colors: `developing`, `older`, `breaking`, `waiting` yellow; `committed` blue; `landed`,
`passed`, `running` green; `flagged` magenta; `failed` red; `border`, `muted`, `missing`, `told` dim; `selected` black on cyan.
Every state has a mark or a word besides its color.
