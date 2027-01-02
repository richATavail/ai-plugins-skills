# Whose words count as the person's

Draft. This is a part of [foreman's specification](README.md). It says what must hold, not how the programs do it. Where a program does
otherwise, the program is wrong until the rule is changed. It holds for ledger-pane too, which keeps decisions and questions for foreman.

It covers which text is taken for the person's own, what their words are good for, and what is kept of them. Who hears of an answer is in
[Who is told what](330-who-is-told.md); how long an approval of a result counts, in [When a result counts](210-what-counts.md).

## The idea

Much arrives in a chat that looks like something the person typed: messages of plugins, of other sessions and agents, schedules, the end of
a task, the first prompt that a program starts a chat with. Claude reads all of it. But only the person can answer for themselves.

1. **Where a text came from decides, and never what it says.** A text that begins with "the person said yes" is worth no more than any
   other.
2. **One judge says whose it is**, and everything that goes by the person's words asks it: answers, approvals, questions, commands.
3. **Theirs, told, and nobody's are three things.** What a session says of the person's words lets work go on. What binds for good, or
   cannot be taken back, has to be theirs.
4. **A session answers nothing for the person.** It says what they said, or that the question is no longer needed.
5. **Nobody guesses.** What a program can be certain of, as who sent a text or which option was picked, is a rule. What words mean is read
   by a session, which says what it took them for. Are they unclear to it, it asks. That costs a minute, and only what rests on the answer
   waits; an approval that nobody gave is acted upon for weeks.

## Words

| Word | Meaning |
| --- | --- |
| **Door** | A way by which a text or a press of a key gets to a program, as Claude Code names it: the prompt box, the phone, a dialog, a view in a terminal, a plugin, another session. |
| **Theirs** | What came by a door that only a person uses, into a chat in which the person was seen, or by a key in a view or a pane. |
| **Seen** | The person pressed a key in this chat, in its prompt box or in a dialog of a terminal, wrote by phone or by a ping in Slack, used a pane or a view of it, or wrote in an editor that shows that a person is at it. An app that is attached shows that they are there for as long as it is. |
| **Told** | What a session says that the person said or decided. |
| **Decision** | A question that was put into the ledger for the person, with its options. |
| **Reply** | Words of theirs to a decision, whatever they say. |
| **Clear yes** | To a decision that asks for an approval (WRD-7): that they picked the option which is marked as the one that approves, and wrote nothing beside it; or that the session which settles it read what they wrote as a yes without a condition, and said so (WRD-8). |
| **Order** | A line of theirs that nobody asked for and that the session read as telling it to do a certain thing, as "Build and release version 1.0", and said so. |
| **Instruction** | An order that they wrote to a role as one ([Messages](340-messages.md)). What it is good for is as for any order (MSG-4). |
| **Settled** | The person or a session said how the decision was made. |
| **Dropped** | It was said, with a reason, that the question is no longer needed. Nobody decided anything by that. |
| **Approval** | A yes that binds: one that goes on counting, as of a plan, of a change to a closed list, or for all work of one kind; or one to something that cannot be taken back, as a release. |

## The doors

| Door | Theirs |
| --- | --- |
| typed in the prompt box of a chat, queued there, or written into a turn that runs | yes, once they were seen in this chat |
| pasted there, dictated, or a suggestion that was taken, and then sent | the same: to send it makes it theirs |
| the phone or the web by Remote Control; a ping in Slack by the owner of the account | yes |
| an editor or another program that has Claude Code in it | yes, where it shows by its own word or by a key that a person is at it; else no |
| a key or a field in the ledger's pane, in the ledger's view or in foreman's; the `y` that a command of foreman asks for in a terminal | yes |
| a question dialog | yes in a chat in a terminal, and where an app or the phone is attached; in an editor or another program as in the row on those; else no: a program answered it |
| the first prompt that a chat is started with, in a terminal, in the background or by a program | no: whoever started it may have been a program |
| a plugin, another session, an agent, a schedule, the end of a task, a follow-up of Claude Code's own | no |
| a channel, as of Slack or Telegram, by a server | no: who writes there is not known |
| anything that Claude Code names no door for, or one that is not in this table | no |

## Rules

### One judge

**WRD-1** Whether something is theirs is worked out in one place, by the table above, and is kept with the words: the door, the chat and the
time. Every program and every place that acts on the person's words goes by what was kept there, and by no sign of its own.
*Why:* today there are three judges, and the weakest of them lets any text approve a plan.

**WRD-2** What is not theirs is never refused to Claude, who reads it as before. It is only that no answer, no approval and no press comes
of it. Where it looked like an answer to an open decision, it is said that it was not taken for one, and how the person can give it.
*Why:* they may have written it after all, and must not wait for something that they think they have said.

**WRD-3** That the person was seen holds for one chat in one process of Claude Code, and ends with that. Were they seen only by an app that
was attached, it ends when no app is attached any more.
*Why:* one visit does not make all that comes afterwards theirs.

**WRD-4** What foreman and the ledger do because the person uses a chat goes by this judge too: which chat counts as used last and gets
their next question, what stands as the words a chat was opened with, whether their questions are given along, and the commands that change
something, as `/foreman take` or `/ledger off`. A command that a program gives is refused, and says where the person can give it.
*Why:* a chat that was woken by a program is not the one they look at.

### What words are good for

**WRD-5** There are two uses, and each place names which of them it is.

| Use | Such as | Theirs | Told |
| --- | --- | --- | --- |
| **work goes on** | a piece, a row or a reminder that waited for the decision | yes, once it is settled | yes, once it is settled, and it is shown as told, by which session |
| **it binds** | a plan, a change to a closed list, an approval for all work of one kind, and what ARC-12 names, as a release that is begun or a branch that is deleted | a clear yes, once it is settled; for what ARC-12 names also an order that says just that, by WRD-9 | no |

A decision that is open, that was dropped, that ran out of time or that a program answered is good for neither. Did work wait for one that
was dropped, whoever coordinates is told, and the lead can have it go on in its own name; but not where it waited for what is the person's
alone (ARC-12), or for a step at which the project wants them asked. Such a step needs their own words, as what binds does, and not what
somebody told of them. Was its question dropped, it is put again, or the piece is given up.
*Why:* to go on can mostly be taken back tomorrow. What binds is read as the person's will by every session that comes after, and what was
published stays so.

**WRD-6** Where an approval is refused, the refusal says what was lacking: that there is no such decision, that it is open or was dropped,
that only a session or nobody answered it, that it asked for something else, or that the reply was no clear yes; and what the person can
type or pick.
*Why:* to be asked again without a reason for something they have said is what annoys most.

**WRD-7** An approval is asked for as one. The decision names what it is for, as plan P-2, the list of a release, or a kind of work, and
marks which of its options approves; the person sees both. A question dialog can ask for one too, if the decision was put before and the
dialog names it. The yes counts for that thing as it was when it was asked, and for nothing else. Of a plan or a list, a row that was added
since, or that says something else now, is not covered and has to be asked for; one that was taken out changes nothing for the others. For a
kind of work it counts for all that its words name, also later.
*Why:* a yes to one question would else approve whatever a session holds it up to.

**WRD-8** No program goes by how a reply is worded. That the marked option was picked is certain, and approves by itself. All else that the
person wrote, also beside an option, is read by the session, which says when it settles what it took it for: a yes, a yes with a condition,
or a no. Is there a condition, it puts the question anew as they meant it. Is the reply unclear to the session, or could it be to more than
one thing that was asked, it does not settle but asks the person what they meant; only what rests on that decision waits. Does the person
settle it themselves, they do so by picking an option. Their whole reply, and what it was taken for, stand beside each approval, in the
page, the view and the ledger.
*Why:* a list of words that mean yes is a guess, wrong in each language that it does not know and in each sentence that goes on after the
word. A session can read, and can ask. And the person has to be able to see what was made of their words.

**WRD-9** A session can tie words of the person's to a decision that is open and that they answered in the chat without its ID. It names
whole lines of a message of theirs. The ledger looks for them in the messages of this chat that are theirs and came after the decision was
put, or last put anew. Are they there, the whole message is their reply to it, with these lines marked, and good for all that a reply is
good for; it is shown that the session tied them. Of something that cannot be taken back, as a release, the session says at the beginning
what it took them for, does first all that can be taken back, as to build and to check, and comes to the last step only then. A word of
theirs until then stops it. Is it not plain to it which decision the lines answer, or what an order is about, it asks (WRD-8). The person is
told in the chat which words were taken for which decision, and what to type to take that back, as `D-7KQ2: no`. Words that they took back
are no reply to it any more, and are not tied to it again. Are the lines not found, what the session says is told.
*Why:* people answer in their own words, and several questions at once. That they wrote it can be checked. That it was meant for this
question only they can say, so they have to hear of it, and need no key that their phone does not have.

### Settling

**WRD-10** To answer and to settle are two things. An answer says what the person said; settled, how it was understood. Both are kept, and
wherever a decision is shown, their words stand first and what was made of them beside it, if it says something else.
*Why:* today the ledger shows the one and foreman the other, and a session goes by whichever it reads.

**WRD-11** A session settles a decision only by what the person said, and its name stands with it. Did they say nothing, or nothing that
decides it, as a question back, it can only drop it once it is no longer needed, with a reason. Only a chat of the project itself can
settle, drop or tie, and none of its agents and workers, also where these take events. What an agent of a chat put, that chat settles; what
somebody put whom foreman started, the lead. One of another project can only where the person answered in it.
*Why:* it was asked because it was theirs to decide. Silence is no answer.

**WRD-12** Each reply of theirs, by the ID or in a pane or view, to a decision that is settled or dropped opens it again, whatever it says.
The session reads it and settles it anew: as before, with the reply that it goes by, or otherwise. While it is open, nothing new begins by
it, and no approval counts that rests on it. What began already goes on; whoever coordinates is woken and told what rests on it: pieces,
rows, a plan, a release.
*Why:* whether a later word changes an earlier one is not for a program to guess. And the person has the last word on what was understood.

**WRD-13** A reply belongs to the words and options that the person was last shown where they gave it: the list that was printed in the
chat, the pane, the dialog. Was the decision put in other words or with other options since, also while an answer waited to be sent, the
reply does not answer it. They are told so, and it is shown with the words that it was given to.
*Why:* a yes to another question is no yes.

**WRD-14** Only the person, by a door that is theirs, can: open a settled decision again, close a question of theirs, end an approval, open
a closed list, clock a chat in or out, give a place or work to another session, end an instruction of theirs, and delete a project's record.
No tool that a session has does any of it, or changes their settings. What somebody with a role may do in their place, as to hold a result
good or to leave a step out, is done in its own name, and is never shown as the person's.
*Why:* a session decides much, and that is meant so. But it has to be seen who decided.

**WRD-15** Is the ledger turned off, doors are still told apart by the same judge, and commands of the person's go on. Work that waits for a
decision goes on waiting, until the ledger is on again or the lead lets it go on in its own name, as far as WRD-5 allows that. Approvals
that were given before go on counting. An approval is then given by the person alone, by a key in foreman's view or a command that they
type, and a refusal names these.
*Why:* who does without the ledger has not given up the say in their own work.

### What is kept

**WRD-16** Their words are kept whole, as they wrote them, for as long as the decision, the approval or the question that they belong to is
kept. Nobody but they delete or change them, and what their settings say is deleted after a time goes by itself; an approval that still
counts, and an answer that they have not sent, keep their decision from that. Was it a dialog in which another question stayed open, or an
answer that could not be taken, what they wrote is kept all the same and shown to the session.
*Why:* to write something twice is the price of each word that was lost.

**WRD-17** An answer that they wrote and did not send yet is theirs alone. No session hears of it. Is the decision settled or dropped
meanwhile, it stays, and is shown to them as not sent, with what became of the decision, until they send it or throw it away.
*Why:* it may be just what they wanted to say against that.

**WRD-18** Text that is not theirs is never shown as theirs. Words that somebody else wrote, such as the first prompt by a program, name who
that was, as far as it is known.
*Why:* the person looks for their own words by it, to find a chat again.

**WRD-19** What an older program kept without a door counts as it was kept: an answer as theirs, if it was written down as the person's. An
approval for a kind of work from then the lead reads once, what was asked with its options and what the person replied or picked, and says
what it takes it for, as in WRD-8; until then, and where it is unclear, it does not count. An approval of a plan, which nobody checked,
counts no more. The person is told once which count no more and why, and can give them anew.
*Why:* to have all of it answered anew would cost more than the few wrong ones.

## What the programs cannot tell

- Somebody else who sits at the keyboard, or has the phone.
- A program that types into a terminal of its own, or that writes into the record itself. Who can do that can do anything in the person's
  name.
- A text that somebody else wrote and that the person pasted and sent, or sent by a click on a link in the chat. It counts as theirs.
- An answer that a hook of a program gives to a dialog before it is shown.
- What words mean. A session can misread them, which is why what it took them for is shown at once. Once something was published by it, it
  is too late.
- Who wrote into their settings files. What stands there counts as theirs.

These are said in the READMEs.

## Not proven yet

- Whether a line that a plugin leaves in the chat (WRD-9) is seen on the phone and in an editor. Until it is, the session says it in its
  answer too.
- Whether the host tells of every key that is pressed, also for dictation and for a suggestion that is taken as the first thing in a chat.
- Whether the host still tells of the door for a prompt that waited while a session was compacted, cleared or resumed.
- How an app that has Claude Code in it can show that a person is at it. Today one is known by variables that are not documented, and a
  program that it starts inherits them. Until there is a better sign these count as its own word, and the README says so.
- Whether the messages of a chat can be searched for a quote after it was compacted or resumed (WRD-9), and how much of them has to be kept
  for that.
