# When a result counts

Draft. This is the fourth part of foreman's specification. It says what must hold, not how the program does it. Where the program does
otherwise, the program is wrong until the rule is changed.

It covers checks, reviews, a project's own steps, and faults that are put in on purpose: which code each of them speaks of, and for how
long. When something is over and how it ended is in [Who is at work, and when something is over](at-work-and-over.md); how a workflow goes
from step to step, in [Folders and steps](folders-and-steps.md); who hears of it, in [Who is told what](who-is-told.md).

## The idea

A result is a statement on one state of the code: this command, on this system, over these files, ended so. That stays true for ever.
Whether it still *counts* is another question, and is asked anew each time somebody looks.

1. **A result is kept as it was found**, with the code it saw. Nothing makes another one of it.
2. **Whether it counts is worked out in one place**, for the state page, the view, the workflow and the landing alike.
3. **In doubt it does not count.** A check too many costs minutes. A wrong `passed` is built upon.

## Words

| Word | Meaning |
| --- | --- |
| **Code** | All files of a folder, with their content as it is there, whether committed, staged, or not yet known to git. Not part of it is what git is told to ignore, and what the person's settings leave out, as the files of a tracker. Two states are the same code if the same files are in them with the same content. |
| **The code of a piece** | That of its folder. Has it none, or none any more, that of the last commit of its branch; once it landed, that of the main branch right after. The same for a wave. |
| **Own change** | The lines that a piece adds and takes away, compared with what it is built on: the main branch, its wave, or the branch of another piece. What came from there since is not part of it. Once it is merged, it is what it was right before. |
| **Wanted** | What the project wants done for a piece or a wave: its steps, with each part and each system that the settings name. Each of these is wanted by itself. |
| **Check** | A command that says of the code whether it is good. |
| **Maker** | A step that makes the code and does not judge it, as in the part before. Its success stays when the code changes (STP-3), and nothing below speaks of it. |
| **Held good** | The person or whoever coordinates said, with a reason, that what is wanted is good all the same (STP-6). |
| **Tried fault** | A fault that was put into the code on purpose, to see whether a check finds it. |

## What each result speaks of

| Result | Speaks of | Counts as long as |
| --- | --- | --- |
| a check | the code as it was when its command began | the code is the same |
| a review | the own change that was handed to the reviewer | the own change is the same |
| a project's own step, done by an agent or a worker | the code as it was when they began | the code is the same; or, where the person said that it lasts, until the piece lands |
| a project's own step, as somebody says it was done | the code as it was when that was said | the same |
| a run with a tried fault, a measurement, a build, a job for no piece or wave | nothing that is wanted | never |

## What changed, and what still counts

| What changed since | Checks | Review |
| --- | --- | --- |
| files were committed as they were, also new ones; commits were put together in another way | count | counts |
| a file of the code, or a new one came, or one went | do not count | does not count |
| only files that the person said do not matter for this step | count | counts |
| what the piece is built on was taken in, and the own change stayed the same | do not count | counts, and it is said that it came before (CNT-9) |
| the same, and lines of the own change became others, as where a conflict was settled | do not count | does not count |
| changed, and changed back to what it was | count | counts |
| files that git ignores, tools, the system, files outside the folder | count: foreman does not see that, and nowhere says that it does | counts |
| the settings name another part, system or command | do not count for the new one | counts |

## Rules

### One judge

**CNT-1** Whether something wanted is done is worked out in one way from the results, the code, and what was held good, left out or said to
last. The state page, the view, the workflow and the landing have the same answer at the same moment. "The code that a step began with" in
the part before means, for a review, its own change.
*Why:* today the page says "older by two files" and the workflow "ready to merge", of one piece at one moment.

**CNT-2** Of the results on the code as it is, the last one decides for each thing that is wanted: for this step, this part, and this
system. Did it pass, or was it held good, that is done. A result of one system or part never stands for another.
*Why:* a failure on one system is not mended by a success on another.

**CNT-3** Do the settings name the command of a step or a part, only that command is a result for it, and foreman runs it by itself where
nobody gives one. Another command is kept and shown, and does for nothing that is wanted. Do the settings name none, whoever runs a command
says which step it is for, and the command stands beside the result wherever that is shown.
*Why:* one small test, called "quick checks", would else be all that was ever checked.

**CNT-4** Is there no result on the code as it is, the last one on other code is named with how many files are others since, and what is
wanted is open.
*Why:* what was found on other code helps whoever reads it, but proves nothing.

**CNT-5** Only what ended by itself is a result: `passed` or `failed`. What was stopped, cut off, never began or is not known is none. It
leaves what was there before as it was, and says nothing of the code.
*Why:* who stops a run that was started by mistake must not lose the hour that the run before took.

### Which code

**CNT-6** A check speaks of the code that was there when its command began, not when it was asked for. Is the code another when it ends, can
foreman not tell which it was, or was a fault tried in that folder meanwhile, it speaks of none.
*Why:* a job may wait in the line for an hour while work goes on. What was changed in the middle was checked by nobody.

**CNT-7** For whose sake a check was run, by whom, and in which folder or on which computer plays no part, if the code is the same. So a
check of a piece counts for its wave, and one of the wave for a piece, just when both have the same code. Only what a reviewer runs in its
copy belongs to the review, and is a result of nothing else.
*Why:* the code is what counts. But a reviewer tries things out, and its failed attempt must not stand as the last word on the piece.

**CNT-8** Full checks and runs on other systems are wanted once: of the wave, where a piece is in one, and else of the piece. Everything
else is wanted of each piece.
*Why:* to see all together is what a wave is for. A piece that waited for it could never be merged into it.

**CNT-9** A review that counts though something was taken in since says so wherever it is shown. Whoever coordinates can ask for another.
*Why:* a review is what costs most, and it looks at the change. Whether something else goes badly with it now is for the checks to find, and
these are done again.

**CNT-10** A landing is judged by what the main branch has right after it. Is that not the code that was checked, it is said, with the files
that are missing or others. It holds up nothing. Does it come out that a new file was never committed, it is named.
*Why:* two changes that are good by themselves can be at odds, and the main branch is what everybody builds on next. And everybody forgets a
new file once: the check passed because it was there.

### Judgments

**CNT-11** A review passed if the own change as it is was looked at as a whole, its reviewer held it ready or ready after certain findings,
and no finding is open. It failed while one is. A finding that was mended changes the own change. So it takes another look, for which the
mend alone is enough: a review and those that go on from it count as one that looked at all.
*Why:* everybody reads a check mark as a yes. And to pay for the whole again for three mended lines helps nobody.

**CNT-12** An agent or a worker that does a step has passed it only if its last word says so, and failed it if that says so. Without that
word it is no result, and whoever coordinates reads the report and can hold the step good.
*Why:* "three tests fail" is a report too.

### By somebody's word

**CNT-13** To hold something good is said of one thing that is wanted and of the code as it is, with a reason; a result has to be there, or
a report. It is over when the code is another, and when a later result for the same comes. What is left out, is left out for the whole
piece. That something lasts holds a success good for later code, and makes none of a failure or of what is not known.
*Why:* a word that was given for one failure must not hide the next.

### Tried faults

**CNT-14** Somebody who wants to try a fault in a folder in which a check runs is refused, and told to take the fault out, to wait, or to
use a copy. That a check ran there when it was asked makes its result void (CNT-6).
*Why:* the fault is mostly in the files already when foreman is asked. To have the job wait would leave it there, unseen.

**CNT-15** Is a fault tried in the folder of a piece, foreman notes which commit it stands on, and which files are others than in that
commit, at the beginning and at the end. Did the job not end by itself, all files count as such. As long as one of them was not seen since
as it is in that commit, or gone if it is not in it, the folder may still hold the fault, and that is said. Once each was seen so, it is
over, and does not come back with the next change. Was none another at the beginning nor at the end, there is no doubt from the start.
*Why:* a forgotten fault is the one mistake that looks like work. But a note that comes back each time somebody goes on working is not read
any more.

**CNT-16** Else it is over only when somebody says that the fault is out. That a check passes, or that another job began there, ends
nothing.
*Why:* real work can be in the same file, and then only who knows the fault can tell. And the fault that is forgotten may be just the one
that no check finds.

**CNT-17** While a folder may still hold a fault, no step that judges the code begins in it by itself, and its piece is not ready. Whoever
coordinates is told at once that the workflow stands still for it (FLD-6). What is run there by hand says it beside its result.
*Why:* a check that fails by a forgotten fault sends somebody to look for a mistake that nobody made.

### What is said of it

**CNT-18** Of a result is said what is known and no more: that it passed, on which code, and what is different since. "All is done" is said
only where everything that is wanted is done on the code as it is, and is not said any more when that changes. Where foreman cannot tell, it
says what it could not find out.
*Why:* whoever reads that all is in order looks no further.

**CNT-19** What an older foreman wrote down and what lacks something that these rules need counts as not known in that, and not as done.
*Why:* to guess it would be the wrong `passed` again.

## Not proven yet

- Whether the own change of a piece can be told apart in every case after something was taken in: by git's own comparison of changes, tried
  on merges, on rebases, on a piece that stands on another, and where both changed the same file in different places.
- What it costs to compare new files at each look where there are thousands of them. Beyond a number that is still to be set, foreman says
  that it cannot tell.
- A fault in a file that git ignores, in the stash or in a submodule is not seen. CNT-15 does not claim it.
- How long git keeps the trees of work that was never committed. Once they are gone, a result on them is "not known".
