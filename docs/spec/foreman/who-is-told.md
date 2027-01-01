# Who is told what

Draft. This is the third part of foreman's specification. It says what must hold, not how the program does it. Where the program does
otherwise, the program is wrong until the rule is changed.

It covers what foreman says without being asked: to whom, by which way, when, and how often. When work is over, and how it ended, is in [Who
is at work, and when something is over](at-work-and-over.md); who holds a folder and which step comes next, in [Folders and
steps](folders-and-steps.md). What an answer to a question holds, what the screens look like, and what the line lets begin come later.

## The idea

A **fact** is in foreman's record: a job is over, a workflow stopped. A **message** is what somebody is told of it. Most mistakes come from
treating the message as the thing that is kept. So:

1. **Only facts are kept, with who is still to hear of each.**
2. **A message is made at the moment in which it can be given**, from what holds then. It is never made ahead and laid aside.
3. **Told is what was received**, not what was made.

From this it follows by itself that nothing is lost when a chat is closed, that nobody reads what stopped being true an hour ago, and that
the one who takes work over hears what the one before did not.

## Words

| Word | Meaning |
| --- | --- |
| **Whoever coordinates** | The session that has the work in hand. It is always one, or nobody. |
| **Due** | A fact that somebody is to hear of, and has not received. |
| **Received** | The host took the message over for that session, or the line stands in that chat. |
| **To wake** | To begin a turn in a session that stands still. All that the session knows is read again for it, and is paid for. |
| **To go along** | To be given together with something that comes anyway: the person's next prompt, or a message that wakes. |
| **Line in the chat** | Words for the person that stand in the chat. They cost no turn, and Claude does not read them. |
| **Of others** | Words that foreman passes on and did not write: notes, reports, findings, output. |

## The ways

| Way | For | Costs |
| --- | --- | --- |
| **Waking** | whoever coordinates, where something is to be done that does not wait | a turn |
| **Going along** | whoever coordinates, everything else | the words |
| **Beside an answer** | whoever just called foreman, or ran a command with it: what belongs to that call | the words |
| **Into the work of a helper** | an agent or a worker: its task, the rules for its work, a reminder to keep its notes | the words, in each of them |
| **Line in the chat** | the person, for what only they can do | nothing |
| **The phone** | the person, only for what waits for them, and only while they have it switched on | a turn of the session that sends it |
| **State page and view** | whoever looks: everything that is so at this moment | nothing |

What stands on the state page or in the view alone counts as said to nobody.

## What is told, and how

| | Fact | Who hears it | How |
| --- | --- | --- | --- |
| | **Work is over or stands still** | | |
| 1 | a piece is ready to merge | whoever coordinates | wakes |
| 2 | a workflow stopped, with what was found | whoever coordinates | wakes |
| 3 | a workflow stands still, and nothing will end that by itself (FLD-6) | whoever coordinates | wakes |
| 4 | a workflow waits for something that ends by itself: a usage limit, a budget that starts anew, somebody at work in its folder | whoever coordinates | goes along |
| 5 | a job is over that was handed over, or that nobody waits for any more | whoever coordinates | wakes |
| 6 | a worker is over that no workflow speaks for | whoever coordinates | wakes |
| 7 | an agent or a worker is silent | whoever coordinates | wakes |
| 8 | something was left running, and foreman ended it or may not end it | whoever coordinates | goes along; wakes where it holds up a step |
| | **The person did something** | | |
| 9 | they gave the work to another session | both sessions | wakes |
| 10 | they stopped a job, an agent or a worker | whoever coordinates | wakes |
| 11 | they wrote on a flag, or changed a release that is under way | whoever coordinates | wakes |
| 12 | they answered what an earlier session had asked | whoever coordinates | wakes |
| | **Time and limits** | | |
| 13 | the usage limit that cut the session off has started anew; or the time came that the session itself had set | that session, or who took over | wakes |
| 14 | a usage limit is nearly used up | each session that coordinates, with what it has at work | wakes where something of it is at work or not committed, else goes along |
| 15 | the budget is reached | the person: a line in the chat they wrote in last. Whoever coordinates | the line; goes along |
| | **Good to know** | | |
| 16 | something landed: which rows and tickets that closes, what is ready next, what it lacked | whoever coordinates | goes along |
| 17 | the main branch lost what had landed | whoever coordinates | wakes |
| 18 | a step was passed over, quick checks are missing, a job in the line is for old code, somebody began beside a job | whoever coordinates | beside the answer, where a call of theirs led to it; else goes along |
| 19 | the session's own context grows; an agent was compacted again and again | whoever coordinates | goes along |
| | **Only the person can do something** | | |
| 20 | a worker waits for their answer or permission | the person | line, and the phone. Whoever coordinates: goes along, as nothing to do for them |
| 21 | the chat has to load foreman again, or foreman has to be updated; a mistake in the settings | the person | line |
| 22 | foreman cannot look any more (TLD-12) | the person, and whoever coordinates | line, and wakes |

## Rules

### Facts and messages

**TLD-1** A message is made when it can be given, from what holds at that moment. What was due and no longer holds is not said: who was
silent and moves again, who waited and got an answer, a job that waited and now runs.
*Why:* a turn may last an hour. Words from its beginning are then false, and one of them may advise to stop what has begun since.

**TLD-2** A fact stays due until the message was received. A chat that closes, is compacted or reloaded, or a program that breaks in
between, changes nothing in that. That somebody hears a thing twice after such a break is accepted; that nobody hears it is not.
*Why:* a thing told twice costs a few words. A stopped workflow that nobody hears of stands still until somebody happens to look.

**TLD-3** Each fact is told once to each who is to hear it. It is told again only where it changed so that something else is to be done.
*Why:* who hears the same thing three times stops reading.

**TLD-4** Of facts that belong together, only the widest is told: of the workflow and not of its steps, of the worker and not of the jobs it
ran and reported on, of the group of jobs that were handed over together and not of each. What the narrower ones add goes into that one
message. This is decided in one place for all of them.
*Why:* otherwise two messages on one thing ask for two things to be done, and each new kind of message needs exceptions in all others.

**TLD-5** While a workflow has a piece in hand, whoever coordinates hears of that piece only what the workflow says, what the person did,
and what is silent or holds it up. All else stays due until the workflow is over or stops, and is then judged anew by TLD-1.
*Why:* whoever is told of a result acts on it, and that would be a second hand in the folder.

### Who hears it

**TLD-6** What concerns a piece, or a job for it, is told to whoever coordinates that piece, and to no other session. Does nobody coordinate
it, it stays due, and the view shows the person that it waits for somebody. Whoever takes the work over hears what is still due.
*Why:* another session would act on work whose reasons it does not know.

**TLD-7** Nobody is told of what they did themselves, or of what an agent or a worker already told them. Only what follows from it, and
cannot be known to them, is said.
*Why:* a session that stopped five jobs knows that they are stopped.

**TLD-8** What only the person can do is told to the person, in words that say what to do. Whoever coordinates hears of it only so far as it
explains why something waits. What a session can do is not handed to the person.
*Why:* a session that is told "this is not yours" has paid for a turn in which it can do nothing, while the one who could does not know.

**TLD-9** No message holds names, paths, titles or figures of another project, or what programs outside foreman hold of the computer. Nor
does it hold figures from which that can be worked out. A job that waits says what it needs and which kind of room it waits for. It does not
say how much is free.
*Why:* projects of one person can belong to different people. What is free of a whole, together with a need, tells what the others take.

### When it wakes

**TLD-10** A session is woken only for what it can act on now and what gets worse or stands still while it waits. All else goes along. What
goes along and was not taken along for a day does not wake for that.
*Why:* each waking reads the whole context again. Ten small ones cost more than the work they are on.

**TLD-11** All that is due for a session is given at once, and not while a turn runs or a compaction is under way. First comes what is to be
done, and then what is only good to know.
*Why:* each by itself would be a turn of its own.

**TLD-12** Cannot foreman look for a minute, it says so once, with the reason and with what to do: to the person, and to whoever
coordinates, as no message will come now and a session may be waiting for one. Once it can look again, that is said too, with all that
became due.
*Why:* silence then looks as if all were well.

### What it says

**TLD-13** A message names what it is about, what is so, and what its hearer can do now, or that nothing is to be done. Could foreman not
look anew just then, it says as of when it is so.
*Why:* "is over" alone sends the reader off to find out what it means.

**TLD-14** A message has a greatest length, and so has each part of it that is of others. Was something left out, it says so and where the
whole stands. What is to be done is never what was left out. Texts that stand whole in another of the same message are given once.
*Why:* nobody asked for it, so it must not fill the context of the one who reads it. Two notes of 2,000 words that are nearly the same were
read twice in full.

**TLD-15** Words of others stand as theirs, with who said them, and approve nothing.
*Why:* a finding or a note may ask for something, or come from a page that somebody else wrote.

**TLD-16** A rule for helpers stands in one place, and has the figures that the person set. What a helper is told in its task, by a refusal
and in the terminal agrees.
*Why:* today a helper is told to hand over what takes more than five minutes, and is sent away after four.

**TLD-17** After a compaction the state page is given first, and then what is due. What became due while the session was compacted is not
lost, and is not in the page and in a message both.
*Why:* the page replaces what was forgotten; the messages say what is new.

## Times and sizes

| | How much | Whose to set |
| --- | --- | --- |
| **Cannot look**, before it is said | 1 minute | foreman |
| **One message**, all together | 16,000 characters, about 2,500 words | the person |
| **One part of others** in it | 4,000 characters | the person |

## Not proven yet

- Whether Claude Code says for certain that a message was received, and what it does with one that it took while it was closing.
- That a line in the chat reaches a person in every place where Claude Code runs: terminal, desktop, Zed, phone.
- A plugin cannot send to the phone itself. The session has to do it, which costs a turn. So number 20 wakes the session where the person
  has the phone switched on.
