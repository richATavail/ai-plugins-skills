# Roles, places and shifts

Draft. This is a part of [foreman's specification](README.md). It says what must hold, not how foreman does it.

It covers what a role is, who may take one, how many at once, and how they come and go. The capabilities themselves are in
[Capabilities](030-capabilities.md), what happens with events in [Deciding on events](040-deciding-on-events.md), and what is written to a
role in [Messages](340-messages.md).

## The idea

A **role** is a name for a list of capabilities, and no more than that. Anybody can make the roles that fit their work, and call them what
they like. foreman comes with a set of them, as an example that can be used at once. No rule of foreman hangs on the name of a role.

Think of a shop with jobs to fill. Three things are kept apart:

1. **The role** is the job: what it may do.
2. **The place** is one permit for it. It has one holder, or is empty. How many places there are is how many may do that job at once.
3. **The shift** is one chat or agent at work in a place, from clocking in to clocking out.

What should last is tied to the role or its place: settings, instructions, messages. What somebody did is tied to the shift.

## Words

Session, agent, worker, stretch, over and unheard are as in [Who is at work](110-at-work-and-over.md).

| Word | Meaning |
| --- | --- |
| **Role** | A name with a list of capabilities, and with what is in the next table. |
| **Place** | One permit to work in a role. It can have an area. |
| **Area** | A part of the project that a place is for, as the ledger. |
| **General place** | A place without an area. What is in no area of that role belongs to it. |
| **Shift** | The time in which one chat, agent or worker holds a place. |
| **Holder** | Whoever has the shift in a place at this moment. |
| **To clock in, to clock out** | To take a place, and to give it back. |
| **Chat** | A session that a person talks with. It stays the same chat when it is compacted, cleared or resumed. |
| **Without a role** | A chat that holds no place, or an agent or a worker to which the settings give no role. |

Two words are used throughout for what somebody **may do**, and never for what their role is called:

| Short word | Whoever holds a role that has | For |
| --- | --- | --- |
| **the coordinator** | `event.take` | being given what happens, and deciding how it goes on |
| **the lead** | `up.take` | being given what is handed up |

A project can give both to one role, share each out among several, or to none. What nobody has goes to the person (ROL-3).

## What a role has

| | What | If it is not set |
| --- | --- | --- |
| **capabilities** | single ones, or groups, each with where it holds | none but those of everybody |
| **taken by** | a chat that clocks in; an agent or a worker of a certain type; one that foreman starts for an event; one that is started for a review; or a caller from outside with a key (HST-6) | an agent or a worker that is started with it |
| **places** | how many may hold it at once: a number for the general place, and one for each area by itself; the sum is shown | any number in the general place, and one in each area |
| **areas** | the parts of the project for which it has places of their own | none: all its places are general |
| **host, model, effort** | for those that foreman starts ([050](050-hosts.md)) | what is usual there |
| **told at the beginning** | a text, and files to read | nothing more than foreman tells everybody |

## The set that comes along

These are an example that works at once. Each can be changed, renamed, left out, or all of them replaced.

| Role | For | Taken by | Places |
| --- | --- | --- | --- |
| **lead** | the design, the plan, the talk with the person, and what is handed up | a chat | 1 |
| **coordinator** | what happens next with each piece | a worker that foreman starts for one decision | 1 |
| **architect** | to find a cause or design a piece, and to write the brief for it | an agent or a worker | any number |
| **coder** | to build what needs judgment, and to mend what was found | an agent or a worker | any number |
| **basic coder** | to build what a brief leaves no choice in | an agent or a worker | any number |
| **review lead** | to have a piece reviewed | an agent or a worker | any number |
| **reviewer** | to look at code that it did not write | an agent or a worker that is started for a review | any number |
| **releaser** | to prepare a release, without publishing it | an agent or a worker | any number |

A reviewer is a role like the others, and a project can have several, as one that looks at safety alone. But no reviewer can be given more
than a review needs (CAP-4, REV-3).

"Any number" means that foreman does not count; the line still decides when their jobs run ([410](410-the-line.md)).

## How a place changes

| A place is | By | To |
| --- | --- | --- |
| empty | somebody clocks in, or is started with the role | held |
| held | its holder clocks out, or its stretch ends, however it ends | empty |
| held | the person gives it to another chat (ROL-11) | held by that one; the shift before is over in the same moment |
| held | its holder is a session that is unheard | held, and shown as unheard |
| held | the settings have fewer places now, or its area is gone | held until that shift is over, and then gone. What is with it goes to the general place |

## Rules

### What a role is

**ROL-1** A role is known by its capabilities alone. No rule of this specification, and no line of the code, goes by what a role is called,
and a check in the build looks for that. All that foreman does with the roles that come along, it does with any other that has the same
capabilities.
*Why:* roles are a tool for the one who uses them. What only works under the name "lead" would be a rule that nobody can see or change.

**ROL-2** Everywhere, in the record, on a screen and in a message, it can be told which of the three is meant: role, place or shift. What is
to last is addressed to a role or a place. What was done names the shift that did it, the role by which it did it, and by that the session
or agent, its model, and the time.
*Why:* "the coordinator decided" says who was responsible. "The coordinator of 20:14, on Sonnet" says where to look when it was wrong.

**ROL-3** What needs a capability that no role of the project has goes to the person. That it is so is shown with the settings, as what it
is: "nobody is given what is handed up". Is there a role for it and its place empty, ROL-7 holds.
*Why:* somebody may want to decide everything themselves, and has every right to. But nothing may wait for a role that does not exist.

### Places and shifts

**ROL-4** A place has one holder at most. To see that it is empty and to take it is one act: of several who try at the same moment, one gets
it, and the others are told who did.
*Why:* two who do not know of each other undo each other's work.

**ROL-5** A shift begins when the place is taken. It is over when its holder clocks out, when the person gives the place to another, or when
the stretch of its holder ends by the rules for that (END), with a crash too. foreman sees that by itself.
*Why:* nobody can be relied on to clock out, least of all a program that crashed. A permit that is not given back would block the role for
ever.

**ROL-6** A chat that is compacted keeps its place. So does one that goes on by `/clear`: the stretch that begins takes the place over in
the same moment. One that was closed and is resumed gets its place back if that is still empty, and if neither the chat clocked out before
nor the person gave the place to another; else it is told how the place stands. One that was forked holds nothing: the place stays with the
one it was forked from.
*Why:* to the person it is the same chat. They should not have to clock in again each morning.

**ROL-7** An empty place is shown as empty, and that alone is no warning. It becomes one when something waits there and nobody is there for
it: the place is empty, or its holder is unheard. A place for which foreman starts somebody counts as empty only once nobody could be
started for a minute. All that waits is with the place. Whoever takes it next is given it, as are the open decisions that were put from
there.
*Why:* whoever closes the chat in the evening has done nothing wrong. A question that nobody will read is another matter.

### A chat clocks in

**ROL-8** A chat clocks in by `/foreman on`, and out by `/foreman off`, both typed by the person (WRD-4). What `/foreman on` means is for
the project to set:

| It can set | For example |
| --- | --- |
| which role or roles the chat takes, and in which area, or none; or that the person is asked | the lead for the ledger |
| which steps the agent then goes through: a text, and files that it is to read | read the state page, look through the plan, and name what waits for the person |
| several ways, each with a name | `/foreman on ledger`, `/foreman on review` |
| which steps it goes through at `/foreman off` | write down what the next one has to know |

If nothing is set, the chat takes the general place of the one role that is taken by a chat, and is given the state page. If there are
several such roles and nothing is set, the person is asked. An agent that is about to begin a first piece in a chat without a role says that
`/foreman on` can be typed; the chat does not clock in by that.
*Why:* each project begins its work in another way. But a chat must not hold a role without the person knowing.

**ROL-9** The steps are told to the agent, and foreman runs nothing of them. They are shown as the project's words, with the file they come
from. That they were gone through is not checked, and foreman does not say that they were. A chat that was compacted is not given them
again, unless the project sets that; it is given the state page, as ever (TLD-17).
*Why:* the file of a project comes with its code, and the code may come from anybody. foreman must not run a command because somebody cloned
it.

**ROL-10** A chat is given all the places that it asked for, or none. If one of them is held, it is told who holds it, since when, and what
the person can do: give it the place, allow another one, or go on without. It then goes on as before, which for a new chat is without a
role. If the place becomes empty later, it does not get it by itself; the person is told so in a line in that chat. What the chat holds
already it keeps, whatever comes of the rest, and for the same place typed again it is only given the steps and the state page once more. A
place of another role comes to those that it has (ROL-17). Asks it for the same role in another area, it moves, and is told which place is
empty now.
*Why:* whoever opens a second chat for a quick question does not want to take the work over. And who does want it should not have to find
out when.

**ROL-11** The person gives a place that is held to another chat by `/foreman take` in that chat, or by a key in foreman's view. If several
could be meant, they are asked which. All that is with the place, and the open items of the one before, go along (LED-5); that one is told,
and goes on without that role. In the same way `/foreman take` with the name of a chat that held no place takes over what was with that
chat. foreman never gives a held place to anybody by itself, and no session can take one from another.
*Why:* only the person knows which of the two they are going on with.

**ROL-12** What a chat without a role may do is for the settings as well. In the set that comes along it can look at everything, talk with
the person, write to a role, and do what the person asks of it. What of that is work on the project goes into a piece of its own, and the
piece goes the same way as any other: its checks, its review, and whoever coordinates. It does not change the plan, hold results good, or
join, and judges findings only of a review for no piece that it had made.
*Why:* the person must be able to have something done anywhere. But what comes of it has to be seen and judged in the same way.

### Agents and workers

**ROL-13** An agent or a worker has the role, or the roles, that the settings name for its type, if whoever started it may start those
(`role.start`, and for a reviewer `review.start`); foreman may, for a step of a workflow and for an event. What is not covered by that it
does not have, and that is shown. It cannot change its role. Nobody starts somebody in a role that is taken by a chat. What a chat starts is
not in the chat's role.
*Why:* whoever starts somebody in a stronger role and tells them what to decide would have decided it themselves.

**ROL-14** If all places of its role are held, a worker waits for one, in the order in which they were asked for, and it is shown what it
waits for. An agent of a chat is refused, with who holds the places, since it cannot be kept waiting. Is one woken or given something more
after its place went to another, it works without that role until one is free, and that is shown. Nothing that is at work is ended because
the number was made smaller.
*Why:* the number is there so that not more goes on than the person wants. That is no reason to throw away what is half done.

### Areas

**ROL-15** An area is set by what belongs to it: folders, parts of the specification, topics of the ledger, or tickets with all that stands
under them. What a piece or a message belongs to is looked up in this order: what was said of it, its tickets, the parts of the
specification it names, its folders. The first of these that names any area decides. If it names one, it is that; if it names several, or if
none of them names any, it belongs to the general place.
*Why:* something between two areas is what somebody has to look at who sees both.

**ROL-16** Two areas of one role that name the same thing are a mistake in the settings, and are refused with both lines. A folder within
the folder of another area is allowed, and the inner one holds. A role that has areas has a general place besides, also where the settings
do not name one. For one event, and for what is handed up from one area, there is one place that gets it: if two roles could be given the
same, that is a mistake in the settings as well. Of a role with several places alike, each takes what comes next, and what one has taken is
its own.
*Why:* what belongs to two is done by both or by neither, and what belongs to none is not done.

### Several roles at once

**ROL-17** A chat, an agent or a worker can have several roles at once, if the settings say so: a small project joins lead and coordinator
in one chat, and a worker may be coder and releaser. It holds a place of each, is given what is written to any of them, and may do what any
of them may do. In everything that it does stands the role by which it did it; where several fit, all of them. But by that it is no second
pair of eyes: where somebody else has to decide (ARC-11, CAP-4), it is the same one in each of its roles.
*Why:* to join roles should save a chat or an agent, and not the second look.

### Settings

**ROL-18** Roles stand in the person's own file and in that of the project. The person's own can make any role with any capabilities that
can be given, for one project or for all. What a project's file can do by itself is said in CAP-9. foreman can show for each role what
holds, and from which file each part of it comes. If there is a mistake in a file, it is named with its line, and what held before goes on
holding. If nothing held before, nobody is given a role until it is mended.
*Why:* nobody finds out by trying what a role may do. And a file that should have taken something away must not by a typing error allow it.

**ROL-19** The model and the effort of a role hold for whom foreman starts. Those of a chat are the person's to choose. If the chat has
another model than its role names, that is shown, and nothing is refused.
*Why:* the person sees with whom they talk.

**ROL-20** When foreman is updated to roles, a chat that coordinates in a project holds the place that `/foreman on` would give it there, if
it is the only one. If there are several, the person is asked which one it is, by a line in each and as a warning. Until they have answered,
each goes on with its own pieces as before.
*Why:* an update in the middle of the work must not take it out of anybody's hands, and foreman must not choose between two.

## How each rule is held

| How | Rules |
| --- | --- |
| **Refused** | ROL-4 to 8, 10 to 18 and 20: foreman gives the places and the roles. ROL-14 for agents only if that proves possible (see below); else it is *seen* |
| **Seen** | ROL-1, by a check in the build; ROL-3 and 19; that a chat works in a folder without a piece (FLD-3) |
| **Told** | the steps of ROL-9, and what anybody does in a shell |

## Four cases

- **Two chats in one project.** The first typed `/foreman on` and holds the one place of the lead. The person opens a second one in an
  editor and types it there too. It hears that the place is held, and since when. They ask it to look at a fault; it does so in a piece of
  its own. The checks and the review of that piece go by themselves, and the coordinator takes it from there.
- **Somebody works alone and wants no roles.** They leave them all out. Nothing is handed up to anybody: what has to be decided stands in
  their ledger, and the rest goes by itself.
- **A team makes its own set.** *designer* and *tester* take the events of their areas, *chief* is given what goes up, and *publisher* may
  join. None of these names is known to foreman, and all rules hold.
- **The Mac is restarted.** All stretches are over, and so are all shifts. The workflow goes on by its own rules. When the person resumes
  the lead's chat, it has its place again, for nobody took it.

## Not proven yet

- Whether a plugin can refuse to have an agent started in a chat with a reason that Claude then reads (ROL-14), and whether the type of an
  agent can be told before it begins.
- Whether a resumed chat can always be told from a new one (ROL-6), also after an update of Claude Code.
- Whether the words after `/foreman on` arrive as they were typed from the phone and from an editor.
