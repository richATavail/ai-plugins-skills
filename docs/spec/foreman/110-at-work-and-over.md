# Who is at work, and when something is over

Draft. This is a part of [foreman's specification](README.md). It says what must hold, not how foreman does it. Where the code does
otherwise, the code is wrong until the rule is changed.

It covers agents of a chat, workers in the background, jobs with the commands they start, and sessions. Who holds a folder, and how a piece
goes from step to step, is in [Folders and steps](120-folders-and-steps.md). Who is told of something is in [Who is told
what](330-who-is-told.md), the line and its limits in [The line](410-the-line.md). What the screens look like comes later.

## The idea

Everything foreman follows works in **stretches**. A stretch begins when something is given work, and ends once. It is never opened again:
whoever is given more begins a new stretch, and the old one stays as it ended.

Three things are kept apart, and most mistakes come from mixing them:

1. **What happened.** The stretch began. It ended, in this way, and this sign shows it. This is written down.
2. **What follows from that at this moment.** It is at work, it waits, it is silent, nobody knows. This is worked out whenever somebody
   asks, and is never written down as if it had happened.
3. **Who was told.** This belongs to [another part](330-who-is-told.md), and changes nothing in the first two.

## Words

| Word | Meaning |
| --- | --- |
| **Host** | The program in which chats, agents and workers live, where foreman learns something from it. What foreman knows of it is in the **host's part** ([050](050-hosts.md)). |
| **Session** | One chat in a host. It lives in a process, and one process can speak as one session after another, as after `/clear`. |
| **Agent** | A helper that a session started inside its own process. |
| **Worker** | An agent with a process of its own in the background, which foreman started. |
| **Watched worker** | A program somebody else started, which foreman only looks at. |
| **Job** | One command that foreman runs, with everything that command starts. |
| **Given work** | Told something by a person, a session, or foreman. A notice that its own command has ended is not that, though it can wake an agent or a worker. |
| **Stretch** | The time from being asked to do something to the end of that work. The time in which a worker is only beginning, or a job stands in the line, is part of it. |
| **At work** | Its stretch has begun and has not ended, whatever else is said of it: that it begins, waits, is silent, or is not known. |
| **Waits** | At work, but it can go on only after something else: the person's answer, something it started, its place in the line, or a limit. |
| **Silent** | At work, not waiting for the person, and without a sign for the time *silence*. A doubt, not an end. Only agents and workers are called silent: a job has a time limit instead. |
| **Not known** | foreman cannot tell. It is said in these words and is not turned into another answer. |
| **Unheard** | A session that passes on no signs while its process is there. |
| **Over** | Its stretch has ended. |
| **Sign** | Anything that shows that this stretch goes on: words, a tool used, output, more tokens used, processor time of its command. |
| **Last word** | What it says to hand its work in. For a worker that does a step, a last line that says `passed` or `failed`; for any other worker and for an agent, the report that the host hands over as its result; for a watched worker, the file that was agreed on. Its turn has ended by itself with it, and it was given nothing after it. |
| **Kept for it** | What somebody told it while it was at work, and which it gets once its turn is over. |
| **Left running** | A command that a stretch started and did not end, and which still runs after it. A job is never meant: it is a thing of its own from the beginning. |

Each **time** that is named here counts only while the computer is awake:

| Time | How long | Whose to set |
| --- | --- | --- |
| **Silence:** no sign of an agent or a worker | 20 minutes | the person |
| **Idle:** next to no processor time and no output of a command that was left running | 5 minutes | the person |
| **Beginning:** a worker that was asked for does not appear | 2 minutes | foreman |
| **Unlisted:** the host, asked several times in it, does not list an agent | 3 minutes | foreman |
| **Unheard:** a session passes on no sign | 10 minutes | foreman |
| **Waking:** after the end of a command, the one who started it may still be woken by it | 1 minute | foreman |

## That something is over

A stretch is over when one of these is certain, and by nothing else:

| What | Over when |
| --- | --- |
| **Agent** | it gave its last word; or the host says that it ended; or the host, which could be asked, has not listed it for the time *unlisted*; or the process it lives in is gone |
| **Worker** | its turn is over, nothing is kept for it, and it gave its last word or nothing that it started will wake it; or the host says that it was stopped or broke; or its process is gone |
| **Watched worker** | the file that was agreed on is written; or its process is gone |
| **Job** | its command has ended, and what that started was ended with it, or may stay; or, on this computer, its runner is gone once its command had begun (before that, [the line](410-the-line.md) says when it is over); or the person or whoever coordinates gave it up |
| **Session** | it says that it closes; or its process speaks as another session; or its process is gone |
| **Caller from outside** | as HST-6 says |
| **Left running** | its process is gone |
| **Asked for, and never there** | the time *beginning* has passed, and the host, which could be asked, does not know it, nor is a process of it there |

Three things are no sign of an end, however long they last: silence; that foreman could not look; and that the host does not list a worker
whose process is there.

## How it ended

The first line that fits decides, whoever finds it out, and whenever:

| | What is known | It ended as |
| --- | --- | --- |
| 1 | its last word, or the exit code of its command, or that a session says that it closes, and no wish to end it had done anything to it before | **passed**, **failed**, **handed in** for a report or a file that says neither, or **closed** for a session |
| 2 | before it ended, somebody or something wanted it to end: the person, a session, foreman by a rule, a limit that the person set | **stopped**, and by whom or what |
| 3 | the host says that a usage limit ended it | **stopped** by a usage limit |
| 4 | the host says that it was stopped | **stopped**, outside foreman |
| 5 | the host says that it broke | **failed** |
| 6 | the host says that its turn is over, and it said nothing that counts as a last word | **handed in**, with nothing said; for a worker that does a step: **not known** |
| 7 | it was asked for, and its work never began | **never began** |
| 8 | its process or its runner is gone | **cut off** |
| 9 | nothing of this | **not known** |

Only `passed` is a success. `handed in` is neither success nor failure: its session judges it. `closed` says only that. All others are no
success.

## Ways from one state to another

Waits, silent, unheard and not known are worked out at each look, and are at work all the same.

| What | From | By | To | Who sees it |
| --- | --- | --- | --- | --- |
| **Agent** | – | its session starts it, or it is found at work | at work | the host's part |
| | at work | its turn is over without a report, and something it started will wake it | at work, waits | the host's part |
| | over | it is given something | new stretch | the host's part |
| | over | something it left running wakes it | new stretch, given nothing | the host's part |
| **Worker** | – | somebody asks for it | at work, begins | foreman, when it is asked |
| | – | the host lists one of foreman's as at work that has no open stretch | new stretch, beginning not known | any look |
| | at work, begins | the host lists it | at work | any look |
| | at work | the host says that it needs an answer | at work, waits for the person | any look |
| | at work | its turn is over without a last word, and something it started will wake it | at work, waits | any look |
| | at work | it is told something | at work; that is kept for it | foreman, when it is asked |
| | over | it is told something | new stretch, begins | foreman, when it is asked |
| | over | something it left running wakes it | new stretch, given nothing | any look |
| **Watched worker** | – | somebody names its process | at work | foreman, when it is asked |
| **Job** | – | somebody asks for it | at work, waits for its place | foreman, when it is asked |
| | at work, waits | it is its turn | at work, its command runs | its runner |
| | at work, on another computer | its runner here is gone | at work; another runner asks after it | any look |
| | at work, on another computer | that computer cannot be asked | at work, not known | any look |
| **Session** | – | it opens, or is heard for the first time | there | the host's part |
| | there | it passes on no sign for the time *unheard* | there, unheard | any look |
| | over | it is resumed | new stretch, there | the host's part |
| **Left running** | part of a stretch | that stretch ends, and this still runs | left running | whoever sees the end |
| | left running | next to no processor time and no output for the time *idle* | left running, idle | any look |

Each of them goes to *over* by the two tables above. A job is never given anything more: run again, it is another job.

## Rules

### A stretch and its end

**END-1** Each stretch has one beginning and at most one end, and that it ended is never taken back.
*Why:* an end that can be undone must be undone in many places, and the one that is forgotten shows something false. Where a sign of life
that happened after the end shows that it was wrong, a new stretch begins as "found at work", and the mistake stays visible.

**END-2** Whoever is given something after its end, or wakes again, begins a new stretch; the earlier one keeps its beginning, its end and
its result. Whoever is given something while at work does it in the same stretch.
*Why:* otherwise nobody can say later who was at work at a given hour, or whose report a result came from.

**END-3** Whether something is at work is worked out in one way from its stretch, so that all who ask at the same moment get the same
answer.
*Why:* if the board says "nobody" and the workflow says "somebody", both the person and the next step are misled.

**END-4** Whether somebody was told of an end, and when, never decides whether something is at work or how it ended.
*Why:* a message can be lost, late, or sent twice; what happened stays the same.

**END-5** How a stretch ended is kept together with the sign that shows it. It is put right where a line further up in "How it ended" turns
out to fit, and never by one further down.
*Why:* "cut off" may be all that one look can see, and the next one reads the last word. The same signs have to lead to the same answer, in
whatever order they are found.

**END-6** An end that is not known never counts as success.
*Why:* to look once more costs minutes; to build on work that was never finished costs much more.

**END-7** The time of an end is when it happened, as far as that can be known, and not when somebody looked.
*Why:* durations, costs, and what came before what would otherwise depend on who had a window open.

**END-8** Something that was asked for and never began has an end too, and is kept.
*Why:* whoever asked for it would wait for ever, or find no trace of it.

**END-26** That a usage limit ended something is said only where the host itself says so; that a limit is nearly used up is no sign of it.
*Why:* a worker that only forgot its last line would else do its work twice, and be paid for twice.

**END-31** A sign belongs to the stretch in which it happened, and not to the one in which somebody reads it. It neither ends a later one
nor begins one.
*Why:* `passed` from the work before would else end the work that was only just given.

**END-32** What is kept for a worker is given to it once its turn is over, also where it waits for something it started, and its stretch
goes on with that. Did its stretch end in any other way first, it is not given: whoever said it is told so.
*Why:* between the last word and what is kept, nobody else may take the folder. And who was stopped must not be woken by an old message.

### Silence and waiting

**END-9** Silence never ends anything and is never written down as the way something ended.
*Why:* long thinking and a dead process look the same from outside. Silence is a reason to look, and only a look finds an end.

**END-10** The time of silence runs from the last sign of the stretch itself, or of something it started and waits for. Work of others, also
on the same piece, neither hides nor lengthens it.
*Why:* otherwise a dead agent stays hidden behind a stranger's build, or a living one counts as silent the moment that build ends.

**END-11** Whoever waits is at work, and it can always be said what it waits for.
*Why:* "waits" alone helps nobody. Who waits for the person needs the person; who waits for its build needs nobody.

**END-12** Whoever waits for the person is not silent, however long that takes.
*Why:* the next sign has to come from the person, so its absence says nothing of the one that waits.

**END-13** That foreman cannot look is no sign of anything; what it cannot tell, it calls not known.
*Why:* a host that is being updated for a minute must not end everything at work.

### What it started

**END-14** Its last word ends a stretch, also where something it started still runs, and whatever the host says of it afterwards.
*Why:* its work is handed in, and only it could say that. A forgotten command, or a host that breaks a minute later, must not keep a
finished result from counting.

**END-15** What is left running is a thing of its own: it is named, it is known who started it, each one has its own end, and several are
several. Whether it still runs, its process says; what the host once listed only says that it was there.
*Why:* only what has a name can be looked at, waited for or ended. And the host goes on listing commands that are long over once the
worker's process is gone.

**END-17** What a worker that foreman started left running is ended by foreman once it is idle, and the session is told its name. What an
agent or a session left running is never ended by foreman. Neither is what the person said may stay, nor what was registered to run on until
the time that was given with it (INT), nor a job: the line and its own limits hold it. And what a worker still waits for is not left
running.
*Why:* a command that waits for input which never comes looks like work, and everything after it stands still. A job that waits an hour for
its place does nothing either, and is right to.

**END-18** When a job ends, everything it started ends with it, except what the person said may stay; that is then left running.
*Why:* the result of a job must not change afterwards, and the computer's strength must go back to the line.

### Sessions and restarts

**END-20** An agent ends with the process it lives in, and not with its session. Does that process speak as another session, its agents
belong to that one. Workers and jobs outlive both.
*Why:* after `/clear` an agent goes on, and may still change files. Workers and jobs were made so that they can outlive a chat.

**END-21** While a session is unheard, its agents are not known. They are at work all the same.
*Why:* after an update a chat may go on working without being able to tell foreman.

**END-22** A process is known by its number, its own beginning and the beginning of the computer, all three. Where the system tells a
beginning by its clock, a small correction of the clock makes no stranger of it.
*Why:* numbers are given again. Without this, a stranger counts as the worker, or is even ended in its place.

**END-23** After a reload, after a chat was compacted, and beside an older version of foreman, the same signs lead to the same answer. What
an older version that knows no stretches wrote down is a reason to look, and never an end.
*Why:* what only one program remembers is lost when it restarts, and the others never knew it.

### Ending something

**END-24** That somebody wants it to end and that it ended are two facts, and both are kept. Of several wishes the first one stands.
*Why:* between the two, a process can break or finish by itself. Whoever reads "cut off" looks for a fault, where the person had simply
stopped it; and a result that came before the wish did anything is not thrown away.

**END-25** The person may end anything that foreman started, with what that left running; the lead and the coordinator, what belongs to a
piece of the project, as far as their role may (CAP); any other session, only what belongs to its own work or was handed over to it, workers
and jobs alike; foreman by itself, only what passed a limit that the person set, or what this specification names. What foreman only
watches, it never ends.
*Why:* to end somebody else's work destroys what nobody here can judge.

## Not proven yet

Tried with Claude Code 2.1.358 on macOS: an agent or worker that is given something after its end, or is woken by its own command, begins
anew under the same name, and Claude Code says which of the two it was; the commands of a worker can be told apart by their processes; the
time of an end stands in the conversation. These rest on reading, or on what Claude Code's makers write:

- **END-26:** what Claude Code says when a real usage limit ends a worker. Until one was seen, such an end is not known, unless the words of
  the limit itself stand in the conversation. That too much was asked at once is not a usage limit, though it bears the same name there.
- **END-20:** that agents go on after `/clear`, and under which session they are heard then.
- **END-15, END-17** on Linux and Windows.
- **END-2** for an agent that is woken after its chat was closed and resumed, and for one that is told something while it is at work.

Numbers that are missing here were moved to [Folders and steps](120-folders-and-steps.md), and are not given again.
