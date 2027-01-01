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
| **Code** | All files of a folder that git follows, with their content as it is there, committed or not. This is "the code as it is" of the part before. |
| **Loose file** | A file in the folder that git neither follows nor is told to ignore. |
| **Own change** | What a piece changes, line by line, compared with the place where it left the main branch or its wave, or last took them in. |
| **Check** | A command that says of the code whether it is good: quick checks, full checks, a part of these, a run on another system, a command of the project's own. Two are the same check if the step, the part, the system and the command are the same. |
| **Judgment** | The word of an agent, a worker or a reviewer on the code or on a change. |
| **Wanted** | What the project wants done for a piece or a wave: its steps, with the parts and the systems that the settings name. |
| **Counts** | It says of the code as it is that what is wanted was done and is good. |
| **Held good** | The person or whoever coordinates said, with a reason, that a result is to count all the same (STP-6). |
| **Tried fault** | A fault that was put into the code on purpose, to see whether a check finds it. |

## What each result speaks of

| Result | Speaks of | Counts as long as |
| --- | --- | --- |
| a check | the code as it was when its command began | the code is the same |
| a review | the own change of the piece as it was handed to the reviewer | the own change is the same |
| a project's own step, done by an agent or a worker | the code as it was when they began | the code is the same; or, where the person said that it lasts, until the piece lands |
| a project's own step, as somebody says it was done | the code as it was when that was said | the same |
| a run with a tried fault, a measurement, a build, a job for no piece | nothing that is wanted | never |

## What changed, and what still counts

| What changed since | Checks | Review |
| --- | --- | --- |
| it was only committed, or the commits were put together in another way, and the files are the same | count | counts |
| a file that git follows | do not count | does not count, where it belongs to the own change |
| only files that the person said do not matter for this step | count | does not count, where they belong to the own change |
| the main branch or the wave was taken in, without a line of the own change becoming another | do not count | counts, and it is said that it came before |
| the same, and lines of the own change became others, as where a conflict was settled | do not count | does not count |
| changed, and changed back to what it was | count | counts |
| a loose file came, changed or went | count; what is not committed is named (CNT-8) | counts |
| files that git ignores, tools, the system, files outside the folder | count: foreman does not see that, and says so nowhere as if it did | counts |
| the settings name another part or system | count for what they were; what is new is missing | counts |

## Rules

### One judge

**CNT-1** Whether something wanted is done is worked out in one way from the results, the code, and what was held good, left out or said to
last. The state page, the view, the workflow and the landing have the same answer at the same moment.
*Why:* today the page says "older by two files" and the workflow "ready to merge", of one piece at one moment.

**CNT-2** Something wanted is done if, on the code as it is, at least one result of it passed and none that failed stands. One that failed
stands until the same check passes on this code, or somebody holds it good. Where the settings name parts or systems, each of them is a
thing of its own that is wanted.
*Why:* a failure on one system is not mended by a success on another, and not by a shorter command either.

**CNT-3** Only results on the code as it is decide. Is there none, the last one is named with how many files are others since, and what is
wanted is open.
*Why:* what was found on other code helps whoever reads it, but proves nothing.

**CNT-4** Only what ended by itself is a result: `passed` or `failed`. What was stopped, cut off, never began or is not known is none. It
leaves what was there before as it was, and says nothing of the code.
*Why:* who stops a run that was started by mistake must not lose the hour that the run before took.

### Which code

**CNT-5** A check speaks of the code that was there when its command began, not when it was asked for. Is the code another when it ends, or
can foreman not tell which it was, it speaks of none.
*Why:* a job may wait in the line for an hour while work goes on. What was changed in the middle was checked by nobody.

**CNT-6** While a check runs in a folder, no fault is tried in it, and the other way round. Whoever comes second waits.
*Why:* a fault that is put in and taken out again in the middle of a check leaves no trace at its end, and the check may have failed by it
or passed without it.

**CNT-7** Who ran a check, and in which worktree or on which computer, plays no part for whether it counts, if the code was the same.
Except: what a reviewer runs in its copy belongs to the review, and is no result of the piece.
*Why:* the code is what counts. But a reviewer tries things out, and its failed attempt must not stand as the last word on the piece.

**CNT-8** Each check notes the loose files that were there, with what was in them. Is a piece ready, or has it landed, and one of them is
not in the commit as it was, foreman names it as unchecked, and the piece is not called ready. The person can name files for which that does
not matter.
*Why:* the check passed because that file was there, and whoever takes the commit does not have it. Everybody forgets a new file once.

**CNT-9** A landing is judged by what the main branch has afterwards. Are these not the files that were checked, that is said, with how many
are others. It holds up nothing.
*Why:* two changes that are good by themselves can be at odds, and the main branch is what everybody builds on next.

**CNT-10** The checks of a wave count for a piece only if the piece is in the wave as it is. The checks of a piece never count for its wave.
A review is of the piece, and stays with it.
*Why:* to see all together is what the wave is for.

### Judgments

**CNT-11** A review is done if it looked at the whole own change, its reviewer found the change ready, and none of its findings is open:
each was mended, put off or found wrong. Until then it stands as open, with the number of findings, and never as passed.
*Why:* everybody reads a check mark as a yes.

**CNT-12** An agent or a worker that does a step has passed it only if its last word says so. Without that word the step is open, and
whoever coordinates judges the report.
*Why:* "three tests fail" is a report too.

**CNT-13** A review that counts though the main branch or the wave was taken in since says so wherever it is shown. Whoever coordinates can
ask for another.
*Why:* a review is what costs most, and it looks at the change. That something else now goes badly with it is for the checks to find, which
are done again.

### By somebody's word

**CNT-14** Who holds something good names one result and gives a reason. That holds for this result and the code that it was said of, and
for nothing that comes after it. What is left out, is left out for the whole piece. That something lasts holds a success good for later
code, and makes none of a failure or of what is not known.
*Why:* a word that was given for one failure must not hide the next.

### Tried faults

**CNT-15** Is a fault tried in the folder of a piece, foreman notes which files were others than in the commit, at the beginning and at the
end, loose ones too, and which commit that was. As long as one of them was not seen since as it was in that commit, or gone if it was not in
it, the folder may still hold the fault, and that is said. Once all were seen so, it is over, and does not come back with the next change.
*Why:* a forgotten fault is the one mistake that looks like work. But a note that comes back each time somebody goes on working is not read
any more.

**CNT-16** It is over as well when all that is wanted of full checks passes on the code as it is, or when somebody says that the fault is
out. That any other job began in the folder ends nothing. Was nothing other than in the commit at the beginning and at the end, and no file
loose, there is no doubt at all.
*Why:* real work can be in the same file, and then only somebody who knows the fault can tell.

**CNT-17** While a folder may still hold a fault, no step that looks at the code begins in it by itself, and the piece is not called ready.
What is run there by hand says it beside its result.
*Why:* a check that fails by a forgotten fault sends somebody to look for a mistake that nobody made.

### What is said of it

**CNT-18** Of a result is said what is known and no more: that it passed, on which code, and what is different since. "All is done" is said
only of what is wanted, and not where commits are missing in the wave, something is open, or the code of a result is not known. Where
foreman cannot tell, it says what it could not find out.
*Why:* whoever reads that all is in order looks no further.

## Not proven yet

- Whether the own change of a piece can be told apart in every case after the main branch was taken in: by git's own comparison of changes,
  tried on merges, on rebases, and where both changed the same file in different places.
- What it costs to note loose files at each check where there are thousands of them. Beyond a number that is still to be set, foreman says
  that it did not look.
- A fault in a file that git ignores, in the stash or in a submodule is not seen. CNT-15 does not claim it.
- How long git keeps the trees of work that was never committed. Once they are gone, a result on them is "not known".
