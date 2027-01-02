# When a result counts

Draft. This is a part of [foreman's specification](README.md). It says what must hold, not how foreman does it. Where the code does
otherwise, the code is wrong until the rule is changed.

It covers checks, reviews, a project's own steps, and faults that are put in on purpose: which code each of them speaks of, and for how
long. When something is over and how it ended is in [Who is at work, and when something is over](110-at-work-and-over.md); how a workflow
goes from step to step, in [Folders and steps](120-folders-and-steps.md); who hears of it, in [Who is told what](330-who-is-told.md).

## The idea

A result is a statement on one state of the code: this command, on this system, over these files, ended so. That stays true for ever.
Whether it still *counts* is another question, and is asked anew each time somebody looks.

1. **A result is kept as it was found**, with the code it saw. Nothing makes another one of it.
2. **Whether it counts is worked out in one place**, for the state page, the view, the workflow and the landing alike. The two tables below
   are that place.
3. **Each thing is judged by itself**: each step, part, system and command. None stands for another.
4. **In doubt it does not count.** A check too many costs minutes. A wrong `passed` is built upon.

## Words

| Word | Meaning |
| --- | --- |
| **Code** | All files of a folder as they are there, whether committed, staged, or not yet known to git. Not part of it is what git is told to ignore, what the person's settings leave out, as the files of a tracker, and what foreman leaves out by itself, as the folders that editors write; the README names these. Two states are the same code if the same files are in them, each with the same content, the same right to be run, and the same target where it is a link. Of a submodule its commit counts. |
| **The code of a piece** | That of its folder. Has it none, that of the last commit of its branch. That it was merged changes nothing in it; what is done on the piece afterwards does. The same for a wave. |
| **The line of finished work** | The branch into which finished pieces and waves are joined before the person publishes anything (ESC-11). In a project that has none it is the main branch. |
| **Own change** | The lines that a piece adds and takes away, compared with what it is built on: the line of finished work, its wave, or the branch of another piece. What came from there since is not part of it. That the piece was merged changes nothing in it; what is done on it afterwards does. Two own changes are the same only if in the same files the same lines were added and taken away, to the character, white space too, between the same lines around them, with the same rights and links; of a file that is no text, if it is the same before and after. |
| **Wanted** | What the project wants done for a piece or a wave: its steps, and of a step each part, each system and each command that the settings name. Each of these is a thing by itself. |
| **Check** | A command that says of the code whether it is good. |
| **Maker** | A step that makes the code and does not judge it, as in [Folders and steps](120-folders-and-steps.md). Its success stays when the code changes (STP-3), and nothing below speaks of it. |
| **Held good** | The person, or somebody who may (`result.hold`) and whose own work it is not (CAP-4), said of a result, with a reason, that it is good all the same (STP-6). |
| **Tried fault** | A fault that is put into the code on purpose, to see whether a check finds it. It is registered with foreman before (CNT-14). |

## What each result speaks of

| Result | Speaks of | Counts as long as |
| --- | --- | --- |
| a check | the code as it was when its command began | the code is the same |
| a review | the own change that was handed to the reviewer | the own change is the same |
| a project's own step, done by an agent or a worker | the code as it was when they began | the code is the same |
| a project's own step, as somebody says it was done | the code as it was when that was said | the code is the same |
| a step of which the person said that it lasts | the piece | always, whether it passed or failed, and whatever changed while it was done |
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
| the piece was merged, and nothing was done on it afterwards | count | counts |
| files that git ignores, tools, the system, files outside the folder | count: foreman does not see that, and nowhere says that it does | counts |

## Rules

### One judge

**CNT-1** Whether something wanted is done is worked out in one way: by the results that count by the tables above, and by what was held
good or left out. The state page, the view, the workflow and the landing have the same answer at the same moment. Where [Folders and
steps](120-folders-and-steps.md) speaks of a success on the code as it is, it means a success that counts.
*Why:* where each judges by itself, the page says "older by two files" and the workflow "ready to merge", of one piece at one moment.

**CNT-2** Of the results of one thing that count, the last one decides. Did it pass, or was it held good, the thing is done. A step is done
when each of its things is. For reviews CNT-11 holds in place of this.
*Why:* a failure on one system is not mended by a success on another.

**CNT-3** Do the settings name the command of a step or a part, only that command is a result for it, run in the top folder or in the one
that the settings name, and foreman runs it by itself where nobody gives one. Another command is kept and shown, and does for nothing that
is wanted. Do they name none, or no system, then each command, and each system, with which the step has a result that counts is a thing by
itself; one that failed by a slip, as with a mistyped command, can be held good. For the step *other system* at least one of them has to be
another system than that of this computer.
*Why:* one small test, called "quick checks", would else cover up the large one that failed a minute before.

**CNT-4** Has a thing no result that counts, it is open, and its last one is named, with how many files are others since.
*Why:* what was found on other code helps whoever reads it, but proves nothing.

**CNT-5** Only what ended by itself is a result: `passed` or `failed`. What was stopped, cut off, never began or is not known is none. It
leaves what was there before as it was, and says nothing of the code.
*Why:* who stops a run that was started by mistake must not lose the hour that the run before took.

### Which code

**CNT-6** A check speaks of the code that was there when its command began, not when it was asked for. Is the code another when it ends, in
files that matter for this step, can foreman not tell which it was, or was a fault registered in that folder (CNT-14), it speaks of none.
Which files were others is said. Were they all new ones that git does not know, it is also said that the check may have written them, and
how they are left out. A workflow does the step again once by itself, and stops if it goes the same way.
*Why:* a job may wait in the line for an hour while work goes on. What was changed in the middle was checked by nobody. And a check that
writes into the folder would be done again for ever.

**CNT-7** For whose sake a check was run, by whom, and in which worktree or on which computer plays no part, if the code is the same. So a
check of a piece counts for its wave, and one of the wave for a piece, just when both have the same code. To another computer all of the
code is sent, new files too. There a check speaks of the code that was sent with the order (LIN-17). What could not be sent, as the files of
a submodule, is named, and the run is a result for nothing that is wanted. Do the files get there by a way of the person's own, what the
command says of the code that it ran on is what counts, and without that it is not known. Only what a reviewer runs in its copy belongs to
the review, and is a result of nothing else.
*Why:* the code is what counts. But a reviewer tries things out, and its failed attempt must not stand as the last word on the piece.

**CNT-8** Full checks and runs on other systems are wanted once: of the wave, where a piece is in one, and else of the piece. Everything
else is wanted of each piece. The workflow of a piece passes over a step that is not wanted of it, as if it were left out, and the piece is
ready without it.
*Why:* to see all together is what a wave is for. A piece that waited for it could never be merged into it.

**CNT-20** The code of the line of finished work is code by itself, and speaks for no piece. After each joining foreman begins the quick
checks of it, in the folder of the line or in a copy, as it does the steps of a piece. Until they have passed, nothing else is joined; a
project can have several ready pieces joined together before, and checked once. Do the settings name no command for them, or did none run
yet, they hold up nothing, and it is shown that the line is not checked. One that ended in any other way than passed or failed is done again
once; does that end so too, or was it stopped by somebody, it is like one that failed. Does one fail, that goes to the lead, with the pieces
that were joined since it last passed, and nothing is joined but what mends it. Before something is published from the line, the full checks
and the runs on other systems are wanted, of the state that is published. What was done for just that code already counts (CNT-7).
*Why:* two pieces that are good by themselves and go together without a conflict can still break each other, and no check of either has seen
that.

**CNT-21** A piece or a wave has landed once it is joined into the line of finished work. That the line is then published is another fact:
for it is said whether the main branch is the code that the full checks saw, as in CNT-10, and which pieces were in it. In a project that
has no line of its own, both are one.
*Why:* the work on a piece is over when it is joined. Whether others can have it already is another question, and may be weeks later.

**CNT-9** A review that counts though something was taken in since says so wherever it is shown. Whoever coordinates can ask for another.
*Why:* a review is what costs most, and it looks at the change. Whether something else goes badly with it now is for the checks to find, and
these are done again.

**CNT-10** At a landing four things are said, and none holds it up. What of each piece and of the wave was open right before it was merged,
and whether a fault is still registered for one of them (CNT-17). Whether the line of finished work right after it is the code that was
checked, or else with which files it differs; a file that was never committed is named as such. And in which files lines were written only
while merging, to settle a conflict, since these are of no piece's own change and no reviewer saw them; that is said also where a piece is
merged into its wave. And what its reviewers did not check, and which findings were put off, with who did that (REV-6, REV-8).
*Why:* two changes that are good by themselves can be at odds, and the main branch is what everybody builds on next. And everybody forgets a
new file once: the check passed because it was there.

### Judgments

**CNT-11** A review is done if the own change as it is was looked at as a whole, the reviewer held it ready or ready after certain findings,
and no finding of any review of the piece is open. It failed while one is, and is not known while a review of the piece cannot be read and
nobody said that it is not to count (REV-14). A finding that was mended changes the own change. So it takes another look, for which the mend
alone is enough, but after *not yet* the whole own change: a review and those that go on from it count as one that looked at all. Is a
*second review* wanted, two reviews have to be done that do not go on from each other, and the later reviewer was not told what the earlier
one found. One review never does for both steps.
*Why:* everybody reads a check mark as a yes. And to pay for the whole again for three mended lines helps nobody.

**CNT-12** An agent or a worker that does a step has passed it only if its word says so, and failed it if that says so; where it said
several, the last of them stands, as in [Folders and steps](120-folders-and-steps.md). Without such a word it is no result: the report goes
to whoever coordinates, and somebody who may can hold the step good (STP-6).
*Why:* "three tests fail" is a report too.

### By somebody's word

**CNT-13** To hold something good is said of one result, also of one that no longer counts or never did, or of a report where there is no
result, and with a reason. The word speaks of the code as it is when it is given, for a review of the own change, and counts from then on by
the same tables as a result would, until a later result for the same thing comes. What is left out, is left out for the whole piece.
*Why:* a word that was given for one failure must not hide the next. And where nothing changed that the result speaks of, nobody has to say
it twice.

### Tried faults

**CNT-14** Whoever wants to put a fault into the code of a piece or a wave on purpose registers it with foreman first: in which folder, and
what for. This goes by a command and by a tool alike. foreman then keeps how all files of the code are at that moment, and names those that
are not as in the last commit, since a fault that is in already has to be taken out first. It refuses while a check runs or a step that
judges is at work in the folder, or while somebody else's fault is registered there, and says what to do: wait, or use a copy. Is one of
their own still registered, that one goes on, with the files as they were at the first. A job that is to run with a fault is refused where
none is registered in its folder, with what has to be typed. In a copy that is no folder of a piece or a wave, as a reviewer has one,
nothing has to be registered.
*Why:* what nobody registered is found by luck or not at all. And only who knows how the files were before can tell that they are so again.

**CNT-15** A registered fault is over when whoever registered it, or whoever coordinates, or the person says so and foreman sees that every
file is as it was before. Is the folder gone, the last commit of its branch is compared. Is one not, it is named, and the fault stays
registered. Where that file holds real work that was done meanwhile, they say so of that file by name. Nothing else ends it: not that a
check passes, that another job begins, that the files were committed, or that whoever registered it is gone. One registration can have many
faults, one after another, as a tool puts them in.
*Why:* a forgotten fault is the one mistake that looks like work, and the one that is forgotten may be just the one that no check finds. So
a word is not enough, and foreman looks.

**CNT-16** Whoever registered a fault is reminded of it where a job with it has ended, and when they want to end without saying that it is
over. Are they gone, whoever coordinates is woken, as of a step that cannot begin (number 3 in the table of messages), with the files that
are not as before.
*Why:* who put it in is the one who knows how to take it out. A note to somebody else, each time, is soon not read any more.

**CNT-17** While a fault is registered in a folder, no step that judges the code begins there by itself, its piece is not ready, and the
state page and the view say so. What is run there is no result for anything that is wanted. Is the piece merged all the same, this holds for
its wave too, until the fault is over.
*Why:* a check that fails by a forgotten fault sends somebody to look for a mistake that nobody made.

### What is said of it

**CNT-18** Of a result is said what is known and no more: that it passed, on which code, and what is different since. "All is done" is said
only where everything that is wanted is done on the code as it is, and is not said any more when that changes. Where foreman cannot tell, it
says what it could not find out.
*Why:* whoever reads that all is in order looks no further.

**CNT-19** What an older foreman wrote down and what lacks something that these rules need counts as not known in that, and not as done.
*Why:* to guess it would be the wrong `passed` again.

## What foreman does not see

- A change that was made and taken back while a check ran: foreman compares the beginning with the end.
- A fault that nobody registered, or that was in the code already when it was registered and when nobody took notice of the files that were
  named then.
- A fault in a file that git ignores, in the stash or in a submodule.
- A change inside a submodule that was not committed there, and one in a file that git was told to take for unchanged.

These are said in the README, and nowhere does foreman claim the contrary.

## Not proven yet

- Whether the own change of a piece can be told apart in every case after something was taken in: by git's own comparison of changes, tried
  on merges, on rebases, on a piece that stands on another, and where both changed the same file in different places.
- Whether the lines that settled a conflict can be told from a merge commit in every case.
- What it costs to compare new files at each look where there are thousands of them. Beyond a number that is still to be set, foreman says
  that it cannot tell.
- How long git keeps the trees of work that was never committed. Once one is gone, it can still be told whether the code is the same, but
  not which files are others.
