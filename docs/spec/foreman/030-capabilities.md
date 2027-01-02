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
| **Only when registered** | A mark on a capability: whoever has it registers the action first ([130](130-registered-intent.md)). |
| **The person's** | An action that is in no list, since nobody can be given it. |

## The capabilities

| Group | Capability | It allows |
| --- | --- | --- |
| **look** | `look` | to read everything of the project that the three programs keep: the state page, pieces, results, notes, jobs, the plan, what runs, the ledger, the reviews, what a role may do |
| **note** | `note.keep` | to write notes, follow-ups, points for a pull request, and why something landed without a check |
| | `note.ticket` | to record a ticket in the ledger |
| | `ask.person` | to put a decision to the person, to change its words, and to drop it once it is no longer needed |
| | `says` | to say how one's own work stands |
| **run** | `job.run` | to have a command run or handed over, to wait for it, and to stop it |
| | `job.anyway` | to have one run where foreman advised against it |
| | `intent.register` | to register an action, and to say that it is over |
| **write** | `message.ask` | to write a question to a role |
| | `message.answer` | to answer one that is addressed to one's own role, and to answer a flag |
| | `message.instruct` | to give a role an instruction that is in force until it ends |
| **review** | `review.start` | to have a review made, and to end its look |
| | `review.check` | to record what a second reader made of a finding |
| **steer** | `piece.begin` | to begin a piece or a wave, and to change its name, its tickets and what it is to do |
| | `piece.go` | to have its workflow begin, go on, go back a step, or stop |
| | `piece.drop` | to give it up |
| | `worker.start` | to start a worker, to tell it something, and to stop it |
| | `job.stop` | to stop a job that somebody else asked for |
| **plan** | `plan.change` | to add, change, order, hold and drop rows, and to move tickets |
| | `plan.progress` | to say that a row is begun, built or done |
| | `release.go` | to begin a release that the person ordered, and to say that it is out |
| **decide** | `finding.mended` | to say that a finding was mended |
| | `finding.put-off` | to put one off into a ticket |
| | `finding.not-right` | to say that one is not right, or that two are one |
| | `finding.reserved` | to do either with one that is reserved |
| | `result.hold` | to hold a result good, to leave a step out, and to say that one was done |
| | `piece.join` | to put a finished piece into the line of finished work |
| | `piece.landed` | to say that a piece has landed where git cannot show it |
| | `review.close` | to close a review, and to open it again |
| | `decision.settle` | to settle a decision by what the person said |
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
| **coordinator** | look, note, run, steer; `message.ask`, `message.answer`; `review.start`; `plan.progress`; `finding.mended`, `finding.put-off`, `piece.join`, `review.close` | the project, and only as [040](040-the-coordinator.md) says |
| **architect**, **coder**, **basic coder**, **releaser** | look, note, run; `message.ask` | own |
| **review lead** | look, note, run, review; `message.ask` | own |
| **reviewer** | look, finding | the one review that it makes |
| a **chat** without a role | look, note, run; `message.ask`; `review.start`; `piece.begin`, `piece.go`; `decision.settle`; context | own |
| an **agent or worker** without a role | look, note, run; `message.ask` | own |

Everybody can look at the whole project: "own" holds for what changes something.

## Rules

### The list

**CAP-1** Each action of the three programs belongs to one capability of this list, or is the person's. Where a program is built with an
action that is in neither, the build fails.
*Why:* what nobody sorted would else be open to all, or to none, and nobody would know which.

**CAP-2** Groups and roles only add. None takes something away, and there is no order in which they have to be read.
*Why:* whoever reads a role has to see what it may do without working it out.

**CAP-3** A capability reaches as far as its *where*, and there are no other conditions. Something that lies beyond it is refused like
something that is missing. Nobody has one for another project.
*Why:* conditions that anybody may make up cannot be checked by looking at them. And nothing of one project is told to another (TLD-9).

**CAP-4** A new capability that comes with an update is in the groups that come along, where the list says so. It is in no group that the
person or a project made themselves. After the update the person is told once which are new, and which groups of theirs lack them.
*Why:* an update must not give a role more than somebody chose to give it.

### What happens where one is missing

**CAP-5** A refusal says which capability was missing, which role has it, and who holds that now. Whoever was refused can hand the same
request to that role in the same call, with a reason. It is then a question to that role, and what was asked for is done once somebody there
does it.
*Why:* a small model that only hears "no" tries something else. One that hears who can do it asks there.

**CAP-6** Whether somebody may do something is worked out in one place, from the shift that asks. Who asks is found out by the program, and
never taken from what the one who asks says. If it can only be told that it was a session or one of its agents, as for a command in a shell,
it counts as the one who may do less.
*Why:* who says "I am the lead" would be the lead. And what the lead has to do as the lead can be done by a tool, where the program sees who
it is.

**CAP-7** If foreman is not there, ledger-pane and adversarial-review go by their own fixed rules: what is the person's stays theirs, a
reviewer settles nothing (REV-3), and all else is open to each session of the project.
*Why:* there are no roles without the one who keeps them. But what protects the person's word must not hang on that.

### Who gives them

**CAP-8** Only settings give capabilities. The person's own file says for each project, or for all, what a role may do at most. Where it
says nothing, that is what comes along. The file of the project can give a role less than that, or make roles and groups of its own within
it. What goes beyond is not given, and is named as a mistake, with what the person would have to write to allow it.
*Why:* the file of a project comes with its code. The person's own file does not.

**CAP-9** No action of any role gives somebody a capability. Whoever starts an agent or a worker chooses its type, and by that its role;
which role a step of a workflow has is in the settings.
*Why:* then nobody has to check whether somebody gave away more than they had.

**CAP-10** A capability can have the mark *only when registered*, for a role, a group, or one by one. The action is then refused until it is
registered. A project can set the mark wherever it likes, and cannot take off one that the person's file sets.
*Why:* the same action may be usual for the lead and worth a look when a coder does it.

### Where it ends

**CAP-11** With each role is shown what foreman refuses, and what it cannot: whether the type of agent has a shell, can write files, or can
start others. If a role is meant to do little and its type has a free shell, this is said with the role, in the view and when it is set up.
*Why:* a role without `piece.join` can still type `git merge`. Whoever gives a small model a shell should know it.

**CAP-12** What was refused is kept: who, which action, when, and whether it was handed on. The view shows it for each role.
*Why:* a role that is refused the same thing each day has either a wrong task or too little in its list. Nobody would notice either.

## How each rule is held

| **Refused** | CAP-3, 5, 6, 8, 9, 10: by the three programs, for their own actions |
| --- | --- |
| **Seen** | a merge, a rewritten history or a deleted branch that foreman did not hear of (INT-8) |
| **Told** | everything in the shell and in files; Claude Code's own permissions are the lock there, if the person sets them |

## Not proven yet

- Whether the plugin is always told whether the session or one of its agents uses a tool (CAP-6).
- Whether the tools that a type of agent has can be read in every case (CAP-11), also for types that come from a plugin.
