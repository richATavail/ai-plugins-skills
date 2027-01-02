# Tickets and the plan

Draft. This is a part of [foreman's specification](README.md). It says what must hold, not how foreman does it.

It covers the work that is to be done: how it is written down, how it hangs together, when it is over, where it is kept, and how it gets to
another place and back. How a piece of it is then worked on is in [Folders and steps](120-folders-and-steps.md). What is asked and answered
about it is in [The ledger](320-the-ledger.md).

## The idea

A **ticket** says what is to be done. A question is over once it was answered; a ticket is over once the work is done, and what it says is
part of the project for good. So the two are kept apart, and point to each other.

1. **There is one kind of thing.** A plan, a milestone, an epic and a small fault are all tickets. What makes one larger is what stands
   under it.
2. **How a ticket stands is worked out** from what is under it, what it waits for and what landed. Only what nobody can see is said.
3. **Each ticket has one keeper:** foreman, or a tracker that the project chose. Nobody else holds a second truth.
4. **What a ticket can have is a closed list.** All that a project wants besides goes into tags and words.
5. **Whoever has tickets in foreman can take them out again,** whole, and bring them in elsewhere.

## Words

| Word | Meaning |
| --- | --- |
| **Ticket** | One thing that is to be done, or that was. |
| **Under, above** | A ticket can stand under one other. What stands under it is a part of it. |
| **Group** | A ticket with others under it, whatever a project calls it, as an epic or a milestone. |
| **Plan** | A group with none above it that was named as a plan. It can be approved (WRD-7). |
| **Waits for** | It cannot begin until that is there: another ticket, a decision, a time, or a release. |
| **Release** | A name, and the tickets that are to go out under it. |
| **Keeper** | Whoever holds the tickets of a project: foreman, or a tracker. |
| **Tracker** | A program outside foreman that holds tickets, as beads, GitHub or Jira. |
| **Ours** | The tickets that the keeper holds, whoever that is. |
| **Outside ticket** | One in a tracker that is not the keeper, as an issue of GitHub beside tickets in beads. |
| **Archive** | The whole of some tickets in one text, from which they can be brought back. |
| **Stub** | What stays here of a ticket that was archived: its ID, names, title, tags, what it stood under, how it ended, its links, where the archive is and its sum, and all that could not go along. |

## What a ticket has

| | What |
| --- | --- |
| **ID** | one of its own; and the names by which others know it, as an earlier ID or that of an outside ticket |
| **title, text** | what is to be done, and why; what has to be true in the end; how it is to be built, if that is known |
| **kind, weight** | task, fault, feature, or a kind that the project names; how urgent it is, in five steps |
| **tags** | words that the project chooses |
| **place** | what it stands under, and in which order among those beside it; its release |
| **waits for** | the tickets, decisions, times and releases that come first |
| **belongs with** | tickets that are only to be seen together; one that it is a double of, or that takes its place |
| **from** | the finding, question, decision or ticket that it came from |
| **done by** | the pieces that work on it, and the commits that they landed with |
| **notes** | what was learned on the way, each with who wrote it and when |
| **links** | files, pages, parts of a specification, outside tickets |

Who it is given to, hours, sprints and fields of a project's own are not in it. Who works on it, its piece says.

## How a ticket stands

The first line that fits decides:

| It is | When |
| --- | --- |
| **not known** | its tracker does not answer, or has no such ticket any more and nobody dropped it here. Beside it stands how it stood when it was last asked, and when that was |
| **dropped** | somebody who may said so, with a reason, or that it is a double or that another takes its place |
| **done** | TKT-5 says so |
| **held** | somebody who may said of it, or of one above it, that it is not to begin, with a reason, or until when |
| **waiting** | something that it waits for, or that one above it waits for, is not there yet: a ticket that is not done, a decision that is not settled, a time that has not come, a release that is not out |
| **under way** | a piece for it has begun, or somebody said that they began; of a group: one under it is under way or done |
| **ready** | none of these |

*Over* is what is done or dropped. What is not known is neither over nor open, and nothing is begun by it. All others are *open*.

## Rules

### One kind of thing

**TKT-1** Everything that is to be done is a ticket, also what was put off from a review, work that is still owed, and a row of a plan.
There is no second list of work beside them. A follow-up (`note.keep`) only reminds a session at some time; where it is about work, it names
the ticket. What an older foreman kept goes on: a row of a plan is a ticket, with those under it that it named, and a ticket that was
recorded in the ledger is one of the keeper's or an outside one.
*Why:* two lists of the same work have to be held alike by hand, and one of them is wrong soon.

**TKT-2** What a ticket can have is the table above. To add to it is a change of this part. What a project wants besides, it says with tags,
and foreman searches and groups by them, and draws nothing else from them.
*Why:* each program for tickets grew until nobody could see through it. Each field was good for somebody.

**TKT-3** A ticket stands under one other at most. Nothing waits for itself, by whatever way round, and nothing waits for what it stands
under or for what stands under it. What would make it so is refused, and the circle is named. Was something dropped that a ticket waits for,
it goes on waiting: for the one that took its place, if there is one, and else until somebody who may takes that off; for a decision WRD-5
says who may. The lead is told.
*Why:* a circle stands still for ever, and nobody finds it by looking at one ticket. And what was dropped was not done.

**TKT-4** How a ticket stands is worked out in one place, by the table above, whenever somebody asks (ARC-6). What could begin now, and in
which order, follows from it: what is ready, the more urgent first, and then by its place in the plan.
*Why:* "blocked" that somebody set by hand stays when its reason is gone.

**TKT-5** A ticket is done once both are so: all that stands under it is over; and a piece for it has landed of which it was said that it
covers all of it, or somebody who may (`plan.progress`) said that nothing more is to be done, and by what that can be seen. Is all under a
group over and nobody said that, the lead is asked once whether more comes, and is woken for it if something waits for that group. To drop a
group drops all that is open under it, each with an entry of its own; what is done there stays done. To drop is refused while a piece works
on the ticket or on one under it, and that piece is named. What is over can be opened again, with a reason, and with it what it stands
under. None is ever over by its age, nor since it was not found.
*Why:* a piece often does half of it. And a group that is done whenever it is empty for a moment is done too early.

**TKT-6** Each change of a ticket is an entry of its own, which names who, by which role, when, and what stood there before. What a ticket
says now is worked out from its entries, and no entry is changed or taken away. Notes are added, and none is written over.
*Why:* whoever wonders why it says something else than last week has to find out. And entries of two who did not know of each other can be
put together, where two finished texts can only replace each other.

**TKT-7** An ID is given once and never again, also not by another computer that knows nothing of this one. It is short enough to be typed.
A ticket is found by each of its names, and a name that two have is asked about.
*Why:* IDs stand in documents, commits and talks that nobody will change. And two lists in which the same ID means two things can never be
put together.

**TKT-8** Tickets are found by words in all that they say, by tag, kind, weight and how they stand, by what they stand under or wait for, by
release, by where they came from, and by who did something with them when. An answer says how many there are, also where it shows fewer, and
how many archived ones it could search only by their stub.
*Why:* who finds nothing makes it a second time.

**TKT-9** Several tickets that belong together, as a group with all that is under it and what waits for what, can be made in one call: all
of them, or none.
*Why:* half a plan looks like a whole one.

### What they are tied to

**TKT-10** A ticket belongs to a project, as LED-1 says it of the ledger, and hangs on no session. Whoever clocks in finds all of them.
*Why:* the work is the project's, and chats come and go.

**TKT-11** A decision names the tickets that wait for it, and a ticket the decisions that it rests on. Was one of these settled, the outcome
is written to the ticket as a note, with the person's words as they wrote them, and is kept there when the ledger lets the decision go
(LED-10). It is a note, and approves nothing anew.
*Why:* what was asked is soon forgotten, and may be. Why the work looks as it does may not.

**TKT-12** A release names its tickets. What one of them waits for, and what is in another release or in none, is shown with it, and nobody
puts it in by themselves. Once the person closed the list, it is changed only by their yes, which binds (WRD-5). A fault that was mended on
the way and is not in the list is named beside it, before the release is begun and with what is said of it afterwards. foreman publishes
nothing by itself (ARC-12).
*Why:* who says "release 1.0" means the list that they saw.

### Who keeps them

**TKT-13** The tickets of a project have one keeper: foreman, unless the person named a tracker for it. Does foreman find tickets of the
project in a tracker and the person never said anything of it, they are asked whether that is to be the keeper, and it is a warning until
they have answered; until then those tickets count as outside ones, and new ones are foreman's. Everything else in foreman asks this module
and knows no keeper by name; what is special to a tracker stands behind one boundary, as for a host (HST-1 to HST-3). What the keeper cannot
do is said, where the keeper is chosen and with each ticket that it concerns:

| If the keeper cannot | This holds |
| --- | --- |
| say who changed something, or refuse it to a role | CAP holds for what goes through foreman; what somebody did there by another way stands as by the tracker |
| keep each change (TKT-6) | what foreman did or saw is kept here; the rest is not known |
| hold a part of what a ticket has, or a plan, its order and its releases | foreman keeps that part, and names it as its own |
| make many at once (TKT-9) | foreman makes them one by one, names those that are missing if it breaks off, and goes on from there |
| give out its tickets whole | it can be a keeper, and foreman can move nothing from it |

*Why:* who works with a tracker today should have all of foreman, as far as it goes. But two who both hold that they have the truth never
agree for long.

**TKT-14** Whether a ticket is over, its tracker says, and nobody else: for ours where a tracker is the keeper, and for each outside one.
Its words for that stand in its settings; that something is blocked, set there by hand, counts as *held*. How an open one stands is worked
out by the table, from what the tracker holds. Does a landing or TKT-5 say of one that it is done, foreman writes that to the keeper. As
long as the two do not agree, as where that failed or a group was closed there over open tickets, the tracker's word holds, what speaks
against it stands beside it, and it is a warning.

Shown with each is when its tracker was last asked. It is asked for each one that is shown, also if it is over, and for one that is missing
from a list by itself. What a session did in a shell is no more than a hint to ask. Says the tracker that there is no such ticket, that is a
warning until somebody who may has dropped it here; this is the one case in which that is said here and not there. Does a tracker not
answer, nothing takes the place of its answer, and that it does not is said and is a warning. Only of a tracker for which there is no way to
ask, as its settings say, holds what the person or a session last reported, as reported.
*Why:* if a ticket were over since one answer does not name it, one look into the wrong database would end them all.

### Tickets outside

**TKT-15** An outside ticket can be named by itself, take a place in the plan and be waited for; it then stands as its tracker says. A
ticket of ours can be linked to outside ones, and an outside one to several of ours. If nothing else is set, many of ours hang on one
outside ticket; a project can have each of ours be one of its own there, or a part of a larger one. Each of the two says how its own side
stands, and neither ends the other. Is the outside one over and one of ours on it still open, or the other way round, the lead is told, and
it is a warning until somebody brought the two together or said that it is to be so.
*Why:* a small step of an agent is of no use to a team that looks at its own list. And who closes something there knows only what they see
there.

**TKT-16** What foreman writes to an outside ticket is read by others. It writes there only once the person has said yes for that project,
that tracker and that kind of text (WRD-7, ARC-12), and they see before what it will look like. What the person wrote in the ledger,
addresses, sign-ins and paths of this computer do not go along, and it is said that they were left out; words of theirs go only where they
say so. What foreman wrote there bears the IDs of our tickets, and it changes nothing there that it did not write, but for what the person
allowed by name. Where a tracker is the keeper, to name it as that is this yes, which the person is told as they do it, and foreman changes
the tickets there as they have to be; but the person's words, addresses, sign-ins and paths stay here, as a part that foreman keeps
(TKT-13).
*Why:* what was once public stays so.

### Out and in again

**TKT-17** There is one form for tickets that leave foreman: as a file, as an archive in an outside ticket, or to another computer. It holds
all that the tickets have, with their entries, says by which version it was made, and names what had to be left out of it (TKT-16). Of what
was written foreman keeps a sum, here and not only there, by which it can be seen whether it is still the same. A person can read it. Each
later foreman can read each earlier form.
*Why:* an archive that nobody can open in three years was a deletion.

**TKT-18** Where foreman is the keeper, what is over can be archived once the person has said where to, and after what time; 90 days if they
name none. From a tracker foreman takes nothing away. It goes only if all that rests on it is over, and a group only as a whole. What goes,
when, and how much is left is shown before the first time.
*Why:* what is done is rarely read, and holds up each search. But nobody should have to find out afterwards that it is gone.

**TKT-19** To archive is done in this order: it is written, read back from where it was written to, and compared; only then is it taken away
here. Is anything missing or different, all stays here, and that is said. What had to be left out is never taken away here: it stays with
the stub, and the stub stays for good, and stands as the ticket ended.
*Why:* between "sent" and "is there" lies all that can go wrong. And a link that leads nowhere is hidden work.

**TKT-20** What was archived can be brought back, one ticket or a whole archive, under the same IDs. Is it there already, the entries of
both are put together, and none is written over; what stayed with the stub is joined to it again. The time after which it is archived runs
anew from that day. What comes in is a text of others (TLD-15): it approves nothing, also where it names words as the person's. Does the sum
not fit, foreman shows where it differs from the stub and what it cannot tell, and brings it in only if the person wants it so.
*Why:* others can write where the archive lies.

### From one keeper to another

**TKT-21** foreman can move the tickets of a project from one keeper to another, and does it in steps that the person begins one by one:

| Step | What happens |
| --- | --- |
| **look** | all is read and nothing is written. It says how many there are of each kind, what will be another word there, and what has no place in the table above |
| **bring over** | they are made with the new keeper, which is not in use yet. Each keeps its old ID as a name |
| **compare** | each ticket is compared with the old one: what it says, what it stands under, what it waits for, how it stands. What differs is listed, and not only counted |
| **switch** | the new keeper holds from now on. This is refused while something differs that the person has not said yes to |

The old keeper is not changed by any of this, and nothing in it is deleted. *Bring over* can be done again as often as one likes: what was
brought over before is not made twice, and what changed there since is taken in. Is something changed there after the switch, that is a
warning. The way back is the same one in the other direction, with all four steps, so that what was made and done meanwhile comes along;
what was brought over from there is known by its old ID, and only what changed is written.
*Why:* nobody gives the work of a year to a program that says "done". They want to see that it is all there, and to have a way back on which
nothing is lost either.

**TKT-22** What has no place in the table goes along as a note that names the field that it was in. What cannot be taken along at all, as
what the old tracker does not give out, is listed before. People are taken over by their name, without their address.
*Why:* what was left out in silence is missed when it is too late.

## How each rule is held

| How | Rules |
| --- | --- |
| **Refused** | TKT-2, 3, 5 to 7, 9, 12, 16 and 18 to 22, where foreman is the keeper; with a tracker, for what goes through foreman |
| **Seen** | TKT-14 and 15: what somebody did in a tracker; a change after a switch |
| **Told** | that an agent makes a ticket of what it finds, and says in it what has to be true in the end |

## Three cases

- **A project begins with beads.** The person names it as the keeper. The plan, the releases, search and what is ready go by what beads
  says. That an agent can change a ticket there in a shell, and nobody sees who it was, is shown with the choice.
- **It moves later.** *Look* says: 604 tickets, 547 ties between them, and one field that becomes a note. They are brought over and
  compared, and two differ: somebody closed them in beads meanwhile. They are brought over once more. Then the person switches. `ps-58nw` in
  an old commit still leads to its ticket.
- **An epic went out with a release, three months ago.** It hangs on an issue of GitHub. Its 23 tickets are written there as one archive,
  read back and compared, and go here, but for their stubs. In the autumn somebody asks why it was built like that. The stub says where it
  is, and the epic is brought back.

## Not decided here

How several people or computers work on the same tickets at the same time is a feature of its own. TKT-6 and TKT-7 are made so that it can
be added.

## Not proven yet

- Which trackers can hold an archive, how large one may be there, and whether as a file or only as words. That is tried for each of them,
  with a large group, before it is offered.
- Whether what beads gives out as its export is all that it keeps. It says itself that its history of changes is not in it.
- What beads says of one ticket in an empty or a wrong database, and whether that differs from one that was deleted (TKT-14).
- Whether 90 days suit.
