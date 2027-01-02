# Who is told what

Draft. This is a part of [foreman's specification](README.md). It says what must hold, not how foreman does it. Where the code does
otherwise, the code is wrong until the rule is changed.

It covers what foreman says without being asked: to whom, by which way, when, and how often. When work is over, and how it ended, is in [Who
is at work, and when something is over](110-at-work-and-over.md); who holds a folder and which step comes next, in [Folders and
steps](120-folders-and-steps.md). What the line lets begin is in [The line](410-the-line.md). What an answer or a refusal holds, and what
the state page and the screens look like, come later.

## The idea

A **fact** is in foreman's record: a job is over, a workflow stopped. A **message** is what somebody is told of it. Most mistakes come from
treating the message as the thing that is kept. So:

1. **Only facts are kept, with who is still to hear of each.**
2. **A message is made at the moment in which it can be given**, from what holds then. It is never made ahead and laid aside.
3. **Told is what was received**, not what was made.

From this it follows by itself that nothing is lost when a chat is closed, and that nobody reads what stopped being true an hour ago.

## Words

Whoever coordinates, and all words on who is at work, are as in the two parts named above; the lead, a place and its holder as in [Roles,
places and shifts](020-roles-and-places.md).

| Word | Meaning |
| --- | --- |
| **Another fact** | Each time the same begins anew is a fact of its own: silent again, the next question of a worker, the next mark of something that grows. |
| **Worker** | Here also a watched one. |
| **Due** | A fact that somebody is to hear of, and has not received. |
| **Received** | The host took the message over for that session, or the line stands in that chat. |
| **To wake** | To begin a turn in a session that stands still. All that the session knows is read again for it, and is paid for. |
| **To go along** | To be given together with something that comes anyway: the person's next prompt, or a message that wakes. |
| **Warning** | Something that nobody sees to, or that only the person can do, shown to them until it is no longer so. |
| **Line** | Words for the person that stand in a chat. They cost no turn, and no agent reads them. |
| **Of others** | Words that foreman passes on and did not write: notes, reports, findings, output. |

## Who hears it

| The fact is about | Who hears it |
| --- | --- |
| a piece or a wave, or a job, an agent or a worker for it | whoever coordinates it. Is that the lead, and no lead there that hears, it is the person |
| a job that a chat without a role ordered for a piece of its own | that chat. Where it is over or unheard, whoever coordinates the piece |
| a job, an agent or a worker for no piece | the session that asked for it, or the one that took its work over. Where that one is over or unheard, the person |
| a ticket, a plan, a release, or the main branch | the lead. Where none is there that hears, the person |
| what was written or handed up to a role | whoever holds that place (MSG-10). Is it empty, it is a warning, and the person gets a line for what would have woken the holder |
| what came back on something that somebody wrote (MSG-14), or that it still holds (MSG-9) | the one who wrote it. Is that one over, whoever stands for it (*Writer* in [Messages](340-messages.md)); where nobody does, the person |
| a piece that has landed or was dropped; the checks of the line of finished work | the lead. Where none is there that hears, the person |
| a piece that a chat without a role began | whoever coordinates it; to that chat what became of it goes along: that it was joined, stopped or dropped |
| the context of a session | that session, where it holds a place |
| what a session had set itself for a time, or a usage limit that had cut it off | that session, or the one that took its work over. Where that one is over or unheard, the person |
| an item of the ledger | the session that it is with (LED-4, LED-5). Is it orphaned, nobody until a session has it: the person sees it as a warning, and gets no line |
| the whole computer, the account, or foreman itself | whom the table below names |

Is a fresh coordinator started for each decision (ESC-6), none is woken: "wakes" in the table below then means that one is started, and
given what it has to know. One that stays is woken like any session.

What only goes along stands on the page that the next one is given, and with the lead once the piece has landed.

A session without a role hears only of jobs that it ordered itself, of what became of its own pieces, of what it wrote, of the items of the
ledger that are with it, and of what it asked for itself, as a compaction or a time. Nothing else of foreman's reaches it.

Where the person hears in place of a session, they get a line only for what would have woken it. What would only have gone along stays due
for whoever takes the work over.

A line for the person stands in the chat of that work. Is that one closed or unheard, it stands in the chat of the same project in which
they wrote last; is none of that project open, in the next one that opens there. What is about the whole computer stands in the chat in
which they wrote last, whatever its project. As long as the fact holds it is also a warning (TLD-18), whether that chat is open or not.

## The ways

| Way | For | Costs |
| --- | --- | --- |
| **Waking** | a session, by TLD-10 | a turn |
| **Going along** | a session, everything else | the words |
| **Line** | the person | nothing |
| **The phone** | the person, only for what waits for them, and only while they have it switched on | a turn of a session, since foreman cannot send |
| **State page and view** | whoever looks: everything that is so at this moment | nothing |

What stands on the state page or in the view alone counts as said to nobody. Two more ways belong to a call and not to a fact, and are not
in the table below: what foreman adds to an answer or a refusal, or says to whoever runs a command with it; and what it puts into the work
of a helper, as rules, earlier notes, or a reminder to keep its own.

## What is told, and how

"Session" stands for the session that hears it by the table above. Where the person is the one who hears it, it is a line.

| | Fact | How |
| --- | --- | --- |
| | **Work is over or stands still** | |
| 1 | all steps of a piece passed: it is ready to merge, or something of it is not committed (STP-8) | wakes |
| 2 | a workflow stopped, with what was found; a result was put right later (STP-1) | wakes |
| 3 | a step cannot begin or end, and somebody has to be named for that (FLD-6); somebody began in a folder that another holds (FLD-3), or for whose code a job still runs that was handed over by another; a job waits in the line for code that has newer commits by now; a fault is registered in a folder, and whoever registered it is gone (CNT-16); a decision that something rests on was opened again by the person, or one that work waits for was dropped or cleared (WRD-5, WRD-12, LED-10) | wakes |
| 4 | a workflow waits for a usage limit, a budget, or somebody at work in its folder, and FLD-6 does not name them yet | session: goes along. Person: a line, where it is a limit or a budget, with when it goes on |
| 5 | jobs are over that were handed over, or that nobody waits for any more (TLD-5) | wakes |
| 6 | a worker is over that no workflow speaks for and that was not started for a decision (ESC-16), with what was kept for it and did not reach it (END-32) | wakes |
| 7 | an agent or a worker is silent | wakes |
| 8 | something was left running, and foreman ended it, or may not end it | goes along; by number 3 where it holds up a step |
| 26 | a job runs three times as long as usual (LIN-11) | wakes |
| | **The person did something** | |
| 9 | they gave the work to another session | both are woken: the one before, to stop; the one that has it now, with the state page and what is due |
| 10 | they stopped a job, an agent or a worker | wakes |
| 11 | they wrote on a flag, or changed a release that is under way | wakes |
| | **Time, limits, and the session itself** | |
| 13 | the usage limit that cut the session off has started anew; or the time came for what it had set itself | wakes; goes along where the person switched that off |
| 14 | a usage limit is nearly used up | each session that holds a place: wakes where something of it is at work or not committed, else goes along |
| 15 | the budget is reached | person: a line, with the amount and with what stands still for it. Each session that holds a place: goes along, without the amount |
| 16 | the compaction that the session asked for is done, or was not done | wakes, with the state page where it was done. Could only the person do it: a line too |
| 17 | the session's context passed a mark; an agent was compacted again and again | goes along |
| | **Good to know** | |
| 18 | a piece landed: what it lacked, what in its folder is not committed, what the person wants done after each landing, which of their questions wait | goes along |
| 19 | by a landing tickets are done, and others are ready | goes along |
| 44 | a tracker does not answer (TKT-14) | wakes where nothing can be begun for that, else goes along. Person: a line |
| 43 | all under a group is over, and nobody said whether more comes (TKT-5); something was dropped that a ticket waits for (TKT-3) | wakes where something waits for it, else goes along |
| 42 | an outside ticket and ours no longer stand alike (TKT-15); the keeper and a landing do not agree, or it has no such ticket (TKT-14); a tracker was changed after a switch (TKT-21); something could not be archived (TKT-19) | goes along. Person: a line, where it was not archived |
| 20 | the main branch lost what had landed | wakes |
| 21 | a step was passed over, or quick checks are missing | goes along, and not where the answer to a call said it already |
| 28 | an orphaned item of the ledger is with this session now (LED-5) | wakes |
| 31 | a decision was not touched for long (LED-6) | goes along |
| 29 | a finding is open of a piece that landed or was dropped, or of a review that the session did not start and that is with it now (REV-11) | goes along. Person: a line |
| 30 | the person replied to a decision, or wrote a question, or one that was put off for later waits again (LED-12) | wakes, when and how as said there |
| 32 | something was handed up to the lead, or asked of it (ESC-9, CAP-6), or an instruction or question was written to its place | wakes, by its level (MSG-10) |
| 37 | a check of the line of finished work failed or came to no result, and nothing is joined until it is mended (CNT-20) | wakes |
| 33 | whoever registered an action is gone, and it is not over (INT-7) | wakes where something is held up for it, else goes along |
| 34 | something was found that nobody registered (INT-9) | goes along. Person: a line |
| 38 | the project has no lead's list (ESC-2) | goes along, once |
| 39 | by an update there are capabilities that are off in roles of the person's (CAP-5) | person: a line, once, and no warning |
| 40 | a standing instruction was not looked at for 14 days (MSG-9) | to its writer. Session: goes along. Person: a line |
| | **Only the person can do something** | |
| 41 | after an update several chats could have the place (ROL-20) | person: a line in each of them |
| 35 | a place that they wanted for a chat is empty now (ROL-10) | person: a line in that chat |
| 36 | an answer, a reading or a question back came (MSG-14) | session: wakes if something of it stands still until then, else goes along. An agent or a worker: with its next turn, or as the answer to its call. Person: a line, if something is asked of them |
| 22 | a worker waits for their answer or permission | person: a line, and the phone where they have it switched on. Session: goes along, as nothing to do for it. To send it to the phone, the first session of the project is woken that stands still, if need be another one: it is given the words to send and no more |
| 23 | a chat has to load foreman again | person: a line in that chat |
| 24 | foreman has to be updated, there is a mistake in the settings, or a module's record cannot be read | person: a line |
| 25 | foreman cannot look any more (TLD-12) | person: a line. Session: wakes |
| 27 | a job has waited for the time *patience*, and waits for memory that others use, for the end of a shortage, or for a computer that does not answer (LIN-5) | person: a line, and again only once it was there in between. Session: wakes, since it can ask for less, take the order back, or have it run elsewhere |

## Rules

### Facts and messages

**TLD-1** A message is made when it can be given, from what holds at that moment. What no longer holds, or is settled since, whoever did it,
is not said: who was silent and moves again, who waited and got an answer, a job that waited and now runs, a piece that was ready and has
landed, a workflow that stopped and goes again.
*Why:* a turn may last an hour. Words from its beginning are then false, and one of them may advise to stop what has begun since.

**TLD-2** A fact stays due until the message with it was received. A chat that closes, is compacted or reloaded, or a program that breaks in
between, changes nothing in that. That somebody hears a thing twice after such a break is accepted; that nobody hears it is not. What an
older foreman marked as told was perhaps only made: if it still holds and something is still to be done, it is due.
*Why:* a thing told twice costs a few words. A stopped workflow that nobody hears of stands still until somebody happens to look.

**TLD-3** Each fact is told once to each who is to hear it. Whoever takes work over hears of what stands open from the state page, also what
the one before had received, and besides it what is still due.
*Why:* who hears the same thing three times stops reading. But that somebody else was told helps nobody who comes after them.

**TLD-4** Of facts that belong together only the widest is told, and it holds what the narrower ones add: the workflow speaks for its steps,
with their workers and jobs; the worker or agent for the jobs it ran and reported on. This is decided in one place for all of them. From
when a workflow goes until all its steps passed or it stops, the numbers 5, 6 and 21 on its piece stay due, whatever TLD-5 says, and then go
by TLD-1. Everything else is told as ever: above all that a worker of a step waits for the person.
*Why:* two messages on one thing ask for two things to be done, and whoever is told of a single result acts on it, which would be a second
hand in the folder.

**TLD-5** Jobs that were handed over for one piece or one wave are told of together, once each is over or has been not known for the time
*silence*; but one that did not pass, at once. Any other job is told of when nobody waits for it any more: whoever ran it is over and said
nothing of it, or has not asked for the result for the time *asking*. Not told of are a job that a reviewer ran, and one that passed after
its piece had landed.
*Why:* three that passed need one answer and not three. But the failed quick check makes the two hours of the full one worthless, and who
hears of it at once can stop that.

### Who hears it

**TLD-6** A fact is told to the one that the table above names, and to no other session; only to send a word to the phone another may be
asked. Where that is the person, since no session hears, it stays due besides for the session that takes the work over.
*Why:* another session would act on work whose reasons it does not know. And nothing may stand still because a chat was closed.

**TLD-7** Nobody is told of what they did themselves, or of what an agent or a worker already told them. Only what follows from it, and
cannot be known to them, is said.
*Why:* a session that stopped five jobs knows that they are stopped.

**TLD-8** What only the person can do is told to the person, in words that say what to do. A session hears of it only so far as it explains
why something waits, or has to send it on. What a session can do is not handed to the person.
*Why:* a session that is told "this is not yours" has paid for a turn in which it can do nothing, while the one who could does not know.

**TLD-9** Nothing that foreman gives a session, asked for or not and the state page with it, holds names, paths, titles or figures of
another project, a sum in which these are, or how much of the computer is free or taken. A job that waits says what it needs and which kind
of room it waits for; that there is not enough room can be seen from that, and is accepted. How much of a usage limit is used is said, since
the host says it to each session itself.
*Why:* projects of one person can belong to different people. What is free of a whole, or a sum over all, tells what the others take.

### When it wakes

**TLD-10** A session is woken only where both are so: it can do something now, and something stands still or gets worse until it does.
Everything else goes along. A new kind of message is sorted by this, and is added to the table.
*Why:* each waking reads the whole context again. Ten small ones cost more than the work they are on.

**TLD-11** What is due for a session is given together, and not while a turn runs or a compaction is under way: first what wakes, in the
order of MSG-10, then what goes along.
*Why:* each by itself would be a turn of its own.

**TLD-12** Did every look of a chat fail for the time *cannot look*, the chat itself says so once, with the reason and with what to do: a
line, and, if it coordinated at its last look that did not fail, a message that no others will come, and that it has to see to its jobs
itself. The chat remembers by itself that it said this; after a reload it may say it again. Once it can look again, that goes along with
what became due. That a host or another computer does not answer is not meant; that is "not known" (END-13).
*Why:* silence would look as if all were well, and a session may have ended its turn to wait for a message. The record cannot be asked then,
so nothing of this may need it.

### What it says

**TLD-13** A message names what it is about, what is so, and what its hearer can do now, or that nothing is to be done. Could foreman not
look anew just then, it says as of when it is so.
*Why:* "is over" alone sends the reader off to find out what it means.

**TLD-14** A text of others is never shortened or changed. It stands whole in the message where it is short and there is room, and else the
message says what it is, how long, and how to read it. What foreman itself says of a fact is short, and a message has a greatest length.
Facts that no longer fit stay due and come with the next message. Texts that stand whole in another of the same message are given once. The
state page is no message.
*Why:* nobody asked for it, so it must not fill the context of the one who reads it. But half a note or half a finding can say the opposite
of the whole, and whoever reads it does not see that.

**TLD-15** Words of others stand as theirs, with who said them, and approve nothing.
*Why:* a finding or a note may ask for something, or come from a page that somebody else wrote.

**TLD-16** A rule for helpers stands in one place, and has the figures that the person set. What a helper is told in its task, by a refusal
and in the terminal agrees.
*Why:* a helper that is told to hand over what takes more than five minutes, and is sent away after four, cannot do it right.

**TLD-17** After any compaction a session that holds a place is given the state page, or is told that it could not be made, and then what is
due; what the page says already is received with it. A compaction that the session did not ask for wakes nobody by itself.
*Why:* the page replaces what was forgotten; the messages say what is new.

### What the person is warned of

**TLD-18** What is a warning is worked out in one place, and is this and nothing else:

| Warning | Until |
| --- | --- |
| an item of the ledger is orphaned, or a question to a project or topic has no session yet (LED-4, LED-5) | a session has it that is there, or it is over |
| a decision is open for long (LED-6) | it is settled or dropped |
| a fact of which the person gets a line by the tables above, because it names them or because no session hears it; number 39 is none | it no longer holds, or a session that took the work over has received it |
| a reserved finding is open of a piece that landed (REV-17) | it is over |
| something waits at a place where nobody is there for it (ROL-7) | somebody is there and was given it, or it is over |
| an instruction was given and nobody wrote what they took it for (MSG-9) | its reading is there, or it is over |
| an outside ticket and ours no longer stand alike, a keeper and a landing do not agree, a keeper has no such ticket, or an old keeper was changed after a switch (TKT-14, TKT-15, TKT-21) | they agree again, or somebody who may said that it is to be so |
| there are tickets of the project in a tracker, and the person never said whether that is the keeper (TKT-13) | they said it |
| a tracker does not answer (TKT-14) | it does |
| an event was given to one that stays, twice, and nobody decided on it (ESC-7) | somebody decided on it, or it no longer holds |
| something was found that nobody registered (INT-9) | the lead or the person said what it was; where the lead did it, the person |
| something was registered and is not over, and whoever did that is gone (INT-7) | it is over, or whoever coordinates decided on it |

foreman has a view for each project that shows all its warnings, and with them those that are about the whole computer. Each says what it
is, since when, whom it was with, and what can be done, and that can be done from there, as to give an item to a session. What is a warning
for two reasons is one, and names both. Their number stands on foreman's first screen, and by each session that one is about. Where foreman
shows one module by itself, as the ledger beside a chat, the number of those that are about that module stands there, and each thing that
one is about has the look of a warning. Nobody can hide a warning, and it does not go by being looked at or by being put anew: it goes once
its cause is gone. Could something not be looked at, that is said in place of a number.
*Why:* what is not shown is not known to be missing. And a list that can be wiped clean says nothing when it is empty.

**TLD-19** A warning has a look of its own. It is among the named colors as *warning*, is the same in every view and pane, and is used for
nothing else. It never stands by color alone: a sign or a word goes with it.
*Why:* a color that also means "under way" warns of nothing. And not everybody sees it, nor does each terminal.

## Times and sizes

Times count only while the computer is awake.

| | How much | Whose to set |
| --- | --- | --- |
| **Cannot look**, before it is said | 1 minute | foreman |
| **Asking:** whoever ran a job may still ask for its result | 5 minutes | foreman |
| **Nearly used up**, of a usage limit | 85 percent | the person |
| **Marks of a session's context** | 40 and 50 percent | the person |
| **Again and again**, of an agent's compactions | the third | foreman |
| **One message**, all together | 16,000 characters, about 2,500 words | the person, and at least twice the next |
| **A text of others that stands whole** in it | up to 4,000 characters, about 600 words | the person |

## Not proven yet

- Whether Claude Code says for certain that a message was received, and what it does with one that it took while it was closing.
- That a line costs no turn and is never read by Claude. That no project hears of another rests on it.
- That a line reaches a person, and stays, in every place where Claude Code runs: terminal, desktop, Zed, phone. In the terminal it stays in
  the chat.
- In which chat the person wrote last is known to foreman only for chats that have its plugin loaded.
