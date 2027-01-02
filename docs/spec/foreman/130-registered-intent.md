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
| **runs on**: a program that is to go on after its agent | the command, and until when at most | does not take it for left running, and does not end it (END-17) | its process is gone. Once the time has passed it is *left running*, like any other |
| **other folder**: work in the folder of another piece | which one, and whether files are changed | counts both as holding it (FLD-4), and begins no step there | whoever registered it is over, or says so |
| **history**: to change commits that are there already, or to lay changes aside | the branch | keeps the commit at which the branch was, and what was not committed | the branch is at another commit, and whoever registered it says that it is done |
| **delete**: to delete a folder or a branch | which one | says what in it is not kept anywhere else; keeps the last commit | it is gone |
| **end**: to end a program that one did not start | which process | names whose it is, if it knows | its process is gone |
| **join**: to merge into the line of finished work, or to publish | what, and into what; to publish, by which yes of the person's | begins no step on that piece and no other joining into that line | the commits are there |
| **quiet**: a measurement that the work of others would falsify | for how long at most | begins no other job on that computer (LIN) | its job is over, or the time has passed |
| **outside**: a change to files that do not belong to the piece | which ones | puts the reason beside question 6 of [the coordinator](040-the-coordinator.md) | the piece has landed or was dropped, or the files are as before |

## Rules

### To register

**INT-1** A registration has the kind, what it is for, where it holds, and what the table asks for besides. Who and when is filled in by the
program. It goes by a tool and by a command in the shell alike, in one line.
*Why:* afterwards somebody asks who did it and why. And what takes more than a line is put off and then forgotten.

**INT-2** One registration holds for one intent, not for each command that belongs to it. What is done through foreman itself, as to join a
piece by its tool, is registered by that, and nobody has to do it again. What foreman can see by itself, and where nobody needs the reason,
is in no kind.
*Why:* whoever has to say everything three times stops saying it.

**INT-3** To register something is no permission. What a role may not do stays refused (CAP), and what is the person's needs their yes
(ARC-12): a registration of *join* or *delete* that needs one is refused without it, and says what was missing.
*Why:* otherwise whoever announces something could do anything.

**INT-4** At the beginning of its work, an agent or a worker is told which kinds it has to register, by its role and project: the names, a
few words on each, and the line to type. It is told nothing of the others.
*Why:* a long text at the beginning costs something for each agent, and nobody keeps it in mind.

**INT-5** If the registration is refused, or foreman cannot be asked, the agent is told what it can do: wait, use a copy, or hand up. What
foreman would have done meanwhile does not happen then, and nothing is shown as registered.
*Why:* a registration that did not arrive is worse than none, if somebody relies on it.

### Until it is over

**INT-6** It is over when foreman sees what the last column of the table says, whoever did it. Where foreman cannot see it, it is over when
whoever registered it, the lead, the coordinator or the person says so; it is then shown as *said*, and not as *seen*.
*Why:* "done" is easily said. What was seen is worth more, and whoever reads it should know which of the two it is.

**INT-7** If whoever registered it is over and the thing itself is not, it stays open. It goes to whoever coordinates the piece, as a fact
that wakes where it holds something up (TLD-10). If there is nobody, it is a warning. What foreman holds back for it is held back no longer
than for the time that was given with it, or, where none was given, until somebody has decided.
*Why:* an agent that broke off in the middle of it is the very case in which somebody has to know.

**INT-8** What was kept before *history* and *delete* is kept for 30 days after it is over, and for as long as something rests on it.
foreman says how it can be had back, and has nobody bring it back by itself. If something could not be kept, it says so before the action,
and the action is then one of the person's (ARC-12).
*Why:* most mistakes with git are noticed on the next day. Then the commit should still be there.

### What nobody registered

**INT-9** foreman looks for what can be found of each kind, on the pieces and lines that it knows, and shows it as a warning until somebody
says what it was:

| Found | By this |
| --- | --- |
| **history** | the commit at which a branch was is no longer part of it |
| **delete** | a folder or a branch of an open piece is gone |
| **runs on** | a program was left running (END-15) |
| **other folder** | somebody changed a file in the folder of a piece that they are not on (FLD-4) |
| **join** | the line of finished work, or the main branch, has commits of a piece that was not ready |
| **outside** | the piece changed a file that is not among those named for it |
| **fault**, **end**, **quiet** | nothing: these cannot be found, and the READMEs say so |

It names nobody as the doer, unless the record shows who it was. Whoever did it can still say so; that is then kept as said afterwards.
*Why:* a name that was only guessed starts a wrong search. And it must be possible to make up for something that was forgotten.

### What a project sets

**INT-10** A project can add kinds of its own, with a name, a line on what it is for, and what has to be said with it, as "a new dependency:
which, and why no other will do", or "a test that is switched off". foreman keeps them, shows them with the piece, and gives them to the
reviewer as what was said, not as what is true. It does nothing else with them, and they are over when somebody says so, or when the piece
has landed.
*Why:* what matters to a project only the project knows. But foreman cannot pretend that it can look after something it does not understand.

**INT-11** A project can switch off kinds that come along, except *fault*, and except *join* and *delete* where they need the person's yes.
That a role may do an action only once it is registered is a mark on the capability (CAP-10). For what the three programs do themselves that
mark is firm; for all else the agent is told of it.
*Why:* without the fault, each result would be in doubt, for nobody knows whether the code that was checked was the real one.

**INT-12** What is open is shown with its piece and in one list for the project: what, by whom, what for, since when. What is over stays
with the piece, for as long as that is kept.
*Why:* somebody who wonders about a branch looks there first.

## How each rule is held

| **Refused** | an action of the three programs that has the mark (CAP-10); a registration without the yes that it needs |
| --- | --- |
| **Seen** | that it is over, for all kinds but a project's own; and what the table of INT-9 can find |
| **Told** | that an agent registers what it does in the shell |

## Three cases

- **An agent rewrites three commits to leave a line out of their messages.** It registers *history* for the branch. foreman keeps the old
  commit. On the next day it turns out that the signatures were lost too. The old commits are there, and it is known why they were changed.
- **An agent starts a server for a trial and ends.** It did not register it. The server is *left running*. foreman ends it once it is idle,
  and the next step begins.
- **A session measures how fast the view draws.** It registers *quiet* for ten minutes. The line begins nothing else for that time. It
  forgets to say that it is done; after ten minutes the line goes on by itself.

## Not proven yet

- Whether foreman can keep what was not committed (**history**) without changing anything in the folder, also for large files.
- How often *outside* is found falsely where the files named for a piece were named too narrowly.
- Whether agents register at all what they do in the shell. Before this is built further than the fault, it is counted in the fault's own
  record how often one was put in without it.
