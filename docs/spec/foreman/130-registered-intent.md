# Registered intent: what an agent says before it does it

Draft. This is a part of [foreman's specification](README.md). It says what must hold, not how the programs do it.

It covers which actions are registered with foreman beforehand, what foreman does meanwhile, and what it says of those that nobody
registered. The first kind, a fault that is put in on purpose, has its rules in [When a result counts](210-what-counts.md) (CNT-14 to
CNT-17); this part holds for it where those say nothing else.

## The idea

Agents do things that look like mistakes afterwards, though they were meant: a branch has other commits than before, a program runs on, a
test fails. Somebody then looks for a reason, or repairs what was right.

1. **Whoever does such a thing says so first**: what, what for, and where.
2. **foreman does something with it.** It holds back what would suffer, keeps what might be needed again, and looks whether it is over.
3. **What nobody said is shown too.** foreman cannot force an agent, but it can find much of it.
4. **Only what matters to somebody is asked for.** What foreman sees by itself is not.

## Words

| Word | Meaning |
| --- | --- |
| **Kind** | A sort of action that is registered. |
| **To register** | To tell foreman of an action before it is done. |
| **Open** | Registered, and not over. |
| **Seen to be over** | foreman looked, and it is so. |
| **Said to be over** | Somebody said it, and foreman cannot look. |
| **Found** | foreman sees that something of a kind was done, and nobody had registered it. |

## The kinds that come along

| Kind | Said with it | foreman meanwhile | Over when |
| --- | --- | --- | --- |
| **fault**: a fault put in on purpose | the folder | as CNT-14 to CNT-17 say | every file is as it was before |
| **runs on**: a program that is to go on after its agent | the command, and until when, at most 12 hours | does not end it for being idle until then (END-17). It holds its folder like anything left running, and a job still ends all that it started (END-18) | its process is gone, or the time has passed |
| **other folder**: work in the folder of another piece | which one, and whether files are changed | counts both as holding it (FLD-4), and begins no step there | whoever registered it is over, or says so |
| **history**: to change commits that are there already, or to lay changes aside | the branch | keeps the commit at which the branch was, and what was not committed | whoever registered it says that it is done |
| **delete**: to delete a folder or a branch | which one | says what in it is not kept anywhere else; keeps the last commit | it is gone |
| **end**: to end a program that one did not start | which process | names whose it is, if it knows | its process is gone |
| **join**: to merge into the line of finished work, or to publish | what, and into what; to publish, by which yes of the person's | begins no step on that piece and no other joining into that line | the commits are there |
| **quiet**: a measurement that the work of others would falsify, and that is no job of foreman's | for how long, at most 30 minutes | puts it into the line as an order that is to be alone (LIN-3). It waits for its turn like any other, and says when it has come | whoever registered it says so, or the time has passed |
| **outside**: a change to files that do not belong to the piece | which ones | puts the reason beside question 6 of [Deciding on events](040-deciding-on-events.md) | the piece has landed or was dropped, or the files are as before |

## Rules

### To register

**INT-1** A registration has the kind, what it is for, where it holds, and what the table asks for besides. Who and when is filled in by the
program. It goes by a tool and by a command in the shell alike, in one line. The line that an agent or a worker is given to type holds its
own sign, so that it can be told who typed it (CAP-7). Without that it stands there as by the session or one of its agents, and goes by the
session.
*Why:* afterwards somebody asks who did it and why. And what takes more than a line is put off and then forgotten.

**INT-2** One registration holds for one intent, not for each command that belongs to it. What is done through foreman itself is kept by
that, with who and when, and nobody has to register it besides. If the capability has the mark *only when registered*, what it is for has to
be said with the same call, and without that it is refused (CAP-11). What foreman can see by itself, and where nobody needs the reason, is
in no kind.
*Why:* whoever has to say everything three times stops saying it.

**INT-3** To register something is no permission. What a role may not do stays refused (CAP), and what is the person's needs their yes
(ARC-12): a registration of *join* or *delete* that needs one is refused without it, and says what was missing.
*Why:* otherwise whoever announces something could do anything.

**INT-4** Each one is told which kinds it has to register, by its role and project: the names, a few words on each, and the line to type. An
agent and a worker are told at the beginning of their work, a chat as it clocks in or begins its first piece, and again after a compaction.
They are told nothing of the others.
*Why:* a long text at the beginning costs something for each agent, and nobody keeps it in mind.

**INT-5** If the registration is refused, or foreman cannot be asked, the agent is told what it can do: wait, use a copy, or hand up. What
foreman would have done meanwhile does not happen then, and nothing is shown as registered.
*Why:* a registration that did not arrive is worse than none, if somebody relies on it.

### Until it is over

**INT-6** It is over when foreman sees what the last column of the table says, whoever did it. Whoever registered it, whoever coordinates
the piece and the person can also say that it is over, or that it was not done after all. foreman then looks at what it can see of it, and
if that says otherwise, it names what it sees and the registration stays open; but for a program that runs on or a folder that somebody else
uses, it is enough that they say so. What foreman cannot see is shown as *said*, and not as *seen*. For a fault CNT-15 holds.
*Why:* "done" is easily said. But something that was broken off must not hold up everybody else, since what was announced never came.

**INT-7** *Runs on*, *outside* and a project's own kinds are meant to outlast the one who registered them, and nothing follows from that. If
whoever registered one of the others is over and the thing itself is not, it stays open. It goes to whoever coordinates the piece, as an
event about its running. If there is nobody, it is a warning. What foreman holds back for it is held back no longer than for the time that
was given with it, or, where none was given, until somebody has decided.
*Why:* an agent that broke off in the middle of it is the very case in which somebody has to know.

**INT-8** What was kept before *history* and *delete* is kept until the person cleans it up; foreman lets none of it go by itself, and shows
what of it is older than 30 days and how large it is. It says how it can be had back, and has nobody bring it back by itself. If something
could not be kept, it says so before the action, and the action is then one of the person's (ARC-12).
*Why:* most mistakes with git are noticed on the next day, and some after a month. And what goes by itself after a time was deleted without
anybody having said so.

### What nobody registered

**INT-9** foreman looks for what can be found of each kind, on the pieces and lines that it knows, and shows it as a warning until the lead
or the person has said what it was; where the lead did it, the person:

| Found | By this |
| --- | --- |
| **history** | the commit at which a branch was is no longer part of it |
| **delete** | a folder or a branch of an open piece is gone |
| **runs on** | a program was left running (END-15) |
| **other folder** | somebody changed a file in the folder of a piece that they are not on (FLD-4) |
| **join** | the line of finished work or the main branch has commits of a piece that nobody joined through foreman or registered; or something was published by a push from this computer, as the folder itself keeps a list of, without that. What others publish is not meant |
| **outside** | the piece changed a file that is not among those named for it |
| **fault**, **end**, **quiet** | nothing: these cannot be found, and the READMEs say so |

It names nobody as the doer, unless the record shows who it was. Whoever did it can still say so and what for. That is kept as said
afterwards and stands beside the warning, but does not end it.
*Why:* a name that was only guessed starts a wrong search. And if it were enough to say so afterwards, that would be easier than to ask
before.

### What a project sets

**INT-10** A project can add kinds of its own, with a name, a line on what it is for, and what has to be said with it, as "a new dependency:
which, and why no other will do", or "a test that is switched off". foreman keeps them and shows them with the piece. A reviewer gets them
only after its first conclusion (REV-2), as what was said, and not as what is true. It does nothing else with them, and they are over when
somebody says so, or when the piece has landed.
*Why:* what matters to a project only the project knows. But foreman cannot pretend that it can look after something it does not understand.

**INT-11** A project can switch off kinds that come along, except *fault*, except *join* and *delete* where they need the person's yes, and
except those that the person's own file demands. What is switched off need not be registered. What foreman finds of it is then shown with
the piece, and is no warning. That a role may do an action of the three programs only with a reason is a mark on the capability (CAP-11),
and firm; of all else the agent is told.
*Why:* without the fault, each result would be in doubt, for nobody knows whether the code that was checked was the real one.

**INT-12** What is open is shown with its piece and in one list for the project: what, by whom, what for, since when. What is over stays
with the piece, for as long as that is kept.
*Why:* somebody who wonders about a branch looks there first.

## How each rule is held

| **Refused** | an action of the three programs that has the mark (CAP-11); a registration without the yes that it needs |
| --- | --- |
| **Seen** | that it is over, for all kinds but a project's own; and what the table of INT-9 can find |
| **Told** | that an agent registers what it does in the shell |

## Three cases

- **An agent rewrites three commits to leave a line out of their messages.** It registers *history* for the branch. foreman keeps the old
  commit. On the next day it turns out that the signatures were lost too. The old commits are there, and it is known why they were changed.
- **A worker starts a server for a trial and ends.** It did not register it. The server is *left running*. foreman ends it once it is idle
  (END-17), and the next step begins. Had an agent of a chat started it, foreman would leave it alone, and name it to whoever coordinates.
- **A session measures how fast the view draws.** It registers *quiet* for ten minutes, and waits until the jobs that run are over. Then the
  line begins nothing else. It forgets to say that it is done; after ten minutes the line goes on by itself.

## Not proven yet

- Whether foreman can keep what was not committed (**history**) without changing anything in the folder, also for large files.
- How often *outside* is found falsely where the files named for a piece were named too narrowly.
- Whether agents register at all what they do in the shell. Before this is built further than the fault, it is counted in the fault's own
  record how often one was put in without it.
