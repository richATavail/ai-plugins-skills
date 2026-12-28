# A plan kept in foreman's record: design

Status: approved by the person, 2026-12-27 (D-TSZW, D-RZ5R, D-BASC). Revised with the wovenspec orchestrator's feedback, marked (O).

**Why:** since December 17 the orchestrator rewrote 74 table rows by hand (60,000 characters), nearly always to say "done (PR #n)". Changing one row should cost a line, and most of it should happen by itself.

*Revised with the wovenspec orchestrator's feedback. What came from it is marked (O).*

## What a plan is
- A plan has an ID (`P-1`), a name, a short overview text, and the session that coordinates it. `/foreman take` hands it on with the rest of the work. One plan for each session, for now (O).
- Its rows have a fixed ID (`P-1.7`), a label of yours (`G2`), a title and an order.
- **Groups, one level deep (O):** epic G holds G1 to G6, and its state comes from them. Other rows can wait for one part.
- **What ties a row (O):** "after" these rows; "not beside" those, as they share files; "waits for" an open decision in your ledger, and is ready by itself once you have answered.
- **What marks a row (O):** a target, such as the first release; "held", with why and until what.
- One line of notes. Everything else is a link with a kind: decision, design, report, review, pull request.
- Rulings, stop rules and the reasons for the order stay in the Markdown file.

## Tagging work in flight
- A row owns tickets or whole epics; tickets can be moved in, out or to another row in one call, with a reason (O).
- A piece whose ticket belongs to a row is tagged by itself. Others are tagged when they start, or later, also while in flight.
- **Loose work has a place (O):** 69 open tickets lie outside every epic, and all five pieces of the present wave are of that kind. They go into rows of their own, such as "Follow-ups for the release".

## Beads: an optional part of the plan, no longer by way of the ledger
- A row can own beads or whole epics. foreman reads their state from `bd` itself, whatever topic of the ledger they are in, or if they are in none.
- Without beads the plan works the same: rows, pieces and landings need no ticket. Tickets of other trackers can be named too.
- What holds up a group (after, held, waits for) holds up its parts.
- Open beads that belong to no row are one line, "12 beads in no row", so that nothing gets lost. Those are the ones under the same topmost epics as the plan's own; how many there are elsewhere is said with the rows.
- Once a project has a plan, the ledger box in foreman's view shows what waits for you: decisions, and tickets without a row. Beads are seen in the plan.
- The ledger itself stays as it is, for you and for people without foreman.

## What updates itself when work lands
- Landed means in the main branch. A merge into the wave's branch does not count (O).
- The row's counts, the pull request, the date, and what is ready next change by themselves, with no tokens.
- The orchestrator reads one line with its next message: `landed W-02 (PR #633): P-1.7 has 2 tickets open, P-1.9 is ready`.

## When a row is done
- By itself, if the orchestrator said that its scope is complete, all its pieces have landed, and no ticket is open.
- Otherwise foreman asks: `G2: all landed, 2 tickets open: done?` One word settles it, and the open tickets stay on the row as "left open" (O).
- Why not always by itself: epics D and E are finished with 1 and 5 tickets open, since reviews file follow-ups there. They would never be done, and what waits for them never ready (O).
- A ticket that nobody can see (another tracker's, or while `bd` does not answer) is not taken for closed: such a row is never done by itself.
- A new part of a finished group does open the group again, since the group is what its parts are.
- A small follow-up on a finished row does not open it again, nor take "ready" from others (O). If its commit leaves the main branch, foreman says so.

## Your approval
- A plan can name the ledger decision with which you approved it. Rows added or dropped since are marked; a new order is not, as the orchestrator may reorder with a reason (O).

## For the orchestrator: few tokens
- One tool, `plan`: create, add, change, move, done, hold, drop, show. A change is answered in one line, and may touch several rows.
- `show` gives what is open, a line each: state, target, held and why, not beside. Also by target, one row, or everything with its history.
- The state page gets one line: `plan P-1 Code follow-up: 9 of 16 done, 69 tickets open · now G2, I3 · next J1`.

## For you: a plan screen in the view, key `g` (`P` shows the projects)
```
P-1 Code follow-up                     9 of 16 done · 69 tickets open · approved D-7KQ2
The spec review's changes, brought into the code epic by epic.
 ✓ A   Storage                   done Dec 2 · PR #471
 ▶ G   Modules other than audit  3 of 6 parts done
   ▶ G4  Rules and constraints   2 pieces open · 4 of 9 tickets closed · first release
   ‖ G5  Proposals               held: until the design is read
 ? J   Commands and report       waits for your answer, D-1WY4
 · S   Rustdoc tiers             after J · added since you approved
```
- Enter opens a row: its pieces, tickets, links and history. A question to you opens in the ledger.

## The table in the repository stays, but writes itself (O)
- Contributors and fresh agents have no foreman record. `foreman plan --markdown` prints the table, and the same plan always gives the same text. The orchestrator refreshes it at a wave's end.
- `foreman plan --export` and `--import` keep the whole plan safe from a lost record or a new computer.

## Not part of it
- No tickets of its own, no time estimates, and no starting of agents by itself.

## Building it, each step usable
1. Record, `plan` tool, groups, ties, tagging, updates on landing, the state line, handover.
2. The plan screen, `--markdown`, export and import.
3. Trial on the open rest (O): M, G, I, J, K, R, S and the 69 loose tickets, not the finished epics.
- The record changes, so every open chat needs `/reload-plugins` once.
- Checks: tests for each rule, above all that a merge into a wave is no landing; an upgrade on a copy of your real record; one live session; all six systems.
