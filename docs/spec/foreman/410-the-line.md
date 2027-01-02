# The line, and what limits it

Draft. This is a part of [foreman's specification](README.md). It says what must hold, not how the program does it. Where the program does
otherwise, the program is wrong until the rule is changed.

It covers which jobs wait for their turn, which of them is next, how much of the computer each is counted with, when one is ended for want
of room, and what is said meanwhile. How a job ends and what ends with it is in [Who is at work, and when something is
over](110-at-work-and-over.md), what its result counts for in [When a result counts](210-what-counts.md), and who hears of it in [Who is
told what](330-who-is-told.md).

## The idea

One computer does the work of several projects, sessions and helpers, and of the person, who wants to go on using it. So the jobs of all of
them stand in one line.

1. **Who came first goes first.** Only short jobs go before, and only for a while.
2. **Nobody reckons what cannot be known.** When a job will end is not known, so nothing rests on it. How much it takes can be measured
   while it runs, and what was assumed is given up then.
3. **What foreman's jobs use, what is only kept for them, and what other programs use are three things.** None is ever called by the name of
   another.
4. **Each wait has an end, or somebody is told who can end it.** And the reason shown is the true one.
5. **To end a job is the last resort.** It destroys work, so it is done to save the computer, and never to keep a number.

## Words

| Word | Meaning |
| --- | --- |
| **Order** | One `foreman run`: its command, its folder, the piece or wave it is for, and what was said with it. Another one is the **same** if all of these are. |
| **The line** | All orders for one computer that have not begun, in the order in which foreman there wrote them down. |
| **Share** | How much memory and how many cores all jobs of foreman on a computer may take together: what the person set, else three quarters of the memory and all cores. |
| **Count** | The memory and the cores that are set aside for a job from its beginning (LIN-6, LIN-7). |
| **Uses** | What a job with everything it started holds and takes at this moment, measured. Cores are measured over 15 seconds. |
| **Takes** | The larger of its count and what it uses. |
| **Kept** | What a job takes beyond what it uses. |
| **Used by others** | What of the computer is in use, less what all jobs of foreman use. |
| **Short job** | One that will take no more than 10 minutes: by its limit of time, or by its last run that passed and a quarter more, if that is less. |
| **Shortage** | The computer has too little memory. On macOS: it warns, and less than a sixth is free. Elsewhere: less than a twelfth is free. It is a **grave** one where macOS calls it critical, and elsewhere where less than a twenty-fourth is free. |

Each time counts only while the computer is awake:

| Number | How much | Whose to set |
| --- | --- | --- |
| **Patience:** how long a job waits for cores that others use, and until somebody is told that it waits for memory | 10 minutes | the person |
| **Going before:** how long short jobs may go before one that waits | 30 minutes | the person |
| **Settling in:** after that, what foreman assumed gives way to what it measured | 5 minutes | the person |
| **To spare:** memory that foreman leaves free | a twelfth of all; a sixth while macOS warns | foreman |
| **Before one is ended:** how long a shortage lasts that is not grave, and how long it is waited between two | 10 seconds | foreman |
| **Worth it:** the least that a job uses which is ended for memory | 256 MB | foreman |
| **Limit of time** of a job | 3 hours | the person, and the order |
| **With a registered fault:** limit of time, and limit of memory | 10 minutes, 6 GB | the person, and the order |
| **Limit of output** | 2 GB | foreman |
| **Coming back:** how long a place is kept for somebody who went away from it | 15 minutes | foreman |

What the person sets for the whole computer stands in their own settings. A project can set a smaller share for itself: then its own jobs
together have to keep to that one too. How long a job **has waited** is counted from its order, whatever it waited for, but without the time
in which its place was only kept (LIN-12).

## Rules

### Who is next

**LIN-1** Every order goes into the line of the computer on which it is to run, whoever gives it: the person, a session, an agent, a worker,
a workflow. What agents, workers and other programs do without an order is not in it, and counts as used by others. An order from inside a
job is refused, since it would wait for itself.
*Why:* only what stands in one line can be kept from running all at once.

**LIN-2** Which job begins is worked out in one place, from all that wait and all that run, and nowhere else in the program. The line is
gone through from its beginning, by the number that each order was given and by no clock, and the first one that may begin does. Nobody is
preferred.
*Why:* a clock can be set back. And if somebody is to be preferred one day, or is to have a share of their own, that has to be one rule and
not ten.

**LIN-3** There is room for a job when all of these are so:

| Room | There is room when |
| --- | --- |
| **Share** | what all running jobs take, and its count, are within the share |
| **Free memory** | what is free, less what is kept for running jobs and less what is *to spare*, covers its count; and there is no shortage |
| **Free cores** | the cores that others do not use cover what all running jobs take, and its count, of which no more than three quarters of all cores are asked for here |
| **Alone** | nothing of foreman runs, if the order said that it is to be alone; and no job runs that said so |
| **Share of its project** | what the running jobs of its project take, and its count, are within the smaller share that the project set for itself, if it did |

A job whose count is larger than the share, or than that of its project, is counted with the whole of it. One that is counted with no cores
needs no room in cores.
*Why:* each of these can be lacking while the others are there.

**LIN-4** A job for which there is no room waits. Until it has waited for the time *going before*, a short job that comes after it may begin
if there is room for that one; no other may. After that nobody who comes later begins before it does.
*Why:* a small job need not wait an hour behind a large one. But with each that goes before, the large one waits longer, so this has to end,
and at a time that anybody can read from a clock. Today it is reckoned from the ends of other jobs, which nobody knows.

**LIN-5** A job **waits for others** when there would be no room for it even if nothing of foreman ran, or if there is a shortage. Such a
one holds up nobody, however long it has waited: whoever comes later begins as if it were not there. One that lacks only room in the share
of its project holds up only jobs of that project. What follows once a job has waited for the time *patience*:

| It waits for | What follows |
| --- | --- |
| **cores** that others use | they are not held against it any more |
| **memory** that others use, or the end of a shortage | it goes on waiting, on every system. The person is told, and so is the session that hears of its end: one can close a program, the other ask for less or take the order back. That is also so for a job that the computer, with its system alone, has never enough memory for |
| **another computer** that does not answer (LIN-17) | it goes on waiting, and both are told as well |

*Why:* a program that always runs cannot be waited for. With too few cores a job is only slow. With too little memory it, or another one
that has nearly finished, is ended at once, again and again.

### What a job is counted with

**LIN-6** The count is the first of these that there is, for memory and for cores each by itself:

| | Memory | Cores |
| --- | --- | --- |
| **Said** in the order, or for the step in the settings | that | that |
| **Learned** from runs of the same command in this project on this computer | the most that it used in the last run that passed, or in one since, however that ended. Did none pass: the most that any used, if that is more than what would be assumed | what it used on average in the last run that passed |
| **Assumed** | 8 GB, or a sixth of the share if that is less | none |

*Why:* who gives the order knows best. Who does not know says nothing and is not made to guess: foreman measures it the first time. An
assumption has to be so small that on a small computer two such jobs still run beside each other. And what was ended because it held 40 GB
is not begun again as if it needed 8.

**LIN-7** After the time *settling in* the count follows what was measured:

| | Said or learned | Assumed |
| --- | --- | --- |
| **Cores** | what the job used on average over the last five minutes and a quarter more, and never more than was said or learned | none, as before |
| **Memory** | stays to the end | the most that the job used so far and a quarter more |

All that a job in a container is counted with stays to its end. Did a job use less than half of what was said for it, of the one or the
other, whoever ordered it is told so with its result, with both numbers.
*Why:* nearly all needless waiting comes from cores that are kept and not used: long jobs use half of theirs. If a job takes more again, it
is counted with more at once, and the worst that follows is that some are slower for a while. Memory is another thing: what was said may be
for the last minute of a build, and room that was given away is gone by then.

**LIN-8** What a running job uses is measured and written down while it runs, by whoever runs it, for all to go by. Of a job in a container
foreman can measure nothing: it is taken to use just its count, to its end, and what was learned of the command around it is not its count.
*Why:* today the cores of a running job are written down only as it ends. Until then they count as those of other programs, and the next job
waits ten minutes for a program that does not exist.

### When one is ended

**LIN-9** foreman ends a running job by itself only for these reasons, and says which it was:

| Reason | When |
| --- | --- |
| **time** | it passed its limit of time. Time in the line does not count |
| **its own limit of memory** | it has a registered fault, and uses more |
| **shortage** | there is one that is grave, or has lasted for the time *before one is ended*, and LIN-10 names this job |
| **output** | it printed more than the limit of output |

That its jobs use more than the share is no reason: nothing new begins then. Nor is it one that a job prints nothing; the view shows for how
long.
*Why:* the share says what may begin. When a job that was let in turns out to be larger, nothing is won by destroying it while the computer
still has memory. And many a good job is quiet for long.

**LIN-10** In a shortage one job is ended, and all who see the shortage come to the same one: of those that use at least what is *worth it*,
one with a registered fault, if there is one; else the one that uses most beyond the count with which it began; does none use more, the one
that began last. Before another one is ended, it is waited for the time *before one is ended*, and looked again.
*Why:* who said how much they need is not to pay for who did not. Among those that did nothing wrong, the last one has lost least.

**LIN-11** Does a job run three times as long as the longest of its last five runs that ended by themselves, and five minutes more at least,
whoever hears of its end is told once, and the view shows it. Nothing else follows from it.
*Why:* whether it hangs or the computer is only busy can be judged by who knows the job, and not by a number.

### Its place

**LIN-12** A place in the line belongs to the order, and not to a process. Was the order handed over, or given by a workflow, it stays until
it begins or is taken back. Goes somebody away who waited at it and did not hand it over, the place is kept for the time *coming back*:
whoever gives the same order again has it again. Until then it does not begin and holds up nobody, and after that time it is over as never
began. An order that waits and is changed to ask for less memory, fewer cores or a shorter time keeps its place; changed in any other way it
is another order.
*Why:* an agent ends and its work goes on. And who was let go after four minutes is not to stand at the end again.

**LIN-13** An order that waits does not end because the process is gone that waited for it, as after a crash or a restart of the computer.
Any foreman that looks goes on with it, if its place is to stay by LIN-12; foreman does not run by itself, so that is when it is next used.
Is its folder gone, or has it other code than when the process was last there, it is not begun: it is over as never began, with that as the
reason. An order whose code another computer has is not meant: whoever looks asks there what became of it.
*Why:* it has not begun, so nothing is done twice. But a check of other code than was meant answers no question; a workflow orders it anew
by itself.

**LIN-14** What a job takes is free again as soon as the job is over, also when the process that ran it died before it could write that
down: whoever waits sees that by itself. What the person said may stay after a job counts from then on as used by others.
*Why:* a dead job would else keep others out, and a server that stays would do so for days.

**LIN-15** What the person sets counts from then on for all that waits. A process that waits for an order and finds that a newer foreman was
put in its place has that one go on with the order in its place in the line, and ends only when the order was taken over. Running jobs go on
with the foreman that began them, and the newer one counts them.
*Why:* an update comes while jobs wait, nearly always, and two rules at once in one line are none.

### Another computer

**LIN-16** An order for another computer stands in the line there, and foreman there decides by these rules with the numbers of that
computer. All that was said with the order goes along. Here it takes no room, and it reads as waiting until it has begun there. Why it
waits, since when, and that somebody is to be told (LIN-5) is asked for there, and shown and told here. A computer that has two names here
has one line.
*Why:* only there it is known what runs there.

**LIN-17** The code goes along with the order as the folder has it at that moment, and the result is one for that code. It is put into the
folder there only as the job begins. Does the computer not answer, the order waits here until it does, holds up nobody, and takes the code
along that the folder has then. Until the code was taken over, cleaning up here leaves the folder alone; anybody may be at work in it.
*Why:* the folder here is needed for a moment and not for an hour. And two orders for one folder there do not overwrite each other's code.

**LIN-18** Of orders that need the same folder there, one runs at a time. One that waits for its folder holds up nobody.
*Why:* what keeps two jobs apart is the folder and the room, and not the name of the computer.

### What is said of it

**LIN-19** The place that decides who is next also says why each of the others is not, and no other place works that out. It names the first
of these that is so:

| | The job waits |
| --- | --- |
| 1 | for whoever went away from it to come back (LIN-12) |
| 2 | for the other computer to answer |
| 3 | for its folder there |
| 4 | since the computer is short of memory |
| 5 | for memory, or cores, that others use (LIN-5) |
| 6 | to be alone, or for one that is |
| 7 | for memory, or cores, of the share of its project |
| 8 | for memory, or cores, that foreman's jobs take |
| 9 | behind one that has waited longer |

How long it waited for each is kept with the job.
*Why:* a reason that is made up afterwards can be another than the true one. And whether these rules are good can only be seen from what
made jobs wait.

**LIN-20** A session reads which of these it is and how much its job needs, and nothing of how much there is (TLD-9). It reads that when the
waiting begins, when whoever waits is let go, and on the state page. The person sees in the view what foreman's jobs use, what is kept, what
others use and what is free, each by its name.
*Why:* who sees 20 GB unused beside a job that waits for 8 has to see that they are kept, and for whom.

**LIN-21** Every number in this part stands in one place in the program, by its name here. Where it is the person's to set, the view and the
README say what it is set to and what follows from it.
*Why:* who wants to change how busy the computer is has to find what to turn.

## What the program cannot do

- Keep a job from using more than it was counted with, or from taking all cores. It can only keep others from beginning.
- See peaks of a few seconds, or what a job in a container uses.
- Hold up what nobody ordered with foreman: an agent that runs a build by itself takes what it takes.
- Limit the disk. That is for the watcher of the disk, which is planned.

## Not built before the architecture

LIN-18 lets jobs in several folders run beside each other on another computer, which is new, and LIN-6 lets the settings say what a step
needs. A budget for a project or for whoever coordinates, and levels of importance, are no part of this. LIN-2 and LIN-3 are made so that
they can be added: as one more kind of room, and as another order in the one place that decides.

## Not proven yet

- Whether ten seconds of shortage are quick enough on Linux and Windows, and whether a twenty-fourth is the right mark for a grave one
  there.
- Whether a quarter more than the most that was used is enough after *settling in*. 13 of 100 jobs that were assumed at 8 GB used more than
  that.
- How much is won. The 1415 jobs recorded until now, replayed by these rules, wait 18 hours in all; with cores that stay as they were said,
  32. The replay leaves out what other programs use, and that jobs which run beside each other slow each other down, so less will be won
  than that.
- Whether 30 minutes of *going before* suit. In the replay it makes next to no difference whether it is 10 or 60. Of the jobs so far, one in
  ten waited for more than 9 minutes, and none for more than 50.
- Whether what ended programs used and what running ones use can be added up for a job that starts many short ones beside one that nobody
  waits for. Today the larger of the two is taken, which is too low.
- Whether the code can wait on another computer beside its folder, without being put into it, for all projects that send theirs today.
