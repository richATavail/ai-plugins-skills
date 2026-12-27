# Building on the person's terms

Status: built, 2026-12-26; released in 0.18.0. Third of six steps from the first day's use (plan: D-1T3W, releases: D-FVP2). It goes on
from `2026-12-26-review-programs-design.md`.

## Intent

The most serious findings came from reviewers that ran something. Four of twelve left it out, since a build from nothing takes
too long in a fresh copy or another build was running. The other way around a coordinating session has times in which nothing may build,
as while its own timing tests run, and had no way to say so. And a program in the settings was built for every review, unless each start said `none`.

## Goals

- The person's settings can hold, for a project, a few lines on how to build there, which go into every brief.
- A start can say that nothing is to be built or run.
- A program in the settings can wait until a start asks for it.
- A reviewer that builds in silence is not taken for one that is gone.

## Non-goals

- Running, preparing or caching anything by the plugin. It runs nothing, as before.
- Holding a reviewer back by force. The brief says it, and Claude Code asks the person as for any command.
- Freeing a cache folder. It is the person's.

## Approaches

1. **Lines of the person's own, passed on as they are** (chosen). Each language has its variables, job numbers and caches, and they change.
2. Fields for variables, jobs and a cache. It would need one for each tool, and the reviewer has to put them into a command in the end.
3. Copying build output of the project into the copy. It would make a leftover pass for what was built from the reviewed state.

## Settings

```toml
[[building]]
project = "~/work/harbor-app"        # with all its worktrees
how = """
Use at most 4 jobs: cargo build -j 4.
Set RUSTC_WRAPPER=sccache.
"""
folders = ["~/.cache/sccache"]       # may be written to besides the copy

[[programs]]
project = "~/work/harbor-app"
build = "cargo build --release"
use = "asked"                        # or "always", as without it
```

- **Only in the person's own file**, as with `[[programs]]`: a project's may come with a clone. There it is ignored, and that is told.
- `how` is needed. `folders` are whole paths or begin with `~/`. Of two entries for one repository the first counts, and that is told.
- `review_run` `settings` shows both.

## A start

- **`building: "none"`** in `review_start` and `review_run` `start`; for a person `--no-build`. It goes with every kind of review, and for both of two blind ones.
  With a `program` in the same call it is refused; one from the settings is left out.
- **`program: {"set": true}`** asks for the one in the settings; for a person `--program` without a path. It is refused where none is set, and beside other fields. `none: true` stays as it is.
- A start answers with `building`: `none`, or that the person's lines went into the brief, so that the session sees it before it costs anything.

## The brief

- **With lines** there is a section with them, as the person's own words, and the folders that may be written to besides. Every place that forbids
  writing elsewhere names them as the exception.
- **With `none`** there is a section that says: run no build, no test and no program of the project, here or in the copy; reading, searching and asking git
  are fine. What only a run could have shown is recorded as not checked, `could_not_run`. The passages that allow building and
  tests are left out, so that the brief does not say both.
- **A deep review's verifiers** do not read the brief, and are not to: it would tell them more than a finding. The workflow is given the
  same rules in words for a verifier, and passes on those alone: with `none` a finding that only a run could settle is left without a verdict.
- Without either a brief is as it was.

## Silence

A run counts as gone after 10 minutes without a change, and only with a `program` after 45. Any reviewer of an exact state may build, and nothing shows
of that. So 45 minutes hold for each exact state, but not with `building: "none"`. The pane and the terminal view keep one rule.

## The report

`run.json` keeps `building`: `none`, or the lines as they were given. The report and the terminal view's details say "Nothing was to be built or run",
which explains a thin list of checks. The lines are in the brief alone.

## Limits

- A `CARGO_TARGET_DIR` that reviewers share lets one overwrite the other's program, and `program.path` is then wrong. The README
  advises a compiler cache.
- The person has to allow a cache folder in Claude Code's settings as well.

## Tests

- Lines and folders in the brief of each kind of review; a project's file ignored; a folder that is no whole path, a missing `how`, two entries.
- `none`: no passage that allows a build is left in any kind of brief; a program from the settings is left out, one in the call refused; both of two blind
  reviews; what the verifiers are given.
- `use = "asked"` with and without `set`; `set` without a program; an unknown word.
- The rule for silence, on both sides, by the same cases.
- Without any of it, briefs, runs and settings are as before.
- By hand, with a real reviewer and its cost told before: one start with `none`, and one with lines and a compiler cache.
