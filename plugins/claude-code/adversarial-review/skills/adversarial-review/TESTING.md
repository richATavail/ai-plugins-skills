# Testing notes

What was built, what was checked and how, what was not, and a checklist for
a first real pass. Written after building stages 1 to 4 and part of 6; updated after the
first round of user testing and the report changes that followed.

## Built

| Stage | What | Where |
|---|---|---|
| 1 | Base review, blind or goal-checked, report | `SKILL.md`, `reviewer-brief.md`, `config.toml`, the program |
| 2 | Wovenspec variant | the marked section at the end of `reviewer-brief.md`; detection in `SKILL.md` §2 |
| 3 | Resolve skill and listing flags | the resolve skill's `SKILL.md`, the program |
| 4 | `deep` | `deep-review.workflow.js`, `SKILL.md` §6b |
| 5 | Fixing findings | **not built**, by decision |
| 6 | Pane | `hooks/` of the `adversarial-review` plugin, which also holds both skills (installed from the repository's `plugins-skills` marketplace) |

## Checked

- **The program** (since 0.8.0; `adversarial-review/` at the top of the repository) is
  held to what the Python scripts before it answered: reports to the byte, runs step by
  step, and which files are reviewed, from `contract/adversarial-review/`. Its own tests
  cover starting, noting and finishing, twenty reviewers writing at once, and what may
  be opened in an editor. They pass on a Mac and on Windows.
- **The tools**: `integration/` runs whole reviews through the real program by what the
  tools' schemas allow, and holds the skills' examples to those schemas.
- **A review with the tools, live** on a Mac, on a small repository with two planted
  faults: Sonnet ran it with a goal, a Haiku reviewer found both and recorded them with
  `review_note`, and the counts and report came out right. Nobody was asked to allow the
  tools.
- **A `deep` review of existing code with the tools, live** on a Mac: two files, one in a
  folder with a space and a quote in its name; two reviewers and their verifiers found
  the planted faults and both files were recorded as read. The Workflow tool refused the
  script's path in that trial, and took it inline, which `SKILL.md` now says.
- **On Windows 11, live**, with PowerShell as Claude's only shell and the session in a
  subfolder: a change, existing code in a folder with a quote in its name, and then
  settling, closing and deleting. A Haiku reviewer found every planted fault. Run with
  nobody there to allow it, the reviewer was refused `git diff` with `-C`, said so, and read
  the files. The coordinator once gave the root as `cwd` with paths from the session's
  folder and was refused; the text now says not to.
- **The pane on Windows 11, by a person**: it looks right and responds.
- **The hand-off, live**: told that findings had been dealt with, an agent recorded them with
  `review_run`, and left open two whose fix it could not find in the code.
- **The pane's delete guard** (`isRunId`: only a strict run id) and the closed marker, by
  unit tests; the program refuses the rest.
- **Base review** on a scratch repo with planted bugs (a default changed
  against the README, an off-by-one in paging, a loosened guard, a swallowed
  exception, an untested new function): the reviewer found all of them, with
  failure scenarios and a checks list. Rendered, listed, and every finding
  set to `fixed`, after which the run listed as resolved.
- **`deep`** on the same repo, two dimensions, Sonnet reviewers and Haiku
  verifiers: 9 findings, 8 confirmed, 1 refuted on its merits. Verdicts
  applied; the refuted finding became `invalid`.
- **The pane**: `claude plugin validate` passes, its 6 tests pass, and
  `tsc --noEmit` (TypeScript 5.6.3 via npx) is clean. The first `tsc` run
  found a real bug: `/review-pane` passed an unawaited `$.session.cwd()`
  promise to the poller. Fixed, along with the unexported `Engine` type
  name and two unchecked index accesses.
- **Report layout** (self-test only, not seen in a browser): findings
  before checks, checks over 110 characters collapse, the goal appears in a
  Goal block (omitted for a blind review), the base commit shows 12
  characters, and an old `run.json` without `goal` still renders.

- **Existing code** (`--path`): the program's cases cover picks, exclusions
  and their nesting, both kinds of decision on a flagged folder, awkward names,
  links, nested repositories, configuration, and the same folder with and without
  git, and coverage and exclusions in the report. A review of
  a change was compared with the version before this feature: its filled brief,
  its deep prompts and its report are identical, byte for byte.
- **One reviewer of existing code**, by hand from `path-review.md` with a Haiku
  reviewer, on a folder outside git with a space in its name, an excluded folder
  and a `build` folder: it found both planted bugs, left out a planted bug
  outside the target, and recorded both files as read. Its test run left a
  `__pycache__` in the reviewed folder, so the brief now says how to avoid that.

- **An independent review of the `--path` feature** found that an exclusion
  inside a hidden folder brought the rest of that folder in, that a reviewer
  missing from `run.json` shrank the target the report measured against, and that
  whole folders left out were not in the report. Each has a self-test that failed
  before its fix.

- **Starting from the pane**: a throwaway plugin, tried by a person, showed that a
  pane can start a skill only a person may start, with quoted arguments intact,
  that its questions can be answered with the pane open, and that a pane scrolls.
  `register.test.tsx` presses the real screens over a project held in memory:
  both kinds of review, picking and excluding, the prompt box with and without a
  draft, a run replacing the selection, a folder that cannot be read, a project
  outside git and a command that cannot be run.
- **By a person, in this repository**: the tree was browsed and its folders
  opened, and one file was picked and sent with Start. The skill ran, asked for
  the goal and the model, and confirmed the root, the pick, the size and the
  number of reviewers. A Sonnet reviewer read the one file, recorded it, and
  reported six findings, each reproduced by running the code; the pane moved to
  the run, and the run's files and coverage line were checked afterward.
- **The tree against the command**: a one-time script fed selections through
  `reviewArgs` into the measuring and compared every file with its row, for
  a git and a plain folder with nested, ignored, hidden, linked and oddly named
  files. It showed that a repository inside a picked folder was left out even
  when picked itself, which is fixed.
- **Naming what git ignores**: the program's cases cover whole folders,
  picks and exclusions in and around them, and tracked files in an ignored
  folder, short and long lists in the report, and a run
  recorded before the list existed.
- **An independent review of the pane** found picks inside a picked folder being
  dropped, and the pane staying on the tree when another review ran. Both have
  tests.

- **Conclusions, gaps and settlements** (0.10.0): the program's tests cover each refusal,
  a run from before, one that began before an update, and a deep review of a change with a
  failed dimension and an unverified finding. The pane is held to the same cases.
- **Conclusions and gaps, live** on a Mac, started by a person on a small change with three
  planted faults, a part for Windows and a comment that claims a measurement: an Opus
  reviewer found the three, named the part and the comment as not checked and a third gap of
  its own, and concluded `ready_after` with a reason. The person saw it in the pane, whose
  order was changed after. A `deep` review was not tried so.

- **Settings, briefs and starts by a session** (0.11.0): the program's tests cover every layer
  and refusal, a project's files that try to give leave or raise the cost, worktrees, and each
  kind of brief against the text filled by hand. `integration/` takes a review by `review_start`
  to its close.
- **Starts by a session, live** on a Mac, on the same small change: without leave `review_start`
  was refused, no run was made, and the session told the person how to give leave and tried
  nothing else. With leave it reviewed with no question about the review: an Opus reviewer at
  high, by its transcript, in a session at medium. Then a person chose Sonnet and medium in
  `/adversarial-review`; that reviewer ran at medium, which the session's own effort would have
  given too. Both found the three planted faults. Not tried so: a profile, a goal, a `deep`
  review, and an agent of the session calling `review_start`.

- **Exact states** (0.12.0): the program's tests cover each kind and its base, that index, files,
  branches and worktrees stay as they were, each refusal, links, modes, a sparse checkout, a
  shallow clone, settings of git that change how a patch looks, a stack of three patches, each way a
  worktree moves on, and which copies are removed. `integration/` takes the staged work of another worktree
  to its close. By hand, with Claude Code's own permissions: a folder outside of the project is
  refused to an agent until it is allowed, `~` works in that setting, and under `.claude` writing is
  refused even then.
- **An exact state, live** on a Mac: this change reviewed itself, as `--staged`, started by a
  person. An Opus reviewer at high read the copy alone, built and tested in it, and asked git in the
  repository only by the two ids. It found ten defects, none of them high, which were then mended with a
  test for each.
- **An exact state, started by a session, live** on a Mac: what a second worktree had staged, whose
  live files held another fault. The Opus reviewer found the staged fault and not the live one,
  and finishing named the file that was staged meanwhile. It also reported two defects from
  before the change, which the brief now has it leave out. That brief was tried with 0.13.0:
  two Sonnet reviewers left the older defects out of their findings, and named the serious one in their
  conclusion's reason. Not tried so: a `deep` review and a patch.

- **One place for a repository** (0.13.0): the program's tests cover both words and each file that may
  have them, the main checkout from a worktree, a submodule, a bare repository and a git folder
  apart, a review that outlives its worktree, a `run.json` that names a folder which is no worktree, two runs
  of one name, and six starts at once. The pane's cover several at work, the end of one that
  is not shown, and one picked while another starts; the terminal view's a worktree that is removed.
- **Two worktrees at once, live** on a Mac: a session in the main checkout had what each had staged
  reviewed, by two Sonnet reviewers at medium that were at work at the same time. Both runs went to the main
  checkout, each with its branch. One worktree was then removed: the pane marked its review so,
  and said that code is shown as it was reviewed. What the pane showed while both were at work was not
  recorded.
- **This change reviewed itself**, as `--staged`, as the one before: an Opus reviewer at high found seven
  defects, four of them medium, which were mended with a test for each.

- **Costs** (0.14.0): the program's tests hold the sum of a real review against figures worked out by
  hand, and cover several models and turns, prices by day, by whole name and of a project, and each way
  that something is missing. The plugin's cover which agents are a review's. The terminal view's table is
  held to a set of reviews added up by hand. The version reviewed itself before its release: a real reviewer's
  recorded tokens were those of its transcript, all four counts over two turns. A real `deep` review by
  two reviewers and three verifiers likewise: each of the five was noted as it began and as it ended, with the
  tokens of its transcript. Not tried with real agents: a helper, and a turn that is cut off.

- **A program to run** (0.17.0): the program's tests hold what the brief says for each kind, every refusal, the person's
  settings and a project's, a program that is replaced, and the count of what is left. A real reviewer (Sonnet at
  medium) built a small program, read its `--help`, and tried it in seven folders, each with a home of its own; it found
  both planted defects, and wrote nothing elsewhere.

- **A second look, and the writer's checks** (0.17.0): the program's tests hold what the brief has and what it must not
  have, every refusal, that the last word on a finding counts, and that a missing one is told. A real reviewer (Opus at high) took a
  second look at the mends of the two reviewers' own review: it answered for all six earlier findings, tried four of them with the mend taken
  out, and found two new small ones. Not tried with a real session: the writer's checks.

- **What a review holds on disk** (0.18.0): the program's tests hold that what git ignores goes at the end, also of a failed review
  and at the next start; that tracked files, a reviewer's own, trials and a running review's copy stay; that no link is
  followed, no hook or watcher of the person's runs, and a finish that is refused removes nothing. By hand on a Mac: a finish that removed 12,000 files, 10 GB, took a second.
  An independent reader found that two starts at once took tracked files from a copy, since they shared an index; that is mended, with a
  test for it and for each of its other findings. Two real reviewers built in their copies, and all of that was gone at the end. Not tried by hand on Windows, or on a Mac's older kind of disk (HFS+).

- **A second look at a mend alone** (0.18.0): the program's tests hold a mend after a merge for each scope, with every earlier finding in the
  brief and the rest told as not looked at; merges that are committed, staged, of several branches and into another branch; a rebase; a base on another line or older;
  what is not known; and the
  findings of two blind reviews, with the same defect named and what both took over once. An independent reader found histories in which the first two versions told a wrong
  size or nothing; each has a test. A real reviewer (Opus at high) looked at a mend after a merge: it answered for all five earlier
  findings, two gone and three still there as planned, and the 303 lines of the merge were told as not looked at. Not tried so: the findings of two blind reviews.

- **Building on the person's terms** (0.18.0): the program's tests hold the lines and folders in each kind of brief, that with `none` no
  brief allows a run, what verifiers are given, a set program that waits, each refusal, and one rule for silence on both sides. Of two real
  reviewers (Opus at high) of a small program with planted faults, the one with `none` ran nothing and said so under not checked, and the other built with
  the jobs and the variable that the lines name. Both found every planted fault. Not tried so: a `deep` review with `none`, and a cache folder.

- **Trial with real reviewers** (0.19.0), on a small program in a linked worktree, five reviewers on Opus, $2.68 with the sessions that started them. Two blind ones with a goal each: neither saw
  the other, all 8 findings of the first were among the 9 of the second, which held a bad message to be high that the first, asked something else, held to be low. Both set the same older defect apart. Asked about places, both found one more, older
  as well, and concluded again as before. Two reviewers sharing a run of existing code had their own counts and names, and one changed its conclusion after it was asked. The other had the same defect already: each of several is asked about
  all places. A second look answered on 13 findings of both, was not given the older ones, and recorded one of those again.

- **Settings in every worktree** (0.19.0): the program's tests hold the order of the files, that the main checkout's gives no leave, the file behind each value, and each place where Claude Code may have
  the permission for the copies. Files that are managed for a whole computer were not tried. That a session's own process hands `CLAUDE_CONFIG_DIR` on to the program was not tried either.

- **What a reviewer records** (0.19.0): the program's tests hold corrections and what they keep, the counts, where an older defect counts and where not, gaps and what became of them, and
  that no file of a run has the places before its reviewer concluded. The pane and the program share the cases on older defects. With real reviewers see the trial below; none of them corrected
  a finding or left a gap, so those two were not seen in use.

- **Two goals, and any two compared** (0.19.0): the program's tests hold that each brief has its own goal alone, that no file in the folder of a run at work names the
  other, what ends or takes away a run, each refusal by what differs, one partner a run, and pairs of older versions.

- **Two reviewers** (0.17.0): the program's tests hold that the briefs are the same and name nobody, each refusal with nothing left
  behind, the comparison from both sides, and whether one saw the other. The plugin's hold whose transcript is looked at. Two real reviewers (Sonnet at high and
  at medium) found the same planted defect in a small program, one as one finding and the other as two; neither came
  across the other by its transcript, which was handed to the program by hand. A second real pair was compared by the session itself, and Claude Code
  handed over both transcripts. It counted one defect as found by one alone that the other had in `also_at`, which the comparison
  gives since. Not tried with real agents: `--patch`.

## Found by your first real run

- Agents launch in the background, so `SKILL.md` §6 no longer says to wait
  in the same turn: it reports the start and continues on the completion
  notification.
- The goal prompt now offers "None (blind review)" and "Describe the goal
  in the Other field"; text typed there is the goal, verbatim.
- Pane labels overflowed. They are now clipped to the pane body width and
  the selected finding carries a `▸` marker.
- Report: long `covered` lines buried results, so the brief asks for one or
  two sentences and the report collapses long ones.

## A defect the testing found

The first `deep` run refuted all 9 findings without examining any. Verifiers
ran in the session's directory, not the repository, could not find the cited
file, and "default to refuted when uncertain" turned that into a refutation.
Fixed: every agent now gets the repository root, and a verifier must report
whether it located the cited code; if not, the finding is `unverified`, never
refuted. The re-run confirmed the fix. The same repo-root rule is in the base
brief.

## Not checked

- **Slash commands.** `/adversarial-review` and `/adversarial-review-resolve`
  are user-only, so I could not invoke them. The argument parsing, the
  `AskUserQuestion` prompts, config layering, and the skill text as a whole
  have been read but not run. They may not appear in the slash menu until a new session.
- **The wovenspec variant.** Written, not run: no review was done over a
  wovenspec repo.
- **Existing code, as a user**: the questions and confirmation, a divided
  target, `deep` with parts, and changing the selection.
- **Starting from the pane, as a user**: "Change the selection", Edit command, and
  a narrow pane.
- **`--goal-from`.** Never run. A goal typed under Other was exercised in
  your run; the `--goal` flag and the tracker lookup were not.
- **Real-model quality.** Reviews used Sonnet and Haiku to keep cost down.
  Whether Fable finds more, and whether the brief holds up on a large diff,
  is unknown.
- **Closing and deleting as a user.** The pane's `x` confirm and delete, the
  fallback to the newest run after a delete, the "closed" standing in the
  chooser, the cleanup listing at the start of `/adversarial-review`, and the
  hand-off block at the end of a report have not been seen working. Only the
  scripts underneath them are tested. Try it on a scratch run, not a real one.
- **The resolve skill's conversation** (re-verification, the grouped
  questions, the delete confirmation). Its scripts are tested; the skill
  text is not.
- **The pane after the width fix.** You saw it work before the
  `bodyColumns` change. Not confirmed since: the clipped labels at several
  widths, and that the status line clears.
- **The new report layout in a browser**, in particular the collapsed
  checks and the Goal block in dark mode.

## Checklist for a first pass

1. New session. Is `/adversarial-review` in the slash menu?
2. Run it on a small branch with no arguments. Do the questions make sense,
   and in a sensible order? Is the report readable in a browser?
3. Run it with `--goal "<one sentence>"`. Does the report say goal-checked?
4. Run it in a wovenspec repo. Which variant did it report?
5. Run `deep` once on a small diff. Is the up-front cost line clear? Are the
   discarded findings believable?
6. `/adversarial-review-resolve --list`, then resolve one run, close it and
   delete it.
7. Close a scratch run with `/adversarial-review-resolve`, press `r` and check it reads
   `closed`, press `x` and confirm. Is the next run shown? Start another
   review: does it list the closed runs?
7. `/review-pane` during a run. Does the
   status line appear and clear, do labels fit, and do the keys work: `n`/`p`,
   `h`/`m`/`l`, `r` with `0`-`8`, and `o` opening Zed at the right line? Does
   the side-by-side layout appear in your dock width, or only stacked?
8. Anything in `DESIGN.md` §11 you want to decide.
