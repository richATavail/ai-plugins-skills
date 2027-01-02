# Folders and steps

Draft. This part of [foreman's specification](README.md) says who holds a folder, and how a piece goes from one step of its workflow to the
next. It builds on [Who is at work, and when something is over](110-at-work-and-over.md): its words are used here as they are defined there.

## The idea

*Is its work done?* and *is the folder free?* are two questions. The first is answered by the end of a stretch. The second also depends on
what was left running, and is answered with yes only where that is certain.

Whose turn it is in a workflow is never noted as a next step. It is worked out at each look from the results there are and from the code as
it is now. So nothing has to be taken back where a file is changed by hand or a result is put right.

## Words

| Word | Meaning |
| --- | --- |
| **Folder** | One worktree of git: the innermost one that holds the place where somebody works. A worktree that lies inside another is a folder of its own. |
| **Holds** | While somebody holds a folder, foreman begins nobody else in it. |
| **Piece** | One part of the work, with a branch and mostly a folder of its own. |
| **Step** | One part of a piece's workflow. A worker or a job does it: its **doer**. |
| **Try** | One time that a step is done. |
| **Maker** | A step that makes the code, and does not judge it: one that another step names to mend what it finds, and the first step, where an agent does it, it is no review, and it names nobody to mend. |
| **The code as it is** | All files of the folder with their content, committed or not, also new ones that git does not know yet; without what git is told to ignore and what the person's settings leave out. See [When a result counts](210-what-counts.md). |
| **Given free** | The person or whoever coordinates said of somebody, or of something left running, that it holds the folder no longer. |
| **Let go of** | A job that a doer started and did not wait for. |
| **Whoever coordinates** | The one who decides how the piece goes on: whoever takes its events, or whoever is given what goes up, by [Deciding on events](040-deciding-on-events.md); these are called *the coordinator* and *the lead* for short, whatever their roles are called. Is nobody there, what is due waits at that place, and the person hears of it. Has nobody such a role, it is the person. What somebody may do of what is said here, their capabilities say ([030](030-capabilities.md)). |

## Who holds a folder

| Who | Holds its folder |
| --- | --- |
| Agent, worker, watched worker | from being asked for until it is over or given free, also while it begins, waits, is silent or is not known |
| The doer of a step | as long as its step is at work, or until it is given free |
| What one of these left running | until it is over or given free. What the person said may stay holds nothing |
| Any other job, whoever started it | never: its result counts for the code it saw |
| Whoever decides on an event | never that of the piece for that; but the folder of what a piece is joined into, while they join it (ESC-6, ESC-10) |
| The session itself, and the person | never: foreman does not see what they do. Whoever works by hand in the folder of a piece that goes by itself stops its workflow first |

## When a step is over, and how

A step is at work until its doer is over, and so is every job that it let go of and everything it left running that would wake it, and the
time *waking* has passed since the last of these ended. What was given free, and what the person said may stay, is not waited for. Then the
first line that fits decides:

| | What is known | The step | What follows |
| --- | --- | --- | --- |
| 1 | its doer was stopped by the person or a session | **stopped** | the workflow stops |
| 2 | a usage limit ended its doer | **stopped** by the limit | another try by itself, once the limit starts anew |
| 3 | its doer never began | **never began** | another try by itself, once; then the workflow stops |
| 4 | it is a review, and there are findings of this or an earlier review of the piece that nobody has judged | **failed** | STP-2 |
| 5 | its doer said `failed`, or its command ended by itself with an error | **failed** | STP-2 |
| 6 | a job that it let go of ended after its last word, and not as passed | **not known** | the workflow stops |
| 7 | it is a review, and one is recorded that was begun in this try, looked at the piece's own change as the try found it, is finished, and came to the conclusion that the change is ready, or is ready now that its findings are judged | **passed** | STP-2 |
| 8 | its doer passed, and it is no review | **passed** | STP-2 |
| 9 | anything else, as where a limit on memory or time ended it, or its worker broke | **not known** | the workflow stops |

Was its doer at work in several stretches during the try, the last one counts. Only where that one was woken, and ended well without saying
`passed` or `failed`, the last of these words that was said stands.

Lines 2 and 3 hold for a mender too: its next try is a mender's.

Did the code change while a check ran, its try proves nothing, however it ended, and line 3 holds for it ([When a result
counts](210-what-counts.md), CNT-6).

## Rules on folders

**FLD-1** foreman begins nobody in a folder that somebody else holds: no step, no worker that is asked for, and no worker that is over and
is told something. Whoever asked is told who holds it.
*Why:* two at work in one folder mix their changes, and that often cannot be undone, while lost time can be made up.

**FLD-2** To see that a folder is free and to take it is one act. Of several who look at the same moment, one takes it.
*Why:* a view and two chats look at the same time, and each would rightly find it free.

**FLD-3** What foreman does not begin itself, as an agent of a chat or a worker that is woken, it cannot keep out. It holds the folder from
then on beside whoever does already, whoever coordinates is told, and the next step waits for both.
*Why:* what cannot be prevented has at least to be seen.

**FLD-4** Which piece a work is for, whoever begins it says by its ID; a title that sounds like it is no sign. Somebody holds the folder of
the piece named in the task, else the one where it began, until it is over; and besides it each other one in which it was seen to change a
file. To read or to build elsewhere lets go of nothing. Of whom foreman cannot tell the folder, it says so, and that one holds none.
*Why:* if everybody of unknown place held every folder, nothing would ever go on. So this is the one gap that is left, and it is shown.

**FLD-5** What cut itself loose from the one who started it, so that neither the host nor its process tells whose it is, holds nothing.
*Why:* nobody could say whose folder it holds.

**FLD-6** Nothing stands still without somebody being told. Can a step not begin, or not end, and whoever it waits for gave no sign for the
time *silence*, was left running, or is a job on a computer that does not answer, that one is named to whoever coordinates. They may have it
ended, as far as END-25 lets them; give it free; or give up the job. Does it wait for the person, the person is told. A job that waits for
its place in the line is not meant: the line says itself what it waits for.
*Why:* foreman is careful, and may be wrong in that. Then somebody who can look has to hear of it.

## Rules on steps

**STP-1** foreman begins a step only while the workflow of its piece goes. It goes from when somebody has it go, until it stops, or the
piece lands, is dropped, or is taken out of it, or the person switches foreman off for the project (CAP-8). A workflow that stopped goes on
only when the person or whoever coordinates says so, and they are told why it stopped; after a step failed for the second time, only when
the person or the lead does. A chat without a role can say so for a piece of its own, but not after that. To tell the doer of its last step
to go on says so too. A result that is put right later makes them hear of it, and no more.
*Why:* whoever stopped something, or took it into their own hands, must not find that it went on.

**STP-2** It is the turn of the first step, in their order, that has no success on the code as it is now. Did that step fail in its last
try, and nobody mended it since, its mender comes first, with what was found. Is the step that failed a review, what comes next is first
decided by [Deciding on events](040-deciding-on-events.md), and the mender comes if that says so. After the mender the first sentence holds
again, so that what stands before the step that failed is done first where it is no longer true. Before a step that costs usage, the bound
on cost is looked at (ESC-1). The workflow stops where that is passed, where a step that failed names no mender, where its mender ended as
failed or not known, and where a step failed or ended as not known for the second time since it last passed; of reviews only those count for
this that ended with a condition or as *not yet*. Has somebody the workflow go on after it stopped, it goes on with the step they name, or
else by the first sentence. Only if that was the lead or the person, what failed before no longer counts.
*Why:* what passed before the last change says nothing of the code there is now. And what was mended in vain once needs somebody who judges;
once they did, the count begins anew.

**STP-3** A success of a maker stays one when the code changes. How long that of any other step counts is said in [When a result
counts](210-what-counts.md): of a check, as long as the code is the one on which its command ran; of a review, as long as the piece's own
change is the same.
*Why:* a check sees the code; the build made it, and would else begin again after each mend.

**STP-4** Does the code change again and again after the same step passed, so that it would be done more often than there are steps and
mends, the workflow stops and says so.
*Why:* a step that changes files at each run would go round for ever, and be paid for each time.

**STP-5** What a doer says of its step makes the result worse, and never better than what is recorded.
*Why:* `passed` at the end of a review only says that somebody has reviewed.

**STP-6** A step is left out, or a result is held good, only by the person, or by somebody who may (`result.hold`) and whose own work it is
not (CAP-4), with a reason; a review with an open reserved finding as REV-17 says. That is kept beside the result, which stays as it was.
What was held good counts as a success for the code that was there when it was said, or for a review the own change (CNT-13); what is left
out, for the whole piece.
*Why:* later it has to be seen what a check found, and who decided that it does not matter.

**STP-7** Is a doer woken, told to go on, or found at work again, before the next step has begun, its try goes on with that stretch. Once
the next one has begun, it changes nothing in the step, and FLD-1 holds for it.
*Why:* to go on after a restart is the usual way, and should lead on. But nothing may change under a step that is at work.

**STP-8** Do all steps have a success on the code as it is, and is all of it committed, the piece is ready, and whoever coordinates is told.
Where something is not committed, or a file is there that git does not follow, they are told that. foreman merges nothing; who joins the
piece is said in ESC-10. Does the code change after that, STP-2 holds as before.
*Why:* to merge is a judgment.

**STP-9** A wish to end the doer of a step is also one that its workflow does not go on, also where the doer was done before it came to
that.
*Why:* whoever wanted an end does not want the next step.
