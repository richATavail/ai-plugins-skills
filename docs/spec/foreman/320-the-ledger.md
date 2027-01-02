# The ledger

Draft. This is a part of [foreman's specification](README.md). It says what must hold, not how foreman does it. Where the code does
otherwise, the code is wrong until the rule is changed.

It covers what the ledger keeps, when each thing is open and when it is over, whose it is, and how long it stays. Which words are the
person's, how a decision is answered and settled, and what may approve something is in [Whose words count](310-whose-words.md). Who hears of
what, and when, is in [Who is told what](330-who-is-told.md).

## The idea

The ledger holds what nobody may forget: what the person is asked, what they ask, what the roles write to each other, and the tickets of the
work.

1. **Each open decision and question is with somebody** who can do something about it. Where that one is gone, this is shown until somebody
   takes it on, and nobody is given it in silence. A ticket is in the plan or in its tracker, and goes by those.
2. **Nothing comes to an end by itself.** Not by its age, nor since a program did not find it. Somebody says it, or its tracker does.
3. **What is not known is said to be not known.** It is neither open nor closed for that.
4. **What is over stays as long as something rests on it.** An answer that was forgotten is asked for again, and by then nobody knows why.

## Words

Session, over, and unheard are as in [Who is at work](110-at-work-and-over.md); decision, reply, settled and dropped as in [Whose words
count](310-whose-words.md).

| Word | Meaning |
| --- | --- |
| **Item** | A decision, a question or a ticket in the ledger. |
| **Question** | What the person wrote down for a session to answer, when it suits the work or at once. |
| **Ticket** | A piece of work that a tracker outside the ledger keeps, as beads or GitHub. The ledger only points to it. |
| **Topic** | A name that the person gave to work that goes on over several sessions. |
| **With** | The one session that is to see to an open item. |
| **Attended** | The person was seen in it, as in [Whose words count](310-whose-words.md) (WRD-3). |
| **The lead** | Whoever is given what goes up, for the area that something belongs to, whatever that role is called ([Roles, places and shifts](020-roles-and-places.md)). |
| **Instruction, request** | What the person or the lead orders a role to do, and what a role asks of another. They are kept in the ledger too, but are no items: LED-1 and LED-10 hold for them, and else [Messages](340-messages.md). |
| **Orphaned** | An open decision, an open question that is not with the person, or a reply that was not settled, whose session is over or unheard, or went on in another project. |
| **To take over** | To take on all the work of another session, as by `/foreman take`. |
| **Rests on it** | A row, a piece, a follow-up or an approval names the item, or another open item does; or an answer of the person's to it was not sent, or not received. |

| Time | How long | Whose to set |
| --- | --- | --- |
| **Open for long:** after it an open decision is a warning. It runs from when the person was first asked, or opened it again; a decision that is put anew is no younger for it | 1 day | the person |
| **Untouched:** after it is asked whether a decision is still needed. It runs from when the decision was last put, put anew, opened again or replied to | 14 days | the person |
| **Kept:** how long what is over stays when nothing rests on it | 30 days | the person |

These go by the calendar, and not only while the computer is awake.

## When something is open, and when it is over

| Item | It is | From when | Until |
| --- | --- | --- | --- |
| **Decision** | open | a session put it, or the person opened it again (WRD-12) | it is settled or dropped |
| | over | it was settled or dropped | the person opens it again |
| **Question** | open: waits | the person wrote it, or wrote on it again | a session answers, or asks back |
| | open: later | a session said that it will see to it at a time, or once a piece, a row or a decision is over | that time came, or that is over in whatever way, or is not there any more: it waits again |
| | open: with the person | it was answered, or asked back, or it became a ticket | the person closes it, or writes on it |
| | over | the person closed it | they write on it again |
| **Ticket** | open | its tracker said so when it last answered | its tracker says that it is closed |
| | over | its tracker said that it is closed when it last answered | its tracker says that it is open again |
| | not known | its tracker never answered for it; or it answered, asked for just this one, and did not name it | the tracker names it, or the person takes it off |

## Rules

### Whose it is

**LED-1** An item belongs to a project: the repository with all its worktrees, or the folder where there is no git. It hangs on the session
that put it there, and by that on the topic of the session. Which agent of the session or which worker did it is kept too.
*Why:* whoever comes back to it looks for it by the work, and not by the folder that somebody was in that day.

**LED-2** A session that is resumed or compacted is the same. One that begins by `/clear` goes on with the topic and all open items of the
one before it. One that was forked has the same topic, and the items stay with the one that they are with. A worker that foreman started is
in the topic of the session that asked for it. With whom a decision is that it puts, LED-4 says.
*Why:* to the person it is one line of work.

**LED-3** In which topic a session is, is said by the person, or by the session with the name of the topic, and never read from how a
question was worded. A session that is in none is asked once. That it was asked is written down only when the person had the question before
them. Do they say no to it, it is in none and is not asked again. Merges the person two topics, all goes to the one that stays; do they
clear one, what was in it is in none. An archived one takes nothing new, and is open again once a session is put into it or goes on in it,
which the person is told.
*Why:* if it were written down before the question is put, one that the session forgot would never be put.

**LED-4** Each open decision is with the chat that put it, or whose agent did; holds that chat a place, it is with the place. Did foreman
put it, or somebody whom foreman started, a caller from outside or a command that comes from no session, whatever their role, it is with the
lead for the piece. Has the project no place of the lead that a chat can hold, it is with the session that asked for the piece or the
worker, and where there was none, with the chat of the project in which the person wrote last. What is with a place is with whoever holds
it. Each question that is not with the person is with the one session that it was given to as they wrote it: the one they wrote it to, or,
where that is a worker of foreman's, the one that asked for the worker. Did they write it to a role, it is with that place: with whoever
holds it, now or later, and is a warning while nobody is there for it (ROL-7). Has the role several places alike, MSG-15 holds. Did they
write it to the project, that is the lead, and where no chat can be that, the chat of the project in which they wrote last; to a topic, the
session of the topic in which they were last. Only sessions that are there count for a topic. Is none there, it goes to the first that opens
in it, and is a warning until then. Once a question to a topic was given, it stays with that session. The person sees with whom it is as
they write it, and whether that one is there. This is worked out in one place.
*Why:* what goes to all is done by none, or by two.

**LED-5** What is orphaned is shown as that from the moment in which it is so, in the list of warnings of its project (TLD-18): what it is,
with whom it was, and since when. It is not given to another session by itself, however long it lasts. What is with a place is not orphaned:
it waits there, and is a warning where nobody is there for it (ROL-7). Three things end it. A session takes over the work of the one that it
was with: then all its open items go along, with all replies to them that were not settled, also those that the one before had received, and
it is given them at once, as a question that is to be seen at once (LED-12). Or the person gives that one item to a session of the project.
Or the session that it was with is there again. Whoever gets it is told where it came from, and that by this nothing was settled. Nothing
goes to another project. Does a session come back whose items are with another now, it is told so, and leaves them alone.
*Why:* foreman is there to make things known and plain to see. What is moved in silence is as good as hidden, and a session that did not
take the work over does not know what the question is about.

### What is open, and what becomes of it

**LED-6** Nothing is moved by its age, and nothing since it was not found. An open decision is a warning (TLD-18) once it is *open for
long*, until it is settled or dropped. One that nobody touched for the time *untouched* is besides brought up once to the session it is
with: it drops it with a reason if it is no longer needed, or else puts it anew in the words that hold now. Is it orphaned, it is brought up
to the session that takes it on.
*Why:* silence is no answer. But nobody reads a list in which half is dead.

**LED-7** What a tracker says of a ticket holds, and nothing else does; its words for closed stand in the settings of that tracker. Shown
with it is when it was last asked. It is asked for every ticket that the ledger has, also for the closed ones. One that is missing from a
list is asked for by itself. Does the tracker not answer, its last answer holds, with its age. Has a tracker no way to be asked, what the
person or a session last reported holds, as reported.
*Why:* if a ticket were closed since one answer does not name it, one look into the wrong database would close them all.

**LED-8** What a session did in a shell is no more than a hint to ask the tracker. Does a command look as if it had made a ticket or changed
one, the tracker is asked for it; can it not be asked just then, it is at the next look. A session can always name a ticket itself.
*Why:* whether a command did what it looks like is known only to the tracker.

**LED-9** A session answers a question with an answer, asks back, says later with a time or with the piece, row or decision that it waits
for, or names the ticket that it made of it. These are four different things, and it says which. Only the one that a question is with
answers it, which for a role is the holder of its place, also where that is a worker, and the lead; what an agent or a worker found out is
handed to that one.
*Why:* "I will look" is no answer, and must not end the wait.

### How long it stays

**LED-10** What is over stays for the time *kept*, and beyond that for as long as something rests on it. What is open stays. Can it not be
found out whether something rests on it, as where the record of another module cannot be read, nothing is deleted. The person can clear
anything at any time, and is told before what rests on it. What rested on something that they cleared is treated as if it had been dropped:
whoever coordinates is told.
*Why:* a plan goes on for longer than a month. Else a row waits for the answer to a question that is nowhere any more.

**LED-11** Is a session cleared from the ledger while its chat is open, that chat goes on with a new one, in the same topic.
*Why:* what it puts there afterwards must not hang on nothing.

### What is brought up again

**LED-12** A reply of the person's is given to the session that the decision is with as soon as no turn of it runs, and wakes it. So is a
question, also one for later that waits again; one that is to be seen at once is given also into a turn that runs, and any other goes along
with what comes, or wakes once the session has stood still for two minutes. After a compaction, and when it goes on for another session, by
`/clear` or by LED-5, a session gets what is with it: its open decisions, the replies to them that it has not settled, and the open
questions, with those for later. At the end of a turn in which it had a reply and did not settle the decision, it is reminded once for each
such reply, also where there is only one, and whatever else was in the same dialog.
*Why:* only what it reads again is there for it.

**LED-13** Of what waits for the person, the phone hears once each time that an item begins to wait for them, as when it is put, put anew or
asked back, and once for several that came within a minute. Can it not be known whether that went out, it is not sent again.
*Why:* a message too many is worse here than one too few: the item stands in the ledger all the same.

**LED-14** Whoever uses the ledger by the public API ([060](060-the-public-api.md)) is known by CAP-7, and the same rules hold. What cannot
be given to them, as a question where their host cannot be told anything, is said to them, and the person sees it where they would choose
them.
*Why:* whoever writes to it has to know that nobody will read it.

## What foreman cannot do

- Know of a ticket that somebody made outside a host and that nobody named.
- Know whether a message reached the phone.

## Not proven yet

- How a session is known to come from `/clear` or from a fork. Today this is read from two lines of the conversation that are not
  documented.
- Whether a prompt that a plugin handed in went in, when it was broken off. Until that is known, LED-3 and LED-13 rest on what the session
  then says or does.
- What `bd` says of one ticket in an empty or a wrong database, and whether that differs from one that was deleted.
