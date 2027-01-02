# The disk: watching it, and cleaning up

Draft, planned. Cleaning up is there in part; to watch the disk is not built, and the person has not said yes to it. This is a part of
[foreman's specification](README.md).

It covers how foreman notices that the disk fills up, who hears of it, how somebody says that much room is needed for a while, and what can
be deleted, by whom and how. What becomes of the parts of a closed review is in [Reviews](220-reviews.md) (REV-13), and how long items of
the ledger stay in [The ledger](320-the-ledger.md) (LED-10).

## The idea

Agents fill a disk faster than a person does: each worktree has its builds, each reviewer a copy. Nobody of them sees the sum.

1. **foreman watches and says so early**, with what grew, and whose it is.
2. **Whoever needs the room says so before.** Then nobody is told of what is meant to be.
3. **Watching deletes nothing.** To delete is the person's: each time, or once for a kind of thing.
4. **What cannot be had back never goes by itself.** Work that is not committed is not on the list at all, and what foreman cannot tell for
   certain counts as that. The little else that cannot be had back is named as such, and goes only by hand.

## Words

| Word | Meaning |
| --- | --- |
| **Free** | What can be written now. What the system could make free besides is said apart, and never added. |
| **Location** | A folder that is watched, or a sort of folder, as *the builds of all worktrees*. |
| **Mark** | A size at which somebody is told. |
| **Build folder** | One that git ignores and that a build tool made: its own sign lies in it, or the person's file names it. |
| **Kept nowhere else** | Changes that are not committed, also in files that git was told to take for unchanged; files that git does not know; commits that are on no other branch and nowhere outside; what was laid aside there. |

| Number | How much | Whose to set |
| --- | --- | --- |
| **Low**, of the free space | less than a tenth of the disk, and than 50 GB | the person |
| **Nearly full** | less than a fortieth of the disk, and than 10 GB | foreman |
| **Mark of a location** | none | the person; a project for its own locations |
| **How often:** the free space | every 5 minutes | the person |
| **How often:** the size of the locations | once a day; and when the free space fell by more than 10 GB since | the person |

## Rules

### To watch

**DSK-1** Watched is each disk on which the work of a project lies, the record of foreman, or a location. These locations come along: the
builds of the worktrees of each project, the copies and trials of its reviews, and what foreman keeps itself. The person can name others,
and switch the watching off as a whole.
*Why:* a worktree that comes tomorrow is watched too, without anybody adding it to a list.

**DSK-2** To count sizes never slows the work down noticeably: it goes with the lowest priority, one location after the other, and not while
a job runs that is to be alone. It follows no links, and counts nothing twice. Where a file shares its room with another one, as copies do
on some systems, the size is said as "at most". Did it not come to its end, the size is *not known*, with the last one that was known.
*Why:* to count a million files can take longer than the build that made them.

**DSK-3** Somebody is told when a mark is passed, once. Of a location it is told again only if its size had fallen below the mark by a tenth
in between, or has doubled since. Of the free space there are two marks, *low* and *nearly full*, and each is told again only if there was a
tenth more than that free in between.
*Why:* whoever reads the same sentence each hour stops reading. And what goes on growing is another matter.

**DSK-4** It is said which location or disk it is, how large it is, by how much it grew and since when; which folders in it grew most; for
which piece each is, and whether that has landed; and what can be done: what there is to clean up, and how much that would give.
*Why:* "the disk is full" begins a search. "Six worktrees have landed and hold 90 GB of builds" ends one.

**DSK-5** The lead hears of a location of the project: it goes along, and wakes where the disk is *low* and something of the project can do
with less. The person gets a line, and the phone where they have that on, when a disk is *low* or *nearly full*, or a location is of no
project. To the person it is a warning until it is no longer so. A session hears only sizes of its own project, and of the disk no number,
only that it is short of room.
*Why:* most of it is for the lead to order. But the disk is one for all projects, and what others take is not told to a session (TLD-9).

### To need much for a while

**DSK-6** Whoever is about to need much room registers it (INT) with the kind *room*: in which location, up to what size, and until when, or
until which piece is over; seven days at most, and it can be registered anew. Until then nobody is told of that location, as long as it
stays within that size. It is shown in the view, with who said so and why, and the lead can end it. Is it over, and the location still past
its mark, that is said.
*Why:* a mark is there for what nobody meant. What somebody meant should be on the record, and come to an end.

**DSK-7** While the room is registered by the person, that holds back *low* too, for everybody, as long as it is that location which grew,
within its size. Registered by the lead of a project, it holds *low* back for that project. The person then gets one line when the disk is
low, which says who needs the room, what for, and until when; the phone stays quiet, and it is no warning until the time is over. Registered
by anybody else, it holds back only the mark of the location. Other projects hear of *low* as ever, and *nearly full* is held back by
nobody.
*Why:* whoever orders the work has to be able to say "this is meant, until Friday". But the disk belongs to all projects, so the person has
to know once. And at its end all of them stand still, and records can break.

**DSK-8** Because of a mark foreman deletes nothing, ends nothing, and holds up no job. Only to another computer nothing is sent if less is
free there than its settings say. That order waits, with this as the reason, and the person and whoever ordered it are told as for a
computer that does not answer (LIN-5).
*Why:* a job that waits for room waits for somebody who deletes. That has to be a person, and then the person has to hear of it.

### To clean up

**DSK-9** What can be cleaned up is this, and nothing else:

| What | When | What stays |
| --- | --- | --- |
| the builds of a worktree | nobody holds it; no job runs there, waits for it or has yet to be sent from it; no chat that is open works in it; and no program runs in it or from it, also none that may stay | the worktree; the next build makes them anew |
| a worktree | the same, its branch has landed, and it holds nothing that is kept nowhere else; never the main one, and none that is locked. What git ignores there and is in no build folder, as a database or a file with passwords, is named one by one before the key is pressed; while there is such a file, it is never done by DSK-12 | the branch |
| what jobs printed; notes; results and events in full | their piece has landed or was dropped | of each piece its name, tickets, branch and level; when and with which commit it landed; what was decided on it, by whom, by which rule and why; what was held good or left out; which steps it had and how each ended, so also that it had no review; and what each cost |
| what was kept before *history* and *delete* (INT-8) | the action is over for 30 days; and only by hand, never by DSK-12 | that it was there, and what it was. This cannot be made anew, and the view says so |
| builds and copies of a review | as REV-13 says | as there |
| folders that foreman made on another computer | nobody has an order there for that folder | nothing of it: the code is here |

What is open, what something open rests on, and what foreman cannot tell for certain is named, with the reason, and cannot be picked.
*Why:* but for what is named there, each thing here can be made anew, or is of no more use. What a list says has to be true, for nobody
looks it all up. A mistake in git is often noticed only weeks later.

**DSK-10** A folder is never taken for a build by its name alone. It counts as one only if git ignores all of it, and a sign of a build tool
lies in it or the person's own file names it. A link is taken away as a link, and never what it points to. Nothing is deleted outside of the
folders that foreman found for that project.
*Why:* a folder of source code can be called `target`.

**DSK-11** The person picks what goes, in a view that says of each how large it is and what stays, and presses a key for just that. Right
before it is deleted, foreman looks at each one again, as long as nobody else can begin there; has anything changed, that one is left and
named. One that cannot be deleted does not stop the others.
*Why:* between the list and the key an agent may have begun to work there.

**DSK-12** The person can have a kind of thing of the table go by itself, for a project, with a time: as the builds of a worktree 7 days
after its piece landed. That is an approval for all work of one kind (WRD-7), and nothing goes by itself without it. DSK-9 to 11 hold for it
as they do by hand. It is off when foreman is new.
*Why:* whoever says yes to the same question each week would like to say it once.

**DSK-13** What was deleted is kept as a list: what, how large, when, and by whose yes. An agent can ask for the list of what could go, and
can put it to the person. It can delete nothing by it.
*Why:* whoever misses something has to see whether foreman took it.

## How each rule is held

| How | Rules |
| --- | --- |
| **Refused** | DSK-7 to 13 |
| **Seen** | DSK-1 to 5; that no chat and no program works in a folder (DSK-9), as far as the system tells it: where it does not, the folder is not offered |
| **Told** | DSK-6: that somebody registers it before |

## Two cases

- **A morning that takes 70 GB.** Seven worktrees are built at once. At 50 GB free the person reads: "The disk is short of room: 49 GB free.
  Since 8:10 the builds of seven worktrees grew by 68 GB. Two of them have landed and hold 31 GB." They press the key, pick the two, and go
  on.
- **A large test.** The lead knows that the test data takes 120 GB until Friday, and registers it. The location stays quiet. On Friday
  evening it still holds 120 GB, and the lead is told.

## What it would change elsewhere

- [Registered intent](130-registered-intent.md): a kind *room* comes along, by DSK-6. INT-7 names it with those that are meant to outlast
  whoever registered them.
- [Who is told what](330-who-is-told.md): three facts, a location past its mark, a disk that is low, and one that is nearly full; the last
  two in the list of warnings as well, *low* with the exception of DSK-7.
- [The line](410-the-line.md): LIN-5 and LIN-19 get one more reason to wait, for room on the disk of another computer. "Limit the disk"
  stays among what it cannot do.

## To decide

1. **Whether jobs wait when a disk is nearly full.** Proposed is no (DSK-8). The other way would keep a build from breaking off in the
   middle, and could hold up all projects over night.
2. **Whether something goes by itself** (DSK-12). Proposed is yes, once the person switched it on.
3. **Whether the lead can hold back *low*** (DSK-7). Proposed is for its own project, and that the person gets one quiet line. It could also
   hold back everything, or nothing.

## Not proven yet

- How long it takes to count the worktrees of a large project, and how much of that is saved by looking only where something changed.
- That the sign of a build tool is there for the common ones. Cargo writes one; others may not.
- Whether the numbers for *low* and *nearly full* suit a small disk.
