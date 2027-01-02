# Roles, places and shifts

Draft. This is a part of [foreman's specification](README.md). It says what must hold, not how the programs do it.

It covers who may take which role, how many at once, how they come and go, and what is addressed to whom. What a role may do is in
[Capabilities](030-capabilities.md), what the coordinator decides in [The coordinator](040-the-coordinator.md), and what is written to a
role in [Messages](340-messages.md).

## The idea

Think of a shop with a few jobs to fill. The job is there whether or not somebody is at it. It has a description and a number of permits,
and whoever works clocks in and out.

1. **The role** is the job: what it may do, and how many may do it at once.
2. **The place** is one permit for it. It has one holder, or is empty.
3. **The shift** is one chat or agent at work in a place, from clocking in to clocking out.

What should last is tied to the role or its place: settings, instructions, messages. What somebody did is tied to the shift.

## Words

Session, agent, worker, stretch, over and unheard are as in [Who is at work](110-at-work-and-over.md).

| Word | Meaning |
| --- | --- |
| **Role** | A name with what it may do, the number of its places, and for those that foreman starts a model and an effort. |
| **Place** | One permit to work in a role. It can have an area. |
| **Area** | A part of the project that a place is for, as the ledger. |
| **General place** | A place without an area. What is in no area of that role belongs to it. |
| **Shift** | The time in which one session, agent or worker holds a place. |
| **Holder** | Whoever has the shift in a place at this moment. |
| **To clock in, to clock out** | To take a place, and to give it back. |
| **Chat** | A session that a person talks with. |
| **Lead** | The role that has the say over the design and the plan, and that the person talks with. |
| **Coordinator** | The role that decides by written rules how the work goes on. |
| **Without a role** | A chat that holds no place, or an agent or a worker of a type for which the settings name no role. |

## The roles that come along

| Role | For | Places | Held by |
| --- | --- | --- | --- |
| **lead** | design, the plan, the talk with the person, and what the coordinator hands up | 1 | a chat |
| **coordinator** | what happens next with each piece | 1 | a worker that foreman starts for one decision |
| **architect** | to find a cause or design a piece, and to write the brief for it | any number | agents and workers |
| **coder** | to build what needs judgment, and to mend what was found | any number | agents and workers |
| **basic coder** | to build what a brief leaves no choice in | any number | agents and workers |
| **review lead** | to have a piece reviewed | any number | agents and workers |
| **reviewer** | to review one state of the code, and nothing else ([220](220-reviews.md)) | any number | agents and workers that adversarial-review starts |
| **releaser** | to prepare a release, without publishing it | any number | agents and workers |

"Any number" is what comes along; the line still decides when their jobs run ([410](410-the-line.md)).

## How a place changes

| A place is | By | To |
| --- | --- | --- |
| empty | somebody clocks in | held |
| held | its holder clocks out, or its stretch ends, however it ends | empty |
| held | the person gives it to another chat | held by that one; the shift before is over in the same moment |
| held | its holder is a session that is unheard | held, and shown as unheard |
| held | the settings have fewer places now | held until that shift is over, and then gone |

## Rules

### Role, place and shift

**ROL-1** Everywhere, in the record, on a screen and in a message, it can be told which of the three is meant. What holds on is addressed to
a role or a place. What was done names the shift that did it, and by that the session or agent, its model, and the time.
*Why:* "the coordinator decided" says who was responsible. "The coordinator of 20:14, on Sonnet" says where to look when it was wrong.

**ROL-2** A place has one holder at most. To see that it is empty and to take it is one act: of several who try at the same moment, one gets
it, and the others are told who did.
*Why:* two leads who do not know of each other undo each other's work.

**ROL-3** A shift is part of a stretch. It begins when the place is taken, and is over when its holder clocks out, when the person gives the
place to another, or when the stretch ends by the rules for that (END), with a crash too. foreman sees that by itself.
*Why:* nobody can be relied on to clock out, least of all a program that crashed. A permit that is not given back would block the role for
ever.

**ROL-4** A compaction ends no shift. A chat that goes on by `/clear` keeps its place. One that was closed and is resumed gets its place
back if it is still empty and the chat did not clock out before; else it is told who has it. One that was forked holds nothing: the place
stays with the one it was forked from.
*Why:* to the person it is the same chat. They should not have to clock in again each morning.

**ROL-5** An empty place is shown as empty. That alone is no warning. It is one as soon as something waits there that is addressed to it: a
message, an instruction, something that was handed up, or a fact that only its holder would hear of.
*Why:* a lead who closes the chat in the evening has done nothing wrong. A question that nobody will read is another matter.

### A chat clocks in

**ROL-6** A chat clocks in by `/foreman on`, and out by `/foreman off`, both typed by the person (WRD-4). What `/foreman on` means is for
the project to set:

| It can set | For example |
| --- | --- |
| which place the chat takes: of which role, in which area, or none; or that the person is asked | the lead for the ledger |
| which steps the agent then goes through: a text, and files that it is to read | read the state page, look through the plan, and name what waits for the person |
| several ways, each with a name | `/foreman on ledger`, `/foreman on review` |
| whether a chat's first piece counts as `/foreman on` | no |
| which steps it goes through at `/foreman off` | write down what the next one has to know |

If nothing is set, the chat takes the general place of the lead and is given the state page, and a first piece does not count as `/foreman
on`: the agent is told to ask the person for it.
*Why:* each project begins its work in another way. But a chat should not become the lead without the person knowing.

**ROL-7** The steps are told to the agent, and foreman runs nothing of them. They are shown as the project's words, with the file they come
from. That they were gone through is not checked, and foreman does not say that they were. A chat that was compacted is not given them
again, unless the project sets that; it is given the state page, as ever (TLD-17).
*Why:* the file of a project comes with its code, and the code may come from anybody. Foreman must not run a command because somebody cloned
it.

**ROL-8** If no place is free, the chat is told who holds it, since when, and what the person can do: give it the place, add another one in
the settings, or go on without. It then works without a role. If the place becomes empty later, it does not get it by itself; the person is
told so in a line in that chat.
*Why:* whoever opens a second chat for a quick question does not want to take the work over. And who does want it should not have to find
out when.

**ROL-9** A chat without a role can look at everything, talk with the person, write to a role, and do what the person asks of it. What of
that is work on the project goes into a piece of its own, and the piece goes the same way as any other: its checks, its review, and whoever
coordinates. It does not change the plan, judge findings, hold results good, or merge. What it lacks can be asked of a role (CAP-5).
*Why:* the person must be able to have something done anywhere. But what comes of it has to be seen and judged in the same way.

**ROL-10** The person gives a place to another chat by `/foreman take` in that chat, or by a key in foreman's view. All that is with the one
before goes along (LED-5), and that one is told, and goes on without a role. foreman never gives a place to anybody by itself, and no
session can take one from another.
*Why:* only the person knows which of the two they are going on with.

### Agents and workers

**ROL-11** An agent or a worker has the role that the settings name for its type, from its beginning to its end. If there is none, it works
without a role, and may do what the settings allow to everybody. It cannot change its role. What a chat starts is not in the chat's role.
*Why:* a helper of the lead is no second lead.

**ROL-12** If all places of its role are held, a worker waits for one, in the order in which they were asked for, and it is shown what it
waits for. An agent of a chat is refused, with who holds the places, since it cannot be kept waiting. Nothing that is at work is ended
because the number was made smaller.
*Why:* the number is there so that not more goes on than the person wants. That is no reason to throw away what is half done.

### Areas

**ROL-13** An area is set by what belongs to it: folders, parts of the specification, topics of the ledger, or rows of the plan. What a
piece or a message belongs to is worked out in this order: what was said of it, its rows, the parts of the specification it names, its
folders. If that gives one area, it is that. If it gives none or several, it belongs to the general place.
*Why:* something between two areas is what one person has to look at who sees both.

**ROL-14** Two areas of one role that name the same thing are a mistake in the settings, and are refused with both lines. A folder within
the folder of another area is allowed, and the inner one holds. A role that has areas has one general place besides, also where the settings
do not name it.
*Why:* what belongs to two is done by both or by neither, and what belongs to none is not done.

### One chat in two roles

**ROL-15** A chat may hold places of several roles at once, if the project sets that, as in a small project where the lead coordinates too.
It may then do what any of them may do. But by that it is no second pair of eyes: where somebody else has to decide (ARC-11), such a chat is
the same one, and the person decides.
*Why:* to join two roles should save a chat, and not the second look.

### Settings

**ROL-16** Roles, places, areas and ways to clock in stand in the person's own file and in that of the project. The project's goes before
the person's for its own work, but cannot give a role more than the person's file allows, or, where that says nothing, than what comes along
([030](030-capabilities.md), CAP-8). foreman can show for each role what holds and from which file it comes. If there is a mistake in a
file, it is named with its line, and what held before goes on holding.
*Why:* a project that was just cloned must not give itself rights. And nobody finds out by trying what a role may do.

**ROL-17** The model and the effort of a role hold for whom foreman starts. Those of a chat are the person's to choose. If the chat has
another model than its role names, that is shown, and nothing is refused.
*Why:* the person sees with whom they talk.

## How each rule is held

| Refused | ROL-2, 3, 6, 8, 10, 14, 16: foreman gives the places. ROL-9 and 11, as far as the action is one of the three programs (CAP-6) |
| --- | --- |
| **Seen** | ROL-9, where a chat works in a folder without a piece (FLD-3) |
| **Told** | the steps of ROL-7, and what a chat does in the shell |

## Three cases

- **Two chats in one project, as this project has today.** The first typed `/foreman on` and holds the one place of the lead. The person
  opens a second one in an editor and types it there too. It hears that the place is held, and since when. They ask it to look at a fault;
  it does so in a piece of its own. The checks and the review of that piece go by themselves, and the coordinator takes it from there.
- **A chat is compacted in the middle of the work.** It keeps its place. It gets the state page, and the instructions in force for the lead.
  It does not go through the first steps again.
- **The Mac is restarted.** All stretches are over, and so are all shifts. The workflow goes on by its own rules. When the person resumes
  the lead's chat, it has its place again, for nobody took it.

## Not proven yet

- Whether a plugin can refuse to have an agent started in a chat with a reason that Claude then reads (ROL-12), and whether the type of an
  agent can be told before it begins.
- Whether a resumed chat can always be told from a new one (ROL-4), also after an update of Claude Code.
- Whether the words after `/foreman on` arrive as they were typed from the phone and from an editor.
