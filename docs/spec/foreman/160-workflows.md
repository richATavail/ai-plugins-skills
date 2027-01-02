# Workflows: what a project can put together

Draft, planned. Of the rules here only WFL-1, 2 and 9 describe what is there in part; the rest is not built, and the person has not said yes
to it. This is a part of [foreman's specification](README.md).

It covers of which steps a workflow can be made, and what is particular to each. Whose turn it is and when a step has passed is in [Folders
and steps](120-folders-and-steps.md), and what a result counts for in [When a result counts](210-what-counts.md).

## The idea

A workflow is a list of steps, and the project writes it. foreman knows five sorts of step, and the project puts them in order. What is new
here are a step that waits for a yes, a workflow for a wave, and steps after the joining. All of them go by the rules that there are for
steps: nobody has to report anything, and nothing stands still without somebody being told.

## The sorts of step

| Sort | Who does it | It has passed when |
| --- | --- | --- |
| **agent** | a worker in the role that the step names | its last word says so, and nothing speaks against it |
| **command** | a job | it ended by itself without an error |
| **review** | whoever has the review made | the review says so (REV) |
| **agreement** | nobody: it waits for a decision | the decision is settled with a clear yes |
| **afterwards** | a job, once the line of finished work has a new state (WFL-8) | it ended by itself without an error |

## Rules

### What is written

**WFL-1** A workflow is written for a kind of piece, or for waves; the steps *afterwards* are one list of their own for the line, without
levels (WFL-8). Each of its steps can say from which level of importance on it is done (BUD-9); one that says nothing is done always. Roles
and commands come from the settings alone, as CAP-9 says it of a project's file. Names a workflow something that is not there, as a role or
a step that mends, or can it never come to an end, it is refused as it is read, with its line.
*Why:* a mistake in a workflow shows else only when somebody waits for it, hours later. And with one workflow for the kind and another for
the level, one of the two would fall away without a word.

**WFL-2** A piece goes by the steps that were written when its workflow began. Were they changed since, that is shown. It goes by the new
ones once it was stopped and somebody has it go on, and what was done of the steps that stay counts. That its level was raised is no such
change: the steps which that adds were written there already, and hold at once.
*Why:* nobody should find out in the middle of a piece that the review is gone. And a mend of the settings must not cost what was done
already.

**WFL-3** A step with a command can say all that an order can say: on which computer it runs, whether alone, how much memory and how many
cores, and its limit of time. The settings say it, or whoever gives the piece its task, for this piece. Runs it on another computer, it has
passed for the system there.
*Why:* who can say it only for a job by hand runs the job by hand, and the workflow knows nothing of it.

### To wait for a yes

**WFL-4** An agreement names whose yes it wants: that of the person, or that of a role. For a role it has to be somebody in it whose own
work the piece is not (CAP-4); is there nobody, it goes to the person. foreman puts the question as the step comes up. It says what is
agreed to, in the words of the settings, and holds what there is to look at: the change, the results, the reviews, and the brief. For the
person it is a decision in the ledger that asks for an approval (WRD-7), with their phone if they have that on. For a role it is a request
(MSG-13) that is answered with a yes, or with a no and the reason. There is no third answer: a yes with a condition is a no. To give it
takes a capability, `step.agree`.
*Why:* a stop that an agent has to remember is forgotten one day, and nobody notices. And a program cannot read a condition out of words.

**WFL-5** Comes a clear yes, the workflow goes on by itself. To a reply of the person's that is none, WRD-8 holds: the session reads it, and
can put the question anew. The step waits until the decision is settled. Is it settled in any other way than by a clear yes, is it dropped,
or is the answer of a role a no, the workflow stops, and whoever coordinates is given the words. Nothing is ended by time. While it waits,
the piece holds neither its folder nor a token, and the state page says for whom it waits.
*Why:* "yes, but not before Monday" is no yes that a program can go by. But nobody should have to start a workflow again by hand because a
question was put twice.

**WFL-6** An agreement is to what was there to be seen. It holds as long as the piece's own change is the same, as a review does. Where it
is to a plan or a brief, the step says so, and it holds as long as that text is the same. Is what was asked about another one before the
answer came, or was the piece dropped or stopped, foreman takes the question back and says why there. It is asked anew when the step comes
up again.
*Why:* who said yes to one change has not said yes to the next one. And the person should not spend an evening on a question whose answer
counts for nothing.

### A wave

**WFL-7** A wave can have a workflow of its own. It begins once whoever coordinates it has said that no more pieces come, and each of its
pieces is joined into it or dropped, and one at least was joined. Its steps look at the code of the wave. A step that mends works on the
branch of the wave, and what it changes is reviewed as a change of its own. Does a piece come to the wave all the same, or is one changed,
it is no longer complete until that is joined too, and STP-2 decides what is done again. That a wave is not said to be complete though all
its pieces are joined is told to whoever coordinates, once.
*Why:* the full checks are wanted once, of everything together (CNT-8). Of three pieces that build on each other the second often begins
only when the first is there. And what is mended in the wave has no piece whose review would see it.

### After the joining

**WFL-8** Steps *afterwards* belong to the line of finished work, and not to a piece. They are done for a state of the line: for the newest
one whose checks have passed (CNT-20), in a copy of just that code. Did several pieces land meanwhile, that is one time and not several.
Names the project no checks for the line, they are done for each new state, and it reads that this was not checked. They go in their order,
one at a time in a project. A step can name kinds of pieces; it is then done only if one of these has landed since it was last done. At the
first that does not pass, they stop, whoever coordinates is told, and none is begun, also for a newer state, until they said how it goes on:
this step again, without it, or from the beginning for the newest state. Was one cut off, and it is not known whether it came to its end, it
is the same. That something has landed is not changed by any of it.
*Why:* such a step may put something into use, or tell others. To do that twice can be worse than not at all, and to do it for an older
state after a newer one undoes work.

**WFL-9** Commands for steps *afterwards* count only from the person's own file, or once they allowed just that command. foreman cannot see
what a command does. So the step says whether it publishes something, the person is asked about it in these words, and one that does is
begun only for a state for which the full checks and the runs on other systems have passed, as CNT-20 wants it. What of these is missing for
that state foreman begins itself; where the settings name no command for it, or where it does not pass, that is a stop as in WFL-8. Does a
step that says nothing of it turn out to publish, INT-9 finds that as far as it can be found.
*Why:* these are the only commands that run with nobody looking on, and some cannot be taken back.

### Checks that are known to fail

**WFL-10** A project can keep a list of tests that are known to fail: for which command, on which system, since when, why, and with which
ticket. A run in which only these fail has passed, and everywhere it reads "passed but for 12 that are known", never "passed" alone.
*Why:* if a check is always red, nobody sees the new fault among the old ones.

**WFL-11** That holds only where foreman can read from the output which tests there were and how each ended, and that the run came to its
end. Else the run has failed, as it says itself. Passes a test that is on the list, or is not there any more, that is said until it is off
the list.
*Why:* a run that broke off after ten tests shows few failures too.

**WFL-12** The list is a file of the project that lies with the code, and always on the lead's list (ESC-2). For a check that list counts
which was there in the code that it saw. But an entry that the piece itself brings counts only once somebody has said so who may hold a
result good (`result.hold`) and whose own work the piece is not; where there is nobody, the person. Until then the check has failed. Whoever
coordinates is given the new entries with that failure, and no mender is begun for them.
*Why:* to put a test on the list is to release the work from a check, so it takes somebody else (ARC-11). But it has to be possible before
the piece is joined, or the first entry could never get there.

## How each rule is held

| How | Rules |
| --- | --- |
| **Refused** | WFL-1 to 12, but for what follows: foreman begins the steps |
| **Seen** | that a step *afterwards* was cut off; that the list of known ones no longer fits |
| **Told** | that a command *afterwards* publishes (WFL-9) |

## A case

A project wants the person to see each change of the screens. Its workflow for that kind is *build, quick, review, agreement*. In the
evening three pieces wait at the agreement. The person looks at them on the phone, says yes to two, and writes on the third that the color
is wrong. The two are ready at once, and are joined. The third stops, and whoever coordinates has it mended. After the mend it is checked,
reviewed, and put to the person again.

## What it would change elsewhere

- [Folders and steps](120-folders-and-steps.md): the table *When a step is over* gets a line for an agreement, before line 1 can be read for
  it; a no is no failure, and STP-2 does not count it. Line 5 does not hold for a command of which only known tests failed: that one has
  passed.
- [Capabilities](030-capabilities.md): `step.agree` in the group *judge*, with the condition of CAP-4 on one's own work; who may say that a
  wave is complete, which is `piece.begin`; and that foreman itself may drop a question which it put for an agreement (WFL-6). WRD-11 in
  [Whose words count](310-whose-words.md) gets the same exception.
- [Who is told what](330-who-is-told.md): new are that all pieces of a wave are joined and nobody said that it is complete, and that the
  steps *afterwards* stopped. Both wake whoever coordinates, and both are in the list of warnings until they are settled.
- [When a result counts](210-what-counts.md): *passed but for known ones* counts as passed. Its tables get a line for an agreement, which
  speaks of the own change like a review, and one for a step *afterwards*, which speaks of a state of the line.
- The lead's list has the file of WFL-12 by itself.

## To decide

1. **Whether a yes ends with each change** (WFL-6). Proposed is yes, since it is the same as for a review. It can mean that the person is
   asked twice.
2. **Whether steps may go side by side**, as the checks and the review. Not proposed: it saves time, and often a review of code that the
   checks then refuse.

## Not proven yet

- From which test programs foreman can read the single tests. Each one is a piece of work of its own.
