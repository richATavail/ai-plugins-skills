# ledger-pane: plan

## Preface

This is the plan for `ledger-pane`, a Claude Code plugin that keeps the
tickets and decisions a session produces in a pane beside the chat,
organized as all projects → project → topic → session. It is written to
be read cold: §1 says what the plugin is, §2 defines the tiers and every
identity rule, §3 to §7 are the behavior, §8 is storage, §9 the seam for
other trackers and the commands that reach them, §10 the structure, §11
how it is checked, §12 the repository work that came first, §13 what was
settled by trial, §14 the roadmap, §15 the change log.

This document is authoritative for what the plugin is. The work that
builds it is tracked as beads in this repository's `ps` database; a bead
whose premise disagrees with this document is wrong, and the document is
edited first when the direction changes.

## 1. Introduction

**What it is.** A user-level plugin that draws one pane listing the
outstanding items of the session's work: decisions waiting on the person,
and beads created or touched in it. Items are filed under a ledger
session, ledger sessions under a topic the person chooses, and topics
under the project. The person browses any tier, resolves, drops and
promotes items, and clears whole tiers; Claude records items as they come
up and settles them one at a time.

**The problem.** A long session raises decisions and creates beads in
prose and tool output. Finding the ones still open means scrolling the
transcript, and they are lost entirely when the session ends or compacts.
Across many sessions in one project the list grows past usefulness unless
related sessions can be kept together and finished work cleared away.

**What it is not.**

- A record. The ledger is a working list. A decision worth keeping is
  promoted to `bd` (§5.4), where it is reviewable.
- A tracker. Tickets track work; the ledger only makes the ones a session
  created or recorded discoverable. It never creates, changes or closes a
  ticket in its tracker, except for the bead made by the person's explicit
  promotion of a decision.
- A planner. A topic is an organizing label for sessions, not an epic,
  milestone or scope; it has no status of its own beyond being archived.

**Questions it answers.**

- What is still open from the sessions I ran on this feature?
- Which tickets did last Tuesday's session create, and what does each say?
- Which projects have decisions waiting on me?
- Which of my sessions in this project have nothing left open?

## 2. The tiers

| Tier | What it is | Created by | Holds |
|---|---|---|---|
| All projects | Every project in the database | (implicit) | Projects |
| Project | A repository, or a folder outside one | The first session used in it | Topics, and the sessions in no topic |
| Topic | A flat, named group of sessions the person chooses: a feature, a subsystem, anything | The person | Ledger sessions |
| Ledger session | Where captured items are written | The plugin, for a Claude Code session that has none | Items |
| Item | A decision or a ticket | Capture (§4) | |

Topics do not nest. A ledger session belongs to at most one topic; one in
no topic is listed under the project's **Unsorted** group, which is not a
topic and has no row of its own.

### 2.1 Identity rules

All identity rules are collected here; the rest of the document refers
to them.

- **Project**: the root of the repository that `$.session.root()` is in,
  which for a worktree is the main checkout's, so every worktree of a
  repository shares one ledger (§6.1 says how it is found). Outside a repository it is `$.session.root()`. The
  origin URL is kept alongside so a moved checkout can later be
  re-linked.
- **Topic**: `T-` and four Crockford base32 characters, unique within the
  project. Its name is unique within the project, compared without
  regard to case.
- **Ledger session**: `S-` and four base32 characters, unique within the
  project.
- **Claude Code session**: the ID `$.session.id()` returns. Each one is
  linked to exactly one ledger session; one ledger session may be linked
  to many Claude Code sessions (§6.3).
- **Decision**: `D-` and four base32 characters, unique within the
  project, so IDs from different sessions never collide and Claude and
  the person can both name one.
- **Ticket**: an issue in some tracker, named by the tracker's lowercase
  name and the ID it has there. The tracker is part of its identity, since
  two trackers may both have a `PROJ-41`. A **bead** is a ticket whose
  tracker is `bd`. A ticket is tracked at most once per project, in the
  ledger session that first captured it.
- **Item key**: (project, tracker, item ID), the tracker empty for a
  decision, which only the ledger holds. Moving a ledger session between
  topics changes no item key, since items name their ledger session and
  not their topic.

Every short ID draws four random base32 characters and draws again when
the primary key refuses it.

## 3. What it tracks

Every item belongs to one ledger session and is one of two kinds.

| Kind | Statuses | Where its truth lives |
|---|---|---|
| `decision` | `open`, `resolved`, `dropped` | The ledger |
| `ticket` | the tracker's own word, cached, or empty when none was reported; or `gone`, the ledger's own, for a bead `bd` no longer finds | Its tracker; the ledger holds its tracker and ID, an optional link, and a cached title and status |

A decision carries a title, the options offered (if any), the resolution
(once resolved), where it was captured (§4), and the Claude Code session
that raised it.

A ticket also carries when its status was last reported, and when its
tracker was last asked, whether or not it answered. Beads are captured
from the shell (§4.1); a ticket of any other tracker is recorded by Claude
(§4.5), so its status is only as good as the day it was reported, which the
pane and `query_ledger` say beside it: `In Progress, as of Dec 21`; a
command the person configures (§9.1) can keep it fresh, and then no day is
shown. A
bead's never carries a date, since `bd` is asked at every refresh. A ticket
is named by its tracker and ID, `jira PROJ-41`, and a bead by its ID alone.

An item is **outstanding** until it is **settled**, which its settled time
records: a decision once it is resolved or dropped, a ticket once its
tracker counts it as closed. Each tracker has its own words for that, so
whoever reports a status says whether it is an open one; for `bd`, every
status is but `closed`, and `gone` is not. A ledger session is
**finished** when it has items and none is outstanding; a finished
session is hidden from its topic's view (§5.2) but keeps its rows until it
is cleared or pruned.

A bead's title and status are refreshed from `bd list --json --all
--include-ephemeral --limit 0 --id <ids>`, run in the project root, when the
pane opens, after each `bd` command the hook sees, and before `query_ledger`
answers for beads (§4.4). `--all` keeps closed beads, `--include-ephemeral`
the ephemeral ones `bd list` otherwise hides, and `--limit 0` lifts the
default limit of 50, which caps `--id` too (§13). When `bd` does not answer
(it is missing, fails or outlasts its 15-second timeout), the pane says so
in a line beneath the counts, since every bead status it shows may then be
stale, and the next refresh that succeeds takes the line away; nothing is
marked `gone` on a failure.

An older `bd`, such as 1.2.2, does not know `--include-ephemeral`. It is asked
again without it, and then with one `bd show <ids> --json` for the beads its list
left out, since an ephemeral one is not gone.

### 3.3 Threads: questions for the agent

A question goes the other way: the person puts it down for the agent, to be answered when it
suits the work, and finds it again outside the transcript. It is in a topic and not in a
ledger session, since whichever chat works there may answer it.

It waits while the person said something that has no answer yet. An answer covers what the
agent had been given; words the person wrote meanwhile go on waiting, and are given to it
with the answer's result. One that became a bead waits no more until the person writes
again. The agent answers or asks back with `answer_question`, and cannot close a question;
an answer is no approval of anything.

The person finds them apart from what waits on them: in the terminal view on a tab,
**Threads**, and in the pane behind `l`. A question with all that was said on it is a thread. The same keys work in both: `n` puts one down, `a` writes
more, `c` closes, `!` marks it urgent or takes that back, and `p` makes a bead of it with `bd`
after a yes, once. The bead is tracked in the newest ledger session of the question's topic. A new
question that begins with an exclamation mark is urgent from the start. In a project's view in the
pane `n` still makes a topic, and `l` comes first there.

An answer is new until the person opens the question, and opening counts only the words that were
shown: an answer that comes at that moment stays new. One that has waited for more than a day is
marked.

A question goes in the topic the person is at. In the terminal view's list of a project, where the
first row is selected by itself, it goes in the topic of the open chats when that is one other
topic, and Tab in the field changes it. Each question says who gets it.

**The plan's row.** foreman tells the ledger which row of a plan has the bead of a question, through the ledger's own code,
and takes it away again when the plan has it no longer. The ledger keeps the text and calls nobody. In foreman's tab of the
ledger Enter on an open question leads to that row, and `n` on foreman's board begins a question that says what was selected.

**When the agent gets them.** Nothing is sent when one is put down.

- An urgent one goes to the agent at the next look, two seconds at most, in the middle of a turn too
  (`$.prompt.submit` with `wait: false`). One that is marked urgent after it was told goes again.
- The rest go along with the next message the chat gets, whoever sent it: as context of that
  prompt (`prompt.submit`), with the word that they are no part of it and come after it. A slash
  command brings none. Where no message comes, they go in one prompt once the chat has been idle
  for two minutes. Neither waits for the chat's agents: one that has handed in may hang on a
  command for hours, and would hold everything back. Where foreman has a landing to tell its session of, it adds them to that message
  (the program's `telling.rs`).
- Each is given with the name of its topic.
- A chat that looks one up (`query_ledger`) counts as told only where it would be given it. Another
  is told for whom it waits, and it goes on waiting for that one.
- Each is told once: whoever is first notes the chat and how much was said, in one step. It is told
  again when the person writes more, when the chat was compacted since, or when the chat that had it
  is no longer open.
- A chat that was told of a thread and still has that gets only the messages that are new, with the
  word that `query_ledger` gives all of it. Any other gets the whole thread. For this a chat's sign
  says since when it still has all it was told: its beginning, or its last compaction. What was said
  before that counts as lost.
- Of several open chats one gets a question: one in its very topic before others, for a question in
  no topic any of the project; then one that has had agents work for it, as it coordinates; then the
  one used last. A chat that nobody has used yet gets none. For this a chat's sign (§5.6) also says
  its topic, when its last turn began, whether agents worked for it, and whether a turn is running,
  by which the terminal view says whose turn it is.
- A chat in the background gets none until the person has come to it: they edited its prompt box
  (`prompt.edit`), recalled an entry of its history (`prompt.change`, §13), wrote from the phone or from Slack, attached an app, or answered in its pane or a
  dialog of Claude's, also in their own words or by asking for other questions (not one that ran out of time). A worker that another chat or a program
  started is in the same topic, has had agents and is used last, so it would come first,
  and nobody reads what it says. Known by `CLAUDE_JOB_DIR` (§13), not by who started it, so it holds for
  any such session, and without foreman. Its sign says `attended: false`, and `used: null` too, by which
  plugins and programs from before pass it over. It keeps no thread that it was told: that goes, whole, to
  a chat that the person uses, though the worker is open. One written to it alone waits. Nor is it told that
  one is its own: `query_ledger` leaves those that wait out of a list of everything, and in a list of questions alone or by ID
  says for whom they wait; `answer_question` writes nothing, and has it name the question in its report. After a
  `/reload-plugins` its last sign says whether the person had come; the sign of an older plugin does not,
  and counts as no. As `used` says nothing there, the sign has the time of the last turn in `lastTurn` too,
  for this chat alone: without it a chat forgot that it had turns and what it was told, and once the person
  typed there it was given nothing at a pause. The terminal view says of a chat without a turn that a question
  comes with its next message.
  Whoever types `/clear` or resumes another chat there is there, so a process that they came to stays theirs until it
  ends; started anew, it is unattended until they come again, also under the same ID. foreman tells a worker more by stopping it
  and starting it anew, where the sign of the earlier process may still lie and say that they had come, and the text it is
  started with would count as theirs. So the sign names the process that wrote it in `process` (§13), and that they had come is taken
  over only where that is this very one; where either is not known, they have not. The rest of the sign holds for the chat and
  is taken over as it is.
  An app that stays attached is not attached anew when the
  plugin is loaded again, so the surfaces are asked for then: any but the terminal, which a session in the background has
  too, shows the person. The sign says that they came at once and not at the next look: a reload before that forgot it.
  After a `/clear` or a resume the first key under the new ID has the new chat's sign say so. As the plugin loads,
  the old sign is read before the ledger is open, and none is written until it is, so a key pressed meanwhile undoes nothing of it.
  Where `answer_question` is refused, a question that counts as told to this chat, under this ID or an earlier one, waits again, and is
  given to it once the person comes; one told to another chat is left to that. Where the ledger cannot be read then or written, the
  plugin keeps in mind that the chat has lost it, until it is loaded again.
  The program that gives questions for foreman (`telling.rs`) knows a chat by its sign alone, and gives one without a
  current sign nothing: it may be a worker that began a moment ago. The chat gets them from the plugin, at its next message
  or pause. Only where no chat ever signed, so where there is no folder of signs, does it give them without one: with
  foreman alone nobody else would. Where the plugin ran once and is gone, the folder stays, and foreman gives none.
  Answers to decisions,
  the reminder of those left open and the notifications go by the chat that asked, and so do reach a
  worker: nobody else could act on them. When it is closed they wait for it, or go to another by `g` (§5.6).
- A turn that the plugin began only to have a notification sent (§4.3) is no use of the chat, and leaves the time of
  its last turn as it was: else the person's next question would go to the chat they left.
- While nobody has come to a chat in the background, no prompt there is the person's: none is recorded as their answer or
  reply to a decision, nor calls off a notification. What a worker is started with has the origin of typed text
  (§13), so a task that began like `D-7KQ2: 1` was an approval that nobody gave. What they type there shows in
  the prompt box first, a recalled entry of the history raises `prompt.change` with the origin `history`, which only a
  person does, and a message from the phone or from Slack has them come, so those count, the first too. Dictation and an
  accepted completion have the origin `engine`, as has a prefill, which may be a program's text: they do not show the
  person, so what is dictated there counts only once they pressed a key.
- What a script or an agent starts `claude -p` or an SDK session with is not the person's either, in any chat. Its origin
  is `sdk`, which what the person writes in an editor has too. So it counts only where somebody is at the chat: one
  started under a terminal, with an app or editor attached, from when it is, or run through the adapter that Zed uses
  (§6.1). A message from the phone or from Slack is the person's by itself, in a session with nothing attached too, and
  does not make theirs what a program sends there after it.
- One that the person wrote to a certain chat goes to that one alone, whatever topic either is in.
  Only foreman's view puts such a thread down, where the person has it show the work of one chat. While
  that chat is closed it waits, as the chat may be opened again; the person can have it go by its topic
  (`g` in the program's view), and foreman passes it on with the chat's work. One that a chat was
  given already stays with that one while it is open, though it is another's by then: both would
  answer it else. What the person adds after that goes to the one that has the work. After a `/clear`
  and under a new ID it follows its chat as answers do (§5.6). A plugin from before
  schema 8 does not know of any of this and gives it by the topic; the view warns of an open chat
  that has one, by a sign that does not say whether it works.
- What Claude Code does not take waits for the end of the next turn, as an answer does. Where a
  message that was to bring one is not taken, it waits again.

The prompt says that a question is no approval and no order. It goes in as the plugin's, not as the
person's own words.

## 4. How items are captured

Items are written to the ledger session linked to the Claude Code
session that captured them. Every capture hook passes the call on
unconditionally, as it came but for the two fields of §4.2, and swallows
its own failures into the debug log: a broken ledger must never block,
alter or fail a tool call.

### 4.1 Beads, from the shell

A `tool.call` hook on `Bash`, and on `PowerShell`, which Claude has as well on
Windows, reacts to commands that run `bd create`,
`bd q`, `bd update`, `bd close` or `bd reopen`, in the main loop and in
every subagent's (each call carries the loop's `agentId`). It awaits the
result and reads IDs from the command's output, never its arguments: `bd`
accepts an unambiguous ID prefix (`bd update probe-1` updates
`probe-1z1`), so an argument may not be the ID. The command counts at the
start or after a separator, with or without variables set for it
(`PATH="…:$PATH" bd create`), after `do`, `then` or `else`, and after an
opening brace, as in a function (`mk() { bd create …; }`).

- `create` / `q`: the new ID, from whichever of the three forms `bd`
  printed: `✓ Created issue: <id> — <title>` (the default), the bare ID
  alone on the output (`bd q`, `--silent`), or the `id` field of the
  object `--json` prints. A child bead's ID is dotted (`ws-weet.13`).
  Adds a ticket whose tracker is `bd`.
- `update` / `close` / `reopen`: every ID of the project's prefix
  (`bd config get issue_prefix`) the output names (`✓ Updated issue:`,
  `✓ Closed`, `↻ Reopened`); those already tracked are refreshed from
  `bd`, the rest ignored.

Beads the session did not create are not added. A remote workflow agent
has no local loop, so its calls are not seen; a parallel session in the
same project captures its own, and they reach this one through the
shared database (§8.4).

`bd list --json --id` answers with an array of the IDs it found and
leaves out the ones it did not (`[]` when it found none), so a refresh
that names a bead deleted since is not an error: the missing bead is
marked `gone`.

### 4.2 Decisions, from the question dialog

A `tool.call` hook on `AskUserQuestion` awaits the result. Each question
answered becomes a `resolved` decision whose resolution is the option
picked (or the "Other" text). A question dismissed unanswered becomes an
`open` decision. The topic question (§6.2) is the one exception: it is
recognized by its header and text, acted on, and never recorded as a
decision.

**What the person writes in place of picking** comes as the result's
`response`, apart from `answers`, from some of Claude Code's dialogs (§13). It
is on the whole dialog and may ask something back, so it is not taken for a
decision: each question left unanswered is recorded `open`, with the words as a
reply of the person's (§5.6), in one transaction. Claude has read them as the
dialog's result, so they are not sent to it. But it knows neither the decision's
ID nor that it is open, so once the turn has ended it gets the reminder of §5.6,
unless the decision is settled by then. Where every question was answered as
well, the words go into each resolution: `SQLite (also wrote: only for now)`.
Words that may be about the topic question are left out: where that is the only
one unanswered they stay out of the ledger, since they may ask something back
and a topic made of them would be a guess, and Claude has read them.

**What the person types beside a question** comes as its `notes` in the result's
`annotations`. It is about that question alone: with an answer it goes into the
resolution, `SQLite (also wrote: only until March)`, and without one it stands
with the open question as the words above do. Where there are words on the whole
dialog too, the note comes first and each is kept apart. A note on the topic
question is not kept.

**Where the dialog ran out of time,** neither is read. They were never sent, and
in the ledger they would be the person's answer, by which others may act.

**A call that Claude Code refuses as malformed** is not recorded: it is checked
before a dialog is shown, and Claude sends it again. Its result is an error whose
text begins with `InputValidationError`. A dialog left with Esc gives an error
too, in other words, and its questions are recorded `open`.

The tool's input has the fields `answers` and `annotations` as well, meant
for the dialog to fill. Claude can fill them in itself, and with some hooks
of the person's Claude Code then shows no dialog and returns them as the
result (§13). The result does not say whose they are, so the hook leaves
both out of the call before it goes on, also while the ledger cannot be
opened. It changes nothing else in a call, and one without either goes on as
it is. Comparing the result with what Claude filled in would
not do: the person may pick the same. An answer that another hook or a
program gives of its own counts as the person's, since it may have asked
them in a window of its own.

### 4.3 Decisions, from Claude

Claude records decisions with the `record_decision` tool:

| Action | Input | Effect |
|---|---|---|
| `open` | `title`, optional `options` | Adds an `open` decision to this session's ledger session; returns its ID and, mostly, a request to notify the person (below) |
| `edit` | `id`, `title` and/or `options`, optional `project` | Changes an `open` decision's wording in place, keeping its ID; `options` replaces the list whole |
| `resolve` | `id`, `resolution`, optional `project` | Marks it `resolved` |
| `drop` | `id`, optional `reason`, optional `project` | Marks it `dropped` |

`edit` exists so a decision sharpened in conversation keeps its ID rather
than being dropped and reopened. It is refused for a settled decision, a
missing one, or an edit that changes nothing. It writes an `edited` event
(actor `agent`) whose detail is the previous wording as JSON
(`{"title": …, "options": […]}`), and the decision's detail in the pane
reads `Edited, <day>`. An answer sent from the pane (§5.6) before
the latest edit is superseded by it: the pane's `awaiting Claude` line shows
only an answer sent after it. The answer reached Claude as a prompt before
it could edit, so the edit is Claude acting on it, and refusing an edit
while an answer waits would forbid editing for good, since that answer
stays attached until the decision is settled. The person has no key to
edit a decision.

`edit`, `resolve` and `drop` accept any decision of the project, so Claude can
settle an item raised in another session of the topic. With `project`
they settle a decision of another project, named as the pane names it
(the root's last folder) or by its root; a name two projects share is
refused, naming both roots. This is how Claude settles a decision the
person answered from another project's tier (§5.6). Claude has no
action that clears, moves or attaches anything; those are the person's
(§6).

A decision is settled once. `resolve` and `drop` apply only to an open
decision, checked in the transaction that writes, so of two agents, or an
agent and the person, settling one at the same moment, the first is kept and
the other is refused with what stands:

```
D-7KQ2 is already resolved: SQLite. Only the person can reopen it, with o in the pane.
```

The person settles the question they read. When it was reworded since, or
since they pressed `r` and began to type, neither `r` nor `d` settles it, and a
toast says `D-7KQ2 was reworded since you read it, so nothing was changed. Look at
it again.` The resolution's field stays, with what was written, and is held to the
new wording when entered again, as a reply to another agent's decision is (§5.6).

Nothing is logged for a refused one. Claude therefore cannot correct a
resolution it has recorded, its own included; the person reopens the
decision first (§5.4). A session still running a version before 2.2.0 does not
check, and can replace an outcome until it is reloaded. A trigger in the
database could refuse it, but would change the schema for the sake of a short
transition.

It has no action that lists; reading is `query_ledger`'s (§4.4), and a call
that asks it to list is refused with that tool's name.

A `prompt.compose` hook adds one short section to the system prompt:
open a decision when asking the person to choose something not asked
through the question dialog, edit it rather than drop and reopen it when
the question changes, and resolve it when they answer. The topic
question is asked for through the prompt instead (§6.2), since it is
wanted once, not in every system prompt. The section also names
`query_ledger` as the way to see what the ledger holds, and
`record_ticket` (§4.5) for tickets of trackers other than `bd`.

**Telling the person.** Whoever is away is told on their phone that a decision
waits, by Claude Code's own notification, the tool `PushNotification`. Claude
sends it, in up to three steps:

1. **Asked as it records.** What `open` returns goes on with a request to call
   that tool once, with the message to send. Claude is not asked where
   notifications are off, in a session that nobody can be at, as `claude -p` runs one,
   where Claude Code answered last that none can be sent, as with the setting off,
   for a decision that an agent recorded, while it is sending one, while a prompt of
   step 3 has yet to enter, or within ten minutes of the last. A session in the
   background (`claude --bg`) is asked, and woken, like any other: its decisions wait
   for the person too.
   Whether they are off is asked for a limited time, so recording is never held up.
2. **The plugin looks a minute later.** A `tool.call` hook sees what Claude sent,
   and changes nothing of it. Where Claude sent none and the decision still waits,
   the plugin calls the tool itself, since the answer shows whether the person is at the
   terminal. While they are, it tries again each minute. Where nothing can send one,
   it is let go, and Claude is not asked for the next, as its tries cost. The plugin's own goes on and costs Claude
   nothing: once one gets through, Claude is woken, and is asked again from then on. A call that was refused, as by a
   rule, says nothing of the next.
3. **Woken, once.** Else the plugin submits a prompt that asks for it, which enters a
   running turn. It cannot be taken back, and Claude may have followed the first
   request before it reads this one, so it names the decisions and says that nothing
   is to be done if they were told of. What Claude does not send then is let go,
   also where the person had come back in between. The prompt may have to wait for a
   long tool call. Until it enters no other is submitted, since Claude would read both
   together, and the ten minutes begin as it enters. One that is dropped, or not in
   20 seconds after the turn ended, holds the next back no longer.

A message of the person's calls off what is not sent yet, and so does `/clear` or a resume
of another conversation, which knows nothing of the decision; the steps of the old one say
so. A reload of the plugin is not that. Where no notification goes out because it was called
off, or Claude could not be woken, no ten minutes begin, unless the prompt enters all the
same. Where Claude sent one while the plugin tried, the decisions left over wait ten minutes
from then.
`/ledger notifications` shows the steps of the last ones.

The plugin's own call does not do in place of Claude's: Claude Code answers that
it was sent, and it does not reach the phone. The cause is not known.

### 4.4 Reading the ledger back, for Claude

`query_ledger` lists tickets and decisions together, so an agent can pick up a
topic's state after compaction or in a new session. Every input is optional,
and a value not offered is refused rather than defaulted, since the answer
would pass for the one asked for.

| Input | Values | Default |
|---|---|---|
| `kind` | `ticket`, `bead` (the tickets of `bd`), `decision`, `all` | `all` |
| `status` | `open`, `closed`, `all` | `open` |
| `scope` | `session`, `topic`, `project` | `topic` |
| `topic` | a topic's name or `T-` ID, in this project | the session's topic |
| `limit` | a whole number, 1 or more: how many closed items to list | 50 |
| `id` | a decision's or ticket's ID, in this project, given alone: what the ledger holds of it | none |

`open` is outstanding and `closed` is settled, as §3 defines them. `topic`
matches an ID first, then a name without regard to case, archived topics
included; an unknown one is refused with the active topics' names, since an
empty answer would read as nothing being open. `topic` with another `scope`
is refused. A session in no topic is answered for itself alone.

```
Topic "ledger tiers": 1 open, 2 closed
D-7KQ2  decision  open  Which store? (answered in the pane: SQLite; not yet settled)
D-M41C  decision  resolved  Keep the flat layout? [S-3PZ8]
jira PROJ-41  ticket  closed  Fix login (Done, as of Dec 21)
ws-k2  bead  closed  Add the schema
```

A bead's line gives `bd`'s status. Any other ticket's gives `open` or
`closed`, since its tracker's word need not say which, and then that word
with the day it was reported, or nothing when none was.

A list is an index, not the items' contents: it goes into the agent's
context, and a topic can hold hundreds of items. Each item is one line,
whatever line breaks its title holds, and names its ledger session when that
is not this one. Open items come first and are all listed, newest first.
Closed ones follow, the last closed first, up to `limit`; the heading counts
them all and says when some are left out. Within each group decisions precede
tickets. The heading counts only the statuses asked for, and says
`(tickets only)`, `(beads only)` or `(decisions only)` when one kind was.

An answer sent from the pane (§5.6) that Claude has not settled is on the
decision's line, cut to 80 characters: the decision is still open, and an
agent that saw only that would ask again. One to a decision another agent raised
reads `(answered in the pane: SQLite; awaiting the agent that raised it)`.

`id` gives everything the ledger holds of one decision:

```
D-7KQ2  decision  open  Which store?
Options:
- SQLite
- plugin store
Answered in the pane, Dec 5, not yet settled: SQLite
Raised in S-3PZ8 "Oct 22", Oct 22
```

A settled one gives its outcome (`Resolved: SQLite`), and either says when
it was last edited and what bead it was promoted to. A ticket's ID, alone
or as a list prints it (`jira PROJ-41`), gives its line, its link and the
ledger session it is in; when several trackers have the ID, each one's in
turn. A tracked bead's ID is refused with the
`bd show` command that opens it, since the ledger holds only its title and
status; where another tracker shares the ID, that sentence stands in the
bead's place among the answers. One that `bd` had no longer when last asked
(`gone`) is not sent there: its line, that `bd` did not have it, and the
ledger session it was recorded in are given instead.

When a list may hold tickets, the project's are refreshed first, from `bd`
(§3) and by the person's commands (§9.2), once the query is known to be
answerable: a refusal, such as of an unknown topic, does not wait for either.
A list of beads alone waits for `bd` alone.
If `bd` fails the answer comes from the cache, its last line warning that
bead statuses may be stale and why. If the database cannot be read the call
is refused: the pane may go on drawing the ledger as last read, with the
error beside it, but Claude would take it for the present one.

It is read-only: the one thing it writes about an item is the refreshed
title and status of a ticket, and, as any first use does, it links a session
not yet linked (§6.1). Other projects, and Unsorted by name, are out of its
reach.

### 4.5 Tickets, from Claude

`record_ticket` records a ticket of any tracker, or updates one already
there. Nothing is read from the shell for a tracker other than `bd`, so a
ticket Claude does not record is not in the ledger.

| Input | Required | Meaning |
|---|---|---|
| `tracker` | yes | The tracker's name, kept in lowercase: letters, digits, `-` and `_` |
| `id` | yes | The ticket's ID there. Refused when it starts with `-` or holds a space, control character or invisible formatting character, since it may become a command's argument |
| `title` | when new | Kept on one line, control characters removed |
| `url` | no | Where the tracker shows it; an `https` address with a host, nothing before an `@` there, and no character the ID may not hold |
| `status` | no | The tracker's own word, cleaned as the title is |
| `is_open` | no | Whether it is outstanding; true when new and not given |

- A ticket not yet tracked is filed in this session's ledger session.
- For one already tracked, only the fields given change, and it stays in
  its ledger session. A `status` is dated now. `is_open` without one is
  dated only where no status is on record: a new day beside an old word
  would say the word was heard then. `title` and `url` date nothing. A
  call that gives nothing to change is refused.
- A bead may be recorded too, such as one another session created. Its title
  and status are what `bd` says, whatever was given, and only a `url` is
  kept from the call. A bead `bd` does not find is refused, as is any when
  `bd` does not answer.
- The tool's description and the system prompt say that a ticket which already
  exists can be added, a bead too, and that it lands in this session and so in
  its topic. Told only of the ones it creates, and that topics are the
  person's, Claude answers that it cannot add one. The answer to a call says
  which topic a new ticket is in, or that its session is in none, and where one
  is that another session holds, which only the person can move.

A change is logged with the actor who made it, under the action that fits:
`resolved` or `reopened` when it settles the ticket or makes it outstanding
again, `refreshed` for a status alone, `edited` for a title or link. A
change by the person that leaves the standing as it was, such as marking
done a ticket another session just did, is not logged: there is nothing to
tell. When another session tracks the same ticket first, what this call gave
updates that one, and the answer says so.
Nothing is ever written to the tracker.

## 5. The pane

`/ledger` opens and closes the pane. It does not open unasked.

Its background is the surface's own (`opaque`, the default) or
`transparent`, which paints nothing so the terminal's shows through. The
`background` option sets which; `/ledger-background` switches it for the
session, repainting an open pane in place, and does not write the option.
A change to the option loads the plugin again, which puts the option's
value back in force.

### 5.1 Navigation

The pane shows one tier at a time, with a breadcrumb at the top:

```
Ledger · All › plugins-skills › ledger tiers
```

It opens at the session's topic, or at the project's Unsorted group when
the session is in no topic. `u` goes up one tier. Each tier above the
one shown is a button in the breadcrumb: a click on it goes straight to
that tier, past any between. Inside a session, its topic's crumb leads
to that session's topic. The tier shown is only text. A crumb takes the
focus ring like any button and selects no row.

The selected row is the one the keys act on, and it is the row the focus
ring is on: Tab onto a row selects it, as a click does. The row is selected and
its keys drawn before the ring moves, since Claude Code keeps the ring's place by
number and the keys are above the rows: moved first, it was left on a key (§13).
Pressing the selected row acts on it: a tier row drills into that tier;
an item row expands its detail (§5.3). Were the ring and the selection
apart, a key pressed with the ring on an unselected row would find no
button of the pane's to press, and the pane would give up the keyboard
(§13).

Tab and shift+Tab move the ring between the pane's rows and keys. The
arrows scroll a pane whose content is taller than it, and move the ring
only while the content fits; the engine decides this, not the plugin
(§13).

### 5.2 What each tier shows

Counts are of outstanding items: `2 ? · 3 ●` is two open decisions and
three outstanding tickets. A session's view shows its opening prompt
(§6.1) under the counts as `▸ Opened with: I want to…`, collapsed to the
start of its first line; Enter expands it in full, wrapped, and collapses
it again. Every row is drawn whole: one wider than the pane
wraps onto the rows beneath it, and is still one row to Tab and Enter, so
a long title or session name can be read where it is listed.

| Tier | Rows | Hidden until `s` shows done |
|---|---|---|
| All projects | One row per project, with counts | Projects with nothing outstanding, into a count |
| Project | One row per active topic, with counts, then an `Unsorted` row | Archived topics, into a count; `s` shows them |
| Topic, or Unsorted | One heading per ledger session (ID, name, counts) and its outstanding items beneath it: the topic's roll-up | Finished sessions, into a count; `s` shows them with their settled items |
| Ledger session | Its outstanding items | Its settled items, into a count; `s` shows them |

At the project and all-projects tiers, `i` flattens the view to every
outstanding item beneath it, grouped by topic (and by project at the top
tier).

Within any list of items, open decisions come before tickets, newest
first. A ledger session with no items at all is not listed, except the
session's own, so a session that has captured nothing yet still has a
place to look.

Each item row shows a mark for its kind and standing, the ID, the title,
a ticket's status, and `↩` when the item was recorded by a different Claude
Code session than this one. A ticket of a tracker other than `bd` names it:

```
● ps-rff Let Claude query the ledger [in_progress]
● jira PROJ-41 Fix login [In Progress, as of Dec 21]
● azure 812 Rotate the keys
```

A bead's status is left out when it is plain `open`, and any ticket's when
none was reported. The day is that of the last report. It is left out only
when the tracker is one the ledger asks and that report is its answer to
the last ask, so a status without a day is one the ledger saw for itself.

### 5.3 Detail

Pressing a selected item row expands its detail beneath it; pressing it
again, or selecting another row, collapses it.

- A bead's detail is what `bd show <id>` prints, run in the project root
  with color off (`NO_COLOR=1`), each line trimmed and wrapped to the
  pane's width. It is fetched on each
  expand and held only while expanded. When `bd` fails, the detail says
  so and shows the cached title and status.
- Any other ticket's detail is what its tracker's content command prints
  (§9.1), fetched and held as a bead's is. Where that fails, the reason comes
  first and what the ledger holds follows; where there is no such command,
  what the ledger holds is all: its title, its link, and its last status with
  the day it was reported, a line each. One with no status reads `Open` or
  `Closed` there. Expanding a ticket never changes its status.
- A detail is drawn to 1,000 lines, and 50,000 characters of a tracker's
  text are kept; past either, a last line says it was cut and, where it is
  known, how much is left out: `… cut here: 19000 more lines`. The host draws
  nothing at all of a pane with more than 20,000 nodes, and no text past its
  first 100,000 characters, so a long ticket would otherwise take away the
  row that collapses it or the rows beneath. A session's opening prompt
  (§5.2) and a reply shown with a decision are cut in the same way.
- Text from a tracker is drawn, and given to Claude, as plain text: escape
  sequences, control characters and the characters that reorder text are
  dropped, and Unicode's line separators made line breaks, from titles,
  statuses, what commands print and why they failed, `bd`'s included.
  Whoever may write a ticket could otherwise act on the person's terminal. A
  ticket's title and status are kept to one line, so neither can pass for
  another row, and to 500 characters each when a status command gives them.
- A decision's detail is its options, its resolution or drop reason, the
  ledger session it was raised in and when, the day it was last edited, and
  the bead it was promoted to.
- An open decision's options are rows of their own, one per option,
  each a plain `Button` drawn as the question dialog draws its choices
  (`1: (a) As 3.12 says: …`), followed by a `Something else…` row, which one
  raised with no options has alone. The
  first nine options carry the digits `1`–`9` as hotkeys; a tenth and
  later are reached by Tab. Any press of an option answers the decision
  with it (§5.6): a click, Enter with the ring on it, or its digit, as the
  question dialog's choices are answered. Option rows are not selected
  first, as §5.1's rows are: a press tells the plugin nothing of how it
  was made, so a digit could not answer at once where a click only
  selected. The decision stays selected, so the bar's keys still act on
  it with the ring on an option. While a prompt of the pane's is open
  (a resolution, a topic picker, a confirmation), the options give up
  their digits, which the prompt's own choices use, and read `2. (b) …`.
  A settled decision lists its options as one line of text, with no rows
  to press.
- An open decision answered from the pane shows the last answer sent
  above its options, `Answered (b), Dec 5 · awaiting Claude`: the
  option's label up to its first space when it opens with one in
  parentheses, else `option 2`. A reply sent from `Something else…`
  reads `Answered with a reply, Dec 5 · awaiting Claude`, with the
  reply's text whole beneath it, wrapped, so the person sees what they
  said. Either shows until the decision is settled, or put aside by an edit or
  a reopening (§5.6). For a decision another agent raised, it ends `awaiting the
  agent that raised it`.
- While an answer to it is held (§5.7), that comes first: `Answered (b) · held, not sent
  yet`, or, for one that no longer stands, that it was not sent, and what it was.

### 5.4 Actions

| Key | On | Action |
|---|---|---|
| `1`–`9` | an open decision expanded | Answer it with that option and send the answer to Claude (§5.6) |
| Enter | an option row | The same, for the option selected; either saves the answer for the agent that raised the decision, when that is not Claude |
| Enter | `Something else…` | Put a reply to the decision in the prompt box, left open; for another agent's decision, open a field for one (§5.6) |
| `r` | open decision | Resolve, with an optional one-line resolution typed in the pane; Claude, or the agent that raised it, hears of it (§5.5) |
| `d` | open decision | Drop |
| `r` | open ticket whose tracker cannot be asked about it (§9.1) | `done`: mark it settled in the ledger, leaving its status word and that word's day as they were; Claude, or the agent that raised it, hears of it (§5.5) |
| `d` | open ticket | Stop tracking it (the ticket itself is untouched) |
| `o` | settled decision, or settled ticket of any tracker but `bd` | Reopen |
| `p` | decision | Promote: `bd create --type=decision` with the title, options and resolution, after a `y` to confirm; the decision then links to the new bead's ID |
| `n` | project tier | New topic, named in the pane |
| `t` | ledger session row, or the session tier's own | `add to topic` for an Unsorted session, `move to topic` for one in a topic: pick a topic (not its own), type a new name, or, from a topic, Unsorted |
| `c` | an earlier ledger session | Continue it: this Claude Code session writes there from now on (§6.3) |
| `e` | topic or ledger session | Rename |
| `m` | item | Hold it to move (§6.7); `x` lets it go |
| `m` | with an item held: a session row, an item row, or a session shown | Move the held item into that session (an item row's own session) |
| `m` | with an item held: a topic or Unsorted row | Move the held item into a new ledger session made there |
| `m` | topic, with nothing held | Merge into another topic, picked from the project's |
| `z` | topic | Archive, or unarchive an archived one |
| `k` | project, topic or ledger session row | Clear it (§6.5), after a confirmation showing what goes |
| `k` | settled item | Clear it alone (§6.5), after a confirmation |
| `s` | any | `show done` / `hide done`: settled items, finished sessions, archived topics, quiet projects |
| `i` | project or all projects | Flatten to items, or back to tiers |
| `b` | any | `batch`: hold the answers from now on (§5.7); while they are, `send`: send all that is held, in every project, and hold no more |
| `w` | a decision with a held answer; a project, topic or ledger session row with some beneath it | `take back`: let the held answer go; for a row, all beneath it, after a `y` |
| `u` | any but the top | Up one tier |
| `h` | any | `help` / `hide help`: list every key shown, each with a line on what it does |

The bar shows only the keys the tier and selection allow, each labeled by
what it does there. Hovering a key shows its line beneath the bar, through a
hover group, so nothing is drawn over the keys and the one hovered stays
pressable; `h` lists the same lines for the keyboard, which never hovers
(§13). A key's hotkey is a lowercase letter, and an option's a digit: a pane
`Button` takes a digit, a lowercase letter or an ASCII punctuation mark, and
letters keep the bar's keys apart from the options'. Another session may settle or
reopen a decision after the pane last read it: `r` and `d` then change
nothing, a toast says how the decision was settled, and the pane is read
again. `p` records only the bead, so a decision settled meanwhile stays as it
was settled. No key changes a ticket
in its tracker; `p` creates a bead in `bd`. A bead takes neither `r` nor
`o`, since `bd` says whether it is closed. On mobile, which has no text
field, a topic is picked from the existing ones and a resolution is recorded
without words; creating and renaming need a text field.

### 5.5 Claude hears about the person's changes

Every change made in the pane is logged as an event (§8.1) not yet
delivered. An answer sent from the pane tells Claude of them (§5.6). Otherwise,
at the next `prompt.submit`, the hook attaches the
undelivered events as context ("since your last turn the person resolved
D-7KQ2: …; attached this session to topic `ledger tiers`") and marks
them delivered, so Claude does not act on a list that has moved on. A
ticket is named with its tracker there, as in its row, and one settled with
`r` reads `marked jira PROJ-41 (Fix login) as done`.

An item another agent raised, through the ledger's MCP server, is that agent's
work and not Claude's. What the person does to it (resolves, drops, reopens,
promotes, untracks, marks or moves it) is told to that agent instead, which
reads it with its next call. What they do to a topic or a ledger session is
told to Claude, whoever's items are in it.

What the person does in another program, as the `ledger-pane` view, to an item a
Claude chat raised is told to that chat, by its ID. Unlike an answer (§5.6), it is
not passed on when Claude Code carries that chat on under a new ID: the ledger shows
it, and Claude finds it with `query_ledger`.

### 5.6 Answering a decision from the pane

Choosing an option in the pane is the person answering the question,
as choosing one in the question dialog is, so it reaches Claude at once
rather than waiting for the person's next prompt. An answer is not a
resolution: the agent reads it and decides whether it settles the
decision, and resolves it with `record_decision` when it does (§4.3).
The pane settles nothing when an option is pressed.

Pressing an option (§5.3) saves the answer in the ledger, waiting for the
session the pane is open in, whichever Claude Code session raised the
decision. That session sends what waits for it with
`$.prompt.submit({ text, asUser: true })`, a turn of its own: at once when it is
idle, and else when its turn has ended. All that waits goes in one prompt, in the
order given. Saved first, an answer that Claude Code refuses is not lost (below).

The text names the decision by its place in the ledger, project
included, so the agent can settle it with `record_decision` (§4.3)
from any project, and carries the question and the answer whole:

```
From the ledger pane: answering D-A9Z6 in wovenspec › code-spec-changes › S-6VMD "Nov 21", still open.
Question: SR-M-U12-1: how a suffix match's resolved path reaches the caller (blocks serving Java, bead ws-dfm8j.54)
Answer: (b) Reword 3.12: the caller derives the path; path_candidates returns complete paths to count
```

Several answers in one prompt are numbered, each with all of its lines indented
beneath its own number, so that nothing a person or a title says can pass for another
of them:

```
From the ledger pane: answering 2 decisions, all still open. Settle each one, or say what keeps it open.

1. D-A9Z6 in wovenspec › code-spec-changes › S-6VMD "Nov 21"
   Question: SR-M-U12-1: how a suffix match's resolved path reaches the caller
   Answer: (b) Reword 3.12
2. D-7PQF in …
```

**The reminder.** Claude has passed over one of two answers that came together. So once
the turn that several answers began has ended, and one of those decisions is still open,
worded as it was, with no other answer held to it, and not named in Claude's last words of that turn or a later one, the session is sent one line that
names those, not as the person's words. It goes once the chat is in no turn, after any answers that wait by then,
once for each prompt; never after a turn that was interrupted or failed, nor in another chat than theirs.

The same line goes, for one decision too, where the person wrote something in a dialog
in place of picking (§4.2).

The place is the breadcrumb's (§5.1) from the project down, with the
ledger session; a session in no topic reads `Unsorted`. An agent whose
work the decision is not part of says so, and leaves it open.

Each answer is logged as an `answered` event, its detail the option's text, actor
`person`, and marked delivered as it is taken to be sent, since the prompt itself tells
Claude; the decision's detail reads the latest (§5.3).

An answer **stands** while its decision is open and neither its wording has
been edited nor it has been reopened since: the edit changed the question, and
the reopening put aside what the decision was settled with. Only the latest that
stands is shown or told.

A prompt the plugin submits does not pass through the plugin's own
`prompt.submit` hook (§13), and cannot carry context of its own. So the
answer's text ends with the pane changes Claude has not been told of
(§5.5), after a blank line: the person may have reopened the very decision
they are answering, and Claude would otherwise read that it is still open
having settled it. The prompt reads as the person's own words, and a title may
be anyone's, so items, topics and sessions go by their IDs alone there.

The changes count as told once the prompt has entered; an answer that a hook
drops, or that fails, leaves them for the next prompt. Until then another
answer or prompt that enters may tell them too.

And an answer is never kept as a ledger session's opening prompt
(§6.1), with nothing for the hook to leave out.

**An answer waits in the ledger** until it is sent: an `answered` or
`replied` event not yet delivered. One from the pane is told to the pane's own chat; one given outside
Claude Code, as in the `ledger-pane` program's view, to the chat that raised the
decision. Every interactive session looks for those of its own chat, whether its pane is open
or not, once when it starts and then whenever the ledger's files have changed
(§8.4), and a press in its pane has it look at once.

- **Only what stands is sent.** Every answer that waits and stands is taken; those put
  aside by a later answer, an edit, a reopening or a settling are marked delivered
  and never sent.
- **Once.** They are marked delivered in the transaction that takes them, so of several
  processes with one chat, as when an editor reopens it, one sends them. Answers
  that a hook or Claude Code drops, or that fail, are marked as waiting again, and nothing more is
  sent until a turn has ended or the person answers or settles something in the pane, or it would be tried without end. The
  toast says that they wait, and until when. Claude Code drops every prompt of a plugin's
  after the person has stopped it, until they do something in the chat (§13). A press in the pane is
  such an act: the prompt it sends is submitted before the press's handler returns, with
  `consent`, and goes in. So an answer pressed or typed in the pane, or sent from it with `b`,
  goes at once then too, with all that waits; no look sends anything while a press is handled. One
  given in the view is no act in the chat, and waits. So are
  those marked that have not gone in when the session ends. A process that is killed in that moment loses
  it: the pane still shows it on its decision.
- **Taken last.** A prompt goes in only once the chat is idle, and until then the
  decision may change or a `/clear` make the chat another. So all else is done
  first, and it is taken only if no turn is known to run. What is left is the
  moment of the taking itself, and a plugin loaded while a turn runs, which hears
  of no turn until the next. An answer caught by a `/clear` goes in all the same,
  to the new chat, since a submitted prompt cannot be withdrawn and it is not sent
  twice; it names its decision, so Claude can settle it from there.
- **One prompt at a time.** More is taken only when the turn the last prompt began has
  ended, however it ended.
- **A set that is complete** (§5.7) is sent first, when one of the chat's own is to
  receive an answer of it, and so goes in the same prompt.
- **After a `/clear`** the pane is beside a new chat, and what was given in it, held or
  waiting, goes there; the ledger says which answers are the pane's. An answer from the view stays the older chat's.
- **Only the chat's own turns count.** A subagent in the background starts turns too,
  also while the chat is idle, as when a task of its own ends and wakes it. Neither
  the start nor the end of one says anything of the chat (§13).
- **To the chat that asked.** A chat that Claude Code carries on under a new ID also
  takes those of the chat it was, when the old transcript ends by saying that it
  went on as this one (§13), through several such chats too. A person's fork takes none: the chat it was forked from
  may be running, or be opened again.
- **Or to another, by the person's hand.** An answer to a chat that is closed waits, and
  the person would not know. So each chat that would be sent its answers says that it is
  open: every 30 seconds it writes `chats/<its ID>.json` beside the ledger, with its
  project, the time, the chats it was carried on from and whether the person uses it, and takes it away as it ends. The
  program's view counts a chat without a sign of the last 100 seconds as closed, says so at
  its open decisions and to who answers one, and with `g` gives one of them, or all, to an
  open chat of the project. That sets who raised them, and for whom their unsent answers
  are, in one step, so none reaches both. A chat in the background that nobody has come to is not offered. It is a file and no table, since a write to the
  ledger makes every pane read it anew. A chat with a plugin from before 3.5.0 gives no
  sign: the view says "as far as the ledger can tell", and moves nothing by itself.

It is not among the changes a prompt's context tells of (§5.5), which would use it
up without its words.

**A decision another agent raised** is that agent's to act on, so an answer to
it is saved and never sent to Claude: the `answered` event is written, and a
toast says `Saved. The agent sees it the next time it uses the ledger; send it a
message if it is waiting.` The ledger's MCP server gives it to that agent with
each reply until the decision is settled. No question goes with it, so an
answer is refused, and the person told, when the decision was settled or
reworded since they read it, or since they began to type. `Something else…`
opens a field in the pane for the reply, which is logged as `replied`; on a
surface without a text field the row is not drawn. The field stays, with what was
written, until that is saved, the person cancels, or they open another prompt.
A reply refused because the decision was reworded is held to the new wording
when entered again. `query_ledger` says such an answer awaits the agent
that raised it, so that Claude does not settle it.

For one of Claude's own, `Something else…` puts the same text in the prompt box with
`$.prompt.fill`, its `Answer: ` line left empty, for the person to
write their own answer, ask a question, or start a conversation about
the decision, and send it. Such a reply is logged as `replied`, its
detail the reply's text (all that follows `Answer: `), when the person
sends it: the prompt is theirs, typed or
not (but see §3.3 on a chat in the background and on `claude -p`), so the plugin's `prompt.submit` hook hears it and knows it by its
opening line naming an open decision; a draft never sent leaves
nothing. On a surface with no prompt box
(`isFilled: false`), the pane says so.

### 5.7 Answering in a batch

The person may turn on a batch: their answers are then held, and no agent learns
of them until they are sent together. The mode is one switch for the whole ledger, off
until it is turned on, and the pane and the `ledger-pane` program's view share it.

- **Held apart.** A held answer is a row of `held_answers` and no event. What Claude or
  another agent reads (§4.4, §5.6) never shows it or hints at it, and no older version
  finds it. Whether an answer is held or sent is decided in the transaction that writes
  it, so it is never both.
- **It stands** while its decision is open and nothing was done to that since: no edit,
  no settling, no reopening, and no later answer given by a version that does not know
  the mode. Since events are pruned (§6.6), the wording it was given to is kept with it
  too, and has to be the decision's still. One that does not stand is never sent. Its row stays, for the person to
  see what they had said, until they answer anew or take it back, or the decision is settled or cleared.
- **Sending** writes it as the event an answer has (§5.6), waiting for a Claude chat and
  delivered for any other agent, in the order the answers were given, and deletes its row,
  all in one transaction.
- **Leaving the mode** sends every one that stands, in every project.
- **An answer still waiting** for its Claude chat (§5.6) when the person holds another to the
  same decision is withdrawn, as they have changed their mind before Claude heard. Taking
  the held one back leaves the decision unanswered. What was told stays told.
- **The last answer.** The open decisions one chat raised are a *set*: over all
  projects for a Claude chat, whose ID is unique, and in one project for another agent's. Once
  each decision of a set has an answer that stands, held or sent, those held are sent. For
  another agent whatever completes the set does it: the last answer, or the last unanswered
  decision being settled or cleared. For Claude it is done by the plugin in a
  chat that is to receive one of them, once that chat is in no turn: it may be about
  to ask more.
- **What is seen of it.** While the mode is on, a line at the top of every tier says so, and how many
  answers are held in the whole ledger; a session that starts then, or that a person
  comes to, says so too. A decision with one that
  stands is marked `✎` and shows it in its row, and its detail says that it is `held, not sent yet`. A row above
  adds `3 held, 2 left`: *left* are the open decisions with no answer that stands. One that no longer
  stands is said to be `not sent`. The terminal view asks, when it is quit, what to do with those held. Where a
  decision is settled or cleared, the answer held to it goes, and an open pane or view says so.
- **Something else…** opens a field in the pane for Claude's decisions too while the mode is
  on, since what is sent from the prompt box cannot be held. A surface without a text field does not
  draw the row then.

## 6. Sessions and topics

### 6.1 A session's ledger session

A session is linked on its first use, not at `session.start`: its first
prompt, capture, `record_decision` or `query_ledger` call, or `/ledger`.
Before each, the plugin reads the Claude Code session's ID and its root
(`$.session.root()`) and compares them with the ones its link was made for:

- A resumed or continued session keeps its ID and so finds its ledger
  session; a forked one, or the session a `/clear` starts (which fires no
  `session.start`), has a new ID.
- A conversation may go on under a new ID in another process, as when
  Claude Code moves it to the background, and to the person it is the
  same session. A session new to the ledger is therefore looked up once in
  its own transcript, whose `derived-from` line names the session it was
  forked from (§13). If that one is linked in the project, the new ledger
  session begins in its topic, and counts as asked if it was. A fork the
  person makes should begin there too, if its transcript is written by
  its first prompt, which has not been tried. The line's form is not documented: when it
  is missing or not as expected, the session is an ordinary new one. A
  topic archived since is not carried over.
- Several hooks may need the link at once, and making one takes several
  commands, so one hook makes it and the others wait for it. It counts
  only once it is whole: a capture meanwhile, or after a link that failed,
  must not be written to the ledger session of the conversation before.
- A session whose root has moved is linked again in the project the new
  root belongs to. The root moves when the Claude desktop app takes up a
  spare session: it starts each one ahead of need in a folder of its own
  under `~/.claude/spares/`, with no one at it, and when a person opens a
  session the spare keeps its ID, its root becomes the project, and a
  client attaches, with no second `session.start` (§13). `/cd` and a
  worktree move change the root too; what was recorded before a move
  stays where it was filed.
- The project is the root's repository root, else the root itself, and
  is looked up only when the root has moved, so an ordinary prompt costs
  no `git` call. `$.session.repo()` answers for the folder the shell is
  in, which a `cd` may have left in a repository nested in the project, so
  it is used only when that folder is the root; otherwise the plugin asks
  `git` about the root, taking the main working tree for a linked one, as
  the host does. A linked tree of a bare repository or of a submodule is
  taken for a project of its own.

A session with no link in its project gets a new ledger session, in no
topic unless it carries a conversation on, linked to it, and the project is registered then. A spare that is
never taken up is never used, so it leaves nothing in the ledger. The new ledger
session is named with the date it began (`Oct 25`), a label to tell
sessions apart by, until the person renames it. Its name is not taken
from the prompt: a cut prompt says little and loses the rest. Instead the
first `prompt.submit` keeps the prompt whole as the session's opening
prompt; a later prompt, or another Claude Code session continuing it,
leaves it as it is. The topic is the title of a working set; the opening
prompt is what started one of its sessions.

### 6.2 The topic question

A session is interactive when it started with a person at the prompt,
or once a client that draws has attached (`session.attach`): a desktop
spare starts with no one at it, and the attach is the sign a person has
taken it up. An IDE that runs Claude through the `claude-agent-acp` adapter,
as Zed does, starts it as a script would, so it is known by what the adapter
sets in its environment: `CLAUDE_CODE_ENTRYPOINT` is `sdk-ts` and
`CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS` is `1` (§13). A `claude -p` run from
that chat's own shell inherits both, and is told apart by
`CLAUDE_CODE_CHILD_SESSION`. The IDE draws the question dialog as a form; where
one shows no forms, the adapter turns the dialog off and the session stays in
Unsorted. Any other `-p` run or SDK session never attaches and is never asked. When an interactive session's ledger session has no topic and has
not been asked, the `prompt.submit` hook attaches to that prompt, as context,
an instruction to ask the topic question in the question dialog at the
start of the reply, before other work, and marks the ledger session
asked, so the instruction is sent once. The question is put with:

- header `Topic` and the question `Which ledger topic should this
  session belong to?`
- as options, up to three of the project's active topics, most recently
  used first, then `No topic for now`; with no topics, `No topic for now`
  and `I'll choose in /ledger`
- the dialog's own "Other" for a new topic's name

The instruction lists the topics to offer by name. The
`AskUserQuestion` hook, not Claude, acts on the answer:

| Answer | Effect |
|---|---|
| An existing topic's name (picked, or typed into Other, either case) | Attach to it |
| Other text naming no topic | Create the topic and attach to it |
| `No topic for now`, `I'll choose in /ledger`, dismissed, or resolved by the dialog's idle timeout | Stay in Unsorted |

The answer is acted on whenever the question is put, and a session left
in Unsorted is attached later from the pane. Claude never attaches,
creates or moves on its own: it has no tool that does, and the dialog's
answer is the person's.

### 6.3 Continuing an earlier ledger session

`c` on an earlier ledger session of the project links this Claude Code
session to it. Items this session already captured move into it, its
own now-empty ledger session is deleted, and every capture from then on
writes to the continued one. Several Claude Code sessions may so share
one ledger session; the ledger session belongs to whatever topic it is
in, regardless of which Claude Code sessions write to it.

### 6.4 Managing topics

All by the person, from the pane (§5.4):

- **Create**: a name unique in the project.
- **Rename**: the same rule.
- **Attach / move**: a ledger session's topic is set, changed, or cleared
  to Unsorted. Its items go with it.
- **Merge**: every ledger session of the source topic moves to the
  target, and the source topic is deleted.
- **Archive**: the topic is hidden from the project view and is not offered
  in the topic question; its sessions and items are unchanged. A session
  cannot be attached to an archived topic until it is unarchived.

### 6.5 Clearing

Clearing is the person's act of deleting a tier's content, or one
settled item, from the database to reduce noise. It never touches a tracker.
Claude cannot clear; it settles items one at a time with
`record_decision`.

| Cleared | Deleted |
|---|---|
| Settled item (a ticket no longer outstanding, a decision resolved or dropped) | The item and its events |
| Ledger session | Its items, its events, its links |
| Topic | Every ledger session in it, as above, then the topic |
| Project | Every topic, ledger session, item and event of the project, then the project |

The confirmation names the tier and counts what goes, open and settled
separately: `Clear topic "ledger tiers": 3 sessions, 5 decisions (2
open), 4 tickets (1 open)? Tickets in their trackers are untouched.`
Undelivered events of a cleared tier are delivered first, as one line
naming the clear.

An agent other than Claude may be away when its items are cleared, and their
events go with them. So each such agent is left one `cleared` event, written
after the deletes, naming its items that went and what it had not been told of
each: the person's answer to an open decision, or how they settled one. Its
detail is JSON:

```json
{"tier": "session", "items": [{"tracker": "", "id": "D-7KQ2", "title": "Which store?",
  "untold": {"action": "resolved", "detail": "SQLite"}}]}
```

`tier` is `item` for one cleared alone, which is then told to its agent and not to
Claude; `untold` is null where there was nothing, or what the person had said no
longer stood. The event's own `tracker` is empty, a ticket's being in the detail,
so that clearing a ticket tracked again leaves it. A clear also spares what such
an agent has not read of an earlier clear or an untracking, neither of which has
an item left.

An item is cleared only once settled: an outstanding one is let go by
`d`, which drops a decision or stops tracking a ticket. Its confirmation
names it: `Clear ws-a1 Fix the parser from the ledger? Tickets in their
trackers are untouched.` Its session keeps everything else.

When the cleared tier holds this session's own ledger session, the
session gets a new one in the same topic (or Unsorted when the topic or
project went), so capture continues.

### 6.6 Lifetime

At session start the plugin prunes, older than the retention period (a
plugin option, 30 days by default):

- settled items, and events, but for an open decision's answer that stands
  (§5.6), since whoever is to act on it may not have seen it yet. Changes
  another agent has not been told of go with age as others do;
- ledger sessions with no items, and their links, other than the
  session's own;
- projects with no ledger sessions, topics or items left. Only an old
  one: a session links in two steps (the project, then its ledger
  session), and a new project is empty between them.

Outstanding items, and topics, are never pruned; the person drops or
clears them.

### 6.7 Moving an item

An item is moved by cut and paste: `m` on it holds it, and a line beneath
the keys names it until it is put somewhere or `x` lets it go. The hold
outlasts navigation, which is how a target in another topic is reached.
With an item held, `m` puts it in a ledger session of its project: the
session row pressed, the session of the item row pressed (so it can be
dropped among the items it belongs with in a topic's view), or the
session shown with nothing selected. On a topic or Unsorted row, `m`
makes a new ledger session there for the item, named after it as a
first prompt names one (`Oct 26 · Which store?`) and already asked about
a topic, since it was made in one; the person cannot otherwise make a
ledger session. `m` is not offered where it has nowhere to put the item:
another project (IDs are unique per project only, and a bead belongs to
its repository's `bd`), a project row, or the session the item is in.

Only the item's ledger session and update time change: its source, the
Claude Code session that recorded it (so `↩` stays true), and when it
was created and settled are kept. Its topic is the new session's. Open
and settled items move alike. A session left empty by a move is hidden
and pruned with age, like any empty session. Each move is logged as a
`moved` event naming the target session and its topic, and told as other
changes are (§5.5). Only the person moves an item; Claude has no
tool for it.

## 7. Commands and tools

| Surface | Purpose | Inputs | Outputs | When |
|---|---|---|---|---|
| `/ledger` | Open or close the pane | none | `Ledger opened.` / `Ledger closed.` | Any time |
| `/ledger-background` | Switch the pane between opaque and transparent for this session | none | `Ledger background: transparent for this session.` / `… opaque …` | Any time |
| `/ledger-terminal` | Put the `ledger-pane` program where the person can start its terminal view (§8) | none | The line that starts it, and how to give it a short name; or why it could not be put there | Any time, also when the ledger cannot be opened |
| `record_decision` | Claude records and settles decisions | §4.3 | The decision's ID, with a request to notify the person where one is due, or a confirmation | Before and after asking the person to choose in prose |
| `record_ticket` | Claude records or updates a ticket of any tracker | §4.5 | `Tracking jira PROJ-41. It is in this session, in the topic "Parser".` / `Updated jira PROJ-41.` | After creating, changing or closing a ticket in a tracker other than `bd` |
| `query_ledger` | Claude lists tickets and decisions | §4.4 | A heading with counts, then one item to a line; or one item in full | To see what a topic, session or project holds, such as after compaction |

Example: Claude asks in prose whether to keep the flat layout.

```
record_decision {"action": "open", "title": "Keep the flat layout?", "options": ["Flat", "Nested"]}
→ Opened D-M41C. Resolve it with this id once the person answers.

  Now tell the person that it waits: call the tool PushNotification once, with the status "proactive" and exactly the message below. If you know only the name of that tool, load it first.

  A decision waits for you: Keep the flat layout? · Type /ledger decisions

  If you record several decisions together, send only one, after the last, with the message given for that one. Then go on with your work.
record_decision {"action": "resolve", "id": "D-M41C", "resolution": "Flat"}
→ Resolved D-M41C.
```

Example: Claude creates a ticket in Jira, and later closes it.

```
record_ticket {"tracker": "jira", "id": "PROJ-41", "title": "Fix login", "url": "https://example.atlassian.net/browse/PROJ-41"}
→ Tracking jira PROJ-41. It is in this session, in the topic "Parser".
record_ticket {"tracker": "jira", "id": "PROJ-41", "status": "Done", "is_open": false}
→ Updated jira PROJ-41.
```

Example: Claude is asked which beads a topic has finished.

```
query_ledger {"kind": "bead", "status": "closed", "topic": "ledger tiers"}
→ Topic "ledger tiers" (beads only): 1 closed
  ws-k2  bead  closed  Add the schema
```

## 8. Storage

### 8.1 SQLite

One database, `~/.claude/ledger-pane/ledger.db`, outside the plugin
folder so the repository never holds the person's data.

**Why SQLite rather than the plugin store.** The plugin store is one JSON
file whose behavior under two sessions writing at once is not
documented, and the person routinely runs sessions in parallel. SQLite in
WAL mode with a busy timeout serializes writers correctly. It is also
queryable from a shell without the pane, and scopes by project with a
column rather than by key encoding.

**Access.** A hooks module has no Node and no native modules, and can count
on few commands: Windows has neither `sqlite3` nor `grep`. So the plugin
carries the `ledger-pane` program, with an SQLite of its own, and runs it
through `$.process.run` for one job at a time, `ledger-pane plugin <job>`,
JSON on standard input and output:

| Job | Does |
|---|---|
| `sql` | Runs a script on a database, making its folder where there is none, until a statement fails; gives the last rows. It waits up to 5 seconds for another writer |
| `copy` | Makes the copy kept from before an upgrade (below) |
| `chats` | Finds the lines of a type in the transcripts of the chats named (§6.1) |
| `project` | Tells which project a folder is in, by the folder's true name; asked on Windows, where a folder opens in any letter case. When it cannot, the pane says why and the project is Claude Code's word for it |
| `install` | Copies the program itself to a folder, or brings the copy there up to date (below) |

The plugin holds a build for each system and processor, in
`programs/<system>-<processor>/`, and picks one by `$.session.machine()`. It is
not in `bin/`, which Claude Code puts on the path of the commands it runs.
The jobs are the plugin's alone: the two are delivered together, so a job may
change with any version. Windows may look a new program over before it first
starts, so a job has 15 seconds.

**The person's own copy of the program.** The plugin's folder has another path
with each version, so `/ledger-terminal` puts a copy at
`~/.claude/ledger-pane/bin/ledger-pane` (`.exe` on Windows), which an alias or an
editor's settings can name. No copy is made unasked, and the plugin never changes
`PATH` or a shell's profile. Once there is one, each session's start replaces it
if it is older than the plugin's own or is no such program: the path is the plugin's.
A newer one, from a session with a newer plugin, stays, and so does one that does not
say its version within 5 seconds, which may be a newer one that Windows is looking
over; the command replaces that one. The start does not
wait for this, and a failure is only logged. The new file takes the old one's name
once it is whole. Windows does not let a running program be replaced, so there it
is renamed first, and deleted by a later session. What runs goes on with the old one
until it is started again.

User text never becomes SQL: each statement's values travel as one JSON string literal (its
single quotes doubled), unpacked with `json_extract`. The schema version
is the database's `user_version`; the plugin migrates on open.

**Living with other versions.** Tools updated separately share this file,
so a newer database is not refused for being newer. `compatibility` holds
the oldest schema version whose tools can still use the database: a tool
opens a newer one when its own version is at least that, leaving its
version as it is, and otherwise refuses it. A change that only adds
something leaves `oldest_reader` alone. Reading skips an item whose kind
it does not know, rather than taking it for a decision, and `kind` and
`actor` have no `CHECK`, so a new one needs no table rebuilt.

**Who else writes.** The `ledger-pane` program, in the repository's
`ledger-pane/`, opens the same file for agents other than Claude, as an MCP
server, and shows it in a terminal. There it follows the rules by itself, where
the plugin sends its own SQL. It creates a ledger of this schema where there
is none, takes the steps from schema 4 on (§8.2), and leaves other upgrades and pruning to the plugin. What both write
follows the cases in `contract/ledger-pane`. Its items are marked by a
`session_id` beginning `mcp:` (§5.5, §5.6).

If there is no build for the machine, or the database cannot be opened, capture
does nothing and the pane says why.

**Paths and the home folder.** A folder is written as git writes it, on Windows
`C:/work/app`, where Claude Code gives `C:\work\app`: with two spellings one
project would be two. The rule is a shared case (`contract/ledger-pane/paths`).
The home folder is `HOME`, but on Windows `USERPROFILE` before it, as for the
program run by itself: a Unix shell there may set `HOME` to a folder of its own.

**Schema (v8).**

```sql
CREATE TABLE compatibility (      -- one row
  oldest_reader INTEGER NOT NULL  -- the oldest schema version that can use this database
);
CREATE TABLE projects (
  root       TEXT PRIMARY KEY,  -- repository root, else session root
  remote     TEXT,              -- origin URL when known; kept for a moved checkout
  first_seen TEXT NOT NULL
);
CREATE TABLE topics (
  project     TEXT NOT NULL REFERENCES projects(root),
  id          TEXT NOT NULL,    -- T-XXXX
  name        TEXT NOT NULL,
  archived_at TEXT,             -- null while active
  created_at  TEXT NOT NULL,
  updated_at  TEXT NOT NULL,    -- also bumped when a session is attached; orders the topic question
  PRIMARY KEY (project, id)
);
CREATE UNIQUE INDEX topics_name ON topics (project, name COLLATE NOCASE);
CREATE TABLE sessions (           -- ledger sessions
  project        TEXT NOT NULL REFERENCES projects(root),
  id             TEXT NOT NULL,   -- S-XXXX
  topic          TEXT,            -- null: Unsorted
  name           TEXT NOT NULL,
  name_source    TEXT NOT NULL CHECK (name_source IN ('date', 'prompt', 'person')),
  topic_asked_at TEXT,            -- set once the topic question was answered or dismissed
  first_prompt   TEXT,            -- the opening prompt, whole; null before one
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL,
  PRIMARY KEY (project, id),
  FOREIGN KEY (project, topic) REFERENCES topics(project, id)
);
CREATE TABLE session_links (
  claude_session TEXT NOT NULL,   -- $.session.id(); 'mcp:' and an ID for another agent's chat
  project        TEXT NOT NULL,
  ledger_session TEXT NOT NULL,
  linked_at      TEXT NOT NULL,
  PRIMARY KEY (claude_session, project),
  FOREIGN KEY (project, ledger_session) REFERENCES sessions(project, id)
);
CREATE TABLE items (
  project        TEXT NOT NULL REFERENCES projects(root),
  tracker        TEXT NOT NULL DEFAULT '',  -- 'bd' for a bead; empty for a decision
  id             TEXT NOT NULL,   -- D-XXXX for a decision, the tracker's ID for a ticket
  ledger_session TEXT NOT NULL,
  kind           TEXT NOT NULL,   -- decision | ticket
  title          TEXT NOT NULL,
  status         TEXT NOT NULL,   -- a ticket's: its tracker's word, empty when none was reported
  url            TEXT,            -- tickets only
  options        TEXT NOT NULL DEFAULT '[]',  -- JSON array, decisions only
  resolution     TEXT,
  source         TEXT NOT NULL,   -- shell | question | tool | pane
  promoted_to    TEXT,            -- bead ID once promoted
  session_id     TEXT NOT NULL,   -- the session that recorded it, as session_links names it
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL,
  settled_at     TEXT,            -- null while outstanding
  reported_at    TEXT,            -- tickets only: when the status was last reported
  checked_at     TEXT,            -- tickets only: when the tracker was last asked
  PRIMARY KEY (project, tracker, id),
  FOREIGN KEY (project, ledger_session) REFERENCES sessions(project, id)
);
CREATE TABLE events (
  seq            INTEGER PRIMARY KEY,
  project        TEXT NOT NULL,
  tracker        TEXT NOT NULL DEFAULT '',  -- the item's; empty for a topic or ledger session
  item_id        TEXT NOT NULL,   -- an item, topic or ledger session ID
  title          TEXT NOT NULL,   -- its title or name at the time
  session_id     TEXT NOT NULL,   -- the session it is told to, as session_links names it
  at             TEXT NOT NULL,
  actor          TEXT NOT NULL,   -- agent | person | tracker
  action         TEXT NOT NULL,
  detail         TEXT,
  delivered      INTEGER NOT NULL DEFAULT 0,
  is_from_pane   INTEGER NOT NULL DEFAULT 0  -- an answer given in the pane, whose chat it follows through a /clear
);
CREATE INDEX events_waiting ON events (session_id, delivered);
CREATE TABLE held_answers (        -- answers of a batch not sent yet (§5.7), one for a decision
  project      TEXT NOT NULL,
  tracker      TEXT NOT NULL DEFAULT '',
  item_id      TEXT NOT NULL,
  receiver     TEXT NOT NULL,      -- the session it is to be told to, as session_links names it
  action       TEXT NOT NULL,      -- answered | replied, as its event will have it
  detail       TEXT NOT NULL,
  is_from_pane INTEGER NOT NULL,   -- as its event will have it
  title        TEXT NOT NULL,      -- the decision's wording when it was given
  options      TEXT NOT NULL,
  after_seq    INTEGER NOT NULL,   -- the last event there was when it was given
  at           TEXT NOT NULL,
  PRIMARY KEY (project, tracker, item_id)
);
CREATE TABLE batch (is_on INTEGER NOT NULL);  -- one row: whether answers are held
CREATE INDEX events_of ON events (project, tracker, item_id);
CREATE TABLE questions (           -- what the person asks the agent (§3.3)
  project    TEXT NOT NULL,
  id         TEXT NOT NULL,        -- Q-XXXX
  topic      TEXT,                 -- null: none; a topic that is gone counts as none
  chat       TEXT,                 -- the Claude chat it was written to; null: by its topic
  is_urgent  INTEGER NOT NULL,
  bead       TEXT,                 -- the bead it became
  plan_row   TEXT,                 -- the row of foreman's plan with that bead, in foreman's words
  answered   INTEGER NOT NULL DEFAULT 0,  -- the last place that needs no answer any more
  seen       INTEGER NOT NULL DEFAULT 0,  -- the last place the person has opened
  told       INTEGER NOT NULL DEFAULT 0,  -- the last place the chat told_to was given
  told_to    TEXT,
  created_at TEXT NOT NULL,
  closed_at  TEXT,                 -- null while open; only the person closes one
  PRIMARY KEY (project, id)
);
CREATE TABLE question_words (      -- all that was said on it, the question itself at place 1
  project   TEXT NOT NULL,
  question  TEXT NOT NULL,
  place     INTEGER NOT NULL,
  who       TEXT NOT NULL,         -- person | agent
  words     TEXT NOT NULL,
  is_asking INTEGER NOT NULL DEFAULT 0,  -- the agent asks back
  at        TEXT NOT NULL,
  PRIMARY KEY (project, question, place),
  FOREIGN KEY (project, question) REFERENCES questions(project, id) ON DELETE CASCADE
);
```

`action` is one of `opened`, `edited`, `answered`, `replied`, `resolved`, `dropped`, `reopened`,
`promoted`, `tracked`, `untracked`, `refreshed` for items, and
`created`, `renamed`, `attached`, `merged`, `archived`, `unarchived`,
`continued`, `cleared` for topics and ledger sessions.

### 8.2 Migrations

A database is migrated a step at a time, each step one transaction that
ends by setting its `user_version`, and the version is read again after
each. Two sessions may start on the same old database: the step the second
runs fails on what the first has already changed, and since the version
has moved on the second carries on from there. A step that fails with the
version where it was is an error.

**The copy made first.** An older plugin cannot open a migrated database,
so before the first step the plugin has the program copy it, as the one way
back. Each session makes its own with `VACUUM INTO`, which gives one whole file
that is not in WAL mode, into a file only the person can read. It checks that
the copy is sound and still of the old version, and only then names it
`ledger-v<version>-<day>.db`, beside the database, by a link, which cannot
replace a file even if two sessions name theirs at once. A name already taken is not replaced: a
copy the same to the byte, as sessions starting together make, is
dropped, and any other is named `-2` and so on. Without a copy nothing is
migrated, unless another session has migrated the database meanwhile; one
migrated only part of the way is copied as it then is. The name is the only record: the day it
gives, in the person's time zone, says when the copy expires,
`retention_days` full days later, as done items do. A session's start
deletes expired copies, by that exact form of name and only while the
database passes `integrity_check` and holds a project, topic or ledger
session older than the copy: a damaged database is when a copy is needed,
and so is a new one, begun when the old was lost. A failure to delete is
logged and tried again. Every session that
starts on the day of the copy says in the pane where it is, since the one
that upgraded may have had no one at it.

From v1 to v3, in one transaction, for each distinct (project, `session_id`)
among the v1 items: a ledger session in no topic, named `Before topics ·
<date of its first item>`, marked asked, and a link from that Claude
Code session to it; then `items` is rebuilt with `ledger_session` filled
in. The IDs are drawn in TypeScript and passed in, as every other value
is.

From v2 to v3, in one transaction: `sessions` gains `first_prompt`, set to
`''` on every existing session: its opening prompt is not on record, and
must not be taken from the next prompt written into it, which only a
`NULL` invites. The pane shows nothing for `''`. The opening prompts of
the sessions already in the author's ledger were filled in once, by hand,
from their Claude Code transcripts; the plugin does not read
transcripts.

From v3 to v4, in one transaction: `items` and `events` are rebuilt by
copy, every row kept and events with their `seq`. Kind `bead` becomes
`ticket` with tracker `bd`, reported when its row was last updated and
never checked. Actor `bd` becomes `tracker`. An event of a bead gains
tracker `bd`, also when the bead's own row is gone: it is one whose ID is
neither the project's root nor a `D-`, `T-` or `S-` ID. `settled_at` is
made to agree with the status, since it alone now says whether an item is
outstanding: a settled item without one takes the time it was last
updated.

From v4 to v5, in one transaction: `held_answers` and `batch` are added, the mode
off, and to `events` the column `is_from_pane` and the index `events_of`, without which each open decision has the whole log read
for what was done to it. Nothing else changes, and version 4 can go on using the database. The
`ledger-pane` program takes this step by itself, after a copy made and named as
above: someone who uses it without Claude Code has nothing else that would. An older
schema it still leaves to the plugin.

From v5 to v6, in one transaction: `questions` and `question_words` are added, and nothing
else changes; the program takes this step too. Questions are not `items`: versions before
this one take every item that is no decision for a ticket when another program reads the
ledger, and pruning deletes old events, by which an old answer would be lost and its
question wait again. They refer to neither project nor topic, which such a version would
then be kept from deleting.

Version 4 is not usable by 1.0.0, which checks the version only when a
session starts. A session already running 1.0.0 when the database is
migrated goes on recording decisions, but cannot record beads, its pane
saying why, and shows existing beads as decisions, until it is reloaded.

### 8.3 Drawing

`ui.render` draws from an in-memory copy held in `$.state`, never from
the database directly: a pane is drawn again on every resize and state
change, and a run of the program per draw buys nothing a cached copy does
not. The copy holds every project's items, topics and ledger sessions;
the tier views are computed from it by pure functions. Reading the copy
from `$.state` subscribes the pane, so a write redraws it with no
explicit invalidate.

### 8.4 Freshness

The copy is reloaded at session start, after each write, when the pane
opens, as each tracker answers a refresh (§9.2), and when a turn ends, which
picks up writes from parallel sessions. Reloads may overlap and end out of
order, so each is numbered as it begins, and one that ends after a later one
was applied puts that later one in place of its own, which could undo what
was changed between them. It is written again rather than skipped because a
hook sees the state as it was when the hook began, but for its own writes.

An idle session's turn does not end, so a session also looks for what other
sessions and tools wrote: to keep an open pane as the ledger is, and to send
Claude the answers that wait for its chat (§5.6), which needs no pane. Every two
seconds it compares the size and
modified time of `ledger.db` and `ledger.db-wal` with what they were just
before the newest applied read, and reads the ledger again only when they
differ. It seeks answers only when they are not as they were when it last did. So
a look that finds nothing starts no process. Taking them before
the read means a write that lands during it is found by the next look. A
missing `-wal` file is an ordinary state, and an empty one counts as missing,
since some builds of SQLite make one for a read and remove it afterwards. A
look that cannot see the files is logged, and the next one tries again. A
read that fails, whatever asked for it, is shown in the pane until one
succeeds, and a look tries it again. The looks go on for as long as
an interactive session does. A session run by a script looks only while it has a
pane open, and is sent no answers. Trackers are not asked again.

## 9. Other trackers

A ticket of any tracker can be recorded, listed, settled, moved and cleared
with nothing here knowing the tracker: its name is free text and part of the
item's key (§2.1), so a new one needs neither code nor a migration. What the
ledger holds of such a ticket is what it was told (§4.5), unless the person
gives it commands to ask with (§9.1).

Only `bd` is read by the plugin itself. Everything that knows `bd` lives in
one module behind a `Tracker` interface: recognizing the commands that
create and change its issues, reading IDs from their output, fetching
current state for refresh, saying which statuses are open, and fetching
detail text for §5.3. The pane, the model and the tools do not name `bd`
except through it; the store does only to migrate databases from when every
ticket was a bead. Capturing another tracker's tickets from the shell would
take a module implementing `Tracker`. None but `bd`'s is built.

### 9.1 Commands the person configures

A person may name, for any tracker but `bd`, a command that prints a ticket's
status and one that prints its content. They are settings, not code: a
tracker's command line changes over time, and then the person edits a file
and nothing here needs a release. So no tracker's tool is named in the code.

The file is `~/.claude/ledger-pane/trackers.json`, or the one the
`trackers_file` option names; `~/` there is the home folder, and a relative
path starts from it too, never from the project. `trackers.ts` is given the
file's text and does not know where it came from, so another host can supply
the same settings.

```json
{
  "gitlab": {
    "links": ["https://gitlab.com/"],
    "status": {
      "run": ["glab", "issue", "view", "{url}", "--output", "json"],
      "title": "title",
      "state": "state",
      "closed": ["closed"]
    },
    "content": ["glab", "issue", "view", "{url}"]
  }
}
```

| Field | Meaning |
|---|---|
| `status.run`, `content` | Argument lists, in which `{id}` and `{url}` are filled in. Each is optional |
| `status.title`, `status.state` | The fields of the JSON object the status command prints that hold the title (optional) and the state |
| `status.closed` | The states that mean closed, compared without regard to case |
| `links` | The `https` addresses a ticket's link must be under before it is used; needed when a command uses `{url}` |

A tracker is **live** when it has a status command. The person cannot mark a
live tracker's open ticket done (§5.4), since the tracker says when it is,
unless the command cannot be filled in for that ticket: it has no link, say, or
one outside `links`, and so is never asked about. A settled ticket may be
reopened whatever its tracker: it is not asked about again (§9.2), so one
reopened upstream would otherwise stay done.

The file is read at session start, at each refresh and at each expand, so an
edit needs no restart. No file at the default place is no settings, and
nothing is said; one that `trackers_file` names and that is not there is
reported, since a mistyped name would otherwise go unseen. An entry
that does not hold up is left out, the others kept, and the pane says which
and why: `Tracker settings: gitlab: status needs state and closed`.
A key that is not known, a slip most likely, is named the same way, but
does not cost the entry.

**What keeps a command the person's own.**

- Settings come only from that file: never from a project's, and no tool can
  set them. Claude Code ignores plugin options in a project's settings, so a
  repository cannot point `trackers_file` at itself.
- A command runs as an argument list, without a shell, in the person's home
  folder, so nothing in a project's folder is picked up by it.
- The program is never a placeholder. Placeholders are filled in one pass, so
  an ID that reads `{url}` stays as it is.
- A placeholder cannot be inside a shell's command text, as in
  `["sh", "-c", "tool view {id} | jq ."]`: the shell reads it as code, and
  `X;touch${IFS}f` is a fit ID. Such an entry is refused, wherever among the
  arguments the shell (`sh`, `bash`, `zsh`, `dash`, `ksh`, `fish`) is named.
  Arguments after the text reach the shell as text and may be filled in:
  `["sh", "-c", "tool view \"$1\" | jq '{state: .fields.status.name}'", "sh", "{url}"]`.
  Nothing is filled in after `cmd`, `powershell`, `pwsh` or `wsl`, which may read
  all that follows them as code, nor after a `.cmd` or `.bat` file, which Windows
  runs through `cmd`.
  The same goes for any program that runs an argument as code, such as
  `python -c`, which is not checked for and is the person's to avoid.
- An ID or link that §4.5 would refuse is refused again before use, since the
  database may hold older rows. So is an ID that holds `://` or starts with
  `@`: a tool may take an address, or the name of a file, where it takes an
  ID, and that would get past `links`.
- A link must have the same origin as an address in `links`, both parsed as
  URLs: compared as text, `https://gitlab.com@evil.test/` would start with
  `https://gitlab.com`. Its path must be the address's or beneath it, by whole
  segments: `/acme` takes in `/acme/1` and not `/acme-other`. Where the
  address has a path, a link with an encoded slash or backslash in its own is
  refused, since a server may read it as one. Under an address with a query,
  the path must be the same and the query begin with the address's, by whole
  fields: `?p=A` takes in `?p=A&id=1` and not `?p=AB`. A link's fragment does
  not matter.

An agent allowed to edit files in the home folder could edit this one; its own
permission settings guard against that, not the ledger.

### 9.2 Refreshing

The current project's tickets are refreshed when the pane opens and before
`query_ledger` lists tickets, from `bd` (§3) and by the status commands at the
same time; neither's failure affects the other. The pane is drawn first and
updates as answers arrive; `query_ledger` waits for them, or for `bd` alone
when only beads are asked for. A refresh asked for while one of the same
trackers is under way for the project waits for that one instead. `bd`
failing is not shown once the session has moved to another project.

- A status command takes a call per ticket, so only open tickets are checked,
  at most 20 a refresh, never-checked ones first and then the longest ago,
  four at a time, and none checked in the last five minutes. One whose command
  cannot be filled in is left out before those are counted and is not noted as
  checked, so it keeps out no other, and is asked about as soon as its link or
  the settings are put right.
- Each call has a 15-second limit. Once a tracker's command cannot start or
  outlasts it, the rest of that tracker's tickets in the refresh are not asked
  about but noted as checked, so one that hangs costs one limit and not one per
  ticket, nor another at each query that follows.
- A failure is noted as a check and changes nothing else, so the row shows the
  day of its last status again (§5.2), and the reason goes to the debug log. It
  never settles a ticket or marks it `gone`: a failed login looks the same as
  a missing ticket.

## 10. Structure

```
ledger-pane/
  .claude-plugin/plugin.json
  hooks/hooks.json
  hooks/register.tsx      the hooks, the commands, the tools, and the pane's drawing
  hooks/store.ts          the only module that speaks SQL
  hooks/program.ts        the program the plugin carries: which build, running a job, the home folder
  hooks/terminal.ts       pure: what /ledger-terminal says
  hooks/paths.ts          pure: how a folder's path is written
  hooks/whereabouts.ts    where a session belongs: its root's repository, the session it carries on
  hooks/capture.ts        the question dialog's answers, the topic question's answer
  hooks/backups.ts        the copy made before an upgrade: its name, having it made, its end
  hooks/beads.ts          the Tracker for bd: commands, output, refresh, detail
  hooks/commands.ts       why a command-line tool gave no answer, in words
  hooks/tiers.ts          pure: the tier views, counts, what is hidden, breadcrumb
  hooks/query.ts          pure: what query_ledger takes and answers
  hooks/tickets.ts        pure: what record_ticket takes, and a ticket's detail
  hooks/trackers.ts       pure: the person's tracker commands, filling them in, reading their output
  hooks/model.ts          pure: row labels, the texts Claude is given, tool input checking
  hooks/*.test.ts(x)      the plugin's own tests, every command stood in for
  integration/            store.ts through the real program, run by plugin-tests/, in files that run side by side
  types/index.d.ts        items, topics, ledger sessions, the Tracker interface, the $.state contract
  README.md, DEVELOPMENT.md
```

## 11. Checking it

- `claude plugin validate` and `tsc -p` on the plugin folder.
- `claude plugin test` over recorded inputs: `bd create` / `update` /
  `close` output, an answered and a dismissed question, every answer to
  the topic question, the `record_decision` cycle with a named
  project, `query_ledger` by each kind, status and scope with `bd` or the
  database failing, answering a decision from the pane (the
  prompt sent, the option rows' digits, `Something else…`, a sent draft
  recorded), and `tiers.ts` views at every tier, done hidden and shown.
- The same, for the person's tracker commands, with a made-up tool: settings
  that are missing, broken or hostile; a link outside `links`; an ID that
  starts with `-`; a status command that answers, fails, prints no JSON or
  never answers; and escape codes in what a tracker says.
- `store.ts` against a throwaway database: the schema, the migrations from
  recorded v1, v2 and v3 databases, two sessions migrating at once, a newer
  database opened or refused by its `oldest_reader`, an unknown kind left
  out, one ID in two trackers kept apart, the quoting of hostile text
  (quotes, newlines, `;`) in topic and session names, merge, clear at
  each tier, prune, an answer recorded and shown only while its decision
  is open, a failed check noted without touching the status, and two writers
  at once.
- A live session: `query_ledger` for one topic, open, closed and both, its
  items compared with a read-only SQL query of the same topic; then one
  decision by its ID.
- A live session: answer a decision by its digit and by Enter on an
  option, while Claude is idle and while a turn runs, and see the answer
  arrive bare and the detail read `awaiting Claude` until Claude settles
  it; answer one of another project and see Claude settle it with
  `project`; send one `Something else…` draft and discard another.
- A live session: answer the topic question with a new topic; create a
  bead and expand it; have Claude open and resolve a decision; start a
  second session, attach it to the same topic, and see the topic roll
  both up; continue the first session's ledger session from a third;
  merge, archive and clear a topic; see Claude told of each.
- An agent using the ledger's MCP server: answer its decision by an option and by
  `Something else…`, and see the agent told and Claude not; resolve, move and
  clear others of its items, and see it told of each.
- Two live sessions of one project, the first idle with its pane open: a
  decision the second opens, then resolves, appears in the first's pane
  within a few seconds; resolving it again from the first is refused with
  the outcome it has.
- A new Claude chat in Zed: the topic question comes as a form with the first
  message, and the chat is filed under the topic picked.

## 12. Before building: the repository

The ledger is built in its final home, so the repository is restructured
first. Each step that moves folders or edits `~/.claude/settings.json`
is shown and approved before it runs; nothing is deleted without asking.

1. **One marketplace for this repository.** Move
   `adversarial-review-pane/.claude-plugin/marketplace.json` to
   `.claude-plugin/marketplace.json` at the repository root, listing each
   plugin with a relative source (`./plugins/claude-code/<name>`).
   Update `plugins/claude-code/README.md`: it currently says each plugin
   is its own marketplace and that edits need a version bump. The current
   Claude Code reads a directory marketplace's relative-path plugins from
   the folder itself, so an edit needs only `/reload-plugins`. Verify
   that on this build before rewriting the README.
2. **Bring in `email-guard`.** Copy `~/.claude/mods/email-guard` to
   `plugins/claude-code/email-guard`, scan it for secrets, email
   addresses and local paths and clear what is found, add a README, and
   list it in the marketplace.
3. **Point the wovenspec plugins at the wovenspec repository.** Both are
   already committed under `wovenspec/plugins/claude-code/`, and those
   copies are newer than the ones in `~/.claude/mods` (their `DESIGN.md`
   and `DEVELOPMENT.md` are later edits). What Claude Code loads today is
   the older `~/.claude/mods` copy. Give the wovenspec repository its own
   marketplace for its plugins, on a wovenspec branch of its own, not
   mixed into unrelated work.
4. **Settings.** In `~/.claude/settings.json`, replace the
   `adversarial-review-mods` and `wovenspec-mods` marketplaces with the
   two repository marketplaces, and remove `CLAUDE_CODE_PLUGIN_DIRS`.
   Reinstall from the new marketplaces and confirm with
   `claude plugin list`.
5. **Retire `~/.claude/mods`.** Once every plugin loads from its
   repository, ask before deleting the old copies.

## 13. Settled by trial

Each was checked against a real run before the code that depends on it
was written.

- **`bd`'s output.** Recorded from `bd` 1.2.2 in a throwaway database:
  the forms §4.1 parses, ID-prefix matching, dotted child IDs, and
  `show --json` leaving out IDs it cannot find. `beads.ts`'s tests use
  these recordings as fixtures.
- **Subagent calls.** A probe plugin on `tool.call` for `Bash`, run under
  `claude -p` with a subagent, saw both calls: the main loop's with no
  `agentId`, the subagent's with its own, each with the command's
  output.
- **Drawing.** Settled from the API's own documentation: render hooks
  may await, and `$` calls are off the hook's budget (§8.3).
- **Session IDs.** A probe plugin logging `$.session.id()` at
  `session.start` and `prompt.submit`, under `claude -p` on Claude Code
  2.1.310, agreed with each run's own `session_id`: `--resume <id>` and
  `--continue` kept the ID, `--fork-session` got a new one. The API's
  documentation adds that a `/clear` goes on under a new ID with no
  `session.start`, which is why §6.1 looks the link up before each
  capture rather than once.
- **A conversation under a new ID.** Seen on Claude Code 2.1.354: a
  session's transcript ended with a `continued-in` record naming the new
  ID, and the new session's began with a `derived-from` record naming the
  old one, `via` `fork`. The new session ran in another process, which
  was told nothing of the old. One case only, so §6.1 falls back to asking.
- **Where a session is.** A probe under `claude -p` on Claude Code 2.1.354,
  after a shell `cd` into a repository nested in the project: `root()`
  stayed, and `cwd()` and `repo()` both followed the shell. `/reload-plugins`
  starts a plugin again only when its files have changed, by what its
  output says and by a wrong link that outlived three reloads.
- **The topic question's answer.** From the `AskUserQuestion` tool's
  types: the call's input carries each question's `header` and text, and
  the result's `answers` maps question text to the option picked or the
  "Other" text. A result carrying `afkTimeoutMs` was resolved by the
  idle timeout, not the person (§6.2).
- **Answers that Claude fills in.** Seen on Claude Code 2.1.358, with
  `answers` in the call's input: by itself Claude Code drops them and asks,
  in a terminal, under `claude --bg` and where a program answers
  permissions. With a `PreToolUse` hook that allows the call and returns
  its `tool_input` as `updatedInput`, no dialog came and the result had
  Claude's answers; a hook that only allows did not do that. Once the
  ledger's hook passed the call on without them, the result's `answers` was
  empty. A plain `claude -p` is not offered the tool. §4.2 follows from
  this.
- **Notes that Claude fills in.** The tool's types have `annotations` in the input
  and in the result, by question text, with `notes` in each. Seen on 2.1.358, with
  such a hook: a note of Claude's came back in the result, and did not once the
  ledger's hook left it out. A note that a program gave with its answer came back
  too. `questions` is the only other field in both; `metadata` is in the input alone.
- **Words in place of a pick, and refused calls.** Seen on Claude Code
  2.1.358. The terminal's dialog has `Type something else`, and what is typed
  there is that question's entry in `answers`, also beside other questions and
  with a multi-select; no choice there gives `response` or `followUp`. A program
  that answers permissions can give `response`, with `answers` empty. Questions
  submitted unanswered are left out of `answers`. Esc gives `isError`, even after
  a question was answered, and `Error: The user doesn't want to proceed with this
  tool use`. An unknown field, a missing one and a question put twice gave
  `isError` and a string that begins with `InputValidationError`, and no dialog.
  A `PreToolUse` hook that denies the call gives `Error: PreToolUse:…`: no dialog
  either, but its question is recorded, as a hook may have asked in its own way.
- **Pressing a selected row.** From the `Button` element's
  documentation: every press raises `onPress`; which row is selected is
  the plugin's own state, so a press handler decides between selecting,
  drilling and expanding (§5.1).

- **`bd show` as text.** Recorded from `bd` 1.3.1 in a throwaway
  database: piped, `bd show <id>` prints no color whether or not
  `NO_COLOR` is set, wraps its description at a fixed width whatever
  `COLUMNS` says, and pads lines with trailing spaces; an ID it cannot
  find exits 1 with the message on standard error and nothing on standard
  output. §5.3 trims each line and rewraps to the pane. The same run
  confirmed that 1.3.1 prints every form §4.1 parses exactly as 1.2.2
  did.
- **Desktop spares.** Seen in the ledger: a session started in
  `~/.claude/spares/spare-Au9RRX` was taken up 28 seconds later in
  another project with the same session ID, did all its work there, and
  stayed filed under the spare, never asked the topic question. Then
  watched with a probe logging each hook (Claude desktop, 2026-10-26):
  `session.start` came with the spare's folder as `cwd` and root,
  `isInteractive` false and no surface; about a second later
  `session.attach` came for a `desktop` client, by when `$.session.cwd()`,
  `root()` and `repo()` already answered the project; the first
  `prompt.submit` came a tenth of a second after that, and there was no
  second `session.start`. A terminal session started in the project the
  ordinary way, interactive with a `terminal` surface. §6.1 and §6.2
  follow from this.
- **The focus ring and the selection.** Logged with a probe on every
  `ui.focus` and every change of the pane's `isFocused`: Tab moves the
  ring row by row (`origin: person`), and no `ui.press`
  comes with them, so a row the ring is on was not selected and its keys
  were not drawn. About a second after the ring reached an item, the
  person pressed `m`, and the pane lost the keyboard with nothing pressed.
  A second probe logged `ui.scroll` as well: with 42 rows of content in a
  39-row window, every arrow press was a scroll (`by` ±1) before and
  after `m`, while Tab moved the ring row by row; `$.ui.focus` onto the
  ring's own row answered `{}` and moved nothing. §5.1 follows from this.
- **The ring keeps its place by number.** With 2.1.357, on a Mac and on Windows:
  Tab onto a decision drew its four keys above, and Enter then pressed `show done`.
  Moving the ring only once those are drawn keeps it on the row, and Enter opens it.
  A busy computer may draw later than the plugin waits, so 250 ms after, the ring is
  put on the row again, unless it has moved since. A field's `autoFocus` takes the
  ring only while the person has never moved it: after Tab and `r`, what was typed
  went to Claude's prompt, so the plugin moves the ring onto a field it opens. §5.1
  follows from this.
- **Rows wrap.** Tried in the terminal: a `Button` whose plain `label`
  is wider than the pane wraps onto the rows beneath, and so does one
  whose child is a `Text`; the docs say neither. §5.2 follows from this.
- **Refreshing by `bd list`, not `bd show`.** Measured in this
  repository's own database with `bd` 1.3.1: `bd show --json` costs
  about 3.5 seconds a bead (1 bead 3.4 s, 3 beads 11.2 s, 15 beads
  54 s), so a refresh of more than about four outlasted the timeout;
  `bd list --json --all --id` answered the same 15 in 3.7 s, and 60 in
  0.4 s in a throwaway database. In that database, with the flags of §3,
  it returned exactly what `bd show` did for open, in-progress, blocked,
  deferred, pinned and closed beads, an ephemeral bead and a dotted
  child, leaving out an ID it could not find. Without `--limit 0`,
  `--limit 2` cut three IDs to two, so the default of 50 would cut a
  longer list; without `--include-ephemeral` the ephemeral bead was left
  out. With no database it exits 1 with the reason on standard error.
- **A key's description shows on hover, beneath the bar.** Tried in the
  terminal: a hover reveal fires as the pointer rests on a key, with no
  click, and goes when it leaves. A card drawn `position: "absolute"`
  above the key was painted over by the keys drawn after it, covered the
  key so it could not be clicked, and lost its top edge at the pane's
  top, where the bar sits. A line in the flow beneath the bar, revealed
  through a hover `scope` the key's Box joins, read cleanly and left the
  key pressable; the rows below move down while it shows. `?` cannot be
  the list's key: a pane hotkey is a digit or a lowercase letter.
- **A plugin's own prompts.** A probe plugin (Claude Code 2.1.336,
  terminal, 2026-12-05) submitted prompts from a pane `Button` with
  `$.prompt.submit`, and had a `prompt.submit` hook attach a context
  block naming each prompt's `origin` it heard. The hook heard the
  engine's own notice (`task-notification`), and none of the plugin's
  four prompts: a plugin's own hook does not hear what it submits. With
  `asUser: true` the model read the text bare; without it, under "The
  submit-probe plugin sent a message:" and a line saying the plugin
  speaks in the person's place. Two prompts submitted in one press, the
  session idle, arrived together as one turn, in the order submitted.
  Another plugin's hook does hear them: with the probe still loaded,
  ledger-pane's answers reached its hook as `{ kind: 'plugin', name:
  'ledger-pane', asUser: true }`, and a reply the person sent from the
  prompt box as `composer`. §5.6 follows from this. That a prompt submitted during a running turn
  waits for idle is the API's documented behavior, not tried here.
- **A subagent's turns.** Since 2.1.299 Claude Code raises `turn.start` for a
  subagent's turn as well, with its `agentId`, as it raises `turn.complete`. The
  plugin took such a start for the chat's, but not such an end, so the chat counted
  as busy until its own next turn had ended: in one chat, all eleven answers given in
  the program's view after a subagent had been woken in an idle chat were held back,
  and ten never came. §5.6 follows from this.
- **Who is at a session in the background.** Tried on 2026-12-31 with Claude Code 2.1.358 and a probe
  plugin. `claude --bg` sets `CLAUDE_JOB_DIR`, and so does `/bg`, which goes on under a new session ID and
  without a first prompt. The session calls itself interactive, with a terminal as its surface. Its first
  prompt, also with `--resume`, came with the origin `composer`, as typed text does. `claude attach` raised
  no event, and `CLAUDE_CODE_SESSION_ATTENDED` stayed `0` while somebody was attached. `prompt.edit` fired
  once they typed, and never for the prompt it was started with. How a question finds its chat follows from this.
- **A recalled entry of the history.** By Claude Code's types and its changelog, `prompt.change` is raised since 2.1.300
  where the prompt box changed and no `prompt.edit` carried it, with who did it in `origin`. A plugin that names an event
  that Claude Code does not know is not loaded at all; 2.1.348, the oldest version supported, takes this one. Not tried in
  a terminal that is attached to a chat in the background. §3.3 follows from this.
- **Which process a session is in.** Tried on 2026-12-31 with Claude Code 2.1.358 and a probe plugin: a session of
  `claude -p`, then resumed under the same ID. `CLAUDE_PID` in what `$.process.hookEnv()` gives was each time the
  session's own process, another for each of the two. `$.env.get('CLAUDE_PID')` gave that of the Claude Code from whose
  shell both were started, so it tells nothing.
- **After the person stops Claude.** Tried on 2026-12-26 with Claude Code 2.1.358 in
  chats of their own: after Esc, `$.prompt.submit` is dropped, `the session was stopped and
  nobody has sent input since`, for an answer from the view given before or after it, three
  times of three, and once for an option pressed in the pane. `consent` marks a prompt as
  the answer to a press on the plugin's own element; given with the prompt after the press's handler had
  returned it changed nothing, twice. Submitted while the handler was waited for, `onPress`
  returning its promise, the prompt went in 40 ms later, and Claude answered it.
  So it did with 2.1.348 too, the oldest version supported. §5.6 follows from this.
- **Answers in a batch, live.** Tried on 2026-12-26 with Claude Code 2.1.358, a home and ledger for each
  chat. Three answers, given in the view or half there and half in the pane, came in one prompt, also while a
  subagent was at work. Three given while Claude was in a turn that raised a fourth question
  stayed held, and all four came once that was answered. `b` in the pane sent two of three. After a `/clear` the
  answer given in the pane went to the new chat, and the view's stayed for the old one. A 3.1.4 pane on the same ledger
  opened it, did not show what was held, and its own answer to such a decision put the held one aside.
- **What a write leaves on the files.** Tried with `sqlite3` 3.54.0 on macOS,
  a process for each script as the plugin runs them: every write changed the
  size or modified time of the database or its `-wal` file, whether or not
  another connection was open. A read (but for an empty `-wal` file), `PRAGMA journal_mode = WAL` on a
  database already in it, and an `UPDATE` matching no row changed neither.
  `PRAGMA data_version` cannot serve: it compares only within one connection.
  §8.4 follows from this.
- **Claude in Zed.** Seen with `claude-agent-acp` 0.119.2 and Claude Code
  2.1.355 and 2.1.356: the ledger's tools work and the first prompt reaches the
  hook, but `isInteractive` is false and nothing attaches. Both running chats had
  `CLAUDE_CODE_ENTRYPOINT=sdk-ts` and
  `CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS=1`; the adapter's source sets the second
  for every chat. A `claude -p` run by the Bash tool of a session with both had
  both too, and `CLAUDE_CODE_CHILD_SESSION=1`, which the outer session had not.
  None of these is documented. Were either of the first two to go, these chats
  would again not be asked; were the third, a run inside one would be. Asked, the
  chat put `AskUserQuestion`, Zed drew it as a form, and the answer reached the
  hook as a terminal's does. By the adapter's source, text typed beside a picked
  option is a note and leaves the answer as it is. §6.2 follows from this.

## 14. Roadmap

*Supported-with-audit*: built and covered by the automated checks of §11,
with the live-session check of §11 still to run.

| Capability | Status | Bead | What's needed in code |
|---|---|---|---|
| Capture beads from `bd` commands | Supported | | |
| Capture decisions from the dialog and `record_decision` | Supported | | |
| Resolve, drop, reopen, promote, untrack from the pane | Supported | | |
| Answer a decision by its option in the pane, sent to Claude at once | Supported-with-audit | ps-fif | Live check (§11) of an answer queued during a running turn, and of a decision of another project settled with `project` (`project` was used live by name within this one); the rest was done live |
| Tell Claude of the person's pane changes | Supported | | |
| Schema v2 and migration from v1 | Supported | ps-8be.2 | None: migrated the author's own database in use |
| Clear one settled item | Supported | ps-7ui | None: a closed bead and a resolved decision cleared live |
| Key descriptions on hover, and `h` to list them | Supported | ps-dvp | None: hovered and listed live |
| Schema v3: the opening prompt kept whole and shown collapsed | Supported-with-audit | ps-7ry | Live check: a new session's prompt kept and opened in the pane |
| Ledger session per Claude Code session, auto-named | Supported-with-audit | ps-8be.3 | Live-session check (§11) |
| Topic question at session start | Supported | ps-8be.4 | None: answered in a live session |
| Drill-down pane across the four tiers, hiding what is done | Supported-with-audit | ps-8be.5 | Live-session check (§11) |
| `query_ledger`: tickets and decisions by status, scope and topic | Supported | ps-rff | None: open, closed and both compared with SQL live, and a decision looked up by its ID |
| Create, rename, attach and move topics from the pane | Supported-with-audit | ps-8be.6, ps-s1e.1 | Live-session check (§11) of rename and move; create and attach were done live |
| Merge and archive topics | Supported-with-audit | ps-s1e.1 | Live-session check (§11) |
| Continue an earlier ledger session | Supported-with-audit | ps-s1e.2 | Live-session check (§11) |
| Clear a session, topic or project | Supported-with-audit | ps-s1e.3 | Live-session check (§11) |
| Prune empty ledger sessions | Supported-with-audit | ps-s1e.4 | Live-session check (§11) |
| Expand a ticket's or decision's detail | Supported-with-audit | ps-y6n.3 | Live-session check (§11) |
| `Tracker` interface with `bd` behind it | Supported | ps-y6n.2 | |
| Bead refresh in one `bd list` call; a failed refresh shown | Supported | ps-326 | |
| Move one item by cut and paste | Supported | ps-0t1 | None: moved into a session and into a new session under a topic, live |
| Link on first use; follow the root; desktop spares filed where taken up | Supported | ps-boy | None: a desktop session taken up from a spare was asked and filed in its project, live |
| Tickets of any tracker with `record_ticket`, marked done and reopened from the pane | Supported | | None: recorded, expanded, marked done and reopened, live |
| Tracker commands the person configures, for status and content | Supported-with-audit | | The README's `glab` entry; its `gh` entry refreshed and showed tickets, live |
| Schema v4, and living with other versions through `oldest_reader` | Supported | | None: a database in use was upgraded live with no row lost, after a copy of it was migrated (671 items, 1,053 events, 15 topics, 21 sessions), every row compared both ways and equal, integrity and foreign keys clean |
| A copy of the database before an upgrade, deleted when its time is up | Supported-with-audit | ps-98h | The next upgrade on a person's machine: only the test kit has shown the pane's line |
| A decision settled once, the later attempt told how | Supported-with-audit | ps-4vi.1 | Live check (§11) |
| An open pane shows what other sessions and tools write | Supported-with-audit | ps-4vi.2 | Live check (§11) |
| The topic question in an IDE's Claude chat | Supported | ps-cyi | None: asked and answered in Zed's own form, live |
| Items another agent raised: answers saved for it, the person's changes told to it, word left by a clear | Supported-with-audit | ps-85g | Live check with the ledger's MCP server (§11) |
| The ledger's rules as shared cases, `contract/ledger-pane` | Supported | ps-85g.1 | None: run by `contract.integration.ts` |
| Capture of other trackers' tickets from the shell | Deferred | | A module implementing `Tracker` for each |
| Nested topics | Deferred | | Not wanted: topics are flat by design |

## 15. Change log

- **2026-10-25.** Organized the ledger into all projects → project →
  topic → ledger session. Ledger sessions are distinct from Claude Code
  sessions and may be shared by several. Topics are flat and the
  person's alone to create, attach, rename, merge, archive and clear;
  Claude asks the topic question at session start and the plugin acts on
  the answer. Clearing deletes a tier's rows and never touches `bd`. A
  finished session folds but is kept. Item detail expands in place. Other
  trackers are left to a `Tracker` interface, not built. Work is tracked
  as beads from here on.
- **2026-10-25, later.** Built to this plan. Trials settled session IDs
  across resume, fork and `/clear`, the topic question's answer, and
  `bd show` text (§13). The topic question rides on the first prompt's
  context rather than the system prompt, so it is sent once; a dialog the
  idle timeout resolved files nothing. Pane hotkeys are single lowercase
  letters, so clearing is `k`, and `s` unfolds archived topics with the
  rest of what is folded.
- **2026-10-26.** Bead states are refreshed with one `bd list --json
  --id` call instead of `bd show --json`, which took seconds a bead and
  timed out on more than about four, leaving their statuses stale
  without a word (§13). A refresh `bd` does not answer is now shown in
  the pane until one succeeds.
- **2026-10-26, later.** A session is linked on its first use rather
  than at session start, and linked again when its root moves, so a
  Claude desktop spare is filed in the project it is taken up in, and
  one never taken up leaves nothing; a client attaching makes the session
  interactive, so a taken-up spare is asked the topic question (§6.1,
  §6.2, §13). Pruning also drops old empty projects. Tracked beads are
  no longer refreshed at session start, which no longer knows the
  project; the pane refreshes them as it opens.
- **2026-10-26, last.** One item can be moved to another ledger session,
  or to a new one under a topic, by cut and paste on `m` (§6.7); `m` on a
  topic still merges when nothing is held. The focus ring's row is the
  selected row, so the keys act where the ring is (§5.1).
- **2026-10-27.** Rows are drawn whole and wrap, rather than being cut
  to the pane's width. A session's name is no longer cut from its first
  prompt: it is the date, and the first prompt is kept whole (schema v3)
  and shown in the session's view, folded until opened (§5.2, §6.1,
  §8.2).
- **2026-10-27, later.** One settled item can be cleared on its own with
  `k`, after a confirmation; an outstanding one is still let go by `d`
  (§6.5).
- **2026-10-27, last.** "Fold" said neither what was hidden nor how to
  get it back. The `s` key reads `show done` / `hide done`, a hidden
  count of settled items says "done items", and the opening prompt is
  collapsed and expanded rather than folded (§5.2, §5.4).
- **2026-10-28.** The keys follow the tier. `n` is shown only where
  topics are listed, the project tier, since topics do not nest. `t`
  acts only on a session row or the session shown, never on this
  session from elsewhere, and says what it does: `add to topic` for an
  Unsorted session, `move to topic` for one in a topic, whose picker
  leaves out that topic and offers Unsorted (§5.4).
- **2026-10-28, later.** Each key has a line on what it does, shown
  beneath the bar while it is hovered, and `h` lists every shown key's
  line for the keyboard (§5.4, §13). `z` reads `unarchive` on an
  archived topic.
- **2026-12-05.** A decision's options can be answered from the pane:
  pressing one, or its digit, submits the answer to the session the
  pane is open in as soon as it is idle, naming the decision by its
  place in the ledger; `Something else…` drafts a reply in the prompt
  box instead, and a reply sent is shown with its text. Neither resolves
  the decision: the agent decides whether
  the answer settles it, and `record_decision` `resolve` and `drop` take
  a `project` so it can settle one of another project. Until it does,
  the decision's detail shows the last answer sent (§4.3, §5.3, §5.4,
  §5.6, §8.1).
- **2026-12-05, later.** Built and checked live. A press tells the plugin
  nothing of how it was made, so any press of an option answers at once;
  options are not selected first (§5.3). A plugin's own `prompt.submit`
  hook does not hear what it submits (§13), so pane changes do not ride
  along with an answer. A reply sent from `Something else…` is kept whole
  as a `replied` event and shown beneath the awaiting line (§5.3, §5.6,
  §8.1).
- **2026-12-18.** The pane's background can be transparent: the
  `background` option sets the default, opaque as before, and
  `/ledger-background` switches it for the session (§5, §7).
- **2026-12-21.** Version 1.0.0. Claude reads the ledger with a tool of its
  own, `query_ledger`, which lists beads as well as decisions, settled as
  well as open, and any topic of the project, as IDs and titles, and gives
  one decision in full by its ID (§4.4). It replaces
  `record_decision`'s `list`, which is removed: a breaking change, hence
  the major version. The database is unchanged.
- **2026-12-21, later.** Version 2.0.0. A ticket replaces the bead as the
  general item, identified by project, tracker and ID; a bead is a ticket
  of `bd`'s and is captured, refreshed and shown as before (§2.1, §3).
  Claude records other trackers' tickets with `record_ticket` (§4.5), and
  `query_ledger` lists them and looks one up by its ID (§4.4). The person
  may configure commands that fetch a ticket's status and content (§9.1,
  §9.2), marks a ticket its tracker cannot be asked about done with `r`, and
  reopens any settled one with `o` (§5.4). Text from a tracker is drawn as plain
  text, and long details are cut (§5.3). Schema v4 records the oldest
  version that can still use the database (§8.1, §8.2); 1.0.0 cannot, a
  breaking change, hence the major version.
- **2026-12-21, last.** Version 2.1.0. The database is copied before it is
  upgraded, and not upgraded without a copy; the copy is kept as long as
  done items are (§8.2). Until now the README asked the person to copy it.
  A session stays in its project when its shell is in a repository nested
  there, and a conversation that goes on under a new ID begins in its old
  topic without asking (§6.1).
- **2026-12-22.** Version 2.1.1. Beads made in a shell loop or function are
  captured (§4.1), and an unknown key in the tracker settings is named in
  the pane (§9.1).
- **2026-12-22, later.** Version 2.2.0. Every tool that shares the ledger
  opens its file directly, through this plugin's store code: `sqlite3`
  makes writers take turns, and up to 24 processes writing at once lost
  nothing. A background service was not wanted, since it would have to be
  installed and kept running. Two gaps around the writes are closed: a
  decision is settled only once, the later attempt being told how it stands
  (§4.3, §5.4), and an open pane shows what other sessions and tools write
  without waiting for a turn to end (§8.4).
- **2026-12-22, last.** Version 2.3.0. A Claude chat in an IDE such as Zed is
  asked which topic it belongs to, as a terminal's is (§6.2). Until now it was
  taken for a scripted run and stayed in Unsorted.
- **2026-12-22, version 2.4.0.** Ready for items raised by agents other than
  Claude, through an MCP server that will use the same database. An answer to
  one is saved for its agent and not sent to Claude (§5.6), the person's changes
  to it are told to that agent (§5.5), and a clear leaves it word of what it had
  not been told (§6.5). An answer from before a decision was reopened no longer
  counts, and pruning keeps one that stands (§5.6, §6.6); both hold for Claude's
  own decisions too. The rules both programs must follow are kept as cases that
  each runs, in `contract/ledger-pane`. The database's schema is unchanged.
- **2026-12-22, version 2.4.1.** From a live test of 2.4.0. An answer sent from
  the pane tells Claude the person's changes it has not heard of, such as the
  reopening of the decision answered (§5.6); they used to wait for the next
  typed prompt. Editing a settled decision is refused with how it can be
  reopened, as settling one again is. A lookup of a bead deleted from `bd` says
  so, and no longer points to `bd show` (§4.4).
- **2026-12-22, version 2.4.2.** A reply to another agent's decision that cannot
  be saved stays in its field, to be sent again or copied (§5.6). It used to be
  lost.
- **2026-12-23, version 2.5.0.** An answer the person gives outside Claude Code
  reaches the Claude chat that asked: every interactive session looks for those
  that wait for its chat and sends them, one to a turn (§5.6, §8.4). It is for the
  `ledger-pane` program's view, which can start no turn of Claude's. As in the view,
  a decision reworded since the person read it is not resolved or dropped (§4.3).
- **2026-12-23, version 2.5.1.** A question Claude raised with no options can be
  answered from the pane: it has the `Something else…` row too (§5.3).
  Claude is told that it can add a ticket or bead that already exists (§4.5).
- **2026-12-23, version 3.0.0.** The plugin carries the `ledger-pane` program and
  runs it where it ran `sqlite3`, `grep`, `mkdir` and other commands that
  Windows lacks (§8). Folders are written as git writes them, beads are captured
  from PowerShell too, and no placeholder is filled in after a Windows shell
  (§9.1). It needs Claude Code 2.1.357. The database's schema is unchanged.
  With the keyboard, Enter after Tab acts on the row it is on, and a field that
  opens takes what is typed (§5.1).
- **2026-12-23, version 3.0.1.** Works from Claude Code 2.1.348 on. 3.0.0 asked for
  2.1.357, the version it was made with, and so was off in Zed, whose Claude agent
  brought 2.1.355.
- **2026-12-23, version 3.1.0.** `/ledger-terminal` puts the `ledger-pane` program
  at a path that stays and says how to start its terminal view; the plugin keeps that
  copy up to date (§7, §8). The program has the plugin's version, no longer one of
  its own. Its view moves items as the pane does (§6.7), by the same shared cases.
- **2026-12-24, version 3.1.1.** For the program's terminal view: a key pressed as the
  window changes its size acts at once, and settings that PowerShell wrote are read.
  The plugin's own code is unchanged.
- **2026-12-25, version 3.1.2.** For the program's terminal view: its top line counts what
  is open where the person is, in the pane's words. The plugin itself is unchanged.
- **2026-12-25, version 3.1.3.** The ledger's program and the `git` lookups start in the
  plugin's folder and no longer in the shell's, which may have been deleted.
- **2026-12-26, version 3.1.4.** A subagent that works in the background no longer
  holds back the answers given in the program's view: only the chat's own turns count
  (§5.6, §13).
- **2026-12-26, version 3.2.0.** The person can answer in a batch, in the pane and the
  program's view (§5.7), which the ledger's schema 5 holds; versions from schema 4 on go
  on opening it. All answers that wait for a chat go in one prompt, and Claude is reminded once of what it
  leaves open of several (§5.6). One pressed in the pane is written before it is sent, and goes in even
  after the person stopped Claude, as the answer to their press (§5.6, §13).
- **2026-12-27, version 3.5.0.** The program's view tells when the chat that asked is closed,
  and gives its decisions to an open one (§5.6). It opens at a topic, and `read` gives the
  topics of chats and tickets. The database's schema is unchanged.
- **2026-12-28, version 3.7.0.** The person's questions for the agent (§3.3), in tables of their own that the
  ledger's schema 6 adds; versions from schema 4 on go on opening it and leave them alone. `/ledger off` and `/ledger on`
  turn the plugin off and on again (§5). The program's view is a screen that foreman's view can hold.
