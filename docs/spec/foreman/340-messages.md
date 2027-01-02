# Messages: questions and instructions to a role

Draft. This is a part of [foreman's specification](README.md). It says what must hold, not how the programs do it. What the person writes,
and what they are asked, is kept by ledger-pane; what the roles write to each other, by foreman, which also sees that all of it arrives.

It covers what the person and the roles write to each other, who sees it, and how long it holds. What foreman tells by itself is in [Who is
told what](330-who-is-told.md), what the person is asked in [Whose words count](310-whose-words.md), and how long an item stays in [The
ledger](320-the-ledger.md).

## The idea

A role is an address. What is written to it waits there for whoever holds it, now or later.

1. **The person can write to each role directly.** What is meant for the coordinator does not go through the lead.
2. **A question and an instruction are two things.** A question wants an answer and orders nothing. An instruction orders something, and
   holds until it is done or ended.
3. **Whoever gets one says what they took it for.** Then a misunderstanding shows before it does damage.
4. **Each message shows who wrote it**: which role, on which piece, in which shift.

## Words

| Word | Meaning |
| --- | --- |
| **Message** | A question or an instruction, with all that was written on it afterwards. In the ledger it is a thread. |
| **Instruction** | A message that orders something. |
| **In force** | An instruction was given and is not over. |
| **For once** | An instruction that is over as soon as it was carried out: "begin W-31 now". |
| **Standing** | One that holds until something happens or somebody ends it: "merge nothing today". |
| **Reading** | What whoever got an instruction took it for: a line in words, and from a list that a program can go by: for which piece, row, area or project it holds, and when it is over (once it was carried out, at a time, when a piece, a row or a decision is over, or when its writer ends it). |
| **Request** | What a role hands up, or asks of another. It is between roles, and not the person's. |
| **Writer** | The person, or the shift that wrote it. Is that shift over, whoever holds its place now stands for it: they can end what it ordered, and hear what comes back. |

## What a message has

| | Question | Instruction |
| --- | --- | --- |
| **To** | a role, a place with an area, one session, or a topic | a role, or a place with an area |
| **About** | a piece, a row, a decision, or nothing in particular | the same, and it holds for that alone; if nothing is named, for the area or the project |
| **From** | the person | the person; the lead, to the coordinator |
| **First comes back** | an answer, a question back, or "later" (LED-9) | its reading, or a question back |
| **Over when** | the person closes it (LED) | what its reading names has come; its writer ends it; or what it is about is over |
| **Until then** | it waits with whoever holds the place | it is given to everybody who takes the place |

## Rules

### Writing

**MSG-1** The person writes to a role where they write to a session today: in the ledger's threads, by pane, by view, or by a line typed in
any chat of the project. There they choose to whom it goes and whether it is a question or an instruction. On a piece in foreman's view the
same is opened by a key, with that piece filled in. If they choose nothing, it is a question to the project, which is with the lead (LED-4),
and it says with whom it will be before it is sent.
*Why:* a second place to write in would be a second place to look for answers. And an order should never be given by accident.

**MSG-2** What the person writes to the coordinator does not wake the lead. The lead sees it in the list of instructions, and is given those
in force together with whatever it has to decide in the coordinator's place or that is handed up to it; they bind it as they bind the
coordinator. Is no coordinator switched on, that is said as the person writes, and it goes to the lead.
*Why:* the context of the lead is the most expensive one there is. But "merge nothing today" must hold whoever it is that would merge.

**MSG-3** With each message, and with each decision that is put to the person, stands who wrote it: the role, its area, the piece, and when
that shift began. Where it was an agent or a worker without a role, its name stands there. The program fills this in, and nobody can write
it themselves.
*Why:* to "may I delete this?" the answer depends on who asks.

### An instruction

**MSG-4** An instruction by the person counts as their word (WRD-1): it must have come by a door that is theirs. It says what is to be done
within what the role may do, and gives it no new capability. It is an order (WRD-5): of what is theirs alone it approves just what it names
in so many words, by the way of WRD-9, and nothing that might follow from it.
*Why:* "merge it all" is an order to the coordinator, and no permission to publish. "Publish 1.0" is one.

**MSG-5** Before anything is done by an instruction, whoever got it writes its reading: what will be done, for what it holds, and when it is
over. If it is unclear, they ask back, and do nothing by it. The person can correct the reading; what they write is then the instruction.
The first who takes the place writes the reading, and all later ones go by it. foreman goes by the list in it: it sees when the instruction
is over, and everything on which was decided "not now" because of it is then an event again.
*Why:* a fresh coordinator for each decision would read the same words in another way each time. With a reading there is one meaning, and
the person has seen it.

**MSG-6** All instructions in force are in one list, with their readings, their writers, and what was done by each so far. They are given to
everybody who takes the place: those on the piece at hand, on its area, and on the project. If one cannot be read, nothing is decided that
it might hold for, and that is said. That the ledger was turned off ends none: foreman goes on reading those in force, and the person ends
them by a key in foreman's view, where they can also write a new one.
*Why:* an instruction that the next one does not know of was not given.

**MSG-7** If two instructions do not agree, the person's goes before the lead's, and of one writer the later one. That this happened is
written to both, and the earlier one stays in force for what the later one does not touch. Whether they agree is read by whoever goes by
them; if it is not clear, they ask the later writer.
*Why:* somebody who gives a new order means it. But they may have forgotten the old one, and would want to hear of it.

**MSG-8** An instruction does not get around the questions that are asked in this project ([040](040-deciding-on-events.md)). If what it
orders is caught by one of them, it goes up like everything else, together with the instruction, and its writer sees that it did. If it is
the person who wants the matter decided in this way, they can say so there; what is theirs alone they approve there (WRD-7).
*Why:* the person may not know that the piece changed the stored data. Then they should hear it before, and not afterwards.

**MSG-9** An instruction is a warning (TLD-18) when it waits at a place where nobody is there for it (ROL-7), and also when somebody was
given it and ended a turn, or was over, without a reading or a question back. In the second case it is given once more first. It is one
until somebody has written its reading, or it is ended. One that is standing is shown again to its writer after 14 days, until they have
said that it still holds or ended it. It is never ended by its age.
*Why:* whoever gave an order believes that it is carried out. And "merge nothing today" that is still in force in March is no longer meant.

**MSG-15** What is written to a role with several places alike goes to one of them: the first whose holder takes it, by writing an answer or
a reading. Is it about a piece that one of them is on, it goes to that one. An instruction is given to all, and each goes by the first
reading.
*Why:* three coders who each answer the same question cost three times as much, and may say three things.

### The order in which they are taken up

**MSG-10** All that waits for a role is one queue: messages, events and what was handed up. It is taken up by what it holds up, and within
one level by its age:

| Level | What |
| --- | --- |
| **1** | the person wrote it, and wants it seen at once |
| **2** | something stands still until it is dealt with |
| **3** | something could go on, or the person wrote it without hurry |
| **4** | only to know |

*Why:* what came last is not what matters most. And what nobody waits for should not interrupt somebody at work.

**MSG-11** When somebody is woken is said in [Who is told what](330-who-is-told.md) (TLD-10, TLD-11); this order decides what comes first
then. Level 4 wakes nobody, and is given together with something else. What is not true any more is not given (TLD-1), and the same is said
once. Everything else stays in the queue until it was dealt with, also over a compaction and a change of the holder.
*Why:* a queue from which things disappear is no better than none.

**MSG-12** What the host itself gives a session, as the report of an agent or a message of another session, is not in this queue, since
foreman can neither hold it back nor order it. The state page says so.
*Why:* somebody who believes that everything is in the queue overlooks the rest.

### Between the roles

**MSG-13** What one role hands up to another or asks of it is a request, and foreman keeps it. It is with the place that it was written to.
It is over once it was answered and the one who asked has received that, or once what it is about is over; nobody has to close it, and it
never waits with the person. Is the one who asked over, the answer goes to whoever coordinates the piece. The person sees all requests in
foreman's view, with their answers, and can answer one in the role's place.
*Why:* what the roles settle among themselves must not fill the list of what waits for the person. But they should be able to read along.

**MSG-14** Whoever wrote something hears what came back: the answer, the reading, a question back, or that it was handed up. An agent or a
worker that waits for it is told, and a session is woken if something of it stands still until then. The person sees it in the thread; what
asks something of them is a question that is with them (LED), with a line in the chat.
*Why:* an answer that only stands somewhere has not been given.

## How each rule is held

| **Refused** | MSG-3, 4, 8, 13: the programs fill in the writer, and a missing capability stays missing |
| --- | --- |
| **Seen** | MSG-2, 5, 6, 7, 9, 14: the reading, and what was done by it |
| **Told** | that an agent truly goes by an instruction that it was given |

## Three cases

- **"Do W-31 before anything else."** Written from the phone to the coordinator. A fresh one begins, and writes: "W-31 goes first when more
  than one piece waits, until it has landed." Each later one is given that line. When W-31 lands, the instruction is over, and the person
  sees that.
- **"Merge nothing today."** In the evening a piece is ready. The coordinator finds the instruction, leaves the piece as it is, and notes
  why. The next day the instruction is over, and the piece is taken up again.
- **"Merge W-31", with a high finding open.** Question 3 says yes. The lead gets the finding with the instruction, and the person reads in
  the thread that it was handed up, and why.

## Not proven yet

- Whether a line typed on the phone reaches the plugin while a turn runs, or only after it.
- Whether the host can be kept from giving something to a session at once (MSG-12). If it can, this could be in the queue as well.
