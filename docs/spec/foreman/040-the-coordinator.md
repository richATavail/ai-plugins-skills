# The coordinator, and when it hands something up

Draft. This is a part of [foreman's specification](README.md). It says what must hold, not how the program does it.

It covers what the coordinator decides, how it begins and ends, and the seven questions by which something goes to the lead or to the
person. What the two roles are is in [Roles, places and shifts](020-roles-and-places.md), and what they may do in
[Capabilities](030-capabilities.md).

## The idea

Most of what happens to a piece of work needs no judgment: foreman does it by its rules. Of the rest, most is decided in the same way each
time. For that a small, cheap agent is enough, if it has the rule in front of it and knows when to stop.

1. **foreman does what is certain.** A step passed, so the next one begins. Nobody is asked.
2. **The coordinator does what a written rule says.** It is a fresh agent for each decision. It reads one page, decides, writes down by
   which rule, acts, and is gone.
3. **The lead does what no rule says**, and where it will come up again, writes one.
4. **The person does what is theirs alone.**

What goes up is not for the coordinator to feel. Seven questions say it, and foreman answers six of them from the record.

This is the coordinator that comes along. A project can have another one, by ESC-4.

## Words

| Word | Meaning |
| --- | --- |
| **Event** | A fact after which somebody has to decide how a piece goes on. It is **about the work**, as that a piece is ready or a review found something, or **about its running**, as that a worker is silent or a job waits. |
| **Written rule** | A rule with a name that says what is done after which event. |
| **Handed up** | Given to the lead or to the person, with the question that said yes. |
| **The lead's list** | The files and folders whose change the lead wants to see: the specification, the architecture, stored data, settings, public interfaces. The project names them. Always on it are the files in which the project's settings for foreman, its written rules and this list itself stand. |
| **Bounds** of a piece | The files it may change, and what it may cost. |
| **The line of finished work** | The branch into which finished pieces are joined, before the person publishes anything. |

## The seven questions

They are asked in this order, and the first yes decides. For an event that is about the work all seven are asked; for one that is about its
running only 1, 4 and 7, since nothing of the work is decided by it.

```mermaid
flowchart TD
  E([something has to be decided]) --> Q1{1 Is it the person's alone?}
  Q1 -- yes --> P[the person]
  Q1 -- no --> Q2{2 Does it touch the lead's list?}
  Q2 -- yes --> L[the lead]
  Q2 -- no --> Q3{3 Is a finding high, or reserved?}
  Q3 -- yes --> L
  Q3 -- no --> Q4{4 Did it fail a second time?}
  Q4 -- yes --> L
  Q4 -- no --> Q5{5 Do two disagree?}
  Q5 -- yes --> L
  Q5 -- no --> Q6{6 Is it beyond the piece's bounds?}
  Q6 -- yes --> L
  Q6 -- no --> C[a fresh coordinator]
  C --> Q7{7 No written rule, or something unclear?}
  Q7 -- yes --> L
  Q7 -- no --> D([it decides, and writes down the rule])
```

| | Yes, when the record shows that |
| --- | --- |
| **1** | what comes next is the person's alone (ARC-12, CAP), such as to publish, or a step at which the project wants them asked |
| **2** | the piece's own change touches something on the lead's list |
| **3** | a finding of its review is open that is high, or that the reviewer reserved (REV-17) |
| **4** | a step of the piece failed for the second time, as STP-2 counts it: since it last passed, or since the lead last decided on it |
| **5** | whoever built or mended has recorded that they hold a finding or the brief to be wrong (`says`, REV-8); or two reviews of the same state came to different conclusions; or one says of a finding that it is gone, and another that it is still there |
| **6** | the piece changed a file that is not among those named for it, or has cost more than was set for it |
| **7** | – the coordinator says so: it can name no written rule that fits, two of them say different things, or it does not understand what it reads |

## What a coordinator is started for

| Event | The rule that comes along | What it does |
| --- | --- | --- |
| **About the work** | | |
| a piece is ready, or a wave is | `join` | joins it (ESC-10) |
| a review left findings in what the piece itself changed | `mend` | has all of these mended together, by the step that mends |
| a review left a low finding that is no condition and lies outside what the piece changed | `later` | puts it off into a ticket |
| jobs are over that were handed over for a piece with no workflow | – | hands up, unless the project has a rule |
| **About its running** | | |
| a step ended by something outside the code: a lost connection, a restart, a program that broke | `again` | has the step done again |
| an agent or worker on the piece is silent | `look` | reads the end of its log. If it waits for something that is at work, leaves it; else hands up. It ends nobody (END-9) |
| a job runs three times as long as usual | `let-run` | leaves it to its own limit, and notes it |
| a job waits for memory, and the last run of the same command that passed took less than it asks for | `ask-less` | has it ask for what that took, and a quarter more |
| something was left running, is idle, and holds up a step | `end-left` | ends it, if this piece's agent or worker started it |

Several rules can apply to one event, as where a review left findings of both kinds; each then does its part.

What is about a session itself, as its context, its limits or its reminders, goes to that session and never to the coordinator. To begin a
new piece of the plan is the lead's, unless an instruction or a rule of the project names which, and its brief is there.

## Rules

### Who decides

**ESC-1** foreman answers questions 1 to 6 before it starts anybody. If one says yes, what happened goes straight to the lead or to the
person, with the number of the question and the entries of the record that say so. No coordinator is started for it, and nothing that the
event is about is begun before somebody has decided.
*Why:* what is certain needs no model, and a model that is not asked cannot answer wrongly.

**ESC-2** What was set and cannot be read or worked out is a yes: a cost that is not known, an own change that cannot be compared. What was
never set is not asked, and the page of the piece says so: no files named, no cost set. Only the lead's list is different. As long as a
project has none, question 2 is a yes for everything that is about the work, and the lead is told once that the list is missing.
*Why:* to ask the lead once too often costs some of the lead's context. To ask once too little may cost the project.

**ESC-3** A yes that the lead has decided on is not asked again for the same reason: the same file as the lead saw it, the same finding, the
same disagreement, the cost up to the bound that the lead set anew. Something new of the kind is asked again. What the lead decided stands
with the piece, and the next coordinator is given it.
*Why:* a piece that once touched the lead's list would else wake the lead for every small thing until it lands.

**ESC-4** What the coordinator of a project is, is for the project to set, within what the person allows (CAP-9):

| A project can set | What comes along |
| --- | --- |
| what the coordinator may do | the list in [Capabilities](030-capabilities.md) |
| which events it gets; or that several roles share them, each with its own | all that this part names, for one role |
| which of the questions are asked, to whom each yes goes, and further ones of its own | all seven, in this order, to the person and the lead |
| the lead's list, and the bounds of a piece for which none were named | none (ESC-2) |
| the written rules; or that it may also decide without one, by what it is told to go by | the rules above, and never without one |
| a fresh one for each decision, or one that stays | a fresh one |
| its model, its effort, the time *deciding*, how many at once, and the sample | as said in this part |

Fixed for every project are three of the questions: that the person's alone goes to the person (1), that a reserved finding goes where
REV-17 says (out of 3), and that what is unclear is asked (7). Fixed too is that each decision is kept with its reason (ESC-8). Where a
project asks less than what comes along, or lets it decide without a rule, this is shown with the role and on the state page. All of it is
read as it stands in the line of finished work, and never from the folder of a piece.
*Why:* a project with one person and one with six leads need another coordinator. But whoever reads "decided by the coordinator" must be
able to see what that means here. And a piece that changes a rule must not be judged by its own change.

**ESC-5** The coordinator decides only by an instruction in force or by a written rule, and names it. An instruction goes before a rule. If
it can name neither, if two instructions or two rules want different things of the same, or if something is unclear to it, it hands up. That
is never a failure of its own.
*Why:* a small model that believes it has to find an answer finds one.

### A fresh one for each decision

**ESC-6** For each event one coordinator is started, and it ends with its decision. It is given the page of the piece, the event, the
written rules, the instructions in force for that piece, its area and the project, and the last decisions on the piece with their rules. It
is given nothing of other pieces; what concerns several goes to the lead. Several events of the same piece that are due at the same time are
given to one. It works for the piece and not in its folder: it holds none (FLD-1 does not keep it out), but for the folder of the line while
it joins.
*Why:* it has nothing to forget, and can be replaced at any time. Its context stays small, and so does its cost. And it is needed just when
somebody else holds the folder.

**ESC-7** There is one at a time in a project, unless the person sets more places. Events wait in the order that [Messages](340-messages.md)
gives them (MSG-10). Before it acts, foreman looks whether what the decision rests on is still as it was when it was given the page; if not,
nothing is done, and the event is worked out anew.
*Why:* two that join pieces at the same moment, or one that acts on what was true five minutes ago, do damage that nobody notices.

**ESC-8** What it decides, by which rule, and why that one fits, is written down with the piece before it is done, and that it was done,
after. It has the time *deciding* for it, 10 minutes unless the person sets another; then foreman ends it. Is it over, in whatever way, and
the decision is missing or not carried out, another one is started, once, and is given what the first had written. After that it goes to the
lead. That a coordinator is silent, or waits for a permission, is told to nobody: the time sees to it.
*Why:* if it breaks in the middle, the next one sees what had been decided. And one that hangs must not hold up all pieces of the project.

### Handing up

**ESC-9** What is handed up is a request to the lead (MSG-13), or a decision for the person, which is then with the place of the lead
(LED-4). It says which of the seven said yes, what is known, which instructions are in force for it, and what waits for it. The coordinator
can add what it would do, marked as its own view. Only what rests on the answer waits. The other steps and the other pieces go on.
*Why:* whoever gets it should be able to decide without looking everything up. And one open question must not stop a project.

**ESC-10** A piece is joined into what it is built on: a piece of a wave into its wave, a piece of its own and a finished wave into the line
of finished work. For a wave the seven questions are asked of all its pieces together, and of what changed in it since. The coordinator
joins if all of this is so: none of the seven says yes; it is ready (STP-8); git can join it without a conflict; the folder of the line is
free (FLD-1) and holds nothing that is not committed; and both are still as they were when this was looked at. Otherwise the lead does it.
foreman says whether all of it is so, and the agent does it. Each commit stays as it was written, with its author, its words and its
signature. Nothing is pushed.
*Why:* a conflict is settled by somebody, and no reviewer has seen what came of it. That wants someone who knows the design.

**ESC-11** Which branch is the line of finished work is for the project to set. If that is one that others fetch from without any further
step of the person's, it holds only where the person's own file names it. What is wanted of the joined code is said in CNT-20.
*Why:* to publish is the person's. A project in which joining is publishing must not get around that.

**ESC-12** The lead answers with a decision for this case, and can write a rule for all later ones. Rules have a name, an event, a condition
that can be seen from the page, and what is done. They stand in a file of the project, and say who wrote each and after which case. Only the
lead and the person write them. No rule takes effect against a question that is asked in this project.
*Why:* what was asked once should not have to be asked again. But a rule that the coordinator wrote for itself would be its own permission.

### Keeping it honest

**ESC-13** The lead is shown a sample of what the coordinator decided, one in ten unless set otherwise, and can open all. The lead and the
person can mark a decision as wrong, with a reason. A mark opens a request to the lead: which rule has to change. What was decided wrongly
is put right like any other fault; the mark alone undoes nothing.
*Why:* what nobody looks at gets worse without being noticed. And each wrong one should be the last of its kind.

**ESC-14** The lead can take a piece into its own hands. The coordinator then does nothing with it until the lead gives it back. All that it
would have been started for goes to the lead, with the instructions that are in force for it, also those that were written to the
coordinator.
*Why:* two who decide on one piece undo each other's work, also when both are right.

**ESC-15** No coordinator is started until the person has switched it on in their own settings, since it costs usage. While it is off, or
cannot be started, as at a usage limit, all goes as in ESC-14 for every piece, with the answers to questions 1 to 6. That it is so is shown,
and the reason. Which models have been tried as coordinators, on which cases, and how often each was wrong, stands in the README.
*Why:* nothing that costs money begins because of an update. And the person has to know what they entrust a cheap model with.

## How each rule is held

| **Refused** | ESC-1 to 4, 6, 7, 9 to 12, 14 and 15: foreman starts the coordinator, and refuses what it may not do |
| --- | --- |
| **Seen** | ESC-8 and 13: what was decided, whether it was done, and whether the rule was the right one |
| **Told** | ESC-5: whether it really understood the rule. That is what the trial, the sample and the marks are for |

## Four cases

- **A review found two small things.** None of the questions says yes. The coordinator finds `mend`, has both mended, and ends. The mend is
  checked and reviewed. That review is *ready*, with one low finding in a file that the piece did not change. That is no condition, so the
  step did not fail a second time: `later`. The piece is ready: `join`.
- **A mend failed the second review as well.** Question 4 says yes before anybody is started. The lead gets both reviews and decides that
  the brief was wrong.
- **A piece changed how data is stored.** All passed. Question 2 says yes, since the file is on the lead's list, and the lead joins it.
- **The reviewer writes that it is unsure what the code is for.** Nothing is high, nothing failed twice. The coordinator finds no rule that
  fits: question 7.

## Not proven yet

- Whether a small model hands up by question 7 when it should. This is tried on past cases, with a bar that is agreed with the person,
  before any of it decides something real.
- What one decision costs. Short workers of a small model cost 20 to 29 cents on January 1, 2027; that was for another task.
- Whether one in ten is the right sample.
- Whether whoever mends records it when they hold a finding to be wrong (question 5), or only writes it in the report.
