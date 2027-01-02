# Capabilities: what a role may do

Draft. This is a part of [foreman's specification](README.md). It says what must hold, not how the programs do it.

It covers which actions of foreman, ledger-pane and adversarial-review there are, how they are put together for a role, and what happens
where one is missing. Who holds a role is in [Roles, places and shifts](020-roles-and-places.md).

## The idea

Each thing that can be done through one of the three programs is a **capability**. Capabilities that belong together are a **group**, and a
role is a list of groups and single capabilities. So a role for a small model is made by giving it little, and not by asking it to hold
back.

What these programs do not do themselves, as to change a file or to type a command into a shell, they cannot refuse. There only Claude
Code's own tools and permissions set limits. This is said wherever it matters.

## Words

| Word | Meaning |
| --- | --- |
| **Capability** | The right to one kind of action of one of the three programs, with where it holds. |
| **Group** | A name for several capabilities. |
| **Where** | How far a capability reaches: **own**, **area** or **project**. |
| **Own** | The piece that somebody works on by their task, and what they began, wrote or asked for themselves. |
| **Working role** | One that builds or looks into things and decides nothing: architect, coder, basic coder, review lead, releaser. |
| **Only when registered** | A mark on a capability: whoever uses it has to say what for (CAP-11). |
| **The person's** | An action that is in no list, since nobody can be given it. |

## The capabilities

| Group | Capability | It allows |
| --- | --- | --- |
| **look** | `look` | to read everything of the project that the three programs keep: the state page, pieces, results, notes, jobs, the plan, what runs, the ledger, the reviews, what a role may do |
| **note** | `note.keep` | to write notes, follow-ups, points for a pull request, and why something landed without a check |
| | `note.ticket` | to record a ticket in the ledger |
| | `ask.person` | to put a decision to the person, and to change its words |
| | `says` | to say how one's own work stands, and that one holds a finding or the brief to be wrong |
| | `finding.mended` | to say that a finding was mended |
| | `message.answer` | to answer what was written to oneself or to one's own role, and to answer a flag |
| **run** | `job.run` | to have a command run or handed over, to wait for it, and to stop it |
| | `job.anyway` | to have one run where foreman advised against it |
| | `intent.register` | to register an action, and to say that it is over |
| **write** | `message.ask` | to write a question to a role |

| | `message.instruct` | to give a role an instruction that is in force until it ends |
| **review** | `review.start` | to have a review made, and to end its look |
| | `review.check` | to record what a second reader made of a finding |
| **steer** | `piece.begin` | to begin a piece or a wave, and to change its name, its tickets and what it is to do |
| | `piece.go` | to have its workflow begin, go on, go back a step, or stop |
| | `piece.drop` | to give it up |
| | `worker.start` | to start a worker, to tell it something, and to stop it |
| | `job.stop` | to stop a job that somebody else asked for, and to give up one on a computer that does not answer |
| **plan** | `plan.change` | to add, change, order, hold and drop rows, and to move tickets |
| | `plan.progress` | to say that a row is begun, built or done |
| | `release.go` | to begin a release that the person ordered, and to say that it is out |
| **decide** | `finding.put-off` | to put a finding off into a ticket |
| | `finding.not-right` | to say that one is not right, or that two are one |
| | `finding.reserved` | to do either with one that is reserved |
| | `result.hold` | to hold a result good, to leave a step out, and to say that one was done |
| | `piece.join` | to put a finished piece into the line of finished work |
| | `piece.landed` | to say that a piece has landed where git cannot show it |
| | `review.close` | to close a review, and to open it again |
| | `decision.settle` | to settle a decision by what the person said, and to drop one that is no longer needed |
| | `folder.free` | to say that somebody, or something left running, holds a folder no longer |
| | `piece.take` | to take a piece out of the coordinator's hands, and to give it back |
| | `rule.write` | to write down a rule that the coordinator then goes by |
| **context** | `context.compact` | to have oneself compacted, or to say what an agent is to keep |
| **finding** | `finding.write` | to record findings, checks, gaps and the conclusion of a review that one makes |

**The person's**, and in no group: what WRD-14 names; to clock a chat in and out, and to give a place to another; to approve; to open a
closed list; the settings; the computers that take part; to clean up, to delete, and to take records out or bring them in; to end an
instruction of theirs; and all that is about more than one project.

## What the roles that come along may do

| Role | It may | Where |
| --- | --- | --- |
| **lead** | look, note, run, write, review, steer, plan, decide, context | its area; in the general place, the project |
| **coordinator** | look, note, run, `piece.go`, `worker.start`, `job.stop`; `message.ask`; `review.start`; `finding.put-off` for what is low and no condition; `piece.join`, `review.close` | the project, and only as [040](040-the-coordinator.md) says |
| **architect**, **coder**, **basic coder**, **releaser** | look, note, run; `message.ask` | own |
| **review lead** | look, note, run, review; `message.ask` | own |
| **reviewer** | look, finding | the one review that it makes |
| a **chat** without a role | look, note, run; `message.ask`; `review.start`; `piece.begin`, `piece.go`, `worker.start`; `decision.settle`; context | own |
| an **agent or worker** without a role | look, note, run; `message.ask` | own |

Everybody can look at the whole project: "own" holds for what changes something.

## Rules

### The list

**CAP-1** Each action of the three programs belongs to one capability of this list, or is the person's. Where a program is built with an
action that is in neither, the build fails.
*Why:* what nobody sorted would else be open to all, or to none, and nobody would know which.

**CAP-2** Groups and roles only add. None takes something away, and there is no order in which they have to be read.
*Why:* whoever reads a role has to see what it may do without working it out.

**CAP-3** A capability reaches as far as its *where*. Something that lies beyond it is refused like something that is missing. Nobody has
one for another project, but for one case: a decision that the person answered in this chat (WRD-11). Where the list of a role says more, as
"for what is low", that is checked like the *where*. Settings can make up no other conditions.
*Why:* conditions that anybody may make up cannot be checked by looking at them. And nothing of one project is told to another (TLD-9).

**CAP-4** One condition holds for every role and cannot be taken off: `finding.put-off`, `finding.not-right`, `finding.reserved` and
`result.hold` are refused for one's own work (ARC-11). Own work is code of the piece that the one who asks, or an agent or a worker that
they started by hand, has changed. What foreman saw of that decides. What it cannot see, as a change made in a shell, the one who asks has
to say: that they did not write that code. Is it their own, it goes to another holder of that role, and if there is none, to the person.
*Why:* whoever did it wants to be done, also the lead, and also with a good reason.

**CAP-5** What is new with an update is held at first only by the roles that come along and that nobody changed. In each role that the
person or a project put together, also out of groups that come along, it is off until somebody adds it. The person is told once what is new,
and in which of their roles it is off.
*Why:* an update must not give a role more than somebody chose to give it.

### What happens where one is missing

**CAP-6** A refusal says which capability was missing, which role has it, and who holds that now. Whoever was refused can hand the same
request to that role in the same call, with a reason. It is then a request to that role (MSG-13), and what was asked for is done once
somebody there does it.
*Why:* a small model that only hears "no" tries something else. One that hears who can do it asks there.

**CAP-7** Whether somebody may do something is worked out in one place, from the shift that asks. Who asks is found out by the program, and
never taken from what the one who asks says. If it can only be told that it was a session or one of its agents, as for a command in a shell,
it counts as the one who may do less. If it cannot be found out at all, the action is refused, as not known, and nothing is done.
*Why:* who says "I am the lead" would be the lead. And what the lead has to do as the lead can be done by a tool, where the program sees who
it is.

**CAP-8** If foreman is not installed or the person turned it off, there are no roles, and ledger-pane and adversarial-review go by rules of
their own: what is the person's stays theirs, a reviewer settles nothing (REV-3), a session puts off or rejects no finding on code that it
wrote (REV-8), and a reserved one is for the person alone (REV-17). All else is open to each session of the project. If foreman is there and
cannot be asked just then, that is "not known", and CAP-7 holds.
*Why:* what protects the person's word, and the second pair of eyes, must not hang on a third program.

### Who gives them

**CAP-9** Only settings give capabilities: the project's file says what its roles are and may do, and the person's own file how far that may
go. Without a word of the person's, a project's file can give a role that comes along less; make roles of its own that may do no more than a
working role; name which of its types of agents have which of these roles; and add marks (CAP-11). If it says more, as that a role of its
own may steer, plan or decide, or that its coordinator may do more than the one that comes along, the person is asked once, with what
exactly goes beyond, in words. Do they allow it, that stands in their own file, for this project and for what was asked. Until then the rest
holds, and what goes beyond is shown as not allowed yet. If the project's file goes further later, they are asked for that. What is theirs
alone (ARC-12) and what CAP-4 refuses can be given by neither file.
*Why:* a project should be able to work in its own way. But its file comes with its code, and the code may come from anybody, so a cloned
project must not give itself rights before the person has seen which.

**CAP-10** No action of any role gives somebody a capability. Whoever starts an agent or a worker chooses its type and not its role, and
gets only those roles that they may start (ROL-11).
*Why:* then nobody can have done by a helper what they may not do themselves.

**CAP-11** A capability can have the mark *only when registered*, for a role, a group, or one by one. The action is then refused unless it
is said with the same call what it is for; that is kept as its registration ([130](130-registered-intent.md), INT-2). A project can set the
mark wherever it likes, and cannot take off one that the person's file sets.
*Why:* the same action may be usual for the lead and worth a look when a coder does it.

### Where it ends

**CAP-12** With each role is shown what foreman refuses, and what it cannot: whether the type of agent has a shell, can write files, or can
start others. If a role is meant to do little and its type has a free shell, this is said with the role, in the view and when it is set up.
*Why:* a role without `piece.join` can still type `git merge`. Whoever gives a small model a shell should know it.

**CAP-13** What was refused is kept: who, which action, when, and whether it was handed on. The view shows it for each role.
*Why:* a role that is refused the same thing each day has either a wrong task or too little in its list. Nobody would notice either.

## How each rule is held

| **Refused** | CAP-1 and 3 to 11: by the three programs, for their own actions |
| --- | --- |
| **Seen** | a merge, a rewritten history or a deleted branch that foreman did not hear of (INT-9) |
| **Shown** | CAP-12, CAP-13 |
| **Told** | that somebody wrote code in a shell (CAP-4); everything else in the shell and in files; Claude Code's own permissions are the lock there, if the person sets them |

## Not proven yet

- Whether the plugin is always told whether the session or one of its agents uses a tool (CAP-7).
- Whether the tools that a type of agent has can be read in every case (CAP-12), also for types that come from a plugin.
