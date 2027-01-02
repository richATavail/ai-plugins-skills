# Reminders

Draft, planned. Only what a session sets for itself is there in part (*follow-ups*); the rest is not built, and the person has not said yes
to it. This is a part of [foreman's specification](README.md).

It covers what somebody wants to be told later: by whom, for whom, when it comes, and how long it stays.

## The idea

Somebody thinks of something now that is only of use later. A reminder keeps the words until then and gives them to whoever they are for. It
orders nothing by itself and approves nothing: it brings back what was written.

foreman does not run by itself. A reminder comes when the time is there *and* something of foreman is open. So it can come late, but it is
never lost, and it says how late it is.

## Words

| Word | Meaning |
| --- | --- |
| **Reminder** | Words, for whom they are, and when they are due. |
| **Due** | Its time has come, or what it waits for is over, and it was not seen to yet. |
| **Repeats** | It is due again and again, as each weekday at nine. |

## Rules

**RMD-1** A reminder is for the person, for a role or a place, or for the session that made it. It is due at a time; once a piece, a ticket
or a decision is over; once a release is out; or once a usage limit has started anew. It can name what it is about. Follow-ups are the same
thing. A question that a session put off for later (LED-9) is shown in the same list, but stays one of the ledger: there it is not called
off, only answered, or put off to another time.
*Why:* three lists of what comes later would have to be looked through by three people. But to an answer that was promised somebody else is
waiting.

**RMD-2** One for the person is a line in the chat when it is due, as [Who is told what](330-who-is-told.md) says for lines, and goes to the
phone where they have that on. It stays in their list as due until they take it off or put it off. It is no warning.
*Why:* whoever was away at nine still wants to see it at eleven. But a warning is for what goes wrong, and their own notes do not.

**RMD-3** One for a role waits at its place like a message (MSG). One for a session is given to it, or to whoever took its work over; is
nobody there, the person sees it with the warnings. It wakes, unless whoever made it said that it only goes along. Several that are due
together are given together.
*Why:* what was to be done on Thursday is to be done also if the chat of Monday is closed.

**RMD-4** The words are given as they were written, with who wrote them and when. A reminder of a session stays its own words, also if it
quotes the person. One that the person wrote for a role is what they made of it: a question, or an instruction (MSG-5).
*Why:* in a week nobody knows any more whether "release it on Thursday" was an order or a plan.

**RMD-5** A time is a moment, and is shown in the time of the computer that shows it. Of one that repeats, the hour on the clock holds, also
when the clocks are changed. Is no day given, it is the next time that the clock shows that hour. Before it is kept, foreman says how it
read the time: "Saturday, Jan 3, 9:00, in 7 hours". What it cannot read for certain, it asks.
*Why:* "9:00" typed at ten in the evening has to mean tomorrow, and the one who typed it has to see that.

**RMD-6** One that was missed comes as soon as foreman looks again, with for when it was. Of one that repeats, there is one at most that is
due: comes its next time before it was seen to, that takes the place of the one before, with since when it waits. To see to it or to put it
off is meant for this one time. To end all of them is another act, and is called so.
*Why:* after a week away nobody needs "look at the trial" seven times. And who ticks off Monday's wants to hear of it on Tuesday.

**RMD-7** Anybody can make one for themselves (`note.keep`). For a role it takes what a message to that role takes. To make one for the
person takes a capability of its own, `note.person`, which the lead and a chat without a role have in the set that comes along. One is
changed or called off by whoever made it, whoever holds its place now, and the person.
*Why:* the phone of the person is not for each agent to ring.

**RMD-8** One view shows all of a project, by when they are due: what, for whom, by whom, and what is due already. There the person adds,
changes and calls off. By a typed line they can add one, as `/foreman remind tomorrow 9:00 look at the trial`, also from the phone. What was
seen to stays for 30 days.
*Why:* whoever relies on being reminded wants to see that it is noted.

**RMD-9** That a reminder comes late if nothing of foreman is open, or the computer sleeps, is said where one is made, and in the README.
One that cannot wait is not for foreman.
*Why:* who sets one for a flight must not rely on a chat being open.

## How each rule is held

| How | Rules |
| --- | --- |
| **Refused** | RMD-1, 5 and 7 |
| **Seen** | RMD-2 to 4, 6, 8 and 9 |
| **Told** | that somebody does what it says |

## What it would change elsewhere

- [Who is told what](330-who-is-told.md): number 13 is for a role and for the person too, as RMD-2 and RMD-3 say; what is due for a session
  that nobody took over is in the list of warnings. In TLD-18 a reminder of the person's is excepted, as number 39 is.
- [Capabilities](030-capabilities.md): `note.person`, in no group, and given by itself to the lead and to a chat without a role.
- [The ideas](010-guiding-ideas.md), ARC-14: the module *the work* keeps the reminders.

## To decide

1. **Whether a reminder for the person is a warning** until they saw to it. Proposed is no (RMD-2).

## Not proven yet

- Whether a line typed on the phone arrives while a turn runs, or only after it (MSG). If only after, a reminder "in five minutes" can
  already be due by then.
