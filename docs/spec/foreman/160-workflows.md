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
| **afterwards** | a job, once the piece or the wave has landed | it ended by itself without an error |

## Rules

### What is written

**WFL-1** A workflow is written for a kind of piece, for a level of importance (BUD-9), or for waves. Roles and commands come from the
settings alone, as CAP-9 says it of a project's file. Names a workflow something that is not there, as a role or a step that mends, or can
it never come to an end, it is refused as it is read, with its line.
*Why:* a mistake in a workflow shows else only when somebody waits for it, hours later.

**WFL-2** A piece goes by the steps that held when its workflow began. Were they changed since, that is shown. It goes by the new ones once
it was stopped and somebody has it go on, and what was done of the steps that stay counts.
*Why:* nobody should find out in the middle of a piece that the review is gone. And a mend of the settings must not cost what was done
already.

**WFL-3** A step with a command can say all that an order can say: on which computer it runs, whether alone, how much memory and how many
cores, and its limit of time. The settings say it, or whoever gives the piece its task, for this piece. Runs it on another computer, it has
passed for the system there.
*Why:* who can say it only for a job by hand runs the job by hand, and the workflow knows nothing of it.

### To wait for a yes

**WFL-4** An agreement names whose yes it wants: that of the person, or that of a role which the piece's maker does not have. foreman puts
the question as the step comes up. It says what is agreed to, in the words of the settings, and holds what there is to look at: the change,
the results, the reviews, and the brief. For the person it is a decision in the ledger that asks for an approval (WRD-7), with their phone
if they have that on. For a role it is a request (MSG-13).
*Why:* a stop that an agent has to remember is forgotten one day, and nobody notices.

**WFL-5** Comes a clear yes, the workflow goes on by itself. Comes anything else, it stops, and whoever coordinates is given the words.
Nothing is ended by time. While it waits, the piece holds neither its folder nor a token, and the state page says for whom it waits.
*Why:* "yes, but not before Monday" is no yes that a program can go by (WRD-8).

**WFL-6** An agreement is to what was there to be seen. It holds as long as the piece's own change is the same, as a review does. Where it
is to a plan or a brief, the step says so, and it holds as long as that text is the same.
*Why:* who said yes to one change has not said yes to the next one.

### A wave

**WFL-7** A wave can have a workflow of its own. It begins once all its pieces are joined into it, or were dropped from it, and its steps
look at the code of the wave. A step that mends works on the branch of the wave, and what it changes is reviewed as a change of its own.
Comes a piece to the wave later, or is one of its pieces changed, STP-2 decides what is done again.
*Why:* the full checks are wanted once, of everything together (CNT-8). And what is mended there has no piece whose review would see it.

### After the joining

**WFL-8** Steps *afterwards* begin once the piece or the wave has landed and the checks of the line have passed (CNT-20). They go in their
order, one at a time in a project, and stop at the first that does not pass. Whoever coordinates is told once, at the end or at the stop.
That the piece has landed is not changed by it. Was one cut off, and it is not known whether it came to its end, it is not begun again by
itself.
*Why:* such a step may put something into use, or tell others. To do that twice can be worse than not at all.

**WFL-9** Commands for steps *afterwards* count only from the person's own file, or once they allowed just that command. foreman cannot see
what a command does. Does it publish something, the person allows that by allowing the command, and the question says so.
*Why:* these are the only commands that run with nobody looking on, and some cannot be taken back.

### Checks that are known to fail

**WFL-10** A project can keep a list of tests that are known to fail: for which command, on which system, since when, why, and with which
ticket. A run in which only these fail has passed, and everywhere it reads "passed but for 12 that are known", never "passed" alone.
*Why:* if a check is always red, nobody sees the new fault among the old ones.

**WFL-11** That holds only where foreman can read from the output which tests there were and how each ended, and that the run came to its
end. Else the run has failed, as it says itself. Passes a test that is on the list, or is not there any more, that is said until it is off
the list.
*Why:* a run that broke off after ten tests shows few failures too.

**WFL-12** The list is a file of the project, and always on the lead's list (ESC-2). So a piece that puts a test on it goes up. What counts
is the list as it stands in the line of finished work (CAP-10).
*Why:* else the quickest way to pass a check would be to call it known.

## How each rule is held

| How | Rules |
| --- | --- |
| **Refused** | all but what follows: foreman begins the steps |
| **Seen** | that a step *afterwards* was cut off; that the list of known ones no longer fits |
| **Told** | what a command *afterwards* does (WFL-9) |

## A case

A project wants the person to see each change of the screens. Its workflow for that kind is *build, quick, review, agreement*. In the
evening three pieces wait at the agreement. The person looks at them on the phone, says yes to two, and writes on the third that the color
is wrong. The two are ready at once, and are joined. The third stops, and whoever coordinates has it mended. After the mend it is checked,
reviewed, and put to the person again.

## What it would change elsewhere

- [Folders and steps](120-folders-and-steps.md): the table *When a step is over* gets a line for an agreement; "a no to an agreement" is no
  failure and is not counted by STP-2.
- [When a result counts](210-what-counts.md): *passed but for known ones* counts as passed.
- The lead's list has the file of WFL-12 by itself.

## To decide

1. **Whether a yes ends with each change** (WFL-6). Proposed is yes, since it is the same as for a review. It can mean that the person is
   asked twice.
2. **Whether steps may go side by side**, as the checks and the review. Not proposed: it saves time, and often a review of code that the
   checks then refuse.

## Not proven yet

- From which test programs foreman can read the single tests. Each one is a piece of work of its own.
