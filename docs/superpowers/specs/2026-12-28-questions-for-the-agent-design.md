# Questions from the person to the agent

Status: put to the person for approval, 2026-12-28. When the agent takes them up, and that urgent ones are kept here as well,
is the person's choice (D-YRQ7), and so are the step to a bead and the plan's identifier. The rest is proposed.

## Intent

The ledger holds what the agent asks the person. The other direction is missing: the person thinks of something that is not
important now. Typed into the chat, it breaks into what the agent is doing; kept for later, it is forgotten, or lost in the
transcript. The person wants to put it down at once, have it answered when it suits the work, and find it again.

## Goals

- Putting a question down takes a key and a line of text, and costs the agent nothing at that moment.
- It is answered without being asked for again, and outlives compactions and sessions.
- It is found again outside the transcript, an urgent one too.
- One that turns into work shows where that work is.

## Non-goals

- A second chat. Talk that goes to and fro belongs in the chat.
- Questions to a subagent, or to another tool's agent over MCP.
- A due date, an order or a priority besides urgent.

## Anti-goals

It has failed when questions break into work though none is urgent; when they pile up and nobody says so; when the agent
closes one that the person did not see answered; or when the ledger needs foreman for any of it.

## Approaches

1. **In the ledger, as a new kind of item** (proposed). It has projects, topics and sessions already, a pane, a terminal view, and a
   step from a decision to a bead. It works without foreman, and comes into foreman with the built-in tab.
2. In foreman, beside the flags. Quicker to build, but only for whoever has foreman, and a second place for questions.
3. As beads from the start. Every passing thought would be a ticket, and nobody would answer it in words.

## What the person sees

A tab of its own in the ledger, **For the agent**, in the pane and in the terminal view:

```
 For the agent 3
 ? Q-4KD2  Why do we keep two copies of the settings reader?        waits        2 h
 ! Q-8MW1  Is the Windows build signed?                             urgent       1 min
 ✓ Q-1TR7  Could the export take a date?            answered · ps-c1x · plan P-2 D
```

- `n` begins one, from any tab of the ledger. From foreman's board the same key does it, with the selected piece noted in it.
- Enter shows it whole, with the answers. There the person can write more, which makes it wait again, or close it.
- `!` marks it urgent, or takes that back.
- `p` makes a bead of it, after a yes, as it does for a decision in the pane today. The question then shows the bead and how it
  stands. It no longer waits for an answer, and stays on the list until the person closes it.
- **The plan.** Once a row of foreman's plan has that bead, the question shows the row, `plan P-2 D`. foreman tells the ledger, through the
  ledger's own code; the ledger only keeps the text, and calls nobody. In the ledger by itself it is text. In foreman's Ledger tab
  Enter on it goes to that row, because foreman is there already.
- An answer is marked as new until the person has opened it.

## When the agent sees them

- **When one is put down: nothing is sent.** Its page from foreman, and the ledger's tool, say how many wait.
- **At a natural pause** it gets those that wait, in one message, and answers through the ledger's tool. A pause is when a piece or
  wave has landed, where foreman runs and adds them to the message it sends then; or when the chat has been idle for two
  minutes with no agent at work. What waits is told once, not at each pause.
- **An urgent one goes to it at once**, as if typed in the chat, and is kept here all the same.
- A question belongs to the topic the person is at, and goes to the open chat that coordinates there, else to the one last used
  in that topic. With no chat open it waits for the next one of that topic. The list says who will get it.
- The agent can answer, name a bead that it made at the person's wish, and ask back. It cannot close a question, and an answer is no approval of
  anything.
- One that has waited for more than a day is marked so, for the person.

## Record

A new kind of item with IDs `Q-XXXX`, in the ledger's file, with its answers as events, in the way decisions have theirs. Programs of the
ledger from before it skip a kind they do not know. Whether the file's form has to change is found out first; if so, it changes only by adding.

## What has to be shown to work

- Nothing reaches the chat when one is put down, and an urgent one does at once, also in the middle of a turn.
- After a compaction, and in a new chat of the topic, what waited still waits, and is told once.
- With two chats open in one project, only one gets it.
- An older ledger program works on a file that has questions, and leaves them as they are.
- A bead is made only after a yes; where `bd` is missing, that is said and the question stays.
- The row of the plan comes, changes and goes with the plan; without foreman nothing is missing.

## With it, in foreman

Every key named in foreman's bottom lines can be clicked, and does what the key does, those of a yes or no and of a text field too. The
ledger and the reviews have this already, and foreman follows their rules for double clicks and for keys that changed under the pointer.
