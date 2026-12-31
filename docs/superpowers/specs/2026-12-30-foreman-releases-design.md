# foreman: releases in the plan

Approved on December 30, 2026, with both recommendations: small faults may join a closed release, listed apart, and the project names a
file with its steps of releasing.

## What it is for

You pick in the plan what goes into a release. The list is then settled, you see how far it is, and "build and release version 0.13.0" is
all that a session needs to be told.

Today a row can say what it is for (`0.13.0`), but only the session can set that, any session can change it at any time, and nothing
shows a release as a whole.

## How it would look

The plan, with a line for each release above its rows. `t` on a row asks which release it goes into:

```
harbor-app › Plan
╭ Releases ────────────────────────────────────────────────────────────╮
│ ▶ 1.0   list closed        1 of 3 built · 2 to do                    │
│ · 1.1   list open          0 of 2 built                              │
╰──────────────────────────────────────────────────────────────────────╯
╭ P-1 Harbor release ──────────────────────────────────── 1 of 6 done ─╮
│ ✓ B  Refunds                                       built · 1.0       │
│ ▶ C  Search                                  in progress · 1.0       │
│ · D  Reports           ╭ D goes into ────────╮   after B · 1.0       │
│ · E  Old orders        │   1.0  list closed  │   after B · 1.1       │
│ · F  Gift cards        │ ▸ 1.1               │     ready · 1.1       │
│ · G  Export            │   a new release …   │     ready             │
│                        │   none              │                       │
╰────────────────────────╰─────────────────────╯───────────────────────╯
Enter open   t into a release   l all plans   ? all keys
```

`Enter` on a release opens it:

```
harbor-app › Plan › 1.0
╭ 1.0 ── list closed by you, Dec 30 ───────────────── 1 of 3 built ────╮
│ ✓ B  Refunds                                       built             │
│ ▶ C  Search                                  in progress             │
│ · D  Reports                                     after B             │
╰──────────────────────────────────────────────────────────────────────╯
╭ Needed, and not in it ───────────────────────────────────────────────╮
│ · G  Export            D comes after it                              │
╰──────────────────────────────────────────────────────────────────────╯
╭ Also mended ─────────────────────────────────────────────────────────╮
│ The total was wrong for an empty cart                                │
╰──────────────────────────────────────────────────────────────────────╯
Esc back   c open the list again   t into another release
```

While it is being released, the board says so: `Release 1.0 · 3 of 3 built · waits for: GitHub's tests on six systems`.

## Rules

- **Open:** you and the session both put rows in and take them out.
- **Closed:** you still can. The session's tool refuses, and tells it to ask you; it goes through with the ledger decision by which you
  said yes: one that names the release and the row, and that you answered with yes after the list was closed. Only you close a list, by the key or by a
  decision that the session names, and only you open it again, by the key.
- **What you say approves the list as it is closed**, that one release and nothing after it. If the list is open when you say "build and
  release 1.0", the session shows it to you and asks once.
- **What is needed but not in it is shown,** and never put in by itself.
- **A row that is dropped** leaves the release and is told to you, also when the list is closed.
- **A release belongs to its plan**, so to one project. No other session or project sees it as its own.
- foreman does not read your prompt for a version. The session asks foreman for the release by its name and gets the list, the order of
  work, what is missing and how this project releases.

## Two choices for you

1. **May small faults that are found on the way go into a closed release by themselves?** I recommend yes, each listed under "Also mended".
   You said "If we know it is broken, let's fix it", and a question for each would stop the work. New features always ask.
2. **How does a session know the steps of releasing?** I recommend that the project's settings name a file which describes them
   (`[release] how = "docs/releasing.md"`), and that foreman hands it over with the list. That is little work, and without it your one
   sentence is not enough for a session that has never released. foreman starting those steps by itself comes with the workflows.

## Not in it

- foreman does not push, tag or publish.
- No dates, and no guess when a release will be ready.
- No release across several projects.

## What it touches

The record (one table for releases, one for what was also mended; in schema 16, which is not released yet), the tool `plan`, the plan's
screen and a new one for a release, the board, the state page, the settings, the export, the cleanup, the readme and the tour's pictures.
Rows that say what they are for today keep it: each such name becomes a release with an open list.
