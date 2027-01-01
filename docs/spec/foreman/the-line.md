# The line, and what limits it

Draft. This is the sixth part of foreman's specification. It says what must hold, not how the program does it. Where the program does
otherwise, the program is wrong until the rule is changed.

It covers which jobs wait for their turn, which of them is next, how much of the computer each is counted with, when one is ended for want
of room, and what is said meanwhile. How a job ends and what ends with it is in [Who is at work, and when something is
over](at-work-and-over.md), what its result counts for in [When a result counts](what-counts.md), and who hears of it in [Who is told
what](who-is-told.md).

## The idea

One computer does the work of several projects, sessions and helpers, and of the person, who wants to go on using it. So the jobs of all of
them stand in one line.

1. **Who came first goes first.** Another one goes before only where that delays nobody.
2. **What is known is used, and what is assumed is given up as soon as something is known.** How much a job takes can be measured while it
   runs.
3. **What foreman's jobs take, what is only kept for them, and what other programs take are three things.** Each is reckoned for itself, and
   none is ever called by the name of another.
4. **Nobody waits for ever, and nobody waits without the true reason being shown.**
5. **To end a job is the last resort.** It destroys work, so it is done only to save the computer, and never to keep a number.

## Words

| Word | Meaning |
| --- | --- |
| **Order** | One `foreman run`: its command, its folder with the code in it, and what was said with it. |
| **The line** | All orders of one computer that have not begun, in the order in which foreman wrote them down. Every computer has one of its own. |
| **Room** | What a job needs to begin: memory, cores, to be alone if that was said, and on another computer the folder there. |
| **Share** | How much memory and how many cores all jobs of foreman may be counted with together: what the person set, else three quarters of the memory and all cores. |
| **Count** | The memory and the cores that one job is reckoned with. It is worked out by LIN-7 and is not what the job uses. |
| **Said, learned, assumed** | Where a count comes from: from the order or the settings; from the last run of the same command; or from nowhere, and then foreman takes a number of its own. |
| **Used** | What a job with everything it started holds and takes at this moment, measured. |
| **Used by others** | What the computer has in use, less what is used by all jobs of foreman. |
| **Kept** | What a job is counted with beyond what it uses. |
| **Held up** | It waits, and no other job may begin that would delay it. |
| **Length** | How long a job will take: as long as its last run that passed and a quarter more, or its limit of time if that is less or if there is no such run. |

Each time counts only while the computer is awake and foreman runs the job or its waiting:

| Time | How long | Whose to set |
| --- | --- | --- |
| **Patience:** how long a job waits for what others use | 10 minutes | the person |
| **Settling in:** after that, what foreman assumed gives way to what it measured | 5 minutes | the person |
| **Short:** a job of this length may go before others whose turn nobody can reckon | 10 minutes | foreman |
| **Shortage:** the computer has to be short of memory for so long before a job is ended for it | 10 seconds | foreman |
| **Limit of time** of a job | 3 hours; 10 minutes with a registered fault | the person, and the order |
| **Coming back:** how long a place is kept for somebody who went away from it | 15 minutes | foreman |

What is the person's to set for the whole computer stands in their own settings. A project can only lower it for its own jobs.

## Rules

### Who is next

**LIN-1** Every order goes into the line of the computer on which it is to run, whoever gives it: the person, a session, an agent, a worker,
a workflow. What agents, workers and other programs do without an order is not in it, and counts as used by others. An order from inside a
job is refused, since it would wait for itself.
*Why:* only what stands in one line can be kept from running all at once.

**LIN-2** Which jobs begin is worked out in one place, from all that wait and all that run, and by nothing else in the program. The order is
the one in which foreman wrote them down, and no clock plays a part in it. Nobody is preferred.
*Why:* a clock can be set back. And if somebody is to be preferred one day, or is to have a share of their own, that has to be one rule and
not ten.

**LIN-3** A job begins when it is next and there is room of every kind for it:

| Room | There is room when |
| --- | --- |
| memory of the share | the counts of all running jobs and its own are within the share |
| memory that is free | what is free, less what is kept for running jobs and less what the computer needs to spare, covers its count |
| cores of the share | the counts of all running jobs and its own are within the share |
| cores that are free | the cores less those used by others cover the counts of all running jobs and its own, of which at most three quarters of all cores are asked for |
| alone | nothing of foreman runs here. A job that is counted with more than the share is treated as one that is to be alone |

*Why:* each of these can be lacking while the others are there.

**LIN-4** Is there no room for it, it is held up, and a later one may begin only if that delays nobody before it: if there is room for both,
or if its length ends before the one before could begin. Is the length of a running job not known, or is it past it already, so that nobody
can reckon that, only jobs that are *short* may begin.
*Why:* a large job would else be passed for ever. And a small one need not wait for an hour when it is in nobody's way.

**LIN-5** Does a job lack only what others use, later ones may go before it, since it does not wait for them. That ends once it has waited
for the time *patience* altogether, whatever it waited for: from then on it is held up. Once it then lacked nothing but cores used by others
for the time *patience*, it begins all the same.
*Why:* a program that always runs cannot be waited for. Today a large job gets one second of patience each time the line is empty, and then
a small one goes first.

**LIN-6** No job begins while the computer is so short of memory that one would be ended for it (LIN-10), however long it waited, and on no
system. Did it wait for that for the time *patience*, the person is told.
*Why:* it, or another one that has nearly finished, would be ended at once, again and again. Only the person can close a program.

### What a job is counted with

**LIN-7** The count is the first of these that there is, for memory and for cores each by itself:

| | Memory | Cores |
| --- | --- | --- |
| **Said** in the order, or for the step in the settings | that | that |
| **Learned** from the last run of the same command in this project on this computer that passed; did none pass, from the last that ended by itself | the most that it used | what it used on average |
| **Assumed** | 8 GB, or a sixth of the share if that is less | none |

Is more used than that, the count is what is used, for as long as it is. In a container only what was said counts, or what is assumed, since
foreman sees only the command around it.
*Why:* who gives the order knows best. Who does not know has nothing to say, and is not made to guess: foreman measures it the first time.
And an assumption has to be small enough that on a small computer two such jobs still run beside each other.

**LIN-8** What was assumed is given up after the time *settling in*: from then on the job is counted with the most that it used so far and a
quarter more. What was said or learned stays to the end. Did a job use less than half of what was said for it, whoever ordered it is told so
at its end, with both numbers.
*Why:* half of all jobs are counted with 8 GB and never hold 2. But what was said may be for the last minute of a build, and room that was
given away is gone by then.

**LIN-9** What a running job uses is measured and written down while it runs, by whoever runs it, for all to go by. Only what is left after
that is used by others. Room that is kept and not used is never called used, by others or at all.
*Why:* today the cores of a running job are written down only as it ends. Until then they count as those of other programs, and the next job
waits ten minutes for a program that does not exist.

### When one is ended

**LIN-10** A job is ended for want of memory only in two cases: it is one with a registered fault and passed the limit of its own; or the
computer has been short of memory for the time *shortage*, as its system says it, or is so short that it cannot wait. That more is used than
the share is no reason. Nothing new begins then.
*Why:* the share says what may begin. When a job that was let in turns out to be larger, nothing is won by destroying it while the computer
still has memory.

**LIN-11** In a shortage one job is ended, by one decision, whoever sees it first: one with a registered fault, if there is one; else the
one that uses most beyond its count; does none, the one that began last. After that it is looked again for the time *shortage* before
another one is ended. Has foreman no job that would free anything worth it, it ends none.
*Why:* who said how much they need is not to pay for who did not. Among those that did nothing wrong, the last one has lost least.

**LIN-12** Each job has a limit of time, and is ended when it is reached. The time in the line and the time in which the computer sleeps do
not count. That a job prints nothing ends it never, and is shown.
*Why:* a command that hangs would else keep its room for ever. But many a good one is quiet for long.

**LIN-13** Does a job run three times as long as the longest of its last five runs that ended by themselves, and five minutes more at least,
whoever hears of its end is told once, and the view shows it. Nothing else follows from it.
*Why:* whether it hangs or the computer is only busy can be judged by who knows the job, and not by a number.

### Its place

**LIN-14** A place in the line belongs to the order, and not to a process. Goes the one away who waited at it, it is kept for the time
*coming back*, and who gives the same order again in that time has it again; meanwhile it holds nobody up. Was it handed over, or ordered by
a workflow, it stays until it begins or is taken back.
*Why:* an agent ends and its work goes on. And who was let go after four minutes is not to stand at the end again.

**LIN-15** Is the process gone that waited for an order, as after a crash or a restart of the computer, the next foreman that looks goes on
with it, if somebody still counts on it by LIN-14. Is the code in the folder no longer the same as when the process was last there, or the
folder gone, the order is not begun: it is over as given up, and whoever ordered it is told, with why.
*Why:* it has not begun, so nothing is done twice. But a check of other code than was meant answers no question.

**LIN-16** The room of a running job is free again as soon as all that it started is gone, also when the one that ran it died before it
could write that down. Whoever waits sees that by itself, without anybody using foreman.
*Why:* a dead job would else keep others out.

**LIN-17** What the person sets counts from then on for all that waits. What an older foreman still has in the line or at work is counted
with the others, and its place is not lost when the record changes: it is taken on as in LIN-15.
*Why:* an update comes while jobs wait, nearly always.

### Another computer

**LIN-18** An order for another computer stands in the line there, which decides by these rules with the numbers of that computer. All that
was said with the order goes along. Here it takes no room, and it reads as waiting until it has begun there. A computer that has two names
here has one line.
*Why:* only there it is known what runs there.

**LIN-19** From the order until its code was taken over, the order holds the folder here, as a job does that runs in it. What is sent is the
code that the folder has when it is sent, and a change since the order is said.
*Why:* a worktree that is cleaned away in between takes the job with it.

**LIN-20** There, orders that need the same folder wait for each other. Others begin beside each other where there is room.
*Why:* what keeps two jobs apart is the folder and the room, and not the name of the computer.

### What is said of it

**LIN-21** The reason why a job waits is given by the place that decides it, and no other place works one out. It is the first of these that
is so: for its turn on that computer; that nobody can be beside it; for memory or cores that foreman's jobs are counted with; for memory or
cores that others use; that the computer is short of memory; behind one that is held up. With it is kept since when, and how long the job
waited for each.
*Why:* a reason that is made up afterwards can be another than the true one. And whether these rules are good can only be seen from what
made jobs wait.

**LIN-22** A session reads which kind of room its job waits for and how much of it the job needs, and nothing of how much there is (TLD-9).
It reads that when the waiting begins, when the one who waits is let go, and on the state page. The person sees in the view what is used by
foreman's jobs, what is kept, what others use and what is free, each by its name.
*Why:* who sees 20 GB unused beside a job that waits for 8 has to see that they are kept, and for whom.

**LIN-23** Every number in this part has one place in the program, by its name here. Where it is the person's to set, the view and the
README say what it is set to and what follows from it.
*Why:* who wants to change how busy the computer is has to find what to turn.

## What the program cannot do

- Keep a job from using more than it was counted with, or from taking all cores. It can only keep others from beginning.
- See peaks of a few seconds, or what a job in a container uses.
- Hold up what nobody ordered with foreman: an agent that runs a build by itself takes what it takes.
- Limit the disk. That is for the watcher of the disk, which is planned.

## Not built before the architecture

LIN-20 lets two jobs run at once on another computer, which is new, and LIN-7 lets a step of a workflow say what it needs. A budget for a
project or for whoever coordinates, and levels of importance, are no part of this. LIN-2 and LIN-3 are made so that they can be added: as
one more kind of room, and as another order in the one place that decides.

## Not proven yet

- What tells on Linux and Windows that memory is short for ten seconds, as the warning of macOS does, and whether ten seconds are quick
  enough there.
- Whether a quarter more than the most that was used is enough after *settling in*. 13 of 100 jobs that were assumed at 8 GB used more than
  that.
- Whether what ended programs used and what running ones use can be added up for a job that starts many short ones beside one that nobody
  waits for. Today the larger of the two is taken, which is too low.
