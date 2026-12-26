# A program the reviewer can run

Status: written and built in the night of 2026-12-26 on the person's word to work through steps 6 to 8 alone;
waiting for their review. Sixth of eight steps (order: D-Q9YX).

## Intent

The best findings came from reviewers who ran the program on small projects of their own. Three things went wrong
then: a program left by the writer still held a planted fault, a debug build was timed as if it were a release
build, and an option that did not exist sent test files into a real folder of the person's. A review now
says how its program is built and run, from what, and where trials belong.

## Goals

- A start can name a command that builds the program, and where the program is then.
- Or it names a program that is there already, with the tree it was built from, which has to be the reviewed one.
- The reviewer is told whether it is a debug or a release build, to read `--help` before it uses an option, and to
  keep every trial, and what the program writes, in the run's folder.
- What reviewers leave there stays with the run, and its size is shown.

## Non-goals

- Building or running anything by the plugin. The reviewer does, under Claude Code's own permissions.
- Knowing for sure how a ready program was built. Nothing in a file says so; it is passed on as stated.
- Programs in a review of live files. They change while they are read, so nothing could say what a
  program there was built from. Such a start is refused with that reason.

## Approaches

1. **The reviewer builds in the copy of the exact state** (chosen, and preferred to a ready one). What is there can
   only come from the reviewed state.
2. The plugin builds before the reviewer starts. It would run a command without anybody being asked, and
   hold up the start.
3. Comparing dates, as the requirement had it as the least. A date does not show what a file was built from, and it
   misleads: a program built from what is staged is older than the commit made of it, and right all the same. The tree
   is compared instead.

## What is given

`program` in `review_start`, and in `review_run` start:

| Field | Means |
|---|---|
| `build` | the command that builds it, run in the copy's top folder |
| `path` | with `build`, where the program is then, from the copy's top; without, the ready program, a whole path |
| `built_from` | for a ready program: the tree or commit it was built from; needed, and refused unless its tree is the reviewed one |
| `kind` | `debug` or `release`; left out, the reviewer is told that nobody said |

What a project always needs goes into the person's own file, and counts for every exact state reviewed there:

```toml
[[programs]]
project = "~/work/harbor-app"   # all its worktrees
build = "cargo build --release"
path = "target/release/harbor"
kind = "release"
```

- **Only in the person's own file.** A project's may come with a clone, and nothing that can be run is taken from
  there (DESIGN 4.1). One there is told as doing nothing.
- What the call names counts before what is set. `program: {"none": true}` leaves it out for one review.
- For review by hand there are `--build <command>`, `--program <path>`, `--built-from <commit>` and `--no-program`.

## What the reviewer is told

A section of the brief, only where there is a program:

- how it is built or where it lies, what kind it is and that this is as stated; no comparing of times with a debug build,
  or with one of which nobody said;
- to run the build itself, also where a file is there already: the repository may keep an old one;
- `--help` first, of the program and of each command of it, and no option that it does not name;
- a folder of its own for each trial beneath `trials/` in the run's folder, with a home folder there for a program that writes
  to one: nothing outside the run's folder and the copy. Each is made a project of its own first, since the folder lies in
  the person's project, and many programs look for theirs in the folders above;
- when it cannot be built or run, to say so as something not checked, and go on by reading.

## What is kept and shown

- `run.json` has `program` as it was given, with `is_set` for one from the settings. The report shows it in a line.
- **A ready program is looked at again at the end.** If its size or time is another by then, the end says that it was replaced
  while the review ran.
- **What reviewers left:** every file in the run's folder that is not the run's own. Their number and size are counted when the
  review ends, and shown in the report, the terminal view's details and the end's answer.
  It holds for older ways too, such as a folder `repro`. Links are not followed; past 10,000 files it says "more than".

- A run with a program is taken for abandoned after 45 minutes without a change, and not after 10: a build and
  trials show nothing in it.

## Tests

- A build command and a ready program each reach the brief and the facts; with the call before the settings, and without
  where it is said so.
- Refused: live files, a ready program without `built_from`, of another tree, that is not there,
  or named by a path that is not whole; a program path that leads out of the copy.
- A project's file counts for nothing here.
- A brief without a program is the same to the byte as before.
- What is left is counted, without the run's own files and without following links; a replaced program is told.

Version 0.15.0.

## Calls made while writing this

- The build's output stays in the copy, which is removed as the run is closed. For a large project that can be
  some gigabytes until then.
- Whether a profile may switch the program off was left out: a call can, and nobody asked for it.
