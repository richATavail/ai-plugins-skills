# Reviews of an exact state

Status: approved by the person, 2026-12-25 (D-ZEH6; the place of the copy, D-8YVV). Third of
eight steps (order: D-Q9YX). The second, reviews that a session can start, is released as 0.11.0.

## Intent

A review of a change reads the files as they lie in the worktree. They can change under the
reviewer, they may hold edits that nobody meant to have reviewed, and afterward nothing says what
exactly was read. A session that coordinates writers wants *this* staged work judged, against
*that* base, while the writers go on. This lets a review name its state, reads it from a copy that
nobody else touches, and says so when the worktree has moved on.

## Goals

- What is staged, a commit, a tree or a patch can be reviewed against a base, also in another
  worktree than the session's.
- The run keeps the full ids of both, and the change itself as a patch.
- The reviewer reads every file, changed or not, in that same state.
- Finishing warns if the worktree held the state at the start and no longer does.
- The person's worktree, index and branches are left exactly as they are.

## Non-goals

- Changing `branch` and `uncommitted`. They go on reading the live files, new ones included.
- Existing code (`--path`, `code`) in an exact state.
- One place for all worktrees' runs (step 4), and building the program (step 6).
- Offering exact states in the pane's and the terminal view's forms for a new review.

## Approaches

1. **A plain copy of the files, beside a repository that is only read** (chosen). `git write-tree`
   and `git read-tree` on a copy of the index, then `git checkout-index --prefix`. Tried on
   2026-12-25: index and files stay byte for byte the same, no hook runs, and a sparse
   checkout is copied in full.
2. `git worktree add`. Runs the person's hooks, shows up in their list of worktrees, needs a
   commit, and leaves an entry behind when something fails.
3. Reading each file by `git show <tree>:<path>`. No copy, but the reviewer can neither search nor
   run anything, and will open the live file by habit.

## What can be named

| `scope` | Reviewed | `base`, when left out |
|---|---|---|
| `staged` | what is staged in `cwd`'s worktree | `HEAD` |
| `commit` | the commit in `commit` | its first parent; for a first commit, nothing |
| `tree` | the tree in `tree` | must be given |
| `patch` | the base with the file in `patch` applied | `HEAD` |

- `base` is a commit or a tree, taken as it stands. The one exception: when a `commit` does not
  descend from a base commit, the base is where the two parted, as for `branch`. Otherwise work
  done on the base meanwhile would show as taken out by the change.
- `unit` and, for a deep review, `dimensions` work as for the other scopes, and `[ignore].paths` too.
- **A stack of patches is a run for each.** Every start answers with the `tree` it reviews; the
  next patch is started with that as its `base`. So each has its own findings and conclusion.
- **Refused, with nothing made:** unresolved conflicts, a patch that does not apply cleanly (in
  git's words), a name that stands for nothing. Two equal states are "nothing to review".

A person types `--staged`, `--commit <commit>`, `--tree <tree>` or `--patch <file>`, with
`--base <base>` where it is not the usual one. No question is added.

## The copy

**Where.** `~/.cache/adversarial-review/<time>-<number>/`, on every system. This changes
D-ZR2G, which said `~/.claude/adversarial-review`, by D-8YVV. Both reasons were tried on 2026-12-25:

- Inside the project it cannot be built: Cargo finds the project's workspace above and stops, or
  takes its settings. That was D-ZR2G's reason, and it holds.
- Claude Code guards everything under a `.claude` folder. Writes there are refused as "sensitive"
  even when the person has allowed the folder, so a reviewer could not build or test in the copy.

**Permission.** Claude Code asks before an agent reads outside the session's folder, wherever that
is. Under auto mode its check decides. A person can settle it once in their own settings:

```json
{"permissions": {"additionalDirectories": ["~/.cache/adversarial-review"]}}
```

The plugin does not grant this itself. The README says how, the start's answer names the
folder, and a reviewer that may not read the copy is told to stop and say so, never to read the
live files in its place. The run then ends as failed.

**What is in it.** All that git tracks in that state, not only the unit. Not in it: files git does not
track, such as installed dependencies and build output, and the content of submodules. The brief
says so, and that the folder is no repository. The reviewer may build and test there.

**When it goes.** Removed when the run is closed or deleted, and at once when the start fails. If a
run's folder is gone, as with a removed worktree, its copy goes at the next start of an exact
review. Only folders that carry the program's own mark, naming their run, are ever removed. A run that is
reopened has no copy; its ids and its patch remain.

## What the reviewer is told

The brief has a third kind of section beside `Change` and `Path`: the state and its base in words,
the copy as the place to read, and the repository only for git, by ids:

```
git -C <repository> diff <base id> <tree id> -- <paths>
```

It reads neither `git status` nor the live files. The documents that govern the change are found
in the copy, since they belong to the state. Settings come from the live project, as always.

What wovenspec's tools answer is about the live worktree. That variant is therefore taken only where
the worktree holds the state and no tracked file differs from it on disk; else `generic`, and
asking for `wovenspec` is refused with that reason.

## What the run keeps

- In `run.json`: `exact` with `kind`, `name` as it was given, `base` and `tree` as full ids,
  `commit` where there is one, `copy`, and `is_held`: whether the worktree's index was that
  tree at the start. `base_commit` holds the base, so that older programs can read the run.
- `change.patch`: the change as reviewed. Git clears away trees that nothing refers to after some
  weeks; this stays.

## Saying what does not match

- **At the start**, the answer tells what is *not* reviewed: for `staged`, how many files have
  changes that are not staged, or are not tracked. For the others, whether the worktree
  holds the state at all.
- **At the end**, if it was held, the index is compared again. Where it differs, `finish` answers with
  `moved_on`: the files, those of the change first. It is kept in the run and shown above the
  conclusion in the report, the pane and the terminal view: "The worktree has moved on since: 3
  files differ from what was reviewed". Committing what was staged is no difference.
- A state that was not held is not compared, and a comparison that fails is said to be unknown.

## Opening code

The terminal view shows a finding's lines from the copy while there is one, so that the numbers fit.
An editor opens the project's own file, since that is the one to mend.

## Tests

- Each kind in a real repository: ids, patch, and copy, with links, file modes, a first commit, a merge,
  a sparse checkout, names with spaces and odd characters.
- Index, files, branches and `git status` are the same before and after, to the byte.
- Every refusal leaves neither a run nor a copy.
- A stack of three patches, each run showing only its own change.
- Moved on: more staged, less staged, committed, a branch switched, and a unit alone.
- Removing copies: closed, deleted, failed start, run gone, and a folder without the mark, which stays.
- Briefs, reports and runs of today's scopes stay the same to the byte.
- Before the release: a real reviewer on staged work in another worktree, whose live files hold a
  planted fault that the staged ones do not. It must not be found. The cost is stated first.

Version 0.12.0.

## Calls made while writing this

- `.cache` in the home folder on Windows too, rather than a place for each system: one path to
  allow, and to explain.
- New objects, such as the tree of what is staged, are written to the repository's own store, as
  `git stash` does. Nothing refers to them, and git clears them away in time.
- A person's flags work on the project they are in. Naming another worktree is for a session, by
  `cwd`, until the pane can show runs of several (step 4).
