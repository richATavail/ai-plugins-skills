# Screens and commands

Draft, planned. Much of it is there; what is new is said at the end, and the person has not said yes to it. This is a part of [foreman's
specification](README.md).

It covers what must hold for whatever shows something to the person or takes something from them: the view in a terminal, the pane beside a
chat, a line typed in a chat, and a command in a shell. How a screen looks is not said here. What is shown there is for the other parts to
say; the window for settings is in [Settings](510-settings.md).

## The idea

The person looks at foreman from a large screen, from a narrow terminal, and from a phone that has nothing but the chat. Everywhere they
should get the same answer to the same question, and as few things as possible should need a certain place.

## Words

| Word | Meaning |
| --- | --- |
| **View** | foreman's program in a terminal, for one project or for the whole computer. |
| **Pane** | A part of it beside a chat. |
| **Typed line** | A line that begins with `/foreman` or `/ledger`, typed in a chat. |
| **Lane** | One sort of thing in a list: *decisions*, *threads*, *tickets*, *warnings*. |

## Rules

### What is shown

**SCR-1** Every screen and every line asks the same place that everybody else asks (ARC-2), and works out nothing by itself. What is not
known is written as that. What could not be looked at anew says as of when it is.
*Why:* a screen that counts for itself counts otherwise one day.

**SCR-2** foreman's first screen of a project shows, before anything else: how many warnings there are, what waits for the person, what is
at work, and how much of the limits is used. From there each lane can be reached with one key, threads too.
*Why:* whoever comes back after an hour wants to know first whether they are needed.

**SCR-3** What belongs to other projects is shown to the person alone, in the view for the whole computer, and in no chat and to no agent
(TLD-9).
*Why:* a screen in a chat may be read by whoever works there.

**SCR-4** Words of others are shown as theirs, whole or with a sign that there is more. Signs in them that would steer a terminal are made
visible and do nothing. A link shows where it leads before it is opened, and a file is opened only if it is there.
*Why:* a finding can hold what a stranger wrote on a web page.

**SCR-5** Nothing rests on color alone. Every screen can be used at 80 columns and 24 lines, without color, with the keys alone; the mouse
is an addition. What does not fit is named, with its number.
*Why:* what is cut off without a word is hidden (ARC-7).

**SCR-6** To look at something changes nothing in it, and counts nothing as seen or told. What foreman has to do anyway, as to begin the
next step or a job whose turn it is, it goes on with wherever it is open, in the view too; but never because somebody looked at just that.
*Why:* who only looks should not have to be careful. But foreman does not run by itself, and for many the open view is what keeps the work
going.

### Keys

**SCR-7** A key does the same on all screens, or nothing. Backspace goes back one step, is shown as the key for that, and in a field deletes
a letter; Esc goes back too, and in a field leaves it. `?` shows the keys of the screen at hand, made from what the keys really do.
*Why:* in a terminal inside another program Esc may be taken by that one.

**SCR-8** What ends, deletes, gives away or approves something asks first, and names what exactly. Before it is done, foreman looks whether
it is still as it was shown. If not, nothing is done, and it shows what there is now.
*Why:* a list moves while somebody reads it, and the key was meant for the line that was there before.

**SCR-9** Is the view not the one that gets the keys, and the terminal says so, it is drawn a little dimmer, and stays readable. Where the
terminal says nothing of it, nothing is dimmed.
*Why:* who types into the wrong window wants to see it before.

### Lines in a chat

**SCR-10** What the person can do every day in the view they can also do with a typed line: see what waits, answer, write to a role or a
session, see and add reminders, take a place, and stop work. So it can be done from the phone. What is rare, or needs much to be seen, as
settings and cleaning up, can be left to the view; then the line says so.
*Why:* on the phone there is no pane and no terminal.

**SCR-11** `/ledger thread` with words puts these down as a question without hurry. The line answers with the ID and with whom it is. It
begins no turn, and wakes nobody for a day: it is given along with whatever the session hears next. Only if nothing came for a day, it wakes
like any other question. All that follows `thread` are the words of the question, whatever they are; without words it says how it is used.
*Why:* an idea on the way home should not disturb anybody, and should not be lost either.

**SCR-12** `/ledger` with the name of a lane, as `/ledger threads`, shows that lane: what is open in the project at hand, first what waits
for the person, then by age. With *all* also what is over. With an ID the whole entry is shown, whatever lane it is in. `/ledger` alone
shows how many there are of each. Tickets are shown there too, though they are not in the ledger (TKT). Each entry is an ID and a line; of
more than 15 the rest is a number, with how to see it.
*Why:* it is read on a small screen. And the person should not have to know in which module something is kept.

**SCR-13** The answer to such a line is for the person alone. No agent reads it and it costs no usage, as far as the host allows it. Where a
host gives it to the agent too, this is said in its part (HST-2). Does the host hold a line back until the running turn is over, its answer
says when it was typed, if that is known.
*Why:* whoever only looks something up should not pay for it, or turn the agent's attention to it.

**SCR-14** What is typed wrong does nothing. The answer says what was not understood, and the nearest that there is. Nothing is guessed,
above all not that it was a question.
*Why:* "/ledger tread stop it" must neither stop anything nor get lost.

### Pictures

**SCR-15** The person can add a picture to what they write in a thread, as from the clipboard. It is kept with the thread, for as long as
that (LED-10), and goes nowhere else. Whoever the thread is with is told where it lies, and can look at it as their host allows. Is there no
clipboard to be had, as by SSH, a file can be named. Too large a one is refused, with the limit.
*Why:* to describe what is wrong on a screen takes longer than to show it.

### In a shell

**SCR-16** What a command prints for people may change at any time. Who wants to go by it asks for the form of the public API (API-4). A
command ends with a number that says whether it was done, refused or is not known.
*Why:* somebody builds on each line that is printed, and is cut off by the first better word.

## How each rule is held

| How | Rules |
| --- | --- |
| **Refused** | SCR-3, 4, 6, 8, 11, 12 and 14 to 16 |
| **Seen** | SCR-1, 2, 5, 7, 9 and 10, by checks in the build |
| **Told** | SCR-13: whether an agent reads the answer is for the host to say |

## What is new in it

Threads on the first screen (SCR-2), Backspace and the dimmer view (SCR-7, 9), all daily things by a typed line (SCR-10), `/ledger thread`
and a line for each lane (SCR-11, 12), and pictures (SCR-15).

## What it would change elsewhere

- [The ledger](320-the-ledger.md), LED-12, and number 30 of [Who is told what](330-who-is-told.md): a question without hurry wakes nobody
  for a day (SCR-11).

## To decide

1. **Whether the lines stay `/ledger …`** once all is one platform, or become `/foreman …`. Proposed is that both work, and that the
   documentation names one: `/ledger` for what is asked and answered, `/foreman` for the work.
2. **Whether a question can be closed from the phone** by a typed line. Proposed is yes: a typed line is a door of the person's (WRD).

## Not proven yet

- Whether Claude Code holds a typed line back while a turn runs, and whether its answer stays unread by Claude in every place where it runs.
- Which terminals say whether they have the keys.
