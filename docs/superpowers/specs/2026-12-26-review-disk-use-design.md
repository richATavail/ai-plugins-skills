# What a review holds on disk, and a chat that is not busy

Status: built, 2026-12-26; released in 0.18.0. First of six steps from the first day's use (plan approved: D-1T3W; build output: D-WHW6; releases: D-FVP2).

## Intent

A review of an exact state keeps the reviewer's copy until it is closed, which can be hours after its end, since the
findings are mended first. After one day five copies held 21 GB, 20 of them build output in two. Nobody was told:
`left` counts the run's folder alone, and stops at 10,000 files and with them at whatever size it had by then, so
128 MB were given as "more than 583.9 KB".

## Goals

- `finish` says how much the run's folder and the copy hold together, however many files there are, and what it removed.
- Build output goes from the copy at every finish. What git tracks there stays for the views.
- `review_run` `list` and `find` say what each run holds now.
- An idle chat is not shown as busy because a subagent works.

## Non-goals

- Removing anything from the run's folder. Trials stay with the run, so that a mend can be tried against them.
- A limit for a running review, or a warning while it runs.
- Closing or deleting a run by itself.

## Approaches

1. **At the finish remove what git ignores in the copy** (chosen). In both large copies git named `target/` and nothing
   else. What a reviewer wrote there and git does not ignore, such as a test, stays.
2. Removing the whole copy at the finish. The views show the code from it, and a second reader may want it.
3. Removing folders by name (`[path].build_folders`). `build` can hold source, and a name that is missing there costs gigabytes.

## Removing

- **What goes:** what `git ls-files --others --ignored --exclude-standard --directory` names in the copy, with an index of
  the program's own that holds the reviewed tree. So a tracked file stays, also within an ignored folder (tried).
  The rules are the copy's own `.gitignore` files and the person's own excludes.
- **Where:** only within the copy that is found by its mark, never by what `run.json` says (DESIGN 5.7). A path that leads
  through a link is passed over, and a link itself is removed and not followed.
- **When:** after the finish has checked what it was given, and before the report is made, which names what went. If it is cut
  off, the review is still running and the same call goes on from there, and tells only what it removed itself. A review that failed is treated alike.
- **What was missed goes at the next start** of an exact state, which already removes the copies of closed runs: it now also clears
  build output from the copies of runs that are over and not closed. This covers reviews from before this version, one that a person
  ended in the terminal view, and a file that a program still held. A review that is running is never touched, and one that
  somebody holds just then is left for another time.
- **What cannot be removed** is told and stops nothing. The same where git cannot say, as when the repository no longer has the
  tree: nothing is removed then.

## Counting

- All files are counted, `.git` folders of trials included. A file with several names counts once where the system tells. Links are not followed.
- `left` stays as it is, what the reviewers left in the run's folder, but without a most. A run from before that has "more than" keeps it.
- `run.json` gets `holds`, as it was at the finish: files and bytes of the run's folder and of the copy, and in `removed` the
  names and bytes of what went. Older versions of the program pass over it.
- `finish` answers with `holds`: `words`, such as "193.5 MB: 128.4 MB in the run's folder, 65.1 MB in the copy; 10.2 GB of build
  output removed (target/)", and the numbers. The session is told to pass this on to the person.
- `list` and `find` measure anew, since a copy goes with closing and trials may be deleted by hand. `list` also gives the sum.
- The report and the terminal view's details have a line for it, from `run.json`. The pane is unchanged.

## The busy chat

`turn.start` comes for a subagent's turn too, with `agentId`, also when it wakes in an idle chat. The plugin takes it for the chat's own,
and only the end of one of those takes that back. The terminal view then calls the chat "at work" and lists it after the idle ones. The flag
is now set by the chat's own turns alone, as `ledger-pane` does since 3.1.4.

## Tests

- More than 10,000 files are counted whole; a file with two names counts once; a link is not followed.
- Ignored output goes; a tracked file in an ignored folder, an untracked file that is not ignored, and all of the run's folder stay.
- A link in the copy to a folder outside: that folder is untouched.
- A finish that is refused removes nothing. A failed review's build output goes. Without the tree nothing goes, and it is said.
- The next start clears a finished run's copy, and leaves a running one's alone.
- `run.json` with and without `holds`, and with an old `left`, is read; the report and the details show it.
- A subagent's `turn.start` on an idle chat leaves it idle; one during the chat's own turn does not end that.
- By hand: a copy of a real project with 10 GB of build output is finished well within the 60 seconds that a call may take.
