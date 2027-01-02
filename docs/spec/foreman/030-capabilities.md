# Capabilities: what can be done, and who may do it

Draft. This is a part of [foreman's specification](README.md). It says what must hold, not how foreman does it.

It covers which actions there are in foreman, how they are put together for a role, and what happens where one is missing. Who holds a role
is in [Roles, places and shifts](020-roles-and-places.md).

## The idea

All that can be done through foreman is a list of actions. Each has one name, which is the same for a tool, a command in a shell, and
whatever calls it from outside; the public ones are foreman's [public API](060-the-public-api.md). A **capability** is the right to one
action, or to a few that are only of use together, as to begin a job, to wait for it and to stop it.

Capabilities that belong together are a **group**, and a role is made of groups and single capabilities. A role for a small model is made by
giving it little, and not by asking it to hold back.

What foreman does not do itself, as to change a file or to type a command into a shell, it cannot refuse. There only the tools and
permissions of the host set limits ([050](050-hosts.md)). This is said wherever it matters.

## Words

| Word | Meaning |
| --- | --- |
| **Capability** | The right to one kind of action, with where it holds. |
| **Group** | A name for several capabilities. |
| **Where** | How far a capability reaches: **own**, **area** or **project**. |
| **Own** | The piece that somebody works on by their task, and what they began, wrote or asked for themselves, also a review for no piece that they had made. |
| **Own work** | Code that somebody changed themselves, or that an agent or a worker changed that they started by hand. |
| **Mark** | *Only when registered*: whoever uses the capability has to say what for (CAP-11). |
| **The person's** | An action that is in no list, since it cannot be given to anybody. |

## The capabilities

| Group | Capability | It allows |
| --- | --- | --- |
| **look** | `look` | to read everything of the project that foreman keeps: the state page, pieces, results, notes, jobs, the plan, what runs, the ledger, the reviews, the settings |
| | `look.given` | to read only what one was given for the task at hand |
| **note** | `note.keep` | to write notes, follow-ups, points for a pull request, and why something landed without a check |
| | `note.ticket` | to make a ticket that stands under none or under that of one's piece, and to add a note, a tag or a link to one |
| | `note.topic` | to say in which topic one's session is |
| | `ask.person` | to put a decision to the person, and to change its words |
| | `says` | to say how one's own work stands, and that one holds a finding or the brief to be wrong |
| | `finding.mended` | to say that a finding was mended, or that it is open after all |
| | `message.ask` | to ask something of a role |
| | `message.answer` | to answer what was written to oneself or to one's own role, and to answer a flag |
| **run** | `job.run` | to have a command run or handed over, to wait for it, to change its order while it waits, and to stop it |
| | `job.anyway` | to have one run where foreman advised against it |
| | `intent.register` | to register an action, and to say that it is over |
| **review** | `review.start` | to have a review made, and to end its look |
| | `review.check` | to record what a second reader made of a finding |
| **finding** | `finding.write` | to record findings, checks, gaps and the conclusion of a review that one makes |
| **steer** | `piece.begin` | to begin a piece or a wave, with its bounds, and to change its name, its tickets and what it is to do |
| | `piece.bounds` | to change the bounds of a piece that has begun |
| | `piece.go` | to have its workflow begin, go on, go back a step, or stop |
| | `piece.drop` | to give it up |
| | `worker.start` | to start a worker, to tell it something, and to stop it |
| | `role.start` | to start an agent or a worker in a role; the settings name which |
| | `job.steer` | to stop or give up a job that somebody else asked for, and to change its order while it waits |
| | `left.end` | to end what was left running |
| **plan** | `plan.change` | to change what tickets say, where they stand, what they wait for and in which release they are; to make many at once; to hold, drop and open them again |
| | `plan.progress` | to say that a ticket is begun, built or done, and that nothing more comes under it |
| | `release.go` | to begin a release that the person ordered, and to say that it is out |
| **events** | `event.take` | to be given events, and to decide on them; the settings can name which (ESC-4) |
| | `up.take` | to be given what is handed up, and to decide on it |
| | `piece.take` | to take a piece out of the hands of whoever takes its events, and to give it back |
| | `message.instruct` | to give a role an instruction that is in force until it ends |
| | `rule.write` | to write down a rule by which events are decided, and to mark a decision as wrong |
| **judge** | `finding.put-off` | to put a finding off into a ticket; the settings can say: only low ones that are no condition |
| | `finding.not-right` | to say that one is not right, or that two are one |
| | `finding.reserved` | to do either with one that is reserved |
| | `result.hold` | to hold a result good, to leave a step out, and to say that one was done |
| | `folder.free` | to say that somebody, or something left running, holds a folder no longer |
| | `found.judge` | to say what something was that was found and that nobody had registered (INT-9) |
| | `piece.join` | to join a finished piece into what it is built on |
| | `piece.landed` | to say that a piece has landed where git cannot show it |
| | `review.close` | to close a review, to open it again, and to say what was done about what it did not check |
| | `decision.settle` | to settle a decision by what the person said, and to drop one that is no longer needed |
| **context** | `context.compact` | to have oneself compacted, or to say what an agent is to keep |

**The person's**, and in no group: what WRD-14 names; to clock a chat in and out, and to give a held place to another; to approve; to open a
closed list; the settings; the keys for callers from outside; the computers that take part; to clean up, to delete, and to take records out
or bring them in, as to archive tickets; to choose who keeps the tickets, and to move them; to end an instruction of theirs; and all that is
about more than one project.

## What the set that comes along may do

| Role | It may | Where |
| --- | --- | --- |
| **lead** | look, note, run, review, steer, plan, judge, context; of events all but `event.take`; `role.start` for architect, coder, basic coder, review lead and releaser | its area; in the general place, the project |
| **coordinator** | look, note, run, steer but for `piece.drop`, `piece.bounds` and `role.start`; `event.take`; `review.start`; `finding.put-off` for low ones that are no condition; `piece.join`, `review.close` | the project |
| **architect**, **coder**, **basic coder**, **releaser** | look, note, run | own |
| **review lead** | look, note, run, review | own |
| **reviewer** | `look.given`, `finding.write`, and `job.run` in its copy of the code | the review that it makes |
| a **chat** without a role | look, note, run, review, context; `piece.begin`, `piece.go`, `worker.start`; `role.start` for the same as the lead; `decision.settle`; and for a review for no piece that it had made, `finding.put-off`, `finding.not-right`, `review.close` | own |
| an **agent or worker** without a role | look, note, run; and review, if foreman started it for a step that is a review | own |

Everybody who has `look` can look at the whole project: "own" holds for what changes something.

## Rules

### The list

**CAP-1** Each action of foreman belongs to one capability of this list, or is the person's, but for what a key allows by itself (CAP-7). An
action that is in neither fails the build. The list stands in one place in the code, and the table here is held against it.
*Why:* what nobody sorted would else be open to all, or to none, and nobody would know which.

**CAP-2** Groups and roles only add. None takes something away, and there is no order in which they have to be read. Everybody can make
groups of their own.
*Why:* whoever reads a role has to see what it may do without working it out.

**CAP-3** A capability reaches as far as its *where*. Something that lies beyond it is refused like something that is missing. Nobody has
one for another project. Only `decision.settle` reaches as far as WRD-11 says, whatever its *where*: to the decisions that are with this
chat, and to those that the person answered in it, also of another project. Where the table names something that the settings can narrow, as
which events or which findings, that is checked like the *where*. Besides these and the conditions of CAP-4 there are none, and no setting
can make one up.
*Why:* conditions that anybody may make up cannot be checked by looking at them. And nothing of one project is told to another (TLD-9).

**CAP-4** Some conditions hold for every role, whatever it is given, and no setting takes them off. Where another part limits a capability
for somebody, it stands here too:

| Refused | To |
| --- | --- |
| `finding.put-off`, `finding.not-right`, `finding.reserved`, `result.hold`, `found.judge` | anybody, for their own work (ARC-11), and to whoever would do it by an instruction of the one whose own work it is; `found.judge` also to whoever did what was found |
| `finding.reserved`, and `result.hold` for a review with a reserved finding open | whoever takes the events of that piece (REV-17) |
| `piece.join`, as long as a reserved finding of the piece is open | everybody (ESC-10) |
| `piece.go`, and `worker.start` to tell the doer of the last step to go on, after a step failed for the second time | everybody but the lead (STP-1) |
| `rule.write` | everybody but the lead (ESC-12) |
| `decision.settle` | everybody but a chat (WRD-11) |
| everything but `look.given`, `finding.write`, and `job.run` in its copy | whoever makes a review, until its look is over, whatever other roles it has (REV-3) |
| `finding.put-off`, `finding.not-right`, `finding.reserved`, `result.hold`, `review.close` | whoever made the review, for that review, also later (REV-3) |
| `finding.write` | each chat, and whoever wrote the code that is looked at (REV-3) |

Whether the thing itself allows an action just then, as a worker that is over and cannot be stopped, is another question, and is answered by
the part on that thing. Of whose work something is, what foreman saw of who changed the code decides; it goes by the chat, and not by its
shift or its stretch. What foreman cannot see, as a change made in a shell, the one who asks has to say: that they did not write that code.
What is refused to one goes to another who may do it for that piece, and if there is none, to the person.
*Why:* whoever did it wants to be done, and whoever coordinates wants to get on, both also with a good reason.

**CAP-5** What is new with an update is held at first only by the roles that come along and that nobody changed. In each role that the
person or a project put together, also out of groups that come along, it is off until somebody adds it. The person is told once what is new,
and in which of their roles it is off.
*Why:* an update must not give a role more than somebody chose to give it.

### What happens where one is missing

**CAP-6** A refusal says which capability was missing, which role has it, and who holds that now. Whoever was refused can hand the same
request to that role in the same call, with a reason. It is then a request to that role (MSG-13), and what was asked for is done once
somebody there does it. If no role has it, it is a decision for the person. Only one that makes a review is offered neither: what it has to
say goes into its findings and gaps (REV-3).
*Why:* a small model that only hears "no" tries something else. One that hears who can do it asks there.

**CAP-7** Whether somebody may do something is worked out in one place, from the shift that asks. Who asks is found out by foreman, and
never taken from what the one who asks says:

| Found out | It may do |
| --- | --- |
| who exactly it is | what their roles allow |
| a session or one of its agents, as for a command in a shell, and not which | what both may do |
| a caller from outside, by a key that the person made for it (HST-6) | what the roles allow that the person gave to this key; and to take and give back their places, which every key allows by itself |
| that it comes from no session and brings no key, as from a terminal that the person opened | look, note and run. For more, the person is asked there, and their key counts (WRD) |
| nothing, or foreman cannot be asked | nothing: it is refused, as not known |

*Why:* who says "I am the lead" would be the lead. And a program that cut itself loose from an agent looks just like the person's own
terminal, so that must not open more.

**CAP-8** Nobody has to set up roles or clock in. A chat without a role can use the ledger, have reviews made and run jobs, as far as the
table above says, and what is the person's and CAP-4 hold there as anywhere. If the person switched foreman off for a project, nothing new
is begun there by it, whoever asks, and every workflow there stops (STP-1). What is at work, also a job that still waits for its place, goes
on to its end, can be stopped, and can still say what it has to, as a finding, its last word, or that a fault is out. foreman says nothing
there by itself; what it kept stays, and the person sees in its view what is open. Is it switched on again, a workflow goes on only once
somebody has it go. That foreman cannot be asked just then is another thing: that is "not known", and CAP-7 holds.
*Why:* somebody who only wants to keep their decisions, or to have a change looked at, should not have to learn the rest first. But what
protects their word, and the second pair of eyes, is there for them too.

### Who gives them

**CAP-9** Only settings give capabilities. What the person writes in their own file counts as it stands there, for one project or for all,
whatever roles they make and whatever they give them. Of the file of a project this counts:

| What it says | It counts |
| --- | --- |
| less for the roles that come along; roles that may do no more than an agent without one; which of its types of agents have which of these; fewer places; what `/foreman on` means; marks; kinds to register; bounds for pieces | at once |
| all else: more for a role; more places, also by an area; the lead's list, since with one less goes up; written rules; questions that are left out or go elsewhere; decisions without a rule; commands for steps; hosts and models | once the person has allowed it |

For the second they are asked once, with what exactly it is, in words. They can allow what stands there now, or this file also as it will be
later, as for a project of their own. Their yes stands in their own file. Until then the rest holds, and what waits for it is shown as not
allowed yet. What is the person's, and what CAP-4 refuses, can be given by neither file.
*Why:* everybody should be able to work with roles of their own. But a project's file comes with its code, and the code may come from
anybody, so a cloned project must not give itself rights before the person has seen which.

**CAP-10** A project's file is read as it stands in the line of finished work, and never with changes that are not joined there yet. So a
piece that changes it, or the written rules, goes up by ESC-4 before it has any effect. Files for one's own computer alone, which are not in
git, count as the person's own.
*Why:* an agent can change each file in its folder. It must not get a right by that before somebody has seen it.

**CAP-11** A capability can have the mark *only when registered*, for a role, a group, or one by one. The action is then refused unless it
is said with the same call what it is for; that is kept as its registration ([130](130-registered-intent.md), INT-2). A project can set the
mark wherever it likes, and cannot take off one that the person's file sets.
*Why:* the same action may be usual for one role and worth a look when another does it.

**CAP-12** No action gives somebody a capability. Whoever starts an agent or a worker chooses its type and not its role, and gets only those
roles that they may start (ROL-13).
*Why:* then nobody can have done by a helper what they may not do themselves.

### Where it ends

**CAP-13** With each role is shown what foreman refuses, and what it cannot: whether the type of agent has a shell, can write files, or can
start others. If a role is meant to do little and its type has a free shell, this is said with the role, in the view and when it is set up.
*Why:* a role without `piece.join` can still type `git merge`. Whoever gives a small model a shell should know it.

**CAP-14** What was refused is kept: who, which action, when, and whether it was handed on. The view shows it for each role.
*Why:* a role that is refused the same thing each day has either a wrong task or too little in its list. Nobody would notice either.

## How each rule is held

| How | Rules |
| --- | --- |
| **Refused** | CAP-1 to 12: by foreman, for its own actions |
| **Seen** | a merge, a rewritten history or a deleted branch that foreman did not hear of (INT-9); CAP-13 and 14 are shown |
| **Told** | that somebody wrote code in a shell (CAP-4); everything else in the shell and in files; the host's own permissions are the lock there, if the person sets them. Who wrote into the person's own files nobody can tell |

## Not proven yet

- Whether the host always tells whether the session or one of its agents uses a tool (CAP-7).
- Whether a command from a terminal of the person's can be told from one in a shell of an agent in every case (CAP-7), also in an editor.
- How a reviewer is recognized that a chat starts itself with a general type: proposed is by the review for which it was started, and not by
  its type.
- Whether the tools that a type of agent has can be read in every case (CAP-13), also for types that come from a plugin.
