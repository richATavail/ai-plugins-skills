# One place for the reviews of a repository

Status: approved by the person, 2026-12-25 (D-YDW2). Fourth of eight steps (order: D-Q9YX). The
third, reviews of an exact state, is released as 0.12.0.

## Intent

Each worktree keeps the reviews of its own files. A session that coordinates six writers in six
worktrees therefore makes six piles, sees none of them beside another, and loses a pile when its
worktree is removed. This lets a person have all of them in the main checkout, and shows
them together, several at work at once.

## Goals

- With one setting, every new review of a repository is kept in its main checkout, whichever
  worktree it is of, and outlives that worktree.
- The pane and the terminal view show the reviews of all worktrees together, each with its worktree.
- Several reviews running at once are all seen, and each is told when it ends.
- Without the setting nothing changes, to the byte. Reviews made before it was set are still found.

## Non-goals

- Moving reviews that exist. They are shown where they lie.
- A place outside of the repository, or one for several repositories.
- Tracking the writers, their worktrees or their merges.
- Sums over reviews: step 5.

## The setting

```toml
[runs]
place = "main"       # shipped: "worktree", each its own, as before
```

It may stand in the person's own settings or in a project's, since it says one of two words and
names no path. All worktrees have to come to the same answer. A project's files are therefore
read from the main checkout for this one key, and a worktree's own copy of them does not count; where that
says otherwise, `review_run` `settings` tells so under `unknown`.

Requirement R3 names a setting or the call. A place in the call is left out: whoever looks for the
review later would not know it.

## The main checkout

- Where a folder's git directory is the repository's common one, it is the main checkout itself.
- Else it is the first that `git worktree list` names, if that is a checkout.
- **There may be none:** a bare repository, or one whose git directory lies apart. Tried on
  2026-12-25: git then names the git directory itself. Such a worktree keeps its own reviews, and the start says so.
- A submodule is a repository of its own and counts as its own main checkout.

## Approaches

1. **New reviews go to the main checkout, and reading looks in every worktree** (chosen). What was
   there before is seen at once, and nothing is moved.
2. Only gathering, by looking in every worktree. Nothing new to keep, but a worktree that is removed
   still takes its reviews along, which is half of the need.
3. A folder under `~/.claude`. It would outlive the repository, and reviewers would need a permission
   to read their own brief in every project.

## What the run keeps

With the setting `run.json` gets `branch`, what was checked out at the start, and, where the run lies
elsewhere than in its worktree, `worktree`, the folder that was reviewed.

- A finding's file is opened, its code shown, and a state compared in that worktree and not in
  the folder above the run, as the program has it now.
- `run.json` may come from anybody. The folder counts only if git names it among this repository's
  worktrees, or if it was moved by hand and its own `.git` file leads to this repository; else it
  is taken to be gone.
- **Once the worktree is gone**, that is said beside its name. Code comes from the copy while there is one, else from the
  main checkout, with the note that it may have changed. Comparing says that it is not known.

## Finding a run

- With the setting, `list`, `find`, `set`, `close` and `review_delete` look in the main checkout
  first, and then in each worktree. A run is still named by its folder or its ID. Two of the same ID, as
  two worktrees can start in one second, are refused with both folders, to be named by one.
  A new one takes a name that none of these folders has. The views show the first of two.
- They work from any worktree, and from a session in the main checkout.
- Only a closed run that lies directly in one of these folders is ever deleted.
- `current` stays one name, of the newest start. Nothing decides by it where several run.

## The pane

- It has asked the disk alone until now. Where the reviews are is a question of git and the settings, so the
  program answers it, as a job of the plugin: at the start, when the chat's folder changes, with
  `/review-pane`, after a tool of the plugin was used, and else every 30 seconds with the setting and
  every 5 minutes without, since each session does so. In between the pane reads those folders as before.
- **Header:** the worktree of the review shown, by its branch, and `2 more running` where so.
- **The list (`r`)** has a row's worktree between date and standing. The running ones come first, then the newest.
- **The status line** adds up those that run: `2 reviews: 3H 5M 2L · running`. With one it is as now.
- Each that ends is told, also one that is not shown. A review that starts takes the pane only
  from one that is over, and never from one that the person picked.
- A run that has been silent for 10 minutes no longer counts as running, as in the terminal view.
- `w` is offered while others run. Today a running review stands in its way.

## The terminal view

It lists all of them already, running ones too. New are the worktree in each row's second line, where there
is more than one, the reviews of the other worktrees, and the same rules for a file's place. A new
review is of the folder the view was opened in, as before.

## Permissions

A session in the main checkout, as a coordinating one mostly is, has every brief within its own
folder. One that was started in a worktree has them outside of it, and Claude Code asks before its reviewer
reads there. The README says so, with the setting that allows it.

## Tests

- Both words, from each file that may have them, and a worktree whose copy says otherwise.
- The main checkout from the main one, a worktree, a submodule, a bare repository, a git
  directory apart, a worktree that was moved, and one that was deleted without telling git.
- A review of a worktree from start to close, from another worktree, and after its own was removed.
- A `worktree` in `run.json` that is no worktree of the repository: nothing there is opened or read.
- Two runs of the same ID. Six starts at once, all kept.
- The pane: two running, one that ends unseen, one picked while another starts.
- Without the setting: the runs, reports and answers of 0.12.0, to the byte.
- Before the release: a session has two worktrees reviewed at once by real reviewers, with the pane
  open. The cost is stated first.

Version 0.13.0.

## Calls made while writing this

- The shipped setting stays `worktree`. A person who has no other worktrees sees no difference
  either way, and one who has would find reviews in a folder they do not expect.
- `git clean -fdx` in the main checkout then deletes the reviews of all worktrees. The README says so.
