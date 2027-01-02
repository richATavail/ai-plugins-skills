# Messages: questions and instructions to a role

Draft. This is a part of [foreman's specification](README.md). It says what must hold, not how the programs do it. It is a part for
ledger-pane, which keeps the messages, and for foreman, which sees that they arrive.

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
| **Reading** | The line in which whoever got an instruction says what they took it for. |
| **Writer** | The person, or the shift that wrote it. |

## What a message has

| | Question | Instruction |
| --- | --- | --- |
| **To** | a role, a place with an area, one session, or a topic | a role, or a place with an area |
| **About** | a piece, a row, a decision, or nothing in particular | the same, and it holds for that alone; if nothing is named, for the area or the project |
| **From** | the person; any role that has `message.ask` | the person; the lead, to the coordinator |
| **First comes back** | an answer, a question back, or "later" (LED-9) | its reading, or a question back |
| **Over when** | it is closed (LED) | it was carried out; what it waited for happened; its writer ends it; or what it is about is over |
| **Until then** | it waits with whoever holds the place | it is given to everybody who takes the place |

## Rules

### Writing

**MSG-1** The person writes to a role where they write to Claude today: in the ledger's threads, by pane, by view, or by a line typed in any
chat of the project. There they choose to whom it goes and whether it is a question or an instruction. On a piece in foreman's view the same
is opened by a key, with that piece filled in. If they choose nothing, it is a question to the lead, and it says so before it is sent.
*Why:* a second place to write in would be a second place to look for answers. And an order should never be given by accident.

**MSG-2** What the person writes to the coordinator is not given to the lead, and does not wake it. The lead sees it in the list of
instructions, and the state page names those in force on its pieces.
*Why:* the context of the lead is the most expensive one there is. But the lead must be able to see why something goes otherwise than
planned.

**MSG-3** With each message, and with each decision that is put to the person, stands who wrote it: the role, its area, the piece, and when
that shift began. Where it was an agent or a worker without a role, its name stands there. The program fills this in, and nobody can write
it themselves.
*Why:* to "may I delete this?" the answer depends on who asks.

### An instruction

**MSG-4** An instruction by the person counts as their word (WRD-1): it must have come by a door that is theirs. It says what is to be done
within what the role may do, and gives it no new capability. It is no approval that binds (WRD-5), unless it is asked for and given as one.
*Why:* "merge it all" is an order to the coordinator, and no permission to publish.

**MSG-5** Before anything is done by an instruction, whoever got it writes its reading: what will be done, for what it holds, and when it is
over. If it is unclear, they ask back, and do nothing by it. The person can correct the reading; what they write is then the instruction.
The first who takes the place writes the reading, and all later ones go by it.
*Why:* a fresh coordinator for each decision would read the same words in another way each time. With a reading there is one meaning, and
the person has seen it.

**MSG-6** All instructions in force are in one list, with their readings, their writers, and what was done by each so far. They are given to
everybody who takes the place: those on the piece at hand, on its area, and on the project. If one could not be given, nothing is decided by
the one who lacks it.
*Why:* an instruction that the next one does not know of was not given.

**MSG-7** If two instructions do not agree, the person's goes before the lead's, and of one writer the later one. That this happened is
written to both, and the earlier one stays in force for what the later one does not touch. Whether they agree is read by whoever goes by
them; if it is not clear, they ask the later writer.
*Why:* somebody who gives a new order means it. But they may have forgotten the old one, and would want to hear of it.

**MSG-8** An instruction does not get around the seven questions ([040](040-the-coordinator.md)). If what it orders is caught by one of
them, it goes up like everything else, together with the instruction, and its writer sees that it did. If it is the person who wants the
matter decided in this way, they can say so there; what is theirs alone they approve there (WRD-7).
*Why:* the person may not know that the piece changed the stored data. Then they should hear it before, and not afterwards.

**MSG-9** An instruction that nobody has taken up within a minute, since the place is empty or nobody can be started, is a warning (TLD-18),
until somebody has written its reading or it is ended. One that is standing is shown again to its writer after 14 days: whether it still
holds. It is never ended by its age.
*Why:* whoever gave an order believes that it is carried out. And "merge nothing today" that is still in force in March is no longer meant.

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

## How each rule is held

| **Refused** | MSG-3, 4, 8: the programs fill in the writer, and a missing capability stays missing |
| --- | --- |
| **Seen** | MSG-5, 6, 7, 9: the reading, and what was done by it |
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
