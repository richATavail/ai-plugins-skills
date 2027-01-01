# A tour of the views

What each screen of `foreman view` shows, what it is good for, and the keys that matter there. The project in the pictures is made
up. Open yours with `foreman view` in the project's folder; [how to install it](../../plugins/claude-code/foreman/README.md#install).

On every screen `?` shows all its keys and Esc goes back a step. `q` quits, or, in the Ledger and Reviews tabs, goes back to foreman. The keys
named at the bottom can be clicked.

| You want to know | Go to |
|---|---|
| What is going on, and whether anything waits for me | [The board](#the-board) |
| Why one piece of work is not done yet | [A piece](#a-piece) |
| How far a piece is that goes by itself | [By itself](#by-itself) |
| What a check printed | [A log](#a-log) |
| How far the whole project is | [The plan](#the-plan) |
| What Claude wants me to decide | [A question](#a-question) |
| What the reviewers found | [The reviews](#the-reviews) |
| What happened while I was away | [What happened](#what-happened) |
| What was finished before | [The history](#the-history) |
| What one chat does, where there are several | [The board](#with-several-chats) |
| Which chat does what | [The sessions](#the-sessions) |
| Why the computer is slow | [This computer](#this-computer) |
| Where the money or the limits went | [Cost and use](#cost-and-use) |
| Which copies of the code can go, and what they take | [The worktrees](#the-worktrees) |
| What is set, and by whom | [The settings](#the-settings) |

## The board

![The board: a question that waits, then three boxes with work in development, committed and landed, then the jobs](board.svg)

The screen it opens with. From left to right work gets closer to done: in development, committed, landed on the main branch. Each piece says
who works on it, how full that agent's context is, and which checks it has: `✓` done, `◑` done on older code, `▸` under way,
`·` no result, `✗` failed, `–` left out for a reason.

Above are the questions that wait for you, and below the builds and tests that run or wait for their turn. The top right says how
much needs you.

**Keys:** arrows and Tab move, Enter opens what is selected, `a` acknowledges finished work so that it leaves the board, `f` sends
finished work back with a line of yours, `x` stops a job, `n` puts a question to the agent.

### With several chats

When two chats coordinate work in the project, the board has the work of both. Each piece then says whose it is, and the line at the
bottom has each chat's own context and agents:

![The board with two chats, Refunds and Guides: each piece has the name of its chat](chats.svg)

`T`, or a click on the topic at the top, opens a list to pick from: all chats, one chat alone, or another topic of the ledger. It changes
only what you see. With one chat picked, `n` puts a question to that chat.

![The list: all chats, each chat with its open pieces, and beneath them the topics of the ledger](pick.svg)

**Keys:** Enter shows what is selected, and Esc on the board goes back to all.

## A piece

**From the board:** Enter on a piece.

![A piece: its steps, who works on it, the question it waits for, its reviews, the notes of its agents, and what happened](piece.svg)

Everything about one piece of work. Look here when something takes long: "Steps" says what it still lacks, and "Now" who is at it and what
holds it up; its line "plan" names the row of the plan that it belongs to, and Enter there opens that row. "Notes of its agents" has what earlier agents left for the next one.

**Keys:** Tab goes to the next box, and Enter opens what is selected there: a log, the question, a review, a whole note. `o` opens a
file that is named, in your editor.

Where a row has no room for its text, Enter shows all of it over the whole window. The same goes for what happened, what is to be done,
and your approvals.

### By itself

If you wrote [a workflow](../../plugins/claude-code/foreman/README.md#pieces-that-go-by-themselves) for its kind, foreman takes a piece from
one step to the next, and nobody has to report anything:

![A piece in the third of four steps: format and quick are done, a reviewer works in the background, and the full checks come next](itself.svg)

The first line of "Now" says which step it is at, or why it stopped. The marks beneath it are the steps: `✓` passed, `▶` under way, `✗`
failed, `!` a review left something to judge, `?` nobody knows how it ended, `·` still to come.

**Keys:** on that line `x` stops it with what runs, and Enter has one that stopped go on. On the worker Enter opens it, and `x` stops it.

## A log

**From a piece:** Enter on one of its steps. **From the board:** Enter on a job.

![A log: the last lines that the tests printed](log.svg)

What a check printed, its last lines first in view. Use it to see for yourself what passed or failed.

**Keys:** arrows and PgUp, PgDn move, `o` opens the file that a line names.

## The plan

**From anywhere in foreman:** `p`.

![The plan: two releases, and five rows, of which one is done, two are in progress and two come later](plan.svg)

The whole of the work in its order: what is done, what is in progress, and what comes after what. It is there once you ask the session to
keep its plan in foreman, and it updates by itself when work lands.

Enter opens a row, with its pieces, tickets, documents and history:

![A row of the plan: its piece and ticket, its design document, and when it was begun](plan-row.svg)

**Keys:** `t` puts a row into a release, `l` lists all plans of the project, `n` asks the agent about a row.

Above the rows stand the releases. Enter opens one: what is in it, how far that is, and what it needs that is not in it:

![A release: two rows are in it, and one that they need is not](release.svg)

**Keys:** `c` closes its list, which a session may then not change without asking you, or opens it again; `t` puts a row elsewhere.

## A question

**From the board or a piece:** Enter on a question. **From anywhere in foreman:** `]` goes to the Ledger tab.

![A question in the ledger, with a link to a file in it: the mouse is on it, and a box beneath it shows where it leads](question.svg)

The Ledger tab keeps what Claude asked you to decide, the tickets, and what you asked Claude. A question stays there until it is
settled, however long the chat becomes. A file or a web page can be a link in
its text: a click opens it, `⧉` copies it, and the box shows where it leads. More in [ledger-pane's README](../../plugins/claude-code/ledger-pane/README.md).

**Keys:** `1` to `9` choose an answer, `b` answers several questions in a batch, `>` and `<` go to the next of the tabs and the one before, Esc goes back.

## The reviews

**From anywhere in foreman:** `]` twice.

![The reviews: on the left the reviews of the project, on the right the findings of one](reviews.svg)

What independent reviewers said about the work: on the left each review, on the right what the selected one found, what of it is
still open, and what was checked. More in [adversarial-review's README](../../plugins/claude-code/adversarial-review/README.md).

**Keys:** Enter opens a review, `n` starts a new one, `$` shows what reviews cost, `s` hides those that are closed.

## What happened

**From anywhere in foreman:** `e`.

![What happened: what is to be done, and below it each event with its time, the newest first](happened.svg)

What was begun, landed and changed, the newest first. Good for the first look in the morning. Above it is what the session still has
to do later, and your approvals that stand.

**Keys:** `x` calls off something that is to be done, or ends an approval.

## The history

**From anywhere in foreman:** `h`.

![The history: two pieces that were acknowledged](history.svg)

The work that you acknowledged. Nothing is deleted when it leaves the board.

**Keys:** Enter opens a piece as it was, `/` searches, `u` brings one back to the board, `D` goes to where you can
[clean up](../../plugins/claude-code/foreman/README.md#cleaning-up).

## The sessions

**From anywhere in foreman:** `s`.

![The sessions: one chat, with its open pieces, follow-ups and agents](sessions.svg)

The chats that coordinate work in this project, with how full each one's context is. When a chat is gone for good, give its work to another
with `g`. Enter shows the work of one chat alone on the board; Esc there goes back to all. `P` shows your other projects.

## This computer

**From anywhere in foreman:** `m`.

```
  Memory  ━━━━━━━━━━━━━━━━━━━━━━━━━━━━  58.0 GB of 96 GB, 38.0 GB free
  Cores   ━━━━━━━━━━━━━━━━━━━━━━━━━━━━  7.4 of 12
╭─ Claude sessions, with all they started ─────────────── memory  cores ─╮
│ harbor-app  Refunds and exports  working                 3.7 GB    1.3 │
│ web-shop    Checkout  idle                               1.2 GB    0.1 │
╰────────────────────────────────────────────────────────────────────────╯
╭─ foreman's jobs ─────────────────────────────────────── memory  cores ─╮
│ harbor-app  full checks, W-03  12 min                    9.1 GB    4.8 │
╰────────────────────────────────────────────────────────────────────────╯
╭─ Everything else ────────────────────────────────────── memory  cores ─╮
│ Docker  6 programs                                       8.2 GB    0.2 │
│ 183 more programs                                       21.4 GB    1.0 │
╰────────────────────────────────────────────────────────────────────────╯
```

What the memory and the cores are used for, in every project, the largest first. Good for when everything is slow, or a job waits because
the computer is busy. Only you see it. It is drawn here and not a picture, since a picture would show the programs of whoever took it.

**Keys:** Enter lists the programs of a line, `x` stops a job.

## Cost and use

![Cost and use: the month against its budget with where it would end, who used it, and by model, project, piece, chat and day](spending.svg)

**From anywhere in foreman:** `$`.

How much of your budget is spent, where the month would end at this pace, and what took it: the chats themselves or their agents, by
type, by model, by project, by piece, by chat and by day. All chats on this computer count, also those from before foreman was there.
With a subscription it shows how much of each limit is used beside how much of its time is gone, and tokens in place of dollars.

**Keys:** `←` and `→` go to other months, Tab to the next box, Enter opens a project or a piece.

## The worktrees

**From anywhere in foreman:** `w`.

![The worktrees: two in use with work that has not landed, two that are free, and the main checkout, each with its size and that of its build folders](worktrees.svg)

Every copy of the code that git keeps for the project: which are in use, which hold work that has not landed, and which are free. Good for
when the disk is full, since build folders are often most of it.

**Keys:** `d` deletes the build folders of a free one, `D` the whole worktree; both say first what would go, and ask. Enter shows its
files and build folders, `o` opens the folder, `r` counts anew.

## The settings

**From anywhere in foreman:** `,`.

![The settings: those of foreman, the ledger and the reviews that somebody set, each with whose word it is](settings.svg)

What is set for foreman, the ledger and the reviews, and by whom: by you everywhere, by the project for all, or by you in this project.
The selected one says what it does and what it takes the place of. 
Enter changes it. You see the lines before they are written, and only `y` writes them:

![Changing a setting: the line that goes, the line that comes, and the question whether to write it](settings-change.svg)

**Keys:** `a` adds all that is as it comes, `/` searches, `o` opens the file, `g` gives settings of yours to the project, `c` shows the colors.

### Colors and layout

**From the settings:** `c`.

![Every part of the screen in its colors, and beneath them the colors to pick from](colors.svg)

Every part of a tool's screen, in the colors it has now. Enter changes one, with the arrow keys, and you see it before it is written.

**Keys:** Tab goes to the next tool, and after the last to all three at once.

## All keys

**From anywhere in foreman:** `?`, and `?` once more for the whole help.

![A small window over the board with every key that does something there](keys.svg)

Every key of the screen you are on, also those that the bottom has no room for. Press one, or click it. Esc puts the window away.

Pressed once more, `?` says where to look for what, and below it every key there is.

![The help: first the screens with what each is good for, then every key with what it does](help.svg)

---

The pictures are made by `foreman/demo.sh --pictures docs/tour`, from the repository's folder. It makes the project up in a folder of its own,
reads nothing of yours, and deletes it at the end. To try the views on that project yourself, run `foreman/demo.sh`.
