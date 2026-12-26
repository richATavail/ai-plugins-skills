# Answers in a batch

Status: approved, 2026-12-26 (D-ECD5). For ledger-pane 3.2.0, plugin and program.
Decided so far: D-C4SK (per chat), D-4V94 (one shared switch), D-RK77 (held apart, one message, one reminder),
D-M3T0 (with the mend for answers after Esc).

## Intent

Someone who answers several questions in a row races the agent: it starts to act on the first answer while they are
still at the third. They want to answer in peace, change their mind, and have the agent get it all at once.

## Goals

- A batch mode, off by default. While it is on, answers are held and no agent sees them.
- An agent gets its held answers in one message: when the person leaves the mode, or once none of its own questions is
  left. So a batch cannot be forgotten.
- Without the mode too: answers that wait because Claude was busy go in one message, no longer one to a turn.
- No answer is lost when Claude Code will not take it, as after Esc.

## Non-goals

- Holding anything but answers. Resolving, dropping, moving and the rest act at once, as today.
- Claude Code's own question dialog, which already sends its answers together.
- Starting Claude after the person stopped it. That Claude Code refuses it is right.

## Approaches

1. **Held answers in a table of their own** (chosen). Nothing that reads answers today finds them, neither
   `query_ledger`, nor the MCP server, nor an older version.
2. Among the events, marked as held. Every reader has to heed the mark, and older versions would not: they would show
   or send them early.
3. In the window's memory. The view and the pane could not share them, and closing the window would lose them.

## What the person sees

```
 Batch on: 3 answers held · b send
 S-S83G  Dec 8                            3 held, 2 left
   ✎ D-7PQF  init with a dead link          → Yes, these words
   ✎ D-08XA  the `strict` parameter         → Keep it
   ✎ D-TGRH  crash reports on Windows       → Leave them
   ? D-GWW0  post the issue to SurrealDB
   ? D-QH12  init --docs and node_modules
```

The same in the terminal view and in the pane:

| Key | On | Does |
|---|---|---|
| `b` | anything | Turns the mode on. Pressed again it sends all held answers, in every project, and turns it off |
| `1`–`9`, `Something else…` | an open decision | Holds that answer; answering again replaces it |
| `w` | a decision with a held answer | Takes that answer back |
| `w` | a project, topic or session row | Takes back all held beneath it, after a `y` |

- The first line stands at every tier while the mode is on, so that it is not forgotten.
- `Something else…` opens a field in the pane while the mode is on, for Claude's questions too. Today it fills the
  prompt box, from where the reply would go at once.
- A held answer is told apart from a sent one: `Held: (b)` above the options, not `Answered (b) · awaiting Claude`.
- Quitting the terminal view with answers held asks: `b` sends them, `q` keeps them for later, Esc stays. Ctrl-C keeps
  them.
- A session that starts while the mode is on says so, and how many answers are held.

## When a batch goes

- **Leaving the mode** sends everything held.
- **The last question.** Questions belong together by the chat that *raised* them: a set. Once each open decision of a
  set has an answer, held or sent, the held answers of that set go. Tickets do not count.
- **Not while the chat is in a turn,** since it may be about to ask more. The plugin in the chat that *gets* the answers
  decides it, when that chat is idle. For an agent that is not Claude Code nobody can tell, so the
  last answer decides it at once.
- The mode stays on afterwards. For a chat with a single question, an answer goes at once.
- A Claude chat that is not running gets its answers when it is next opened, as today.
- An answer goes where it goes today: from the view to the chat that raised the question, from a pane to the chat the
  pane is beside. The two are mostly the same chat. Where a pane answers another chat's questions, its own chat
  gets each set once that is complete, and two sets that are complete go in one message. Whether the other chat is in a
  turn cannot be told from there. A set answered partly in the view and partly in a pane goes as a whole, each
  answer to its own receiver.
- After a `/clear` the pane is beside a new chat, and the answers given in it go there, held or waiting: the
  plugin, which saw the change, gives them the new chat's ID. A question asked before the `/clear` stays in the set of the chat
  that raised it. An answer from the view still goes to that older chat, as today.
- The counts on a row are of what is in it. A ledger session mostly holds one chat's questions; where it holds more,
  a set may go before the row says `0 left`.

**What changed meanwhile.** A held answer is tied to the wording the person read. If the question is reworded, the
answer is not sent and the question counts as open again. The row says so and keeps showing the old answer, also after
the mode was left, until the question is answered anew or settled, or `w` takes it back; it counts as held no longer.
If the question is settled, dropped or cleared, its held answer goes with it. A view or pane that is open then says so;
if none is, nobody does, and the settled question shows how it was settled. For an answer already sent that waits for
its chat, today's rule stays: rewording puts it aside.

## What Claude gets

One answer reads as it does today. Several:

```
From the ledger pane: answering 3 decisions, all still open. Settle each one, or say what keeps it open.

1. D-7PQF in wovenspec › code-spec-changes › S-S83G "Dec 8"
Question: …
Answer: Yes, these words

2. D-08XA in …
```

The person's other changes follow, as today. The section of the system prompt that explains such a prompt covers both
forms.

**The reminder.** Claude has passed over one of two answers that came together. So when the turn begun by a message with
several answers has ended, and a decision in it is still open, not reworded, with no newer answer held, and its ID is not in Claude's last words,
the plugin sends one line naming those. Once for each message, never after a turn that was interrupted, and not as the
person's words. A single answer gets no reminder.

## Answers that Claude Code will not take

Every answer is written to the ledger as waiting before it is sent, one pressed in the pane too, which today is lost
when it is refused. One that is refused waits as before, and goes once the chat's next turn has ended. The toast says
that: `Not sent: <Claude Code's reason>. Your answer waits, and goes once Claude's next turn has ended.`

Tried live on 2026-12-26 with Claude Code 2.1.358: after Esc it refuses the plugin's prompts until the person does
something in that chat. Its `consent` marks a prompt as the answer to a press on the plugin's own pane. It did
not help while the press handler returned before the prompt was sent. To be tried once more with the prompt sent inside
the handler; used if it works, left out if not. It does work, with the handler waiting for the prompt, on 2.1.348 as on
2.1.358, so a press in the pane sends what waits even after Esc. It is never used for an answer from the view, which is no such press.

## Storage

Schema 5 adds two tables and changes none, so `oldest_reader` stays 4 and older versions go on opening the ledger.
The copy before the upgrade is made as always.

- `held_answers`: one row for a decision, with whom it goes to, option or reply, its words, when the question had last
  been reworded as the person read it, and when it was given.
- `batch`: one row, on or off.

Sending a batch moves its rows into `events` as ordinary waiting answers, in one transaction, and the plugin takes all that
wait for its chat in one more. So no agent ever sees half a batch.

An older plugin that finds sent answers sends them one to a turn, as it does now. An older view or pane does
not know the mode: an answer given there goes at once. The release notes say to restart open views and reload sessions.

## Shared cases

New steps in `contract/ledger-pane/written/`, run by the plugin and the program: holding, replacing and taking back;
sending all; sending a chat's once none is left; a question reworded, settled or cleared meanwhile; and that
what an agent reads never shows a held answer.

## Settled by me, to be checked by the reader

- The keys `b` and `w`, which are free in both.
- One switch for the whole ledger, not one for each project.
- The mode stays on after a batch has sent itself.
- The reminder is for messages with several answers only.

## Left to the builder

Colors and exact wording, how the pane and the view learn of the switch (the ledger's files change, which both look
for already), and the names in code.
