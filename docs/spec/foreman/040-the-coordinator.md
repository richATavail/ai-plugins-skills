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

## Words

| Word | Meaning |
| --- | --- |
| **Event** | A fact after which somebody has to decide how a piece goes on. |
| **Written rule** | A rule with a name that says what is done after which event. |
| **Handed up** | Given to the lead or to the person, with the question that said yes. |
| **The lead's list** | The files and folders whose change the lead wants to see: the specification, stored data, settings, public interfaces. |
| **Bounds** of a piece | The files it may change, and what it may cost. |
| **The line of finished work** | The branch into which finished pieces are joined, before the person publishes anything. |

## The seven questions

They are asked in this order, and the first yes decides.

```mermaid flowchart TD E([something has to be decided]) --> Q1{1 Is it the person's alone?} Q1 -- yes --> P[the person] Q1 -- no --> Q2{2
Does it touch the lead's list?} Q2 -- yes --> L[the lead] Q2 -- no --> Q3{3 Is a finding high, or reserved?} Q3 -- yes --> L Q3 -- no -->
Q4{4 Did it fail a second time?} Q4 -- yes --> L Q4 -- no --> Q5{5 Do two disagree?} Q5 -- yes --> L Q5 -- no --> Q6{6 Is it beyond the
piece's bounds?} Q6 -- yes --> L Q6 -- no --> C[a fresh coordinator] C --> Q7{7 Is there no written rule, or is something unclear?} Q7 --
yes --> L Q7 -- no --> D([it decides, and writes down the rule]) ```

| | Yes, when the record shows that |
| --- | --- |
| **1** | what comes next is the person's alone (ARC-12, CAP), such as to publish, or a step at which the project wants them asked |
| **2** | the piece's own change touches something on the lead's list |
| **3** | a finding of its review is open that is high, or that the reviewer reserved (REV-17) |
| **4** | the same step of the piece has failed twice since the lead last decided on the piece. A review has failed if its conclusion is not *ready*, and a step also if it ended as *not known* |
| **5** | whoever built or mended says that a finding is not right, or that the brief is wrong; or two reviews of the same state came to different conclusions; or one says of a finding that it is gone, and another that it is still there |
| **6** | the piece changed a file that is not among those named for it, or has cost more than was set for it |
| **7** | – the coordinator says so: it can name no written rule that fits, two of them say different things, or it does not understand what it reads |

## What a coordinator is started for

| Event | The rule that comes along | What it does |
| --- | --- | --- |
| a piece is ready | `join` | puts it into the line of finished work (ESC-10) |
| a review left findings that none of 1 to 6 catches | `mend` | has all of them mended together, by the step that mends |
| a finding is low, no condition, and outside the piece's own change | `later` | puts it off into a ticket |
| a step ended by something outside the code: a usage limit, a lost connection, a restart | `again` | has the step done again |
| an agent or worker on the piece is silent | `look` | reads the end of its log; if its process is gone or has done nothing since, ends it and has the step done again; else leaves it |
| a job runs three times as long as usual | `let-run` | leaves it to its own limit, and notes it |
| a job waits for memory that it was said to need, and the last run took less | `ask-less` | has it ask for what the last run took, and a quarter more |
| something was left running and holds up a step | `end-left` | ends it if this piece started it |
| jobs are over that were handed over for a piece with no workflow | – | hands up, unless the project has a rule |
| an instruction came (MSG) | the instruction | does it, or keeps it for as long as it is in force |

What is about a session itself, as its context, its limits or its reminders, goes to that session and never to the coordinator. To begin a
new piece of the plan is the lead's, unless an instruction or a rule of the project names which, and its brief is there.

## Rules

### Who decides

**ESC-1** foreman answers questions 1 to 6 before it starts anybody. If one says yes, what happened goes straight to the lead or to the
person, with the number of the question and the entries of the record that say so. No coordinator is started for it.
*Why:* what is certain needs no model, and a model that is not asked cannot answer wrongly.

**ESC-2** If the record does not know the answer to one of 1 to 6, that is a yes. So it is where the project has not set the lead's list:
every piece then goes to the lead, who is told once that the list is missing. Where no files were named for a piece, question 6 looks at the
cost alone, and that no files were named is said on its page.
*Why:* to ask the lead once too often costs some of the lead's context. To ask once too little may cost the project.

**ESC-3** The seven questions, and their order, are the same for every project. What a project sets is the lead's list, the bounds that a
piece has if none were named for it, the written rules, and further questions of its own, which come after the sixth.
*Why:* whoever reads "decided by the coordinator" must know what that means without reading the settings first.

**ESC-4** The coordinator decides only by a written rule or by an instruction in force, and names it. If it can name none, if two do not
agree, or if something is unclear to it, it hands up. That is never a failure of its own.
*Why:* a small model that believes it has to find an answer finds one.

### A fresh one for each decision

**ESC-5** For each event one coordinator is started, and it ends with its decision. It is given the page of the piece, the event, the
written rules, the instructions in force for that piece, its area and the project, and the last decisions on the piece with their rules. It
is given nothing of other pieces. What concerns several goes to the lead. Several events of the same piece that are due at the same time are
given to one.
*Why:* it has nothing to forget, and can be replaced at any time. Its context stays small, and so does its cost.

**ESC-6** There is one at a time in a project, unless the person sets more places. Events wait in the order that [Messages](340-messages.md)
gives them (MSG-10). Before it acts, foreman looks whether the piece is still as it was when it was given the page; if not, nothing is done,
and the event is worked out anew.
*Why:* two that join pieces at the same moment, or one that acts on what was true five minutes ago, do damage that nobody notices.

**ESC-7** What it decided, by which rule, from what it concluded that the rule fits, and what it then did, is kept with the piece, in this
order: first written, then done. If it ends without a decision, another one is started, once. After that it goes up by question 4.
*Why:* if it breaks in the middle, the next one sees what had been decided. And a rule that is named can be checked.

### Handing up

**ESC-8** What is handed up is a question to the lead, or a decision for the person, by the rules for these ([340](340-messages.md),
[310](310-whose-words.md)). It says which of the seven said yes, what is known, and what waits for it. The coordinator can add what it would
do, marked as its own view. Only what rests on the answer waits. The other steps and the other pieces go on.
*Why:* whoever gets it should be able to decide without looking everything up. And one open question must not stop a project.

**ESC-9** The lead answers with a decision for this case, and can write a rule for all later ones. Rules have a name, an event, a condition
that can be seen from the page, and what is done. They stand in a file of the project, and say who wrote each and after which case. Only the
lead and the person write them. No rule takes effect against one of the questions 1 to 6.
*Why:* what was asked once should not have to be asked again. But a rule that the coordinator wrote for itself would be its own permission.

### Joining a finished piece

**ESC-10** The coordinator puts a piece into the line of finished work if all of this is so: none of the seven says yes; the piece is ready
(STP-8); git can join it without a conflict; the folder of that line is free (FLD-1) and holds nothing that is not committed; and the piece
and the line are still as they were when this was looked at. Otherwise the lead does it. foreman says whether all of it is so, and the agent
does it. Each commit stays as it was written, with its author, its words and its signature. Nothing is pushed.
*Why:* a conflict is settled by somebody, and no reviewer has seen what came of it. That wants someone who knows the design.

**ESC-11** Into which branch pieces are joined is for the project to set. If that is one that others fetch from without any further step of
the person's, it holds only where the person's own file names it. What counts for the joined code is said in [When a result
counts](210-what-counts.md).
*Why:* to publish is the person's. A project in which joining is publishing must not get around that.

### Keeping it honest

**ESC-12** The lead is shown a sample of what the coordinator decided, one in ten unless set otherwise, and can open all. The lead and the
person can mark a decision as wrong, with a reason. A mark opens a question to the lead: which rule has to change. What was decided wrongly
is put right like any other fault; the mark alone undoes nothing.
*Why:* what nobody looks at gets worse without being noticed. And each wrong one should be the last of its kind.

**ESC-13** The lead can take a piece into its own hands. The coordinator then does nothing with it until the lead gives it back. All that it
would have been started for goes to the lead.
*Why:* two who decide on one piece undo each other's work, also when both are right.

**ESC-14** No coordinator is started until the person has switched it on in their own settings, since it costs usage. While it is off, or
cannot be started, as at a usage limit, its events go to the lead, with the answers to questions 1 to 6. That it is so is shown, and the
reason. Which models have been tried as coordinators, on which cases, and how often each was wrong, stands in the README.
*Why:* nothing that costs money begins because of an update. And the person has to know what they entrust a cheap model with.

## How each rule is held

| **Refused** | ESC-1 to 3, 5, 6, 9 to 11 and 14: foreman starts the coordinator, and refuses what it may not do |
| --- | --- |
| **Seen** | ESC-7 and 12: what was decided, and whether the rule was the right one |
| **Told** | ESC-4: whether it really understood the rule. That is what the trial, the sample and the marks are for |

## Four cases

- **A review found two small things.** None of the questions says yes. The coordinator finds `mend`, has both mended, and ends. The mend is
  checked and reviewed. That review is *ready* with one small thing left that lies outside the change: `later`. The piece is ready: `join`.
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
- Whether whoever mends says it plainly when they hold a finding to be wrong (question 5).
