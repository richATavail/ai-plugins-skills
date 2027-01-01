# ledger-pane

A pane beside the chat listing the outstanding decisions and tickets of your
work, kept across sessions and organized as **all projects → project → topic
→ session**, so finding what is still open does not mean scrolling back
through transcripts. A ticket is an issue in any tracker: GitHub, GitLab, Jira
or whatever you use.

![code ledger](./readme-assets/code-ledger.jpg)

One tracker works with nothing to set up:
[Beads](https://github.com/gastownhall/beads), an issue tracker made for coding
agents. Its command is `bd`, and it calls an issue a *bead*. You don't need it
to use the ledger.

**It works on macOS and Windows. On Linux only its tests have run.** See
[Systems](#systems).

Coming from 1.0.0? Read [Upgrading from 1.0.0](#upgrading-from-100) before you
load this version. New to it? [Install](#install) it, and [begin](#begin).

## Install

**It needs Claude Code 2.1.348 or later.** From 2.1.323 an older one leaves this
plugin off; one older still may load it, or refuse it, and it was never tried there.
An editor may bring a Claude Code of its own, older than the one in your terminal: Zed
does. If the ledger is missing there, that one may be too old. Beads are
tracked only where [`bd`](https://github.com/gastownhall/beads) is installed;
without it the pane holds decisions and the tickets of other trackers. Install
from GitHub, no clone needed:

```bash
claude plugin install ledger-pane --marketplace richATavail/ai-plugins-skills
```

or, inside Claude Code,
`/plugin install ledger-pane --marketplace richATavail/ai-plugins-skills`.
It loads in the next session, or after `/reload-plugins`.

The install may say two things that need nothing of you:

- **"3 userConfig options not yet set."** `retention_days`, `background` and
  `trackers_file` need not be set. They default to 30 (see
  [Where it keeps things](#where-it-keeps-things)), `opaque` (see
  [The pane](#the-pane)) and `~/.claude/ledger-pane/trackers.json` (see
  [Asking your trackers](#asking-your-trackers)).
- **"A hook may approve or rewrite every tool call before you're asked."** Claude Code
  says so of any plugin whose code it cannot check. This one approves none, and changes
  one thing only: where Claude puts a question to you and has filled in the answer
  or a note on it itself, that is left out, so that it is never recorded as yours. Otherwise it lets
  Claude's shell commands and question dialogs run as they are, with the permissions you
  gave, and reads what came of them, to record beads and your answers. Only its own three
  tools are answered by it.

Update it with:

```bash
claude plugin marketplace update richatavail
claude plugin update ledger-pane@richatavail
```

On a computer that had it before December 30, 2026 the marketplace has
[its former name](../README.md#its-former-name): write `plugins-skills` for `richatavail` there.

Then run `/reload-plugins` in each chat that is open. In a chat where Claude used the plugin's tools before the
update, type `/compact` after that: Claude Code keeps a tool's description until then, so Claude would not know of
new options. A new chat has them at once.

To remove it, `claude plugin uninstall ledger-pane@richatavail`. Your ledger stays, and so
does the program, if you ran `/ledger-terminal`. Delete `~/.claude/ledger-pane/bin` for the
program alone, or `~/.claude/ledger-pane` for everything the ledger ever held.

The install name is `ledger-pane@richatavail`: the marketplace is
`richatavail`, not the repository's name. [`../README.md`](../README.md)
covers older Claude Code, updating, the `No marketplace by that name` error,
and working from a checkout. `DESIGN.md` is the plan it is built to;
`DEVELOPMENT.md` covers checking a change.

### Systems

| System | |
|---|---|
| macOS | Works. It is made and used on a current version, and built for 11 and later |
| Windows 11 | Works. Tried by hand on an Intel or AMD computer; on ARM only its tests have run |
| Linux | Its tests pass, on Intel or AMD and on ARM. It has not been tried by hand |

There is nothing else to install: the plugin carries a small program of its own,
[`ledger-pane`](../../../ledger-pane), built for each of these systems, and runs the
one for yours. It is not signed. If something on your computer keeps it from
running, the pane says so. On any other system the pane says that there is no build,
and the rest of Claude Code is not affected.

On Windows, the commands you configure for a tracker have to be real programs (`.exe`):
one that is a `.cmd` or `.bat` file, as many tools installed with `npm` are, may not start, and is never given an ID or a link.

## Begin

Work with Claude as you do. What it asks you and the beads it creates go into the ledger by themselves.

- `/ledger` opens [the pane](#the-pane) beside the chat, and closes it. Press `h` in it for what each key does.
- `/ledger decisions` prints [what waits for you](#on-your-phone) in the chat, also on your phone.
- `/ledger-terminal`, once, gives you the same [in any terminal](#in-any-terminal).
- "Add my open GitHub issues in this repository to the ledger" has Claude [add tickets](#adding-tickets).

## What it tracks

- **Beads** a session creates with `bd create` or `bd q`, in the main
  conversation or a subagent's. Their title and status come from `bd`, which
  stays their source of truth; the ledger never changes a bead. When `bd`
  does not answer a refresh, the pane says its statuses may be stale until
  one succeeds. To track a bead that already exists, such as one from another
  session, ask Claude to add it to the ledger.
- **Tickets of any other tracker**, such as GitHub, GitLab or Jira, which
  Claude records (see [Adding tickets](#adding-tickets)): the tracker, the
  ticket's ID and title, and its link and status when there are any. The
  status is as good as the day Claude reported it, which the pane shows, unless
  you give the ledger a command to ask with (see
  [Asking your trackers](#asking-your-trackers)).
  The ledger never changes a ticket in its tracker.
- **Decisions put to you in the question dialog**, recorded as resolved with
  your answer, or open when you left a question unanswered. Some of Claude Code's
  dialogs, though not the terminal's, let you write a message in place of picking. The
  question then stays open with your words, and Claude is reminded to settle it
  if they decide it. If the dialog also asked for the session's topic and you left that
  unanswered, your words are not recorded, since they may be about the topic. A note that
  you type beside an answer is kept with it. What you had typed in a dialog that closed by
  itself while you were away is not.
- **Decisions raised in prose**, which Claude records with the
  `record_decision` tool the plugin gives it: opened before it asks you,
  resolved or dropped once you answer. It can settle a decision of
  another project by naming that project, as the pane does or by its
  root.
- **Edits to an open decision.** When the question narrows before it is
  settled, Claude rewords it or changes its options with
  `record_decision`'s `edit` action instead of dropping it and opening
  another, so it keeps its `D-` ID. New options replace the old list
  whole. The tool's description and the system prompt tell Claude it can.
  The old wording is kept in the ledger's history, and the decision's
  detail reads `Edited, Dec 14`. A settled decision cannot be edited.

A decision is settled once. When two sessions, or Claude and you, settle the
same one, the first answer is kept and the later attempt is told what it is.
Only you can reopen a decision, with `o` in the pane or the terminal view, so Claude can't change an
answer it has already recorded. A session still running a version before 2.2.0
doesn't follow this rule until you run `/reload-plugins` in it or restart it.

If a question is reworded while you are resolving or dropping it, nothing is changed
and the pane says so. What you typed stays in its field, to be sent again if it still
answers the question.

## Adding tickets

**Beads are added for you.** The plugin sees the `bd` commands a session runs
and records the beads they create.

**Tickets from GitHub, GitLab, Jira or any other tracker are added by Claude**,
with the plugin's `record_ticket` tool. The plugin tells Claude to record a
ticket whenever it creates or closes one, so you normally don't need to ask. It
can miss one, because nothing watches those trackers' tools; if a ticket isn't
in the pane, ask for it.

**Ask Claude to add any other ticket**, such as one that already exists or that
someone else made:

- "Add https://github.com/owner/repo/issues/12 to the ledger."
- "Add Jira ticket PROJ-41, 'Fix the login page', to the ledger. It's in
  progress."
- "Add my open GitHub issues in this repository to the ledger."

Give the link when there is one: the GitHub and GitLab examples below need it to
refresh a ticket. For a tracker Claude can't read, give the title too.

You can't add a ticket from the pane itself. The commands in
[Asking your trackers](#asking-your-trackers) refresh tickets that are already
in the ledger; they never add any.

## What Claude can look up

Claude reads the ledger with the `query_ledger` tool, so you can ask it
"which tickets are still open in this topic?" It lists tickets, beads alone,
decisions or everything, open, closed or both, for this session, its topic,
another topic of the project (by name or `T-` ID) or the whole project. Asked
for nothing in particular, it lists what is open in the session's topic.

A list gives IDs, statuses and titles only, so a large topic does not fill
Claude's context. For the rest, Claude looks up a decision or a ticket by its
ID with the same tool, and opens a bead with `bd show`. Of a ticket, the ledger
has its link and where it was recorded, not its content.

- **Open** is an open decision, or a ticket not yet closed, in progress and
  blocked ones included. **Closed** is a resolved or dropped decision, or a
  ticket that is closed, or a bead gone from `bd`.
- Every open item is listed, but only the last 50 closed; Claude can set
  another `limit`, and is told how many there are.
- A decision you answered from the pane that Claude has not settled yet shows
  your answer, so it is not asked again.
- Beads are refreshed from `bd` first. When `bd` does not answer, Claude gets
  the statuses the ledger last saw, with a warning that they may be stale.
  Other tickets are refreshed too, where you gave the ledger a command for
  their tracker; a status that is not fresh carries its day.
- Only beads a session created and tickets Claude recorded are listed,
  and closed items go once they are pruned or cleared (see below). Each
  tracker has all of its own.
- It changes no decision or topic, and nothing in a tracker, and does not
  reach other projects.

`record_decision` has no `list` action; a call that uses one is told to use
`query_ledger`.

## Decisions from other agents

The ledger can also hold decisions and tickets raised by agents other than
Claude, through the MCP server of the [`ledger-pane` program](../../../ledger-pane). The
pane shows them beside Claude's. The difference is who hears from you:

- **Your answer to another agent's decision is saved for that agent** and never
  sent to Claude. `Something else…` opens a field in the pane for a reply.
- **What you do to its items**, such as resolving, moving or clearing one, is
  told to that agent too.

An agent sees either the next time it uses the ledger. If it is waiting for you,
send it a message.

## Projects, topics and sessions

- A **project** is the repository root (shared by its worktrees), or the
  session's folder outside a repository. A session is filed when it is first
  used, in the project it is in then; one that moves (`/cd`, or a desktop
  session taken up from a pre-started spare) files what it records from then
  on in its new project.
- A **topic** is any grouping you choose for related sessions: a feature, a
  subsystem, anything. Topics are flat and only you make or change them.
- A **ledger session** is where a Claude Code session's items are written. It
  belongs to one topic, or to the project's **Unsorted** group. A resumed
  session keeps its ledger session; several Claude Code sessions can share
  one (see `c` below). It is named by the date it began (`e` renames it),
  and keeps its opening prompt whole: open the session and press Enter on
  `▸ Opened with:` to read it.

On the first prompt of an interactive session not yet in a topic (in the
desktop app, once you open it), Claude asks which
topic it belongs to, offering your recent topics; type a new name to make one,
or choose none and add it to a topic later with `t` in the pane, then the number
beside a topic. The plugin acts on your answer; Claude never files a session on
its own. A conversation that Claude Code carries on under a new session ID
begins in the topic it was in, without asking. A Claude chat in an IDE such as
Zed is asked in the same way. A session in the background (`claude --bg`) is
not asked, since it would wait until somebody looks: add it to a topic with `t`.

![code ledger](./readme-assets/code-topic.jpg)

Topics belong to a project, so only those of the project you are in are offered.
The project is the git repository Claude Code was started in, or moved to with
`/cd`; a shell command that changes folder does not change it.

## The pane

`/ledger` opens it, and closes it when it is open. It opens on this session's
topic (or Unsorted), with a breadcrumb such as
`Ledger · All › plugins-skills › ledger tiers`. Click a tier above the one
shown, such as `All` or the project, to go straight there; `u` goes up one
tier at a time.

The pane paints its own background by default, which covers a background
image or transparency set in the terminal. To let the terminal's show
through, set the plugin's `background` option to `transparent`: run
`/plugin`, open ledger-pane from the installed plugins, and edit its options.
`/ledger-background` switches between the two for the current session,
whether the pane is open or not, and leaves the option as it is.

| Tier | Shows |
|---|---|
| All projects | Each project, with its outstanding counts (`2 ? · 3 ●`: two open decisions, three tickets) |
| Project | Each topic and Unsorted, with counts |
| Topic or Unsorted | Each ledger session, with its outstanding items beneath it |
| Ledger session | Its items |

Tab (shift+Tab back) or a click onto a row selects it, and the keys act on it;
press it to drill into a tier or to expand an item's detail (a bead shows
`bd show`; another ticket what its tracker's content command prints, or else
its link and last status; a decision its options, outcome and origin). A
detail is cut at 1,000 lines, and a ticket's text at 50,000 characters, with a
last line that says so. The arrows scroll a
pane longer than its window. Long titles wrap rather than being cut off. Settled
items, finished sessions, archived topics and quiet projects are hidden behind a
count until `s` shows what is done. `↩` marks an item recorded by
another Claude Code session.

A ticket's row gives its status in the tracker's own word, and names the
tracker unless it is `bd`:

```
● ps-rff Let Claude query the ledger [in_progress]
● github owner/repo#12 Fix the parser [OPEN]
● jira PROJ-41 Fix login [In Progress, as of Dec 21]
```

`as of` means the status is not from a successful check at the last try: it is
what was reported that day. A bead's plain `open` is left out.

### Turning it off

`/ledger off` turns the ledger off for all your projects: Claude has no tools for it, nothing is recorded, and the pane is gone.
`/ledger on` turns it on again. Both hold in new sessions, and in an open one after `/reload-plugins`. Nothing recorded is deleted.
It is for when [foreman](../foreman/README.md), which needs this plugin, is to work without it: Claude Code does not disable
a plugin that another needs. Other agents that you connected to the ledger go on recording.

### Answering a decision

An open decision, expanded, lists its options as numbered rows, as the question
dialog does. One raised without options has only the last row:

```
▸ ? D-A9Z6 SR-M-U12-1: how a suffix match's resolved path reaches the caller
      1: (a) As 3.12 says: the suffix stage returns its path; …
      2: (b) Reword 3.12: the caller derives the path; …
      Something else…
```

Press an option's digit, or click it or Enter on it, and it goes to the
Claude Code session the pane is open in, as your answer, once Claude is
free:

```
From the ledger pane: answering D-A9Z6 in wovenspec › code-spec-changes › S-6VMD "Nov 21", still open.
Question: SR-M-U12-1: how a suffix match's resolved path reaches the caller …
Answer: (b) Reword 3.12: the caller derives the path; …
```

`Something else…` puts the same text in the prompt box with the answer left
empty, for you to write your own or ask about the decision, and send.

Answering does not resolve the decision: Claude reads the answer and decides
whether it settles it, then resolves it with `record_decision`, naming the
project when it is not its own. Until then the decision's detail reads
`Answered (b), Dec 5 · awaiting Claude`, or, for a reply, `Answered with a
reply` with what you wrote beneath it. If Claude edits the decision instead,
say because your reply asked for it to be put another way, the edit
supersedes that answer and the line goes. Other changes you made in the pane,
such as reopening the decision, are told to Claude at the end of the answer,
by ID.

An answer can also be given outside Claude Code, by a program that shares the
ledger. The Claude chat that asked sends itself the answer within a few seconds,
its pane open or not, or when you next open that chat. An editor may show only Claude's
reply: Zed does not show the answer above it.

All answers that wait go to Claude in one message. If it leaves one of several open without a word about
it, it is reminded once. After you stop Claude with Esc, an answer you give in the pane still goes at once. One given in
the terminal waits: Claude Code takes nothing from a plugin then until you do something in the chat, and the answer
goes with the next you give in the pane, or once Claude's next turn has ended.

### On your phone

The Claude app has no pane. Type `/ledger decisions` there, in a chat that you use by Remote Control, and the open decisions of the
chat's topic are printed in it, each with its options by number and an answer to copy:

```
2 decisions wait for you in "Parser"

D-7KQ2 · Which store?

1. SQLite
2. plugin store

D-7KQ2: 1
```

Send that line with the number you want, or with your own words after the colon. Several go into one message, a line for each. The
answer is recorded in the ledger, and Claude is told which option the number is. What you write below a number, on lines of its own, is
for Claude and no part of the answer. If the decision was reworded after it was printed, the number may stand for another option, so
nothing is recorded by itself: Claude looks at what you were shown, and asks you again where that is not clear.

`/ledger decisions all` prints those of the whole project. Claude reads nothing of what is printed, so it costs no usage; your answer
is a message like any other. What a script or an agent starts `claude -p` with is not taken for your answer. A line like that after a plain `claude` in a terminal is, whoever started it. While Claude works, the command waits for the end of its turn. It works in the terminal too.

#### Being told on your phone

When Claude records a decision, it sends a notification to your phone that it waits, if you are away. It needs [Remote Control](https://code.claude.com/docs/en/remote-control)
and, in Claude Code's `/config`, "Push when Claude decides". Without Remote Control the terminal shows it, where it can.
It has been seen to arrive on a phone this way.

- Claude is asked to send it as it records the decision. If it did not, and a minute later the decision still waits and you wrote nothing
  in the chat since, Claude is woken for it, once, also in the middle of its work. If it does not send it then either, it is let go.
  A session in the background (`claude --bg`) does the same, but `claude -p` tells you of nothing.
- Once Claude Code has answered that it can send none, as with that setting off, Claude is not asked for the next ones. When one can go
  out again, Claude is woken for it, and asked from then on.
- While you are at the terminal none is sent, and Claude is not woken. If you leave without an answer, it is woken for it then. Claude
  Code goes by whether the chat's window has the focus, so click on another window before you go. If you come back after Claude was
  woken and before it sends the notification, none is sent, and you are not told of that decision again once you leave.
- A message of yours in the chat calls off the waking, and so does `/clear`, or going on with another conversation. One that Claude was
  already asked for may still come, also after you answered the decision in the pane or the terminal view.
- Several become one, and the plugin asks for at most one in ten minutes from each chat; one that you called off, or that Claude could
  not be woken for, does not count, unless the request for it reaches Claude only afterwards. After `/reload-plugins`,
  nobody sees any more to what still waited; `/ledger notifications` names it.
- It costs a little usage, as Claude makes the call, and a turn where it has to be woken. The plugin never keeps Claude
  waiting for it.
- Before it wakes Claude, the plugin tries to send one itself, which shows whether you are at the terminal. Those do not reach the phone,
  but your terminal may show the same notification twice.
- Your phone shows the question itself, also on its lock screen if you let it.
- `/ledger notifications off` turns them off for all your projects at once, `/ledger notifications on` turns them on again, and
  `/ledger notifications` says how it stands, and what became of the chat's last ones. All three work from the phone. With foreman,
  `/foreman notifications off` does the same.

Questions that stop Claude until you answer are not told of by this: for those, Claude Code has "Push when actions required" in its `/config`.

### Links

A file or a web page may be a link in what you or Claude write: `[the design](docs/design.md:40)`,
`[the issue](https://example.com/7)`. A row and an option show its words alone. Expand the item or the thread, and
each link is listed beneath it with where it leads: press it to open it, a page in your browser and a file of the
project in your editor, or press `⧉` to copy it. The [terminal view](../../../ledger-pane/README.md#links-to-files-and-web-pages)
has the links in their sentences, and shows under the mouse where each leads.

### Asking Claude something for later

`l` shows your threads with Claude: the questions you put down for it, with all that was said on each. `n` there begins one. Claude is told nothing at that moment. It gets what waits
along with the next message in the chat, or once the chat has been idle for two minutes, answers in the ledger, and you find it there
after a compaction and in another session too. A question that begins with `!` goes to it at once, also while it works.

A session in the background (`claude --bg`, or one you sent there with `/bg`) gets no question until you have come to it: typed
something in its prompt or recalled an earlier message there, written to it from your phone or from Slack, opened it in an app, or answered in its pane or a question that
Claude put to you there. Until then it cannot answer one either, and nothing it is told counts as your answer to a decision.
So what you write reaches a chat that you use, and not a worker that another chat or program
started; where none is open, it waits. A session you have typed in counts as yours until it ends, also after a `/clear`, and may then
get a question before another chat does. One that is stopped and started again, as foreman does to tell a worker more, is yours only once
you have come to it again. Decisions are not affected: you are told of those that a background session asks, and
your answer goes to the session that asked.

On a question, `r` replies to the answer, as in a thread, `e` edits your last message as long as no agent has it (it is held back meanwhile), `c` closes it, `!` makes it urgent or takes that back, and `p` makes a bead of it after a
`y`. Only you can close one. In a project's view `n` makes a topic, so press `l` first there.
[Which chat gets it](../../../ledger-pane/README.md#ask-the-agent-something-for-later), and the same list in a terminal.

### Answering several questions in a batch

Claude acts on your first answer while you are still at the third. Press `b` to hold what you
answer: Claude and other agents see none of it, and you can answer again or take an answer back with
`w`.

```
Batch on: 3 answers held · b sends them

  S-S83G Dec 8 ◂ this session  3 held, 2 left · 5 ?
    ✎ D-7PQF init with a dead link → Yes, these words
    ? D-GWW0 post the issue to SurrealDB
```

Each agent gets its answers together: when you press `b` again, which sends all that is held in every
project, or by itself once none of its own questions is left and it is not in the middle of a turn.
The batch stays on until you turn it off. It is one for the whole ledger, shared with the
[terminal view](../../../ledger-pane/README.md), and is kept when you close either. If a question is reworded while its answer is
held, that answer is not sent, and the row says so. While the batch is on, `Something else…` opens a field
in the pane instead of filling the prompt box.

| Key | On | Does |
|---|---|---|
| `1`–`9` | open decision, expanded | Answer it with that option, sent to Claude, or saved for the other agent that raised it (see above) |
| `b` | anywhere | Hold your answers in a batch; again, send them all and end it |
| `w` | a decision with a held answer, or a project, topic or session with some in it | Take it back, or all in there after a `y` |
| `r` | open decision | Resolve, typing the resolution (optional) |
| `r` | open ticket the ledger cannot ask its tracker about | Mark it done in the ledger; its last status word stays |
| `d` | open decision / ticket | Drop it / stop tracking it (the ticket itself is untouched) |
| `o` | settled decision, or closed ticket of any tracker but `bd` | Reopen it in the ledger |
| `p` | decision | Promote to a `bd` decision bead, after a `y` to confirm |
| `n` | project (its topics listed) | New topic |
| `l` | anywhere in a project | Your questions for Claude, and back to the items |
| `y` | item or question | Copy its text; of a question the newest message |
| `n`, `r`, `e`, `c`, `!`, `p` | your questions for Claude | Ask, reply, edit your last message while no agent has it, close, urgent or not, make a bead |
| `t` | session row, or the session shown | `add to topic` for an Unsorted session; `move to topic` for one in a topic, to another or back to Unsorted. Typing a name makes a new topic |
| `e` | topic or session | Rename |
| `m` | item | Hold it to move; then `m` on a session (or an item in one) moves it there, on a topic or Unsorted into a new session there; `x` lets it go |
| `m` | topic, nothing held | Merge into another topic |
| `z` | topic | Archive, or unarchive |
| `c` | an earlier session | Continue it: this session writes there from now on |
| `k` | project, topic or session | Clear it from the ledger, after a `y` (tickets in their trackers are untouched) |
| `k` | settled item (closed ticket, resolved or dropped decision) | Clear just that item from the ledger, after a `y` |
| `s` | any | Show done / hide done: settled items, finished sessions, archived topics, quiet projects |
| `i` | project or all projects | Every outstanding item, or back to tiers |
| `u` | any but the top | Up one tier |
| `h` | any | List what every shown key does, or hide the list |

Only the keys that apply where you are are shown. Rest the pointer on one
to read what it does beneath the key bar, or press `h` for the whole list.

`bd` says itself whether a bead is closed, so a bead has neither `r` nor `o`. A
tracker you gave a status command says when its open tickets are done, so `r`
is offered on one only when the command cannot be used for it: it has no link,
or one that `links` does not allow. The ledger does not ask about a closed
ticket again, so if it was reopened in its tracker, press `o`.

What you change in the pane is told to Claude with your next prompt or answer.

## Asking your trackers

`bd` works with nothing to set up. For any other tracker you can give the
ledger two commands, either or both: one that prints a ticket's status, which
keeps its row fresh, and one that prints its content, shown when you expand it.
Any command-line tool will do that is installed and logged in.

They go in `~/.claude/ledger-pane/trackers.json`, a file you create. To keep it
elsewhere, set the plugin's `trackers_file` option to its path. The file is
read again at each refresh and each time you expand a ticket, so an edit needs
no restart.

It is a JSON object with an entry per tracker, under the name Claude records
its tickets with, such as `github`. `bd` is built in and cannot be redefined.

| Key | Holds |
|---|---|
| `status.run` | The command that prints the status, as a list: the program, then each argument. It must print one JSON object |
| `status.state` | The name of that object's top-level field that holds the state |
| `status.closed` | A list of the states that mean closed, in upper or lower case; any other state is open |
| `status.title` | The name of the field that holds the title. Optional: without it the title on record stays |
| `content` | The command that prints the content, as a list. What it prints is shown as plain text |
| `links` | A list of the `https` addresses a ticket's link must be under before it is used. Needed when a command uses `{url}` |

In a command's arguments, `{url}` becomes the ticket's link and `{id}` its
whole ID, such as `owner/repo#12`. The program itself cannot be either.

### Examples for GitHub, GitLab and Jira

These are examples to copy, not something the plugin keeps up to date: when a
tool changes its options or output, change your file. Keep the entries you use.

```json
{
  "github": {
    "links": ["https://github.com/"],
    "status": {
      "run": ["gh", "issue", "view", "{url}", "--json", "number,title,state,url"],
      "title": "title",
      "state": "state",
      "closed": ["CLOSED", "MERGED"]
    },
    "content": ["gh", "issue", "view", "{url}"]
  },
  "gitlab": {
    "links": ["https://gitlab.com/"],
    "status": {
      "run": ["glab", "issue", "view", "{url}", "--output", "json"],
      "title": "title",
      "state": "state",
      "closed": ["closed"]
    },
    "content": ["glab", "issue", "view", "{url}"]
  },
  "jira": {
    "status": {
      "run": [
        "sh", "-c",
        "out=$(acli jira workitem view \"$1\" --fields summary,status --json) && printf '%s' \"$out\" | jq '{title: .fields.summary, state: (.fields.status | if .statusCategory.key == \"done\" then \"Done\" else .name end)}'",
        "sh", "{id}"
      ],
      "title": "title",
      "state": "state",
      "closed": ["Done"]
    },
    "content": ["acli", "jira", "workitem", "view", "{id}"]
  }
}
```

- **GitHub** uses [`gh`](https://cli.github.com). `gh issue view` also answers
  for a pull request, whose state can be `MERGED`, so `closed` lists both.
- **GitLab** uses [`glab`](https://gitlab.com/gitlab-org/cli). This entry is
  **untested**: it is written from `glab`'s documentation.
- **On Windows** the Jira example's `run` does not start as it stands: it needs `sh` and
  `jq`, which Windows does not have. Its `content` command does not need them.
- **Jira** uses Atlassian's
  [`acli`](https://developer.atlassian.com/cloud/acli/reference/commands/jira/),
  and [`jq`](https://jqlang.org) to bring the title and status to the top level.
  This entry is **untested** against a real Jira: Atlassian documents the
  commands but not the JSON they print, so its field names are assumed. To check
  them, run `acli jira workitem view PROJ-41 --fields summary,status --json`
  with a key of yours, and look for `fields.summary`, `fields.status.name` and
  `fields.status.statusCategory.key`. Any status in Jira's "done" category shows
  as `Done` and counts as closed. The key is looked up on the site `acli` is
  logged in to, so use this entry with one site only.
- For a GitHub or GitLab server of your own, put its address in `links`.

The GitHub and GitLab entries use `{url}`, so they work only for tickets
recorded with a link; the Jira entry uses `{id}` and needs none. A ticket
without a link that its entry needs keeps the status Claude reported until you
mark it done with `r`, or ask Claude to record its link.

### When they run

Open tickets of the current project are checked when the pane opens and before
Claude lists tickets: at most 20 each time, those checked longest ago first,
four at a time, and none checked in the last five minutes. A command has 15
seconds to answer. One that takes longer, or cannot start, stops that tracker's
other checks for that refresh, and they too wait five minutes.

A check that fails leaves the ticket as it was, and its status shows its day
again; a failed login never closes a ticket. The reason is in Claude Code's
debug log. When a content command fails, the reason is shown above what the
ledger holds. An entry with a mistake is left out and the others still work;
the pane says what is wrong:

```
Tracker settings: gitlab: status needs state and closed
Tracker settings: github: unknown key "contnet"
```

An entry with a key the plugin does not know is still used, without that key, if
the rest of it is right.

### What keeps this safe

- The commands run with your own logins, so they can do what you can. Use only
  ones that read.
- Only your settings file chooses them: never a project's files, and no tool
  Claude has from this plugin can set them. But an agent you allow to edit
  files in your home folder could edit this one. Your agent's permission
  settings guard against that; the ledger does not.
- Keep the settings file outside your projects. In one, whoever can change the
  project could change your commands.
- They run in your home folder, not the project, and without a shell, so
  pipes, `~` and variables do not work in them. The repository must therefore
  come from the ticket.
- **Never put `{id}` or `{url}` in a shell's command text.** The agent supplies
  them, and the shell would run what they hold as code. The plugin refuses
  such an entry. When you need a pipe, pass the value as an argument after the
  text, where it stays text, and use it as `"$1"`:

  ```json
  ["sh", "-c", "tool view \"$1\" | jq '{state: .fields.status.name}'", "sh", "{url}"]
  ```

  On Windows, neither may come after `cmd`, `powershell`, `pwsh`, `wsl`, or a
  `.cmd` or `.bat` file at all: they may read all that follows them as code.

  The same goes for any program that runs its argument as code, such as
  `python -c`; the plugin does not check for those.
- **Prefer `{url}` to `{id}`.** Both are supplied by the agent, but a link is
  used only when it is under an address in `links`, and nothing limits an ID
  that way. An ID that starts with `-` or `@`, or holds a space or `://`, is
  refused. Give `{id}` an argument to itself; do not put it inside a path or an
  address, where an ID such as `../other` would lead elsewhere.
- An address in `links` takes in whatever is beneath it by whole path segments:
  `https://github.com/acme` allows `/acme/app/issues/1` and not `/acme-other`.
  One with a query (`?…`) allows only links with the same path whose query
  begins with the same fields in the same order: `?project=A` allows
  `?project=A&id=1`, not `?project=AB` or `?id=1&project=A`.

## In any terminal

The ledger can be shown outside Claude Code too, in any terminal: beside your work in
Zed or VS Code, or in a window of its own. Run this in Claude Code:

```
/ledger-terminal
```

It puts the program that shows it at `~/.claude/ledger-pane/bin/`, and answers with the
line that starts it on your computer, and one that gives it the short name `ledger`.
Paste them into a terminal. Your answers there reach the chat that asked, as from the
pane. When that chat is closed the view says so, and `g` gives the question to one that is open. `o` opens a file that a question names in your editor. [What the view does](../../../ledger-pane/README.md#see-it-in-a-terminal)

- **The path stays the same**, so you can use it in your shell's profile or an editor's
  settings. The plugin brings the program there up to date when a session starts. A view
  that is open goes on with the old one until you start it again.
- **Nothing is put there until you run the command**, and the plugin never changes your
  `PATH` or your shell's profile. It adds only this folder, whose `ledger-pane` program
  is the plugin's to replace.
- **On Windows**, to have the short name in every new PowerShell window, open your profile
  with these two lines, add the line that begins with `Set-Alias`, and save:

  ```powershell
  if (!(Test-Path $PROFILE)) { New-Item $PROFILE -Force }
  notepad $PROFILE
  ```

  If a new window then says that running scripts is disabled, Windows does not let your
  profile run. `Set-ExecutionPolicy -Scope CurrentUser RemoteSigned` allows it, along with
  every other script of your own.

## Let Claude help you set it up

The ledger needs no settings for decisions and beads. For tickets of another tracker, and to have the view as you like it, paste
this into a Claude session in your project:

```text
Help me set up the ledger-pane plugin for this project and for me. Change nothing until I say yes to the exact text.

First find out, without asking me:
- Read the plugin's README.md, in the newest version's folder under
  ~/.claude/plugins/cache/*/ledger-pane/, above all "Asking your trackers" with "What keeps this safe".
  Suggest only settings that are named there.
- Look at this project: where its tickets are, by its remote, its documents and its commit messages; whether it uses
  beads; and whether it works with others.
- See which command-line tools for trackers are installed, such as gh, glab, acli and jq, and whether each is logged
  in. Only look: do not log in, and print no token.
- Read ~/.claude/ledger-pane/trackers.json and ~/.claude/ledger-pane/view.toml, if they are there, and list the
  ledger's open tickets of this project with its tool query_ledger.
- See which terminal I use, how wide its windows are likely to be, and which editors are installed.

Then tell me in a few lines what you found, and ask me only what you cannot know, such as:
- which trackers I want kept up to date, and whether any of them is a server of our own;
- whether I read the ledger in the pane, in a terminal, or both;
- how long I want to see what is settled;
- with which program I want each kind of file opened that a question names.

Then go through what matters here, one at a time, the most useful first, and leave out the rest. For each say in plain
words what it changes for me, what it costs or risks, and what you recommend. Say so where the default is right.

For a tracker:
- Take the README's example if there is one. Prefer {url} to {id}, and keep the addresses in "links" as narrow as my
  work allows. Use only commands that read. Never put {id} or {url} into the text of a shell command.
- Show me the command with one real ticket of mine, and run it once I say yes. Compare the fields it prints with the
  entry: which one holds the state, and which states mean closed. Do not guess these.
- The commands run with my logins. Say what they could do at worst.

At the end show me the exact text of each file: ~/.claude/ledger-pane/trackers.json for the trackers, and
~/.claude/ledger-pane/view.toml for the view's colors, its layout and the editors under [open]. Write them only after my
yes, and keep what is in them already. The days a settled item is kept, and the pane's background, are the plugin's
options, which I set in /plugin.

When all is in place, have me open the pane, and tell me of every line that begins with "Tracker settings:". Then propose
two or three lines for CLAUDE.md: which tracker's tickets to record, with their links, and that open questions go into
the ledger. Say too how I put a question down for you there, with l and n, and when you get it. The lines too are written only after my yes.
```

It reads your project and asks a few questions. It costs what any such chat costs. A
[text for all plugins together](../README.md#let-claude-help-you-set-them-up) is there too.

## Where it keeps things

One SQLite database, `~/.claude/ledger-pane/ledger.db`, shared by every session
on the machine, so parallel sessions see each other's items. An open pane shows
what another session changes within a few seconds. If you have the `sqlite3`
command-line shell, which macOS ships, you can query it yourself:

```bash
sqlite3 -header -column ~/.claude/ledger-pane/ledger.db "
  SELECT t.name AS topic, s.id AS session, i.kind, i.tracker, i.id, i.status, i.title
  FROM items i JOIN sessions s ON s.project = i.project AND s.id = i.ledger_session
  LEFT JOIN topics t ON t.project = s.project AND t.id = s.topic
  WHERE i.settled_at IS NULL"
```

Settled items, and sessions and projects left empty, are pruned after
`retention_days` (default 30); open items and topics are never pruned. The
ledger is a working list, not a record: a decision worth keeping is promoted to
`bd`, and clearing a tier or a settled item deletes the ledger's rows from the
database; tickets in their trackers are untouched.

## Going back to 2.5.1

Version 3 changes nothing in the database, so nothing in it is lost, and the two can
use it side by side. 2.5.1 needs the `sqlite3` command-line shell and does not
work on Windows. Install it from a checkout of its commit, and keep the folder, as
Claude Code reads the plugin from there:

```bash
claude plugin uninstall ledger-pane@richatavail
claude plugin marketplace remove richatavail
git clone https://github.com/richATavail/ai-plugins-skills ledger-2.5.1
cd ledger-2.5.1
git checkout 5aa5381
claude plugin marketplace add "$(pwd)"
claude plugin install ledger-pane@plugins-skills
```

This forgets the plugin's options, so set them again, `retention_days` above all:
without it the first session deletes items settled more than 30 days ago. Install any
other plugin you use from this repository again too.

## Upgrading from 1.0.0

The first session to load version 2 upgrades the database in place and keeps
everything in it. 1.0.0 cannot open it afterward.

The plugin copies the database first, to a file beside it named for the old
database's version and the day, such as
`~/.claude/ledger-pane/ledger-v3-2026-12-21.db`. That day, the pane says where
the copy is and how long it is kept. If the copy cannot be made, the database is
not upgraded, and the pane says why; the next session tries again.

The copy is deleted when a session starts after `retention_days` have passed,
the setting for done items too (30 by default), provided the database is sound
and holds something from before the day of the copy. A new database, begun
because the old one was lost, does not, so the copies are kept. They are also
kept if you first used the ledger that day, or everything older has since been
cleared or pruned; delete them yourself then. Before you put back an older
backup of your own, move the copies elsewhere.
You can delete it yourself sooner. Until it is gone, items you clear from the
ledger are still in the copy.

Version 2.0.0 made no copy. If you upgraded with it, there is one only if you
made it yourself.

Reload (`/reload-plugins`) or close sessions still running 1.0.0. Until then
they go on recording decisions, but fail to record beads, with an error in
their pane, and show every ticket, beads included, as a decision. Do not act on
those rows.

### Going back to 1.0.0

Anything recorded since the upgrade is not in the copy and is lost.

1. Close every Claude Code session. Run the rest in one terminal window. Find
   the copy:

   ```bash
   ls -l ~/.claude/ledger-pane/ledger-v3-*.db
   ```

   If there are several, the one you want is usually the newest; in one day,
   `-2` was made after the first, `-3` after that. If there is none, stop: there
   is no way back. Name the one you chose, in place of this one, and check it:

   ```bash
   COPY=~/.claude/ledger-pane/ledger-v3-2026-12-21.db
   sqlite3 -readonly "$COPY" "PRAGMA user_version"
   ```

   It must print `3`. If it prints anything else, or an error, stop.
2. Remove version 2, or the next session would upgrade the copy again. This also
   forgets the plugin's options, so note any you have set. Removing the
   marketplace lets you add it from a checkout:

   ```bash
   claude plugin uninstall ledger-pane@richatavail
   claude plugin marketplace remove richatavail
   ```

3. Install 1.0.0 from a checkout of this repository at `91cd529`, the last
   commit of that version. Claude Code reads the plugin from this folder, so
   keep it:

   ```bash
   git clone https://github.com/richATavail/ai-plugins-skills ledger-1.0.0
   cd ledger-1.0.0
   git checkout 91cd529
   claude plugin marketplace add "$(pwd)"
   claude plugin install ledger-pane@plugins-skills
   ```

   If you had set `retention_days`, add it to the last command, for example
   `--config retention_days=365`. Without it, the first session goes back to 30
   days and deletes older settled items. Set `background` the same way; 1.0.0
   has no `trackers_file`.
   Install any other plugin you use from this repository again too.
   [`../README.md`](../README.md#developing-from-a-checkout) has more on
   working from a checkout.
4. Before you start a session, save the ledger as it is now, then restore the
   copy. Use `.restore` rather than copying the file over: SQLite may have left
   recent changes in `ledger.db-wal` beside it, which would be applied to the
   copied file.

   ```bash
   test -s "$COPY" &&
     sqlite3 ~/.claude/ledger-pane/ledger.db "VACUUM INTO '$HOME/ledger-before-going-back.db'" &&
     sqlite3 ~/.claude/ledger-pane/ledger.db ".restore '$COPY'"
   ```

   Each part runs only if the one before it worked, so a mistyped name restores
   nothing. If it says the output file already exists, you saved a ledger there
   before: rename that file and try again. It is yours to delete.
