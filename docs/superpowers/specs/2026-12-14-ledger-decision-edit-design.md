# ledger-pane: Claude edits an open decision

## Intent

A decision Claude opened with `record_decision` is often sharpened as the
conversation narrows it: the question is reworded, an option is fixed or
added. Today Claude can only drop it and open another, which gives it a new
D-ID and splits its history. Claude should be able to change an open
decision in place, and know it can.

## Goals

- A `record_decision` action, `edit`, that changes an open decision's title,
  its options, or both, keeping its ID.
- The capability is told to Claude where it learns the tool: the tool's
  description, its input schema, and the system-prompt section.
- The README and `DESIGN.md` §4.3 describe it.

## Non-goals

- Beads: `bd` is their source of truth; the ledger never changes one.
- A pane key for the person to edit a decision.
- Editing a settled (resolved or dropped) decision.

## Approaches

1. **An `edit` action on `record_decision`** (chosen): one tool, same ID
   and `project` handling as `resolve` and `drop`.
2. A separate tool: one more tool in every turn's context to change what
   the existing tool already addresses by ID.
3. Drop and reopen with a link to the old decision: still a new D-ID,
   which is what the change exists to avoid.

## Design

- Input: `{"action": "edit", "id": "D-…", "title"?: "…", "options"?: […],
  "project"?: "…"}`. At least one of `title` and `options`. A given
  `options` list replaces the old one whole (the person's choice); `[]`
  clears it.
- Refused, with the reason: no such decision in the project; the decision
  is settled; the edit changes nothing.
- An edit writes an `edited` event (actor `agent`) whose detail holds the
  previous title and options as JSON, so the old wording is kept.
- An open decision's detail in the pane gains `Edited by Claude, Dec 14`.
- **Pending pane answer (changed from the first sketch).** The first sketch
  refused an edit while an answer sent from the pane awaited Claude. The
  code shows that answer stays attached to an open decision until it is
  settled, so a refusal would forbid editing for good once the person had
  answered, including the case the person asks for, a reply such as "ask it
  this way instead". An answer reaches Claude as a prompt before any edit
  it can make, so an edit supersedes it: the `Answered … · awaiting Claude`
  line shows only an answer sent after the latest edit.
- No schema change: `events.action` is free text, and `edited_at` and the
  answer are derived from events when the ledger is loaded.

## Left to the builder

Wording of the refusals and of the prompt clause; test layout.
