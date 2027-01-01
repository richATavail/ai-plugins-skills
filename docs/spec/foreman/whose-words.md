# Whose words count as the person's

Draft. This is the fifth part of foreman's specification. It says what must hold, not how the programs do it. Where a program does
otherwise, the program is wrong until the rule is changed. It holds for ledger-pane too, which keeps decisions and questions for foreman.

It covers which text is taken for the person's own, what their words are good for, and what is kept of them. Who hears of an answer is in
[Who is told what](who-is-told.md); how long an approval of a result counts, in [When a result counts](what-counts.md).

## The idea

Much arrives in a chat that looks like something the person typed: messages of plugins, of other sessions and agents, schedules, the end of
a task, the first prompt that a program starts a chat with. Claude reads all of it. But only the person can answer for themselves.

1. **Where a text came from decides, and never what it says.** A text that begins with "the person said yes" is worth no more than any
   other.
2. **One judge says whose it is**, and everything that goes by the person's words asks it: answers, approvals, questions, commands.
3. **Theirs, told, and nobody's are three things.** What a session says of the person's words lets work go on. What is to bind for good has
   to be theirs.
4. **In doubt it is not theirs.** To ask once more costs a minute. An approval that nobody gave is acted upon for weeks.

## Words

| Word | Meaning |
| --- | --- |
| **Door** | A way by which a text or a press of a key gets to a program, as Claude Code names it: the prompt box, the phone, a dialog, a view in a terminal, a plugin, another session. |
| **Theirs** | What came by a door that only a person uses, into a chat in which the person was seen, or by a key in a view or a pane. |
| **Seen** | The person pressed a key in the prompt box of this chat, wrote by phone, or used a pane or a view of it. An app that is attached shows that they are there for as long as it is. |
| **Told** | What a session says that the person said or decided. |
| **Decision** | A question that was put into the ledger for the person, with its options. |
| **Reply** | Words of theirs to a decision, whatever they say. |
| **Clear yes** | An option that they picked and that says what it allows, or a reply that begins with yes, in any of the words that the README lists. |
| **Settled** | A session or the person said that the decision is made, and how. |
| **Approval that stands** | A yes that goes on counting: of a plan, of a change to a closed list, or for all work of one kind. |

## The doors

| Door | Theirs |
| --- | --- |
| typed in the prompt box of a chat, queued there, or written into a turn that runs | yes, once they were seen in this chat |
| pasted there, dictated, or a suggestion that was taken, and then sent | the same: to send it makes it theirs |
| the phone or the web by Remote Control; a ping in Slack by the owner of the account | yes |
| an editor or another program that has Claude Code in it | yes, where it shows by its own word or by a key that a person is at it; else no |
| a key or a field in the ledger's pane, in the ledger's view or in foreman's | yes |
| a question dialog | yes, where the person was seen in the chat or is attached to it; else it was answered by a program |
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

**WRD-3** That the person was seen holds for one chat, and for no other that goes on from it in another process. Does the app go by which
they were seen, and no key was pressed in the chat itself, it no longer holds.
*Why:* one visit does not make all that comes afterwards theirs.

**WRD-4** What foreman and the ledger do because the person uses a chat goes by this judge too: which chat counts as used last and gets
their next question, what stands as the words a chat was opened with, whether their questions are given along, and the commands that change
something, as `/foreman take` or `/ledger off`. A command that a program gives is refused, and says where the person can give it.
*Why:* a chat that was woken by a program is not the one they look at.

### What words are good for

**WRD-5** There are two uses, and each place names which of them it is.

| Use | Such as | Theirs | Told |
| --- | --- | --- | --- |
| **work goes on** | a piece, a row or a reminder that waited for the decision; a release that is begun | yes | yes, and it is shown as told, by which session |
| **it stands** | a plan, a change to a closed list, a standing approval | a clear yes | no |

What was settled because time ran out, or answered by a program, is nobody's. Work does not go on by it, and nothing stands by it.
*Why:* to go on can be taken back tomorrow. What stands is read as the person's will by every session that comes after.

**WRD-6** Where an approval that stands is refused, the refusal says what was lacking: that there is no such decision, that it is open, that
nobody or only a session answered it, or that the reply was no clear yes; and what the person can type or pick.
*Why:* to be asked again without a reason for something they have said is what annoys most.

**WRD-7** A decision that is to approve something says so in its options: one of them says what it allows. A reply that is no clear yes, as
a question back or a yes with a but, is a reply. Work can go on by it, as the session understands it. Nothing stands by it until the session
has put the question anew with what they said.
*Why:* "Yes, but not the last row" is a no to the list as it was put.

**WRD-8** A session can tie words of the person's to a decision that they answered in the chat without its ID. It quotes them, and the
ledger looks for them in the messages of this chat that are theirs and came after the decision was put, or last put anew. Are they there,
they are their reply to it, with the mark that the session tied them. The person sees a line that says for what their words were taken, and
can undo it there. Are they not found, what the session says is told.
*Why:* people answer in their own words, and several questions at once. That they wrote it can be checked. That it was meant for this
question only they can say, so they have to see it.

### Settling

**WRD-9** To answer and to settle are two things. An answer says what the person said; settled, what was made of it. Both are kept, and
wherever a decision is shown, their words stand first and what was made of them beside it, if it says something else.
*Why:* today the ledger shows the one and foreman the other, and a session goes by whichever it reads.

**WRD-10** A session settles a decision with what the person said, or with what it goes by where they said nothing, and its name stands with
it. Only the last reply before it was settled, and any that they give after it, count as their answer. Does one come after it that says
something else, the decision is open again, and whoever goes by it is told.
*Why:* a session may be wrong in what it understood, and the person has the last word on it.

**WRD-11** Is a decision put in other words or with other options, a reply from before no longer answers it. It is shown with the words that
it was given to.
*Why:* a yes to another question is no yes.

**WRD-12** Only the person, by a door that is theirs, can: open a settled decision again, close a question of theirs, end an approval that
stands, open a closed list, give work to another session, delete what was recorded, and say in the settings which programs run and what they
may cost. What whoever coordinates may do in their place, as to hold a result good or to leave a step out, is done in its own name, and is
never shown as the person's.
*Why:* a session decides much, and that is meant so. But it has to be seen who decided.

### What is kept

**WRD-13** Their words are kept whole, as they wrote them, for as long as the decision, the approval or the question that they belong to is
kept. Nobody but they delete or change them. Was it a dialog in which another question stayed open, or an answer that could not be taken,
what they wrote is kept all the same and shown to the session.
*Why:* to write something twice is the price of each word that was lost.

**WRD-14** An answer that they wrote and did not send yet is theirs alone. No session hears of it. Is the decision settled meanwhile, it
stays, and is shown to them as not sent, with how the decision was settled, until they send it or throw it away.
*Why:* it may be just what they wanted to say against that.

**WRD-15** Text that is not theirs is never shown as theirs. Words that somebody else wrote, such as the first prompt by a program, name who
that was, as far as it is known.
*Why:* the person looks for their own words by it, to find a chat again.

**WRD-16** What an older program kept without a door counts as it was kept: an answer as theirs, if it was written down as the person's. An
approval of a plan from then, which nobody checked, is shown as not checked.
*Why:* to have all of it answered anew would cost more than the few wrong ones.

## What the programs cannot tell

- Somebody else who sits at the keyboard, or has the phone.
- A program that types into a terminal of its own, or that writes into the record itself. Who can do that can do anything in the person's
  name.
- A text that somebody else wrote and that the person pasted and sent. It counts as theirs.

These are said in the READMEs.

## Not proven yet

- Whether the host tells of every key that is pressed, also for dictation and for a suggestion that is taken as the first thing in a chat.
- Whether the host still tells of the door for a prompt that waited while a session was compacted, cleared or resumed.
- How an app that has Claude Code in it can show that a person is at it. Today one is known by variables that are not documented, and a
  program that it starts inherits them.
- Whether the messages of a chat can be searched for a quote after it was compacted or resumed (WRD-8), and how much of them has to be kept
  for that.
