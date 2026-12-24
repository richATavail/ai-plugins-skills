# Moving items in the terminal view

Status: approved by the person, 2026-12-23 (D-FWFG, D-2GSE), for 3.1.0.

## Goal

A person who works in the terminal view can put a decision or ticket where it belongs, as
in the plugin's pane, without going there.

## Non-goals

- Moving a whole ledger session to another topic, and making, renaming, merging or
  clearing topics. These stay in the pane for now, and the README says so.
- Moving an item to another project. IDs are unique in one project only.
- A tool for agents: only the person moves an item.

## Approaches

1. **The pane's way: `m` holds an item, `m` again puts it down** (chosen). One habit for
   both, the target is reached by the keys one knows already, and it needs no new screen.
2. A list of topics and sessions to choose from. Quicker with few of them, but a project
   may have dozens, and it is a screen the pane does not have.

## What the person does

- `m` on an item, open or settled, holds it. A line above the keys names it until it is
  put down: `Moving D-7K2M "Which store?". Go where it belongs and press m; x lets it go.`
- The hold outlasts going up, into a topic, or to another project and back. It ends when
  the item is gone, and with the view.
- `m` again puts it where the selection is:

| Selected | It goes |
|---|---|
| A ledger session | Into that session |
| Another item | Into that item's session |
| A topic, or Unsorted | Into a new session there, named for the day and the item: `Dec 23 · Which store?` |
| Nothing, inside a session | Into that session |
| Nothing, inside a topic that is empty | Into a new session there, as from its row |

- Where it cannot go (another project, a project's row, the session it is in), `m` is not
  among the keys at the bottom. Pressed all the same, it says why, and the item stays held.
- After it moved, the view says where it went, and the item is what is selected if it is
  shown there.
- `x` lets go. It has no other use in the list. In a field, `m` and `x` are letters.
- The keys at the bottom can be clicked, as the others can.

## What is written

As the plugin writes it: the item's session and update time change and nothing else, and
a `moved` event names the new session and its topic. It is told to whoever raised the
item, as the view's other changes are. The new session of a move to a topic is made in
the same transaction, so there is never an empty one. The schema stays at version 4.

**One difference from the pane.** The pane tells a move of a Claude decision to the
session the pane is in. The view is in no session, so it tells the chat that raised it.

The rule is shared: a step `move` is added to the cases in `contract/ledger-pane/written`,
which the tests of both programs run.

## Checking it

- The shared cases, in both programs: into a session, into a new one under a topic and in
  Unsorted, an item already there, a session of another project, an item that is gone.
- Tests of the view's keys, clicks and words, and one in a real terminal.
- By hand on the Mac and on Windows, with a session in Claude Code that is told of it.
