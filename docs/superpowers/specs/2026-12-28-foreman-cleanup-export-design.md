# Foreman: cleaning up, and a project in one file

Approved by the person on 2026-12-28 (D-MNG9). It follows D-EV8B (clean up only when
the person says so, with a copy offered first) and D-PEDR (both now) of the
ledger.

## Why

The person wants foreman's data not to grow without end, and what an
orchestrator reads to stay small. The second holds already: finished work is not
on its page. The first does not: two days of work left 6 MB of job output and
under 1 MB of record. The lasting history is git's, then the tickets'; foreman
need not keep a second one.

## Cleaning up

A screen of the view, opened from the history (`h`) with `D`:

```
Clean up harbor-app                          12 finished pieces, 6.1 MB
[x] Output of finished jobs                  325 files   6.0 MB
[x] Notes of agents and handovers            41          0.1 MB
[x] Results, reviews and events in full      364         0.2 MB
[ ] Closed plans                             1
[ ] The whole project                        only while nothing is open
Finished   any time   > more than 7 days ago   more than 30 days ago
Space pick   s save a copy   d delete   Esc back
```

- `d` asks once more, with the count, the size and whether a copy was saved.
- **Only the person can delete, and only here.** `foreman clean` on the command
  line shows the same list and deletes nothing, so no agent can do it.
- **Finished** is a piece that landed or was dropped and that the person
  acknowledged. Not one with an open flag, an open follow-up, something owed, a
  job that runs or waits, or an agent at work.
- **Stays of each piece:** ID, name, tickets, branch, when and with which commit
  it landed, or why it was dropped. IDs are never given again.
- **Stays of jobs:** for each command the last one that passed, with how long it
  took and how much memory and how many cores it needed. foreman judges by it
  whether the next one has room. Costs per day stay too.
- **The whole project** takes all of it, and is refused while a session is on, a
  piece is open or a plan is not closed. Its folder and git are not touched.
- The file of the record is made smaller afterwards, so that nothing deleted is
  left in it.
- The history says when something was cleaned up and how much.

## A project in one file

- `foreman export [<file>] [--logs]`, or `s` above. One zip, readable by its
  owner alone: `foreman.json` with everything the record has of the project,
  and the jobs' output only if asked for.
- `foreman import <file>`, in the project's folder on this or another computer.
  Refused where foreman has data of that project already: two histories are not
  merged. Folder paths are changed to the new place, and jobs and agents that
  were at work come in as ended.
- A file of a newer foreman is refused, one of an older is brought up to date.
- **Not for git.** It holds what agents wrote and what they ran, and so perhaps
  a key. The program says so when it writes one.
- Not in it: the ledger, the reviews, settings, and Claude's own transcripts.

## Consequences

- A copy taken before a partial cleanup is an archive to read. It can be taken
  back only after the whole project was removed.
- The zip needs one more library in foreman, `zip`.

## How it is tried

On copies of the real record, never the record itself: the state page and the
board of open work are the same before and after; export, removal and import
give the same screens; a program killed in the middle leaves either all or
nothing deleted.
