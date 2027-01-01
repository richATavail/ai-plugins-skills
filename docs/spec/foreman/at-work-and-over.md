# Who is at work, and when something is over

Draft. This is the first area of foreman's specification. It says what must hold, not how the program does it. Where the program does
otherwise, the program is wrong until the rule is changed.

It covers agents of a chat, workers in the background, steps of a workflow, jobs with the commands they start, and sessions. It does not
cover who is told of something, the line and its limits, or what the screens look like.

## The idea

Everything foreman follows works in **stretches**. A stretch begins when something is given work, and ends once. It is never opened again:
whoever is given more begins a new stretch, and the old one stays as it ended.

Three things are kept apart, and most mistakes come from mixing them:

1. **What happened.** The stretch began. It ended, in this way, and this sign shows it. This is written down once.
2. **What follows from that at this moment.** It is at work, it waits, it is silent, its session is gone. This is worked out whenever
   somebody asks, and is never written down as if it had happened.
3. **Who was told.** This belongs to another area, and changes nothing in the first two.

One more distinction follows. *Is its work done?* and *is the folder free?* are two questions. The first is answered by the end of the
stretch. The second also depends on what it left running, and it is answered with yes only where that is certain.

## Words

| Word | Meaning |
| --- | --- |
| **Session** | One chat of Claude Code, from its opening to its closing. Resumed after its closing, it is the same session in a new stretch. |
| **Agent** | A helper that a session started inside itself. It lives in the session's process and cannot outlive it. |
| **Worker** | A Claude Code of its own in the background. It does not need the session that started it. |
| **Watched worker** | A program somebody else started, which foreman only looks at. |
| **Job** | One command that foreman runs, with everything that command starts. |
| **Step** | One part of a piece's workflow. A worker or a job does it. |
| **Doer** | The worker or job that does a step. |
| **Host** | Claude Code, where foreman learns something from it. |
| **Stretch** | The time from being asked to do something to the end of that work. It includes the time in which a worker is only beginning, or a job stands in the line. |
| **Given work** | Told something by a person, a session, or foreman. A notice that its own command has ended is not that, though it can wake an agent or a worker. |
| **At work** | Its stretch has begun and has not ended. |
| **Waits** | At work, but it can go on only after something else: the person's answer, something it started, its place in the line, or a limit. |
| **Silent** | At work, not waiting for the person, and without a sign for longer than the set time. A doubt, not a state. Only agents and workers are called silent: a job has a time limit instead, and a session is unheard. |
| **Sign** | Anything that shows that this stretch goes on: words, a tool used, output, more tokens used, processor time of its command. |
| **Over** | Its stretch has ended. |
| **Last word** | What it says to hand its work in: for a doer, a last line that says `passed` or `failed`; for an agent, or a worker that does no step, the report that the host hands over as its result. Its turn has ended by itself with it, nothing came after it, and nothing more is kept that it is still to be told. |
| **Left running** | What a stretch started and did not end, and which still runs after it. |
| **Unheard** | A session that passes on no signs while its process is there. |
| **Kept for it** | What somebody told it while it was at work, and which it gets once its turn is over. |
| **Not known** | foreman cannot tell. It is said in these words and is not turned into another answer. |
| **Set time** | A time that the person can set. Each has a default, which the description of the settings names. |

## How something ends

Every end is one of these:

| End | Meaning | Counts as success |
| --- | --- | --- |
| **passed** | It said so itself, or its command ended with success. | yes |
| **handed in** | It gave its work over without `passed` or `failed`. Whether the work is good is for its session to judge. | neither |
| **failed** | It said so itself, its command ended with an error, or the host says it broke. | no |
| **stopped** | The person, a session, or a limit wanted it to end, and it ended by that. Who or what is kept. | no |
| **cut off** | Its process went away before it had said anything. | no |
| **never began** | It was asked for and never appeared, and the host, asked after the set time, does not know it. | no |
| **not known** | It is over, and nothing shows how it went. | no |

## Which sign counts

The stronger sign decides how something ended, whichever came first:

1. its own last word, or the exit code of its command;
2. what the host says of it;
3. that its process is gone;
4. that the host, which could be asked, does not know it any more, several times in a row.

A sign belongs to the stretch in which it happened, and not to the one in which somebody reads it. What a stretch said or used up before its
end says nothing of the next one, and begins none.

What an older version of foreman wrote, which knows no stretches, is a sign to look, and never an end.

Two things are no sign of an end, however long they last: silence, and that foreman could not look.

## States and the ways between them

In each table "who sees it" names who finds the change out. All of them write into the same record in the same way. Waits, unheard, idle and
not known are worked out while something is at work; they are in the tables because people ask for them.

### Agents

| From | Sign | To | Who sees it |
| --- | --- | --- | --- |
| – | Its session starts it | at work | the session's plugin |
| – | It is found at work, and its beginning was not seen | at work, beginning not known | the plugin, when it looks |
| at work | It stops without a report, and something it started will wake it | at work, waits for that | the plugin |
| at work, waits | Any sign | at work | the plugin |
| at work | The host hands over its report, whatever it started still runs | over: handed in | the plugin |
| at work | The host has it as completed several times in a row, without a new report, and nothing of its own will wake it | over: handed in, with nothing new said | the plugin |
| at work | The host says that it broke or was ended | over: failed or stopped | the plugin |
| at work | The host has not listed it several times in a row | over: not known | the plugin |
| at work | Its session ended, or the session's process is gone | over: cut off, with its session | whoever asks first |
| at work | Its session is unheard | not known, until it is heard again; it holds its folder | whoever asks |
| over | Its session gives it something | **new stretch**, at work | the plugin |
| over | Something it left running wakes it | **new stretch**, at work, given nothing | the plugin |

### Workers that foreman started

| From | Sign | To | Who sees it |
| --- | --- | --- | --- |
| – | Somebody asks for it | at work, begins | foreman, when it is asked |
| – | The host lists one of foreman's that is at work, and no stretch of it is open | at work, beginning not known | any look |
| at work, begins | The host lists it | at work | any look |
| at work, begins | The set time has passed, and the host, which could be asked, does not know it | over: never began | any look |
| at work | The host says that it needs an answer, and it gave no last word | at work, waits for the person | any look |
| at work, waits | It has its answer | at work | any look |
| at work | It is told something more | at work; that is kept for it, and belongs to the same stretch | foreman, when it is asked |
| at work | It gives its last word | over: passed or failed | any look, in its conversation |
| at work | It does no step, and its turn is over with a report | over: handed in | any look |
| at work | It does a step, its turn is over without a last word, nothing of it runs, and the set time has passed | over: not known | any look |
| at work | Its process is gone, as after a restart of the computer | over: cut off | any look |
| at work | The host itself says that a usage limit ended it | over: stopped by a limit | any look |
| at work | The host says that it broke | over: failed | any look |
| at work | The host says that it was stopped, and foreman was not asked for that | over: stopped, outside foreman | any look |
| at work | The host, which could be asked, has not listed it several times in a row | over: not known | any look |
| at work | Somebody has it stopped, and it ended by that | over: stopped, and by whom | whoever stops it |
| over | It is told something | **new stretch**, begins | foreman, when it is asked |
| over | Something it left running wakes it | **new stretch**, at work, given nothing | any look |

### Watched workers

| From | Sign | To | Who sees it |
| --- | --- | --- | --- |
| – | Somebody names its process | at work | foreman, when it is asked |
| at work | It wrote the file that was agreed on | over: handed in | any look |
| at work | Its process is gone without that file | over: cut off | any look |
| at work | Its process is gone, and no file was agreed on | over: not known | any look |

### Jobs

| From | Sign | To | Who sees it |
| --- | --- | --- | --- |
| – | Somebody asks for it | at work, waits for its place | foreman, when it is asked |
| at work, waits | It is its turn | at work, its command runs | the job's runner |
| at work, waits | Somebody takes it out, or nobody wants it any more | over: stopped, or never began | whoever takes it out; any look |
| at work | Its command ends by itself | over: passed or failed, by its exit code | the runner |
| at work | Somebody or a limit wants it to end, and it ended by that | over: stopped, and by whom or what | the runner |
| at work on this computer | Its runner is gone | over: cut off, or stopped where that had been asked before | any look |
| at work on another computer | Its runner here is gone | at work; another runner asks after it | any look |
| at work on another computer | That computer cannot be asked | not known, until it can | any look |
| not known | The person gives it up | over: not known, given up by the person | foreman, when it is asked |

A job is never given anything more. Run again, it is another job.

### Steps

| From | Sign | To | Who sees it |
| --- | --- | --- | --- |
| – | It is its turn by END-28, and the folder is free | at work, with its doer | any look |
| at work | Its doer waits | at work, waits for the same | any look |
| at work | Its doer's stretch ended, and so did everything that decides the result | over, with the result of END-27 | any look |
| at work | A usage limit stopped its doer | over: stopped by a limit; done anew later as another try | any look |
| at work | Its piece landed or was dropped | over: stopped; its doer goes on to its own end | any look |
| over | By END-28 it is its turn again | **another try**; the first stays as it was | any look |

### Sessions

| From | Sign | To | Who sees it |
| --- | --- | --- | --- |
| – | It opens, or is heard for the first time | there | its plugin |
| there | It passes on no sign for the set time, and its process is there | unheard | any look |
| unheard | Any sign | there | its plugin |
| there, unheard | It says that it closes | over | its plugin |
| there, unheard | It gives no sign, and its process is certainly gone | over: cut off | any look |
| there, unheard | Its process speaks as another session | over: closed | the plugin of the other one |
| over | It is resumed | **new stretch**, there | its plugin |

While it is there, a session works, waits for the person, or waits for something it started.

### What was left running

| From | Sign | To | Who sees it |
| --- | --- | --- | --- |
| part of a stretch | That stretch ends, and this still runs | left running | whoever sees the end |
| left running | It ends | over | any look |
| left running | It does nothing for the set time: next to no processor time, no output | left running, idle | any look |
| left running | Somebody who may ends it | over: stopped | whoever ends it |

## Rules

### A stretch and its end

**END-1** Each stretch has one beginning and at most one end, and an end is never taken back.
*Why:* an end that can be undone must be undone in many places, and the one that is forgotten shows something false. If a sign of life that
happened after the end shows that it was written wrongly, a new stretch begins as "found at work", and the mistake stays visible.

**END-2** Whoever is given something after its end, or wakes again, begins a new stretch; the earlier one keeps its beginning, its end and
its result. Whoever is given something while at work does it in the same stretch, which cannot end while something is kept for it.
*Why:* otherwise nobody can say later who was at work at a given hour, or whose report a result came from. And between the last word and
what is kept, nobody else may take the folder.

**END-3** Whether something is at work is worked out in one way from its stretch, so that all who ask at the same moment get the same
answer.
*Why:* if the board says "nobody" and the workflow says "somebody", both the person and the next step are misled.

**END-4** Whether somebody was told of an end, and when, never decides whether something is at work or how it ended.
*Why:* a message can be lost, late, or sent twice; what happened stays the same.

**END-5** The result of a stretch and how it is known are kept together, and a weaker sign never replaces a stronger one. A stronger sign that
comes later may make "not known" exact; what followed from it meanwhile stays, and its session is told.
*Why:* "passed, it said so" and "gone, nobody knows why" need different answers from the person. And a step that already began on a judgment
cannot be made not to have begun.

**END-6** An end that is not known never counts as success.
*Why:* to look once more costs minutes; to build on work that was never finished costs much more.

**END-7** The time of an end is when it happened, as far as that can be known, and not when somebody looked.
*Why:* durations, costs, and what came before what would otherwise depend on who had a window open.

**END-8** Something that was asked for and never began has an end too, and is kept.
*Why:* whoever asked for it would wait for ever, or find no trace of it.

**END-26** That a usage limit ended something is said only where the host itself says so; that a limit is nearly used up is no sign of it.
*Why:* a worker that only forgot its last line would else do its work twice, and be paid for twice.

### Silence and waiting

**END-9** Silence never ends anything and is never written down as the way something ended.
*Why:* long thinking and a dead process look the same from outside. Silence is a reason to look, and only a look finds an end.

**END-10** The time of silence runs from the last sign of the stretch itself, or of something it started and waits for; work of others, also
on the same piece, neither hides nor lengthens it, and hours in which the computer slept do not count.
*Why:* otherwise a dead agent stays hidden behind a stranger's build, or a living one counts as silent the moment that build ends.

**END-11** Whoever waits is at work, and it can always be said what it waits for.
*Why:* "waits" alone helps nobody. Who waits for the person needs the person; who waits for its build needs nobody.

**END-12** Whoever waits for the person is not silent, however long that takes.
*Why:* the next sign has to come from the person, so its absence says nothing of the one that waits.

**END-13** That foreman cannot look is no sign of anything; what it cannot tell, it calls not known.
*Why:* a host that is being updated for a minute must not end everything at work.

### What it started

**END-14** Its last word ends a stretch, also where something it started still runs, and whatever the host says of it afterwards.
*Why:* its work is handed in, and only it could say that. A forgotten command, or a host that breaks a minute later, must not keep a finished
result from counting.

**END-15** What is left running is a thing of its own: it is named, it is known who started it, each one has its own end, and several are
several. Whether it still runs, its process says; what the host once listed only says that it was there.
*Why:* only what has a name can be looked at, waited for or ended. One mark for "something still runs" is wrong as soon as there are two. And
the host goes on listing commands that are long over once the worker's process is gone.

**END-16** A folder is free for the next step only when it is certain that nobody works in it. Agents, workers and doers hold it while they are
at work: also while they begin, wait, are silent, or are not known. So does what they left running, where it may change files itself, or
will wake the one who started it. What cut itself loose from the one who started it, so that neither the host nor its process tells whose it
is, holds nothing.
*Why:* two at work in one folder mix their changes, and that often cannot be undone, while lost time can be made up. That is a question of
the folder, not of the result.

**END-29** Nothing holds a folder without somebody being asked. Whoever holds it longer than the set time without a sign, or is no longer at work
and still holds it, is named to the session of the piece. Is that gone, it is whoever took the piece over, and else the person. They may have
it ended, or say that the folder is free all the same.
*Why:* foreman is careful and may be wrong in that; then somebody who can look has to hear of it, or the work stands still for good.

**END-17** What a worker that foreman started left running is ended by foreman once it has used next to no processor time and written nothing for
the set time, and the session is told its name; what an agent or a session left running is named as in END-29. The time is the person's to
set, and is five minutes where they set none. What the person said may stay is never ended so and holds no folder. Jobs are not meant here:
the line and their own limits hold them.
*Why:* a command that waits for input which never comes looks like work, and without this rule everything after it stands still. A job that
waits an hour for its place does nothing either, and is right to.

**END-18** When a job ends, everything it started ends with it, except what the person said may stay; that is then left running.
*Why:* the result of a job must not change afterwards, and the computer's strength must go back to the line.

**END-19** A result that says `passed` counts as success only once the jobs its doer let go of are over; if one of them ended badly after
the last word, the result is not known, and the session judges it.
*Why:* whoever says `passed` before its check has ended says what it hopes. What ended before the last word, it could have read.

### Steps

**END-27** The result of a step is what its record shows: for a review, what adversarial-review recorded, and findings that nobody has judged are
no `passed`; for a job, its exit code; for any other doer, its last word. What the doer says can make a result worse, and never better.
*Why:* "passed" at the end of a review only says that somebody has reviewed.

**END-28** It is a step's turn when it is the first one, or when the one before it passed, was left out with a reason, or was held good by the
session; when a step that failed names it as the one that mends; when it is to be repeated after such a mend; or when the session or the
person says so. Nothing else begins a step.
*Why:* a workflow that only knows `passed` stands still at the first failure, and one that goes on without one of these builds on nothing.

**END-30** Is the doer woken by what it left running before the next step has begun, the step waits for that stretch too. Its word counts where it
is worse than the first; where it says neither `passed` nor `failed`, the first stands.
*Why:* whoever reads only then that its tests failed has to be able to say so. And whoever was only told that a forgotten command is over need
not say again that its work is done.

### Sessions and restarts

**END-20** When a session is over, its agents are over; its workers, jobs and steps are not.
*Why:* agents live in the session's process. The others were made so that they can outlive it.

**END-21** A session that is not heard is gone only if its process is gone too, or speaks as another session; until that is clear, its agents are
not known. They are not counted as at work, and not as over, and they hold their folder.
*Why:* after an update a chat may go on working without being able to tell foreman.

**END-22** A process is known by its number, its own beginning and the beginning of the computer, all three. Where the system tells a beginning
by its clock, a small correction of the clock makes no stranger of it.
*Why:* numbers are given again. Without this, a stranger counts as the worker, or is even ended in its place.

**END-23** After a reload, after a chat was compacted, and beside an older version of foreman, the same signs lead to the same answer.
*Why:* what only one program remembers is lost when it restarts, and the others never knew it. An older version that writes an end its own
way is no exception: what it wrote is only a sign to look.

### Ending something

**END-24** That somebody wants it to end and that it ended are two facts, and both are kept. It counts as stopped where it ended by that wish, and
of several wishes the first one stands. Did it end by itself before the wish did anything, its own result counts; but its workflow does not
go on by itself.
*Why:* whoever reads "cut off" looks for a fault, where the person had simply stopped it. A true result is not thrown away; and whoever wanted
an end does not want the next step.

**END-25** The person may end anything that foreman started; a session, only what belongs to its work or was handed over to it, workers and
jobs alike; foreman by itself, only what passed a limit that the person set, or what this specification names. What foreman only watches,
it never ends.
*Why:* to end somebody else's work destroys what nobody here can judge.

## Not proven yet

Tried with Claude Code 2.1.358 on macOS: an agent or worker that is given something after its end, or is woken by its own command, begins
anew under the same name, and Claude Code says which of the two it was; the commands of a worker can be told apart by their processes; the
time of an end stands in the conversation. These rest on reading or on the description of Claude Code alone:

- **END-26:** what Claude Code says when a real usage limit ends a worker. Until one was seen, such an end is not known, unless the words of the limit
  itself stand in the conversation. That too much was asked at once is not a usage limit, though it bears the same name there.
- **END-15, END-17** on Linux and Windows.
- **END-2** for an agent that is woken after its chat was closed and resumed, and for one that is told something while it is at work.
